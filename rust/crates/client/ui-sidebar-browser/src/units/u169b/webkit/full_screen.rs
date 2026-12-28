//! An element of a page on the whole screen, as the original's window shows it.
//!
//! WebKit moves the view into a window of its own for that time and leaves a
//! stand-in where the view was. The application places its views with every
//! frame it draws, so it leaves one alone until WebKit has put it back.

use std::cell::RefCell;
use std::collections::HashMap;

use cocoa::base::{YES, id, nil};
use objc::rc::StrongPtr;
use objc::runtime::{Object, Sel};
use objc::{class, msg_send, sel, sel_impl};

thread_local! {
    /// What was cut out of a view, kept while it is on the whole screen.
    static MASKS: RefCell<HashMap<usize, StrongPtr>> = RefCell::default();
}

/// Let the pages of `configuration` ask for the whole screen.
pub(super) unsafe fn allow(configuration: id) {
    unsafe {
        let preferences: id = msg_send![configuration, preferences];
        let _: () = msg_send![preferences, setElementFullscreenEnabled: YES];
    }
}

/// WKFullscreenState: 1 on the way there, 2 there, 3 on the way back.
fn state(view: &Object) -> isize {
    unsafe { msg_send![view, fullscreenState] }
}

/// Whether WebKit has `view` in its own window, or is about to.
pub(super) fn holds(view: &Object) -> bool {
    state(view) != 0
}

/// Put `view` back at once.
pub(super) unsafe fn leave(view: id) {
    unsafe {
        let _: () = msg_send![view, closeAllMediaPresentationsWithCompletionHandler: nil];
    }
}

/// The cut-outs have the size of the application's window: they come off for
/// the whole screen and return with the view.
pub(super) extern "C" fn moved(this: &Object, _: Sel) {
    unsafe {
        let _: () = msg_send![super(this, class!(WKWebView)), viewDidMoveToWindow];
        let layer: id = msg_send![this, layer];
        if layer == nil {
            return;
        }
        let key = this as *const Object as usize;
        if matches!(state(this), 1 | 2) {
            let mask: id = msg_send![layer, mask];
            if mask != nil {
                MASKS.with_borrow_mut(|masks| masks.insert(key, StrongPtr::retain(mask)));
                let _: () = msg_send![layer, setMask: nil];
            }
        } else if let Some(mask) = MASKS.with_borrow_mut(|masks| masks.remove(&key)) {
            let _: () = msg_send![layer, setMask: *mask];
        }
    }
}
