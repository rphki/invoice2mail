mod cli;
mod schedule;

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::cli::{Cli, Request};
use crate::schedule::Schedule;

#[tauri::command]
async fn cli_start(
    app: AppHandle,
    cli: State<'_, Arc<Cli>>,
    request: Request,
    config: Option<String>,
) -> Result<(), String> {
    cli::start(app, cli, request, config).await
}

#[tauri::command]
async fn cli_answer(cli: State<'_, Arc<Cli>>, question: u64, answer: Value) -> Result<(), String> {
    cli::answer(cli, question, answer).await
}

#[tauri::command]
async fn cli_cancel(cli: State<'_, Arc<Cli>>) -> Result<(), String> {
    cli::cancel(cli).await
}

#[tauri::command]
fn cli_busy(cli: State<'_, Arc<Cli>>) -> bool {
    cli.busy()
}

#[tauri::command]
fn state_locked(path: String) -> bool {
    cli::lock_held(PathBuf::from(path).as_path())
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    // Blocking dialogs must not run on the main thread: the native picker needs
    // that thread to show and to return a result. An async command runs off it.
    let folder = app.dialog().file().blocking_pick_folder();
    Ok(folder.map(|p| p.to_string()))
}

#[tauri::command]
fn open_path(app: AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn show_in_folder(app: AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("only web links can be opened".into());
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn schedule_read(app: AppHandle) -> Result<Schedule, String> {
    schedule::read(&app)
}

#[tauri::command]
fn schedule_enable(app: AppHandle, hour: u8, minute: u8) -> Result<Schedule, String> {
    schedule::enable(&app, hour, minute)
}

#[tauri::command]
fn schedule_disable(app: AppHandle) -> Result<Schedule, String> {
    schedule::disable(&app)
}

#[tauri::command]
fn schedule_start() -> Result<(), String> {
    schedule::start_now()
}

#[tauri::command]
fn log_path() -> String {
    schedule::log_path().display().to_string()
}

#[tauri::command]
fn read_log() -> Result<String, String> {
    let path = schedule::log_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
fn system_language() -> String {
    sys_locale()
}

fn sys_locale() -> String {
    std::env::var("LANG")
        .or_else(|_| std::env::var("LC_ALL"))
        .unwrap_or_else(|_| "en".into())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Arc::new(Cli::default()))
        .invoke_handler(tauri::generate_handler![
            cli_start,
            cli_answer,
            cli_cancel,
            cli_busy,
            state_locked,
            pick_folder,
            open_path,
            show_in_folder,
            open_url,
            schedule_read,
            schedule_enable,
            schedule_disable,
            schedule_start,
            log_path,
            read_log,
            system_language
        ])
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        let cli = handle.state::<Arc<Cli>>();
                        if cli.busy() {
                            api.prevent_close();
                            let _ = handle.emit("close-requested", ());
                        }
                    }
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Invoice2mail");
}
