//! What a stroke has left on the canvas, compared with its line: how far
//! beside it new ink lies, and how far the brush trails the pen.

use super::Picture;

pub type Point = (f64, f64);

/// How much a pixel must have changed to be new ink.
const INK: f32 = 18.0;
/// How far to both sides of the line ink is looked for, in pixels.
const REACH: f64 = 30.0;
/// How even the ground under the ink must have been, and how much of the
/// width of a stroke must be ink.
const EVEN: f32 = 30.0;
const FILLED: f64 = 0.7;
/// How far apart along a line the ink is measured.
const APART: f64 = 7.0;
/// The shortest stroke a brush is learned from, and the places with ink on it.
const LONG: f64 = 110.0;
const PLACES: usize = 8;
/// How far off the expected path ink must lie to say something else, and what
/// remains of it when that is right. How much the end of a stroke counts,
/// where a trailing brush stops short.
const OFF: f64 = 1.0;
const EXPLAINED: f64 = 0.6;
const END: f64 = 0.5;

fn apart(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The points of one stroke, in pixels of the window's pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<Point>,
    /// How far along the line each point lies.
    pub along: Vec<f64>,
}

impl Line {
    pub fn new(points: Vec<Point>) -> Self {
        let mut along = vec![0.0];
        for pair in points.windows(2) {
            along.push(along[along.len() - 1] + apart(pair[0], pair[1]));
        }
        Self { points, along }
    }

    pub fn long(&self) -> f64 {
        self.along[self.along.len() - 1]
    }

    /// The place `along` the line, or straight on after its end.
    pub fn at(&self, along: f64) -> Point {
        let next = self.along.partition_point(|at| *at <= along).clamp(1, self.points.len().max(2) - 1);
        let (Some(a), Some(b)) = (self.points.get(next - 1), self.points.get(next)) else {
            return self.points[0];
        };
        let share = (along - self.along[next - 1]) / (self.along[next] - self.along[next - 1]).max(1e-9);
        (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share)
    }

    /// The direction to the side of the line, one pixel long.
    pub fn side(&self, along: f64) -> Point {
        let (a, b) = (self.at((along - 6.0).max(0.0)), self.at((along + 6.0).min(self.long())));
        let long = apart(a, b).max(1e-9);
        ((a.1 - b.1) / long, (b.0 - a.0) / long)
    }
}

/// A picture and how far the canvas had moved in it.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub picture: &'a Picture,
    pub moved: Point,
}

impl View<'_> {
    fn at(&self, (x, y): Point) -> Option<f32> {
        let (x, y) = ((x + self.moved.0) as f32, (y + self.moved.1) as f32);
        super::between(&self.picture.data, self.picture.width, self.picture.height, x, y)
    }
}

/// How far to the side of `line` the middle of the new ink lies at `along`,
/// and how wide it is. `None` when there is none, or when what is there
/// cannot be told apart from other ink.
pub fn beside(before: View, now: View, line: &Line, along: f64) -> Option<(f64, f64)> {
    let (middle, side) = (line.at(along), line.side(along));
    let (mut sum, mut weighted) = (0.0, 0.0);
    let (mut first, mut last, mut wide) = (f64::NAN, f64::NAN, 0.0);
    let (mut darkest, mut lightest) = (f32::MAX, f32::MIN);
    let steps = REACH as i32;
    for step in -steps..=steps {
        let step = f64::from(step);
        let at = (middle.0 + side.0 * step, middle.1 + side.1 * step);
        let was = before.at(at)?;
        let ink = (now.at(at)? - was).abs() - INK;
        if ink <= 0.0 {
            continue;
        }
        if step.abs() > REACH - 2.0 {
            return None;
        }
        if first.is_nan() {
            first = step;
        }
        last = step;
        wide += 1.0;
        (darkest, lightest) = (darkest.min(was), lightest.max(was));
        sum += f64::from(ink);
        weighted += f64::from(ink) * step;
    }
    let one = wide >= FILLED * (last - first + 1.0) && lightest - darkest <= EVEN;
    (sum > 25.0 && one).then(|| (weighted / sum, wide))
}

/// The share of the way to the pen that the brush goes at each point, 1 when
/// it follows at once, from a stroke along `line` whose points were `sent`.
/// The pen led for a brush with `share`: such a stroke only tells whether the
/// brush trails at all. `None` when the stroke cannot tell.
pub fn trail(before: View, now: View, line: &Line, sent: &[Point], share: f64) -> Option<f64> {
    if line.long() < LONG || sent.len() < PLACES {
        return None;
    }
    let count = (line.long() / APART) as usize;
    let mut reached = (0.0, 0.0);
    let ink: Vec<Point> = (1..count)
        .filter_map(|index| {
            let along = index as f64 * APART;
            let (at, side) = (line.at(along), line.side(along));
            let (by, wide) = beside(before, now, line, along)?;
            reached = (along, wide);
            Some((at.0 + side.0 * by, at.1 + side.1 * by))
        })
        .collect();
    if ink.len() < PLACES || ink.len() * 2 < count {
        return None;
    }
    // A round brush leaves ink half its width past the point it stops at.
    let (mut last, wide) = reached;
    while last < reached.0 + APART + wide && beside(before, now, line, last + 1.0).is_some() {
        last += 1.0;
    }
    let stopped = line.at((last + 0.5 - wide / 2.0).max(0.0));
    let end = |path: &[Point]| END * apart(path[path.len() - 1], stopped);
    let miss = |share: f64| {
        let path = followed(sent, share);
        ink.iter().map(|at| from_path(*at, &path)).sum::<f64>() / ink.len() as f64 + end(&path)
    };
    let expected = miss(share);
    if expected < OFF {
        return Some(share);
    }
    let shares = if share < 1.0 { 50..=50 } else { 5..=50 }.map(|step| f64::from(step) * 0.02);
    let (least, other) = shares.map(|share| (miss(share), share)).min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(if least < expected * EXPLAINED { other } else { share })
}

/// The path of a brush that goes `share` of the way to each point.
fn followed(sent: &[Point], share: f64) -> Vec<Point> {
    let mut at = sent[0];
    sent.iter()
        .map(|to| {
            at = (at.0 + (to.0 - at.0) * share, at.1 + (to.1 - at.1) * share);
            at
        })
        .collect()
}

fn from_path(at: Point, path: &[Point]) -> f64 {
    let part = |pair: &[Point]| {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let share = ((at.0 - a.0) * dx + (at.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-9);
        let share = share.clamp(0.0, 1.0);
        apart(at, (a.0 + dx * share, a.1 + dy * share))
    };
    path.windows(2).map(part).fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
pub mod tests {
    use super::super::Area;
    use super::*;
    use std::time::Instant;

    /// A white picture with a round brush of `wide` pixels drawn along `path`.
    pub fn drawn(size: (usize, usize), path: &[Point], wide: f64) -> Picture {
        let mut data = vec![255u8; size.0 * size.1];
        let near = Area::around(path.iter().copied()).unwrap_or(Area { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 });
        for y in 0..size.1 {
            for x in 0..size.0 {
                let at = (x as f64 + 0.5, y as f64 + 0.5);
                if path.len() < 2 || !near.grown(wide + 2.0).has(at) {
                    continue;
                }
                let cover = (wide / 2.0 + 0.5 - from_path(at, path)).clamp(0.0, 1.0);
                data[y * size.0 + x] = (255.0 - 230.0 * cover) as u8;
            }
        }
        Picture { width: size.0, height: size.1, data, shown: Instant::now() }
    }

    fn arc() -> Vec<Point> {
        (0..60).map(|step| f64::from(step) / 59.0 * 3.0).map(|turn| (200.0 - 120.0 * turn.cos(), 180.0 - 120.0 * turn.sin())).collect()
    }

    fn view(picture: &Picture) -> View<'_> {
        View { picture, moved: (0.0, 0.0) }
    }

    const SIZE: (usize, usize) = (400, 260);

    #[test]
    fn ink_beside_a_line_is_measured_also_on_a_canvas_that_moved() {
        let line = Line::new(vec![(60.0, 100.0), (340.0, 100.0)]);
        let empty = drawn(SIZE, &[], 6.0);
        let ink = drawn(SIZE, &[(60.0, 104.0), (200.0, 104.0)], 6.0);
        let (off, wide) = beside(view(&empty), view(&ink), &line, 80.0).unwrap();
        assert!((off - 4.0).abs() < 0.3 && (wide - 6.0).abs() <= 1.0, "{off} {wide}");
        let moved = View { picture: &ink, moved: (5.0, 3.0) };
        assert!((beside(view(&empty), moved, &line, 80.0).unwrap().0 - 1.0).abs() < 0.3);
        // The stroke has not come here.
        assert_eq!(beside(view(&empty), view(&ink), &line, 200.0), None);
    }

    #[test]
    fn ink_that_is_wider_than_the_look_or_double_is_left_out() {
        let line = Line::new(vec![(60.0, 100.0), (340.0, 100.0)]);
        let empty = drawn(SIZE, &[], 6.0);
        let wide = drawn(SIZE, &[(60.0, 100.0), (340.0, 100.0)], 80.0);
        assert_eq!(beside(view(&empty), view(&wide), &line, 100.0), None);
        let two = drawn(SIZE, &[(60.0, 88.0), (340.0, 88.0), (340.0, 112.0), (60.0, 112.0)], 6.0);
        assert_eq!(beside(view(&empty), view(&two), &line, 100.0), None);
    }

    #[test]
    fn a_trailing_brush_is_told_from_one_that_follows_at_once() {
        let (line, sent) = (Line::new(arc()), arc());
        let empty = drawn(SIZE, &[], 5.0);
        for share in [0.3, 0.45, 0.7] {
            let ink = drawn(SIZE, &followed(&sent, share), 5.0);
            let learned = trail(view(&empty), view(&ink), &line, &sent, 1.0).unwrap();
            assert!((learned - share).abs() < 0.12, "{learned} is not {share}");
            // It is kept when it was expected.
            assert_eq!(trail(view(&empty), view(&ink), &line, &sent, share), Some(share));
        }
        let ink = drawn(SIZE, &sent, 5.0);
        assert_eq!(trail(view(&empty), view(&ink), &line, &sent, 1.0), Some(1.0));
        // Another brush than before.
        assert_eq!(trail(view(&empty), view(&ink), &line, &sent, 0.3), Some(1.0));
    }

    #[test]
    fn ink_that_no_trailing_brush_leaves_teaches_nothing() {
        let (line, sent) = (Line::new(arc()), arc());
        let empty = drawn(SIZE, &[], 5.0);
        let aside: Vec<Point> = sent.iter().map(|(x, y)| (x + 9.0, y - 7.0)).collect();
        let ink = drawn(SIZE, &aside, 5.0);
        assert_eq!(trail(view(&empty), view(&ink), &line, &sent, 1.0), Some(1.0));
        assert_eq!(trail(view(&empty), view(&empty), &line, &sent, 1.0), None);
    }
}
