//! Checks GitHub for a newer version shortly after startup and then twice a day. When one
//! is found the home window offers to install it; nothing installs without the user's say.
//! Updates are signed, and the app only accepts ones that match the public key in
//! tauri.conf.json (plugins > updater > pubkey).

use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

const FIRST_CHECK: Duration = Duration::from_secs(20);
const CHECK_EVERY: Duration = Duration::from_secs(12 * 60 * 60);

static FOUND: Mutex<Option<Update>> = Mutex::new(None);

#[derive(Clone, serde::Serialize)]
pub struct UpdateStatus {
    /// The newer version on offer, if any.
    version: Option<String>,
}

fn status() -> UpdateStatus {
    let found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    UpdateStatus { version: found.as_ref().map(|u| u.version.clone()) }
}

async fn check(app: &AppHandle) -> Result<(), String> {
    let update = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    if let Some(u) = &update {
        eprintln!("[update] {} is available", u.version);
    }
    *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = update;
    let _ = app.emit("update-status", status());
    Ok(())
}

/// Start checking in the background. Development builds don't check.
pub fn start(app: &AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            if let Err(e) = tauri::async_runtime::block_on(check(&app)) {
                eprintln!("[update] check failed: {e}");
            }
            std::thread::sleep(CHECK_EVERY);
        }
    });
}

#[tauri::command]
pub fn update_status() -> UpdateStatus {
    status()
}

/// Download and run the new installer. On Windows the installer closes this app,
/// updates it and starts it again.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let update = FOUND.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("No update to install")?;
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    app.restart();
}
