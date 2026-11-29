//! xterm keyboard and paste data encoding.

/// Keyboard modifiers in xterm's bitwise order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TerminalKeyModifiers {
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
    pub meta: bool,
}

impl TerminalKeyModifiers {
    pub const fn number(self) -> usize {
        (self.shift as usize)
            | ((self.alt as usize) << 1)
            | ((self.control as usize) << 2)
            | ((self.meta as usize) << 3)
    }

    pub const fn only_control(self) -> bool {
        self.control && !self.shift && !self.alt && !self.meta
    }
}

/// Logical key input. `key` uses GPUI/browser-style lowercase names such as
/// `enter`, `up`, `f1`, or one printable character; `key_char` is the
/// platform-composed character when one exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalKeyInput<'a> {
    pub key: &'a str,
    pub key_char: Option<&'a str>,
    pub modifiers: TerminalKeyModifiers,
    pub application_cursor_keys: bool,
    pub is_mac: bool,
    pub mac_option_is_meta: bool,
}

/// xterm's keyboard result projected for a native renderer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalKeyAction {
    SendKey(String),
    PageUp,
    PageDown,
    SelectAll,
    Ignored,
}

fn modified_sequence(final_byte: &str, modifiers: TerminalKeyModifiers) -> String {
    format!("\x1b[1;{}{}", modifiers.number() + 1, final_byte)
}

fn modified_tilde_sequence(number: usize, modifiers: TerminalKeyModifiers) -> String {
    format!("\x1b[{number};{}~", modifiers.number() + 1)
}

fn arrow(key: &str, application: bool, modifiers: TerminalKeyModifiers) -> TerminalKeyAction {
    if modifiers.meta {
        return TerminalKeyAction::Ignored;
    }
    let final_byte = match key {
        "up" => "A",
        "down" => "B",
        "right" => "C",
        "left" => "D",
        _ => return TerminalKeyAction::Ignored,
    };
    let data = if modifiers.number() != 0 {
        modified_sequence(final_byte, modifiers)
    } else if application {
        format!("\x1bO{final_byte}")
    } else {
        format!("\x1b[{final_byte}")
    };
    TerminalKeyAction::SendKey(data)
}

fn control_character(key: &str) -> Option<String> {
    let ch = key.chars().next()?.to_ascii_lowercase();
    match ch {
        'a'..='z' if key.chars().count() == 1 => Some(char::from(ch as u8 - b'a' + 1).to_string()),
        '3'..='7' => Some(char::from(ch as u8 - b'3' + 27).to_string()),
        '8' => Some("\x7f".into()),
        '[' => Some("\x1b".into()),
        '\\' => Some("\x1c".into()),
        ']' => Some("\x1d".into()),
        ' ' => Some("\0".into()),
        _ => None,
    }
}

fn function_key(key: &str, modifiers: TerminalKeyModifiers) -> Option<String> {
    let number = key.strip_prefix('f')?.parse::<usize>().ok()?;
    if !(1..=12).contains(&number) {
        return None;
    }
    Some(match number {
        1 => {
            if modifiers.number() != 0 {
                modified_sequence("P", modifiers)
            } else {
                "\x1bOP".into()
            }
        }
        2 => {
            if modifiers.number() != 0 {
                modified_sequence("Q", modifiers)
            } else {
                "\x1bOQ".into()
            }
        }
        3 => {
            if modifiers.number() != 0 {
                modified_sequence("R", modifiers)
            } else {
                "\x1bOR".into()
            }
        }
        4 => {
            if modifiers.number() != 0 {
                modified_sequence("S", modifiers)
            } else {
                "\x1bOS".into()
            }
        }
        5 => {
            if modifiers.number() != 0 {
                modified_tilde_sequence(15, modifiers)
            } else {
                "\x1b[15~".into()
            }
        }
        6 => {
            if modifiers.number() != 0 {
                modified_tilde_sequence(17, modifiers)
            } else {
                "\x1b[17~".into()
            }
        }
        7 => {
            if modifiers.number() != 0 {
                modified_tilde_sequence(18, modifiers)
            } else {
                "\x1b[18~".into()
            }
        }
        8 => {
            if modifiers.number() != 0 {
                modified_tilde_sequence(19, modifiers)
            } else {
                "\x1b[19~".into()
            }
        }
        9 => {
            if modifiers.number() != 0 {
                modified_tilde_sequence(20, modifiers)
            } else {
                "\x1b[20~".into()
            }
        }
        10 => {
            if modifiers.number() != 0 {
                modified_tilde_sequence(21, modifiers)
            } else {
                "\x1b[21~".into()
            }
        }
        11 => {
            if modifiers.number() != 0 {
                modified_tilde_sequence(23, modifiers)
            } else {
                "\x1b[23~".into()
            }
        }
        _ => {
            if modifiers.number() != 0 {
                modified_tilde_sequence(24, modifiers)
            } else {
                "\x1b[24~".into()
            }
        }
    })
}

/// Evaluate one key event with xterm 6's escape-sequence semantics. The host
/// still owns paste shortcut recognition, IME composition and scrolling side
/// effects; this function encodes the data xterm would emit.
pub fn evaluate_terminal_key(input: TerminalKeyInput<'_>) -> TerminalKeyAction {
    let key = input.key.to_ascii_lowercase();
    let modifiers = input.modifiers;
    if key == "backspace" {
        let mut data = String::from(if modifiers.control { "\x08" } else { "\x7f" });
        if modifiers.alt {
            data.insert(0, '\x1b');
        }
        return TerminalKeyAction::SendKey(data);
    }
    if key == "tab" {
        return TerminalKeyAction::SendKey(if modifiers.shift {
            "\x1b[Z".into()
        } else {
            "\t".into()
        });
    }
    if key == "enter" {
        return TerminalKeyAction::SendKey(if modifiers.alt {
            "\x1b\r".into()
        } else {
            "\r".into()
        });
    }
    if key == "escape" {
        return TerminalKeyAction::SendKey(if modifiers.alt {
            "\x1b\x1b".into()
        } else {
            "\x1b".into()
        });
    }
    if matches!(key.as_str(), "up" | "down" | "left" | "right") {
        return arrow(&key, input.application_cursor_keys, modifiers);
    }
    if key == "insert" {
        return if !modifiers.shift && !modifiers.control {
            TerminalKeyAction::SendKey("\x1b[2~".into())
        } else {
            TerminalKeyAction::Ignored
        };
    }
    if key == "delete" {
        return TerminalKeyAction::SendKey(if modifiers.number() != 0 {
            modified_tilde_sequence(3, modifiers)
        } else {
            "\x1b[3~".into()
        });
    }
    if key == "home" || key == "end" {
        let final_byte = if key == "home" { "H" } else { "F" };
        let data = if modifiers.number() != 0 {
            modified_sequence(final_byte, modifiers)
        } else if input.application_cursor_keys {
            format!("\x1bO{final_byte}")
        } else {
            format!("\x1b[{final_byte}")
        };
        return TerminalKeyAction::SendKey(data);
    }
    if key == "pageup" {
        return if modifiers.shift {
            TerminalKeyAction::PageUp
        } else if modifiers.control {
            TerminalKeyAction::SendKey(modified_tilde_sequence(5, modifiers))
        } else {
            TerminalKeyAction::SendKey("\x1b[5~".into())
        };
    }
    if key == "pagedown" {
        return if modifiers.shift {
            TerminalKeyAction::PageDown
        } else if modifiers.control {
            TerminalKeyAction::SendKey(modified_tilde_sequence(6, modifiers))
        } else {
            TerminalKeyAction::SendKey("\x1b[6~".into())
        };
    }
    if let Some(data) = function_key(&key, modifiers) {
        return TerminalKeyAction::SendKey(data);
    }
    if modifiers.only_control()
        && let Some(data) = control_character(&key)
    {
        return TerminalKeyAction::SendKey(data);
    }
    if (!input.is_mac || input.mac_option_is_meta) && modifiers.alt && !modifiers.meta {
        if key == " " {
            return TerminalKeyAction::SendKey(if modifiers.control {
                "\x1b\0".into()
            } else {
                "\x1b ".into()
            });
        }
        if let Some(text) = input.key_char.filter(|text| text.chars().count() == 1) {
            return TerminalKeyAction::SendKey(format!("\x1b{text}"));
        }
        if key.chars().count() == 1 {
            let mut text = if modifiers.control
                && key
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphabetic())
            {
                control_character(&key).unwrap_or_else(|| key.clone())
            } else {
                key.clone()
            };
            if modifiers.shift {
                text.make_ascii_uppercase();
            }
            return TerminalKeyAction::SendKey(format!("\x1b{text}"));
        }
    }
    if input.is_mac
        && !input.mac_option_is_meta
        && modifiers.alt
        && !modifiers.meta
        && !modifiers.control
        && let Some(text) = input.key_char.filter(|text| text.chars().count() == 1)
    {
        return TerminalKeyAction::SendKey(text.into());
    }
    if input.is_mac
        && !modifiers.alt
        && !modifiers.control
        && !modifiers.shift
        && modifiers.meta
        && key == "a"
    {
        return TerminalKeyAction::SelectAll;
    }
    if let Some(text) = input.key_char.filter(|text| {
        !modifiers.control && !modifiers.alt && !modifiers.meta && text.chars().count() == 1
    }) {
        return TerminalKeyAction::SendKey(text.into());
    }
    if modifiers.control && key == "_" {
        return TerminalKeyAction::SendKey("\x1f".into());
    }
    if modifiers.control && key == "@" {
        return TerminalKeyAction::SendKey("\0".into());
    }
    TerminalKeyAction::Ignored
}

/// xterm's pasted-text line-ending normalization.
pub fn prepare_terminal_paste_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\r');
        } else if ch == '\n' {
            out.push('\r');
        } else {
            out.push(ch);
        }
    }
    out
}

/// xterm bracketed paste framing when DECSET 2004 is active.
pub fn bracket_terminal_paste_text(text: &str, bracketed_paste_mode: bool) -> String {
    if bracketed_paste_mode {
        format!("\x1b[200~{text}\x1b[201~")
    } else {
        text.into()
    }
}

/// Complete clipboard-to-terminal conversion: newlines become carriage returns,
/// then bracketed paste markers surround the normalized payload when enabled.
pub fn terminal_paste_data(text: &str, bracketed_paste_mode: bool) -> String {
    bracket_terminal_paste_text(&prepare_terminal_paste_text(text), bracketed_paste_mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(
        key: &str,
        shift: bool,
        alt: bool,
        control: bool,
        application_cursor_keys: bool,
    ) -> TerminalKeyAction {
        evaluate_terminal_key(TerminalKeyInput {
            key,
            key_char: (key.chars().count() == 1).then_some(key),
            modifiers: TerminalKeyModifiers {
                shift,
                alt,
                control,
                meta: false,
            },
            application_cursor_keys,
            is_mac: true,
            mac_option_is_meta: false,
        })
    }

    #[test]
    fn encodes_xterm_editing_cursor_and_function_keys() {
        assert_eq!(
            key("enter", false, false, false, false),
            TerminalKeyAction::SendKey("\r".into())
        );
        assert_eq!(
            key("backspace", false, false, false, false),
            TerminalKeyAction::SendKey("\x7f".into())
        );
        assert_eq!(
            key("backspace", false, false, true, false),
            TerminalKeyAction::SendKey("\x08".into())
        );
        assert_eq!(
            key("tab", true, false, false, false),
            TerminalKeyAction::SendKey("\x1b[Z".into())
        );
        assert_eq!(
            key("up", false, false, false, true),
            TerminalKeyAction::SendKey("\x1bOA".into())
        );
        assert_eq!(
            key("up", true, false, false, true),
            TerminalKeyAction::SendKey("\x1b[1;2A".into())
        );
        assert_eq!(
            key("delete", true, true, false, false),
            TerminalKeyAction::SendKey("\x1b[3;4~".into())
        );
        assert_eq!(
            key("f5", false, false, true, false),
            TerminalKeyAction::SendKey("\x1b[15;5~".into())
        );
    }

    #[test]
    fn encodes_control_alt_and_printable_input() {
        assert_eq!(
            key("c", false, false, true, false),
            TerminalKeyAction::SendKey("\x03".into())
        );
        assert_eq!(
            key("[", false, false, true, false),
            TerminalKeyAction::SendKey("\x1b".into())
        );
        assert_eq!(
            key("x", false, true, false, false),
            TerminalKeyAction::SendKey("x".into())
        );
        assert_eq!(
            evaluate_terminal_key(TerminalKeyInput {
                key: "x",
                key_char: Some("x"),
                modifiers: TerminalKeyModifiers {
                    shift: false,
                    alt: true,
                    control: false,
                    meta: false
                },
                application_cursor_keys: false,
                is_mac: true,
                mac_option_is_meta: true,
            }),
            TerminalKeyAction::SendKey("\x1bx".into())
        );
        assert_eq!(
            key("x", false, false, false, false),
            TerminalKeyAction::SendKey("x".into())
        );
        assert_eq!(
            evaluate_terminal_key(TerminalKeyInput {
                key: " ",
                key_char: Some(" "),
                modifiers: TerminalKeyModifiers {
                    shift: false,
                    alt: true,
                    control: true,
                    meta: false
                },
                application_cursor_keys: false,
                is_mac: false,
                mac_option_is_meta: false,
            }),
            TerminalKeyAction::SendKey("\x1b\0".into())
        );
    }

    #[test]
    fn paste_normalizes_newlines_and_applies_brackets() {
        assert_eq!(prepare_terminal_paste_text("a\r\nb\nc\rd"), "a\rb\rc\rd");
        assert_eq!(terminal_paste_data("a\nb", true), "\x1b[200~a\rb\x1b[201~");
        assert_eq!(terminal_paste_data("a\nb", false), "a\rb");
    }
}
