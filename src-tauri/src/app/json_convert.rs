//! Converts between the two object lists found in Keyviz JSON files so Windows, Mac and the
//! browser extension can open each other's files:
//! * shared (`drawings`, written by Windows and the extension): tool names such as
//!   "arrow-double-dashed", `[x, y]` points, protractor as a bounding box, poly arrows as groups.
//! * Mac (`canvasDrawings`): base tool + `style` object, `{x, y}` points, `rot` in radians.

use serde_json::{json, Value};

const PROTRACTOR_RADIUS_MARGIN: f64 = 26.0;
const RULER_THICKNESS: f64 = 52.0;

fn pt(value: &Value) -> Option<(f64, f64)> {
    Some((value["x"].as_f64()?, value["y"].as_f64()?))
}

fn pair(value: &Value) -> Option<(f64, f64)> {
    let list = value.as_array()?;
    Some((list.first()?.as_f64()?, list.get(1)?.as_f64()?))
}

fn turn(p: (f64, f64), c: (f64, f64), angle: f64) -> (f64, f64) {
    let (cos, sin) = (angle.cos(), angle.sin());
    (c.0 + (p.0 - c.0) * cos - (p.1 - c.1) * sin, c.1 + (p.0 - c.0) * sin + (p.1 - c.1) * cos)
}

/// Mac object list -> shared object list.
pub fn mac_to_shared(drawings: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    let mut next_group = 1u64;
    for d in drawings {
        let color = d["color"].as_str().unwrap_or("#ef2b2d");
        let width = d["width"].as_f64().unwrap_or(5.0).round().max(1.0);
        let rotation = d["rot"].as_f64().filter(|r| r.is_finite()).unwrap_or(0.0);
        let style = &d["style"];
        let dash = style["dash"].as_bool().unwrap_or(false);
        let tool = d["tool"].as_str().unwrap_or("");
        match tool {
            "pen" | "eraser" => {
                let points: Vec<Value> = d["points"].as_array().map(|list| list.iter().filter_map(pt).map(|(x, y)| json!([x, y])).collect()).unwrap_or_default();
                out.push(json!({ "type": "stroke", "points": points, "color": color, "width": width,
                    "erase": tool == "eraser", "rotation": rotation, "group": null }));
            }
            "poly" => {
                let points: Vec<(f64, f64)> = d["points"].as_array().map(|list| list.iter().filter_map(pt).collect()).unwrap_or_default();
                if points.len() < 2 { continue; }
                let group = next_group;
                next_group += 1;
                let poly_dash = d["dash"].as_bool().unwrap_or(false);
                for index in 0..points.len() - 1 {
                    let last = index == points.len() - 2;
                    let name = match (last, poly_dash) {
                        (true, true) => "arrow-poly-end-dashed",
                        (true, false) => "arrow-poly-end",
                        (false, true) => "line-dashed",
                        (false, false) => "line",
                    };
                    out.push(json!({ "type": "shape", "tool": name, "start": [points[index].0, points[index].1],
                        "end": [points[index + 1].0, points[index + 1].1], "color": color, "width": width,
                        "rotation": 0.0, "group": group }));
                }
            }
            "text" => {
                let Some((x, y)) = pt(&d["start"]) else { continue };
                out.push(json!({ "type": "text", "start": [x, y], "text": d["text"].as_str().unwrap_or(""),
                    "color": color, "width": width, "rotation": rotation, "group": null,
                    "outline": d["outline"].as_str() }));
            }
            "number" => {
                let Some((x, y)) = pt(&d["center"]) else { continue };
                out.push(json!({ "type": "number", "center": [x, y], "value": d["value"].as_u64().unwrap_or(1),
                    "color": color, "width": width, "rotation": rotation, "group": null,
                    "rounded": d["rounded"].as_bool().unwrap_or(false), "label": d["label"].as_u64().unwrap_or(0).min(2) }));
            }
            _ => {
                let (Some(start), Some(end)) = (pt(&d["start"]), pt(&d["end"])) else { continue };
                let mut start = start;
                let mut end = end;
                let suffix = if dash { "-dashed" } else { "" };
                let name: String = match tool {
                    "line" => match (style["measure"].as_bool().unwrap_or(false), dash) {
                        (true, true) => "line-measure-dashed".into(),
                        (true, false) => "line-measure".into(),
                        (false, true) => "line-dashed".into(),
                        _ => "line".into(),
                    },
                    "arrow" => {
                        let base = match style["arrow"].as_u64().unwrap_or(0) { 1 => "arrow-double", 2 => "arrow-dot", _ => "arrow" };
                        format!("{base}{suffix}")
                    }
                    "rectangle" | "ellipse" => format!("{tool}{suffix}"),
                    "ruler" => {
                        let unit = match style["unit"].as_u64().unwrap_or(1) { 0 => "mm", 2 => "in", _ => "cm" };
                        format!("ruler-{unit}{}", if style["fill"].as_bool().unwrap_or(false) { "-fill" } else { "" })
                    }
                    "protractor" => {
                        // Mac: center + radius; shared: bounding box of the half disc (turned about its middle).
                        let radius = 180.0 * style["scale"].as_f64().unwrap_or(1.0);
                        let d = (0.0, (PROTRACTOR_RADIUS_MARGIN - radius) / 2.0);
                        let turned = turn(d, (0.0, 0.0), rotation);
                        // The visible center P = C0 + d - R(theta) d, so C0 = P - d + R(theta) d.
                        let center0 = (start.0 - d.0 + turned.0, start.1 - d.1 + turned.1);
                        start = (center0.0 - radius, center0.1 - radius);
                        end = (center0.0 + radius, center0.1 + PROTRACTOR_RADIUS_MARGIN);
                        if style["fill"].as_bool().unwrap_or(false) { "protractor-fill".into() } else { "protractor".into() }
                    }
                    other => other.to_string(),
                };
                out.push(json!({ "type": "shape", "tool": name, "start": [start.0, start.1], "end": [end.0, end.1],
                    "color": color, "width": width, "rotation": rotation, "group": null }));
            }
        }
    }
    out
}

/// Shared object list -> Mac object list. `scale` rescales coordinates saved on another screen size.
pub fn shared_to_mac(values: &[Value], sx: f64, sy: f64) -> Vec<Value> {
    let mut out = Vec::new();
    let point = |p: (f64, f64)| json!({ "x": p.0 * sx, "y": p.1 * sy });
    // Poly arrows come as groups of line segments ending in arrow-poly-end*.
    let mut poly_groups: Vec<u64> = Vec::new();
    for v in values {
        if v["type"] == "shape" && v["tool"].as_str().is_some_and(|t| t.starts_with("arrow-poly-end")) {
            if let Some(g) = v["group"].as_u64() { if !poly_groups.contains(&g) { poly_groups.push(g); } }
        }
    }
    let mut merged: Vec<u64> = Vec::new();
    for v in values {
        let color = v["color"].as_str().unwrap_or("#ef2b2d");
        let width = v["width"].as_f64().unwrap_or(5.0).clamp(1.0, 100.0);
        let rotation = v["rotation"].as_f64().filter(|r| r.is_finite()).unwrap_or(0.0);
        let with_rot = |mut object: Value| {
            if rotation != 0.0 { object["rot"] = json!(rotation); }
            object
        };
        match v["type"].as_str().unwrap_or("") {
            "stroke" => {
                let mut points: Vec<(f64, f64)> = v["points"].as_array().map(|l| l.iter().filter_map(pair).collect()).unwrap_or_default();
                if points.is_empty() { continue; }
                if rotation != 0.0 {
                    // Mac pens keep a turn in their points.
                    let (mut x1, mut y1, mut x2, mut y2) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                    for p in &points { x1 = x1.min(p.0); y1 = y1.min(p.1); x2 = x2.max(p.0); y2 = y2.max(p.1); }
                    let c = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
                    points = points.iter().map(|p| turn(*p, c, rotation)).collect();
                }
                let erase = v["erase"].as_bool().unwrap_or(false);
                out.push(json!({ "tool": if erase { "eraser" } else { "pen" }, "points": points.iter().map(|p| point(*p)).collect::<Vec<_>>(),
                    "color": color, "width": width }));
            }
            "text" => {
                let Some(start) = pair(&v["start"]) else { continue };
                out.push(with_rot(json!({ "tool": "text", "start": point(start), "text": v["text"].as_str().unwrap_or(""),
                    "color": color, "width": width, "outline": v["outline"].as_str() })));
            }
            "number" => {
                let Some(center) = pair(&v["center"]) else { continue };
                out.push(with_rot(json!({ "tool": "number", "center": point(center), "value": v["value"].as_u64().unwrap_or(1),
                    "color": color, "width": width, "rounded": v["rounded"].as_bool().unwrap_or(false),
                    "label": v["label"].as_u64().map(|n| n.min(2)).unwrap_or(if v["letters"].as_bool().unwrap_or(false) { 1 } else { 0 }) })));
            }
            "shape" => {
                let name = v["tool"].as_str().unwrap_or("");
                let (Some(start), Some(end)) = (pair(&v["start"]), pair(&v["end"])) else { continue };
                if let Some(group) = v["group"].as_u64().filter(|g| poly_groups.contains(g)) {
                    if merged.contains(&group) { continue; }
                    merged.push(group);
                    let segments: Vec<&Value> = values.iter().filter(|s| s["type"] == "shape" && s["group"].as_u64() == Some(group)).collect();
                    let mut points: Vec<(f64, f64)> = Vec::new();
                    if let Some(first) = segments.first().and_then(|s| pair(&s["start"])) { points.push(first); }
                    for segment in &segments { if let Some(e) = pair(&segment["end"]) { points.push(e); } }
                    let dashed = segments.iter().any(|s| s["tool"].as_str().is_some_and(|t| t.ends_with("dashed")));
                    out.push(json!({ "tool": "poly", "points": points.iter().map(|p| point(*p)).collect::<Vec<_>>(),
                        "color": color, "width": width, "dash": dashed }));
                    continue;
                }
                let dash = name.ends_with("-dashed") || name.contains("dashed");
                let mut start = start;
                let mut end = end;
                let mut style = serde_json::Map::new();
                let mut rot = rotation;
                let mac_tool: &str;
                if name.starts_with("arrow") {
                    mac_tool = "arrow";
                    style.insert("arrow".into(), json!(if name.starts_with("arrow-double") { 1 } else if name.starts_with("arrow-dot") { 2 } else { 0 }));
                } else if name.starts_with("line") {
                    mac_tool = "line";
                    if name.starts_with("line-measure") { style.insert("measure".into(), json!(true)); }
                } else if name.starts_with("rectangle") {
                    mac_tool = "rectangle";
                } else if name.starts_with("ellipse") {
                    mac_tool = "ellipse";
                } else if name.starts_with("ruler") {
                    mac_tool = "ruler";
                    style.insert("unit".into(), json!(if name.starts_with("ruler-mm") { 0 } else if name.starts_with("ruler-in") { 2 } else { 1 }));
                    style.insert("fill".into(), json!(name.ends_with("-fill")));
                } else if name.starts_with("protractor") {
                    mac_tool = "protractor";
                    style.insert("fill".into(), json!(name.ends_with("-fill")));
                    let (l, r) = (start.0.min(end.0), start.0.max(end.0));
                    let (t, b) = (start.1.min(end.1), start.1.max(end.1));
                    let base = b - PROTRACTOR_RADIUS_MARGIN;
                    let radius = ((r - l) / 2.0).min(base - t).max(1.0);
                    let c0 = ((l + r) / 2.0, base);
                    let fc = ((l + r) / 2.0, (t + b) / 2.0);
                    let d = (fc.0 - c0.0, fc.1 - c0.1);
                    let shifted = turn(d, (0.0, 0.0), rotation);
                    start = (c0.0 + d.0 - shifted.0, c0.1 + d.1 - shifted.1);
                    end = start;
                    style.insert("scale".into(), json!(radius / 180.0));
                    out.push(with_rot(json!({ "tool": mac_tool, "start": {"x": start.0 * sx, "y": start.1 * sy}, "end": {"x": start.0 * sx + 1.0, "y": start.1 * sy},
                        "color": color, "width": width, "style": Value::Object(style) })));
                    continue;
                } else if matches!(name, "check-mark" | "cross-mark" | "mosaic") {
                    mac_tool = match name { "check-mark" => "check-mark", "cross-mark" => "cross-mark", _ => "mosaic" };
                } else {
                    continue;
                }
                if dash { style.insert("dash".into(), json!(true)); }
                // Mac bakes the turn of lines, arrows and rulers into their points.
                if matches!(mac_tool, "line" | "arrow" | "ruler") && rot != 0.0 {
                    let center = if mac_tool == "ruler" {
                        let (dx, dy) = (end.0 - start.0, end.1 - start.1);
                        let length = (dx * dx + dy * dy).sqrt().max(1.0);
                        let (ux, uy) = (dx / length, dy / length);
                        (start.0 + ux * length / 2.0 - uy * RULER_THICKNESS / 2.0, start.1 + uy * length / 2.0 + ux * RULER_THICKNESS / 2.0)
                    } else {
                        ((start.0 + end.0) / 2.0, (start.1 + end.1) / 2.0)
                    };
                    start = turn(start, center, rot);
                    end = turn(end, center, rot);
                    rot = 0.0;
                }
                let mut object = json!({ "tool": mac_tool, "start": point(start), "end": point(end), "color": color, "width": width });
                if !style.is_empty() { object["style"] = Value::Object(style); }
                if rot != 0.0 { object["rot"] = json!(rot); }
                out.push(object);
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_tools() {
        let mac = vec![
            json!({"tool":"arrow","start":{"x":1.0,"y":2.0},"end":{"x":30.0,"y":40.0},"color":"#ff0000","width":5,"style":{"arrow":1,"dash":true}}),
            json!({"tool":"poly","points":[{"x":0.0,"y":0.0},{"x":10.0,"y":0.0},{"x":10.0,"y":10.0}],"color":"#00ff00","width":3,"dash":false}),
            json!({"tool":"number","center":{"x":5.0,"y":6.0},"value":3,"color":"#0000ff","width":4,"rounded":true,"label":2}),
            json!({"tool":"ruler","start":{"x":0.0,"y":0.0},"end":{"x":100.0,"y":0.0},"color":"#000000","width":2,"style":{"unit":0,"fill":true}}),
            json!({"tool":"protractor","start":{"x":300.0,"y":300.0},"end":{"x":301.0,"y":300.0},"color":"#000000","width":2,"style":{"scale":1.0,"fill":false},"rot":0.5}),
        ];
        let shared = mac_to_shared(&mac);
        assert_eq!(shared.len(), 1 + 2 + 1 + 1 + 1);
        assert_eq!(shared[0]["tool"], "arrow-double-dashed");
        assert_eq!(shared[2]["tool"], "arrow-poly-end");
        let back = shared_to_mac(&shared, 1.0, 1.0);
        assert_eq!(back.len(), 5);
        assert_eq!(back[0]["style"]["arrow"], 1);
        assert_eq!(back[1]["tool"], "poly");
        assert_eq!(back[1]["points"].as_array().unwrap().len(), 3);
        assert_eq!(back[2]["label"], 2);
        assert_eq!(back[3]["style"]["unit"], 0);
        let p = &back[4];
        assert!((p["start"]["x"].as_f64().unwrap() - 300.0).abs() < 1e-6);
        assert!((p["start"]["y"].as_f64().unwrap() - 300.0).abs() < 1e-6);
        assert!((p["style"]["scale"].as_f64().unwrap() - 1.0).abs() < 1e-9);
    }
}
