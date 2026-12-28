//! What the changes view draws of one file: numbered lines, pairs of lines,
//! and the notes between them.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::code_highlighting::language_for_path;
use dsh_experimental_client_ui_forge::units::u044::types::{DiffSide, ForgeDiffFile};
use dsh_experimental_client_ui_forge::units::u048a::diff_rows::{
    DiffRow, DiffSegment, GapEdge, GapReveal, SplitCell, hides_line, segments_of, split_rows,
};
use dsh_experimental_client_ui_forge::units::u048c::diff_file::{
    maximum_line, number_width_ch, single_side, two_columns,
};

use crate::app::highlight;
use dsh_experimental_client_ui_forge::units::u048a::highlight_context::{
    HIGHLIGHT_CONTEXT_LINES, drawn, old_side_lines,
};

/// The lines one side of a file shows without a break. They are highlighted
/// together, when the first of them shows.
pub(super) struct Run {
    pub(super) text: String,
    /// Byte range of every line.
    lines: Vec<Range<usize>>,
    spans: OnceCell<Option<Rc<Vec<highlight::Span>>>>,
}

impl Run {
    fn of(lines: &[&str], whole: Option<&[String]>, first: Option<u32>) -> Self {
        // Keep the visible line indices unchanged. Only the grammar sees the
        // preceding lines; copying and selections still use the row ranges.
        let mut text = String::new();
        if let (Some(whole), Some(first)) = (whole, first) {
            let end = first.saturating_sub(1) as usize;
            if let Some(prefix) = whole.get(end.saturating_sub(HIGHLIGHT_CONTEXT_LINES)..end) {
                for line in prefix {
                    text.push_str(drawn(line));
                    text.push('\n');
                }
            }
        }
        let mut start = text.len();
        text.push_str(&lines.join("\n"));
        let lines = lines
            .iter()
            .map(|line| {
                let range = start..start + line.len();
                start = range.end + 1;
                range
            })
            .collect();
        Self {
            text,
            lines,
            spans: OnceCell::new(),
        }
    }

    pub(super) fn line(&self, line: usize) -> &str {
        self.lines
            .get(line)
            .map_or("", |range| &self.text[range.clone()])
    }

    /// The tokens of `line` as ranges of it, or `None` while the language of
    /// the file is unknown.
    pub(super) fn tokens(
        &self,
        line: usize,
        language: Option<&str>,
    ) -> Option<Vec<(Range<usize>, &highlight::Span)>> {
        let spans = self
            .spans
            .get_or_init(|| highlight::spans(&self.text, language?))
            .as_ref()?;
        let line = self.lines.get(line)?;
        let first = spans.partition_point(|span| span.range.end <= line.start);
        Some(
            spans[first..]
                .iter()
                .take_while(|span| span.range.start < line.end)
                .map(|span| {
                    let start = span.range.start.max(line.start) - line.start;
                    (start..span.range.end.min(line.end) - line.start, span)
                })
                .collect(),
        )
    }
}

/// Where the text of a drawn line is: a run and a line of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct At {
    pub(super) run: usize,
    pub(super) line: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Add,
    Del,
    Context,
}

/// One side of a side-by-side row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cell {
    pub(super) kind: Kind,
    pub(super) number: u32,
    pub(super) at: At,
}

/// A sentence in the place of lines that cannot show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Note {
    Binary,
    Oversized,
}

impl Note {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Binary => "diff.binary",
            Self::Oversized => "diff.fileTooLarge",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Drawn {
    Line {
        kind: Kind,
        old: Option<u32>,
        new: Option<u32>,
        at: At,
    },
    Pair {
        left: Option<Cell>,
        right: Option<Cell>,
    },
    Gap {
        index: usize,
        count: Option<u32>,
        edge: GapEdge,
        /// New-side lines it hides, and what old numbers are ahead of them.
        from: u32,
        to: Option<u32>,
        offset: i64,
    },
    Note(Note),
    /// The button that shows the lines of a large file.
    Large,
    Folded(usize),
}

/// The rows of one open file.
pub(super) struct Body {
    pub(super) rows: Vec<Drawn>,
    pub(super) runs: Vec<Run>,
    pub(super) language: Option<String>,
    /// Digits the line numbers need.
    pub(super) digits: u32,
    /// A new or deleted file numbers one side only.
    pub(super) single: Option<DiffSide>,
    /// Characters of the longest line.
    pub(super) widest: usize,
}

/// The text of a file around its hunks, and how far the reader opened it.
#[derive(Clone, Debug, Default)]
pub(super) struct Context {
    pub(super) text: Option<Text>,
    pub(super) open: HashMap<usize, GapReveal>,
}

#[derive(Clone, Debug)]
pub(super) enum Text {
    Loading,
    Lines(Rc<Vec<String>>),
}

impl Context {
    pub(super) fn lines(&self) -> Option<&[String]> {
        match &self.text {
            Some(Text::Lines(lines)) => Some(lines),
            _ => None,
        }
    }

    pub(super) fn loading(&self) -> bool {
        matches!(self.text, Some(Text::Loading))
    }
}

fn kind(cell: &SplitCell) -> Kind {
    match cell.kind {
        "add" => Kind::Add,
        "del" => Kind::Del,
        _ => Kind::Context,
    }
}

impl Body {
    /// `folded` is a large file whose lines the reader did not ask for.
    #[cfg(test)]
    pub(super) fn of(file: &ForgeDiffFile, context: &Context, split: bool, folded: bool) -> Self {
        Self::with_folds(file, context, split, folded, &HashSet::new())
    }

    pub(super) fn with_folds(
        file: &ForgeDiffFile,
        context: &Context,
        split: bool,
        folded: bool,
        folds: &HashSet<usize>,
    ) -> Self {
        let mut body = Self {
            rows: Vec::new(),
            runs: Vec::new(),
            language: language_for_path(&file.path).map(str::to_owned),
            digits: number_width_ch(maximum_line(file, context.lines())),
            single: single_side(file),
            widest: 0,
        };
        let note = if file.binary {
            Some(Drawn::Note(Note::Binary))
        } else if file.oversized {
            Some(Drawn::Note(Note::Oversized))
        } else {
            folded.then_some(Drawn::Large)
        };
        if let Some(note) = note {
            body.rows.push(note);
            return body;
        }
        let columns = two_columns(file, split);
        let old = context
            .lines()
            .map(|lines| old_side_lines(lines, &file.hunks));
        for segment in segments_of(file, context.lines(), &context.open, folds) {
            match segment {
                DiffSegment::Rows { rows } => {
                    body.lines(&rows, columns, old.as_deref(), context.lines())
                }
                DiffSegment::Gap {
                    index,
                    count,
                    edge,
                    from,
                    to,
                    offset,
                } => body.rows.push(Drawn::Gap {
                    index,
                    count,
                    edge,
                    from,
                    to,
                    offset,
                }),
                DiffSegment::Folded { hunks } => body.rows.push(Drawn::Folded(hunks.len())),
            }
        }
        body
    }

    fn lines(
        &mut self,
        rows: &[DiffRow],
        columns: bool,
        old: Option<&[String]>,
        new: Option<&[String]>,
    ) {
        let mut old_side = Vec::new();
        let mut new_side = Vec::new();
        for row in rows {
            let text = match row {
                DiffRow::Add { text, .. } => {
                    new_side.push(text.as_str());
                    text
                }
                DiffRow::Del { text, .. } => {
                    old_side.push(text.as_str());
                    text
                }
                DiffRow::Context { text, .. } => {
                    old_side.push(text.as_str());
                    new_side.push(text.as_str());
                    text
                }
            };
            self.widest = self.widest.max(text.chars().count());
        }
        let (old_run, new_run) = (self.runs.len(), self.runs.len() + 1);
        let old_first = rows.iter().find_map(|row| match row {
            DiffRow::Context { old, .. } | DiffRow::Del { old, .. } => Some(*old),
            _ => None,
        });
        let new_first = rows.iter().find_map(|row| match row {
            DiffRow::Context { new, .. } | DiffRow::Add { new, .. } => Some(*new),
            _ => None,
        });
        self.runs.push(Run::of(&old_side, old, old_first));
        self.runs.push(Run::of(&new_side, new, new_first));
        let mut old_line = 0;
        let mut new_line = 0;
        let mut next = |run: usize| {
            let line = if run == old_run {
                &mut old_line
            } else {
                &mut new_line
            };
            *line += 1;
            At {
                run,
                line: *line - 1,
            }
        };
        if columns {
            for pair in split_rows(rows) {
                let mut cell = |cell: &SplitCell, run| Cell {
                    kind: kind(cell),
                    number: cell.no,
                    at: next(run),
                };
                let left = pair.left.as_ref().map(|side| cell(side, old_run));
                let right = pair.right.as_ref().map(|side| cell(side, new_run));
                self.rows.push(Drawn::Pair { left, right });
            }
            return;
        }
        for row in rows {
            self.rows.push(match row {
                DiffRow::Add { new, .. } => Drawn::Line {
                    kind: Kind::Add,
                    old: None,
                    new: Some(*new),
                    at: next(new_run),
                },
                DiffRow::Del { old, .. } => Drawn::Line {
                    kind: Kind::Del,
                    old: Some(*old),
                    new: None,
                    at: next(old_run),
                },
                DiffRow::Context { old, new, .. } => {
                    next(old_run);
                    Drawn::Line {
                        kind: Kind::Context,
                        old: Some(*old),
                        new: Some(*new),
                        at: next(new_run),
                    }
                }
            });
        }
    }

    /// The row that shows `line` of `side`, else the one that hides it.
    pub(super) fn row_of(&self, side: DiffSide, line: u32) -> Option<usize> {
        let number = |cell: &Option<Cell>| cell.is_some_and(|cell| cell.number == line);
        let shown = self.rows.iter().position(|row| match row {
            Drawn::Line { old, new, .. } => match side {
                DiffSide::L => *old == Some(line),
                DiffSide::R => *new == Some(line),
            },
            Drawn::Pair { left, right } => match side {
                DiffSide::L => number(left),
                DiffSide::R => number(right),
            },
            _ => false,
        });
        let letter = if side == DiffSide::L { 'L' } else { 'R' };
        shown.or_else(|| {
            self.rows.iter().position(|row| match *row {
                Drawn::Gap {
                    index,
                    count,
                    from,
                    to,
                    offset,
                    ..
                } => hides_line(index, count, from, to, offset, letter, line),
                _ => false,
            })
        })
    }

    pub(super) fn text(&self, at: At) -> &str {
        self.runs.get(at.run).map_or("", |run| run.line(at.line))
    }
}

/// A card among the lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Card {
    /// A review thread, by its place among all threads.
    Thread(usize),
    /// The form that comments on lines, by its place among the open ones.
    Form(usize),
    /// A comment that was quoted or published, by its place among those laid
    /// out.
    Record(usize),
}

/// What stands between the rows of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Between {
    Card(Card),
    /// Cards under the cells of the pair of lines `row`.
    Sides {
        row: usize,
        left: Vec<Card>,
        right: Vec<Card>,
    },
    /// The line above so many outdated threads.
    Outdated(usize),
}

/// One item of the list: a file's header, a row of its body, or a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Head(usize),
    Row(usize, usize),
    Note(usize, usize),
    /// Records on a file that the changes do not have.
    Orphan(usize),
}

impl Item {
    pub(super) fn file(self) -> Option<usize> {
        match self {
            Self::Head(file) | Self::Row(file, _) | Self::Note(file, _) => Some(file),
            Self::Orphan(_) => None,
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use dsh_experimental_client_ui_forge::units::u044::types::{
        ForgeDiffHunk, ForgeDiffStatus, ForgeFileLayer,
    };

    pub(in super::super) fn file() -> ForgeDiffFile {
        ForgeDiffFile {
            path: "src/greet.ts".into(),
            previous_path: None,
            status: ForgeDiffStatus::Modified,
            binary: false,
            oversized: false,
            untracked: false,
            submodule: false,
            additions: 2,
            deletions: 1,
            hunks: vec![ForgeDiffHunk {
                old_start: 3,
                old_lines: 3,
                new_start: 3,
                new_lines: 4,
                lines: [
                    " const a = 1",
                    "-const b = 2",
                    "+const b = 3",
                    "+const c = 4",
                    " done()",
                ]
                .map(str::to_owned)
                .to_vec(),
            }],
            layer: ForgeFileLayer::Implementation,
            digest: "d".into(),
        }
    }

    fn texts(body: &Body) -> Vec<String> {
        body.rows
            .iter()
            .map(|row| match row {
                Drawn::Line { at, .. } => body.text(*at).to_owned(),
                Drawn::Pair { left, right } => {
                    let side = |cell: &Option<Cell>| {
                        cell.map_or("-".to_owned(), |cell| {
                            format!("{} {}", cell.number, body.text(cell.at))
                        })
                    };
                    format!("{} | {}", side(left), side(right))
                }
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_row_finds_its_own_text_in_both_layouts() {
        let gap = |index, count: Option<u32>, edge, from: u32, offset| {
            let to = count.map(|count| from + count - 1);
            let gap = Drawn::Gap {
                index,
                count,
                edge,
                from,
                to,
                offset,
            };
            format!("{gap:?}")
        };
        let body = Body::of(&file(), &Context::default(), false, false);
        assert_eq!(
            texts(&body),
            [
                gap(0, Some(2), GapEdge::Leading, 1, 0),
                "const a = 1".into(),
                "const b = 2".into(),
                "const b = 3".into(),
                "const c = 4".into(),
                "done()".into(),
                gap(1, None, GapEdge::Trailing, 7, -1),
            ]
        );
        let body = Body::of(&file(), &Context::default(), true, false);
        assert_eq!(
            texts(&body)[1..5],
            [
                "3 const a = 1 | 3 const a = 1",
                "4 const b = 2 | 4 const b = 3",
                "- | 5 const c = 4",
                "5 done() | 6 done()",
            ]
        );
    }

    #[test]
    fn opened_lines_join_the_lines_beside_them() {
        let lines = [
            "one",
            "two",
            "const a = 1",
            "const b = 3",
            "const c = 4",
            "done()",
        ];
        let context = Context {
            text: Some(Text::Lines(Rc::new(lines.map(str::to_owned).to_vec()))),
            open: HashMap::from([(
                0,
                GapReveal {
                    top: u32::MAX,
                    bottom: 0,
                },
            )]),
        };
        let body = Body::of(&file(), &context, false, false);
        assert_eq!(texts(&body)[..3], ["one", "two", "const a = 1"]);
        assert_eq!(body.runs.len(), 2, "one run a side");
    }

    #[test]
    fn collapsed_comment_colors_both_sides_without_changing_visible_text() {
        let lines = [
            "/* open\r",
            "still open\r",
            "const a = 1",
            "const b = 3",
            "const c = 4",
            "done()",
            "*/",
        ];
        let context = Context {
            text: Some(Text::Lines(Rc::new(lines.map(str::to_owned).to_vec()))),
            ..Default::default()
        };
        for split in [true, false] {
            let body = Body::of(&file(), &context, split, false);
            for run in &body.runs {
                assert_eq!(run.line(0), "const a = 1");
                assert!(run.text.starts_with("/* open\nstill open\n"));
                assert!(
                    run.tokens(1, body.language.as_deref())
                        .unwrap()
                        .iter()
                        .any(|(_, span)| span.token == highlight::Token::Comment)
                );
            }
        }
    }

    #[test]
    fn only_120_lines_precede_a_run() {
        let mut lines = vec!["skip".to_owned()];
        lines.extend(vec!["prefix".to_owned(); 120]);
        let run = Run::of(&["row"], Some(&lines), Some(122));
        assert_eq!(run.line(0), "row");
        assert_eq!(run.text.lines().count(), 121);
        assert!(!run.text.contains("skip"));
    }

    #[test]
    fn tokens_are_ranges_of_their_line() {
        let body = Body::of(&file(), &Context::default(), false, false);
        let run = &body.runs[1];
        let language = body.language.as_deref();
        let tokens = run.tokens(1, language).expect("TypeScript is known");
        assert!(
            tokens
                .iter()
                .any(|(range, _)| &run.line(1)[range.clone()] == "const")
        );
        assert!(
            tokens
                .iter()
                .all(|(range, _)| range.end <= run.line(1).len())
        );
    }

    #[test]
    fn a_large_file_shows_one_button_until_it_is_opened() {
        let body = Body::of(&file(), &Context::default(), true, true);
        assert_eq!(body.rows, [Drawn::Large]);
    }
}
