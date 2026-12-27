//! The mouse cursor over this application's windows.
//!
//! AppKit sends `cursorUpdate:` to the view under the pointer each time a view
//! of its window moves, also under a resting pointer. Each answer sets the
//! cursor, which draws its image anew and takes milliseconds.

use cocoa::{
    base::{id, nil},
    foundation::NSPoint,
};
use objc::{
    class, msg_send,
    runtime::{Object, Sel},
    sel, sel_impl,
};
use std::cell::Cell;

thread_local! {
    /// The cursor set last by GPUI or by AppKit's answer. AppKit's cursors live
    /// as long as the process.
    static SET: Cell<id> = const { Cell::new(nil) };
    /// Where the pointer was at AppKit's last answer.
    static ANSWERED_AT: Cell<Option<(f64, f64)>> = const { Cell::new(None) };
}

/// Show `cursor`, one of AppKit's own.
pub(super) unsafe fn show(cursor: id) {
    unsafe {
        if cursor != current() {
            let _: () = msg_send![cursor, set];
        }
    }
    SET.set(cursor);
}

/// Let AppKit answer its next `cursorUpdate:` in any case: another application
/// may have changed the cursor on the screen, which `currentCursor` does not
/// tell.
pub(super) fn forget_answer() {
    ANSWERED_AT.set(None);
}

/// `cursorUpdate:` of the view GPUI draws in: AppKit's own answer, once for
/// each place of the pointer as long as nothing else sets a cursor.
pub(super) extern "C" fn update(this: &Object, _: Sel, event: id) {
    unsafe {
        let pointer: NSPoint = msg_send![class!(NSEvent), mouseLocation];
        let at = Some((pointer.x, pointer.y));
        if ANSWERED_AT.replace(at) == at && current() == SET.get() {
            return;
        }
        let _: () = msg_send![super(this, class!(NSView)), cursorUpdate: event];
        SET.set(current());
    }
}

unsafe fn current() -> id {
    unsafe { msg_send![class!(NSCursor), currentCursor] }
}
