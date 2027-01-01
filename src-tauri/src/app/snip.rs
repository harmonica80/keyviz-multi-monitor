//! Screen snipping ("scissors + pin"): the toolbar button freezes the screen under the toolbar
//! (drawings included), a full-screen selection window lets the user drag / adjust a region, and
//! the region can be saved as PNG / JSON, copied, or pinned as an always-on-top sticky note.
//!
//! Platform-independent: the Windows overlay only fills in the frozen pixels (`set_session`);
//! cropping, encoding, clipboard, notes and windows live here so they can be unit tested.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::Instant,
};

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{
    ipc::Response, AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindowBuilder,
};

use crate::app::export_io;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static NEXT_NOTE: AtomicU32 = AtomicU32::new(1);
/// How many captured images are kept as `capture_history_NN.webp` (set by `snip_start`).
static HISTORY_LIMIT: AtomicU32 = AtomicU32::new(10);
static HISTORY_LOCK: Mutex<()> = Mutex::new(());
/// Milliseconds (since `clock()` started) until which a just-closed selection still owns Esc.
static ESC_UNTIL: AtomicU64 = AtomicU64::new(0);

fn clock() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// True while the selection window is open, and for a moment after it closed: Esc must cancel
/// the selection only, not also end the drawing mode (the key is still down when it closes).
pub fn snip_active() -> bool {
    ACTIVE.load(Ordering::Relaxed) || clock() < ESC_UNTIL.load(Ordering::Relaxed)
}

fn is_open() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// One drawn object, in monitor-local coordinates, already serialised for the JSON file.
pub struct SnipItem {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub json: Value,
}

/// The frozen screen. Pixels are `0x??RRGGBB`, row by row, `width * height` long.
pub struct SnipSession {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    /// What the user saw, drawings included.
    pub composite: Vec<u32>,
    /// The screen without the drawings (what a JSON file stores under the drawing objects).
    pub raw: Vec<u32>,
    pub items: Vec<SnipItem>,
    pub dir: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

static SESSION: Mutex<Option<SnipSession>> = Mutex::new(None);

pub fn set_session(session: SnipSession) {
    if let Ok(mut slot) = SESSION.lock() {
        *slot = Some(session);
    }
}

fn clear_session() {
    if let Ok(mut slot) = SESSION.lock() {
        *slot = None;
    }
}

fn rgba_of(pixels: &[u32], width: u32, region: Region) -> Vec<u8> {
    let mut out = Vec::with_capacity(region.w as usize * region.h as usize * 4);
    for y in region.y..region.y + region.h {
        let row = y as usize * width as usize;
        for x in region.x..region.x + region.w {
            let p = pixels[row + x as usize];
            out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8, 255]);
        }
    }
    out
}

impl SnipSession {
    /// Rounds the selection (image pixels, may be fractional or negative) outward and clamps it.
    pub fn clamp(&self, x: f64, y: f64, w: f64, h: f64) -> Result<Region, String> {
        let x0 = x.floor().max(0.0);
        let y0 = y.floor().max(0.0);
        let x1 = (x + w).ceil().min(f64::from(self.width));
        let y1 = (y + h).ceil().min(f64::from(self.height));
        if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
            return Err("The selection is empty".into());
        }
        Ok(Region { x: x0 as u32, y: y0 as u32, w: (x1 - x0) as u32, h: (y1 - y0) as u32 })
    }

    pub fn full(&self) -> Region {
        Region { x: 0, y: 0, w: self.width, h: self.height }
    }

    /// RGBA of the region as the user saw it (drawings included).
    pub fn region_rgba(&self, region: Region) -> Vec<u8> {
        rgba_of(&self.composite, self.width, region)
    }

    /// Keyviz drawing file for the region: the plain screen crop plus the drawn objects, so it
    /// reopens in the drawing mode for editing. `region` tells the importer where the crop sits.
    pub fn region_json(&self, region: Region) -> Result<Vec<u8>, String> {
        let raw = rgba_of(&self.raw, self.width, region);
        let png = export_io::encode_png(region.w, region.h, &raw)?;
        let (x0, y0) = (region.x as i32, region.y as i32);
        let (x1, y1) = ((region.x + region.w) as i32, (region.y + region.h) as i32);
        let drawings: Vec<Value> = self
            .items
            .iter()
            .filter(|item| item.left < x1 && item.right > x0 && item.top < y1 && item.bottom > y0)
            .map(|item| item.json.clone())
            .collect();
        let document = json!({
            "format": export_io::JSON_FORMAT,
            "version": export_io::JSON_VERSION,
            "monitor": { "width": self.width, "height": self.height },
            "image": {
                "format": "png",
                "data": export_io::png_to_base64(&png),
                "region": { "x": region.x, "y": region.y, "width": region.w, "height": region.h },
            },
            "drawings": drawings,
        });
        serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())
    }
}

fn with_session<T>(f: impl FnOnce(&SnipSession) -> Result<T, String>) -> Result<T, String> {
    let slot = SESSION.lock().map_err(|e| e.to_string())?;
    let session = slot.as_ref().ok_or("There is no screenshot to work on")?;
    f(session)
}

pub fn copy_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("Clipboard is unavailable: {e}"))?;
    clipboard
        .set_image(arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: std::borrow::Cow::Owned(rgba),
        })
        .map_err(|e| format!("Cannot copy the image: {e}"))
}

// ---------------------------------------------------------------- selection window

fn close_window(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.destroy();
    }
}

/// Closes the selection window and drops the frozen screen (also used when the drawing mode ends).
pub fn close_selection(app: &AppHandle) {
    if is_open() {
        ESC_UNTIL.store(clock() + 500, Ordering::Relaxed);
    }
    ACTIVE.store(false, Ordering::Relaxed);
    clear_session();
    close_window(app, "snip");
    restore_taskbar();
    // The selection window is destroyed asynchronously, so re-sync the drawing layer (what a tool
    // switch does) a little later, twice, once the window is really gone. Without it the Windows
    // taskbar stays unclickable in the cursor state until another tool is picked.
    let handle = app.clone();
    std::thread::spawn(move || {
        for delay in [200u64, 700] {
            std::thread::sleep(std::time::Duration::from_millis(delay));
            if is_open() {
                return; // a new selection started meanwhile
            }
            restore_taskbar();
            if let Some(state) = handle.try_state::<Mutex<crate::app::state::AppState>>() {
                if let Ok(state) = state.try_lock() {
                    state.drawing_overlay.resync_after_snip();
                }
            }
        }
    });
}

/// A topmost window that covers the whole screen makes Windows push the taskbar down; after the
/// window is gone the taskbar can stay unclickable. Putting it back on top fixes that.
#[cfg(target_os = "windows")]
fn restore_taskbar() {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };
    unsafe {
        let raise = |hwnd: HWND| {
            if hwnd.0 != 0 {
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
            }
        };
        raise(FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()));
        let mut secondary = HWND(0);
        loop {
            secondary = FindWindowExW(HWND(0), secondary, w!("Shell_SecondaryTrayWnd"), PCWSTR::null());
            if secondary.0 == 0 {
                break;
            }
            raise(secondary);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn restore_taskbar() {}

#[cfg(target_os = "windows")]
fn raise_topmost(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetAncestor, SetWindowPos, GA_ROOT, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };
    if let Ok(hwnd) = window.hwnd() {
        let hwnd = HWND(hwnd.0 as isize);
        unsafe {
            let root = GetAncestor(hwnd, GA_ROOT);
            let target = if root.0 == 0 { hwnd } else { root };
            let _ = SetWindowPos(target, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn raise_topmost(window: &tauri::WebviewWindow) {
    // Above the drawing toolbar (level 25) and the canvases.
    crate::app::mac_drawing::set_window_level(window, 26);
}

/// The monitor under the mouse pointer (where the toolbar button was pressed) as
/// `(x, y, width, height)` in screen pixels; `None` when it cannot be found.
#[cfg(target_os = "windows")]
fn cursor_monitor_rect() -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    unsafe {
        let mut point = POINT::default();
        if !GetCursorPos(&mut point).as_bool() {
            return None;
        }
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let r = info.rcMonitor;
        Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
    }
}

#[cfg(not(target_os = "windows"))]
fn cursor_monitor_rect() -> Option<(i32, i32, i32, i32)> {
    None
}

fn open_selection_window(app: &AppHandle, left: i32, top: i32, width: u32, height: u32) -> Result<(), String> {
    // The hint text goes into a corner of this monitor (relative to the selection window).
    let hint = cursor_monitor_rect()
        .map(|(x, y, w, h)| format!("&hint={},{},{},{}", x - left, y - top, w, h))
        .unwrap_or_default();
    close_window(app, "snip");
    let window = WebviewWindowBuilder::new(app, "snip", WebviewUrl::App(format!("index.html?mode=snip{hint}").into()))
        .title("Keyviz Snip")
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    // Move first so the window is on the right monitor (and DPI) before it is sized.
    for _ in 0..2 {
        let _ = window.set_position(PhysicalPosition::new(left, top));
        let _ = window.set_size(PhysicalSize::new(width, height));
    }
    window.show().map_err(|e| e.to_string())?;
    raise_topmost(&window);
    let _ = window.set_focus();
    Ok(())
}

/// macOS: `screencapture` of one physical-pixel rectangle as PNG bytes.
#[cfg(target_os = "macos")]
pub fn capture_png_mac(x: i32, y: i32, w: u32, h: u32, scale: f64, tag: usize) -> Result<Vec<u8>, String> {
    let file = std::env::temp_dir().join(format!("keyviz_snip_{}_{tag}.png", std::process::id()));
    let rect = format!(
        "{},{},{},{}",
        (f64::from(x) / scale).round(),
        (f64::from(y) / scale).round(),
        (f64::from(w) / scale).round(),
        (f64::from(h) / scale).round()
    );
    let status = std::process::Command::new("/usr/sbin/screencapture")
        .args(["-x", "-t", "png", "-R", &rect])
        .arg(&file)
        .status()
        .map_err(|e| e.to_string())?;
    let bytes = std::fs::read(&file);
    let _ = std::fs::remove_file(&file);
    match bytes {
        Ok(bytes) if status.success() => Ok(bytes),
        _ => Err("Screen capture failed. Allow Keyviz in System Settings > Privacy & Security > Screen Recording, then restart Keyviz".into()),
    }
}

/// macOS: freezes every monitor with `screencapture` and stitches them into one session
/// (physical pixels, same coordinate space the selection window uses).
#[cfg(target_os = "macos")]
fn capture_screen_mac(app: &AppHandle) -> Result<(i32, i32, u32, u32), String> {
    let monitors = app.available_monitors().map_err(|e| e.to_string())?;
    if monitors.is_empty() {
        return Err("No monitor found".into());
    }
    let left = monitors.iter().map(|m| m.position().x).min().unwrap_or(0);
    let top = monitors.iter().map(|m| m.position().y).min().unwrap_or(0);
    let right = monitors.iter().map(|m| m.position().x + m.size().width as i32).max().unwrap_or(0);
    let bottom = monitors.iter().map(|m| m.position().y + m.size().height as i32).max().unwrap_or(0);
    let (width, height) = ((right - left) as u32, (bottom - top) as u32);
    let mut composite = vec![0u32; width as usize * height as usize];
    let mut any_content = false;
    for (index, monitor) in monitors.iter().enumerate() {
        let scale = monitor.scale_factor().max(1.0);
        let (mx, my) = (monitor.position().x, monitor.position().y);
        let (mw, mh) = (monitor.size().width, monitor.size().height);
        let bytes = capture_png_mac(mx, my, mw, mh, scale, index)?;
        let (iw, ih, rgba) = export_io::decode_png(&bytes)?;
        if iw == 0 || ih == 0 {
            continue;
        }
        any_content = true;
        for y in 0..mh {
            let sy = ((u64::from(y) * u64::from(ih)) / u64::from(mh.max(1))) as usize;
            let dy = (my - top) as usize + y as usize;
            for x in 0..mw {
                let sx = ((u64::from(x) * u64::from(iw)) / u64::from(mw.max(1))) as usize;
                let p = (sy * iw as usize + sx) * 4;
                let dx = (mx - left) as usize + x as usize;
                composite[dy * width as usize + dx] =
                    (u32::from(rgba[p]) << 16) | (u32::from(rgba[p + 1]) << 8) | u32::from(rgba[p + 2]);
            }
        }
    }
    if !any_content {
        return Err("Screen capture failed".into());
    }
    set_session(SnipSession { left, top, width, height, raw: composite.clone(), composite, items: Vec::new(), dir: None });
    Ok((left, top, width, height))
}

#[tauri::command]
pub async fn snip_start(app: AppHandle, dir: Option<String>, history: Option<u32>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        eprintln!("SNIP requested");
        // The same key press can ask twice (several key routes): only the first one starts.
        static STARTING: AtomicBool = AtomicBool::new(false);
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                STARTING.store(false, Ordering::SeqCst);
            }
        }
        if STARTING.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let _reset = Reset;
        if is_open() {
            return Ok(());
        }
        // Keep the how-to bubble out of the picture (give the screen a moment to redraw).
        if crate::app::tool_hint::hide(&app) {
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        let overlay = {
            let state = app.state::<Mutex<crate::app::state::AppState>>();
            let state = state.lock().map_err(|e| e.to_string())?;
            state.drawing_overlay.clone()
        };
        #[cfg(target_os = "macos")]
        let (left, top, width, height) = {
            let _ = &overlay;
            capture_screen_mac(&app)?
        };
        #[cfg(not(target_os = "macos"))]
        let (left, top, width, height) = overlay.snip_capture()?;
        if let Ok(mut slot) = SESSION.lock() {
            if let Some(session) = slot.as_mut() {
                session.dir = dir.clone();
            }
        }
        eprintln!("SNIP STARTED {left},{top} {width}x{height}");
        ACTIVE.store(true, Ordering::Relaxed);
        HISTORY_LIMIT.store(history.unwrap_or(10).clamp(1, 50), Ordering::Relaxed);
        if let Ok(mut slot) = HISTORY_DIR.lock() {
            *slot = dir.clone();
        }
        if let Err(error) = open_selection_window(&app, left, top, width, height) {
            close_selection(&app);
            return Err(error);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

// ------------------------------------------------------------ capture history (webp files)

/// Where a captured image came from (screen pixels), stored next to it as `capture_history_NN.json`.
#[derive(Clone, Copy, Debug, Serialize, serde::Deserialize, PartialEq)]
pub struct HistoryMeta {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// The "default save location" setting in use by the open selection window.
static HISTORY_DIR: Mutex<Option<String>> = Mutex::new(None);

fn history_path(dir: &std::path::Path, number: u32) -> std::path::PathBuf {
    dir.join(format!("capture_history_{number:02}.webp"))
}

/// One file for the positions of all history images (newest first).
fn history_index_path(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join("capture_history.json")
}

fn read_index(dir: &std::path::Path) -> Vec<HistoryMeta> {
    std::fs::read(history_index_path(dir))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn encode_webp(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if rgba.len() != width as usize * height as usize * 4 {
        return Err("WebP buffer size does not match the image size".into());
    }
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out)
        .encode(rgba, width, height, image_webp::ColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

fn decode_webp(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let (width, height) = decoder.dimensions();
    let size = decoder.output_buffer_size().ok_or("The image is too large")?;
    let mut buffer = vec![0u8; size];
    decoder.read_image(&mut buffer).map_err(|e| e.to_string())?;
    if decoder.has_alpha() {
        return Ok((width, height, buffer));
    }
    let mut rgba = Vec::with_capacity(buffer.len() / 3 * 4);
    for pixel in buffer.chunks_exact(3) {
        rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
    }
    Ok((width, height, rgba))
}

/// Stores a new capture as `capture_history_01.webp`; older ones move up by one number
/// (02, 03, ...), anything beyond `limit` is deleted, and `capture_history.json` (one file for
/// all positions, newest first) is updated.
fn history_push(
    dir: &std::path::Path,
    limit: u32,
    meta: HistoryMeta,
    rgba: &[u8],
) -> Result<(), String> {
    let limit = limit.clamp(1, 50);
    let bytes = encode_webp(meta.width, meta.height, rgba)?;
    let _guard = HISTORY_LOCK.lock().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // Delete numbers beyond the limit (the limit may have been lowered), then shift up.
    for number in limit..=50 {
        let _ = std::fs::remove_file(history_path(dir, number));
    }
    for number in (1..limit).rev() {
        let from = history_path(dir, number);
        if from.exists() {
            let to = history_path(dir, number + 1);
            let _ = std::fs::remove_file(&to);
            let _ = std::fs::rename(&from, &to);
        }
    }
    std::fs::write(history_path(dir, 1), bytes).map_err(|e| e.to_string())?;
    let mut index = read_index(dir);
    index.insert(0, meta);
    index.truncate(limit as usize);
    let json = serde_json::to_vec(&index).map_err(|e| e.to_string())?;
    std::fs::write(history_index_path(dir), json).map_err(|e| e.to_string())
}

fn history_read(dir: &std::path::Path, limit: u32, number: u32) -> Result<Vec<u8>, String> {
    if number < 1 || number > limit.clamp(1, 50) {
        return Err("No older capture".into());
    }
    let _guard = HISTORY_LOCK.lock().map_err(|e| e.to_string())?;
    std::fs::read(history_path(dir, number)).map_err(|_| "No older capture".to_string())
}

fn history_meta(dir: &std::path::Path, limit: u32, number: u32) -> Result<HistoryMeta, String> {
    if number < 1 || number > limit.clamp(1, 50) {
        return Err("No older capture".into());
    }
    let _guard = HISTORY_LOCK.lock().map_err(|e| e.to_string())?;
    read_index(dir).get(number as usize - 1).copied().ok_or_else(|| "No older capture".to_string())
}

/// True when the folder holds any capture history file.
pub fn history_exists(dir: &std::path::Path) -> bool {
    history_index_path(dir).exists() || (1..=50).any(|number| history_path(dir, number).exists())
}

/// Deletes every `capture_history_NN.webp` / `.json` in the folder.
pub fn history_clear(dir: &std::path::Path) {
    let _guard = HISTORY_LOCK.lock();
    for number in 1..=99 {
        let _ = std::fs::remove_file(history_path(dir, number));
    }
    let _ = std::fs::remove_file(history_index_path(dir));
}

fn history_dir(app: &AppHandle) -> std::path::PathBuf {
    let configured = HISTORY_DIR.lock().ok().and_then(|slot| slot.clone());
    export_io::export_directory(app, configured.as_deref())
}

/// Keeps a copy of a captured region in the save folder without delaying the action.
fn remember_capture(app: &AppHandle, meta: HistoryMeta, rgba: Vec<u8>) {
    let dir = history_dir(app);
    let limit = HISTORY_LIMIT.load(Ordering::Relaxed);
    std::thread::spawn(move || {
        if let Err(error) = history_push(&dir, limit, meta, &rgba) {
            crate::app::diagnostics::record_event(format!("Could not keep the capture history: {error}"));
        }
    });
}

/// History image `number` (1 = newest) as WebP, for the selection window (`,` / `.` keys).
#[tauri::command]
pub fn snip_history_image(app: AppHandle, number: u32) -> Result<Response, String> {
    history_read(&history_dir(&app), HISTORY_LIMIT.load(Ordering::Relaxed), number).map(Response::new)
}

/// Where history image `number` was captured, in pixels of the frozen screen now shown (can lie
/// outside it when the screen layout changed).
#[derive(Serialize)]
pub struct HistoryInfo {
    pub x: i64,
    pub y: i64,
    pub w: u32,
    pub h: u32,
}

#[tauri::command]
pub fn snip_history_info(app: AppHandle, number: u32) -> Result<HistoryInfo, String> {
    let meta = history_meta(&history_dir(&app), HISTORY_LIMIT.load(Ordering::Relaxed), number)?;
    let (left, top) = with_session(|session| Ok((session.left, session.top)))?;
    Ok(HistoryInfo {
        x: i64::from(meta.left) - i64::from(left),
        y: i64::from(meta.top) - i64::from(top),
        w: meta.width,
        h: meta.height,
    })
}

/// Pins or copies a past capture ("pin" | "copy") and closes the selection window.
#[tauri::command]
pub async fn snip_history_action(app: AppHandle, number: u32, kind: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = history_dir(&app);
        let limit = HISTORY_LIMIT.load(Ordering::Relaxed);
        let bytes = history_read(&dir, limit, number)?;
        let (width, height, rgba) = decode_webp(&bytes)?;
        match kind.as_str() {
            "copy" => copy_rgba(width, height, rgba)?,
            "pin" => {
                let meta = history_meta(&dir, limit, number)?;
                let save_dir = HISTORY_DIR.lock().ok().and_then(|slot| slot.clone());
                create_note(&app, meta.left, meta.top, width, height, rgba, save_dir)?;
            }
            _ => return Err("Unknown snip action".into()),
        }
        close_selection(&app);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The frozen screen (PNG) for the selection window to show.
#[tauri::command]
pub fn snip_get_image() -> Result<Response, String> {
    let png = with_session(|session| {
        export_io::encode_png(session.width, session.height, &session.region_rgba(session.full()))
    })?;
    Ok(Response::new(png))
}

#[tauri::command]
pub fn snip_cancel(app: AppHandle) {
    close_selection(&app);
}

#[derive(Serialize)]
pub struct SnipResult {
    pub path: Option<String>,
}

/// `kind`: "png" | "json" | "copy" | "pin". The region is in image pixels.
#[tauri::command]
pub async fn snip_action(app: AppHandle, kind: String, x: f64, y: f64, w: f64, h: f64) -> Result<SnipResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (region, left, top, dir) = with_session(|session| {
            Ok((session.clamp(x, y, w, h)?, session.left, session.top, session.dir.clone()))
        })?;
        match kind.as_str() {
            "png" => {
                let rgba = with_session(|session| Ok(session.region_rgba(region)))?;
                remember_capture(&app, HistoryMeta { left: left + region.x as i32, top: top + region.y as i32, width: region.w, height: region.h }, rgba.clone());
                let path = save_png(&app, dir.as_deref(), region.w, region.h, &rgba)?;
                Ok(SnipResult { path: Some(path) })
            }
            "json" => {
                // The history keeps the picture of the region (drawings included), like PNG.
                let rgba = with_session(|session| Ok(session.region_rgba(region)))?;
                remember_capture(&app, HistoryMeta { left: left + region.x as i32, top: top + region.y as i32, width: region.w, height: region.h }, rgba);
                let bytes = with_session(|session| session.region_json(region))?;
                let directory = export_io::export_directory(&app, dir.as_deref());
                let path = export_io::write_numbered(&directory, &crate::app::native_drawing::snip_date(), "json", &bytes)?;
                Ok(SnipResult { path: Some(path.to_string_lossy().into_owned()) })
            }
            "copy" => {
                let rgba = with_session(|session| Ok(session.region_rgba(region)))?;
                remember_capture(&app, HistoryMeta { left: left + region.x as i32, top: top + region.y as i32, width: region.w, height: region.h }, rgba.clone());
                copy_rgba(region.w, region.h, rgba)?;
                close_selection(&app);
                Ok(SnipResult { path: None })
            }
            "pin" => {
                let rgba = with_session(|session| Ok(session.region_rgba(region)))?;
                remember_capture(&app, HistoryMeta { left: left + region.x as i32, top: top + region.y as i32, width: region.w, height: region.h }, rgba.clone());
                create_note(&app, left + region.x as i32, top + region.y as i32, region.w, region.h, rgba, dir)?;
                close_selection(&app);
                Ok(SnipResult { path: None })
            }
            _ => Err("Unknown snip action".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

fn save_png(app: &AppHandle, dir: Option<&str>, w: u32, h: u32, rgba: &[u8]) -> Result<String, String> {
    let png = export_io::encode_png(w, h, rgba)?;
    let directory = export_io::export_directory(app, dir);
    let path = export_io::write_numbered(&directory, &crate::app::native_drawing::snip_date(), "png", &png)?;
    crate::app::diagnostics::record_event(format!("Saved screenshot to {}", path.display()));
    Ok(path.to_string_lossy().into_owned())
}

// ---------------------------------------------------------------- sticky notes

struct Note {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    png: Vec<u8>,
    dir: Option<String>,
}

fn notes() -> &'static Mutex<HashMap<u32, Note>> {
    static NOTES: OnceLock<Mutex<HashMap<u32, Note>>> = OnceLock::new();
    NOTES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn note_label(id: u32) -> String {
    format!("pin-{id}")
}

fn create_note(app: &AppHandle, left: i32, top: i32, w: u32, h: u32, rgba: Vec<u8>, dir: Option<String>) -> Result<(), String> {
    let png = export_io::encode_png(w, h, &rgba)?;
    let id = NEXT_NOTE.fetch_add(1, Ordering::Relaxed);
    notes()
        .lock()
        .map_err(|e| e.to_string())?
        .insert(id, Note { width: w, height: h, rgba, png, dir });
    let url = format!("index.html?mode=pin&id={id}");
    let built = WebviewWindowBuilder::new(app, note_label(id), WebviewUrl::App(url.into()))
        .title("Keyviz Note")
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(true)
        .visible(false)
        .build();
    let window = match built {
        Ok(window) => window,
        Err(error) => {
            let _ = notes().lock().map(|mut map| map.remove(&id));
            return Err(error.to_string());
        }
    };
    for _ in 0..2 {
        let _ = window.set_position(PhysicalPosition::new(left, top));
        let _ = window.set_size(PhysicalSize::new(w, h));
    }
    window.show().map_err(|e| e.to_string())?;
    raise_topmost(&window);
    Ok(())
}

/// macOS: opens a Keyviz drawing/screenshot JSON as a pinned note (the screen crop only;
/// drawn objects need the drawing canvas, which macOS does not have yet).
#[cfg(target_os = "macos")]
pub fn open_json_as_note(app: &AppHandle, path: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Cannot read file: {e}"))?;
    let document: Value = serde_json::from_str(&text).map_err(|e| format!("Invalid JSON: {e}"))?;
    if document["format"].as_str() != Some(export_io::JSON_FORMAT) {
        return Err("This is not a Keyviz drawing file".into());
    }
    let data = document["image"]["data"].as_str().ok_or("This file has no screenshot")?;
    let bytes = export_io::base64_to_bytes(data)?;
    let (w, h, rgba) = export_io::decode_png(&bytes)?;
    let region = &document["image"]["region"];
    let (origin_x, origin_y) = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| (m.position().x, m.position().y))
        .unwrap_or((0, 0));
    let left = origin_x + region["x"].as_i64().unwrap_or(40) as i32;
    let top = origin_y + region["y"].as_i64().unwrap_or(40) as i32;
    create_note(app, left, top, w, h, rgba, None)?;
    Ok(std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default())
}

#[tauri::command]
pub fn snip_note_image(id: u32) -> Result<Response, String> {
    let map = notes().lock().map_err(|e| e.to_string())?;
    let note = map.get(&id).ok_or("This note no longer exists")?;
    Ok(Response::new(note.png.clone()))
}

#[tauri::command]
pub fn snip_note_close(app: AppHandle, id: u32) {
    if let Ok(mut map) = notes().lock() {
        map.remove(&id);
    }
    close_window(&app, &note_label(id));
}

/// Closes every pinned note at once.
#[tauri::command]
pub fn snip_note_close_all(app: AppHandle) {
    let ids: Vec<u32> = match notes().lock() {
        Ok(mut map) => map.drain().map(|(id, _)| id).collect(),
        Err(_) => return,
    };
    for id in ids {
        close_window(&app, &note_label(id));
    }
}

#[tauri::command]
pub fn snip_note_copy(id: u32) -> Result<(), String> {
    let (w, h, rgba) = {
        let map = notes().lock().map_err(|e| e.to_string())?;
        let note = map.get(&id).ok_or("This note no longer exists")?;
        (note.width, note.height, note.rgba.clone())
    };
    copy_rgba(w, h, rgba)
}

#[tauri::command]
pub async fn snip_note_save(app: AppHandle, id: u32) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (w, h, rgba, dir) = {
            let map = notes().lock().map_err(|e| e.to_string())?;
            let note = map.get(&id).ok_or("This note no longer exists")?;
            (note.width, note.height, note.rgba.clone(), note.dir.clone())
        };
        save_png(&app, dir.as_deref(), w, h, &rgba)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lets the user drag the note: the page calls this on mouse down.
#[tauri::command]
pub fn snip_note_drag(app: AppHandle, id: u32) {
    if let Some(window) = app.get_webview_window(&note_label(id)) {
        let _ = window.start_dragging();
    }
}

/// New width for one wheel step: 10 % per notch, between 64 px and four times the original
/// (and never wider than 8000 px).
pub fn zoomed_width(current: f64, original: f64, steps: f64) -> f64 {
    let min = 64.0_f64.min(original);
    let max = (original * 4.0).min(8000.0).max(min);
    (current * 1.1_f64.powf(steps)).clamp(min, max)
}

/// Mouse wheel over a note: resizes it, keeping the point under the pointer fixed.
/// `steps` > 0 grows; `x`/`y` are the pointer position inside the page (CSS pixels).
#[tauri::command]
pub fn snip_note_zoom(app: AppHandle, id: u32, steps: f64, x: f64, y: f64) -> Result<(), String> {
    let (original_w, original_h) = {
        let map = notes().lock().map_err(|e| e.to_string())?;
        let note = map.get(&id).ok_or("This note no longer exists")?;
        (f64::from(note.width), f64::from(note.height))
    };
    let window = app.get_webview_window(&note_label(id)).ok_or("This note is closed")?;
    let size = window.outer_size().map_err(|e| e.to_string())?;
    let position = window.outer_position().map_err(|e| e.to_string())?;
    let scale = window.scale_factor().unwrap_or(1.0);
    let new_w = zoomed_width(f64::from(size.width), original_w, steps).round();
    let ratio = new_w / f64::from(size.width.max(1));
    if (ratio - 1.0).abs() < 1e-6 {
        return Ok(());
    }
    let new_h = (original_h * new_w / original_w).round().max(1.0);
    // Pointer position in screen pixels relative to the window, kept fixed while scaling.
    let (px, py) = (x * scale, y * scale);
    let new_x = f64::from(position.x) + px - px * ratio;
    let new_y = f64::from(position.y) + py - py * ratio;
    let _ = window.set_position(PhysicalPosition::new(new_x.round() as i32, new_y.round() as i32));
    let _ = window.set_size(PhysicalSize::new(new_w as u32, new_h as u32));
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn capture_history_keeps_newest_first_and_limit() {
        let dir = std::env::temp_dir().join(format!("keyviz-history-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for shade in 1..=4u8 {
            history_push(&dir, 3, HistoryMeta { left: i32::from(shade), top: 0, width: 1, height: 1 }, &[shade, 0, 0, 255]).unwrap();
        }
        assert!(history_path(&dir, 3).exists());
        assert!(!history_path(&dir, 4).exists());
        assert!(history_read(&dir, 3, 1).is_ok());
        assert_eq!(history_meta(&dir, 3, 1).unwrap().left, 4);
        assert_eq!(history_meta(&dir, 3, 3).unwrap().left, 2);
        assert!(history_read(&dir, 3, 4).is_err());
        let (w, h, rgba) = decode_webp(&history_read(&dir, 3, 1).unwrap()).unwrap();
        assert_eq!((w, h, rgba.len()), (1, 1, 4));
        assert!(history_exists(&dir));
        assert!(history_read(&dir, 3, 0).is_err());
        // Lowering the limit removes the older files.
        history_push(&dir, 2, HistoryMeta { left: 9, top: 0, width: 1, height: 1 }, &[9, 0, 0, 255]).unwrap();
        assert!(!history_path(&dir, 3).exists());
        history_clear(&dir);
        assert!(!history_exists(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    fn session() -> SnipSession {
        // 4 x 3 screen, pixel value = 0x00RRGGBB with R = x, G = y, B = 9.
        let mut composite = Vec::new();
        let mut raw = Vec::new();
        for y in 0..3u32 {
            for x in 0..4u32 {
                composite.push((x << 16) | (y << 8) | 9);
                raw.push((x << 16) | (y << 8) | 7);
            }
        }
        SnipSession {
            left: 100,
            top: 50,
            width: 4,
            height: 3,
            composite,
            raw,
            items: vec![
                SnipItem { left: 0, top: 0, right: 1, bottom: 1, json: json!({"id": "inside"}) },
                SnipItem { left: 3, top: 2, right: 4, bottom: 3, json: json!({"id": "outside"}) },
            ],
            dir: None,
        }
    }

    #[test]
    fn clamp_rounds_outward_and_limits_to_the_screen() {
        let s = session();
        assert_eq!(s.clamp(0.4, 0.6, 1.2, 1.1).unwrap(), Region { x: 0, y: 0, w: 2, h: 2 });
        assert_eq!(s.clamp(-5.0, -5.0, 100.0, 100.0).unwrap(), s.full());
        assert!(s.clamp(10.0, 10.0, 5.0, 5.0).is_err());
        assert!(s.clamp(1.0, 1.0, 0.0, 0.0).is_err());
    }

    #[test]
    fn region_rgba_crops_the_composite() {
        let s = session();
        let rgba = s.region_rgba(Region { x: 1, y: 1, w: 2, h: 1 });
        assert_eq!(rgba, vec![1, 1, 9, 255, 2, 1, 9, 255]);
    }

    #[test]
    fn region_json_keeps_raw_pixels_and_only_nearby_objects() {
        let s = session();
        let bytes = s.region_json(Region { x: 0, y: 0, w: 2, h: 2 }).unwrap();
        let document: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(document["format"], export_io::JSON_FORMAT);
        assert_eq!(document["monitor"]["width"], 4);
        assert_eq!(document["image"]["region"], json!({"x": 0, "y": 0, "width": 2, "height": 2}));
        assert_eq!(document["drawings"].as_array().unwrap().len(), 1);
        assert_eq!(document["drawings"][0]["id"], "inside");
        let png = export_io::base64_to_bytes(document["image"]["data"].as_str().unwrap()).unwrap();
        let (w, h, rgba) = export_io::decode_png(&png).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(&rgba[0..4], &[0, 0, 7, 255]);
    }

    #[test]
    fn note_zoom_steps_and_limits() {
        assert!((zoomed_width(100.0, 100.0, 1.0) - 110.0).abs() < 1e-9);
        assert!(zoomed_width(100.0, 100.0, -1.0) < 100.0);
        assert_eq!(zoomed_width(390.0, 100.0, 5.0), 400.0);
        assert_eq!(zoomed_width(70.0, 100.0, -10.0), 64.0);
        // A note smaller than the minimum never grows its lower limit above its own size.
        assert_eq!(zoomed_width(40.0, 40.0, -3.0), 40.0);
    }
}
