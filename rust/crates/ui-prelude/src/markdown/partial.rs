//! What of a document that is still arriving can be drawn without changing
//! later.

use std::borrow::Cow;

use super::dialect::literal_star;

/// Longest link label, inline code and tag that is waited for. A longer one is
/// taken for plain text with a stray mark.
const LABEL: usize = 120;
const CODE: usize = 240;
const TAG: usize = 300;
/// The same for a link's address and a table's first row.
const ADDRESS: usize = 2000;

/// How far a document that grows at its end can be drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tail {
    /// Bytes that are written out. What follows may still turn into markup.
    pub ready: usize,
    /// Marks that close what is open there.
    pub closers: String,
}

impl Tail {
    /// The tail of a document that is complete.
    pub fn whole(source: &str) -> Self {
        Self { ready: source.len(), closers: String::new() }
    }

    /// The document to parse: the part of `source` that is ready, closed.
    pub fn complete<'a>(&self, source: &'a str) -> Cow<'a, str> {
        let ready = source.get(..self.ready).unwrap_or(source);
        if self.closers.is_empty() {
            Cow::Borrowed(ready)
        } else {
            Cow::Owned(format!("{ready}{}", self.closers))
        }
    }
}

/// A line after the marks of the quotes, lists and headings it is in.
pub(super) struct Line<'a> {
    pub(super) text: &'a str,
    /// Bytes before `text`.
    marks: usize,
    /// Whether it starts an item, a quote or a heading.
    starts: bool,
}

fn list_mark(line: &str) -> Option<usize> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let mark = match line.as_bytes().get(digits)? {
        b'-' | b'+' | b'*' if digits == 0 => 1,
        b'.' | b')' if (1..=9).contains(&digits) => digits + 1,
        _ => return None,
    };
    matches!(line.as_bytes().get(mark), Some(b' ' | b'\t')).then_some(mark)
}

pub(super) fn line(whole: &str, in_fence: bool) -> Line<'_> {
    let mut text = whole;
    let mut starts = false;
    loop {
        text = text.trim_start_matches([' ', '\t']);
        let heading = text.bytes().take_while(|byte| *byte == b'#').count();
        if let Some(rest) = text.strip_prefix('>') {
            text = rest;
            starts |= !in_fence;
        } else if in_fence {
            break;
        } else if let Some(mark) = list_mark(text) {
            text = &text[mark..];
            starts = true;
        } else if (1..=6).contains(&heading) && text[heading..].starts_with([' ', '\t']) {
            text = text[heading..].trim_start_matches([' ', '\t']);
            starts = true;
            break;
        } else {
            break;
        }
    }
    Line { text, marks: whole.len() - text.len(), starts }
}

/// The mark that opens a code block and how often it is repeated, when `text`
/// starts with one.
pub(super) fn fence_run(text: &str) -> Option<(u8, usize)> {
    let mark = *text.as_bytes().first()?;
    let count = if matches!(mark, b'`' | b'~') { run(text, 0) } else { 0 };
    (count >= 3 && !text[count..].contains('`')).then_some((mark, count))
}

/// Whether the start of a line may still become a mark of its block.
fn undecided(text: &str) -> bool {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    matches!(&text[digits..], "" | "." | ")")
        || text.bytes().all(|byte| b"-*+=#|:~`_> \t".contains(&byte))
}

fn run(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    bytes[at..].iter().take_while(|byte| **byte == bytes[at]).count()
}

/// How far `source`, of which more is to come, can be drawn.
pub fn tail(source: &str) -> Tail {
    let hold = |at: usize| Tail { ready: at, closers: String::new() };
    let mut fence: Option<(u8, usize)> = None;
    // Where the inline text of the last block starts, its last line, and the
    // rows of the table it may be.
    let (mut inline, mut last, mut body) = (0, 0, 0);
    let mut table: Option<(usize, usize)> = None;
    let mut at = 0;
    for whole in source.split_inclusive('\n') {
        let (start, next) = (at, at + whole.len());
        at = next;
        let ended = whole.ends_with('\n');
        let whole = whole.trim_end_matches(['\n', '\r']);
        let Line { text, marks, starts } = line(whole, fence.is_some());
        if let Some((mark, length)) = fence {
            let closing = text.trim_end();
            if !closing.is_empty() && closing.bytes().all(|byte| byte == mark) {
                if !ended {
                    return hold(start);
                }
                if closing.len() >= length {
                    fence = None;
                }
            }
            (inline, last, body) = (next, next, next);
            continue;
        }
        if text.trim().is_empty() {
            if !ended && marks > 0 {
                return hold(start);
            }
            (inline, last, body, table) = (next, next, next, None);
            continue;
        }
        if let Some(open) = fence_run(text) {
            if !ended {
                return hold(start);
            }
            fence = Some(open);
            (inline, last, body, table) = (next, next, next, None);
            continue;
        }
        if !ended && undecided(text) {
            // A table's second row also decides about its first.
            let first = table.filter(|(_, row)| *row == 0 && text.starts_with('|'));
            return hold(first.map_or(start, |(first, _)| first));
        }
        (last, body) = (start, start + marks);
        if starts {
            (inline, table) = (body, None);
        }
        if text.starts_with('|') {
            let (first, row) = table.map_or((start, 0), |(first, row)| (first, row + 1));
            // The second row decides whether the first is one.
            let waits = row == 0 || (row == 1 && !ended);
            if waits && (!ended || next == source.len()) && next - first < ADDRESS {
                return hold(first);
            }
            table = Some((first, row));
            let cell = text[1..].trim_start_matches([' ', '\t']);
            body = start + whole.len() - cell.len();
            inline = body;
        } else {
            table = None;
        }
    }
    if fence.is_some() {
        return hold(source.len());
    }
    let mut tail = inline_tail(source, inline);
    // A mark of a block shows with the first of its text.
    if tail.ready <= body && last < source.len() {
        tail = hold(last.min(tail.ready));
    }
    tail
}

/// A mark that opens emphasis: its character, how many, and where.
type Open = (u8, usize, usize);

fn closed(source: &str, mut ready: usize, mut open: Vec<Open>, code: Option<usize>) -> Tail {
    let mut closers = String::new();
    if let Some(ticks) = code {
        closers = "`".repeat(ticks);
    } else {
        // Marks with nothing after them show nothing, so they wait too.
        while let Some(&(_, count, at)) = open.last() {
            if !source[(at + count).min(ready)..ready].trim().is_empty() {
                break;
            }
            ready = ready.min(at);
            open.pop();
        }
        if !open.is_empty() {
            ready = source[..ready].trim_end().len();
        }
    }
    for (mark, count, _) in open.iter().rev() {
        closers.extend(std::iter::repeat_n(char::from(*mark), *count));
    }
    Tail { ready, closers }
}

fn inline_tail(source: &str, from: usize) -> Tail {
    let bytes = source.as_bytes();
    let end = source.len();
    let mut open: Vec<Open> = Vec::new();
    let mut at = from;
    while at < end {
        let rest = source.get(at..).unwrap_or_default();
        match bytes[at] {
            b'\\' => {
                if at + 1 == end {
                    return closed(source, at, open, None);
                }
                at += if bytes[at + 1].is_ascii_punctuation() { 2 } else { 1 };
            }
            b'`' => {
                let ticks = run(source, at);
                let inside = at + ticks;
                let mut seek = inside;
                let close = loop {
                    match source[seek..].find('`') {
                        Some(found) if run(source, seek + found) == ticks => break Some(seek + found),
                        Some(found) => seek += found + run(source, seek + found),
                        None => break None,
                    }
                };
                if let Some(close) = close {
                    at = close + ticks;
                    continue;
                }
                let code = &source[inside..];
                if code.len() > CODE {
                    at = inside;
                    continue;
                }
                // Marks at the end may be the first of the closing ones.
                let ready = source.trim_end_matches('`').len().max(inside);
                if source[inside..ready].trim().is_empty() {
                    return closed(source, at, open, None);
                }
                return closed(source, ready, open, Some(ticks));
            }
            mark @ (b'*' | b'_' | b'~') => {
                let count = run(source, at);
                let after = at + count;
                let before = source[..at].chars().next_back().filter(|_| at > from);
                let next = source[after..].chars().next();
                let mut left = count;
                let closes = before.is_some_and(|before| !before.is_whitespace())
                    && (mark != b'_' || next.is_none_or(|next| !next.is_alphanumeric()));
                while closes && left > 0 {
                    let Some(nth) = open.iter().rposition(|(kind, ..)| *kind == mark) else {
                        break;
                    };
                    let wanted = open[nth].1;
                    if wanted > left {
                        if next.is_none() {
                            // More of the closing marks may follow.
                            return closed(source, at, open, None);
                        }
                        open.truncate(nth + 1);
                        open[nth].1 -= left;
                        left = 0;
                    } else {
                        left -= wanted;
                        open.truncate(nth);
                    }
                }
                if left > 0 {
                    let Some(next) = next else {
                        return closed(source, at, open, None);
                    };
                    // A mark inside a word is seldom one, but some scripts have no
                    // spaces between words.
                    let apart = before
                        .is_none_or(|before| !before.is_alphanumeric() || before >= '\u{2e80}');
                    let literal = mark == b'*' && left == 1 && literal_star(before, next);
                    if apart && !literal && !next.is_whitespace() && left <= 3 {
                        match mark {
                            // Names start with one more often than emphasis does.
                            b'_' if left != 2 => {
                                let word = &source[after..];
                                if word.len() < 40 && !word.contains(char::is_whitespace) {
                                    return closed(source, at, open, None);
                                }
                            }
                            // `~30` says "about 30" more often than it strikes out.
                            b'~' if left == 1 => {}
                            _ => open.push((mark, left, after - left)),
                        }
                    }
                }
                at = after;
            }
            b'[' => {
                let start = if at > from && bytes[at - 1] == b'!' { at - 1 } else { at };
                let Some(label) = link_end(source, at, b'[', b']') else {
                    if rest.len() < LABEL && !rest.contains("\n\n") {
                        return closed(source, start, open, None);
                    }
                    at += 1;
                    continue;
                };
                match bytes.get(label) {
                    None => return closed(source, start, open, None),
                    Some(b'(') => match link_end(source, label, b'(', b')') {
                        Some(close) => at = close,
                        None if end - label < ADDRESS => {
                            return closed(source, start, open, None);
                        }
                        None => at = label,
                    },
                    Some(_) => at += 1,
                }
            }
            b'<' => {
                let tag = rest[1..].bytes().next();
                let named = tag.is_none_or(|byte| byte.is_ascii_alphabetic() || b"/!".contains(&byte));
                match rest.bytes().take(TAG).position(|byte| byte == b'>') {
                    Some(close) if named && !rest[..close].contains(char::is_whitespace) => {
                        at += close + 1;
                    }
                    None if named && rest.len() < TAG && !rest.contains(char::is_whitespace) => {
                        return closed(source, at, open, None);
                    }
                    _ => at += 1,
                }
            }
            b'&' if rest.len() < 12
                && rest[1..].bytes().all(|byte| byte == b'#' || byte.is_ascii_alphanumeric()) =>
            {
                return closed(source, at, open, None);
            }
            b'!' if at + 1 == end => return closed(source, at, open, None),
            _ => at += 1,
        }
    }
    closed(source, end, open, None)
}

/// Byte after the `close` that ends what opens at byte `at`.
fn link_end(source: &str, at: usize, open: u8, close: u8) -> Option<usize> {
    let bytes = source.as_bytes();
    let (mut depth, mut ix) = (0, at);
    while ix < bytes.len().min(at + ADDRESS) {
        match bytes[ix] {
            b'\\' => ix += 1,
            byte if byte == open => depth += 1,
            byte if byte == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(ix + 1);
                }
            }
            _ => {}
        }
        ix += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::{MarkdownKind, MarkdownNode, Tag, cut, parse_with_html_text};

    /// Every drawn character with the markup around it.
    fn drawn(source: &str, tail: &Tail) -> Vec<(char, String)> {
        fn write(nodes: &[MarkdownNode], around: &str, out: &mut Vec<(char, String)>) {
            for node in nodes {
                let text = match &node.kind {
                    MarkdownKind::Text(text) => text,
                    MarkdownKind::InlineCode(text) => {
                        out.extend(text.trim().chars().map(|c| (c, format!("{around}/code"))));
                        continue;
                    }
                    MarkdownKind::CodeBlock { text, .. } => {
                        out.extend(text.chars().map(|c| (c, format!("{around}/fence"))));
                        continue;
                    }
                    MarkdownKind::TaskMarker(done) => {
                        out.push((if *done { '☑' } else { '☐' }, around.to_owned()));
                        continue;
                    }
                    MarkdownKind::Rule => {
                        out.push(('―', around.to_owned()));
                        continue;
                    }
                    MarkdownKind::Container(tag) => {
                        let name = match tag {
                            Tag::Paragraph => String::new(),
                            Tag::Link { .. } | Tag::Image { .. } => "/link".into(),
                            Tag::Table(_) => "/table".into(),
                            tag => format!("/{tag:?}").chars().take(12).collect(),
                        };
                        let around = format!("{around}{name}");
                        if matches!(tag, Tag::Item) {
                            out.push(('•', around.clone()));
                        }
                        write(&node.children, &around, out);
                        continue;
                    }
                    _ => continue,
                };
                out.extend(text.chars().map(|c| (c, around.to_owned())));
            }
        }
        let whole = tail.complete(source);
        let mut nodes = parse_with_html_text(&whole);
        cut(&mut nodes, &whole, tail.ready);
        let mut out = Vec::new();
        write(&nodes, "", &mut out);
        out.retain(|(c, _)| !c.is_whitespace());
        out
    }

    /// Feed `source` one character at a time. Returns the first prefix after
    /// which something drawn before is gone or looks different.
    fn changes(source: &str) -> Option<String> {
        let mut before: Vec<(char, String)> = Vec::new();
        let ends = source.char_indices().map(|(at, _)| at).skip(1);
        for end in ends.chain([source.len()]) {
            let prefix = &source[..end];
            let tail = if end == source.len() { Tail::whole(source) } else { tail(prefix) };
            let now = drawn(prefix, &tail);
            if !now.starts_with(&before) {
                let at = before.iter().zip(&now).position(|(a, b)| a != b).unwrap_or(now.len());
                return Some(format!(
                    "{prefix:?}\n ready {} closers {:?}\n was {:?}\n now {:?}",
                    tail.ready,
                    tail.closers,
                    &before[at.saturating_sub(1)..before.len().min(at + 4)],
                    &now[at.saturating_sub(1).min(now.len())..now.len().min(at + 4)],
                ));
            }
            before = now;
        }
        None
    }

    #[test]
    fn nothing_drawn_changes_while_more_arrives() {
        let mut found = String::new();
        for source in [
            "**Looking at the parser**\n\nThe user wants `parse_line` to keep the *last* token.",
            "1. `Tokenizer::next` returns `None`.\n2. Flushed on `\\n`.\n   - so **last** is lost\n   - and `flush()`\n",
            "Before\n\n```rust\n#[test]\nfn a() {\n    let x = `y`;\n}\n```\n\nAfter **it** all",
            "| Input | Expected |\n|:--|--:|\n| `a b` | 3 |\n| **c** | 2 |\n\n## Planning the fix\n\nNext",
            "See [the docs](https://doc.rust-lang.org/std/iter) for `FusedIterator`:\n\n- keep the state\n- do **not** allocate\n",
            "> The iterator must stay *fused*, or `collect` could loop.\n\nWait, what about `\\r\\n`?",
            "***both*** and ~~gone~~ and **bold with `code` in it** and *one **two** three*.",
            "a * b * c, 2 * 3, x[0], f(a)[1], snake_case_name and a_b, 5*3 = 15, !done! #tag",
            "- [ ] open `t`\n- [x] done\n- plain\n\n---\n\nEnd &amp; &lt;b&gt; <https://a.b> \\* \\_x\\_",
            "日本語の**文章**と`コード`です。[リンク](https://a.b)。\n\n- `日`\n- é👩\u{200d}💻",
            "## Title `x` **y**\n\n### Next\n\ntext\n\n* star\n* list\n\n1) one\n2) two\n\n2024 was a year.",
            "~~~\nplain ~ text\n~~~\n\n- item\n\n  ```sh\n  ls `x`\n  ```\n\n- next",
            "``a`b`` and `` `c` `` end. An image ![alt text](a.png) and [[double]] and [note].",
            "**Bold:** text.\n**Next:** more\nplain line\n**Last:** done",
            "| a | b |\n\nnot a table | here",
            "| file | what |\n|---|---|\n| [a.ts](src/a.ts) | `x` |\n| **b** | about ~30 lines, ~5 of them |",
            "**注意：**内容，针对**“重连速度”**，继续。\n\n- **句号。**后续**（内容）**的",
            "词*“引号”，约 10~20 分钟，或 30~40 分钟，~~删除~~",
            "about ~30 lines~ more",
            "![shot](/Users/a/my work/a.png)\n\nAfter",
            "> **Note**\n> goes `on`\n>\n> - one\n> - two\n\ndone.",
        ] {
            if let Some(change) = changes(source) {
                found.push_str(&change);
                found.push('\n');
            }
        }
        assert!(found.is_empty(), "{found}");
    }

    #[test]
    fn only_a_little_waits() {
        let waiting = |source: &str| source[tail(source).ready..].to_owned();
        assert_eq!(waiting("Some **bold te"), "");
        assert_eq!(waiting("Some **bold** te"), "");
        assert_eq!(waiting("Some `code"), "");
        assert_eq!(waiting("Some **"), "**");
        assert_eq!(waiting("Some **bold*"), "*");
        assert_eq!(waiting("See [the do"), "[the do");
        assert_eq!(waiting("- "), "- ");
        assert_eq!(waiting("- a\n-"), "-");
        assert_eq!(waiting("a\n\n``"), "``");
        assert_eq!(waiting("a\n\n| b | c |\n|--"), "| b | c |\n|--");
        assert_eq!(waiting("```\ncode\n``"), "``");
        // A stray mark does not hold back what follows it for long.
        assert_eq!(waiting(&format!("half-open [0, 1) {}", "word ".repeat(40))), "");
        assert_eq!(waiting("the range 0 < x"), "");
    }
}
