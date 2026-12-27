//! Text as it is stored and as it is compared.
//!
//! Stored text is NFC with every run of whitespace as one space. Two texts are
//! compared in their folded form, which maps each character on its own through
//! NFKC and case folding: a part of a text always folds to a part of the
//! folded text.

use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

/// Stored form of a text: NFC, whitespace runs as one space, no outer spaces.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut push = |character: char| {
        if character.is_whitespace() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(character);
        }
    };
    if is_nfc_quick(text.chars()) == IsNormalized::Yes {
        text.chars().for_each(&mut push);
    } else {
        text.nfc().for_each(&mut push);
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Append the folded form of one character.
fn fold_into(character: char, out: &mut String) {
    if character.is_ascii() {
        out.push(character.to_ascii_lowercase());
        return;
    }
    for part in std::iter::once(character).nfkc() {
        match part {
            // Its capital is the ASCII `I`, which folds to a dotted `i`.
            'ı' => out.push('ı'),
            'ẞ' => out.push_str("ss"),
            // A capital's small letter joins the variants of one letter: `ς`
            // and `σ`, `ß` and `ss`.
            _ => out.extend(part.to_uppercase().flat_map(char::to_lowercase)),
        }
    }
}

/// Folded form of a text, written over `out`.
pub fn fold_over(text: &str, out: &mut String) {
    out.clear();
    out.reserve(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let ascii = rest
            .bytes()
            .position(|byte| !byte.is_ascii())
            .unwrap_or(rest.len());
        let from = out.len();
        out.push_str(&rest[..ascii]);
        out[from..].make_ascii_lowercase();
        rest = &rest[ascii..];
        let Some(character) = rest.chars().next() else {
            break;
        };
        fold_into(character, out);
        rest = &rest[character.len_utf8()..];
    }
}

/// Folded form of a text.
pub fn fold(text: &str) -> String {
    let mut out = String::new();
    fold_over(text, &mut out);
    out
}

/// A folded text that knows which character of the source each byte is from.
pub struct Folded {
    pub text: String,
    /// Source range of the character behind each folded byte.
    origins: Vec<(u32, u32)>,
}

impl Folded {
    pub fn new(source: &str) -> Self {
        let mut text = String::with_capacity(source.len());
        let mut origins = Vec::with_capacity(source.len());
        for (at, character) in source.char_indices() {
            fold_into(character, &mut text);
            origins.resize(text.len(), (at as u32, (at + character.len_utf8()) as u32));
        }
        Self { text, origins }
    }

    /// Source range of the folded bytes `from..to`, which must not be empty.
    pub fn source(&self, from: usize, to: usize) -> (usize, usize) {
        (
            self.origins[from].0 as usize,
            self.origins[to - 1].1 as usize,
        )
    }
}

/// Length in UTF-16 code units, the unit of the lengths and offsets on the wire.
pub fn utf16_len(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.chars().map(char::len_utf16).sum()
    }
}

/// Whether a character belongs to a word: a letter, a digit, a mark or `_`.
pub fn is_word(character: char) -> bool {
    character == '_'
        || character.is_alphanumeric()
        || (!character.is_ascii() && unicode_normalization::char::is_combining_mark(character))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_text_has_single_spaces_and_composed_letters() {
        assert_eq!(clean("  a\n\t b\u{a0}c  "), "a b c");
        assert_eq!(clean("e\u{301}"), "é");
        assert_eq!(clean(" \n "), "");
    }

    #[test]
    fn letters_of_one_word_fold_together() {
        for (left, right) in [
            ("Straße", "STRASSE"),
            ("ΣΊΣΥΦΟΣ", "σίσυφος"),
            ("ＤＳＨ", "dsh"),
            ("ﬁle", "FILE"),
            ("ÄÖ", "äö"),
            ("GROẞ", "gross"),
        ] {
            assert_eq!(fold(left), fold(right), "{left} {right}");
        }
        assert_ne!(fold("ı"), fold("i"));
    }

    #[test]
    fn a_folded_part_knows_its_source() {
        let source = "x Straße y";
        let folded = Folded::new(source);
        assert_eq!(folded.text, fold(source));
        let at = folded.text.find("strasse").expect("folds to it");
        let (from, to) = folded.source(at, at + "strasse".len());
        assert_eq!(&source[from..to], "Straße");
    }

    #[test]
    fn folding_over_a_buffer_replaces_it() {
        let mut out = "old".to_owned();
        fold_over("Ab“C”É", &mut out);
        assert_eq!(out, "ab“c”é");
    }
}
