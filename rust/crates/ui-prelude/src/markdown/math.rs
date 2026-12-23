//! TeX in settled Markdown: `\(…\)`, `\[…\]`, `$…$` and `$$…$$`.
//!
//! Formulas leave the text before CommonMark reads it, because TeX is full of
//! Markdown punctuation. A token of private-use characters stands in for each
//! one, and the parsed tree gets them back: as formulas in prose, and as their
//! source anywhere else, such as code, links and HTML.

use std::ops::Range;

use pulldown_cmark::{CowStr, Tag};

use super::{MarkdownKind, MarkdownNode};

const OPEN: char = '\u{E0F0}';
const CLOSE: char = '\u{E0F1}';

struct Formula {
    raw: Range<usize>,
    tex: String,
    display: bool,
}

pub(super) struct Extracted<'a> {
    source: &'a str,
    pub(super) text: String,
    formulas: Vec<Formula>,
    /// Where the text stops matching the source: offsets in each, ascending.
    cuts: Vec<(usize, usize)>,
}

/// The text with its formulas taken out, or `None` when it has none.
pub(super) fn extract(source: &str) -> Option<Extracted<'_>> {
    if !source.contains(['$', '\\']) || source.contains([OPEN, CLOSE]) {
        return None;
    }
    let mut out = Extracted {
        source,
        text: String::with_capacity(source.len()),
        formulas: Vec::new(),
        cuts: vec![(0, 0)],
    };
    let mut at = 0;
    while at < source.len() {
        at = out.line(at);
    }
    (!out.formulas.is_empty()).then_some(out)
}

impl Extracted<'_> {
    /// Copies source from one line start to a later one.
    fn line(&mut self, start: usize) -> usize {
        let source = self.source;
        let end = line_end(source, start);
        let prefix = start + container_prefix(&source[start..end]);
        if let Some(after) = fence(source, prefix, end) {
            self.text.push_str(&source[start..after]);
            return after;
        }
        self.text.push_str(&source[start..prefix]);
        let quoted = source[start..prefix].contains('>');
        let mut at = prefix;
        if let Some((close, after, tex)) = display(source, prefix) {
            // Beside a table, or above what would underline a heading, the
            // formula needs a blank line to stay a block of its own.
            let above = source[..start].lines().next_back().unwrap_or_default();
            if prefix == start && above.trim_start().starts_with('|') {
                self.text.push('\n');
            }
            self.formula(prefix..close, tex, true, quoted);
            let next = source[after..].lines().next().unwrap_or_default().trim();
            let underline = !next.is_empty()
                && (next.bytes().all(|byte| byte == b'=') || next.bytes().all(|byte| byte == b'-'));
            if underline {
                self.text.push('\n');
            }
            self.text.push_str(&source[close..after]);
            self.cuts.push((self.text.len(), after));
            return after;
        }
        while let Some(ch) = source[at..].chars().next() {
            let step = match ch {
                '\n' => {
                    self.text.push('\n');
                    return at + 1;
                }
                '`' => {
                    let run = run(source, at, '`');
                    code_end(source, at + run, run).map_or(run, |end| end - at)
                }
                '\\' if source[at + 1..].starts_with('(') => {
                    if let Some((close, tex)) = inline_parenthesis(source, at) {
                        self.formula(at..close, tex, false, quoted);
                        at = close;
                        continue;
                    }
                    2
                }
                '\\' => 1 + source[at + 1..].chars().next().filter(|ch| *ch != '\n').map_or(0, char::len_utf8),
                '$' => {
                    let run = run(source, at, '$');
                    if let Some((close, tex)) = inline_dollar(source, at, run) {
                        self.formula(at..close, tex, false, quoted);
                        at = close;
                        continue;
                    }
                    run
                }
                _ => ch.len_utf8(),
            };
            let copied = &source[at..at + step];
            self.text.push_str(copied);
            at += step;
            if copied.ends_with('\n') {
                return at;
            }
        }
        at
    }

    fn formula(&mut self, raw: Range<usize>, tex: &str, display: bool, quoted: bool) {
        let tex = if quoted {
            let lines = tex.split('\n').enumerate().map(|(ix, line)| match ix {
                0 => line,
                _ => line.trim_start_matches([' ', '\t', '>']),
            });
            lines.collect::<Vec<_>>().join("\n")
        } else {
            tex.to_owned()
        };
        self.text.push(OPEN);
        self.text.push_str(&self.formulas.len().to_string());
        self.text.push(CLOSE);
        self.cuts.push((self.text.len(), raw.end));
        self.formulas.push(Formula {
            raw,
            tex: tex.trim().to_owned(),
            display,
        });
    }

    /// The source offset of an offset in the text.
    fn offset(&self, at: usize) -> usize {
        let ix = self.cuts.partition_point(|(text, _)| *text <= at).max(1) - 1;
        let (text, source) = self.cuts[ix];
        let next = self.cuts.get(ix + 1).map_or(self.source.len(), |cut| cut.1);
        (source + (at - text)).min(next)
    }

    /// The text before the first token, its formula, and the text after it.
    fn token<'t>(&self, text: &'t str) -> Option<(&'t str, &Formula, &'t str)> {
        let (before, rest) = text.split_once(OPEN)?;
        let (index, after) = rest.split_once(CLOSE)?;
        Some((before, self.formulas.get(index.parse::<usize>().ok()?)?, after))
    }

    /// `text` with every token written out as its source.
    fn raw(&self, text: &str) -> Option<String> {
        let (mut out, mut rest) = (String::new(), text);
        while let Some((before, formula, after)) = self.token(rest) {
            out.push_str(before);
            out.push_str(&self.source[formula.raw.clone()]);
            rest = after;
        }
        (!out.is_empty()).then(|| out + rest)
    }

    fn raw_in(&self, text: &mut String) {
        if let Some(raw) = self.raw(text) {
            *text = raw;
        }
    }

    /// Puts the formulas back into the parsed tree.
    pub(super) fn restore(&self, nodes: Vec<MarkdownNode>) -> Vec<MarkdownNode> {
        let mut out = Vec::with_capacity(nodes.len());
        for mut node in nodes {
            node.source = self.offset(node.source.start)..self.offset(node.source.end);
            node.children = self.restore(node.children);
            let cow = |text: &mut CowStr<'static>| {
                if let Some(raw) = self.raw(text) {
                    *text = raw.into();
                }
            };
            match &mut node.kind {
                MarkdownKind::Text(text) if text.contains(OPEN) => {
                    let text = std::mem::take(text);
                    self.split(&text, &node.source, &mut out);
                    continue;
                }
                MarkdownKind::InlineCode(text) | MarkdownKind::FootnoteReference(text) => {
                    self.raw_in(text);
                }
                MarkdownKind::CodeBlock { info, text } => {
                    self.raw_in(text);
                    info.iter_mut().for_each(|info| self.raw_in(info));
                }
                MarkdownKind::Container(
                    Tag::Link {
                        dest_url, title, ..
                    }
                    | Tag::Image {
                        dest_url, title, ..
                    },
                ) => {
                    cow(dest_url);
                    cow(title);
                }
                MarkdownKind::Container(Tag::Paragraph) if node.children.iter().any(is_display) => {
                    paragraphs(node, &mut out);
                    continue;
                }
                _ => {}
            }
            out.push(node);
        }
        // Lines before and after a display formula end where it begins.
        let breaks: Vec<bool> = (0..out.len())
            .map(|ix| {
                matches!(out[ix].kind, MarkdownKind::SoftBreak | MarkdownKind::HardBreak)
                    && (out.get(ix + 1).is_some_and(is_display)
                        || (ix > 0 && is_display(&out[ix - 1])))
            })
            .collect();
        let mut ix = 0;
        out.retain(|_| {
            ix += 1;
            !breaks[ix - 1]
        });
        out
    }

    fn split(&self, text: &str, source: &Range<usize>, out: &mut Vec<MarkdownNode>) {
        let mut rest = text;
        let mut push = |source: Range<usize>, kind| {
            out.push(MarkdownNode {
                source,
                kind,
                children: Vec::new(),
            });
        };
        let mut start = source.start;
        while let Some((before, formula, after)) = self.token(rest) {
            if !before.is_empty() {
                push(start..formula.raw.start, MarkdownKind::Text(before.to_owned()));
            }
            push(
                formula.raw.clone(),
                MarkdownKind::Math {
                    tex: formula.tex.clone(),
                    display: formula.display,
                },
            );
            (rest, start) = (after, formula.raw.end);
        }
        if !rest.is_empty() {
            push(start..source.end.max(start), MarkdownKind::Text(rest.to_owned()));
        }
    }
}

fn is_display(node: &MarkdownNode) -> bool {
    matches!(node.kind, MarkdownKind::Math { display: true, .. })
}

/// Splits a paragraph into the text around its display formulas and those.
fn paragraphs(paragraph: MarkdownNode, out: &mut Vec<MarkdownNode>) {
    let mut run: Vec<MarkdownNode> = Vec::new();
    let mut flush = |run: &mut Vec<MarkdownNode>, out: &mut Vec<MarkdownNode>| {
        if let (Some(first), Some(last)) = (run.first(), run.last()) {
            out.push(MarkdownNode {
                source: first.source.start..last.source.end,
                kind: MarkdownKind::Container(Tag::Paragraph),
                children: std::mem::take(run),
            });
        }
    };
    for child in paragraph.children {
        if is_display(&child) {
            flush(&mut run, out);
            out.push(child);
        } else {
            run.push(child);
        }
    }
    flush(&mut run, out);
}

/// Past the newline that ends the line at `at`.
fn line_end(source: &str, at: usize) -> usize {
    source[at..].find('\n').map_or(source.len(), |end| at + end + 1)
}

/// Indentation, quote marks and list markers before a line's own text.
fn container_prefix(line: &str) -> usize {
    let blank = |text: &str| text.len() - text.trim_start_matches([' ', '\t']).len();
    let mut at = blank(line);
    loop {
        let rest = &line[at..];
        let marker = if rest.starts_with('>') {
            1
        } else {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            let marker = match rest[digits..].bytes().next() {
                Some(b'.' | b')') if (1..=9).contains(&digits) => digits + 1,
                Some(b'-' | b'*' | b'+') if digits == 0 => 1,
                _ => return at,
            };
            if !rest[marker..].starts_with([' ', '\t']) {
                return at;
            }
            marker
        };
        at += marker;
        at += blank(&line[at..]);
    }
}

/// How many `mark`s stand at `at`.
fn run(source: &str, at: usize, mark: char) -> usize {
    source[at..].bytes().take_while(|byte| *byte == mark as u8).count()
}

/// The end of a fenced code block that opens at `at`, on the line up to `end`.
fn fence(source: &str, at: usize, end: usize) -> Option<usize> {
    let mark = source[at..].chars().next().filter(|ch| matches!(ch, '`' | '~'))?;
    let open = run(source, at, mark);
    if open < 3 || (mark == '`' && source[at + open..end].contains('`')) {
        return None;
    }
    let mut line = end;
    while line < source.len() {
        let end = line_end(source, line);
        let text = source[line..end].trim_start_matches([' ', '\t', '>']);
        let close = run(text, 0, mark);
        if close >= open && text[close..].trim().is_empty() {
            return Some(end);
        }
        line = end;
    }
    Some(source.len())
}

/// Whether a blank line starts at `at`.
fn blank_line(source: &str, at: usize) -> bool {
    let line = &source[at..line_end(source, at)];
    line.trim_start_matches([' ', '\t', '>']).trim().is_empty()
}

/// The end of inline code whose opening run of `size` backticks ends at `at`.
fn code_end(source: &str, mut at: usize, size: usize) -> Option<usize> {
    while at < source.len() {
        match source.as_bytes()[at] {
            b'`' => {
                let found = run(source, at, '`');
                at += found;
                if found == size {
                    return Some(at);
                }
            }
            b'\n' if blank_line(source, at + 1) => return None,
            _ => at += 1,
        }
    }
    None
}

/// The offset of `\` followed by `close`, unless `open` comes first. An
/// escaped backslash, as in a `\\` row end, starts neither.
fn backslash_close(source: &str, mut at: usize, open: u8, close: u8, lines: bool) -> Option<usize> {
    let bytes = source.as_bytes();
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => match bytes.get(at + 1) {
                Some(next) if *next == close => return Some(at),
                Some(next) if *next == open => return None,
                Some(b'\\') => at += 2,
                _ => at += 1,
            },
            b'\n' if !lines && blank_line(source, at + 1) => return None,
            _ => at += 1,
        }
    }
    None
}

/// `\(…\)`, within one paragraph.
fn inline_parenthesis(source: &str, at: usize) -> Option<(usize, &str)> {
    let close = backslash_close(source, at + 2, b'(', b')', false)?;
    let tex = &source[at + 2..close];
    (!tex.trim().is_empty()).then_some((close + 2, tex))
}

/// The next run of `$` at or after `at`, and its size.
fn dollars(source: &str, mut at: usize, lines: bool) -> Option<(usize, usize)> {
    let bytes = source.as_bytes();
    while at < bytes.len() {
        match bytes[at] {
            b'$' => return Some((at, run(source, at, '$'))),
            b'\\' => at += 2,
            b'\n' if !lines && blank_line(source, at + 1) => return None,
            _ => at += 1,
        }
    }
    None
}

/// `$…$`, or the same with longer runs, within one paragraph. Micromark pairs
/// any two dollar signs; a single one here must also hug its formula and not
/// precede a digit, so that prices stay text.
fn inline_dollar(source: &str, at: usize, size: usize) -> Option<(usize, &str)> {
    let start = at + size;
    let (close, found) = dollars(source, start, false)?;
    let tex = source.get(start..close)?;
    let after = close + found;
    if found != size || tex.trim().is_empty() {
        return None;
    }
    let spaced = (
        tex.starts_with(char::is_whitespace),
        tex.ends_with(char::is_whitespace),
    );
    let digit = source[after..].starts_with(|ch: char| ch.is_ascii_digit());
    (size > 1 || (spaced.0 == spaced.1 && !digit)).then_some((after, tex))
}

/// A `\[…\]` or `$$…$$` block: alone on its lines, over any number of them.
/// Yields the end of the formula, the start of the next line, and the TeX.
fn display(source: &str, at: usize) -> Option<(usize, usize, &str)> {
    let rest = &source[at..];
    let (tex, close) = if rest.starts_with("\\[") {
        let close = backslash_close(source, at + 2, b'[', b']', true)?;
        (&source[at + 2..close], close + 2)
    } else if rest.starts_with("$$") {
        let open = run(source, at, '$');
        let (close, found) = dollars(source, at + open, true)?;
        let tex = source.get(at + open..close)?;
        // Only a fence of its own line reaches over blank lines.
        let fenced = tex.starts_with('\n') || tex.starts_with("\r\n");
        let blank = tex.match_indices('\n').any(|(ix, _)| ix > 0 && blank_line(tex, ix + 1) && ix + 1 < tex.len());
        if found < open || (blank && !fenced) {
            return None;
        }
        (tex, close + found)
    } else {
        return None;
    };
    let after = line_end(source, close);
    let coded = tex.lines().skip(1).any(|line| line.trim_start().starts_with("```"));
    (!coded && !tex.trim().is_empty() && source[close..after].trim().is_empty())
        .then_some((close, after, tex))
}

#[cfg(test)]
mod tests {
    use super::super::parse_with_math;
    use super::*;

    /// Formulas in document order: display ones in double brackets.
    fn formulas(source: &str) -> Vec<String> {
        fn walk(nodes: &[MarkdownNode], out: &mut Vec<String>) {
            for node in nodes {
                if let MarkdownKind::Math { tex, display } = &node.kind {
                    out.push(if *display { format!("[[{tex}]]") } else { tex.clone() });
                }
                walk(&node.children, out);
            }
        }
        let mut out = Vec::new();
        walk(&parse_with_math(source), &mut out);
        out
    }

    fn shape(source: &str) -> Vec<String> {
        parse_with_math(source)
            .iter()
            .map(|node| match &node.kind {
                MarkdownKind::Math { tex, .. } => format!("math {tex}"),
                MarkdownKind::Container(tag) => format!("{tag:?}").split(['(', ' ']).next().unwrap().to_owned(),
                _ => "other".to_owned(),
            })
            .collect()
    }

    #[test]
    fn reads_every_delimiter() {
        assert_eq!(
            formulas("Let \\( x_1 \\) and $y^2$ be\n\\[\na_1 + b_1 \\\\[2pt]\n\\]\n\n$$z$$\n\n$$\nw\n\nv\n$$"),
            ["x_1", "y^2", "[[a_1 + b_1 \\\\[2pt]]]", "[[z]]", "[[w\n\nv]]"]
        );
        assert_eq!(formulas("in text $$x$$ here"), ["x"]);
        assert_eq!(formulas("**\\(a\\)** and the $n$th"), ["a", "n"]);
    }

    #[test]
    fn prices_shell_variables_and_escapes_stay_text() {
        for source in [
            "It costs $5 and $6.",
            "between $5/$10",
            "echo $HOME and $PATH",
            "a \\$x$ b",
            "\\\\(x\\\\)",
            "open \\(x",
            "\\[x\\] trailing",
            "one $x\n\ny$ two",
        ] {
            assert!(formulas(source).is_empty(), "{source}");
        }
    }

    #[test]
    fn code_and_links_keep_their_source() {
        for source in [
            "```sh\necho $x$ \\(y\\)\n```",
            "`$x$`",
            "    let a = \"$x$\";",
            "~~~\n$$\nx\n$$\n~~~",
            "[a](https://e.com/$b$)",
        ] {
            let nodes = parse_with_math(source);
            assert_eq!(nodes, super::super::parse_with_html_text(source), "{source}");
        }
        assert_eq!(formulas("`$a` then $b$ and `c$`"), ["b"]);
    }

    #[test]
    fn display_formulas_split_their_paragraph() {
        assert_eq!(shape("Text\n$$x$$\nmore"), ["Paragraph", "math x", "Paragraph"]);
        assert_eq!(shape("\\[x\\]\n---"), ["math x", "other"]);
        assert_eq!(shape("| a |\n| - |\n| b |\n$$x$$"), ["Table", "math x"]);
        let list = &parse_with_math("- one\n  $$x$$\n- two")[0];
        assert!(list.children[0].children.iter().any(is_display));
        assert_eq!(formulas("> $$\n> a\n> + b\n> $$"), ["[[a\n+ b]]"]);
    }

    #[test]
    fn nodes_keep_source_offsets() {
        let source = "a $x$ b\n\n# c";
        let nodes = parse_with_math(source);
        assert_eq!(&source[nodes[0].children[1].source.clone()], "$x$");
        assert_eq!(&source[nodes[1].source.clone()], "# c");
    }
}
