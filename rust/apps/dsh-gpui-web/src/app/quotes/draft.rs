//! Composer quote anchors: insertion at the caret and re-anchoring on edits.
//!
//! The native composer stays a plain text editor, so a quote is stored as a
//! zero-width anchor at the caret where it was inserted rather than as an
//! editor node. The draft text is serialized with the quotes expanded in
//! position order (see [`super::serialize`]), which is what the oracle's
//! atomic `QuoteNode` produces too.

/// One composer quote: the selected text and the draft offset it sits at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QuoteAnchor {
    /// Byte offset in the draft text, clamped into it after later edits.
    pub(super) offset: usize,
    /// The selected text, without Markdown quote markers.
    pub(super) text: String,
    /// Short name the chip shows in place of the text.
    pub(super) label: Option<String>,
}

/// Insert one quote at `offset`; equal offsets keep insertion order.
pub(crate) fn insert(quotes: &mut Vec<QuoteAnchor>, offset: usize, text: String) {
    insert_named(quotes, offset, text, None);
}

/// [`insert`], showing `label` on the chip.
pub(super) fn insert_named(quotes: &mut Vec<QuoteAnchor>, offset: usize, text: String, label: Option<String>) {
    quotes.push(QuoteAnchor { offset, text, label });
    quotes.sort_by_key(|quote| quote.offset);
}

/// Move anchors across the edit that turned `before` into `after`. An anchor
/// the edit covers stays at the edit's seam so the quote keeps its place.
pub(crate) fn reanchor(quotes: &mut Vec<QuoteAnchor>, before: &str, after: &str) {
    if quotes.is_empty() || before == after {
        return;
    }
    let prefix = common_prefix(before, after);
    let suffix = common_suffix(before, after, prefix);
    let removed = before.len() - prefix - suffix;
    let inserted = after.len() - prefix - suffix;
    let tail = before.len() - suffix;
    for quote in quotes.iter_mut() {
        quote.offset = if quote.offset <= prefix {
            quote.offset
        } else if quote.offset >= tail {
            (quote.offset + inserted).saturating_sub(removed)
        } else {
            prefix
        };
        quote.offset = quote.offset.min(after.len());
    }
}

/// What the composer keeps once the Host took the message `sent`: text typed
/// after it and quotes added since. A message edited while it was on its way
/// stays whole.
pub(crate) fn unsent(
    (sent, sent_quotes): (&str, &[QuoteAnchor]),
    draft: &str,
    quotes: &[QuoteAnchor],
) -> (String, Vec<QuoteAnchor>) {
    let rest = draft.strip_prefix(sent).map_or(draft, str::trim_start).to_owned();
    let mut taken: Vec<&str> = sent_quotes.iter().map(|quote| quote.text.as_str()).collect();
    let mut kept: Vec<QuoteAnchor> = quotes
        .iter()
        .filter(|quote| match taken.iter().position(|text| *text == quote.text) {
            Some(at) => {
                taken.remove(at);
                false
            }
            None => true,
        })
        .cloned()
        .collect();
    reanchor(&mut kept, draft, &rest);
    (rest, kept)
}

/// Byte length of the shared prefix, rounded down to a character boundary.
fn common_prefix(before: &str, after: &str) -> usize {
    let mut shared = 0;
    let mut left = before.char_indices();
    let mut right = after.char_indices();
    loop {
        match (left.next(), right.next()) {
            (Some((at, a)), Some((_, b))) if a == b => shared = at + a.len_utf8(),
            _ => return shared,
        }
    }
}

/// Byte length of the shared suffix after `prefix`, rounded to a character
/// boundary.
fn common_suffix(before: &str, after: &str, prefix: usize) -> usize {
    let mut shared = 0;
    let mut left = before[prefix..].chars().rev();
    let mut right = after[prefix..].chars().rev();
    loop {
        match (left.next(), right.next()) {
            (Some(a), Some(b)) if a == b => shared += a.len_utf8(),
            _ => return shared,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchored(quotes: &[(usize, &str)]) -> Vec<QuoteAnchor> {
        quotes
            .iter()
            .map(|(offset, text)| QuoteAnchor {
                offset: *offset,
                text: (*text).to_owned(),
                label: None,
            })
            .collect()
    }

    #[test]
    fn insertion_keeps_position_order_and_equal_offsets_stable() {
        let mut quotes = Vec::new();
        insert(&mut quotes, 5, "second".into());
        insert(&mut quotes, 0, "first".into());
        insert(&mut quotes, 5, "third".into());
        assert_eq!(
            quotes,
            anchored(&[(0, "first"), (5, "second"), (5, "third")])
        );
    }

    #[test]
    fn typing_after_an_anchor_moves_it_with_the_text() {
        let mut quotes = anchored(&[(5, "quoted")]);
        reanchor(&mut quotes, "hello", "hello world");
        assert_eq!(quotes, anchored(&[(5, "quoted")]));
        reanchor(&mut quotes, "hello world", "hello there world");
        assert_eq!(quotes, anchored(&[(5, "quoted")]));
        // Typing at the anchor's own position pushes it back with the text.
        reanchor(&mut quotes, "hello there world", "hello there, world");
        assert_eq!(quotes, anchored(&[(5, "quoted")]));
    }

    #[test]
    fn deleting_before_an_anchor_pulls_it_back() {
        let mut quotes = anchored(&[(6, "quoted")]);
        reanchor(&mut quotes, "abc def", "ac def");
        assert_eq!(quotes, anchored(&[(5, "quoted")]));
    }

    #[test]
    fn an_edit_over_the_anchor_keeps_it_at_the_seam() {
        let mut quotes = anchored(&[(3, "quoted")]);
        reanchor(&mut quotes, "abcdef", "abXYef");
        assert_eq!(quotes, anchored(&[(2, "quoted")]));
    }

    #[test]
    fn multibyte_edits_stay_on_character_boundaries() {
        let mut quotes = anchored(&[(4, "quoted")]);
        reanchor(&mut quotes, "héllo", "héllo 世界");
        assert_eq!(quotes, anchored(&[(4, "quoted")]));
        reanchor(&mut quotes, "héllo 世界", "hi 世界");
        assert_eq!(quotes[0].offset, 1);
    }

    #[test]
    fn anchors_past_a_shrunk_draft_are_clamped() {
        let mut quotes = anchored(&[(9, "quoted")]);
        reanchor(&mut quotes, "0123456789", "012");
        assert_eq!(quotes, anchored(&[(3, "quoted")]));
    }
}
