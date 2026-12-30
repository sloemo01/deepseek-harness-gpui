//! Where the rows of a previewed file are, and how tall they are. A row is a
//! line, or a part of a very long line, so that no frame shapes a text without
//! bound.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::SharedString;

use super::super::{DiffLine, diff_lines};
use super::caret::Rows;

/// The most bytes of a line that one row holds.
pub(in crate::app) const MAX_ROW_BYTES: usize = 2048;
/// Rows summed together, so that finding a height reads few of them.
const BLOCK: usize = 256;

#[derive(Default)]
pub(in crate::app) struct Index {
    /// Tells one build from another.
    pub(in crate::app) id: u64,
    /// The build whose text this one only adds to.
    pub(in crate::app) extends: Option<u64>,
    pub(in crate::app) text: SharedString,
    /// Whether the lines were marked as those of a `.diff` file.
    pub(super) marked: bool,
    starts: Vec<u32>,
    /// The rows that go on with the line of the row before.
    continued: Vec<u32>,
    /// How many character cells wide each row is.
    columns: Vec<u16>,
    widest: usize,
    /// What each line of a `.diff` file is.
    diff: Option<Vec<DiffLine>>,
}

/// Character cells, taking East Asian and emoji characters for two.
fn cells(part: &str) -> u16 {
    let cells: usize = part
        .chars()
        .map(|c| match c {
            '\t' => 4,
            c if (c as u32) < 0x1100 => 1,
            _ => 2,
        })
        .sum();
    cells.min(usize::from(u16::MAX)) as u16
}

impl Index {
    /// Read `text`. `before` is the build shown so far.
    pub(super) fn build(
        text: SharedString,
        marked: bool,
        before: Option<(u64, SharedString)>,
    ) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let extends = before
            .filter(|(_, old)| text.starts_with(old.as_str()))
            .map(|(id, _)| id);
        let mut index = Index {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            extends,
            marked,
            diff: marked.then(|| diff_lines(text.split('\n'))),
            ..Index::default()
        };
        let mut start = 0;
        for line in text.split('\n') {
            let mut from = 0;
            loop {
                let mut to = line.len().min(from + MAX_ROW_BYTES);
                while !line.is_char_boundary(to) {
                    to -= 1;
                }
                if from > 0 {
                    index.continued.push(index.starts.len() as u32);
                }
                let width = cells(&line[from..to]);
                if index
                    .columns
                    .get(index.widest)
                    .is_none_or(|&widest| width > widest)
                {
                    index.widest = index.columns.len();
                }
                index.starts.push((start + from) as u32);
                index.columns.push(width);
                from = to;
                if from >= line.len() {
                    break;
                }
            }
            start += line.len() + 1;
        }
        index.text = text;
        index
    }

    /// The number of rows.
    pub(in crate::app) fn count(&self) -> usize {
        self.starts.len()
    }

    /// The bytes of a row, without the line break.
    pub(in crate::app) fn range(&self, row: usize) -> Range<usize> {
        let start = self.starts[row] as usize;
        let end = match self.starts.get(row + 1) {
            Some(&next) if self.continues(row + 1) => next as usize,
            Some(&next) => next as usize - 1,
            None => self.text.len(),
        };
        start..end
    }

    /// The row holding the byte at `at`.
    pub(in crate::app) fn row_at(&self, at: usize) -> usize {
        self.starts
            .partition_point(|&start| start as usize <= at)
            .saturating_sub(1)
    }

    /// The line of the text, counted from zero, that `row` shows.
    pub(in crate::app) fn line_of(&self, row: usize) -> usize {
        row - self.continued.partition_point(|&at| at as usize <= row)
    }

    /// The first row of a line.
    pub(in crate::app) fn row_of_line(&self, line: usize) -> usize {
        // A continuation at row `r` after `i` others belongs to line `r - i - 1`.
        let (mut low, mut high) = (0, self.continued.len());
        while low < high {
            let middle = (low + high) / 2;
            if self.continued[middle] as usize - middle <= line {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        (line + low).min(self.starts.len().saturating_sub(1))
    }

    pub(in crate::app) fn continues(&self, row: usize) -> bool {
        u32::try_from(row).is_ok_and(|row| self.continued.binary_search(&row).is_ok())
    }

    /// Whether the row holds its whole line.
    pub(super) fn whole(&self, row: usize) -> bool {
        !self.continues(row) && !self.continues(row + 1)
    }

    /// The row with its line break.
    pub(super) fn with_break(&self, row: usize) -> &str {
        let start = self.starts[row] as usize;
        let end = self
            .starts
            .get(row + 1)
            .map_or(self.text.len(), |&next| next as usize);
        &self.text[start..end]
    }

    pub(in crate::app) fn widest(&self) -> usize {
        self.widest
    }

    pub(in crate::app) fn diff_line(&self, row: usize) -> Option<DiffLine> {
        self.diff.as_ref().map(|kinds| kinds[self.line_of(row)])
    }

    pub(in crate::app) fn part(&self, row: usize) -> &str {
        &self.text[self.range(row)]
    }

    /// Byte offset of a row and a byte index in that row.
    pub(in crate::app) fn offset(&self, (row, index): (usize, usize)) -> Option<usize> {
        if row >= self.count() {
            return None;
        }
        let range = self.range(row);
        Some(range.start + index.min(range.len()))
    }
}

impl Rows for Index {
    fn count(&self) -> usize {
        Index::count(self)
    }

    fn range(&self, row: usize) -> Range<usize> {
        Index::range(self, row)
    }

    fn row_at(&self, at: usize) -> usize {
        Index::row_at(self, at)
    }
}

/// Heights of the rows, counted in text lines. Without wrapping every row is
/// one. A wrapped row is taken from its width until it has been drawn.
#[derive(Default)]
pub(super) struct Heights {
    /// Character cells in one text line; zero without wrapping.
    pub(super) cells: usize,
    count: usize,
    /// Text lines before each block of rows, and after the last one.
    blocks: Vec<usize>,
    measured: HashMap<usize, u16>,
}

impl Heights {
    fn estimate(&self, index: &Index, row: usize) -> usize {
        usize::from(index.columns[row]).div_ceil(self.cells).max(1)
    }

    fn of(&self, index: &Index, row: usize) -> usize {
        self.measured
            .get(&row)
            .map_or_else(|| self.estimate(index, row), |&lines| usize::from(lines))
    }

    pub(super) fn reset(&mut self, index: &Index, cells: usize) {
        self.cells = cells;
        self.count = index.count();
        self.measured.clear();
        self.blocks.clear();
        if cells == 0 {
            return;
        }
        let mut total = 0;
        for row in 0..self.count {
            if row % BLOCK == 0 {
                self.blocks.push(total);
            }
            total += self.estimate(index, row);
        }
        self.blocks.push(total);
    }

    /// Text lines before `row`.
    pub(super) fn before(&self, index: &Index, row: usize) -> usize {
        let row = row.min(self.count);
        if self.cells == 0 {
            return row;
        }
        if row == self.count {
            return self.blocks.last().copied().unwrap_or_default();
        }
        let block = row / BLOCK;
        self.blocks[block]
            + (block * BLOCK..row)
                .map(|row| self.of(index, row))
                .sum::<usize>()
    }

    /// Text lines before `row` as a fresh reading of the file counts them.
    pub(super) fn estimated_before(&self, index: &Index, row: usize) -> usize {
        if self.cells == 0 {
            return row;
        }
        (0..row.min(self.count))
            .map(|row| self.estimate(index, row))
            .sum()
    }

    /// The row holding the text line `line`.
    pub(super) fn row_at(&self, index: &Index, line: usize) -> usize {
        if self.cells == 0 || self.count == 0 {
            return line.min(self.count.saturating_sub(1));
        }
        let starts = &self.blocks[..self.blocks.len() - 1];
        let block = starts
            .partition_point(|&before| before <= line)
            .saturating_sub(1);
        let mut before = self.blocks[block];
        for row in block * BLOCK..self.count {
            before += self.of(index, row);
            if before > line {
                return row;
            }
        }
        self.count - 1
    }

    /// Whether a drawn row is as tall as counted; otherwise take its height.
    pub(super) fn measure(&mut self, index: &Index, row: usize, lines: usize) -> bool {
        if self.cells == 0 || row >= self.count {
            return false;
        }
        let was = self.of(index, row);
        let lines = lines.clamp(1, usize::from(u16::MAX));
        if was == lines {
            return false;
        }
        self.measured.insert(row, lines as u16);
        for before in &mut self.blocks[row / BLOCK + 1..] {
            *before = *before + lines - was;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_line_is_several_rows_and_keeps_its_number_and_text() {
        let long = "é".repeat(MAX_ROW_BYTES);
        let text = format!("a\n{long}\nb\n");
        let index = Index::build(text.clone().into(), false, None);
        assert_eq!(index.count(), 5);
        assert_eq!(
            (0..5).map(|row| index.line_of(row)).collect::<Vec<_>>(),
            [0, 1, 1, 2, 3]
        );
        assert_eq!(
            (0..4)
                .map(|line| index.row_of_line(line))
                .collect::<Vec<_>>(),
            [0, 1, 3, 4]
        );
        assert!((0..5).all(|row| index.part(row).len() <= MAX_ROW_BYTES));
        assert_eq!(format!("{}{}", index.part(1), index.part(2)), long);
        // A selection across the parts takes the line as it is written.
        let (from, to) = (index.offset((0, 0)).unwrap(), index.offset((3, 1)).unwrap());
        assert_eq!(&text[from..to], format!("a\n{long}\nb"));
    }

    #[test]
    fn wrapped_rows_are_as_tall_as_their_width_until_they_are_drawn() {
        let text = "x".repeat(25) + &"\ny".repeat(600);
        let index = Index::build(text.into(), false, None);
        let mut heights = Heights::default();
        heights.reset(&index, 10);
        assert_eq!(
            (heights.before(&index, 1), heights.before(&index, 601)),
            (3, 603)
        );
        assert_eq!(
            (heights.row_at(&index, 2), heights.row_at(&index, 3)),
            (0, 1)
        );
        assert!(heights.measure(&index, 0, 4));
        assert!(!heights.measure(&index, 0, 4));
        assert_eq!(heights.before(&index, 600), 603);
        assert_eq!(heights.row_at(&index, 603), 600);
        heights.reset(&index, 0);
        assert_eq!(heights.before(&index, 600), 600);
    }
}
