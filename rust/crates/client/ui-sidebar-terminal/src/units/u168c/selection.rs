//! xterm-compatible terminal selection and clipboard semantics.
//!
//! Coordinates are zero-based grid positions in the retained physical-row order used by
//! `TerminalStyledScreen` (scrollback rows first, then viewport rows). Width-zero cells are
//! wide-character continuations exactly as in xterm's buffer.

use dsh_api_terminal_controller::units::u004b::types::{TerminalRow, TerminalStyledScreen};

/// xterm 6's default `wordSeparator` option.
pub const XTERM_WORD_SEPARATOR: &str = " ()[]{}',\"`";
pub const XTERM_MINIMUM_CONTRAST_RATIO: f64 = 4.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct TerminalGridPosition {
    pub row: usize,
    pub col: usize,
}

impl TerminalGridPosition {
    pub const fn new(row: usize, col: usize) -> Self {
        Self { row, col }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TerminalSelectionMode {
    #[default]
    Normal,
    Column,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TerminalCopyLineEnding {
    #[default]
    Unix,
    Windows,
}

impl TerminalCopyLineEnding {
    const fn separator(self) -> &'static str {
        match self {
            Self::Unix => "\n",
            Self::Windows => "\r\n",
        }
    }
}

fn cell_width(cell: &dsh_api_terminal_controller::units::u004b::types::TerminalCell) -> usize {
    if cell.continuation {
        0
    } else {
        cell.width.max(1)
    }
}

fn cell_text_at(row: &TerminalRow, col: usize) -> &str {
    row.cells.get(col).map_or("", |cell| cell.text.as_str())
}

fn cell_width_at(row: &TerminalRow, col: usize) -> usize {
    row.cells.get(col).map_or(1, cell_width)
}

/// xterm `BufferLine.getTrimmedLength`: trailing width-zero/contentless cells do
/// not count, while a wide cell contributes both columns. Styled but otherwise
/// blank cells are still trailing whitespace for copy purposes.
pub fn terminal_row_trimmed_len(row: &TerminalRow) -> usize {
    for (index, cell) in row.cells.iter().enumerate().rev() {
        if !cell.text.is_empty() {
            return index + cell_width(cell);
        }
    }
    0
}

/// xterm `BufferLine.translateToString` over the styled physical row. Missing
/// trailing cells read as spaces; continuation cells read as one whitespace
/// when addressed directly and are skipped when iteration begins on their wide owner.
pub fn terminal_row_text(
    row: &TerminalRow,
    cols: usize,
    trim_right: bool,
    start_col: usize,
    end_col: Option<usize>,
) -> String {
    let mut end = end_col.unwrap_or(cols);
    if trim_right {
        end = end.min(terminal_row_trimmed_len(row));
    }
    let mut col = start_col;
    let mut out = String::new();
    while col < end {
        if let Some(cell) = row.cells.get(col) {
            if cell.text.is_empty() {
                out.push(' ');
            } else {
                out.push_str(&cell.text);
            }
            col += cell_width(cell).max(1);
        } else {
            out.push(' ');
            col += 1;
        }
    }
    out
}

fn ordered(
    start: TerminalGridPosition,
    end: TerminalGridPosition,
) -> (TerminalGridPosition, TerminalGridPosition) {
    if (end.row, end.col) < (start.row, start.col) {
        (end, start)
    } else {
        (start, end)
    }
}

fn row_text_or_empty(
    screen: &TerminalStyledScreen,
    cols: usize,
    row: usize,
    trim_right: bool,
    start_col: usize,
    end_col: Option<usize>,
) -> String {
    screen.rows.get(row).map_or_else(String::new, |line| {
        terminal_row_text(line, cols, trim_right, start_col, end_col)
    })
}

fn is_wrapped(screen: &TerminalStyledScreen, row: usize) -> bool {
    screen.rows.get(row).is_some_and(|line| line.wrapped)
}

/// Clipboard text for an xterm selection. Normal mode joins rows whose
/// `wrapped` bit continues the preceding physical row, trims right whitespace
/// on every physical row, replaces non-breaking spaces with plain spaces, and
/// uses the platform line ending only between logical rows.
pub fn terminal_selection_text(
    screen: &TerminalStyledScreen,
    cols: usize,
    start: TerminalGridPosition,
    end: TerminalGridPosition,
    mode: TerminalSelectionMode,
    line_ending: TerminalCopyLineEnding,
) -> String {
    let (start, end) = ordered(start, end);
    if start == end || start.row >= screen.rows.len() {
        return String::new();
    }
    let end = TerminalGridPosition::new(end.row.min(screen.rows.len().saturating_sub(1)), end.col);
    let mut result: Vec<String> = Vec::new();
    if mode == TerminalSelectionMode::Column {
        if start.col == end.col {
            return String::new();
        }
        let start_col = start.col.min(end.col);
        let end_col = start.col.max(end.col);
        for row in start.row..=end.row {
            result.push(row_text_or_empty(
                screen,
                cols,
                row,
                true,
                start_col,
                Some(end_col),
            ));
        }
    } else {
        let start_row_end = (start.row == end.row).then_some(end.col);
        result.push(row_text_or_empty(
            screen,
            cols,
            start.row,
            true,
            start.col,
            start_row_end,
        ));
        for row in (start.row + 1)..end.row {
            let text = row_text_or_empty(screen, cols, row, true, 0, None);
            if is_wrapped(screen, row) {
                if let Some(previous) = result.last_mut() {
                    previous.push_str(&text);
                }
            } else {
                result.push(text);
            }
        }
        if start.row != end.row {
            let text = row_text_or_empty(screen, cols, end.row, true, 0, Some(end.col));
            if is_wrapped(screen, end.row) {
                if let Some(previous) = result.last_mut() {
                    previous.push_str(&text);
                }
            } else {
                result.push(text);
            }
        }
    }
    result
        .iter()
        .map(|line| line.replace('\u{00a0}', " "))
        .collect::<Vec<_>>()
        .join(line_ending.separator())
}

/// xterm's cell-membership test for normal and column selection rendering.
pub fn terminal_cell_in_selection(
    position: TerminalGridPosition,
    start: TerminalGridPosition,
    end: TerminalGridPosition,
    mode: TerminalSelectionMode,
) -> bool {
    let (start, end) = ordered(start, end);
    if mode == TerminalSelectionMode::Column {
        let left = start.col.min(end.col);
        let right = start.col.max(end.col);
        return position.col >= left
            && position.col < right
            && position.row >= start.row
            && position.row <= end.row;
    }
    (position.row > start.row && position.row < end.row)
        || (start.row == end.row
            && position.row == start.row
            && position.col >= start.col
            && position.col < end.col)
        || (start.row < end.row && position.row == end.row && position.col < end.col)
        || (start.row < end.row && position.row == start.row && position.col >= start.col)
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn utf16_at(text: &str, index: usize) -> Option<u16> {
    text.encode_utf16().nth(index)
}

fn utf16_slice(text: &str, start: usize, end: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let start = start.min(units.len());
    let end = end.min(units.len()).max(start);
    String::from_utf16_lossy(&units[start..end])
}

fn viewport_col_to_character_index(row: &TerminalRow, x: usize) -> isize {
    let mut char_index = x as isize;
    for i in 0..=x {
        let width = cell_width_at(row, i);
        let length = utf16_len(cell_text_at(row, i));
        if width == 0 {
            char_index -= 1;
        } else if length > 1 && x != i {
            char_index += length as isize - 1;
        }
    }
    char_index
}

fn cell_codepoint_at(row: &TerminalRow, col: usize) -> u32 {
    cell_text_at(row, col).chars().next().map_or(0, u32::from)
}

fn is_word_separator(row: &TerminalRow, col: usize, separators: &str) -> bool {
    if cell_width_at(row, col) == 0 {
        return false;
    }
    let text = cell_text_at(row, col);
    if text.is_empty() {
        return true;
    }
    text.chars()
        .next()
        .is_some_and(|ch| separators.contains(ch))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WordPosition {
    start: isize,
    length: isize,
}

#[allow(clippy::too_many_arguments)]
fn word_at_recursive(
    screen: &TerminalStyledScreen,
    cols: usize,
    position: TerminalGridPosition,
    allow_whitespace_only: bool,
    follow_wrapped_above: bool,
    follow_wrapped_below: bool,
    separators: &str,
) -> Option<WordPosition> {
    if position.col >= cols {
        return None;
    }
    let row = screen.rows.get(position.row)?;
    let line = terminal_row_text(row, cols, false, 0, None);
    let line_len = utf16_len(&line) as isize;

    let mut start_index = viewport_col_to_character_index(row, position.col);
    let mut end_index = start_index;
    let char_offset = position.col as isize - start_index;
    let mut left_wide_chars = 0isize;
    let mut right_wide_chars = 0isize;
    let mut left_long_offset = 0isize;
    let mut right_long_offset = 0isize;

    if start_index >= 0 && utf16_at(&line, start_index as usize) == Some(u32::from(' ') as u16) {
        while start_index > 0
            && utf16_at(&line, (start_index - 1) as usize) == Some(u32::from(' ') as u16)
        {
            start_index -= 1;
        }
        while end_index < line_len
            && utf16_at(&line, (end_index + 1) as usize) == Some(u32::from(' ') as u16)
        {
            end_index += 1;
        }
    } else {
        let mut start_col = position.col as isize;
        let mut end_col = position.col as isize;
        if cell_width_at(row, start_col as usize) == 0 {
            left_wide_chars += 1;
            start_col -= 1;
        }
        if cell_width_at(row, end_col as usize) == 2 {
            right_wide_chars += 1;
            end_col += 1;
        }
        let length = utf16_len(cell_text_at(row, end_col as usize)) as isize;
        if length > 1 {
            right_long_offset += length - 1;
            end_index += length - 1;
        }

        while start_col > 0
            && start_index > 0
            && !is_word_separator(row, (start_col - 1) as usize, separators)
        {
            let width = cell_width_at(row, (start_col - 1) as usize);
            let length = utf16_len(cell_text_at(row, (start_col - 1) as usize)) as isize;
            if width == 0 {
                left_wide_chars += 1;
                start_col -= 1;
            } else if length > 1 {
                left_long_offset += length - 1;
                start_index -= length - 1;
            }
            start_index -= 1;
            start_col -= 1;
        }
        while end_col < cols as isize
            && end_index + 1 < line_len
            && !is_word_separator(row, (end_col + 1) as usize, separators)
        {
            let width = cell_width_at(row, (end_col + 1) as usize);
            let length = utf16_len(cell_text_at(row, (end_col + 1) as usize)) as isize;
            if width == 2 {
                right_wide_chars += 1;
                end_col += 1;
            } else if length > 1 {
                right_long_offset += length - 1;
                end_index += length - 1;
            }
            end_index += 1;
            end_col += 1;
        }
    }

    end_index += 1;
    let mut start = start_index + char_offset - left_wide_chars + left_long_offset;
    let mut length = (cols as isize).min(
        end_index - start_index + left_wide_chars + right_wide_chars
            - left_long_offset
            - right_long_offset,
    );

    if !allow_whitespace_only
        && start_index >= 0
        && end_index >= start_index
        && utf16_slice(&line, start_index as usize, end_index as usize)
            .trim()
            .is_empty()
    {
        return None;
    }

    if follow_wrapped_above
        && start == 0
        && cell_codepoint_at(row, 0) != u32::from(' ')
        && row.wrapped
        && position.row > 0
        && screen.rows.get(position.row - 1).is_some_and(|previous| {
            cell_codepoint_at(previous, cols.saturating_sub(1)) != u32::from(' ')
        })
    {
        if let Some(previous_word) = word_at_recursive(
            screen,
            cols,
            TerminalGridPosition::new(position.row - 1, cols.saturating_sub(1)),
            false,
            true,
            false,
            separators,
        ) {
            let offset = cols as isize - previous_word.start;
            start -= offset;
            length += offset;
        }
    }

    if follow_wrapped_below
        && start + length == cols as isize
        && cell_codepoint_at(row, cols.saturating_sub(1)) != u32::from(' ')
        && screen
            .rows
            .get(position.row + 1)
            .is_some_and(|next| next.wrapped && cell_codepoint_at(next, 0) != u32::from(' '))
    {
        if let Some(next_word) = word_at_recursive(
            screen,
            cols,
            TerminalGridPosition::new(position.row + 1, 0),
            false,
            false,
            true,
            separators,
        ) {
            length += next_word.length;
        }
    }

    Some(WordPosition { start, length })
}

/// Compute the selection produced by xterm's double-click word selection. The
/// returned end is the model end after `selectionStartLength` wrapping across
/// terminal columns, so copying it through `terminal_selection_text` reproduces
/// xterm's clipboard text.
pub fn terminal_word_selection(
    screen: &TerminalStyledScreen,
    cols: usize,
    position: TerminalGridPosition,
    allow_whitespace_only: bool,
) -> Option<(TerminalGridPosition, TerminalGridPosition)> {
    if cols == 0 {
        return None;
    }
    let word = word_at_recursive(
        screen,
        cols,
        position,
        allow_whitespace_only,
        true,
        true,
        XTERM_WORD_SEPARATOR,
    )?;
    let mut start_col = word.start;
    let mut start_row = position.row as isize;
    while start_col < 0 {
        start_col += cols as isize;
        start_row -= 1;
    }
    if start_row < 0 || word.length <= 0 {
        return None;
    }
    let start = TerminalGridPosition::new(start_row as usize, start_col as usize);
    let end = selection_end_for_length(start, word.length as usize, cols);
    Some((start, end))
}

/// xterm `SelectionModel.finalSelectionEnd` for a start plus positive length,
/// including its special handling of a selection ending exactly on the right edge.
pub fn selection_end_for_length(
    start: TerminalGridPosition,
    length: usize,
    cols: usize,
) -> TerminalGridPosition {
    if cols == 0 {
        return start;
    }
    let start_plus_length = start.col + length;
    if start_plus_length > cols {
        if start_plus_length % cols == 0 {
            return TerminalGridPosition::new(start.row + start_plus_length / cols - 1, cols);
        }
        return TerminalGridPosition::new(
            start.row + start_plus_length / cols,
            start_plus_length % cols,
        );
    }
    TerminalGridPosition::new(start.row, start_plus_length)
}

/// xterm triple-click line selection over the complete wrapped-row range.
pub fn terminal_line_selection(
    screen: &TerminalStyledScreen,
    cols: usize,
    row: usize,
) -> Option<(TerminalGridPosition, TerminalGridPosition)> {
    if row >= screen.rows.len() || cols == 0 {
        return None;
    }
    let mut first = row;
    let mut last = row;
    while first > 0 && screen.rows.get(first).is_some_and(|line| line.wrapped) {
        first -= 1;
    }
    while last + 1 < screen.rows.len() && screen.rows.get(last + 1).is_some_and(|line| line.wrapped)
    {
        last += 1;
    }
    let length = cols * (last - first) + cols;
    let start = TerminalGridPosition::new(first, 0);
    Some((start, selection_end_for_length(start, length, cols)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_api_terminal_controller::units::u004b::types::{TerminalCell, TerminalRow};

    fn cell(text: &str) -> TerminalCell {
        TerminalCell {
            text: text.into(),
            width: 1,
            continuation: false,
            style: Default::default(),
        }
    }

    fn row(text: &str, wrapped: bool) -> TerminalRow {
        TerminalRow {
            cells: text
                .chars()
                .map(|ch| {
                    let mut result = cell("");
                    if ch != ' ' {
                        result.text = ch.to_string();
                    }
                    result
                })
                .collect(),
            wrapped,
        }
    }

    fn screen(rows: Vec<TerminalRow>) -> TerminalStyledScreen {
        TerminalStyledScreen {
            rows,
            scrollback_len: 0,
            cursor_row: 0,
            cursor_col: 0,
            cursor_hidden: true,
        }
    }

    #[test]
    fn normal_copy_joins_wrapped_rows_trims_right_and_uses_platform_newlines() {
        let screen = screen(vec![
            row("hello   ", false),
            row("world  ", true),
            row("next", false),
        ]);
        assert_eq!(
            terminal_selection_text(
                &screen,
                8,
                TerminalGridPosition::new(0, 0),
                TerminalGridPosition::new(2, 4),
                TerminalSelectionMode::Normal,
                TerminalCopyLineEnding::Unix,
            ),
            "helloworld\nnext"
        );
        assert!(
            terminal_selection_text(
                &screen,
                8,
                TerminalGridPosition::new(0, 0),
                TerminalGridPosition::new(2, 1),
                TerminalSelectionMode::Normal,
                TerminalCopyLineEnding::Windows,
            )
            .contains("\r\n")
        );
    }

    #[test]
    fn copy_replaces_nbsp_and_column_selection_uses_independent_columns() {
        let mut nbsp = row("a", false);
        nbsp.cells.push(cell("\u{00a0}"));
        let screen = screen(vec![nbsp, row("xy", false)]);
        assert_eq!(
            terminal_selection_text(
                &screen,
                4,
                TerminalGridPosition::new(0, 1),
                TerminalGridPosition::new(1, 2),
                TerminalSelectionMode::Normal,
                TerminalCopyLineEnding::Unix,
            ),
            " \nxy"
        );
        assert_eq!(
            terminal_selection_text(
                &screen,
                4,
                TerminalGridPosition::new(0, 0),
                TerminalGridPosition::new(1, 1),
                TerminalSelectionMode::Column,
                TerminalCopyLineEnding::Unix,
            ),
            "a\nx"
        );
    }

    #[test]
    fn word_selection_uses_xterm_default_separators() {
        let screen = screen(vec![row("echo alpha-beta --flag", false)]);
        let (start, end) =
            terminal_word_selection(&screen, 30, TerminalGridPosition::new(0, 7), false)
                .expect("word");
        assert_eq!((start.row, start.col, end.row, end.col), (0, 5, 0, 15));
        assert_eq!(
            terminal_selection_text(
                &screen,
                30,
                start,
                end,
                TerminalSelectionMode::Normal,
                TerminalCopyLineEnding::Unix,
            ),
            "alpha-beta"
        );
    }

    #[test]
    fn line_selection_covers_complete_wrapped_logical_line() {
        let screen = screen(vec![
            row("aa", false),
            row("bb", true),
            row("cc", true),
            row("dd", false),
        ]);
        let (start, end) = terminal_line_selection(&screen, 2, 1).expect("line");
        assert_eq!((start.row, start.col), (0, 0));
        assert_eq!((end.row, end.col), (2, 2));
    }

    #[test]
    fn selection_end_at_exact_right_edge_does_not_include_next_line_end() {
        assert_eq!(
            selection_end_for_length(TerminalGridPosition::new(2, 1), 7, 4),
            TerminalGridPosition::new(3, 4)
        );
        assert_eq!(
            selection_end_for_length(TerminalGridPosition::new(2, 1), 8, 4),
            TerminalGridPosition::new(4, 1)
        );
    }
}
