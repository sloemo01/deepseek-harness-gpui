//! Narrow in-memory Session facade used by the compaction transaction.
//!
//! The authoritative append-only durable log lives in the core session crate.
//! This facade exists so the compaction algorithm is executable and testable in
//! this unit before those crates integrate: event shape, surface replacement
//! semantics, message derivation, and turn/compaction marker scanning mirror
//! the TypeScript Session contract exactly.

use std::sync::{Arc, Mutex, MutexGuard};

use dsh_core::events::EventData;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::summarizer::{ContentBlock, Message};

/// Non-negative durable session event sequence.
pub type SessionSeq = i64;
/// Opaque compaction transaction identity.
pub type CompactionId = String;
/// Opaque command identity used for presentation correlation.
pub type CommandId = String;

/// Surface mutation marker carried by message-producing events.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SurfaceOp {
    Append(String),
    Replace {
        op: String,
        #[serde(rename = "startSeq")]
        start_seq: SessionSeq,
        #[serde(rename = "endSeq")]
        end_seq: SessionSeq,
    },
}

impl SurfaceOp {
    pub fn append() -> Self {
        Self::Append("append".into())
    }

    pub fn replace(start_seq: SessionSeq, end_seq: SessionSeq) -> Self {
        Self::Replace {
            op: "replace".into(),
            start_seq,
            end_seq,
        }
    }

    pub fn replacement(&self) -> Option<(SessionSeq, SessionSeq)> {
        match self {
            Self::Replace {
                start_seq, end_seq, ..
            } => Some((*start_seq, *end_seq)),
            _ => None,
        }
    }
}

/// Durable session event envelope.  `data` remains plugin-owned JSON because
/// session events are merge-extensible.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEvent {
    pub seq: SessionSeq,
    #[serde(rename = "type")]
    pub event_type: String,
    pub data: EventData,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface_op: Option<SurfaceOp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_event_seqs: Vec<SessionSeq>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

impl SessionEvent {
    pub fn is_type(&self, event_type: &str) -> bool {
        self.event_type == event_type
    }
}

/// Latest routed request header subset needed by pressure pricing and cache-aligned replay.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EpochHeader {
    pub config: RequestConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<Value>>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

/// Routed request config subset.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RequestConfig {
    pub provider: String,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

/// Durable write-through hook invoked for every appended event before it joins
/// the in-memory log.  It returns the sequence the durable log assigned; a
/// mismatch or error is recorded and surfaced by [`Session::take_sink_error`].
pub type EventSink = Arc<dyn Fn(&SessionEvent) -> Result<SessionSeq, String> + Send + Sync>;

impl std::fmt::Debug for SessionState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionState")
            .field("id", &self.id)
            .field("events", &self.events.len())
            .field("sink", &self.sink.is_some())
            .finish()
    }
}

/// Pulls events another writer appended to the durable log since the facade
/// last looked, starting at the facade's current length.
pub type EventSync = Arc<dyn Fn(usize) -> Vec<SessionEvent> + Send + Sync>;

/// Projects one input event through the durable log's committed message
/// projections (the oracle `Session.deriveEventMessage`, e.g. `image/offload`).
/// `None` means the projector cannot see the event and the facade's own
/// derivation applies; `Some(None)` means the event derives no message.
pub type MessageProjector = Arc<dyn Fn(&SessionEvent) -> Option<Option<Value>> + Send + Sync>;

/// Event types whose presence makes derived messages depend on projections.
const MESSAGE_PROJECTION_EVENT_TYPES: &[&str] = &["image/offload"];

#[derive(Default)]
struct SessionState {
    sync: Option<EventSync>,
    projector: Option<MessageProjector>,
    projected: bool,
    sink: Option<EventSink>,
    sink_error: Option<String>,
    id: String,
    events: Vec<SessionEvent>,
    surface_nodes: Vec<SessionSeq>,
    replace_generation: u64,
    request_header: Option<EpochHeader>,
    tool_history: Option<Value>,
}

/// Shared mutable Session handle.  Clones point to the same authoritative log,
/// matching the object-sharing semantics of the TypeScript implementation.
#[derive(Clone, Debug, Default)]
pub struct Session {
    state: Arc<Mutex<SessionState>>,
}

impl Session {
    pub fn new(id: impl Into<String>) -> Self {
        let session = Self::default();
        session.lock().id = id.into();
        session
    }

    fn lock(&self) -> MutexGuard<'_, SessionState> {
        self.state.lock().expect("session mutex poisoned")
    }

    /// Rebuild a facade from an already-durable event prefix.  Surface
    /// markers are replayed with the same positional semantics as `append`.
    /// Event seqs must equal their index.
    pub fn from_events(id: impl Into<String>, events: Vec<SessionEvent>) -> Self {
        let session = Self::new(id);
        for event in events {
            let mut state = session.lock();
            Self::push_event(&mut state, event);
        }
        session
    }

    /// Install the durable write-through sink used by subsequent appends.
    pub fn set_event_sink(&self, sink: EventSink) {
        self.lock().sink = Some(sink);
    }

    /// Install the reader for events other writers append to the durable log
    /// (for example request-delivery acknowledgements); `append` folds them in
    /// before assigning its own sequence.
    pub fn set_event_sync(&self, sync: EventSync) {
        self.lock().sync = Some(sync);
    }

    /// Install the projector used once a message-projection event is in the log.
    pub fn set_message_projector(&self, projector: MessageProjector) {
        self.lock().projector = Some(projector);
    }

    /// Fold events another writer appended to the durable log, so a recovery
    /// that recorded a durable decision is visible to the next preparation.
    pub fn sync(&self) {
        let mut state = self.lock();
        if let Some(sync) = state.sync.clone() {
            for external in sync(state.events.len()) {
                if external.seq as usize == state.events.len() {
                    Self::push_event(&mut state, external);
                }
            }
        }
    }

    /// Take the first durable-write failure recorded since the last call.
    pub fn take_sink_error(&self) -> Option<String> {
        self.lock().sink_error.take()
    }

    pub fn id(&self) -> String {
        self.lock().id.clone()
    }

    /// Next event sequence (the durable log length).
    pub fn seq(&self) -> SessionSeq {
        self.lock().events.len() as SessionSeq
    }

    pub fn surface_nodes(&self) -> Vec<SessionSeq> {
        self.lock().surface_nodes.clone()
    }

    pub fn replace_generation(&self) -> u64 {
        self.lock().replace_generation
    }

    pub fn events(&self) -> Vec<SessionEvent> {
        self.lock().events.clone()
    }

    /// The events from position `first` on; empty past the end of the log.
    pub fn events_from(&self, first: usize) -> Vec<SessionEvent> {
        self.lock()
            .events
            .get(first..)
            .map(<[SessionEvent]>::to_vec)
            .unwrap_or_default()
    }

    pub fn event_at(&self, seq: SessionSeq) -> Option<SessionEvent> {
        if seq < 0 {
            return None;
        }
        self.lock().events.get(seq as usize).cloned()
    }

    pub fn request_header(&self) -> Option<EpochHeader> {
        self.lock().request_header.clone()
    }

    pub fn set_request_header(&self, header: EpochHeader) {
        self.lock().request_header = Some(header);
    }

    pub fn tool_history(&self) -> Option<Value> {
        self.lock().tool_history.clone()
    }

    pub fn set_tool_history(&self, tool_history: Value) {
        self.lock().tool_history = Some(tool_history);
    }

    /// Append an event and apply its surface marker synchronously.  Surface
    /// replacement is positional, not numeric-seq ordering: replaced seqs are
    /// removed from the current surface and the new event occupies their position.
    pub fn append(
        &self,
        event_type: impl Into<String>,
        data: Value,
        surface_op: Option<SurfaceOp>,
        source_event_seqs: Vec<SessionSeq>,
    ) -> SessionEvent {
        let mut state = self.lock();
        if let Some(sync) = state.sync.clone() {
            for external in sync(state.events.len()) {
                if external.seq as usize == state.events.len() {
                    Self::push_event(&mut state, external);
                }
            }
        }
        let seq = state.events.len() as SessionSeq;
        let event = SessionEvent {
            seq,
            event_type: event_type.into(),
            data: data.into(),
            surface_op,
            source_event_seqs,
            extra: Default::default(),
        };
        if let Some(sink) = state.sink.clone() {
            match sink(&event) {
                Ok(durable) if durable == seq => {}
                Ok(durable) => {
                    state.sink_error.get_or_insert(format!(
                        "durable session assigned seq {durable} to an event expected at seq {seq}"
                    ));
                }
                Err(error) => {
                    state.sink_error.get_or_insert(error);
                }
            }
        }
        Self::push_event(&mut state, event.clone());
        event
    }

    fn push_event(state: &mut SessionState, event: SessionEvent) {
        let seq = event.seq;
        let surface_op = event.surface_op.clone();
        let eligible = is_surface_eligible_type(&event.event_type);
        if MESSAGE_PROJECTION_EVENT_TYPES.contains(&event.event_type.as_str()) {
            state.projected = true;
        }
        state.events.push(event);
        if eligible {
            match surface_op.and_then(|op| op.replacement()) {
                None => state.surface_nodes.push(seq),
                Some((start, end)) => {
                    let start_idx = state.surface_nodes.iter().position(|node| *node == start);
                    let end_idx = state.surface_nodes.iter().position(|node| *node == end);
                    if let (Some(start_idx), Some(end_idx)) = (start_idx, end_idx) {
                        if start_idx <= end_idx {
                            state
                                .surface_nodes
                                .splice(start_idx..=end_idx, std::iter::once(seq));
                            state.replace_generation += 1;
                        }
                    }
                }
            }
        }
    }

    pub fn append_message(&self, event_type: &str, message: &Message) -> SessionEvent {
        let data = if event_type == "user/message" {
            serde_json::to_value(message).unwrap_or_else(|_| json!({}))
        } else {
            json!({ "message": message })
        };
        self.append(event_type, data, Some(SurfaceOp::append()), Vec::new())
    }

    /// Project one event into the LLM message it derives to.  Empty system,
    /// developer, and assistant nodes retain surface positions but produce no wire message.
    pub fn derive_event_message(&self, event: &SessionEvent) -> Option<Message> {
        if matches!(event.event_type.as_str(), "user/message" | "tool/result") {
            let projector = {
                let state = self.lock();
                state.projected.then(|| state.projector.clone()).flatten()
            };
            if let Some(projected) = projector.and_then(|projector| projector(event)) {
                return projected.and_then(|value| serde_json::from_value(value).ok());
            }
        }
        match event.event_type.as_str() {
            "user/message" => serde_json::from_value(event.data.clone().into()).ok(),
            "system/message" | "developer/message" | "assistant/message" | "tool/result" => {
                let message: Message =
                    serde_json::from_value(event.data.get("message")?.clone()).ok()?;
                if event.event_type != "tool/result" && message.content.is_empty() {
                    None
                } else {
                    Some(message)
                }
            }
            _ => None,
        }
    }
}

/// Whether an event type can join the model-visible surface.
pub fn is_surface_eligible_type(event_type: &str) -> bool {
    matches!(
        event_type,
        "system/message"
            | "developer/message"
            | "user/message"
            | "assistant/message"
            | "tool/result"
    )
}

/// One priced current surface node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenNode {
    pub seq: SessionSeq,
    /// Route-priced total used for pressure, retention, and shrink comparisons.
    pub tokens: u64,
    /// Fixed replacement-heuristic price recorded in compaction metadata.
    pub heuristic_tokens: u64,
}

/// Unified pressure and surface measurement from the conversation meter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenMeasurement {
    pub total_tokens: u64,
    pub nodes: Vec<TokenNode>,
}

/// Token meter seam.  The production token-meter crate adapts route-aware
/// pricing to this interface; the deterministic implementation below is useful
/// for tests and replay fixtures.
pub trait TokenMeter: Send + Sync {
    fn measure(&self, session: &Session, header: Option<&EpochHeader>) -> TokenMeasurement;
    fn estimate_message(&self, message: &Message) -> u64;
    /// Price of the tool schemas, which every request of a compaction carries.
    fn estimate_tools(&self, tools: &[Value]) -> u64 {
        if tools.is_empty() {
            return 0;
        }
        let json = serde_json::to_string(tools).unwrap_or_default();
        (json.encode_utf16().count() as u64).div_ceil(4) + 4
    }
}

/// Deterministic dependency-light estimator.  It deliberately mirrors the fixed
/// heuristic role rather than pretending to be provider tokenization: four bytes
/// per token plus one token of block/message framing.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeuristicTokenMeter;

impl TokenMeter for HeuristicTokenMeter {
    fn measure(&self, session: &Session, _header: Option<&EpochHeader>) -> TokenMeasurement {
        let mut nodes = Vec::new();
        let mut total = 0;
        for seq in session.surface_nodes() {
            let tokens = session
                .event_at(seq)
                .and_then(|event| session.derive_event_message(&event))
                .map(|message| self.estimate_message(&message))
                .unwrap_or(0);
            let node = TokenNode {
                seq,
                tokens,
                heuristic_tokens: tokens,
            };
            total += tokens;
            nodes.push(node);
        }
        TokenMeasurement {
            total_tokens: total,
            nodes,
        }
    }

    fn estimate_message(&self, message: &Message) -> u64 {
        1 + message
            .content
            .iter()
            .map(|block| {
                let text_len = block
                    .text_value()
                    .map(str::len)
                    .or_else(|| {
                        block
                            .0
                            .get("arguments")
                            .and_then(Value::as_str)
                            .map(str::len)
                    })
                    .unwrap_or_else(|| block.0.to_string().len());
                (text_len as u64).div_ceil(4).max(1)
            })
            .sum::<u64>()
    }
}

/// Return how one surface event changes the in-progress tool-call count.
fn event_delta(event: &SessionEvent) -> i64 {
    match event.event_type.as_str() {
        "assistant/message" => event
            .data
            .get("message")
            .and_then(|message| message.get("content"))
            .and_then(Value::as_array)
            .map(|content| {
                content
                    .iter()
                    .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool-call"))
                    .count() as i64
            })
            .unwrap_or(0),
        "tool/result" => -1,
        _ => 0,
    }
}

fn cut_balance(session: &Session, seq: SessionSeq, offset: usize) -> Result<bool, String> {
    let nodes = session.surface_nodes();
    let Some(index) = nodes.iter().position(|node| *node == seq) else {
        return Err(format!("tool-pairing balance: surface seq {seq} not found"));
    };
    tool_pairing_cuts(session, &nodes)?
        .get(index + offset)
        .copied()
        .ok_or_else(|| format!("tool-pairing balance: surface seq {seq} not found"))
}

/// Whether the cut before each of `nodes`, and after the last one, keeps every
/// tool call with its result. `nodes` is the whole current surface.
pub(super) fn tool_pairing_cuts(
    session: &Session,
    nodes: &[SessionSeq],
) -> Result<Vec<bool>, String> {
    let mut in_progress = 0_i64;
    let mut cuts = vec![true];
    for surface_seq in nodes {
        let event = session.event_at(*surface_seq).ok_or_else(|| {
            format!(
                "tool-pairing balance: surface seq {surface_seq} has no matching session event (corrupt surface)"
            )
        })?;
        in_progress += event_delta(&event);
        if in_progress < 0 {
            return Err(format!(
                "tool-pairing balance: tool/result at surface seq {surface_seq} has no matching tool-call (corrupt surface)"
            ));
        }
        cuts.push(in_progress == 0);
    }
    Ok(cuts)
}

/// Whether the cut immediately before a current surface sequence is tool-pairing balanced.
pub fn tool_pairing_balanced_before(session: &Session, seq: SessionSeq) -> Result<bool, String> {
    cut_balance(session, seq, 0)
}

/// Whether the cut immediately after a current surface sequence is tool-pairing balanced.
pub fn tool_pairing_balanced_after(session: &Session, seq: SessionSeq) -> Result<bool, String> {
    cut_balance(session, seq, 1)
}

/// Construct the checkpoint source object recorded on replacement user messages.
pub fn compact_checkpoint_source(compaction_id: &str, source_command_id: Option<&str>) -> Value {
    let mut source = json!({
        "kind": "compact-checkpoint",
        "compactionId": compaction_id,
    });
    if let Some(command) = source_command_id {
        source["sourceCommandId"] = Value::String(command.to_owned());
    }
    source
}

/// Whether a message source is a compaction checkpoint source.
pub fn is_compact_checkpoint_source(source: &Value) -> bool {
    source.get("kind").and_then(Value::as_str) == Some("compact-checkpoint")
}

/// Build a user message with producer-owned source metadata.
pub fn create_user_message(content: Vec<ContentBlock>, source: Value) -> Message {
    Message {
        role: "user".into(),
        content,
        id: Some(uuid::Uuid::new_v4().to_string()),
        source: Some(source),
        ..Message::default()
    }
}

#[cfg(test)]
mod sink_tests {
    use super::*;

    #[test]
    fn sink_receives_events_and_reports_seq_mismatch() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let session = Session::from_events("s", Vec::new());
        let sink_seen = seen.clone();
        session.set_event_sink(Arc::new(move |event| {
            sink_seen.lock().unwrap().push(event.event_type.clone());
            Ok(event.seq)
        }));
        session.append("compaction/start", json!({}), None, vec![]);
        assert_eq!(seen.lock().unwrap().as_slice(), ["compaction/start"]);
        assert!(session.take_sink_error().is_none());
        session.set_event_sink(Arc::new(|_| Ok(99)));
        session.append("compaction/end", json!({}), None, vec![]);
        assert!(session.take_sink_error().unwrap().contains("seq 99"));
    }

    #[test]
    fn from_events_replays_surface_replacement() {
        let ev = |seq, op| SessionEvent {
            seq,
            event_type: "user/message".into(),
            data: json!({}).into(),
            surface_op: Some(op),
            source_event_seqs: vec![],
            extra: Default::default(),
        };
        let session = Session::from_events(
            "s",
            vec![
                ev(0, SurfaceOp::append()),
                ev(1, SurfaceOp::append()),
                ev(2, SurfaceOp::replace(0, 1)),
            ],
        );
        assert_eq!(session.surface_nodes(), vec![2]);
        assert_eq!(session.replace_generation(), 1);
    }
}
