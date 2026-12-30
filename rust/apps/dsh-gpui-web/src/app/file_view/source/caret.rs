//! The caret of the read-only source view: where keys move it, what they
//! select and what they copy. Offsets are UTF-8 bytes.

use std::ops::Range;

/// The rows the text is drawn in.
pub(super) trait Rows {
    fn count(&self) -> usize;
    /// The bytes of one row, without the line break.
    fn range(&self, row: usize) -> Range<usize>;
    /// The row holding the byte at `at`.
    fn row_at(&self, at: usize) -> usize;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Move {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

impl Move {
    pub(super) fn of(key: &str) -> Option<Self> {
        Some(match key {
            "left" => Self::Left,
            "right" => Self::Right,
            "up" => Self::Up,
            "down" => Self::Down,
            "home" => Self::Home,
            "end" => Self::End,
            "pageup" => Self::PageUp,
            "pagedown" => Self::PageDown,
            _ => return None,
        })
    }
}

#[derive(Clone, Default)]
pub(super) struct Caret {
    /// The fixed end and the moving end; `None` until the reader places it.
    ends: Option<(usize, usize)>,
    /// The column that moving up and down aims for.
    column: Option<usize>,
    /// Further equal texts taken one at a time, in the order they were taken.
    more: Vec<Range<usize>>,
}

/// The nearest character boundary at or before `at`.
fn boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Caret {
    pub(super) fn place(&mut self, at: usize, extend: bool) {
        let anchor = match self.ends {
            Some((anchor, _)) if extend => anchor,
            _ => at,
        };
        self.ends = Some((anchor, at));
        self.column = None;
        self.more.clear();
    }

    pub(super) fn select(&mut self, range: Range<usize>) {
        self.ends = Some((range.start, range.end));
        self.column = None;
        self.more.clear();
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Keep the caret inside a text that changed.
    pub(super) fn fit(&mut self, text: &str) {
        if let Some((anchor, head)) = &mut self.ends {
            *anchor = boundary(text, *anchor);
            *head = boundary(text, *head);
        }
        self.more.retain(|range| text.get(range.clone()).is_some());
    }

    pub(super) fn head(&self) -> Option<usize> {
        self.ends.map(|(_, head)| head)
    }

    pub(super) fn range(&self) -> Option<Range<usize>> {
        let (anchor, head) = self.ends?;
        Some(anchor.min(head)..anchor.max(head))
    }

    /// Every selected range, for drawing.
    pub(super) fn selected(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        self.range()
            .into_iter()
            .chain(self.more.iter().cloned())
            .filter(|range| !range.is_empty())
    }

    /// The selection, or else the caret's line.
    pub(super) fn copy(&self, text: &str) -> Option<String> {
        let mut selected: Vec<Range<usize>> = self.selected().collect();
        if selected.is_empty() {
            let at = self.head()?;
            let start = text.get(..at)?.rfind('\n').map_or(0, |found| found + 1);
            let end = text
                .get(at..)?
                .find('\n')
                .map_or(text.len(), |found| at + found);
            return text.get(start..end).map(str::to_owned);
        }
        selected.sort_by_key(|range| range.start);
        let parts: Vec<&str> = selected
            .into_iter()
            .filter_map(|range| text.get(range))
            .collect();
        Some(parts.join("\n"))
    }

    /// Move by a key. `page` is the number of rows on screen.
    pub(super) fn step(
        &mut self,
        to: Move,
        extend: bool,
        page: usize,
        text: &str,
        rows: &impl Rows,
    ) {
        if rows.count() == 0 {
            return;
        }
        let (anchor, head) = self.ends.unwrap_or((0, 0));
        self.more.clear();
        let row = rows.row_at(head);
        let line = rows.range(row);
        let column = self.column.unwrap_or_else(|| {
            text.get(line.start..head)
                .map_or(0, |before| before.chars().count())
        });
        let vertical = |target: usize| {
            let line = rows.range(target.min(rows.count() - 1));
            let part = text.get(line.clone()).unwrap_or_default();
            line.start
                + part
                    .char_indices()
                    .nth(column)
                    .map_or(part.len(), |(at, _)| at)
        };
        let collapsed = (!extend && anchor != head).then_some((anchor.min(head), anchor.max(head)));
        let next = match to {
            Move::Left => collapsed.map_or_else(
                || head - text[..head].chars().next_back().map_or(0, char::len_utf8),
                |(start, _)| start,
            ),
            Move::Right => collapsed.map_or_else(
                || head + text[head..].chars().next().map_or(0, char::len_utf8),
                |(_, end)| end,
            ),
            Move::Up => row.checked_sub(1).map_or(0, vertical),
            Move::Down if row + 1 >= rows.count() => text.len(),
            Move::Down => vertical(row + 1),
            Move::PageUp => vertical(row.saturating_sub(page)),
            Move::PageDown => vertical(row.saturating_add(page)),
            Move::Home => line.start,
            Move::End => line.end,
        };
        let keeps = matches!(to, Move::Up | Move::Down | Move::PageUp | Move::PageDown);
        self.column = keeps.then_some(column);
        self.ends = Some((if extend { anchor } else { next }, next));
    }

    /// Take the word at the caret, then the next equal text on every further
    /// call, going round the end of the file.
    pub(super) fn next_same(&mut self, text: &str) -> Option<usize> {
        let range = self.range()?;
        if range.is_empty() {
            let at = range.start;
            let start = text[..at]
                .char_indices()
                .rev()
                .take_while(|(_, c)| word(*c))
                .last();
            let start = start.map_or(at, |(found, _)| found);
            let end = at + text[at..].find(|c| !word(c)).unwrap_or(text.len() - at);
            if start == end {
                return None;
            }
            self.select(start..end);
            return Some(start);
        }
        let wanted = text.get(range.clone())?;
        let from = self.more.last().map_or(range.end, |last| last.end);
        let taken =
            |start: usize| start == range.start || self.more.iter().any(|one| one.start == start);
        let found = text[from..]
            .match_indices(wanted)
            .map(|(at, _)| from + at)
            .chain(text.match_indices(wanted).map(|(at, _)| at))
            .find(|&start| !taken(start))?;
        self.more.push(found..found + wanted.len());
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Lines(Vec<usize>, usize);

    impl Lines {
        fn of(text: &str) -> Self {
            let starts = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1));
            Self(starts.collect(), text.len())
        }
    }

    impl Rows for Lines {
        fn count(&self) -> usize {
            self.0.len()
        }
        fn range(&self, row: usize) -> Range<usize> {
            self.0[row]..self.0.get(row + 1).map_or(self.1, |next| next - 1)
        }
        fn row_at(&self, at: usize) -> usize {
            self.0.partition_point(|&start| start <= at) - 1
        }
    }

    #[test]
    fn keys_move_and_extend_and_copy_takes_the_line_without_a_selection() {
        let text = "abé\nx\nlong line";
        let rows = Lines::of(text);
        let mut caret = Caret::default();
        assert_eq!(caret.copy(text), None);
        caret.place(4, false);
        assert_eq!(caret.copy(text).as_deref(), Some("abé"));
        // Down through a short line comes back to the same column.
        caret.step(Move::Down, false, 10, text, &rows);
        caret.step(Move::Down, false, 10, text, &rows);
        assert_eq!(caret.head(), Some(rows.range(2).start + 3));
        caret.step(Move::Home, true, 10, text, &rows);
        assert_eq!(caret.copy(text).as_deref(), Some("lon"));
        caret.step(Move::Left, false, 10, text, &rows);
        assert_eq!(caret.head(), Some(rows.range(2).start));
        caret.step(Move::PageUp, false, 10, text, &rows);
        assert_eq!(caret.head(), Some(0));
    }

    #[test]
    fn taking_the_same_text_starts_with_the_word_and_goes_round() {
        let text = "one two one_ one";
        let mut caret = Caret::default();
        caret.place(14, false);
        caret.next_same(text);
        assert_eq!(caret.range(), Some(13..16));
        assert_eq!(caret.next_same(text), Some(0));
        assert_eq!(caret.next_same(text), Some(8));
        assert_eq!(caret.next_same(text), None);
        assert_eq!(caret.selected().count(), 3);
    }
}
