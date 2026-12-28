//! What a query matches, how well, and the excerpt that shows it.

use serde::{Deserialize, Serialize};

use crate::text::{Folded, clean, fold, fold_over, is_word, utf16_len};

/// Occurrences of one term looked at for phrases and closeness; later ones are
/// only counted.
const TRACKED: usize = 64;

/// UTF-16 units that may stand between two words of a phrase, such as `: `.
const PHRASE_GAP: usize = 3;

/// The terms of a query. Every one must occur in one passage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    terms: Vec<String>,
}

/// A matched range of an excerpt in UTF-16 code units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Highlight {
    pub start: usize,
    pub end: usize,
}

/// A bounded part of a passage with its matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Excerpt {
    pub snippet: String,
    pub highlights: Vec<Highlight>,
}

/// The facts about a match that rank it. Offsets are bytes of the folded text,
/// lengths UTF-16 units.
#[derive(Debug, PartialEq)]
struct Analysis {
    hits: usize,
    /// The passage is the query and nothing else.
    whole: bool,
    /// Average over the terms: 2 for a whole word, 1 for a word's start, 0 inside a word.
    words: f64,
    /// Longest run of consecutive terms in query order.
    run: usize,
    /// Shortest stretch that holds every term.
    span: usize,
    query: usize,
    length: usize,
    /// Where the longest run starts when it joins terms, else the shortest stretch.
    focus: usize,
}

struct Run {
    units: usize,
    terms: usize,
    at: usize,
    end: usize,
}

impl Query {
    /// Split a query into terms: a quoted part is one term, everything else
    /// splits at spaces. An open quote runs to the end. `None` without a term.
    pub fn new(query: &str) -> Option<Self> {
        let query = clean(query);
        let mut terms: Vec<String> = Vec::new();
        let mut rest = query.as_str();
        loop {
            rest = rest.trim_start();
            let Some(first) = rest.chars().next() else {
                break;
            };
            let (term, after) = if first == '"' {
                rest[1..].split_once('"').unwrap_or((&rest[1..], ""))
            } else {
                rest.split_at(rest.find(' ').unwrap_or(rest.len()))
            };
            rest = after;
            let term = fold(term.trim());
            if !term.is_empty() && !terms.contains(&term) {
                terms.push(term);
            }
        }
        (!terms.is_empty()).then_some(Self { terms })
    }

    /// How well a stored text matches, `None` when a term is missing. `folded`
    /// is a buffer to work in.
    pub fn score(&self, text: &str, folded: &mut String) -> Option<f64> {
        fold_over(text, folded);
        self.analyze(folded).map(|analysis| analysis.score())
    }

    fn analyze(&self, folded: &str) -> Option<Analysis> {
        // Most passages lack a term, so look for all of them before any detail.
        if !self.terms.iter().all(|term| folded.contains(term.as_str())) {
            return None;
        }
        let mut hits = 0;
        let mut words = 0;
        let mut positions = Vec::with_capacity(self.terms.len());
        for term in &self.terms {
            let mut best = 0;
            let mut found = Vec::new();
            for (at, _) in folded.match_indices(term.as_str()) {
                hits += 1;
                if best < 2 {
                    best = best.max(boundary(folded, at, term));
                }
                if found.len() < TRACKED {
                    found.push(at);
                }
            }
            words += best;
            positions.push(found);
        }
        let lengths: Vec<usize> = self.terms.iter().map(|term| utf16_len(term)).collect();
        let query = lengths.iter().sum();
        let longest = self.longest_run(folded, &positions);
        let (span, cover) = if self.terms.len() == 1 {
            (query, positions[0][0])
        } else if longest.terms == self.terms.len() {
            (utf16_len(&folded[longest.at..longest.end]), longest.at)
        } else {
            self.shortest_cover(folded, &positions)
        };
        Some(Analysis {
            hits,
            whole: folded == self.terms.join(" "),
            words: words as f64 / self.terms.len() as f64,
            run: longest.units.max(lengths.into_iter().max().unwrap_or(0)),
            span,
            query,
            length: utf16_len(folded),
            focus: if longest.terms >= 2 {
                longest.at
            } else {
                cover
            },
        })
    }

    /// The longest chain of consecutive terms in query order, with only short
    /// gaps of other characters between them.
    fn longest_run(&self, folded: &str, positions: &[Vec<usize>]) -> Run {
        let mut best = Run {
            units: 0,
            terms: 0,
            at: 0,
            end: 0,
        };
        for first in 0..self.terms.len().saturating_sub(1) {
            for &start in &positions[first] {
                let mut end = start + self.terms[first].len();
                let mut count = 1;
                let mut units = utf16_len(&self.terms[first]);
                for term in &self.terms[first + 1..] {
                    let Some(at) = phrase_next(folded, end, term) else {
                        break;
                    };
                    end = at + term.len();
                    count += 1;
                    units += utf16_len(term);
                }
                if count >= 2 && units > best.units {
                    best = Run {
                        units,
                        terms: count,
                        at: start,
                        end,
                    };
                }
                if best.terms == self.terms.len() {
                    return best;
                }
            }
        }
        best
    }

    /// The shortest stretch with one tracked occurrence of every term, as its
    /// UTF-16 length and its start.
    fn shortest_cover(&self, folded: &str, positions: &[Vec<usize>]) -> (usize, usize) {
        let mut all: Vec<(usize, usize)> = positions
            .iter()
            .enumerate()
            .flat_map(|(term, found)| found.iter().map(move |&at| (at, term)))
            .collect();
        all.sort_unstable();
        // The same offsets in UTF-16 units, in which stretches are compared.
        let mut units = Vec::with_capacity(all.len());
        let (mut from, mut passed) = (0, 0);
        for &(at, _) in &all {
            passed += utf16_len(&folded[from..at]);
            units.push(passed);
            from = at;
        }
        let lengths: Vec<usize> = self.terms.iter().map(|term| utf16_len(term)).collect();
        let mut inside = vec![0_usize; positions.len()];
        let mut covered = 0;
        let mut left = 0;
        let mut best = (usize::MAX, 0);
        for (right, &(_, term)) in all.iter().enumerate() {
            covered += usize::from(inside[term] == 0);
            inside[term] += 1;
            while covered == positions.len() {
                let (at, first) = all[left];
                let end = (units[right] + lengths[term]).max(units[left] + lengths[first]);
                if end - units[left] < best.0 {
                    best = (end - units[left], at);
                }
                inside[first] -= 1;
                covered -= usize::from(inside[first] == 0);
                left += 1;
            }
        }
        best
    }

    /// An excerpt of at most `max` characters around the best part of a stored
    /// text, with every term in it marked. A quarter of it comes before.
    pub fn excerpt(&self, text: &str, max: usize) -> Excerpt {
        let folded = Folded::new(text);
        let mut spans: Vec<(usize, usize)> = self
            .terms
            .iter()
            .flat_map(|term| {
                folded
                    .text
                    .match_indices(term.as_str())
                    .map(|(at, _)| folded.source(at, at + term.len()))
            })
            .collect();
        spans.sort_unstable();
        let total = text.chars().count();
        let (mut start, mut end) = (0, total);
        if total > max {
            let focus = self.analyze(&folded.text).map_or(0, |analysis| {
                folded.source(analysis.focus, analysis.focus + 1).0
            });
            let fits = |start: usize, end: usize| {
                end - start + usize::from(start > 0) + usize::from(end < total) <= max
            };
            start = text[..focus].chars().count().saturating_sub(max / 4);
            end = total.min(start + max);
            while !fits(start, end) {
                end -= 1;
            }
            if end == total {
                start = total.saturating_sub(max);
                while !fits(start, end) {
                    start += 1;
                }
            }
        }
        let offset = |characters: usize| {
            text.char_indices()
                .nth(characters)
                .map_or(text.len(), |(at, _)| at)
        };
        let (from, to) = (offset(start), offset(end));
        let mut snippet = String::with_capacity(to - from + 6);
        if start > 0 {
            snippet.push('…');
        }
        let lead = snippet.len();
        snippet.push_str(&text[from..to]);
        if end < total {
            snippet.push('…');
        }
        let mut highlights: Vec<Highlight> = Vec::new();
        for (left, right) in spans
            .into_iter()
            .filter(|&(left, right)| right > from && left < to)
        {
            let at = |source: usize| utf16_len(&snippet[..source.clamp(from, to) - from + lead]);
            let mark = Highlight {
                start: at(left),
                end: at(right),
            };
            match highlights.last_mut() {
                Some(last) if mark.start <= last.end => last.end = last.end.max(mark.end),
                _ => highlights.push(mark),
            }
        }
        Excerpt {
            snippet,
            highlights,
        }
    }
}

impl Analysis {
    /// Terms together and in order rank highest, by how much of the query they
    /// cover; then whole words; then terms close together. More occurrences
    /// raise a score slowly and longer texts lower it, half as much for a
    /// complete phrase.
    fn score(&self) -> f64 {
        let occurrences = 1.0 + (self.hits as f64).ln();
        let phrase = self.run as f64 / self.query as f64;
        let near = (self.query as f64 / self.span as f64).min(1.0);
        let cohesion = 1.0 + 2.0 * phrase * phrase + 0.5 * near;
        let exactness = if self.whole { 2.0 } else { 1.0 } * (1.0 + 1.5 * self.words);
        let length = (self.length as f64 / 1000.0).ln_1p() * (1.0 - 0.5 * phrase);
        occurrences * exactness * cohesion / (1.0 + length)
    }
}

/// 2 for a whole word, 1 for the start of one, 0 inside a word.
fn boundary(folded: &str, at: usize, term: &str) -> usize {
    let joins = |edge: Option<char>, neighbour: Option<char>| {
        edge.is_some_and(is_word) && neighbour.is_some_and(is_word)
    };
    if joins(term.chars().next(), folded[..at].chars().next_back()) {
        return 0;
    }
    1 + usize::from(!joins(
        term.chars().next_back(),
        folded[at + term.len()..].chars().next(),
    ))
}

/// Where `next` starts after a term that ends at `end`, over at most
/// [`PHRASE_GAP`] units that belong to no word.
fn phrase_next(folded: &str, end: usize, next: &str) -> Option<usize> {
    let mut at = end;
    let mut gap = 0;
    loop {
        if folded[at..].starts_with(next) {
            return Some(at);
        }
        let character = folded[at..].chars().next()?;
        gap += character.len_utf16();
        if gap > PHRASE_GAP || is_word(character) {
            return None;
        }
        at += character.len_utf8();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(query: &str, text: &str) -> Option<f64> {
        Query::new(query)
            .expect("a query")
            .score(&clean(text), &mut String::new())
    }

    fn marked(query: &str, text: &str, max: usize) -> (String, Vec<String>) {
        let excerpt = Query::new(query)
            .expect("a query")
            .excerpt(&clean(text), max);
        let units: Vec<u16> = excerpt.snippet.encode_utf16().collect();
        let marks = excerpt
            .highlights
            .iter()
            .map(|mark| String::from_utf16(&units[mark.start..mark.end]).expect("whole characters"))
            .collect();
        (excerpt.snippet, marks)
    }

    #[test]
    fn a_query_splits_at_spaces_and_keeps_quotes_together() {
        let terms = |query: &str| Query::new(query).map(|query| query.terms);
        assert_eq!(
            terms(r#"  Foo "Bar  baz" foo qux"open "#),
            Some(vec!["foo".into(), "bar baz".into(), "qux\"open".into()])
        );
        assert_eq!(terms(r#""to the end"#), Some(vec!["to the end".into()]));
        assert_eq!(terms(r#" "" "#), None);
    }

    #[test]
    fn every_term_must_occur() {
        assert!(score("port 4950", "listening on port 4950").is_some());
        assert_eq!(score("port 4951", "listening on port 4950"), None);
    }

    #[test]
    fn phrases_beat_words_and_words_beat_parts() {
        let phrase = score("missing script", "npm error: missing script build").expect("found");
        let apart = score(
            "missing script",
            "the script says something is missing here",
        )
        .expect("found");
        let inside = score("missing script", "missingDescription and scripts").expect("found");
        assert!(phrase > apart, "{phrase} {apart}");
        assert!(apart > inside, "{apart} {inside}");
    }

    #[test]
    fn short_texts_beat_long_ones_and_repeats_help_a_little() {
        let once = score("cache", "the cache").expect("found");
        let twice = score("cache", "cache the cache").expect("found");
        let long =
            score("cache", &format!("the cache {}", "and more ".repeat(900))).expect("found");
        assert!(twice > once && once > long, "{twice} {once} {long}");
    }

    #[test]
    fn a_stretch_is_measured_in_characters_not_bytes() {
        // The first pair is nearer in characters, the second in bytes.
        let text = format!(
            "foo {} bar {} foo {} bar",
            "侧".repeat(9),
            "z ".repeat(40),
            "z".repeat(20)
        );
        let (snippet, _) = marked("foo bar", &text, 40);
        assert!(snippet.starts_with("foo 侧"), "{snippet}");
    }

    #[test]
    fn an_excerpt_opens_near_the_phrase_and_marks_every_term() {
        let text = format!(
            "script first. {} then npm: missing script “build” {}",
            "x ".repeat(200),
            "y ".repeat(200)
        );
        let (snippet, marks) = marked("missing script", &text, 60);
        assert_eq!(snippet.chars().count(), 60, "{snippet}");
        assert!(
            snippet.starts_with('…') && snippet.ends_with('…'),
            "{snippet}"
        );
        assert_eq!(marks, ["missing", "script"]);
    }

    #[test]
    fn a_short_text_is_its_own_excerpt() {
        assert_eq!(
            marked("strasse", "Die Straße 🚲 STRASSE", 160),
            (
                "Die Straße 🚲 STRASSE".into(),
                vec!["Straße".into(), "STRASSE".into()]
            )
        );
    }

    #[test]
    fn an_excerpt_at_the_end_uses_its_whole_length() {
        let (snippet, marks) = marked("last", &format!("{}the last", "word ".repeat(80)), 40);
        assert_eq!(snippet.chars().count(), 40);
        assert!(
            snippet.starts_with('…') && snippet.ends_with("the last"),
            "{snippet}"
        );
        assert_eq!(marks, ["last"]);
    }
}
