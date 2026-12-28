//! Client-side terminal emulation shared by the native and browser shells.
//!
//! The Host sends a snapshot as replayable ANSI and then raw output, so one
//! parser covers the first paint, live output and reconnects. Presentation
//! reads styled physical rows out of it.

use std::num::NonZeroU16;
use std::ops::Range;

use dsh_api_terminal_controller::units::u004b::types::{
    TerminalCell, TerminalCellColor, TerminalCellStyle, TerminalRow, TerminalStyledScreen,
};

use super::theme::TerminalTheme;

/// OSC observations needed by presentation but not applied to vt100's cell grid.
/// Color programs use OSC 4/10-12/104/110-112; xterm observes the same commands
/// without letting them replace product defaults.
#[derive(Default)]
struct TerminalCallbacks {
    theme: TerminalTheme,
}

impl vt100::Callbacks for TerminalCallbacks {
    fn unhandled_osc(&mut self, _: &mut vt100::Screen, params: &[&[u8]]) {
        let Some((code, data)) = params.split_first() else {
            return;
        };
        let Ok(code) = std::str::from_utf8(code).unwrap_or("").parse::<u16>() else {
            return;
        };
        let data = data
            .iter()
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect::<Vec<_>>()
            .join(";");
        self.theme.osc(code, &data);
    }
}

fn convert_color(color: vt100::Color) -> TerminalCellColor {
    match color {
        vt100::Color::Default => TerminalCellColor::Default,
        vt100::Color::Idx(index) => TerminalCellColor::Indexed { index },
        vt100::Color::Rgb(red, green, blue) => TerminalCellColor::Rgb { red, green, blue },
    }
}

fn capture_row(screen: &vt100::Screen, row: u16, cols: u16) -> TerminalRow {
    let mut cells = Vec::with_capacity(usize::from(cols));
    for col in 0..cols {
        let Some(cell) = screen.cell(row, col) else {
            continue;
        };
        cells.push(TerminalCell {
            text: cell.contents().to_owned(),
            width: if cell.is_wide() { 2 } else { 1 },
            continuation: cell.is_wide_continuation(),
            style: TerminalCellStyle {
                foreground: convert_color(cell.fgcolor()),
                background: convert_color(cell.bgcolor()),
                bold: cell.bold(),
                dim: cell.dim(),
                italic: cell.italic(),
                underline: cell.underline(),
                inverse: cell.inverse(),
            },
        });
    }
    while cells.last().is_some_and(|cell| {
        cell.text.is_empty() && !cell.continuation && cell.style == TerminalCellStyle::default()
    }) {
        cells.pop();
    }
    TerminalRow {
        cells,
        wrapped: screen.row_wrapped(row),
    }
}

/// One terminal screen with bounded scrollback.
pub struct TerminalEmulator {
    parser: vt100::Parser<TerminalCallbacks>,
}

fn dimension(value: usize, minimum: u16) -> NonZeroU16 {
    let value = u16::try_from(value).unwrap_or(u16::MAX).max(minimum);
    NonZeroU16::new(value).unwrap_or(NonZeroU16::MIN)
}

impl TerminalEmulator {
    pub fn new(cols: usize, rows: usize, scrollback: usize) -> Self {
        Self {
            parser: vt100::Parser::new_with_callbacks(
                dimension(rows, 1),
                dimension(cols, 2),
                scrollback,
                TerminalCallbacks::default(),
            ),
        }
    }

    pub fn process(&mut self, output: &[u8]) {
        self.parser.process(output);
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.parser.set_size(dimension(rows, 1), dimension(cols, 2));
    }

    /// Colors set by the running program through OSC commands.
    pub fn theme(&self) -> &TerminalTheme {
        &self.parser.callbacks().theme
    }

    /// `(columns, rows)` of the viewport.
    pub fn size(&self) -> (usize, usize) {
        let (rows, cols) = self.parser.screen().size();
        (usize::from(cols.get()), usize::from(rows.get()))
    }

    pub fn scrollback_len(&self) -> usize {
        self.parser.screen().scrollback_len()
    }

    /// Physical rows retained, scrollback first.
    pub fn row_count(&self) -> usize {
        self.scrollback_len() + self.size().1
    }

    /// Absolute `(row, column)` of the cursor, and whether the program hid it.
    pub fn cursor(&self) -> (usize, usize, bool) {
        let screen = self.parser.screen();
        let (row, col) = screen.cursor_position();
        (
            screen.scrollback_len() + usize::from(row),
            usize::from(col),
            screen.hide_cursor(),
        )
    }

    pub fn application_cursor(&self) -> bool {
        self.parser.screen().application_cursor()
    }

    pub fn bracketed_paste(&self) -> bool {
        self.parser.screen().bracketed_paste()
    }

    /// Whether a full-screen program such as a pager or editor is drawing.
    pub fn alternate_screen(&self) -> bool {
        self.parser.screen().alternate_screen()
    }

    /// Plain text of the viewport.
    pub fn contents(&self) -> String {
        self.parser.screen().contents()
    }

    /// Styled physical rows `range`, restoring the live viewport before returning.
    pub fn rows(&mut self, range: Range<usize>) -> Vec<TerminalRow> {
        let (cols, viewport) = self.size();
        let cols = cols as u16;
        let scrollback = self.scrollback_len();
        let end = range.end.min(scrollback + viewport);
        let mut rows = Vec::with_capacity(end.saturating_sub(range.start));
        let mut next = range.start;
        while next < end {
            // Viewport row `r` shows absolute row `scrollback - offset + r`.
            let offset = scrollback.saturating_sub(next);
            self.parser.screen_mut().set_scrollback(offset);
            let top = scrollback - offset;
            let last = end.min(top + viewport);
            for row in next..last {
                rows.push(capture_row(self.parser.screen(), (row - top) as u16, cols));
            }
            next = last;
        }
        self.parser.screen_mut().set_scrollback(0);
        rows
    }

    /// Every retained row with the cursor position.
    pub fn styled_screen(&mut self) -> TerminalStyledScreen {
        let (cursor_row, cursor_col, cursor_hidden) = self.cursor();
        TerminalStyledScreen {
            rows: self.rows(0..self.row_count()),
            scrollback_len: self.scrollback_len(),
            cursor_row,
            cursor_col,
            cursor_hidden,
        }
    }

    /// ANSI encoding of the screen including retained scrollback.
    pub fn encoded_screen(&self) -> String {
        let mut encoded = String::new();
        let mut capture = vt100::capture::BasicFormattedCaptureState::new();
        let _ = self.parser.screen().write_contents_formatted_basic(
            &mut encoded,
            vt100::capture::BasicFormattedCaptureRange::Full(&mut capture),
        );
        encoded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_text(row: &TerminalRow) -> String {
        row.cells
            .iter()
            .filter(|cell| !cell.continuation)
            .map(|cell| {
                if cell.text.is_empty() {
                    " ".to_owned()
                } else {
                    cell.text.clone()
                }
            })
            .collect::<String>()
            .trim_end()
            .to_owned()
    }

    #[test]
    fn styled_capture_preserves_sgr_cells_scrollback_order_and_absolute_cursor() {
        let mut emulator = TerminalEmulator::new(12, 3, 8);
        emulator.process(b"\x1b[31mred\x1b[0m\r\n");
        for index in 0..6 {
            emulator.process(format!("line{index}\r\n").as_bytes());
        }

        let screen = emulator.styled_screen();
        assert!(screen.scrollback_len > 0);
        let texts: Vec<String> = screen.rows.iter().map(row_text).collect();
        let red = texts.iter().position(|text| text.starts_with("red"));
        let line_zero = texts.iter().position(|text| text.starts_with("line0"));
        let line_five = texts.iter().position(|text| text.starts_with("line5"));
        assert!(red < line_zero && line_zero < line_five, "{texts:?}");
        let red_row = &screen.rows[red.expect("red scrollback row")];
        assert!(red_row.cells.iter().any(|cell| {
            cell.text == "r" && cell.style.foreground == TerminalCellColor::Indexed { index: 1 }
        }));
        let red_letters: Vec<_> = red_row
            .cells
            .iter()
            .filter(|cell| !cell.text.is_empty())
            .take(3)
            .collect();
        assert_eq!(
            red_letters
                .iter()
                .map(|cell| cell.text.as_str())
                .collect::<String>(),
            "red"
        );
        assert!(
            red_letters
                .iter()
                .all(|cell| { cell.style.foreground == TerminalCellColor::Indexed { index: 1 } })
        );

        assert_eq!(screen.cursor_row, emulator.cursor().0);
    }

    #[test]
    fn styled_capture_preserves_sgr_colors_encoded_output_and_scrollback() {
        let mut parser = TerminalEmulator::new(40, 5, 20);
        parser.process(b"\x1b[31mred\x1b[0m plain\r\n");
        for line in 1..=12 {
            parser.process(format!("line{line}\r\n").as_bytes());
        }
        let styled = parser.styled_screen();
        assert!(styled.scrollback_len > 0);
        assert!(styled.rows.len() > 5);
        let red = styled
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .find(|cell| cell.text.contains('r'))
            .expect("red cell");
        assert_eq!(
            red.style.foreground,
            TerminalCellColor::Indexed { index: 1 }
        );
        assert_eq!(styled.cursor_row, styled.scrollback_len + 4);
        let encoded = parser.encoded_screen();
        assert!(encoded.contains("\x1b[31m"));
        assert!(encoded.contains("line1"));
        assert!(encoded.contains("line12"));
    }

    #[test]
    fn osc_palette_sequences_update_the_terminal_theme() {
        let mut parser = TerminalEmulator::new(40, 5, 20);
        parser.process(b"\x1b]4;1;rgb:f/0/0\x07");
        assert_eq!(
            parser.theme().indexed.get(&1).map(String::as_str),
            Some("#ff0000")
        );
    }

    #[test]
    fn oracle_derived_rendering_fixtures_match_styled_capture() {
        #[derive(serde::Deserialize)]
        struct FixtureExpect {
            scrollback: Option<bool>,
            #[serde(rename = "encodedContains")]
            encoded_contains: Option<Vec<String>>,
            #[serde(rename = "firstCellText")]
            first_cell_text: Option<String>,
            #[serde(rename = "firstCellIndexedForeground")]
            first_cell_indexed_foreground: Option<u8>,
            #[serde(rename = "firstCellInverse")]
            first_cell_inverse: Option<bool>,
            #[serde(rename = "themeIndexed1")]
            theme_indexed_1: Option<String>,
        }
        #[derive(serde::Deserialize)]
        struct FixtureCase {
            name: String,
            rows: usize,
            cols: usize,
            scrollback: usize,
            input: String,
            expect: FixtureExpect,
        }
        #[derive(serde::Deserialize)]
        struct Fixtures {
            cases: Vec<FixtureCase>,
        }
        let fixtures: Fixtures =
            serde_json::from_str(include_str!("terminal_rendering_fixtures.json"))
                .expect("terminal rendering fixtures parse");
        assert_eq!(fixtures.cases.len(), 3);
        for case in fixtures.cases {
            let mut parser = TerminalEmulator::new(case.cols, case.rows, case.scrollback);
            parser.process(case.input.as_bytes());
            let styled = parser.styled_screen();
            let encoded = parser.encoded_screen();
            if case.expect.scrollback.unwrap_or(false) {
                assert!(styled.scrollback_len > 0, "{}", case.name);
                assert!(styled.rows.len() > case.rows, "{}", case.name);
            }
            for expected in case.expect.encoded_contains.unwrap_or_default() {
                assert!(
                    encoded.contains(&expected),
                    "{} missing {expected:?}",
                    case.name
                );
            }
            if let Some(text) = case.expect.first_cell_text {
                assert_eq!(styled.rows[0].cells[0].text, text, "{}", case.name);
            }
            if let Some(index) = case.expect.first_cell_indexed_foreground {
                assert_eq!(
                    styled.rows[0].cells[0].style.foreground,
                    TerminalCellColor::Indexed { index },
                    "{}",
                    case.name
                );
            }
            if let Some(inverse) = case.expect.first_cell_inverse {
                assert_eq!(
                    styled.rows[0].cells[0].style.inverse, inverse,
                    "{}",
                    case.name
                );
            }
            if let Some(color) = case.expect.theme_indexed_1 {
                assert_eq!(
                    parser.theme().indexed.get(&1).map(String::as_str),
                    Some(color.as_str()),
                    "{}",
                    case.name
                );
            }
        }
    }

    #[test]
    fn scrollback_capacity_bounds_retained_rows_under_output_growth() {
        let mut parser = TerminalEmulator::new(40, 5, 20);
        for line in 0..1_000 {
            parser.process(format!("line{line}\r\n").as_bytes());
        }
        let styled = parser.styled_screen();
        assert_eq!(styled.scrollback_len, 20);
        assert_eq!(styled.rows.len(), 25);
    }

    #[test]
    fn a_row_window_matches_the_same_rows_of_the_full_capture() {
        let mut emulator = TerminalEmulator::new(20, 4, 30);
        for line in 0..25 {
            emulator.process(format!("line{line}\r\n").as_bytes());
        }
        let all = emulator.styled_screen().rows;
        assert_eq!(all.len(), emulator.row_count());
        for (start, end) in [(0, 3), (5, 14), (20, all.len()), (all.len() - 2, all.len() + 9)] {
            assert_eq!(emulator.rows(start..end), all[start..end.min(all.len())]);
        }
    }
}
