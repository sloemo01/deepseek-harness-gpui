//! Painting a document into pixels (paintSketch, sketch-brushes.js,
//! sketch-layer-renderer.js).
use super::{
    document::{Brush, Document, Image, Layer, Point, Shape, Stroke, bounds, ellipse, same_image},
    effects::{Blend, Clip, Gradient, Stop},
    text,
};
use std::collections::HashMap;
use std::sync::Arc;
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path,
    PathBuilder, Pattern, Pixmap, PixmapPaint, RadialGradient, Rect, Shader, SpreadMode, Transform,
};

pub(crate) fn color(hex: &str, opacity: f64) -> Color {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let channel = |shift: u32| f32::from((value >> shift) as u8) / 255.;
    Color::from_rgba(channel(16), channel(8), channel(0), opacity.clamp(0., 1.) as f32).unwrap_or(Color::BLACK)
}

fn blend_mode(blend: Option<Blend>) -> BlendMode {
    match blend {
        None => BlendMode::SourceOver,
        Some(Blend::Multiply) => BlendMode::Multiply,
        Some(Blend::Screen) => BlendMode::Screen,
        Some(Blend::Overlay) => BlendMode::Overlay,
        Some(Blend::SoftLight) => BlendMode::SoftLight,
        Some(Blend::HardLight) => BlendMode::HardLight,
        Some(Blend::ColorDodge) => BlendMode::ColorDodge,
        Some(Blend::ColorBurn) => BlendMode::ColorBurn,
        Some(Blend::Darken) => BlendMode::Darken,
        Some(Blend::Lighten) => BlendMode::Lighten,
        Some(Blend::Lighter) => BlendMode::Plus,
    }
}

/// The canvas a stroke is painted on.
#[derive(Clone, Copy)]
struct Canvas {
    width: f64,
    height: f64,
    /// Output pixels per canvas pixel, for widths, soft edges and text.
    scale: f64,
    /// What is added to a place, for a surface that shows a part.
    offset: (f64, f64),
}
impl Canvas {
    fn at(&self, p: Point) -> (f32, f32) {
        ((p.x * self.width + self.offset.0) as f32, (p.y * self.height + self.offset.1) as f32)
    }
}

/// The outline of a closed shape.
fn closed(shape: Shape, points: &[Point], canvas: Canvas) -> Option<Path> {
    let mut path = PathBuilder::new();
    let (first, last) = (*points.first()?, *points.last()?);
    let (x, y) = canvas.at(first);
    let (x2, y2) = canvas.at(last);
    match shape {
        Shape::Rectangle | Shape::Circle => {
            let rect = Rect::from_ltrb(x.min(x2), y.min(y2), x.max(x2), y.max(y2))?;
            if shape == Shape::Circle { path.push_oval(rect) } else { path.push_rect(rect) }
            return path.finish();
        }
        Shape::Bezier => curves(&mut path, points, canvas),
        _ => {
            path.move_to(x, y);
            for &p in &points[1..] {
                let (x, y) = canvas.at(p);
                path.line_to(x, y);
            }
        }
    }
    path.close();
    path.finish()
}
fn curves(path: &mut PathBuilder, points: &[Point], canvas: Canvas) {
    let (x, y) = canvas.at(points[0]);
    path.move_to(x, y);
    for piece in points[1..].chunks_exact(3) {
        let [(ax, ay), (bx, by), (x, y)] = [canvas.at(piece[0]), canvas.at(piece[1]), canvas.at(piece[2])];
        path.cubic_to(ax, ay, bx, by, x, y);
    }
}

/// The paper grain of a pencil, the same for every stroke of a color.
fn grain(hex: &str) -> Option<Pixmap> {
    let mut tile = Pixmap::new(64, 64)?;
    let mut seed = 173u32;
    for pixel in tile.pixels_mut() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let value = f64::from(seed) / 4_294_967_296.;
        if value >= 0.28 {
            *pixel = color(hex, 0.2 + value * 0.8).premultiply().to_color_u8();
        }
    }
    Some(tile)
}

fn stops(list: &[Stop], opacity: f64) -> Vec<GradientStop> {
    list.iter()
        .map(|stop| GradientStop::new(stop.offset as f32, color(&stop.color, stop.opacity.unwrap_or(1.) * opacity)))
        .collect()
}

/// The shader of a filled shape; none for its plain color.
fn gradient(stroke: &Stroke, opacity: f64, canvas: Canvas) -> Option<Shader<'static>> {
    let (x, y, w, h) = bounds(&stroke.points);
    let (w, h) = (w * canvas.width, h * canvas.height);
    if w <= 0. || h <= 0. {
        return None;
    }
    let (left, top) = canvas.at(Point { x, y });
    let place = Transform::from_row(w as f32, 0., 0., h as f32, left, top);
    let point = |x: f64, y: f64| tiny_skia::Point::from_xy(x as f32, y as f32);
    match stroke.gradient.as_ref()? {
        Gradient::Linear { x1, y1, x2, y2, stops: list } => {
            // The line is drawn in pixels: stretched with the box, it would turn.
            let pixel = |x: f64, y: f64| point(f64::from(left) + x * w, f64::from(top) + y * h);
            let (from, to) = (pixel(*x1, *y1), pixel(*x2, *y2));
            LinearGradient::new(from, to, stops(list, opacity), SpreadMode::Pad, Transform::identity())
        }
        Gradient::Radial { cx, cy, r, ry, fx, fy, stops: list } => {
            // A unit circle, stretched to the radii.
            let ry = ry.unwrap_or(*r);
            let place = place.pre_concat(Transform::from_row(*r as f32, 0., 0., ry as f32, *cx as f32, *cy as f32));
            let focus = point((fx - cx) / r, (fy - cy) / ry);
            RadialGradient::new(focus, point(0., 0.), 1., stops(list, opacity), SpreadMode::Pad, place)
        }
    }
}

/// Paints the marks of one stroke, without its clip and soft edge.
fn marks(out: &mut Pixmap, stroke: &Stroke, canvas: Canvas, mode: BlendMode, mask: Option<&Mask>) {
    let (Some(&first), Some(&last)) = (stroke.points.first(), stroke.points.last()) else { return };
    let tip = stroke.brush_version == Some(2) && stroke.shape == Shape::Pen;
    let strength = match stroke.brush {
        Brush::Marker => 0.28,
        Brush::Pencil if tip => 0.85,
        Brush::Pencil => 0.65,
        Brush::Pen => 1.,
    };
    let opacity = stroke.opacity * strength;
    let thin = if stroke.brush == Brush::Pencil && !tip { 0.55 } else { 1. };
    let width = stroke.width * thin * stroke.pressure.unwrap_or(1.) * canvas.scale;
    let tile = (tip && stroke.brush == Brush::Pencil).then(|| grain(&stroke.color)).flatten();
    let mut paint = Paint { blend_mode: mode, anti_alias: true, ..Paint::default() };
    let scale = canvas.scale as f32;
    paint.shader = match &tile {
        Some(tile) => Pattern::new(
            tile.as_ref(),
            SpreadMode::Repeat,
            FilterQuality::Nearest,
            opacity as f32,
            Transform::from_scale(scale, scale),
        ),
        None => Shader::SolidColor(color(&stroke.color, opacity)),
    };
    let flat = tip && stroke.brush == Brush::Marker;
    let line = tiny_skia::Stroke {
        width: width as f32,
        line_cap: if flat { LineCap::Butt } else { LineCap::Round },
        line_join: LineJoin::Round,
        ..tiny_skia::Stroke::default()
    };
    let same = Transform::identity();
    let mut path = PathBuilder::new();
    let ((x, y), (x2, y2)) = (canvas.at(first), canvas.at(last));
    match stroke.shape {
        Shape::Text => {
            let (w, h) = (canvas.width / canvas.scale, canvas.height / canvas.scale);
            let (size, lines) = text::layout(stroke, w, h);
            let size = size * canvas.scale;
            for (i, text) in lines.iter().enumerate() {
                let top = f64::from(y.min(y2)) + i as f64 * size * 1.2;
                if let Some(path) = text::line_path(text, f64::from(x.min(x2)), top, size) {
                    out.fill_path(&path, &paint, FillRule::Winding, same, mask);
                }
            }
            return;
        }
        Shape::Arrow => {
            let angle = f64::from(y2 - y).atan2(f64::from(x2 - x));
            let head = (f64::from(x2 - x).hypot(f64::from(y2 - y)) * 0.4).min((width * 3.).max(12. * canvas.scale));
            path.move_to(x, y);
            path.line_to(x2, y2);
            if let Some(path) = path.finish() {
                out.stroke_path(&path, &paint, &line, same, mask);
            }
            let mut tip = PathBuilder::new();
            tip.move_to(x2, y2);
            for side in [-0.5, 0.5] {
                let turn = angle + side;
                tip.line_to(x2 - (head * turn.cos()) as f32, y2 - (head * turn.sin()) as f32);
            }
            tip.close();
            if let Some(path) = tip.finish() {
                out.fill_path(&path, &paint, FillRule::Winding, same, mask);
            }
            return;
        }
        shape if shape.fillable() => {
            let open = shape == Shape::Bezier && !stroke.fill;
            let outline = if open {
                curves(&mut path, &stroke.points, canvas);
                path.finish()
            } else {
                closed(shape, &stroke.points, canvas)
            };
            let Some(outline) = outline else { return };
            if stroke.fill {
                if let Some(shader) = gradient(stroke, opacity, canvas) {
                    paint.shader = shader;
                }
                out.fill_path(&outline, &paint, FillRule::Winding, same, mask);
            } else {
                out.stroke_path(&outline, &paint, &line, same, mask);
            }
            return;
        }
        Shape::Line => {
            path.move_to(x, y);
            path.line_to(x2, y2);
        }
        _ if stroke.points.len() == 1 => {
            let w = width as f32;
            let dot = if flat { Rect::from_xywh(x - w / 2., y - w / 4., w, w / 2.) } else { None };
            match dot {
                Some(rect) => path.push_rect(rect),
                None => path.push_circle(x, y, w / 2.),
            }
            if let Some(path) = path.finish() {
                out.fill_path(&path, &paint, FillRule::Winding, same, mask);
            }
            return;
        }
        // Pen and eraser: smooth through the middles of the samples.
        _ => {
            path.move_to(x, y);
            for pair in stroke.points[1..].windows(2) {
                let ((ax, ay), (bx, by)) = (canvas.at(pair[0]), canvas.at(pair[1]));
                path.quad_to(ax, ay, (ax + bx) / 2., (ay + by) / 2.);
            }
            path.line_to(x2, y2);
        }
    }
    if let Some(path) = path.finish() {
        out.stroke_path(&path, &paint, &line, same, mask);
    }
}

/// Softens pixels by a standard deviation, as three passes of a box.
fn soften(pixmap: &mut Pixmap, deviation: f64) {
    let (width, height) = (pixmap.width() as usize, pixmap.height() as usize);
    // The box sizes whose three passes come closest (SVG feGaussianBlur).
    let ideal = (12. * deviation * deviation / 3. + 1.).sqrt();
    let mut low = ideal.floor() as usize;
    low -= usize::from(low.is_multiple_of(2));
    let l = low as f64;
    let small = ((12. * deviation * deviation - 3. * l * l - 12. * l - 9.) / (-4. * l - 4.)).round() as usize;
    let radii = [0, 1, 2].map(|pass| if pass < small { low / 2 } else { low / 2 + 1 });
    let data = pixmap.data_mut();
    let mut line = vec![0u8; width.max(height) * 4];
    let mut run = |start: usize, step: usize, count: usize, data: &mut [u8], radius: usize| {
        if radius == 0 {
            return;
        }
        for i in 0..count {
            line[i * 4..i * 4 + 4].copy_from_slice(&data[start + i * step..start + i * step + 4]);
        }
        let size = (radius * 2 + 1) as u32;
        for channel in 0..4 {
            let at = |i: usize| u32::from(line[i * 4 + channel]);
            let mut sum: u32 = (0..count.min(radius + 1)).map(at).sum();
            for i in 0..count {
                data[start + i * step + channel] = ((sum + size / 2) / size) as u8;
                if i + radius + 1 < count {
                    sum += at(i + radius + 1);
                }
                if i >= radius {
                    sum -= at(i - radius);
                }
            }
        }
    };
    for radius in radii {
        for y in 0..height {
            run(y * width * 4, 4, width, data, radius);
        }
        for x in 0..width {
            run(x * 4, width * 4, height, data, radius);
        }
    }
}

fn mask(clip: &Clip, canvas: Canvas, width: u32, height: u32) -> Option<Mask> {
    let mut mask = Mask::new(width, height)?;
    if let Some(path) = closed(clip.shape, &clip.points, canvas) {
        mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    }
    Some(mask)
}

/// Paints strokes in order, on a surface of the whole canvas.
fn paint_strokes(out: &mut Pixmap, strokes: &[Arc<Stroke>], scale: f64) {
    let (width, height) = (out.width(), out.height());
    let canvas =
        Canvas { width: f64::from(width), height: f64::from(height), scale, offset: (0., 0.) };
    let mut last_clip: Option<(&Clip, Option<Mask>)> = None;
    for stroke in strokes {
        let mode =
            if stroke.shape == Shape::Eraser { BlendMode::DestinationOut } else { blend_mode(stroke.blend) };
        if let Some(clip) = &stroke.clip
            && last_clip.as_ref().is_none_or(|(old, _)| *old != clip)
        {
            last_clip = Some((clip, mask(clip, canvas, width, height)));
        }
        let mask = stroke.clip.as_ref().and_then(|_| last_clip.as_ref()?.1.as_ref());
        let Some(blur) = stroke.blur else {
            marks(out, stroke, canvas, mode, mask);
            continue;
        };
        // The soft edge is made from the whole stroke, then clipped and blended.
        let deviation = blur * scale;
        let (x, y, w, h) = bounds(&stroke.points);
        let edge = stroke.width * scale + deviation * 3. + 2.;
        let (left, top) = ((x * canvas.width - edge).floor(), (y * canvas.height - edge).floor());
        let size = |length: f64| (length + edge * 2. + 2.).ceil() as u32;
        let Some(mut part) = Pixmap::new(size(w * canvas.width), size(h * canvas.height)) else { continue };
        marks(&mut part, stroke, Canvas { offset: (-left, -top), ..canvas }, BlendMode::SourceOver, None);
        soften(&mut part, deviation);
        let paint = PixmapPaint { blend_mode: mode, ..PixmapPaint::default() };
        out.draw_pixmap(left as i32, top as i32, part.as_ref(), &paint, Transform::identity(), mask);
    }
}

/// Draws a picture over a part of a surface, given in pixels.
pub(crate) fn place(out: &mut Pixmap, picture: &Pixmap, x: f64, y: f64, width: f64, height: f64, opacity: f32) {
    let scale = ((width / f64::from(picture.width())) as f32, (height / f64::from(picture.height())) as f32);
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, opacity, ..PixmapPaint::default() };
    let transform = Transform::from_row(scale.0, 0., 0., scale.1, x as f32, y as f32);
    out.draw_pixmap(0, 0, picture.as_ref(), &paint, transform, None);
}

struct Entry {
    base: Pixmap,
    strokes: Vec<Arc<Stroke>>,
    image: Option<Arc<Image>>,
}

/// Paints documents and keeps each layer's pixels, so a new stroke is painted
/// on top of them instead of painting the layer again.
#[derive(Default)]
pub struct Painter {
    layers: HashMap<u64, Entry>,
}

impl Painter {
    /// The document at `width` by `height`. The last stroke of layer `moving`
    /// is still changing, so it is not kept.
    pub fn paint(&mut self, doc: &Document, width: u32, height: u32, moving: Option<u64>) -> Option<Pixmap> {
        let mut out = Pixmap::new(width, height)?;
        out.fill(Color::WHITE);
        let scale = f64::from(width) / f64::from(doc.width);
        self.layers.retain(|id, _| doc.layer(*id).is_some());
        for layer in doc.layers.iter().filter(|layer| layer.visible) {
            let moving = moving == Some(layer.id);
            let settled = layer.strokes.len() - usize::from(moving && !layer.strokes.is_empty());
            let base = self.base(layer, settled, width, height, scale)?;
            let paint = PixmapPaint { blend_mode: blend_mode(layer.blend), ..PixmapPaint::default() };
            let top;
            let pixels = if moving {
                let mut copy = base.clone();
                paint_strokes(&mut copy, &layer.strokes[settled..], scale);
                top = copy;
                &top
            } else {
                base
            };
            out.draw_pixmap(0, 0, pixels.as_ref(), &paint, Transform::identity(), None);
        }
        Some(out)
    }
    fn base(&mut self, layer: &Layer, settled: usize, width: u32, height: u32, scale: f64) -> Option<&Pixmap> {
        let strokes = &layer.strokes[..settled];
        let kept = self.layers.remove(&layer.id).filter(|entry| {
            (entry.base.width(), entry.base.height()) == (width, height)
                && same_image(&entry.image, &layer.image)
                && entry.strokes.len() <= settled
                && entry.strokes.iter().zip(strokes).all(|(a, b)| Arc::ptr_eq(a, b))
        });
        let mut entry = match kept {
            Some(entry) => entry,
            None => {
                let mut base = Pixmap::new(width, height)?;
                if let Some(image) = &layer.image
                    && let Some(pixels) = image.pixels()
                {
                    let (w, h) = (f64::from(width), f64::from(height));
                    place(&mut base, pixels, image.x * w, image.y * h, image.width * w, image.height * h, 1.);
                }
                Entry { base, strokes: Vec::new(), image: layer.image.clone() }
            }
        };
        paint_strokes(&mut entry.base, &strokes[entry.strokes.len()..], scale);
        entry.strokes = strokes.to_vec();
        self.layers.insert(layer.id, entry);
        self.layers.get(&layer.id).map(|entry| &entry.base)
    }
}

/// The points round a circle stroke, for tracing it.
pub(crate) fn round_path(a: Point, b: Point) -> Vec<Point> {
    ellipse(a, b, 48)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Report, apply};
    use serde_json::{Value, json};

    fn draw(commands: Value) -> (Document, Pixmap) {
        let doc = apply(&Document::default(), &commands, &mut Report::default()).unwrap();
        let pixels = Painter::default().paint(&doc, 256, 256, None).unwrap();
        (doc, pixels)
    }
    fn at(pixels: &Pixmap, x: f64, y: f64) -> [u8; 3] {
        let p = pixels.pixel((x * 256.) as u32, (y * 256.) as u32).unwrap();
        [p.red(), p.green(), p.blue()]
    }
    fn close(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 4)
    }
    fn square(extra: Value) -> Value {
        let mut base = json!({"op":"stroke","shape":"rectangle","color":"#ff0000","fill":true,"points":[{"x":0.25,"y":0.25},{"x":0.75,"y":0.75}]});
        base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        base
    }

    #[test]
    fn shapes_are_filled_on_white() {
        let (_, pixels) = draw(json!([square(json!({}))]));
        assert_eq!((at(&pixels, 0.5, 0.5), at(&pixels, 0.1, 0.1)), ([255, 0, 0], [255, 255, 255]));
    }

    #[test]
    fn gradients_run_across_the_box() {
        let stops = json!([{"offset":0,"color":"#000000"},{"offset":1,"color":"#ffffff"}]);
        let (_, down) = draw(json!([square(json!({"gradient":{"type":"linear","stops":stops}}))]));
        assert!(close(at(&down, 0.5, 0.5), [128; 3]) && at(&down, 0.5, 0.3)[0] < 60 && at(&down, 0.3, 0.7)[0] > 200);
        let (_, round) = draw(json!([square(json!({"gradient":{"type":"radial","stops":stops}}))]));
        assert!(at(&round, 0.5, 0.5)[0] < 10 && close(at(&round, 0.625, 0.5), [128; 3]));
    }

    #[test]
    fn a_soft_edge_spreads_past_the_shape() {
        let (_, pixels) = draw(json!([square(json!({"blur":32}))]));
        let edge = at(&pixels, 0.25, 0.5);
        assert!(edge[1].abs_diff(128) < 12, "{edge:?}");
        assert!(at(&pixels, 0.5, 0.5)[1] < 3 && at(&pixels, 0.05, 0.5)[1] > 250);
    }

    #[test]
    fn strokes_clip_blend_and_erase() {
        let clip = json!({"shape":"rectangle","points":[{"x":0,"y":0},{"x":0.5,"y":1}]});
        let (_, pixels) = draw(json!([
            square(json!({"color":"#808080"})),
            square(json!({"color":"#808080","blend":"multiply","clip":clip})),
        ]));
        assert!(close(at(&pixels, 0.4, 0.5), [64; 3]) && close(at(&pixels, 0.6, 0.5), [128; 3]));
        let (_, erased) = draw(json!([square(json!({})), {"op":"stroke","shape":"eraser","color":"#000000","width":100,"points":[{"x":0.5,"y":0.5}]}]));
        assert_eq!((at(&erased, 0.5, 0.5), at(&erased, 0.3, 0.3)), ([255; 3], [255, 0, 0]));
    }

    #[test]
    fn a_moving_stroke_is_painted_but_not_kept() {
        let (doc, whole) = draw(json!([square(json!({})), square(json!({"color":"#0000ff","points":[{"x":0.5,"y":0.5},{"x":0.9,"y":0.9}]}))]));
        let mut painter = Painter::default();
        let moving = painter.paint(&doc, 256, 256, Some(1)).unwrap();
        assert_eq!(moving.data(), whole.data());
        assert_eq!(painter.layers[&1].strokes.len(), 1);
        assert_eq!(painter.paint(&doc, 256, 256, None).unwrap().data(), whole.data());
        assert_eq!(painter.layers[&1].strokes.len(), 2);
    }

    #[test]
    fn text_is_wrapped_and_fitted_into_its_box() {
        let text = json!({"op":"stroke","shape":"text","text":"Hello board 你好","color":"#000000","width":200,"points":[{"x":0.1,"y":0.1},{"x":0.9,"y":0.5}]});
        let (doc, pixels) = draw(json!([text]));
        let stroke = &doc.layers[0].strokes[0];
        let (size, lines) = text::layout(stroke, 1024., 1024.);
        assert!(size < 200. && lines.len() as f64 * size * 1.2 <= 0.4 * 1024. + 1e-6, "{size} {lines:?}");
        let dark = |from: u32, to: u32| pixels.pixels()[(from * 256) as usize..(to * 256) as usize].iter().filter(|p| p.red() < 100).count();
        assert!(dark(25, 129) > 300);
        assert_eq!(dark(140, 256), 0);
    }
}
