//! Where pictures and files stand in the window, so that they can move from one
//! place to another.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

use gpui::{Bounds, Canvas, Pixels, SharedString, Styled, canvas, px};

/// A place as it was drawn last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    pub(super) bounds: Bounds<Pixels>,
    pub(super) corner: Pixels,
    /// Whether most of it can be seen.
    pub(super) seen: bool,
}

thread_local! {
    static PLACES: RefCell<HashMap<SharedString, Place>> = RefCell::default();
    /// Places whose picture is drawn somewhere else for the moment.
    static AWAY: RefCell<HashSet<SharedString>> = RefCell::default();
}

/// Remembers where its parent stands, as `key`.
pub(super) fn note(key: impl Into<SharedString>, corner: f32) -> Canvas<()> {
    let key = key.into();
    canvas(
        move |bounds, window, _| {
            let mask = window.content_mask().bounds.intersect(&bounds);
            let area = |bounds: Bounds<Pixels>| {
                f32::from(bounds.size.width).max(0.0) * f32::from(bounds.size.height).max(0.0)
            };
            let place = Place { bounds, corner: px(corner), seen: area(mask) * 2.0 >= area(bounds) };
            PLACES.with_borrow_mut(|places| places.insert(key, place));
        },
        |_, (), _, _| (),
    )
    .absolute()
    .inset_0()
}

/// Where `key` stood when it was drawn last, `None` if it was not since the
/// last [`clear`].
pub(super) fn at(key: &str) -> Option<Place> {
    PLACES.with_borrow(|places| places.get(key).copied())
}

/// Forget every place. The next draw of the whole window notes those that are
/// still there.
pub(super) fn clear() {
    PLACES.with_borrow_mut(HashMap::clear);
}

/// Let `key` stay empty while its picture is elsewhere.
pub(super) fn leave(key: &SharedString) {
    AWAY.with_borrow_mut(|away| away.insert(key.clone()));
}

pub(super) fn back(key: &str) {
    AWAY.with_borrow_mut(|away| away.remove(key));
}

pub(super) fn left(key: &str) -> bool {
    AWAY.with_borrow(|away| away.contains(key))
}
