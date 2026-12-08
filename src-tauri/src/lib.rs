mod bible;
mod format;
mod reference;
mod search;
mod settings;
mod tray;
mod update;
mod win;

use bible::Translation;
use format::FormatOptions;

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutState};

/// Passed when Windows starts the app at sign-in, so it opens quietly in the tray.
const AUTOSTART_ARG: &str = "--autostart";

/// The global shortcut that opens the bar.
pub(crate) fn hotkey() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyB)
}

/// The window that was active when the hotkey fired (raw HWND as an integer).
static PREV_HWND: AtomicIsize = AtomicIsize::new(0);

// The panel sits inside a transparent margin so its rounded corners and shadow can show.
// These must match the `.wrap` padding in src/index.html.
const PANEL_WIDTH: f64 = 520.0;
const MARGIN_TOP: f64 = 16.0;
const MARGIN_SIDE: f64 = 32.0;
const MARGIN_BOTTOM: f64 = 48.0;
/// Input row (58px) plus the panel's 1px top and bottom borders.
const INPUT_ONLY_HEIGHT: f64 = 60.0;
/// Distance from the top of the screen to the top of the panel.
const PANEL_TOP: f64 = 90.0;

fn window_width() -> f64 {
    PANEL_WIDTH + 2.0 * MARGIN_SIDE
}

/// The bar's real CSS-to-screen pixel ratio (`devicePixelRatio`), reported by the page.
/// It can differ from the monitor scale, e.g. when Windows text size is enlarged.
static ZOOM: AtomicU64 = AtomicU64::new(0);

fn zoom(bar: &WebviewWindow) -> f64 {
    let z = f64::from_bits(ZOOM.load(Ordering::Relaxed));
    if z > 0.0 { z } else { bar.scale_factor().unwrap_or(1.0) }
}

/// Window size in screen pixels for a given panel height in CSS pixels.
fn window_size(panel_height: f64, zoom: f64) -> PhysicalSize<u32> {
    let h = panel_height.clamp(INPUT_ONLY_HEIGHT, 900.0) + MARGIN_TOP + MARGIN_BOTTOM;
    PhysicalSize::new((window_width() * zoom).round() as u32, (h * zoom).round() as u32)
}

/// Centre horizontally on the monitor under the mouse, PANEL_TOP from its top edge.
fn place_bar(app: &AppHandle, bar: &WebviewWindow) {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let z = zoom(bar);
    let size = window_size(INPUT_ONLY_HEIGHT, z);
    let _ = bar.set_size(size);
    let Some(m) = monitor else {
        let _ = bar.center();
        return;
    };
    let x = m.position().x + (m.size().width as i32 - size.width as i32) / 2;
    let y = m.position().y + ((PANEL_TOP - MARGIN_TOP) * z).round() as i32;
    let _ = bar.set_position(PhysicalPosition::new(x, y));
}

fn bar_hwnd(bar: &WebviewWindow) -> isize {
    bar.hwnd().map(|h| h.0 as isize).unwrap_or(0)
}

fn open_bar(app: &AppHandle) {
    let Some(bar) = app.get_webview_window("bar") else {
        return;
    };
    let fg = win::foreground_window();
    // Don't overwrite the target if the hotkey is pressed while the bar is already open.
    if fg != 0 && fg != bar_hwnd(&bar) {
        PREV_HWND.store(fg, Ordering::SeqCst);
        eprintln!("[hotkey] target window = {fg:#x}");
    }
    place_bar(app, &bar);
    let _ = bar.show();
    let _ = bar.set_focus();
    let _ = bar.emit("bar-opened", ());
}

/// Set once the home page has sized the window to its content.
static HOME_READY: AtomicBool = AtomicBool::new(false);
/// Someone asked to see the home window before it was ready; show it once it is.
static HOME_WANTED: AtomicBool = AtomicBool::new(false);

/// Show the home window (switch, hotkey hint, settings) and bring it to the front.
pub(crate) fn show_home(app: &AppHandle) {
    if !HOME_READY.load(Ordering::SeqCst) {
        HOME_WANTED.store(true, Ordering::SeqCst);
        return;
    }
    if let Some(home) = app.get_webview_window("home") {
        let _ = home.unminimize();
        let _ = home.show();
        let _ = home.set_focus();
    }
}

/// Size the home window to its content, which is measured in CSS pixels.
/// `dpr` can exceed the monitor scale when Windows text size is enlarged.
#[tauri::command]
fn fit_home(window: WebviewWindow, width: f64, height: f64, dpr: f64) {
    let z = if dpr.is_finite() && dpr > 0.0 { dpr } else { window.scale_factor().unwrap_or(1.0) };
    let size = PhysicalSize::new((width * z).ceil() as u32, (height * z).ceil() as u32);
    let _ = window.set_size(size);
    if !HOME_READY.swap(true, Ordering::SeqCst) {
        let _ = window.center();
        if HOME_WANTED.load(Ordering::SeqCst) {
            show_home(window.app_handle());
        }
    }
}

#[derive(serde::Serialize)]
struct HomeStatus {
    enabled: bool,
    conflict: bool,
    autostart: bool,
    version: String,
}

#[tauri::command]
fn home_status(app: AppHandle) -> HomeStatus {
    let s = tray::status();
    HomeStatus {
        enabled: s.enabled,
        conflict: s.conflict,
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        version: app.package_info().version.to_string(),
    }
}

#[tauri::command]
fn set_switch(app: AppHandle, on: bool) {
    tray::set_enabled(&app, on);
}

/// Turn "Start with Windows" on or off; returns the setting as it now stands.
#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Result<bool, String> {
    let launcher = app.autolaunch();
    let result = if on { launcher.enable() } else { launcher.disable() };
    result.map_err(|e| e.to_string())?;
    launcher.is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn cancel_bar(window: WebviewWindow) {
    let _ = window.hide();
}

/// Height of the panel's content changed; resize the window to fit it.
#[tauri::command]
fn fit_bar(window: WebviewWindow, panel_height: f64, dpr: f64, seq: u64) {
    static LATEST: Mutex<u64> = Mutex::new(0);
    // Hold the lock while resizing so an older request can't land after a newer one.
    let mut latest = LATEST.lock().unwrap_or_else(|e| e.into_inner());
    if seq < *latest {
        return;
    }
    *latest = seq;
    let z = if dpr.is_finite() && dpr > 0.0 { dpr } else { zoom(&window) };
    ZOOM.store(z.to_bits(), Ordering::Relaxed);
    let _ = window.set_size(window_size(panel_height, z));
}

#[derive(serde::Serialize)]
struct TranslationRow {
    code: &'static str,
    name: &'static str,
}

#[derive(serde::Serialize)]
struct Translations {
    list: Vec<TranslationRow>,
    current: &'static str,
}

#[tauri::command]
fn translations() -> Translations {
    Translations {
        list: bible::TRANSLATIONS.iter().map(|&(code, name)| TranslationRow { code, name }).collect(),
        current: settings::current_code(),
    }
}

/// Switch and save the translation, and tell both windows.
#[tauri::command]
fn set_translation(app: AppHandle, code: String) -> Result<&'static str, String> {
    let code = settings::set_translation(&code).ok_or_else(|| format!("Unknown translation {code}"))?;
    let _ = app.emit("translation-changed", code);
    // Build its search index now, so searching straight after switching is instant.
    std::thread::spawn(|| {
        search::index(settings::current());
    });
    Ok(code)
}

/// A reference may end with a translation code to use just this once: "jn 3:16 web".
/// Only after a chapter number, so a search like "spider's web" is left alone.
fn split_translation(query: &str) -> (&str, Option<&'static dyn Translation>) {
    let trimmed = query.trim_end();
    if let Some((rest, last)) = trimmed.rsplit_once(char::is_whitespace) {
        if let Some(t) = bible::translation(last) {
            let (_, numbers) = reference::split_book(rest.trim());
            if !rest.trim_start().starts_with('?') && !numbers.trim().is_empty() {
                return (rest, Some(t));
            }
        }
    }
    (query, None)
}

/// The translation and passage format to use for this text, and the text without any code.
fn settings_for(query: &str) -> (&str, &'static dyn Translation, FormatOptions) {
    let (rest, typed) = split_translation(query);
    (rest, typed.unwrap_or_else(settings::current), FormatOptions::default())
}

/// For a passage made only of verses this translation leaves out, e.g. Acts 8:37 in the BSB.
fn left_out(p: &reference::Passage, t: &dyn Translation) -> String {
    format!("The {} leaves out {} (it isn't in the oldest manuscripts)", t.code(), reference::display(p, t))
}

#[derive(serde::Serialize)]
struct BookRow {
    name: &'static str,
    chapters: usize,
}

/// What the bar shows under the input for the current text.
#[derive(serde::Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Lookup {
    Empty,
    Suggest { books: Vec<BookRow>, active: usize },
    Preview { reference: String, text: String, translation: &'static str },
    /// Verses found from remembered wording.
    Results { hits: Vec<search::Hit>, active: usize },
    Error { message: String },
}

/// Search verse text; `partial` means the last word may still be half-typed.
fn search_lookup(words: &str, partial: bool, t: &'static dyn Translation) -> Lookup {
    if words.trim().is_empty() {
        return Lookup::Empty;
    }
    let hits = search::search(words, partial, t);
    if hits.is_empty() {
        Lookup::Error { message: "No verses match those words".into() }
    } else {
        Lookup::Results { hits, active: 0 }
    }
}

/// Longest preview text sent to the bar; whole chapters are cut short with an ellipsis.
const PREVIEW_CHARS: usize = 1500;

#[tauri::command]
fn lookup(query: String) -> Lookup {
    let (query, t, _) = settings_for(&query);
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Lookup::Empty;
    }
    let partial = !query.ends_with(char::is_whitespace);

    // A leading "?" always searches verse text, e.g. "?job" for the word rather than the book.
    if let Some(words) = q.strip_prefix('?') {
        return search_lookup(words, partial, t);
    }

    // No chapter typed yet: suggest books.
    let (book_part, rest) = reference::split_book(&q);
    if rest.trim().is_empty() {
        let (found, active) = reference::suggest(book_part);
        if !found.is_empty() {
            let books = found
                .into_iter()
                .map(|i| BookRow { name: bible::BOOKS[i].name, chapters: t.chapter_count(i) })
                .collect();
            return Lookup::Suggest { books, active };
        }
        // Not a book and no numbers: treat it as words from a verse.
        return search_lookup(&q, partial, t);
    }

    match reference::parse(&q, t) {
        Ok(p) => {
            let verses = reference::verses_of(&p, t);
            if verses.is_empty() {
                return Lookup::Error { message: left_out(&p, t) };
            }
            let mut text = verses.iter().map(|v| v.2).collect::<Vec<_>>().join(" ");
            if let Some((cut, _)) = text.char_indices().nth(PREVIEW_CHARS) {
                text.truncate(cut);
                text.push('…');
            }
            let mut reference = reference::display(&p, t);
            if verses.len() > 1 {
                reference = format!("{reference} · {} verses", verses.len());
            }
            Lookup::Preview { reference, text, translation: t.code() }
        }
        Err(message) => {
            // Numbers after several words that aren't a book are probably part of a
            // phrase ("70 times 7"); a single bad word is more likely a mistyped book.
            if book_part.split_whitespace().count() >= 2 && reference::resolve_book(book_part).is_err() {
                if let found @ Lookup::Results { .. } = search_lookup(&q, partial, t) {
                    return found;
                }
            }
            Lookup::Error { message }
        }
    }
}

#[tauri::command]
async fn insert_passage(window: WebviewWindow, query: String) -> Result<(), String> {
    // Resolve first so a bad reference keeps the bar open with an error.
    let (query, t, opts) = settings_for(&query);
    let p = reference::parse(query, t)?;
    if reference::verses_of(&p, t).is_empty() {
        return Err(left_out(&p, t));
    }
    let text = format::format(&p, t, &opts);

    let prev = PREV_HWND.load(Ordering::SeqCst);
    let owner = bar_hwnd(&window);

    // Hand focus back while we still own the foreground; Windows is stricter once we're hidden.
    win::focus_window(prev);
    let _ = window.hide();

    if prev == 0 {
        return Ok(());
    }

    let result = tauri::async_runtime::spawn_blocking(move || win::paste_text(prev, owner, &text))
        .await
        .map_err(|e| e.to_string())?;
    if let Err(e) = &result {
        eprintln!("[paste] failed: {e}");
    }
    result
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be first: launching again (e.g. from the desktop shortcut) just reopens the home window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_home(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART_ARG])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if shortcut == &hotkey() && event.state() == ShortcutState::Pressed {
                        open_bar(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            settings::load(app.handle());
            tray::create(app.handle())?;
            tray::set_enabled(app.handle(), true);
            // Opened by the user: show the home window so they can see it's running.
            // Started by Windows at sign-in: stay quietly in the tray.
            if !std::env::args().any(|a| a == AUTOSTART_ARG) {
                show_home(app.handle());
            }
            // Parse the chosen Bible now so the first lookup is instant.
            std::thread::spawn(|| {
                search::index(settings::current());
            });
            update::start(app.handle());
            eprintln!("[ready] press Ctrl+Alt+B in any app; the home window switch pauses it");
            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            // Clicking away from the bar closes it without pasting.
            ("bar", WindowEvent::Focused(false)) => {
                let _ = window.hide();
            }
            // Closing the home window hides it; the app keeps running in the tray.
            ("home", WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                let _ = window.hide();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            insert_passage,
            lookup,
            fit_bar,
            cancel_bar,
            home_status,
            fit_home,
            set_switch,
            set_autostart,
            quit_app,
            translations,
            set_translation,
            update::update_status,
            update::install_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(q: &str) -> &'static str {
        match lookup(q.into()) {
            Lookup::Empty => "empty",
            Lookup::Suggest { .. } => "suggest",
            Lookup::Preview { .. } => "preview",
            Lookup::Results { .. } => "results",
            Lookup::Error { .. } => "error",
        }
    }

    #[test]
    fn routes_input() {
        assert_eq!(kind("jn 3:16"), "preview");
        assert_eq!(kind("jo"), "suggest");
        assert_eq!(kind("job"), "suggest");
        assert_eq!(kind("?job"), "results");
        assert_eq!(kind("the lord is my shepherd"), "results");
        assert_eq!(kind("jesus wept"), "results");
        assert_eq!(kind("jn 22"), "error");
        assert_eq!(kind("jhon 3:16"), "error"); // mistyped book, not a phrase
        assert_eq!(kind("?"), "empty");
    }

    #[test]
    fn typed_translation_code() {
        let code = |q: &str| match lookup(q.into()) {
            Lookup::Preview { translation, .. } => translation,
            _ => "not a preview",
        };
        assert_eq!(code("jn 3:16 web"), "WEB");
        assert_eq!(code("jn 3:16 BSB"), "BSB");
        assert_eq!(code("ps 23 kjv"), "KJV");
        // Not after a reference: a word to search for, or a book name being typed.
        assert_eq!(kind("spider web"), "results");
        assert_eq!(kind("?spider web"), "results");
        assert_eq!(kind("web"), "results");
    }

    #[test]
    fn left_out_verses_explain_themselves() {
        match lookup("acts 8:37 bsb".into()) {
            Lookup::Error { message } => assert!(message.starts_with("The BSB leaves out Acts 8:37"), "{message}"),
            _ => panic!("expected an explanation"),
        }
        assert_eq!(kind("acts 8:37 kjv"), "preview");
        assert_eq!(kind("acts 8:36-38 bsb"), "preview");
    }
}
