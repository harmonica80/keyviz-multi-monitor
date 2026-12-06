//! Screen drawing for macOS (and other non-Windows systems): one transparent, always-on-top
//! webview window per monitor shows an HTML canvas (`src/pages/screen-drawing.tsx`, canvas mode),
//! and the toolbar drives it through events. The Windows build uses its own native overlay and
//! never calls anything in here.
//!
//! Undo / redo are global: every finished stroke reports which canvas it is on, so the newest
//! stroke of any screen is the one that is undone.

use std::sync::{Mutex, MutexGuard};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

struct State {
    count: usize,
    session: u64,
    tool: String,
    color: String,
    width: i32,
    number_rounded: bool,
    number_label: u8,
    extra: [u8; 4],
    text_outline: Option<String>,
    forced_passthrough: bool,
    undo: Vec<usize>,
    redo: Vec<usize>,
}

static STATE: Mutex<State> = Mutex::new(State {
    count: 0,
    session: 0,
    tool: String::new(),
    color: String::new(),
    width: 0,
    number_rounded: false,
    number_label: 0,
    extra: [0; 4],
    text_outline: None,
    forced_passthrough: false,
    undo: Vec::new(),
    redo: Vec::new(),
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn label(index: usize) -> String {
    format!("drawing-canvas-{index}")
}

fn passes_clicks(state: &State) -> bool {
    state.forced_passthrough || matches!(state.tool.as_str(), "pointer" | "select" | "")
}

fn emit_command(app: &AppHandle, count: usize, payload: Value) {
    for index in 0..count {
        let _ = app.emit_to(label(index), "drawing-command", payload.clone());
    }
}

fn emit_history(app: &AppHandle) {
    let (can_undo, can_redo) = {
        let state = state();
        (!state.undo.is_empty(), !state.redo.is_empty())
    };
    let _ = app.emit_to("drawing-toolbar", "drawing-history", json!({ "canUndo": can_undo, "canRedo": can_redo }));
}

fn apply_passthrough(app: &AppHandle) {
    let (count, pass) = {
        let state = state();
        (state.count, passes_clicks(&state))
    };
    for index in 0..count {
        if let Some(window) = app.get_webview_window(&label(index)) {
            let _ = window.set_ignore_cursor_events(pass);
        }
    }
}

/// The drawing toolbar must stay above the canvases (and the snip selection above the toolbar).
#[cfg(target_os = "macos")]
pub fn set_window_level(window: &tauri::WebviewWindow, level: i64) {
    let handle = window.clone();
    let _ = window.run_on_main_thread(move || {
        use cocoa::appkit::NSWindow;
        use cocoa::base::id;
        if let Ok(pointer) = handle.ns_window() {
            unsafe {
                (pointer as id).setLevel_(level);
            }
        }
    });
}

#[cfg(not(target_os = "macos"))]
pub fn set_window_level(_window: &tauri::WebviewWindow, _level: i64) {}

pub fn raise(app: &AppHandle) {
    let count = state().count;
    for index in 0..count {
        if let Some(window) = app.get_webview_window(&label(index)) {
            let _ = window.set_always_on_top(true);
        }
    }
    if let Some(toolbar) = app.get_webview_window("drawing-toolbar") {
        let _ = toolbar.set_always_on_top(true);
        set_window_level(&toolbar, 25);
    }
}

pub fn show(app: &AppHandle, monitors: Vec<(i32, i32, i32, i32)>) {
    hide(app);
    let session = {
        let mut state = state();
        state.session = state.session.wrapping_add(1);
        state.count = monitors.len();
        state.session
    };
    let handle = app.clone();
    std::thread::spawn(move || {
        for (index, (x, y, width, height)) in monitors.into_iter().enumerate() {
            if state().session != session {
                return;
            }
            let url = format!("index.html?mode=drawing&i={index}");
            let built = WebviewWindowBuilder::new(&handle, label(index), WebviewUrl::App(url.into()))
                .title("Keyviz Drawing")
                .decorations(false)
                .resizable(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .shadow(false)
                .transparent(true)
                // macOS: the first click on an inactive window must draw, not just activate it.
                .accept_first_mouse(true)
                .visible(false)
                .build();
            match built {
                Ok(window) => {
                    for _ in 0..2 {
                        let _ = window.set_position(PhysicalPosition::new(x, y));
                        let _ = window.set_size(PhysicalSize::new(width.max(1) as u32, height.max(1) as u32));
                    }
                    let _ = window.show();
                }
                Err(error) => eprintln!("Failed to create the drawing canvas: {error}"),
            }
        }
        if state().session == session {
            apply_passthrough(&handle);
            raise(&handle);
            emit_history(&handle);
        }
    });
}

pub fn resize(app: &AppHandle, monitors: Vec<(i32, i32, i32, i32)>) {
    for (index, (x, y, width, height)) in monitors.into_iter().enumerate() {
        if let Some(window) = app.get_webview_window(&label(index)) {
            let _ = window.set_position(PhysicalPosition::new(x, y));
            let _ = window.set_size(PhysicalSize::new(width.max(1) as u32, height.max(1) as u32));
        }
    }
}

pub fn hide(app: &AppHandle) {
    let count = {
        let mut state = state();
        state.session = state.session.wrapping_add(1);
        let count = state.count;
        state.count = 0;
        state.undo.clear();
        state.redo.clear();
        count
    };
    for index in 0..count {
        if let Some(window) = app.get_webview_window(&label(index)) {
            let _ = window.close();
        }
    }
    emit_history(app);
}

pub fn set_tool(app: &AppHandle, tool: &str) {
    let count = {
        let mut state = state();
        state.tool = tool.to_string();
        state.count
    };
    apply_passthrough(app);
    emit_command(app, count, json!({ "type": "tool", "value": tool }));
}

pub fn set_click_through(app: &AppHandle, enabled: bool) {
    state().forced_passthrough = enabled;
    apply_passthrough(app);
}

pub fn set_color(app: &AppHandle, color: &str) {
    let count = {
        let mut state = state();
        state.color = color.to_string();
        state.count
    };
    emit_command(app, count, json!({ "type": "color", "value": color }));
}

pub fn set_width(app: &AppHandle, width: i32) {
    let count = {
        let mut state = state();
        state.width = width;
        state.count
    };
    emit_command(app, count, json!({ "type": "width", "value": width }));
    // Tell the toolbar too (the mouse wheel on a canvas changes the width).
    let _ = app.emit_to("drawing-toolbar", "drawing-width-changed", json!({ "width": width }));
}

/// Arrow style (0 single, 1 double, 2 dot, 3 polyline), arrow dashed, line style (bit 0 measuring,
/// bit 1 dashed), rectangle / ellipse dashed.
pub fn set_extra_styles(app: &AppHandle, arrow: u8, arrow_dash: u8, line: u8, shape_dash: u8) {
    let count = {
        let mut state = state();
        state.extra = [arrow, arrow_dash, line, shape_dash];
        state.count
    };
    emit_command(app, count, json!({ "type": "extraStyles", "values": [arrow, arrow_dash, line, shape_dash] }));
}

/// Outline color of text drawings (`None` = no outline).
pub fn set_text_outline(app: &AppHandle, color: Option<String>) {
    let count = {
        let mut state = state();
        state.text_outline = color.clone();
        state.count
    };
    emit_command(app, count, json!({ "type": "textOutline", "value": color }));
}

/// Number marker look: rounded square instead of a circle, label kind 0 digits / 1 letters / 2 roman.
pub fn set_number_style(app: &AppHandle, rounded: bool, label: u8) {
    let count = {
        let mut state = state();
        state.number_rounded = rounded;
        state.number_label = label;
        state.count
    };
    emit_command(app, count, json!({ "type": "numberStyle", "rounded": rounded, "label": label }));
}

pub fn clear(app: &AppHandle) {
    let count = {
        let mut state = state();
        state.undo.clear();
        state.redo.clear();
        state.count
    };
    emit_command(app, count, json!({ "type": "clear" }));
    emit_history(app);
}

pub fn undo(app: &AppHandle) {
    let target = {
        let mut state = state();
        let target = state.undo.pop();
        if let Some(index) = target {
            state.redo.push(index);
        }
        target
    };
    if let Some(index) = target {
        let _ = app.emit_to(label(index), "drawing-command", json!({ "type": "undo" }));
    }
    emit_history(app);
}

pub fn redo(app: &AppHandle) {
    let target = {
        let mut state = state();
        let target = state.redo.pop();
        if let Some(index) = target {
            state.undo.push(index);
        }
        target
    };
    if let Some(index) = target {
        let _ = app.emit_to(label(index), "drawing-command", json!({ "type": "redo" }));
    }
    emit_history(app);
}

/// A canvas finished a stroke / text / marker.
#[tauri::command]
pub fn mac_drawing_push(app: AppHandle, index: usize) {
    {
        let mut state = state();
        state.undo.push(index);
        state.redo.clear();
    }
    emit_history(&app);
}

/// What a freshly loaded canvas needs to start in the same state as the toolbar.
#[tauri::command]
pub fn mac_drawing_state() -> Value {
    let state = state();
    json!({
        "tool": if state.tool.is_empty() { "pen" } else { state.tool.as_str() },
        "color": state.color,
        "width": state.width,
        "numberRounded": state.number_rounded,
        "numberLabel": state.number_label,
        "extra": state.extra,
        "textOutline": state.text_outline,
    })
}
