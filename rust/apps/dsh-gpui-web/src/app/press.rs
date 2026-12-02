//! Second-click dismissal for popover triggers.
//!
//! A popover dismisses on a mouse-down outside its surface, which includes its
//! own trigger. The click that completes the same press would then find the
//! popover closed and open it again. The dismissal records itself here so the
//! trigger can treat that click as the close.

use std::cell::Cell;

use gpui::{ClickEvent, Pixels, Point};

/// Pointer travel still counted as the same press when a gesture carries no
/// click event.
const PRESS_SLOP: f32 = 4.0;

thread_local! {
    static DISMISSED: Cell<Option<(&'static str, Point<Pixels>)>> = const { Cell::new(None) };
}

/// Record that a mouse-down at `position` dismissed `popover`.
pub(super) fn dismissed(popover: &'static str, position: Point<Pixels>) {
    DISMISSED.set(Some((popover, position)));
}

/// Whether the press ending at `position` already dismissed `popover`.
pub(super) fn closed_at(popover: &'static str, position: Point<Pixels>) -> bool {
    DISMISSED.take().is_some_and(|(id, at)| {
        id == popover
            && f32::from(at.x - position.x).hypot(f32::from(at.y - position.y)) <= PRESS_SLOP
    })
}

/// Whether the press behind `event` already dismissed `popover`. Keyboard
/// activation never follows a dismissal.
pub(super) fn closed_by(popover: &'static str, event: &ClickEvent) -> bool {
    match event {
        ClickEvent::Mouse(click) => closed_at(popover, click.down.position),
        ClickEvent::Keyboard(_) => false,
    }
}
