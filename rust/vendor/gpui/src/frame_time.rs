//! The moment that a frame shows.

use crate::Instant;
use std::{cell::Cell, time::Duration};

/// The most that the time a display gives can differ from the clock.
const MOST_OFF: Duration = Duration::from_millis(50);

thread_local! {
    /// The moment of the frame being drawn.
    static FRAME: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The moment of the last frame.
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// The moment that the frame being drawn shows; the clock between frames.
///
/// What moves reads this instead of the clock. Everything in a frame then shows
/// the same moment, and a frame that is drawn a little late still shows what
/// belongs to its place between the frames around it.
pub fn frame_now() -> Instant {
    FRAME.get().unwrap_or_else(Instant::now)
}

/// How far a cycle that repeats since `start` is at [`frame_now`], from 0 to 1.
///
/// As exact after days as in the first second, unlike the remainder of the
/// passed seconds as an `f32`.
pub fn cycle_at(start: Instant, cycle: Duration) -> f32 {
    cycle_after(frame_now().saturating_duration_since(start), cycle)
}

pub(crate) fn cycle_after(passed: Duration, cycle: Duration) -> f32 {
    let cycle = cycle.as_nanos().max(1);
    (passed.as_nanos() % cycle) as f32 / cycle as f32
}

/// Run `draw` for the frame that a display asked for at `tick`, or for one of
/// this moment.
#[doc(hidden)]
pub fn in_frame<R>(tick: Option<Instant>, draw: impl FnOnce() -> R) -> R {
    struct Over;
    impl Drop for Over {
        fn drop(&mut self) {
            FRAME.set(None);
        }
    }
    if FRAME.get().is_some() {
        return draw();
    }
    let now = Instant::now();
    let near = |tick: &Instant| (*tick).max(now) - (*tick).min(now) < MOST_OFF;
    let at = tick.filter(near).unwrap_or(now);
    // Time does not go back when the display takes over from the clock.
    let at = LAST.get().filter(near).map_or(at, |last| last.max(at));
    LAST.set(Some(at));
    FRAME.set(Some(at));
    let _over = Over;
    draw()
}

/// Draw a test picture at a repeatable animation time, without a display tick.
#[cfg(feature = "test-support")]
pub fn at_test_frame<R>(at: Instant, draw: impl FnOnce() -> R) -> R {
    struct Restore(Option<Instant>);
    impl Drop for Restore {
        fn drop(&mut self) {
            FRAME.set(self.0);
        }
    }
    let _restore = Restore(FRAME.replace(Some(at)));
    draw()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cycle_moves_evenly_after_days() {
        let (cycle, frame) = (Duration::from_millis(1500), Duration::from_micros(8333));
        let days = Duration::from_secs(5 * 24 * 3600);
        for frames in 0..100 {
            let at = |frames| cycle_after(days + frame * frames, cycle);
            let step = at(frames + 1) - at(frames);
            assert!((step - 8.333 / 1500.0).abs() < 1e-5, "{step}");
        }
    }

    #[test]
    fn a_frame_shows_the_moment_of_its_tick() {
        let start = Instant::now();
        let tick = start + Duration::from_millis(5);
        in_frame(Some(tick), || {
            assert_eq!(frame_now(), tick);
            // A window drawn inside of it shows the same moment.
            in_frame(None, || assert_eq!(frame_now(), tick));
            std::thread::sleep(Duration::from_millis(1));
            assert_eq!(frame_now(), tick);
        });
        in_frame(Some(start), || assert_eq!(frame_now(), tick, "time does not go back"));
        // A display that rested gives an old time.
        let old = start.checked_sub(Duration::from_secs(1)).unwrap();
        in_frame(Some(old), || assert!(frame_now() >= start));
        assert!(frame_now() >= start);
    }
}
