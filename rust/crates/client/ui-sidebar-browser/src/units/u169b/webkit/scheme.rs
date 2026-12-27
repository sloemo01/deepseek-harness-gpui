//! Light or dark, as pages hear it from `prefers-color-scheme`: the theme set
//! in the app rather than the Mac's, as the original's shell tells its pages.

use std::cell::Cell;
use std::rc::Rc;

use cocoa::base::{id, nil};
use dsh_ui_prelude::gpui::{App, Subscription};
use dsh_ui_prelude::{Theme, ThemePreference};
use objc::{class, msg_send, sel, sel_impl};

use super::ns_string;

#[derive(Default)]
struct Shown {
    view: Cell<id>,
    preference: Cell<ThemePreference>,
}

impl Shown {
    fn dress(&self) {
        let view = self.view.get();
        if view.is_null() {
            return;
        }
        let name = match self.preference.get() {
            ThemePreference::System => None,
            ThemePreference::Light => Some("NSAppearanceNameAqua"),
            ThemePreference::Dark => Some("NSAppearanceNameDarkAqua"),
        };
        unsafe {
            // A view without an appearance of its own takes the Mac's.
            let appearance: id = match name {
                Some(name) => msg_send![class!(NSAppearance), appearanceNamed: ns_string(name)],
                None => nil,
            };
            let _: () = msg_send![view, setAppearance: appearance];
        }
    }

    fn follow(&self, preference: ThemePreference) {
        if self.preference.replace(preference) != preference {
            self.dress();
        }
    }

    fn show(&self, view: id) {
        self.view.set(view);
        self.dress();
    }
}

/// The scheme of one page, through every web view it gets.
pub(super) struct Scheme {
    shown: Rc<Shown>,
    _theme: Subscription,
}

impl Scheme {
    pub(super) fn new(view: id, cx: &mut App) -> Self {
        let shown = Rc::new(Shown::default());
        shown.show(view);
        if let Some(theme) = cx.try_global::<Theme>() {
            shown.follow(theme.preference);
        }
        let told = shown.clone();
        let _theme = cx.observe_global::<Theme>(move |cx| told.follow(cx.global::<Theme>().preference));
        Self { shown, _theme }
    }

    /// The page now has `view`, or none.
    pub(super) fn show(&self, view: id) {
        self.shown.show(view);
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, c_char};

    use super::*;

    #[test]
    fn a_page_hears_the_theme_of_the_app_in_every_view_it_gets() {
        let view = || -> id { unsafe { msg_send![class!(NSView), new] } };
        let hears = |view: id| unsafe {
            let own: id = msg_send![view, appearance];
            if own.is_null() {
                return None;
            }
            let name: id = msg_send![own, name];
            let name: *const c_char = msg_send![name, UTF8String];
            Some(CStr::from_ptr(name).to_str().unwrap().to_owned())
        };
        let shown = Shown::default();
        let first = view();
        shown.show(first);
        assert_eq!(hears(first), None, "the Mac's own");
        shown.follow(ThemePreference::Light);
        assert_eq!(hears(first).as_deref(), Some("NSAppearanceNameAqua"));

        // An idle page gives its view back; the theme changes meanwhile.
        shown.show(nil);
        shown.follow(ThemePreference::Dark);
        let second = view();
        shown.show(second);
        assert_eq!(hears(second).as_deref(), Some("NSAppearanceNameDarkAqua"));
        assert_eq!(hears(first).as_deref(), Some("NSAppearanceNameAqua"), "a view given back is left alone");
        shown.follow(ThemePreference::System);
        assert_eq!(hears(second), None);
        unsafe {
            let _: () = msg_send![first, release];
            let _: () = msg_send![second, release];
        }
    }
}
