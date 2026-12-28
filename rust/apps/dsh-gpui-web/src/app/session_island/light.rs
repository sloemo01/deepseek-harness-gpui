//! The light that circles the border of the Session panel's button while work
//! runs (rc.5 `glow.ts`): a solid head and a tail that fades out behind it.
//!
//! Each pixel of the ring is painted once, as strong as the light is at its
//! place, so nothing overlaps and nothing jumps from pixel to pixel.

use std::cell::RefCell;
use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{Bounds, Hsla, Instant, Pixels, Window, canvas, fill, point, px, size};

/// Points per second along the border (`GLOW_SPEED_PX_PER_SECOND`).
const SPEED: f32 = 48.0;
/// Shortest and longest lap in seconds (`GLOW_MIN_DURATION_MS`,
/// `GLOW_MAX_DURATION_MS`).
const LAP: (f32, f32) = (3.6, 6.75);
/// Share of the border that the light covers, and the points it covers at
/// least (`GLOW_ARC_SHARE`, `GLOW_MIN_ARC_LENGTH_PX`).
const SHARE: f32 = 0.3;
const LEAST: f32 = 30.0;
/// Share of the light that is its solid head, within these points
/// (`GLOW_HEAD_SHARE`, `GLOW_MIN_HEAD_PX`, `GLOW_MAX_HEAD_PX`).
const HEAD_SHARE: f32 = 0.2;
const HEAD: (f32, f32) = (6.0, 12.0);
/// `GLOW_TAIL_DECAY_EXPONENT`.
const DECAY: f32 = 1.5;
/// `.track { --ring: 1px; opacity: 0.4 }`.
const RING: f32 = 1.0;
const STRENGTH: f32 = 0.4;
/// The curve of the theme's smooth corners, as the renderer draws them.
const SMOOTH: f32 = 2.828_427;

/// The light in `ink` on a border with corners of `radius`, repainted alone:
/// work can run for hours.
pub(super) fn light(ink: Hsla, radius: f32) -> impl IntoElement {
    gpui::live("session-island-light", Duration::from_secs(3600), move |_| {
        canvas(|_, _, _| (), move |bounds, (), window, _| paint(bounds, ink, radius, window)).size_full()
    })
    .filling()
}

fn paint(bounds: Bounds<Pixels>, ink: Hsla, radius: f32, window: &mut Window) {
    thread_local! {
        static LIGHT: RefCell<Option<Light>> = const { RefCell::new(None) };
        static DRAWN: RefCell<Option<Ring>> = const { RefCell::new(None) };
    }
    let track = Track { width: bounds.size.width.into(), height: bounds.size.height.into(), radius };
    let (scale, smooth) = (window.scale_factor(), window.supports_smooth_corners());
    let now = gpui::frame_now();
    let tip = LIGHT.with_borrow_mut(|light| {
        let moved = light.take().map_or(Light { track, tip: 0.0, at: now }, |light| light.moved(track, now));
        light.insert(moved).tip
    });
    DRAWN.with_borrow_mut(|drawn| {
        if !drawn.as_ref().is_some_and(|ring| (ring.track, ring.scale, ring.smooth) == (track, scale, smooth)) {
            *drawn = Some(Ring::new(track, scale, smooth));
        }
        let corner = bounds.origin.map(|at| (f32::from(at) * scale).round());
        for piece in drawn.iter().flat_map(|ring| &ring.pieces) {
            let alpha = piece.cover * strength(tip, piece.at, track.length(), 1.0 / scale);
            if alpha > 0.0 {
                let at = point(corner.x + piece.x as f32, corner.y + piece.y as f32);
                let piece = size(piece.width as f32, piece.height as f32);
                let bounds = Bounds::new(at.map(|at| px(at / scale)), piece.map(|side| px(side / scale)));
                window.paint_quad(fill(bounds, ink.opacity(STRENGTH * alpha)));
            }
        }
    });
}

/// How strong the light with its tip at `tip` is at the place `at` of a border
/// that is `length` points long, from 0 to 1. A pixel, `pixel` points wide, that
/// the tip is in has its share.
fn strength(tip: f32, at: f32, length: f32, pixel: f32) -> f32 {
    let mut behind = (tip - at).rem_euclid(length);
    if behind > length - pixel {
        behind -= length;
    }
    let light = (length * SHARE).max(LEAST);
    let head = (light * HEAD_SHARE).clamp(HEAD.0, HEAD.1);
    let front = (behind / pixel + 0.5).clamp(0.0, 1.0);
    let tail = 1.0 - (behind - head).max(0.0) / (light - head);
    front * tail.max(0.0).powf(DECAY)
}

/// The border of the button, walked clockwise from the left end of the top edge.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Track {
    width: f32,
    height: f32,
    radius: f32,
}

impl Track {
    /// Lengths of the edges, each with the corner after it.
    fn parts(&self) -> [f32; 8] {
        let (top, side) = (self.width - 2.0 * self.radius, self.height - 2.0 * self.radius);
        let corner = FRAC_PI_2 * self.radius;
        [top, corner, side, corner, top, corner, side, corner]
    }

    fn length(&self) -> f32 {
        self.parts().iter().sum()
    }

    /// Where the place `at` of this border is on `other`.
    fn place_on(&self, other: &Self, mut at: f32) -> f32 {
        let mut passed = 0.0;
        for (part, others) in self.parts().into_iter().zip(other.parts()) {
            if at < part {
                return passed + at / part * others;
            }
            at -= part;
            passed += others;
        }
        0.0
    }
}

/// Where the light's tip was at a moment.
struct Light {
    track: Track,
    tip: f32,
    at: Instant,
}

impl Light {
    /// The light at `now`, on a button that may have another size by then.
    fn moved(self, track: Track, now: Instant) -> Self {
        let tip = if self.track == track { self.tip } else { self.track.place_on(&track, self.tip) };
        let length = track.length();
        let lap = (length / SPEED).clamp(LAP.0, LAP.1);
        let laps = now.saturating_duration_since(self.at).as_secs_f32() / lap;
        Self { track, tip: (tip + laps * length).rem_euclid(length), at: now }
    }
}

/// A piece of the ring in pixels of the screen: one along the border, and
/// across an edge as many as the ring is wide.
struct Piece {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    /// Its place on the [`Track`].
    at: f32,
    /// How much of it the ring covers.
    cover: f32,
}

/// The pixels of the ring for one size of the button.
struct Ring {
    track: Track,
    scale: f32,
    smooth: bool,
    pieces: Vec<Piece>,
}

impl Ring {
    fn new(track: Track, scale: f32, smooth: bool) -> Self {
        let Track { width, height, radius } = track;
        let [top, corner, side, ..] = track.parts();
        let (columns, rows) = ((width * scale).round() as i32, (height * scale).round() as i32);
        let wide = (RING * scale).round().max(1.0) as i32;
        let mut pieces = Vec::new();
        for (y, x) in (0..rows).flat_map(|y| (0..columns).map(move |x| (y, x))) {
            let (px, py) = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
            let (right, below) = (px > width / 2.0, py > height / 2.0);
            // From the center of the nearest corner, outwards.
            let out_x = (px - width / 2.0).abs() - width / 2.0 + radius;
            let out_y = (py - height / 2.0).abs() - height / 2.0 + radius;
            let mut piece = Piece { x, y, width: 1, height: 1, at: 0.0, cover: 1.0 };
            if out_x > 0.0 && out_y > 0.0 {
                let from_center = if smooth {
                    radius * ((out_x / radius).powf(SMOOTH) + (out_y / radius).powf(SMOOTH)).powf(1.0 / SMOOTH)
                } else {
                    out_x.hypot(out_y)
                };
                let beyond = (from_center - radius) * scale;
                piece.cover = (0.5 - beyond).clamp(0.0, 1.0) * (0.5 + beyond + RING * scale).clamp(0.0, 1.0);
                piece.at = match (right, below) {
                    (true, false) => top + radius * out_x.atan2(out_y),
                    (true, true) => top + corner + side + radius * out_y.atan2(out_x),
                    (false, true) => 2.0 * (top + corner) + side + radius * out_x.atan2(out_y),
                    (false, false) => 2.0 * (top + corner + side) + corner + radius * out_y.atan2(out_x),
                };
            } else if out_x <= 0.0 && (y == 0 || y == rows - wide) {
                piece.height = wide;
                piece.at = if below { top + 2.0 * corner + side + width - radius - px } else { px - radius };
            } else if out_y <= 0.0 && (x == 0 || x == columns - wide) {
                piece.width = wide;
                piece.at = if right {
                    top + corner + py - radius
                } else {
                    2.0 * top + 3.0 * corner + side + height - radius - py
                };
            } else {
                continue;
            }
            if piece.cover > 0.0 {
                pieces.push(piece);
            }
        }
        Self { track, scale, smooth, pieces }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(width: f32) -> Track {
        Track { width, height: 28.0, radius: 8.0 }
    }

    #[test]
    fn it_keeps_its_place_when_the_button_changes_size() {
        let start = Instant::now();
        let frame = Duration::from_micros(8333);
        let mut light = Light { track: button(94.0), tip: 40.0, at: start };
        // Hours of work, with a width that goes to and fro by half a point.
        light = light.moved(button(94.0), start + Duration::from_secs(3 * 3600));
        for step in 1..2000 {
            let (tip, track) = (light.tip, light.track);
            let at = light.at + frame;
            light = light.moved(button(94.0 + (step % 2) as f32 / 2.0), at);
            let length = light.track.length();
            let moved = (light.tip - track.place_on(&light.track, tip)).rem_euclid(length);
            assert!((moved - SPEED * 0.008_333).abs() < 0.01, "{moved} points in one frame");
            let shifted = (light.tip - tip + length / 2.0).rem_euclid(length) - length / 2.0;
            assert!(shifted.abs() < 2.0, "{shifted} points in one frame");
        }
    }

    #[test]
    fn a_wider_button_has_the_light_on_the_same_edge() {
        let (small, wide) = (button(28.0), button(150.0));
        let [top, corner, side, ..] = small.parts();
        let [wide_top, ..] = wide.parts();
        assert_eq!(small.place_on(&wide, top / 2.0), wide_top / 2.0);
        let right = small.place_on(&wide, top + corner + side / 2.0);
        assert!((right - (wide_top + corner + side / 2.0)).abs() < 1e-3);
        for at in 0..100 {
            let at = at as f32 / 100.0 * small.length();
            assert!((wide.place_on(&small, small.place_on(&wide, at)) - at).abs() < 1e-3);
        }
    }

    /// The light's brightness on every pixel of the ring with the tip at `tip`.
    fn shown(ring: &Ring, tip: f32) -> Vec<f32> {
        let length = ring.track.length();
        ring.pieces.iter().map(|piece| piece.cover * strength(tip, piece.at, length, 1.0 / ring.scale)).collect()
    }

    #[test]
    fn it_moves_without_flicker() {
        for (width, scale, smooth) in [(28.0, 2.0, true), (94.0, 2.0, true), (94.0, 1.0, false), (150.0, 3.0, true)] {
            let ring = Ring::new(button(width), scale, smooth);
            let length = ring.track.length();
            // A frame at 120 Hz moves it by less than half a point.
            let step = SPEED / 120.0;
            let sum = |shown: &[f32]| {
                let weighed = shown.iter().zip(&ring.pieces);
                weighed.map(|(shown, piece)| shown * (piece.width * piece.height) as f32).sum::<f32>()
            };
            let mut last = shown(&ring, 0.0);
            for frame in 1..(length / step) as usize {
                let now = shown(&ring, frame as f32 * step);
                // Behind the front nothing gets brighter, so a pixel lights up once.
                for ((before, after), piece) in last.iter().zip(&now).zip(&ring.pieces) {
                    let behind = (frame as f32 * step - piece.at).rem_euclid(length);
                    if behind > step + 1.0 / scale && behind < length - 1.0 / scale {
                        assert!(after <= before, "{before} then {after}, {behind} points behind the tip");
                    }
                }
                let change = (sum(&now) - sum(&last)).abs() / sum(&last);
                assert!(change < 0.04, "{change} of the light in one frame at {width} points");
                last = now;
            }
        }
    }

    #[test]
    fn every_pixel_of_the_ring_is_painted_once() {
        let ring = Ring::new(button(94.0), 2.0, true);
        let mut seen = std::collections::HashSet::new();
        for piece in &ring.pieces {
            for (x, y) in (0..piece.width).flat_map(|x| (0..piece.height).map(move |y| (x, y))) {
                let at = (piece.x + x, piece.y + y);
                assert!(seen.insert(at), "{at:?} twice");
                assert!((0..188).contains(&at.0) && (0..56).contains(&at.1), "{at:?} is outside");
            }
            assert!((0.0..=ring.track.length()).contains(&piece.at));
        }
        for at in [(94, 0), (94, 1), (94, 54), (94, 55), (0, 28), (1, 28), (186, 28), (187, 28)] {
            assert!(seen.contains(&at), "{at:?} is missing");
        }
    }
}
