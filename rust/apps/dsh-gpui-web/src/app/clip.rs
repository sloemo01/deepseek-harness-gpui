//! Clipboard writes with the oracle's one-second "Copied" feedback.
//!
//! Feedback is keyed here rather than held in element state, which GPUI drops
//! when a transcript row scrolls out of view.

use std::cell::RefCell;
use std::collections::HashSet;
use std::time::Duration;

use gpui::{App, ClipboardItem, Window};

const FEEDBACK: Duration = Duration::from_millis(1000);

thread_local! {
    static COPIED: RefCell<HashSet<String>> = RefCell::default();
}

/// Whether the control named `key` is showing its success state.
pub(super) fn copied(key: &str) -> bool {
    COPIED.with_borrow(|copied| copied.contains(key))
}

/// Write `text`, then show success on `key` for one second. Presses during
/// that second do nothing.
pub(super) fn copy(key: &str, text: String, window: &mut Window, cx: &mut App) {
    if !COPIED.with_borrow_mut(|copied| copied.insert(key.to_owned())) {
        return;
    }
    super::live_mark::press(key);
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    window.refresh();
    let key = key.to_owned();
    let handle = window.window_handle();
    let timer = cx.background_executor().timer(FEEDBACK);
    cx.spawn(async move |cx| {
        timer.await;
        COPIED.with_borrow_mut(|copied| copied.remove(&key));
        let _ = handle.update(cx, |_, window, _| window.refresh());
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
