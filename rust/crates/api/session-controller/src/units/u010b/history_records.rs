//! Client range access and type narrowing for aligned Session history records.

use crate::units::u003::events::SessionEventLikeEntry;
use crate::units::u003::wire::{HistoryOpeningTurn, HistoryUsageRecord, SessionHistoryRecord, SessionWireEvent};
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
