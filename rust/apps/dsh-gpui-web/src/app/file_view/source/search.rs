//! Find in the loaded portion of a source preview. Offsets are UTF-8 bytes.
use std::ops::Range;
use syntect::parsing::{Regex, Region};

pub(super) const SELECTED_MATCH_LIMIT: usize = 100_000;
// Keep one overflow hit so exactly 100,000 matches do not trigger the warning.
const MATCH_CACHE_LIMIT: usize = SELECTED_MATCH_LIMIT + 1;
const MAX_PATTERN_BYTES: usize = 8192;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Options {
    pub case_sensitive: bool,
    pub regexp: bool,
    pub whole_word: bool,
}

#[derive(Default)]
pub(super) struct Search {
    query: String,
    options: Options,
    valid: bool,
    hits: Vec<Range<usize>>,
    // Index range in hits. A normal navigation selects just one hit.
    selection: Range<usize>,
    limited: bool,
}

impl Search {
    pub(super) fn update(&mut self, text: &str, query: &str, options: Options) {
        // The owner calls update on append or a query/option edit. Recheck the
        // old range: an append can invalidate an end anchor or a word boundary.
        let previous = if self.query == query && self.options == options {
            self.current()
        } else {
            None
        };
        self.clear_selection();
        self.hits.clear();
        self.query.clear();
        self.options = options;
        self.valid = false;
        if query.is_empty() || query.len() > MAX_PATTERN_BYTES {
            return;
        }
        self.query.push_str(query);
        if options.case_sensitive && !options.regexp && !options.whole_word {
            self.hits.extend(
                text.match_indices(query)
                    .take(MATCH_CACHE_LIMIT)
                    .map(|(start, hit)| start..start + hit.len()),
            );
        } else {
            let pattern = pattern(query, options);
            // syntect lazily compiles with expect() on first search.
            if Regex::try_compile(&pattern).is_some() {
                return;
            }
            self.collect(text, Regex::new(pattern));
        }
        self.valid = true;
        if let Some(prev) = previous
            && let Ok(i) = self.hits.binary_search_by_key(&prev.start, |hit| hit.start)
            && self.hits[i] == prev
        {
            self.selection = i..i + 1;
        }
    }

    /// Take over matches found on another thread, keeping the chosen one.
    pub(super) fn adopt(&mut self, found: Search) {
        let previous = self.current();
        *self = found;
        if let Some(previous) = previous
            && let Ok(i) = self.hits.binary_search_by_key(&previous.start, |hit| hit.start)
            && self.hits[i] == previous
        {
            self.selection = i..i + 1;
        }
    }

    fn collect(&mut self, text: &str, regex: Regex) {
        let mut region = Region::new();
        let mut at = 0;
        // Empty lookaheads may match at every scalar without ever filling the
        // cache. Budget those probes too, even on a multi-megabyte document.
        for _ in 0..2 * MATCH_CACHE_LIMIT {
            if at >= text.len()
                || self.hits.len() == MATCH_CACHE_LIMIT
                || !regex.search(text, at, text.len(), Some(&mut region))
            {
                break;
            }
            let Some((start, end)) = region.pos(0) else {
                break;
            };
            if start < at || text.get(start..end).is_none() {
                break;
            }
            if start == end {
                // No range to select. Advance over a scalar, never a raw byte,
                // and stop on an empty match at the end of the document.
                let Some(ch) = text[end..].chars().next() else {
                    break;
                };
                at = end + ch.len_utf8();
                continue;
            }
            self.hits.push(start..end);
            at = end;
        }
    }

    pub(super) fn next(&mut self, backwards: bool) -> Option<Range<usize>> {
        let n = self.hits.len();
        if n == 0 {
            return None;
        }
        let i = if backwards {
            self.selection.start.checked_sub(1).unwrap_or(n - 1)
        } else if self.selection.is_empty() {
            0
        } else {
            (self.selection.start + 1) % n
        };
        self.limited = false;
        self.selection = i..i + 1;
        self.current()
    }

    /// Select the first hit at or after `at`, or going `backwards` the last one
    /// before it; past an end it goes round.
    pub(super) fn next_from(&mut self, at: usize, backwards: bool) -> Option<Range<usize>> {
        let n = self.hits.len();
        if n == 0 {
            return None;
        }
        let i = if backwards {
            self.hits.partition_point(|hit| hit.start < at).checked_sub(1).unwrap_or(n - 1)
        } else {
            self.hits.partition_point(|hit| hit.start < at) % n
        };
        self.limited = false;
        self.selection = i..i + 1;
        self.current()
    }

    /// Which match `range` is, counted from one, within the first `limit`.
    pub(super) fn number(&self, range: &Range<usize>, limit: usize) -> Option<usize> {
        let i = self.hits.binary_search_by_key(&range.start, |hit| hit.start).ok()?;
        (i < limit && self.hits[i] == *range).then_some(i + 1)
    }

    pub(super) fn current(&self) -> Option<Range<usize>> {
        self.selected().first().cloned()
    }

    pub(super) fn matches(&self) -> &[Range<usize>] {
        &self.hits
    }
    pub(super) fn valid(&self) -> bool {
        self.valid
    }

    pub(super) fn select_all(&mut self) {
        self.limited = self.hits.len() > SELECTED_MATCH_LIMIT;
        self.selection = 0..self.hits.len().min(SELECTED_MATCH_LIMIT);
    }

    pub(super) fn limited(&self) -> bool {
        self.limited
    }

    pub(super) fn clear_selection(&mut self) {
        self.selection = 0..0;
        self.limited = false;
    }

    pub(super) fn selected(&self) -> &[Range<usize>] {
        &self.hits[self.selection.clone()]
    }

    pub(super) fn selected_text(&self, text: &str) -> Option<String> {
        let mut hits = self.selected().iter();
        let mut out = text.get(hits.next()?.clone())?.to_owned();
        for hit in hits {
            out.push('\n');
            out.push_str(text.get(hit.clone())?);
        }
        Some(out)
    }
}

fn pattern(query: &str, options: Options) -> String {
    let mut pattern = String::from(if options.case_sensitive {
        "(?m)"
    } else {
        "(?im)"
    });
    if options.whole_word {
        // Group alternatives, and keep the boundaries out of the returned span.
        pattern.push_str(r"(?<!\w)(?:");
    }
    if options.regexp {
        pattern.push_str(query);
    } else {
        for ch in query.chars() {
            if r"\.^$|?*+()[]{}".contains(ch) {
                pattern.push('\\');
            }
            pattern.push(ch);
        }
    }
    if options.whole_word {
        pattern.push_str(r")(?!\w)");
    }
    pattern
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_literal_case_and_navigation_wrap() {
        let mut s = Search::default();
        let text = "🦀 É.+ é.+";
        s.update(text, "é.+", Options::default());
        assert!(s.valid());
        assert_eq!(s.matches(), &[5..9, 10..14]);
        assert_eq!(s.current(), None);
        assert_eq!(s.next(true), Some(10..14));
        assert_eq!(s.selected_text(text).as_deref(), Some("é.+"));
        assert_eq!(s.next(false), Some(5..9));
        s.update(
            text,
            "é.+",
            Options {
                case_sensitive: true,
                ..Default::default()
            },
        );
        assert_eq!(s.current(), None);
        assert_eq!(s.next(false), Some(10..14));
        s.clear_selection();
        assert!(s.selected_text(text).is_none());
    }

    #[test]
    fn whole_words_group_alternatives_and_exclude_unicode_neighbors() {
        let mut s = Search::default();
        let text = "écat cat_ cat DOG dog2 dog中";
        s.update(
            text,
            "cat|dog",
            Options {
                regexp: true,
                whole_word: true,
                ..Default::default()
            },
        );
        s.select_all();
        assert_eq!(s.selected_text(text).as_deref(), Some("cat\nDOG"));
        assert!(s.selected_text("cat").is_none());
    }

    #[test]
    fn invalid_or_zero_width_never_selects_empty_bytes() {
        let mut s = Search::default();
        let opts = Options {
            regexp: true,
            ..Default::default()
        };
        s.update("🦀é\nabc", r"(?=🦀)|(?=é)|^abc$|$", opts);
        assert!(s.valid());
        assert_eq!(s.next(false), Some(7..10));
        for query in ["", "(", "[", &"a".repeat(MAX_PATTERN_BYTES + 1)] {
            s.update("abc", query, opts);
            assert!(!s.valid());
            s.select_all();
            assert!(!s.limited());
            assert_eq!(s.next(false), None);
            assert!(s.matches().is_empty());
        }
    }

    #[test]
    fn append_preserves_only_an_exact_current_match() {
        let mut s = Search::default();
        let opts = Options {
            whole_word: true,
            ..Default::default()
        };
        s.update("x x", "x", opts);
        assert_eq!(s.next(true), Some(2..3));
        s.update("x x y", "x", opts);
        assert_eq!(s.current(), Some(2..3));
        assert_eq!(s.next(true), Some(0..1));
        s.update("x x y x", "x", opts);
        assert_eq!(s.next(true), Some(6..7));
        s.update("x x y xy", "x", opts);
        assert_eq!(s.current(), None);
        s.update("x x y xy", "y", opts);
        assert_eq!(s.next(false), Some(4..5));
    }

    #[test]
    fn cap_is_strict_and_only_select_all_sets_the_notice() {
        let mut s = Search::default();
        let opts = Options {
            case_sensitive: true,
            ..Default::default()
        };
        let text = "a".repeat(SELECTED_MATCH_LIMIT + 10);
        s.update(&text[..SELECTED_MATCH_LIMIT], "a", opts);
        s.select_all();
        assert!(!s.limited());
        assert_eq!(s.selected().len(), SELECTED_MATCH_LIMIT);
        s.update(&text, "a", opts);
        assert!(!s.limited());
        assert_eq!(s.matches().len(), MATCH_CACHE_LIMIT);
        s.select_all();
        assert!(s.limited());
        assert_eq!(s.selected().len(), SELECTED_MATCH_LIMIT);
        assert_eq!(s.selected().as_ptr(), s.matches().as_ptr());
        s.next(false);
        assert!(!s.limited());
        assert_eq!(s.selected().len(), 1);
    }
}
