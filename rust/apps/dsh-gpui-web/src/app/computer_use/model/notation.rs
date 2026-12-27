//! Shortcut names belong to the controlled computer, not the viewer's locale.
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Platform {
    Mac,
    Windows,
}

fn capitalized(input: &str) -> String {
    let Some(first) = input.chars().next() else {
        return String::new();
    };
    let capital: String = first.to_uppercase().collect();
    if capital.encode_utf16().count() != first.len_utf16() {
        return input.to_owned();
    }
    capital + &input[first.len_utf8()..]
}

fn modifier(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_lowercase().as_str() {
        "fn" => "fn",
        "win" => "win",
        "control" | "ctrl" => "control",
        "option" | "alt" => "option",
        "shift" => "shift",
        "command" | "cmd" => "command",
        _ => return None,
    })
}

impl Platform {
    pub(super) fn of<'a>(names: impl Iterator<Item = &'a str>, host: Option<&str>) -> Self {
        for name in names {
            match name.to_ascii_lowercase().as_str() {
                "cmd" | "command" | "option" | "fn" => return Self::Mac,
                "win" => return Self::Windows,
                _ => {}
            }
        }
        if host == Some("macos") {
            Self::Mac
        } else {
            Self::Windows
        }
    }

    fn modifier_label(self, name: &str) -> &'static str {
        match (self, name) {
            (_, "fn") => "Fn",
            (_, "win") => "Win",
            (Self::Mac, "control") => "⌃",
            (Self::Mac, "option") => "⌥",
            (Self::Mac, "shift") => "⇧",
            (Self::Mac, "command") => "⌘",
            (_, "control") => "Ctrl",
            (_, "option") => "Alt",
            (_, "shift") => "Shift",
            (_, "command") => "Cmd",
            _ => unreachable!("only canonical modifiers have labels"),
        }
    }

    fn name(self, name: &str) -> String {
        if let Some(m) = modifier(name) {
            return self.modifier_label(m).into();
        }
        let key = name.to_lowercase();
        if key
            .strip_prefix('f')
            .is_some_and(|n| (1..=2).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
        {
            return key.to_uppercase();
        }
        if let Some(k) = key.strip_prefix("kp_") {
            let label = match k {
                "enter" => "Enter",
                "add" | "plus" => "+",
                "subtract" | "minus" => "-",
                "multiply" => "*",
                "divide" => "/",
                "decimal" | "period" => ".",
                "separator" => ",",
                "equal" => "=",
                "clear" => "Clear",
                _ => return format!("Numpad {}", capitalized(k)),
            };
            return format!("Numpad {label}");
        }
        match key.as_str() {
            "return" | "enter" if self == Self::Mac => "Return",
            "return" | "enter" => "Enter",
            "delete" => "Delete",
            "backspace" if self == Self::Mac => "Delete",
            "backspace" => "Backspace",
            "del" | "forward_delete" if self == Self::Mac => "Forward Delete",
            "forwarddelete" if self == Self::Windows => "Delete",
            "tab" => "Tab",
            "space" => "Space",
            "escape" | "esc" => "Esc",
            "capslock" => "Caps Lock",
            "home" => "Home",
            "end" => "End",
            "pageup" => "Page Up",
            "pagedown" => "Page Down",
            "insert" => "Insert",
            "numlock" => "Num Lock",
            "scrolllock" => "Scroll Lock",
            "printscreen" => "Print Screen",
            "plus" => "+",
            "left" | "left_arrow" | "arrowleft" => "←",
            "right" | "right_arrow" | "arrowright" => "→",
            "up" | "up_arrow" | "arrowup" => "↑",
            "down" | "down_arrow" | "arrowdown" => "↓",
            _ => return capitalized(name),
        }
        .into()
    }

    fn parts(self, modifiers: &[&str]) -> Vec<String> {
        let order = match self {
            Self::Mac => ["fn", "control", "option", "shift", "command", "win"],
            Self::Windows => ["fn", "win", "control", "option", "shift", "command"],
        };
        let mut held = HashSet::new();
        let mut unknown = Vec::new();
        for name in modifiers {
            if let Some(m) = modifier(name) {
                held.insert(m);
            } else {
                unknown.push(capitalized(name));
            }
        }
        let mut seen = HashSet::new();
        order
            .into_iter()
            .filter(|m| held.contains(m))
            .map(|m| self.modifier_label(m).to_owned())
            .chain(unknown)
            .filter(|part| seen.insert(part.clone()))
            .collect()
    }

    fn join(self, parts: &[String]) -> String {
        if self == Self::Windows {
            return parts.join("+");
        }
        let mut out = String::new();
        for (i, part) in parts.iter().enumerate() {
            out.push_str(part);
            if i + 1 < parts.len() && part.chars().next().is_some_and(char::is_alphanumeric) {
                out.push(' ');
            }
        }
        out
    }

    pub(super) fn chord(self, modifiers: &[&str], key: &str) -> String {
        let mut parts = self.parts(modifiers);
        parts.push(self.name(key));
        self.join(&parts)
    }

    pub(super) fn label(self, modifiers: &[&str], title: String) -> String {
        if modifiers.is_empty() {
            return title;
        }
        let separator = if self == Self::Mac { " " } else { "+" };
        format!("{}{separator}{title}", self.join(&self.parts(modifiers)))
    }
}

#[cfg(test)]
mod tests {
    use super::Platform::{self, Mac, Windows};

    #[test]
    fn spelling_precedes_host_then_falls_back_to_windows() {
        assert!(Platform::of(["alt", "CMD", "win"].into_iter(), Some("windows")) == Mac);
        assert!(Platform::of(["WIN", "option"].into_iter(), Some("macos")) == Windows);
        assert!(Platform::of(["ctrl", "alt"].into_iter(), Some("macos")) == Mac);
        assert!(Platform::of(["ctrl"].into_iter(), None) == Windows);
    }

    #[test]
    fn aliases_collapse_and_preserve_unknowns() {
        let held = [
            "shift", "control", "ALT", "ctrl", "alt", "fn", "extra", "extra",
        ];
        assert_eq!(Mac.chord(&held, "up_arrow"), "Fn ⌃⌥⇧Extra ↑");
        assert_eq!(
            Windows.chord(&held, "kp_add"),
            "Fn+Ctrl+Alt+Shift+Extra+Numpad +"
        );
        assert_eq!(Mac.label(&["cmd", "shift"], "Click".into()), "⇧⌘ Click");
        assert_eq!(
            Windows.label(&["alt", "win"], "Click".into()),
            "Win+Alt+Click"
        );
    }

    #[test]
    fn platform_specific_keys_and_nonexpanding_uppercase() {
        for (key, mac, windows) in [
            ("enter", "Return", "Enter"),
            ("backspace", "Delete", "Backspace"),
            ("del", "Forward Delete", "Del"),
            ("forwarddelete", "Forwarddelete", "Delete"),
            ("f12", "F12", "F12"),
            ("kp_clear", "Numpad Clear", "Numpad Clear"),
            ("ß", "ß", "ß"),
            ("🦀", "🦀", "🦀"),
            ("", "", ""),
        ] {
            assert_eq!(Mac.name(key), mac);
            assert_eq!(Windows.name(key), windows);
        }
    }
}
