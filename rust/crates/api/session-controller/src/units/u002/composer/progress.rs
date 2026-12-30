//! Progress reminders are ordinary committed model inputs, not prompt snapshots.

use std::sync::{Arc, Mutex};

use dsh_core_session::units::u023a::LiveSession;

use super::{
    EventEnvelope, Failure, LiveAgentTurnSession, PreStepDecision, PreStepHookInput,
    PreStepListener, PreStepNext, StepPosition, TurnStoppingHookInput, TurnStoppingListener,
    UserMessage, Value, async_trait, loop_message_from_user, session_failure,
};

const SOURCE: &str = "progress-reminder";
const CONTINUATION_SOURCE: &str = "progress-continuation";
const CONTINUATION_TEXT: &str = concat!(
    "<system-reminder>\nThe user has read your update. Please go on with the work, ",
    "or give your final answer if everything is done.\n</system-reminder>",
);
const MAX_CONTINUATIONS_WITHOUT_TOOLS: u8 = 2;
const FIRST_SILENT_REPLIES: u64 = 2;
const REPLIES_BETWEEN_UPDATES: u64 = 8;
const MIN_REPLIES_FOR_ELAPSED_TIME: u64 = 2;
const ELAPSED_SILENCE_MS: i64 = 3 * 60 * 1000;
const REPLIES_AFTER_STEERING: u64 = 1;
const REPLIES_AFTER_IGNORED_NOTE: u64 = 3;
const NOTES_BEFORE_BACKOFF: u8 = 3;

#[derive(Default)]
struct Silence {
    open: Option<Turn>,
    seen_through: Option<u64>,
}

#[derive(Default)]
struct Turn {
    number: u64,
    step: Option<u64>,
    last_reply: Option<Reply>,
    last_words_at: Option<i64>,
    silent_replies: u64,
    steering_step: Option<u64>,
    last_note: Option<SentNote>,
    notes: u8,
    continuations: u8,
}

#[derive(Clone, Copy)]
struct Reply {
    step: u64,
    had_tool_call: bool,
    commentary_only: bool,
}

struct SentNote {
    step: u64,
    silent_replies: u64,
}

#[derive(Debug, PartialEq, Eq)]
struct Reminder {
    silent_replies: u64,
    answer_steering: bool,
    previous_ignored: bool,
}

impl Reminder {
    fn text(&self) -> String {
        let ignored = if self.previous_ignored {
            "You did not follow the last reminder. "
        } else {
            ""
        };
        let replies = if self.silent_replies == 1 {
            "reply"
        } else {
            "replies"
        };
        let direction = if self.answer_steering {
            "The user is waiting for an answer to their message. Answer it in a sentence first, then say what comes next."
        } else {
            "In your next reply, write one or two sentences about what you just found or finished and what comes next."
        };
        format!(
            "<system-reminder>\n{ignored}The user has heard nothing from you for {} {replies}. {direction} Put the update together with your next tool call, then go on. A reply without a tool call ends your turn. If you are finished, give your final answer as usual.\n</system-reminder>",
            self.silent_replies,
        )
    }
}

impl Silence {
    fn seed(&mut self, events: &[EventEnvelope]) {
        if let Some(at) = events
            .iter()
            .rposition(|event| matches!(event.kind.as_str(), "turn/start" | "turn/end"))
            && events[at].kind == "turn/start"
        {
            for event in &events[at..] {
                self.observe(event);
            }
        }
        self.seen_through = events.last().map(|event| event.seq.get());
    }

    fn observe(&mut self, event: &EventEnvelope) {
        let seq = event.seq.get();
        if self.seen_through.is_some_and(|seen| seen >= seq) {
            return;
        }
        self.seen_through = Some(seq);
        match event.kind.as_str() {
            "turn/start" => {
                self.open = event
                    .data
                    .get("turn")
                    .and_then(Value::as_u64)
                    .map(|number| Turn {
                        number,
                        ..Turn::default()
                    });
            }
            "turn/end" => self.open = None,
            _ => {
                if let Some(turn) = self.open.as_mut() {
                    turn.observe(event);
                }
            }
        }
    }

    fn due(&self, position: StepPosition, now_ms: impl FnOnce() -> i64) -> Option<Reminder> {
        let turn = self
            .open
            .as_ref()
            .filter(|turn| turn.number == position.turn)?;
        let reply = turn.last_reply?;
        if position.step < 2
            || reply.step.checked_add(1) != Some(position.step)
            || !reply.had_tool_call
            || turn.silent_replies == 0
        {
            return None;
        }
        let steering = turn.steering_step.filter(|step| *step <= reply.step);
        let needs_steering_note = steering.is_some_and(|step| {
            reply.step - step + 1 >= REPLIES_AFTER_STEERING
                && turn.last_note.as_ref().is_none_or(|note| note.step <= step)
        });
        let due = if let Some(last) = &turn.last_note {
            let since = turn.silent_replies.saturating_sub(last.silent_replies);
            last.step < position.step
                && if turn.notes >= NOTES_BEFORE_BACKOFF {
                    since >= REPLIES_BETWEEN_UPDATES
                } else {
                    needs_steering_note || since >= REPLIES_AFTER_IGNORED_NOTE
                }
        } else if needs_steering_note {
            true
        } else if let Some(last_words_at) = turn.last_words_at {
            turn.silent_replies >= REPLIES_BETWEEN_UPDATES
                || (turn.silent_replies >= MIN_REPLIES_FOR_ELAPSED_TIME
                    && now_ms().saturating_sub(last_words_at) >= ELAPSED_SILENCE_MS)
        } else {
            turn.silent_replies >= FIRST_SILENT_REPLIES
        };
        due.then_some(Reminder {
            silent_replies: turn.silent_replies,
            answer_steering: steering.is_some(),
            previous_ignored: turn.last_note.is_some(),
        })
    }

    fn needs_continuation(&self, number: u64) -> bool {
        self.open.as_ref().is_some_and(|turn| {
            turn.number == number
                && turn.continuations < MAX_CONTINUATIONS_WITHOUT_TOOLS
                && turn.last_reply.is_some_and(|reply| reply.commentary_only)
        })
    }
}

pub(super) fn is_continuation(message: &Value) -> bool {
    message.pointer("/source/kind").and_then(Value::as_str) == Some(CONTINUATION_SOURCE)
}

impl Turn {
    fn observe(&mut self, event: &EventEnvelope) {
        match event.kind.as_str() {
            "step/start" => self.step = event.data.get("step").and_then(Value::as_u64),
            "step/end" => self.step = None,
            "agent/inbox/spliced" if event.data["target"] == "next-step" => {
                // Count scheduled continuations even if pre-step replaces their input.
                for message in event.data["inserted"].as_array().into_iter().flatten() {
                    if is_continuation(message) && message["source"]["turn"].as_u64() == Some(self.number) {
                        self.continuations = self.continuations.saturating_add(1);
                    }
                }
            }
            "user/message" => {
                let Some(step) = self.step else { return };
                let kind = event
                    .data
                    .get("source")
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str);
                match kind {
                    Some("user") if step > 1 => self.steering_step = Some(step),
                    Some(SOURCE) if self.last_note.as_ref().is_none_or(|note| note.step < step) => {
                        self.last_note = Some(SentNote {
                            step,
                            silent_replies: self.silent_replies,
                        });
                        self.notes = (self.notes + 1).min(NOTES_BEFORE_BACKOFF);
                    }
                    _ => {}
                }
            }
            "assistant/message" => {
                let Some(step) = event.data.get("step").and_then(Value::as_u64) else {
                    return;
                };
                if event.data.get("turn").and_then(Value::as_u64) != Some(self.number)
                    || self.last_reply.is_some_and(|reply| reply.step >= step)
                {
                    return;
                }
                self.observe_reply(event, step);
            }
            _ => {}
        }
    }

    fn observe_reply(&mut self, event: &EventEnvelope, step: u64) {
        let message = event.data.get("message").unwrap_or(&Value::Null);
        let content = message
            .get("content")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut words = false;
        let mut had_tool_call = false;
        for block in content {
            match block.get("type").and_then(Value::as_str) {
                Some("text") => {
                    words |= block
                        .get("text")
                        .and_then(Value::as_str)
                        .is_some_and(|text| !text.trim().is_empty())
                }
                Some("tool-call") => had_tool_call = true,
                _ => {}
            }
        }
        let interrupted = event.data.get("interrupted").and_then(Value::as_bool) == Some(true);
        let commentary_only = words && !had_tool_call && !interrupted
            && event.data.get("stream").and_then(Value::as_array).and_then(|stream| stream.last())
                .is_some_and(|finish| finish.pointer("/chunk/reason/kind").and_then(Value::as_str) == Some("stop"))
            && commentary_text_only(message, content);
        self.last_reply = Some(Reply { step, had_tool_call: had_tool_call && !interrupted, commentary_only });
        if had_tool_call {
            self.continuations = 0;
        }
        if words {
            self.last_words_at = Some(event.time);
            self.silent_replies = 0;
            self.steering_step = None;
            self.last_note = None;
            self.notes = 0;
        } else {
            self.silent_replies = self.silent_replies.saturating_add(1);
        }
    }
}

/// Replay entries are in the same order as the committed content blocks.
fn commentary_text_only(message: &Value, content: &[Value]) -> bool {
    let Some(replay) = message.pointer("/source/replayState") else { return false };
    if replay["response"]["kind"] != "openai-codex" {
        return false;
    }
    let Some(blocks) = replay["blocks"].as_array() else { return false };
    blocks.len() == content.len() && blocks.iter().zip(content).all(|(replay, block)| {
        match block.get("type").and_then(Value::as_str) {
            Some("reasoning") => true,
            Some("text") => replay["type"] == "text" && replay["phase"] == "commentary",
            _ => false,
        }
    })
}

pub(super) struct ProgressHooks {
    turn_session: Arc<LiveAgentTurnSession>,
    session: LiveSession,
    silence: Arc<Mutex<Silence>>,
    observer: u64,
}

impl ProgressHooks {
    pub(super) fn new(turn_session: Arc<LiveAgentTurnSession>) -> Self {
        let session = turn_session.agent.session();
        let silence = Arc::new(Mutex::new(Silence::default()));
        let mut initial = silence.lock().expect("progress counter poisoned");
        let observed = silence.clone();
        let observer = session.observe(Arc::new(move |event| {
            if matches!(
                event.kind.as_str(),
                "turn/start"
                    | "turn/end"
                    | "step/start"
                    | "step/end"
                    | "agent/inbox/spliced"
                    | "assistant/message"
                    | "user/message"
            ) {
                observed
                    .lock()
                    .expect("progress counter poisoned")
                    .observe(event);
            }
        }));
        // The observer is already installed. A callback racing this read waits
        // for the guard, then skips any sequence already included in the seed.
        session.read_events(|events| initial.seed(events));
        drop(initial);
        Self {
            turn_session,
            session,
            silence,
            observer,
        }
    }
}

impl Drop for ProgressHooks {
    fn drop(&mut self) {
        self.session.unobserve(self.observer);
    }
}

#[async_trait]
impl PreStepListener for ProgressHooks {
    async fn call(
        &self,
        input: PreStepHookInput,
        next: PreStepNext,
    ) -> Result<PreStepDecision, Failure> {
        let mut decision = next.run().await?;
        let PreStepDecision::Enter {
            ref mut messages, ..
        } = decision
        else {
            return Ok(decision);
        };
        // A terminal step only reaches this hook with real claimed input. If a
        // listener dropped that input, a reminder cannot take its place.
        if input.position.step < 2
            || input.signal.cause().is_some()
            || (!input.messages.is_empty() && messages.is_empty())
        {
            return Ok(decision);
        }
        let reminder = self
            .silence
            .lock()
            .expect("progress counter poisoned")
            .due(input.position, || chrono::Utc::now().timestamp_millis());
        if let Some(reminder) = reminder
            && self.turn_session.progress_updates_enabled()
            && input.signal.cause().is_none()
            && !messages.iter().any(|message| {
                message
                    .source
                    .as_ref()
                    .is_some_and(|source| source["kind"] == SOURCE)
            })
        {
            // The first model attempt commits this input. Retries replay it
            // from history without running pre-step or writing the note again.
            messages.push(loop_message_from_user(
                UserMessage::new_text(&reminder.text(), SOURCE).as_value(),
            )?);
        }
        Ok(decision)
    }
}

#[async_trait]
impl TurnStoppingListener for ProgressHooks {
    fn continue_turn(&self, input: &TurnStoppingHookInput) -> Result<bool, Failure> {
        if input.signal.cause().is_some() {
            return Ok(false);
        }
        let needs_continuation = self.silence.lock().expect("progress counter poisoned")
            .needs_continuation(input.turn);
        if !needs_continuation || !self.turn_session.progress_updates_enabled() || input.signal.cause().is_some() {
            return Ok(false);
        }
        let mut value = UserMessage::new_text(CONTINUATION_TEXT, CONTINUATION_SOURCE).into_value();
        value["source"]["turn"] = input.turn.into();
        let note = UserMessage::from_value(value).map_err(session_failure)?;
        self.turn_session.agent.inject(note).map_err(session_failure)?;
        Ok(true)
    }

    async fn call(&self, _input: TurnStoppingHookInput) -> Result<(), Failure> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use dsh_prelude::serde_json::json;

    use super::*;

    #[derive(Default)]
    struct Log {
        silence: Silence,
        events: Vec<EventEnvelope>,
    }

    impl Log {
        fn event(&mut self, kind: &str, data: Value, time: i64) {
            let event = EventEnvelope {
                kind: kind.into(),
                seq: (self.events.len() as u64).try_into().unwrap(),
                data: data.into(),
                time,
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
            };
            self.silence.observe(&event);
            self.events.push(event);
        }

        fn start() -> Self {
            let mut log = Self::default();
            log.event("turn/start", json!({"turn":1}), 0);
            log
        }

        fn reply(&mut self, step: u64, time: i64, text: &str) {
            self.event(
                "assistant/message",
                json!({"turn":1,"step":step,"message":{"content":[
                    {"type":"reasoning","text":"Private thinking"},
                    {"type":"text","text":text},
                    {"type":"tool-call"},
                ]}}),
                time,
            );
        }

        fn next(&self, step: u64, now_ms: i64) -> Option<Reminder> {
            self.silence.due(StepPosition { turn: 1, step }, || now_ms)
        }
    }

    #[test]
    fn elapsed_silence_requires_two_replies_and_words_reset_the_count() {
        let mut log = Log::start();
        let words_at = 25;
        log.reply(1, words_at, "Visible words");
        log.reply(2, 50, " ");
        assert!(log.next(3, words_at + ELAPSED_SILENCE_MS).is_none());
        log.event("assistant/attempt", json!({"turn":1,"step":3}), 70);
        log.reply(3, 75, "\n\t");
        assert!(log.next(4, words_at + ELAPSED_SILENCE_MS - 1).is_none());
        assert_eq!(
            log.next(4, words_at + ELAPSED_SILENCE_MS)
                .unwrap()
                .silent_replies,
            2
        );
        log.event(
            "step/start",
            json!({"turn":1,"step":4}),
            words_at + ELAPSED_SILENCE_MS,
        );
        log.event(
            "user/message",
            json!({"source":{"kind":SOURCE}}),
            words_at + ELAPSED_SILENCE_MS,
        );
        log.reply(4, words_at + ELAPSED_SILENCE_MS + 1, "Here is an update");
        for step in 5..=12 {
            log.reply(step, words_at + ELAPSED_SILENCE_MS + step as i64, "");
            assert_eq!(
                log.next(step + 1, words_at + ELAPSED_SILENCE_MS + 100)
                    .map(|note| note.silent_replies),
                (step == 12).then_some(REPLIES_BETWEEN_UPDATES)
            );
        }
        assert!(
            !log.next(13, words_at + ELAPSED_SILENCE_MS + 100)
                .unwrap()
                .previous_ignored
        );
    }

    #[test]
    fn reopened_turn_restores_only_current_silence_and_ignores_a_replayed_sequence() {
        let mut log = Log::start();
        log.reply(1, 1, "");
        log.reply(2, 2, "");
        log.event("step/start", json!({"turn":1,"step":3}), 3);
        log.event("user/message", json!({"source":{"kind":SOURCE}}), 3);
        log.reply(3, 4, "");
        log.reply(4, 5, "");
        log.reply(5, 6, "");
        let mut restored = Silence::default();
        restored.seed(&log.events);
        restored.observe(log.events.last().unwrap());
        let due = restored
            .due(StepPosition { turn: 1, step: 6 }, || 6)
            .unwrap();
        assert_eq!(due, log.next(6, 6).unwrap());
        assert_eq!(due.silent_replies, 5);
        assert!(due.previous_ignored);
        log.event("turn/end", json!({"turn":1}), 7);
        let mut idle = Silence::default();
        idle.seed(&log.events);
        assert!(idle.due(StepPosition { turn: 1, step: 6 }, || 7).is_none());
    }

    #[test]
    fn commentary_stops_after_two_scheduled_continuations_even_if_input_was_replaced() {
        let mut log = Log::start();
        for step in 1..=3 {
            log.event("assistant/message", json!({"turn": 1, "step": step,
                "message": {
                    "content": [{"type": "text", "text": "Still looking"}],
                    "source": {"replayState": {
                        "response": {"kind": "openai-codex"},
                        "blocks": [{"type": "text", "phase": "commentary"}],
                    }},
                },
                "stream": [{"chunk": {"reason": {"kind": "stop"}}}],
            }), step);
            if step <= 2 {
                assert!(log.silence.needs_continuation(1));
                log.event("agent/inbox/spliced", json!({"target": "next-step", "inserted": [
                    {"source":{"kind": CONTINUATION_SOURCE, "turn":1}},
                ]}), step);
                log.event("step/start", json!({"turn":1,"step":step+1}), step);
                log.event("user/message", json!({"source":{"kind":"replacement"}}), step);
            }
        }
        assert!(!log.silence.needs_continuation(1));
        let mut restored = Silence::default();
        restored.seed(&log.events);
        assert!(!restored.needs_continuation(1));
    }

    #[test]
    fn late_in_a_long_turn_the_pre_step_decision_checks_only_the_same_counter() {
        let mut log = Log::start();
        let clock_reads = Cell::new(0);
        for step in 1..1_400 {
            let text = if matches!(step, 7 | 1_397) {
                "Visible update"
            } else {
                ""
            };
            log.reply(step, step as i64, text);
            if matches!(step + 1, 10 | 1_400) {
                clock_reads.set(0);
                let seen = log.silence.seen_through;
                let note = log
                    .silence
                    .due(
                        StepPosition {
                            turn: 1,
                            step: step + 1,
                        },
                        || {
                            clock_reads.set(clock_reads.get() + 1);
                            step as i64 + ELAPSED_SILENCE_MS
                        },
                    )
                    .unwrap();
                assert_eq!(note.silent_replies, 2);
                assert_eq!(clock_reads.get(), 1);
                assert_eq!(
                    log.silence.seen_through, seen,
                    "no event advances during a check"
                );
            }
        }
    }
}
