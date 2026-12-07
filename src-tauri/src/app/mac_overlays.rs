//! Key display and cursor highlight for macOS (and other non-Windows systems): transparent,
//! click-through, always-on-top web windows. The Windows build draws both natively and never
//! calls anything in here.

use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const KEY_LABEL: &str = "key-overlay-web";
const CURSOR_LABEL: &str = "cursor-overlay-web";

static APP: OnceLock<AppHandle> = OnceLock::new();
static BUILD: Mutex<()> = Mutex::new(());
static KEY_LAST: Mutex<Option<Value>> = Mutex::new(None);
static CURSOR_LAST: Mutex<Option<Value>> = Mutex::new(None);
static CURSOR_SHOWN: Mutex<(bool, f64)> = Mutex::new((false, 0.0));
static KEY_SHOWN: Mutex<bool> = Mutex::new(false);

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

fn lock<T>(mutex: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Runs `action` on the overlay window, creating the window first when needed (off the main thread).
fn with_window(label: &'static str, mode: &'static str, action: impl FnOnce(&WebviewWindow) + Send + 'static) {
    let Some(app) = APP.get().cloned() else { return };
    if let Some(window) = app.get_webview_window(label) {
        action(&window);
        return;
    }
    std::thread::spawn(move || {
        let _guard = lock(&BUILD);
        let window = match app.get_webview_window(label) {
            Some(window) => window,
            None => {
                let built = WebviewWindowBuilder::new(&app, label, WebviewUrl::App(format!("index.html?mode={mode}").into()))
                    .title("Keyviz Overlay")
                    .decorations(false)
                    .resizable(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .shadow(false)
                    .transparent(true)
                    .focused(false)
                    .focusable(false)
                    .visible_on_all_workspaces(true)
                    .visible(false)
                    .build();
                match built {
                    Ok(window) => {
                        let _ = window.set_ignore_cursor_events(true);
                        crate::app::mac_drawing::set_window_level(&window, 1000);
                        window
                    }
                    Err(error) => {
                        eprintln!("Cannot create the overlay window {label}: {error}");
                        return;
                    }
                }
            }
        };
        action(&window);
    });
}

/// The key display: `visual` is what the settings / key store produced (see `NativeKeyVisual`).
pub fn key_update(visual: Value, position: (i32, i32), size: (u32, u32)) {
    *lock(&KEY_LAST) = Some(visual.clone());
    with_window(KEY_LABEL, "keys", move |window| {
        let _ = window.set_position(PhysicalPosition::new(position.0, position.1));
        let _ = window.set_size(PhysicalSize::new(size.0.max(1), size.1.max(1)));
        let _ = window.emit("mac-key-visual", visual);
        let mut shown = lock(&KEY_SHOWN);
        if !*shown {
            *shown = true;
            let _ = window.show();
        }
    });
}

pub fn key_hide() {
    *lock(&KEY_LAST) = None;
    let Some(app) = APP.get() else { return };
    if let Some(window) = app.get_webview_window(KEY_LABEL) {
        let _ = window.emit("mac-key-visual", json!({ "visible": false, "groups": [] }));
        *lock(&KEY_SHOWN) = false;
        let _ = window.hide();
    }
}

#[tauri::command]
pub fn mac_overlay_key_state() -> Option<Value> {
    lock(&KEY_LAST).clone()
}

/// The cursor highlight ring: `x`, `y` are the pointer position in screen points.
pub fn cursor_update(x: f64, y: f64, size: f64, color: &str, opacity: f64, thickness: f64, visible: bool) {
    let side = (size + 8.0).max(16.0);
    let style = json!({ "size": size, "color": color, "opacity": opacity, "thickness": thickness });
    let changed = lock(&CURSOR_LAST).as_ref() != Some(&style);
    if changed {
        *lock(&CURSOR_LAST) = Some(style.clone());
    }
    if !visible {
        let Some(app) = APP.get() else { return };
        if let Some(window) = app.get_webview_window(CURSOR_LABEL) {
            let mut shown = lock(&CURSOR_SHOWN);
            if shown.0 {
                shown.0 = false;
                let _ = window.hide();
            }
        }
        return;
    }
    with_window(CURSOR_LABEL, "cursor", move |window| {
        if changed {
            let _ = window.emit("mac-cursor-style", style);
        }
        let mut shown = lock(&CURSOR_SHOWN);
        if (shown.1 - side).abs() > 0.5 {
            shown.1 = side;
            let _ = window.set_size(LogicalSize::new(side, side));
        }
        let _ = window.set_position(LogicalPosition::new(x - side / 2.0, y - side / 2.0));
        if !shown.0 {
            shown.0 = true;
            let _ = window.show();
        }
    });
}

#[tauri::command]
pub fn mac_overlay_cursor_state() -> Option<Value> {
    lock(&CURSOR_LAST).clone()
}
