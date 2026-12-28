//! The editable drawing: layers of strokes with normalized points
//! (sketch-document.js, sketch-layers.js, sketch-objects.js, sketch-curves.js).
use super::effects::{Blend, Clip, Gradient};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, OnceLock};
use tiny_skia::Pixmap;

pub const SIZE: u32 = 1024;
pub const MAX_STROKES: usize = 2000;
pub const MAX_STROKE_POINTS: usize = 2000;
pub const MAX_LAYERS: usize = 8;
/// The canvas sizes a board can have.
pub const RATIOS: [(&str, u32, u32); 5] =
    [("1:1", 1024, 1024), ("4:3", 1024, 768), ("3:4", 768, 1024), ("16:9", 1024, 576), ("9:16", 576, 1024)];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Pen,
    Line,
    #[serde(alias = "ellipse")]
    Circle,
    Rectangle,
    Polygon,
    Bezier,
    Arrow,
    Text,
    Eraser,
}
impl Shape {
    pub fn fillable(self) -> bool {
        matches!(self, Self::Rectangle | Self::Circle | Self::Polygon | Self::Bezier)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Brush {
    #[default]
    Pen,
    Pencil,
    Marker,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stroke {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub shape: Shape,
    pub color: String,
    pub width: f64,
    pub opacity: f64,
    pub fill: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Gradient>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<Blend>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<Clip>,
    #[serde(default)]
    pub brush: Brush,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure: Option<f64>,
    /// 2 for the tips with grain and a flat marker; older drafts keep theirs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brush_version: Option<u8>,
    pub points: Vec<Point>,
}

/// A picture on a layer: a PNG data URL and its place on the canvas.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Image {
    pub src: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(skip)]
    pub(crate) pixels: OnceLock<Option<Arc<Pixmap>>>,
}
impl Image {
    pub fn new(src: String, x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { src, x, y, width, height, pixels: OnceLock::new() }
    }
    /// The decoded picture; none when it is not a PNG.
    pub fn pixels(&self) -> Option<&Arc<Pixmap>> {
        self.pixels
            .get_or_init(|| {
                use base64::Engine;
                let data = self.src.strip_prefix("data:image/png;base64,")?;
                let bytes = base64::engine::general_purpose::STANDARD.decode(data).ok()?;
                Pixmap::decode_png(&bytes).ok().map(Arc::new)
            })
            .as_ref()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layer {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    pub visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<Blend>,
    pub strokes: Vec<Arc<Stroke>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<Arc<Image>>,
}
impl Layer {
    fn new(id: u64) -> Self {
        Self { id, name: String::new(), visible: true, blend: None, strokes: Vec::new(), image: None }
    }
    /// Whether both hold the same strokes and picture.
    pub(crate) fn same_content(&self, other: &Self) -> bool {
        same_image(&self.image, &other.image)
            && self.strokes.len() == other.strokes.len()
            && self.strokes.iter().zip(&other.strokes).all(|(a, b)| Arc::ptr_eq(a, b))
    }
}
pub(crate) fn same_image(a: &Option<Arc<Image>>, b: &Option<Arc<Image>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}

/// Strokes with their layers, in the order they were drawn.
pub(crate) type Drawn = Vec<(u64, Arc<Stroke>)>;

/// Cheap to clone: strokes and pictures are shared between versions.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub width: u32,
    pub height: u32,
    pub ratio: String,
    pub active: u64,
    pub next_id: u64,
    pub layers: Vec<Layer>,
    /// The order a batch drew in, when it went across layers.
    #[serde(skip)]
    pub(crate) order: Option<Arc<Drawn>>,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            width: SIZE,
            height: SIZE,
            ratio: "1:1".into(),
            active: 1,
            next_id: 2,
            layers: vec![Layer::new(1)],
            order: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerAction {
    Select,
    Add,
    Duplicate,
    Delete,
    Up,
    Down,
    Visible,
    Rename,
    Blend,
    Clear,
}

impl Document {
    pub fn stroke_count(&self) -> usize {
        self.layers.iter().map(|layer| layer.strokes.len()).sum()
    }
    pub fn layer(&self, id: u64) -> Option<&Layer> {
        self.layers.iter().find(|layer| layer.id == id)
    }
    pub fn layer_mut(&mut self, id: u64) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|layer| layer.id == id)
    }
    pub fn has_content(&self) -> bool {
        self.layers.iter().any(|layer| layer.image.is_some() || !layer.strokes.is_empty())
    }
    pub fn has_picture(&self) -> bool {
        self.layers.iter().any(|layer| layer.image.is_some())
    }

    /// Changes the layers; false when the action cannot apply.
    pub fn change_layer(&mut self, action: LayerAction, id: u64, value: &Value) -> Result<bool, String> {
        let Some(index) = self.layers.iter().position(|layer| layer.id == id) else {
            return Ok(false);
        };
        match action {
            LayerAction::Select => self.active = id,
            LayerAction::Add | LayerAction::Duplicate => {
                let copy = action == LayerAction::Duplicate;
                if self.layers.len() >= MAX_LAYERS
                    || copy && self.stroke_count() + self.layers[index].strokes.len() > MAX_STROKES
                {
                    return Ok(false);
                }
                let mut next = if copy { self.layers[index].clone() } else { Layer::new(0) };
                next.id = self.next_id;
                self.active = next.id;
                self.next_id += 1;
                self.layers.insert(index + 1, next);
            }
            LayerAction::Delete => {
                if self.layers.len() == 1 {
                    return Ok(false);
                }
                self.layers.remove(index);
                if self.active == id {
                    self.active = self.layers[index.min(self.layers.len() - 1)].id;
                }
            }
            LayerAction::Up | LayerAction::Down => {
                let target = if action == LayerAction::Up { index + 1 } else { index.wrapping_sub(1) };
                if target >= self.layers.len() {
                    return Ok(false);
                }
                self.layers.swap(index, target);
            }
            LayerAction::Visible => self.layers[index].visible ^= true,
            LayerAction::Rename => self.layers[index].name = layer_name(value),
            LayerAction::Blend => self.layers[index].blend = super::effects::blend(value)?,
            LayerAction::Clear => {
                self.layers[index].strokes.clear();
                self.layers[index].image = None;
            }
        }
        Ok(true)
    }

    /// Fits the artwork at the center of the new canvas, without stretching it.
    pub fn resize(&mut self, ratio: &str) -> Result<(), String> {
        let (_, width, height) =
            *RATIOS.iter().find(|(name, ..)| *name == ratio).ok_or("Invalid sketch ratio")?;
        if (width, height) == (self.width, self.height) {
            return Ok(());
        }
        let (w, h) = (f64::from(width), f64::from(height));
        let (old_w, old_h) = (f64::from(self.width), f64::from(self.height));
        let scale = (w / old_w).min(h / old_h);
        let (dx, dy) = ((w - old_w * scale) / 2., (h - old_h * scale) / 2.);
        let place = |p: &Point| Point { x: (p.x * old_w * scale + dx) / w, y: (p.y * old_h * scale + dy) / h };
        for layer in &mut self.layers {
            if let Some(image) = &mut layer.image {
                let mut next = Image::clone(image);
                let corner = place(&Point { x: image.x, y: image.y });
                (next.x, next.y) = (corner.x, corner.y);
                next.width = image.width * old_w * scale / w;
                next.height = image.height * old_h * scale / h;
                *image = Arc::new(next);
            }
            for stroke in &mut layer.strokes {
                let mut next = Stroke::clone(stroke);
                next.width *= scale;
                next.points = stroke.points.iter().map(place).collect();
                if let Some(clip) = &mut next.clip {
                    clip.points = clip.points.iter().map(place).collect();
                }
                *stroke = Arc::new(next);
            }
        }
        (self.width, self.height, self.ratio) = (width, height, ratio.into());
        Ok(())
    }

    /// Every object with its place, for an agent to find.
    pub(crate) fn objects(&self) -> Vec<Value> {
        let rows = |layer: &Layer| {
            layer
                .strokes
                .iter()
                .map(|stroke| {
                    let (x, y, width, height) = bounds(&stroke.points);
                    let mut row = json!({
                        "layer":layer.id, "id":stroke.id, "shape":stroke.shape, "color":stroke.color,
                        "bounds":{"x":x,"y":y,"width":width,"height":height},
                    });
                    if let Some(text) = &stroke.text {
                        row["text"] = json!(text);
                    }
                    row
                })
                .collect::<Vec<_>>()
        };
        self.layers.iter().flat_map(rows).collect()
    }
}
pub(crate) fn layer_name(value: &Value) -> String {
    let text = match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        value => value.to_string(),
    };
    text.trim().chars().take(40).collect()
}

/// Left, top, width and height of some points.
pub fn bounds(points: &[Point]) -> (f64, f64, f64, f64) {
    let (mut left, mut top, mut right, mut bottom) =
        (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in points {
        (left, right) = (left.min(p.x), right.max(p.x));
        (top, bottom) = (top.min(p.y), bottom.max(p.y));
    }
    (left, top, right - left, bottom - top)
}

/// Moves and scales a stroke, with its clip, from its top left corner.
pub fn transform(stroke: &Stroke, dx: f64, dy: f64, scale_x: f64, scale_y: f64) -> Result<Stroke, String> {
    if ![dx, dy, scale_x, scale_y].iter().all(|n| n.is_finite()) || scale_x <= 0. || scale_y <= 0. {
        return Err("Invalid object transform".into());
    }
    let (x, y, ..) = bounds(&stroke.points);
    let place = |points: &[Point], message: &str| {
        points
            .iter()
            .map(|p| Point { x: x + (p.x - x) * scale_x + dx, y: y + (p.y - y) * scale_y + dy })
            .map(|p| if [p.x, p.y].iter().all(|n| (0. ..=1.).contains(n)) { Ok(p) } else { Err(message.to_owned()) })
            .collect::<Result<Vec<_>, _>>()
    };
    let mut next = stroke.clone();
    next.points = place(&stroke.points, "Object would leave the canvas")?;
    if let Some(clip) = &mut next.clip {
        clip.points = place(&clip.points, "Object clip would leave the canvas")?;
    }
    Ok(next)
}

fn distance(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let k = if length > 0. { (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0., 1.) } else { 0. };
    (p.x - a.x - k * dx).hypot(p.y - a.y - k * dy)
}

/// The points along a Bezier stroke, close to half a pixel.
pub(crate) fn flatten(points: &[Point], width: f64, height: f64) -> Vec<Point> {
    fn split(out: &mut Vec<Point>, a: Point, b: Point, c: Point, d: Point, depth: u8) {
        if depth == 10 || distance(b, a, d).max(distance(c, a, d)) <= 0.5 {
            out.push(d);
            return;
        }
        let mid = |a: Point, b: Point| Point { x: (a.x + b.x) / 2., y: (a.y + b.y) / 2. };
        let (ab, bc, cd) = (mid(a, b), mid(b, c), mid(c, d));
        let (abc, bcd) = (mid(ab, bc), mid(bc, cd));
        let m = mid(abc, bcd);
        split(out, a, ab, abc, m, depth + 1);
        split(out, m, bcd, cd, d, depth + 1);
    }
    let pixels: Vec<_> = points.iter().map(|p| Point { x: p.x * width, y: p.y * height }).collect();
    let mut out = pixels[..1].to_vec();
    for i in (1..pixels.len().saturating_sub(2)).step_by(3) {
        split(&mut out, pixels[i - 1], pixels[i], pixels[i + 1], pixels[i + 2], 0);
    }
    out.iter().map(|p| Point { x: p.x / width, y: p.y / height }).collect()
}

/// The points round an ellipse given by two corners of its box.
pub(crate) fn ellipse(a: Point, b: Point, steps: usize) -> Vec<Point> {
    let (rx, ry) = ((b.x - a.x).abs() / 2., (b.y - a.y).abs() / 2.);
    (0..=steps)
        .map(|i| {
            let angle = i as f64 / steps as f64 * std::f64::consts::TAU;
            Point { x: (a.x + b.x) / 2. + rx * angle.cos(), y: (a.y + b.y) / 2. + ry * angle.sin() }
        })
        .collect()
}

/// Whether a round tip of `radius` canvas pixels at `point` touches a stroke.
pub fn stroke_hit(stroke: &Stroke, point: Point, radius: f64, width: f64, height: f64) -> bool {
    let (Some(&a), Some(&b)) = (stroke.points.first(), stroke.points.last()) else {
        return false;
    };
    let curve = stroke.shape == Shape::Bezier;
    let mut points = if curve { flatten(&stroke.points, width, height) } else { stroke.points.clone() };
    let between = |n: f64, a: f64, b: f64| n >= a.min(b) && n <= a.max(b);
    if (stroke.shape == Shape::Text || stroke.fill && stroke.shape == Shape::Rectangle)
        && between(point.x, a.x, b.x)
        && between(point.y, a.y, b.y)
    {
        return true;
    }
    if stroke.fill && stroke.shape == Shape::Circle {
        let (rx, ry) = ((b.x - a.x).abs() / 2., (b.y - a.y).abs() / 2.);
        let (cx, cy) = ((a.x + b.x) / 2., (a.y + b.y) / 2.);
        if rx > 0. && ry > 0. && ((point.x - cx) / rx).powi(2) + ((point.y - cy) / ry).powi(2) <= 1. {
            return true;
        }
    }
    if stroke.shape == Shape::Polygon || curve && stroke.fill {
        if stroke.fill {
            let mut inside = false;
            let mut q = *points.last().unwrap_or(&a);
            for &p in &points {
                if (p.y > point.y) != (q.y > point.y)
                    && point.x < (q.x - p.x) * (point.y - p.y) / (q.y - p.y) + p.x
                {
                    inside = !inside;
                }
                q = p;
            }
            if inside {
                return true;
            }
        }
        points.push(points[0]);
    }
    match stroke.shape {
        Shape::Rectangle => points = vec![a, Point { x: b.x, y: a.y }, b, Point { x: a.x, y: b.y }, a],
        Shape::Circle => points = ellipse(a, b, 64),
        _ => (),
    }
    let pixel = |p: Point| Point { x: p.x * width, y: p.y * height };
    let (point, tolerance) = (pixel(point), radius + stroke.width / 2.);
    if points.len() == 1 {
        return distance(point, pixel(points[0]), pixel(points[0])) <= tolerance;
    }
    points.windows(2).any(|pair| distance(point, pixel(pair[0]), pixel(pair[1])) <= tolerance)
}
