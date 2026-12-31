//! A sharp picture of a part of a window, with rulers along two sides and
//! the colours at chosen places. The usual picture of a window is made
//! smaller for the model; this one keeps the screen's own pixels.

use dsh_prelude::serde_json::Value;
use image::imageops::{self, FilterType};
use image::{Rgb, RgbImage};

use super::path::Point;
use crate::marks;

/// The longest side of the picture without its rulers.
const LONGEST: u32 = 1400;
/// A part smaller than this is enlarged, at most so many times.
const SMALL: u32 = 700;
const MOST_TIMES: u32 = 8;
/// The width of a ruler, and the least distance of two of its numbers.
const RULER: u32 = 34;
const APART: f64 = 90.0;
const BACK: Rgb<u8> = Rgb([32, 32, 36]);
const INK: Rgb<u8> = Rgb([235, 235, 235]);
const TICK: Rgb<u8> = Rgb([150, 150, 158]);

/// A part of a window: left, top, width and height in some units.
pub type Area = [f64; 4];

/// Read `[x, y, width, height]`.
///
/// # Errors
/// Anything else, or a side that is not positive.
pub fn area(value: &Value) -> Result<Area, String> {
    let sides: Option<Vec<f64>> = value
        .as_array()
        .map(|sides| sides.iter().filter_map(Value::as_f64).collect());
    sides
        .and_then(|sides| Area::try_from(sides).ok())
        .filter(|area| area[2] > 0.0 && area[3] > 0.0)
        .ok_or_else(|| "area is [x, y, width, height]".into())
}

/// Lay out `part`, a sharp picture of `area`, with rulers in the units of
/// `area` above it and at its left.
pub fn ruled(part: &RgbImage, area: Area) -> RgbImage {
    let long = part.width().max(part.height()).max(1);
    let sized = if long > LONGEST {
        let share = f64::from(LONGEST) / f64::from(long);
        let side = |side: u32| ((f64::from(side) * share).round() as u32).max(1);
        imageops::resize(
            part,
            side(part.width()),
            side(part.height()),
            FilterType::Lanczos3,
        )
    } else if long * 2 <= SMALL {
        let times = (SMALL / long).min(MOST_TIMES);
        // Each pixel stays a square, so its colour can be read.
        imageops::resize(
            part,
            part.width() * times,
            part.height() * times,
            FilterType::Nearest,
        )
    } else {
        part.clone()
    };
    let mut out = RgbImage::from_pixel(sized.width() + RULER, sized.height() + RULER, BACK);
    imageops::replace(&mut out, &sized, i64::from(RULER), i64::from(RULER));
    let across = f64::from(sized.width()) / area[2];
    let down = f64::from(sized.height()) / area[3];
    for (value, major) in ticks(area[0], area[2], step(across)) {
        let x = i64::from(RULER) + ((value - area[0]) * across).round() as i64;
        let long = if major { 9 } else { 4 };
        marks::fill(&mut out, x, i64::from(RULER) - long, 1, long, TICK);
        if major {
            let wide = marks::number_width(value);
            let left = (x - wide / 2).clamp(1, i64::from(out.width()) - wide - 1);
            marks::number(&mut out, value, left, 8, INK);
        }
    }
    for (value, major) in ticks(area[1], area[3], step(down)) {
        let y = i64::from(RULER) + ((value - area[1]) * down).round() as i64;
        let long = if major { 7 } else { 4 };
        marks::fill(&mut out, i64::from(RULER) - long, y, long, 1, TICK);
        if major {
            let wide = marks::number_width(value);
            let top = (y - 5).clamp(i64::from(RULER) + 1, i64::from(out.height()) - 11);
            marks::number(
                &mut out,
                value,
                (i64::from(RULER) - 2 - wide).max(0),
                top,
                INK,
            );
        }
    }
    out
}

/// The distance of two numbers on a ruler with `scale` pixels per unit.
fn step(scale: f64) -> f64 {
    let least = APART / scale;
    let power = 10.0_f64.powf(least.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|times| times * power)
        .find(|step| *step >= least)
        .unwrap_or(10.0 * power)
        .max(1.0)
}

/// The marks of a ruler from `start` over `long` units, and whether each
/// has a number: every `step`, with four marks between.
fn ticks(start: f64, long: f64, step: f64) -> Vec<(f64, bool)> {
    let small = step / 5.0;
    let first = (start / small).ceil() as i64;
    let last = ((start + long) / small).floor() as i64;
    (first..=last)
        .map(|index| (index as f64 * small, index % 5 == 0))
        .collect()
}

/// The colour around `at` in `part`, a picture of `area`, as the average of
/// nine pixels. `None` outside it.
pub fn color(part: &RgbImage, area: Area, at: Point) -> Option<[u8; 3]> {
    let x = (at.0 - area[0]) / area[2] * f64::from(part.width());
    let y = (at.1 - area[1]) / area[3] * f64::from(part.height());
    if !(0.0..f64::from(part.width())).contains(&x) || !(0.0..f64::from(part.height())).contains(&y)
    {
        return None;
    }
    let (x, y) = (x as u32, y as u32);
    let (mut sum, mut count) = ([0_u32; 3], 0);
    for py in y.saturating_sub(1)..=(y + 1).min(part.height() - 1) {
        for px in x.saturating_sub(1)..=(x + 1).min(part.width() - 1) {
            sum.iter_mut()
                .zip(part.get_pixel(px, py).0)
                .for_each(|(sum, value)| *sum += u32::from(value));
            count += 1;
        }
    }
    Some(sum.map(|sum| ((sum + count / 2) / count) as u8))
}

/// The middles of the four sides of the box that a straight stroke spans.
/// With a shape tool the stroke is a drag, and the outline of a rectangle, an
/// ellipse or a diamond goes through all four but not along the stroke.
fn sides(points: &[Point]) -> Option<[Point; 4]> {
    /// How far a point may be from the line, and the least box.
    const OFF: f64 = 2.0;
    const LEAST: f64 = 10.0;
    let (first, last) = (points.first()?, points.last()?);
    let (across, down) = (last.0 - first.0, last.1 - first.1);
    if across.abs() < LEAST || down.abs() < LEAST {
        return None;
    }
    let long = across.hypot(down);
    let straight = points
        .iter()
        .all(|at| ((at.0 - first.0) * down - (at.1 - first.1) * across).abs() <= OFF * long);
    let middle = (first.0 + across / 2.0, first.1 + down / 2.0);
    straight.then_some([
        (middle.0, first.1),
        (middle.0, last.1),
        (first.0, middle.1),
        (last.0, middle.1),
    ])
}

/// Which of `strokes`, in pixels of the picture, changed what the picture
/// `after` shows along them, or where the outline of a shape between their
/// ends goes, against `before`. `None` when the pictures cannot be compared.
pub fn marked(before: &RgbImage, after: &RgbImage, strokes: &[&[Point]]) -> Option<Vec<bool>> {
    /// Pixels around a point that count to it.
    const AROUND: i64 = 3;
    /// How much a pixel must differ, past the noise of two JPEGs.
    const FAR: i32 = 18;
    if before.dimensions() != after.dimensions() {
        return None;
    }
    let size = (i64::from(before.width()), i64::from(before.height()));
    let changed = |x: i64, y: i64| {
        if !(0..size.0).contains(&x) || !(0..size.1).contains(&y) {
            return false;
        }
        let (a, b) = (
            before.get_pixel(x as u32, y as u32),
            after.get_pixel(x as u32, y as u32),
        );
        a.0.iter()
            .zip(b.0)
            .map(|(a, b)| (i32::from(*a) - i32::from(b)).abs())
            .sum::<i32>()
            > FAR
    };
    let touched = |at: &Point| {
        let (x, y) = (at.0 as i64, at.1 as i64);
        let near = (-AROUND..=AROUND).flat_map(|dy| (-AROUND..=AROUND).map(move |dx| (dx, dy)));
        near.filter(|(dx, dy)| changed(x + dx, y + dy)).count() >= 3
    };
    Some(
        strokes
            .iter()
            .map(|points| {
                points.iter().filter(|at| touched(at)).count() * 8 >= points.len().max(1)
                    || sides(points)
                        .is_some_and(|sides| sides.iter().filter(|at| touched(at)).count() >= 3)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use dsh_prelude::serde_json::json;

    use super::*;

    #[test]
    fn rulers_name_places_in_the_units_of_the_area() {
        assert_eq!(step(1.0), 100.0);
        assert_eq!(step(0.25), 500.0);
        assert_eq!(step(8.0), 20.0);
        let marks = ticks(130.0, 200.0, 100.0);
        assert_eq!(
            marks
                .iter()
                .filter(|(_, major)| *major)
                .map(|(at, _)| *at)
                .collect::<Vec<_>>(),
            [200.0, 300.0]
        );
        assert_eq!(marks[0], (140.0, false));
    }

    #[test]
    fn a_small_part_is_enlarged_and_a_large_one_fitted() {
        let small = ruled(
            &RgbImage::from_pixel(100, 50, Rgb([10, 200, 30])),
            [40.0, 60.0, 100.0, 50.0],
        );
        assert_eq!(small.dimensions(), (700 + RULER, 350 + RULER));
        assert_eq!(small.get_pixel(RULER, RULER), &Rgb([10, 200, 30]));
        let large = ruled(&RgbImage::new(2800, 1400), [0.0, 0.0, 2800.0, 1400.0]);
        assert_eq!(large.dimensions(), (LONGEST + RULER, LONGEST / 2 + RULER));
        // Something is written on both rulers.
        let inked = |x: std::ops::Range<u32>, y: std::ops::Range<u32>| {
            y.flat_map(|y| x.clone().map(move |x| (x, y)))
                .filter(|(x, y)| large.get_pixel(*x, *y) == &INK)
                .count()
        };
        assert!(
            inked(RULER..large.width(), 0..RULER) > 50
                && inked(0..RULER, RULER..large.height()) > 30
        );
    }

    #[test]
    fn a_colour_is_read_at_a_place_of_the_area() {
        let part = RgbImage::from_fn(200, 100, |x, _| {
            if x < 100 {
                Rgb([250, 10, 20])
            } else {
                Rgb([0, 90, 255])
            }
        });
        let place = [1000.0, 500.0, 400.0, 200.0];
        assert_eq!(color(&part, place, (1100.0, 600.0)), Some([250, 10, 20]));
        assert_eq!(color(&part, place, (1399.0, 699.0)), Some([0, 90, 255]));
        assert_eq!(color(&part, place, (999.0, 600.0)), None);
        assert_eq!(area(&json!([1, 2, 3, 4])), Ok([1.0, 2.0, 3.0, 4.0]));
        for wrong in [
            json!([1, 2, 3]),
            json!([1, 2, 0, 4]),
            json!("all"),
            json!([1, 2, 3, "4"]),
        ] {
            assert!(area(&wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_stroke_without_a_mark_is_told_from_one_with() {
        let before = RgbImage::from_pixel(300, 200, Rgb([255; 3]));
        let mut after = before.clone();
        marks::fill(&mut after, 20, 48, 200, 4, Rgb([90, 20, 20]));
        let line = |y: f64| {
            (0..40)
                .map(|step| (20.0 + f64::from(step) * 5.0, y))
                .collect::<Vec<Point>>()
        };
        let (drawn, not) = (line(50.0), line(120.0));
        assert_eq!(
            marked(&before, &after, &[&drawn, &not]),
            Some(vec![true, false])
        );
        assert_eq!(marked(&before, &RgbImage::new(10, 10), &[&drawn]), None);
    }

    #[test]
    fn the_outline_of_a_shape_is_the_mark_of_its_drag() {
        let before = RgbImage::from_pixel(300, 200, Rgb([255; 3]));
        let mut after = before.clone();
        // A rectangle from (40, 30) to (240, 150).
        for (x, y, w, h) in [
            (40, 30, 200, 2),
            (40, 149, 200, 2),
            (40, 30, 2, 120),
            (239, 30, 2, 120),
        ] {
            marks::fill(&mut after, x, y, w, h, Rgb([20, 20, 90]));
        }
        let drag = |to: Point| {
            (0..=40)
                .map(|step| f64::from(step) / 40.0)
                .map(|part| (40.0 + (to.0 - 40.0) * part, 30.0 + (to.1 - 30.0) * part))
                .collect::<Vec<Point>>()
        };
        let (shape, elsewhere) = (drag((240.0, 150.0)), drag((150.0, 190.0)));
        assert_eq!(
            marked(&before, &after, &[&shape, &elsewhere]),
            Some(vec![true, false])
        );
    }
}
