//! Reads and writes the daily schedule of the operating system.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::cli;

#[derive(Serialize)]
pub struct Schedule {
    pub on: bool,
    pub hour: u8,
    pub minute: u8,
    pub program: Option<String>,
    pub ours: bool,
    pub broken: bool,
    pub other: Option<String>,
}

pub fn log_path() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home().join("Library/Logs/invoice2mail.log")
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home())
            .join("invoice2mail/invoice2mail.log")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let base = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".local/state"));
        base.join("invoice2mail/invoice2mail.log")
    }
}

pub fn read(app: &tauri::AppHandle) -> Result<Schedule, String> {
    let ours = cli::program_path(app).ok();
    #[cfg(target_os = "macos")]
    {
        macos::read(ours.as_deref())
    }
    #[cfg(target_os = "windows")]
    {
        windows::read(ours.as_deref())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        linux::read(ours.as_deref())
    }
}

pub fn enable(app: &tauri::AppHandle, hour: u8, minute: u8) -> Result<Schedule, String> {
    if hour > 23 || minute > 59 {
        return Err("invalid time".into());
    }
    let program = cli::program_path(app)?;
    let log = log_path();
    if let Some(dir) = log.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    macos::enable(&program, &log, hour, minute)?;
    #[cfg(target_os = "windows")]
    windows::enable(&program, &log, hour, minute)?;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    linux::enable(&program, &log, hour, minute)?;
    read(app)
}

pub fn disable(app: &tauri::AppHandle) -> Result<Schedule, String> {
    #[cfg(target_os = "macos")]
    macos::disable()?;
    #[cfg(target_os = "windows")]
    windows::disable()?;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    linux::disable()?;
    read(app)
}

pub fn start_now() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::kickstart()
    }
    #[cfg(target_os = "windows")]
    {
        windows::start_now()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        linux::start_now()
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn same_program(found: &str, ours: Option<&Path>) -> bool {
    ours.is_some_and(|path| Path::new(found) == path)
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;

    fn plist() -> PathBuf {
        home().join("Library/LaunchAgents/invoice2mail.plist")
    }

    pub fn read(ours: Option<&Path>) -> Result<Schedule, String> {
        let path = plist();
        if !path.is_file() {
            return Ok(off());
        }
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let program = xml_strings(&text).into_iter().next();
        let hour = xml_int(&text, "Hour").unwrap_or(6);
        let minute = xml_int(&text, "Minute").unwrap_or(0);
        let loaded = Command::new("launchctl")
            .args(["print", &format!("gui/{}/invoice2mail", uid())])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        let ours_now = program.as_deref().is_some_and(|p| same_program(p, ours));
        Ok(Schedule {
            on: loaded,
            hour,
            minute,
            ours: ours_now,
            broken: !loaded || program.as_ref().is_some_and(|p| !Path::new(p).is_file()),
            other: program.clone().filter(|_| !ours_now),
            program,
        })
    }

    pub fn enable(program: &Path, log: &Path, hour: u8, minute: u8) -> Result<(), String> {
        let path = plist();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        if path.is_file() {
            let backup = home().join("Library/LaunchAgents/invoice2mail.plist.bak");
            let _ = fs::copy(&path, backup);
            let _ = Command::new("launchctl")
                .args(["bootout", &format!("gui/{}/invoice2mail", uid())])
                .status();
        }
        let body = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>invoice2mail</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
    <string>--unattended</string>
    <string>--log-file</string>
    <string>{}</string>
  </array>
  <key>StartCalendarInterval</key>
  <dict><key>Hour</key><integer>{}</integer><key>Minute</key><integer>{}</integer></dict>
  <key>Umask</key><integer>63</integer>
  <key>StandardOutPath</key><string>{}</string>
  <key>StandardErrorPath</key><string>{}</string>
</dict>
</plist>
"#,
            xml_escape(&program.display().to_string()),
            xml_escape(&log.display().to_string()),
            hour,
            minute,
            xml_escape(&log.display().to_string()),
            xml_escape(&log.display().to_string()),
        );
        fs::write(&path, body).map_err(|e| e.to_string())?;
        let status = Command::new("launchctl")
            .args([
                "bootstrap",
                &format!("gui/{}", uid()),
                &path.display().to_string(),
            ])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("the schedule could not be turned on".into())
        }
    }

    pub fn disable() -> Result<(), String> {
        let path = plist();
        let _ = Command::new("launchctl")
            .args(["bootout", &format!("gui/{}/invoice2mail", uid())])
            .status();
        if path.is_file() {
            let backup = home().join("Library/LaunchAgents/invoice2mail.plist.off");
            fs::rename(&path, backup).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn kickstart() -> Result<(), String> {
        let status = Command::new("launchctl")
            .args(["kickstart", "-k", &format!("gui/{}/invoice2mail", uid())])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("the scheduled run could not be started".into())
        }
    }

    fn uid() -> String {
        Command::new("id")
            .arg("-u")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "0".into())
    }

    fn xml_strings(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find("<string>") {
            rest = &rest[start + 8..];
            if let Some(end) = rest.find("</string>") {
                out.push(rest[..end].to_string());
                rest = &rest[end + 9..];
            } else {
                break;
            }
        }
        out
    }

    fn xml_int(text: &str, key: &str) -> Option<u8> {
        let tag = format!("<key>{key}</key>");
        let after = text.split(&tag).nth(1)?;
        let start = after.find("<integer>")? + 9;
        let end = after[start..].find("</integer>")?;
        after[start..start + end].trim().parse().ok()
    }

    fn xml_escape(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;

    pub fn read(ours: Option<&Path>) -> Result<Schedule, String> {
        let output = Command::new("schtasks")
            .args(["/Query", "/TN", "invoice2mail", "/XML"])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Ok(off());
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let program = xml_text(&text, "Command");
        let start = xml_text(&text, "StartBoundary").unwrap_or_default();
        let time = start.split('T').nth(1).unwrap_or("06:00:00");
        let hour = time.get(0..2).and_then(|s| s.parse().ok()).unwrap_or(6);
        let minute = time.get(3..5).and_then(|s| s.parse().ok()).unwrap_or(0);
        let ours_now = program.as_deref().is_some_and(|p| same_program(p, ours));
        Ok(Schedule {
            on: true,
            hour,
            minute,
            ours: ours_now,
            broken: program.as_ref().is_some_and(|p| !Path::new(p).is_file()),
            other: program.clone().filter(|_| !ours_now),
            program,
        })
    }

    pub fn enable(program: &Path, log: &Path, hour: u8, minute: u8) -> Result<(), String> {
        let time = format!("{hour:02}:{minute:02}");
        let args = format!("--unattended --log-file \"{}\"", log.display());
        let status = Command::new("schtasks")
            .args([
                "/Create",
                "/F",
                "/TN",
                "invoice2mail",
                "/SC",
                "DAILY",
                "/ST",
                &time,
                "/TR",
                &format!("\"{}\" {args}", program.display()),
            ])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("the schedule could not be turned on".into())
        }
    }

    pub fn disable() -> Result<(), String> {
        let _ = Command::new("schtasks")
            .args(["/Delete", "/F", "/TN", "invoice2mail"])
            .status();
        Ok(())
    }

    pub fn start_now() -> Result<(), String> {
        let status = Command::new("schtasks")
            .args(["/Run", "/TN", "invoice2mail"])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("the scheduled run could not be started".into())
        }
    }

    fn xml_text(text: &str, tag: &str) -> Option<String> {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        let start = text.find(&open)? + open.len();
        let end = text[start..].find(&close)?;
        Some(text[start..start + end].to_string())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod linux {
    use super::*;

    fn dir() -> PathBuf {
        home().join(".config/systemd/user")
    }

    pub fn read(ours: Option<&Path>) -> Result<Schedule, String> {
        let timer = dir().join("invoice2mail.timer");
        let service = dir().join("invoice2mail.service");
        if !timer.is_file() {
            return Ok(off());
        }
        let timer_text = fs::read_to_string(&timer).unwrap_or_default();
        let service_text = fs::read_to_string(&service).unwrap_or_default();
        let program = service_text
            .lines()
            .find_map(|line| line.strip_prefix("ExecStart="))
            .and_then(|line| line.split_whitespace().next())
            .map(str::to_string);
        let calendar = timer_text
            .lines()
            .find_map(|line| line.strip_prefix("OnCalendar="))
            .unwrap_or("*-*-* 06:00");
        let time = calendar.split_whitespace().nth(1).unwrap_or("06:00");
        let hour = time.get(0..2).and_then(|s| s.parse().ok()).unwrap_or(6);
        let minute = time.get(3..5).and_then(|s| s.parse().ok()).unwrap_or(0);
        let on = Command::new("systemctl")
            .args(["--user", "is-enabled", "invoice2mail.timer"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        let ours_now = program.as_deref().is_some_and(|p| same_program(p, ours));
        Ok(Schedule {
            on,
            hour,
            minute,
            ours: ours_now,
            broken: !on || program.as_ref().is_some_and(|p| !Path::new(p).is_file()),
            other: program.clone().filter(|_| !ours_now),
            program,
        })
    }

    pub fn enable(program: &Path, log: &Path, hour: u8, minute: u8) -> Result<(), String> {
        fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
        fs::write(
            dir().join("invoice2mail.service"),
            format!(
                "[Service]\nType=oneshot\nExecStart={} --unattended --log-file {}\n",
                program.display(),
                log.display()
            ),
        )
        .map_err(|e| e.to_string())?;
        fs::write(
            dir().join("invoice2mail.timer"),
            format!(
                "[Timer]\nOnCalendar=*-*-* {hour:02}:{minute:02}\nPersistent=true\n\n[Install]\nWantedBy=timers.target\n"
            ),
        )
        .map_err(|e| e.to_string())?;
        let _ = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .status();
        let status = Command::new("systemctl")
            .args(["--user", "enable", "--now", "invoice2mail.timer"])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("the schedule could not be turned on".into())
        }
    }

    pub fn disable() -> Result<(), String> {
        let _ = Command::new("systemctl")
            .args(["--user", "disable", "--now", "invoice2mail.timer"])
            .status();
        Ok(())
    }

    pub fn start_now() -> Result<(), String> {
        let status = Command::new("systemctl")
            .args(["--user", "start", "invoice2mail.service"])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("the scheduled run could not be started".into())
        }
    }
}

fn off() -> Schedule {
    Schedule {
        on: false,
        hour: 6,
        minute: 0,
        program: None,
        ours: false,
        broken: false,
        other: None,
    }
}
