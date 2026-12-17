// Local magnifier ("lens"). Included into `platform` (see native_drawing.rs).
//
// Instead of scaling the whole screen, a small click-through window (circle or rounded rectangle)
// floats next to the pointer and shows the desktop around it magnified. It is a live view of the
// real screen (drawing overlay included), so every tool keeps working underneath. The lens window
// is excluded from screen capture, otherwise it would magnify itself.

use std::sync::atomic::AtomicU8;

/// 0 = whole screen, 1 = circle lens, 2 = rounded-rectangle lens (set from the settings).
static ZOOM_LENS_SHAPE: AtomicU8 = AtomicU8::new(0);

pub fn set_zoom_lens(shape: u8) {
    ZOOM_LENS_SHAPE.store(shape.min(2), Ordering::Relaxed);
}

struct LensWindow {
    hwnd: HWND,
    shape: u8,
    size: (i32, i32),
    shown: bool,
    /// Cursor, level and tick of the last picture, to skip identical redraws.
    last: Option<(i32, i32, i64)>,
    ticks: u32,
    /// Level shown last, and until when the level badge stays visible after a change.
    prev_level: Option<i64>,
    badge_until: Option<std::time::Instant>,
}

/// Transparent margin around the lens that carries the soft shadow.
const LENS_MARGIN: i32 = 16;

unsafe extern "system" fn lens_window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, message, wparam, lparam)
}

/// The pointer highlight ring is a window of its own; keep it out of the magnified picture
/// while a lens is up (and back in recordings afterwards).
unsafe fn exclude_ring_from_capture(exclude: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetWindowDisplayAffinity, WINDOW_DISPLAY_AFFINITY};
    let class_name = wide("KeyvizNativeCursorOverlay");
    let ring = FindWindowW(PCWSTR(class_name.as_ptr()), PCWSTR::null());
    if ring.0 != 0 {
        let _ = SetWindowDisplayAffinity(ring, WINDOW_DISPLAY_AFFINITY(if exclude { 0x11 } else { 0 }));
    }
}

/// Lens size in pixels for the monitor it is shown on.
fn lens_size(shape: u8, monitor: &RECT) -> (i32, i32) {
    let height = (((monitor.bottom - monitor.top) as f64) * 0.26).clamp(200.0, 420.0) as i32;
    if shape == 1 {
        let diameter = (f64::from(height) * 1.1) as i32;
        (diameter, diameter)
    } else {
        ((f64::from(height) * 1.5) as i32, height)
    }
}

unsafe fn create_lens_window(shape: u8, monitor: &RECT) -> Option<LensWindow> {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WINDOW_DISPLAY_AFFINITY};
    let class_name = wide("KeyvizZoomLens");
    let module = GetModuleHandleW(None).ok()?;
    let window_class = WNDCLASSW {
        lpfnWndProc: Some(lens_window_proc),
        hInstance: module,
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    // Registering twice fails harmlessly: the class already exists.
    RegisterClassW(&window_class);
    let size = lens_size(shape, monitor);
    let name = wide("Keyviz zoom lens");
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        PCWSTR(class_name.as_ptr()),
        PCWSTR(name.as_ptr()),
        WS_POPUP,
        -32000, -32000, size.0 + 2 * LENS_MARGIN, size.1 + 2 * LENS_MARGIN,
        HWND(0), None, module, None,
    );
    if hwnd.0 == 0 {
        record_error(format!("Zoom lens window failed: {}", std::io::Error::last_os_error()));
        return None;
    }
    // WDA_EXCLUDEFROMCAPTURE: the lens must not magnify itself.
    if !SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(0x11)).as_bool() {
        record_error("Zoom lens: window capture exclusion is unavailable (needs Windows 10 2004 or newer)");
        DestroyWindow(hwnd);
        return None;
    }
    Some(LensWindow { hwnd, shape, size, shown: false, last: None, ticks: 0, prev_level: None, badge_until: None })
}

unsafe fn destroy_lens_window(lens: LensWindow) {
    exclude_ring_from_capture(false);
    DestroyWindow(lens.hwnd);
}

/// Signed distance of a pixel center to the lens outline (negative inside).
fn lens_distance(shape: u8, size: (i32, i32), x: f64, y: f64) -> f64 {
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let (cx, cy) = (w / 2.0, h / 2.0);
    if shape == 1 {
        return ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - w.min(h) / 2.0;
    }
    let radius = (h * 0.12).max(18.0);
    let qx = (x - cx).abs() - (cx - radius);
    let qy = (y - cy).abs() - (cy - radius);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius
}

/// Draws the magnified picture around the pointer and puts the lens beside it.
unsafe fn render_lens(zoom: &mut ZoomSession) {
    use windows::Win32::Graphics::Gdi::{
        BitBlt, RoundRect, SetStretchBltMode, SetTextColor, StretchBlt, CAPTUREBLT, HALFTONE, ROP_CODE, SRCCOPY,
    };
    let Some(lens) = zoom.lens.as_mut() else { return };
    lens.ticks = lens.ticks.wrapping_add(1);
    let level_key = (zoom.level * 100.0) as i64;
    let now = std::time::Instant::now();
    if let Some(previous) = lens.prev_level {
        if previous != level_key {
            lens.badge_until = Some(now + std::time::Duration::from_secs(3));
        }
    }
    lens.prev_level = Some(level_key);
    if lens.badge_until.is_some_and(|until| now >= until) {
        lens.badge_until = None;
        lens.last = None;
    }
    let badge = lens.badge_until.is_some();
    let key = (zoom.cursor.x, zoom.cursor.y, level_key + if badge { 1_000_000 } else { 0 });
    // Redraw when the pointer or level changed, and now and then because the screen content moves.
    if lens.last == Some(key) && lens.ticks % 8 != 0 {
        return;
    }
    lens.last = Some(key);
    exclude_ring_from_capture(true);

    let (w, h) = lens.size;
    let m = LENS_MARGIN;
    let (tw, th) = (w + 2 * m, h + 2 * m);
    let level = zoom.level.max(1.0);
    let sw = ((f64::from(w) / level).ceil() as i32 + 1).max(2);
    let sh = ((f64::from(h) / level).ceil() as i32 + 1).max(2);
    let Ok(source) = DibSurface::new(sw, sh) else { return };
    let Ok(target) = DibSurface::new(tw, th) else {
        source.free();
        return;
    };
    let screen_dc = GetDC(HWND(0));
    if screen_dc.0 == 0 {
        source.free();
        target.free();
        return;
    }
    let _ = BitBlt(
        source.hdc(), 0, 0, sw, sh, screen_dc,
        zoom.cursor.x - sw / 2, zoom.cursor.y - sh / 2,
        ROP_CODE(SRCCOPY.0 | CAPTUREBLT.0),
    );
    SetStretchBltMode(target.hdc(), HALFTONE);
    let _ = StretchBlt(target.hdc(), m, m, w, h, source.hdc(), 0, 0, sw, sh, SRCCOPY);
    source.free();

    // Level badge (bottom center), only for 3 seconds after a change; drawn with GDI before the mask.
    if badge {
    let label: Vec<u16> = format!("{}\u{00d7}", if (level.fract()).abs() < 1e-6 { format!("{level:.0}") } else { format!("{level:.1}") })
        .encode_utf16().collect();
    let font = CreateFontW(-(h / 14).clamp(14, 24), 0, 0, 0, 700, 0, 0, 0, 0, 0, 0, 5, 0,
        PCWSTR(wide("Segoe UI").as_ptr()));
    let old_font = SelectObject(target.hdc(), font);
    let mut extent = SIZE::default();
    let _ = GetTextExtentPoint32W(target.hdc(), &label, &mut extent);
    let (bw, bh) = (extent.cx + 22, extent.cy + 8);
    let (bx, by) = (m + (w - bw) / 2, m + h - bh - if lens.shape == 1 { h / 9 } else { 14 });
    let brush = CreateSolidBrush(COLORREF(0x0033_221b));
    let old_brush = SelectObject(target.hdc(), brush);
    let old_pen = SelectObject(target.hdc(), GetStockObject(NULL_PEN));
    let _ = RoundRect(target.hdc(), bx, by, bx + bw, by + bh, bh, bh);
    SelectObject(target.hdc(), old_pen);
    SelectObject(target.hdc(), old_brush);
    DeleteObject(brush);
    SetBkMode(target.hdc(), TRANSPARENT);
    SetTextColor(target.hdc(), COLORREF(0x00ff_ffff));
    let _ = TextOutW(target.hdc(), bx + 11, by + 4, &label);
    SelectObject(target.hdc(), old_font);
    DeleteObject(font);
    }
    GdiFlush();

    // Shape mask, light-gray border and soft shadow, written as premultiplied ARGB.
    let pixels = target.pixels();
    let shape = lens.shape;
    for y in 0..th {
        for x in 0..tw {
            let distance = lens_distance(shape, (w, h), f64::from(x - m) + 0.5, f64::from(y - m) + 0.5);
            let coverage = (0.5 - distance).clamp(0.0, 1.0);
            let pixel = &mut pixels[(y * tw + x) as usize];
            if coverage <= 0.0 {
                // Shadow: the lens shape pushed 3 px down and blurred over the margin.
                let shadow_distance = lens_distance(shape, (w, h), f64::from(x - m) + 0.5, f64::from(y - m) - 3.0 + 0.5);
                let falloff = (1.0 - shadow_distance / f64::from(m)).clamp(0.0, 1.0);
                let alpha = (falloff * falloff * 0.26 * 255.0) as u32;
                *pixel = alpha << 24;
                continue;
            }
            let (mut r, mut g, mut b) = ((*pixel >> 16) & 0xff, (*pixel >> 8) & 0xff, *pixel & 0xff);
            // Light-gray border, 3 px wide, just inside the edge.
            let band = (distance + 3.0).clamp(0.0, 1.0);
            if band > 0.0 {
                let mix = |c: u32, to: u32| (f64::from(c) * (1.0 - band) + f64::from(to) * band) as u32;
                (r, g, b) = (mix(r, 0xd4), mix(g, 0xd7), mix(b, 0xdd));
            }
            let alpha = (coverage * 255.0) as u32;
            *pixel = (alpha << 24)
                | (((f64::from(r) * coverage) as u32) << 16)
                | (((f64::from(g) * coverage) as u32) << 8)
                | ((f64::from(b) * coverage) as u32);
        }
    }

    // Beside the pointer: up and to the right, flipped when it would leave the monitor.
    let monitor = zoom.rect;
    let gap = 30;
    let mut x = zoom.cursor.x + gap;
    let mut y = zoom.cursor.y - h - gap;
    if x + w > monitor.right { x = zoom.cursor.x - w - gap; }
    if y < monitor.top { y = zoom.cursor.y + gap; }
    x = x.clamp(monitor.left, (monitor.right - w).max(monitor.left));
    y = y.clamp(monitor.top, (monitor.bottom - h).max(monitor.top));

    let destination = WinPoint { x: x - m, y: y - m };
    let size = SIZE { cx: tw, cy: th };
    let origin = WinPoint { x: 0, y: 0 };
    let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    let updated = UpdateLayeredWindow(
        lens.hwnd, screen_dc, Some(&destination), Some(&size), target.hdc(), Some(&origin),
        COLORREF(0), Some(&blend), ULW_ALPHA,
    );
    ReleaseDC(HWND(0), screen_dc);
    target.free();
    if !updated.as_bool() {
        record_error(format!("Zoom lens UpdateLayeredWindow failed: {}", std::io::Error::last_os_error()));
        return;
    }
    if !lens.shown {
        lens.shown = true;
        let _ = SetWindowPos(lens.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}
