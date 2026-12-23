//! The suggested next message after a finished answer
//! (composer-prediction-controller.js). The composer's suggestion slot shows it.
use super::settings::rpc;
use super::super::{Hero, activity::{Activity, TurnOutcome}, transport};
use dsh_client_ui_core::conversation::browser::{TranscriptRow, TranscriptRowKind};
use gpui::{Context, Instant, SharedString, Task, Window};
use serde_json::{Value, json};
use std::{collections::VecDeque, time::Duration};

const MESSAGES: usize = 12;
const UNITS: usize = 24_000;
const KEPT: Duration = Duration::from_secs(300);

/// The chat, its model and the finished turn.
type Key = (String, String, u64);
#[derive(Default)]
pub(crate) struct Predictions {
    /// Turns already asked about; a refused or empty one is not asked again.
    tried: VecDeque<Key>,
    ready: Option<(Key, SharedString, Instant)>,
    /// Dropping the task gives up on the answer.
    pending: Option<(Key, Task<()>)>,
}

/// The last `units` UTF-16 units of `text`, at a character boundary.
fn tail(text: &str, units: usize) -> &str {
    let mut left = units;
    let start = text.char_indices().rev().take_while(|(_, c)| {
        let fits = c.len_utf16() <= left;
        left = left.saturating_sub(c.len_utf16());
        fits
    });
    start.last().map_or("", |(at, _)| &text[at..])
}

/// What the chat shows as text, newest last, when the newest turn ended in an
/// answer. Reasoning, tools and added context are never part of it.
fn context(rows: &[TranscriptRow], activity: &Activity) -> Option<(u64, Vec<Value>)> {
    let turn = activity.settled()?;
    if matches!(activity.outcome(turn), Some(TurnOutcome::Error { .. } | TurnOutcome::Stopped)) {
        return None;
    }
    let started = activity.start_seq(turn)?;
    conversation(rows, started).map(|messages| (turn, messages))
}
fn conversation(rows: &[TranscriptRow], started: i64) -> Option<Vec<Value>> {
    // One answer step may hold several text blocks, each its own row.
    let mut steps: Vec<(&'static str, Option<i64>, String)> = Vec::new();
    let (mut left, mut blocks) = (UNITS, rows.iter().rev().peekable());
    while let Some(row) = blocks.next() {
        let role = match row.kind {
            TranscriptRowKind::User => "user",
            TranscriptRowKind::Assistant => "assistant",
            _ => continue,
        };
        let mut texts: Vec<&str> = row.content.raw_text().into_iter().collect();
        while let Some(more) = blocks.next_if(|next| next.kind == row.kind && next.seq.is_some() && next.seq == row.seq) {
            texts.extend(more.content.raw_text());
        }
        texts.reverse();
        let text = texts.join("\n");
        if steps.is_empty() && (role != "assistant" || row.streaming || row.seq < Some(started) || text.trim().is_empty()) {
            return None;
        }
        if row.streaming || text.trim().is_empty() {
            continue;
        }
        let kept = tail(&text, left);
        left -= kept.encode_utf16().count();
        steps.push((role, row.seq, kept.to_owned()));
        if steps.len() == MESSAGES || left == 0 {
            break;
        }
    }
    steps.reverse();
    let usable = steps.len() >= 2 && steps.iter().any(|step| step.0 == "user");
    usable.then(|| steps.into_iter().map(|(role, _, text)| json!({"role":role,"text":text})).collect())
}

impl Hero {
    /// The finished turn a suggestion may be shown for now.
    fn prediction_key(&self) -> Option<Key> {
        if !self.turn.codex_picker.choices.predicts() || self.turn_running() {
            return None;
        }
        let (provider, model) = self.chosen_model()?;
        let turn = self.turn.activity.settled()?;
        (provider == super::PROVIDER).then_some((self.turn.session.clone()?, model, turn))
    }
    /// The models that can suggest for this account, for the settings row.
    pub(super) fn load_prediction_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.subscription.tab() != "models" || self.subscription.status["authenticated"] != true {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let names = rpc("codexSubscription/predictions/models", json!({})).await.unwrap_or_default();
            let names: Vec<String> = serde_json::from_value(names).unwrap_or_default();
            let _ = this.update(cx, |hero, cx| {
                hero.subscription.predictors = names.join(", ");
                cx.notify();
            });
        })
        .detach();
    }
    /// The suggestion for the open chat, for an empty composer.
    pub(crate) fn shown_prediction(&self) -> Option<&SharedString> {
        let (key, text, at) = self.predictions.ready.as_ref()?;
        (at.elapsed() < KEPT && self.turn.attachments.is_empty() && self.prediction_key().as_ref() == Some(key))
            .then_some(text)
    }
    /// Another account must not see, or answer with, what this one was sent.
    pub(crate) fn forget_predictions(&mut self) {
        self.predictions = Predictions::default();
    }
    /// Asks for a suggestion once per finished turn, while the composer is empty.
    pub(crate) fn predict(&mut self, window: &Window, cx: &mut Context<Self>) {
        let empty = self.turn.draft.trim().is_empty() && self.turn.attachments.is_empty() && !self.turn.busy();
        let key = self.prediction_key().filter(|_| empty);
        if self.predictions.pending.as_ref().is_some_and(|(asked, _)| Some(asked) == key.as_ref()) {
            return;
        }
        self.predictions.pending = None;
        let Some(key) = key.filter(|key| !self.predictions.tried.contains(key)) else { return };
        let Some((turn, messages)) = context(&self.turn.transcript.rows, &self.turn.activity) else { return };
        let payload = json!({"sessionId":key.0,"model":key.1,"turnId":turn.to_string(),"messages":messages});
        self.predictions.tried.push_back(key.clone());
        if self.predictions.tried.len() > 128 {
            self.predictions.tried.pop_front();
        }
        let asked = key.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let answer = transport::unary::<Value>("codexSubscription/predictions/generate", json!({"payload":payload})).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                if hero.predictions.pending.as_ref().is_none_or(|(pending, _)| *pending != asked) {
                    return;
                }
                let text = answer.ok().and_then(|value| Some(value["value"]["prediction"].as_str()?.trim().to_owned()));
                if let Some(text) = text.filter(|text| !text.is_empty() && text.encode_utf16().count() <= 4000) {
                    hero.predictions.ready = Some((asked, text.into(), Instant::now()));
                    hero.sync_composer(window, cx);
                    cx.notify();
                }
                // Last: this task is the one being dropped.
                hero.predictions.pending = None;
            });
        });
        self.predictions.pending = Some((key, task));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_client_ui_core::conversation::browser::TranscriptRowContent;

    fn row(kind: TranscriptRowKind, seq: i64, text: &str) -> TranscriptRow {
        TranscriptRow {
            key: format!("{seq}"), kind, content: TranscriptRowContent::Raw(text.into()),
            detail: None, stats: None, seq: Some(seq), time: None, streaming: false, message_id: None,
        }
    }
    fn user(seq: i64, text: &str) -> TranscriptRow { row(TranscriptRowKind::User, seq, text) }
    fn answer(seq: i64, text: &str) -> TranscriptRow { row(TranscriptRowKind::Assistant, seq, text) }

    // tests/composer-prediction-controller.test.mjs
    #[test]
    fn only_shown_text_is_sent() {
        let rows = [
            user(1, "Public question"),
            row(TranscriptRowKind::Reasoning, 2, "SECRET"),
            row(TranscriptRowKind::Process, 2, "SECRET"),
            answer(2, "Public"),
            answer(2, "answer"),
            row(TranscriptRowKind::Notice, 3, "SECRET"),
        ];
        assert_eq!(conversation(&rows, 0).unwrap(), [
            json!({"role":"user","text":"Public question"}),
            json!({"role":"assistant","text":"Public\nanswer"}),
        ]);
    }
    #[test]
    fn only_a_finished_answer_to_a_user_counts() {
        for rows in [
            vec![answer(1, "Hi"), user(2, "new question")],
            vec![answer(1, "orphan answer")],
            vec![user(1, ""), answer(2, "only an image was asked about")],
            vec![answer(1, "older"), answer(2, "newer")],
            vec![user(1, "Hi"), answer(2, "  ")],
            vec![user(1, "Hi"), TranscriptRow { streaming: true, ..answer(2, "Hel") }],
        ] {
            assert!(conversation(&rows, 0).is_none(), "{rows:?}");
        }
        assert!(conversation(&[user(1, "Hi"), answer(2, "Hello")], 3).is_none(), "an older turn's answer");
    }
    #[test]
    fn the_newest_text_is_kept_within_the_limits() {
        let talk = |size: usize| -> Vec<_> {
            (0..28).map(|n| if n % 2 == 1 { answer(n, &"a".repeat(size)) } else { user(n, &"u".repeat(size)) }).collect()
        };
        assert_eq!(conversation(&talk(4000), 0).unwrap().len(), 6);
        assert_eq!(conversation(&talk(1), 0).unwrap().len(), 12);
        assert!(conversation(&[user(1, "q"), answer(2, &"a".repeat(24_000))], 0).is_none());
        assert_eq!(tail("ab🦀", 3), "b🦀");
        assert_eq!(tail("🦀", 1), "");
    }
}
