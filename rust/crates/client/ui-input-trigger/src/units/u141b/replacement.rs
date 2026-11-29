//! Pick-time replacement invariants shared by trigger consumers.
//!
//! The editor owns the atomic chip node itself; this module pins the oracle
//! replacement decisions around that node so every native shell implements
//! the same span CAS, leading-whitespace drop, and trailing-separator rules.

use super::TokenSpan;

/// Whether a pick-time span may still mutate the named draft revision.
/// Bounds are byte offsets in the native trigger pipeline and must fall on
/// UTF-8 boundaries before a Rust string can be spliced.
pub fn span_applies(draft: &str, span: &TokenSpan, current_revision: u64) -> bool {
    span.draft_rev == current_revision
        && span.start <= span.end
        && span.end <= draft.len()
        && draft.is_char_boundary(span.start)
        && draft.is_char_boundary(span.end)
}

/// Whitespace separator trailing a command token (normally one ASCII space).
pub fn command_separator(token: &str) -> &str {
    let trimmed = token.trim_end();
    &token[trimmed.len()..]
}

/// Separator text inserted after an atomic command chip. The oracle does not
/// insert a separator when the token has none or when the first separator
/// character already follows the replaced span.
pub fn command_separator_insert(token: &str, tail: Option<char>) -> Option<String> {
    let separator = command_separator(token);
    if separator.is_empty() || tail == separator.chars().next() {
        None
    } else {
        Some(separator.to_string())
    }
}

/// Whether an atomic reference chip needs its synthetic trailing ASCII space.
/// Only an existing ASCII space suppresses it; other whitespace does not,
/// matching the browser editor's exact `tail === ' '` rule.
pub fn reference_needs_space(tail: Option<char>) -> bool {
    tail != Some(' ')
}

/// Replacement span for a leading command claim. Whitespace before the typed
/// trigger is dropped with the token so the chip takes the document-leading
/// seat; any non-whitespace prefix refuses the pick, exactly as the composer
/// shell does before constructing the atomic chip.
pub fn leading_command_span(draft: &str, span: &TokenSpan) -> Option<TokenSpan> {
    if span.start > draft.len() || !draft.is_char_boundary(span.start) {
        return None;
    }
    if !draft.get(..span.start)?.trim().is_empty() {
        return None;
    }
    Some(TokenSpan {
        start: 0,
        end: span.end,
        draft_rev: span.draft_rev,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(start: usize, end: usize, draft_rev: u64) -> TokenSpan {
        TokenSpan {
            start,
            end,
            draft_rev,
        }
    }

    #[test]
    fn span_cas_requires_revision_and_mappable_bounds() {
        let draft = "é/goal";
        assert!(span_applies(draft, &span(2, 6, 7), 7));
        assert!(!span_applies(draft, &span(2, 6, 8), 7));
        assert!(!span_applies(draft, &span(1, 6, 7), 7));
        assert!(!span_applies(draft, &span(6, 2, 7), 7));
        assert!(!span_applies(draft, &span(2, 99, 7), 7));
    }

    #[test]
    fn command_separator_matches_atomic_chip_tail_rules() {
        assert_eq!(command_separator("/goal "), " ");
        assert_eq!(
            command_separator_insert("/goal ", None).as_deref(),
            Some(" ")
        );
        assert_eq!(
            command_separator_insert("/goal ", Some('x')).as_deref(),
            Some(" ")
        );
        assert_eq!(command_separator_insert("/goal ", Some(' ')), None);
        assert_eq!(command_separator_insert("/goal", None), None);
        assert_eq!(
            command_separator_insert("/goal\n\t", Some('x')).as_deref(),
            Some("\n\t")
        );
        assert_eq!(command_separator_insert("/goal\n\t", Some('\n')), None);
    }

    #[test]
    fn reference_space_matches_the_exact_ascii_tail_rule() {
        assert!(reference_needs_space(None));
        assert!(reference_needs_space(Some('x')));
        assert!(reference_needs_space(Some('\n')));
        assert!(!reference_needs_space(Some(' ')));
    }

    #[test]
    fn leading_command_span_drops_only_whitespace_prefixes() {
        assert_eq!(
            leading_command_span("  /go", &span(2, 4, 3)),
            Some(span(0, 4, 3))
        );
        assert_eq!(
            leading_command_span("\n\t/go", &span(2, 4, 3)),
            Some(span(0, 4, 3))
        );
        assert_eq!(leading_command_span("x /go", &span(2, 4, 3)), None);
    }
}
