//! Reply Markdown reduced to the plain text that is read aloud (oracle
//! `dsh-read-aloud/src/speech-text.ts`, 0.3.0-rc.3).
//!
//! The oracle parses with mdast + GFM; this port reads pulldown-cmark events
//! with the GFM extensions and rebuilds the node boundaries the oracle's
//! reduction depends on: adjacent text merges into one text node, and the
//! inline content of a tight list item counts as a paragraph.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// Longest inline formula, in UTF-16 code units, that is read as written; a
/// longer one is skipped.
const INLINE_MATH_LIMIT: usize = 20;

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_FOOTNOTES
}

/// Convert reply Markdown to the text a voice reads. Paragraphs, headings and
/// list items become lines; emphasis, links and inline code keep their text;
/// code blocks, tables, block formulas, images, HTML and footnotes are left out.
///
/// Returns plain text with one line per block, or an empty string when nothing
/// is readable prose.
pub(crate) fn speech_text(markdown: &str) -> String {
    let spoken = spoken(&without_formulas(markdown));
    let mut joined = String::with_capacity(spoken.len());
    // `/[ \t]+\n/g` → `\n`.
    let mut pending = String::new();
    for char in spoken.chars() {
        match char {
            ' ' | '\t' => pending.push(char),
            '\n' => {
                pending.clear();
                joined.push('\n');
            }
            _ => {
                joined.push_str(&pending);
                pending.clear();
                joined.push(char);
            }
        }
    }
    joined.push_str(&pending);
    // `/\n{2,}/g` → `\n`.
    let mut collapsed = String::with_capacity(joined.len());
    for char in joined.chars() {
        if char == '\n' && collapsed.ends_with('\n') {
            continue;
        }
        collapsed.push(char);
    }
    collapsed.trim_matches(js_space).to_owned()
}

/// JavaScript `\s` and the code points `String.prototype.trim` removes.
pub(crate) fn js_space(char: char) -> bool {
    matches!(
        char,
        '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// Take the formulas out of the source before it is parsed for speech. A short
/// inline formula stays as literal text; a dollar inside code or HTML delimits
/// nothing.
fn without_formulas(markdown: &str) -> String {
    let mut result = String::with_capacity(markdown.len());
    let mut at = 0;
    for (start, end) in literal_ranges(markdown) {
        if start < at {
            continue;
        }
        result.push_str(&replace_formulas(&markdown[at..start]));
        result.push_str(&markdown[start..end]);
        at = end;
    }
    result.push_str(&replace_formulas(&markdown[at..]));
    result
}

/// Source byte ranges the parser read as code or HTML, in document order.
fn literal_ranges(markdown: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut html_block: Option<usize> = None;
    for (event, range) in Parser::new_ext(markdown, options()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => ranges.push((range.start, range.end)),
            Event::Start(Tag::HtmlBlock) => html_block = Some(ranges.len()),
            Event::End(TagEnd::HtmlBlock) => html_block = None,
            Event::Html(_) if html_block.is_some() => {
                let index = html_block.unwrap_or_default();
                match ranges.get_mut(index) {
                    Some(block) => block.1 = block.1.max(range.end),
                    None => ranges.push((range.start, range.end)),
                }
            }
            Event::Code(_) | Event::Html(_) | Event::InlineHtml(_) => {
                ranges.push((range.start, range.end));
            }
            _ => {}
        }
    }
    ranges.sort_unstable();
    ranges
}

fn is_digit(char: Option<char>) -> bool {
    char.is_some_and(|char| char.is_ascii_digit())
}

/// `markdown.replace(FORMULA, spokenFormula)` on one slice, where `FORMULA` is
/// `/(?<!\\)\$\$[\s\S]+?\$\$|(?<!\\)\$(?!\s)([^$\n]+?)(?<!\s)\$(?!\d)/g`.
fn replace_formulas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        let escaped = index > 0 && chars[index - 1] == '\\';
        if chars[index] == '$' && !escaped {
            if let Some(end) = block_formula(&chars, index) {
                index = end;
                continue;
            }
            if let Some((end, inline)) = inline_formula(&chars, index) {
                let inline: String = inline.iter().collect();
                if inline.encode_utf16().count() <= INLINE_MATH_LIMIT {
                    for char in inline.chars() {
                        if is_markdown_punctuation(char) {
                            out.push('\\');
                        }
                        out.push(char);
                    }
                }
                index = end;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

/// `\$\$[\s\S]+?\$\$` at `start`: the end of the match.
fn block_formula(chars: &[char], start: usize) -> Option<usize> {
    if chars.get(start + 1) != Some(&'$') {
        return None;
    }
    let mut close = start + 3;
    while close + 1 < chars.len() {
        if chars[close] == '$' && chars[close + 1] == '$' {
            return Some(close + 2);
        }
        close += 1;
    }
    None
}

/// `\$(?!\s)([^$\n]+?)(?<!\s)\$(?!\d)` at `start`: the end of the match and the group.
fn inline_formula(chars: &[char], start: usize) -> Option<(usize, &[char])> {
    let first = *chars.get(start + 1)?;
    if js_space(first) || first == '$' || first == '\n' {
        return None;
    }
    let mut close = start + 2;
    while close < chars.len() {
        match chars[close] {
            '\n' => return None,
            '$' => {
                if !js_space(chars[close - 1]) && !is_digit(chars.get(close + 1).copied()) {
                    return Some((close + 1, &chars[start + 1..close]));
                }
                return None;
            }
            _ => close += 1,
        }
    }
    None
}

/// ASCII punctuation, each of which Markdown reads literally after a backslash.
fn is_markdown_punctuation(char: char) -> bool {
    matches!(char, '!'..='/' | ':'..='@' | '['..='`' | '{'..='~')
}

/// The oracle's `spoken(parse(...))` over pulldown-cmark events.
fn spoken(markdown: &str) -> String {
    let mut out = String::new();
    // Merged text of the current mdast text node.
    let mut text = String::new();
    // Depth inside nodes whose whole subtree is left out.
    let mut skipped = 0usize;
    // Open list items, each true while its inline content forms an implicit paragraph.
    let mut items: Vec<bool> = Vec::new();
    let mut paragraph = 0usize;

    fn flush(text: &mut String, out: &mut String) {
        if text.is_empty() {
            return;
        }
        out.push_str(&text_value(text));
        text.clear();
    }
    let close_implicit = |items: &mut Vec<bool>, out: &mut String| {
        if let Some(open) = items.last_mut()
            && *open
        {
            *open = false;
            out.push('\n');
        }
    };

    for event in Parser::new_ext(markdown, options()) {
        if skipped > 0 {
            match event {
                Event::Start(_) => skipped += 1,
                Event::End(_) => skipped -= 1,
                _ => {}
            }
            continue;
        }
        let inline = matches!(
            event,
            Event::Text(_)
                | Event::Code(_)
                | Event::SoftBreak
                | Event::HardBreak
                | Event::InlineHtml(_)
                | Event::FootnoteReference(_)
                | Event::Start(Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. })
        );
        if inline
            && paragraph == 0
            && let Some(open) = items.last_mut()
        {
            *open = true;
        }
        match &event {
            Event::Text(value) => text.push_str(value),
            Event::SoftBreak => text.push('\n'),
            _ => flush(&mut text, &mut out),
        }
        match &event {
            Event::Text(_) | Event::SoftBreak => {}
            Event::Code(value) => out.push_str(value),
            Event::HardBreak => out.push('\n'),
            Event::Start(Tag::Paragraph | Tag::Heading { .. }) => {
                close_implicit(&mut items, &mut out);
                paragraph += 1;
            }
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_)) => {
                paragraph -= 1;
                out.push('\n');
            }
            Event::Start(Tag::Item) => items.push(false),
            Event::End(TagEnd::Item) => {
                close_implicit(&mut items, &mut out);
                items.pop();
            }
            Event::Start(Tag::List(_) | Tag::BlockQuote(_)) => {
                close_implicit(&mut items, &mut out);
            }
            Event::Start(Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. }) => {}
            Event::End(
                TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::List(_)
                | TagEnd::BlockQuote(_),
            ) => {}
            Event::Start(_) => {
                // Code, tables, HTML, images, footnote definitions and node
                // types a later parser version adds are left out.
                close_implicit_block(&event, &mut items, &mut out);
                skipped = 1;
            }
            _ => {}
        }
    }
    flush(&mut text, &mut out);
    out
}

/// A block left out still ends the implicit paragraph of its list item.
fn close_implicit_block(event: &Event<'_>, items: &mut [bool], out: &mut String) {
    let block = matches!(
        event,
        Event::Start(
            Tag::CodeBlock(_)
                | Tag::HtmlBlock
                | Tag::Table(_)
                | Tag::FootnoteDefinition(_)
                | Tag::MetadataBlock(_)
                | Tag::DefinitionList
        )
    );
    if block
        && let Some(open) = items.last_mut()
        && *open
    {
        *open = false;
        out.push('\n');
    }
}

/// A text node's spoken value: a source line break is spacing, and emphasis
/// markers the parser left unpaired are not read.
fn text_value(text: &str) -> String {
    // `/\s*\n\s*/g` → ` `: a whitespace run holding a newline becomes one space.
    let chars: Vec<char> = text.chars().collect();
    let mut spaced = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        if !js_space(chars[index]) {
            spaced.push(chars[index]);
            index += 1;
            continue;
        }
        let mut end = index;
        while end < chars.len() && js_space(chars[end]) {
            end += 1;
        }
        if chars[index..end].contains(&'\n') {
            spaced.push(' ');
        } else {
            spaced.extend(&chars[index..end]);
        }
        index = end;
    }
    // `/\*\*|__|~~/g` → ``.
    let chars: Vec<char> = spaced.chars().collect();
    let mut out = String::with_capacity(spaced.len());
    let mut index = 0;
    while index < chars.len() {
        let pair = chars.get(index + 1) == Some(&chars[index]);
        if pair && matches!(chars[index], '*' | '_' | '~') {
            index += 2;
            continue;
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}
