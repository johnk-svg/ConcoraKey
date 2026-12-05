//! Tray icon showing the ConcoraKey logo. Left-click opens the home window; right-click has Open and Quit.
//! The on/off switch lives in the home window. "Off" pauses the app: the hotkey is released
//! for other apps, but the app keeps running.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

const TRAY_ID: &str = "main";
static ENABLED: AtomicBool = AtomicBool::new(false);
/// True when the last attempt to turn on failed because another app holds the hotkey.
static CONFLICT: AtomicBool = AtomicBool::new(false);

/// Whether the hotkey is on, and whether turning it on last failed.
pub fn status() -> SwitchState {
    SwitchState { enabled: ENABLED.load(Ordering::SeqCst), conflict: CONFLICT.load(Ordering::SeqCst) }
}

/// Sent to the home window whenever the switch changes.
#[derive(Clone, serde::Serialize)]
pub struct SwitchState {
    pub enabled: bool,
    pub conflict: bool,
}

/// The logo at the size Windows draws tray icons for this display: 16px at 100% scaling,
/// 24px at 150%, 32px above. The 16 and 24 are hand-drawn so they stay sharp.
fn tray_icon(app: &AppHandle) -> Image<'static> {
    let scale = app.primary_monitor().ok().flatten().map_or(1.0, |m| m.scale_factor());
    if scale <= 1.0 {
        tauri::include_image!("icons/concora-key-icon-16.png")
    } else if scale <= 1.5 {
        tauri::include_image!("icons/concora-key-icon-24.png")
    } else {
        tauri::include_image!("icons/32x32.png")
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open ConcoraKey", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit ConcoraKey", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &PredefinedMenuItem::separator(app)?, &quit])?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(tray_icon(app))
        .tooltip("ConcoraKey")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::show_home(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => crate::show_home(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Turn the hotkey on or off, then tell the home window and update the tray tooltip.
pub fn set_enabled(app: &AppHandle, on: bool) {
    let shortcuts = app.global_shortcut();
    let hotkey = crate::hotkey();
    let mut note = "";
    let now_on = if on {
        match shortcuts.register(hotkey) {
            Ok(()) => true,
            Err(e) => {
                // Usually another app grabbed Ctrl+Alt+B while we were paused.
                eprintln!("[toggle] could not register hotkey: {e}");
                note = "\nCtrl+Alt+B is in use by another app";
                false
            }
        }
    } else {
        let _ = shortcuts.unregister(hotkey);
        if let Some(bar) = app.get_webview_window("bar") {
            let _ = bar.hide();
        }
        false
    };
    ENABLED.store(now_on, Ordering::SeqCst);
    CONFLICT.store(on && !now_on, Ordering::SeqCst);
    let _ = app.emit("switch-changed", status());
    eprintln!("[toggle] {}", if now_on { "on" } else { "paused" });

    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let tip = if now_on {
            "ConcoraKey: on (Ctrl+Alt+B)".to_string()
        } else {
            format!("ConcoraKey: paused{note}")
        };
        let _ = tray.set_tooltip(Some(tip));
    }
}
