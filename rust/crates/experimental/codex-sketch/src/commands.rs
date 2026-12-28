//! The batch of commands an agent draws with (sketch-commands.js). A batch
//! applies as a whole or not at all.
use super::{
    document::{
        Brush, Document, LayerAction, MAX_LAYERS, MAX_STROKE_POINTS, MAX_STROKES, Shape, Stroke, layer_name,
        transform,
    },
    effects::{self, finite},
    svg,
};
use serde_json::{Map, Value, json};
use std::sync::Arc;

pub(crate) const MAX_POINTS: usize = 200_000;
/// The most commands in one batch.
pub(crate) const MAX_BATCH: usize = 256;

/// What an import approximated.
#[derive(Debug, Default)]
pub struct Report {
    pub warnings: Vec<String>,
    /// Coordinates moved onto the canvas.
    pub clamped: usize,
}

/// The vertices of a preset shape, as fractions of its box.
fn preset(name: &str) -> Option<Vec<(f64, f64)>> {
    Some(match name {
        "triangle" => vec![(0.5, 0.), (1., 1.), (0., 1.)],
        "diamond" => vec![(0.5, 0.), (1., 0.5), (0.5, 1.), (0., 0.5)],
        "star" => (0..10)
            .map(|i| {
                let angle = f64::from(i) * std::f64::consts::PI / 5. - std::f64::consts::FRAC_PI_2;
                let radius = if i % 2 == 1 { 0.22 } else { 0.5 };
                (0.5 + angle.cos() * radius, 0.5 + angle.sin() * radius)
            })
            .collect(),
        _ => return None,
    })
}

/// A stroke command as the stroke it stands for.
fn stroke(command: &Value, index: usize) -> Result<Stroke, String> {
    let mut given = match (&command["start"], &command["segments"]) {
        (Value::Null, Value::Null) => command["points"].clone(),
        (start, segments) => {
            let segments = segments.as_array().filter(|list| (1..=64).contains(&list.len()));
            match segments {
                Some(list) if command["shape"] == "bezier" && command["points"].is_null() && start.is_object() => {
                    let parts = list.iter().flat_map(|s| ["control1", "control2", "end"].map(|key| s[key].clone()));
                    std::iter::once(start.clone()).chain(parts).collect()
                }
                _ => return Err("Bezier requires start and 1–64 segments, without points".into()),
            }
        }
    };
    let mut name = command["shape"].clone();
    if let Some(vertices) = name.as_str().and_then(preset) {
        let corners = effects::points(&given);
        let Some([a, b]) = corners.as_deref() else {
            return Err("Shape preset requires two normalized bounding-box corners".into());
        };
        let (x, y, w, h) = (a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs());
        if w == 0. || h == 0. {
            return Err("Shape preset requires a non-empty box".into());
        }
        let placed = vertices.iter().map(|(u, v)| json!({"x":(x + u * w).clamp(0., 1.),"y":(y + v * h).clamp(0., 1.)}));
        given = placed.collect();
        name = json!("polygon");
    }
    let invalid = || "Invalid stroke".to_owned();
    let shape = match &name {
        Value::Null => Shape::Pen,
        name => serde_json::from_value(name.clone()).map_err(|_| invalid())?,
    };
    let or = |key: &str, fallback: f64| match &command[key] {
        Value::Null => json!(fallback),
        value => value.clone(),
    };
    let width = finite(&or("width", if shape == Shape::Text { 24. } else { 2. }), 1., 256.).ok_or_else(invalid)?;
    let opacity = finite(&or("opacity", 1.), 0., 1.).ok_or_else(invalid)?;
    let color = command["color"].as_str().filter(|color| effects::is_color(color)).ok_or_else(invalid)?;
    let fill = match &command["fill"] {
        Value::Null => false,
        value => value.as_bool().ok_or_else(invalid)?,
    };
    let points = effects::points(&given).ok_or_else(invalid)?;
    let count = points.len();
    if !(1..=MAX_STROKE_POINTS).contains(&count) {
        return Err(invalid());
    }
    let pair = matches!(shape, Shape::Line | Shape::Arrow | Shape::Text | Shape::Rectangle | Shape::Circle);
    if pair && count != 2 || shape == Shape::Polygon && count < 3 {
        return Err("Invalid shape points".into());
    }
    if shape == Shape::Bezier && (!(4..=193).contains(&count) || !(count - 1).is_multiple_of(3)) {
        return Err(format!("commands[{index}]: Bezier has {count} points; expected 4, 7, 10, ... 193 (start + control1/control2/end per segment). No commands in this batch were applied."));
    }
    if fill && !shape.fillable() {
        return Err("Fill requires a closed shape".into());
    }
    let text = command["text"].as_str().filter(|text| !text.trim().is_empty() && text.chars().count() <= 500);
    if shape == Shape::Text && (text.is_none() || points[0].x == points[1].x || points[0].y == points[1].y) {
        return Err("Text requires 1–500 characters and a non-empty bounding box".into());
    }
    let id = match &command["id"] {
        Value::Null => uuid::Uuid::new_v4().to_string(),
        id => id
            .as_str()
            .filter(|id| !id.is_empty() && id.chars().count() <= 100)
            .ok_or("Invalid or duplicate object id")?
            .to_owned(),
    };
    let gradient = effects::gradient(&command["gradient"])?;
    if gradient.is_some() && !(fill && shape.fillable()) {
        return Err("A gradient needs fill:true on a rectangle, circle, polygon or bezier shape".into());
    }
    Ok(Stroke {
        id,
        text: text.filter(|_| shape == Shape::Text).map(str::to_owned),
        shape,
        color: color.into(),
        width,
        opacity,
        fill,
        gradient,
        blur: effects::blur(&command["blur"])?,
        blend: effects::blend(&command["blend"])?,
        clip: effects::clip(&command["clip"])?,
        brush: Brush::Pen,
        pressure: None,
        brush_version: None,
        points,
    })
}

fn layer(doc: &mut Document, command: &Value) -> Result<(), String> {
    let action = match command["action"].as_str() {
        Some("add") => LayerAction::Add,
        Some("select") => LayerAction::Select,
        Some("rename") => LayerAction::Rename,
        Some("visible") => LayerAction::Visible,
        Some("duplicate") => LayerAction::Duplicate,
        Some("up") => LayerAction::Up,
        Some("down") => LayerAction::Down,
        Some("delete") => LayerAction::Delete,
        Some("clear") => LayerAction::Clear,
        Some("blend") => LayerAction::Blend,
        _ => return Err("Unknown layer action".into()),
    };
    let or = |key: &str, fallback: u64| match &command[key] {
        Value::Null => Some(fallback),
        value => value.as_u64(),
    };
    if action != LayerAction::Add {
        let changed = or("id", doc.active).map_or(Ok(false), |id| doc.change_layer(action, id, &command["value"]))?;
        return if changed { Ok(()) } else { Err("Layer action unavailable; inspect the document first".into()) };
    }
    // 2^53 - 1 stays free, so the next id is still a safe integer in JSON.
    let id = or("id", doc.next_id)
        .filter(|id| (1..(1 << 53) - 1).contains(id) && doc.layer(*id).is_none())
        .ok_or("New layer id must be a unique positive integer; omit id to allocate automatically")?;
    let next_id = doc.next_id;
    if !or("after", doc.active).map_or(Ok(false), |after| doc.change_layer(action, after, &Value::Null))? {
        return Err(if doc.layers.len() >= MAX_LAYERS {
            "Cannot add layer: the board already has 8 layers, the most it holds. Draw on an existing layer, or delete or merge one first.".into()
        } else {
            "Cannot add layer: after must be the id of an existing layer".into()
        });
    }
    if let Some(layer) = doc.layer_mut(next_id) {
        layer.id = id;
        layer.name = layer_name(&command["value"]);
    }
    doc.active = id;
    doc.next_id = doc.next_id.max(id + 1);
    Ok(())
}

fn object(doc: &mut Document, command: &Value) -> Result<(), String> {
    let missing = || "Object missing or hidden; inspect again".to_owned();
    let target = command["layer"].as_u64().unwrap_or(doc.active);
    let layer = doc.layer_mut(target).filter(|layer| layer.visible).ok_or_else(missing)?;
    let index = layer.strokes.iter().position(|stroke| command["id"] == stroke.id).ok_or_else(missing)?;
    let original = layer.strokes[index].clone();
    match command["action"].as_str() {
        Some("delete") => {
            layer.strokes.remove(index);
        }
        Some("duplicate") => {
            let copy = Stroke { id: uuid::Uuid::new_v4().to_string(), ..Stroke::clone(&original) };
            layer.strokes.insert(index + 1, Arc::new(copy));
        }
        Some("update") => {
            let patch = command["patch"].as_object().cloned().unwrap_or_default();
            let known =
                ["color", "width", "opacity", "fill", "text", "points", "gradient", "blur", "blend", "clip"];
            if patch.keys().any(|key| !known.contains(&key.as_str())) {
                return Err("Unsupported object property".into());
            }
            let mut merged = json!(*original);
            merged.as_object_mut().expect("a stroke is an object").extend(patch);
            let mut changed = stroke(&merged, 0)?;
            if let Some(by) = command["transform"].as_object() {
                let number = |by: &Map<String, Value>, key: &str, fallback: f64| match by.get(key) {
                    None | Some(Value::Null) => Ok(fallback),
                    Some(value) => value.as_f64().ok_or("Invalid object transform"),
                };
                changed = transform(
                    &changed,
                    number(by, "dx", 0.)?,
                    number(by, "dy", 0.)?,
                    number(by, "scaleX", 1.)?,
                    number(by, "scaleY", 1.)?,
                )?;
            }
            changed.brush = original.brush;
            changed.pressure = original.pressure;
            changed.brush_version = original.brush_version;
            layer.strokes[index] = Arc::new(changed);
        }
        _ => return Err("Unknown object action".into()),
    }
    Ok(())
}

/// The document after a batch.
pub fn apply(source: &Document, commands: &Value, report: &mut Report) -> Result<Document, String> {
    let commands = commands
        .as_array()
        .filter(|commands| (1..=MAX_BATCH).contains(&commands.len()))
        .ok_or_else(|| format!("Expected 1–{MAX_BATCH} commands"))?;
    let mut doc = Document { order: None, ..source.clone() };
    let mut order = Vec::new();
    for (index, command) in svg::expand(commands, &doc, report)?.iter().enumerate() {
        match command["op"].as_str() {
            Some("resize") => doc.resize(command["ratio"].as_str().unwrap_or_default())?,
            Some("layer") => layer(&mut doc, command)?,
            Some("object") => object(&mut doc, command)?,
            Some("stroke") => {
                let stroke = Arc::new(stroke(command, index)?);
                let target = match &command["layer"] {
                    Value::Null => Some(doc.active),
                    value => value.as_u64(),
                };
                let layer = target
                    .and_then(|id| doc.layer_mut(id))
                    .filter(|layer| layer.visible)
                    .ok_or("Target layer is missing or hidden")?;
                if layer.strokes.iter().any(|other| other.id == stroke.id) {
                    return Err("Invalid or duplicate object id".into());
                }
                order.push((layer.id, stroke.clone()));
                layer.strokes.push(stroke);
            }
            _ if command.is_object() => return Err("Unknown command".into()),
            _ => return Err("Invalid command".into()),
        }
    }
    let strokes = doc.stroke_count();
    if strokes > MAX_STROKES {
        return Err(format!("Sketch would hold {strokes} strokes; the limit is {MAX_STROKES}. Merge shapes or drop small details, then send this batch again"));
    }
    let points: usize = doc.layers.iter().flat_map(|layer| &layer.strokes).map(|stroke| stroke.points.len()).sum();
    if points > MAX_POINTS {
        return Err(format!("Sketch would hold {points} points; the limit is {MAX_POINTS}. Use fewer or simpler paths, then send this batch again"));
    }
    if order.iter().any(|(layer, _)| *layer != order[0].0) {
        doc.order = Some(Arc::new(order));
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Blend, Point, stroke_hit};

    fn corners(a: f64, b: f64) -> [Point; 2] {
        [Point { x: a, y: a }, Point { x: b, y: b }]
    }

    fn run(doc: &Document, commands: Value) -> Result<Document, String> {
        apply(doc, &commands, &mut Report::default())
    }
    fn triangle() -> Value {
        json!({"op":"stroke","shape":"polygon","color":"#123456","fill":true,"points":[{"x":0.1,"y":0.1},{"x":0.9,"y":0.1},{"x":0.5,"y":0.9}]})
    }
    fn with(mut base: Value, patch: Value) -> Value {
        base.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
        base
    }

    #[test]
    fn a_filled_shape_is_hit_inside_and_missed_outside() {
        let doc = run(&Document::default(), json!([triangle()])).unwrap();
        let stroke = &doc.layers[0].strokes[0];
        assert!(stroke_hit(stroke, Point { x: 0.5, y: 0.3 }, 1., 1024., 1024.));
        assert!(!stroke_hit(stroke, Point { x: 0.95, y: 0.95 }, 1., 1024., 1024.));
    }

    #[test]
    fn a_bad_command_is_refused_with_its_reason() {
        let doc = Document::default();
        for (bad, expected) in [
            (with(triangle(), json!({"color":"bad"})), "Invalid stroke"),
            (with(triangle(), json!({"points":[{"x":2,"y":0}]})), "Invalid stroke"),
            (with(triangle(), json!({"shape":"line"})), "Invalid shape points"),
            (with(triangle(), json!({"shape":"bezier"})), "Bezier has 3 points"),
            (with(triangle(), json!({"shape":"pen"})), "closed shape"),
            (with(triangle(), json!({"layer":9})), "missing or hidden"),
            (with(triangle(), json!({"gradient":{"type":"linear","stops":[]}})), "2–8 stops"),
            (with(triangle(), json!({"fill":false,"gradient":{"type":"linear","stops":[{"offset":0,"color":"#112233"},{"offset":1,"color":"#ffffff"}]}})), "gradient needs fill"),
            (with(triangle(), json!({"blend":"plaid"})), "blend must be"),
            (with(triangle(), json!({"clip":{"shape":"polygon","points":[{"x":0,"y":0}]}})), "3–2000"),
            (json!({"op":"layer","action":"up"}), "Layer action unavailable"),
            (json!({"op":"layer","action":"add","id":1}), "unique positive integer"),
            (json!({"op":"layer","action":"add","after":5}), "existing layer"),
            (json!({"op":"paint"}), "Unknown command"),
            (json!(1), "Invalid command"),
        ] {
            let error = run(&doc, json!([triangle(), bad])).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        assert!(run(&doc, json!([])).is_err());
    }

    #[test]
    fn layers_are_added_named_and_limited() {
        let add = json!({"op":"layer","action":"add","id":7,"value":" Sky "});
        let doc = run(&Document::default(), json!([add, triangle(), {"op":"layer","action":"add"}])).unwrap();
        assert_eq!(doc.layers.iter().map(|layer| layer.id).collect::<Vec<_>>(), [1, 7, 8]);
        assert_eq!((doc.layers[1].name.as_str(), doc.active, doc.layers[1].strokes.len()), ("Sky", 8, 1));
        let full = run(&doc, Value::Array(vec![json!({"op":"layer","action":"add"}); 5])).unwrap();
        assert!(run(&full, json!([{"op":"layer","action":"add"}])).unwrap_err().contains("already has 8 layers"));
    }

    #[test]
    fn an_object_keeps_its_effects_when_it_is_changed() {
        let box_ = json!([{"x":0.2,"y":0.2},{"x":0.6,"y":0.6}]);
        let stops = json!([{"offset":0,"color":"#112233"},{"offset":1,"color":"#ffffff"}]);
        let doc = run(&Document::default(), json!([
            {"op":"stroke","id":"a","shape":"rectangle","color":"#000000","fill":true,"points":box_,"gradient":{"type":"linear","stops":stops},"blur":8,"blend":"multiply","clip":{"shape":"circle","points":box_}},
            {"op":"layer","action":"blend","value":"screen"},
        ])).unwrap();
        assert_eq!(doc.layers[0].blend, Some(Blend::Screen));
        let moved = run(&doc, json!([{"op":"object","id":"a","action":"update","transform":{"dx":0.1}}])).unwrap();
        let stroke = &moved.layers[0].strokes[0];
        assert!((stroke.clip.as_ref().unwrap().points[0].x - 0.3).abs() < 1e-9);
        assert_eq!((stroke.blur, stroke.blend, stroke.gradient.is_some()), (Some(8.), Some(Blend::Multiply), true));
        let patch = json!({"gradient":{"type":"none"},"blur":0,"blend":"normal","clip":{"shape":"none"}});
        let plain = run(&doc, json!([{"op":"object","id":"a","action":"update","patch":patch}])).unwrap();
        let stroke = &plain.layers[0].strokes[0];
        assert!(stroke.gradient.is_none() && stroke.blur.is_none() && stroke.blend.is_none() && stroke.clip.is_none());
        let away = json!([{"op":"object","id":"a","action":"update","transform":{"dx":0.7}}]);
        assert!(run(&doc, away).unwrap_err().contains("leave the canvas"));
    }

    #[test]
    fn svg_ids_stay_unique_and_the_limits_are_named() {
        let svg = |body: &str| json!({"op":"svg","svg":format!("<svg viewBox=\"0 0 1024 1024\">{body}</svg>")});
        let first = run(&Document::default(), json!([svg("<rect width='9' height='9'/>")])).unwrap();
        let second = run(&first, json!([svg("<rect width='9' height='9'/>")])).unwrap();
        assert_ne!(second.layers[0].strokes[0].id, second.layers[0].strokes[1].id);
        let many = "<rect width='9' height='9' fill='#123456' stroke='#000'/>".repeat(1100);
        let error = run(&first, json!([svg(&many)])).unwrap_err();
        assert!(error.contains("2201 strokes; the limit is 2000. Merge shapes"), "{error}");
    }

    #[test]
    fn presets_and_segments_become_plain_shapes() {
        let star = json!({"op":"stroke","shape":"star","points":corners(0.1, 0.3),"color":"#ffcc00","fill":true});
        let curve = json!({"op":"stroke","shape":"bezier","color":"#123456","start":{"x":0,"y":0},"segments":[{"control1":{"x":0.2,"y":0},"control2":{"x":0.8,"y":1},"end":{"x":1,"y":1}}]});
        let doc = run(&Document::default(), json!([star, curve, {"op":"stroke","shape":"ellipse","color":"#123456","points":corners(0.1, 0.2)}])).unwrap();
        let shapes: Vec<_> = doc.layers[0].strokes.iter().map(|s| (s.shape, s.points.len())).collect();
        assert_eq!(shapes, [(Shape::Polygon, 10), (Shape::Bezier, 4), (Shape::Circle, 2)]);
    }

    #[test]
    fn a_new_ratio_centers_the_drawing() {
        let mut doc = run(&Document::default(), json!([triangle()])).unwrap();
        doc.resize("4:3").unwrap();
        assert_eq!((doc.width, doc.height), (1024, 768));
        let point = doc.layers[0].strokes[0].points[0];
        assert!((point.x - (0.1 * 768. + 128.) / 1024.).abs() < 1e-9 && (point.y - 0.1).abs() < 1e-9);
    }
}
