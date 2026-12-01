//! A small confirmation window with an optional "don't show again" checkbox (the plugin dialogs
//! cannot show a checkbox), and the quit flow that offers to clear the capture history.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{channel, Sender},
        Mutex, OnceLock,
    },
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::app::snip;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmRequest {
    pub title: String,
    pub message: String,
    pub checkbox: Option<String>,
    pub ok_label: String,
    pub cancel_label: String,
}

#[derive(Clone, Copy, Serialize, Default)]
pub struct ConfirmResult {
    pub ok: bool,
    pub checked: bool,
}

struct Pending {
    request: ConfirmRequest,
    tx: Sender<ConfirmResult>,
}

static NEXT_ID: AtomicU32 = AtomicU32::new(1);

fn pending() -> &'static Mutex<HashMap<u32, Pending>> {
    static MAP: OnceLock<Mutex<HashMap<u32, Pending>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Shows the window and waits for the answer. Closing the window with the X counts as "cancel".
/// Must not run on the main thread.
pub fn show_confirm(app: &AppHandle, request: ConfirmRequest) -> Result<ConfirmResult, String> {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = channel();
    let title = request.title.clone();
    pending().lock().map_err(|e| e.to_string())?.insert(id, Pending { request, tx });
    let label = format!("confirm-{id}");
    let built = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(format!("index.html?mode=confirm&id={id}").into()))
        .title(title)
        .inner_size(460.0, 230.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .center()
        .focused(true)
        .build();
    let window = match built {
        Ok(window) => window,
        Err(error) => {
            let _ = pending().lock().map(|mut map| map.remove(&id));
            return Err(error.to_string());
        }
    };
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            answer(id, ConfirmResult::default());
        }
    });
    let _ = window.set_focus();
    rx.recv().map_err(|e| e.to_string())
}

fn answer(id: u32, result: ConfirmResult) {
    let entry = pending().lock().ok().and_then(|mut map| map.remove(&id));
    if let Some(entry) = entry {
        let _ = entry.tx.send(result);
    }
}

/// Asks with a message, optional checkbox and two buttons (`ok` = the first one).
#[tauri::command]
pub async fn confirm_dialog(
    app: AppHandle,
    title: String,
    message: String,
    checkbox: Option<String>,
    ok_label: String,
    cancel_label: String,
) -> Result<ConfirmResult, String> {
    let request = ConfirmRequest { title, message, checkbox, ok_label, cancel_label };
    tauri::async_runtime::spawn_blocking(move || show_confirm(&app, request))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn confirm_dialog_info(id: u32) -> Result<ConfirmRequest, String> {
    let map = pending().lock().map_err(|e| e.to_string())?;
    map.get(&id).map(|entry| entry.request.clone()).ok_or_else(|| "This dialog is closed".to_string())
}

#[tauri::command]
pub fn confirm_dialog_answer(app: AppHandle, id: u32, ok: bool, checked: bool) {
    answer(id, ConfirmResult { ok, checked });
    if let Some(window) = app.get_webview_window(&format!("confirm-{id}")) {
        let _ = window.destroy();
    }
}

// ------------------------------------------------------------------------------------- quit

struct ExitPrefs {
    ask: bool,
    clear: bool,
    dir: Option<String>,
    title: String,
    message: String,
    checkbox: String,
    clear_label: String,
    keep_label: String,
}

fn exit_prefs() -> &'static Mutex<ExitPrefs> {
    static PREFS: OnceLock<Mutex<ExitPrefs>> = OnceLock::new();
    PREFS.get_or_init(|| {
        Mutex::new(ExitPrefs {
            ask: true,
            clear: false,
            dir: None,
            title: "Keyviz".into(),
            message: "Clear the screenshot history records and image files?".into(),
            checkbox: "Don't show again".into(),
            clear_label: "Clear".into(),
            keep_label: "Keep".into(),
        })
    })
}

static QUITTING: AtomicBool = AtomicBool::new(false);

/// What the settings window tells the backend: whether to ask on quit, what to do when not
/// asking, the save folder, and the (already translated) dialog texts.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn set_exit_prefs(
    ask: bool,
    clear: bool,
    dir: Option<String>,
    title: String,
    message: String,
    checkbox: String,
    clear_label: String,
    keep_label: String,
) {
    if let Ok(mut prefs) = exit_prefs().lock() {
        *prefs = ExitPrefs { ask, clear, dir, title, message, checkbox, clear_label, keep_label };
    }
}

/// Quits the application. When there is capture history, first offers to clear it (unless the
/// user chose "don't show again", then the remembered choice applies).
pub fn request_quit(app: &AppHandle) {
    if QUITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let (ask, mut clear, dir, texts) = match exit_prefs().lock() {
            Ok(prefs) => (
                prefs.ask,
                prefs.clear,
                prefs.dir.clone(),
                (
                    prefs.title.clone(),
                    prefs.message.clone(),
                    prefs.checkbox.clone(),
                    prefs.clear_label.clone(),
                    prefs.keep_label.clone(),
                ),
            ),
            Err(_) => (false, false, None, Default::default()),
        };
        let folder = crate::app::export_io::export_directory(&app, dir.as_deref());
        if snip::history_exists(&folder) {
            if ask {
                let request = ConfirmRequest {
                    title: texts.0,
                    message: texts.1,
                    checkbox: Some(texts.2),
                    ok_label: texts.3,
                    cancel_label: texts.4,
                };
                if let Ok(result) = show_confirm(&app, request) {
                    clear = result.ok;
                    if result.checked {
                        // Remember the choice: the settings window stores it.
                        let _ = app.emit("exit-prefs", serde_json::json!({ "ask": false, "clear": result.ok }));
                        std::thread::sleep(Duration::from_millis(1500));
                    }
                }
            }
            if clear {
                snip::history_clear(&folder);
            }
        }
        app.exit(0);
    });
}
