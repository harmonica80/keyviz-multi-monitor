//! The little how-to bubble next to the drawing toolbar. It has a window of its own because the
//! toolbar window is exactly as big as the toolbar: anything drawn outside it is cut off.
//! The page (`src/pages/tool-hint.tsx`) measures the text, then asks to be placed.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const LABEL: &str = "tool-hint";
const GAP: f64 = 8.0;

#[derive(Clone, Serialize)]
pub struct Hint {
    id: u64,
    text: String,
    ms: u64,
}

static LAST: Mutex<Option<Hint>> = Mutex::new(None);
static BUILD: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(0);

fn last() -> std::sync::MutexGuard<'static, Option<Hint>> {
    LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[tauri::command]
pub async fn tool_hint_show(app: AppHandle, text: String, ms: u64) -> Result<(), String> {
    let hint = Hint { id: NEXT.fetch_add(1, Ordering::Relaxed) + 1, text, ms: ms.clamp(500, 10_000) };
    *last() = Some(hint.clone());
    // Windows are created off the main thread (creating a webview inside a sync command deadlocks on Windows).
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = BUILD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if app.get_webview_window(LABEL).is_some() {
            return app.emit_to(LABEL, "tool-hint", hint).map_err(|error| error.to_string());
        }
        let builder = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("index.html?mode=tool-hint".into()))
            .title("Keyviz Tool Hint")
            .inner_size(10.0, 10.0)
            .decorations(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(false)
            .focused(false)
            .focusable(false)
            .visible(false);
        #[cfg(target_os = "macos")]
        let builder = builder.transparent(true);
        // The page fetches the current hint itself once it has loaded.
        let window = builder.build().map_err(|error| error.to_string())?;
        #[cfg(not(target_os = "windows"))]
        {
            let _ = window.set_ignore_cursor_events(true);
            crate::app::mac_drawing::set_window_level(&window, 1000);
        }
        let _ = window;
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn tool_hint_current() -> Option<Hint> {
    last().clone()
}

/// The page measured hint `id` (`width` x `height`, logical pixels): put it beside the toolbar and show it.
#[tauri::command]
pub fn tool_hint_place(app: AppHandle, id: u64, width: f64, height: f64) -> Result<(), String> {
    let Some(hint) = last().clone().filter(|hint| hint.id == id) else { return Ok(()) };
    let (Some(window), Some(toolbar)) = (app.get_webview_window(LABEL), app.get_webview_window("drawing-toolbar")) else {
        return Ok(());
    };
    let origin = toolbar.outer_position().map_err(|error| error.to_string())?;
    let size = toolbar.outer_size().map_err(|error| error.to_string())?;
    let monitor = toolbar
        .current_monitor()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "The toolbar is not on a screen".to_string())?;
    let scale = monitor.scale_factor();
    let bubble = ((width * scale).ceil() as i32, (height * scale).ceil() as i32);
    let screen = (
        monitor.position().x,
        monitor.position().y,
        monitor.size().width as i32,
        monitor.size().height as i32,
    );
    let bar = (origin.x, origin.y, size.width as i32, size.height as i32);
    let (x, y) = placement(bar, screen, bubble, (GAP * scale).round() as i32);
    show_at(&window, x, y, bubble.0.max(1), bubble.1.max(1))?;

    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(hint.ms));
        if last().as_ref().is_some_and(|current| current.id == id) {
            hide(&app);
        }
    });
    Ok(())
}

/// Clicking the bubble (Windows; on the Mac clicks pass through) dismisses it.
#[tauri::command]
pub fn tool_hint_hide(app: AppHandle) {
    hide(&app);
}

/// Returns whether a hint was up.
pub fn hide(app: &AppHandle) -> bool {
    let was_up = last().take().is_some();
    let Some(window) = app.get_webview_window(LABEL) else { return was_up };
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = window.hwnd() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
        unsafe {
            let _ = ShowWindow(HWND(hwnd.0 as isize), SW_HIDE);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = window.hide();
    was_up
}

/// Shows the window without taking the keyboard focus from the drawing surface.
fn show_at(window: &WebviewWindow, x: i32, y: i32, width: i32, height: i32) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
        };
        let hwnd = HWND(window.hwnd().map_err(|error| error.to_string())?.0 as isize);
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        let _ = window.set_size(tauri::PhysicalSize::new(width as u32, height as u32));
        window.show().map_err(|error| error.to_string())
    }
}

/// Top-left corner of the bubble. A vertical toolbar gets it on the side facing the screen centre,
/// a horizontal one below (or above in the lower half). Rectangles are (x, y, width, height).
fn placement(bar: (i32, i32, i32, i32), screen: (i32, i32, i32, i32), bubble: (i32, i32), gap: i32) -> (i32, i32) {
    let (x, y) = if bar.3 >= bar.2 {
        let on_right_half = bar.0 + bar.2 / 2 > screen.0 + screen.2 / 2;
        (if on_right_half { bar.0 - gap - bubble.0 } else { bar.0 + bar.2 + gap }, bar.1)
    } else {
        let on_lower_half = bar.1 + bar.3 / 2 > screen.1 + screen.3 / 2;
        (
            bar.0 + (bar.2 - bubble.0) / 2,
            if on_lower_half { bar.1 - gap - bubble.1 } else { bar.1 + bar.3 + gap },
        )
    };
    let max_x = (screen.0 + screen.2 - bubble.0).max(screen.0);
    let max_y = (screen.1 + screen.3 - bubble.1).max(screen.1);
    (x.clamp(screen.0, max_x), y.clamp(screen.1, max_y))
}

#[cfg(test)]
mod tests {
    use super::placement;

    #[test]
    fn bubble_sits_beside_the_toolbar_on_screen() {
        let screen = (0, 0, 1920, 1080);
        assert_eq!(placement((1864, 8, 48, 800), screen, (300, 30), 8), (1556, 8));
        assert_eq!(placement((8, 8, 48, 800), screen, (300, 30), 8), (64, 8));
        assert_eq!(placement((500, 0, 900, 48), screen, (300, 30), 8), (800, 56));
        assert_eq!(placement((500, 1032, 900, 48), screen, (300, 30), 8), (800, 994));
        // A second screen left of the primary one has negative coordinates.
        assert_eq!(placement((-1912, 8, 48, 800), (-1920, 0, 1920, 1080), (300, 30), 8), (-1856, 8));
    }
}
