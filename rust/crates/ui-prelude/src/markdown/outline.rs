//! Markdown as the plain text of one line, for previews.

use super::partial::{fence_run, line};
use super::{MarkdownKind, MarkdownNode, parse_with_html_text};

/// `source` without its markup. Code blocks and rules have no text.
pub fn plain(source: &str) -> String {
    fn write(nodes: &[MarkdownNode], out: &mut String) {
        for node in nodes {
            match &node.kind {
                MarkdownKind::Text(text)
                | MarkdownKind::InlineCode(text)
                | MarkdownKind::Math { tex: text, .. } => out.push_str(text),
                MarkdownKind::SoftBreak | MarkdownKind::HardBreak => out.push(' '),
                MarkdownKind::Container(_) => write(&node.children, out),
                _ => {}
            }
        }
    }
    let mut text = String::new();
    write(&parse_with_html_text(source.trim()), &mut text);
    // A line can open emphasis that a later one closes.
    text.replace("**", "").trim().to_owned()
}

/// The paragraphs, items and headings of `source` between blank lines, without
/// code blocks and tables.
fn passages(source: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    let (mut from, mut at) = (0, 0);
    let mut take = |from: usize, to: usize| {
        let passage = &source[from..to];
        if !passage.trim().is_empty() && !passage.trim_start().starts_with('|') {
            found.push(passage);
        }
    };
    for whole in source.split_inclusive('\n') {
        let start = at;
        at += whole.len();
        let text = line(whole.trim_end(), fence.is_some()).text;
        if let Some((mark, length)) = fence {
            if text.len() >= length && text.bytes().all(|byte| byte == mark) {
                fence = None;
            }
            from = at;
        } else if let Some(open) = fence_run(text) {
            take(from, start);
            fence = Some(open);
            from = at;
        } else if text.is_empty() {
            take(from, start);
            from = at;
        }
    }
    if fence.is_none() {
        take(from, source.len());
    }
    found
}

/// The first line of `source` that says something.
pub fn first_line(source: &str) -> String {
    passages(source)
        .into_iter()
        .flat_map(str::lines)
        .map(plain)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

/// What the newest passage of a growing `source` starts with, of those whose
/// first line is complete.
pub fn newest_line(source: &str) -> String {
    let starts = |passage: &str| {
        passage
            .split_inclusive('\n')
            .filter(|line| line.ends_with('\n'))
            .map(plain)
            .find(|line| !line.is_empty())
    };
    passages(source).into_iter().rev().find_map(starts).unwrap_or_default()
}

/// The newest passage of `source` that says something, on one line.
pub fn newest_passage(source: &str) -> String {
    passages(source)
        .into_iter()
        .rev()
        .map(plain)
        .find(|passage| !passage.is_empty())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_show_words_and_no_markup() {
        assert_eq!(plain("1. `Tokenizer::next` returns **`None`**."), "Tokenizer::next returns None.");
        assert_eq!(plain("## Planning *the* [fix](a.md)"), "Planning the fix");
        assert_eq!(plain("> quoted"), "quoted");
        assert_eq!(plain("**Opened here"), "Opened here");
        assert_eq!(plain("---"), "");
        assert_eq!(plain("a * b < c"), "a * b < c");
    }

    #[test]
    fn a_preview_skips_code_tables_and_marks() {
        let mut text = String::from("**Looking at it**\n\nFirst `x`.\n");
        assert_eq!(first_line(&text), "Looking at it");
        assert_eq!(newest_line(&text), "First x.");
        for part in ["\n```rust\nfn a() {}\n", "\nlet b;\n```\n", "\n| a | b |\n|---|---|\n| c | d |\n", "\n---\n", "\n- "] {
            text.push_str(part);
            assert_eq!(newest_line(&text), "First x.", "{text}");
        }
        text.push_str("keep **it**");
        assert_eq!(newest_line(&text), "First x.");
        assert_eq!(newest_passage(&text), "keep it");
        text.push('\n');
        assert_eq!(newest_line(&text), "keep it");
        assert_eq!(first_line("```\ncode\n```\nafter"), "after");
        assert_eq!(first_line("```\ncode"), "");
    }
}
