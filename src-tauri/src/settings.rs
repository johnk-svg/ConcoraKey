//! Settings saved between runs, in settings.json in the app's config folder
//! (%APPDATA%\com.concora.key on Windows). Missing or unreadable values fall back to
//! defaults, so older files keep working when settings are added.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::bible::{self, Translation, TRANSLATIONS};

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    translation: String,
}

impl Default for Saved {
    fn default() -> Self {
        Self { translation: TRANSLATIONS[0].0.to_string() }
    }
}

/// Index into TRANSLATIONS of the translation in use.
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PATH: OnceLock<PathBuf> = OnceLock::new();

fn position(code: &str) -> Option<usize> {
    TRANSLATIONS.iter().position(|(c, _)| c.eq_ignore_ascii_case(code))
}

/// Read the saved settings. Called once at startup.
pub fn load(app: &AppHandle) {
    let Ok(dir) = app.path().app_config_dir() else { return };
    let path = PATH.get_or_init(|| dir.join("settings.json"));
    let saved: Saved = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    CURRENT.store(position(&saved.translation).unwrap_or(0), Ordering::SeqCst);
}

fn save() {
    let Some(path) = PATH.get() else { return };
    let saved = Saved { translation: current_code().to_string() };
    let result = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(path, serde_json::to_string_pretty(&saved).unwrap_or_default()));
    if let Err(e) = result {
        eprintln!("[settings] could not save {}: {e}", path.display());
    }
}

pub fn current_code() -> &'static str {
    TRANSLATIONS[CURRENT.load(Ordering::SeqCst).min(TRANSLATIONS.len() - 1)].0
}

pub fn current() -> &'static dyn Translation {
    bible::translation(current_code()).expect("every listed translation is bundled")
}

/// Switch translation and save it. Returns the code now in use, or None for an unknown code.
pub fn set_translation(code: &str) -> Option<&'static str> {
    let i = position(code)?;
    CURRENT.store(i, Ordering::SeqCst);
    save();
    Some(TRANSLATIONS[i].0)
}
