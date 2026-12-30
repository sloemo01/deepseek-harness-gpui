//! Client range access and type narrowing for aligned Session history records.

use crate::units::u003::events::SessionEventLikeEntry;
use crate::units::u003::wire::{
    HistoryInboxRecord, HistoryOpeningTurn, HistorySteeringTime, HistoryUsageRecord,
    SessionHistoryRecord, SessionTurnWindow, SessionWireEvent,
};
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

/// Read backwards from a history cut to collect usage and a bounded inbox prefix.
#[derive(Default)]
pub struct OpeningTurnScan {
    usage: Vec<HistoryUsageRecord>,
    last_steering: Option<HistorySteeringTime>,
    inbox: Vec<HistoryInboxRecord>,
    inbox_events: usize,
    inbox_bytes: usize,
    inbox_done: bool,
    pub opening: Option<HistoryOpeningTurn>,
}

const INBOX_PREFIX_EVENTS: usize = 256;
const INBOX_PREFIX_BYTES: usize = 128 << 10;

impl OpeningTurnScan {
    /// Declare the first record before visiting its prefix. At a turn start,
    /// only the bounded inbox lookback is needed.
    pub fn at_first_record(&mut self, kind: &str, seq: i64, time: i64, data: &Value) {
        if kind == "turn/start" && seq > 0 && let Some(turn) = data["turn"].as_u64() {
            self.opening = Some(HistoryOpeningTurn {
                turn, start_seq: seq, started_at: time, usage_prefix: Vec::new(),
                last_steering: None, inbox_only: true, inbox_prefix: Vec::new(),
            });
        }
    }

    pub fn finish(mut self) -> Option<HistoryOpeningTurn> {
        let mut opening = self.opening.take()?;
        if !self.inbox.iter().any(|event| event.event_type == "agent/inbox/spliced") {
            return (!opening.inbox_only).then_some(opening);
        }
        self.inbox.reverse();
        opening.inbox_prefix = self.inbox;
        Some(opening)
    }

    fn collect_inbox(&mut self, kind: &str, seq: i64, time: i64, data: &Value, surface: Option<&Value>) {
        if self.inbox_done || self.inbox_events >= INBOX_PREFIX_EVENTS {
            self.inbox_done = true;
            return;
        }
        self.inbox_events += 1;
        // An omitted splice cannot be skipped in the middle of a positional
        // replay. Keep only the contiguous newer portion if a payload is huge.
        let compact = match kind {
            "agent/inbox/spliced" => {
                if self.inbox_bytes.saturating_add(history_entry_bytes(data)) > INBOX_PREFIX_BYTES {
                    self.inbox_done = true;
                    return;
                }
                let steering = data["target"] == "next-step";
                let inserted: Vec<_> = data["inserted"].as_array().into_iter().flatten().map(|message| {
                    let id = message["id"].as_str();
                    let kind = message["source"]["kind"].as_str();
                    if kind == Some("user") {
                        json!({"id": id, "source": {"kind": kind, "rpcId": message["source"]["rpcId"].as_str()},
                            "content": message["content"]})
                    } else if steering {
                        // The claim can still identify this row, but only human content is rendered.
                        json!({"id": id, "source": {"kind": kind}})
                    } else {
                        Value::Null
                    }
                }).collect();
                json!({"target": data["target"].as_str(), "start": data["start"].as_u64(),
                    "removedCount": data["removedCount"].as_u64(), "outcome": data["outcome"].as_str(), "inserted": inserted})
            }
            "turn/start" | "turn/end" | "step/start" | "tool/call" | "llm/retry" => {
                json!({"turn": data["turn"].as_u64(), "step": data["step"].as_u64()})
            }
            "assistant/message" if surface.is_some_and(|op| op == "append")
                && data.pointer("/message/content").and_then(Value::as_array).is_some_and(|blocks| {
                    blocks.iter().any(|block| match block["type"].as_str() {
                        Some("tool-call") | None => false,
                        Some("text" | "reasoning") => block["text"].as_str().is_some_and(|text| !text.trim().is_empty()),
                        Some(_) => true,
                    })
                }) => json!({"turn": data["turn"].as_u64()}),
            "user/message" => {
                if data["id"].as_str().is_some_and(|id| id.len() > INBOX_PREFIX_BYTES) {
                    self.inbox_done = true;
                    return;
                }
                json!({"id": data["id"].as_str()})
            }
            _ => return,
        };
        // Reserve enough room for the record's small envelope as well.
        self.inbox_bytes = self.inbox_bytes.saturating_add(history_entry_bytes(&compact).saturating_add(96));
        if self.inbox_bytes > INBOX_PREFIX_BYTES {
            self.inbox_done = true;
            return;
        }
        self.inbox.push(HistoryInboxRecord { event_type: kind.into(), seq, time, data: compact });
    }

    /// Accept a reverse-ordered slice before the cut. True means no older
    /// slice is needed.
    pub fn visit<'a>(&mut self, newest_first: impl IntoIterator<Item = (&'a str, i64, i64, &'a Value)>) -> bool {
        self.visit_with_surface(newest_first.into_iter().map(|(kind, seq, time, data)| (kind, seq, time, data, None)))
    }

    /// The surface operation distinguishes visible work from a replaced record.
    pub fn visit_with_surface<'a>(
        &mut self, newest_first: impl IntoIterator<Item = (&'a str, i64, i64, &'a Value, Option<&'a Value>)>,
    ) -> bool {
        for (kind, seq, time, data, surface) in newest_first {
            self.collect_inbox(kind, seq, time, data, surface);
            // The turn clock and accounting stop at its start. A pending
            // steer can have been sent just before the turn started.
            if self.opening.is_some() {
                if self.inbox_done || seq == 0 {
                    return true;
                }
                continue;
            }
            if kind == "turn/end" {
                return true;
            }
            if self.last_steering.is_none() && kind == "agent/inbox/spliced" && data["target"] == "next-step"
                && data["inserted"].as_array().is_some_and(|messages| {
                    messages.iter().any(|message| message["source"]["kind"] == "user")
                })
            {
                self.last_steering = Some(HistorySteeringTime { seq, time });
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
                    HistoryOpeningTurn {
                        turn, start_seq: seq, started_at: time, usage_prefix,
                        last_steering: self.last_steering.take(),
                        inbox_only: false, inbox_prefix: Vec::new(),
                    }
                });
                if self.opening.is_none() || self.inbox_done || seq == 0 {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_turn_waits_from_the_latest_human_steer() {
        let splice = |target, source| json!({"target": target, "inserted": [{"source": {"kind": source}}]});
        let queued = splice("next-turn", "user");
        let progress = splice("next-step", "progress-reminder");
        let steered = splice("next-step", "user");
        let delivered = json!({"target": "next-step", "removedCount": 1, "inserted": []});
        let start = json!({"turn": 2});
        let mut scan = OpeningTurnScan::default();
        assert!(!scan.visit([
            ("agent/inbox/spliced", 14, 240, &queued),
            ("agent/inbox/spliced", 13, 230, &progress),
            ("agent/inbox/spliced", 12, 220, &delivered),
            ("agent/inbox/spliced", 11, 210, &steered),
        ]));
        assert!(!scan.visit([
            ("agent/inbox/spliced", 10, 200, &steered),
            ("turn/start", 9, 190, &start),
        ]));
        let wire = serde_json::to_value(scan.finish().unwrap()).unwrap();
        assert_eq!(wire["lastSteering"], json!({"seq": 11, "time": 210}));
        assert_eq!(wire["startedAt"], 190);
    }

    #[test]
    fn steering_from_an_earlier_turn_does_not_set_the_current_wait() {
        let start = json!({"turn": 2});
        let old_steer = json!({"target": "next-step", "inserted": [{"source": {"kind": "user"}}]});
        let mut scan = OpeningTurnScan::default();
        assert!(!scan.visit([
            ("turn/start", 9, 190, &start),
            ("agent/inbox/spliced", 8, 180, &old_steer),
        ]));
        let mut wire = serde_json::to_value(scan.finish().unwrap()).unwrap();
        assert!(wire.get("lastSteering").is_none());
        wire.as_object_mut().unwrap().remove("inboxPrefix");
        let old: HistoryOpeningTurn = serde_json::from_value(wire).unwrap();
        assert!(old.last_steering.is_none());
        assert!(old.inbox_prefix.is_empty());
    }

    #[test]
    fn a_clipped_turn_can_claim_steering_sent_before_its_start() {
        let start = json!({"turn": 2});
        let sent = json!({"target": "next-step", "start": 0, "inserted": [
            {"id": "wake", "source": {"kind": "user"}},
        ]});
        let claim = json!({"target": "next-step", "start": 0, "removedCount": 1, "inserted": []});
        let mut scan = OpeningTurnScan::default();
        assert!(!scan.visit([
            ("agent/inbox/spliced", 10, 100, &claim),
            ("turn/start", 9, 90, &start),
        ]));
        scan.visit([("agent/inbox/spliced", 8, 80, &sent)]);
        let opening = scan.finish().unwrap();
        assert!(!opening.inbox_only);
        assert!(opening.last_steering.is_none(), "the send did not happen within the turn");
        assert_eq!(opening.usage_prefix.len(), 1);
        assert_eq!(opening.inbox_prefix.iter().map(|event| event.seq).collect::<Vec<_>>(), [8, 9, 10]);
        assert_eq!(opening.inbox_prefix[0].data["inserted"][0]["id"], "wake");
    }

    #[test]
    fn an_aligned_turn_can_take_a_queued_message_from_before_its_page() {
        let start = json!({"turn": 3});
        let queued = json!({"target": "next-turn", "start": 0, "inserted": [
            {"id": "queued", "source": {"kind": "user"}},
        ]});
        let end = json!({"turn": 2});
        let mut scan = OpeningTurnScan::default();
        scan.at_first_record("turn/start", 12, 120, &start);
        assert!(!scan.visit([("turn/end", 11, 110, &end)]));
        scan.visit([("agent/inbox/spliced", 10, 100, &queued)]);
        let opening = scan.finish().unwrap();
        assert!(opening.inbox_only);
        assert_eq!(opening.start_seq, 12);
        assert_eq!(opening.inbox_prefix[0].data["inserted"][0]["id"], "queued");
        assert_eq!(opening.inbox_prefix[1].seq, 11);
        assert!(opening.usage_prefix.is_empty());
    }

    #[test]
    fn a_splice_too_large_for_the_prefix_does_not_join_unrelated_positions() {
        let start = json!({"turn": 3});
        let newer = json!({"target": "next-step", "start": 4, "inserted": [
            {"id": "kept", "source": {"kind": "runtime-context"}, "content": "omit this"},
        ]});
        let huge = json!({"target": "next-step", "inserted": [{"content": "x".repeat(INBOX_PREFIX_BYTES)}]});
        let mut scan = OpeningTurnScan::default();
        scan.at_first_record("turn/start", 15, 150, &start);
        assert!(scan.visit([
            ("agent/inbox/spliced", 14, 140, &newer),
            ("agent/inbox/spliced", 13, 130, &huge),
            ("agent/inbox/spliced", 12, 120, &newer),
        ]));
        let opening = scan.finish().unwrap();
        assert_eq!(opening.inbox_prefix.len(), 1);
        assert_eq!(opening.inbox_prefix[0].seq, 14);
        assert_eq!(opening.inbox_prefix[0].data["inserted"][0]["id"], "kept");
        assert!(opening.inbox_prefix[0].data["inserted"][0].get("content").is_none());
    }

    #[test]
    fn stripped_tool_results_do_not_change_the_inbox_prefix() {
        let start = json!({"turn": 3});
        let append = json!("append");
        let queued = json!({"target": "next-step", "start": 0, "inserted": [
            {"id": "steered", "source": {"kind": "user"}},
        ]});
        let ordinary = json!({"turn": 3, "message": {"content": "not needed for inbox replay"}});
        let read = |result: &Value| {
            let mut scan = OpeningTurnScan::default();
            scan.visit_with_surface([
                ("tool/result", 11, 110, result, Some(&append)),
                ("agent/inbox/spliced", 10, 100, &queued, None),
                ("turn/start", 9, 90, &start, None),
            ]);
            scan.finish().unwrap()
        };
        assert_eq!(read(&ordinary), read(&Value::Null));
    }
}
