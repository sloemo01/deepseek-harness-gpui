//! Client range access and type narrowing for aligned Session history records.

use crate::units::u003::events::SessionEventLikeEntry;
use crate::units::u003::wire::{HistoryOpeningTurn, HistoryUsageRecord, SessionHistoryRecord, SessionTurnWindow, SessionWireEvent};
use dsh_llm_token_meter::units::u090b::stream_usage_value;
use serde_json::{Value, json};

/// View validated wire records as Client event entries.
///
/// Rust cannot expose the zero-cost type-only cast TypeScript uses because the
/// two types have different transient branches. Durable records convert
/// one-for-one and preserve every wire field on their inner events.
pub fn history_entries(records: &[SessionHistoryRecord]) -> Vec<SessionEventLikeEntry> {
    records
        .iter()
        .map(|record| SessionEventLikeEntry::Event(record.event.clone()))
        .collect()
}

/// View durable window entries as history transport records again.
///
/// Transient rows are not durable input to this function. TypeScript encodes
/// that with the input type; Rust keeps the fallible boundary explicit rather
/// than silently dropping a row.
pub fn history_records(
    entries: &[SessionEventLikeEntry],
) -> Result<Vec<SessionHistoryRecord>, String> {
    entries
        .iter()
        .map(|entry| match entry {
            SessionEventLikeEntry::Event(event) => Ok(SessionHistoryRecord {
                event: event.clone(),
            }),
            SessionEventLikeEntry::Transient(_) => {
                Err("history_records requires durable event entries".to_owned())
            }
        })
        .collect()
}

/// Read the first logical sequence represented by one wire record.
pub fn history_record_first_seq(record: &SessionHistoryRecord) -> i64 {
    record.event.seq
}

/// Read the final logical sequence represented by one wire record.
pub fn history_record_last_seq(record: &SessionHistoryRecord) -> i64 {
    record.event.seq
}

/// Convenience conversion from one validated event envelope to its transport record.
pub fn history_record_for(event: SessionWireEvent) -> SessionHistoryRecord {
    SessionHistoryRecord { event }
}

/// Count one event's JSON, including the wire entry wrapper and separator,
/// without allocating a second representation of its payload.
pub fn history_entry_bytes(event: &impl serde::Serialize) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 = self.0.saturating_add(bytes.len());
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }
    let mut count = Count(br#"{"type":"event","event":},"#.len());
    serde_json::to_writer(&mut count, event).map_or(usize::MAX, |_| count.0)
}

/// A client with a valid cut can keep its page. Don't resume across a gap,
/// a missing cut, or an unbounded suffix; use an ordinary opening in those cases.
pub fn resume_suffix<T: serde::Serialize>(
    events: &[T], after: Option<i64>, cursor: i64, limit: Option<usize>, seq: impl Fn(&T) -> i64,
) -> Option<(i64, &[T])> {
    const DEFAULT_RESUME_BYTES: usize = 4 << 20;
    let after = after.filter(|after| *after >= -1 && *after <= cursor)?;
    if after >= 0 && events.get(after as usize).is_none_or(|event| seq(event) != after) {
        return None;
    }
    let tail = events.get((after + 1) as usize..(cursor + 1) as usize)?;
    let max = limit.unwrap_or(DEFAULT_RESUME_BYTES);
    let mut bytes = 2usize;
    for (index, event) in tail.iter().enumerate() {
        if seq(event) != after + 1 + index as i64 {
            return None;
        }
        bytes = bytes.saturating_add(history_entry_bytes(event));
        if bytes > max {
            return None;
        }
    }
    Some((after, tail))
}

const BYTE_WINDOW_MIN_MESSAGES: usize = 50;

/// Select a contiguous message-aligned window while walking a log backwards.
/// With a byte limit, keep the newest 50 messages even if they alone exceed
/// it, unless an explicit message maximum is smaller.
pub struct HistoryCut<'a> {
    max_messages: usize,
    max_bytes: Option<usize>,
    turn_window: Option<&'a SessionTurnWindow>,
    messages: usize,
    turns: usize,
    bytes: usize,
    oldest_message: Option<i64>,
}

impl<'a> HistoryCut<'a> {
    pub fn new(max_messages: usize, max_bytes: Option<usize>, turn_window: Option<&'a SessionTurnWindow>) -> Self {
        Self { max_messages, max_bytes, turn_window, messages: 0, turns: 0, bytes: 2, oldest_message: None }
    }

    /// Return the selected first sequence, if this suffix contains enough to
    /// choose it. The caller still needs all records from the returned cut.
    pub fn visit(
        &mut self, seq: i64, kind: &str, surface_op: Option<&Value>, sources: Option<&Value>,
        measure: impl FnOnce() -> usize,
    ) -> Option<i64> {
        if let Some(max) = self.max_bytes {
            let floor = self.max_messages.min(BYTE_WINDOW_MIN_MESSAGES.max(self.turn_window.map_or(0, |turn| turn.min_messages)));
            self.bytes = self.bytes.saturating_add(measure());
            if self.bytes > max && self.messages >= floor && self.oldest_message.is_some() {
                return self.oldest_message;
            }
        }
        if let Some(window) = self.turn_window && kind == "turn/start" {
            self.turns += 1;
            let minimum = if self.max_bytes.is_some() {
                self.max_messages.min(window.min_messages.max(BYTE_WINDOW_MIN_MESSAGES))
            } else { window.min_messages };
            if self.messages >= minimum && self.turns >= window.min_turns {
                return Some(seq);
            }
        }
        if !matches!(kind, "user/message" | "assistant/message")
            || surface_op.and_then(Value::as_str) != Some("append")
        {
            return None;
        }
        self.messages += 1;
        let oldest = sources.and_then(Value::as_array).into_iter().flatten().filter_map(|source| {
            source.as_i64().or_else(|| {
                let [start, end] = source.as_array()?.as_slice() else { return None };
                let start = start.as_i64()?;
                (end.as_i64()? >= start).then_some(start)
            })
        }).filter(|source| *source >= 0).fold(seq, i64::min);
        self.oldest_message = Some(oldest);
        (self.messages >= self.max_messages).then_some(oldest)
    }
}

/// Read backwards from a history cut. Only the omitted turn's small usage
/// records are retained, not its messages, streams, or tool results.
#[derive(Default)]
pub struct OpeningTurnScan {
    usage: Vec<HistoryUsageRecord>,
    pub opening: Option<HistoryOpeningTurn>,
}

impl OpeningTurnScan {
    /// Accept a reverse-ordered slice before the cut. True means a turn
    /// boundary was reached and no older slice is needed.
    pub fn visit<'a>(&mut self, newest_first: impl IntoIterator<Item = (&'a str, i64, i64, &'a Value)>) -> bool {
        for (kind, seq, time, data) in newest_first {
            if kind == "turn/end" {
                return true;
            }
            if matches!(kind, "turn/start" | "step/start" | "step/end" | "assistant/attempt"
                | "assistant/message" | "llm/retry" | "llm/retry-started")
            {
                let mut facts = json!({"turn": data["turn"], "step": data["step"]});
                if matches!(kind, "assistant/attempt" | "assistant/message") {
                    if let Some(usage) = data["stream"].as_array().and_then(|stream| stream_usage_value(stream)) {
                        facts["stream"] = json!([{"type": "chunk", "chunk": {"type": "usage", "usage": usage}}]);
                    }
                    if kind == "assistant/message" {
                        facts["usage"] = data["usage"].clone();
                        facts["message"] = json!({"source": {
                            "provider": data["message"]["source"]["provider"],
                            "model": data["message"]["source"]["model"],
                        }});
                    }
                }
                self.usage.push(HistoryUsageRecord { event_type: kind.to_owned(), seq: Some(seq), data: facts });
            }
            if kind == "turn/start" {
                self.opening = data["turn"].as_u64().map(|turn| {
                    let mut usage_prefix = std::mem::take(&mut self.usage);
                    usage_prefix.reverse();
                    HistoryOpeningTurn { turn, start_seq: seq, started_at: time, usage_prefix }
                });
                return true;
            }
        }
        false
    }
}
