//! Sizes for a finger. Without a touch screen every function gives the mouse
//! layout's own value.

use std::cell::Cell;

use gpui::{InteractiveElement, Pixels, SharedString, Styled, px};

/// The smallest side of a target that a finger hits reliably.
pub const TARGET: f32 = 44.0;
/// The height of a row, or the side of a button, that others follow without a
/// gap. A finger beside it still hits something.
pub const ROW: f32 = 36.0;

thread_local! {
    /// Only the thread that draws reads it, so a test can set it for itself.
    static TOUCH: Cell<bool> = const { Cell::new(false) };
}

/// Say once, at start, that the main pointer is a finger.
pub fn set(touch: bool) {
    TOUCH.set(touch);
}

/// Whether the main pointer is a finger, which never hovers.
pub fn is() -> bool {
    TOUCH.get()
}

/// `mouse` for a mouse and `finger` for a touch screen.
pub fn pick(mouse: f32, finger: f32) -> f32 {
    if is() { finger } else { mouse }
}

/// The side of a part that a mouse sees as `mouse` points.
pub fn size(mouse: f32) -> f32 {
    if is() { mouse.max(TARGET) } else { mouse }
}

/// The height of a row in a list, or the side of a button in a row of them, that
/// a mouse sees as `mouse` points. On a touch screen [`gap`] closes the space
/// between them.
pub fn row(mouse: f32) -> f32 {
    if is() { mouse.max(ROW) } else { mouse }
}

/// Space between two such rows, `mouse` points for a mouse.
pub fn gap(mouse: f32) -> f32 {
    pick(mouse, 0.0)
}

/// Hide `part` until the pointer is over `group`. A finger always sees it.
pub fn reveal<E: InteractiveElement + Styled>(part: E, group: impl Into<SharedString>) -> E {
    if is() { part } else { part.opacity(0.0).group_hover(group, |style| style.opacity(1.0)) }
}

/// How far past each edge a part `side` points across takes a finger, for one
/// that keeps its drawn size.
pub fn slop(side: f32) -> Pixels {
    px((size(side) - side) / 2.0)
}
