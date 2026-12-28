//! Frozen line selections shared by the diff UI, composer references, and review submission.

use serde::{Deserialize, Serialize};

use crate::units::u044::types::{DiffSide, ForgeCommitRange, ForgeDiffFile};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewComment {
    pub path: String,
    pub side: DiffSide,
    pub start_line: u32,
    pub end_line: u32,
    pub hunk: String,
    pub body: String,
}

/// The branch local changes showed in place of the Session's checked-out one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewHead {
    /// Identity of the head among the heads of one Session: the branch's full ref.
    pub key: String,
    /// Branch name without its ref prefix.
    pub name: String,
    /// Top-level directory of the worktree the changes were read in, or None for commits only.
    pub root: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum ReviewSource {
    Local {
        scope: String,
        base: Option<String>,
        base_ref: Option<String>,
        commits: Option<ForgeCommitRange>,
        /// Absent for the Session's own checkout; older stored comments omit it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head: Option<ReviewHead>,
    },
    Change {
        url: String,
        head_sha: String,
        commits: Option<ForgeCommitRange>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSelection {
    pub source: ReviewSource,
    pub comment: ReviewComment,
}

/// Capture a range only when both endpoints belong to the same displayed hunk.
pub fn select_review_lines(
    file: &ForgeDiffFile,
    side: DiffSide,
    from: u32,
    to: u32,
) -> Option<ReviewComment> {
    let start_line = from.min(to);
    let end_line = from.max(to);
    let hunk = file.hunks.iter().find(|item| {
        let start = if side == DiffSide::L {
            item.old_start
        } else {
            item.new_start
        };
        let count = if side == DiffSide::L {
            item.old_lines
        } else {
            item.new_lines
        };
        start_line >= start && end_line < start + count
    })?;
    let old_start = if hunk.old_lines == 0 {
        hunk.old_start.saturating_sub(1)
    } else {
        hunk.old_start
    };
    let new_start = if hunk.new_lines == 0 {
        hunk.new_start.saturating_sub(1)
    } else {
        hunk.new_start
    };
    Some(ReviewComment {
        path: file.path.clone(),
        side,
        start_line,
        end_line,
        body: String::new(),
        hunk: std::iter::once(format!(
            "@@ -{old_start},{} +{new_start},{} @@",
            hunk.old_lines, hunk.new_lines
        ))
        .chain(hunk.lines.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n"),
    })
}

/// Name a comment's side and lines, such as `R12` or `L3–5`.
pub fn review_range(comment: &ReviewComment) -> String {
    let side = if comment.side == DiffSide::L {
        'L'
    } else {
        'R'
    };
    format!(
        "{side}{}{}",
        comment.start_line,
        if comment.end_line == comment.start_line {
            String::new()
        } else {
            format!("–{}", comment.end_line)
        }
    )
}

fn fence_for(text: &str) -> String {
    let mut longest = 0usize;
    let mut run = 0usize;
    for c in text.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run)
        } else {
            run = 0
        }
    }
    "`".repeat((3usize).max(longest + 1))
}

/// Format a frozen reference for the ordinary, logged user message.
pub fn format_review_comment(selection: &ReviewSelection, index: usize) -> String {
    let comment = &selection.comment;
    let range = if comment.start_line == comment.end_line {
        comment.start_line.to_string()
    } else {
        format!("{}-{}", comment.start_line, comment.end_line)
    };
    let fence = fence_for(&comment.hunk);
    let commits = match &selection.source {
        ReviewSource::Local {
            commits: Some(range),
            ..
        }
        | ReviewSource::Change {
            commits: Some(range),
            ..
        } => {
            format!(
                "\nCommits: {}",
                if range.from == range.to {
                    range.from.clone()
                } else {
                    format!("{}^..{}", range.from, range.to)
                }
            )
        }
        _ => String::new(),
    };
    let origin = match &selection.source {
        ReviewSource::Change { url, head_sha, .. } => {
            format!("Source: {url}\nCommit: {head_sha}{commits}")
        }
        ReviewSource::Local { scope, base, head, .. } => format!(
            "Source: Local ({scope}){}{}{commits}",
            head_lines(head.as_ref()),
            base.as_deref()
                .map(|base| format!("\nBase: {base}"))
                .unwrap_or_default()
        ),
    };
    let side = if comment.side == DiffSide::L {
        'L'
    } else {
        'R'
    };
    format!(
        "## User Comment {index}\nFile: {}\nSide: {side}\nLines: {range}\n{origin}\nDiff hunk:\n{fence}diff\n{}\n{fence}\nComment:\n{}",
        comment.path, comment.hunk, comment.body
    )
}

/// The lines that say whose code a local comment quotes when it is not the Session's own checkout.
fn head_lines(head: Option<&ReviewHead>) -> String {
    let Some(head) = head else {
        return String::new();
    };
    match &head.root {
        None => format!("\nBranch: {} (committed content)", head.name),
        Some(root) => format!("\nWorktree: {root}\nBranch: {}", head.name),
    }
}

/// Check whether the current diff still contains the captured range and hunk.
pub fn review_matches(
    selection: &ReviewSelection,
    source: &ReviewSource,
    file: &ForgeDiffFile,
) -> bool {
    if let ReviewSource::Change { head_sha, .. } = &selection.source {
        if !matches!(source, ReviewSource::Change { head_sha: current, .. } if current == head_sha)
        {
            return false;
        }
    }
    select_review_lines(
        file,
        selection.comment.side,
        selection.comment.start_line,
        selection.comment.end_line,
    )
    .is_some_and(|found| found.hunk == selection.comment.hunk)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u044::types::{ForgeDiffHunk, ForgeDiffStatus, ForgeFileLayer};
    #[test]
    fn captures_and_formats_hunk() {
        let file = ForgeDiffFile {
            path: "x".into(),
            previous_path: None,
            status: ForgeDiffStatus::Modified,
            binary: false,
            oversized: false,
            untracked: false,
            submodule: false,
            additions: 1,
            deletions: 1,
            hunks: vec![ForgeDiffHunk {
                old_start: 1,
                old_lines: 1,
                new_start: 1,
                new_lines: 2,
                lines: vec!["-a".into(), "+b".into(), "+c".into()],
            }],
            layer: ForgeFileLayer::Implementation,
            digest: String::new(),
        };
        let c = select_review_lines(&file, DiffSide::R, 1, 2).unwrap();
        assert_eq!(review_range(&c), "R1–2");
        assert!(c.hunk.starts_with("@@ -1,1 +1,2 @@"));
    }

    fn local_selection(head: Option<ReviewHead>) -> ReviewSelection {
        ReviewSelection {
            source: ReviewSource::Local {
                scope: "branch".into(),
                base: Some("main".into()),
                base_ref: Some("refs/heads/main".into()),
                commits: None,
                head,
            },
            comment: ReviewComment {
                path: "src/a.rs".into(),
                side: DiffSide::R,
                start_line: 4,
                end_line: 4,
                hunk: "@@ -1 +1 @@".into(),
                body: "why".into(),
            },
        }
    }

    #[test]
    fn local_head_lines_precede_base_in_the_quote() {
        let own = format_review_comment(&local_selection(None), 1);
        assert!(own.contains("Source: Local (branch)\nBase: main\nDiff hunk:"));
        assert!(!own.contains("Branch:"));
        let worktree = format_review_comment(
            &local_selection(Some(ReviewHead {
                key: "refs/heads/topic".into(),
                name: "topic".into(),
                root: Some("/repo/topic".into()),
            })),
            2,
        );
        assert!(worktree.contains(
            "## User Comment 2\n"
        ));
        assert!(worktree.contains(
            "Source: Local (branch)\nWorktree: /repo/topic\nBranch: topic\nBase: main\nDiff hunk:"
        ));
        let committed = format_review_comment(
            &local_selection(Some(ReviewHead {
                key: "refs/heads/topic".into(),
                name: "topic".into(),
                root: None,
            })),
            1,
        );
        assert!(committed.contains(
            "Source: Local (branch)\nBranch: topic (committed content)\nBase: main\nDiff hunk:"
        ));
    }

    #[test]
    fn older_local_review_sources_without_a_head_still_load() {
        let source: ReviewSource = serde_json::from_value(serde_json::json!({
            "kind": "local",
            "scope": "branch",
            "base": null,
            "baseRef": null,
            "commits": null,
        }))
        .unwrap();
        assert!(matches!(source, ReviewSource::Local { head: None, .. }));
        let with_head: ReviewSource = serde_json::from_value(serde_json::json!({
            "kind": "local",
            "scope": "branch",
            "base": null,
            "baseRef": null,
            "commits": null,
            "head": {"key": "refs/heads/topic", "name": "topic", "root": null},
        }))
        .unwrap();
        assert!(matches!(with_head, ReviewSource::Local { head: Some(_), .. }));
        let serialized = serde_json::to_value(&ReviewSource::Local {
            scope: "branch".into(),
            base: None,
            base_ref: None,
            commits: None,
            head: None,
        })
        .unwrap();
        assert!(serialized.get("head").is_none());
    }
}
