use serde::Deserialize;
use tauri::{image::Image, include_image, menu::MenuItem, Emitter, Manager, Wry};
use tauri_plugin_store::StoreExt;

use crate::app::diagnostics::record_error;
use crate::app::native_cursor::NativeCursorOverlay;
use crate::app::native_drawing::NativeDrawingOverlay;
use crate::app::native_keys::NativeKeyOverlay;
use crate::app::window::park_overlay_window;

#[derive(Default)]
pub struct AppState {
    pub listening: bool,
    pub pressed_keys: Vec<String>,
    /// Windows virtual-key code and press time for each entry of `pressed_keys`,
    /// used to drop keys whose release event was never delivered (see event.rs).
    pub pressed_key_meta: std::collections::HashMap<String, (u32, std::time::Instant)>,
    pub toggle_shortcut: Vec<String>,
    pub drawing_toggle_shortcut: Vec<String>,
    pub drawing_pointer_shortcut: Vec<String>,
    pub drawing_clear_shortcut: Vec<String>,
    pub drawing_undo_shortcut: Vec<String>,
    pub drawing_close_shortcut: Vec<String>,
    pub drawing_zoom_shortcut: Vec<String>,
    pub drawing_toolbar_side: String,

    pub monitor_name: Option<String>,
    pub monitor_scale: f64,
    pub monitor_position: (i32, i32),
    pub monitor_size: (u32, u32),
    pub key_overlay_update_sequence: u64,
    pub key_overlay_window_visible: bool,
    pub locale: String,
    pub cursor_keep_highlight: bool,
    pub cursor_size: f64,
    pub cursor_color: String,
    pub cursor_opacity: f64,
    pub cursor_thickness: f64,
    pub cursor_x: f64,
    pub cursor_y: f64,
    pub cursor_update_pending: bool,
    pub cursor_window_visible: bool,
    pub cursor_overlay: NativeCursorOverlay,
    pub key_overlay: NativeKeyOverlay,
    pub drawing_overlay: NativeDrawingOverlay,
    pub drawing_visible: bool,
    pub drawing_toolbar_hidden: bool,
    pub settings_opening: bool,
    pub drawing_tool: String,
    /// Last real drawing tool (never pointer/select); restored when F8 re-enters drawing mode.
    pub last_drawing_tool: String,
    pub drawing_session_id: u64,
    pub drawing_input_passthrough: bool,
    pub drawing_pointer_down: bool,
    pub drawing_last_move: Option<std::time::Instant>,
    pub mouse_hook_status: String,
    pub mouse_hook_event_count: u64,
    pub mouse_hook_last_event_unix_ms: Option<u64>,
    pub mouse_hook_last_error: Option<String>,
}

pub struct TrayMenuItems {
    pub toggle: MenuItem<Wry>,
    pub drawing: MenuItem<Wry>,
    pub show_drawing_toolbar: MenuItem<Wry>,
    pub settings: MenuItem<Wry>,
    pub quit: MenuItem<Wry>,
}

impl AppState {
    pub fn new(app: &tauri::AppHandle) -> Self {
        let mut toggle_shortcut = default_toggle_shortcut();
        let mut drawing_toggle_shortcut = default_drawing_toggle_shortcut();
        let mut drawing_pointer_shortcut = default_drawing_pointer_shortcut();
        let mut drawing_clear_shortcut = default_drawing_clear_shortcut();
        let mut drawing_undo_shortcut = default_drawing_undo_shortcut();
        let mut drawing_close_shortcut = default_drawing_close_shortcut();
        let mut drawing_zoom_shortcut = default_drawing_zoom_shortcut();
        let mut drawing_toolbar_side = default_drawing_toolbar_side();
        let mut locale = "zh-TW".to_string();
        let mut cursor_keep_highlight = true;
        let mut cursor_size = 80.0;
        let mut cursor_color = "#ff0000".to_string();
        let mut cursor_opacity = 50.0;
        let mut cursor_thickness = 6.0;

        // load saved config from store
        if let Ok(store) = app.store("store.json") {
            if let Some(value) = store.get("key_event_store") {
                // the value comes in as a String: "{\"state\": ...}"
                if let Some(json_str) = value.as_str() {
                    // parse the inner string
                    match serde_json::from_str::<KeyEventStore>(json_str) {
                        Ok(parsed) => {
                            toggle_shortcut = parsed.state.toggle_shortcut;
                            drawing_toggle_shortcut = if parsed.version < 3
                                && shortcut_is(
                                    &parsed.state.drawing_toggle_shortcut,
                                    &["ControlLeft", "Num0"],
                                ) {
                                default_drawing_toggle_shortcut()
                            } else {
                                parsed.state.drawing_toggle_shortcut
                            };
                            drawing_pointer_shortcut = if parsed.version < 3
                                && shortcut_is(
                                    &parsed.state.drawing_pointer_shortcut,
                                    &["ControlLeft", "Num9"],
                                ) {
                                default_drawing_pointer_shortcut()
                            } else {
                                parsed.state.drawing_pointer_shortcut
                            };
                            drawing_clear_shortcut = parsed.state.drawing_clear_shortcut;
                            drawing_undo_shortcut = parsed.state.drawing_undo_shortcut;
                            drawing_close_shortcut = parsed.state.drawing_close_shortcut;
                            drawing_zoom_shortcut = parsed.state.drawing_zoom_shortcut;
                        }
                        Err(error) => {
                            record_error(format!("Failed to parse inner config JSON: {error}"))
                        }
                    }
                }
            }
        }

        if let Ok(store) = app.store("store.json") {
            if let Some(value) = store.get("drawing_toolbar_store") {
                if let Some(json_str) = value.as_str() {
                    if let Ok(parsed) = serde_json::from_str::<DrawingToolbarStore>(json_str) {
                        drawing_toolbar_side = normalize_drawing_toolbar_side(&parsed.state.side);
                        crate::app::native_drawing::set_zoom_edge_pan(
                            parsed.state.zoom_pan_mode.as_deref() != Some("follow"),
                        );
                        crate::app::native_drawing::set_zoom_lens(match parsed.state.zoom_shape.as_deref() {
                            Some("circle") => 1,
                            Some("rounded") => 2,
                            _ => 0,
                        });
                    }
                }
            }
        }

        if let Ok(store) = app.store("store.json") {
            if let Some(value) = store.get("key_style_store") {
                if let Some(json_str) = value.as_str() {
                    if let Ok(parsed) = serde_json::from_str::<KeyStyleStore>(json_str) {
                        cursor_keep_highlight = parsed.state.mouse.keep_highlight;
                        cursor_size = parsed.state.mouse.size;
                        cursor_color = parsed.state.mouse.color;
                        cursor_opacity = parsed.state.mouse.opacity;
                        cursor_thickness = parsed.state.mouse.thickness;
                    }
                }
            }
        }

        if let Ok(store) = app.store("store.json") {
            if let Some(value) = store.get("tray_locale") {
                if let Some(saved_locale) = value.as_str() {
                    locale = saved_locale.to_string();
                }
            }
        }

        Self {
            listening: true,
            pressed_keys: vec![],
            pressed_key_meta: std::collections::HashMap::new(),
            toggle_shortcut,
            drawing_toggle_shortcut,
            drawing_pointer_shortcut,
            drawing_clear_shortcut,
            drawing_undo_shortcut,
            drawing_close_shortcut,
            drawing_zoom_shortcut,
            drawing_toolbar_side,
            monitor_name: None,
            monitor_scale: 1.0,
            monitor_position: (0, 0),
            monitor_size: (1, 1),
            key_overlay_update_sequence: 0,
            key_overlay_window_visible: false,
            locale,
            cursor_keep_highlight,
            cursor_size,
            cursor_color,
            cursor_opacity,
            cursor_thickness,
            cursor_x: 0.0,
            cursor_y: 0.0,
            cursor_update_pending: false,
            cursor_window_visible: false,
            cursor_overlay: NativeCursorOverlay::new(),
            key_overlay: NativeKeyOverlay::new(),
            drawing_overlay: NativeDrawingOverlay::new(app),
            drawing_visible: false,
            drawing_toolbar_hidden: false,
            settings_opening: false,
            drawing_tool: "pen".to_string(),
            last_drawing_tool: "pen".to_string(),
            drawing_session_id: 0,
            drawing_input_passthrough: false,
            drawing_pointer_down: false,
            drawing_last_move: None,
            mouse_hook_status: "starting".to_string(),
            mouse_hook_event_count: 0,
            mouse_hook_last_event_unix_ms: None,
            mouse_hook_last_error: None,
        }
    }
    /// Toggle key display on or off.
    ///
    /// This may be called from the input worker thread while the `AppState`
    /// lock is held. Everything that talks to the UI (menu text, tray icon,
    /// window parking) is therefore posted to the main thread instead of
    /// being executed inline: a cross-thread menu or window call can block on
    /// the main thread, and blocking while this lock is held would deadlock
    /// against main-thread commands that take the same lock.
    pub fn toggle_listener(&mut self, app: &tauri::AppHandle, toggle: &MenuItem<Wry>) {
        self.listening = !self.listening;
        self.drawing_overlay.set_keyboard_visible(self.listening);
        if !self.listening {
            self.key_overlay_window_visible = false;
            self.key_overlay.hide();
        }

        let listening = self.listening;
        let is_chinese = self.locale == "zh-TW";
        let app_handle = app.clone();
        let toggle = toggle.clone();
        let result = app.run_on_main_thread(move || {
            if listening {
                println!("Listening enabled");
                let _ = toggle.set_text(if is_chinese {
                    "\u{505c}\u{6b62}\u{986f}\u{793a}\u{9375}\u{76e4}\u{6309}\u{9375}"
                } else {
                    "Stop Key Display"
                });
                if let Some(tray) = app_handle.tray_by_id("keyviz-tray") {
                    let _ = tray.set_icon(Some(Image::from(include_image!("icons/tray.png"))));
                }
            } else {
                println!("Listening disabled");
                let _ = toggle.set_text(if is_chinese {
                    "\u{986f}\u{793a}\u{9375}\u{76e4}\u{6309}\u{9375}"
                } else {
                    "Show Key Display"
                });
                if let Some(tray) = app_handle.tray_by_id("keyviz-tray") {
                    let _ =
                        tray.set_icon(Some(Image::from(include_image!("icons/tray-disabled.png"))));
                }
                if let Some(window) = app_handle.get_webview_window("main") {
                    let _ = park_overlay_window(&window);
                }
            }
            let _ = app_handle.emit("listening-toggle", listening);
        });
        if let Err(error) = result {
            record_error(format!("Failed to apply listening toggle UI: {error}"));
        }
    }
}

#[derive(Debug, Deserialize)]
struct KeyEventStore {
    pub state: KeyEventState,
    #[serde(default)]
    pub version: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyEventState {
    // pub drag_threshold: u32,
    // pub filter_hotkeys: bool,
    // pub ignore_modifiers: Vec<String>,
    // pub show_event_history: bool,
    // pub max_history: u32,
    // pub linger_duration_ms: u32,
    // pub show_mouse_events: bool,
    #[serde(default = "default_toggle_shortcut")]
    pub toggle_shortcut: Vec<String>,
    #[serde(default = "default_drawing_toggle_shortcut")]
    pub drawing_toggle_shortcut: Vec<String>,
    #[serde(default = "default_drawing_pointer_shortcut")]
    pub drawing_pointer_shortcut: Vec<String>,
    #[serde(default = "default_drawing_clear_shortcut")]
    pub drawing_clear_shortcut: Vec<String>,
    #[serde(default = "default_drawing_undo_shortcut")]
    pub drawing_undo_shortcut: Vec<String>,
    #[serde(default = "default_drawing_close_shortcut")]
    pub drawing_close_shortcut: Vec<String>,
    #[serde(default = "default_drawing_zoom_shortcut")]
    pub drawing_zoom_shortcut: Vec<String>,
}

fn default_toggle_shortcut() -> Vec<String> {
    vec!["ShiftLeft".to_string(), "F10".to_string()]
}

fn shortcut_is(shortcut: &[String], expected: &[&str]) -> bool {
    shortcut.len() == expected.len()
        && shortcut
            .iter()
            .zip(expected)
            .all(|(actual, expected)| actual == expected)
}

fn default_drawing_toggle_shortcut() -> Vec<String> {
    vec!["F8".to_string()]
}

fn default_drawing_pointer_shortcut() -> Vec<String> {
    vec!["F7".to_string()]
}

fn default_drawing_clear_shortcut() -> Vec<String> {
    vec!["Delete".to_string()]
}

fn default_drawing_undo_shortcut() -> Vec<String> {
    vec!["ControlLeft".to_string(), "KeyZ".to_string()]
}

fn default_drawing_zoom_shortcut() -> Vec<String> {
    vec!["F6".to_string()]
}

fn default_drawing_close_shortcut() -> Vec<String> {
    vec!["Escape".to_string()]
}

fn default_drawing_toolbar_side() -> String {
    "right".to_string()
}

fn normalize_drawing_toolbar_side(side: &str) -> String {
    if side == "left" {
        "left".to_string()
    } else {
        default_drawing_toolbar_side()
    }
}

#[derive(Debug, Deserialize)]
struct DrawingToolbarStore {
    state: DrawingToolbarState,
}

#[derive(Debug, Deserialize)]
struct DrawingToolbarState {
    #[serde(default = "default_drawing_toolbar_side")]
    side: String,
    /// Screen magnifier panning: "edge" (default) or "follow".
    #[serde(default, rename = "zoomPanMode")]
    zoom_pan_mode: Option<String>,
    /// Magnifier shape: "full" (default), "circle" or "rounded".
    #[serde(default, rename = "zoomShape")]
    zoom_shape: Option<String>,
}

#[derive(Debug, Deserialize)]
struct KeyStyleStore {
    state: KeyStyleState,
}

#[derive(Debug, Deserialize)]
struct KeyStyleState {
    mouse: CursorStyleState,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CursorStyleState {
    keep_highlight: bool,
    size: f64,
    color: String,
    #[serde(default = "default_cursor_opacity")]
    opacity: f64,
    #[serde(default = "default_cursor_thickness")]
    thickness: f64,
}

fn default_cursor_opacity() -> f64 {
    50.0
}

fn default_cursor_thickness() -> f64 {
    6.0
}
