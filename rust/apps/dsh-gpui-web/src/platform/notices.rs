//! Notices a plugin's page asks for, shown by macOS.
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};

type Heard = extern "C" fn(*const c_char, *const c_char);

unsafe extern "C" {
    fn dsh_notice_show(
        key: *const c_char,
        title: *const c_char,
        body: *const c_char,
        silent: bool,
        heard: Heard,
    );
    fn dsh_notice_close(key: *const c_char);
}

/// A notice as the page names it: which page, and its number there.
pub(crate) type Notice = (u64, u32);

thread_local! {
    static SHOWN: RefCell<HashMap<String, Notice>> = RefCell::default();
}

/// What macOS knows a notice by. One with a `tag` replaces the one before it.
fn key((page, id): Notice, tag: &str) -> String {
    if tag.is_empty() {
        // macOS keeps the notices of earlier launches.
        format!("dsh-plugin-{}-{page}-{id}", std::process::id())
    } else {
        format!("dsh-plugin-tag-{tag}")
    }
}

fn text(value: &str) -> CString {
    CString::new(value.replace('\0', "")).unwrap_or_default()
}

extern "C" fn heard(key: *const c_char, what: *const c_char) {
    // A panic must not unwind into AppKit.
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: both are strings that live for this call.
        let (key, what) = unsafe { (CStr::from_ptr(key), CStr::from_ptr(what)) };
        let (Ok(key), Ok(what)) = (key.to_str(), what.to_str()) else {
            return;
        };
        let notice = SHOWN.with_borrow_mut(|shown| {
            if matches!(what, "close" | "error") {
                shown.remove(key)
            } else {
                shown.get(key).copied()
            }
        });
        if let Some((page, id)) = notice {
            super::plugin_bridge::notice_heard(page, id, what);
        }
    });
}

pub(crate) fn show(notice: Notice, title: &str, body: &str, tag: &str, silent: bool) {
    let key = key(notice, tag);
    SHOWN.with_borrow_mut(|shown| shown.insert(key.clone(), notice));
    // SAFETY: the strings outlive the call, which copies them.
    unsafe {
        dsh_notice_show(
            text(&key).as_ptr(),
            text(title).as_ptr(),
            text(body).as_ptr(),
            silent,
            heard,
        )
    };
}

pub(crate) fn close(notice: Notice) {
    let key = SHOWN.with_borrow_mut(|shown| {
        let key = shown
            .iter()
            .find(|(_, other)| **other == notice)
            .map(|(key, _)| key.clone())?;
        shown.remove(&key);
        Some(key)
    });
    if let Some(key) = key {
        // SAFETY: the string outlives the call, which copies it.
        unsafe { dsh_notice_close(text(&key).as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::key;

    #[test]
    fn a_notice_replaces_only_the_one_with_its_tag() {
        assert_ne!(key((1, 1), ""), key((1, 2), ""));
        assert_ne!(key((1, 1), ""), key((2, 1), ""));
        assert_eq!(key((1, 1), "chat"), key((2, 7), "chat"));
    }
}
