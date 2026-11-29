// Arrow / line variants, the on-screen ruler and the protractor. Included into `platform`.
//
// Styled tools are ordinary `DrawingItem::Shape`s with their own `NativeTool` variant, so saving,
// undo, selection, moving, resizing and rotating all keep working unchanged. The ruler is a
// line-like shape (start/end = the two ends of the scale); the protractor is a rect-like shape.
// Both are inserted at the bottom of the drawing order and the overlay then switches to the
// select tool so the teacher can adjust them right away.

/// Ruler body thickness in pixels (the ticks and numbers live inside it).
const RULER_THICKNESS: i32 = 52;
/// Physical scale: Windows' reference 96 dpi (1 inch = 96 px).
const PX_PER_INCH: f64 = 96.0;
const PX_PER_MM: f64 = PX_PER_INCH / 25.4;
/// Protractor default radius and the margin under its baseline.
const PROTRACTOR_RADIUS: i32 = 180;
const PROTRACTOR_MARGIN: i32 = 26;

fn ruler_tool_for_unit(unit: u8) -> NativeTool {
    match unit {
        0 => NativeTool::RulerMm,
        2 => NativeTool::RulerM,
        3 => NativeTool::RulerIn,
        _ => NativeTool::RulerCm,
    }
}

fn is_ruler_tool(tool: NativeTool) -> bool {
    matches!(
        tool,
        NativeTool::Ruler | NativeTool::RulerMm | NativeTool::RulerCm | NativeTool::RulerM | NativeTool::RulerIn
    )
}

/// The tool recorded in the drawing for the current arrow / line option.
fn styled_tool(state: &OverlayState, tool: NativeTool) -> NativeTool {
    match tool {
        NativeTool::Arrow => match state.arrow_style {
            1 => NativeTool::ArrowDouble,
            2 => NativeTool::ArrowDot,
            _ => NativeTool::Arrow,
        },
        NativeTool::Line => match state.line_style {
            1 => NativeTool::LineMeasure,
            2 => NativeTool::LineDashed,
            3 => NativeTool::LineMeasureDashed,
            _ => NativeTool::Line,
        },
        other => other,
    }
}

/// Extra selection / hit padding for shapes that are wider than their start-end line.
fn extra_shape_bounds_padding(tool: NativeTool) -> i32 {
    if is_ruler_tool(tool) {
        RULER_THICKNESS + 4
    } else if matches!(tool, NativeTool::LineMeasure | NativeTool::LineMeasureDashed) {
        14
    } else if matches!(tool, NativeTool::ArrowDouble | NativeTool::ArrowDot) {
        18
    } else {
        0
    }
}

/// Puts a new item under everything else, selects it and switches to the select tool.
unsafe fn insert_bottom_and_select(state: &mut OverlayState, item: DrawingItem, before: Vec<DrawingItem>) {
    state.drawings.insert(0, item);
    record_change(state, before);
    state.gesture_before = None;
    state.active = None;
    state.ruler_armed = false;
    state.input_epoch = state.input_epoch.wrapping_add(1);
    state.tool = NativeTool::Select;
    state.click_through = false;
    state.selection = None;
    state.selected = vec![0];
    state.hover_sticky = false;
    sync_input_surface_visibility(state);
    replace_tool_cursor(state, true);
    let _ = state.app.emit("drawing-tool-changed", serde_json::json!({ "tool": "select" }));
    emit_selection_state(state);
    raise_toolbar(&state.app);
    refresh_overlay(state);
}

/// Second click of the ruler: the scale gets its end point.
unsafe fn ruler_second_click(state: &mut OverlayState, point: Point) {
    let Some(ActiveDrawing::Shape { tool, start, color, width, .. }) = state.active.clone() else {
        state.ruler_armed = false;
        return;
    };
    let dx = (point.x - start.x) as f64;
    let dy = (point.y - start.y) as f64;
    if (dx * dx + dy * dy).sqrt() < 8.0 {
        // Too short to be a ruler: keep waiting for a real end point.
        return;
    }
    let before = state.drawings.clone();
    let item = DrawingItem::Shape { tool, start, end: point, color, width, rotation: 0.0, group: None };
    insert_bottom_and_select(state, item, before);
}

/// Protractor: one click drops it (centred on the baseline) with a default size.
unsafe fn protractor_place(state: &mut OverlayState, point: Point) {
    let before = state.drawings.clone();
    let item = DrawingItem::Shape {
        tool: NativeTool::Protractor,
        start: Point { x: point.x - PROTRACTOR_RADIUS, y: point.y - PROTRACTOR_RADIUS },
        end: Point { x: point.x + PROTRACTOR_RADIUS, y: point.y + PROTRACTOR_MARGIN },
        color: state.color,
        width: state.width.max(1),
        rotation: 0.0,
        group: None,
    };
    insert_bottom_and_select(state, item, before);
}

fn fpoint(x: f64, y: f64) -> Point {
    Point { x: x.round() as i32, y: y.round() as i32 }
}

unsafe fn fill_polygon_aa(dc: HDC, points: &[WinPoint], color: COLORREF) {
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
    let _ = Polygon(dc, points);
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    DeleteObject(brush);
}

unsafe fn line_aa(dc: HDC, a: Point, b: Point, color: COLORREF, width: i32) {
    draw_antialiased_shape(dc, &NativeTool::Line, a, b, color, width.max(1), 0.0);
}

/// Text centred on `center`, turned by `rotation` (radians, screen orientation).
unsafe fn draw_label_centered(dc: HDC, center: (f64, f64), text: &str, size: i32, color: COLORREF, rotation: f64) {
    let escapement = (-rotation.to_degrees() * 10.0).round() as i32;
    let font = CreateFontW(
        -size, 0, escapement, escapement, 400, 0, 0, 0, 0, 0, 0,
        NON_ANTIALIASED_FONT_QUALITY, 0,
        PCWSTR(wide("Microsoft JhengHei").as_ptr()),
    );
    let old_font = SelectObject(dc, font);
    let wide_text: Vec<u16> = text.encode_utf16().collect();
    let mut extent = windows::Win32::Foundation::SIZE::default();
    let measured = windows::Win32::Graphics::Gdi::GetTextExtentPoint32W(dc, &wide_text, &mut extent).as_bool();
    let (text_w, text_h) = if measured {
        (extent.cx as f64, extent.cy as f64)
    } else {
        (text.chars().count() as f64 * size as f64 * 0.6, size as f64 * 1.2)
    };
    // The text origin is its top-left corner; rotate the half-size offset with the text.
    let (cos, sin) = (rotation.cos(), rotation.sin());
    let (ox, oy) = (-text_w / 2.0, -text_h / 2.0);
    let origin_x = center.0 + ox * cos - oy * sin;
    let origin_y = center.1 + ox * sin + oy * cos;
    SetBkMode(dc, TRANSPARENT);
    let old_color = windows::Win32::Graphics::Gdi::SetTextColor(dc, gdi_visible_color(color));
    let _ = TextOutW(dc, origin_x.round() as i32, origin_y.round() as i32, &wide_text);
    windows::Win32::Graphics::Gdi::SetTextColor(dc, old_color);
    SelectObject(dc, old_font);
    DeleteObject(font);
}

/// Draws the tools of this file; false means "not mine".
unsafe fn draw_extra_shape(
    dc: HDC,
    tool: NativeTool,
    start: Point,
    end: Point,
    color: COLORREF,
    width: i32,
    rotation: f64,
) -> bool {
    let width = width.max(1);
    match tool {
        NativeTool::ArrowDouble => draw_double_arrow(dc, start, end, color, width),
        NativeTool::ArrowDot => {
            let radius = 5.0 + width as f64 * 1.2;
            let circle: Vec<WinPoint> = (0..28)
                .map(|index| {
                    let angle = std::f64::consts::TAU * index as f64 / 28.0;
                    WinPoint {
                        x: (start.x as f64 + radius * angle.cos()).round() as i32,
                        y: (start.y as f64 + radius * angle.sin()).round() as i32,
                    }
                })
                .collect();
            fill_polygon_aa(dc, &circle, color);
            draw_tapered_arrow(dc, start, end, color, width);
        }
        NativeTool::LineDashed => draw_dashed_line(dc, start, end, color, width),
        NativeTool::LineMeasure | NativeTool::LineMeasureDashed => {
            if matches!(tool, NativeTool::LineMeasureDashed) {
                draw_dashed_line(dc, start, end, color, width);
            } else {
                line_aa(dc, start, end, color, width);
            }
            let dx = (end.x - start.x) as f64;
            let dy = (end.y - start.y) as f64;
            let length = (dx * dx + dy * dy).sqrt();
            if length >= 1.0 {
                let half = (6.0 + width as f64 * 1.5).max(8.0);
                let (nx, ny) = (-dy / length, dx / length);
                for end_point in [start, end] {
                    line_aa(
                        dc,
                        fpoint(end_point.x as f64 + nx * half, end_point.y as f64 + ny * half),
                        fpoint(end_point.x as f64 - nx * half, end_point.y as f64 - ny * half),
                        color,
                        width,
                    );
                }
            }
        }
        NativeTool::RulerMm | NativeTool::RulerCm | NativeTool::RulerM | NativeTool::RulerIn | NativeTool::Ruler => {
            draw_ruler(dc, tool, start, end, color, width)
        }
        NativeTool::Protractor => draw_protractor(dc, start, end, color, width, rotation),
        _ => return false,
    }
    true
}

unsafe fn draw_double_arrow(dc: HDC, start: Point, end: Point, color: COLORREF, width: i32) {
    let dx = (end.x - start.x) as f64;
    let dy = (end.y - start.y) as f64;
    let length = (dx * dx + dy * dy).sqrt();
    if length < 2.0 {
        return;
    }
    let (ux, uy) = (dx / length, dy / length);
    let (nx, ny) = (-uy, ux);
    let head_length = (16.0 + width as f64 * 1.6).min(length * 0.45);
    let head_half = head_length * 0.42;
    line_aa(dc, start, end, color, width);
    for (tip, sign) in [(end, 1.0), (start, -1.0)] {
        let base_x = tip.x as f64 - ux * head_length * sign;
        let base_y = tip.y as f64 - uy * head_length * sign;
        let points = [
            WinPoint { x: tip.x, y: tip.y },
            WinPoint { x: (base_x + nx * head_half).round() as i32, y: (base_y + ny * head_half).round() as i32 },
            WinPoint { x: (base_x - nx * head_half).round() as i32, y: (base_y - ny * head_half).round() as i32 },
        ];
        fill_polygon_aa(dc, &points, color);
    }
}

unsafe fn draw_dashed_line(dc: HDC, start: Point, end: Point, color: COLORREF, width: i32) {
    let dx = (end.x - start.x) as f64;
    let dy = (end.y - start.y) as f64;
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1.0 {
        return;
    }
    let (ux, uy) = (dx / length, dy / length);
    let dash = width as f64 * 3.0 + 10.0;
    let gap = width as f64 * 2.0 + 8.0;
    let pen = CreatePen(PS_SOLID, width, color);
    let old_pen = SelectObject(dc, pen);
    let mut position = 0.0;
    while position < length {
        let stop = (position + dash).min(length);
        MoveToEx(dc, (start.x as f64 + ux * position).round() as i32, (start.y as f64 + uy * position).round() as i32, None);
        LineTo(dc, (start.x as f64 + ux * stop).round() as i32, (start.y as f64 + uy * stop).round() as i32);
        position = stop + gap;
    }
    SelectObject(dc, old_pen);
    DeleteObject(pen);
}

fn label_tens(n: i32) -> String {
    (n * 10).to_string()
}

fn label_plain(n: i32) -> String {
    n.to_string()
}

fn label_tenths(n: i32) -> String {
    if n % 10 == 0 { (n / 10).to_string() } else { format!("{}.{}", n / 10, n % 10) }
}

/// (pixels per tick step, ticks per half mark, ticks per labelled mark, label of the n-th labelled mark)
fn ruler_scale(tool: NativeTool) -> (f64, i32, i32, fn(i32) -> String) {
    match tool {
        NativeTool::RulerMm => (PX_PER_MM, 5, 10, label_tens as fn(i32) -> String),
        NativeTool::RulerM => (PX_PER_MM * 10.0, 5, 10, label_tenths as fn(i32) -> String),
        NativeTool::RulerIn => (PX_PER_INCH / 8.0, 4, 8, label_plain as fn(i32) -> String),
        _ => (PX_PER_MM, 5, 10, label_plain as fn(i32) -> String),
    }
}

unsafe fn draw_ruler(dc: HDC, tool: NativeTool, start: Point, end: Point, color: COLORREF, width: i32) {
    let dx = (end.x - start.x) as f64;
    let dy = (end.y - start.y) as f64;
    let length = (dx * dx + dy * dy).sqrt();
    if length < 2.0 {
        return;
    }
    let (ux, uy) = (dx / length, dy / length);
    let (nx, ny) = (-uy, ux);
    let line_width = width.min(3).max(1);
    let thickness = RULER_THICKNESS as f64;
    let at = |along: f64, across: f64| (start.x as f64 + ux * along + nx * across, start.y as f64 + uy * along + ny * across);
    let corner = |along: f64, across: f64| {
        let (x, y) = at(along, across);
        fpoint(x, y)
    };

    // Body outline.
    let corners = [corner(0.0, 0.0), corner(length, 0.0), corner(length, thickness), corner(0.0, thickness)];
    for index in 0..4 {
        line_aa(dc, corners[index], corners[(index + 1) % 4], color, line_width);
    }

    // Ticks and numbers along the top edge.
    let (step, half_every, label_every, label) = ruler_scale(tool);
    let pen = CreatePen(PS_SOLID, 1, color);
    let old_pen = SelectObject(dc, pen);
    let mut labels: Vec<(f64, f64, String)> = Vec::new();
    let mut index = 0;
    loop {
        let along = index as f64 * step;
        if along > length + 0.5 {
            break;
        }
        let tick = if index % label_every == 0 {
            22.0
        } else if index % half_every == 0 {
            15.0
        } else {
            8.0
        };
        let (x0, y0) = at(along, 0.0);
        let (x1, y1) = at(along, tick);
        MoveToEx(dc, x0.round() as i32, y0.round() as i32, None);
        LineTo(dc, x1.round() as i32, y1.round() as i32);
        if index % label_every == 0 && index > 0 {
            let (lx, ly) = at(along, 33.0);
            labels.push((lx, ly, label(index / label_every)));
        } else if index == 0 {
            let (lx, ly) = at(along, 33.0);
            labels.push((lx, ly, "0".to_string()));
        }
        index += 1;
        if index > 20000 {
            break;
        }
    }
    SelectObject(dc, old_pen);
    DeleteObject(pen);
    let angle = uy.atan2(ux);
    for (x, y, text) in labels {
        draw_label_centered(dc, (x, y), &text, 14, color, angle);
    }
}

unsafe fn draw_protractor(dc: HDC, start: Point, end: Point, color: COLORREF, width: i32, rotation: f64) {
    let left = start.x.min(end.x) as f64;
    let right = start.x.max(end.x) as f64;
    let top = start.y.min(end.y) as f64;
    let bottom = start.y.max(end.y) as f64;
    let frame_center = Point { x: ((left + right) / 2.0).round() as i32, y: ((top + bottom) / 2.0).round() as i32 };
    let base = bottom - PROTRACTOR_MARGIN as f64;
    let radius = ((right - left) / 2.0).min(base - top);
    if radius < 24.0 {
        return;
    }
    let center_x = (left + right) / 2.0;
    let place = |angle_degrees: f64, distance: f64| -> Point {
        let angle = angle_degrees.to_radians();
        rotate_point(
            fpoint(center_x + distance * angle.cos(), base - distance * angle.sin()),
            frame_center,
            rotation,
        )
    };
    let line_width = width.min(3).max(1);

    // Outline: the arc and the baseline (a little longer than the arc, like a real protractor).
    let pen = CreatePen(PS_SOLID, line_width, color);
    let old_pen = SelectObject(dc, pen);
    let first = place(0.0, radius);
    MoveToEx(dc, first.x, first.y, None);
    for degrees in 1..=180 {
        let point = place(degrees as f64, radius);
        LineTo(dc, point.x, point.y);
    }
    let base_left = rotate_point(fpoint(center_x - radius, base), frame_center, rotation);
    let base_right = rotate_point(fpoint(center_x + radius, base), frame_center, rotation);
    LineTo(dc, base_left.x, base_left.y);
    MoveToEx(dc, base_right.x, base_right.y, None);
    LineTo(dc, first.x, first.y);
    // Origin cross.
    let cross = (radius * 0.04).max(5.0);
    for (a, b) in [((-cross, 0.0), (cross, 0.0)), ((0.0, -cross), (0.0, cross))] {
        let p = rotate_point(fpoint(center_x + a.0, base + a.1), frame_center, rotation);
        let q = rotate_point(fpoint(center_x + b.0, base + b.1), frame_center, rotation);
        MoveToEx(dc, p.x, p.y, None);
        LineTo(dc, q.x, q.y);
    }
    SelectObject(dc, old_pen);
    DeleteObject(pen);

    // Ticks every degree (every 2 on a small one), longer at 5 and 10.
    let tick_pen = CreatePen(PS_SOLID, 1, color);
    let old_pen = SelectObject(dc, tick_pen);
    let step = if radius >= 110.0 { 1 } else { 2 };
    let mut degrees = 0;
    while degrees <= 180 {
        let length = if degrees % 10 == 0 { 16.0 } else if degrees % 5 == 0 { 11.0 } else { 6.0 };
        let outer = place(degrees as f64, radius);
        let inner = place(degrees as f64, radius - length);
        MoveToEx(dc, outer.x, outer.y, None);
        LineTo(dc, inner.x, inner.y);
        degrees += step;
    }
    SelectObject(dc, old_pen);
    DeleteObject(tick_pen);

    // Numbers: the outer scale runs 0..180 from the right, the inner one from the left.
    let outer_size = ((radius / 14.0).round() as i32).clamp(9, 16);
    for degrees in (0..=180).step_by(10) {
        let outer_label = place(degrees as f64, radius - 28.0 - outer_size as f64 * 0.2);
        draw_label_centered(dc, (outer_label.x as f64, outer_label.y as f64), &degrees.to_string(), outer_size, color, rotation);
        if radius >= 140.0 && degrees > 0 && degrees < 180 {
            let inner_label = place(degrees as f64, radius - 28.0 - outer_size as f64 * 2.2);
            draw_label_centered(
                dc,
                (inner_label.x as f64, inner_label.y as f64),
                &(180 - degrees).to_string(),
                (outer_size - 2).max(8),
                color,
                rotation,
            );
        }
    }
}
