use std::sync::Mutex;

use serde::Serialize;
use tauri::{Emitter, Manager};
use tauri_plugin_store::StoreExt;

use crate::app::diagnostics::record_error;
use crate::app::native_drawing::{parse_tool, NativeTool};
use crate::app::native_keys::NativeKeyVisual;
use crate::app::state::{AppState, TrayMenuItems};
use crate::app::window::{monitor_identifier, park_overlay_window, set_window_monitor};

#[tauri::command]
pub fn log(message: String) {
    println!("[LOG] {}", message);
    if message.to_ascii_lowercase().contains("error") {
        record_error(format!("Frontend: {message}"));
    }
}

#[tauri::command]
pub fn set_toggle_shortcut(app: tauri::AppHandle, shortcut: Vec<String>) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let mut app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.toggle_shortcut = shortcut;
    Ok(())
}

#[tauri::command]
pub fn set_drawing_shortcuts(
    app: tauri::AppHandle,
    toggle_shortcut: Option<Vec<String>>,
    pointer_shortcut: Option<Vec<String>>,
    clear_shortcut: Option<Vec<String>>,
    undo_shortcut: Option<Vec<String>>,
    close_shortcut: Option<Vec<String>>,
    zoom_shortcut: Option<Vec<String>>,
) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let mut app_state = state.lock().map_err(|error| error.to_string())?;
    if let Some(shortcut) = toggle_shortcut {
        app_state.drawing_toggle_shortcut = shortcut;
    }
    if let Some(shortcut) = pointer_shortcut {
        app_state.drawing_pointer_shortcut = shortcut;
    }
    if let Some(shortcut) = clear_shortcut {
        app_state.drawing_clear_shortcut = shortcut;
    }
    if let Some(shortcut) = undo_shortcut {
        app_state.drawing_undo_shortcut = shortcut;
    }
    if let Some(shortcut) = close_shortcut {
        app_state.drawing_close_shortcut = shortcut;
    }
    if let Some(shortcut) = zoom_shortcut {
        app_state.drawing_zoom_shortcut = shortcut;
    }
    Ok(())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorSettingsPayload {
    keep_highlight: bool,
    size: f64,
    color: String,
    opacity: f64,
    thickness: f64,
}

#[tauri::command]
pub fn get_cursor_settings(app: tauri::AppHandle) -> Result<CursorSettingsPayload, String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    Ok(CursorSettingsPayload {
        keep_highlight: app_state.cursor_keep_highlight,
        size: app_state.cursor_size,
        color: app_state.cursor_color.clone(),
        opacity: app_state.cursor_opacity,
        thickness: app_state.cursor_thickness,
    })
}

#[tauri::command]
pub fn set_tray_locale(app: tauri::AppHandle, locale: String) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let mut app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.locale = locale.clone();

    let tray = app.state::<TrayMenuItems>();
    let is_chinese = locale == "zh-TW";
    tray.show_drawing_toolbar
        .set_text(crate::show_drawing_toolbar_label(is_chinese))
        .map_err(|error| error.to_string())?;
    tray.toggle
        .set_text(if app_state.listening {
            if is_chinese {
                "\u{505c}\u{6b62}\u{986f}\u{793a}\u{9375}\u{76e4}\u{6309}\u{9375}"
            } else {
                "Stop Key Display"
            }
        } else if is_chinese {
            "\u{986f}\u{793a}\u{9375}\u{76e4}\u{6309}\u{9375}"
        } else {
            "Show Key Display"
        })
        .map_err(|error| error.to_string())?;
    tray.settings
        .set_text(if is_chinese {
            "\u{958b}\u{555f}\u{8a2d}\u{5b9a}\u{8996}\u{7a97}"
        } else {
            "Open Settings"
        })
        .map_err(|error| error.to_string())?;
    tray.drawing
        .set_text(crate::cursor_highlight_label(is_chinese, app_state.cursor_keep_highlight))
        .map_err(|error| error.to_string())?;
    tray.quit
        .set_text(if is_chinese {
            "\u{7d50}\u{675f}\u{7a0b}\u{5f0f}"
        } else {
            "Quit"
        })
        .map_err(|error| error.to_string())?;

    let store = app.store("store.json").map_err(|error| error.to_string())?;
    store.set("tray_locale", serde_json::Value::String(locale));
    store.save().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn update_native_key_overlay(
    app: tauri::AppHandle,
    visual: NativeKeyVisual,
) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let mut app_state = state.lock().map_err(|error| error.to_string())?;
    if visual.update_sequence <= app_state.key_overlay_update_sequence {
        return Ok(());
    }
    app_state.key_overlay_update_sequence = visual.update_sequence;
    let visible = app_state.listening && visual.visible && !visual.groups.is_empty();
    let overlay = app_state.key_overlay.clone();
    let monitor_position = app_state.monitor_position;
    let monitor_size = app_state.monitor_size;
    let scale = app_state.monitor_scale;
    app_state.key_overlay_window_visible = visible;
    drop(app_state);

    if visible {
        overlay.update(visual, monitor_position, monitor_size, scale);
    } else {
        overlay.hide();
    }
    Ok(())
}

#[tauri::command]
pub fn hide_native_key_overlay(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let mut app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.key_overlay_window_visible = false;
    app_state.key_overlay.hide();
    Ok(())
}

#[tauri::command]
pub fn set_cursor_settings(
    app: tauri::AppHandle,
    keep_highlight: bool,
    size: f64,
    color: String,
    opacity: f64,
    thickness: f64,
) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let (cursor_overlay, x, y, visible) = {
        let mut app_state = state.lock().map_err(|error| error.to_string())?;
        app_state.cursor_keep_highlight = keep_highlight;
        app_state.cursor_size = size;
        app_state.cursor_color = color.clone();
        app_state.cursor_opacity = opacity;
        app_state.cursor_thickness = thickness;
        app_state.cursor_update_pending = true;
        (
            app_state.cursor_overlay.clone(),
            app_state.cursor_x,
            app_state.cursor_y,
            keep_highlight,
        )
    };

    cursor_overlay.update(x, y, size, &color, opacity, thickness, visible);
    let mut app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.cursor_window_visible = visible;
    app_state.cursor_update_pending = false;
    let is_chinese = app_state.locale == "zh-TW";
    drop(app_state);
    if let Some(tray) = app.try_state::<TrayMenuItems>() {
        let _ = tray.drawing.set_text(crate::cursor_highlight_label(is_chinese, keep_highlight));
    }

    Ok(())
}

/// Tray action: flips the cursor highlight and tells the settings page so its switch follows.
pub fn toggle_cursor_highlight(app: &tauri::AppHandle) -> Result<(), String> {
    let (keep, size, color, opacity, thickness) = {
        let state = app.state::<Mutex<AppState>>();
        let app_state = state.lock().map_err(|error| error.to_string())?;
        (
            !app_state.cursor_keep_highlight,
            app_state.cursor_size,
            app_state.cursor_color.clone(),
            app_state.cursor_opacity,
            app_state.cursor_thickness,
        )
    };
    set_cursor_settings(app.clone(), keep, size, color, opacity, thickness)?;
    let _ = tauri::Emitter::emit(app, "cursor-highlight-changed", keep);
    Ok(())
}

#[tauri::command]
pub fn set_main_window_monitor(
    app: tauri::AppHandle,
    monitor_selector: String,
) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let mut app_state = state.lock().map_err(|error| error.to_string())?;

    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Visualization window is unavailable".to_string())?;
    let monitors = window
        .available_monitors()
        .map_err(|error| error.to_string())?;

    let target_monitor = monitors
        .iter()
        .find(|monitor| monitor_identifier(monitor) == monitor_selector)
        .cloned()
        .or_else(|| window.primary_monitor().ok().flatten())
        .or_else(|| monitors.into_iter().next())
        .ok_or_else(|| "No monitor is available".to_string())?;

    set_window_monitor(&window, &target_monitor, &mut app_state)?;
    if !app_state.key_overlay_window_visible {
        park_overlay_window(&window)?;
    }
    Ok(())
}

#[tauri::command]
pub fn drawing_set_tool(app: tauri::AppHandle, tool: String) -> Result<(), String> {
    let tool = parse_tool(&tool).ok_or_else(|| format!("Unknown drawing tool: {tool}"))?;
    let state = app.state::<Mutex<AppState>>();
    let mut app_state = state.lock().map_err(|error| error.to_string())?;
    let passthrough = matches!(tool, NativeTool::Pointer);
    if app_state.settings_opening && !passthrough {
        return Err("Wait for settings to finish opening".into());
    }
    app_state.drawing_tool = tool.as_str().to_string();
    if !matches!(tool, NativeTool::Pointer | NativeTool::Select) {
        app_state.last_drawing_tool = tool.as_str().to_string();
    }
    app_state.drawing_input_passthrough = passthrough;
    if passthrough {
        app_state.drawing_pointer_down = false;
        app_state.drawing_last_move = None;
    } else {
        app_state.drawing_pointer_down = false;
        app_state.drawing_last_move = None;
    }
    app_state.drawing_overlay.set_tool(tool);
    app_state.drawing_overlay.set_click_through(passthrough);
    app.emit("drawing-tool-changed", serde_json::json!({ "tool": tool.as_str() }))
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Settings: magnifier panning, true = glide near the edges, false = follow the pointer.
#[tauri::command]
pub fn set_zoom_pan_mode(edge: bool) {
    crate::app::native_drawing::set_zoom_edge_pan(edge);
}

/// Settings: magnifier shape, 0 whole screen, 1 circle lens, 2 rounded-rectangle lens.
#[tauri::command]
pub fn set_zoom_lens_shape(shape: u8) {
    crate::app::native_drawing::set_zoom_lens(shape);
}

/// Toolbar magnifier button: `enabled` None toggles the screen zoom.
#[tauri::command]
pub fn drawing_set_zoom(app: tauri::AppHandle, enabled: Option<bool>) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    if !app_state.drawing_visible {
        return Err("Open the drawing mode before zooming".into());
    }
    app_state.drawing_overlay.set_zoom(enabled, false);
    Ok(())
}

#[tauri::command]
pub fn drawing_set_color(app: tauri::AppHandle, color: String) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.drawing_overlay.set_color(&color);
    Ok(())
}

#[tauri::command]
pub fn drawing_set_width(app: tauri::AppHandle, width: i32) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.drawing_overlay.set_width(width);
    Ok(())
}

#[tauri::command]
pub fn drawing_set_number_style(app: tauri::AppHandle, rounded: bool, label: Option<u8>) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.drawing_overlay.set_number_rounded(rounded, label.unwrap_or(0).min(2));
    Ok(())
}

/// Arrow style (0 single, 1 double, 2 dot, 3 polyline), arrow dashed, line style (bit0 measure, bit1 dashed),
/// ruler unit (0 mm, 1 cm, 2 inch), rectangle / ellipse dashed, ruler / protractor opaque background.
#[tauri::command]
pub fn drawing_set_extra_styles(
    app: tauri::AppHandle,
    arrow: u8,
    arrow_dash: u8,
    line: u8,
    ruler: u8,
    shape_dash: u8,
    ruler_fill: u8,
) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.drawing_overlay.set_extra_styles(arrow.min(3), arrow_dash.min(1), line.min(3), ruler.min(2), shape_dash.min(1), ruler_fill.min(1));
    Ok(())
}

#[tauri::command]
pub fn drawing_set_text_outline(app: tauri::AppHandle, color: Option<String>) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.drawing_overlay.set_text_outline(color);
    Ok(())
}

#[tauri::command]
pub fn drawing_clear(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.drawing_overlay.clear();
    Ok(())
}

#[tauri::command]
pub fn drawing_undo(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.drawing_overlay.undo();
    Ok(())
}

#[tauri::command]
pub fn drawing_toggle_group(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.drawing_overlay.toggle_group();
    Ok(())
}

#[tauri::command]
pub fn drawing_redo(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.drawing_overlay.redo();
    Ok(())
}

#[tauri::command]
pub fn drawing_recover(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<Mutex<AppState>>();
    let app_state = state.lock().map_err(|error| error.to_string())?;
    app_state.drawing_overlay.recover();
    app_state.cursor_overlay.recover();
    Ok(())
}

#[tauri::command]
pub async fn drawing_export(app: tauri::AppHandle, kind: String, dir: Option<String>, all_drawn: Option<bool>) -> Result<crate::app::export_io::ExportResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let overlay = {
            let state = app.state::<Mutex<AppState>>();
            let state = state.lock().map_err(|e| e.to_string())?;
            state.drawing_overlay.clone()
        };
        overlay.export_screen(&kind, dir, all_drawn.unwrap_or(false))
    }).await.map_err(|e| e.to_string())?
}

/// Number of screens with drawings; the toolbar asks whether to save all of them when 2+.
#[tauri::command]
pub async fn drawing_export_monitor_count(app: tauri::AppHandle) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let overlay = {
            let state = app.state::<Mutex<AppState>>();
            let state = state.lock().map_err(|e| e.to_string())?;
            state.drawing_overlay.clone()
        };
        overlay.export_monitor_count()
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn drawing_import(app: tauri::AppHandle, path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // macOS: the drawings come back on the web canvas (a pinned snip opens as a note).
        #[cfg(target_os = "macos")]
        {
            return crate::app::mac_drawing::open_json(&app, &path);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let overlay = {
                let state = app.state::<Mutex<AppState>>();
                let state = state.lock().map_err(|e| e.to_string())?;
                state.drawing_overlay.clone()
            };
            overlay.import_json(&path)
        }
    }).await.map_err(|e| e.to_string())?
}

/// Shows a saved file selected in Windows Explorer.
#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg("/select,")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Only available on Windows".into())
    }
}

/// Effective save folder: the configured one, or Downloads when empty.
#[tauri::command]
pub fn drawing_export_dir(app: tauri::AppHandle, dir: Option<String>) -> Result<String, String> {
    Ok(crate::app::export_io::export_directory(&app, dir.as_deref()).to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn drawing_probe_layer(app: tauri::AppHandle, layer: String) -> Result<serde_json::Value, String> {
    let input = match layer.as_str() {
        "input" => true,
        "display" => false,
        _ => return Err("Unknown overlay layer".into()),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let overlay = {
            let state = app.state::<Mutex<AppState>>();
            let state = state.lock().map_err(|e| e.to_string())?;
            state.drawing_overlay.clone()
        };
        crate::app::diagnostics::record_event(format!("Requested {layer} isolation test"));
        let before = crate::app::diagnostics::export_diagnostics(app.clone())?;
        let result = overlay.probe_layer(input);
        let after = crate::app::diagnostics::export_diagnostics(app);
        Ok(serde_json::json!({
            "before": before, "after": after.as_ref().ok(),
            "error": result.err().or_else(|| after.err()),
        }))
    }).await.map_err(|e| e.to_string())?
}
