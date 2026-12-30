//! Wheel gestures over nested scrollers.
//!
//! A browser gives a whole gesture to the scroller it began on: a box that
//! reaches its end keeps the rest of the swipe instead of passing it to the
//! transcript, and a box sliding under the pointer does not take it over.

use std::cell::RefCell;

use gpui::{App, Pixels, Point, ScrollHandle, ScrollWheelEvent, TouchPhase, Window, point, px};

/// A pause this long ends a gesture. Wheel events carry no phase on the web.
const GESTURE_GAP_MS: f64 = 150.0;
const TRANSCRIPT: &str = "transcript";

#[derive(Default)]
struct Latch {
    owner: String,
    at: f64,
}

impl Latch {
    /// Whether `key` handles the event at `now`, given that it `moves`. A
    /// `fresh` event is a trackpad touch beginning, which starts a gesture
    /// even while the previous one's momentum is still arriving.
    fn take(&mut self, key: &str, moves: bool, fresh: bool, now: f64) -> bool {
        let held = !fresh && now - self.at < GESTURE_GAP_MS;
        if (held && self.owner != key) || (!held && !moves) {
            return false;
        }
        if !held {
            key.clone_into(&mut self.owner);
        }
        self.at = now;
        true
    }

    /// The transcript scrolls on every event that reaches it.
    fn pass(&mut self, now: f64) {
        TRANSCRIPT.clone_into(&mut self.owner);
        self.at = now;
    }
}

thread_local! {
    static LATCH: RefCell<Latch> = RefCell::default();
}

/// Scroll `handle` vertically while the gesture belongs to the box `key`.
/// Use the same handle on the element's `track_scroll` and wheel listener;
/// changing the offset invalidates that element's owning part.
pub(super) fn scroll(
    key: &str,
    handle: &ScrollHandle,
    event: &ScrollWheelEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let delta = event.delta.pixel_delta(window.line_height());
    if !claims(delta) {
        return;
    }
    let offset = handle.offset();
    let next = (offset.y + delta.y).clamp(-handle.max_offset().height, px(0.0));
    let moves = next != offset.y;
    let fresh = matches!(event.touch_phase, TouchPhase::Started);
    if !LATCH.with_borrow_mut(|latch| latch.take(key, moves, fresh, crate::platform::date_now())) {
        return;
    }
    if moves {
        handle.set_offset(point(offset.x, next));
    }
    cx.stop_propagation();
}

/// Note that the transcript received a wheel event. Only an event that a box
/// would scroll by claims the gesture: a trackpad touch opens with a still
/// event, and claiming it would keep every box under the swipe from scrolling.
pub(super) fn reached_transcript(delta: Point<Pixels>) {
    if claims(delta) {
        LATCH.with_borrow_mut(|latch| latch.pass(crate::platform::date_now()));
    }
}

/// Whether a wheel `delta` scrolls vertically, the only axis boxes scroll.
fn claims(delta: Point<Pixels>) -> bool {
    delta.y != px(0.0) && delta.x.abs() <= delta.y.abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_keeps_the_gesture_at_its_end() {
        let mut latch = Latch::default();
        assert!(latch.take("box", true, false, 1_000.0));
        assert!(latch.take("box", false, false, 1_016.0));
        assert!(!latch.take("outer", true, false, 1_032.0));
    }

    #[test]
    fn a_new_gesture_at_the_end_goes_to_the_next_scroller() {
        let mut latch = Latch::default();
        assert!(latch.take("box", true, false, 1_000.0));
        assert!(!latch.take("box", false, false, 1_200.0));
        assert!(latch.take("outer", true, false, 1_200.0));
    }

    #[test]
    fn a_box_does_not_take_a_gesture_from_the_transcript() {
        let mut latch = Latch::default();
        latch.pass(1_000.0);
        assert!(!latch.take("box", true, false, 1_016.0));
        latch.pass(1_016.0);
        assert!(latch.take("box", true, false, 1_200.0));
    }

    #[test]
    fn a_trackpad_touch_starts_a_gesture_during_momentum() {
        let mut latch = Latch::default();
        latch.pass(1_000.0);
        assert!(latch.take("box", true, true, 1_016.0));
        assert!(latch.take("box", true, false, 1_032.0));
    }

    #[test]
    fn a_still_or_sideways_event_does_not_claim_the_gesture() {
        assert!(!claims(point(px(0.0), px(0.0))));
        assert!(!claims(point(px(4.0), px(1.0))));
        assert!(claims(point(px(1.0), px(-3.0))));
    }
}
