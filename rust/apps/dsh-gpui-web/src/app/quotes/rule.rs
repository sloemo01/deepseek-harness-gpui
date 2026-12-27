//! The sent-message user-text rule: blockquote runs become quote nodes and the
//! newline runs beside them become inline separators.
//!
//! Port of `quote-rule.ts` (`quoteRule`, order -10). The rule runs before the
//! other user-text rules, so explicit `> ` lines never render as Markdown
//! blockquotes and an inline `>` mid-line stays plain text.

use dsh_session_message_quotes::units::u042b::{
    MessageQuoteRange, message_quote_ranges, quote_text_of,
};

/// One node of a sent message's text flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Node {
    /// Plain text, rendered by the Markdown user-text renderer.
    Text { start: usize, end: usize },
    /// One blockquote run (`id: 'quote'`); `text` is its decoded excerpt.
    Quote { start: usize, end: usize, text: String },
    /// A run of two or more newlines beside a quote (`id: 'text'`): the first
    /// blank line displays as a space and each further newline as a break.
    Separator { start: usize, end: usize, breaks: usize },
}

/// Recognize every quote node and separator of one message, in text order.
///
/// `ranges` are the message's blockquote runs; passing none returns the whole
/// text as one node.
pub(super) fn nodes(text: &str, ranges: &[MessageQuoteRange]) -> Vec<Node> {
    if ranges.is_empty() {
        return vec![Node::Text {
            start: 0,
            end: text.len(),
        }];
    }
    let mut nodes = Vec::new();
    let mut cursor = 0;
    let mut from = 0;
    while let Some(node) = rule_match(text, ranges, from) {
        let (start, end) = match &node {
            Node::Text { start, end } | Node::Separator { start, end, .. } => (*start, *end),
            Node::Quote { start, end, .. } => (*start, *end),
        };
        if start > cursor {
            let after_quote = nodes.last().is_some_and(|last| matches!(last, Node::Quote { .. }));
            push_text(text, &mut nodes, cursor, start, after_quote);
        }
        nodes.push(node);
        cursor = cursor.max(end);
        if end <= from {
            break;
        }
        from = end;
    }
    if cursor < text.len() {
        let after_quote = nodes.last().is_some_and(|last| matches!(last, Node::Quote { .. }));
        push_text(text, &mut nodes, cursor, text.len(), after_quote);
    }
    nodes
}

/// Append a plain-text node with the whitespace a quote boundary consumes
/// trimmed: a quote owns the spaces around it, so the flow keeps no double gap.
fn push_text(text: &str, nodes: &mut Vec<Node>, start: usize, end: usize, after_quote: bool) {
    let mut slice = &text[start..end];
    let mut begin = start;
    if after_quote {
        let trimmed = slice.trim_start_matches([' ', '\t', '\n']);
        begin += slice.len() - trimmed.len();
        slice = trimmed;
    }
    let slice = slice.trim_end_matches([' ', '\t', '\n']);
    if slice.is_empty() {
        return;
    }
    nodes.push(Node::Text {
        start: begin,
        end: begin + slice.len(),
    });
}

/// One step of the oracle matcher: the next quote node or separator at or
/// after `from`.
fn rule_match(text: &str, ranges: &[MessageQuoteRange], from: usize) -> Option<Node> {
    for range in ranges {
        if range.end < from {
            continue;
        }
        let mut before = range.start;
        while before > 0 && text.as_bytes()[before - 1] == b'\n' {
            before -= 1;
        }
        if before >= from
            && let Some(node) = separator(before, range.start)
        {
            return Some(node);
        }
        if range.start >= from {
            return Some(Node::Quote {
                start: range.start,
                end: range.end,
                text: quote_text_of(&text[range.start..range.end]),
            });
        }
        let mut after = range.end;
        while text.as_bytes().get(after) == Some(&b'\n') {
            after += 1;
        }
        if let Some(node) = separator(range.end, after) {
            return Some(node);
        }
    }
    None
}

/// `separator()` of the oracle: fewer than two newlines are no separator, and
/// the display keeps one space plus a break per further newline.
fn separator(start: usize, end: usize) -> Option<Node> {
    let run = end.checked_sub(start)?;
    (run >= 2).then(|| Node::Separator {
        start,
        end,
        breaks: run - 2,
    })
}

/// All quote runs of one message, for callers that need them without nodes.
pub(super) fn ranges(text: &str) -> Vec<MessageQuoteRange> {
    message_quote_ranges(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(text: &str, nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .map(|node| match node {
                Node::Text { start, end } => format!("t:{:?}", &text[*start..*end]),
                Node::Quote { text: excerpt, .. } => format!("q:{excerpt}"),
                Node::Separator { breaks, .. } => format!("s:{breaks}"),
            })
            .collect()
    }

    #[test]
    fn plain_text_has_no_rule_match() {
        assert_eq!(
            text_of("nothing quoted here", &nodes("nothing quoted here", &[])),
            [r#"t:"nothing quoted here""#]
        );
        // An inline `>` mid-line is ordinary text.
        let text = "a > b\nnot a quote";
        assert_eq!(
            text_of(text, &nodes(text, &ranges(text))),
            [r#"t:"a > b\nnot a quote""#]
        );
    }

    #[test]
    fn quote_ranges_exclude_blank_runs_and_keep_inline_marks_as_text() {
        assert_eq!(ranges("nothing"), Vec::new());
        assert_eq!(ranges("> \n>  \n"), Vec::new());
        let found = ranges("a > b\n  > kept\n> two");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].start, 6);
        assert_eq!(quote_text_of("  > kept\n> two"), "kept\ntwo");
    }

    #[test]
    fn blockquote_lines_become_one_quote_node() {
        let text = "intro\n> one\n>   two\noutro";
        assert_eq!(
            text_of(text, &nodes(text, &ranges(text))),
            [r#"t:"intro""#, "q:one\n  two", r#"t:"outro""#]
        );
    }

    #[test]
    fn a_blank_line_beside_a_quote_displays_as_one_space() {
        let text = "before\n\n> quoted\n\nafter";
        assert_eq!(
            text_of(text, &nodes(text, &ranges(text))),
            ["t:\"before\"", "s:0", "q:quoted", "s:0", "t:\"after\""]
        );
    }

    #[test]
    fn further_newlines_beside_a_quote_become_line_breaks() {
        let text = "before\n\n\n> quoted\n\n\n\nafter";
        assert_eq!(
            text_of(text, &nodes(text, &ranges(text))),
            ["t:\"before\"", "s:1", "q:quoted", "s:2", "t:\"after\""]
        );
    }

    #[test]
    fn a_single_newline_beside_a_quote_is_not_a_separator() {
        let text = "> one\nstill quoted\n> two";
        assert_eq!(
            text_of(text, &nodes(text, &ranges(text))),
            ["q:one", r#"t:"still quoted""#, "q:two"]
        );
        let text = "lead\n> quoted";
        assert_eq!(
            text_of(text, &nodes(text, &ranges(text))),
            [r#"t:"lead""#, "q:quoted"]
        );
    }

    #[test]
    fn consecutive_quotes_keep_their_separators() {
        let text = "> one\n\n> two";
        assert_eq!(
            text_of(text, &nodes(text, &ranges(text))),
            ["q:one", "s:0", "q:two"]
        );
    }

    #[test]
    fn blank_quote_lines_stay_inside_their_run() {
        // The run's first line is empty; the decoded excerpt keeps the line
        // break, which the chip collapses for its one-line display.
        let text = "> \n> real";
        assert_eq!(text_of(text, &nodes(text, &ranges(text))), ["q:\nreal"]);
    }
}
