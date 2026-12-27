//! What the page's own text field holds while a touch keyboard is open.
//!
//! iOS moves the caret and repeats Delete only in a field that has text around
//! the caret and lies on the screen where a finger could reach it. The field is
//! invisible and holds the rows that gpui draws, one line each, at the place
//! where gpui draws them. gpui alone edits the text: the field reports which
//! deletion was asked for and where the caret went, and is written again after
//! the next frame.

use std::ops::Range;

use gpui::{Pixels, ShownField, ShownRow};

/// The smallest text iOS does not zoom the page in for.
pub(crate) const FONT_SIZE: f32 = 16.0;
/// Text for a field that does not tell its own, with the caret in the middle.
const FILLER: usize = 40;
/// How long the caret rests before the filler's goes back to the middle.
pub(crate) const FILLER_REST_MS: f64 = 700.0;

/// The field's text and selection, and which text of gpui each line stands for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mirror {
    pub(crate) value: String,
    /// The selection in `value`, in UTF-16 units.
    pub(crate) selection: Range<usize>,
    /// Each line's range in `value`, and in gpui's text. `None` for filler.
    lines: Option<Vec<(Range<usize>, Range<usize>)>>,
}

impl Mirror {
    pub(crate) fn of(field: &ShownField) -> Self {
        let mut value = String::new();
        let mut lines = Vec::with_capacity(field.rows.len());
        let mut at = 0;
        for ShownRow { range, text, .. } in &field.rows {
            if !lines.is_empty() {
                value.push('\n');
                at += 1;
            }
            let end = at + text.encode_utf16().count();
            value.push_str(text);
            lines.push((at..end, range.clone()));
            at = end;
        }
        let mut mirror = Self {
            value,
            selection: 0..0,
            lines: Some(lines),
        };
        mirror.selection = mirror.held(field.selection.start)..mirror.held(field.selection.end);
        mirror
    }

    /// Filler for a field without text to tell: the caret has room on both sides.
    pub(crate) fn filler() -> Self {
        Self {
            value: "n".repeat(FILLER),
            selection: FILLER / 2..FILLER / 2,
            lines: None,
        }
    }

    pub(crate) fn is_filler(&self) -> bool {
        self.lines.is_none()
    }

    /// Gives a caret that went to the start of the filler room again, and
    /// returns where it is now.
    pub(crate) fn make_room(&mut self) -> Option<u32> {
        (self.is_filler() && !self.deletes()).then(|| {
            *self = Self::filler();
            self.selection.start as u32
        })
    }

    /// Where gpui's `offset` is in the field. An offset where a row wraps
    /// belongs to the row it wraps onto, as gpui draws the caret.
    fn held(&self, offset: usize) -> usize {
        let lines = self.lines.as_deref().unwrap_or_default();
        let line = lines
            .iter()
            .rev()
            .find(|(_, text)| text.start <= offset)
            .or(lines.first());
        line.map_or(0, |(held, text)| {
            held.start + offset.saturating_sub(text.start).min(held.len())
        })
    }

    /// Where the field's `offset` is in gpui's text.
    fn told(&self, offset: usize) -> usize {
        let lines = self.lines.as_deref().unwrap_or_default();
        let line = lines
            .iter()
            .rev()
            .find(|(held, _)| held.start <= offset)
            .or(lines.first());
        line.map_or(0, |(held, text)| {
            text.start + offset.saturating_sub(held.start).min(text.len())
        })
    }

    /// Takes in where the keyboard moved the field's selection.
    pub(crate) fn moved(&mut self, selection: Range<usize>) -> Option<Moved> {
        if selection == self.selection {
            return None;
        }
        let before = std::mem::replace(&mut self.selection, selection.clone());
        Some(if self.is_filler() {
            Moved::By(selection.start as isize - before.start as isize)
        } else {
            Moved::To(self.told(selection.start)..self.told(selection.end))
        })
    }

    /// Whether Delete has something to take in the field. iOS asks for nothing
    /// at the start of a field, and does not repeat the key there.
    pub(crate) fn deletes(&self) -> bool {
        self.selection != (0..0)
    }

    /// Whether all of the text is hidden, as a password is.
    pub(crate) fn is_secret(&self) -> bool {
        !self.value.is_empty() && self.value.chars().all(|ch| ch == '•')
    }
}

/// What the keyboard did to the caret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Moved {
    /// The selection is now this range of gpui's text.
    To(Range<usize>),
    /// The caret went this many characters on, in a field without text to tell.
    By(isize),
}

/// The space to add between characters, so that lines as wide as `drawn` rows
/// come out as wide as gpui draws them. `natural` is how wide the browser draws
/// each row without it.
pub(crate) fn letter_spacing(rows: &[ShownRow], natural: impl Fn(&str) -> f32) -> f32 {
    rows.iter()
        .filter(|row| row.width > Pixels::ZERO && !row.text.is_empty())
        .map(|row| {
            let count = row.text.chars().count() as f32;
            (f32::from(row.width) - natural(&row.text)) / count
        })
        .fold(None, |least: Option<f32>, spacing| {
            Some(least.map_or(spacing, |least| least.min(spacing)))
        })
        .unwrap_or(0.0)
        .clamp(-FONT_SIZE / 2.0, FONT_SIZE / 2.0)
}

/// The key that does what the keyboard asks of the field: its name, and whether
/// it takes a whole word.
pub(crate) fn deletion(input_type: &str) -> Option<(&'static str, bool)> {
    Some(match input_type {
        "deleteContentBackward" => ("backspace", false),
        "deleteWordBackward" | "deleteSoftLineBackward" | "deleteHardLineBackward" => {
            ("backspace", true)
        }
        "deleteContentForward" => ("delete", false),
        "deleteWordForward" | "deleteSoftLineForward" | "deleteHardLineForward" => ("delete", true),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, point, px, size};

    fn row(range: Range<usize>, text: &str) -> ShownRow {
        ShownRow {
            range,
            text: text.into(),
            width: px(text.chars().count() as f32 * 8.0),
        }
    }

    fn field(rows: Vec<ShownRow>, selection: Range<usize>) -> ShownField {
        ShownField {
            origin: point(px(20.0), px(300.0)),
            width: px(320.0),
            row_height: px(22.0),
            rows,
            selection,
            selection_bounds: Bounds::new(point(px(20.0), px(300.0)), size(px(1.0), px(22.0))),
        }
    }

    /// "one two three four", wrapped after "two", and a second line "five".
    fn wrapped(selection: Range<usize>) -> Mirror {
        let rows = vec![
            row(0..7, "one two"),
            row(8..18, "three four"),
            row(19..23, "five"),
        ];
        Mirror::of(&field(rows, selection))
    }

    #[test]
    fn each_drawn_row_is_a_line_of_its_own() {
        let mirror = wrapped(23..23);
        assert_eq!(mirror.value, "one two\nthree four\nfive");
        assert_eq!(mirror.selection, 23..23);
    }

    #[test]
    fn the_caret_goes_where_the_keyboard_moved_it() {
        let mut mirror = wrapped(23..23);
        assert_eq!(
            mirror.moved(23..23),
            None,
            "the field's own report of what it was given"
        );
        assert_eq!(mirror.moved(10..10), Some(Moved::To(10..10)));
        assert_eq!(mirror.moved(0..3), Some(Moved::To(0..3)));
        assert_eq!(mirror.moved(0..3), None);
    }

    #[test]
    fn a_row_scrolled_out_of_the_field_counts() {
        // Only the last two rows are on the screen.
        let rows = vec![row(8..18, "three four"), row(19..23, "five")];
        let mut mirror = Mirror::of(&field(rows, 21..21));
        assert_eq!(mirror.value, "three four\nfive");
        assert_eq!(mirror.selection, 13..13);
        assert_eq!(mirror.moved(0..0), Some(Moved::To(8..8)));
        assert_eq!(mirror.moved(15..15), Some(Moved::To(23..23)));
    }

    #[test]
    fn a_word_broken_over_two_rows_loses_no_character() {
        let rows = vec![row(0..5, "abcde"), row(5..8, "fgh")];
        let mut mirror = Mirror::of(&field(rows, 5..5));
        assert_eq!(
            mirror.selection,
            6..6,
            "gpui draws the caret on the lower row"
        );
        assert_eq!(mirror.moved(5..5), Some(Moved::To(5..5)));
        assert_eq!(mirror.moved(7..7), Some(Moved::To(6..6)));
        assert_eq!(mirror.moved(4..4), Some(Moved::To(4..4)));
    }

    #[test]
    fn emoji_count_as_the_browser_counts_them() {
        let rows = vec![row(0..5, "hi 👍"), row(6..12, "नमस्ते")];
        let mut mirror = Mirror::of(&field(rows, 5..5));
        assert_eq!(mirror.selection, 5..5);
        assert_eq!(mirror.moved(6..6), Some(Moved::To(6..6)));
        assert_eq!(mirror.moved(3..3), Some(Moved::To(3..3)));
    }

    #[test]
    fn an_empty_field_has_nothing_to_delete() {
        let mirror = Mirror::of(&field(vec![row(0..0, "")], 0..0));
        assert_eq!((mirror.value.as_str(), mirror.deletes()), ("", false));
        assert!(wrapped(1..1).deletes());
        assert!(wrapped(0..4).deletes(), "a selection from the start");
        assert!(!mirror.is_secret());
        assert!(Mirror::of(&field(vec![row(0..3, "•••")], 3..3)).is_secret());
    }

    #[test]
    fn a_field_without_text_tells_how_far_the_caret_went() {
        let mut mirror = Mirror::filler();
        assert!(mirror.is_filler() && mirror.deletes() && !mirror.is_secret());
        assert_eq!(mirror.make_room(), None, "the caret has room");
        assert_eq!(mirror.moved(17..17), Some(Moved::By(-3)));
        assert_eq!(mirror.moved(19..19), Some(Moved::By(2)));
        assert_eq!(mirror.moved(19..19), None);
        mirror.moved(0..0);
        assert!(!mirror.deletes());
        assert_eq!(mirror.make_room(), Some(20));
        assert!(mirror.deletes());
        assert_eq!(mirror.moved(20..20), None, "putting it back is no move of the caret");
        assert_eq!(Mirror::of(&field(vec![row(0..3, "abc")], 0..0)).make_room(), None, "a real start");
    }

    #[test]
    fn lines_are_spaced_to_what_gpui_draws_and_never_reach_further() {
        let rows = vec![row(0..10, "0123456789"), row(10..14, "wwww")];
        // The browser draws 7 for each digit and 9 for each w; gpui drew 8.
        let natural = |text: &str| {
            text.chars()
                .map(|ch| if ch == 'w' { 9.0 } else { 7.0 })
                .sum()
        };
        assert_eq!(letter_spacing(&rows, natural), -1.0);
        assert_eq!(letter_spacing(&rows[..1], natural), 1.0);
        assert_eq!(letter_spacing(&[row(0..0, "")], natural), 0.0);
    }

    #[test]
    fn a_held_delete_takes_letters_and_then_words() {
        assert_eq!(
            deletion("deleteContentBackward"),
            Some(("backspace", false))
        );
        assert_eq!(deletion("deleteWordBackward"), Some(("backspace", true)));
        assert_eq!(deletion("insertText"), None);
    }
}
