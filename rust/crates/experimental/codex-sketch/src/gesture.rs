//! What a pointer does to the board (sketch-gesture.js, sketch-input.js). The
//! view owns the document it changes and gives it to the board when it ends.
use super::{
    document::{Document, MAX_STROKE_POINTS, Point, Stroke, bounds, stroke_hit, transform},
    formats::two_points,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// The whole object.
    Object,
    /// Its lower right corner.
    Size,
    /// The end of a line.
    End,
}

#[derive(Clone, Debug)]
pub enum Gesture {
    /// Adds to the last stroke of a layer.
    Draw { layer: u64 },
    /// Removes the strokes it touches.
    Erase { layer: u64, last: Point },
    /// Changes an object, always from the shape it had at `start`.
    Change { layer: u64, object: Arc<Stroke>, start: Point, handle: Handle },
}

impl Gesture {
    pub fn layer(&self) -> u64 {
        match self {
            Self::Draw { layer } | Self::Erase { layer, .. } | Self::Change { layer, .. } => *layer,
        }
    }
    /// Follows the pointer to `point`, with a tip of `width` canvas pixels.
    pub fn update(&mut self, doc: &mut Document, mut point: Point, width: f64, straight: bool) -> Result<(), String> {
        let (w, h) = (f64::from(doc.width), f64::from(doc.height));
        let Some(layer) = doc.layer_mut(self.layer()) else { return Ok(()) };
        match self {
            Self::Draw { .. } => {
                let Some(stroke) = layer.strokes.last_mut().map(Arc::make_mut) else { return Ok(()) };
                let Some((&first, &last)) = stroke.points.first().zip(stroke.points.last()) else { return Ok(()) };
                if two_points(stroke) {
                    if straight && stroke.shape == super::Shape::Line {
                        let pixels = |p: Point| Point { x: p.x * w, y: p.y * h };
                        let end = snap_line(pixels(first), pixels(point));
                        point = Point { x: (end.x / w).clamp(0., 1.), y: (end.y / h).clamp(0., 1.) };
                    }
                    stroke.points = vec![first, point];
                } else if (last.x - point.x).hypot(last.y - point.y) >= 1e-4 {
                    if stroke.points.len() >= MAX_STROKE_POINTS {
                        let mut index = 0;
                        stroke.points.retain(|_| {
                            index += 1;
                            index % 2 == 1
                        });
                    }
                    stroke.points.push(point);
                }
            }
            Self::Erase { last, .. } => {
                let from = *last;
                let distance = (point.x - from.x).hypot(point.y - from.y) * f64::from(super::SIZE);
                let steps = (distance / (width / 2.).max(2.)).ceil().clamp(1., 256.) as usize;
                let at = |step: usize| {
                    let t = step as f64 / steps as f64;
                    Point { x: from.x + (point.x - from.x) * t, y: from.y + (point.y - from.y) * t }
                };
                layer.strokes.retain(|stroke| !(1..=steps).any(|step| stroke_hit(stroke, at(step), width / 2., w, h)));
                *last = point;
            }
            Self::Change { object, start, handle, .. } => {
                let (x, y, width, height) = bounds(&object.points);
                let part = |length: f64, size: f64| length.max(0.001) / size.max(0.001);
                let next = match handle {
                    Handle::End => Stroke { points: vec![object.points[0], point], ..Stroke::clone(object) },
                    Handle::Size => transform(object, 0., 0., part(point.x - x, width), part(point.y - y, height))?,
                    Handle::Object => {
                        let shift = |by: f64, at: f64, size: f64| by.min(1. - at - size).max(-at);
                        transform(object, shift(point.x - start.x, x, width), shift(point.y - start.y, y, height), 1., 1.)?
                    }
                };
                if let Some(stroke) = layer.strokes.iter_mut().find(|stroke| stroke.id == object.id) {
                    *stroke = Arc::new(next);
                }
            }
        }
        Ok(())
    }
}

/// The end of a line turned to the nearest eighth of a circle.
pub fn snap_line(start: Point, end: Point) -> Point {
    use std::f64::consts::FRAC_PI_4;
    let angle = ((end.y - start.y).atan2(end.x - start.x) / FRAC_PI_4).round() * FRAC_PI_4;
    let length = (end.x - start.x).hypot(end.y - start.y);
    Point { x: start.x + angle.cos() * length, y: start.y + angle.sin() * length }
}

/// Evens out a path by a strength of 0 to 100. Its two ends stay.
pub fn smooth(points: &[Point], strength: f64) -> Vec<Point> {
    if strength <= 0. || points.len() < 3 {
        return points.to_vec();
    }
    let radius = (strength / 25.).round().max(1.) as usize;
    let amount = (strength / 75.).min(1.);
    let last = points.len() - 1;
    let even = |index: usize| {
        let point = points[index];
        if index == 0 || index == last {
            return point;
        }
        let (mut x, mut y, mut total) = (0., 0., 0.);
        for (other, p) in points.iter().enumerate().take((index + radius).min(last) + 1).skip(index.saturating_sub(radius)) {
            let weight = (radius + 1 - other.abs_diff(index)) as f64;
            (x, y, total) = (x + p.x * weight, y + p.y * weight, total + weight);
        }
        Point { x: point.x + (x / total - point.x) * amount, y: point.y + (y / total - point.y) * amount }
    };
    (0..points.len()).map(even).collect()
}

/// The box of new text at a point, kept on the canvas.
pub fn new_text_bounds(point: Point) -> [Point; 2] {
    let (x, y) = (point.x.min(0.65), point.y.min(0.85));
    [Point { x, y }, Point { x: x + 0.35, y: y + 0.15 }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Report, apply};
    use serde_json::json;

    fn board(shape: &str) -> Document {
        let mut doc = Document { width: 1000, height: 500, ..Document::default() };
        doc = apply(&doc, &json!([{"op":"stroke","color":"#000000","width":4,"points":[{"x":0.1,"y":0.2}]}]), &mut Report::default()).unwrap();
        Arc::make_mut(&mut doc.layers[0].strokes[0]).shape = serde_json::from_value(json!(shape)).unwrap();
        doc
    }
    fn points(doc: &Document) -> &[Point] {
        &doc.layers[0].strokes[0].points
    }

    #[test]
    fn shift_turns_a_line_in_pixels() {
        let mut doc = board("line");
        Gesture::Draw { layer: 1 }.update(&mut doc, Point { x: 0.2, y: 0.36 }, 4., true).unwrap();
        let [a, b] = points(&doc) else { panic!() };
        assert!(((b.x - a.x) * 1000. - (b.y - a.y) * 500.).abs() < 1e-8);
    }

    #[test]
    fn moving_starts_from_the_first_shape_each_time() {
        let mut doc = board("line");
        Gesture::Draw { layer: 1 }.update(&mut doc, Point { x: 0.3, y: 0.3 }, 4., false).unwrap();
        let object = doc.layers[0].strokes[0].clone();
        let mut gesture = Gesture::Change { layer: 1, object, start: Point { x: 0.1, y: 0.2 }, handle: Handle::Object };
        gesture.update(&mut doc, Point { x: 0.2, y: 0.3 }, 4., false).unwrap();
        gesture.update(&mut doc, Point { x: 0.3, y: 0.4 }, 4., false).unwrap();
        assert!((points(&doc)[0].x - 0.3).abs() < 1e-9 && (points(&doc)[0].y - 0.4).abs() < 1e-9);
        // It stops at the edge.
        gesture.update(&mut doc, Point { x: 1., y: 0. }, 4., false).unwrap();
        assert!((points(&doc)[1].x - 1.).abs() < 1e-9 && points(&doc)[0].y.abs() < 1e-9);
    }

    #[test]
    fn the_stroke_eraser_hits_between_two_places() {
        let mut doc = board("line");
        Arc::make_mut(&mut doc.layers[0].strokes[0]).points = vec![Point { x: 0.5, y: 0.1 }, Point { x: 0.5, y: 0.9 }];
        let mut gesture = Gesture::Erase { layer: 1, last: Point { x: 0.1, y: 0.5 } };
        gesture.update(&mut doc, Point { x: 0.9, y: 0.5 }, 12., false).unwrap();
        assert!(doc.layers[0].strokes.is_empty());
    }

    #[test]
    fn a_long_stroke_is_thinned_and_keeps_its_end() {
        let mut doc = board("pen");
        let mut gesture = Gesture::Draw { layer: 1 };
        let mut end = Point::default();
        for i in 0..MAX_STROKE_POINTS * 5 {
            end = Point { x: 0.1 + (i % 800) as f64 / 1000., y: 0.2 + (i % 300) as f64 / 500. };
            gesture.update(&mut doc, end, 4., false).unwrap();
        }
        assert!(points(&doc).len() <= MAX_STROKE_POINTS && *points(&doc).last().unwrap() == end);
    }

    #[test]
    fn smoothing_keeps_the_ends() {
        let zigzag: Vec<_> = (0..20).map(|i| Point { x: f64::from(i) / 20., y: 0.5 + f64::from(i % 2) / 10. }).collect();
        let even = smooth(&zigzag, 75.);
        assert_eq!((even[0], even[19], smooth(&zigzag, 0.)), (zigzag[0], zigzag[19], zigzag.clone()));
        assert!((even[10].y - 0.55).abs() < (zigzag[10].y - 0.55).abs());
    }
}
