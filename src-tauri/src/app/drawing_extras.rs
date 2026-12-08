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

fn ruler_tool_for_unit(unit: u8, fill: bool) -> NativeTool {
    match (unit, fill) {
        (0, false) => NativeTool::RulerMm,
        (0, true) => NativeTool::RulerMmF,
        (2, false) => NativeTool::RulerIn,
        (2, true) => NativeTool::RulerInF,
        (_, false) => NativeTool::RulerCm,
        (_, true) => NativeTool::RulerCmF,
    }
}

fn is_ruler_tool(tool: NativeTool) -> bool {
    matches!(
        tool,
        NativeTool::Ruler
            | NativeTool::RulerMm
            | NativeTool::RulerCm
            | NativeTool::RulerIn
            | NativeTool::RulerMmF
            | NativeTool::RulerCmF
            | NativeTool::RulerInF
    )
}

fn ruler_has_fill(tool: NativeTool) -> bool {
    matches!(tool, NativeTool::RulerMmF | NativeTool::RulerCmF | NativeTool::RulerInF)
}

/// The tool recorded in the drawing for the current arrow / line / shape option.
fn styled_tool(state: &OverlayState, tool: NativeTool) -> NativeTool {
    match tool {
        NativeTool::Arrow => match (state.arrow_style, state.arrow_dash) {
            (1, false) => NativeTool::ArrowDouble,
            (1, true) => NativeTool::ArrowDoubleDashed,
            (2, false) => NativeTool::ArrowDot,
            (2, true) => NativeTool::ArrowDotDashed,
            (_, true) => NativeTool::ArrowDashed,
            _ => NativeTool::Arrow,
        },
        NativeTool::Line => match state.line_style {
            1 => NativeTool::LineMeasure,
            2 => NativeTool::LineDashed,
            3 => NativeTool::LineMeasureDashed,
            _ => NativeTool::Line,
        },
        NativeTool::Rectangle if state.shape_dash => NativeTool::RectangleDashed,
        NativeTool::Ellipse if state.shape_dash => NativeTool::EllipseDashed,
        other => other,
    }
}

/// Names used in saved JSON files (`as_str` maps the styled variants back to their base tool).
fn save_tool_name(tool: NativeTool) -> &'static str {
    match tool {
        NativeTool::ArrowDouble => "arrow-double",
        NativeTool::ArrowDot => "arrow-dot",
        NativeTool::ArrowDashed => "arrow-dashed",
        NativeTool::ArrowDoubleDashed => "arrow-double-dashed",
        NativeTool::ArrowDotDashed => "arrow-dot-dashed",
        NativeTool::PolyArrowEnd => "arrow-poly-end",
        NativeTool::PolyArrowEndDashed => "arrow-poly-end-dashed",
        NativeTool::LineDashed => "line-dashed",
        NativeTool::LineMeasure => "line-measure",
        NativeTool::LineMeasureDashed => "line-measure-dashed",
        NativeTool::RectangleDashed => "rectangle-dashed",
        NativeTool::EllipseDashed => "ellipse-dashed",
        NativeTool::RulerMm => "ruler-mm",
        NativeTool::RulerCm => "ruler-cm",
        NativeTool::RulerIn => "ruler-in",
        NativeTool::RulerMmF => "ruler-mm-fill",
        NativeTool::RulerCmF => "ruler-cm-fill",
        NativeTool::RulerInF => "ruler-in-fill",
        NativeTool::ProtractorF => "protractor-fill",
        other => other.as_str(),
    }
}

fn parse_save_tool(name: &str) -> Option<NativeTool> {
    let tool = match name {
        "arrow-double" => NativeTool::ArrowDouble,
        "arrow-dot" => NativeTool::ArrowDot,
        "arrow-dashed" => NativeTool::ArrowDashed,
        "arrow-double-dashed" => NativeTool::ArrowDoubleDashed,
        "arrow-dot-dashed" => NativeTool::ArrowDotDashed,
        "arrow-poly-end" => NativeTool::PolyArrowEnd,
        "arrow-poly-end-dashed" => NativeTool::PolyArrowEndDashed,
        "line-dashed" => NativeTool::LineDashed,
        "line-measure" => NativeTool::LineMeasure,
        "line-measure-dashed" => NativeTool::LineMeasureDashed,
        "rectangle-dashed" => NativeTool::RectangleDashed,
        "ellipse-dashed" => NativeTool::EllipseDashed,
        "ruler-mm" => NativeTool::RulerMm,
        "ruler-cm" => NativeTool::RulerCm,
        "ruler-in" => NativeTool::RulerIn,
        "ruler-mm-fill" => NativeTool::RulerMmF,
        "ruler-cm-fill" => NativeTool::RulerCmF,
        "ruler-in-fill" => NativeTool::RulerInF,
        "protractor-fill" => NativeTool::ProtractorF,
        _ => return parse_tool(name),
    };
    Some(tool)
}

/// Extra selection / hit padding for shapes that are wider than their start-end line.
fn extra_shape_bounds_padding(tool: NativeTool) -> i32 {
    if is_ruler_tool(tool) {
        RULER_THICKNESS + 4
    } else if matches!(tool, NativeTool::LineMeasure | NativeTool::LineMeasureDashed) {
        14
    } else if matches!(
        tool,
        NativeTool::ArrowDouble
            | NativeTool::ArrowDot
            | NativeTool::ArrowDashed
            | NativeTool::ArrowDoubleDashed
            | NativeTool::ArrowDotDashed
            | NativeTool::PolyArrowEnd
            | NativeTool::PolyArrowEndDashed
    ) {
        18
    } else {
        0
    }
}

fn poly_end_tool(dashed: bool) -> NativeTool {
    if dashed { NativeTool::PolyArrowEndDashed } else { NativeTool::PolyArrowEnd }
}

/// Polyline arrow: the first click sets the first node; every further click adds a segment
/// (shown live); a click on the last node again (a double click) ends it. All segments share one
/// group, so they select and move together; the last one carries the arrow head.
unsafe fn poly_start(state: &mut OverlayState, point: Point) {
    state.gesture_before = None;
    state.poly_active = true;
    state.ruler_armed = true;
    state.poly_before = state.drawings.clone();
    state.poly_group = state.next_group_id;
    state.next_group_id = state.next_group_id.wrapping_add(1).max(1);
    state.poly_last = point;
    state.poly_count = 0;
    state.active = Some(ActiveDrawing::Shape {
        tool: poly_end_tool(state.arrow_dash),
        start: point,
        end: point,
        color: state.color,
        width: state.width.max(1),
    });
}

unsafe fn poly_click(state: &mut OverlayState, point: Point) {
    let dx = (point.x - state.poly_last.x) as f64;
    let dy = (point.y - state.poly_last.y) as f64;
    if (dx * dx + dy * dy).sqrt() < 10.0 {
        finish_poly(state);
        return;
    }
    let (color, width) = match state.active {
        Some(ActiveDrawing::Shape { color, width, .. }) => (color, width),
        _ => (state.color, state.width.max(1)),
    };
    let dashed = state.arrow_dash;
    state.drawings.push(DrawingItem::Shape {
        tool: if dashed { NativeTool::LineDashed } else { NativeTool::Line },
        start: state.poly_last,
        end: point,
        color,
        width,
        rotation: 0.0,
        group: Some(state.poly_group),
    });
    state.poly_last = point;
    state.poly_count += 1;
    state.active = Some(ActiveDrawing::Shape { tool: poly_end_tool(dashed), start: point, end: point, color, width });
    refresh_overlay(state);
}

unsafe fn finish_poly(state: &mut OverlayState) {
    state.poly_active = false;
    state.ruler_armed = false;
    state.active = None;
    let before = std::mem::take(&mut state.poly_before);
    if state.poly_count > 0 {
        if let Some(DrawingItem::Shape { tool, .. }) = state.drawings.last_mut() {
            let dashed = matches!(*tool, NativeTool::LineDashed);
            *tool = poly_end_tool(dashed);
        }
        record_change(state, before);
    }
    state.poly_count = 0;
    refresh_overlay(state);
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
        tool: if state.ruler_fill { NativeTool::ProtractorF } else { NativeTool::Protractor },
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
        NativeTool::ArrowDouble => draw_arrow_line(dc, start, end, color, width, true, true, false, false),
        NativeTool::ArrowDoubleDashed => draw_arrow_line(dc, start, end, color, width, true, true, false, true),
        NativeTool::ArrowDashed | NativeTool::PolyArrowEndDashed => {
            draw_arrow_line(dc, start, end, color, width, false, true, false, true)
        }
        NativeTool::PolyArrowEnd => draw_arrow_line(dc, start, end, color, width, false, true, false, false),
        NativeTool::ArrowDot => {
            draw_arrow_dot(dc, start, color, width);
            draw_tapered_arrow(dc, start, end, color, width);
        }
        NativeTool::ArrowDotDashed => draw_arrow_line(dc, start, end, color, width, false, true, true, true),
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
        NativeTool::RectangleDashed => {
            let corners = rotated_shape_corners(start, end, rotation);
            draw_dashed_path(dc, &corners, true, color, width);
        }
        NativeTool::EllipseDashed => {
            let center = Point { x: (start.x + end.x) / 2, y: (start.y + end.y) / 2 };
            let rx = (end.x - start.x).abs() as f64 / 2.0;
            let ry = (end.y - start.y).abs() as f64 / 2.0;
            let steps = (((rx + ry) * 0.5).max(24.0) as usize).min(240);
            let points: Vec<Point> = (0..steps)
                .map(|index| {
                    let angle = std::f64::consts::TAU * index as f64 / steps as f64;
                    rotate_point(
                        fpoint(center.x as f64 + rx * angle.cos(), center.y as f64 + ry * angle.sin()),
                        center,
                        rotation,
                    )
                })
                .collect();
            draw_dashed_path(dc, &points, true, color, width);
        }
        NativeTool::RulerMm | NativeTool::RulerCm | NativeTool::RulerIn | NativeTool::Ruler
        | NativeTool::RulerMmF | NativeTool::RulerCmF | NativeTool::RulerInF => {
            draw_ruler(dc, tool, start, end, color, width)
        }
        NativeTool::Protractor => draw_protractor(dc, start, end, color, width, rotation, false),
        NativeTool::ProtractorF => draw_protractor(dc, start, end, color, width, rotation, true),
        _ => return false,
    }
    true
}

unsafe fn draw_arrow_dot(dc: HDC, at: Point, color: COLORREF, width: i32) {
    let radius = 5.0 + width as f64 * 1.2;
    let circle: Vec<WinPoint> = (0..28)
        .map(|index| {
            let angle = std::f64::consts::TAU * index as f64 / 28.0;
            WinPoint {
                x: (at.x as f64 + radius * angle.cos()).round() as i32,
                y: (at.y as f64 + radius * angle.sin()).round() as i32,
            }
        })
        .collect();
    fill_polygon_aa(dc, &circle, color);
}

/// Thin-shaft arrow: a (solid or dashed) shaft with a filled head at the end, the start, or both.
/// The shaft stops inside each head, so it never pokes out past the tip.
#[allow(clippy::too_many_arguments)]
unsafe fn draw_arrow_line(
    dc: HDC,
    start: Point,
    end: Point,
    color: COLORREF,
    width: i32,
    head_at_start: bool,
    head_at_end: bool,
    dot_at_start: bool,
    dashed: bool,
) {
    let dx = (end.x - start.x) as f64;
    let dy = (end.y - start.y) as f64;
    let length = (dx * dx + dy * dy).sqrt();
    if length < 2.0 {
        return;
    }
    let (ux, uy) = (dx / length, dy / length);
    let (nx, ny) = (-uy, ux);
    let head_length = (16.0 + width as f64 * 2.8).min(length * 0.45);
    let head_half = head_length * 0.45;
    // The shaft stops near the head's base, so a thick line's round end can't poke out past the tip.
    let inset = head_length * 0.85;
    let shaft_start = if head_at_start {
        fpoint(start.x as f64 + ux * inset, start.y as f64 + uy * inset)
    } else {
        start
    };
    let shaft_end = if head_at_end { fpoint(end.x as f64 - ux * inset, end.y as f64 - uy * inset) } else { end };
    if dashed {
        draw_dashed_line(dc, shaft_start, shaft_end, color, width);
    } else {
        line_aa(dc, shaft_start, shaft_end, color, width);
    }
    if dot_at_start {
        draw_arrow_dot(dc, start, color, width);
    }
    for (tip, sign, wanted) in [(end, 1.0, head_at_end), (start, -1.0, head_at_start)] {
        if !wanted {
            continue;
        }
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

/// Dashes along a path (closed paths wrap around), one continuous dash pattern.
unsafe fn draw_dashed_path(dc: HDC, points: &[Point], closed: bool, color: COLORREF, width: i32) {
    if points.len() < 2 {
        return;
    }
    let dash = width as f64 * 3.0 + 10.0;
    let gap = width as f64 * 2.0 + 8.0;
    let pen = CreatePen(PS_SOLID, width, color);
    let old_pen = SelectObject(dc, pen);
    let count = if closed { points.len() } else { points.len() - 1 };
    let mut drawing = true;
    let mut remaining = dash;
    for index in 0..count {
        let a = points[index];
        let b = points[(index + 1) % points.len()];
        let dx = (b.x - a.x) as f64;
        let dy = (b.y - a.y) as f64;
        let segment = (dx * dx + dy * dy).sqrt();
        if segment < 0.5 {
            continue;
        }
        let (ux, uy) = (dx / segment, dy / segment);
        let mut position = 0.0;
        while position < segment {
            let step = remaining.min(segment - position);
            if drawing {
                MoveToEx(dc, (a.x as f64 + ux * position).round() as i32, (a.y as f64 + uy * position).round() as i32, None);
                LineTo(dc, (a.x as f64 + ux * (position + step)).round() as i32, (a.y as f64 + uy * (position + step)).round() as i32);
            }
            position += step;
            remaining -= step;
            if remaining <= 0.01 {
                drawing = !drawing;
                remaining = if drawing { dash } else { gap };
            }
        }
    }
    SelectObject(dc, old_pen);
    DeleteObject(pen);
}

unsafe fn draw_dashed_line(dc: HDC, start: Point, end: Point, color: COLORREF, width: i32) {
    draw_dashed_path(dc, &[start, end], false, color, width);
}

fn label_tens(n: i32) -> String {
    (n * 10).to_string()
}

fn label_plain(n: i32) -> String {
    n.to_string()
}

/// (pixels per tick step, ticks per half mark, ticks per labelled mark, label of the n-th labelled mark)
fn ruler_scale(tool: NativeTool) -> (f64, i32, i32, fn(i32) -> String) {
    match tool {
        NativeTool::RulerMm | NativeTool::RulerMmF => (PX_PER_MM, 5, 10, label_tens as fn(i32) -> String),
        NativeTool::RulerIn | NativeTool::RulerInF => (PX_PER_INCH / 8.0, 4, 8, label_plain as fn(i32) -> String),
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

    // Body (opaque white background when the tool is a filled one) and outline.
    let corners = [corner(0.0, 0.0), corner(length, 0.0), corner(length, thickness), corner(0.0, thickness)];
    if ruler_has_fill(tool) {
        let body = corners.map(|point| WinPoint { x: point.x, y: point.y });
        fill_polygon_aa(dc, &body, COLORREF(0x00ff_ffff));
    }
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

unsafe fn draw_protractor(dc: HDC, start: Point, end: Point, color: COLORREF, width: i32, rotation: f64, fill: bool) {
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

    if fill {
        let mut disc: Vec<WinPoint> = (0..=180)
            .map(|degrees| {
                let point = place(degrees as f64, radius);
                WinPoint { x: point.x, y: point.y }
            })
            .collect();
        for end_point in [place(180.0, radius), place(0.0, radius)] {
            disc.push(WinPoint { x: end_point.x, y: end_point.y });
        }
        fill_polygon_aa(dc, &disc, COLORREF(0x00ff_ffff));
    }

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
