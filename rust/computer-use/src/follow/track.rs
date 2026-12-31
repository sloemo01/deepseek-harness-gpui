//! How far the content of a window has moved since a picture of it. Pixels
//! with an edge are compared at four sizes, from coarse to fine, and those
//! that show something else now, such as new ink or a panel, count little.

use std::borrow::Cow;

use super::ink::Point;
use super::{Area, Picture};

/// How much smaller each size is than the last, and how many there are.
const SIZES: usize = 4;
/// Compared pixels of one size, in cells so that every part has some.
const CELLS: usize = 12;
const EACH_CELL: usize = 10;
/// The least change from pixel to pixel that is an edge, at full size and
/// at the smaller ones.
const EDGE: f32 = 8.0;
const FAINT: f32 = 4.0;
/// Compared pixels that can tell a movement.
const FEWEST: usize = 40;
/// The share of them that must show the same.
const ALIKE: f32 = 0.55;
/// A movement below this many pixels is none.
const LEAST: f64 = 0.25;
/// Pictures in a row in which a pixel shows something else until it no longer
/// counts, and the share of pixels left in view at which a new picture is
/// taken.
const COVERED: u8 = 6;
const WORN: f32 = 0.5;
/// The least share of them that must be in view to tell.
const IN_VIEW: f32 = 0.35;

/// A picture at one size. A place is given in its pixels, from its corner.
struct Level<'a> {
    width: usize,
    height: usize,
    data: Cow<'a, [u8]>,
}

impl<'a> Level<'a> {
    fn full(picture: &'a Picture) -> Self {
        Self { width: picture.width, height: picture.height, data: Cow::Borrowed(&picture.data) }
    }

    fn halved(&self) -> Self {
        let (width, height) = (self.width / 2, self.height / 2);
        let mut data = Vec::with_capacity(width * height);
        for y in 0..height {
            let row = |down: usize| &self.data[(y * 2 + down) * self.width..][..width * 2];
            let pairs = row(0).chunks_exact(2).zip(row(1).chunks_exact(2));
            data.extend(pairs.map(|(a, b)| {
                ((u16::from(a[0]) + u16::from(a[1]) + u16::from(b[0]) + u16::from(b[1]) + 2) / 4) as u8
            }));
        }
        Self { width, height, data: Cow::Owned(data) }
    }

    fn at(&self, x: f32, y: f32) -> Option<f32> {
        super::between(&self.data, self.width, self.height, x, y)
    }

    fn pixel(&self, x: usize, y: usize) -> f32 {
        f32::from(self.data[y * self.width + x])
    }
}

fn levels(picture: &Picture) -> Vec<Level<'_>> {
    let mut levels = vec![Level::full(picture)];
    for size in 1..SIZES {
        levels.push(levels[size - 1].halved());
    }
    levels
}

/// A pixel with an edge.
struct Spot {
    x: f32,
    y: f32,
    value: f32,
    slope: (f32, f32),
    /// Pictures in a row in which it showed something else.
    covered: u8,
}

/// The clearest edges in `area` of a level, spread over it.
fn spots(level: &Level, area: &Area, least: f32) -> Vec<Spot> {
    let side = |at: f64, most: usize| (at.max(1.0) as usize).min(most.saturating_sub(2));
    let (left, right) = (side(area.left, level.width), side(area.right, level.width));
    let (top, bottom) = (side(area.top, level.height), side(area.bottom, level.height));
    if right <= left || bottom <= top {
        return Vec::new();
    }
    let mut cells: Vec<Vec<Spot>> = std::iter::repeat_with(Vec::new).take(CELLS * CELLS).collect();
    for y in top.max(1)..=bottom {
        for x in left.max(1)..=right {
            let slope = (
                (level.pixel(x + 1, y) - level.pixel(x - 1, y)) / 2.0,
                (level.pixel(x, y + 1) - level.pixel(x, y - 1)) / 2.0,
            );
            if slope.0.abs().max(slope.1.abs()) < least {
                continue;
            }
            let cell = (y - top) * CELLS / (bottom - top + 1) * CELLS + (x - left) * CELLS / (right - left + 1);
            let (value, at) = (level.pixel(x, y), (x as f32 + 0.5, y as f32 + 0.5));
            cells[cell].push(Spot { x: at.0, y: at.1, value, slope, covered: 0 });
        }
    }
    for cell in &mut cells {
        // Both sides of an edge, from all of its length: one side alone fits
        // best half a pixel away.
        let steepest = cell.iter().map(steep).fold(0.0, f32::max);
        cell.retain(|spot| steep(spot) >= steepest * 0.7);
        let step = (cell.len() as f32 / EACH_CELL as f32).max(1.0);
        let (mut index, mut next) = (0.0, 0.0);
        cell.retain(|_| {
            let keep = index >= next;
            index += 1.0;
            next += if keep { step } else { 0.0 };
            keep
        });
    }
    cells.into_iter().flatten().collect()
}

/// Move `by` to where the spots fit the level best. A difference that is
/// `loose` more than a movement by a pixel makes counts little.
fn fit(level: &Level, spots: &[Spot], mut by: (f32, f32), loose: f32) -> (f32, f32) {
    for _ in 0..12 {
        let (mut xx, mut xy, mut yy, mut x, mut y) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for spot in spots.iter().filter(|spot| spot.covered < COVERED) {
            let Some(now) = level.at(spot.x + by.0, spot.y + by.1) else { continue };
            let off = now - spot.value;
            let (gx, gy) = spot.slope;
            let weight = (1.0 + (off / (loose + gx.abs().max(gy.abs()))).powi(2)).powi(-2);
            xx += weight * gx * gx;
            xy += weight * gx * gy;
            yy += weight * gy * gy;
            x += weight * gx * off;
            y += weight * gy * off;
        }
        // Edges of one direction only say nothing about a movement along them.
        let hold = 0.002 * (xx + yy) + 1e-3;
        let (xx, yy) = (xx + hold, yy + hold);
        let whole = xx * yy - xy * xy;
        let step = (-(yy * x - xy * y) / whole, -(xx * y - xy * x) / whole);
        let long = step.0.hypot(step.1);
        let most = (2.0 / long.max(1e-6)).min(1.0);
        by = (by.0 + step.0 * most, by.1 + step.1 * most);
        if long < 0.01 {
            break;
        }
    }
    by
}

/// How well the spots fit `by`: the share that shows the same, and how much
/// they differ on average, from 0 to 1. The square counts, so that an edge
/// between two pixels fits better there than at either of them. Spots out of
/// view say nothing.
fn compared(level: &Level, spots: &[Spot], by: (f32, f32)) -> (f32, f32) {
    let (mut alike, mut off, mut count, mut all) = (0.0, 0.0, 0.0, 0.0);
    for spot in spots.iter().filter(|spot| spot.covered < COVERED) {
        all += 1.0;
        let Some(differs) = differs(level, spot, by) else { continue };
        alike += f32::from(u8::from(shows(spot, differs)));
        off += (differs / (10.0 + steep(spot))).min(1.0).powi(2);
        count += 1.0;
    }
    if count <= all * IN_VIEW { (0.0, 1.0) } else { (alike / count, off / count) }
}

fn differs(level: &Level, spot: &Spot, by: (f32, f32)) -> Option<f32> {
    Some((level.at(spot.x + by.0, spot.y + by.1)? - spot.value).abs())
}

fn shows(spot: &Spot, differs: f32) -> bool {
    differs <= 10.0 + 0.5 * steep(spot)
}

fn steep(spot: &Spot) -> f32 {
    spot.slope.0.abs().max(spot.slope.1.abs())
}

/// Follows what one area of a window shows.
pub struct Track {
    area: Area,
    spots: Vec<Vec<Spot>>,
    /// How far the content had moved in the picture the spots are from.
    from: Point,
    /// How far it has moved now.
    pub moved: Point,
    /// Whether the last picture could tell.
    pub sure: bool,
}

impl Track {
    /// Follow what `area` shows in `picture`. `None` when too little is there.
    pub fn new(picture: &Picture, area: Area) -> Option<Self> {
        let mut track = Self { area, spots: Vec::new(), from: (0.0, 0.0), moved: (0.0, 0.0), sure: true };
        track.look_at(&levels(picture));
        (track.spots[0].len() >= FEWEST).then_some(track)
    }

    fn look_at(&mut self, levels: &[Level]) {
        self.from = self.moved;
        self.spots = levels
            .iter()
            .enumerate()
            .map(|(size, level)| {
                let scale = f64::from(1u32 << size);
                let at = |side: f64, by: f64| (side + by) / scale;
                let area = Area {
                    left: at(self.area.left, self.moved.0),
                    top: at(self.area.top, self.moved.1),
                    right: at(self.area.right, self.moved.0),
                    bottom: at(self.area.bottom, self.moved.1),
                };
                spots(level, &area, if size == 0 { EDGE } else { FAINT })
            })
            .collect();
    }

    /// Find how far the content has moved in `picture`. `ahead` is how far it
    /// is expected to have moved since the last one.
    pub fn follow(&mut self, picture: &Picture, ahead: Point) {
        let full = Level::full(picture);
        let was = ((self.moved.0 - self.from.0) as f32, (self.moved.1 - self.from.1) as f32);
        let stayed = compared(&full, &self.spots[0], was);
        // Nothing but a few covered pixels changed: it did not move.
        let mut best = (was, stayed);
        let mut all = vec![full];
        if stayed.0 < 0.97 || stayed.1 > 0.01 {
            for size in 1..SIZES {
                all.push(all[size - 1].halved());
            }
            // Loosely first: a hard edge a pixel away pulls little otherwise.
            let near = |by| fit(&all[0], &self.spots[0], fit(&all[0], &self.spots[0], by, 150.0), 24.0);
            let mut tried = vec![near(was)];
            for start in [was, (was.0 + ahead.0 as f32, was.1 + ahead.1 as f32)] {
                let mut by = start;
                for size in (1..SIZES).rev() {
                    let scale = f32::from(1u8 << size);
                    if self.spots[size].len() < FEWEST / 2 {
                        continue;
                    }
                    let at = fit(&all[size], &self.spots[size], (by.0 / scale, by.1 / scale), [24.0, 24.0, 40.0, 60.0][size]);
                    by = (at.0 * scale, at.1 * scale);
                }
                tried.push(near(by));
            }
            for by in tried {
                let found = compared(&all[0], &self.spots[0], by);
                let further = f64::from(by.0 - was.0).hypot(f64::from(by.1 - was.1)) >= LEAST;
                if further && found.0 >= best.1.0 && found.1 < best.1.1 * 0.8 {
                    best = (by, found);
                }
            }
        }
        let (by, (alike, _)) = best;
        self.sure = alike >= ALIKE;
        if !self.sure {
            return;
        }
        self.moved = (self.from.0 + f64::from(by.0), self.from.1 + f64::from(by.1));
        let mut left = 0;
        for spot in self.spots[0].iter_mut().filter(|spot| spot.covered < COVERED) {
            let Some(off) = differs(&all[0], spot, by) else { continue };
            spot.covered = if shows(spot, off) { 0 } else { spot.covered + 1 };
            left += usize::from(spot.covered < COVERED);
        }
        if (left as f32) < self.spots[0].len() as f32 * WORN || left < FEWEST {
            for size in all.len()..SIZES {
                all.push(all[size - 1].halved());
            }
            self.look_at(&all);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const SIZE: (usize, usize) = (640, 420);

    /// A window with a white canvas on grey, moved by `by`, with `ink` on it.
    fn window(by: Point, scale: f64, ink: &dyn Fn(f64, f64) -> bool) -> Picture {
        let mut data = Vec::with_capacity(SIZE.0 * SIZE.1);
        for y in 0..SIZE.1 {
            for x in 0..SIZE.0 {
                // Four samples a pixel, as a real edge between two pixels.
                let light: f64 = (0..4)
                    .map(|part| {
                        let (px, py) = (x as f64 + 0.25 + 0.5 * f64::from(part % 2), y as f64 + 0.25 + 0.5 * f64::from(part / 2));
                        let at = ((px - 80.0 - by.0) / scale, (py - 50.0 - by.1) / scale);
                        let on = (0.0..480.0).contains(&at.0) && (0.0..320.0).contains(&at.1);
                        if !on { 82.0 } else if ink(at.0, at.1) { 25.0 } else { 255.0 }
                    })
                    .sum();
                data.push((light / 4.0).round() as u8);
            }
        }
        Picture { width: SIZE.0, height: SIZE.1, data, shown: Instant::now() }
    }

    fn canvas() -> Area {
        Area { left: 77.0, top: 47.0, right: 563.0, bottom: 373.0 }
    }

    fn ring(x: f64, y: f64) -> bool {
        ((x - 240.0).hypot(y - 160.0) - 80.0).abs() < 3.0
    }

    fn close(moved: Point, to: Point, most: f64) {
        assert!((moved.0 - to.0).hypot(moved.1 - to.1) <= most, "{moved:?} is not {to:?}");
    }

    #[test]
    fn a_canvas_is_followed_by_its_edges_and_what_is_on_it() {
        let blank = |_: f64, _: f64| false;
        for ink in [&blank as &dyn Fn(f64, f64) -> bool, &ring] {
            let mut track = Track::new(&window((0.0, 0.0), 1.0, ink), canvas()).unwrap();
            for to in [(0.5, 0.0), (3.0, -2.0), (14.0, 9.0), (31.0, 24.0), (8.0, -12.5), (0.0, 0.0)] {
                track.follow(&window(to, 1.0, ink), (0.0, 0.0));
                assert!(track.sure);
                close(track.moved, to, 0.3);
            }
        }
    }

    #[test]
    fn new_ink_is_no_movement() {
        let mut track = Track::new(&window((0.0, 0.0), 1.0, &|_, _| false), canvas()).unwrap();
        for long in 1..40 {
            let ink = move |x: f64, y: f64| (y - 100.0 - x * 0.2).abs() < 6.0 && x < f64::from(long) * 12.0;
            track.follow(&window((0.0, 0.0), 1.0, &ink), (0.0, 0.0));
            assert_eq!((track.moved, track.sure), ((0.0, 0.0), true));
        }
    }

    #[test]
    fn a_canvas_that_moves_while_it_is_drawn_on_is_followed() {
        let mut track = Track::new(&window((0.0, 0.0), 1.0, &|_, _| false), canvas()).unwrap();
        for step in 1..60 {
            let by = (f64::from(step) * 0.7, f64::from(step) * -0.4);
            let ink = move |x: f64, y: f64| ring(x, y) && x < 160.0 + f64::from(step) * 3.0;
            track.follow(&window(by, 1.0, &ink), (0.7, -0.4));
            close(track.moved, by, 0.35);
        }
    }

    #[test]
    fn a_zoom_and_another_picture_are_not_a_movement() {
        let mut track = Track::new(&window((0.0, 0.0), 1.0, &ring), canvas()).unwrap();
        track.follow(&window((-40.0, -30.0), 1.4, &ring), (0.0, 0.0));
        assert!(!track.sure);
        close(track.moved, (0.0, 0.0), 0.0);
        // It is back as it was.
        track.follow(&window((0.0, 0.0), 1.0, &ring), (0.0, 0.0));
        assert!(track.sure);
    }

    #[test]
    fn an_area_without_an_edge_cannot_be_followed() {
        let inside = Area { left: 100.0, top: 70.0, right: 500.0, bottom: 300.0 };
        assert!(Track::new(&window((0.0, 0.0), 1.0, &|_, _| false), inside).is_none());
    }
}
