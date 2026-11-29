//! DOM event → gpui input translation.

use crate::{Capslock, Keystroke, Modifiers, MouseButton, NavigationDirection};

/// Modifier state from a DOM event's `ctrlKey`/`altKey`/`shiftKey`/`metaKey`.
pub(crate) fn modifiers(control: bool, alt: bool, shift: bool, meta: bool) -> Modifiers {
    Modifiers {
        control,
        alt,
        shift,
        platform: meta,
        function: false,
    }
}

pub(crate) fn keyboard_modifiers(event: &web_sys::KeyboardEvent) -> Modifiers {
    modifiers(
        event.ctrl_key(),
        event.alt_key(),
        event.shift_key(),
        event.meta_key(),
    )
}

pub(crate) fn mouse_modifiers(event: &web_sys::MouseEvent) -> Modifiers {
    modifiers(
        event.ctrl_key(),
        event.alt_key(),
        event.shift_key(),
        event.meta_key(),
    )
}

pub(crate) fn capslock(event: &web_sys::KeyboardEvent) -> Capslock {
    Capslock {
        on: event.get_modifier_state("CapsLock"),
    }
}

/// Maps `MouseEvent.button` to a gpui button.
pub(crate) fn mouse_button(button: i16) -> Option<MouseButton> {
    match button {
        0 => Some(MouseButton::Left),
        1 => Some(MouseButton::Middle),
        2 => Some(MouseButton::Right),
        3 => Some(MouseButton::Navigate(NavigationDirection::Back)),
        4 => Some(MouseButton::Navigate(NavigationDirection::Forward)),
        _ => None,
    }
}

/// Maps `MouseEvent.buttons` (bit set) to the primary pressed button.
pub(crate) fn pressed_button(buttons: u16) -> Option<MouseButton> {
    if buttons & 1 != 0 {
        Some(MouseButton::Left)
    } else if buttons & 2 != 0 {
        Some(MouseButton::Right)
    } else if buttons & 4 != 0 {
        Some(MouseButton::Middle)
    } else {
        None
    }
}

/// Whether a `KeyboardEvent.key` value names a modifier key.
pub(crate) fn is_modifier_key(key: &str) -> bool {
    matches!(
        key,
        "Shift" | "Control" | "Alt" | "Meta" | "AltGraph" | "CapsLock" | "Fn" | "OS"
    )
}

/// Translates a DOM keyboard event into a gpui keystroke.
///
/// gpui names keys in lowercase (`enter`, `backspace`, `left`, `a`), keeps
/// `shift` as a modifier, and reports the produced text in `key_char` only
/// when no command modifier (control or platform) is held. Returns `None`
/// for keys that only drive IME composition (`Process`, `Dead`,
/// `Unidentified`) or modifier keys, which are reported separately.
pub(crate) fn keystroke(event: &web_sys::KeyboardEvent) -> Option<Keystroke> {
    let dom_key = event.key();
    if is_modifier_key(&dom_key) {
        return None;
    }
    let modifiers = keyboard_modifiers(event);
    let named = match dom_key.as_str() {
        "Process" | "Dead" | "Unidentified" => return None,
        "Enter" => Some("enter"),
        "Tab" => Some("tab"),
        "Backspace" => Some("backspace"),
        "Delete" => Some("delete"),
        "Escape" => Some("escape"),
        " " => Some("space"),
        "ArrowLeft" => Some("left"),
        "ArrowRight" => Some("right"),
        "ArrowUp" => Some("up"),
        "ArrowDown" => Some("down"),
        "Home" => Some("home"),
        "End" => Some("end"),
        "PageUp" => Some("pageup"),
        "PageDown" => Some("pagedown"),
        "Insert" => Some("insert"),
        "ContextMenu" => Some("menu"),
        _ => None,
    };
    let command = modifiers.control || modifiers.platform;
    let (key, key_char) = if let Some(named) = named {
        // Like the Linux backend, only `space` produces text; `enter` and the
        // other named keys reach the app as actions.
        let key_char = (named == "space" && !command).then(|| " ".to_string());
        (named.to_string(), key_char)
    } else if let Some(function) = dom_key
        .strip_prefix('F')
        .filter(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
    {
        (format!("f{function}"), None)
    } else {
        let mut chars = dom_key.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            // Multi-character `key` values are named keys gpui does not bind.
            return None;
        };
        // With shift held, gpui binds the unshifted key (`shift-a`, `shift-1`).
        // `KeyboardEvent.code` gives the physical key for ASCII layouts.
        let base = if modifiers.shift || modifiers.alt {
            code_base_key(&event.code()).unwrap_or_else(|| ch.to_lowercase().to_string())
        } else {
            ch.to_lowercase().to_string()
        };
        let key_char = (!command).then(|| ch.to_string());
        (base, key_char)
    };
    Some(Keystroke {
        modifiers,
        key,
        key_char,
    })
}

/// The unshifted key for a `KeyboardEvent.code` on a US layout.
fn code_base_key(code: &str) -> Option<String> {
    if let Some(letter) = code.strip_prefix("Key") {
        return Some(letter.to_lowercase());
    }
    if let Some(digit) = code.strip_prefix("Digit") {
        return Some(digit.to_string());
    }
    let key = match code {
        "Minus" => "-",
        "Equal" => "=",
        "BracketLeft" => "[",
        "BracketRight" => "]",
        "Backslash" => "\\",
        "Semicolon" => ";",
        "Quote" => "'",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "Backquote" => "`",
        _ => return None,
    };
    Some(key.to_string())
}
