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
    extra: [u8; 6],
    text_outline: Option<String>,
    rects: Vec<(i32, i32, i32, i32)>,
    radial_tools: Vec<String>,
    radial_right_click: bool,
    radial_style: String,
    radial_colors: Vec<String>,
    radial_open: Option<usize>,
    radial_pending: Option<(usize, f64, f64, std::time::Instant)>,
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
    extra: [0; 6],
    text_outline: None,
    rects: Vec::new(),
    radial_tools: Vec::new(),
    radial_right_click: true,
    radial_style: String::new(),
    radial_colors: Vec::new(),
    radial_open: None,
    radial_pending: None,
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
    let radial = state().radial_open;
    for index in 0..count {
        if let Some(window) = app.get_webview_window(&label(index)) {
            // The canvas that shows the circular menu must receive the mouse.
            let _ = window.set_ignore_cursor_events(pass && radial != Some(index));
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
        state.rects = monitors.clone();
        state.radial_open = None;
        state.radial_pending = None;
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
    // Keep the toolbar's highlighted color in step (the circular menu changes it too).
    let _ = app.emit_to("drawing-toolbar", "drawing-color-changed", color);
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
/// bit 1 dashed), ruler unit (0 mm, 1 cm, 2 inch), rectangle / ellipse dashed, ruler fill.
pub fn set_extra_styles(app: &AppHandle, values: [u8; 6]) {
    let count = {
        let mut state = state();
        state.extra = values;
        state.count
    };
    emit_command(app, count, json!({ "type": "extraStyles", "values": values }));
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
        "radial": {
            "tools": state.radial_tools,
            "rightClick": state.radial_right_click,
            "style": if state.radial_style.is_empty() { "pearl" } else { state.radial_style.as_str() },
            "colors": state.radial_colors,
        },
    })
}

/// Settings: circular menu content and behaviour.
pub fn configure_radial(app: &AppHandle, tools: Vec<String>, right_click: bool, style: String, colors: Vec<String>) {
    let count = {
        let mut state = state();
        state.radial_tools = tools.clone();
        state.radial_right_click = right_click;
        state.radial_style = style.clone();
        state.radial_colors = colors.clone();
        state.count
    };
    emit_command(
        app,
        count,
        json!({ "type": "radialConfig", "tools": tools, "rightClick": right_click, "style": style, "colors": colors }),
    );
}

/// Opens the circular menu on the screen under the mouse pointer.
pub fn open_radial(app: &AppHandle) {
    let Ok(cursor) = app.cursor_position() else { return };
    let (index, x, y) = {
        let state = state();
        let monitors = app.available_monitors().unwrap_or_default();
        let found = state.rects.iter().enumerate().find(|(_, (rx, ry, rw, rh))| {
            cursor.x >= f64::from(*rx) && cursor.x < f64::from(rx + rw) && cursor.y >= f64::from(*ry) && cursor.y < f64::from(ry + rh)
        });
        let Some((index, (rx, ry, _, _))) = found else { return };
        let scale = monitors
            .iter()
            .find(|m| m.position().x == *rx && m.position().y == *ry)
            .map_or(1.0, |m| m.scale_factor());
        (index, (cursor.x - f64::from(*rx)) / scale, (cursor.y - f64::from(*ry)) / scale)
    };
    {
        let mut state = state();
        state.radial_open = Some(index);
        state.radial_pending = Some((index, x, y, std::time::Instant::now()));
    }
    apply_passthrough(app);
    let _ = app.emit_to(label(index), "drawing-command", json!({ "type": "radialOpen", "x": x, "y": y }));
}

pub fn close_radial(app: &AppHandle) {
    let count = {
        let mut state = state();
        state.radial_open = None;
        state.radial_pending = None;
        state.count
    };
    apply_passthrough(app);
    emit_command(app, count, json!({ "type": "radialClose" }));
}

/// A canvas dismissed its circular menu.
#[tauri::command]
pub fn mac_drawing_radial_closed(app: AppHandle) {
    {
        let mut state = state();
        state.radial_open = None;
        state.radial_pending = None;
    }
    apply_passthrough(&app);
}

/// A freshly loaded canvas asks whether the menu should already be open on it.
#[tauri::command]
pub fn mac_drawing_radial_pending(index: usize) -> Option<(f64, f64)> {
    let state = state();
    match state.radial_pending {
        Some((pending, x, y, at)) if pending == index && at.elapsed().as_secs_f64() < 3.0 => Some((x, y)),
        _ => None,
    }
}

/// Saves the screen (drawings included, toolbar hidden for the moment) as `YYYYMMDD-NN.png`.
/// `kind` "json" is not supported on macOS yet.
pub fn export_screen(app: &AppHandle, kind: &str, dir: Option<String>, all: bool) -> Result<crate::app::export_io::ExportResult, String> {
    if kind != "png" {
        return Err("Saving as JSON is not available on macOS yet".into());
    }
    #[cfg(target_os = "macos")]
    {
        use crate::app::export_io;
        let monitors = app.available_monitors().map_err(|e| e.to_string())?;
        let toolbar = app.get_webview_window("drawing-toolbar");
        // The toolbar's own screen (or the primary one); all screens when asked.
        let anchor = toolbar
            .as_ref()
            .and_then(|window| window.outer_position().ok())
            .and_then(|p| {
                monitors.iter().position(|m| {
                    p.x >= m.position().x && p.x < m.position().x + m.size().width as i32
                        && p.y >= m.position().y && p.y < m.position().y + m.size().height as i32
                })
            })
            .unwrap_or(0);
        let chosen: Vec<usize> = if all { (0..monitors.len()).collect() } else { vec![anchor.min(monitors.len().saturating_sub(1))] };
        if let Some(window) = &toolbar {
            let _ = window.hide();
            std::thread::sleep(std::time::Duration::from_millis(180));
        }
        let mut paths = Vec::new();
        let mut failure = None;
        for index in chosen {
            let monitor = &monitors[index];
            let result = crate::app::snip::capture_png_mac(
                monitor.position().x, monitor.position().y, monitor.size().width, monitor.size().height,
                monitor.scale_factor().max(1.0), 1000 + index,
            )
            .and_then(|png| {
                let directory = export_io::export_directory(app, dir.as_deref());
                export_io::write_numbered(&directory, &crate::app::native_drawing::snip_date(), "png", &png)
            });
            match result {
                Ok(path) => paths.push(path.to_string_lossy().into_owned()),
                Err(error) => failure = Some(error),
            }
        }
        if let Some(window) = &toolbar {
            let _ = window.show();
            raise(app);
        }
        if let Some(error) = failure {
            if paths.is_empty() {
                return Err(error);
            }
        }
        let first = paths.first().cloned().ok_or("Nothing was saved")?;
        Ok(crate::app::export_io::ExportResult { path: first, paths, closed: false })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, dir, all);
        Err("Saving is available on macOS and Windows only".into())
    }
}

/// The full-resolution picture of one screen (for the mosaic tool), as PNG bytes.
#[tauri::command]
pub fn mac_drawing_capture_screen(app: AppHandle, index: usize) -> Result<tauri::ipc::Response, String> {
    #[cfg(target_os = "macos")]
    {
        let rect = state().rects.get(index).copied().ok_or("This screen is not available")?;
        let scale = app
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .find(|m| m.position().x == rect.0 && m.position().y == rect.1)
            .map_or(1.0, |m| m.scale_factor().max(1.0));
        let png = crate::app::snip::capture_png_mac(rect.0, rect.1, rect.2.max(1) as u32, rect.3.max(1) as u32, scale, 2000 + index)?;
        Ok(tauri::ipc::Response::new(png))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, index);
        Err("Screen capture is available on macOS only".into())
    }
}
