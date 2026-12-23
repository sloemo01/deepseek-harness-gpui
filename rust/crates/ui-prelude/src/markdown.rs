//! CommonMark/GFM presentation data with source-offset identity during streaming.

use std::ops::Range;

pub use pulldown_cmark::{Alignment, CodeBlockKind, HeadingLevel, Tag};
use pulldown_cmark::{Event, Options, Parser};

mod dialect;
mod math;
mod outline;
mod partial;

pub use outline::{first_line, newest_line, newest_passage, plain};
pub use partial::{Tail, tail};

#[derive(Clone, Debug, PartialEq)]
pub enum MarkdownKind {
    Container(Tag<'static>),
    CodeBlock { info: Option<String>, text: String },
    Text(String),
    InlineCode(String),
    /// TeX source without its delimiters.
    Math { tex: String, display: bool },
    SoftBreak,
    HardBreak,
    Rule,
    TaskMarker(bool),
    FootnoteReference(String),
}

/// A block or inline node. Code blocks keep their source text separate from inline styling.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkdownNode {
    pub source: Range<usize>,
    pub kind: MarkdownKind,
    pub children: Vec<Self>,
}

/// Parse a settled document. Raw HTML is not presented or executed.
pub fn parse(source: &str) -> Vec<MarkdownNode> {
    parse_at(source, 0, false)
}

/// Parse a settled document and present its raw HTML as the text it is written
/// in, with line breaks as spaces.
pub fn parse_with_html_text(source: &str) -> Vec<MarkdownNode> {
    parse_at(source, 0, true)
}

/// [`parse_with_html_text`] of a document whose TeX is set as formulas.
pub fn parse_with_math(source: &str) -> Vec<MarkdownNode> {
    match math::extract(source) {
        Some(found) => found.restore(parse_with_html_text(&found.text)),
        None => parse_with_html_text(source),
    }
}

/// [`parse`] of a document whose TeX is set as formulas.
pub fn parse_without_html(source: &str) -> Vec<MarkdownNode> {
    match math::extract(source) {
        Some(found) => found.restore(parse(&found.text)),
        None => parse(source),
    }
}

/// Whether [`parse_with_math`] finds a formula in `source`.
pub fn has_math(source: &str) -> bool {
    math::extract(source).is_some()
}

/// Byte of `source` where the text of the code block `node` starts.
pub fn code_start(source: &str, node: &MarkdownNode) -> usize {
    let span = &source[node.source.clone()];
    match &node.kind {
        MarkdownKind::CodeBlock { info: Some(_), .. } => {
            node.source.start + span.find('\n').map_or(span.len(), |at| at + 1)
        }
        _ => node.source.start,
    }
}

/// Leave of `nodes`, parsed from `source`, what is written before byte `end`.
/// The markup around a cut text stays complete.
pub fn cut(nodes: &mut Vec<MarkdownNode>, source: &str, end: usize) {
    let keep = nodes.iter().take_while(|node| node.source.start < end).count();
    nodes.truncate(keep);
    let Some(last) = nodes.last_mut().filter(|node| node.source.end > end) else {
        return;
    };
    let start = match &last.kind {
        MarkdownKind::CodeBlock { .. } => code_start(source, last),
        // The marks before inline code.
        MarkdownKind::InlineCode(_) => {
            let span = &source[last.source.clone()];
            last.source.start + span.len() - span.trim_start_matches('`').len()
        }
        _ => last.source.start,
    };
    let left = end.saturating_sub(start);
    let shorten = |text: &mut String| {
        let mut left = left.min(text.len());
        while !text.is_char_boundary(left) {
            left -= 1;
        }
        text.truncate(left);
    };
    let empty = match &mut last.kind {
        MarkdownKind::Text(text) | MarkdownKind::InlineCode(text) => {
            shorten(text);
            text.is_empty()
        }
        MarkdownKind::CodeBlock { text, .. } => {
            shorten(text);
            false
        }
        MarkdownKind::Container(tag) => {
            let had = !last.children.is_empty();
            let cell = matches!(tag, Tag::TableCell);
            cut(&mut last.children, source, end);
            had && last.children.is_empty() && !cell
        }
        _ => false,
    };
    if empty {
        nodes.pop();
    }
}

fn parse_at(whole: &str, base: usize, html_text: bool) -> Vec<MarkdownNode> {
    let joined = dialect::Joined::new(whole);
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_GFM;
    let mut blocks = Vec::new();
    let mut stack: Vec<MarkdownNode> = Vec::new();
    for (event, span) in Parser::new_ext(&joined.text, options).into_offset_iter() {
        let source = base + joined.offset(span.start)..base + joined.offset(span.end);
        let node = |kind| MarkdownNode {
            source: source.clone(),
            kind,
            children: Vec::new(),
        };
        let item = match event {
            Event::Start(Tag::HtmlBlock) if html_text => {
                stack.push(node(MarkdownKind::Container(Tag::Paragraph)));
                continue;
            }
            Event::End(pulldown_cmark::TagEnd::HtmlBlock) if html_text => {
                stack.pop().expect("balanced CommonMark events")
            }
            Event::Html(html) | Event::InlineHtml(html) if html_text => {
                node(MarkdownKind::Text(joined.written(html).replace('\n', " ")))
            }
            Event::Start(Tag::HtmlBlock)
            | Event::End(pulldown_cmark::TagEnd::HtmlBlock)
            | Event::Html(_)
            | Event::InlineHtml(_) => continue,
            Event::Start(tag) => {
                let kind = match tag {
                    Tag::CodeBlock(fence) => MarkdownKind::CodeBlock {
                        info: match fence {
                            CodeBlockKind::Indented => None,
                            CodeBlockKind::Fenced(info) => Some(joined.written(info)),
                        },
                        text: String::new(),
                    },
                    other => MarkdownKind::Container(joined.tag(other)),
                };
                stack.push(node(kind));
                continue;
            }
            Event::End(_) => {
                let mut ended = stack.pop().expect("balanced CommonMark events");
                match ended.kind {
                    MarkdownKind::Container(Tag::Paragraph | Tag::Item) => {
                        dialect::recover_image(&mut ended, whole, base);
                    }
                    // Only `~~` strikes out.
                    MarkdownKind::Container(Tag::Strikethrough)
                        if !whole[ended.source.start - base..].starts_with("~~") =>
                    {
                        let mark = |source| MarkdownNode {
                            source,
                            kind: MarkdownKind::Text("~".into()),
                            children: Vec::new(),
                        };
                        let Range { start, end } = ended.source;
                        let siblings =
                            stack.last_mut().map_or(&mut blocks, |parent| &mut parent.children);
                        siblings.push(mark(start..start + 1));
                        siblings.append(&mut ended.children);
                        siblings.push(mark(end - 1..end));
                        continue;
                    }
                    _ => {}
                }
                ended
            }
            Event::Text(text) => {
                let text = joined.written(text);
                if text.is_empty() {
                    continue;
                }
                if let Some(MarkdownNode {
                    kind: MarkdownKind::CodeBlock { text: body, .. },
                    ..
                }) = stack.last_mut()
                {
                    body.push_str(&text);
                    continue;
                }
                node(MarkdownKind::Text(text.replace('\t', " ")))
            }
            Event::Code(text) => node(MarkdownKind::InlineCode(joined.written(text).replace('\t', " "))),
            Event::SoftBreak => node(MarkdownKind::SoftBreak),
            Event::HardBreak => node(MarkdownKind::HardBreak),
            Event::Rule => node(MarkdownKind::Rule),
            Event::TaskListMarker(checked) => node(MarkdownKind::TaskMarker(checked)),
            Event::FootnoteReference(name) => {
                node(MarkdownKind::FootnoteReference(joined.written(name)))
            }
            Event::InlineMath(_) | Event::DisplayMath(_) => continue,
        };
        if let Some(parent) = stack.last_mut() {
            parent.children.push(item);
        } else {
            blocks.push(item);
        }
    }
    blocks
}

/// Streaming blocks retain their absolute source offset when they move from tail to prefix.
/// Use `(generation(), node.source.start)` as the render identity for a top-level block.
#[derive(Default)]
pub struct StreamingMarkdown {
    source: String,
    generation: u64,
    cut: usize,
    frozen: Vec<MarkdownNode>,
    tail: Vec<MarkdownNode>,
    document_links: bool,
    settled: bool,
}

impl StreamingMarkdown {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn blocks(&self) -> impl Iterator<Item = &MarkdownNode> {
        self.frozen.iter().chain(&self.tail)
    }

    /// Replace a cumulative snapshot. A non-append snapshot invalidates prior render identities.
    pub fn update(&mut self, source: &str) {
        if let Some(chunk) = source.strip_prefix(&self.source) {
            self.append(chunk);
        } else {
            *self = Self {
                generation: self.generation + 1,
                ..Self::default()
            };
            self.append(source);
        }
    }

    pub fn append(&mut self, chunk: &str) {
        if chunk.is_empty() {
            return;
        }
        self.source.push_str(chunk);
        if !self.document_links && chunk.contains('[') {
            self.document_links = true;
            self.cut = 0;
            self.frozen.clear();
        }
        self.settled = false;
        self.tail = parse_at(&self.source[self.cut..], self.cut, false);

        // References and footnotes resolve across blocks; use the full grammar when they may occur.
        if self.document_links || self.tail.len() <= 2 {
            return;
        }
        let count = self.tail.len() - 2;
        let end = self.tail[count - 1].source.end;
        let next = self.tail[count].source.start;
        let cut = self.source[..next].rfind('\n').map_or(0, |i| i + 1);
        if cut >= end {
            self.cut = cut;
            self.frozen.extend(self.tail.drain(..count));
        }
    }

    /// Reparse the whole document once at completion.
    pub fn settle(&mut self) {
        if !self.settled {
            self.frozen.clear();
            self.cut = 0;
            self.tail = parse(&self.source);
            self.settled = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_text_keeps_its_markup() {
        let shown = |source: &str, end: usize| {
            fn write(nodes: &[MarkdownNode], out: &mut String) {
                for node in nodes {
                    match &node.kind {
                        MarkdownKind::Text(text) => out.push_str(text),
                        MarkdownKind::InlineCode(text) => *out += &format!("<{text}>"),
                        MarkdownKind::CodeBlock { text, .. } => *out += &format!("[{text}]"),
                        MarkdownKind::Container(Tag::Strong) => {
                            out.push('*');
                            write(&node.children, out);
                            out.push('*');
                        }
                        MarkdownKind::Container(_) => {
                            write(&node.children, out);
                            out.push('|');
                        }
                        _ => out.push(' '),
                    }
                }
            }
            let mut nodes = parse(source);
            cut(&mut nodes, source, end);
            let mut out = String::new();
            write(&nodes, &mut out);
            out
        };
        assert_eq!(shown("one **two three** four", 9), "one *two*|");
        assert_eq!(shown("one **two three** four", 99), "one *two three* four|");
        assert_eq!(shown("a `bcd` e", 5), "a <bc>|");
        assert_eq!(shown("a\n\n```rs\nlet x;\n```\n\nb", 12), "a|[let]");
        assert_eq!(shown("- one\n- two", 7), "one||");
        assert_eq!(shown("é\n", 1), "");
        let table = "| a | b |\n|---|---|\n| c | d |\n| e | f |";
        assert_eq!(shown(table, 24), "a|b||c|||");
    }

    #[test]
    fn a_tab_is_a_space_in_a_line_of_text_and_stays_in_a_code_block() {
        let blocks = parse("a\tb `c\td`\n\n```\n\te\n```");
        let kinds: Vec<_> = blocks[0].children.iter().map(|node| &node.kind).collect();
        assert!(
            matches!(&kinds[..], [MarkdownKind::Text(text), MarkdownKind::InlineCode(code)] if text == "a b " && code == "c d"),
            "{kinds:?}"
        );
        assert!(matches!(&blocks[1].kind, MarkdownKind::CodeBlock { text, .. } if text == "\te\n"));
    }

    #[test]
    fn presents_html_as_text_on_request() {
        let blocks = parse_with_html_text("<note>\none\n</note>\n\na <b>c</b>");
        let text = |node: &MarkdownNode| {
            node.children
                .iter()
                .map(|child| match &child.kind {
                    MarkdownKind::Text(text) => text.as_str(),
                    _ => "",
                })
                .collect::<String>()
        };
        assert_eq!(text(&blocks[0]).trim_end(), "<note> one </note>");
        assert_eq!(text(&blocks[1]), "a <b>c</b>");
    }

    #[test]
    fn presents_gfm_blocks_and_inlines_without_raw_html() {
        let blocks = parse(
            "# Head\n\n**strong** ~~strike~~ `code` <b>text</b>\n\n| A | B |\n| :- | -: |\n| x | y |\n\n<script>omitted</script>",
        );
        assert!(matches!(
            blocks[0].kind,
            MarkdownKind::Container(Tag::Heading {
                level: HeadingLevel::H1,
                ..
            })
        ));
        let paragraph = &blocks[1].children;
        assert!(
            paragraph
                .iter()
                .any(|node| node.kind == MarkdownKind::Container(Tag::Strong))
        );
        assert!(
            paragraph
                .iter()
                .any(|node| node.kind == MarkdownKind::Container(Tag::Strikethrough))
        );
        assert!(
            paragraph
                .iter()
                .any(|node| node.kind == MarkdownKind::InlineCode("code".into()))
        );
        assert!(
            paragraph
                .iter()
                .any(|node| node.kind == MarkdownKind::Text("text".into()))
        );
        assert_eq!(
            blocks[2].kind,
            MarkdownKind::Container(Tag::Table(vec![Alignment::Left, Alignment::Right]))
        );
        assert_eq!(blocks.len(), 3);
    }

    #[test]
    fn streamed_fence_and_ambiguous_tail_match_full_parse_on_every_chunk() {
        let mut state = StreamingMarkdown::default();
        let mut source = String::new();
        for chunk in [
            "Intro\n\n",
            "First\n\n",
            "Next\n---\n\n",
            "```",
            "`rust\n",
            "println!(\"你\");\n",
            "```\n",
            "continued\n",
            "````",
            "\n\nAfter",
        ] {
            source.push_str(chunk);
            state.append(chunk);
            assert_eq!(
                state.blocks().cloned().collect::<Vec<_>>(),
                parse(&source),
                "{source}"
            );
        }
        assert!(!state.frozen.is_empty());
        assert_eq!(state.generation(), 0);
        state.settle();
        assert_eq!(state.blocks().cloned().collect::<Vec<_>>(), parse(&source));
    }

    #[test]
    fn late_reference_definitions_and_replaced_streams_refresh_prior_blocks() {
        let mut state = StreamingMarkdown::default();
        let source = "[earlier][link]\n\nSome\n\nMore\n\n";
        state.update(source);
        state.update(&format!("{source}[link]: https://example.com"));
        assert!(matches!(
            state.blocks().next().unwrap().children[0].kind,
            MarkdownKind::Container(Tag::Link { .. })
        ));
        assert_eq!(state.generation(), 0);
        state.update("new transcript");
        assert_eq!(state.generation(), 1);
        assert_eq!(
            state.blocks().cloned().collect::<Vec<_>>(),
            parse("new transcript")
        );
    }
}
