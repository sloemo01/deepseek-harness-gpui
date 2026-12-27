//! How a drawing came to be (sketch-replay.js): strokes that appear between two
//! versions are drawn one after another; any other change jumps.
use super::{
    document::{Brush, Document, Drawn, Point, Shape, Stroke, flatten, same_image},
    effects::{Gradient, Stop},
    paint::round_path,
};
use std::collections::HashMap;
use std::sync::Arc;

const MAX_STATES: usize = 2000;
/// The part of a filled shape's time in which its outline is drawn.
const OUTLINE: f64 = 0.3;

/// Adds a version to the timeline.
pub fn record(states: &mut Vec<Document>, doc: &Document) {
    let same = |a: &Document, b: &Document| {
        (a.width, a.height, a.layers.len()) == (b.width, b.height, b.layers.len())
            && a.layers.iter().zip(&b.layers).all(|(a, b)| {
                (a.id, a.visible, a.blend) == (b.id, b.visible, b.blend) && a.same_content(b)
            })
    };
    if states.last().is_some_and(|last| same(last, doc)) {
        return;
    }
    states.push(doc.clone());
    if states.len() > MAX_STATES {
        states.remove(0);
    }
}

/// The strokes only added since `before`, in painting order; none when
/// anything else changed.
fn appended(before: &Document, after: &Document) -> Option<Drawn> {
    for layer in &before.layers {
        let next = after.layer(layer.id)?;
        let kept = same_image(&next.image, &layer.image)
            && layer.strokes.len() <= next.strokes.len()
            && layer.strokes.iter().zip(&next.strokes).all(|(a, b)| Arc::ptr_eq(a, b));
        if !kept {
            return None;
        }
    }
    let mut added = Drawn::new();
    for layer in &after.layers {
        let old = before.layer(layer.id).map_or(0, |layer| layer.strokes.len());
        added.extend(layer.strokes[old..].iter().map(|stroke| (layer.id, stroke.clone())));
    }
    let matches = |order: &&Arc<Drawn>| {
        order.len() == added.len()
            && order
                .iter()
                .all(|(layer, stroke)| added.iter().any(|(id, other)| id == layer && Arc::ptr_eq(stroke, other)))
    };
    Some(after.order.as_ref().filter(matches).map_or(added, |order| order.to_vec()))
}

struct Drawing {
    layer: u64,
    stroke: Arc<Stroke>,
    end: f64,
    path: Option<Vec<Point>>,
}
struct Step {
    before: Document,
    after: Document,
    start: f64,
    end: f64,
    strokes: Vec<Drawing>,
}
/// A timeline laid out over a duration in milliseconds.
pub struct Plan {
    steps: Vec<Step>,
    last: Document,
}
impl Plan {
    /// How long it plays, in milliseconds.
    pub fn length(&self) -> f64 {
        self.steps.last().map_or(0., |step| step.end)
    }
}

fn length(points: &[Point], width: f64, height: f64) -> f64 {
    points.windows(2).map(|p| ((p[1].x - p[0].x) * width).hypot((p[1].y - p[0].y) * height)).sum()
}
/// The share of the time a stroke takes: long ones take longer.
fn weight(stroke: &Stroke, width: f64, height: f64) -> f64 {
    if stroke.fill && stroke.shape != Shape::Pen {
        2.2
    } else {
        0.6 + (length(&stroke.points, width, height).sqrt() / 8.).min(4.)
    }
}
/// The path a hand would follow; none when the stroke fades in.
fn path(stroke: &Stroke) -> Option<Vec<Point>> {
    let (first, last) = (*stroke.points.first()?, *stroke.points.last()?);
    Some(match stroke.shape {
        Shape::Text | Shape::Eraser => return None,
        Shape::Line | Shape::Arrow => vec![first, last],
        Shape::Bezier => flatten(&stroke.points, 1024., 1024.),
        Shape::Polygon => stroke.points.iter().copied().chain([first]).collect(),
        Shape::Rectangle => {
            vec![first, Point { x: last.x, y: first.y }, last, Point { x: first.x, y: last.y }, first]
        }
        Shape::Circle => round_path(first, last),
        Shape::Pen => stroke.points.clone(),
    })
}

/// Lays `states`, followed by the current document, over `duration`.
pub fn plan(states: &[Document], current: &Document, duration: f64) -> Plan {
    let (width, height) = (f64::from(current.width), f64::from(current.height));
    let all: Vec<_> = states.iter().chain([current]).collect();
    let changes: Vec<_> = all
        .windows(2)
        .map(|pair| {
            let added = appended(pair[0], pair[1]).unwrap_or_default();
            let weight: f64 = added.iter().map(|(_, stroke)| weight(stroke, width, height)).sum();
            (pair[0], pair[1], added, weight)
        })
        .collect();
    let total = changes.iter().map(|(.., weight)| weight + 6.).sum::<f64>().max(1.);
    let mut at = 0.;
    let steps = changes
        .into_iter()
        .map(|(before, after, added, sum)| {
            let span = duration * (sum + 6.) / total;
            // A moment after each step for it to register.
            let drawing = span - (span * 0.12).min(500.);
            let start = at;
            let mut cursor = at;
            let strokes = added
                .into_iter()
                .map(|(layer, stroke)| {
                    cursor += drawing * weight(&stroke, width, height) / sum;
                    Drawing { layer, path: path(&stroke), stroke, end: cursor }
                })
                .collect();
            at += span;
            Step { before: before.clone(), after: after.clone(), start, end: at, strokes }
        })
        .collect();
    Plan { steps, last: current.clone() }
}

/// A stroke when `fraction` of it is drawn. A filled shape is outlined first,
/// then painted in from its top.
fn partial(drawing: &Drawing, fraction: f64) -> Stroke {
    let stroke = &*drawing.stroke;
    if fraction >= 1. {
        return stroke.clone();
    }
    if fraction <= 0. {
        return Stroke { opacity: 0., ..stroke.clone() };
    }
    let filled = stroke.fill && stroke.shape != Shape::Pen;
    if filled && stroke.gradient.is_none() && fraction >= OUTLINE {
        let reveal = (fraction - OUTLINE) / (1. - OUTLINE);
        let stop = |offset: f64, opacity: Option<f64>| Stop { offset, color: stroke.color.clone(), opacity };
        let stops =
            vec![stop(0., None), stop(reveal, None), stop((reveal + 0.002).min(1.), Some(0.)), stop(1., Some(0.))];
        let gradient = Gradient::Linear { x1: 0., y1: 0., x2: 0., y2: 1., stops };
        return Stroke { gradient: Some(gradient), ..stroke.clone() };
    }
    let Some(path) = drawing.path.as_ref().filter(|path| path.len() >= 2) else {
        return Stroke { opacity: stroke.opacity * fraction, ..stroke.clone() };
    };
    let mut remaining = length(path, 1., 1.) * if filled { fraction / OUTLINE } else { fraction };
    let mut points = vec![path[0]];
    for pair in path.windows(2) {
        let own = length(pair, 1., 1.);
        if remaining >= own {
            points.push(pair[1]);
            remaining -= own;
            continue;
        }
        let part = if own > 0. { remaining / own } else { 0. };
        points.push(Point {
            x: pair[0].x + (pair[1].x - pair[0].x) * part,
            y: pair[0].y + (pair[1].y - pair[0].y) * part,
        });
        break;
    }
    let line = Stroke { shape: Shape::Pen, fill: false, gradient: None, points, ..stroke.clone() };
    if filled {
        Stroke { width: stroke.width.clamp(2., 3.), opacity: 0.85, blur: None, brush: Brush::Pen, ..line }
    } else {
        line
    }
}

/// The document `time` milliseconds into a replay, and the layer whose last
/// stroke is still being drawn.
pub fn frame(plan: &Plan, time: f64) -> (Document, Option<u64>) {
    let step = &plan.steps[..];
    let Some(step) = step.get(step.partition_point(|step| step.end <= time)) else {
        return (plan.last.clone(), None);
    };
    if step.strokes.is_empty() {
        let early = time < step.start + (step.end - step.start) / 2.;
        return (if early { &step.before } else { &step.after }.clone(), None);
    }
    let next = step.strokes.partition_point(|stroke| stroke.end <= time);
    let Some(current) = step.strokes.get(next) else {
        return (step.after.clone(), None);
    };
    let start = next.checked_sub(1).map_or(step.start, |at| step.strokes[at].end);
    let fraction = ((time - start) / (current.end - start)).max(0.);
    let eased = fraction * fraction * (3. - 2. * fraction);
    let mut extras: HashMap<u64, Vec<Arc<Stroke>>> = HashMap::new();
    for drawing in &step.strokes[..next] {
        extras.entry(drawing.layer).or_default().push(drawing.stroke.clone());
    }
    extras.entry(current.layer).or_default().push(Arc::new(partial(current, eased)));
    let mut doc = step.after.clone();
    for layer in &mut doc.layers {
        layer.strokes = step.before.layer(layer.id).map_or_else(Vec::new, |layer| layer.strokes.clone());
        layer.strokes.extend(extras.remove(&layer.id).unwrap_or_default());
    }
    (doc, Some(current.layer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Report, apply};
    use serde_json::{Value, json};

    fn run(doc: &Document, commands: Value) -> Document {
        apply(doc, &commands, &mut Report::default()).unwrap()
    }
    fn line(id: &str, layer: u64) -> Value {
        json!({"op":"stroke","id":id,"layer":layer,"shape":"line","color":"#000000","points":[{"x":0.0,"y":0.5},{"x":1.0,"y":0.5}]})
    }

    #[test]
    fn strokes_are_drawn_in_their_order_across_layers() {
        let start = run(&Document::default(), json!([{"op":"layer","action":"add"}]));
        let end = run(&start, json!([line("a", 2), line("b", 1)]));
        let plan = plan(&[start], &end, 1000.);
        let order: Vec<_> = plan.steps[0].strokes.iter().map(|item| item.stroke.id.as_str()).collect();
        assert_eq!(order, ["a", "b"]);
        let (early, moving) = frame(&plan, 200.);
        assert_eq!((moving, early.layers[0].strokes.len(), early.layers[1].strokes.len()), (Some(2), 0, 1));
        let half = &early.layers[1].strokes[0];
        assert!(half.shape == Shape::Pen && half.points[1].x > 0.2 && half.points[1].x < 0.7);
        assert_eq!(frame(&plan, 1000.).0.stroke_count(), 2);
    }

    #[test]
    fn an_edit_jumps_and_a_repeated_version_is_not_recorded() {
        let start = run(&Document::default(), json!([line("a", 1)]));
        let end = run(&start, json!([{"op":"object","id":"a","action":"update","patch":{"color":"#ff0000"}}]));
        let plan = plan(std::slice::from_ref(&start), &end, 1000.);
        assert_eq!(frame(&plan, 100.).0.layers[0].strokes[0].color, "#000000");
        assert_eq!(frame(&plan, 900.).0.layers[0].strokes[0].color, "#ff0000");
        let mut states = Vec::new();
        record(&mut states, &start);
        record(&mut states, &start.clone());
        record(&mut states, &end);
        assert_eq!(states.len(), 2);
    }

    #[test]
    fn a_filled_shape_is_outlined_then_painted_in() {
        let end = run(&Document::default(), json!([{"op":"stroke","shape":"circle","fill":true,"color":"#336699","points":[{"x":0.2,"y":0.2},{"x":0.8,"y":0.8}]}]));
        let stroke = end.layers[0].strokes[0].clone();
        let drawing = Drawing { layer: 1, path: path(&stroke), stroke, end: 1. };
        let outline = partial(&drawing, 0.15);
        assert_eq!((outline.shape, outline.fill, outline.opacity), (Shape::Pen, false, 0.85));
        assert!(matches!(partial(&drawing, 0.6).gradient, Some(Gradient::Linear { .. })));
        assert_eq!(partial(&drawing, 1.), *drawing.stroke);
    }
}
