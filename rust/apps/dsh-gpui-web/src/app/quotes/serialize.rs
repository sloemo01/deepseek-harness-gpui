//! Draft → prompt serialization with Markdown quote boundaries.
//!
//! Port of `input/prompt.ts` (`serializeDraftPrompt` and
//! `joinQuoteBoundaries`). The native draft has no reference chips, so the
//! conversion runs the oracle's reference-free fast path: text and quote
//! tokens in position order, then the boundary join.

use dsh_client_ui_core::composer::format_quote_text;

use super::draft::QuoteAnchor;

/// The blank line that always separates a quote from adjacent text.
const QUOTE_SEPARATOR: &str = "\n\n";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Text(String),
    Quote(String),
}

impl Token {
    fn is_quote(&self) -> bool {
        matches!(self, Self::Quote(_))
    }
}

/// Keep only the typed line breaks of whitespace trimmed beside a quote.
fn line_breaks(whitespace: &str) -> String {
    whitespace.chars().filter(|c| *c == '\n').collect()
}

/// Join tokens so the newline run beside each quote is one blank line plus the
/// line breaks typed there.
fn join_quote_boundaries(tokens: &[Token]) -> String {
    let mut out = String::new();
    for (index, token) in tokens.iter().enumerate() {
        let after_quote = index > 0 && tokens[index - 1].is_quote();
        match token {
            Token::Quote(text) => {
                if after_quote {
                    out.push_str(QUOTE_SEPARATOR);
                }
                out.push_str(&format_quote_text(text));
            }
            Token::Text(text) => {
                let before_quote = tokens.get(index + 1).is_some_and(Token::is_quote);
                let start = if after_quote {
                    text.len() - text.trim_start().len()
                } else {
                    0
                };
                let end = if before_quote {
                    text.trim_end().len()
                } else {
                    text.len()
                };
                if start >= end {
                    if after_quote && before_quote {
                        out.push_str(QUOTE_SEPARATOR);
                        out.push_str(&line_breaks(text));
                    }
                } else {
                    if after_quote {
                        out.push_str(QUOTE_SEPARATOR);
                        out.push_str(&line_breaks(&text[..start]));
                    }
                    out.push_str(&text[start..end]);
                    if before_quote {
                        out.push_str(&line_breaks(&text[end..]));
                        out.push_str(QUOTE_SEPARATOR);
                    }
                }
            }
        }
    }
    out
}

/// Concatenate text tokens, keeping runs together like the oracle's
/// `pushText`.
fn push_text(tokens: &mut Vec<Token>, text: &str) {
    if text.is_empty() {
        return;
    }
    match tokens.last_mut() {
        Some(Token::Text(last)) => last.push_str(text),
        _ => tokens.push(Token::Text(text.to_owned())),
    }
}

/// Serialize one draft revision: the draft text with each quote expanded in
/// position order, its escaping trimmed, and one blank line at every quote
/// boundary.
pub(crate) fn serialize_draft_prompt(text: &str, quotes: &[QuoteAnchor]) -> String {
    let mut anchors: Vec<(usize, &QuoteAnchor)> = quotes
        .iter()
        .map(|quote| (quote.offset.min(text.len()), quote))
        .collect();
    anchors.sort_by_key(|(offset, _)| *offset);
    let mut tokens = Vec::new();
    let mut cursor = 0;
    for (offset, quote) in anchors {
        if offset > cursor {
            push_text(&mut tokens, &text[cursor..offset]);
        }
        tokens.push(Token::Quote(quote.text.clone()));
        cursor = offset;
    }
    push_text(&mut tokens, &text[cursor..]);
    if let Some(Token::Text(first)) = tokens.first_mut() {
        let trimmed = first.trim_start().to_owned();
        *first = trimmed;
    }
    if let Some(Token::Text(last)) = tokens.last_mut() {
        let trimmed = last.trim_end().to_owned();
        *last = trimmed;
    }
    tokens.retain(|token| !matches!(token, Token::Text(text) if text.is_empty()));
    join_quote_boundaries(&tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchor(offset: usize, text: &str) -> QuoteAnchor {
        QuoteAnchor {
            offset,
            text: text.to_owned(),
            label: None,
        }
    }

    #[test]
    fn format_quote_text_prefixes_every_normalised_line() {
        assert_eq!(format_quote_text("one line"), "> one line");
        assert_eq!(format_quote_text("one\ntwo"), "> one\n> two");
        assert_eq!(format_quote_text("a\r\nb\rc"), "> a\n> b\n> c");
        assert_eq!(format_quote_text(""), "> ");
        assert_eq!(format_quote_text("\n"), "> \n> ");
    }

    #[test]
    fn quote_only_draft_is_a_markdown_blockquote() {
        assert_eq!(
            serialize_draft_prompt("", &[anchor(0, "quoted")]),
            "> quoted"
        );
        assert_eq!(
            serialize_draft_prompt("", &[anchor(0, "one\ntwo")]),
            "> one\n> two"
        );
    }

    #[test]
    fn text_quote_text_gets_one_blank_line_on_each_side() {
        assert_eq!(
            serialize_draft_prompt("before  after", &[anchor(7, "quoted")]),
            "before\n\n> quoted\n\nafter"
        );
        // Whitespace beside the quote is trimmed, but a line break typed in
        // that run is a line break the author meant to keep.
        assert_eq!(
            serialize_draft_prompt("before   \n\t  after", &[anchor(7, "quoted")]),
            "before\n\n> quoted\n\n\nafter"
        );
    }

    #[test]
    fn consecutive_quotes_are_separated_by_one_blank_line() {
        assert_eq!(
            serialize_draft_prompt("", &[anchor(0, "one"), anchor(0, "two")]),
            "> one\n\n> two"
        );
        assert_eq!(
            serialize_draft_prompt("  ", &[anchor(1, "one"), anchor(1, "two")]),
            "> one\n\n> two"
        );
    }

    #[test]
    fn typed_line_breaks_beside_a_quote_are_kept() {
        // Two blank lines typed before the quote keep their extra breaks
        // before the mandatory separator.
        assert_eq!(
            serialize_draft_prompt("before\n\n\n", &[anchor(11, "quoted")]),
            "before\n\n\n\n\n> quoted"
        );
        // A single typed break stays inside the text run.
        assert_eq!(
            serialize_draft_prompt("before\n", &[anchor(7, "quoted")]),
            "before\n\n\n> quoted"
        );
        // Typed breaks after the quote come before its mandatory separator.
        assert_eq!(
            serialize_draft_prompt("\n\nafter", &[anchor(0, "quoted")]),
            "> quoted\n\n\n\nafter"
        );
    }

    #[test]
    fn leading_and_trailing_draft_whitespace_is_trimmed() {
        assert_eq!(
            serialize_draft_prompt("  \n hello  \n", &[]),
            "hello"
        );
        assert_eq!(
            serialize_draft_prompt("  hello  ", &[anchor(7, "quoted")]),
            "hello\n\n> quoted"
        );
    }

    #[test]
    fn carriage_returns_in_quote_text_are_normalised() {
        assert_eq!(
            serialize_draft_prompt("", &[anchor(0, "a\r\nb\rc")]),
            "> a\n> b\n> c"
        );
    }

    #[test]
    fn anchors_past_the_draft_land_at_its_end() {
        assert_eq!(
            serialize_draft_prompt("hello", &[anchor(99, "quoted")]),
            "hello\n\n> quoted"
        );
    }
}
