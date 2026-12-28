//! What plugins find in Chromium, for which they are written, and WebKit
//! leaves switched off or has otherwise.

use cocoa::base::{BOOL, NO, YES, id};
use objc::runtime::Class;
use objc::{class, msg_send, sel, sel_impl};

use super::{ns_string, string};

/// The `filter` of a canvas, by the key WebKit lists it under. Without it a
/// drawing that sets one appears unchanged, and no error tells the plugin.
/// WebKit applies it to a canvas the page shows, not to one kept apart.
const CANVAS_FILTERS: &str = "CanvasFiltersEnabled";

/// How controls look that a page does not style.
const CONTROLS: &str = include_str!("controls.css");
/// What `font-family: monospace` is in Chromium on a Mac.
const MONOSPACE: &str = "Menlo";

/// Give the pages of `configuration` what they find in Chromium. A WebKit
/// without one of the switches shows the pages as before.
pub(super) unsafe fn complete(configuration: id) {
    unsafe {
        canvas_filters(configuration);
        let preferences: id = msg_send![configuration, preferences];
        let named: BOOL = msg_send![preferences, respondsToSelector: sel!(_setFixedPitchFontFamily:)];
        if named == YES {
            let _: () = msg_send![preferences, _setFixedPitchFontFamily: ns_string(MONOSPACE)];
        }
        let controller: id = msg_send![configuration, userContentController];
        let takes: BOOL = msg_send![controller, respondsToSelector: sel!(_addUserStyleSheet:)];
        if let (YES, Some(class)) = (takes, Class::get("_WKUserStyleSheet")) {
            // A user's style sheet, not the page's: it yields to every rule there.
            let sheet: id = msg_send![class, alloc];
            let sheet: id = msg_send![sheet, initWithSource: ns_string(CONTROLS) forMainFrameOnly: NO];
            let _: () = msg_send![controller, _addUserStyleSheet: sheet];
            let _: () = msg_send![sheet, release];
        }
    }
}

unsafe fn canvas_filters(configuration: id) {
    unsafe {
        let lists: BOOL = msg_send![class!(WKPreferences), respondsToSelector: sel!(_features)];
        let switches: BOOL =
            msg_send![class!(WKPreferences), instancesRespondToSelector: sel!(_setEnabled:forFeature:)];
        if lists != YES || switches != YES {
            return;
        }
        let preferences: id = msg_send![configuration, preferences];
        let features: id = msg_send![class!(WKPreferences), _features];
        let count: usize = msg_send![features, count];
        for at in 0..count {
            let feature: id = msg_send![features, objectAtIndex: at];
            if string(msg_send![feature, key]).as_deref() == Some(CANVAS_FILTERS) {
                let _: () = msg_send![preferences, _setEnabled: YES forFeature: feature];
            }
        }
    }
}
