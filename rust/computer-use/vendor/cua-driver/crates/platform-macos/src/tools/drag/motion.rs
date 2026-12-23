// SPDX-License-Identifier: MIT
//! Pure, bounded motion estimator. No window APIs or input generation here.

pub(super) type Point = (f64, f64);
const R: i32 = 10;
const SIDE: usize = (R * 2 + 1) as usize;
const AREA: usize = SIDE * SIDE;
pub(super) const HALF: i32 = 34;
pub(super) const CROP: usize = (2 * HALF + 1) as usize;
pub(super) const MAX_SAMPLES: u8 = 5;

/// A borrowed RGBA image. Sample at one pixel per logical point even on Retina.
pub(super) struct Pixels<'a> {
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub scale: usize,
}

impl Pixels<'_> {
    fn value(&self, x: i32, y: i32) -> Option<u8> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = (y * self.width + x) * 4;
        let p = self.data.get(offset..offset + 4)?;
        (p[3] >= 245)
            .then(|| ((u16::from(p[0]) * 3 + u16::from(p[1]) * 4 + u16::from(p[2])) / 8) as u8)
    }
}

#[derive(Clone)]
pub(super) struct Template {
    tile: [u8; AREA],
    /// Unit vector along the actual path, including reverse and diagonal moves.
    direction: Point,
    pub length: f64,
    first_sample: f64,
}

impl Template {
    pub fn new(
        image: Pixels<'_>,
        start: Point,
        end: Point,
        duration: u64,
        steps: usize,
    ) -> Option<Self> {
        if duration < 360
            || steps < 8
            || !matches!(image.scale, 1 | 2)
            || image.width.saturating_mul(image.height) > 8_500_000
            || !(0.0..image.width as f64).contains(&start.0)
            || !(0.0..image.height as f64).contains(&start.1)
        {
            return None;
        }
        let scale = image.scale as f64;
        let dx = (end.0 - start.0) / scale;
        let dy = (end.1 - start.1) / scale;
        let length = dx.hypot(dy);
        // Too fast to distinguish rendering latency from lost tracking.
        if !length.is_finite() || length < 28.0 || length > duration as f64 * 0.85 {
            return None;
        }
        let mut tile = [0; AREA];
        let mut sum = 0i64;
        let mut square = 0i64;
        let mut edges = [0; 2];
        for (i, v) in tile.iter_mut().enumerate() {
            let x = start.0.round() as i32 + (i % SIDE) as i32 * image.scale as i32
                - R * image.scale as i32;
            let y = start.1.round() as i32 + (i / SIDE) as i32 * image.scale as i32
                - R * image.scale as i32;
            *v = image.value(x, y)?;
            sum += i64::from(*v);
            square += i64::from(*v).pow(2);
            if i % SIDE > 0 && v.abs_diff(image.value(x - image.scale as i32, y)?) > 15 {
                edges[0] += 1;
            }
            if i >= SIDE && v.abs_diff(image.value(x, y - image.scale as i32)?) > 15 {
                edges[1] += 1;
            }
        }
        // Reject flat surfaces and isolated ruler/track edges (aperture problem).
        if square * AREA as i64 - sum * sum < (16 * AREA as i64).pow(2)
            || edges.iter().any(|n| *n < 10)
        {
            return None;
        }
        Some(Self {
            tile,
            direction: (dx / length, dy / length),
            length,
            first_sample: (length * 2.0 / steps as f64).max(10.0),
        })
    }

    /// Start after at least two steps (allow the first repaint); never
    /// launch a new capture in the release phase or queue adjacent reads.
    pub fn due(&self, count: u8, expected: f64, previous: Option<(u128, f64)>) -> bool {
        count < MAX_SAMPLES
            && expected >= self.first_sample
            && expected < self.length * 0.84
            && !previous.is_some_and(|(age, distance)| age < 80 || expected - distance < 6.)
    }

    /// Match a single small crop centered on the last dispatched step. A thumb
    /// should translate along the path, not jump to a neighboring control. Keep
    /// the original template throughout: there is no drift/reacquisition.
    pub fn locate(&self, image: Pixels<'_>, expected: f64) -> Option<f64> {
        if !matches!(image.scale, 1 | 2)
            || image.width != CROP * image.scale
            || image.height != image.width
        {
            return None;
        }
        let mut gray = [0u8; CROP * CROP];
        for (i, value) in gray.iter_mut().enumerate() {
            *value = image.value(
                ((i % CROP) * image.scale) as i32,
                ((i / CROP) * image.scale) as i32,
            )?;
        }
        let mut costs = [u32::MAX; 35];
        for (i, cost) in costs.iter_mut().enumerate() {
            let offset = i as i32 - 20;
            let x = HALF - R + (offset as f64 * self.direction.0).round() as i32;
            let y = HALF - R + (offset as f64 * self.direction.1).round() as i32;
            let mut error = 0u32;
            for row in 0..SIDE {
                let a = (y as usize + row) * CROP + x as usize;
                for (u, v) in gray[a..a + SIDE].iter().zip(&self.tile[row * SIDE..]) {
                    error += u32::from(u.abs_diff(*v));
                }
            }
            *cost = error;
        }
        let (index, &best) = costs.iter().enumerate().min_by_key(|(_, cost)| **cost)?;
        let actual = expected + index as f64 - 20.0;
        let ambiguous = costs
            .iter()
            .enumerate()
            .any(|(i, cost)| i.abs_diff(index) >= 4 && *cost <= best + 4 * AREA as u32);
        // Edge-of-search, static, off-path or repeated matches are not evidence.
        if best > 12 * AREA as u32
            || index == 0
            || index == costs.len() - 1
            || ambiguous
            || actual < 5.0
            || actual > self.length + 1.0
        {
            None
        } else {
            Some(actual)
        }
    }
}

/// A positive correction buys the app at most one extra display tick. A
/// stationary or ambiguous match stops tracking, never moves the pointer.
#[derive(Default, Debug, Clone, Copy)]
pub(super) struct Pace {
    pub matches: u8,
    pub extra_ms: u64,
    last: f64,
}

impl Pace {
    pub fn observe(&mut self, expected: f64, actual: Option<f64>, age_ms: u128) -> Option<u64> {
        let actual = actual?;
        if age_ms > 85 || actual <= self.last + 2.0 {
            return None;
        }
        self.last = actual;
        self.matches += 1;
        let delay = if expected - actual >= 5.0 {
            (40 - self.extra_ms).min(12)
        } else {
            0
        };
        self.extra_ms += delay;
        Some(delay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pixels(data: &[u8], scale: usize) -> Pixels<'_> {
        Pixels {
            data,
            width: CROP * scale,
            height: CROP * scale,
            scale,
        }
    }
    fn thumb(scale: usize, points: &[(i32, i32)]) -> Vec<u8> {
        let mut data = vec![255; (CROP * scale).pow(2) * 4];
        for (i, p) in data.chunks_exact_mut(4).enumerate() {
            let x = (i % (CROP * scale) / scale) as i32 - HALF;
            let y = (i / (CROP * scale) / scale) as i32 - HALF;
            if points
                .iter()
                .any(|(dx, dy)| (x - dx).pow(2) + (y - dy).pow(2) <= 36)
            {
                p[..3].fill(22);
            }
        }
        data
    }
    fn template(scale: usize, delta: Point) -> Template {
        let center = HALF as f64 * scale as f64;
        Template::new(
            pixels(&thumb(scale, &[(0, 0)]), scale),
            (center, center),
            (
                center + delta.0 * scale as f64,
                center + delta.1 * scale as f64,
            ),
            500,
            20,
        )
        .unwrap()
    }
    #[test]
    fn horizontal_vertical_reverse_and_diagonal_thumbs() {
        for (delta, offset) in [
            ((60., 0.), (-8, 0)),
            ((0., 60.), (0, -8)),
            ((-60., 0.), (8, 0)),
            ((36., 48.), (-5, -6)),
        ] {
            for scale in [1, 2] {
                let t = template(scale, delta);
                let distance = t
                    .locate(pixels(&thumb(scale, &[offset]), scale), 28.)
                    .unwrap();
                assert!((distance - 20.).abs() <= 1.);
            }
        }
    }
    #[test]
    fn rejects_duplicate_static_obscured_and_off_track_controls() {
        let t = template(1, (70., 0.));
        for (controls, expected) in [
            (vec![(-12, 0), (10, 0)], 32.),
            (vec![(-10, 0)], 10.),
            (vec![], 25.),
            (vec![(0, 8)], 25.),
        ] {
            assert_eq!(t.locate(pixels(&thumb(1, &controls), 1), expected), None);
        }
    }
    #[test]
    fn no_tracking_for_short_fast_flat_or_malformed_inputs() {
        let start = (34., 34.);
        for (duration, steps, end) in [
            (350, 20, 65.),
            (500, 3, 65.),
            (500, 20, 44.),
            (500, 20, 600.),
        ] {
            assert!(Template::new(
                pixels(&thumb(1, &[(0, 0)]), 1),
                start,
                (end, 34.),
                duration,
                steps
            )
            .is_none());
        }
        for data in [thumb(1, &[]), vec![0; 9]] {
            assert!(Template::new(pixels(&data, 1), start, (65., 34.), 500, 20).is_none());
        }
    }
    #[test]
    fn captures_stop_before_release_and_under_throttling_or_no_progress() {
        let t = template(1, (120., 0.));
        assert!(!t.due(0, 6., None));
        assert!(t.due(0, 12., None));
        assert!(!t.due(1, 32., Some((79, 12.))));
        assert!(!t.due(1, 17., Some((90, 12.))));
        assert!(t.due(1, 32., Some((80, 12.))));
        assert!(!t.due(MAX_SAMPLES, 48., Some((120, 32.))));
        assert!(!t.due(3, 104., Some((120, 48.))));
    }
    #[test]
    fn feedback_is_bounded_forward_only_and_fresh() {
        let mut pace = Pace::default();
        assert_eq!(pace.observe(12., Some(12.), 5), Some(0));
        for i in 1..=MAX_SAMPLES {
            let p = f64::from(i) * 20.;
            pace.observe(p + 8., Some(p), 12).unwrap();
        }
        assert_eq!(pace.extra_ms, 40);
        assert_eq!(pace.observe(109., Some(100.), 12), None);
        assert_eq!(pace.observe(119., Some(110.), 86), None);
        assert_eq!(pace.observe(129., None, 12), None);
    }
}
