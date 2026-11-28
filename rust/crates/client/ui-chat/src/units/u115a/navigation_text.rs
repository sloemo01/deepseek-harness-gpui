//! JavaScript-compatible text operations shared by turn-navigation previews.
//!
//! The oracle measures and truncates strings in UTF-16 code units and uses the
//! exact ECMAScript `\s` whitespace class. Rust string width and whitespace
//! helpers differ at the edges, so the conversion keeps those semantics here
//! instead of approximating them at each preview callsite.

/// Length in UTF-16 code units, matching JavaScript `string.length` for every
/// scalar representable in a Rust string.
pub fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// Take at most `units` UTF-16 code units without splitting an astral scalar.
/// JavaScript can expose half of a surrogate pair, but Rust strings cannot;
/// the navigation preview contract therefore keeps astral scalars atomic.
pub fn utf16_take_atomic(text: &str, units: usize) -> String {
    let mut used = 0;
    let mut end = text.len();
    for (index, ch) in text.char_indices() {
        if used + ch.len_utf16() > units {
            end = index;
            break;
        }
        used += ch.len_utf16();
    }
    text[..end].to_owned()
}

/// ECMAScript `\s`: ASCII whitespace plus the Unicode space separators listed
/// by the specification and U+FEFF. Notably this excludes U+0085 NEL, unlike
/// Rust `char::is_whitespace`, and includes U+FEFF, unlike Rust trimming.
pub fn is_js_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// Equivalent of `text.replace(/\s+/g, ' ').trim()` in the oracle.
pub fn collapse_js_whitespace(text: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    let mut started = false;
    for ch in text.chars() {
        if is_js_whitespace(ch) {
            if started {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(ch);
        started = true;
    }
    out
}

/// Equivalent of JavaScript `trimEnd()` for the oracle's trailing cleanup.
pub fn trim_js_end(text: &str) -> &str {
    text.trim_end_matches(is_js_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn javascript_whitespace_is_exact_not_unicode_derived() {
        assert!(is_js_whitespace('\u{FEFF}'));
        assert!(!is_js_whitespace('\u{0085}'));
        assert_eq!(
            collapse_js_whitespace("\u{FEFF}a\u{FEFF}\u{0085}b "),
            "a \u{0085}b"
        );
    }

    #[test]
    fn utf16_take_keeps_astral_scalars_atomic() {
        assert_eq!(utf16_take_atomic("🙂abc", 1), "");
        assert_eq!(utf16_take_atomic("a🙂bc", 2), "a");
        assert_eq!(utf16_take_atomic("a🙂bc", 3), "a🙂");
    }
}
