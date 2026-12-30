//! What a search result shows of a chat: the passage that matched and the words
//! of the search in it, in its title and in its workspace.

use std::ops::Range;

use dsh_ui_prelude::{ActiveTheme, components::truncated};
use gpui::{App, HighlightStyle, IntoElement, SharedString, StyledText, div, prelude::*, px};
use serde::Deserialize;

/// Characters kept before the first match, so that it stays in view.
const LEAD: usize = 16;
/// Characters between two marks that still belong to one phrase.
const GAP: usize = 3;

/// A chat whose text matched, from `session/searchStream`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SearchHit {
    pub(super) session_id: SharedString,
    #[serde(default)]
    field: Field,
    #[serde(default)]
    snippet: String,
    /// UTF-16 ranges of `snippet`.
    #[serde(default)]
    highlights: Vec<Mark>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Field {
    Title,
    ToolCall,
    #[default]
    #[serde(other)]
    Said,
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Mark {
    start: usize,
    end: usize,
}

/// A title without the Markdown heading, quote or list sign that a title taken
/// from a first message can start with.
pub(super) fn plain_title(title: SharedString) -> SharedString {
    let text = title.trim_start();
    let hashes = text.len() - text.trim_start_matches('#').len();
    let rest = if (1..=6).contains(&hashes) {
        text[hashes..].strip_prefix(char::is_whitespace)
    } else if let Some(rest) = text.strip_prefix('>') {
        Some(rest)
    } else {
        text.strip_prefix(['-', '*', '+']).and_then(|rest| rest.strip_prefix(char::is_whitespace))
    };
    match rest.map(str::trim) {
        Some(rest) if !rest.is_empty() => rest.to_owned().into(),
        _ => title,
    }
}

/// A text with the ranges to mark.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Marked {
    pub(super) text: SharedString,
    pub(super) marks: Vec<Range<usize>>,
}

impl Marked {
    /// `text` with every word of `query` in it marked, whatever its case.
    pub(super) fn words(text: SharedString, query: &str) -> Self {
        let lower = text.to_lowercase();
        let mut found: Vec<Range<usize>> = Vec::new();
        // A letter whose small form is longer would shift every later mark.
        if lower.len() == text.len() {
            for word in query.replace('"', " ").to_lowercase().split_whitespace() {
                found.extend(lower.match_indices(word).map(|(at, _)| at..at + word.len()));
            }
        }
        found.retain(|range| text.get(range.clone()).is_some());
        Self { marks: joined(found), text }
    }

    pub(super) fn styled(self, cx: &App) -> StyledText {
        let ink = cx.theme().palette.alias_state_business_primary;
        let style = HighlightStyle { color: Some(ink.into()), ..Default::default() };
        StyledText::new(self.text).with_highlights(self.marks.into_iter().map(|range| (range, style)).collect::<Vec<_>>())
    }

    /// On one line, cut at its end.
    pub(super) fn line(self, cx: &App) -> impl IntoElement + use<> {
        truncated(self.styled(cx))
    }

    /// On at most two lines.
    pub(super) fn two_lines(self, cx: &App) -> impl IntoElement + use<> {
        div().w_full().min_w(px(0.0)).line_clamp(2).child(self.styled(cx))
    }
}

impl SearchHit {
    /// The passage that matched, `None` when it is the title.
    pub(super) fn excerpt(&self) -> Option<Marked> {
        if self.field == Field::Title || self.snippet.is_empty() {
            return None;
        }
        let readable = Readable::new(&self.snippet, self.field == Field::ToolCall);
        let marks = joined(
            self.highlights
                .iter()
                .filter(|mark| mark.start < mark.end)
                .filter_map(|mark| Some(readable.starts.get(mark.start).copied()?..readable.ends.get(mark.end - 1).copied()?))
                .collect(),
        );
        let text = readable.text;
        let first = leading(&text, &marks);
        let lead = text[..first].char_indices().rev().nth(LEAD - 1).map_or(0, |(at, _)| at);
        if lead == 0 {
            return Some(Marked { text: text.into(), marks });
        }
        // The cut never stands before a space.
        let lead = first - text[lead..first].trim_start().len();
        let shift = '…'.len_utf8();
        Some(Marked {
            text: format!("…{}", &text[lead..]).into(),
            marks: marks
                .into_iter()
                .filter(|range| range.start >= lead)
                .map(|range| range.start - lead + shift..range.end - lead + shift)
                .collect(),
        })
    }
}

/// An excerpt as a person reads it: a run of spaces is one space, and a tool
/// call, which is stored as JSON, shows the characters its escapes stand for.
struct Readable {
    text: String,
    /// Where the characters of each UTF-16 unit of the source start and end.
    starts: Vec<usize>,
    ends: Vec<usize>,
}

impl Readable {
    fn new(source: &str, json: bool) -> Self {
        let mut out = Self { text: String::with_capacity(source.len()), starts: Vec::new(), ends: Vec::new() };
        let mut rest = source;
        let mut spaces = 0;
        while let Some(first) = rest.chars().next() {
            let (shown, taken) = json.then(|| escape(rest)).flatten().unwrap_or((first, first.len_utf8()));
            let units: usize = rest[..taken].chars().map(char::len_utf16).sum();
            rest = &rest[taken..];
            if shown.is_whitespace() {
                if spaces == 0 {
                    out.text.push(' ');
                }
                spaces += 1;
            } else {
                spaces = 0;
                out.text.push(shown);
            }
            let end = out.text.len();
            let start = end - if spaces > 0 { 1 } else { shown.len_utf8() };
            out.starts.extend(std::iter::repeat_n(start, units));
            out.ends.extend(std::iter::repeat_n(end, units));
        }
        out
    }
}

/// The character a JSON escape at the start of `text` stands for, and its length.
fn escape(text: &str) -> Option<(char, usize)> {
    let mut characters = text.chars();
    if characters.next() != Some('\\') {
        return None;
    }
    match characters.next()? {
        'n' | 'r' | 't' => Some((' ', 2)),
        plain @ ('"' | '\\' | '/') => Some((plain, 2)),
        'u' => {
            let code = u32::from_str_radix(text.get(2..6)?, 16).ok()?;
            Some((char::from_u32(code).unwrap_or('\u{fffd}'), 6))
        }
        _ => None,
    }
}

/// Start of the longest run of marks that stand together, which is the phrase
/// that was searched rather than an earlier stray word of it.
fn leading(text: &str, marks: &[Range<usize>]) -> usize {
    let mut best = (0, marks.first().map_or(0, |mark| mark.start));
    let mut run = best;
    let mut end = None;
    for mark in marks {
        let together = end.is_some_and(|end: usize| {
            let gap = &text[end..mark.start];
            gap.chars().count() <= GAP && !gap.chars().any(|character| character.is_alphanumeric() || character == '_')
        });
        run = if together { (run.0 + mark.len(), run.1) } else { (mark.len(), mark.start) };
        if run.0 > best.0 {
            best = run;
        }
        end = Some(mark.end);
    }
    best.1
}

fn joined(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_unstable_by_key(|range| (range.start, range.end));
    let mut joined: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match joined.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => joined.push(range),
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_title_loses_the_sign_it_starts_with() {
        for (title, shown) in [
            ("# Notes", "Notes"),
            ("### Plan", "Plan"),
            ("> quoted", "quoted"),
            ("- item", "item"),
            ("* item", "item"),
            ("+ item", "item"),
            ("#42 fails", "#42 fails"),
            ("-v does nothing", "-v does nothing"),
            ("# ", "# "),
        ] {
            assert_eq!(plain_title(title.into()).as_ref(), shown, "{title}");
        }
    }

    fn hit(field: &str, snippet: &str, words: &[&str]) -> SearchHit {
        let highlights: Vec<_> = words
            .iter()
            .map(|word| {
                let start = snippet[..snippet.find(word).expect("in it")].encode_utf16().count();
                json!({ "start": start, "end": start + word.encode_utf16().count() })
            })
            .collect();
        serde_json::from_value(json!({ "sessionId": "a", "field": field, "snippet": snippet, "highlights": highlights })).unwrap()
    }

    fn shown(hit: &SearchHit) -> (String, Vec<String>) {
        let excerpt = hit.excerpt().expect("an excerpt");
        let marks = excerpt.marks.iter().map(|range| excerpt.text[range.clone()].to_owned()).collect();
        (excerpt.text.to_string(), marks)
    }

    #[test]
    fn a_tool_call_reads_like_what_was_run() {
        let call = hit("tool-call", r#"shell {"command":"grep -n \"walrus\"\n\t src\/\u00e9.rs"}"#, &["walrus", r"\u00e9"]);
        assert_eq!(shown(&call), (r#"…mand":"grep -n "walrus" src/é.rs"}"#.into(), vec!["walrus".into(), "é".into()]));
        let said = hit("response", r"a \n stays", &["stays"]);
        assert_eq!(shown(&said).0, r"a \n stays");
    }

    #[test]
    fn an_excerpt_opens_at_the_phrase() {
        let text = "a script here and then much later the missing script 🚲 again";
        let highlights = json!([{ "start": 2, "end": 8 }, { "start": 38, "end": 45 }, { "start": 46, "end": 52 }]);
        let hit = serde_json::from_value(json!({ "sessionId": "a", "field": "prompt", "snippet": text, "highlights": highlights }));
        assert_eq!(
            shown(&hit.unwrap()),
            ("…much later the missing script 🚲 again".into(), vec!["missing".into(), "script".into()]),
        );
    }

    #[test]
    fn marks_after_a_wide_character_stay_on_their_word() {
        assert_eq!(shown(&hit("response", "🚲 é walrus", &["walrus"])), ("🚲 é walrus".into(), vec!["walrus".into()]));
    }

    #[test]
    fn a_title_that_matched_needs_no_excerpt() {
        assert_eq!(hit("title", "the walrus", &["walrus"]).excerpt(), None);
        // An older host names no field.
        let bare: SearchHit = serde_json::from_value(json!({ "sessionId": "a" })).unwrap();
        assert_eq!(bare.excerpt(), None);
    }

    #[test]
    fn words_are_marked_in_any_case() {
        let marked = |text: &str, query: &str| Marked::words(text.to_owned().into(), query).marks;
        assert_eq!(marked("Fix the Fixer", "fix \"the"), [0..3, 4..7, 8..11]);
        assert_eq!(marked("abcd", "bc abc"), [0..3]);
        assert!(marked("İstanbul", "bul").is_empty());
    }
}
