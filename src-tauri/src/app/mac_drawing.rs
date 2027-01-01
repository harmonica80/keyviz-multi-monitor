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
    /// Canvas holding the selected objects, and how many there are.
    selected: (usize, usize),
    /// An opened JSON file: its canvas and path (saving overwrites it and closes it).
    opened: Option<(usize, String)>,
    loaded_image: Option<Vec<u8>>,
    /// Canvas that shows the screen magnifier.
    zoom: Option<usize>,
    /// Local magnifier shape: 0 whole screen, 1 circle, 2 rounded rectangle.
    zoom_lens: u8,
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
    selected: (0, 0),
    opened: None,
    loaded_image: None,
    zoom: None,
    zoom_lens: 0,
});

static COLLECTED: Mutex<Vec<Option<String>>> = Mutex::new(Vec::new());

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn label(index: usize) -> String {
    format!("drawing-canvas-{index}")
}

fn passes_clicks(state: &State) -> bool {
    if state.zoom.is_some() && state.zoom_lens == 0 {
        return false;
    }
    state.forced_passthrough || matches!(state.tool.as_str(), "pointer" | "")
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
    let _ = app.emit("drawing-history", json!({ "canUndo": can_undo, "canRedo": can_redo }));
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

/// A canvas has its text editor open: number keys and T are text there, not tool hotkeys.
static EDITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
pub fn mac_drawing_set_editing(editing: bool) {
    if EDITING.swap(editing, std::sync::atomic::Ordering::Relaxed) && !editing {
        keep_escape();
    }
}

/// When the text editor or the circular menu last closed: the Esc that closed it must not also end the drawing mode
/// (the page and the global key listener see the same key press, in either order).
static ESCAPE_USED: Mutex<Option<std::time::Instant>> = Mutex::new(None);

fn keep_escape() {
    if let Ok(mut used) = ESCAPE_USED.lock() {
        *used = Some(std::time::Instant::now());
    }
}

/// Esc belongs to something open on top of the drawing (screenshot selection, text editor, circular menu).
pub fn consumes_close() -> bool {
    crate::app::snip::snip_active()
        || EDITING.load(std::sync::atomic::Ordering::Relaxed)
        || state().radial_open.is_some()
        || ESCAPE_USED
            .lock()
            .is_ok_and(|used| used.is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(500)))
}

pub fn hotkey_allowed() -> bool {
    !EDITING.load(std::sync::atomic::Ordering::Relaxed) && !crate::app::snip::snip_active()
}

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
    mac_drawing_set_editing(false);
    hide(app);
    let session = {
        let mut state = state();
        state.session = state.session.wrapping_add(1);
        state.count = monitors.len();
        state.rects = monitors.clone();
        if state.radial_open.take().is_some() {
            keep_escape();
        }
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
        state.zoom = None;
        state.opened = None;
        state.selected = (0, 0);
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
    // The magnifier works on a snapshot, so going back to the mouse pointer leaves it.
    if tool == "pointer" && state().zoom.is_some() && state().zoom_lens == 0 {
        set_zoom(app, Some(false));
    }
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
        state.selected = (0, 0);
        state.count
    };
    emit_command(app, count, json!({ "type": "clear" }));
    let _ = app.emit_to("drawing-toolbar", "drawing-selection-changed", json!({ "count": 0, "grouped": false }));
    emit_history(app);
}

static LAST_DELETE: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// The Delete key from a web page (the keyboard hook may report the same press).
#[tauri::command]
pub fn mac_drawing_delete(app: AppHandle) {
    if state().count > 0 {
        delete_selection_or_clear(&app);
    }
}

/// Delete key: removes the selected objects, or clears the screen when nothing is selected.
pub fn delete_selection_or_clear(app: &AppHandle) {
    {
        // One key press can arrive from the keyboard hook and from the web page.
        let mut last = LAST_DELETE.lock().unwrap_or_else(|p| p.into_inner());
        if last.is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(300)) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    let (index, count) = state().selected;
    if count > 0 {
        let _ = app.emit_to(label(index), "drawing-command", json!({ "type": "deleteSelection" }));
    } else {
        clear(app);
    }
}

/// A canvas reports its selection (count and the color they share).
#[tauri::command]
pub fn mac_drawing_selection(app: AppHandle, index: usize, count: usize, color: Option<String>) {
    let previous = {
        let mut state = state();
        let previous = state.selected;
        if count > 0 {
            state.selected = (index, count);
        } else if previous.0 == index {
            state.selected = (0, 0);
        }
        previous
    };
    // Only one screen holds a selection at a time.
    if count > 0 && previous.1 > 0 && previous.0 != index {
        let _ = app.emit_to(label(previous.0), "drawing-command", json!({ "type": "deselect" }));
    }
    let _ = app.emit_to("drawing-toolbar", "drawing-selection-changed", json!({ "count": count, "grouped": false, "color": color }));
}

/// A canvas answers a `collect` request with its drawings (and frozen picture, when it has one).
#[tauri::command]
pub fn mac_drawing_collect_result(index: usize, data: String) {
    let mut collected = COLLECTED.lock().unwrap_or_else(|p| p.into_inner());
    if collected.len() <= index {
        collected.resize(index + 1, None);
    }
    collected[index] = Some(data);
}

/// The picture of an opened JSON file, as PNG bytes.
#[tauri::command]
pub fn mac_drawing_loaded_image() -> Result<tauri::ipc::Response, String> {
    state().loaded_image.clone().map(tauri::ipc::Response::new).ok_or_else(|| "No picture is loaded".to_string())
}

fn collect_canvas(app: &AppHandle, index: usize) -> Result<Value, String> {
    {
        let mut collected = COLLECTED.lock().unwrap_or_else(|p| p.into_inner());
        if collected.len() <= index {
            collected.resize(index + 1, None);
        }
        collected[index] = None;
    }
    app.emit_to(label(index), "drawing-command", json!({ "type": "collect" })).map_err(|e| e.to_string())?;
    for _ in 0..250 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        let taken = COLLECTED.lock().unwrap_or_else(|p| p.into_inner()).get_mut(index).and_then(Option::take);
        if let Some(text) = taken {
            return serde_json::from_str(&text).map_err(|e| e.to_string());
        }
    }
    Err("The drawing screen did not respond".into())
}

/// The canvas on the toolbar's screen (or the first one).
fn toolbar_canvas(app: &AppHandle) -> usize {
    let rects = state().rects.clone();
    app.get_webview_window("drawing-toolbar")
        .and_then(|window| window.outer_position().ok())
        .and_then(|p| rects.iter().position(|r| p.x >= r.0 && p.x < r.0 + r.2 && p.y >= r.1 && p.y < r.1 + r.3))
        .unwrap_or(0)
}

/// Opens a JSON saved from the drawing screen: its picture and drawings come back on one canvas.
pub fn open_json(app: &AppHandle, path: &str) -> Result<String, String> {
    use crate::app::export_io;
    let text = std::fs::read_to_string(path).map_err(|e| format!("Cannot read file: {e}"))?;
    let document: Value = serde_json::from_str(&text).map_err(|e| format!("Invalid JSON: {e}"))?;
    if document["format"].as_str() != Some(export_io::JSON_FORMAT) {
        return Err("This is not a Keyviz drawing file".into());
    }
    // A pinned snip (a picture of a region) opens as a pinned note.
    if document["canvasDrawings"].is_null() && document["image"]["region"].is_object() {
        #[cfg(target_os = "macos")]
        return crate::app::snip::open_json_as_note(app, path);
        #[cfg(not(target_os = "macos"))]
        return Err("Opening is available on macOS and Windows only".into());
    }
    let image = match document["image"]["data"].as_str() {
        Some(data) => Some(export_io::base64_to_bytes(data)?),
        None => None,
    };
    // Files saved by Windows or the browser extension only carry the shared `drawings` list.
    let mut drawings = document["canvasDrawings"].as_array().cloned().unwrap_or_default();
    if drawings.is_empty() {
        let shared = document["drawings"].as_array().cloned().unwrap_or_default();
        drawings = crate::app::json_convert::shared_to_mac(&shared, 1.0, 1.0);
    }
    if image.is_none() && drawings.is_empty() {
        return Err("The file contains no drawings or image".into());
    }
    let count = state().count;
    if count == 0 {
        return Err("Open the drawing mode before opening a file".into());
    }
    let index = toolbar_canvas(app).min(count - 1);
    {
        let mut state = state();
        state.undo.clear();
        state.redo.clear();
        state.selected = (0, 0);
        state.loaded_image = image.clone();
        state.opened = Some((index, path.to_string()));
    }
    emit_command(app, count, json!({ "type": "clear" }));
    let (width, height) = (
        document["monitor"]["width"].as_f64().unwrap_or(0.0),
        document["monitor"]["height"].as_f64().unwrap_or(0.0),
    );
    let _ = app.emit_to(label(index), "drawing-command", json!({
        "type": "loadJson", "hasImage": image.is_some(), "width": width, "height": height, "drawings": drawings,
    }));
    emit_history(app);
    Ok(std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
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

/// In pointer mode with a drawing session open (and no menu / magnifier): Option + click may open the menu.
pub fn pointer_radial_ready() -> bool {
    let state = state();
    state.count > 0 && state.radial_open.is_none() && state.zoom.is_none() && matches!(state.tool.as_str(), "pointer" | "")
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
        if state.radial_open.take().is_some() {
            keep_escape();
        }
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
        if state.radial_open.take().is_some() {
            keep_escape();
        }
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
/// `kind` "json" writes the clean screen picture plus the drawings (restorable with Open).
pub fn export_screen(app: &AppHandle, kind: &str, dir: Option<String>, all: bool) -> Result<crate::app::export_io::ExportResult, String> {
    if kind == "json" {
        return export_json(app, dir, all);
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
pub async fn mac_drawing_capture_screen(app: AppHandle, index: usize, hide_toolbar: Option<bool>) -> Result<tauri::ipc::Response, String> {
    #[cfg(target_os = "macos")]
    {
        // The magnifier's snapshot must not contain the toolbar (it would freeze into the picture).
        let toolbar = if hide_toolbar.unwrap_or(false) { app.get_webview_window("drawing-toolbar") } else { None };
        if let Some(window) = &toolbar {
            let _ = window.hide();
            tokio_sleep(180).await;
        }
        let result = capture_screen_inner(&app, index);
        if let Some(window) = &toolbar {
            let _ = window.show();
            raise(&app);
        }
        result
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, index, hide_toolbar);
        Err("Screen capture is available on macOS only".into())
    }
}

#[cfg(target_os = "macos")]
async fn tokio_sleep(ms: u64) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(std::time::Duration::from_millis(ms))).await;
}

#[cfg(target_os = "macos")]
fn capture_screen_inner(app: &AppHandle, index: usize) -> Result<tauri::ipc::Response, String> {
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
}

#[cfg(target_os = "macos")]
fn export_json(app: &AppHandle, dir: Option<String>, all: bool) -> Result<crate::app::export_io::ExportResult, String> {
    use crate::app::export_io;
    let (rects, opened, count) = {
        let state = state();
        (state.rects.clone(), state.opened.clone(), state.count)
    };
    if count == 0 {
        return Err("Open the drawing mode before saving".into());
    }
    let targets: Vec<usize> = match &opened {
        Some((index, _)) => vec![*index],
        None if all => (0..count).collect(),
        None => vec![toolbar_canvas(app).min(count - 1)],
    };
    // Ask every canvas for its drawings first; those without a frozen picture need a clean screenshot.
    let mut collected = Vec::new();
    for index in &targets {
        collected.push(collect_canvas(app, *index)?);
    }
    let needs_capture = collected.iter().any(|c| c["background"].as_str().is_none());
    let mut shots: Vec<Option<Vec<u8>>> = vec![None; targets.len()];
    if needs_capture {
        // Hide the toolbar and canvases for a moment so the picture shows the desktop only.
        let hidden: Vec<tauri::WebviewWindow> = std::iter::once("drawing-toolbar".to_string())
            .chain((0..count).map(label))
            .filter_map(|name| app.get_webview_window(&name))
            .collect();
        for window in &hidden {
            let _ = window.hide();
        }
        std::thread::sleep(std::time::Duration::from_millis(220));
        for (slot, index) in targets.iter().enumerate() {
            if collected[slot]["background"].as_str().is_some() {
                continue;
            }
            let rect = rects.get(*index).copied().ok_or("This screen is not available")?;
            let scale = app
                .available_monitors()
                .unwrap_or_default()
                .iter()
                .find(|m| m.position().x == rect.0 && m.position().y == rect.1)
                .map_or(1.0, |m| m.scale_factor().max(1.0));
            shots[slot] = Some(crate::app::snip::capture_png_mac(rect.0, rect.1, rect.2.max(1) as u32, rect.3.max(1) as u32, scale, 3000 + index)?);
        }
        for window in &hidden {
            let _ = window.show();
        }
        raise(app);
    }
    let directory = export_io::export_directory(app, dir.as_deref());
    let mut paths = Vec::new();
    let mut closed = false;
    for (slot, index) in targets.iter().enumerate() {
        let picture = match collected[slot]["background"].as_str() {
            Some(data) => data.to_string(),
            None => export_io::png_to_base64(shots[slot].as_deref().ok_or("No screen picture")?),
        };
        let document = json!({
            "format": export_io::JSON_FORMAT,
            "version": export_io::JSON_VERSION,
            "monitor": { "width": collected[slot]["width"], "height": collected[slot]["height"] },
            "image": { "format": "png", "data": picture },
            // `drawings` is the list Windows and the browser extension read; `canvasDrawings` is the
            // lossless Mac copy that Mac prefers when reopening.
            "drawings": crate::app::json_convert::mac_to_shared(collected[slot]["drawings"].as_array().map(Vec::as_slice).unwrap_or(&[])),
            "canvasDrawings": collected[slot]["drawings"],
        });
        let bytes = serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())?;
        let written = match &opened {
            Some((_, original)) => {
                std::fs::write(original, &bytes).map_err(|e| format!("Cannot write {original}: {e}"))?;
                closed = true;
                std::path::PathBuf::from(original)
            }
            None => export_io::write_numbered(&directory, &crate::app::native_drawing::snip_date(), "json", &bytes)?,
        };
        paths.push(written.to_string_lossy().into_owned());
        let _ = index;
    }
    if closed {
        {
            let mut state = state();
            state.opened = None;
            state.loaded_image = None;
            state.undo.clear();
            state.redo.clear();
            state.selected = (0, 0);
        }
        emit_command(app, count, json!({ "type": "closeOpened" }));
        let _ = app.emit_to("drawing-toolbar", "drawing-selection-changed", json!({ "count": 0, "grouped": false }));
        emit_history(app);
    }
    let first = paths.first().cloned().ok_or("Nothing was saved")?;
    Ok(export_io::ExportResult { path: first, paths, closed })
}

#[cfg(not(target_os = "macos"))]
fn export_json(_app: &AppHandle, _dir: Option<String>, _all: bool) -> Result<crate::app::export_io::ExportResult, String> {
    Err("Saving is available on macOS and Windows only".into())
}

pub fn zoom_active() -> bool {
    state().zoom.is_some()
}

/// Settings: magnifier shape (0 whole screen, 1 circle lens, 2 rounded-rectangle lens).
pub fn set_zoom_lens(shape: u8) {
    state().zoom_lens = shape.min(2);
}

/// Screen magnifier on the toolbar's screen: `None` toggles.
pub fn set_zoom(app: &AppHandle, enable: Option<bool>) {
    let current = state().zoom;
    let want = enable.unwrap_or(current.is_none());
    if want == current.is_some() {
        return;
    }
    if want {
        let count = state().count;
        if count == 0 {
            return;
        }
        let index = toolbar_canvas(app).min(count - 1);
        let lens = state().zoom_lens;
        // The pointer cannot work through a full-screen snapshot: switch to the pen so the zoom can be drawn on.
        if lens == 0 && matches!(state().tool.as_str(), "pointer" | "") {
            set_tool(app, "pen");
            let _ = app.emit("drawing-tool-changed", json!({ "tool": "pen" }));
        }
        state().zoom = Some(index);
        spawn_zoom_pointer(app.clone(), index);
        apply_passthrough(app);
        let shape = match lens { 1 => json!("circle"), 2 => json!("rounded"), _ => Value::Null };
        let _ = app.emit_to(label(index), "drawing-command", json!({ "type": "zoom", "enabled": true, "lens": shape }));
    } else {
        let index = current.unwrap_or(0);
        state().zoom = None;
        apply_passthrough(app);
        let shape = match state().zoom_lens { 1 => json!("circle"), 2 => json!("rounded"), _ => Value::Null };
        let _ = app.emit_to(label(index), "drawing-command", json!({ "type": "zoom", "enabled": false, "lens": shape }));
    }
    let _ = app.emit_to("drawing-toolbar", "drawing-zoom-changed", want);
}

/// While zoomed, reports the real mouse position to the canvas (it stops getting pointer events at the screen edge).
fn spawn_zoom_pointer(app: AppHandle, index: usize) {
    std::thread::spawn(move || {
        let mut last = (f64::NAN, f64::NAN);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(16));
            let reported = {
                let state = state();
                if state.zoom != Some(index) {
                    return;
                }
                let Some((rx, ry, _, _)) = state.rects.get(index).copied() else { return };
                (rx, ry)
            };
            let Ok(cursor) = app.cursor_position() else { continue };
            let scale = app
                .available_monitors()
                .unwrap_or_default()
                .iter()
                .find(|m| m.position().x == reported.0 && m.position().y == reported.1)
                .map_or(1.0, |m| m.scale_factor());
            let x = (cursor.x - f64::from(reported.0)) / scale;
            let y = (cursor.y - f64::from(reported.1)) / scale;
            if (x, y) == last {
                continue;
            }
            last = (x, y);
            let _ = app.emit_to(label(index), "drawing-command", json!({ "type": "zoomPointer", "x": x, "y": y }));
        }
    });
}
