//! Select the text of a field in an application that is not in front.
//!
//! macOS turns Command-A into a menu command only for the application in
//! front, so in a background browser the key selects nothing and what is
//! typed next is added to the old text.

use core_foundation::base::{CFRelease, CFTypeRef};
use std::time::{Duration, Instant};

use super::bindings::{
    ax_get_window_id, copy_ax_windows, copy_bool_attr, copy_children, copy_string_attr,
    focused_element_of_pid, focused_element_window_id_of_pid, kAXErrorSuccess, set_range_attr,
    AXUIElementCreateApplication, AXUIElementRef, AXUIElementSetMessagingTimeout,
};
use super::enablement::flush_pending_web_updates_for_element;

/// How often, and after what time, the selection is read back: a browser sets
/// it in another process.
const READS: usize = 20;
const BETWEEN: Duration = Duration::from_millis(10);

/// How long a window is searched for the field that has the focus.
const SEARCH: Duration = Duration::from_millis(500);

/// Select all text of the field that has the keyboard focus in `window_id` of
/// `pid`. False when no text field has it there, or when the field does not
/// read back the selection.
pub fn select_all(pid: i32, window_id: u32) -> bool {
    unsafe {
        let named = focused_element_of_pid(pid);
        let field = match named {
            Some(field) if focused_element_window_id_of_pid(pid) != Some(window_id) => {
                CFRelease(field as CFTypeRef);
                return false;
            }
            Some(field) => field,
            None => match focused_field_in(pid, window_id) {
                Some(field) => field,
                None => return false,
            },
        };
        let _ = AXUIElementSetMessagingTimeout(field, 0.5);
        let selected = select(pid, field);
        CFRelease(field as CFTypeRef);
        selected
    }
}

/// The one text field of a window that says it has the focus. A WebKit page
/// behind another application says so, but its application names no field.
///
/// # Safety
///
/// The caller must release a returned element once with `CFRelease`.
unsafe fn focused_field_in(pid: i32, window_id: u32) -> Option<AXUIElementRef> {
    let app = AXUIElementCreateApplication(pid);
    if app.is_null() {
        return None;
    }
    let _ = AXUIElementSetMessagingTimeout(app, 0.5);
    let mut left = copy_ax_windows(app);
    CFRelease(app as CFTypeRef);
    left.retain(|window| {
        let wanted = ax_get_window_id(*window) == Some(window_id);
        if !wanted {
            CFRelease(*window as CFTypeRef);
        }
        wanted
    });
    let until = Instant::now() + SEARCH;
    let mut found = Vec::new();
    while let Some(element) = left.pop() {
        if Instant::now() > until {
            // Another field further on could have the focus too.
            found.push(element);
            found.append(&mut left);
            found
                .into_iter()
                .for_each(|element| CFRelease(element as CFTypeRef));
            return None;
        }
        if holds_text(copy_string_attr(element, "AXRole").as_deref()) {
            if copy_bool_attr(element, "AXFocused") == Some(true) {
                found.push(element);
                continue;
            }
        } else {
            left.extend(copy_children(element));
        }
        CFRelease(element as CFTypeRef);
    }
    if found.len() == 1 {
        return found.pop();
    }
    found
        .into_iter()
        .for_each(|element| CFRelease(element as CFTypeRef));
    None
}

/// Whether a control of this role holds text that can be selected.
fn holds_text(role: Option<&str>) -> bool {
    matches!(
        role,
        Some("AXTextField" | "AXTextArea" | "AXComboBox" | "AXSearchField")
    )
}

/// # Safety
///
/// `field` must be a valid, live `AXUIElementRef` of `pid`.
unsafe fn select(pid: i32, field: AXUIElementRef) -> bool {
    if !holds_text(copy_string_attr(field, "AXRole").as_deref()) {
        return false;
    }
    // A covered page keeps what changed to itself until it is asked: the
    // length read here could be that of an older text.
    flush_pending_web_updates_for_element(pid, field);
    let Some(text) = copy_string_attr(field, "AXValue") else {
        return false;
    };
    let length = text.encode_utf16().count();
    if length == 0 {
        return true;
    }
    if set_range_attr(field, "AXSelectedTextRange", 0, length as isize) != kAXErrorSuccess {
        return false;
    }
    (0..READS).any(|read| {
        if read > 0 {
            std::thread::sleep(BETWEEN);
        }
        flush_pending_web_updates_for_element(pid, field);
        copy_string_attr(field, "AXSelectedText").as_deref() == Some(text.as_str())
    })
}

/// Whether a key with these modifiers is Command-A.
pub fn is_select_all(modifiers: &[String], key: &str) -> bool {
    let command = |name: &str| {
        ["cmd", "command", "super", "meta", "win"]
            .iter()
            .any(|known| name.eq_ignore_ascii_case(known))
    };
    key.eq_ignore_ascii_case("a") && modifiers.len() == 1 && command(&modifiers[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_command_a_selects_all() {
        let held = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };
        assert!(is_select_all(&held(&["cmd"]), "a"));
        assert!(is_select_all(&held(&["Command"]), "A"));
        assert!(!is_select_all(&held(&["cmd", "shift"]), "a"));
        assert!(!is_select_all(&held(&["ctrl"]), "a"));
        assert!(!is_select_all(&held(&[]), "a"));
        assert!(!is_select_all(&held(&["cmd"]), "s"));
    }

    #[test]
    fn a_control_without_text_is_left_to_the_key() {
        assert!(holds_text(Some("AXTextField")) && holds_text(Some("AXTextArea")));
        assert!(!holds_text(Some("AXWebArea")) && !holds_text(None));
    }

    #[test]
    fn a_process_that_does_not_exist_has_no_field() {
        assert!(!select_all(i32::MAX, 1));
    }
}
