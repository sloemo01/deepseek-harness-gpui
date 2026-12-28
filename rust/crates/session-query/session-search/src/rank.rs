//! The best match of each chat and the order of the chats.

use std::cmp::Ordering;
use std::ops::RangeInclusive;

use crate::extract::{ChatText, Field, Passage};
use crate::matching::{Excerpt, Query};

/// Characters of an excerpt.
const EXCERPT: usize = 160;

/// A chat that matched, with the match to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub chat: String,
    /// Latest title in the chat's log.
    pub title: Option<String>,
    pub field: Field,
    pub seq: u64,
    pub time: i64,
    pub excerpt: Excerpt,
    score: f64,
    /// When the ranked match was written; the shown one may be another.
    ranked: i64,
}

/// Collects the chats that match a query.
pub struct Ranking {
    query: Query,
    fields: Vec<Field>,
    /// Show a match in the chat's text even when its title ranks higher.
    prefer_content: bool,
    seq: RangeInclusive<u64>,
    time: RangeInclusive<i64>,
    folded: String,
    found: Vec<Hit>,
}

impl Ranking {
    pub fn new(query: Query, fields: &[Field], prefer_content: bool) -> Self {
        Self {
            query,
            fields: fields.to_vec(),
            prefer_content,
            seq: 0..=u64::MAX,
            time: i64::MIN..=i64::MAX,
            folded: String::new(),
            found: Vec::new(),
        }
    }

    /// Count only what was written within these sequence numbers and times.
    pub fn within(mut self, seq: RangeInclusive<u64>, time: RangeInclusive<i64>) -> Self {
        (self.seq, self.time) = (seq, time);
        self
    }

    /// Find every text of one chat that matches instead of the best one.
    pub fn look_inside(&mut self, chat: &str, text: &ChatText) {
        let title = text
            .passages()
            .filter(|passage| passage.field == Field::Title)
            .last();
        for passage in text.passages() {
            let Some(score) = self.score(&passage, title.as_ref()) else {
                continue;
            };
            self.found.push(Hit {
                chat: chat.to_owned(),
                title: title.map(|title| title.text.to_owned()),
                field: passage.field,
                seq: passage.seq,
                time: passage.time,
                excerpt: self.query.excerpt(passage.text, EXCERPT),
                score,
                ranked: passage.time,
            });
        }
    }

    fn score(&mut self, passage: &Passage<'_>, title: Option<&Passage<'_>>) -> Option<f64> {
        if !self.fields.contains(&passage.field)
            || !self.seq.contains(&passage.seq)
            || !self.time.contains(&passage.time)
            || (passage.field == Field::Title && title.is_some_and(|title| title.seq != passage.seq))
        {
            return None;
        }
        let score = self.query.score(passage.text, &mut self.folded)?;
        Some(score * passage.field.weight())
    }

    /// Look through one chat; `true` when it matched.
    pub fn look(&mut self, chat: &str, text: &ChatText) -> bool {
        // Only the latest title is the chat's title.
        let title = text
            .passages()
            .filter(|passage| passage.field == Field::Title)
            .last();
        let mut best: Option<(f64, Passage<'_>)> = None;
        let mut content: Option<(f64, Passage<'_>)> = None;
        for passage in text.passages() {
            let Some(score) = self.score(&passage, title.as_ref()) else {
                continue;
            };
            let found = (score, passage);
            let better = |old: &Option<(f64, Passage<'_>)>| {
                old.is_none_or(|(score, passage)| {
                    found.0 > score || (found.0 == score && found.1.time > passage.time)
                })
            };
            if better(&best) {
                best = Some(found);
            }
            if passage.field != Field::Title && better(&content) {
                content = Some(found);
            }
        }
        let Some((score, ranked)) = best else {
            return false;
        };
        let shown = content
            .filter(|_| self.prefer_content)
            .map_or(ranked, |(_, passage)| passage);
        self.found.push(Hit {
            chat: chat.to_owned(),
            title: title.map(|title| title.text.to_owned()),
            field: shown.field,
            seq: shown.seq,
            time: shown.time,
            excerpt: self.query.excerpt(shown.text, EXCERPT),
            score,
            ranked: ranked.time,
        });
        true
    }

    /// The chats found since the last call, best first.
    pub fn take(&mut self) -> Vec<Hit> {
        let mut found = std::mem::take(&mut self.found);
        found.sort_by(|left, right| {
            right
                .score
                .partial_cmp(&left.score)
                .unwrap_or(Ordering::Equal)
                .then(right.ranked.cmp(&left.ranked))
        });
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chat(events: &[(&str, serde_json::Value)]) -> ChatText {
        let mut chat = ChatText::default();
        for (at, (kind, data)) in events.iter().enumerate() {
            chat.add(kind, at as u64, at as i64, data);
        }
        chat
    }

    fn title(text: &str) -> (&'static str, serde_json::Value) {
        ("session/title", json!({ "title": text }))
    }

    fn said(kind: &str, text: &str) -> (&'static str, serde_json::Value) {
        (
            "assistant/message",
            json!({ "message": { "content": [{ "type": kind, "text": text }] } }),
        )
    }

    fn search(query: &str, prefer_content: bool, chats: &[(&str, ChatText)]) -> Vec<Hit> {
        let mut ranking = Ranking::new(
            Query::new(query).expect("a query"),
            &Field::DEFAULT,
            prefer_content,
        );
        for (id, text) in chats {
            ranking.look(id, text);
        }
        ranking.take()
    }

    #[test]
    fn a_title_leads_an_answer_and_an_answer_leads_thinking() {
        let chats = [
            ("thinking", chat(&[said("reasoning", "about the sidebar")])),
            ("answer", chat(&[said("text", "about the sidebar")])),
            ("title", chat(&[title("about the sidebar")])),
            ("none", chat(&[title("other")])),
        ];
        let hits = search("sidebar", false, &chats);
        assert_eq!(
            hits.iter().map(|hit| hit.chat.as_str()).collect::<Vec<_>>(),
            ["title", "answer", "thinking"]
        );
    }

    #[test]
    fn every_match_of_one_chat_is_found_within_the_range() {
        let text = chat(&[
            said("text", "the sidebar"),
            title("sidebar"),
            said("reasoning", "a sidebar"),
            said("text", "none"),
        ]);
        let find = |from: u64| {
            let mut ranking = Ranking::new(Query::new("sidebar").unwrap(), &Field::DEFAULT, false)
                .within(from..=9, i64::MIN..=i64::MAX);
            ranking.look_inside("a", &text);
            ranking.take().iter().map(|hit| hit.seq).collect::<Vec<_>>()
        };
        assert_eq!(find(0), [1, 0, 2]);
        assert_eq!(find(2), [2]);
    }

    #[test]
    fn an_old_title_no_longer_counts() {
        let renamed = chat(&[title("first name"), title("second name")]);
        assert!(search("first", false, &[("a", renamed.clone())]).is_empty());
        assert_eq!(
            search("second", false, &[("a", renamed)])[0]
                .title
                .as_deref(),
            Some("second name")
        );
    }

    #[test]
    fn a_title_match_can_show_what_was_said() {
        let both = [(
            "a",
            chat(&[title("sidebar"), said("text", "the sidebar moves")]),
        )];
        assert_eq!(search("sidebar", false, &both)[0].field, Field::Title);
        let shown = &search("sidebar", true, &both)[0];
        assert_eq!(
            (shown.field, shown.excerpt.snippet.as_str()),
            (Field::Response, "the sidebar moves")
        );
    }

    #[test]
    fn of_equal_matches_the_newer_leads() {
        let old = chat(&[said("text", "same")]);
        let new = chat(&[("step/start", json!({})), said("text", "same")]);
        assert_eq!(
            search("same", false, &[("old", old), ("new", new)])[0].chat,
            "new"
        );
    }
}
