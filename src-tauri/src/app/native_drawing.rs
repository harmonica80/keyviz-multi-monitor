#[cfg(target_os = "windows")]
mod platform {
    use std::{
        collections::VecDeque,
        ffi::c_void,
        iter::once,
        mem::size_of,
        sync::{
            mpsc::{self, Receiver, Sender},
            Mutex, OnceLock,
        },
        thread,
        time::{Duration, Instant},
    };

    use crate::app::diagnostics::{record_error, record_event};
    use crate::app::native_loop::{wait_for_input, WakeHandle, WakingSender, SAFETY_TIMEOUT_MS};
    use serde::Serialize;
    use tauri::{AppHandle, Emitter, Manager};
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::{
                COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT as WinPoint, RECT, SIZE, WPARAM,
            },
            Graphics::Gdi::{
                BeginPaint, CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW,
                CreatePen, CreateSolidBrush, CreatedHDC, DeleteDC, DeleteObject, Ellipse, EndPaint,
                GetDC, GetStockObject, GetTextExtentPoint32W, GdiFlush, LineTo, MoveToEx, Polygon, Rectangle,
                ReleaseDC, SelectObject, SetBkMode, SetViewportOrgEx, TextOutW, AC_SRC_ALPHA,
                BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
                HGDIOBJ, HOLLOW_BRUSH, NULL_PEN, PAINTSTRUCT, PS_DOT, PS_SOLID, TRANSPARENT,
            },
            System::LibraryLoader::GetModuleHandleW,
            UI::{
                Input::KeyboardAndMouse::{
                    GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, SetFocus, VK_BACK, VK_ESCAPE, VK_RETURN,
                },
                WindowsAndMessaging::{
                    CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyCursor,
                    DestroyWindow, DispatchMessageW, GetAncestor, GetWindowLongPtrW, LoadCursorW, PeekMessageW,
                    RegisterClassW, SetCursor, SetWindowLongPtrW, SetWindowPos, ShowWindow, IsWindowVisible,
                    TranslateMessage, UpdateLayeredWindow, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW,
                    GA_ROOT, GWLP_USERDATA, GWL_EXSTYLE, HCURSOR, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST,
                    ICONINFO, IDC_ARROW, IDC_CROSS, IDC_IBEAM, MSG, PM_NOREMOVE, PM_REMOVE,
                    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, SET_WINDOW_POS_FLAGS,
                    WM_APP, WM_CHAR, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_KEYDOWN,
                    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST,
                    WM_PAINT, WM_SETCURSOR, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
                    WS_POPUP,
                },
            },
        },
    };

    const TRANSPARENT_KEY: COLORREF = COLORREF(1 | (2 << 8) | (3 << 16));
    const TRANSPARENT_PIXEL: u32 = 0x0001_0203;
    const WM_APP_COMMIT_TEXT: u32 = WM_APP + 1;
    const WM_APP_CANCEL_TEXT: u32 = WM_APP + 2;
    const NON_ANTIALIASED_FONT_QUALITY: u32 = 3;
    const TEXT_PADDING: i32 = 8;
    const MK_LBUTTON_MASK: usize = 0x0001;
    const ERASER_WIDTH_MULTIPLIER: i32 = 12;
    const SELECTION_HANDLE_SIZE: i32 = 7;
    const ROTATION_HANDLE_OFFSET: i32 = 24;

    include!("drawing_radial.rs");
    include!("drawing_radial_render.rs");
    include!("drawing_export.rs");
    include!("drawing_lens.rs");
    include!("drawing_zoom.rs");
    include!("drawing_snip.rs");
    include!("drawing_mosaic.rs");
    include!("drawing_extras.rs");

    #[repr(C)]
    struct GdiplusStartupInput {
        version: u32,
        debug_event_callback: *mut c_void,
        suppress_background_thread: i32,
        suppress_external_codecs: i32,
    }

    #[link(name = "gdiplus")]
    extern "system" {
        fn GdiplusStartup(
            token: *mut usize,
            input: *const GdiplusStartupInput,
            output: *mut c_void,
        ) -> i32;
        fn GdipCreateFromHDC(hdc: HDC, graphics: *mut *mut c_void) -> i32;
        fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
        fn GdipSetSmoothingMode(graphics: *mut c_void, mode: i32) -> i32;
        fn GdipSetPixelOffsetMode(graphics: *mut c_void, mode: i32) -> i32;
        fn GdipSetCompositingMode(graphics: *mut c_void, mode: i32) -> i32;
        fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut *mut c_void) -> i32;
        fn GdipDeletePen(pen: *mut c_void) -> i32;
        fn GdipSetPenStartCap(pen: *mut c_void, cap: i32) -> i32;
        fn GdipSetPenEndCap(pen: *mut c_void, cap: i32) -> i32;
        fn GdipSetPenLineJoin(pen: *mut c_void, join: i32) -> i32;
        fn GdipDrawLineI(
            graphics: *mut c_void,
            pen: *mut c_void,
            x1: i32,
            y1: i32,
            x2: i32,
            y2: i32,
        ) -> i32;
        fn GdipDrawRectangleI(
            graphics: *mut c_void,
            pen: *mut c_void,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
        ) -> i32;
        fn GdipDrawEllipseI(
            graphics: *mut c_void,
            pen: *mut c_void,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
        ) -> i32;
        fn GdipDrawPolygonI(
            graphics: *mut c_void,
            pen: *mut c_void,
            points: *const WinPoint,
            count: i32,
        ) -> i32;
        fn GdipCreatePath(fill_mode: i32, path: *mut *mut c_void) -> i32;
        fn GdipAddPathLineI(path: *mut c_void, x1: i32, y1: i32, x2: i32, y2: i32) -> i32;
        fn GdipAddPathBezier(
            path: *mut c_void,
            x1: f32,
            y1: f32,
            x2: f32,
            y2: f32,
            x3: f32,
            y3: f32,
            x4: f32,
            y4: f32,
        ) -> i32;
        fn GdipDrawPath(graphics: *mut c_void, pen: *mut c_void, path: *mut c_void) -> i32;
        fn GdipDeletePath(path: *mut c_void) -> i32;
        fn GdipCreateSolidFill(color: u32, brush: *mut *mut c_void) -> i32;
        fn GdipDeleteBrush(brush: *mut c_void) -> i32;
        fn GdipFillEllipseI(
            graphics: *mut c_void,
            brush: *mut c_void,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
        ) -> i32;
        fn GdipFillPolygonI(
            graphics: *mut c_void,
            brush: *mut c_void,
            points: *const WinPoint,
            count: i32,
            fill_mode: i32,
        ) -> i32;
        fn GdipDrawPolygon(
            graphics: *mut c_void,
            pen: *mut c_void,
            points: *const PointF,
            count: i32,
        ) -> i32;
        fn GdipFillPolygon(
            graphics: *mut c_void,
            brush: *mut c_void,
            points: *const PointF,
            count: i32,
            fill_mode: i32,
        ) -> i32;
        fn GdipTranslateWorldTransform(graphics: *mut c_void, dx: f32, dy: f32, order: i32) -> i32;
        fn GdipScaleWorldTransform(graphics: *mut c_void, sx: f32, sy: f32, order: i32) -> i32;
    }

    #[derive(Clone)]
    pub struct NativeDrawingOverlay {
        sender: Option<WakingSender<DrawingCommand>>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum NativeTool {
        Pointer,
        Select,
        Pen,
        Eraser,
        Line,
        Arrow,
        Rectangle,
        Ellipse,
        Text,
        Number,
        CheckMark,
        CrossMark,
        Mosaic,
        ArrowDouble,
        ArrowDot,
        LineDashed,
        LineMeasure,
        LineMeasureDashed,
        Ruler,
        RulerMm,
        RulerCm,
        RulerMmF,
        RulerCmF,
        RulerInF,
        ProtractorF,
        ArrowDashed,
        ArrowDoubleDashed,
        ArrowDotDashed,
        PolyArrowEnd,
        PolyArrowEndDashed,
        RectangleDashed,
        EllipseDashed,
        RulerIn,
        Protractor,
    }

    impl NativeTool {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Pointer => "pointer",
                Self::Select => "select",
                Self::Pen => "pen",
                Self::Eraser => "eraser",
                Self::Line => "line",
                Self::Arrow => "arrow",
                Self::Rectangle => "rectangle",
                Self::Ellipse => "ellipse",
                Self::Text => "text",
                Self::Number => "number",
                Self::CheckMark => "check-mark",
                Self::CrossMark => "cross-mark",
                Self::Mosaic => "mosaic",
                Self::ArrowDouble | Self::ArrowDot | Self::ArrowDashed | Self::ArrowDoubleDashed | Self::ArrowDotDashed
                | Self::PolyArrowEnd | Self::PolyArrowEndDashed => "arrow",
                Self::RectangleDashed => "rectangle",
                Self::EllipseDashed => "ellipse",
                Self::LineDashed | Self::LineMeasure | Self::LineMeasureDashed => "line",
                Self::Ruler | Self::RulerMm | Self::RulerCm | Self::RulerIn | Self::RulerMmF | Self::RulerCmF | Self::RulerInF => "ruler",
                Self::Protractor | Self::ProtractorF => "protractor",
            }
        }
    }

    #[derive(Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct NativeDrawingWindowSnapshot {
        pub role: String,
        pub hwnd: i64,
        pub bounds: [i32; 4],
        pub canvas_size: Option<[i32; 2]>,
        pub display_ready: bool,
        pub last_update_error: Option<i32>,
        pub frame_stats: Option<FrameStats>,
    }

    #[derive(Clone, Default, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct FrameStats {
        transparent_pixels: u64,
        opaque_pixels: u64,
        opaque_black_pixels: u64,
    }

    impl FrameStats {
        fn observe(&mut self, pixel: u32) {
            if pixel >> 24 == 0 { self.transparent_pixels += 1; }
            if pixel >> 24 == 255 { self.opaque_pixels += 1; }
            if pixel == 0xff00_0000 { self.opaque_black_pixels += 1; }
        }
    }

    #[derive(Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct NativeDrawingSnapshot {
        pub initialized: bool,
        pub visible: bool,
        pub click_through: bool,
        pub tool: String,
        pub drawing_count: usize,
        pub selection_count: usize,
        pub windows: Vec<NativeDrawingWindowSnapshot>,
    }

    enum DrawingCommand {
        Show {
            monitors: Vec<RECT>,
            toolbar_passthrough: Option<RECT>,
        },
        Hide,
        SetTool {
            tool: NativeTool,
            ready: Option<Sender<Result<(), String>>>,
        },
        SetHoverEdit(std::collections::HashMap<String, bool>),
        ToggleHoverEdit { epoch: u64 },
        ConfigureRadial { shortcut: RadialShortcut, tools: Vec<NativeTool>, right_click: bool, style: String, colors: [String; 2] },
        SetToolbarHidden(bool),
        SnipCapture { reply: Sender<Result<(i32, i32, u32, u32), String>> },
        Export { kind: ExportKind, dir: Option<String>, all_drawn: bool, reply: Sender<Result<crate::app::export_io::ExportResult, String>> },
        ExportMonitorCount { reply: Sender<usize> },
        Import { path: String, reply: Sender<Result<String, String>> },
        /// Screen magnifier: `enable` None toggles. `close_on_exit`: started from the desktop.
        Zoom { enable: Option<bool>, close_on_exit: bool },
        OpenPointerRadial { epoch: u64 },
        RequestPointerRadial,
        SetKeyboardVisible(bool),
        RadialClick { x: i32, y: i32 },
        ToggleRadial,
        CancelRadial,
        SetColor(String),
        SetWidth(i32),
        SetNumberStyle(bool, u8),
        SetExtraStyles(u8, u8, u8, u8, u8, u8),
        SetTextOutline(Option<String>),
        Clear,
        Undo,
        Redo,
        HistoryShortcut { redo: bool },
        Recover,
        Probe { input: bool, reply: Sender<Result<(), String>> },
        ToggleGroup,
        DeleteSelectionOrClear,
        SetClickThrough(bool),
        SetToolbarPassthrough(Option<RECT>),
        Focus,
        Raise,
        /// Re-assert TOPMOST only for surfaces that actually lost it. Unlike
        /// `Raise` this is safe to call periodically: when nothing changed it
        /// performs no z-order operation at all.
        RaiseIfDemoted,
        /// After the snip selection window closed: redo what a tool switch does (input windows,
        /// cursor, z-order) so nothing is left covering the Windows taskbar.
        ResyncAfterSnip,
        PointerDown {
            x: i32,
            y: i32,
        },
        PointerMove {
            x: i32,
            y: i32,
        },
        PointerUp {
            x: i32,
            y: i32,
        },
        Resize {
            monitors: Vec<RECT>,
        },
    }

    #[derive(Clone, Copy, PartialEq)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[derive(Clone, PartialEq)]
    enum DrawingItem {
        Stroke {
            points: Vec<Point>,
            color: COLORREF,
            width: i32,
            erase: bool,
            rotation: f64,
            group: Option<u64>,
        },
        Shape {
            tool: NativeTool,
            start: Point,
            end: Point,
            color: COLORREF,
            width: i32,
            rotation: f64,
            group: Option<u64>,
        },
        Text {
            start: Point,
            text: String,
            color: COLORREF,
            width: i32,
            rotation: f64,
            group: Option<u64>,
            /// Colour of the outline drawn around the glyphs (None = no outline).
            outline: Option<COLORREF>,
        },
        Number {
            center: Point,
            value: u32,
            color: COLORREF,
            width: i32,
            rotation: f64,
            group: Option<u64>,
            /// Rounded-rectangle badge instead of a circle.
            rounded: bool,
            /// 0 = digits, 1 = letters (A, B … Z, AA), 2 = Roman numerals (I, II, III …).
            label: u8,
        },
    }

    #[derive(Clone)]
    enum ActiveDrawing {
        Stroke {
            points: Vec<Point>,
            color: COLORREF,
            width: i32,
            erase: bool,
        },
        Shape {
            tool: NativeTool,
            start: Point,
            end: Point,
            color: COLORREF,
            width: i32,
        },
    }

    struct EditSession {
        caret: usize,
        anchor: usize,
        dragging: bool,
        target: Option<usize>,
        rotation: f64,
        start: Point,
        text: String,
        color: COLORREF,
        width: i32,
        outline: Option<COLORREF>,
    }

    enum SelectionAction {
        Marquee,
        Move {
            last: Point,
        },
        Resize {
            anchor: Point,
            angle: f64,
            originals: Vec<(usize, DrawingItem)>,
        },
        Rotate {
            center: Point,
            start_angle: f64,
            originals: Vec<(usize, DrawingItem)>,
        },
    }

    struct SelectionSession {
        start: Point,
        current: Point,
        action: SelectionAction,
    }

    #[derive(Clone, Copy)]
    struct SelectionFrame {
        corners: [Point; 4],
        center: Point,
        angle: f64,
    }

    struct OverlayCanvas {
        memory_dc: CreatedHDC,
        bitmap: HBITMAP,
        old_bitmap: HGDIOBJ,
        bits: usize,
        width: i32,
        height: i32,
    }

    struct OverlaySurface {
        display_hwnd: HWND,
        input_hwnd: HWND,
        bounds: RECT,
        canvas: Option<OverlayCanvas>,
        last_update_error: Option<i32>,
        display_ready: bool,
        frame_stats: Option<FrameStats>,
    }

    struct LayerProbe {
        deadline: Instant,
        windows: Vec<HWND>,
        reply: Sender<Result<(), String>>,
    }

    struct OverlayState {
        radial: Option<RadialMenu>,
        radial_tools: Vec<NativeTool>,
        radial_right_click: bool,
        radial_style: String,
        radial_colors: [String; 2],
        toolbar_hidden: bool,
        keyboard_visible: bool,
        radial_gate: Arc<Mutex<RadialGate>>,
        radial_ignore_up: bool,
        probe: Option<LayerProbe>,
        history: DrawingHistory,
        gesture_before: Option<Vec<DrawingItem>>,
        last_wheel: Option<(Instant, Vec<usize>)>,
        tool_widths: std::collections::HashMap<String, i32>,
        hover_edit: std::collections::HashMap<String, bool>,
        hover_edit_active: bool,
        /// In hover-edit mode a clicked object stays selected (even when the
        /// pointer leaves it) until the next click elsewhere, so the toolbar can
        /// be used to recolour it.
        hover_sticky: bool,
        /// Frozen screenshot shown under the drawings after opening a JSON file.
        background: Option<ScreenBackground>,
        /// File the current background/drawings were opened from; "save JSON" overwrites it.
        opened_json: Option<String>,
        /// Screen magnifier; while set, the zoomed monitor shows a magnified snapshot.
        zoom: Option<ZoomSession>,
        window_alt: AltTapTracker,
        input_epoch: u64,
        app: AppHandle,
        surfaces: Vec<OverlaySurface>,
        input_hwnd: Option<HWND>,
        tool: NativeTool,
        color: COLORREF,
        width: i32,
        drawings: Vec<DrawingItem>,
        active: Option<ActiveDrawing>,
        click_through: bool,
        visible: bool,
        bounds: RECT,
        toolbar_passthrough: Option<RECT>,
        edit: Option<EditSession>,
        selected: Vec<usize>,
        selection: Option<SelectionSession>,
        next_group_id: u64,
        next_number: u32,
        number_rounded: bool,
        number_letters: u8,
        arrow_style: u8,
        line_style: u8,
        ruler_unit: u8,
        ruler_armed: bool,
        arrow_dash: bool,
        shape_dash: bool,
        ruler_fill: bool,
        poly_active: bool,
        poly_group: u64,
        poly_last: Point,
        poly_count: usize,
        poly_before: Vec<DrawingItem>,
        text_outline: Option<COLORREF>,
        cursor: HCURSOR,
        cursor_owned: bool,
        retired_cursors: Vec<HCURSOR>,
    }

    #[derive(Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    struct DrawingHistoryPayload {
        can_undo: bool,
        can_redo: bool,
    }

    #[derive(Default)]
    struct DrawingHistory {
        undo: Vec<Vec<DrawingItem>>,
        redo: Vec<Vec<DrawingItem>>,
    }

    impl DrawingHistory {
        fn record(&mut self, before: Vec<DrawingItem>, after: &[DrawingItem]) {
            if before == after { return; }
            self.undo.push(before);
            self.redo.clear();
            while self.undo.len() > 1 && (self.undo.len() > 50
                || self.undo.iter().map(|items| history_bytes(items)).sum::<usize>() > 32 * 1024 * 1024) {
                self.undo.remove(0);
            }
        }

        fn restore(&mut self, drawings: &mut Vec<DrawingItem>, redo: bool) -> bool {
            let (source, destination) = if redo { (&mut self.redo, &mut self.undo) }
                else { (&mut self.undo, &mut self.redo) };
            if let Some(previous) = source.pop() {
                destination.push(std::mem::replace(drawings, previous));
                true
            } else { false }
        }
    }

    fn history_bytes(items: &[DrawingItem]) -> usize {
        items.len() * size_of::<DrawingItem>() + items.iter().map(|item| match item {
            DrawingItem::Stroke { points, .. } => points.len() * size_of::<Point>(),
            DrawingItem::Text { text, .. } => text.len(),
            _ => 0,
        }).sum::<usize>()
    }

    fn drawing_delete_allowed(visible: bool, tool: NativeTool, editing_text: bool) -> bool {
        visible && tool != NativeTool::Pointer && !editing_text
    }

    fn history_shortcut_allowed(
        visible: bool,
        tool: NativeTool,
        editing_text: bool,
        settings_focused: bool,
    ) -> bool {
        visible && !matches!(tool, NativeTool::Pointer) && !editing_text && !settings_focused
    }

    /// Applies `new_color` to any selected object. Eraser strokes carry no visible
    /// colour, so they are left alone. Returns whether the item actually changed.
    fn recolor_drawing(item: &mut DrawingItem, new_color: COLORREF) -> bool {
        let slot = match item {
            DrawingItem::Stroke { erase: true, .. } => return false,
            DrawingItem::Stroke { color, .. }
            | DrawingItem::Shape { color, .. }
            | DrawingItem::Text { color, .. }
            | DrawingItem::Number { color, .. } => color,
        };
        if slot.0 == new_color.0 {
            return false;
        }
        *slot = new_color;
        true
    }

    fn record_change(state: &mut OverlayState, before: Vec<DrawingItem>) {
        state.history.record(before, &state.drawings);
        emit_history(state);
    }

    fn finish_gesture_history(state: &mut OverlayState) {
        if let Some(before) = state.gesture_before.take() { record_change(state, before); }
        state.last_wheel = None;
    }

    fn remember_tool_width(state: &mut OverlayState) {
        state.tool_widths.insert(state.tool.as_str().to_string(), state.width);
    }

    fn emit_wheel_hint(state: &OverlayState, object: bool) {
        let _ = state.app.emit_to("drawing-toolbar", "drawing-operation-hint", serde_json::json!({
            "object": object, "tool": state.tool.as_str(), "width": state.width,
        }));
    }

    #[derive(Clone, Serialize)]
    struct DrawingWidthPayload {
        width: i32,
    }

    #[derive(Clone, Serialize)]
    struct DrawingSelectionPayload {
        count: usize,
        grouped: bool,
        /// Shared color of the selected objects ("#rrggbb"); None when mixed or empty.
        color: Option<String>,
    }

    static OVERLAY_STATE: OnceLock<Mutex<Option<OverlayState>>> = OnceLock::new();

    fn overlay_state() -> &'static Mutex<Option<OverlayState>> {
        OVERLAY_STATE.get_or_init(|| Mutex::new(None))
    }

    // `std::sync::Mutex` is not re-entrant. Win32 calls made while the overlay
    // state is locked (SetFocus, SetCapture, ShowWindow, SetWindowPos,
    // DestroyWindow, ...) can synchronously dispatch messages to our own
    // window procedure on this same thread. If that handler locked the mutex
    // again the thread would deadlock on itself. The thread-local flag below
    // records "this thread already holds the overlay lock" so re-entrant
    // handlers can bail out instead of locking.
    thread_local! {
        static OVERLAY_STATE_BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    struct OverlayStateAccess {
        guard: std::sync::MutexGuard<'static, Option<OverlayState>>,
    }

    impl Drop for OverlayStateAccess {
        fn drop(&mut self) {
            OVERLAY_STATE_BUSY.with(|busy| busy.set(false));
        }
    }

    impl std::ops::Deref for OverlayStateAccess {
        type Target = Option<OverlayState>;
        fn deref(&self) -> &Self::Target {
            &self.guard
        }
    }

    impl std::ops::DerefMut for OverlayStateAccess {
        fn deref_mut(&mut self) -> &mut Self::Target {
            &mut self.guard
        }
    }

    /// Lock the overlay state from the overlay thread. Returns `None` when the
    /// current thread already holds the lock (synchronous re-entry from a
    /// window message) or when the mutex is poisoned.
    fn lock_overlay_state() -> Option<OverlayStateAccess> {
        if OVERLAY_STATE_BUSY.with(|busy| busy.get()) {
            return None;
        }
        let guard = overlay_state().lock().ok()?;
        OVERLAY_STATE_BUSY.with(|busy| busy.set(true));
        Some(OverlayStateAccess { guard })
    }

    unsafe fn checked_set_window_pos(hwnd: HWND, after: HWND, x: i32, y: i32, width: i32, height: i32, flags: SET_WINDOW_POS_FLAGS) {
        static FAILURES: OnceLock<Mutex<std::collections::HashMap<isize, i32>>> = OnceLock::new();
        let result = SetWindowPos(hwnd, after, x, y, width, height, flags);
        let error = std::io::Error::last_os_error();
        if let Ok(mut failures) = FAILURES.get_or_init(|| Mutex::new(std::collections::HashMap::new())).lock() {
            if result.as_bool() { failures.remove(&hwnd.0); }
            else {
                let code = error.raw_os_error().unwrap_or(-1);
                if failures.insert(hwnd.0, code) != Some(code) {
                    record_error(format!("SetWindowPos failed HWND={hwnd:?} position=({x},{y}) size={width}x{height}: {error}"));
                }
            }
        }
    }

    impl Default for NativeDrawingOverlay {
        fn default() -> Self {
            Self { sender: None }
        }
    }

    impl NativeDrawingOverlay {
        pub fn diagnostics(&self) -> NativeDrawingSnapshot {
            let Ok(state_guard) = overlay_state().lock() else {
                return NativeDrawingSnapshot {
                    initialized: false,
                    visible: false,
                    click_through: false,
                    tool: "unknown".to_string(),
                    drawing_count: 0,
                    selection_count: 0,
                    windows: Vec::new(),
                };
            };
            let Some(state) = state_guard.as_ref() else {
                return NativeDrawingSnapshot {
                    initialized: false,
                    visible: false,
                    click_through: false,
                    tool: "unknown".to_string(),
                    drawing_count: 0,
                    selection_count: 0,
                    windows: Vec::new(),
                };
            };
            let mut windows = Vec::with_capacity(state.surfaces.len() * 2);
            for surface in &state.surfaces {
                let bounds = [
                    surface.bounds.left,
                    surface.bounds.top,
                    surface.bounds.right,
                    surface.bounds.bottom,
                ];
                let canvas_size = surface
                    .canvas
                    .as_ref()
                    .map(|canvas| [canvas.width, canvas.height]);
                windows.push(NativeDrawingWindowSnapshot {
                    role: "drawing-display".to_string(),
                    hwnd: surface.display_hwnd.0 as i64,
                    bounds,
                    canvas_size,
                    display_ready: surface.display_ready,
                    last_update_error: surface.last_update_error,
                    frame_stats: surface.frame_stats.clone(),
                });
                windows.push(NativeDrawingWindowSnapshot {
                    role: "drawing-input".to_string(),
                    hwnd: surface.input_hwnd.0 as i64,
                    bounds,
                    canvas_size: None,
                    display_ready: surface.display_ready,
                    last_update_error: None,
                    frame_stats: None,
                });
            }
            NativeDrawingSnapshot {
                initialized: true,
                visible: state.visible,
                click_through: state.click_through,
                tool: state.tool.as_str().to_string(),
                drawing_count: state.drawings.len(),
                selection_count: state.selected.len(),
                windows,
            }
        }

        pub fn new(app: &AppHandle) -> Self {
            let (sender, receiver) = mpsc::channel();
            let wake = WakeHandle::new();
            let sender = WakingSender::new(sender, wake.clone());
            let app_handle = app.clone();
            let radial_gate = Arc::new(Mutex::new(RadialGate::default()));
            radial_keyboard::start(radial_gate.clone(), sender.clone());
            thread::spawn(move || {
                wake.register_current_thread();
                if let Err(error) = run_window(receiver, app_handle, radial_gate) {
                    record_error(format!("Native drawing overlay failed: {error}"));
                }
                wake.unregister();
            });
            Self {
                sender: Some(sender),
            }
        }

        pub fn show(
            &self,
            monitors: Vec<(i32, i32, i32, i32)>,
            toolbar_passthrough: Option<(i32, i32, i32, i32)>,
        ) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::Show {
                monitors: monitors
                    .into_iter()
                    .map(|(left, top, width, height)| RECT {
                        left,
                        top,
                        right: left + width,
                        bottom: top + height,
                    })
                    .collect(),
                toolbar_passthrough: toolbar_passthrough.map(|(left, top, right, bottom)| RECT {
                    left,
                    top,
                    right,
                    bottom,
                }),
            });
        }

        pub fn hide(&self) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::Hide);
        }

        pub fn set_tool(&self, tool: NativeTool) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::SetTool { tool, ready: None });
        }

        pub fn prepare_for_settings(&self) -> Result<(), String> {
            let sender = self.sender.as_ref().ok_or("Drawing input thread is unavailable")?;
            let (ready, receiver) = mpsc::channel();
            sender.send(DrawingCommand::SetTool { tool: NativeTool::Pointer, ready: Some(ready) })
                .map_err(|error| error.to_string())?;
            receiver.recv_timeout(Duration::from_secs(5))
                .map_err(|error| format!("Drawing input release was not confirmed: {error}"))?
        }

        pub fn set_hover_edit(&self, preferences: std::collections::HashMap<String, bool>) {
            if let Some(sender) = &self.sender {
                let _ = sender.send(DrawingCommand::SetHoverEdit(preferences));
            }
        }

        pub fn set_toolbar_hidden(&self, hidden: bool) {
            TOOLBAR_HIDDEN.store(hidden, Ordering::Relaxed);
            if let Some(sender) = &self.sender { let _ = sender.send(DrawingCommand::SetToolbarHidden(hidden)); }
        }

        pub fn request_pointer_radial(&self) {
            if let Some(sender) = &self.sender { let _ = sender.send(DrawingCommand::RequestPointerRadial); }
        }

        pub fn set_keyboard_visible(&self, visible: bool) {
            if let Some(sender) = &self.sender { let _ = sender.send(DrawingCommand::SetKeyboardVisible(visible)); }
        }

        pub fn configure_radial(&self, shortcut: Vec<String>, tools: Vec<String>, right_click: bool, style: String, colors: Vec<String>) -> Result<(), String> {
            let shortcut = radial_shortcut(&shortcut)?;
            let tools = tools.iter().filter_map(|id| parse_tool(id)).collect();
            self.sender.as_ref().ok_or("Drawing input thread is unavailable")?
                .send(DrawingCommand::ConfigureRadial { shortcut, tools, right_click, style, colors: normalize_radial_colors(&colors) })
                .map_err(|error| error.to_string())
        }

        pub fn radial_menu_action(&self, cancel: bool) -> Result<(), String> {
            self.sender.as_ref().ok_or("Drawing input thread is unavailable")?
                .send(if cancel { DrawingCommand::CancelRadial } else { DrawingCommand::ToggleRadial })
                .map_err(|error| error.to_string())
        }

        pub fn set_color(&self, color: &str) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::SetColor(color.to_string()));
        }

        pub fn set_width(&self, width: i32) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::SetWidth(width));
        }

        pub fn set_text_outline(&self, color: Option<String>) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::SetTextOutline(color));
        }

        pub fn set_number_rounded(&self, rounded: bool, label: u8) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::SetNumberStyle(rounded, label));
        }

        pub fn set_extra_styles(&self, arrow: u8, arrow_dash: u8, line: u8, ruler: u8, shape_dash: u8, ruler_fill: u8) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::SetExtraStyles(arrow, arrow_dash, line, ruler, shape_dash, ruler_fill));
        }

        pub fn clear(&self) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::Clear);
        }

        pub fn undo(&self) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::Undo);
        }

        pub fn redo(&self) {
            if let Some(sender) = &self.sender { let _ = sender.send(DrawingCommand::Redo); }
        }

        pub fn history_shortcut(&self, redo: bool) {
            if let Some(sender) = &self.sender {
                let _ = sender.send(DrawingCommand::HistoryShortcut { redo });
            }
        }

        pub fn recover(&self) {
            if let Some(sender) = &self.sender { let _ = sender.send(DrawingCommand::Recover); }
        }

        /// Screen magnifier on the monitor under the cursor; `enable` None toggles it.
        pub fn set_zoom(&self, enable: Option<bool>, close_on_exit: bool) {
            if let Some(sender) = &self.sender {
                let _ = sender.send(DrawingCommand::Zoom { enable, close_on_exit });
            }
        }

        /// Saves the monitor under the pointer; `kind` is "png" or "json". Returns the file path.
        /// How many screens currently show drawings (the toolbar asks before saving 2+).
        pub fn export_monitor_count(&self) -> Result<usize, String> {
            let sender = self.sender.as_ref().ok_or("Drawing overlay is not initialized")?;
            let (reply, receiver) = mpsc::channel();
            sender.send(DrawingCommand::ExportMonitorCount { reply }).map_err(|e| e.to_string())?;
            receiver.recv_timeout(Duration::from_secs(5)).map_err(|_| "Timed out".to_string())
        }

        /// Freezes the screen under the toolbar for the snipping tool; returns its rectangle
        /// (left, top, width, height) in screen pixels. The pixels go to `snip::set_session`.
        pub fn snip_capture(&self) -> Result<(i32, i32, u32, u32), String> {
            let sender = self.sender.as_ref().ok_or("Drawing overlay is not initialized")?;
            let (reply, receiver) = mpsc::channel();
            sender.send(DrawingCommand::SnipCapture { reply }).map_err(|e| e.to_string())?;
            receiver.recv_timeout(Duration::from_secs(10)).map_err(|_| "Capturing the screen timed out".to_string())?
        }

        pub fn export_screen(&self, kind: &str, dir: Option<String>, all_drawn: bool) -> Result<crate::app::export_io::ExportResult, String> {
            let kind = match kind {
                "png" => ExportKind::Png,
                "json" => ExportKind::Json,
                _ => return Err("Unknown export format".into()),
            };
            let sender = self.sender.as_ref().ok_or("Drawing overlay is not initialized")?;
            let (reply, receiver) = mpsc::channel();
            sender.send(DrawingCommand::Export { kind, dir, all_drawn, reply }).map_err(|e| e.to_string())?;
            receiver.recv_timeout(Duration::from_secs(30)).map_err(|_| "Saving timed out".to_string())?
        }

        pub fn import_json(&self, path: &str) -> Result<String, String> {
            let sender = self.sender.as_ref().ok_or("Drawing overlay is not initialized")?;
            let (reply, receiver) = mpsc::channel();
            sender.send(DrawingCommand::Import { path: path.to_string(), reply }).map_err(|e| e.to_string())?;
            receiver.recv_timeout(Duration::from_secs(30)).map_err(|_| "Opening timed out".to_string())?
        }

        pub fn probe_layer(&self, input: bool) -> Result<(), String> {
            let sender = self.sender.as_ref().ok_or("Drawing overlay is not initialized")?;
            let (reply, receiver) = mpsc::channel();
            sender.send(DrawingCommand::Probe { input, reply }).map_err(|e| e.to_string())?;
            receiver.recv_timeout(Duration::from_secs(10))
                .map_err(|_| "Layer test timed out; use Restore Overlay Display or Esc".to_string())?
        }

        pub fn toggle_group(&self) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::ToggleGroup);
        }

        pub fn delete_selection_or_clear(&self) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::DeleteSelectionOrClear);
        }

        pub fn set_click_through(&self, enabled: bool) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::SetClickThrough(enabled));
        }

        pub fn set_toolbar_passthrough(&self, bounds: Option<(i32, i32, i32, i32)>) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::SetToolbarPassthrough(bounds.map(
                |(left, top, right, bottom)| RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
            )));
        }

        pub fn focus(&self) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::Focus);
        }

        pub fn raise(&self) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::Raise);
        }

        pub fn raise_if_demoted(&self) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::RaiseIfDemoted);
        }

        pub fn resync_after_snip(&self) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::ResyncAfterSnip);
        }

        pub fn pointer_down(&self, x: i32, y: i32) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::PointerDown { x, y });
        }

        pub fn pointer_move(&self, x: i32, y: i32) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::PointerMove { x, y });
        }

        pub fn pointer_up(&self, x: i32, y: i32) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::PointerUp { x, y });
        }

        pub fn resize(&self, monitors: Vec<(i32, i32, i32, i32)>) {
            let Some(sender) = &self.sender else {
                return;
            };
            let _ = sender.send(DrawingCommand::Resize {
                monitors: monitors
                    .into_iter()
                    .map(|(left, top, width, height)| RECT {
                        left,
                        top,
                        right: left + width,
                        bottom: top + height,
                    })
                    .collect(),
            });
        }
    }

    pub fn parse_tool(value: &str) -> Option<NativeTool> {
        match value {
            "pointer" => Some(NativeTool::Pointer),
            "select" => Some(NativeTool::Select),
            "pen" => Some(NativeTool::Pen),
            "eraser" => Some(NativeTool::Eraser),
            "line" => Some(NativeTool::Line),
            "arrow" => Some(NativeTool::Arrow),
            "rectangle" => Some(NativeTool::Rectangle),
            "ellipse" => Some(NativeTool::Ellipse),
            "text" => Some(NativeTool::Text),
            "number" => Some(NativeTool::Number),
            "check-mark" => Some(NativeTool::CheckMark),
            "cross-mark" => Some(NativeTool::CrossMark),
            "mosaic" => Some(NativeTool::Mosaic),
            "ruler" => Some(NativeTool::Ruler),
            "protractor" => Some(NativeTool::Protractor),
            _ => None,
        }
    }

    fn run_window(receiver: Receiver<DrawingCommand>, app: AppHandle, radial_gate: Arc<Mutex<RadialGate>>) -> Result<(), String> {
        let class_name = wide("KeyvizNativeDrawingOverlay");

        unsafe {
            let module = GetModuleHandleW(None).map_err(|error| error.to_string())?;
            let window_class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW | windows::Win32::UI::WindowsAndMessaging::CS_DBLCLKS,
                lpfnWndProc: Some(window_proc),
                hInstance: module,
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };

            if RegisterClassW(&window_class) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }

            let default_color = parse_color("#ef2b2d");
            let (cursor, cursor_owned) = create_tool_cursor(NativeTool::Pen, 5, 1, default_color, false, 0);

            if let Ok(mut state) = overlay_state().lock() {
                *state = Some(OverlayState {
                    radial: None,
                    radial_tools: RADIAL_TOOLS.iter().copied().chain([NativeTool::Mosaic]).collect(),
                    radial_right_click: true,
                    radial_style: "pearl".into(),
                    radial_colors: default_radial_colors(),
                    toolbar_hidden: false,
                    keyboard_visible: true,
                    radial_gate,
                    radial_ignore_up: false,
                    probe: None,
                    history: DrawingHistory::default(),
                    gesture_before: None,
                    last_wheel: None,
                    tool_widths: std::collections::HashMap::new(),
                    hover_edit: std::collections::HashMap::new(),
                    hover_edit_active: false,
                    hover_sticky: false,
                    background: None,
                    opened_json: None,
                    zoom: None,
                    window_alt: AltTapTracker::default(),
                    input_epoch: 0,
                    app,
                    surfaces: Vec::new(),
                    input_hwnd: None,
                    tool: NativeTool::Pen,
                    color: default_color,
                    width: 5,
                    drawings: Vec::new(),
                    active: None,
                    click_through: false,
                    visible: false,
                    bounds: RECT::default(),
                    toolbar_passthrough: None,
                    edit: None,
                    selected: Vec::new(),
                    selection: None,
                    next_group_id: 1,
                    next_number: 1,
                    number_rounded: false,
                    number_letters: 0,
                    arrow_style: 0,
                    line_style: 0,
                    ruler_unit: 1,
                    ruler_armed: false,
                    arrow_dash: false,
                    shape_dash: false,
                    ruler_fill: true,
                    poly_active: false,
                    poly_group: 0,
                    poly_last: Point { x: 0, y: 0 },
                    poly_count: 0,
                    poly_before: Vec::new(),
                    text_outline: None,
                    cursor,
                    cursor_owned,
                    retired_cursors: Vec::new(),
                });
            }

            message_loop(receiver);

            if let Ok(mut state_guard) = overlay_state().lock() {
                if let Some(state) = state_guard.as_mut() {
                    if restore_system_cursor() {
                        destroy_retired_cursors(state);
                        if state.cursor_owned && state.cursor.0 != 0 {
                            let _ = DestroyCursor(state.cursor);
                        }
                    }
                    destroy_overlay_surfaces(&mut state.surfaces);
                }
                *state_guard = None;
            }
        }

        Ok(())
    }

    unsafe fn create_overlay_surface(bounds: RECT) -> Result<OverlaySurface, String> {
        let module = GetModuleHandleW(None).map_err(|error| error.to_string())?;
        let class_name = wide("KeyvizNativeDrawingOverlay");
        let display_name = wide("Keyviz Drawing Display");
        let display_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(display_name.as_ptr()),
            WS_POPUP,
            bounds.left,
            bounds.top,
            (bounds.right - bounds.left).max(1),
            (bounds.bottom - bounds.top).max(1),
            HWND(0),
            None,
            module,
            None,
        );
        if display_hwnd.0 == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }

        // Input is handled by a separate window that intentionally has no DWM
        // redirection bitmap. This keeps the visible layered window fully
        // transparent instead of filling its background with low-alpha black
        // pixels just to make it hit-testable. Capture and pinning tools can
        // otherwise promote those pixels to opaque black.
        let input_name = wide("Keyviz Drawing Input");
        let input_hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(input_name.as_ptr()),
            WS_POPUP,
            bounds.left,
            bounds.top,
            (bounds.right - bounds.left).max(1),
            (bounds.bottom - bounds.top).max(1),
            HWND(0),
            None,
            module,
            None,
        );
        if input_hwnd.0 == 0 {
            DestroyWindow(display_hwnd);
            return Err(std::io::Error::last_os_error().to_string());
        }

        ShowWindow(display_hwnd, SW_HIDE);
        ShowWindow(input_hwnd, SW_HIDE);
        Ok(OverlaySurface {
            display_hwnd,
            input_hwnd,
            bounds,
            canvas: None,
            last_update_error: None,
            display_ready: false,
            frame_stats: None,
        })
    }

    unsafe fn destroy_overlay_surfaces(surfaces: &mut Vec<OverlaySurface>) {
        for mut surface in surfaces.drain(..) {
            release_overlay_canvas(&mut surface.canvas);
            DestroyWindow(surface.input_hwnd);
            DestroyWindow(surface.display_hwnd);
        }
    }

    unsafe fn rebuild_overlay_surfaces(state: &mut OverlayState, monitors: &[RECT]) -> bool {
        let monitors: Vec<RECT> = monitors
            .iter()
            .copied()
            .filter(|bounds| bounds.right > bounds.left && bounds.bottom > bounds.top)
            .collect();
        if monitors.is_empty() {
            return false;
        }

        let mut new_surfaces = Vec::with_capacity(monitors.len());
        for bounds in &monitors {
            match create_overlay_surface(*bounds) {
                Ok(surface) => new_surfaces.push(surface),
                Err(error) => {
                    record_error(format!("Failed to create drawing surface: {error}"));
                    destroy_overlay_surfaces(&mut new_surfaces);
                    return false;
                }
            }
        }

        let bounds = RECT {
            left: monitors.iter().map(|bounds| bounds.left).min().unwrap_or(0),
            top: monitors.iter().map(|bounds| bounds.top).min().unwrap_or(0),
            right: monitors
                .iter()
                .map(|bounds| bounds.right)
                .max()
                .unwrap_or(1),
            bottom: monitors
                .iter()
                .map(|bounds| bounds.bottom)
                .max()
                .unwrap_or(1),
        };
        destroy_overlay_surfaces(&mut state.surfaces);
        state.surfaces = new_surfaces;
        state.bounds = bounds;
        state.input_hwnd = first_surface_hwnd(state);
        true
    }

    fn first_surface_hwnd(state: &OverlayState) -> Option<HWND> {
        state.surfaces.first().map(|surface| surface.input_hwnd)
    }

    fn surface_layout_matches(state: &OverlayState, monitors: &[RECT]) -> bool {
        state.surfaces.len() == monitors.len()
            && state
                .surfaces
                .iter()
                .zip(monitors)
                .all(|(surface, monitor)| {
                    surface.bounds.left == monitor.left
                        && surface.bounds.top == monitor.top
                        && surface.bounds.right == monitor.right
                        && surface.bounds.bottom == monitor.bottom
                })
    }

    fn surface_hwnd_for_point(state: &OverlayState, point: Point) -> Option<HWND> {
        let global_x = point.x + state.bounds.left;
        let global_y = point.y + state.bounds.top;
        state
            .surfaces
            .iter()
            .find(|surface| {
                global_x >= surface.bounds.left
                    && global_x < surface.bounds.right
                    && global_y >= surface.bounds.top
                    && global_y < surface.bounds.bottom
            })
            .map(|surface| surface.input_hwnd)
            .or_else(|| first_surface_hwnd(state))
    }

    unsafe fn message_loop(receiver: Receiver<DrawingCommand>) {
        let mut message = MSG::default();
        let mut commands = VecDeque::new();

        loop {
            // Pump first, drain second, block last (see native_loop.rs for
            // why this order makes the wake-up handshake race-free).
            while PeekMessageW(&mut message, HWND(0), 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_MOUSEMOVE {
                    loop {
                        let mut next = MSG::default();
                        if !PeekMessageW(&mut next, HWND(0), 0, 0, PM_NOREMOVE).as_bool()
                            || next.message != WM_MOUSEMOVE
                        {
                            break;
                        }
                        if PeekMessageW(&mut next, HWND(0), 0, 0, PM_REMOVE).as_bool() {
                            message = next;
                        }
                    }
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }

            loop {
                match receiver.try_recv() {
                    Ok(command) => queue_drawing_command(&mut commands, command),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            }
            while let Some(command) = commands.pop_front() {
                apply_command(command);
            }

            // A running layer probe has a deadline that must fire even when no
            // input arrives, so poll more often only while one is active.
            let mut wait_ms = SAFETY_TIMEOUT_MS;
            if let Some(mut guard) = lock_overlay_state() {
                if let Some(state) = guard.as_mut() {
                    // A live zoom follows the cursor even when no message reaches our windows.
                    if live_zoom_running(state) {
                        zoom_tick(state);
                        wait_ms = 15;
                    }
                    if let Some(probe) = state.probe.as_ref() {
                        if Instant::now() >= probe.deadline {
                            finish_layer_probe(state, Ok(()));
                        } else {
                            wait_ms = 50;
                        }
                    }
                }
            }

            wait_for_input(wait_ms);
        }
    }

    fn queue_drawing_command(queue: &mut VecDeque<DrawingCommand>, command: DrawingCommand) {
        if matches!(&command, DrawingCommand::PointerMove { .. })
            && matches!(queue.back(), Some(DrawingCommand::PointerMove { .. }))
        {
            queue.pop_back();
        }
        queue.push_back(command);
    }

    unsafe fn finish_layer_probe(state: &mut OverlayState, mut result: Result<(), String>) {
        if let Some(probe) = state.probe.take() {
            // Restore only the tested windows. Repainting or raising the other
            // layer here would make the isolation test inconclusive.
            if state.visible {
                if let Err(error) = restore_probe_windows(&probe.windows) { result = Err(error); }
            }
            record_event(format!("Layer test finished: {result:?}"));
            let _ = probe.reply.send(result);
        }
    }

    unsafe fn probe_windows(surfaces: &[OverlaySurface], input: bool) -> Vec<HWND> {
        surfaces.iter().map(|s| if input { s.input_hwnd } else { s.display_hwnd })
            .filter(|hwnd| IsWindowVisible(*hwnd).as_bool()).collect()
    }

    unsafe fn restore_probe_windows(windows: &[HWND]) -> Result<(), String> {
        let mut failure = None;
        for hwnd in windows {
            if !SetWindowPos(*hwnd, HWND(0), 0, 0, 0, 0,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW).as_bool() {
                record_error(format!("Layer test restore failed HWND={hwnd:?}: {}", std::io::Error::last_os_error()));
                failure = Some("Layer restore failed; use Restore Overlay Display or Esc".to_string());
            }
        }
        failure.map_or(Ok(()), Err)
    }

    unsafe fn quarantine_surface(surface: &mut OverlaySurface) {
        surface.display_ready = false;
        if GetCapture() == surface.input_hwnd { ReleaseCapture(); }
        ShowWindow(surface.input_hwnd, SW_HIDE);
        ShowWindow(surface.display_hwnd, SW_HIDE);
    }

    unsafe fn apply_command(command: DrawingCommand) {
        let Some(mut state_guard) = lock_overlay_state() else {
            return;
        };
        let Some(state) = state_guard.as_mut() else {
            return;
        };

        // Recheck queued shortcuts before changing any native drawing state.
        // Explicit toolbar Undo/Redo commands remain available in pointer mode.
        if matches!(&command, DrawingCommand::HistoryShortcut { .. }) {
            use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GA_ROOTOWNER};
            let foreground = GetAncestor(GetForegroundWindow(), GA_ROOTOWNER);
            let settings_focused = state
                .app
                .get_webview_window("settings")
                .and_then(|window| window.hwnd().ok())
                .map(|hwnd| hwnd.0 as isize == foreground.0)
                .unwrap_or(false);
            if !history_shortcut_allowed(
                state.visible,
                state.tool,
                state.edit.is_some(),
                settings_focused,
            ) {
                return;
            }
        }

        if let DrawingCommand::ToggleHoverEdit { epoch } = &command {
            if *epoch != state.input_epoch || !state.visible || state.click_through
                || state.edit.is_some() || state.probe.is_some() || state.radial.is_some()
                || state.active.is_some() || state.selection.is_some()
                || GetAsyncKeyState(1) < 0 {
                return;
            }
            use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GA_ROOTOWNER};
            let foreground = GetAncestor(GetForegroundWindow(), GA_ROOTOWNER);
            if state.app.get_webview_window("settings").and_then(|window| window.hwnd().ok())
                .map(|hwnd| hwnd.0 as isize == foreground.0).unwrap_or(false) {
                return;
            }
        }

        // While magnifying: a live zoom keeps everything working (DWM just scales the screen;
        // the pointer tool even lets the computer be used); a frozen snapshot owns the mouse.
        if let Some(live) = state.zoom.as_ref().map(|zoom| zoom.live) {
            let view_only = zoom_view_only(state);
            match &command {
                DrawingCommand::ToggleHoverEdit { .. } | DrawingCommand::OpenPointerRadial { .. }
                | DrawingCommand::RequestPointerRadial | DrawingCommand::ToggleRadial
                | DrawingCommand::RadialClick { .. } | DrawingCommand::PointerDown { .. }
                | DrawingCommand::PointerMove { .. } | DrawingCommand::PointerUp { .. } if view_only => return,
                DrawingCommand::HistoryShortcut { .. } | DrawingCommand::DeleteSelectionOrClear if !live => return,
                // A frozen snapshot cannot be drawn on: picking a drawing tool leaves it.
                DrawingCommand::SetTool { tool, .. } if !live && !matches!(tool, NativeTool::Pointer) => {
                    exit_zoom(state, false)
                }
                DrawingCommand::Probe { reply, .. } => {
                    let _ = reply.send(Err("Leave the magnifier before testing layers".into()));
                    return;
                }
                DrawingCommand::SetClickThrough(enabled) if !live => {
                    // A frozen snapshot keeps the mouse; applied when it ends.
                    if let Some(zoom) = state.zoom.as_mut() { zoom.saved_click_through = *enabled; }
                    return;
                }
                DrawingCommand::Import { .. } | DrawingCommand::Resize { .. }
                | DrawingCommand::SetTool { ready: Some(_), .. } => exit_zoom(state, false),
                DrawingCommand::Hide => discard_zoom(state),
                _ => {}
            }
        }
        let is_set_tool = matches!(&command, DrawingCommand::SetTool { .. });

        if state.radial.is_some() && !matches!(&command,
            DrawingCommand::ToggleRadial | DrawingCommand::CancelRadial | DrawingCommand::Raise
            | DrawingCommand::RaiseIfDemoted | DrawingCommand::ResyncAfterSnip
            | DrawingCommand::SetToolbarPassthrough(_) | DrawingCommand::PointerMove { .. }
            | DrawingCommand::SetColor(_) | DrawingCommand::Undo | DrawingCommand::Redo
            | DrawingCommand::SetToolbarHidden(_) | DrawingCommand::RadialClick { .. }
            | DrawingCommand::SetKeyboardVisible(_) | DrawingCommand::ConfigureRadial { .. }
            | DrawingCommand::PointerDown { .. } | DrawingCommand::PointerUp { .. }) {
            cancel_radial(state);
        }

        if state.probe.is_some() {
            match &command {
                DrawingCommand::Raise | DrawingCommand::RaiseIfDemoted | DrawingCommand::Focus
                | DrawingCommand::ResyncAfterSnip
                | DrawingCommand::PointerDown { .. }
                | DrawingCommand::PointerMove { .. } | DrawingCommand::PointerUp { .. } => return,
                DrawingCommand::SetToolbarPassthrough(bounds) => {
                    state.toolbar_passthrough = *bounds;
                    return;
                }
                DrawingCommand::Probe { reply, .. } => {
                    let _ = reply.send(Err("A layer test is already running".into()));
                    return;
                }
                _ => finish_layer_probe(state, Err("Layer test cancelled by another drawing operation".into())),
            }
        }

        match command {
            DrawingCommand::RequestPointerRadial => open_pointer_radial(state),
            DrawingCommand::SetKeyboardVisible(visible) => {
                state.keyboard_visible = visible;
                refresh_overlay(state);
            }
            DrawingCommand::RadialClick { x, y } => {
                if state.radial.is_some() {
                    radial_click(state, Point { x: x - state.bounds.left, y: y - state.bounds.top });
                }
            }
            DrawingCommand::SetToolbarHidden(hidden) => {
                state.toolbar_hidden = hidden;
                refresh_overlay(state);
            }
            DrawingCommand::OpenPointerRadial { epoch } => {
                if !state.visible {
                    let app = state.app.clone();
                    thread::spawn(move || {
                        if let Err(error) = crate::start_pointer_radial(&app) {
                            record_error(format!("Failed to start pointer menu: {error}"));
                        }
                    });
                    return;
                }
                if epoch == state.input_epoch && state.visible && state.tool == NativeTool::Pointer
                    && state.probe.is_none() && state.radial.is_none() {
                    open_pointer_radial(state);
                }
            }
            DrawingCommand::ConfigureRadial { shortcut, tools, right_click, style, colors } => {
                state.radial_style = normalize_radial_style(&style).into();
                state.radial_colors = colors;
                state.radial_tools = tools;
                state.radial_right_click = right_click;
                let settings = state.app.get_webview_window("settings")
                    .and_then(|window| window.hwnd().ok()).map(|hwnd| hwnd.0 as isize).unwrap_or(0);
                if let Ok(mut gate) = state.radial_gate.lock() {
                    gate.shortcut = shortcut;
                    gate.settings = settings;
                }
                sync_radial_gate(state);
                refresh_overlay(state);
            }
            DrawingCommand::ToggleRadial => toggle_radial(state),
            DrawingCommand::CancelRadial => {
                if state.radial.is_some() {
                    RADIAL_ESCAPE_UNTIL.store(radial_clock() + 150, Ordering::Relaxed);
                    cancel_radial(state);
                }
            }
            DrawingCommand::Probe { input, reply } => {
                if !state.visible || state.active.is_some() || state.selection.is_some() || state.edit.is_some() {
                    let _ = reply.send(Err("Open the drawing toolbar and finish the current gesture before testing".into()));
                    return;
                }
                let windows = probe_windows(&state.surfaces, input);
                if windows.is_empty() {
                    let _ = reply.send(Err("The selected layer is already hidden; choose a drawing tool before testing input".into()));
                    return;
                }
                ReleaseCapture();
                record_event(format!("Layer test started: {} HWNDs={windows:?}; hiding for 5 seconds", if input { "input" } else { "display" }));
                for hwnd in &windows { ShowWindow(*hwnd, SW_HIDE); }
                state.probe = Some(LayerProbe { deadline: Instant::now() + Duration::from_secs(5), windows, reply });
            }
            DrawingCommand::SetHoverEdit(preferences) => {
                finish_gesture_history(state);
                state.hover_edit = preferences;
                if !matches!(state.tool, NativeTool::Select) {
                    if state.selection.take().is_some() {
                        ReleaseCapture();
                    }
                    state.selected.clear();
                    emit_selection_state(state);
                    refresh_overlay(state);
                }
            }
            DrawingCommand::ToggleHoverEdit { .. } => {
                state.hover_edit_active = !state.hover_edit_active;
                state.hover_sticky = false;
                state.selected.clear();
                state.last_wheel = None;
                if state.hover_edit_active {
                    let mut cursor = WinPoint::default();
                    if windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut cursor).as_bool() {
                        update_hover_selection(state, Point {
                            x: cursor.x - state.bounds.left, y: cursor.y - state.bounds.top,
                        });
                    }
                }
                emit_selection_state(state);
                let _ = state.app.emit_to("drawing-toolbar", "drawing-hover-edit-toggled", state.hover_edit_active);
                refresh_overlay(state);
            }
            DrawingCommand::Show {
                monitors,
                toolbar_passthrough,
            } => {
                state.toolbar_passthrough = toolbar_passthrough;
                if !surface_layout_matches(state, &monitors)
                    && !rebuild_overlay_surfaces(state, &monitors)
                {
                    return;
                }
                if !state.visible { state.hover_edit_active = false; }
                state.input_epoch = state.input_epoch.wrapping_add(1);
                state.visible = true;
                refresh_overlay(state);
                for surface in &state.surfaces {
                    if !surface.display_ready { continue; }
                    checked_set_window_pos(
                        surface.display_hwnd,
                        HWND_TOPMOST,
                        surface.bounds.left,
                        surface.bounds.top,
                        (surface.bounds.right - surface.bounds.left).max(1),
                        (surface.bounds.bottom - surface.bounds.top).max(1),
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                sync_input_surface_visibility(state);
                if matches!(state.tool, NativeTool::Number) {
                    replace_tool_cursor(state, true);
                }
                if state.cursor.0 != 0 {
                    SetCursor(state.cursor);
                    destroy_retired_cursors(state);
                }
                emit_history(state);
            }
            DrawingCommand::Resize { monitors } => {
                if surface_layout_matches(state, &monitors) {
                    return;
                }
                if !state.visible {
                    let _ = rebuild_overlay_surfaces(state, &monitors);
                    return;
                }
                // The monitor layout changed while a drawing session is open
                // (projector plugged in, display unplugged, DPI change).
                // Rebuild the per-monitor surfaces in place and keep the
                // existing annotations at the same absolute screen position.
                commit_text_editor(state);
                finish_gesture_history(state);
                ReleaseCapture();
                state.active = None;
                state.selection = None;
                state.selected.clear();
                let previous_bounds = state.bounds;
                if rebuild_overlay_surfaces(state, &monitors) {
                    state.input_epoch = state.input_epoch.wrapping_add(1);
                    let dx = previous_bounds.left - state.bounds.left;
                    let dy = previous_bounds.top - state.bounds.top;
                    if dx != 0 || dy != 0 {
                        for drawing in state.drawings.iter_mut() {
                            translate_drawing(drawing, dx, dy);
                        }
                    }
                    refresh_overlay(state);
                    for surface in &state.surfaces {
                        if !surface.display_ready { continue; }
                        checked_set_window_pos(
                            surface.display_hwnd,
                            HWND_TOPMOST,
                            surface.bounds.left,
                            surface.bounds.top,
                            (surface.bounds.right - surface.bounds.left).max(1),
                            (surface.bounds.bottom - surface.bounds.top).max(1),
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                    sync_input_surface_visibility(state);
                    raise_toolbar(&state.app);
                    record_event("Drawing surfaces rebuilt after display change");
                } else {
                    record_error("Failed to rebuild drawing surfaces after display change");
                }
                emit_selection_state(state);
            }
            DrawingCommand::Hide => {
                state.input_epoch = state.input_epoch.wrapping_add(1);
                state.hover_edit_active = false;
                if state.poly_active { finish_poly(state); }
                state.ruler_armed = false;
                cancel_text_editor(state);
                state.history = DrawingHistory::default();
                state.gesture_before = None;
                state.last_wheel = None;
                state.drawings.clear();
                state.background = None;
                mosaic_clear();
                state.opened_json = None;
                state.active = None;
                state.selected.clear();
                state.selection = None;
                state.next_number = 1;
                if restore_system_cursor() {
                    destroy_retired_cursors(state);
                }
                state.visible = false;
                sync_radial_gate(state);
                state.input_hwnd = None;
                destroy_overlay_surfaces(&mut state.surfaces);
                emit_history(state);
                emit_selection_state(state);
            }
            DrawingCommand::SetTool { tool, ready } => {
                state.input_epoch = state.input_epoch.wrapping_add(1);
                if matches!(tool, NativeTool::Pointer) { state.hover_edit_active = false; }
                commit_text_editor(state);
                finish_gesture_history(state);
                remember_tool_width(state);
                if state.poly_active { finish_poly(state); }
                state.active = None;
                state.ruler_armed = false;
                ReleaseCapture();
                let click_through = matches!(tool, NativeTool::Pointer);
                state.tool = tool;
                state.width = clamp_tool_width(tool, false,
                    state.tool_widths.get(tool.as_str()).copied().unwrap_or(default_tool_width(tool)));
                emit_width(&state.app, state.width);
                state.selected.clear();
                state.selection = None;
                state.click_through = click_through;
                sync_input_surface_visibility(state);
                replace_tool_cursor(state, false);
                if state.visible {
                    raise_toolbar(&state.app);
                }
                refresh_overlay(state);
                emit_selection_state(state);
                if let Some(ready) = ready {
                    let result = if input_surfaces_released(&state.surfaces) {
                        Ok(())
                    } else {
                        Err("Drawing input windows are still active".into())
                    };
                    let _ = ready.send(result);
                }
            }
            DrawingCommand::SetColor(color) => {
                state.color = parse_color(&color);
                let _ = state.app.emit_to("drawing-toolbar", "drawing-color-changed", &color);
                if let Some(edit) = state.edit.as_mut() { edit.color = state.color; }
                else if !state.selected.is_empty() {
                    let before = state.drawings.clone();
                    let mut changed = false;
                    let new_color = state.color;
                    for index in state.selected.clone() {
                        if let Some(item) = state.drawings.get_mut(index) {
                            changed |= recolor_drawing(item, new_color);
                        }
                    }
                    if changed {
                        record_change(state, before);
                        emit_selection_state(state);
                    }
                }
                if matches!(
                    state.tool,
                    NativeTool::Number | NativeTool::CheckMark | NativeTool::CrossMark
                ) {
                    replace_tool_cursor(state, false);
                }
                refresh_overlay(state);
            }
            DrawingCommand::SetTextOutline(color) => {
                state.text_outline = color.as_deref().map(parse_color);
                if let Some(edit) = state.edit.as_mut() { edit.outline = state.text_outline; }
                refresh_overlay(state);
            }
            DrawingCommand::SetNumberStyle(rounded, label) => {
                state.number_rounded = rounded;
                state.number_letters = label;
                if matches!(state.tool, NativeTool::Number) {
                    replace_tool_cursor(state, false);
                }
                refresh_overlay(state);
            }
            DrawingCommand::SetExtraStyles(arrow, arrow_dash, line, ruler, shape_dash, ruler_fill) => {
                state.arrow_style = arrow.min(3);
                state.arrow_dash = arrow_dash != 0;
                state.line_style = line.min(3);
                state.ruler_unit = ruler.min(2);
                state.shape_dash = shape_dash != 0;
                state.ruler_fill = ruler_fill != 0;
                if state.ruler_armed && !state.poly_active {
                    // The armed ruler follows the unit / background that was just picked.
                    let unit = ruler_tool_for_unit(state.ruler_unit, state.ruler_fill);
                    if let Some(ActiveDrawing::Shape { tool, .. }) = state.active.as_mut() { *tool = unit; }
                }
                refresh_overlay(state);
            }
            DrawingCommand::SetWidth(width) => {
                let width = clamp_tool_width(state.tool, state.edit.is_some(), width);
                state.width = width;
                remember_tool_width(state);
                if let Some(edit) = state.edit.as_mut() { edit.width = width; }
                if matches!(
                    state.tool,
                    NativeTool::Eraser
                        | NativeTool::Number
                        | NativeTool::CheckMark
                        | NativeTool::CrossMark
                ) {
                    replace_tool_cursor(state, false);
                }
                refresh_overlay(state);
            }
            DrawingCommand::Clear => {
                // A second "clear" with nothing left to clear also drops an opened screenshot.
                if state.drawings.is_empty() && state.background.is_some() {
                    state.background = None;
                    state.opened_json = None;
                    refresh_overlay(state);
                } else {
                    clear_drawings(state);
                }
            }
            DrawingCommand::Export { kind, dir, all_drawn, reply } => {
                let _ = reply.send(export_screen(state, kind, dir.as_deref(), all_drawn));
            }
            DrawingCommand::SnipCapture { reply } => {
                let _ = reply.send(snip_capture(state));
            }
            DrawingCommand::ExportMonitorCount { reply } => {
                let _ = reply.send(export_monitor_count(state));
            }
            DrawingCommand::Import { path, reply } => {
                let _ = reply.send(import_json(state, &path));
            }
            DrawingCommand::Zoom { enable, close_on_exit } => {
                apply_zoom_command(state, enable, close_on_exit);
            }
            DrawingCommand::Undo | DrawingCommand::Redo | DrawingCommand::HistoryShortcut { .. } => {
                if state.edit.is_none() {
                    finish_gesture_history(state);
                    ReleaseCapture();
                    state.active = None;
                    state.selected.clear();
                    state.selection = None;
                    let redo = matches!(
                        command,
                        DrawingCommand::Redo | DrawingCommand::HistoryShortcut { redo: true }
                    );
                    state.history.restore(&mut state.drawings, redo);
                    sync_next_number(state);
                    state.next_group_id = state.drawings.iter().filter_map(drawing_group).max().unwrap_or(0).saturating_add(1);
                    if matches!(state.tool, NativeTool::Number) {
                        replace_tool_cursor(state, false);
                    }
                    emit_history(state);
                    emit_selection_state(state);
                    refresh_overlay(state);
                }
            }
            DrawingCommand::ToggleGroup => {
                finish_gesture_history(state);
                let before = state.drawings.clone();
                toggle_selected_group(state);
                record_change(state, before);
                emit_selection_state(state);
                refresh_overlay(state);
            }
            DrawingCommand::DeleteSelectionOrClear => {
                if !drawing_delete_allowed(state.visible, state.tool, state.edit.is_some()) { return; }
                finish_gesture_history(state);
                ReleaseCapture();
                let before = state.drawings.clone();
                // Select tool, or any tool with objects selected (hover-edit mode):
                // delete only the selection. With nothing selected, clear everything.
                if matches!(state.tool, NativeTool::Select) || !state.selected.is_empty() {
                    delete_selected(state);
                    sync_next_number(state);
                } else {
                    state.drawings.clear();
                    state.active = None;
                    state.selected.clear();
                    state.selection = None;
                    state.next_number = 1;
                    if matches!(state.tool, NativeTool::Number) {
                        replace_tool_cursor(state, false);
                    }
                }
                record_change(state, before);
                emit_selection_state(state);
                refresh_overlay(state);
            }
            DrawingCommand::Recover => {
                if !state.visible { return; }
                commit_text_editor(state);
                finish_gesture_history(state);
                ReleaseCapture();
                state.active = None;
                state.selection = None;
                let monitors: Vec<RECT> = state.surfaces.iter().map(|surface| surface.bounds).collect();
                if rebuild_overlay_surfaces(state, &monitors) {
                    refresh_overlay(state);
                    sync_input_surface_visibility(state);
                    for surface in &state.surfaces {
                        if !surface.display_ready { continue; }
                        if !SetWindowPos(surface.display_hwnd, HWND_TOPMOST, 0, 0, 0, 0,
                            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW).as_bool() {
                            record_error(format!("Recovery SetWindowPos failed HWND={:?}: {}", surface.display_hwnd, std::io::Error::last_os_error()));
                        }
                    }
                    raise_toolbar(&state.app);
                } else {
                    record_error("Failed to recover drawing display surfaces; previous surfaces retained");
                }
            }
            DrawingCommand::SetClickThrough(enabled) => {
                state.click_through = enabled;
                sync_input_surface_visibility(state);
                if state.visible {
                    raise_toolbar(&state.app);
                }
                refresh_overlay(state);
            }
            DrawingCommand::SetToolbarPassthrough(bounds) => {
                state.toolbar_passthrough = bounds;
                sync_input_surface_regions(state);
                refresh_overlay(state);
            }
            DrawingCommand::Focus => {
                if state.edit.is_some() || !state.click_through {
                    if let Some(hwnd) = state.input_hwnd.or_else(|| first_surface_hwnd(state)) {
                        let _ = SetFocus(hwnd);
                    }
                }
            }
            DrawingCommand::RaiseIfDemoted => {
                if !state.visible {
                    return;
                }
                // Self-check first: a drawing tool must always have a live, unobstructed input window.
                repair_input_state(state);
                let mut demoted = false;
                for surface in &state.surfaces {
                    if !surface.display_ready { continue; }
                    if !window_is_topmost(surface.display_hwnd)
                        || (!state.click_through && !window_is_topmost(surface.input_hwnd))
                    {
                        demoted = true;
                        break;
                    }
                }
                if !demoted {
                    return;
                }
                record_event("Drawing surface lost TOPMOST; re-raising");
                apply_command_inner_raise(state);
            }
            DrawingCommand::Raise => {
                if !state.visible {
                    return;
                }
                apply_command_inner_raise(state);
            }
            DrawingCommand::ResyncAfterSnip => {
                if !state.visible || state.probe.is_some() {
                    return;
                }
                ReleaseCapture();
                if state.click_through {
                    // Cursor state: do what switching to a drawing tool and back does. The input
                    // windows are shown (topmost, full screen) and hidden again, which is what
                    // gets the taskbar clickable again after a screenshot.
                    state.click_through = false;
                    sync_input_surface_visibility(state);
                    state.click_through = true;
                }
                sync_input_surface_visibility(state);
                replace_tool_cursor(state, false);
                apply_command_inner_raise(state);
                refresh_overlay(state);
            }
            DrawingCommand::PointerDown { x, y } => {
                if state.radial.is_some() { return; }
                if let Some(point) = global_point_for_drawing(state, x, y) {
                    let capture_hwnd = surface_hwnd_for_point(state, point);
                    begin_drawing_at(state, point, capture_hwnd);
                }
            }
            DrawingCommand::PointerMove { x, y } => {
                if let Some(point) = global_point_for_drawing(state, x, y) {
                    update_drawing_at(state, point);
                }
            }
            DrawingCommand::PointerUp { x, y } => {
                if state.radial.is_some() { return; }
                if let Some(point) = global_point_for_drawing(state, x, y) {
                    finish_drawing_at(state, point);
                }
            }
        }
        if is_set_tool {
            // A tool picked during a frozen zoom applies afterwards; keep the mouse on the snapshot.
            if let Some(zoom) = state.zoom.as_mut().filter(|zoom| !zoom.live) {
                zoom.saved_click_through = state.click_through;
                if state.click_through {
                    state.click_through = false;
                    sync_input_surface_visibility(state);
                }
            }
        }
        sync_radial_gate(state);
    }

    /// Once-a-second self-check (run by the session watchdog) for the failure where a drawing
    /// tool is selected and the cursor circle still follows the mouse, but clicks reach the
    /// desktop instead of the drawing surface. It repairs the cause and records it in the log.
    unsafe fn repair_input_state(state: &mut OverlayState) {
        use std::sync::atomic::{AtomicU64, Ordering};
        use windows::Win32::System::Threading::GetCurrentProcessId;
        use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowThreadProcessId, WindowFromPoint};
        static LAST_RAISE: AtomicU64 = AtomicU64::new(0);
        if !state.visible || state.probe.is_some() || state.zoom.is_some()
            || matches!(state.tool, NativeTool::Pointer) {
            return;
        }
        if state.click_through {
            // Drawing tool selected but the surface lets every click through.
            record_event(format!("Drawing input repaired: click-through was on while tool {} was selected",
                state.tool.as_str()));
            state.click_through = false;
            sync_input_surface_visibility(state);
            raise_toolbar(&state.app);
            refresh_overlay(state);
            return;
        }
        let mut hidden = false;
        for surface in &state.surfaces {
            if surface.display_ready && !IsWindowVisible(surface.input_hwnd).as_bool() { hidden = true; }
        }
        if hidden {
            record_event("Drawing input repaired: an input window was hidden while drawing");
            sync_input_surface_visibility(state);
            apply_command_inner_raise(state);
            return;
        }
        // Another always-on-top window above ours (it keeps our TOPMOST flag intact) takes the clicks.
        if GetAsyncKeyState(1) < 0 { return; }
        let mut cursor = WinPoint::default();
        if !GetCursorPos(&mut cursor).as_bool() { return; }
        if is_toolbar_passthrough_point(state, Point { x: cursor.x, y: cursor.y }, true) { return; }
        let on_surface = state.surfaces.iter().any(|surface| {
            cursor.x >= surface.bounds.left && cursor.x < surface.bounds.right
                && cursor.y >= surface.bounds.top && cursor.y < surface.bounds.bottom
        });
        if !on_surface { return; }
        let hit = WindowFromPoint(cursor);
        if hit.0 == 0 { return; }
        let root = GetAncestor(hit, GA_ROOT);
        let root = if root.0 == 0 { hit } else { root };
        if state.surfaces.iter().any(|surface| surface.input_hwnd == root || surface.display_hwnd == root) {
            return;
        }
        let mut process_id = 0u32;
        GetWindowThreadProcessId(root, Some(&mut process_id));
        if process_id == GetCurrentProcessId() { return; }
        // Do not fight another tool: at most one re-raise every five seconds.
        let now = radial_clock();
        let last = LAST_RAISE.load(Ordering::Relaxed);
        if last != 0 && now.saturating_sub(last) < 5000 { return; }
        LAST_RAISE.store(now.max(1), Ordering::Relaxed);
        record_event(format!("Drawing input repaired: window {:?} (process {process_id}) was above the drawing surface; re-raising", root));
        apply_command_inner_raise(state);
    }

    unsafe fn window_is_topmost(hwnd: HWND) -> bool {
        (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) != 0
    }

    unsafe fn apply_command_inner_raise(state: &mut OverlayState) {
        for surface in &state.surfaces {
            if !surface.display_ready { continue; }
            checked_set_window_pos(
                surface.display_hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            if !state.click_through {
                checked_set_window_pos(
                    surface.input_hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
            }
        }
        raise_toolbar(&state.app);
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        use windows::Win32::UI::WindowsAndMessaging::{
            WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_SYSCOMMAND, SC_KEYMENU,
        };
        if matches!(message, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP) {
            on_window_alt_key(hwnd, message, wparam, lparam);
        }
        match message {
            // The drawing surface has no system menu. Default Alt handling can
            // enter a modal menu loop and stop our queued drawing commands.
            WM_SYSCOMMAND if wparam.0 & 0xfff0 == SC_KEYMENU as usize => LRESULT(0),
            WM_CREATE => {
                let createstruct = lparam.0 as *const CREATESTRUCTW;
                if !createstruct.is_null() {
                    let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, hwnd.0);
                }
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_NCHITTEST => {
                if is_click_through_or_passthrough_point(hwnd, lparam) {
                    LRESULT(HTTRANSPARENT as isize)
                } else {
                    LRESULT(HTCLIENT as isize)
                }
            }
            WM_SETCURSOR => {
                if set_overlay_cursor(hwnd) {
                    LRESULT(1)
                } else {
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut paint);
                EndPaint(hwnd, &paint);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                on_left_button_down(hwnd, lparam);
                LRESULT(0)
            }
            windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDBLCLK => {
                if !on_text_double_click(hwnd, lparam) { on_left_button_down(hwnd, lparam); }
                LRESULT(0)
            }
            windows::Win32::UI::WindowsAndMessaging::WM_RBUTTONDOWN => {
                if let Some(mut guard) = lock_overlay_state() {
                    if let Some(state) = guard.as_mut() {
                        state.window_alt.candidate = None;
                        if is_surface_hwnd(state, hwnd) && zoom_view_only(state) {
                            exit_zoom(state, true);
                        } else if is_surface_hwnd(state, hwnd) {
                            if let Some(point) = virtual_point_from_client(state, hwnd, lparam_point(lparam)) {
                                if !is_toolbar_passthrough_point(state, point, false) {
                                    radial_right_click(state);
                                }
                            }
                        }
                    }
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                on_mouse_move(hwnd, wparam, lparam);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                on_left_button_up(hwnd, lparam);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                on_mouse_wheel(hwnd, wparam, lparam);
                LRESULT(0)
            }
            WM_KEYDOWN | windows::Win32::UI::WindowsAndMessaging::WM_SYSKEYDOWN => {
                if on_key_down(hwnd, wparam, lparam) || message == WM_KEYDOWN {
                    LRESULT(0)
                } else {
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
            }
            WM_CHAR => {
                on_char(hwnd, wparam);
                LRESULT(0)
            }
            WM_COMMAND => LRESULT(0),
            WM_APP_COMMIT_TEXT => {
                on_commit_text(hwnd);
                LRESULT(0)
            }
            WM_APP_CANCEL_TEXT => {
                on_cancel_text(hwnd);
                LRESULT(0)
            }
            WM_DISPLAYCHANGE => {
                on_display_change();
                LRESULT(0)
            }
            WM_DESTROY => LRESULT(0),
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }

    /// WM_DISPLAYCHANGE is broadcast to every top-level window, so every
    /// drawing surface receives it. Debounce and hand the actual work to the
    /// Tauri side, which owns the monitor list.
    fn on_display_change() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static LAST_DISPLAY_CHANGE: AtomicU64 = AtomicU64::new(0);
        let now = radial_clock();
        let last = LAST_DISPLAY_CHANGE.load(Ordering::Relaxed);
        if now.saturating_sub(last) < 400 && last != 0 {
            return;
        }
        LAST_DISPLAY_CHANGE.store(now.max(1), Ordering::Relaxed);
        let app = {
            let Some(guard) = lock_overlay_state() else { return; };
            let Some(state) = guard.as_ref() else { return; };
            state.app.clone()
        };
        thread::spawn(move || {
            // Let Windows finish re-arranging monitors before querying them.
            thread::sleep(Duration::from_millis(400));
            crate::handle_display_change(&app);
        });
    }

    fn is_surface_hwnd(state: &OverlayState, hwnd: HWND) -> bool {
        state.probe.is_none() && state
            .surfaces
            .iter()
            .any(|surface| surface.input_hwnd == hwnd)
    }

    fn virtual_point_from_client(state: &OverlayState, hwnd: HWND, point: Point) -> Option<Point> {
        state
            .surfaces
            .iter()
            .find(|surface| surface.input_hwnd == hwnd)
            .map(|surface| Point {
                x: point.x + surface.bounds.left - state.bounds.left,
                y: point.y + surface.bounds.top - state.bounds.top,
            })
    }

    unsafe fn on_left_button_down(hwnd: HWND, lparam: LPARAM) {
        let Some(mut state_guard) = lock_overlay_state() else {
            return;
        };
        let Some(state) = state_guard.as_mut() else {
            return;
        };
        if zoom_view_only(state) {
            return;
        }
        let Some(point) = virtual_point_from_client(state, hwnd, lparam_point(lparam)) else {
            return;
        };
        state.input_hwnd = Some(hwnd);
        begin_drawing_at(state, point, Some(hwnd));
    }

    unsafe fn on_text_double_click(hwnd: HWND, lparam: LPARAM) -> bool {
        let Some(mut guard) = lock_overlay_state() else { return false; };
        let Some(state) = guard.as_mut() else { return false; };
        if !state.visible || !hover_edit_mode(state) || state.edit.is_some()
            || state.radial.is_some() || state.probe.is_some() || zoom_view_only(state) { return false; }
        let Some(point) = virtual_point_from_client(state, hwnd, lparam_point(lparam)) else { return false; };
        if is_toolbar_passthrough_point(state, point, false) { return false; }
        let Some(index) = hit_test_drawing(state, point) else { return false; };
        if !hover_edit_enabled(&state.hover_edit, &state.drawings[index]) { return false; }
        let Some(edit) = existing_text_session(index, &state.drawings[index]) else { return false; };
        finish_gesture_history(state);
        ReleaseCapture();
        state.active = None;
        state.selection = None;
        state.selected.clear();
        state.input_hwnd = Some(hwnd);
        state.edit = Some(edit);
        let _ = SetFocus(hwnd);
        emit_selection_state(state);
        refresh_overlay(state);
        true
    }

    unsafe fn begin_drawing_at(state: &mut OverlayState, point: Point, capture_hwnd: Option<HWND>) {
        if radial_click(state, point) { return; }
        state.radial_ignore_up = false;
        if !state.visible
            || matches!(state.tool, NativeTool::Pointer)
            || is_toolbar_passthrough_point(state, point, false)
        {
            return;
        }
        state.input_epoch = state.input_epoch.wrapping_add(1);
        if let Some(edit) = state.edit.as_mut() {
            if text_edit_hit(edit, point) {
                edit.caret = text_edit_index(edit, point);
                edit.anchor = edit.caret;
                edit.dragging = true;
                if let Some(hwnd) = capture_hwnd { SetCapture(hwnd); let _ = SetFocus(hwnd); }
                refresh_overlay(state);
                return;
            }
        }
        if let Some(hwnd) = capture_hwnd {
            state.input_hwnd = Some(hwnd);
        }

        if state.ruler_armed {
            if state.poly_active {
                poly_click(state, point);
            } else {
                ruler_second_click(state, point);
            }
            return;
        }
        commit_text_editor(state);
        finish_gesture_history(state);
        // A click re-targets the hover selection (new object, handles, or nothing).
        state.hover_sticky = false;
        update_hover_selection(state, point);
        if let Some((index, buttons)) = number_controls(state) {
            if let Some(button) = buttons.iter().position(|rect| point_in_rect(point, *rect)) {
                let before = state.drawings.clone();
                if let DrawingItem::Number { value, .. } = &mut state.drawings[index] {
                    *value = adjusted_number(*value, button == 0);
                }
                sync_next_number(state);
                record_change(state, before);
                if matches!(state.tool, NativeTool::Number) {
                    replace_tool_cursor(state, true);
                }
                refresh_overlay(state);
                return;
            }
        }
        if matches!(state.tool, NativeTool::Select) || !state.selected.is_empty() && hover_edit_mode(state) {
            state.hover_sticky = hover_edit_mode(state) && !state.selected.is_empty();
            state.gesture_before = Some(state.drawings.clone());
            begin_selection_at(state, point);
            if let Some(hwnd) = capture_hwnd {
                SetCapture(hwnd);
            }
            refresh_overlay(state);
            return;
        }

        state.selected.clear();
        state.selection = None;
        state.gesture_before = Some(state.drawings.clone());
        match state.tool.clone() {
            NativeTool::Pointer | NativeTool::Select => {}
            NativeTool::Ruler => {
                // First click: fix the start; the ruler then follows the cursor until the second click.
                state.ruler_armed = true;
                state.gesture_before = None;
                state.active = Some(ActiveDrawing::Shape {
                    tool: ruler_tool_for_unit(state.ruler_unit, state.ruler_fill),
                    start: point,
                    end: point,
                    color: state.color,
                    width: state.width.max(1),
                });
            }
            NativeTool::Arrow if state.arrow_style == 3 => {
                poly_start(state, point);
            }
            NativeTool::Protractor => {
                state.gesture_before = None;
                protractor_place(state, point);
            }
            NativeTool::Text => {
                create_text_editor(state, point);
            }
            NativeTool::Number => {
                let value = state.next_number;
                state.next_number = state.next_number.saturating_add(1).max(1);
                state.drawings.push(DrawingItem::Number {
                    center: point,
                    value,
                    color: state.color,
                    width: state.width.max(1),
                    rotation: 0.0,
                    group: None,
                    rounded: state.number_rounded,
                    label: state.number_letters,
                });
                replace_tool_cursor(state, false);
                finish_gesture_history(state);
                raise_toolbar(&state.app);
            }
            tool @ (NativeTool::CheckMark | NativeTool::CrossMark) => {
                let radius = stamp_radius(state.width);
                state.drawings.push(DrawingItem::Shape {
                    tool,
                    start: Point {
                        x: point.x - radius,
                        y: point.y - radius,
                    },
                    end: Point {
                        x: point.x + radius,
                        y: point.y + radius,
                    },
                    color: state.color,
                    width: state.width.max(1),
                    rotation: 0.0,
                    group: None,
                });
                finish_gesture_history(state);
                raise_toolbar(&state.app);
            }
            NativeTool::Pen => {
                state.active = Some(ActiveDrawing::Stroke {
                    points: vec![point],
                    color: state.color,
                    width: state.width.max(1),
                    erase: false,
                });
                if let Some(hwnd) = capture_hwnd {
                    SetCapture(hwnd);
                }
            }
            NativeTool::Eraser => {
                state.active = Some(ActiveDrawing::Stroke {
                    points: vec![point],
                    color: TRANSPARENT_KEY,
                    width: (state.width.max(1) * ERASER_WIDTH_MULTIPLIER)
                        .max(ERASER_WIDTH_MULTIPLIER),
                    erase: true,
                });
                if let Some(hwnd) = capture_hwnd {
                    SetCapture(hwnd);
                }
            }
            tool => {
                if matches!(tool, NativeTool::Mosaic) {
                    mosaic_prepare(state, point);
                }
                let tool = styled_tool(state, tool);
                state.active = Some(ActiveDrawing::Shape {
                    tool,
                    start: point,
                    end: point,
                    color: state.color,
                    width: state.width.max(1),
                });
                if let Some(hwnd) = capture_hwnd {
                    SetCapture(hwnd);
                }
            }
        }
        refresh_overlay(state);
    }

    unsafe fn on_mouse_move(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        let Some(mut state_guard) = lock_overlay_state() else {
            return;
        };
        let Some(state) = state_guard.as_mut() else {
            return;
        };
        if !is_surface_hwnd(state, hwnd) {
            return;
        }
        if zoom_mouse_move(state) {
            return;
        }

        let Some(point) = virtual_point_from_client(state, hwnd, lparam_point(lparam)) else {
            return;
        };
        if let Some(edit) = state.edit.as_mut().filter(|edit| edit.dragging) {
            edit.caret = text_edit_index(edit, point);
            if (wparam.0 & MK_LBUTTON_MASK) == 0 { edit.dragging = false; ReleaseCapture(); }
            refresh_overlay(state);
            return;
        }
        if let Some(menu) = state.radial.as_mut() {
            let hovered = menu.hit(point);
            if hovered != menu.hovered {
                menu.hovered = hovered;
                refresh_overlay(state);
            }
            return;
        }
        if state.ruler_armed {
            if let Some(ActiveDrawing::Shape { end, .. }) = state.active.as_mut() { *end = point; }
            refresh_overlay(state);
            return;
        }
        if state.active.is_none() && state.selection.is_none() {
            if (wparam.0 & MK_LBUTTON_MASK) == 0 && update_hover_selection(state, point) {
                refresh_overlay(state);
            }
            return;
        }
        if (wparam.0 & MK_LBUTTON_MASK) == 0 {
            // Recover when mouse-up was delivered to another window (for
            // example after opening settings during a drag).
            finish_drawing_at(state, point);
            return;
        }
        update_drawing_at(state, point);
    }

    unsafe fn update_drawing_at(state: &mut OverlayState, point: Point) {
        if !state.visible || matches!(state.tool, NativeTool::Pointer) {
            return;
        }
        if state.selection.is_some() {
            update_selection_at(state, point);
            refresh_overlay(state);
            return;
        }

        match state.active.as_mut() {
            Some(ActiveDrawing::Stroke { points, .. }) => points.push(point),
            Some(ActiveDrawing::Shape { end, .. }) => *end = point,
            None => {}
        }
        refresh_overlay(state);
    }

    unsafe fn on_left_button_up(hwnd: HWND, _lparam: LPARAM) {
        let Some(mut state_guard) = lock_overlay_state() else {
            return;
        };
        let Some(state) = state_guard.as_mut() else {
            return;
        };
        if !is_surface_hwnd(state, hwnd) {
            return;
        }
        if state.radial.is_some() || state.radial_ignore_up {
            state.radial_ignore_up = false;
            return;
        }
        if state.ruler_armed {
            return;
        }
        let point = virtual_point_from_client(state, hwnd, lparam_point(_lparam))
            .unwrap_or_else(|| lparam_point(_lparam));
        finish_drawing_at(state, point);
    }

    unsafe fn finish_drawing_at(state: &mut OverlayState, _point: Point) {
        ReleaseCapture();
        if let Some(edit) = state.edit.as_mut().filter(|edit| edit.dragging) {
            edit.caret = text_edit_index(edit, _point);
            edit.dragging = false;
            refresh_overlay(state);
            return;
        }
        if state.selection.is_some() {
            finish_selection(state);
            finish_gesture_history(state);
            ReleaseCapture();
            refresh_overlay(state);
            return;
        }

        let Some(active) = state.active.take() else {
            return;
        };
        let before = state.gesture_before.take().unwrap_or_else(|| state.drawings.clone());
        let drawing = match active {
            ActiveDrawing::Stroke {
                points,
                color,
                width,
                erase,
            } => {
                if points.len() < 2 {
                    state.gesture_before = None;
                    ReleaseCapture();
                    sync_radial_gate(state);
                    return;
                }
                DrawingItem::Stroke {
                    points,
                    color,
                    width,
                    erase,
                    rotation: 0.0,
                    group: None,
                }
            }
            ActiveDrawing::Shape {
                tool,
                start,
                end,
                color,
                width,
            } => DrawingItem::Shape {
                tool,
                start,
                end,
                color,
                width,
                rotation: 0.0,
                group: None,
            },
        };

        state.drawings.push(drawing);
        ReleaseCapture();
        record_change(state, before);
        state.last_wheel = None;
        refresh_overlay(state);
    }

    unsafe fn on_mouse_wheel(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        let Some(mut state_guard) = lock_overlay_state() else {
            return;
        };
        let Some(state) = state_guard.as_mut() else {
            return;
        };
        if state.radial.is_some() { return; }
        if !is_surface_hwnd(state, hwnd) || !state.visible {
            return;
        }

        let delta = ((wparam.0 >> 16) & 0xffff) as u16 as i16;
        if delta == 0 {
            return;
        }
        if zoom_mouse_wheel(state, delta) {
            return;
        }
        let step = if delta > 0 { 1 } else { -1 };
        let screen_point = lparam_point(lparam);
        let point = Point { x: screen_point.x - state.bounds.left, y: screen_point.y - state.bounds.top };
        update_hover_selection(state, point);
        // The select (box) tool resizes with the wheel too, without the object edit mode.
        if (hover_edit_mode(state) || matches!(state.tool, NativeTool::Select)) && state.active.is_none() && state.selection.is_none() && state.edit.is_none() {
            if let Some(frame) = selection_frame(state) {
                let merge = state.last_wheel.as_ref().map(|(time, selected)|
                    time.elapsed() < Duration::from_millis(350) && *selected == state.selected).unwrap_or(false);
                let before = (!merge).then(|| state.drawings.clone());
                let mut scale: f64 = if step > 0 { 1.15 } else { 1.0 / 1.15 };
                let mut single_width = None;
                // Text and numbers store size as integer widths. Ensure one
                // wheel step changes even the smallest visible marker/font.
                if state.selected.len() == 1 {
                    let item = &state.drawings[state.selected[0]];
                    let current = match item {
                        DrawingItem::Number { width, .. } => Some(*width),
                        DrawingItem::Text { width, .. } => Some(*width),
                        _ => None,
                    };
                    if let Some(current) = current {
                        let (minimum, maximum) = if matches!(item, DrawingItem::Text { .. }) { (15, 45) } else { (1, 100) };
                        let next = if step > 0 {
                            ((current as f64 * scale).round() as i32).max(current + 1)
                        } else {
                            ((current as f64 * scale).round() as i32).min(current - 1)
                        }.clamp(minimum, maximum);
                        scale = if matches!(item, DrawingItem::Text { .. }) {
                            text_font_size(next) as f64 / text_font_size(drawing_width(item)) as f64
                        } else {
                            number_radius(next) as f64 / number_radius(drawing_width(item)) as f64
                        };
                        single_width = Some(next);
                    }
                }
                for (index, original) in selected_originals(state) {
                    state.drawings[index] = scale_drawing(&original, frame.center, scale, scale, scale, frame.angle);
                    if let Some(width) = single_width {
                        set_drawing_width(&mut state.drawings[index], width);
                    }
                }
                if let Some(before) = before { record_change(state, before); }
                state.last_wheel = Some((Instant::now(), state.selected.clone()));
                emit_wheel_hint(state, true);
                refresh_overlay(state);
                return;
            }
        }
        if matches!(state.tool, NativeTool::Text) || state.edit.is_some() {
            let current = state.edit.as_ref().map(|edit| edit.width).unwrap_or(state.width);
            let width = clamp_tool_width(NativeTool::Text, true, current + step);
            state.width = width;
            remember_tool_width(state);
            emit_wheel_hint(state, false);
            if let Some(edit) = state.edit.as_mut() {
                edit.width = width;
            }
            emit_width(&state.app, width);
            refresh_overlay(state);
            return;
        }
        if matches!(state.tool, NativeTool::Eraser) {
            let width = (state.width + step).clamp(1, 15);
            state.width = width;
            remember_tool_width(state);
            emit_wheel_hint(state, false);
            replace_tool_cursor(state, true);
            emit_width(&state.app, width);
            refresh_overlay(state);
            return;
        }
        if matches!(
            state.tool,
            NativeTool::Number | NativeTool::CheckMark | NativeTool::CrossMark
        ) {
            let width = (state.width + step).clamp(1, 15);
            state.width = width;
            remember_tool_width(state);
            emit_wheel_hint(state, false);
            replace_tool_cursor(state, true);
            emit_width(&state.app, width);
            refresh_overlay(state);
            return;
        }
        if matches!(
            state.tool,
            NativeTool::Pen
                | NativeTool::Line
                | NativeTool::Arrow
                | NativeTool::Rectangle
                | NativeTool::Ellipse
                | NativeTool::Mosaic
        ) {
            let width = (state.width + step).clamp(1, 15);
            state.width = width;
            match state.active.as_mut() {
                Some(ActiveDrawing::Stroke {
                    width: active_width,
                    ..
                })
                | Some(ActiveDrawing::Shape {
                    width: active_width,
                    ..
                }) => *active_width = width,
                None => {}
            }
            remember_tool_width(state);
            emit_wheel_hint(state, false);
            emit_width(&state.app, width);
            refresh_overlay(state);
            return;
        }
    }

    /// Whether a tool hotkey may fire now: a drawing tool is selected and neither text editing nor a stroke is in progress.
    pub fn hotkey_allowed() -> bool {
        // The screenshot selection has keys of its own.
        if crate::app::snip::snip_active() { return false; }
        let Some(guard) = lock_overlay_state() else { return false; };
        match guard.as_ref() {
            Some(state) => state.edit.is_none() && state.active.is_none() && !matches!(state.tool, NativeTool::Pointer),
            None => false,
        }
    }

    unsafe fn on_key_down(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> bool {
        let Some(mut state_guard) = lock_overlay_state() else {
            return false;
        };
        let Some(state) = state_guard.as_mut() else {
            return false;
        };
        if !is_surface_hwnd(state, hwnd) {
            return false;
        }
        if radial_window_key(state, wparam.0 as u32, lparam) { return true; }
        // Preserve system-key handling when an Alt shortcut was not consumed.
        if lparam.0 & (1 << 29) != 0 { return false; }

        if let Some(edit) = state.edit.as_mut() {
            use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
            if edit_key(edit, wparam.0 as u32, GetKeyState(0x10) < 0, GetKeyState(0x11) < 0) {
                refresh_overlay(state);
                return true;
            }
        }

        // Tool shortcuts: 1…0 - = (main row or number pad) pick the toolbar's tools in order, T the text tool.
        // Only with a drawing tool selected (the pointer tool leaves the keyboard to other apps), outside text
        // editing and while nothing is being drawn.
        if state.edit.is_none() && state.active.is_none() && !matches!(state.tool, NativeTool::Pointer)
            && lparam.0 & (1 << 30) == 0 {
            use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
            let modifier = [0x10, 0x11, 0x5b, 0x5c].iter().any(|key| GetKeyState(*key) < 0)
                || GetAsyncKeyState(1) < 0 || GetAsyncKeyState(2) < 0;
            if !modifier {
                let vk = wparam.0 as u32;
                let scan = ((lparam.0 >> 16) & 0xff) as i32;
                let extended = lparam.0 & (1 << 24) != 0;
                let slot: Option<i32> = if (0x60..=0x69).contains(&vk) {
                    Some((vk as i32 - 0x60 + 9) % 10)
                } else if vk == 0x6d {
                    Some(10)
                } else if !extended && (0x02..=0x0d).contains(&scan) {
                    Some(scan - 2)
                } else if !extended && scan == 0x14 {
                    Some(-1)
                } else {
                    None
                };
                if let Some(slot) = slot {
                    let _ = state.app.emit_to("drawing-toolbar", "drawing-hotkey", serde_json::json!({ "slot": slot }));
                    return true;
                }
            }
        }

        match wparam.0 as u32 {
            code if code == VK_RETURN.0 as u32 && state.edit.is_some() => {
                commit_text_editor(state);
            }
            code if code == VK_BACK.0 as u32 && state.edit.is_some() => {
                if let Some(edit) = state.edit.as_mut() {
                    edit_key(edit, 8, false, false);
                }
                refresh_overlay(state);
            }
            code if code == VK_ESCAPE.0 as u32 && state.edit.is_some() => {
                if state.edit.is_some() {
                    cancel_text_editor(state);
                }
            }
            _ => {}
        }
        false
    }

    unsafe fn on_window_alt_key(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, WM_SYSKEYDOWN};
        let Ok(mut guard) = overlay_state().try_lock() else { return; };
        let Some(state) = guard.as_mut() else { return; };
        if !is_surface_hwnd(state, hwnd) { return; }
        let context = (GetForegroundWindow() == hwnd
            && radial_available(state.visible, state.click_through, state.edit.is_some(), state.probe.is_some())
            && state.radial.is_none() && state.active.is_none() && state.selection.is_none()
            && GetAsyncKeyState(1) >= 0 && GetAsyncKeyState(2) >= 0)
            .then_some((state.input_epoch, hwnd.0));
        let other_down = (1..256).any(|key| !matches!(key, 0x12 | 0xa4 | 0xa5)
            && key != wparam.0 as i32 && GetKeyState(key) < 0);
        let toggle = state.window_alt.event(wparam.0 as u32,
            matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN), lparam.0 & (1 << 30) != 0,
            context, other_down).is_some();
        let epoch = state.input_epoch;
        drop(guard);
        if toggle { apply_command(DrawingCommand::ToggleHoverEdit { epoch }); }
    }

    unsafe fn on_char(hwnd: HWND, wparam: WPARAM) {
        let Some(mut state_guard) = lock_overlay_state() else {
            return;
        };
        let Some(state) = state_guard.as_mut() else {
            return;
        };
        if !is_surface_hwnd(state, hwnd) {
            return;
        }
        let Some(edit) = state.edit.as_mut() else {
            return;
        };
        if matches!(wparam.0 as u32, 8 | 13 | 27) {
            return;
        }
        if let Some(ch) = char::from_u32(wparam.0 as u32) {
            if !ch.is_control() {
                replace_edit_selection(edit, &ch.to_string());
                refresh_overlay(state);
            }
        }
    }

    unsafe fn on_commit_text(hwnd: HWND) {
        let Some(mut state_guard) = lock_overlay_state() else {
            return;
        };
        let Some(state) = state_guard.as_mut() else {
            return;
        };
        if !is_surface_hwnd(state, hwnd) {
            return;
        }
        commit_text_editor(state);
    }

    unsafe fn on_cancel_text(hwnd: HWND) {
        let Some(mut state_guard) = lock_overlay_state() else {
            return;
        };
        let Some(state) = state_guard.as_mut() else {
            return;
        };
        if !is_surface_hwnd(state, hwnd) {
            return;
        }
        cancel_text_editor(state);
    }

    unsafe fn ensure_overlay_canvas(surface: &mut OverlaySurface) -> bool {
        let width = (surface.bounds.right - surface.bounds.left).max(1);
        let height = (surface.bounds.bottom - surface.bounds.top).max(1);
        if surface
            .canvas
            .as_ref()
            .is_some_and(|canvas| canvas.width == width && canvas.height == height)
        {
            return true;
        }

        release_overlay_canvas(&mut surface.canvas);

        let screen_dc = GetDC(HWND(0));
        if screen_dc.0 == 0 {
            record_error(format!("Drawing canvas GetDC failed: {}", std::io::Error::last_os_error()));
            return false;
        }
        let memory_dc = CreateCompatibleDC(screen_dc);
        if memory_dc.0 == 0 {
            record_error(format!("Drawing canvas CreateCompatibleDC failed: {}", std::io::Error::last_os_error()));
            ReleaseDC(HWND(0), screen_dc);
            return false;
        }

        let mut bitmap_info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0 as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(
            memory_dc,
            &mut bitmap_info,
            DIB_RGB_COLORS,
            &mut bits,
            HANDLE(0),
            0,
        ) else {
            record_error(format!("Drawing canvas CreateDIBSection failed size={width}x{height}: {}", std::io::Error::last_os_error()));
            DeleteDC(memory_dc);
            ReleaseDC(HWND(0), screen_dc);
            return false;
        };
        if bits.is_null() {
            record_error(format!("Drawing canvas has null pixels size={width}x{height}"));
            DeleteObject(bitmap);
            DeleteDC(memory_dc);
            ReleaseDC(HWND(0), screen_dc);
            return false;
        }

        let old_bitmap = SelectObject(memory_dc, bitmap);
        ReleaseDC(HWND(0), screen_dc);
        surface.canvas = Some(OverlayCanvas {
            memory_dc,
            bitmap,
            old_bitmap,
            bits: bits as usize,
            width,
            height,
        });
        true
    }

    unsafe fn release_overlay_canvas(canvas: &mut Option<OverlayCanvas>) {
        let Some(canvas) = canvas.take() else {
            return;
        };
        SelectObject(canvas.memory_dc, canvas.old_bitmap);
        DeleteObject(canvas.bitmap);
        DeleteDC(canvas.memory_dc);
    }

    unsafe fn refresh_overlay(state: &mut OverlayState) {
        sync_radial_gate(state);
        if !state.visible || state.surfaces.is_empty() || state.probe.is_some() {
            return;
        }

        // Resolve monitor-dependent controls before temporarily taking the surfaces.
        let controls = number_controls(state);
        let mut surfaces = std::mem::take(&mut state.surfaces);
        let mut restored = false;
        for surface in &mut surfaces {
            let was_ready = surface.display_ready;
            refresh_overlay_surface(state, surface, controls);
            if !was_ready && surface.display_ready {
                ShowWindow(surface.display_hwnd, SW_SHOWNOACTIVATE);
                restored = true;
            }
        }
        state.surfaces = surfaces;
        if restored {
            sync_input_surface_visibility(state);
            raise_toolbar(&state.app);
        }
    }

    unsafe fn refresh_overlay_surface(state: &OverlayState, surface: &mut OverlaySurface, controls: Option<(usize, [RECT; 2])>) {
        // DIB memory and GDI batches must not be accessed concurrently.
        if !GdiFlush().as_bool() {
            record_error("GdiFlush failed before clearing drawing DIB; surface hidden");
            quarantine_surface(surface);
            return;
        }
        if !ensure_overlay_canvas(surface) {
            quarantine_surface(surface);
            return;
        }

        let Some(canvas) = surface.canvas.as_ref() else {
            return;
        };
        let width = canvas.width;
        let height = canvas.height;
        let pixel_count = (width as usize).saturating_mul(height as usize);
        if pixel_count == 0 {
            return;
        }
        let drawing_dc = HDC(canvas.memory_dc.0);
        let pixels = std::slice::from_raw_parts_mut(canvas.bits as *mut u32, pixel_count);
        if render_zoom_surface(state, &surface.bounds, pixels, width, height) {
            surface.frame_stats = None;
            present_overlay_surface(surface, drawing_dc, width, height);
            return;
        }
        pixels.fill(0);

        let mut old_origin = WinPoint::default();
        let viewport_x = state.bounds.left - surface.bounds.left;
        let viewport_y = state.bounds.top - surface.bounds.top;
        SetViewportOrgEx(drawing_dc, viewport_x, viewport_y, Some(&mut old_origin));
        SetBkMode(drawing_dc, TRANSPARENT);
        for (index, drawing) in state.drawings.iter().enumerate() {
            if state.edit.as_ref().and_then(|edit| edit.target) == Some(index) { continue; }
            draw_item(drawing_dc, drawing);
        }
        if !state.selected.is_empty() {
            draw_selection(drawing_dc, state, controls);
        }
        if let Some(SelectionSession {
            start,
            current,
            action: SelectionAction::Marquee,
        }) = state.selection.as_ref()
        {
            draw_marquee(drawing_dc, rect_from_points(*start, *current));
        }
        if let Some(active) = state.active.as_ref() {
            draw_active(drawing_dc, active);
        }
        if let Some(edit) = state.edit.as_ref() {
            draw_edit_selection(drawing_dc, edit);
            draw_text(
                drawing_dc,
                Point {
                    x: edit.start.x + TEXT_PADDING,
                    y: edit.start.y + TEXT_PADDING,
                },
                &edit.text,
                edit.color,
                edit.width,
                edit.rotation,
                edit.outline,
            );
        }
        if let Some(menu) = &state.radial {
            draw_radial_styled(drawing_dc, menu, &state.radial_tools, &state.radial_style,
                &radial_panel_rects(menu), !state.history.undo.is_empty(), !state.history.redo.is_empty(), state.toolbar_hidden, state.keyboard_visible, &state.radial_colors);
        }
        SetViewportOrgEx(drawing_dc, old_origin.x, old_origin.y, None);

        if !GdiFlush().as_bool() {
            record_error("GdiFlush failed before drawing alpha conversion; surface hidden");
            quarantine_surface(surface);
            return;
        }
        let mut frame_stats = FrameStats::default();
        let shadow_bounds = state.radial.as_ref().map(|menu| {
            let radius = menu.radius.ceil() as i32;
            let mut bounds = RECT { left: menu.center.x - radius, top: menu.center.y - radius,
                right: menu.center.x + radius, bottom: menu.center.y + radius };
            for rect in menu.panel {
                bounds.left = bounds.left.min(rect.left);
                bounds.top = bounds.top.min(rect.top);
                bounds.right = bounds.right.max(rect.right);
                bounds.bottom = bounds.bottom.max(rect.bottom);
            }
            RECT { left: bounds.left - 8, top: bounds.top - 8, right: bounds.right + 8, bottom: bounds.bottom + 11 }
        });
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let x = (index % width as usize) as i32 + surface.bounds.left;
            let y = (index / width as usize) as i32 + surface.bounds.top;
            if is_toolbar_passthrough_point(state, Point { x, y }, true) {
                // Keep an opened JSON's frozen picture behind the toolbar; otherwise the live
                // desktop (e.g. a video wallpaper) would show through a hole that follows it.
                *pixel = state.background.as_ref().and_then(|b| b.pixel(x, y)).unwrap_or(0);
                frame_stats.observe(*pixel);
                continue;
            }
            let rgb = *pixel & 0x00ff_ffff;
            let alpha = *pixel >> 24;
            if rgb == TRANSPARENT_PIXEL || (rgb == 0 && alpha == 0) {
                *pixel = 0;
                if let Some(background) = state.background.as_ref().and_then(|b| b.pixel(x, y)) {
                    // Opened screenshot shows through wherever nothing is drawn (or erased).
                    *pixel = background;
                } else if let Some(menu) = &state.radial {
                    let point = Point { x: x - state.bounds.left, y: y - state.bounds.top };
                    if shadow_bounds.is_some_and(|bounds| point_in_rect(point, bounds)) {
                        *pixel = (radial_shadow_alpha(menu, &menu.panel, point) as u32) << 24;
                    }
                }
            } else if alpha == 0 {
                *pixel |= 0xff00_0000;
            }
            frame_stats.observe(*pixel);
        }
        surface.frame_stats = Some(frame_stats);
        present_overlay_surface(surface, drawing_dc, width, height);
    }

    /// Pushes the surface's finished premultiplied-ARGB canvas to its layered window.
    unsafe fn present_overlay_surface(surface: &mut OverlaySurface, drawing_dc: HDC, width: i32, height: i32) {
        let destination = WinPoint {
            x: surface.bounds.left,
            y: surface.bounds.top,
        };
        let size = SIZE {
            cx: width,
            cy: height,
        };
        let source = WinPoint { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let screen_dc = GetDC(HWND(0));
        if screen_dc.0 == 0 {
            record_error(format!("Drawing GetDC failed HWND={:?}: {}", surface.display_hwnd, std::io::Error::last_os_error()));
            quarantine_surface(surface);
            return;
        }
        let updated = UpdateLayeredWindow(
            surface.display_hwnd,
            screen_dc,
            Some(&destination),
            Some(&size),
            drawing_dc,
            Some(&source),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        if !updated.as_bool() {
            let error = std::io::Error::last_os_error();
            let code = error.raw_os_error().unwrap_or(-1);
            if surface.last_update_error != Some(code) {
                record_error(format!("UpdateLayeredWindow failed HWND={:?} bounds=({},{},{},{}) bitmap={}x{}: {error}",
                    surface.display_hwnd, surface.bounds.left, surface.bounds.top, surface.bounds.right,
                    surface.bounds.bottom, width, height));
            }
            surface.last_update_error = Some(code);
            quarantine_surface(surface);
        } else {
            surface.last_update_error = None;
            surface.display_ready = true;
        }
        ReleaseDC(HWND(0), screen_dc);
    }

    fn drawing_group(drawing: &DrawingItem) -> Option<u64> {
        match drawing {
            DrawingItem::Stroke { group, .. }
            | DrawingItem::Shape { group, .. }
            | DrawingItem::Text { group, .. }
            | DrawingItem::Number { group, .. } => *group,
        }
    }

    fn set_drawing_group(drawing: &mut DrawingItem, value: Option<u64>) {
        match drawing {
            DrawingItem::Stroke { group, .. }
            | DrawingItem::Shape { group, .. }
            | DrawingItem::Text { group, .. }
            | DrawingItem::Number { group, .. } => *group = value,
        }
    }

    fn drawing_width(drawing: &DrawingItem) -> i32 {
        match drawing {
            DrawingItem::Stroke { width, .. }
            | DrawingItem::Shape { width, .. }
            | DrawingItem::Text { width, .. }
            | DrawingItem::Number { width, .. } => *width,
        }
    }

    fn set_drawing_width(drawing: &mut DrawingItem, value: i32) {
        let value = value.clamp(1, 100);
        match drawing {
            DrawingItem::Stroke { width, .. }
            | DrawingItem::Shape { width, .. }
            | DrawingItem::Text { width, .. }
            | DrawingItem::Number { width, .. } => *width = value,
        }
    }

    fn translate_drawing(drawing: &mut DrawingItem, dx: i32, dy: i32) {
        match drawing {
            DrawingItem::Stroke { points, .. } => {
                for point in points {
                    point.x += dx;
                    point.y += dy;
                }
            }
            DrawingItem::Shape { start, end, .. } => {
                start.x += dx;
                start.y += dy;
                end.x += dx;
                end.y += dy;
            }
            DrawingItem::Text { start, .. } => {
                start.x += dx;
                start.y += dy;
            }
            DrawingItem::Number { center, .. } => {
                center.x += dx;
                center.y += dy;
            }
        }
    }

    fn sync_next_number(state: &mut OverlayState) {
        state.next_number = state
            .drawings
            .iter()
            .filter_map(|drawing| match drawing {
                DrawingItem::Number { value, .. } => Some(*value),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);
    }

    unsafe fn clear_drawings(state: &mut OverlayState) {
        finish_gesture_history(state);
        ReleaseCapture();
        let before = state.drawings.clone();
        cancel_text_editor(state);
        state.drawings.clear();
        state.active = None;
        state.selected.clear();
        state.selection = None;
        state.next_number = 1;
        if matches!(state.tool, NativeTool::Number) { replace_tool_cursor(state, false); }
        record_change(state, before);
        emit_selection_state(state);
        refresh_overlay(state);
    }

    fn hover_edit_mode(state: &OverlayState) -> bool {
        hover_edit_active_for_tool(state.hover_edit_active, state.tool)
    }

    fn hover_edit_active_for_tool(enabled: bool, tool: NativeTool) -> bool {
        enabled && !matches!(tool, NativeTool::Pointer)
    }

    fn hover_edit_enabled(preferences: &std::collections::HashMap<String, bool>, drawing: &DrawingItem) -> bool {
        let tool = match drawing {
            DrawingItem::Stroke { erase: true, .. } => return false,
            DrawingItem::Stroke { .. } => NativeTool::Pen,
            DrawingItem::Shape { tool, .. } => *tool,
            DrawingItem::Text { .. } => NativeTool::Text,
            DrawingItem::Number { .. } => NativeTool::Number,
        };
        preferences.get(tool.as_str()).copied().unwrap_or(true)
    }

    fn hover_selection_enabled(preferences: &std::collections::HashMap<String, bool>, drawings: &[DrawingItem], selected: &[usize]) -> bool {
        !selected.is_empty() && selected.iter().all(|index| {
            drawings.get(*index).map(|drawing| hover_edit_enabled(preferences, drawing)).unwrap_or(false)
        })
    }

    fn update_hover_selection(state: &mut OverlayState, point: Point) -> bool {
        if state.hover_sticky {
            if state.selected.is_empty() || !state.hover_edit_active {
                state.hover_sticky = false;
            } else {
                // A clicked object keeps its selection while the pointer moves away.
                return false;
            }
        }
        if state.visible && state.active.is_none() && state.selection.is_none() && state.edit.is_none()
            && !matches!(state.tool, NativeTool::Select | NativeTool::Pointer)
            && !state.hover_edit_active {
            let changed = !state.selected.is_empty();
            state.selected.clear();
            if changed { emit_selection_state(state); }
            return changed;
        }
        if !state.visible || !hover_edit_mode(state) || state.active.is_some()
            || state.selection.is_some() || state.edit.is_some() {
            return false;
        }
        // A disabled/stale selection must not keep intercepting the next click.
        let selection_enabled = hover_selection_enabled(&state.hover_edit, &state.drawings, &state.selected);
        if selection_enabled && !is_toolbar_passthrough_point(state, point, false) {
            if let Some((_, buttons)) = number_controls(state) {
                if let Some(bounds) = selection_bounds(state) {
                    let corridor = RECT {
                        left: bounds.left.min(buttons[0].left),
                        right: bounds.right.max(buttons[0].right),
                        top: buttons[0].top,
                        bottom: buttons[1].bottom,
                    };
                    if point_in_rect(point, corridor) {
                        return false;
                    }
                }
            }
        }
        // Keep valid handles reachable even though they sit outside the object.
        if let Some(frame) = selection_frame(state).filter(|_| selection_enabled && !is_toolbar_passthrough_point(state, point, false)) {
            if selection_resize_anchor(frame, point).is_some()
                || point_near(point, rotation_handle(frame), SELECTION_HANDLE_SIZE + 4) {
                return false;
            }
        }
        if is_toolbar_passthrough_point(state, point, false) {
            // Keep the current hover selection while the pointer travels to the
            // toolbar, so a colour swatch can recolour the selected object.
            return false;
        }
        let selected = {
            hit_test_drawing(state, point)
                .filter(|index| hover_edit_enabled(&state.hover_edit, &state.drawings[*index]))
                .map(|index| grouped_indices(state, index))
                .unwrap_or_default()
        };
        if selected == state.selected {
            return false;
        }
        state.selected = selected;
        emit_selection_state(state);
        true
    }

    fn hit_test_drawing(state: &OverlayState, point: Point) -> Option<usize> {
        state
            .drawings
            .iter()
            .enumerate()
            .rev()
            .find(|(_, drawing)| drawing_hit_test(drawing, point))
            .map(|(index, _)| index)
    }

    fn grouped_indices(state: &OverlayState, index: usize) -> Vec<usize> {
        let Some(group) = state.drawings.get(index).and_then(drawing_group) else {
            return vec![index];
        };
        state
            .drawings
            .iter()
            .enumerate()
            .filter_map(|(item_index, drawing)| {
                (drawing_group(drawing) == Some(group)).then_some(item_index)
            })
            .collect()
    }

    fn expand_selected_groups(state: &OverlayState, selected: &mut Vec<usize>) {
        let groups: Vec<u64> = selected
            .iter()
            .filter_map(|index| state.drawings.get(*index).and_then(drawing_group))
            .collect();
        for (index, drawing) in state.drawings.iter().enumerate() {
            if drawing_group(drawing).is_some_and(|group| groups.contains(&group))
                && !selected.contains(&index)
            {
                selected.push(index);
            }
        }
        selected.sort_unstable();
        selected.dedup();
    }

    fn toggle_selected_group(state: &mut OverlayState) {
        if state.selected.is_empty() {
            return;
        }
        let common_group = selected_common_group(state);
        if let Some(group) = common_group {
            for drawing in state.drawings.iter_mut() {
                if drawing_group(drawing) == Some(group) {
                    set_drawing_group(drawing, None);
                }
            }
        } else if state.selected.len() >= 2 {
            let group = state.next_group_id;
            state.next_group_id = state.next_group_id.wrapping_add(1).max(1);
            for index in state.selected.iter().copied() {
                if let Some(drawing) = state.drawings.get_mut(index) {
                    set_drawing_group(drawing, Some(group));
                }
            }
        }
    }

    fn selected_common_group(state: &OverlayState) -> Option<u64> {
        state
            .selected
            .first()
            .and_then(|index| state.drawings.get(*index))
            .and_then(drawing_group)
            .filter(|group| {
                state
                    .selected
                    .iter()
                    .all(|index| state.drawings.get(*index).and_then(drawing_group) == Some(*group))
            })
    }

    fn delete_selected(state: &mut OverlayState) {
        if state.selected.is_empty() {
            return;
        }
        let mut selected = state.selected.clone();
        selected.sort_unstable_by(|left, right| right.cmp(left));
        selected.dedup();
        for index in selected {
            if index < state.drawings.len() {
                state.drawings.remove(index);
            }
        }
        state.selected.clear();
        state.selection = None;
    }

    fn selection_bounds(state: &OverlayState) -> Option<RECT> {
        let mut bounds = state
            .selected
            .iter()
            .filter_map(|index| state.drawings.get(*index).map(drawing_bounds));
        let first = bounds.next()?;
        Some(bounds.fold(first, |combined, item| RECT {
            left: combined.left.min(item.left),
            top: combined.top.min(item.top),
            right: combined.right.max(item.right),
            bottom: combined.bottom.max(item.bottom),
        }))
    }

    fn selection_frame(state: &OverlayState) -> Option<SelectionFrame> {
        let first = state
            .selected
            .iter()
            .find_map(|index| state.drawings.get(*index))?;
        let angle = drawing_orientation(first);
        let cos = angle.cos();
        let sin = angle.sin();
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut padding = 0.0_f64;

        for drawing in state
            .selected
            .iter()
            .filter_map(|index| state.drawings.get(*index))
        {
            padding = padding.max(drawing_selection_padding(drawing));
            for point in drawing_frame_points(drawing) {
                let local_x = point.x as f64 * cos + point.y as f64 * sin;
                let local_y = -point.x as f64 * sin + point.y as f64 * cos;
                min_x = min_x.min(local_x);
                min_y = min_y.min(local_y);
                max_x = max_x.max(local_x);
                max_y = max_y.max(local_y);
            }
        }
        if !min_x.is_finite() {
            return None;
        }
        min_x -= padding;
        min_y -= padding;
        max_x += padding;
        max_y += padding;

        let corners = [
            selection_local_to_world(min_x, min_y, angle),
            selection_local_to_world(max_x, min_y, angle),
            selection_local_to_world(max_x, max_y, angle),
            selection_local_to_world(min_x, max_y, angle),
        ];
        Some(SelectionFrame {
            corners,
            center: selection_local_to_world((min_x + max_x) / 2.0, (min_y + max_y) / 2.0, angle),
            angle,
        })
    }

    fn drawing_orientation(drawing: &DrawingItem) -> f64 {
        match drawing {
            DrawingItem::Stroke { rotation, .. }
            | DrawingItem::Text { rotation, .. }
            | DrawingItem::Number { rotation, .. } => *rotation,
            DrawingItem::Shape {
                tool,
                start,
                end,
                rotation,
                ..
            } => {
                if matches!(
                    tool,
                    NativeTool::Rectangle
                        | NativeTool::Ellipse
                        | NativeTool::RectangleDashed
                        | NativeTool::EllipseDashed
                        | NativeTool::ProtractorF
                        | NativeTool::Mosaic
                        | NativeTool::Protractor
                        | NativeTool::CheckMark
                        | NativeTool::CrossMark
                ) {
                    *rotation
                } else {
                    angle_between(*start, *end)
                }
            }
        }
    }

    fn drawing_frame_points(drawing: &DrawingItem) -> Vec<Point> {
        match drawing {
            DrawingItem::Stroke { points, .. } => points.clone(),
            DrawingItem::Shape {
                tool,
                start,
                end,
                rotation,
                ..
            } if matches!(
                tool,
                NativeTool::Rectangle
                    | NativeTool::Ellipse
                    | NativeTool::RectangleDashed
                    | NativeTool::EllipseDashed
                    | NativeTool::ProtractorF
                    | NativeTool::Mosaic
                    | NativeTool::Protractor
                    | NativeTool::CheckMark
                    | NativeTool::CrossMark
            ) =>
            {
                rotated_shape_corners(*start, *end, *rotation).to_vec()
            }
            DrawingItem::Shape { start, end, .. } => vec![*start, *end],
            DrawingItem::Text {
                start,
                text,
                width,
                rotation,
                ..
            } => text_corners(*start, text, *width, *rotation).to_vec(),
            DrawingItem::Number {
                center,
                width,
                rotation,
                ..
            } => number_corners(*center, *width, *rotation).to_vec(),
        }
    }

    fn drawing_selection_padding(drawing: &DrawingItem) -> f64 {
        match drawing {
            DrawingItem::Stroke { width, .. } => (*width).max(1) as f64 + 5.0,
            DrawingItem::Shape { tool, width, .. } => {
                let padding = (*width).max(1) as f64 + 5.0;
                if matches!(tool, NativeTool::Arrow | NativeTool::ArrowDouble | NativeTool::ArrowDot | NativeTool::ArrowDashed | NativeTool::ArrowDoubleDashed | NativeTool::ArrowDotDashed | NativeTool::PolyArrowEnd | NativeTool::PolyArrowEndDashed) {
                    padding.max(22.0)
                } else if is_ruler_tool(*tool) {
                    padding.max(RULER_THICKNESS as f64 + 6.0)
                } else if matches!(tool, NativeTool::LineMeasure | NativeTool::LineMeasureDashed) {
                    padding.max(20.0)
                } else {
                    padding
                }
            }
            DrawingItem::Text { .. } | DrawingItem::Number { .. } => 5.0,
        }
    }

    fn selection_local_to_world(x: f64, y: f64, angle: f64) -> Point {
        let cos = angle.cos();
        let sin = angle.sin();
        Point {
            x: (x * cos - y * sin).round() as i32,
            y: (x * sin + y * cos).round() as i32,
        }
    }

    fn point_near(point: Point, target: Point, radius: i32) -> bool {
        (point.x - target.x).abs() <= radius && (point.y - target.y).abs() <= radius
    }

    fn selection_resize_anchor(frame: SelectionFrame, point: Point) -> Option<Point> {
        frame
            .corners
            .iter()
            .enumerate()
            .find_map(|(index, handle)| {
                point_near(point, *handle, SELECTION_HANDLE_SIZE + 3)
                    .then_some(frame.corners[(index + 2) % 4])
            })
    }

    fn rotation_handle(frame: SelectionFrame) -> Point {
        let top_center = Point {
            x: (frame.corners[0].x + frame.corners[1].x) / 2,
            y: (frame.corners[0].y + frame.corners[1].y) / 2,
        };
        let dx = (top_center.x - frame.center.x) as f64;
        let dy = (top_center.y - frame.center.y) as f64;
        let length = (dx * dx + dy * dy).sqrt().max(1.0);
        Point {
            x: (top_center.x as f64 + dx / length * ROTATION_HANDLE_OFFSET as f64).round() as i32,
            y: (top_center.y as f64 + dy / length * ROTATION_HANDLE_OFFSET as f64).round() as i32,
        }
    }

    fn selected_originals(state: &OverlayState) -> Vec<(usize, DrawingItem)> {
        state
            .selected
            .iter()
            .filter_map(|index| {
                state
                    .drawings
                    .get(*index)
                    .cloned()
                    .map(|item| (*index, item))
            })
            .collect()
    }

    fn begin_selection_at(state: &mut OverlayState, point: Point) {
        if let Some(frame) = selection_frame(state) {
            let rotate_handle = rotation_handle(frame);
            if point_near(point, rotate_handle, SELECTION_HANDLE_SIZE + 4) {
                state.selection = Some(SelectionSession {
                    start: point,
                    current: point,
                    action: SelectionAction::Rotate {
                        center: frame.center,
                        start_angle: angle_between(frame.center, point),
                        originals: selected_originals(state),
                    },
                });
                return;
            }
            if let Some(anchor) = selection_resize_anchor(frame, point) {
                state.selection = Some(SelectionSession {
                    start: point,
                    current: point,
                    action: SelectionAction::Resize {
                        anchor,
                        angle: frame.angle,
                        originals: selected_originals(state),
                    },
                });
                return;
            }
        }

        if let Some(index) = hit_test_drawing(state, point) {
            if !state.selected.contains(&index) {
                state.selected = grouped_indices(state, index);
            }
            state.selection = Some(SelectionSession {
                start: point,
                current: point,
                action: SelectionAction::Move { last: point },
            });
        } else {
            state.selected.clear();
            state.selection = Some(SelectionSession {
                start: point,
                current: point,
                action: SelectionAction::Marquee,
            });
        }
    }

    fn update_selection_at(state: &mut OverlayState, point: Point) {
        let Some(mut session) = state.selection.take() else {
            return;
        };
        session.current = point;
        match &mut session.action {
            SelectionAction::Marquee => {
                let marquee = rect_from_points(session.start, point);
                let mut selected: Vec<usize> = state
                    .drawings
                    .iter()
                    .enumerate()
                    .filter_map(|(index, drawing)| {
                        rects_intersect(marquee, drawing_bounds(drawing)).then_some(index)
                    })
                    .collect();
                expand_selected_groups(state, &mut selected);
                state.selected = selected;
            }
            SelectionAction::Move { last } => {
                let dx = point.x - last.x;
                let dy = point.y - last.y;
                if dx != 0 || dy != 0 {
                    for index in state.selected.iter().copied() {
                        if let Some(drawing) = state.drawings.get_mut(index) {
                            translate_drawing(drawing, dx, dy);
                        }
                    }
                    *last = point;
                }
            }
            SelectionAction::Resize {
                anchor,
                angle,
                originals,
            } => {
                let base = point_to_selection_local(session.start, *anchor, *angle);
                let current = point_to_selection_local(point, *anchor, *angle);
                let scale_x = safe_scale(current.0, base.0);
                let scale_y = safe_scale(current.1, base.1);
                let width_scale = ((scale_x.abs() + scale_y.abs()) / 2.0).max(0.05);
                for (index, original) in originals.iter() {
                    if let Some(drawing) = state.drawings.get_mut(*index) {
                        *drawing =
                            scale_drawing(original, *anchor, scale_x, scale_y, width_scale, *angle);
                    }
                }
            }
            SelectionAction::Rotate {
                center,
                start_angle,
                originals,
            } => {
                let delta = angle_between(*center, point) - *start_angle;
                for (index, original) in originals.iter() {
                    if let Some(drawing) = state.drawings.get_mut(*index) {
                        *drawing = rotate_drawing(original, *center, delta);
                    }
                }
            }
        }
        state.selection = Some(session);
    }

    fn finish_selection(state: &mut OverlayState) {
        state.selection = None;
        emit_selection_state(state);
    }

    fn safe_scale(value: f64, base: f64) -> f64 {
        if base.abs() < 1.0 {
            1.0
        } else {
            (value / base).max(0.05)
        }
    }

    fn rect_from_points(start: Point, end: Point) -> RECT {
        RECT {
            left: start.x.min(end.x),
            top: start.y.min(end.y),
            right: start.x.max(end.x),
            bottom: start.y.max(end.y),
        }
    }

    fn rects_intersect(left: RECT, right: RECT) -> bool {
        left.left <= right.right
            && left.right >= right.left
            && left.top <= right.bottom
            && left.bottom >= right.top
    }

    fn angle_between(center: Point, point: Point) -> f64 {
        ((point.y - center.y) as f64).atan2((point.x - center.x) as f64)
    }

    fn transform_point(point: Point, anchor: Point, scale_x: f64, scale_y: f64) -> Point {
        Point {
            x: (anchor.x as f64 + (point.x - anchor.x) as f64 * scale_x).round() as i32,
            y: (anchor.y as f64 + (point.y - anchor.y) as f64 * scale_y).round() as i32,
        }
    }

    fn point_to_selection_local(point: Point, anchor: Point, angle: f64) -> (f64, f64) {
        let dx = (point.x - anchor.x) as f64;
        let dy = (point.y - anchor.y) as f64;
        let cos = angle.cos();
        let sin = angle.sin();
        (dx * cos + dy * sin, -dx * sin + dy * cos)
    }

    fn transform_point_oriented(
        point: Point,
        anchor: Point,
        scale_x: f64,
        scale_y: f64,
        angle: f64,
    ) -> Point {
        let (local_x, local_y) = point_to_selection_local(point, anchor, angle);
        let cos = angle.cos();
        let sin = angle.sin();
        Point {
            x: (anchor.x as f64 + local_x * scale_x * cos - local_y * scale_y * sin).round() as i32,
            y: (anchor.y as f64 + local_x * scale_x * sin + local_y * scale_y * cos).round() as i32,
        }
    }

    fn transformed_angle(rotation: f64, scale_x: f64, scale_y: f64, angle: f64) -> f64 {
        let vector_x = rotation.cos();
        let vector_y = rotation.sin();
        let cos = angle.cos();
        let sin = angle.sin();
        let local_x = vector_x * cos + vector_y * sin;
        let local_y = -vector_x * sin + vector_y * cos;
        let world_x = local_x * scale_x * cos - local_y * scale_y * sin;
        let world_y = local_x * scale_x * sin + local_y * scale_y * cos;
        world_y.atan2(world_x)
    }

    fn rotate_point(point: Point, center: Point, angle: f64) -> Point {
        let x = (point.x - center.x) as f64;
        let y = (point.y - center.y) as f64;
        let cos = angle.cos();
        let sin = angle.sin();
        Point {
            x: (center.x as f64 + x * cos - y * sin).round() as i32,
            y: (center.y as f64 + x * sin + y * cos).round() as i32,
        }
    }

    fn scale_drawing(
        original: &DrawingItem,
        anchor: Point,
        scale_x: f64,
        scale_y: f64,
        width_scale: f64,
        angle: f64,
    ) -> DrawingItem {
        let mut drawing = original.clone();
        match &mut drawing {
            DrawingItem::Stroke {
                points,
                width,
                rotation,
                ..
            } => {
                for point in points {
                    *point = transform_point_oriented(*point, anchor, scale_x, scale_y, angle);
                }
                *width = ((*width as f64 * width_scale).round() as i32).clamp(1, 100);
                *rotation = transformed_angle(*rotation, scale_x, scale_y, angle);
            }
            DrawingItem::Shape {
                tool,
                start,
                end,
                width,
                rotation,
                ..
            } => {
                if matches!(
                    tool,
                    NativeTool::Rectangle
                        | NativeTool::Ellipse
                        | NativeTool::RectangleDashed
                        | NativeTool::EllipseDashed
                        | NativeTool::ProtractorF
                        | NativeTool::Mosaic
                        | NativeTool::Protractor
                        | NativeTool::CheckMark
                        | NativeTool::CrossMark
                ) {
                    let center = Point {
                        x: (start.x + end.x) / 2,
                        y: (start.y + end.y) / 2,
                    };
                    let half_width = (end.x - start.x).abs() / 2;
                    let half_height = (end.y - start.y).abs() / 2;
                    let x_handle = rotate_point(
                        Point {
                            x: center.x + half_width,
                            y: center.y,
                        },
                        center,
                        *rotation,
                    );
                    let y_handle = rotate_point(
                        Point {
                            x: center.x,
                            y: center.y + half_height,
                        },
                        center,
                        *rotation,
                    );
                    let new_center =
                        transform_point_oriented(center, anchor, scale_x, scale_y, angle);
                    let new_x = transform_point_oriented(x_handle, anchor, scale_x, scale_y, angle);
                    let new_y = transform_point_oriented(y_handle, anchor, scale_x, scale_y, angle);
                    let new_half_width = distance_between(new_center, new_x).round() as i32;
                    let new_half_height = distance_between(new_center, new_y).round() as i32;
                    *rotation = angle_between(new_center, new_x);
                    *start = Point {
                        x: new_center.x - new_half_width,
                        y: new_center.y - new_half_height,
                    };
                    *end = Point {
                        x: new_center.x + new_half_width,
                        y: new_center.y + new_half_height,
                    };
                } else {
                    *start = transform_point_oriented(*start, anchor, scale_x, scale_y, angle);
                    *end = transform_point_oriented(*end, anchor, scale_x, scale_y, angle);
                }
                *width = ((*width as f64 * width_scale).round() as i32).clamp(1, 100);
            }
            DrawingItem::Text {
                start,
                width,
                rotation,
                ..
            } => {
                *start = transform_point_oriented(*start, anchor, scale_x, scale_y, angle);
                *width = ((*width as f64 * width_scale).round() as i32).clamp(1, 100);
                *rotation = transformed_angle(*rotation, scale_x, scale_y, angle);
            }
            DrawingItem::Number {
                center,
                width,
                rotation,
                ..
            } => {
                *center = transform_point_oriented(*center, anchor, scale_x, scale_y, angle);
                *width = ((*width as f64 * width_scale).round() as i32).clamp(1, 100);
                *rotation = transformed_angle(*rotation, scale_x, scale_y, angle);
            }
        }
        drawing
    }

    fn distance_between(left: Point, right: Point) -> f64 {
        let dx = (right.x - left.x) as f64;
        let dy = (right.y - left.y) as f64;
        (dx * dx + dy * dy).sqrt()
    }

    fn rotate_drawing(original: &DrawingItem, center: Point, angle: f64) -> DrawingItem {
        let mut drawing = original.clone();
        match &mut drawing {
            DrawingItem::Stroke {
                points, rotation, ..
            } => {
                for point in points {
                    *point = rotate_point(*point, center, angle);
                }
                *rotation += angle;
            }
            DrawingItem::Shape {
                tool,
                start,
                end,
                rotation,
                ..
            } => {
                if matches!(
                    tool,
                    NativeTool::Rectangle
                        | NativeTool::Ellipse
                        | NativeTool::RectangleDashed
                        | NativeTool::EllipseDashed
                        | NativeTool::ProtractorF
                        | NativeTool::Mosaic
                        | NativeTool::Protractor
                        | NativeTool::CheckMark
                        | NativeTool::CrossMark
                ) {
                    let old_center = Point {
                        x: (start.x + end.x) / 2,
                        y: (start.y + end.y) / 2,
                    };
                    let new_center = rotate_point(old_center, center, angle);
                    translate_point_pair(
                        start,
                        end,
                        new_center.x - old_center.x,
                        new_center.y - old_center.y,
                    );
                    *rotation += angle;
                } else {
                    *start = rotate_point(*start, center, angle);
                    *end = rotate_point(*end, center, angle);
                }
            }
            DrawingItem::Text {
                start, rotation, ..
            } => {
                *start = rotate_point(*start, center, angle);
                *rotation += angle;
            }
            DrawingItem::Number {
                center: marker_center,
                rotation,
                ..
            } => {
                *marker_center = rotate_point(*marker_center, center, angle);
                *rotation += angle;
            }
        }
        drawing
    }

    fn translate_point_pair(start: &mut Point, end: &mut Point, dx: i32, dy: i32) {
        start.x += dx;
        start.y += dy;
        end.x += dx;
        end.y += dy;
    }

    fn drawing_hit_test(drawing: &DrawingItem, point: Point) -> bool {
        if let DrawingItem::Stroke { points, width, erase: false, .. } = drawing {
            return stroke_hit_test(points, *width, point);
        }
        if let DrawingItem::Shape { tool, start, end, width, rotation, .. } = drawing {
            if matches!(tool, NativeTool::Rectangle | NativeTool::Ellipse | NativeTool::RectangleDashed | NativeTool::EllipseDashed) {
                let center = Point { x: (start.x + end.x) / 2, y: (start.y + end.y) / 2 };
                let (x, y) = point_to_selection_local(point, center, *rotation);
                return outline_hit_test(matches!(tool, NativeTool::Ellipse | NativeTool::EllipseDashed), x, y,
                    (end.x - start.x).abs() as f64 / 2.0,
                    (end.y - start.y).abs() as f64 / 2.0,
                    (*width).max(1) as f64 / 2.0 + 4.0);
            }
        }
        let bounds = drawing_bounds(drawing);
        point.x >= bounds.left - 4
            && point.x <= bounds.right + 4
            && point.y >= bounds.top - 4
            && point.y <= bounds.bottom + 4
    }

    fn stroke_curve(points: &[Point], index: usize) -> [(f64, f64); 4] {
        let p0 = points[index.saturating_sub(1)];
        let p1 = points[index];
        let p2 = points[index + 1];
        let p3 = points[(index + 2).min(points.len() - 1)];
        [
            (p1.x as f64, p1.y as f64),
            (p1.x as f64 + (p2.x as f64 - p0.x as f64) / 6.0,
             p1.y as f64 + (p2.y as f64 - p0.y as f64) / 6.0),
            (p2.x as f64 - (p3.x as f64 - p1.x as f64) / 6.0,
             p2.y as f64 - (p3.y as f64 - p1.y as f64) / 6.0),
            (p2.x as f64, p2.y as f64),
        ]
    }

    fn segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length_squared = dx * dx + dy * dy;
        let t = if length_squared == 0.0 { 0.0 } else {
            (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length_squared).clamp(0.0, 1.0)
        };
        (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
    }

    fn curve_hit_test(curve: [(f64, f64); 4], point: (f64, f64), tolerance: f64, depth: u8) -> bool {
        let left = curve.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let right = curve.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        let top = curve.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let bottom = curve.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        if point.0 < left - tolerance || point.0 > right + tolerance
            || point.1 < top - tolerance || point.1 > bottom + tolerance {
            return false;
        }
        // Subdivide only nearby curved sections, to subpixel accuracy.
        if depth >= 12 || (segment_distance(curve[1], curve[0], curve[3]) <= 0.25
            && segment_distance(curve[2], curve[0], curve[3]) <= 0.25) {
            return segment_distance(point, curve[0], curve[3]) <= tolerance;
        }
        let midpoint = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let a = midpoint(curve[0], curve[1]);
        let b = midpoint(curve[1], curve[2]);
        let c = midpoint(curve[2], curve[3]);
        let d = midpoint(a, b);
        let e = midpoint(b, c);
        let mid = midpoint(d, e);
        curve_hit_test([curve[0], a, d, mid], point, tolerance, depth + 1)
            || curve_hit_test([mid, e, c, curve[3]], point, tolerance, depth + 1)
    }

    fn stroke_hit_test(points: &[Point], width: i32, point: Point) -> bool {
        let tolerance = width.max(1) as f64 / 2.0 + 4.0;
        let p = (point.x as f64, point.y as f64);
        match points {
            [] => false,
            [a] => segment_distance(p, (a.x as f64, a.y as f64), (a.x as f64, a.y as f64)) <= tolerance,
            [a, b] => segment_distance(p, (a.x as f64, a.y as f64), (b.x as f64, b.y as f64)) <= tolerance,
            _ => (0..points.len() - 1).any(|index| curve_hit_test(stroke_curve(points, index), p, tolerance, 0)),
        }
    }

    fn outline_hit_test(ellipse: bool, x: f64, y: f64, rx: f64, ry: f64, tolerance: f64) -> bool {
        let (x, y) = (x.abs(), y.abs());
        if x > rx + tolerance || y > ry + tolerance {
            return false;
        }
        if !ellipse || rx < 1.0 || ry < 1.0 {
            let outside = ((x - rx).max(0.0)).hypot((y - ry).max(0.0));
            let inside = (rx - x).min(ry - y).max(0.0);
            return outside + inside <= tolerance;
        }
        // Approximate the nearest quadrant with short segments. Unlike a
        // normalized-radius threshold this keeps picking tolerance in pixels,
        // including for very wide or tall ellipses.
        let segments = ((rx.max(ry) / 0.5).sqrt().ceil() as usize).clamp(16, 2048);
        let mut previous = (rx, 0.0);
        for index in 1..=segments {
            let angle = std::f64::consts::FRAC_PI_2 * index as f64 / segments as f64;
            let next = (rx * angle.cos(), ry * angle.sin());
            let (dx, dy) = (next.0 - previous.0, next.1 - previous.1);
            let t = (((x - previous.0) * dx + (y - previous.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            if (x - previous.0 - t * dx).hypot(y - previous.1 - t * dy) <= tolerance {
                return true;
            }
            previous = next;
        }
        false
    }

    fn drawing_bounds(drawing: &DrawingItem) -> RECT {
        match drawing {
            DrawingItem::Stroke { points, width, .. } => {
                let padding = (*width).max(1) + 5;
                let left = points.iter().map(|point| point.x).min().unwrap_or(0) - padding;
                let top = points.iter().map(|point| point.y).min().unwrap_or(0) - padding;
                let right = points.iter().map(|point| point.x).max().unwrap_or(0) + padding;
                let bottom = points.iter().map(|point| point.y).max().unwrap_or(0) + padding;
                RECT {
                    left,
                    top,
                    right,
                    bottom,
                }
            }
            DrawingItem::Shape {
                tool,
                start,
                end,
                width,
                rotation,
                ..
            } => {
                let padding = (*width).max(1) + 5 + extra_shape_bounds_padding(*tool);
                let points = if matches!(
                    tool,
                    NativeTool::Rectangle
                        | NativeTool::Ellipse
                        | NativeTool::RectangleDashed
                        | NativeTool::EllipseDashed
                        | NativeTool::ProtractorF
                        | NativeTool::Mosaic
                        | NativeTool::Protractor
                        | NativeTool::CheckMark
                        | NativeTool::CrossMark
                ) {
                    rotated_shape_corners(*start, *end, *rotation).to_vec()
                } else {
                    vec![*start, *end]
                };
                RECT {
                    left: points.iter().map(|point| point.x).min().unwrap_or(0) - padding,
                    top: points.iter().map(|point| point.y).min().unwrap_or(0) - padding,
                    right: points.iter().map(|point| point.x).max().unwrap_or(0) + padding,
                    bottom: points.iter().map(|point| point.y).max().unwrap_or(0) + padding,
                }
            }
            DrawingItem::Text {
                start,
                text,
                width,
                rotation,
                ..
            } => {
                let corners = text_corners(*start, text, *width, *rotation);
                RECT {
                    left: corners.iter().map(|point| point.x).min().unwrap_or(start.x) - 5,
                    top: corners.iter().map(|point| point.y).min().unwrap_or(start.y) - 5,
                    right: corners.iter().map(|point| point.x).max().unwrap_or(start.x) + 5,
                    bottom: corners.iter().map(|point| point.y).max().unwrap_or(start.y) + 5,
                }
            }
            DrawingItem::Number {
                center,
                width,
                rotation,
                ..
            } => {
                let corners = number_corners(*center, *width, *rotation);
                RECT {
                    left: corners
                        .iter()
                        .map(|point| point.x)
                        .min()
                        .unwrap_or(center.x)
                        - 5,
                    top: corners
                        .iter()
                        .map(|point| point.y)
                        .min()
                        .unwrap_or(center.y)
                        - 5,
                    right: corners
                        .iter()
                        .map(|point| point.x)
                        .max()
                        .unwrap_or(center.x)
                        + 5,
                    bottom: corners
                        .iter()
                        .map(|point| point.y)
                        .max()
                        .unwrap_or(center.y)
                        + 5,
                }
            }
        }
    }

    fn number_radius(width: i32) -> i32 {
        14 + width.clamp(1, 100) * 2
    }

    fn stamp_radius(width: i32) -> i32 {
        number_radius(width)
    }

    fn number_corners(center: Point, width: i32, rotation: f64) -> [Point; 4] {
        let radius = number_radius(width);
        [
            Point {
                x: center.x - radius,
                y: center.y - radius,
            },
            Point {
                x: center.x + radius,
                y: center.y - radius,
            },
            Point {
                x: center.x + radius,
                y: center.y + radius,
            },
            Point {
                x: center.x - radius,
                y: center.y + radius,
            },
        ]
        .map(|point| rotate_point(point, center, rotation))
    }

    fn text_corners(start: Point, text: &str, width: i32, rotation: f64) -> [Point; 4] {
        let font_size = text_font_size(width);
        let units: f64 = text
            .chars()
            .map(|character| if character.is_ascii() { 0.62 } else { 1.0 })
            .sum();
        let text_width = (units * font_size as f64).ceil() as i32;
        [
            start,
            Point {
                x: start.x + text_width,
                y: start.y,
            },
            Point {
                x: start.x + text_width,
                y: start.y + font_size,
            },
            Point {
                x: start.x,
                y: start.y + font_size,
            },
        ]
        .map(|point| rotate_point(point, start, rotation))
    }

    fn rotated_shape_corners(start: Point, end: Point, rotation: f64) -> [Point; 4] {
        let center = Point {
            x: (start.x + end.x) / 2,
            y: (start.y + end.y) / 2,
        };
        [
            Point {
                x: start.x,
                y: start.y,
            },
            Point {
                x: end.x,
                y: start.y,
            },
            Point { x: end.x, y: end.y },
            Point {
                x: start.x,
                y: end.y,
            },
        ]
        .map(|point| rotate_point(point, center, rotation))
    }

    fn adjusted_number(value: u32, increase: bool) -> u32 {
        if increase { value.saturating_add(1) } else { value.saturating_sub(1).max(1) }
    }

    fn point_in_rect(point: Point, rect: RECT) -> bool {
        point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
    }

    fn number_controls(state: &OverlayState) -> Option<(usize, [RECT; 2])> {
        if state.selected.len() != 1 || state.edit.is_some() { return None; }
        let index = state.selected[0];
        let DrawingItem::Number { center, .. } = state.drawings.get(index)? else { return None; };
        let bounds = selection_bounds(state)?;
        let monitor = state.surfaces.iter().find(|surface| point_in_rect(Point {
            x: center.x + state.bounds.left, y: center.y + state.bounds.top,
        }, surface.bounds))?;
        let size = 22;
        let left_edge = monitor.bounds.left - state.bounds.left;
        let right_edge = monitor.bounds.right - state.bounds.left;
        let x = if bounds.right + 12 + size <= right_edge {
            bounds.right + 12
        } else { bounds.left - 12 - size }.clamp(left_edge, (right_edge - size).max(left_edge));
        let top_edge = monitor.bounds.top - state.bounds.top;
        let bottom_edge = monitor.bounds.bottom - state.bounds.top;
        let y = (center.y - size - 2).clamp(top_edge, (bottom_edge - 2 * size - 4).max(top_edge));
        Some((index, [RECT { left: x, top: y, right: x + size, bottom: y + size },
            RECT { left: x, top: y + size + 4, right: x + size, bottom: y + 2 * size + 4 }]))
    }

    unsafe fn draw_number_controls(dc: HDC, controls: Option<(usize, [RECT; 2])>) {
        let Some((_, buttons)) = controls else { return; };
        let pen = CreatePen(PS_SOLID, 2, COLORREF(0x00e0_8030));
        let brush = CreateSolidBrush(COLORREF(0x00ff_ffff));
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, brush);
        for (index, rect) in buttons.iter().enumerate() {
            Rectangle(dc, rect.left, rect.top, rect.right, rect.bottom);
            let x = (rect.left + rect.right) / 2;
            let y = (rect.top + rect.bottom) / 2;
            MoveToEx(dc, x - 5, y, None);
            LineTo(dc, x + 6, y);
            if index == 0 {
                MoveToEx(dc, x, y - 5, None);
                LineTo(dc, x, y + 6);
            }
        }
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        DeleteObject(pen);
        DeleteObject(brush);
    }

    unsafe fn draw_selection(dc: HDC, state: &OverlayState, controls: Option<(usize, [RECT; 2])>) {
        let Some(frame) = selection_frame(state) else {
            return;
        };
        let pen = CreatePen(PS_DOT, 1, COLORREF(0x0080_8080));
        let old_pen = SelectObject(dc, pen);
        let brush = GetStockObject(HOLLOW_BRUSH);
        let old_brush = SelectObject(dc, brush);
        MoveToEx(dc, frame.corners[0].x, frame.corners[0].y, None);
        for corner in frame.corners.iter().skip(1) {
            LineTo(dc, corner.x, corner.y);
        }
        LineTo(dc, frame.corners[0].x, frame.corners[0].y);

        let top_center = Point {
            x: (frame.corners[0].x + frame.corners[1].x) / 2,
            y: (frame.corners[0].y + frame.corners[1].y) / 2,
        };
        let rotation = rotation_handle(frame);
        MoveToEx(dc, top_center.x, top_center.y, None);
        LineTo(dc, rotation.x, rotation.y);
        Ellipse(
            dc,
            rotation.x - SELECTION_HANDLE_SIZE,
            rotation.y - SELECTION_HANDLE_SIZE,
            rotation.x + SELECTION_HANDLE_SIZE,
            rotation.y + SELECTION_HANDLE_SIZE,
        );

        let handle_brush = CreateSolidBrush(COLORREF(0x00ff_ffff));
        SelectObject(dc, handle_brush);
        for handle in frame.corners {
            Rectangle(
                dc,
                handle.x - SELECTION_HANDLE_SIZE,
                handle.y - SELECTION_HANDLE_SIZE,
                handle.x + SELECTION_HANDLE_SIZE,
                handle.y + SELECTION_HANDLE_SIZE,
            );
        }
        SelectObject(dc, brush);
        DeleteObject(handle_brush);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
        draw_number_controls(dc, controls);
    }

    unsafe fn draw_marquee(dc: HDC, bounds: RECT) {
        let pen = CreatePen(PS_DOT, 1, COLORREF(0x0040_4040));
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
        Rectangle(dc, bounds.left, bounds.top, bounds.right, bounds.bottom);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
    }

    unsafe fn draw_item(dc: windows::Win32::Graphics::Gdi::HDC, drawing: &DrawingItem) {
        match drawing {
            DrawingItem::Stroke {
                points,
                color,
                width,
                erase,
                ..
            } => draw_polyline(dc, points, *color, *width, *erase),
            DrawingItem::Shape {
                tool,
                start,
                end,
                color,
                width,
                rotation,
                ..
            } => draw_shape(dc, tool.clone(), *start, *end, *color, *width, *rotation),
            DrawingItem::Text {
                start,
                text,
                color,
                width,
                rotation,
                outline,
                ..
            } => draw_text(dc, *start, text, *color, *width, *rotation, *outline),
            DrawingItem::Number {
                center,
                value,
                color,
                width,
                rotation,
                rounded,
                label,
                ..
            } => draw_number_marker(dc, *center, *value, *color, *width, *rotation, *rounded, *label),
        }
    }

    unsafe fn draw_active(dc: windows::Win32::Graphics::Gdi::HDC, drawing: &ActiveDrawing) {
        match drawing {
            ActiveDrawing::Stroke {
                points,
                color,
                width,
                erase,
            } => draw_polyline(dc, points, *color, *width, *erase),
            ActiveDrawing::Shape {
                tool,
                start,
                end,
                color,
                width,
            } => draw_shape(dc, tool.clone(), *start, *end, *color, *width, 0.0),
        }
    }

    fn ensure_gdiplus() -> bool {
        static TOKEN: OnceLock<Option<usize>> = OnceLock::new();
        TOKEN
            .get_or_init(|| unsafe {
                let input = GdiplusStartupInput {
                    version: 1,
                    debug_event_callback: std::ptr::null_mut(),
                    suppress_background_thread: 0,
                    suppress_external_codecs: 0,
                };
                let mut token = 0usize;
                if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) == 0 {
                    Some(token)
                } else {
                    None
                }
            })
            .is_some()
    }

    unsafe fn with_gdiplus_graphics<T>(
        dc: HDC,
        source_copy: bool,
        draw: impl FnOnce(*mut c_void) -> T,
    ) -> Option<T> {
        if !ensure_gdiplus() {
            return None;
        }
        let mut graphics = std::ptr::null_mut();
        if GdipCreateFromHDC(dc, &mut graphics) != 0 || graphics.is_null() {
            return None;
        }
        let _ = GdipSetSmoothingMode(graphics, 4);
        let _ = GdipSetPixelOffsetMode(graphics, 4);
        let _ = GdipSetCompositingMode(graphics, if source_copy { 1 } else { 0 });
        if let Some((dx, dy, scale)) = ICON_TRANSFORM.with(|t| t.get()) {
            // Icons are authored in 0.1px local units; scale first, then translate.
            let _ = GdipTranslateWorldTransform(graphics, dx, dy, 0);
            let _ = GdipScaleWorldTransform(graphics, scale, scale, 0);
        }
        let result = draw(graphics);
        GdipDeleteGraphics(graphics);
        Some(result)
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PointF {
        x: f32,
        y: f32,
    }

    thread_local! {
        /// (dx, dy, scale) applied to every GDI+ graphics created while an icon is drawn.
        static ICON_TRANSFORM: std::cell::Cell<Option<(f32, f32, f32)>> =
            const { std::cell::Cell::new(None) };
    }

    /// Runs `draw` with geometry expressed in 0.1px units around `center`, multiplied by
    /// `scale`, so small icons keep sub-pixel precision instead of snapping to whole pixels.
    unsafe fn with_icon_transform<T>(center: Point, scale: f64, draw: impl FnOnce() -> T) -> T {
        let previous = ICON_TRANSFORM.with(|t| {
            t.replace(Some((center.x as f32, center.y as f32, (scale / 10.0) as f32)))
        });
        let result = draw();
        ICON_TRANSFORM.with(|t| t.set(previous));
        result
    }

    unsafe fn create_gdiplus_pen(color: u32, width: i32) -> Option<*mut c_void> {
        let mut pen = std::ptr::null_mut();
        if GdipCreatePen1(color, width.max(1) as f32, 0, &mut pen) != 0 || pen.is_null() {
            return None;
        }
        let _ = GdipSetPenStartCap(pen, 2);
        let _ = GdipSetPenEndCap(pen, 2);
        let _ = GdipSetPenLineJoin(pen, 2);
        Some(pen)
    }

    unsafe fn draw_smooth_path(
        dc: HDC,
        points: &[Point],
        color: COLORREF,
        width: i32,
        erase: bool,
    ) -> bool {
        with_gdiplus_graphics(dc, erase, |graphics| {
            let Some(pen) =
                create_gdiplus_pen(if erase { 0 } else { argb_from_color(color) }, width)
            else {
                return false;
            };
            let mut path = std::ptr::null_mut();
            if GdipCreatePath(0, &mut path) != 0 || path.is_null() {
                GdipDeletePen(pen);
                return false;
            }

            let status = if points.len() == 2 {
                GdipAddPathLineI(path, points[0].x, points[0].y, points[1].x, points[1].y)
            } else {
                let mut status = 0;
                for index in 0..points.len() - 1 {
                    let [p1, c1, c2, p2] = stroke_curve(points, index);
                    status = GdipAddPathBezier(
                        path,
                        p1.0 as f32,
                        p1.1 as f32,
                        c1.0 as f32,
                        c1.1 as f32,
                        c2.0 as f32,
                        c2.1 as f32,
                        p2.0 as f32,
                        p2.1 as f32,
                    );
                    if status != 0 {
                        break;
                    }
                }
                status
            };
            let drawn = status == 0 && GdipDrawPath(graphics, pen, path) == 0;
            GdipDeletePath(path);
            GdipDeletePen(pen);
            drawn
        })
        .unwrap_or(false)
    }

    unsafe fn draw_antialiased_shape(
        dc: HDC,
        tool: &NativeTool,
        start: Point,
        end: Point,
        color: COLORREF,
        width: i32,
        rotation: f64,
    ) -> bool {
        with_gdiplus_graphics(dc, false, |graphics| {
            let Some(pen) = create_gdiplus_pen(argb_from_color(color), width) else {
                return false;
            };
            let left = start.x.min(end.x);
            let top = start.y.min(end.y);
            let shape_width = (end.x - start.x).abs().max(1);
            let shape_height = (end.y - start.y).abs().max(1);
            let status = match tool {
                NativeTool::Line => GdipDrawLineI(graphics, pen, start.x, start.y, end.x, end.y),
                NativeTool::Rectangle if rotation.abs() < f64::EPSILON => {
                    GdipDrawRectangleI(graphics, pen, left, top, shape_width, shape_height)
                }
                NativeTool::Ellipse if rotation.abs() < f64::EPSILON => {
                    GdipDrawEllipseI(graphics, pen, left, top, shape_width, shape_height)
                }
                NativeTool::Rectangle => {
                    let points =
                        rotated_shape_corners(start, end, rotation).map(|point| WinPoint {
                            x: point.x,
                            y: point.y,
                        });
                    GdipDrawPolygonI(graphics, pen, points.as_ptr(), points.len() as i32)
                }
                NativeTool::Ellipse => {
                    let center_x = (start.x + end.x) as f64 / 2.0;
                    let center_y = (start.y + end.y) as f64 / 2.0;
                    let radius_x = shape_width as f64 / 2.0;
                    let radius_y = shape_height as f64 / 2.0;
                    let cos = rotation.cos();
                    let sin = rotation.sin();
                    let points: Vec<WinPoint> = (0..96)
                        .map(|index| {
                            let angle = std::f64::consts::TAU * index as f64 / 96.0;
                            let x = radius_x * angle.cos();
                            let y = radius_y * angle.sin();
                            WinPoint {
                                x: (center_x + x * cos - y * sin).round() as i32,
                                y: (center_y + x * sin + y * cos).round() as i32,
                            }
                        })
                        .collect();
                    GdipDrawPolygonI(graphics, pen, points.as_ptr(), points.len() as i32)
                }
                NativeTool::CheckMark => {
                    let center = Point {
                        x: (start.x + end.x) / 2,
                        y: (start.y + end.y) / 2,
                    };
                    let points = [
                        Point {
                            x: left,
                            y: top + shape_height * 52 / 100,
                        },
                        Point {
                            x: left + shape_width * 38 / 100,
                            y: top + shape_height,
                        },
                        Point {
                            x: left + shape_width,
                            y: top,
                        },
                    ]
                    .map(|point| rotate_point(point, center, rotation));
                    let first = GdipDrawLineI(
                        graphics,
                        pen,
                        points[0].x,
                        points[0].y,
                        points[1].x,
                        points[1].y,
                    );
                    let second = GdipDrawLineI(
                        graphics,
                        pen,
                        points[1].x,
                        points[1].y,
                        points[2].x,
                        points[2].y,
                    );
                    if first == 0 {
                        second
                    } else {
                        first
                    }
                }
                NativeTool::CrossMark => {
                    let center = Point {
                        x: (start.x + end.x) / 2,
                        y: (start.y + end.y) / 2,
                    };
                    let points = [
                        Point { x: left, y: top },
                        Point {
                            x: left + shape_width,
                            y: top + shape_height,
                        },
                        Point {
                            x: left + shape_width,
                            y: top,
                        },
                        Point {
                            x: left,
                            y: top + shape_height,
                        },
                    ]
                    .map(|point| rotate_point(point, center, rotation));
                    let first = GdipDrawLineI(
                        graphics,
                        pen,
                        points[0].x,
                        points[0].y,
                        points[1].x,
                        points[1].y,
                    );
                    let second = GdipDrawLineI(
                        graphics,
                        pen,
                        points[2].x,
                        points[2].y,
                        points[3].x,
                        points[3].y,
                    );
                    if first == 0 {
                        second
                    } else {
                        first
                    }
                }
                _ => 1,
            };
            GdipDeletePen(pen);
            status == 0
        })
        .unwrap_or(false)
    }

    fn argb_from_color(color: COLORREF) -> u32 {
        let red = color.0 & 0xff;
        let green = (color.0 >> 8) & 0xff;
        let blue = (color.0 >> 16) & 0xff;
        0xff00_0000 | (red << 16) | (green << 8) | blue
    }

    unsafe fn draw_polyline(
        dc: windows::Win32::Graphics::Gdi::HDC,
        points: &[Point],
        color: COLORREF,
        width: i32,
        erase: bool,
    ) {
        if points.len() < 2 {
            return;
        }
        if draw_smooth_path(dc, points, color, width, erase) {
            return;
        }
        let pen = CreatePen(PS_SOLID, width.max(1), color);
        let old_pen = SelectObject(dc, pen);
        MoveToEx(dc, points[0].x, points[0].y, None);
        for point in points.iter().skip(1) {
            LineTo(dc, point.x, point.y);
        }
        SelectObject(dc, old_pen);
        DeleteObject(pen);
    }

    unsafe fn draw_shape(
        dc: windows::Win32::Graphics::Gdi::HDC,
        tool: NativeTool,
        start: Point,
        end: Point,
        color: COLORREF,
        width: i32,
        rotation: f64,
    ) {
        if matches!(tool, NativeTool::Mosaic) {
            draw_mosaic(dc, start, end, width);
            return;
        }
        if matches!(tool, NativeTool::Arrow) {
            draw_tapered_arrow(dc, start, end, color, width.max(1));
            return;
        }
        if draw_extra_shape(dc, tool, start, end, color, width, rotation) {
            return;
        }
        if draw_antialiased_shape(dc, &tool, start, end, color, width, rotation) {
            return;
        }
        let pen = CreatePen(PS_SOLID, width.max(1), color);
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
        match tool {
            NativeTool::Line => {
                MoveToEx(dc, start.x, start.y, None);
                LineTo(dc, end.x, end.y);
            }
            NativeTool::Rectangle => {
                if rotation.abs() < f64::EPSILON {
                    Rectangle(dc, start.x, start.y, end.x, end.y);
                } else {
                    let corners =
                        rotated_shape_corners(start, end, rotation).map(|point| WinPoint {
                            x: point.x,
                            y: point.y,
                        });
                    let _ = Polygon(dc, &corners);
                }
            }
            NativeTool::Ellipse => {
                if rotation.abs() < f64::EPSILON {
                    Ellipse(dc, start.x, start.y, end.x, end.y);
                } else {
                    let center_x = (start.x + end.x) as f64 / 2.0;
                    let center_y = (start.y + end.y) as f64 / 2.0;
                    let radius_x = (end.x - start.x).abs() as f64 / 2.0;
                    let radius_y = (end.y - start.y).abs() as f64 / 2.0;
                    let cos = rotation.cos();
                    let sin = rotation.sin();
                    let points: Vec<WinPoint> = (0..48)
                        .map(|index| {
                            let angle = std::f64::consts::TAU * index as f64 / 48.0;
                            let x = radius_x * angle.cos();
                            let y = radius_y * angle.sin();
                            WinPoint {
                                x: (center_x + x * cos - y * sin).round() as i32,
                                y: (center_y + x * sin + y * cos).round() as i32,
                            }
                        })
                        .collect();
                    let _ = Polygon(dc, &points);
                }
            }
            NativeTool::CheckMark => {
                let center = Point {
                    x: (start.x + end.x) / 2,
                    y: (start.y + end.y) / 2,
                };
                let left = start.x.min(end.x);
                let top = start.y.min(end.y);
                let shape_width = (end.x - start.x).abs().max(1);
                let shape_height = (end.y - start.y).abs().max(1);
                let points = [
                    Point {
                        x: left,
                        y: top + shape_height * 52 / 100,
                    },
                    Point {
                        x: left + shape_width * 38 / 100,
                        y: top + shape_height,
                    },
                    Point {
                        x: left + shape_width,
                        y: top,
                    },
                ]
                .map(|point| rotate_point(point, center, rotation));
                MoveToEx(dc, points[0].x, points[0].y, None);
                LineTo(dc, points[1].x, points[1].y);
                LineTo(dc, points[2].x, points[2].y);
            }
            NativeTool::CrossMark => {
                let center = Point {
                    x: (start.x + end.x) / 2,
                    y: (start.y + end.y) / 2,
                };
                let corners = rotated_shape_corners(start, end, rotation);
                MoveToEx(dc, corners[0].x, corners[0].y, None);
                LineTo(dc, corners[2].x, corners[2].y);
                MoveToEx(dc, corners[1].x, corners[1].y, None);
                LineTo(dc, corners[3].x, corners[3].y);
            }
            _ => {}
        }
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
    }

    unsafe fn draw_tapered_arrow(
        dc: windows::Win32::Graphics::Gdi::HDC,
        start: Point,
        end: Point,
        color: COLORREF,
        width: i32,
    ) {
        let dx = (end.x - start.x) as f64;
        let dy = (end.y - start.y) as f64;
        let distance = (dx * dx + dy * dy).sqrt();
        if distance < 2.0 {
            return;
        }
        let ux = dx / distance;
        let uy = dy / distance;
        let nx = -uy;
        let ny = ux;
        let head_length = (24.0 + width as f64 * 0.7)
            .clamp(26.0, 36.0)
            .min(distance * 0.38);
        let head_half = (11.0 + width as f64 * 0.9)
            .clamp(14.0, 25.0)
            .min(distance * 0.2);
        let start_half = 0.7;
        let shaft_half = (3.0 + width as f64 * 0.45).clamp(4.0, 10.0);
        let point = |along: f64, normal: f64| WinPoint {
            x: (start.x as f64 + ux * along + nx * normal).round() as i32,
            y: (start.y as f64 + uy * along + ny * normal).round() as i32,
        };
        let head_base = distance - head_length;
        let points = [
            point(0.0, start_half),
            point(head_base, shaft_half),
            point(head_base, head_half),
            WinPoint { x: end.x, y: end.y },
            point(head_base, -head_half),
            point(head_base, -shaft_half),
            point(0.0, -start_half),
        ];
        if with_gdiplus_graphics(dc, false, |graphics| {
            let mut brush = std::ptr::null_mut();
            if GdipCreateSolidFill(argb_from_color(color), &mut brush) != 0 || brush.is_null() {
                return false;
            }
            let status = GdipFillPolygonI(graphics, brush, points.as_ptr(), points.len() as i32, 0);
            GdipDeleteBrush(brush);
            status == 0
        })
        .unwrap_or(false)
        {
            return;
        }
        let brush = CreateSolidBrush(color);
        let old_brush = SelectObject(dc, brush);
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let _ = Polygon(dc, &points);
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        DeleteObject(brush);
    }

    unsafe fn draw_text(
        dc: windows::Win32::Graphics::Gdi::HDC,
        start: Point,
        text: &str,
        color: COLORREF,
        width: i32,
        rotation: f64,
        outline: Option<COLORREF>,
    ) {
        let height = -text_font_size(width);
        // GDI font escapement uses the opposite rotation direction from our
        // screen-coordinate geometry (where positive Y points downward).
        let escapement = (-rotation.to_degrees() * 10.0).round() as i32;
        let font = CreateFontW(
            height,
            0,
            escapement,
            escapement,
            400,
            0,
            0,
            0,
            0,
            0,
            0,
            NON_ANTIALIASED_FONT_QUALITY,
            0,
            PCWSTR(wide("Microsoft JhengHei").as_ptr()),
        );
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT);
        let old_color = windows::Win32::Graphics::Gdi::SetTextColor(dc, gdi_visible_color(color));
        let wide_text: Vec<u16> = text.encode_utf16().collect();
        if let Some(outline) = outline {
            // Outline: the same text stamped around the glyphs, then the real colour on top.
            // A thin, even outline: stamp every offset inside a small disc so no gaps remain.
            let reach = (text_font_size(width) / 30).max(1);
            windows::Win32::Graphics::Gdi::SetTextColor(dc, gdi_visible_color(outline));
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    if (dx != 0 || dy != 0) && dx * dx + dy * dy <= reach * reach + 1 {
                        let _ = TextOutW(dc, start.x + dx, start.y + dy, &wide_text);
                    }
                }
            }
            windows::Win32::Graphics::Gdi::SetTextColor(dc, gdi_visible_color(color));
        }
        let _ = TextOutW(dc, start.x, start.y, &wide_text);
        windows::Win32::Graphics::Gdi::SetTextColor(dc, old_color);
        SelectObject(dc, old_font);
        DeleteObject(font);
    }

    fn text_font_size(width: i32) -> i32 {
        18.max(width * 4)
    }

    fn default_tool_width(tool: NativeTool) -> i32 {
        if matches!(tool, NativeTool::Text) { 15 } else { 5 }
    }

    fn clamp_tool_width(tool: NativeTool, editing_text: bool, width: i32) -> i32 {
        if editing_text || matches!(tool, NativeTool::Text) { width.clamp(15, 45) }
        else { width.clamp(1, 15) }
    }

    fn replace_edit_selection(edit: &mut EditSession, text: &str) {
        let start = edit.anchor.min(edit.caret);
        let end = edit.anchor.max(edit.caret);
        edit.text.replace_range(start..end, text);
        edit.caret = start + text.len();
        edit.anchor = edit.caret;
    }

    fn edit_key(edit: &mut EditSession, key: u32, shift: bool, ctrl: bool) -> bool {
        let previous = edit.text[..edit.caret].char_indices().last().map(|(i, _)| i).unwrap_or(0);
        let next = edit.text[edit.caret..].chars().next().map(|ch| edit.caret + ch.len_utf8()).unwrap_or(edit.caret);
        match key {
            0x41 if ctrl => { edit.anchor = 0; edit.caret = edit.text.len(); }
            0x25 | 0x27 | 0x24 | 0x23 => {
                edit.caret = match key {
                    0x24 => 0,
                    0x23 => edit.text.len(),
                    0x25 if !shift && edit.anchor != edit.caret => edit.anchor.min(edit.caret),
                    0x27 if !shift && edit.anchor != edit.caret => edit.anchor.max(edit.caret),
                    0x25 => previous,
                    _ => next,
                };
                if !shift { edit.anchor = edit.caret; }
            }
            8 | 0x2e => {
                if edit.anchor == edit.caret { edit.anchor = if key == 8 { previous } else { next }; }
                replace_edit_selection(edit, "");
            }
            _ => return false,
        }
        true
    }

    unsafe fn edit_positions(edit: &EditSession) -> Vec<(usize, i32)> {
        let dc = GetDC(HWND(0));
        let font = CreateFontW(-text_font_size(edit.width), 0, 0, 0, 400,
            0, 0, 0, 0, 0, 0, NON_ANTIALIASED_FONT_QUALITY, 0,
            PCWSTR(wide("Microsoft JhengHei").as_ptr()));
        let old = SelectObject(dc, font);
        let mut positions = vec![(0, 0)];
        for (index, ch) in edit.text.char_indices() {
            let end = index + ch.len_utf8();
            let text: Vec<u16> = edit.text[..end].encode_utf16().collect();
            let mut size = SIZE::default();
            let _ = GetTextExtentPoint32W(dc, &text, &mut size);
            positions.push((end, size.cx));
        }
        SelectObject(dc, old);
        DeleteObject(font);
        ReleaseDC(HWND(0), dc);
        positions
    }

    fn edit_origin(edit: &EditSession) -> Point {
        Point { x: edit.start.x + TEXT_PADDING, y: edit.start.y + TEXT_PADDING }
    }

    unsafe fn text_edit_index(edit: &EditSession, point: Point) -> usize {
        let origin = edit_origin(edit);
        let local = rotate_point(point, origin, -edit.rotation);
        edit_positions(edit).into_iter().min_by_key(|(_, x)| (local.x - origin.x - x).abs())
            .map(|(index, _)| index).unwrap_or(0)
    }

    unsafe fn text_edit_hit(edit: &EditSession, point: Point) -> bool {
        let origin = edit_origin(edit);
        let local = rotate_point(point, origin, -edit.rotation);
        let width = edit_positions(edit).last().map(|(_, x)| *x).unwrap_or(0);
        local.x >= origin.x - TEXT_PADDING && local.x <= origin.x + width + TEXT_PADDING
            && local.y >= origin.y - TEXT_PADDING
            && local.y <= origin.y + text_font_size(edit.width) + TEXT_PADDING
    }

    unsafe fn draw_edit_selection(dc: HDC, edit: &EditSession) {
        let positions = edit_positions(edit);
        let x = |index| positions.iter().find(|(i, _)| *i == index).map(|(_, x)| *x).unwrap_or(0);
        let origin = edit_origin(edit);
        let point = |x, y| rotate_point(Point { x: origin.x + x, y: origin.y + y }, origin, edit.rotation);
        let height = text_font_size(edit.width);
        if edit.anchor != edit.caret {
            let left = x(edit.anchor.min(edit.caret));
            let right = x(edit.anchor.max(edit.caret));
            let points = [point(left, 0), point(right, 0), point(right, height), point(left, height)]
                .map(|p| WinPoint { x: p.x, y: p.y });
            let brush = CreateSolidBrush(COLORREF(0x00ff_d6ad));
            let old_brush = SelectObject(dc, brush);
            let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
            let _ = Polygon(dc, &points);
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
            DeleteObject(brush);
        }
        let pen = CreatePen(PS_SOLID, 1, gdi_visible_color(edit.color));
        let old = SelectObject(dc, pen);
        let top = point(x(edit.caret), 0);
        let bottom = point(x(edit.caret), height);
        MoveToEx(dc, top.x, top.y, None);
        LineTo(dc, bottom.x, bottom.y);
        SelectObject(dc, old);
        DeleteObject(pen);
    }

    fn existing_text_session(index: usize, drawing: &DrawingItem) -> Option<EditSession> {
        if let DrawingItem::Text { start, text, color, width, rotation, outline, .. } = drawing {
            Some(EditSession { caret: text.len(), anchor: 0, dragging: false,
                target: Some(index), rotation: *rotation,
                start: Point { x: start.x - TEXT_PADDING, y: start.y - TEXT_PADDING },
                text: text.clone(), color: *color, width: *width, outline: *outline })
        } else { None }
    }

    fn replace_text_content(drawing: &mut DrawingItem, text: String, width: i32, color: COLORREF) {
        if let DrawingItem::Text { text: content, width: size, color: ink, .. } = drawing {
            *content = text;
            *size = width;
            *ink = color;
        }
    }

    fn gdi_visible_color(color: COLORREF) -> COLORREF {
        if color.0 & 0x00ff_ffff == 0 {
            COLORREF(0x0001_0101)
        } else {
            color
        }
    }

    /// Outline of the rounded-rectangle number badge (same bounds as the circle).
    fn roman_numeral(value: u32) -> String {
        const PARTS: [(u32, &str); 13] = [
            (1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"),
            (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I"),
        ];
        let mut n = value.clamp(1, 3999);
        let mut out = String::new();
        for (amount, text) in PARTS {
            while n >= amount {
                out.push_str(text);
                n -= amount;
            }
        }
        out
    }

    /// Marker label: 1, 2, 3 … or (letters) A … Z, AA, AB …
    fn number_label(value: u32, label: u8) -> String {
        if label == 2 {
            return roman_numeral(value);
        }
        if label != 1 {
            return value.to_string();
        }
        let mut n = value.max(1);
        let mut out = Vec::new();
        while n > 0 {
            n -= 1;
            out.push((b'A' + (n % 26) as u8) as char);
            n /= 26;
        }
        out.iter().rev().collect()
    }

    fn rounded_square_points(center: Point, radius: i32) -> Vec<WinPoint> {
        let corner = (radius as f64 * 0.42).max(3.0);
        let inner = radius as f64 - corner;
        let steps = 10;
        let mut points = Vec::with_capacity(steps * 4 + 4);
        // Corner centres, walking clockwise from the top-right one.
        for (index, (sx, sy)) in [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].into_iter().enumerate() {
            let base = (index as f64 - 1.0) * std::f64::consts::FRAC_PI_2;
            for step in 0..=steps {
                let angle = base + std::f64::consts::FRAC_PI_2 * step as f64 / steps as f64;
                points.push(WinPoint {
                    x: (center.x as f64 + sx * inner + corner * angle.cos()).round() as i32,
                    y: (center.y as f64 + sy * inner + corner * angle.sin()).round() as i32,
                });
            }
        }
        points
    }

    unsafe fn draw_number_marker(
        dc: HDC,
        center: Point,
        value: u32,
        color: COLORREF,
        width: i32,
        rotation: f64,
        rounded: bool,
        label: u8,
    ) {
        let radius = number_radius(width);
        let badge = if rounded { Some(rounded_square_points(center, radius)) } else { None };
        let smooth_circle = with_gdiplus_graphics(dc, false, |graphics| {
            let mut brush = std::ptr::null_mut();
            if GdipCreateSolidFill(argb_from_color(color), &mut brush) != 0 || brush.is_null() {
                return false;
            }
            let status = match &badge {
                Some(points) => GdipFillPolygonI(graphics, brush, points.as_ptr(), points.len() as i32, 0),
                None => GdipFillEllipseI(
                    graphics,
                    brush,
                    center.x - radius,
                    center.y - radius,
                    radius * 2,
                    radius * 2,
                ),
            };
            GdipDeleteBrush(brush);
            status == 0
        })
        .unwrap_or(false);
        if !smooth_circle {
            let brush = CreateSolidBrush(color);
            let old_brush = SelectObject(dc, brush);
            let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
            match &badge {
                Some(points) => {
                    let _ = Polygon(dc, points);
                }
                None => {
                    Ellipse(
                        dc,
                        center.x - radius,
                        center.y - radius,
                        center.x + radius,
                        center.y + radius,
                    );
                }
            }
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
            DeleteObject(brush);
        }

        let text = number_label(value, label);
        let digit_count = text.chars().count() as i32;
        let font_size = if digit_count >= 3 {
            radius.max(16)
        } else {
            (radius * 6 / 5).max(16)
        };
        let escapement = (-rotation.to_degrees() * 10.0).round() as i32;
        let font = CreateFontW(
            -font_size,
            0,
            escapement,
            escapement,
            400,
            0,
            0,
            0,
            0,
            0,
            0,
            NON_ANTIALIASED_FONT_QUALITY,
            0,
            PCWSTR(wide("Microsoft JhengHei").as_ptr()),
        );
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT);
        let old_color = windows::Win32::Graphics::Gdi::SetTextColor(dc, COLORREF(0x00ff_ffff));
        let wide_text: Vec<u16> = text.encode_utf16().collect();
        let mut text_size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &wide_text, &mut text_size);
        let origin = rotate_point(
            Point {
                x: center.x - text_size.cx / 2,
                y: center.y - text_size.cy / 2,
            },
            center,
            rotation,
        );
        let _ = TextOutW(dc, origin.x, origin.y, &wide_text);
        windows::Win32::Graphics::Gdi::SetTextColor(dc, old_color);
        SelectObject(dc, old_font);
        DeleteObject(font);
    }

    unsafe fn create_text_editor(state: &mut OverlayState, point: Point) {
        cancel_text_editor(state);
        state.edit = Some(EditSession {
            caret: 0,
            anchor: 0,
            dragging: false,
            target: None,
            rotation: 0.0,
            start: point,
            text: String::new(),
            color: state.color,
            width: state.width.max(1),
            outline: state.text_outline,
        });
        if let Some(hwnd) = state
            .input_hwnd
            .or_else(|| surface_hwnd_for_point(state, point))
        {
            state.input_hwnd = Some(hwnd);
            let _ = SetFocus(hwnd);
        }
        refresh_overlay(state);
    }

    unsafe fn commit_text_editor(state: &mut OverlayState) {
        let Some(edit) = state.edit.take() else {
            return;
        };
        let text = edit.text.trim().to_string();
        if let Some(index) = edit.target {
            let before = state.drawings.clone();
            if let Some(drawing) = state.drawings.get_mut(index) {
                // Keep the original object and its group/transform until commit.
                if text.is_empty() { state.drawings.remove(index); }
                else {
                    replace_text_content(drawing, text, edit.width, edit.color);
                    if let DrawingItem::Text { outline, .. } = drawing { *outline = edit.outline; }
                }
                record_change(state, before);
            }
            state.gesture_before = None;
            refresh_overlay(state);
            return;
        }
        if !text.is_empty() {
            let before = state.drawings.clone();
            state.drawings.push(DrawingItem::Text {
                start: Point {
                    x: edit.start.x + TEXT_PADDING,
                    y: edit.start.y + TEXT_PADDING,
                },
                text,
                color: edit.color,
                width: edit.width,
                rotation: 0.0,
                group: None,
                outline: edit.outline,
            });
            record_change(state, before);
        }
        state.gesture_before = None;
        refresh_overlay(state);
    }

    unsafe fn cancel_text_editor(state: &mut OverlayState) {
        state.edit = None;
        state.gesture_before = None;
        refresh_overlay(state);
    }

    fn raise_toolbar(app: &AppHandle) {
        if TOOLBAR_HIDDEN.load(Ordering::Relaxed) { return; }
        let Some(toolbar) = app.get_webview_window("drawing-toolbar") else {
            return;
        };
        let Ok(hwnd) = toolbar.hwnd() else {
            return;
        };
        unsafe {
            let toolbar_hwnd = HWND(hwnd.0 as isize);
            let root = GetAncestor(toolbar_hwnd, GA_ROOT);
            let target = if root.0 == 0 { toolbar_hwnd } else { root };
            checked_set_window_pos(
                target,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
    }

    fn is_click_through_or_passthrough_point(hwnd: HWND, lparam: LPARAM) -> bool {
        let point = lparam_point(lparam);
        overlay_state()
            .try_lock()
            .ok()
            .and_then(|guard| {
                guard
                    .as_ref()
                    .filter(|state| is_surface_hwnd(state, hwnd))
                    .map(|state| {
                        state.click_through || is_toolbar_passthrough_point(state, point, true)
                    })
            })
            .unwrap_or(true)
    }

    unsafe fn input_surfaces_released(surfaces: &[OverlaySurface]) -> bool {
        let capture = GetCapture();
        surfaces.iter().all(|surface| {
            !IsWindowVisible(surface.input_hwnd).as_bool() && capture != surface.input_hwnd
        })
    }

    unsafe fn create_input_region(bounds: RECT, toolbar: Option<RECT>) -> Option<windows::Win32::Graphics::Gdi::HRGN> {
        use windows::Win32::Graphics::Gdi::{CreateRectRgn, CombineRgn, RGN_DIFF};
        let region = CreateRectRgn(0, 0, bounds.right - bounds.left, bounds.bottom - bounds.top);
        if region.0 == 0 { return None; }
        if let Some(toolbar) = toolbar {
            let hole = CreateRectRgn(toolbar.left - bounds.left, toolbar.top - bounds.top,
                toolbar.right - bounds.left, toolbar.bottom - bounds.top);
            if hole.0 == 0 {
                DeleteObject(region);
                return None;
            }
            let result = CombineRgn(region, region, hole, RGN_DIFF);
            DeleteObject(hole);
            if result.0 == 0 {
                DeleteObject(region);
                return None;
            }
        }
        Some(region)
    }

    unsafe fn sync_input_surface_regions(state: &OverlayState) {
        use windows::Win32::Graphics::Gdi::SetWindowRgn;
        // HTTRANSPARENT only forwards within the same thread. Remove the
        // toolbar rectangle from the input window instead, even when activated.
        for surface in &state.surfaces {
            let Some(region) = create_input_region(surface.bounds, state.toolbar_passthrough) else {
                record_error("Failed to create toolbar input exclusion region");
                continue;
            };
            if SetWindowRgn(surface.input_hwnd, region, false) == 0 {
                DeleteObject(region);
                record_error(format!("Failed to apply toolbar input exclusion: {}", std::io::Error::last_os_error()));
            }
            // Windows owns the region after a successful SetWindowRgn.
        }
    }

    unsafe fn sync_input_surface_visibility(state: &mut OverlayState) {
        if state.probe.is_some() { return; }
        sync_input_surface_regions(state);
        let capture_input = state.visible && !state.click_through;
        if !capture_input {
            ReleaseCapture();
            state.input_hwnd = None;
        }

        for surface in &state.surfaces {
            if capture_input && surface.display_ready {
                checked_set_window_pos(
                    surface.input_hwnd,
                    HWND_TOPMOST,
                    surface.bounds.left,
                    surface.bounds.top,
                    (surface.bounds.right - surface.bounds.left).max(1),
                    (surface.bounds.bottom - surface.bounds.top).max(1),
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            } else {
                ShowWindow(surface.input_hwnd, SW_HIDE);
            }
        }
    }

    fn global_point_for_drawing(state: &OverlayState, x: i32, y: i32) -> Option<Point> {
        if !state.visible || state.probe.is_some() || matches!(state.tool, NativeTool::Pointer) {
            return None;
        }
        let global = Point { x, y };
        if is_toolbar_passthrough_point(state, global, true) {
            return None;
        }
        if x < state.bounds.left
            || x >= state.bounds.right
            || y < state.bounds.top
            || y >= state.bounds.bottom
        {
            return None;
        }
        Some(Point {
            x: x - state.bounds.left,
            y: y - state.bounds.top,
        })
    }

    fn is_toolbar_passthrough_point(
        state: &OverlayState,
        point: Point,
        point_is_global: bool,
    ) -> bool {
        let global = if point_is_global {
            point
        } else {
            Point {
                x: point.x + state.bounds.left,
                y: point.y + state.bounds.top,
            }
        };
        state
            .toolbar_passthrough
            .as_ref()
            .map(|rect| {
                global.x >= rect.left
                    && global.x < rect.right
                    && global.y >= rect.top
                    && global.y < rect.bottom
            })
            .unwrap_or(false)
    }

    unsafe fn create_tool_cursor(
        tool: NativeTool,
        width: i32,
        next_number: u32,
        color: COLORREF,
        rounded: bool,
        label: u8,
    ) -> (HCURSOR, bool) {
        let custom = match tool {
            NativeTool::Pen => create_pen_cursor(),
            NativeTool::Eraser => create_eraser_cursor(width),
            // The number tool uses the plain cross; the next number appears only once placed.
            NativeTool::Number => None,
            NativeTool::CheckMark | NativeTool::CrossMark => {
                create_stamp_cursor(tool, color, width)
            }
            _ => None,
        };
        if let Some(cursor) = custom {
            return (cursor, true);
        }

        let resource = match tool {
            NativeTool::Pointer | NativeTool::Select => IDC_ARROW,
            NativeTool::Text => IDC_IBEAM,
            _ => IDC_CROSS,
        };
        (LoadCursorW(None, resource).unwrap_or(HCURSOR(0)), false)
    }

    unsafe fn replace_tool_cursor(state: &mut OverlayState, apply_now: bool) {
        let (cursor, owned) =
            create_tool_cursor(state.tool, state.width, state.next_number, state.color, state.number_rounded, state.number_letters);
        if cursor.0 == 0 {
            return;
        }
        let previous = state.cursor;
        let previous_owned = state.cursor_owned;
        state.cursor = cursor;
        state.cursor_owned = owned;
        let cursor_replaced = apply_now || state.visible;
        if cursor_replaced {
            SetCursor(cursor);
        }
        if previous_owned && previous.0 != 0 && previous != cursor {
            state.retired_cursors.push(previous);
        }
        if cursor_replaced {
            destroy_retired_cursors(state);
        }
    }

    unsafe fn restore_system_cursor() -> bool {
        if let Ok(cursor) = LoadCursorW(None, IDC_ARROW) {
            SetCursor(cursor);
            true
        } else {
            false
        }
    }

    unsafe fn destroy_retired_cursors(state: &mut OverlayState) {
        for cursor in state.retired_cursors.drain(..) {
            if cursor.0 != 0 && cursor != state.cursor {
                let _ = DestroyCursor(cursor);
            }
        }
    }

    unsafe fn set_overlay_cursor(hwnd: HWND) -> bool {
        let Ok(state_guard) = overlay_state().try_lock() else {
            return false;
        };
        let Some(state) = state_guard.as_ref() else {
            return false;
        };
        if !is_surface_hwnd(state, hwnd) || !state.visible || (state.cursor.0 == 0 && !zoom_view_only(state)) {
            return false;
        }
        if state.radial.is_some() || zoom_view_only(state) {
            SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
        } else {
            SetCursor(state.cursor);
        }
        true
    }

    unsafe fn create_pen_cursor() -> Option<HCURSOR> {
        create_argb_cursor(40, 4, 35, |dc| {
            // Match the toolbar's Lucide pencil: a slim outlined body, a dark
            // graphite tip, and the short diagonal cap separator.
            let outline = CreatePen(PS_SOLID, 2, COLORREF(0x0028_2828));
            let fill = CreateSolidBrush(COLORREF(0x00f8_f8f8));
            let old_pen = SelectObject(dc, outline);
            let old_brush = SelectObject(dc, fill);
            let body = [
                WinPoint { x: 4, y: 35 },
                WinPoint { x: 8, y: 24 },
                WinPoint { x: 27, y: 5 },
                WinPoint { x: 36, y: 14 },
                WinPoint { x: 17, y: 33 },
            ];
            let _ = Polygon(dc, &body);

            MoveToEx(dc, 25, 8, None);
            LineTo(dc, 33, 16);

            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
            DeleteObject(fill);
            DeleteObject(outline);

            let tip_brush = CreateSolidBrush(COLORREF(0x0028_2828));
            let old_tip_brush = SelectObject(dc, tip_brush);
            let old_tip_pen = SelectObject(dc, GetStockObject(NULL_PEN));
            let tip = [
                WinPoint { x: 4, y: 35 },
                WinPoint { x: 8, y: 24 },
                WinPoint { x: 14, y: 30 },
            ];
            let _ = Polygon(dc, &tip);
            SelectObject(dc, old_tip_pen);
            SelectObject(dc, old_tip_brush);
            DeleteObject(tip_brush);
        })
    }

    unsafe fn create_eraser_cursor(width: i32) -> Option<HCURSOR> {
        let diameter = (width.clamp(1, 15) * ERASER_WIDTH_MULTIPLIER).clamp(12, 180);
        let size = diameter + 20;
        let center = size / 2;
        create_argb_cursor(size, center as u32, center as u32, |dc| {
            let circle_pen = CreatePen(PS_DOT, 1, COLORREF(0x0070_7070));
            let old_pen = SelectObject(dc, circle_pen);
            let old_brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
            let radius = diameter / 2;
            Ellipse(
                dc,
                center - radius,
                center - radius,
                center + radius,
                center + radius,
            );
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
            DeleteObject(circle_pen);

            let eraser_pen = CreatePen(PS_SOLID, 2, COLORREF(0x0018_1818));
            let eraser_brush = CreateSolidBrush(COLORREF(0x00f4_f4f4));
            let old_eraser_pen = SelectObject(dc, eraser_pen);
            let old_eraser_brush = SelectObject(dc, eraser_brush);
            let eraser = [
                WinPoint {
                    x: center - 10,
                    y: center + 2,
                },
                WinPoint {
                    x: center - 3,
                    y: center - 8,
                },
                WinPoint {
                    x: center + 11,
                    y: center + 1,
                },
                WinPoint {
                    x: center + 4,
                    y: center + 11,
                },
            ];
            let _ = Polygon(dc, &eraser);
            MoveToEx(dc, center - 3, center - 8, None);
            LineTo(dc, center + 4, center + 11);
            SelectObject(dc, old_eraser_brush);
            SelectObject(dc, old_eraser_pen);
            DeleteObject(eraser_brush);
            DeleteObject(eraser_pen);
        })
    }

    unsafe fn create_number_cursor(value: u32, color: COLORREF, width: i32, rounded: bool, label: u8) -> Option<HCURSOR> {
        let radius = number_radius(width).clamp(16, 44);
        let cursor_size = radius * 2 + 8;
        let center = cursor_size / 2;

        create_argb_cursor(cursor_size, center as u32, center as u32, |dc| {
            // Pure black has zero RGB bits and would be treated as transparent
            // by the ARGB cursor conversion below, so use a visually black value.
            let fill_color = if color.0 & 0x00ff_ffff == 0 {
                COLORREF(0x0001_0101)
            } else {
                color
            };
            let brush = CreateSolidBrush(fill_color);
            let old_brush = SelectObject(dc, brush);
            let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
            if rounded {
                let points = rounded_square_points(Point { x: center, y: center }, radius);
                let _ = Polygon(dc, &points);
            } else {
                Ellipse(
                    dc,
                    center - radius,
                    center - radius,
                    center + radius,
                    center + radius,
                );
            }
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
            DeleteObject(brush);

            let text = number_label(value, label);
            let digit_count = text.chars().count();
            let font_size = if digit_count >= 3 {
                radius.max(16)
            } else {
                (radius * 6 / 5).max(16)
            };
            let font = CreateFontW(
                -font_size,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                0,
                0,
                0,
                NON_ANTIALIASED_FONT_QUALITY,
                0,
                PCWSTR(wide("Microsoft JhengHei").as_ptr()),
            );
            let old_font = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT);
            let old_color = windows::Win32::Graphics::Gdi::SetTextColor(dc, COLORREF(0x00ff_ffff));
            let wide_text: Vec<u16> = text.encode_utf16().collect();
            let mut text_size = SIZE::default();
            let _ = GetTextExtentPoint32W(dc, &wide_text, &mut text_size);
            let _ = TextOutW(
                dc,
                center - text_size.cx / 2,
                center - text_size.cy / 2,
                &wide_text,
            );
            windows::Win32::Graphics::Gdi::SetTextColor(dc, old_color);
            SelectObject(dc, old_font);
            DeleteObject(font);
        })
    }

    unsafe fn create_stamp_cursor(
        tool: NativeTool,
        color: COLORREF,
        width: i32,
    ) -> Option<HCURSOR> {
        let radius = stamp_radius(width).clamp(16, 44);
        let cursor_size = radius * 2 + 8;
        let center = cursor_size / 2;
        let line_color = if color.0 & 0x00ff_ffff == 0 {
            COLORREF(0x0001_0101)
        } else {
            color
        };

        create_argb_cursor(cursor_size, center as u32, center as u32, |dc| {
            let pen = CreatePen(PS_SOLID, width.clamp(2, 15), line_color);
            let old_pen = SelectObject(dc, pen);
            let left = center - radius;
            let top = center - radius;
            let right = center + radius;
            let bottom = center + radius;
            match tool {
                NativeTool::CheckMark => {
                    MoveToEx(dc, left, top + radius, None);
                    LineTo(dc, left + radius * 3 / 4, bottom);
                    LineTo(dc, right, top);
                }
                NativeTool::CrossMark => {
                    MoveToEx(dc, left, top, None);
                    LineTo(dc, right, bottom);
                    MoveToEx(dc, right, top, None);
                    LineTo(dc, left, bottom);
                }
                _ => {}
            }
            SelectObject(dc, old_pen);
            DeleteObject(pen);
        })
    }

    unsafe fn create_argb_cursor<F>(
        size: i32,
        hotspot_x: u32,
        hotspot_y: u32,
        draw: F,
    ) -> Option<HCURSOR>
    where
        F: FnOnce(HDC),
    {
        let screen_dc = GetDC(HWND(0));
        if screen_dc.0 == 0 {
            return None;
        }
        let memory_dc = CreateCompatibleDC(screen_dc);
        if memory_dc.0 == 0 {
            ReleaseDC(HWND(0), screen_dc);
            return None;
        }

        let mut bitmap_info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0 as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(color_bitmap) = CreateDIBSection(
            memory_dc,
            &mut bitmap_info,
            DIB_RGB_COLORS,
            &mut bits,
            HANDLE(0),
            0,
        ) else {
            DeleteDC(memory_dc);
            ReleaseDC(HWND(0), screen_dc);
            return None;
        };
        if bits.is_null() {
            DeleteObject(color_bitmap);
            DeleteDC(memory_dc);
            ReleaseDC(HWND(0), screen_dc);
            return None;
        }

        let old_bitmap = SelectObject(memory_dc, color_bitmap);
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        pixels.fill(0);
        SetBkMode(memory_dc, TRANSPARENT);
        draw(HDC(memory_dc.0));
        for pixel in pixels.iter_mut() {
            if (*pixel & 0x00ff_ffff) != 0 {
                *pixel |= 0xff00_0000;
            }
        }

        let mask_stride = ((size as usize + 15) / 16) * 2;
        // The AND mask is used when a compositor cannot honor the ARGB cursor.
        // Keep transparent pixels set to 1 and clear only the visible icon bits;
        // an all-zero mask makes the cursor's full bitmap appear as a small box.
        let mut mask_bits = vec![0xffu8; mask_stride * size as usize];
        for y in 0..size as usize {
            for x in 0..size as usize {
                if (pixels[y * size as usize + x] >> 24) != 0 {
                    let byte = y * mask_stride + x / 8;
                    mask_bits[byte] &= !(0x80 >> (x % 8));
                }
            }
        }
        SelectObject(memory_dc, old_bitmap);

        let mask_bitmap = CreateBitmap(size, size, 1, 1, Some(mask_bits.as_ptr() as *const c_void));
        let icon_info = ICONINFO {
            fIcon: false.into(),
            xHotspot: hotspot_x,
            yHotspot: hotspot_y,
            hbmMask: mask_bitmap,
            hbmColor: color_bitmap,
        };
        let cursor = CreateIconIndirect(&icon_info)
            .ok()
            .map(|icon| HCURSOR(icon.0));

        DeleteObject(mask_bitmap);
        DeleteObject(color_bitmap);
        DeleteDC(memory_dc);
        ReleaseDC(HWND(0), screen_dc);
        cursor
    }

    fn parse_color(value: &str) -> COLORREF {
        let value = value.trim_start_matches('#');
        let parsed = u32::from_str_radix(value, 16).unwrap_or(0xef2b2d);
        let red = (parsed >> 16) & 0xff;
        let green = (parsed >> 8) & 0xff;
        let blue = parsed & 0xff;
        COLORREF(red | (green << 8) | (blue << 16))
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(once(0)).collect()
    }

    fn emit_history(state: &OverlayState) {
        let _ = state.app.emit_to(
            "drawing-toolbar",
            "drawing-history",
            DrawingHistoryPayload { can_undo: !state.history.undo.is_empty(), can_redo: !state.history.redo.is_empty() },
        );
    }

    fn emit_width(app: &AppHandle, width: i32) {
        let _ = app.emit_to(
            "drawing-toolbar",
            "drawing-width-changed",
            DrawingWidthPayload { width },
        );
    }

    fn emit_selection_state(state: &OverlayState) {
        let _ = state.app.emit_to(
            "drawing-toolbar",
            "drawing-selection-changed",
            DrawingSelectionPayload {
                count: state.selected.len(),
                grouped: selected_common_group(state).is_some(),
                color: selected_common_color(state).map(color_hex),
            },
        );
    }

    /// The color every selected (non-eraser) object shares, so the toolbar can check it.
    fn selected_common_color(state: &OverlayState) -> Option<COLORREF> {
        let mut common: Option<COLORREF> = None;
        for index in &state.selected {
            let color = match state.drawings.get(*index)? {
                DrawingItem::Stroke { erase: true, .. } => continue,
                DrawingItem::Stroke { color, .. }
                | DrawingItem::Shape { color, .. }
                | DrawingItem::Text { color, .. }
                | DrawingItem::Number { color, .. } => *color,
            };
            match common {
                None => common = Some(color),
                Some(existing) if existing.0 != color.0 => return None,
                Some(_) => {}
            }
        }
        common
    }

    #[cfg(test)]
    mod hover_tests {
        use super::*;

        #[test]
        fn text_caret_selection_replacement_and_color_commit() {
            let original = DrawingItem::Text { start: Point { x: 0, y: 0 },
                text: "甲乙丙".into(), width: 8, color: COLORREF(1), rotation: 0.0, group: None, outline: None };
            let mut edit = existing_text_session(0, &original).unwrap();
            edit_key(&mut edit, 0x27, false, false); // collapse initial select-all to end
            edit_key(&mut edit, 0x25, false, false);
            assert_eq!(edit.caret, "甲乙".len());
            replace_edit_selection(&mut edit, "中");
            assert_eq!(edit.text, "甲乙中丙");
            edit_key(&mut edit, 0x25, true, false);
            replace_edit_selection(&mut edit, "新");
            assert_eq!(edit.text, "甲乙新丙");
            edit_key(&mut edit, 0x2e, false, false);
            assert_eq!(edit.text, "甲乙新");
            edit_key(&mut edit, 0x24, false, false);
            edit_key(&mut edit, 8, false, false);
            assert_eq!(edit.text, "甲乙新");
            edit_key(&mut edit, 0x41, false, true);
            replace_edit_selection(&mut edit, "重寫");
            let mut changed = original;
            replace_text_content(&mut changed, edit.text, edit.width, COLORREF(99));
            assert!(matches!(changed, DrawingItem::Text { color: COLORREF(99), ref text, .. } if text == "重寫"));
        }

        #[test]
        fn text_mouse_selection_uses_measured_character_positions() {
            let original = DrawingItem::Text { start: Point { x: 100, y: 100 },
                text: "ABCDE".into(), width: 8, color: COLORREF(1), rotation: 0.0, group: None, outline: None };
            let mut edit = existing_text_session(0, &original).unwrap();
            unsafe {
                let positions = edit_positions(&edit);
                edit.anchor = text_edit_index(&edit, Point { x: 100 + positions[1].1, y: 105 });
                edit.caret = text_edit_index(&edit, Point { x: 100 + positions[4].1, y: 105 });
                assert_eq!(&edit.text[edit.anchor..edit.caret], "BCD");
                replace_edit_selection(&mut edit, "X");
                assert_eq!(edit.text, "AXE");
            }
        }

        #[test]
        fn text_default_uses_tool_minimum_size() {
            assert_eq!(default_tool_width(NativeTool::Text), 15);
            assert_eq!(text_font_size(default_tool_width(NativeTool::Text)), 60);
            assert_eq!(default_tool_width(NativeTool::Pen), 5);
        }

        #[test]
        fn text_range_starts_at_default_and_reaches_triple_height() {
            assert_eq!(clamp_tool_width(NativeTool::Text, false, 14), 15);
            assert_eq!(clamp_tool_width(NativeTool::Text, false, 16), 16);
            assert_eq!(clamp_tool_width(NativeTool::Text, false, 46), 45);
            assert_eq!(text_font_size(45), text_font_size(15) * 3);
            assert_eq!(clamp_tool_width(NativeTool::Pen, true, 30), 30);
            assert_eq!(clamp_tool_width(NativeTool::Pen, false, 30), 15);
            assert_eq!(clamp_tool_width(NativeTool::Number, false, 0), 1);
        }

        #[test]
        fn existing_text_edit_preserves_transform_group_and_undo() {
            let original = DrawingItem::Text { start: Point { x: 80, y: 90 },
                text: "old".into(), color: COLORREF(123), width: 8, rotation: 0.4, group: Some(7), outline: None };
            let edit = existing_text_session(0, &original).unwrap();
            assert_eq!(edit.target, Some(0));
            assert_eq!(edit.start.x + TEXT_PADDING, 80);
            assert_eq!(edit.text, "old");
            let mut drawings = vec![original.clone()];
            replace_text_content(&mut drawings[0], "new".into(), edit.width, edit.color);
            if let DrawingItem::Text { start, text, rotation, group, color, .. } = &drawings[0] {
                assert_eq!(start.y, 90);
                assert_eq!(text, "new");
                assert_eq!(*rotation, 0.4);
                assert_eq!(*group, Some(7));
                assert_eq!(color.0, 123);
            } else { panic!("Text expected"); }
            let mut history = DrawingHistory::default();
            history.record(vec![original], &drawings);
            assert!(history.restore(&mut drawings, false));
            assert!(matches!(&drawings[0], DrawingItem::Text { text, .. } if text == "old"));
        }

        #[test]
        fn toolbar_region_excludes_only_toolbar_on_negative_monitor() {
            use windows::Win32::Graphics::Gdi::PtInRegion;
            unsafe {
                let bounds = RECT { left: -1920, top: -200, right: 0, bottom: 880 };
                let toolbar = RECT { left: -1900, top: -100, right: -1840, bottom: 600 };
                let region = create_input_region(bounds, Some(toolbar)).unwrap();
                assert!(!PtInRegion(region, 30, 110).as_bool());
                assert!(PtInRegion(region, 100, 110).as_bool());
                assert!(PtInRegion(region, 30, 850).as_bool());
                DeleteObject(region);
                // Moving the toolbar off this monitor restores its whole input area.
                let region = create_input_region(bounds, Some(RECT {
                    left: 20, top: 100, right: 80, bottom: 800,
                })).unwrap();
                assert!(PtInRegion(region, 30, 110).as_bool());
                DeleteObject(region);
                let region = create_input_region(bounds, None).unwrap();
                assert!(PtInRegion(region, 30, 110).as_bool());
                DeleteObject(region);
            }
        }

        #[test]
        fn hover_toggle_gates_all_drawing_tools_without_replacing_manual_selection() {
            for tool in RADIAL_TOOLS {
                assert!(!hover_edit_active_for_tool(false, tool));
                assert_eq!(hover_edit_active_for_tool(true, tool),
                    !matches!(tool, NativeTool::Pointer));
            }
        }

        #[test]
        fn history_shortcuts_only_apply_to_drawing_tools() {
            assert!(!history_shortcut_allowed(
                true, NativeTool::Pointer, false, false,
            ));
            for tool in [
                NativeTool::Pen, NativeTool::Select, NativeTool::Eraser,
                NativeTool::Line, NativeTool::Arrow, NativeTool::Rectangle, NativeTool::Ellipse,
                NativeTool::Text, NativeTool::Number, NativeTool::CheckMark, NativeTool::CrossMark,
            ] {
                assert!(history_shortcut_allowed(true, tool, false, false));
                assert!(!history_shortcut_allowed(false, tool, false, false));
                assert!(!history_shortcut_allowed(true, tool, true, false));
                assert!(!history_shortcut_allowed(true, tool, false, true));
            }
        }

        #[test]
        fn history_buttons_and_shortcuts_use_separate_commands() {
            let (sender, receiver) = mpsc::channel();
            let overlay = NativeDrawingOverlay { sender: Some(WakingSender::new(sender, WakeHandle::new())) };
            overlay.undo();
            overlay.redo();
            overlay.history_shortcut(false);
            overlay.history_shortcut(true);
            assert!(matches!(receiver.try_recv().unwrap(), DrawingCommand::Undo));
            assert!(matches!(receiver.try_recv().unwrap(), DrawingCommand::Redo));
            assert!(matches!(
                receiver.try_recv().unwrap(), DrawingCommand::HistoryShortcut { redo: false }
            ));
            assert!(matches!(
                receiver.try_recv().unwrap(), DrawingCommand::HistoryShortcut { redo: true }
            ));
        }

        #[test]
        fn ruler_units_and_extra_tools_map_to_their_names() {
            assert_eq!(ruler_tool_for_unit(0, false), NativeTool::RulerMm);
            assert_eq!(ruler_tool_for_unit(1, false), NativeTool::RulerCm);
            assert_eq!(ruler_tool_for_unit(2, false), NativeTool::RulerIn);
            assert_eq!(ruler_tool_for_unit(1, true), NativeTool::RulerCmF);
            assert!(ruler_tool_for_unit(0, true) != NativeTool::RulerMm);
            assert_eq!(parse_save_tool(save_tool_name(NativeTool::ArrowDotDashed)), Some(NativeTool::ArrowDotDashed));
            assert_eq!(parse_save_tool(save_tool_name(NativeTool::RulerInF)), Some(NativeTool::RulerInF));
            assert_eq!(parse_save_tool("rectangle"), Some(NativeTool::Rectangle));
            assert!(is_ruler_tool(NativeTool::RulerInF) && !is_ruler_tool(NativeTool::Line));
            assert_eq!(NativeTool::ArrowDot.as_str(), "arrow");
            assert_eq!(NativeTool::LineMeasureDashed.as_str(), "line");
            assert_eq!(NativeTool::RulerCm.as_str(), "ruler");
            assert_eq!(parse_tool("protractor"), Some(NativeTool::Protractor));
            assert_eq!(parse_tool("ruler"), Some(NativeTool::Ruler));
            assert_eq!(label_tens(2), "20");
        }

        #[test]
        fn settings_waits_for_native_pointer_transition() {
            let (sender, receiver) = mpsc::channel();
            let overlay = NativeDrawingOverlay { sender: Some(WakingSender::new(sender, WakeHandle::new())) };
            let worker = std::thread::spawn(move || overlay.prepare_for_settings());
            match receiver.recv_timeout(Duration::from_secs(2)).unwrap() {
                DrawingCommand::SetTool { tool: NativeTool::Pointer, ready: Some(ready) } => {
                    assert!(!worker.is_finished());
                    ready.send(Ok(())).unwrap();
                }
                _ => panic!("Settings must request an acknowledged pointer transition"),
            }
            assert!(worker.join().unwrap().is_ok());
        }

        #[test]
        fn settings_does_not_ignore_input_release_failure() {
            let (sender, receiver) = mpsc::channel();
            let overlay = NativeDrawingOverlay { sender: Some(WakingSender::new(sender, WakeHandle::new())) };
            let worker = std::thread::spawn(move || overlay.prepare_for_settings());
            match receiver.recv_timeout(Duration::from_secs(2)).unwrap() {
                DrawingCommand::SetTool { ready: Some(ready), .. } => {
                    ready.send(Err("Input window still visible".into())).unwrap();
                }
                _ => panic!("Missing input release acknowledgement"),
            }
            assert_eq!(worker.join().unwrap().unwrap_err(), "Input window still visible");
            assert!(NativeDrawingOverlay { sender: None }.prepare_for_settings().is_err());
        }

        #[test]
        fn layer_probe_and_failure_isolation_use_separate_windows() {
            unsafe {
                let class = wide("STATIC");
                let name = wide("Keyviz isolation test");
                let create = || CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    PCWSTR(class.as_ptr()), PCWSTR(name.as_ptr()), WS_POPUP,
                    -32000, -32000, 2, 2, HWND(0), None, GetModuleHandleW(None).unwrap(), None);
                let display = create();
                let input = create();
                assert_ne!(display.0, 0);
                assert_ne!(input.0, 0);
                let mut surfaces = vec![OverlaySurface {
                    display_hwnd: display, input_hwnd: input, bounds: RECT::default(),
                    canvas: None, last_update_error: None, display_ready: true, frame_stats: None,
                }];
                ShowWindow(display, SW_SHOWNOACTIVATE);
                ShowWindow(input, SW_SHOWNOACTIVATE);
                assert!(!input_surfaces_released(&surfaces));
                let targets = probe_windows(&surfaces, true);
                assert_eq!(targets, vec![input]);
                for hwnd in &targets { ShowWindow(*hwnd, SW_HIDE); }
                assert!(IsWindowVisible(display).as_bool());
                assert!(!IsWindowVisible(input).as_bool());
                assert!(input_surfaces_released(&surfaces));
                assert!(probe_windows(&surfaces, true).is_empty());
                restore_probe_windows(&targets).unwrap();
                assert!(IsWindowVisible(input).as_bool());
                let targets = probe_windows(&surfaces, false);
                assert_eq!(targets, vec![display]);
                for hwnd in &targets { ShowWindow(*hwnd, SW_HIDE); }
                assert!(IsWindowVisible(input).as_bool());
                restore_probe_windows(&targets).unwrap();
                quarantine_surface(&mut surfaces[0]);
                assert!(!surfaces[0].display_ready);
                assert!(!IsWindowVisible(display).as_bool());
                assert!(!IsWindowVisible(input).as_bool());
                destroy_overlay_surfaces(&mut surfaces);
            }
        }

        #[test]
        fn diagnostic_pixels_distinguish_black_from_transparency() {
            let mut stats = FrameStats::default();
            for pixel in [0, 0x0012_3456, 0xff00_0000, 0xffff_ffff, 0x8000_0000] { stats.observe(pixel); }
            assert_eq!(stats.transparent_pixels, 2);
            assert_eq!(stats.opaque_pixels, 2);
            assert_eq!(stats.opaque_black_pixels, 1);
        }

        fn history_marker(value: u32) -> DrawingItem {
            DrawingItem::Number { center: Point { x: 50, y: 50 }, value, color: COLORREF(0), width: 5, rotation: 0.0, group: None, rounded: false, label: 0 }
        }

        #[test]
        fn history_restores_edits_clear_and_invalidates_redo() {
            let mut history = DrawingHistory::default();
            let mut drawings = vec![history_marker(3)];
            history.record(Vec::new(), &drawings);
            let before = drawings.clone();
            translate_drawing(&mut drawings[0], 10, 20);
            if let DrawingItem::Number { value, rotation, group, .. } = &mut drawings[0] {
                *value = 4; *rotation = 1.0; *group = Some(7);
            }
            history.record(before.clone(), &drawings);
            let edited = drawings.clone();
            history.record(edited.clone(), &[]);
            drawings.clear();
            assert!(history.restore(&mut drawings, false));
            assert!(drawings == edited);
            assert!(history.restore(&mut drawings, false));
            assert!(drawings == before);
            assert!(history.restore(&mut drawings, true));
            assert!(drawings == edited);
            let before = drawings.clone();
            drawings.push(history_marker(5));
            history.record(before, &drawings);
            assert!(history.redo.is_empty());
            assert!(!history.restore(&mut drawings, true));
        }

        #[test]
        fn history_ignores_noops_and_limits_depth() {
            let mut history = DrawingHistory::default();
            history.record(Vec::new(), &[]);
            assert!(history.undo.is_empty());
            for value in 0..60 { history.record(vec![history_marker(value)], &[history_marker(value + 1)]); }
            assert_eq!(history.undo.len(), 50);
            let mut drawings = vec![history_marker(60)];
            for _ in 0..50 { assert!(history.restore(&mut drawings, false)); }
            assert!(!history.restore(&mut drawings, false));
        }

        #[test]
        fn delete_does_not_affect_pointer_or_text_entry() {
            assert!(!drawing_delete_allowed(true, NativeTool::Pointer, false));
            assert!(!drawing_delete_allowed(false, NativeTool::Pen, false));
            assert!(!drawing_delete_allowed(true, NativeTool::Text, true));
            for tool in [NativeTool::Select, NativeTool::Pen, NativeTool::Eraser, NativeTool::Number,
                NativeTool::Rectangle, NativeTool::Ellipse, NativeTool::Line, NativeTool::Arrow,
                NativeTool::Text, NativeTool::CheckMark, NativeTool::CrossMark] {
                assert!(drawing_delete_allowed(true, tool, false));
            }
        }

        #[test]
        fn pen_hits_curve_not_enclosed_space() {
            let points = vec![Point { x: 0, y: 0 }, Point { x: 200, y: 0 },
                Point { x: 200, y: 200 }, Point { x: 0, y: 200 }, Point { x: 0, y: 0 }];
            assert!(!stroke_hit_test(&points, 8, Point { x: 100, y: 100 }));
            assert!(stroke_hit_test(&points, 8, Point { x: 200, y: 0 }));
            // The smoothed right edge bows out to x=225, beyond the raw polyline.
            assert!(stroke_hit_test(&points, 8, Point { x: 225, y: 100 }));
            assert!(!stroke_hit_test(&points, 8, Point { x: 200, y: 100 }));
        }

        #[test]
        fn pen_handles_empty_dot_repeated_points_and_width() {
            let dot = Point { x: -20, y: 30 };
            assert!(!stroke_hit_test(&[], 4, dot));
            assert!(stroke_hit_test(&[dot], 4, dot));
            assert!(!stroke_hit_test(&[dot], 4, Point { x: -10, y: 30 }));
            assert!(stroke_hit_test(&[dot, dot, dot], 4, dot));
            let line = [Point { x: -100, y: 0 }, Point { x: 100, y: 0 }];
            assert!(stroke_hit_test(&line, 20, Point { x: 0, y: 13 }));
            assert!(!stroke_hit_test(&line, 20, Point { x: 0, y: 20 }));
        }

        #[test]
        fn rotated_pen_hits_transformed_path_only() {
            let stroke = DrawingItem::Stroke { points: vec![Point { x: -100, y: 0 }, Point { x: 100, y: 0 }],
                color: COLORREF(0), width: 4, erase: false, rotation: 0.0, group: None };
            let rotated = rotate_drawing(&stroke, Point { x: 0, y: 0 }, std::f64::consts::FRAC_PI_2);
            assert!(drawing_hit_test(&rotated, Point { x: 0, y: 60 }));
            assert!(!drawing_hit_test(&rotated, Point { x: 60, y: 0 }));
        }

        #[test]
        fn number_controls_change_value_without_underflow_or_overflow() {
            assert_eq!(adjusted_number(3, true), 4);
            assert_eq!(adjusted_number(3, false), 2);
            assert_eq!(adjusted_number(1, false), 1);
            assert_eq!(adjusted_number(u32::MAX, true), u32::MAX);
        }

        #[test]
        fn hollow_shapes_only_hit_the_outline() {
            for ellipse in [false, true] {
                assert!(!outline_hit_test(ellipse, 0.0, 0.0, 200.0, 100.0, 8.0));
                assert!(outline_hit_test(ellipse, 200.0, 0.0, 200.0, 100.0, 8.0));
                assert!(outline_hit_test(ellipse, 204.0, 0.0, 200.0, 100.0, 8.0));
                assert!(!outline_hit_test(ellipse, 220.0, 0.0, 200.0, 100.0, 8.0));
            }
            assert!(outline_hit_test(false, 200.0, 100.0, 200.0, 100.0, 8.0));
            assert!(!outline_hit_test(true, 200.0, 100.0, 200.0, 100.0, 8.0));
            assert!(outline_hit_test(true, 0.0, 20.0, 500.0, 20.0, 8.0));
            assert!(!outline_hit_test(true, 0.0, 0.0, 500.0, 20.0, 8.0));
        }

        #[test]
        fn rotated_outline_uses_object_coordinates() {
            let shape = DrawingItem::Shape { tool: NativeTool::Rectangle, start: Point { x: -100, y: -50 }, end: Point { x: 100, y: 50 }, color: COLORREF(0), width: 4, rotation: std::f64::consts::FRAC_PI_2, group: None };
            assert!(drawing_hit_test(&shape, Point { x: 0, y: 100 }));
            assert!(!drawing_hit_test(&shape, Point { x: 0, y: 0 }));
            assert!(!drawing_hit_test(&shape, Point { x: 100, y: 0 }));
        }

        #[test]
        fn preferences_default_on_and_are_independent() {
            let mut preferences = std::collections::HashMap::new();
            let marker = DrawingItem::Number { center: Point { x: 10, y: 20 }, value: 1, color: COLORREF(0), width: 5, rotation: 0.0, group: None, rounded: false, label: 0 };
            let text = DrawingItem::Text { start: Point { x: 10, y: 20 }, text: "test".into(), color: COLORREF(0), width: 5, rotation: 0.0, group: None, outline: None };
            assert!(hover_edit_enabled(&preferences, &marker));
            preferences.insert("number".into(), false);
            assert!(!hover_edit_enabled(&preferences, &marker));
            assert!(hover_edit_enabled(&preferences, &text));
            let drawings = vec![marker, text];
            assert!(!hover_selection_enabled(&preferences, &drawings, &[0]));
            assert!(hover_selection_enabled(&preferences, &drawings, &[1]));
            assert!(!hover_selection_enabled(&preferences, &drawings, &[0, 1]));
            assert!(!hover_selection_enabled(&preferences, &drawings, &[2]));
            assert!(!hover_selection_enabled(&preferences, &drawings, &[]));
        }

        #[test]
        fn scaling_changes_geometry_and_preserves_group() {
            let original = DrawingItem::Shape { tool: NativeTool::Rectangle, start: Point { x: 0, y: 0 }, end: Point { x: 100, y: 60 }, color: COLORREF(0), width: 4, rotation: 0.0, group: Some(7) };
            let scaled = scale_drawing(&original, Point { x: 50, y: 30 }, 2.0, 2.0, 2.0, 0.0);
            if let DrawingItem::Shape { start, end, width, group, .. } = scaled {
                assert_eq!((start.x, start.y, end.x, end.y), (-50, -30, 150, 90));
                assert_eq!(width, 8);
                assert_eq!(group, Some(7));
            } else { panic!("shape type changed"); }
        }
    }

    fn lparam_point(lparam: LPARAM) -> Point {
        let x = (lparam.0 as u32 & 0xffff) as i16 as i32;
        let y = ((lparam.0 as u32 >> 16) & 0xffff) as i16 as i32;
        Point { x, y }
    }
}

#[cfg(target_os = "windows")]
pub use platform::*;

#[cfg(not(target_os = "windows"))]
mod platform_stub {
    use tauri::AppHandle;

    /// Non-Windows: drawing runs on web canvases (see `mac_drawing.rs`).
    #[derive(Clone, Default)]
    pub struct NativeDrawingOverlay {
        app: Option<AppHandle>,
    }

    #[derive(Clone, Copy)]
    pub enum NativeTool {
        Pointer,
        Select,
        Pen,
        Eraser,
        Line,
        Arrow,
        Rectangle,
        Ellipse,
        Text,
        Number,
        CheckMark,
        CrossMark,
        Mosaic,
        ArrowDouble,
        ArrowDot,
        LineDashed,
        LineMeasure,
        LineMeasureDashed,
        Ruler,
        RulerMm,
        RulerCm,
        RulerMmF,
        RulerCmF,
        RulerInF,
        ProtractorF,
        ArrowDashed,
        ArrowDoubleDashed,
        ArrowDotDashed,
        PolyArrowEnd,
        PolyArrowEndDashed,
        RectangleDashed,
        EllipseDashed,
        RulerIn,
        Protractor,
    }

    impl NativeTool {
        pub fn as_str(self) -> &'static str {
            match self {
                Self::Pointer => "pointer",
                Self::Select => "select",
                Self::Pen => "pen",
                Self::Eraser => "eraser",
                Self::Line => "line",
                Self::Arrow => "arrow",
                Self::Rectangle => "rectangle",
                Self::Ellipse => "ellipse",
                Self::Text => "text",
                Self::Number => "number",
                Self::CheckMark => "check-mark",
                Self::CrossMark => "cross-mark",
                Self::Mosaic => "mosaic",
                Self::ArrowDouble | Self::ArrowDot | Self::ArrowDashed | Self::ArrowDoubleDashed | Self::ArrowDotDashed
                | Self::PolyArrowEnd | Self::PolyArrowEndDashed => "arrow",
                Self::RectangleDashed => "rectangle",
                Self::EllipseDashed => "ellipse",
                Self::LineDashed | Self::LineMeasure | Self::LineMeasureDashed => "line",
                Self::Ruler | Self::RulerMm | Self::RulerCm | Self::RulerIn | Self::RulerMmF | Self::RulerCmF | Self::RulerInF => "ruler",
                Self::Protractor | Self::ProtractorF => "protractor",
            }
        }
    }

    #[derive(Clone, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct NativeDrawingWindowSnapshot {
        pub role: String,
        pub hwnd: i64,
        pub bounds: [i32; 4],
        pub canvas_size: Option<[i32; 2]>,
    }

    #[derive(Clone, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct NativeDrawingSnapshot {
        pub initialized: bool,
        pub visible: bool,
        pub click_through: bool,
        pub tool: String,
        pub drawing_count: usize,
        pub selection_count: usize,
        pub windows: Vec<NativeDrawingWindowSnapshot>,
    }

    impl NativeDrawingOverlay {
        pub fn new(app: &AppHandle) -> Self {
            Self { app: Some(app.clone()) }
        }
        pub fn diagnostics(&self) -> NativeDrawingSnapshot {
            NativeDrawingSnapshot {
                initialized: true,
                visible: false,
                click_through: false,
                tool: "unknown".to_string(),
                drawing_count: 0,
                selection_count: 0,
                windows: Vec::new(),
            }
        }
        pub fn show(
            &self,
            monitors: Vec<(i32, i32, i32, i32)>,
            _toolbar_passthrough: Option<(i32, i32, i32, i32)>,
        ) {
            if let Some(app) = &self.app { crate::app::mac_drawing::show(app, monitors); }
        }
        pub fn hide(&self) {
            if let Some(app) = &self.app { crate::app::mac_drawing::hide(app); }
        }
        pub fn set_tool(&self, tool: NativeTool) {
            if let Some(app) = &self.app { crate::app::mac_drawing::set_tool(app, tool.as_str()); }
        }
        pub fn prepare_for_settings(&self) -> Result<(), String> { Ok(()) }
        pub fn set_toolbar_hidden(&self, _hidden: bool) {}
        pub fn request_pointer_radial(&self) {
            if let Some(app) = &self.app { crate::app::mac_drawing::open_radial(app); }
        }
        pub fn set_keyboard_visible(&self, _visible: bool) {}
        pub fn configure_radial(&self, _shortcut: Vec<String>, tools: Vec<String>, right_click: bool, style: String, colors: Vec<String>) -> Result<(), String> {
            if let Some(app) = &self.app { crate::app::mac_drawing::configure_radial(app, tools, right_click, style, colors); }
            Ok(())
        }
        pub fn radial_menu_action(&self, cancel: bool) -> Result<(), String> {
            if let Some(app) = &self.app {
                if cancel { crate::app::mac_drawing::close_radial(app); } else { crate::app::mac_drawing::open_radial(app); }
            }
            Ok(())
        }
        pub fn set_hover_edit(&self, _preferences: std::collections::HashMap<String, bool>) {}
        pub fn set_color(&self, color: &str) {
            if let Some(app) = &self.app { crate::app::mac_drawing::set_color(app, color); }
        }
        pub fn set_width(&self, width: i32) {
            if let Some(app) = &self.app { crate::app::mac_drawing::set_width(app, width); }
        }
        pub fn set_number_rounded(&self, rounded: bool, label: u8) {
            if let Some(app) = &self.app { crate::app::mac_drawing::set_number_style(app, rounded, label); }
        }
        pub fn set_extra_styles(&self, arrow: u8, arrow_dash: u8, line: u8, ruler: u8, shape_dash: u8, ruler_fill: u8) {
            if let Some(app) = &self.app { crate::app::mac_drawing::set_extra_styles(app, [arrow, arrow_dash, line, ruler, shape_dash, ruler_fill]); }
        }
        pub fn set_text_outline(&self, color: Option<String>) {
            if let Some(app) = &self.app { crate::app::mac_drawing::set_text_outline(app, color); }
        }
        pub fn clear(&self) {
            if let Some(app) = &self.app { crate::app::mac_drawing::clear(app); }
        }
        pub fn undo(&self) {
            if let Some(app) = &self.app { crate::app::mac_drawing::undo(app); }
        }
        pub fn history_shortcut(&self, redo: bool) {
            if redo { self.redo(); } else { self.undo(); }
        }
        pub fn redo(&self) {
            if let Some(app) = &self.app { crate::app::mac_drawing::redo(app); }
        }
        pub fn recover(&self) {}
        pub fn set_zoom(&self, enable: Option<bool>, _close_on_exit: bool) {
            if let Some(app) = &self.app { crate::app::mac_drawing::set_zoom(app, enable); }
        }
        pub fn export_monitor_count(&self) -> Result<usize, String> { Ok(1) }
        pub fn snip_capture(&self) -> Result<(i32, i32, u32, u32), String> { Err("Screenshots are available on Windows only".into()) }
        pub fn export_screen(&self, kind: &str, dir: Option<String>, all_drawn: bool) -> Result<crate::app::export_io::ExportResult, String> {
            match &self.app {
                Some(app) => crate::app::mac_drawing::export_screen(app, kind, dir, all_drawn),
                None => Err("Saving is not available".into()),
            }
        }
        pub fn import_json(&self, _path: &str) -> Result<String, String> {
            Err("Opening is available on Windows only".into())
        }
        pub fn probe_layer(&self, _input: bool) -> Result<(), String> {
            Err("Layer tests are available on Windows only".into())
        }
        pub fn toggle_group(&self) {}
        pub fn delete_selection_or_clear(&self) {
            if let Some(app) = &self.app { crate::app::mac_drawing::delete_selection_or_clear(app); }
        }
        pub fn set_click_through(&self, enabled: bool) {
            if let Some(app) = &self.app { crate::app::mac_drawing::set_click_through(app, enabled); }
        }
        pub fn set_toolbar_passthrough(&self, _bounds: Option<(i32, i32, i32, i32)>) {}
        pub fn focus(&self) {}
        pub fn raise(&self) {
            if let Some(app) = &self.app { crate::app::mac_drawing::raise(app); }
        }
        pub fn raise_if_demoted(&self) {}
        pub fn resync_after_snip(&self) {}
        pub fn resize(&self, monitors: Vec<(i32, i32, i32, i32)>) {
            if let Some(app) = &self.app { crate::app::mac_drawing::resize(app, monitors); }
        }
        pub fn pointer_down(&self, _x: i32, _y: i32) {}
        pub fn pointer_move(&self, _x: i32, _y: i32) {}
        pub fn pointer_up(&self, _x: i32, _y: i32) {}
    }

    pub fn parse_tool(value: &str) -> Option<NativeTool> {
        match value {
            "pointer" => Some(NativeTool::Pointer),
            "select" => Some(NativeTool::Select),
            "pen" => Some(NativeTool::Pen),
            "eraser" => Some(NativeTool::Eraser),
            "line" => Some(NativeTool::Line),
            "arrow" => Some(NativeTool::Arrow),
            "rectangle" => Some(NativeTool::Rectangle),
            "ellipse" => Some(NativeTool::Ellipse),
            "text" => Some(NativeTool::Text),
            "number" => Some(NativeTool::Number),
            "check-mark" => Some(NativeTool::CheckMark),
            "cross-mark" => Some(NativeTool::CrossMark),
            "mosaic" => Some(NativeTool::Mosaic),
            "ruler" => Some(NativeTool::Ruler),
            "protractor" => Some(NativeTool::Protractor),
            _ => None,
        }
    }

    pub fn radial_consumes_close() -> bool {
        crate::app::mac_drawing::consumes_close()
    }

    pub fn hotkey_allowed() -> bool {
        crate::app::mac_drawing::hotkey_allowed()
    }

    pub fn zoom_active() -> bool {
        crate::app::mac_drawing::zoom_active()
    }

    pub fn set_zoom_edge_pan(_edge: bool) {}

    pub fn set_zoom_lens(shape: u8) {
        crate::app::mac_drawing::set_zoom_lens(shape);
    }

    /// Today's date as `YYYYMMDD` (file names); the system `date` knows the local time zone.
    pub fn snip_date() -> String {
        std::process::Command::new("date")
            .arg("+%Y%m%d")
            .output()
            .ok()
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .map(|text| text.trim().to_string())
            .filter(|text| text.len() == 8 && text.chars().all(|c| c.is_ascii_digit()))
            .unwrap_or_else(|| "snip".to_string())
    }
}

#[cfg(not(target_os = "windows"))]
pub use platform_stub::*;
