//! Clipboard writes with the oracle's one-second "Copied" feedback.
//!
//! Feedback is keyed here rather than held in element state, which GPUI drops
//! when a transcript row scrolls out of view.

use std::cell::RefCell;
use std::collections::{HashMap, hash_map::Entry};
use std::time::Duration;

use dsh_ui_prelude::morph::{Morph, morph};
use gpui::{App, Hsla, SharedString, Window};

use super::live_mark::{self, LiveMark, Moves};

const FEEDBACK: Duration = Duration::from_millis(1000);

thread_local! {
    static CONTROLS: RefCell<HashMap<String, State>> = RefCell::default();
}

#[derive(PartialEq)]
enum State {
    Writing,
    Copied,
}

/// Whether the control named `key` is showing its success state.
pub(super) fn copied(key: &str) -> bool {
    CONTROLS.with_borrow(|controls| controls.get(key) == Some(&State::Copied))
}

/// Write `text`, then show success on `key` for one second. Presses while
/// the write or its feedback is active do nothing.
pub(super) fn copy(key: &str, text: String, window: &mut Window, cx: &mut App) {
    let handle = window.window_handle();
    copy_with(key, &text, cx, move |cx| {
        let _ = handle.update(cx, |_, window, _| window.refresh());
    });
}

/// Copy for an entity that can redraw without a window handle.
pub(super) fn copy_with(key: &str, text: &str, cx: &mut App, repaint: impl Fn(&mut App) + 'static) {
    copy_using(key, || super::session_menu::copy_text(text), cx, repaint);
}

fn copy_using<F: Future<Output = bool> + 'static>(
    key: &str,
    write: impl FnOnce() -> F,
    cx: &mut App,
    repaint: impl Fn(&mut App) + 'static,
) {
    let began = CONTROLS.with_borrow_mut(|controls| {
        let Entry::Vacant(slot) = controls.entry(key.to_owned()) else {
            return false;
        };
        slot.insert(State::Writing);
        true
    });
    if !began {
        return;
    }
    // Browsers require the write to start inside the original click handler.
    let write = write();
    let key = key.to_owned();
    cx.spawn(async move |cx| {
        if !write.await {
            CONTROLS.with_borrow_mut(|controls| controls.remove(&key));
            return;
        }
        CONTROLS.with_borrow_mut(|controls| controls.insert(key.clone(), State::Copied));
        live_mark::press(&key);
        let _ = cx.update(&repaint);
        cx.background_executor().timer(FEEDBACK).await;
        CONTROLS.with_borrow_mut(|controls| controls.remove(&key));
        live_mark::forget_press(&key);
        let _ = cx.update(repaint);
    })
    .detach();
}

/// Glyph of a copy control.
pub(super) fn glyph(key: &str) -> &'static str {
    if copied(key) {
        "check-outline"
    } else {
        "copy-outline"
    }
}

pub(super) fn mark(key: &str, size: f32, color: impl Into<Hsla>) -> LiveMark {
    live_mark::live_mark(key, glyph(key), Moves::on_press(key), size, color.into())
}

pub(super) fn label(key: &str, copy: SharedString, copied_text: SharedString) -> Morph {
    morph(format!("{key}-label"), if copied(key) { copied_text } else { copy })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;

    #[gpui::test]
    fn a_copy_tick_belongs_only_to_the_control_that_succeeded(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| copy_using("failed", || ready(false), cx, |_| {}));
        cx.run_until_parked();
        assert_eq!(glyph("failed"), "copy-outline", "a rejected write must not show success");
        assert_eq!(Moves::on_press("failed"), Moves::No);

        cx.update(|cx| {
            copy_using("failed", || ready(true), cx, |_| {});
            copy_using("failed", || -> std::future::Ready<bool> { panic!("duplicate write") }, cx, |_| {});
        });
        cx.run_until_parked();
        assert_eq!(glyph("failed"), "check-outline");
        assert!(matches!(Moves::on_press("failed"), Moves::Since(_, 1)));
        assert_eq!(glyph("other"), "copy-outline");
        assert_eq!(Moves::on_press("other"), Moves::No);
        cx.executor().advance_clock(FEEDBACK);
        cx.run_until_parked();
        assert_eq!(glyph("failed"), "copy-outline");
        assert_eq!(Moves::on_press("failed"), Moves::No);
    }
}
