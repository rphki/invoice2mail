//! Starts the bundled command line program and exchanges JSON lines with it.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::Mutex;

const INTERFACE: u64 = 1;

#[derive(Default)]
pub struct Cli {
    inner: Mutex<Option<Running>>,
}

impl Cli {
    pub fn busy(&self) -> bool {
        self.inner
            .try_lock()
            .map(|slot| slot.is_some())
            .unwrap_or(true)
    }
}

struct Running {
    child: Child,
    stdin: ChildStdin,
}

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "kebab-case")]
pub enum Request {
    Status { list: bool },
    Outbox,
    Runs { limit: Option<u32> },
    SettingsShow,
    SettingsSave,
    UpdateDatabase,
    Run { dry_run: bool },
    Send,
    CheckAccount { name: String, draft: bool },
    CheckMail { draft: bool },
    CheckFolder { path: String },
    TestMail,
    Resolve { id: i64, sent: bool },
    Resend { id: i64 },
    ForgetAccount { name: String },
    ForgetMail,
    Reset { trial: bool },
}

impl Request {
    fn args(&self, config: Option<&str>) -> Result<Vec<String>, String> {
        let mut args = vec!["--json".into()];
        if let Some(path) = config {
            args.push("--config".into());
            args.push(path.into());
        }
        match self {
            Self::Status { list } => {
                args.push("status".into());
                if *list {
                    args.push("--list".into());
                }
            }
            Self::Outbox => args.push("outbox".into()),
            Self::Runs { limit } => {
                args.push("runs".into());
                if let Some(limit) = limit {
                    args.push("--limit".into());
                    args.push(limit.to_string());
                }
            }
            Self::SettingsShow => {
                args.extend(["settings".into(), "show".into()]);
            }
            Self::SettingsSave => {
                args.extend(["settings".into(), "save".into()]);
            }
            Self::UpdateDatabase => args.push("update-database".into()),
            Self::Run { dry_run } => {
                args.push("run".into());
                if *dry_run {
                    args.push("--dry-run".into());
                }
            }
            Self::Send => args.push("send".into()),
            Self::CheckAccount { name, draft } => {
                check_name(name)?;
                args.extend(["check".into(), "account".into(), name.clone()]);
                if *draft {
                    args.push("--draft".into());
                }
            }
            Self::CheckMail { draft } => {
                args.extend(["check".into(), "mail".into()]);
                if *draft {
                    args.push("--draft".into());
                }
            }
            Self::CheckFolder { path } => {
                if path.is_empty() {
                    return Err("folder path is empty".into());
                }
                args.extend(["check".into(), "folder".into(), path.clone()]);
            }
            Self::TestMail => args.push("test-mail".into()),
            Self::Resolve { id, sent } => {
                if *id < 1 {
                    return Err("invoice id must be positive".into());
                }
                args.extend(["resolve".into(), id.to_string()]);
                args.push(if *sent {
                    "--sent".into()
                } else {
                    "--retry".into()
                });
            }
            Self::Resend { id } => {
                if *id < 1 {
                    return Err("invoice id must be positive".into());
                }
                args.extend(["resend".into(), id.to_string()]);
            }
            Self::ForgetAccount { name } => {
                check_name(name)?;
                args.extend(["forget".into(), "account".into(), name.clone()]);
            }
            Self::ForgetMail => args.extend(["forget".into(), "mail".into()]),
            Self::Reset { trial } => {
                args.push("reset".into());
                if *trial {
                    args.push("--trial".into());
                }
            }
        }
        Ok(args)
    }
}

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains('\0') {
        Err("invalid account name".into())
    } else {
        Ok(())
    }
}

#[derive(Clone, Serialize)]
pub struct Finished {
    pub code: Option<i32>,
    pub result: Option<Value>,
}

pub fn program_path(app: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(path) = std::env::var("INVOICE2MAIL_CLI") {
        return Ok(PathBuf::from(path));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("the app has no folder")?;
    let bundled = dir.join(sidecar_name());
    if bundled.is_file() {
        return Ok(bundled);
    }
    if cfg!(debug_assertions) {
        let debug = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join("debug")
            .join(cli_file_name());
        if debug.is_file() {
            return Ok(debug);
        }
    }
    let resource = app
        .path()
        .resource_dir()
        .ok()
        .map(|dir| dir.join(sidecar_name()));
    if let Some(path) = resource.filter(|p| p.is_file()) {
        return Ok(path);
    }
    Err("the bundled command line program is missing".into())
}

fn sidecar_name() -> &'static str {
    if cfg!(windows) {
        "invoice2mail-cli.exe"
    } else {
        "invoice2mail-cli"
    }
}

fn cli_file_name() -> &'static str {
    if cfg!(windows) {
        "invoice2mail.exe"
    } else {
        "invoice2mail"
    }
}

pub async fn start(
    app: AppHandle,
    cli: State<'_, Arc<Cli>>,
    request: Request,
    config: Option<String>,
) -> Result<(), String> {
    let mut slot = cli.inner.lock().await;
    if slot.is_some() {
        return Err("busy".into());
    }
    let program = program_path(&app)?;
    let args = request.args(config.as_deref())?;
    let mut command = Command::new(&program);
    command
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    hide_console(&mut command);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let stdin = child.stdin.take().ok_or("stdin is missing")?;
    let stdout = child.stdout.take().ok_or("stdout is missing")?;
    let stderr = child.stderr.take().ok_or("stderr is missing")?;
    *slot = Some(Running { child, stdin });
    drop(slot);

    let app_out = app.clone();
    let cli_out = Arc::clone(&cli);
    tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        let mut saw_start = false;
        let mut result = None;
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if message["type"] == "start" {
                saw_start = true;
                if message["interface"].as_u64() != Some(INTERFACE) {
                    let _ = app_out.emit(
                        "cli-message",
                        serde_json::json!({
                            "type": "result",
                            "success": false,
                            "error": {
                                "code": "failed",
                                "message": "The interface version of the command line program does not match."
                            }
                        }),
                    );
                    break;
                }
            }
            if message["type"] == "result" {
                result = Some(message.clone());
            }
            let _ = app_out.emit("cli-message", message);
        }
        let mut err = String::new();
        let mut err_lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = err_lines.next_line().await {
            if !err.is_empty() {
                err.push('\n');
            }
            err.push_str(&line);
        }
        let code = {
            let mut slot = cli_out.inner.lock().await;
            if let Some(running) = slot.as_mut() {
                running.child.wait().await.ok().and_then(|s| s.code())
            } else {
                None
            }
        };
        if !saw_start && result.is_none() {
            let _ = app_out.emit(
                "cli-message",
                serde_json::json!({
                    "type": "result",
                    "success": false,
                    "error": { "code": "failed", "message": if err.is_empty() { "The command line program ended without a result.".into() } else { err } }
                }),
            );
        }
        let _ = app_out.emit("cli-finished", Finished { code, result });
        *cli_out.inner.lock().await = None;
    });
    Ok(())
}

pub async fn answer(cli: State<'_, Arc<Cli>>, question: u64, answer: Value) -> Result<(), String> {
    write_line(
        cli,
        serde_json::json!({ "type": "answer", "question": question, "answer": answer }),
    )
    .await
}

pub async fn cancel(cli: State<'_, Arc<Cli>>) -> Result<(), String> {
    write_line(cli, serde_json::json!({ "type": "cancel" })).await
}

async fn write_line(cli: State<'_, Arc<Cli>>, value: Value) -> Result<(), String> {
    let mut slot = cli.inner.lock().await;
    let running = slot.as_mut().ok_or("no command is running")?;
    let mut line = value.to_string();
    line.push('\n');
    running
        .stdin
        .write_all(line.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    running.stdin.flush().await.map_err(|e| e.to_string())
}

pub fn lock_held(state: &Path) -> bool {
    let lock = PathBuf::from(format!("{}.lock", state.display()));
    if !lock.exists() {
        return false;
    }
    match std::fs::OpenOptions::new().write(true).open(&lock) {
        Ok(file) => file.try_lock().is_err(),
        Err(_) => true,
    }
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_command: &mut Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_list_is_allowed() {
        let args = Request::Status { list: true }.args(None).unwrap();
        assert_eq!(args, ["--json", "status", "--list"]);
    }

    #[test]
    fn rejects_path_in_account_name() {
        assert!(
            Request::CheckAccount {
                name: "../x".into(),
                draft: false
            }
            .args(None)
            .is_err()
        );
    }
}
