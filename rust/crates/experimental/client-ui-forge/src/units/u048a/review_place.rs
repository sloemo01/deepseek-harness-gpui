//! Where a saved comment shows after the code it was written on changed: under
//! its own lines while they still read the same, wherever they moved, and
//! otherwise at the place those lines had in the code around them.

use std::collections::HashMap;

use super::diff_rows::{DiffRow, hunk_rows};
use super::highlight_context::{drawn, old_side_lines};
use super::review::{ReviewComment, select_review_lines};
use crate::units::u044::types::{DiffSide, ForgeDiffFile, ForgeDiffHunk};

/// Where a saved comment shows in the current changes of its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewPlacement {
    /// Line of the comment's side that it follows. No row may show it.
    pub line: u32,
    /// Whether a commented line no longer reads as it did.
    pub outdated: bool,
}

struct NumberedLine {
    line: u32,
    text: String,
}

/// Lines kept around a comment's own for finding them again.
const NEIGHBOR_LINES: u32 = 50;

/// Most pairs of lines one alignment compares.
const MAX_COMPARISONS: usize = 2_000_000;

fn side_lines(rows: Vec<DiffRow>, side: DiffSide) -> Vec<NumberedLine> {
    rows.into_iter()
        .filter_map(|row| {
            let (old, new, text) = match row {
                DiffRow::Add { new, text, .. } => (None, Some(new), text),
                DiffRow::Del { old, text, .. } => (Some(old), None, text),
                DiffRow::Context { old, new, text } => (Some(old), Some(new), text),
            };
            let line = if side == DiffSide::L { old } else { new }?;
            Some(NumberedLine { line, text })
        })
        .collect()
}

/// The four numbers of a hunk's header.
fn header_numbers(header: &str) -> Option<[u32; 4]> {
    let inner = header.strip_prefix("@@ -")?.strip_suffix(" @@")?;
    let (old, new) = inner.split_once(" +")?;
    let pair = |text: &str| {
        let (start, count) = text.split_once(',')?;
        Some((start.parse().ok()?, count.parse().ok()?))
    };
    let ((old, old_lines), (new, new_lines)) = (pair(old)?, pair(new)?);
    Some([old, old_lines, new, new_lines])
}

/// The lines of the comment's side that its saved hunk holds, cut to its own
/// and their neighbors.
fn kept_lines(comment: &ReviewComment) -> Vec<NumberedLine> {
    let mut lines = comment.hunk.split('\n');
    let Some([old_start, old_lines, new_start, new_lines]) = lines.next().and_then(header_numbers)
    else {
        return Vec::new();
    };
    let hunk = ForgeDiffHunk {
        old_start,
        old_lines,
        new_start,
        new_lines,
        lines: lines.map(str::to_owned).collect(),
    };
    let from = comment.start_line.saturating_sub(NEIGHBOR_LINES);
    let to = comment.end_line.saturating_add(NEIGHBOR_LINES);
    let mut kept = side_lines(hunk_rows(&hunk), comment.side);
    kept.retain(|item| (from..=to).contains(&item.line));
    kept
}

/// The lines of one side as the file has them now: all of them once its text
/// was read, else those of its hunks.
fn current_lines(
    file: &ForgeDiffFile,
    text: Option<&[String]>,
    side: DiffSide,
    near: u32,
    kept: usize,
) -> Vec<NumberedLine> {
    let mut all = match text {
        None => side_lines(file.hunks.iter().flat_map(hunk_rows).collect(), side),
        Some(new) => {
            let old = (side == DiffSide::L).then(|| old_side_lines(new, &file.hunks));
            let lines = old.as_deref().unwrap_or(new);
            (1..)
                .zip(lines)
                .map(|(line, text)| NumberedLine {
                    line,
                    text: drawn(text).to_owned(),
                })
                .collect()
        }
    };
    if all.len() * kept > MAX_COMPARISONS {
        let reach = (MAX_COMPARISONS / kept / 2) as u32;
        all.retain(|item| item.line.abs_diff(near) <= reach);
    }
    all
}

/// The current number of each kept line that a longest common subsequence
/// matched.
fn align(kept: &[NumberedLine], current: &[NumberedLine]) -> HashMap<u32, u32> {
    let width = current.len() + 1;
    // Row `i`, column `j`: the most lines that kept[i..] and current[j..] have
    // in common, in order.
    let mut common = vec![0u32; (kept.len() + 1) * width];
    for i in (0..kept.len()).rev() {
        for j in (0..current.len()).rev() {
            common[i * width + j] = if kept[i].text == current[j].text {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let mut matched = HashMap::new();
    let (mut i, mut j) = (0, 0);
    while i < kept.len() && j < current.len() {
        if kept[i].text == current[j].text
            && common[i * width + j] == common[(i + 1) * width + j + 1] + 1
        {
            matched.insert(kept[i].line, current[j].line);
            i += 1;
            j += 1;
        } else if common[(i + 1) * width + j] >= common[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    matched
}

/// The current number of the comment's last line when all of its lines were
/// matched, one after the other.
fn followed(comment: &ReviewComment, matched: &HashMap<u32, u32>) -> Option<u32> {
    let first = *matched.get(&comment.start_line)?;
    (comment.start_line..=comment.end_line)
        .all(|line| matched.get(&line) == Some(&(first + line - comment.start_line)))
        .then(|| first + comment.end_line - comment.start_line)
}

/// Find where a saved comment shows in the current changes of its file. One
/// whose lines all read as written follows them to their current numbers.
/// Another is outdated and takes the place they had: the line before the next
/// line of its saved hunk that is still there, else the nearest before it, else
/// its earlier number. Without `text`, the file's current lines, a commented
/// line that is now outside every hunk counts as outdated.
pub fn place_review(
    comment: &ReviewComment,
    file: &ForgeDiffFile,
    text: Option<&[String]>,
) -> ReviewPlacement {
    let shown = select_review_lines(file, comment.side, comment.start_line, comment.end_line);
    if shown.is_some_and(|shown| shown.hunk == comment.hunk) {
        return ReviewPlacement {
            line: comment.end_line,
            outdated: false,
        };
    }
    let kept = kept_lines(comment);
    let current = current_lines(file, text, comment.side, comment.end_line, kept.len());
    let matched = align(&kept, &current);
    if let Some(line) = followed(comment, &matched) {
        return ReviewPlacement {
            line,
            outdated: false,
        };
    }
    let after = kept
        .iter()
        .filter(|item| item.line > comment.end_line)
        .find_map(|item| matched.get(&item.line))
        .map(|next| next.saturating_sub(1).max(1));
    let before = || {
        let mut above = kept.iter().rev();
        above.find_map(|item| {
            let own = item.line < comment.start_line;
            own.then(|| matched.get(&item.line).copied())?
        })
    };
    ReviewPlacement {
        line: after.or_else(before).unwrap_or(comment.end_line),
        outdated: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u044::types::{ForgeDiffStatus, ForgeFileLayer};

    fn file(new_start: u32, lines: &[&str]) -> ForgeDiffFile {
        let count = |sign: char| lines.iter().filter(|line| !line.starts_with(sign)).count() as u32;
        ForgeDiffFile {
            path: "a.ts".into(),
            previous_path: None,
            status: ForgeDiffStatus::Modified,
            binary: false,
            oversized: false,
            untracked: false,
            submodule: false,
            additions: 0,
            deletions: 0,
            hunks: vec![ForgeDiffHunk {
                old_start: 10,
                old_lines: count('+'),
                new_start,
                new_lines: count('-'),
                lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            }],
            layer: ForgeFileLayer::Implementation,
            digest: String::new(),
        }
    }

    const WRITTEN: [&str; 5] = [" top", "-old", "+one", "+two", " end"];

    fn comment(side: DiffSide, from: u32, to: u32) -> ReviewComment {
        select_review_lines(&file(10, &WRITTEN), side, from, to).unwrap()
    }

    fn place(comment: &ReviewComment, file: &ForgeDiffFile) -> (u32, bool) {
        let place = place_review(comment, file, None);
        (place.line, place.outdated)
    }

    #[test]
    fn unchanged_code_keeps_the_comment() {
        let written = comment(DiffSide::R, 11, 12);
        assert_eq!(place(&written, &file(10, &WRITTEN)), (12, false));
    }

    #[test]
    fn a_comment_follows_its_lines() {
        let written = comment(DiffSide::R, 11, 12);
        let moved = file(30, &["+new", " top", "-old", "+one", "+two", " end"]);
        assert_eq!(place(&written, &moved), (33, false));
        // Another line between them parts the two.
        let parted = file(10, &[" top", "-old", "+one", "+and", "+two", " end"]);
        assert_eq!(place(&written, &parted), (13, true));
        let old = comment(DiffSide::L, 11, 11);
        assert_eq!(place(&old, &moved), (11, false));
    }

    #[test]
    fn changed_lines_leave_the_comment_at_their_place() {
        let written = comment(DiffSide::R, 11, 11);
        let changed = file(20, &[" top", "-old", "+other", "+two", " end"]);
        assert_eq!(place(&written, &changed), (21, true), "before the next");
        let cut = file(20, &[" top", "-old", "+other"]);
        assert_eq!(place(&written, &cut), (20, true), "after the one before");
        let none = file(20, &["+other"]);
        assert_eq!(place(&written, &none), (11, true), "where it was");
    }

    #[test]
    fn the_text_of_the_file_finds_lines_outside_its_changes() {
        let written = comment(DiffSide::R, 11, 12);
        let elsewhere = file(1, &["+first"]);
        let text = ["first", "top", "one\r", "two", "end"].map(str::to_owned);
        let found = place_review(&written, &elsewhere, Some(&text));
        assert_eq!((found.line, found.outdated), (4, false));
    }
}
