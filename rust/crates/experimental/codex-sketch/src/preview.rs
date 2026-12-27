//! Pictures for the drawing agent (sketch-preview.js, sketch-diff.js): the
//! canvas, a part of it, a labelled grid, and the drawing beside, over or
//! compared with its reference.
use super::{
    document::Document,
    measure::rgb,
    paint::{Painter, color, place},
    round, text,
};
use std::sync::Arc;
use tiny_skia::{Color, FillRule, Paint, Pixmap, PixmapPaint, Rect, Transform};

/// A part of the canvas, as fractions of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Part {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl Part {
    pub(crate) const WHOLE: Self = Self { x: 0., y: 0., width: 1., height: 1. };
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Mode {
    #[default]
    Canvas,
    /// The drawing without its pictures.
    Drawing,
    /// The drawing half over the reference.
    Compare,
    Side,
    Diff,
}
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Options {
    pub mode: Mode,
    pub grid: bool,
    pub part: Option<Part>,
}

const GRID_STEP: f64 = 100.;
const PANE: (f64, f64) = (560., 760.);
const LABEL: f64 = 22.;
const GAP: f64 = 10.;
const MAX_SURFACE: f64 = 4096.;

/// The pictures of a document, shown even when their layers are hidden.
pub(crate) fn reference_of(doc: &Document) -> Document {
    let mut out = doc.clone();
    for layer in &mut out.layers {
        layer.strokes.clear();
        layer.visible = layer.image.is_some();
    }
    out
}
pub(crate) fn drawing_of(doc: &Document) -> Document {
    let mut out = doc.clone();
    out.layers.iter_mut().for_each(|layer| layer.image = None);
    out
}

/// Copies a part of a picture, from whole pixels.
pub(crate) fn cut(picture: &Pixmap, x: i32, y: i32, width: u32, height: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(width, height)?;
    out.fill(Color::WHITE);
    out.draw_pixmap(-x, -y, picture.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    Some(out)
}

fn label(out: &mut Pixmap, words: &str, x: f64, y: f64, size: f64, ink: Color) {
    if let Some(path) = text::line_path(words, x, y, size) {
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        paint.set_color(ink);
        out.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// What a surface shows of the canvas: its place in canvas pixels, and how much
/// it is magnified.
#[derive(Clone, Copy)]
struct Region {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    zoom: f64,
}

/// Lines every 100 canvas pixels, every 50 when magnified, with their numbers.
fn grid(out: &mut Pixmap, region: Region) {
    let step = if region.zoom > 1.6 { GRID_STEP / 2. } else { GRID_STEP };
    let (width, height) = (out.width() as f32, out.height() as f32);
    let mut paint = Paint::default();
    paint.set_color(color("#d60078", 0.45));
    let ink = color("#d60078", 0.9);
    let lines = |from: f64, length: f64| {
        let first = (from / step).ceil();
        (0..).map(move |i| (first + f64::from(i)) * step).take_while(move |at| *at < from + length).filter(|at| *at > 0.)
    };
    for at in lines(region.x, region.width) {
        let x = round((at - region.x) * region.zoom, 0);
        if let Some(line) = Rect::from_xywh(x as f32, 0., 1., height) {
            out.fill_rect(line, &paint, Transform::identity(), None);
        }
        label(out, &at.to_string(), x + 3., 2., 12., ink);
    }
    for at in lines(region.y, region.height) {
        let y = round((at - region.y) * region.zoom, 0);
        if let Some(line) = Rect::from_xywh(0., y as f32, width, 1.) {
            out.fill_rect(line, &paint, Transform::identity(), None);
        }
        label(out, &at.to_string(), 3., y + 2., 12., ink);
    }
}

pub(crate) fn compose(doc: &Document, options: Options) -> Result<Pixmap, String> {
    let Options { mode, part, .. } = options;
    if matches!(mode, Mode::Compare | Mode::Side | Mode::Diff) && !doc.has_picture() {
        return Err("compare needs a reference picture layer on the board; ask the user to add the reference with the pictures button".into());
    }
    let failed = || "The sketch could not be painted".to_owned();
    let (width, height) = (f64::from(doc.width), f64::from(doc.height));
    let whole = part.unwrap_or(Part::WHOLE);
    let (w, h) = (whole.width * width, whole.height * height);
    let zoom = if part.is_some() {
        (900. / w.max(h)).min(MAX_SURFACE / width).min(MAX_SURFACE / height).clamp(1., 3.)
    } else {
        1.
    };
    let region = Region { x: whole.x * width, y: whole.y * height, width: w, height: h, zoom };
    let render = |doc: &Document| -> Option<Pixmap> {
        let size = |length: f64| (round(length * zoom, 0) as u32).max(1);
        let all = Painter::default().paint(doc, size(width), size(height), None)?;
        if part.is_none() {
            return Some(all);
        }
        cut(&all, round(region.x * zoom, 0) as i32, round(region.y * zoom, 0) as i32, size(w), size(h))
    };
    let mut out = match mode {
        Mode::Canvas => render(doc).ok_or_else(failed)?,
        Mode::Drawing => render(&drawing_of(doc)).ok_or_else(failed)?,
        _ => {
            let reference = render(&reference_of(doc)).ok_or_else(failed)?;
            let drawing = render(&drawing_of(doc)).ok_or_else(failed)?;
            if mode != Mode::Compare {
                return panes(reference, drawing, mode == Mode::Diff, options.grid.then_some(region)).ok_or_else(failed);
            }
            let mut out = reference;
            let half = PixmapPaint { opacity: 0.5, ..PixmapPaint::default() };
            out.draw_pixmap(0, 0, drawing.as_ref(), &half, Transform::identity(), None);
            out
        }
    };
    if options.grid {
        grid(&mut out, region);
    }
    Ok(out)
}

fn panes(reference: Pixmap, drawing: Pixmap, diff: bool, region: Option<Region>) -> Option<Pixmap> {
    let (w, h) = (f64::from(reference.width()), f64::from(reference.height()));
    let scale = (PANE.0 / w).min(PANE.1 / h).min(1.);
    let (pane_w, pane_h) = (round(w * scale, 0).max(1.), round(h * scale, 0).max(1.));
    let heat = if diff { Some(heatmap(&reference, &drawing)?) } else { None };
    let mut pictures = vec![(reference, "reference"), (drawing, "drawing")];
    pictures.extend(heat.map(|heat| (heat, "difference")));
    let count = pictures.len() as f64;
    let mut out = Pixmap::new((count * pane_w + (count - 1.) * GAP) as u32, (pane_h + LABEL) as u32)?;
    out.fill(Color::WHITE);
    for (index, (mut picture, name)) in pictures.into_iter().enumerate() {
        if let Some(region) = region {
            grid(&mut picture, region);
        }
        let x = index as f64 * (pane_w + GAP);
        place(&mut out, &picture, x, LABEL, pane_w, pane_h, 1.);
        label(&mut out, name, x + 4., 3., 14., color("#222222", 1.));
    }
    Some(out)
}

/// Dark where two pictures match, then blue to red with their difference in
/// brightness, color and edges.
fn heatmap(reference: &Pixmap, drawing: &Pixmap) -> Option<Pixmap> {
    let (width, height) = (reference.width() as usize, reference.height() as usize);
    let luma = |picture: &Pixmap| -> Vec<f32> {
        let of = |at| {
            let [r, g, b] = rgb(picture, at);
            (r * 0.299 + g * 0.587 + b * 0.114) as f32
        };
        (0..width * height).map(of).collect()
    };
    let edges = |plane: &[f32]| {
        let mut out = vec![0f32; plane.len()];
        for y in 1..height.saturating_sub(1) {
            for x in 1..width.saturating_sub(1) {
                let at = y * width + x;
                let p = |dy: isize, dx: isize| plane[at.wrapping_add_signed(dy * width as isize + dx)];
                let across = p(-1, 1) + 2. * p(0, 1) + p(1, 1) - p(-1, -1) - 2. * p(0, -1) - p(1, -1);
                let down = p(1, -1) + 2. * p(1, 0) + p(1, 1) - p(-1, -1) - 2. * p(-1, 0) - p(-1, 1);
                out[at] = across.hypot(down) / 4.;
            }
        }
        out
    };
    let (a, b) = (luma(reference), luma(drawing));
    let (edge_a, edge_b) = (edges(&a), edges(&b));
    let pairs: [Vec<f32>; 3] = [
        a.iter().zip(&b).map(|(a, b)| (a - b).abs()).collect(),
        (0..a.len())
            .map(|at| {
                let ([ar, _, ab], [br, _, bb]) = (rgb(reference, at), rgb(drawing, at));
                let (la, lb) = (f64::from(a[at]), f64::from(b[at]));
                ((ab - la) - (bb - lb)).hypot((ar - la) - (br - lb)) as f32
            })
            .collect(),
        edge_a.iter().zip(&edge_b).map(|(a, b)| (a - b).abs()).collect(),
    ];
    // Scaled by a high value of each, so one bright spot does not hide the rest.
    let high = |values: &Vec<f32>| {
        let mut sample: Vec<_> = values.iter().step_by((values.len() / 20_000).max(1)).copied().collect();
        sample.sort_by(f32::total_cmp);
        let value = sample[((sample.len() as f64 * 0.97) as usize).min(sample.len() - 1)];
        if value == 0. { 1e-6 } else { f64::from(value) }
    };
    let highs = [high(&pairs[0]), high(&pairs[1]), high(&pairs[2])];
    let mut out = Pixmap::new(width as u32, height as u32)?;
    for (at, pixel) in out.pixels_mut().iter_mut().enumerate() {
        let part = |index: usize, share: f64| share * f64::from(pairs[index][at]) / highs[index];
        let mix = part(0, 0.3) + part(1, 0.45) + part(2, 0.25);
        let [r, g, b] = heat((mix / 1.3).min(1.).powf(0.7));
        *pixel = Color::from_rgba8(r, g, b, 255).premultiply().to_color_u8();
    }
    Some(out)
}
fn heat(value: f64) -> [u8; 3] {
    const STOPS: [(f64, [f64; 3]); 5] = [
        (0.12, [24., 24., 28.]),
        (0.3, [40., 80., 230.]),
        (0.5, [30., 200., 220.]),
        (0.72, [250., 220., 40.]),
        (1., [235., 30., 30.]),
    ];
    let next = STOPS.iter().position(|(at, _)| value <= *at).unwrap_or(STOPS.len() - 1);
    if next == 0 {
        return STOPS[0].1.map(|value| value as u8);
    }
    let ((a, from), (b, to)) = (STOPS[next - 1], STOPS[next]);
    let part = ((value - a) / (b - a)).min(1.);
    [0, 1, 2].map(|k| round(from[k] + (to[k] - from[k]) * part, 0) as u8)
}

/// The reference and the drawing of a part, at one size of at most `side`
/// pixels, for measuring. `painter` keeps the drawing's layers between calls.
pub(crate) fn measured_pair(
    doc: &Document,
    part: Part,
    side: f64,
    painter: &mut Painter,
) -> Result<(Arc<Pixmap>, Pixmap), String> {
    let layer = doc.layers.iter().find_map(|layer| layer.image.as_ref());
    let image = layer.ok_or("There is no reference picture on the board; add one with the reference action first")?;
    let failed = || "The sketch could not be painted".to_owned();
    let picture = image.pixels().ok_or_else(failed)?;
    let (w, h) = (f64::from(doc.width), f64::from(doc.height));
    let scale = (side / (part.width * w).max(part.height * h)).min(1.);
    let size = |length: f64| (round(length * scale, 0) as u32).max(1);
    let mut reference = Pixmap::new(size(part.width * w), size(part.height * h)).ok_or_else(failed)?;
    reference.fill(Color::WHITE);
    let (x, y) = ((image.x - part.x) * w * scale, (image.y - part.y) * h * scale);
    place(&mut reference, picture, x, y, image.width * w * scale, image.height * h * scale, 1.);
    let mut drawn = doc.clone();
    drawn.layers.iter_mut().filter(|layer| layer.image.is_some()).for_each(|layer| layer.visible = false);
    let all = painter.paint(&drawn, size(w), size(h), None).ok_or_else(failed)?;
    let at = |part: f64, size: u32| round(part * f64::from(size), 0) as i32;
    let (x, y) = (at(part.x, all.width()), at(part.y, all.height()));
    let drawing = cut(&all, x, y, reference.width(), reference.height()).ok_or_else(failed)?;
    Ok((Arc::new(reference), drawing))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Image, Report, apply, formats};
    use serde_json::json;

    /// A board with a hidden red reference and a blue square over its middle.
    fn board() -> Document {
        let mut red = Pixmap::new(64, 64).unwrap();
        red.fill(Color::from_rgba8(255, 0, 0, 255));
        let src = formats::data_url(&red.encode_png().unwrap());
        let mut doc = apply(
            &Document::default(),
            &json!([{"op":"layer","action":"add"},{"op":"stroke","shape":"rectangle","color":"#0000ff","fill":true,"points":[{"x":0.25,"y":0.25},{"x":0.75,"y":0.75}]}]),
            &mut Report::default(),
        )
        .unwrap();
        doc.layers[0].image = Some(Arc::new(Image::new(src, 0., 0., 1., 1.)));
        doc.layers[0].visible = false;
        doc
    }
    fn at(picture: &Pixmap, x: u32, y: u32) -> [u8; 3] {
        let pixel = picture.pixel(x, y).unwrap();
        [pixel.red(), pixel.green(), pixel.blue()]
    }
    fn view(mode: Mode, grid: bool, part: Option<Part>) -> Pixmap {
        compose(&board(), Options { mode, grid, part }).unwrap()
    }

    #[test]
    fn a_hidden_reference_shows_only_when_it_is_compared() {
        assert_eq!(at(&view(Mode::Canvas, false, None), 10, 10), [255; 3]);
        let both = view(Mode::Compare, false, None);
        assert!(at(&both, 10, 10)[0] == 255 && at(&both, 10, 10)[1].abs_diff(127) < 2);
        let middle = at(&both, 512, 512);
        assert!(middle[0].abs_diff(127) < 2 && middle[2].abs_diff(128) < 2, "{middle:?}");
        let error = compose(&Document::default(), Options { mode: Mode::Side, ..Options::default() }).unwrap_err();
        assert!(error.contains("needs a reference picture layer"));
    }

    #[test]
    fn panes_hold_the_reference_the_drawing_and_their_difference() {
        let side = view(Mode::Side, false, None);
        assert_eq!((side.width(), side.height()), (1130, 582));
        assert_eq!((at(&side, 20, 60), at(&side, 570 + 280, 300), at(&side, 565, 300)), ([255, 0, 0], [0, 0, 255], [255; 3]));
        let diff = view(Mode::Diff, true, None);
        assert_eq!(diff.width(), 1700);
        assert!(side.pixels()[..1130 * 22].iter().any(|pixel| pixel.red() < 120), "the panes are labelled");
    }

    #[test]
    fn a_part_is_magnified_and_the_grid_counts_canvas_pixels() {
        let part = Part { x: 0.25, y: 0.25, width: 0.25, height: 0.25 };
        let zoomed = view(Mode::Canvas, false, Some(part));
        assert_eq!((zoomed.width(), zoomed.height()), (768, 768));
        assert_eq!(at(&zoomed, 400, 400), [0, 0, 255]);
        let lined = view(Mode::Canvas, true, None);
        assert_ne!(at(&lined, 100, 60), [255; 3]);
        assert_eq!(at(&lined, 60, 60), [255; 3]);
        // Canvas pixel 300 of a part that starts at 256, at three times its size.
        assert_ne!(at(&view(Mode::Canvas, true, Some(part)), 132, 500), [0, 0, 255]);
    }

    #[test]
    fn equal_pictures_are_dark_and_a_difference_is_hot() {
        let doc = board();
        let (reference, drawing) = (Painter::default().paint(&reference_of(&doc), 128, 128, None).unwrap(), Painter::default().paint(&drawing_of(&doc), 128, 128, None).unwrap());
        assert_eq!(at(&heatmap(&reference, &reference).unwrap(), 64, 64), [24, 24, 28]);
        // Red under white is the larger part, so blue over red shows as cyan.
        let hot = at(&heatmap(&reference, &drawing).unwrap(), 64, 64);
        assert!(hot[1] > 150 && hot[2] > 150, "{hot:?}");
    }

    #[test]
    fn a_pair_to_measure_has_one_size_and_leaves_the_reference_out_of_the_drawing() {
        let part = Part { x: 0.5, y: 0., width: 0.5, height: 1. };
        let (reference, drawing) = measured_pair(&board(), part, 480., &mut Painter::default()).unwrap();
        assert_eq!((reference.width(), reference.height(), drawing.width(), drawing.height()), (240, 480, 240, 480));
        assert_eq!((at(&reference, 10, 10), at(&drawing, 10, 10), at(&drawing, 10, 240)), ([255, 0, 0], [255; 3], [0, 0, 255]));
    }
}
