//! How a hand moves along a line: it starts and ends slowly, slows down in
//! bends, and presses as the stroke says. A window reads the pointer once per
//! screen refresh, so a line is sent as one point for each [`STEP`].

use std::time::Duration;

use super::path::{Point, distance};

/// The time between two points of a stroke.
pub const STEP: Duration = Duration::from_millis(8);
/// Points of the shortest stroke that moves, so its pressure can change.
const FEWEST: usize = 5;
/// How far the straight line between two points may leave the curve, in
/// pixels of the picture.
const CHORD: f64 = 0.35;
/// Pixels over which the hand gets up to speed, and slows down again.
const RAMP: f64 = 30.0;
/// The share of its speed that a hand has at the ends of a stroke.
const ENDS: f64 = 0.35;
/// Pixels over which the pen comes down and lifts under an even pressure, and
/// the share of a short stroke that may take.
const TOUCH: f64 = 14.0;
const TOUCH_SHARE: f64 = 0.25;

/// How fast the hand moves at most, in pixels of the picture per second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Speed {
    Slow,
    Normal,
    Fast,
}

impl Speed {
    fn pixels(self) -> f64 {
        match self {
            Self::Slow => 450.0,
            Self::Normal => 1400.0,
            Self::Fast => 3200.0,
        }
    }
}

/// One point the pen is sent to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub at: Point,
    /// How far along the stroke it is, from 0 to 1.
    pub along: f64,
}

/// The points of a stroke along `line`, in pixels of the picture. A line
/// without length gives one point.
pub fn trace(line: &[Point], speed: Speed) -> Vec<Sample> {
    let Some(first) = line.first() else {
        return Vec::new();
    };
    let mut lengths = vec![0.0];
    for pair in line.windows(2) {
        lengths.push(lengths[lengths.len() - 1] + distance(pair[0], pair[1]));
    }
    let whole = lengths[lengths.len() - 1];
    if whole < 0.5 {
        return vec![Sample {
            at: *first,
            along: 0.0,
        }];
    }
    let bends = bends(line, &lengths);
    let most = speed.pixels() * STEP.as_secs_f64();
    let ramp = RAMP.min(whole / 3.0);
    let mut stops = vec![0.0];
    let mut at = 0.0;
    while at < whole {
        let end = (at.min(whole - at) / ramp).min(1.0);
        let pace = most * (ENDS + (1.0 - ENDS) * end);
        // The bend that comes within this step counts already.
        let radius = tightest(&bends, &lengths, at, at + pace);
        at += pace.min((8.0 * CHORD * radius).sqrt()).max(0.75);
        stops.push(at);
    }
    // The last step is not a crumb of a few pixels: the steps are fitted.
    let steps = (stops.len() - 1).max(FEWEST);
    if stops.len() - 1 < FEWEST {
        stops = (0..=steps)
            .map(|index| whole * index as f64 / steps as f64)
            .collect();
    } else {
        let over = whole / stops[stops.len() - 1];
        stops.iter_mut().for_each(|stop| *stop *= over);
    }
    let mut segment = 0;
    let mut samples: Vec<Sample> = Vec::with_capacity(stops.len());
    for stop in stops {
        while segment + 2 < lengths.len() && lengths[segment + 1] < stop {
            segment += 1;
        }
        let (from, to) = (line[segment], line[segment + 1]);
        let long = lengths[segment + 1] - lengths[segment];
        let share = if long > 0.0 {
            ((stop - lengths[segment]) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        samples.push(Sample {
            at: (
                from.0 + (to.0 - from.0) * share,
                from.1 + (to.1 - from.1) * share,
            ),
            along: (stop / whole).clamp(0.0, 1.0),
        });
    }
    let end = samples.len() - 1;
    samples[end] = Sample {
        at: line[line.len() - 1],
        along: 1.0,
    };
    samples
}

/// The radius of the bend at each point of the line, over about 3 pixels to
/// both sides, so the close points of a curve do not count as corners.
fn bends(line: &[Point], lengths: &[f64]) -> Vec<f64> {
    const REACH: f64 = 3.0;
    let last = line.len() - 1;
    let mut bends: Vec<f64> = (0..=last)
        .map(|index| {
            let before = (0..index)
                .rev()
                .find(|other| lengths[index] - lengths[*other] >= REACH);
            let after = (index + 1..=last).find(|other| lengths[*other] - lengths[index] >= REACH);
            let (Some(before), Some(after)) = (before, after) else {
                return f64::NAN;
            };
            let (a, b, c) = (line[before], line[index], line[after]);
            // The circle through three points.
            let area = ((b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1)).abs() / 2.0;
            let sides = distance(a, b) * distance(b, c) * distance(a, c);
            if area < 1e-9 {
                f64::INFINITY
            } else {
                sides / (4.0 * area)
            }
        })
        .collect();
    // The ends bend as the line beside them does.
    let known = |bend: &f64| !bend.is_nan();
    let first = bends.iter().copied().find(known).unwrap_or(f64::INFINITY);
    let end = bends.iter().copied().rfind(known).unwrap_or(f64::INFINITY);
    let middle = bends.iter().position(known).unwrap_or(0);
    for (index, bend) in bends
        .iter_mut()
        .enumerate()
        .filter(|(_, bend)| bend.is_nan())
    {
        *bend = if index < middle { first } else { end };
    }
    bends
}

fn tightest(bends: &[f64], lengths: &[f64], from: f64, to: f64) -> f64 {
    let first = lengths.partition_point(|length| *length < from);
    lengths[first..]
        .iter()
        .zip(&bends[first..])
        .take_while(|(length, _)| **length <= to)
        .fold(f64::INFINITY, |least, (_, bend)| least.min(*bend))
}

/// The pressure `along` a stroke `long` pixels long. Several values are
/// spread evenly along it and change smoothly; a single one is held, while
/// the pen comes down and lifts as a hand does. Full pressure is held from
/// end to end, so that filled shapes have no gaps.
pub fn pressure(values: &[f64], along: f64, long: f64) -> f64 {
    match values {
        [] => 0.0,
        [full] if *full >= 1.0 => 1.0,
        [value] => {
            let touch = (TOUCH / long.max(1.0)).min(TOUCH_SHARE);
            let end = (along.min(1.0 - along) / touch).clamp(0.0, 1.0);
            value * (0.3 + 0.7 * ease(end))
        }
        values => {
            let place = along.clamp(0.0, 1.0) * (values.len() - 1) as f64;
            let index = (place as usize).min(values.len() - 2);
            let share = ease(place - index as f64);
            values[index] * (1.0 - share) + values[index + 1] * share
        }
    }
}

/// From 0 to 1 without a corner at either end.
fn ease(share: f64) -> f64 {
    share * share * (3.0 - 2.0 * share)
}

#[cfg(test)]
mod tests {
    use super::super::path;
    use super::*;

    fn circle(radius: f64) -> Vec<Point> {
        let data = format!(
            "M{radius} 0 A{radius} {radius} 0 1 1 {} 0 A{radius} {radius} 0 1 1 {radius} 0",
            -radius
        );
        path::svg(&data, 1.0).unwrap().remove(0)
    }

    #[test]
    fn a_hand_starts_and_ends_slowly() {
        let samples = trace(&[(0.0, 0.0), (400.0, 0.0)], Speed::Normal);
        let steps: Vec<f64> = samples
            .windows(2)
            .map(|pair| distance(pair[0].at, pair[1].at))
            .collect();
        let middle = steps[steps.len() / 2];
        assert!(
            steps[0] < middle * 0.6 && steps[steps.len() - 1] < middle * 0.75,
            "{steps:?}"
        );
        assert!(
            steps
                .iter()
                .all(|step| *step <= Speed::Normal.pixels() * STEP.as_secs_f64() + 0.01)
        );
        assert_eq!(samples[0].at, (0.0, 0.0));
        assert_eq!(
            samples[samples.len() - 1],
            Sample {
                at: (400.0, 0.0),
                along: 1.0
            }
        );
        // 400 pixels take a bit longer than at full speed all the way.
        let takes = STEP.as_secs_f64() * steps.len() as f64;
        assert!((0.28..0.4).contains(&takes), "{takes}");
    }

    #[test]
    fn a_bend_is_never_cut_whatever_the_speed() {
        for radius in [4.0, 12.0, 60.0, 300.0] {
            for speed in [Speed::Slow, Speed::Normal, Speed::Fast] {
                let samples = trace(&circle(radius), speed);
                for pair in samples.windows(2) {
                    let middle = (
                        (pair[0].at.0 + pair[1].at.0) / 2.0,
                        (pair[0].at.1 + pair[1].at.1) / 2.0,
                    );
                    let off = radius - middle.0.hypot(middle.1);
                    assert!(off < 0.5, "radius {radius}, {speed:?}: {off}");
                }
            }
        }
        let time = |radius| trace(&circle(radius), Speed::Fast).len() as f64 / radius;
        assert!(
            time(4.0) > time(300.0) * 2.0,
            "a tight circle takes longer for its length"
        );
    }

    #[test]
    fn a_dab_is_one_point_and_a_flick_has_enough_for_its_pressure() {
        assert_eq!(trace(&[(5.0, 5.0)], Speed::Normal).len(), 1);
        assert_eq!(trace(&[(5.0, 5.0), (5.1, 5.0)], Speed::Normal).len(), 1);
        assert!(trace(&[], Speed::Normal).is_empty());
        let flick = trace(&[(0.0, 0.0), (9.0, 0.0)], Speed::Fast);
        assert_eq!(flick.len(), FEWEST + 1);
        assert_eq!(flick[FEWEST].at, (9.0, 0.0));
        // Points that lie on each other are no trouble.
        assert!(
            trace(
                &[(0.0, 0.0), (0.0, 0.0), (50.0, 0.0), (50.0, 0.0)],
                Speed::Slow
            )
            .iter()
            .all(|s| s.at.0.is_finite())
        );
    }

    #[test]
    fn pressure_follows_its_values_and_one_value_lands_and_lifts() {
        let values = [0.1, 0.9, 0.2];
        assert_eq!(pressure(&values, 0.0, 100.0), 0.1);
        assert_eq!(pressure(&values, 0.5, 100.0), 0.9);
        assert_eq!(pressure(&values, 1.0, 100.0), 0.2);
        assert!((pressure(&values, 0.25, 100.0) - 0.5).abs() < 1e-9);
        let one = |along| pressure(&[0.8], along, 200.0);
        assert_eq!(one(0.5), 0.8);
        assert!((one(0.0) - 0.24).abs() < 1e-9 && (one(1.0) - 0.24).abs() < 1e-9);
        assert!(one(0.03) < one(0.06));
        assert_eq!((pressure(&[1.0], 0.0, 200.0), pressure(&[1.0], 1.0, 200.0)), (1.0, 1.0));
        // A dab presses with its value once it is down.
        assert_eq!(pressure(&[0.5], 0.5, 0.0), 0.5);
        assert_eq!(pressure(&[], 0.5, 10.0), 0.0);
    }
}
