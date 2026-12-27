//! The Markdown behind a selection in a reply, for the quote made of it.
//!
//! The selection holds the text as drawn, without marks. It is found among the
//! visible characters of the reply's source, spaces left out. What it covers
//! whole is taken from the source as written; what it cuts gets its marks anew.

use std::ops::Range;

use dsh_ui_prelude::markdown::{self, Alignment, HeadingLevel, MarkdownKind, MarkdownNode, Tag};

/// A selected text and the drawn text right around it, which tells equal
/// passages apart.
#[derive(Clone, Default)]
pub(super) struct Selected {
    pub(super) before: String,
    pub(super) text: String,
    pub(super) after: String,
}

/// The Markdown of `selected` in `source`, or nothing where the place of the
/// selection is not certain. `math` tells whether TeX is drawn as formulas.
pub(super) fn of(source: &str, selected: &Selected, math: bool) -> Option<String> {
    let nodes = if math { markdown::parse_with_math(source) } else { markdown::parse_with_html_text(source) };
    let mut visible = Vec::new();
    let parts = parts(&nodes, &mut visible);
    let write = |chosen: Range<usize>| {
        let writer = Writer { source, chosen };
        let text = writer.passage(&parts);
        (!text.trim().is_empty()).then(|| text.trim_matches('\n').to_owned())
    };
    let (before, text, after) = (letters(&selected.before), letters(&selected.text), letters(&selected.after));
    if text.is_empty() {
        return None;
    }
    let around = [before.as_slice(), &text, &after].concat();
    let places = |needle: &[char], skip: usize| -> Vec<Range<usize>> {
        visible
            .windows(needle.len())
            .enumerate()
            .filter(|(_, window)| *window == needle)
            .map(|(at, _)| at + skip..at + skip + text.len())
            .collect()
    };
    let found = match places(&around, before.len()) {
        found if found.is_empty() => places(&text, 0),
        found => found,
    };
    let mut written = found.into_iter().map(write);
    let first = written.next()??;
    written.all(|other| other.as_ref() == Some(&first)).then_some(first)
}

fn letters(text: &str) -> Vec<char> {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// A node and the visible characters that are its own text.
struct Part<'a> {
    node: &'a MarkdownNode,
    seen: Range<usize>,
    children: Vec<Part<'a>>,
}

fn parts<'a>(nodes: &'a [MarkdownNode], visible: &mut Vec<char>) -> Vec<Part<'a>> {
    nodes.iter().map(|node| part(node, None, visible)).collect()
}

fn part<'a>(node: &'a MarkdownNode, number: Option<u64>, visible: &mut Vec<char>) -> Part<'a> {
    // A number or box before an item is drawn as text, but not text of it.
    visible.extend(number.into_iter().flat_map(|number| letters(&format!("{number}."))));
    if let MarkdownKind::TaskMarker(checked) = node.kind {
        visible.push(if checked { '☑' } else { '☐' });
    }
    let start = visible.len();
    match &node.kind {
        MarkdownKind::Text(text) | MarkdownKind::InlineCode(text) | MarkdownKind::CodeBlock { text, .. } => {
            visible.extend(letters(text));
        }
        MarkdownKind::Math { tex, display } => {
            let mark = if *display { "$$" } else { "$" };
            visible.extend(letters(&format!("{mark}{tex}{mark}")));
        }
        MarkdownKind::FootnoteReference(name) => visible.extend(letters(&format!("[{name}]"))),
        _ => {}
    }
    let first = match &node.kind {
        MarkdownKind::Container(Tag::List(first)) => *first,
        _ => None,
    };
    let children: Vec<_> = (node.children.iter().zip(0..))
        .map(|(child, ix)| part(child, first.map(|first| first + ix), visible))
        .collect();
    let first = children.iter().find(|child| !child.seen.is_empty()).map_or(start, |child| child.seen.start);
    Part { node, seen: first..visible.len(), children }
}

impl Part<'_> {
    fn is_block(&self) -> bool {
        match &self.node.kind {
            MarkdownKind::Container(tag) => {
                !matches!(tag, Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. })
            }
            MarkdownKind::CodeBlock { .. } | MarkdownKind::Rule | MarkdownKind::Math { display: true, .. } => true,
            _ => false,
        }
    }
}

struct Writer<'a> {
    source: &'a str,
    /// Visible characters the selection covers.
    chosen: Range<usize>,
}

impl Writer<'_> {
    fn touches(&self, part: &Part<'_>) -> bool {
        if part.seen.is_empty() {
            return self.chosen.start < part.seen.start && part.seen.start < self.chosen.end;
        }
        part.seen.start < self.chosen.end && self.chosen.start < part.seen.end
    }

    fn covers(&self, part: &Part<'_>) -> bool {
        self.chosen.start <= part.seen.start && part.seen.end <= self.chosen.end
    }

    fn written(&self, part: &Part<'_>) -> &str {
        &self.source[part.node.source.clone()]
    }

    /// A selection inside one block leaves out the marks of the blocks around it.
    fn passage(&self, parts: &[Part<'_>]) -> String {
        let touched: Vec<_> = parts.iter().filter(|part| self.touches(part)).collect();
        let [only] = touched[..] else {
            return self.blocks(parts, false);
        };
        match &only.node.kind {
            MarkdownKind::Container(Tag::Heading { .. }) if !self.covers(only) => self.line(&only.children),
            MarkdownKind::Container(Tag::Table(_)) => {
                let cells = only.children.iter().flat_map(|row| &row.children);
                match cells.filter(|cell| self.touches(cell)).collect::<Vec<_>>()[..] {
                    [cell] => self.line(&cell.children),
                    _ => self.table(only),
                }
            }
            MarkdownKind::Container(Tag::List(first)) => {
                let items: Vec<_> = only.children.iter().enumerate().filter(|(_, item)| self.touches(item)).collect();
                let [(ix, item)] = items[..] else {
                    return self.blocks(parts, false);
                };
                self.inside(item).unwrap_or_else(|| self.item(item, first.map(|first| first + ix as u64)))
            }
            MarkdownKind::Container(Tag::BlockQuote(_)) => {
                self.inside(only).unwrap_or_else(|| self.blocks(parts, false))
            }
            _ => self.blocks(parts, false),
        }
    }

    /// The passage in an item or quote that is not selected whole, where it is
    /// one line or lies in a block of its own.
    fn inside(&self, part: &Part<'_>) -> Option<String> {
        let touched: Vec<_> = part.children.iter().filter(|child| self.touches(child)).collect();
        if let [only] = touched[..]
            && only.is_block()
            && !matches!(only.node.kind, MarkdownKind::Container(Tag::Paragraph))
        {
            return Some(self.passage(&part.children));
        }
        if self.covers(part) {
            return None;
        }
        let text = self.blocks(&part.children, true);
        (!text.contains('\n')).then_some(text)
    }

    /// `nested` blocks may carry marks of the block around them on their later
    /// lines, so only single lines of them are taken as written.
    fn blocks(&self, parts: &[Part<'_>], nested: bool) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut rest = parts;
        while let Some(part) = rest.first() {
            let run = rest.iter().take_while(|part| !part.is_block()).count();
            let text = if run > 0 { self.line(&rest[..run]) } else { self.block(part, nested) };
            rest = &rest[run.max(1)..];
            if !text.is_empty() {
                out.push(text);
            }
        }
        out.join("\n\n")
    }

    fn block(&self, part: &Part<'_>, nested: bool) -> String {
        if !self.touches(part) {
            return String::new();
        }
        let written = self.written(part).trim_end_matches(['\n', '\r']);
        if self.covers(part) && (!nested || !written.contains('\n')) {
            return written.to_owned();
        }
        match &part.node.kind {
            MarkdownKind::Rule => "---".into(),
            MarkdownKind::CodeBlock { info, text } => self.code(part, info.as_deref(), text),
            MarkdownKind::Container(Tag::Heading { level, .. }) => {
                let text = self.line(&part.children);
                if text.is_empty() { text } else { format!("{} {text}", &"######"[..depth(*level)]) }
            }
            MarkdownKind::Container(Tag::Paragraph) => self.line(&part.children),
            MarkdownKind::Container(Tag::BlockQuote(_)) => {
                let text = self.blocks(&part.children, true);
                text.lines().map(|line| format!("> {line}").trim_end().to_owned()).collect::<Vec<_>>().join("\n")
            }
            MarkdownKind::Container(Tag::List(first)) => {
                let items = part.children.iter().enumerate().filter(|(_, item)| self.touches(item));
                let items: Vec<_> =
                    items.map(|(ix, item)| self.item(item, first.map(|first| first + ix as u64))).collect();
                let loose = part.children.iter().flat_map(|item| &item.children);
                let loose = loose.into_iter().any(|child| matches!(child.node.kind, MarkdownKind::Container(Tag::Paragraph)));
                items.join(if loose { "\n\n" } else { "\n" })
            }
            MarkdownKind::Container(Tag::Table(_)) => self.table(part),
            _ => self.blocks(&part.children, nested),
        }
    }

    fn item(&self, item: &Part<'_>, number: Option<u64>) -> String {
        let mut mark = number.map_or_else(|| "- ".into(), |number| format!("{number}. "));
        let indent = " ".repeat(mark.len());
        for child in &item.children {
            if let MarkdownKind::TaskMarker(checked) = child.node.kind {
                mark.push_str(if checked { "[x] " } else { "[ ] " });
            }
        }
        let mut text = String::new();
        let mut rest = &item.children[..];
        while !rest.is_empty() {
            let run = rest.iter().take_while(|part| !part.is_block()).count();
            let (now, later) = rest.split_at(run.max(1));
            let list = matches!(now[0].node.kind, MarkdownKind::Container(Tag::List(_)));
            let part = if run > 0 { self.line(now) } else { self.block(&now[0], true) };
            if !text.is_empty() && !part.is_empty() {
                // A list right below its item's text keeps the item tight.
                text.push_str(if list { "\n" } else { "\n\n" });
            }
            text.push_str(&part);
            rest = later;
        }
        let mut lines = text.lines();
        let mut out = format!("{mark}{}", lines.next().unwrap_or_default());
        for line in lines {
            out.push('\n');
            if !line.is_empty() {
                out.push_str(&indent);
                out.push_str(line);
            }
        }
        out
    }

    fn table(&self, table: &Part<'_>) -> String {
        let MarkdownKind::Container(Tag::Table(aligns)) = &table.node.kind else {
            return String::new();
        };
        let Some((head, body)) = table.children.split_first() else {
            return String::new();
        };
        let rows: Vec<_> = body.iter().filter(|row| self.touches(row)).collect();
        let columns: Vec<_> = (0..aligns.len())
            .filter(|ix| {
                let mut cells = std::iter::once(head).chain(rows.iter().copied()).filter_map(|row| row.children.get(*ix));
                cells.any(|cell| self.touches(cell))
            })
            .collect();
        // A header that is not selected still names the columns.
        let whole = Writer { source: self.source, chosen: head.seen.clone() };
        let header = if self.touches(head) { self } else { &whole };
        let row = |writer: &Self, row: &Part<'_>| {
            let cells = columns.iter().map(|ix| row.children.get(*ix).map_or(String::new(), |cell| writer.line(&cell.children)));
            format!("| {} |", cells.collect::<Vec<_>>().join(" | "))
        };
        let rule = columns.iter().map(|ix| match aligns[*ix] {
            Alignment::None => "---",
            Alignment::Left => ":--",
            Alignment::Center => ":-:",
            Alignment::Right => "--:",
        });
        let rule = format!("| {} |", rule.collect::<Vec<_>>().join(" | "));
        let lines = [row(header, head), rule].into_iter().chain(rows.into_iter().map(|line| row(self, line)));
        lines.collect::<Vec<_>>().join("\n")
    }

    fn code(&self, part: &Part<'_>, info: Option<&str>, text: &str) -> String {
        let cut = self.cut(part, text);
        // Whole lines keep the spaces they begin with.
        let start = match self.chosen.start < part.seen.start {
            true => 0,
            false => cut.start,
        };
        let code = text[start..cut.end].trim_end_matches('\n');
        let longest = code.split(|ch| ch != '`').map(str::len).max().unwrap_or_default();
        let fence = "`".repeat(3.max(longest + 1));
        format!("{fence}{}\n{code}\n{fence}", info.unwrap_or_default())
    }

    /// The bytes of `text` between the first and last of its chosen characters.
    fn cut(&self, part: &Part<'_>, text: &str) -> Range<usize> {
        let mut letters = text.char_indices().filter(|(_, ch)| !ch.is_whitespace()).zip(part.seen.clone());
        let mut chosen = letters.by_ref().filter(|(_, seen)| self.chosen.contains(seen)).map(|((at, ch), _)| at..at + ch.len_utf8());
        let Some(first) = chosen.next() else {
            return 0..0;
        };
        let last = chosen.last().unwrap_or(first.clone());
        first.start..last.end
    }

    /// Inline text without spaces at its ends.
    fn line(&self, parts: &[Part<'_>]) -> String {
        self.inline(parts).trim().to_owned()
    }

    fn inline(&self, parts: &[Part<'_>]) -> String {
        parts.iter().filter(|part| self.touches(part)).map(|part| self.span(part)).collect()
    }

    fn span(&self, part: &Part<'_>) -> String {
        let marked = |mark: &str| {
            let inner = self.inline(&part.children);
            let text = inner.trim();
            if text.is_empty() {
                return inner;
            }
            let (before, after) = (inner.len() - inner.trim_start().len(), inner.trim_end().len());
            format!("{}{mark}{text}{mark}{}", &inner[..before], &inner[after..])
        };
        match &part.node.kind {
            MarkdownKind::TaskMarker(_) => String::new(),
            MarkdownKind::Text(text) => {
                let mut cut = self.cut(part, text);
                // Spaces at an end that the selection goes on from.
                if self.chosen.start < part.seen.start {
                    cut.start = 0;
                }
                if part.seen.end < self.chosen.end {
                    cut.end = text.len();
                }
                // The backslash of an escaped mark stands before the text.
                let escape = cut.start == 0 && self.source[..part.node.source.start].ends_with('\\');
                let escape = if escape { "\\" } else { "" };
                match self.written(part) {
                    written if written == text => format!("{escape}{}", &text[cut]),
                    written if self.covers(part) => format!("{escape}{written}"),
                    _ => escaped(&text[cut]),
                }
            }
            _ if self.covers(part) => self.written(part).to_owned(),
            MarkdownKind::InlineCode(text) => {
                let code = &text[self.cut(part, text)];
                let mark = if code.contains('`') { "``" } else { "`" };
                format!("{mark}{code}{mark}")
            }
            MarkdownKind::Container(Tag::Strong) => marked("**"),
            MarkdownKind::Container(Tag::Emphasis) => marked("*"),
            MarkdownKind::Container(Tag::Strikethrough) => marked("~~"),
            // Links, pictures and formulas are never cut.
            _ => self.written(part).to_owned(),
        }
    }
}

fn depth(level: HeadingLevel) -> usize {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '~') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLY: &str = "## The **parser** fix\n\nIt drops the *last* token, see [the docs](https://a.b/c) and `flush()` now.\n\n1. First `one` step\n2. Second step\n   - nested **bold** words\n   - another\n\n- [x] done thing\n- [ ] open thing\n\n> A quoted line\n> and more\n\n```rust\nfn main() {\n    run();\n}\n```\n\n| Input | Got |\n|:--|--:|\n| `a b` | 3 |\n| c | **2** |\n\nThe end \\*really\\*.";

    fn picked(text: &str) -> Option<String> {
        of(REPLY, &Selected { text: text.into(), ..Selected::default() }, true)
    }

    #[test]
    fn a_whole_block_is_quoted_as_written() {
        assert_eq!(picked("The parser fix").as_deref(), Some("## The **parser** fix"));
        assert_eq!(
            picked("It drops the last token, see the docs and flush() now.").as_deref(),
            Some("It drops the *last* token, see [the docs](https://a.b/c) and `flush()` now."),
        );
        assert_eq!(picked("The end *really*.").as_deref(), Some("The end \\*really\\*."));
    }

    #[test]
    fn a_cut_text_keeps_its_marks() {
        assert_eq!(picked("parser fix").as_deref(), Some("**parser** fix"));
        assert_eq!(picked("the last tok").as_deref(), Some("the *last* tok"));
        assert_eq!(picked("st token").as_deref(), Some("*st* token"));
        assert_eq!(picked("see the do").as_deref(), Some("see [the docs](https://a.b/c)"));
        assert_eq!(picked("lush() now").as_deref(), Some("`lush()` now"));
        assert_eq!(picked("end *real").as_deref(), Some("end \\*real"));
    }

    #[test]
    fn a_line_of_a_list_or_quote_is_plain_until_it_is_whole() {
        assert_eq!(picked("one step").as_deref(), Some("`one` step"));
        assert_eq!(picked("First one step").as_deref(), Some("1. First `one` step"));
        assert_eq!(picked("bold wor").as_deref(), Some("**bold** wor"));
        assert_eq!(picked("nested bold words").as_deref(), Some("- nested **bold** words"));
        assert_eq!(picked("done thing").as_deref(), Some("- [x] done thing"));
        assert_eq!(picked("quoted line").as_deref(), Some("quoted line"));
        assert_eq!(picked("A quoted line and more").as_deref(), Some("> A quoted line\n> and more"));
    }

    #[test]
    fn several_items_keep_their_numbers_and_depth() {
        assert_eq!(
            picked("step 2. Second step nested bold").as_deref(),
            Some("1. step\n2. Second step\n   - nested **bold**"),
        );
        assert_eq!(picked("☐ open thing A quoted").as_deref(), Some("- [ ] open thing\n\n> A quoted"));
    }

    #[test]
    fn code_is_quoted_in_its_fence() {
        assert_eq!(picked("run();").as_deref(), Some("```rust\nrun();\n```"));
        assert_eq!(picked("fn main() {\n    run();\n}").as_deref(), Some("```rust\nfn main() {\n    run();\n}\n```"));
        assert_eq!(picked("more fn main() {\n    run();").as_deref(), Some("> more\n\n```rust\nfn main() {\n    run();\n```"));
    }

    #[test]
    fn cells_are_text_and_rows_a_table() {
        assert_eq!(picked("a b").as_deref(), Some("`a b`"));
        assert_eq!(picked("c 2").as_deref(), Some("| Input | Got |\n| :-- | --: |\n| c | **2** |"));
        assert_eq!(picked("Got a b 3").as_deref(), Some("|  | Got |\n| :-- | --: |\n| `a b` | 3 |"));
    }

    #[test]
    fn equal_passages_are_told_apart_by_the_text_around_them() {
        let source = "**same** here\n\nsame *there*\n\nsame here";
        let at = |before: &str, after: &str| {
            let selected = Selected { before: before.into(), text: "same".into(), after: after.into() };
            of(source, &selected, false)
        };
        assert_eq!(at("", " there").as_deref(), Some("same"));
        assert_eq!(at("", " here"), None, "bold in one place and plain in the other");
        assert_eq!(of(source, &Selected { text: "not there at all".into(), ..Selected::default() }, false), None);
    }

    #[test]
    fn a_formula_is_quoted_whole() {
        let source = "So $a^2 + b$ holds:\n\n$$\nx = 1\n$$\n\ndone";
        let quote = |text: &str| of(source, &Selected { text: text.into(), ..Selected::default() }, true);
        assert_eq!(quote("So $a^2 + b$ ho").as_deref(), Some("So $a^2 + b$ ho"));
        assert_eq!(quote("holds: $$x = 1$$ done").as_deref(), Some("holds:\n\n$$\nx = 1\n$$\n\ndone"));
    }
}
