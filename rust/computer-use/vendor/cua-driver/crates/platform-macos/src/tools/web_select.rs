// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Cua AI, Inc.

//! Choosing an option of a closed `<select>` in a WebKit page by typing.
//!
//! WebKit lists no options of a closed `<select>`, and opening its menu
//! brings the window to the front. Typed letters choose in the closed
//! control instead, and the page gets its `input` and `change` events. The
//! engine drops a space, so options that share their first word are not
//! told apart by typing on. Their first letter, typed again, goes to the
//! next option that begins with it, until the wanted one shows or the same
//! ones come round again.

use std::time::{Duration, Instant};

use core_foundation::base::CFRelease;

use super::set_value::{
    in_page, popup_menu_is_open, popup_shown_value, press_type_select_key, shows_item,
    type_select_keys, NoSuchOption,
};
use crate::ax::bindings::{copy_bool_attr, copy_string_attr, AXUIElementRef};

#[derive(Clone, Copy)]
struct Pace {
    /// The page takes a letter after this long as the start of a new word.
    forget: Duration,
    /// How long the control may take to show what a letter chose.
    follow: Duration,
    poll: Duration,
}

const PACE: Pace = Pace {
    forget: Duration::from_millis(1100),
    follow: Duration::from_millis(300),
    poll: Duration::from_millis(15),
};

/// The most options to step through.
const MOST: usize = 150;

/// Whether `popup` is a closed `<select>` of a WebKit page. WebKit gives a
/// page's own button with `aria-haspopup` the kind of its popup there, and a
/// `<select>` the word "false"; letters typed into the former could be
/// shortcuts of the page.
pub(super) fn is_closed(pid: i32, window_id: u32, popup: AXUIElementRef) -> bool {
    unsafe { copy_string_attr(popup, "AXPopupValue") }.as_deref() == Some("false")
        && !popup_menu_is_open(popup)
        && in_page(pid, window_id, popup)
}

/// What [`choose`] did: the text for the caller, and whether the control was
/// changed or already showed the option.
pub(super) struct Chosen {
    pub detail: String,
    pub changed: bool,
}

/// Choose the option with the text `value` in the closed `<select>` `popup`.
/// When there is none, the option it showed is chosen again.
pub(super) fn choose(
    popup: AXUIElementRef,
    element_index: usize,
    pid: i32,
    window_id: u32,
    value: &str,
) -> anyhow::Result<Chosen> {
    let wanted = value.trim();
    let target = super::menu_raise::describe(
        Some(element_index),
        "AXPopUpButton",
        &super::menu_raise::label(popup),
    );
    let shown = || popup_shown_value(popup);
    let before = shown();
    if shows_item(&before, wanted) {
        return Ok(Chosen {
            detail: format!("✅ '{wanted}' is already selected in {target}; nothing was changed."),
            changed: false,
        });
    }
    anyhow::ensure!(
        unsafe { copy_bool_attr(popup, "AXEnabled") } != Some(false),
        "{target} is disabled in the page, so nothing was chosen."
    );
    let previous = Focus::of(pid, window_id);
    // Letters go to the focused element of the app's key window. Both are
    // set inside the app; its window stays where it is.
    let scope = super::key_scope(pid, Some(window_id))
        .map_err(|reason| anyhow::anyhow!("nothing was typed into {target}: {reason}"))?;
    if !focused(pid, popup) {
        drop(scope);
        previous.give_back(popup);
        anyhow::bail!("{target} did not take the keyboard focus, so nothing was typed.");
    }
    let press = |key| press_type_select_key(pid, key);
    let missing = match step_to(wanted, press, shown, PACE) {
        Ok(now) => {
            return Ok(Chosen {
                detail: format!(
                    "✅ Selected '{}' in {target} by typing into the closed control (its menu was \
                     not opened, so the window order did not change).",
                    now.trim()
                ),
                changed: true,
            });
        }
        Err(missing) => missing,
    };
    if !shows_item(&shown(), &before) {
        std::thread::sleep(PACE.forget);
        let _ = step_to(&before, press, shown, PACE);
    }
    drop(scope);
    previous.give_back(popup);
    Err(NoSuchOption(missing.told(wanted, &target, &before, &shown())).into())
}

/// The element that had the keyboard focus in a window.
struct Focus(Option<AXUIElementRef>);

impl Focus {
    fn of(pid: i32, window_id: u32) -> Self {
        Self(unsafe { crate::ax::exact_target::focused_element_in_window(pid, window_id) })
    }

    fn give_back(&self, from: AXUIElementRef) {
        if let Some(previous) = self.0.filter(|previous| *previous != from) {
            let _ = crate::input::ax_actions::focus_element(previous as usize);
        }
    }
}

impl Drop for Focus {
    fn drop(&mut self) {
        if let Some(previous) = self.0 {
            unsafe { CFRelease(previous as _) };
        }
    }
}

fn focused(pid: i32, popup: AXUIElementRef) -> bool {
    let deadline = Instant::now() + Duration::from_millis(200);
    loop {
        let _ = crate::input::ax_actions::focus_element(popup as usize);
        if crate::input::ax_actions::element_has_keyboard_focus(pid, popup as usize) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// An option that typing did not find.
#[derive(Debug, PartialEq, Eq)]
struct Missing {
    /// The options its first letter led to.
    passed: Vec<String>,
}

impl Missing {
    fn told(&self, wanted: &str, target: &str, before: &str, now: &str) -> String {
        let begin = match self.passed.as_slice() {
            [] => "No option begins with its first letter.".to_owned(),
            passed => format!(
                "Options that begin with the same letter: {}.",
                passed
                    .iter()
                    .map(|option| format!("\"{}\"", option.trim()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        let left = if shows_item(now, before) {
            format!("It shows \"{}\" as before.", now.trim())
        } else {
            format!(
                "It now shows \"{}\" instead of \"{}\".",
                now.trim(),
                before.trim()
            )
        };
        format!(
            "No option \"{wanted}\" was found in {target}. {begin} {left} Give the option's text \
             as the page shows it."
        )
    }
}

/// Type the first word of `wanted` with `press`, then its first letter again
/// and again, reading the control with `shown`, until it shows `wanted`.
fn step_to(
    wanted: &str,
    mut press: impl FnMut(char) -> anyhow::Result<()>,
    mut shown: impl FnMut() -> String,
    pace: Pace,
) -> Result<String, Missing> {
    let mut wait = |span: Duration, done: &dyn Fn(&str) -> bool| {
        let deadline = Instant::now() + span;
        loop {
            let now = shown();
            if done(&now) || Instant::now() >= deadline {
                return now;
            }
            std::thread::sleep(pace.poll);
        }
    };
    let mut passed = Vec::new();
    let keys = type_select_keys(wanted);
    let Some(&first) = keys.first() else {
        return Err(Missing { passed });
    };
    if keys.iter().any(|&key| press(key).is_err()) {
        return Err(Missing { passed });
    }
    let mut now = wait(pace.forget, &|now| shows_item(now, wanted));
    while !shows_item(&now, wanted) {
        if passed.len() >= MOST || press(first).is_err() {
            return Err(Missing { passed });
        }
        let next = wait(pace.follow, &|next| next != now);
        if next == now || passed.contains(&next) {
            // A list with one option for this letter stays on it.
            if passed.is_empty() && begins_with(&now, first) {
                passed.push(now);
            }
            return Err(Missing { passed });
        }
        passed.push(next.clone());
        now = next;
    }
    Ok(now)
}

fn begins_with(option: &str, first: char) -> bool {
    option
        .trim_start()
        .to_lowercase()
        .starts_with(&first.to_lowercase().to_string())
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    const QUICK: Pace = Pace {
        forget: Duration::from_millis(30),
        follow: Duration::from_millis(5),
        poll: Duration::from_millis(1),
    };

    /// A closed `<select>` that takes letters as WebKit does: letters typed
    /// soon after another make a word, the same letter again goes on to the
    /// next option with it, and a space is dropped.
    struct Select {
        options: Vec<&'static str>,
        at: Cell<usize>,
        word: RefCell<String>,
        last: Cell<Instant>,
        changes: RefCell<Vec<&'static str>>,
    }

    impl Select {
        fn new(options: &[&'static str], at: usize) -> Self {
            Self {
                options: options.to_vec(),
                at: Cell::new(at),
                word: RefCell::default(),
                last: Cell::new(Instant::now()),
                changes: RefCell::default(),
            }
        }

        fn press(&self, key: char) -> anyhow::Result<()> {
            assert_ne!(key, ' ', "a space can open the menu");
            let mut word = self.word.borrow_mut();
            if self.last.replace(Instant::now()).elapsed() > Duration::from_millis(20) {
                word.clear();
            }
            word.extend(key.to_lowercase());
            let again = word.chars().all(|c| Some(c) == word.chars().next());
            let sought = if again {
                word.chars().take(1).collect()
            } else {
                word.clone()
            };
            let count = self.options.len();
            let found = (usize::from(again)..count + usize::from(again))
                .map(|step| (self.at.get() + step) % count)
                .find(|&i| self.options[i].trim_start().to_lowercase().starts_with(&sought));
            if let Some(found) = found.filter(|&i| i != self.at.get()) {
                self.at.set(found);
                self.changes.borrow_mut().push(self.options[found]);
            }
            Ok(())
        }

        fn go(&self, wanted: &str) -> Result<String, Missing> {
            step_to(
                wanted,
                |key| self.press(key),
                || self.options[self.at.get()].to_owned(),
                QUICK,
            )
        }
    }

    const CITIES: [&str; 5] = ["Boston", "New Jersey", "New Orleans", "New York", "Newark"];

    #[test]
    fn a_word_chooses_its_option() {
        let select = Select::new(&["Small", "Medium", "Large"], 0);
        assert_eq!(select.go("large"), Ok("Large".into()));
        assert_eq!(*select.changes.borrow(), ["Large"]);
    }

    #[test]
    fn options_that_share_their_first_word_are_reached_by_their_letter() {
        for wanted in CITIES {
            for from in 0..CITIES.len() {
                let select = Select::new(&CITIES, from);
                assert_eq!(select.go(wanted), Ok(wanted.into()), "{wanted} from {from}");
            }
        }
    }

    #[test]
    fn an_option_that_begins_like_another_is_told_apart() {
        let select = Select::new(&["Low", "High", "High priority"], 0);
        assert_eq!(select.go("High priority"), Ok("High priority".into()));
        assert_eq!(select.go("High"), Ok("High".into()));
    }

    #[test]
    fn spaces_of_any_kind_count_as_one() {
        let select = Select::new(&["One", "  Ten\u{a0}hours "], 0);
        assert_eq!(select.go("Ten hours"), Ok("  Ten\u{a0}hours ".into()));
    }

    #[test]
    fn a_missing_option_ends_after_one_round_and_names_the_others() {
        let select = Select::new(&CITIES, 0);
        let missing = select.go("New Haven").unwrap_err();
        assert_eq!(
            missing.passed,
            ["New Orleans", "New York", "Newark", "New Jersey"]
        );
        assert_eq!(
            missing.told("New Haven", "[3] AXPopUpButton \"City\"", "Boston", "Boston"),
            "No option \"New Haven\" was found in [3] AXPopUpButton \"City\". Options that begin \
             with the same letter: \"New Orleans\", \"New York\", \"Newark\", \"New Jersey\". It \
             shows \"Boston\" as before. Give the option's text as the page shows it."
        );
        let select = Select::new(&["Small", "Medium"], 0);
        assert_eq!(select.go("Mini").unwrap_err().passed, ["Medium"]);
        assert!(select.go("Large").unwrap_err().passed.is_empty());
        assert!(select.go("  ").unwrap_err().passed.is_empty());
    }

    #[test]
    fn a_control_left_changed_says_so() {
        let told = Missing { passed: Vec::new() }.told("X", "it", "Boston", "Newark");
        assert!(told.contains("now shows \"Newark\" instead of \"Boston\""), "{told}");
    }
}
