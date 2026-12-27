//! Numbers instead of eyeballing (sketch-measure.js): how far a drawing is from
//! its reference, and where the reference's colors and edges are. Both pictures
//! are opaque and of one size.
use super::{document::Point, round};
use serde_json::{Value, json};
use tiny_skia::Pixmap;

type Rgb = [f64; 3];

pub(crate) fn rgb(picture: &Pixmap, at: usize) -> Rgb {
    let data = &picture.data()[at * 4..];
    [f64::from(data[0]), f64::from(data[1]), f64::from(data[2])]
}
fn hex(color: Rgb) -> String {
    let [r, g, b] = color.map(|value| round(value, 0).clamp(0., 255.) as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}
fn size(picture: &Pixmap) -> (usize, usize) {
    (picture.width() as usize, picture.height() as usize)
}
fn square(a: Rgb, b: Rgb) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum()
}
fn nearest(color: Rgb, centers: &[Rgb]) -> usize {
    let mut best = (0, f64::INFINITY);
    for (index, center) in centers.iter().enumerate() {
        let distance = square(color, *center);
        if distance < best.1 {
            best = (index, distance);
        }
    }
    best.0
}

fn average(picture: &Pixmap, x0: f64, y0: f64, x1: f64, y1: f64) -> Rgb {
    let (width, height) = size(picture);
    let (left, top) = (x0.floor().max(0.) as usize, y0.floor().max(0.) as usize);
    let right = width.min((x1.ceil().max(0.) as usize).max(left + 1));
    let bottom = height.min((y1.ceil().max(0.) as usize).max(top + 1));
    let (mut sum, mut count) = ([0.; 3], 0.);
    for y in top..bottom {
        for x in left..right {
            let color = rgb(picture, y * width + x);
            (0..3).for_each(|k| sum[k] += color[k]);
            count += 1.;
        }
    }
    if count > 0. { sum.map(|value| value / count) } else { [255.; 3] }
}

/// The error in percent, and the cells with the largest.
pub(crate) fn difference(
    reference: &Pixmap,
    drawing: &Pixmap,
    columns: usize,
    rows: usize,
    worst: usize,
) -> (f64, Vec<Value>) {
    let (width, height) = size(reference);
    let (w, h) = (width as f64, height as f64);
    let (mut cells, mut total) = (Vec::with_capacity(columns * rows), 0.);
    for row in 0..rows {
        for column in 0..columns {
            let x = |column: usize| column as f64 * w / columns as f64;
            let y = |row: usize| row as f64 * h / rows as f64;
            let (x0, x1, y0, y1) = (x(column), x(column + 1), y(row), y(row + 1));
            let step = ((x1 - x0).min(y1 - y0) / 24.).floor().max(1.) as usize;
            let (mut sum, mut count) = (0., 0.);
            for py in (y0 as usize..y1.ceil() as usize).step_by(step) {
                for px in (x0 as usize..x1.ceil() as usize).step_by(step) {
                    let (a, b) = (rgb(reference, py * width + px), rgb(drawing, py * width + px));
                    sum += a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f64>();
                    count += 1.;
                }
            }
            let error = if count > 0. { sum / count / 3. / 255. * 100. } else { 0. };
            total += error;
            let (there, here) = (average(reference, x0, y0, x1, y1), average(drawing, x0, y0, x1, y1));
            let tone = (here.iter().sum::<f64>() - there.iter().sum::<f64>()) / 3.;
            cells.push((round(error, 1), json!({
                "column":column, "row":row, "x":x0 / w, "y":y0 / h, "w":(x1 - x0) / w, "h":(y1 - y0) / h,
                "error":round(error, 1), "reference":hex(there), "drawing":hex(here), "tone":round(tone, 0),
            })));
        }
    }
    cells.sort_by(|a, b| b.0.total_cmp(&a.0));
    let error = round(total / cells.len() as f64, 1);
    (error, cells.into_iter().take(worst).map(|(_, cell)| cell).collect())
}

/// The color round each point in both pictures.
pub(crate) fn samples(reference: &Pixmap, drawing: &Pixmap, points: &[Point]) -> Vec<Value> {
    const RADIUS: f64 = 0.004;
    let (w, h) = (f64::from(reference.width()), f64::from(reference.height()));
    let around = |picture: &Pixmap, p: &Point| {
        hex(average(picture, (p.x - RADIUS) * w, (p.y - RADIUS) * h, (p.x + RADIUS) * w, (p.y + RADIUS) * h))
    };
    points
        .iter()
        .map(|p| json!({"x":p.x,"y":p.y,"reference":around(reference, p),"drawing":around(drawing, p)}))
        .collect()
}

/// The main colors of a picture and the share in percent each covers.
fn dominant(picture: &Pixmap, count: usize) -> Vec<(Rgb, f64)> {
    let (width, height) = size(picture);
    let pixels = width * height;
    let sample: Vec<_> = (0..pixels).step_by((pixels / 20_000).max(1)).map(|at| rgb(picture, at)).collect();
    if count == 0 || sample.is_empty() {
        return Vec::new();
    }
    let share = |sum: [f64; 4]| [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3]];
    let add = |sum: &mut [f64; 4], color: Rgb| {
        (0..3).for_each(|k| sum[k] += color[k]);
        sum[3] += 1.;
    };
    let mut all = [0.; 4];
    sample.iter().for_each(|color| add(&mut all, *color));
    // Start from the mean, then from the color farthest from every center.
    let mut centers = vec![share(all)];
    let mut far: Vec<_> = sample.iter().map(|color| square(*color, centers[0])).collect();
    while centers.len() < count.min(sample.len()) {
        let mut at = 0;
        for index in 1..far.len() {
            if far[index] > far[at] {
                at = index;
            }
        }
        if far[at] == 0. {
            break;
        }
        let center = sample[at];
        centers.push(center);
        far.iter_mut().zip(&sample).for_each(|(far, color)| *far = far.min(square(*color, center)));
    }
    let mut sums = Vec::new();
    for _ in 0..8 {
        sums = vec![[0.; 4]; centers.len()];
        sample.iter().for_each(|color| add(&mut sums[nearest(*color, &centers)], *color));
        for (center, sum) in centers.iter_mut().zip(&sums) {
            if sum[3] > 0. {
                *center = share(*sum);
            }
        }
    }
    let part = |sum: &[f64; 4]| round(sum[3] / sample.len() as f64 * 100., 1);
    let mut out: Vec<_> =
        centers.into_iter().zip(&sums).map(|(c, sum)| (c, part(sum))).filter(|(_, part)| *part > 0.).collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}
pub(crate) fn palette(picture: &Pixmap, count: usize) -> Vec<Value> {
    dominant(picture, count).iter().map(|(color, share)| json!({"color":hex(*color),"share":share})).collect()
}

/// Where each main color is: its center, and the box that holds most of it.
pub(crate) fn regions(picture: &Pixmap, count: usize) -> Vec<Value> {
    let colors = dominant(picture, count);
    if colors.is_empty() {
        return Vec::new();
    }
    let (width, height) = size(picture);
    let centers: Vec<_> = colors.iter().map(|(color, _)| color.map(|value| round(value, 0))).collect();
    let mut places = vec![(Vec::new(), Vec::new()); colors.len()];
    let stride = ((width * height) as f64 / 40_000.).sqrt().floor().max(1.) as usize;
    for y in (0..height).step_by(stride) {
        for x in (0..width).step_by(stride) {
            let place = &mut places[nearest(rgb(picture, y * width + x), &centers)];
            place.0.push(x as f64 / width as f64);
            place.1.push(y as f64 / height as f64);
        }
    }
    let span = |values: &mut Vec<f64>| {
        values.sort_by(f64::total_cmp);
        let cut = |share: f64| values[((values.len() as f64 * share) as usize).min(values.len() - 1)];
        (cut(0.02), cut(0.98), values.iter().sum::<f64>() / values.len() as f64)
    };
    let rows = colors.iter().zip(places).map(|((color, share), (mut xs, mut ys))| {
        let mut row = json!({"color":hex(*color),"share":share});
        if !xs.is_empty() {
            let ((x0, x1, cx), (y0, y1, cy)) = (span(&mut xs), span(&mut ys));
            row["center"] = json!({"x":round(cx, 3),"y":round(cy, 3)});
            row["box"] =
                json!({"x":round(x0, 3),"y":round(y0, 3),"width":round(x1 - x0, 3),"height":round(y1 - y0, 3)});
        }
        row
    });
    rows.collect()
}

/// The runs of one color met along a line, so edges can be placed exactly.
pub(crate) fn scan(picture: &Pixmap, a: Point, b: Point) -> Vec<Value> {
    struct Run {
        from: f64,
        to: f64,
        count: f64,
        sum: Rgb,
    }
    impl Run {
        fn mean(&self) -> Rgb {
            self.sum.map(|value| value / self.count)
        }
    }
    let (width, height) = size(picture);
    let (w, h) = (width as f64, height as f64);
    let length = round(((b.x - a.x) * w).hypot((b.y - a.y) * h), 0).max(2.);
    let mut runs: Vec<Run> = Vec::new();
    for step in 0..=length as usize {
        let t = step as f64 / length;
        let at = |a: f64, b: f64, size: f64| round((a + (b - a) * t) * (size - 1.), 0).clamp(0., size - 1.) as usize;
        let color = rgb(picture, at(a.y, b.y, h) * width + at(a.x, b.x, w));
        match runs.last_mut() {
            Some(run) if square(color, run.mean()).sqrt() <= 36. => {
                run.to = t;
                run.count += 1.;
                (0..3).for_each(|k| run.sum[k] += color[k]);
            }
            _ => runs.push(Run { from: t, to: t, count: 1., sum: color }),
        }
    }
    // A very short run is the soft pixel of an edge: it belongs to the run before.
    let mut merged: Vec<Run> = Vec::new();
    for run in runs {
        match merged.last_mut() {
            Some(last) if run.count < 3. => last.to = run.to,
            _ => merged.push(run),
        }
    }
    let point = |t: f64| json!({"x":round(a.x + (b.x - a.x) * t, 3),"y":round(a.y + (b.y - a.y) * t, 3)});
    merged
        .iter()
        .take(40)
        .map(|run| json!({"from":point(run.from),"to":point(run.to),"color":hex(run.mean())}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::{Color, Paint, Rect, Transform};

    fn picture(background: (u8, u8, u8), rects: &[(f32, f32, f32, f32, (u8, u8, u8))]) -> Pixmap {
        let mut out = Pixmap::new(120, 160).unwrap();
        out.fill(Color::from_rgba8(background.0, background.1, background.2, 255));
        for (x, y, w, h, (r, g, b)) in rects {
            let mut paint = Paint::default();
            paint.set_color_rgba8(*r, *g, *b, 255);
            out.fill_rect(Rect::from_xywh(*x, *y, *w, *h).unwrap(), &paint, Transform::identity(), None);
        }
        out
    }

    #[test]
    fn the_worst_cell_names_its_place_colors_and_tone() {
        let reference = picture((255, 255, 255), &[(0., 0., 20., 20., (0, 0, 0))]);
        let drawing = picture((255, 255, 255), &[]);
        assert_eq!(difference(&reference, &reference, 6, 8, 10).0, 0.);
        let (error, worst) = difference(&reference, &drawing, 6, 8, 10);
        assert_eq!((error, worst.len()), (2.1, 10));
        assert_eq!((&worst[0]["column"], &worst[0]["row"], &worst[0]["error"]), (&json!(0), &json!(0), &json!(100.0)));
        assert_eq!((&worst[0]["reference"], &worst[0]["drawing"], &worst[0]["tone"]), (&json!("#000000"), &json!("#ffffff"), &json!(255.0)));
        let at = samples(&reference, &drawing, &[Point { x: 0.05, y: 0.05 }]);
        assert_eq!((&at[0]["reference"], &at[0]["drawing"]), (&json!("#000000"), &json!("#ffffff")));
    }

    #[test]
    fn colors_are_listed_by_share_and_placed() {
        let reference = picture((255, 255, 255), &[(0., 0., 120., 40., (255, 0, 0)), (60., 80., 60., 40., (0, 0, 255))]);
        let colors = palette(&reference, 3);
        assert_eq!(colors.iter().map(|c| c["color"].as_str().unwrap()).collect::<Vec<_>>(), ["#ffffff", "#ff0000", "#0000ff"]);
        assert_eq!(colors[1]["share"], 25.);
        assert_eq!(palette(&reference, 12).len(), 3);
        let places = regions(&reference, 3);
        let blue = places.iter().find(|row| row["color"] == "#0000ff").unwrap();
        assert!((blue["center"]["x"].as_f64().unwrap() - 0.746).abs() < 0.01, "{blue}");
        assert!((blue["box"]["y"].as_f64().unwrap() - 0.5).abs() < 0.02, "{blue}");
    }

    #[test]
    fn a_ruler_finds_the_edges() {
        let reference = picture((255, 255, 255), &[(30., 0., 60., 160., (0, 0, 0))]);
        let runs = scan(&reference, Point { x: 0., y: 0.5 }, Point { x: 1., y: 0.5 });
        assert_eq!(runs.iter().map(|run| run["color"].as_str().unwrap()).collect::<Vec<_>>(), ["#ffffff", "#000000", "#ffffff"]);
        assert!((runs[1]["from"]["x"].as_f64().unwrap() - 0.25).abs() < 0.01 && (runs[1]["to"]["x"].as_f64().unwrap() - 0.75).abs() < 0.01);
    }
}
