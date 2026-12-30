//! Session events to the trajectory snapshot.
//!
//! `ui-trajectory` ports the oracle's event definitions as separate state
//! machines. This feed runs them over the loaded window in event order, with
//! turn and step boundaries resolved by `ui-conversation`. The window is
//! replayed in full on every change, so consecutive live deltas of one block
//! are merged as they arrive.

use std::collections::HashMap;

use dsh_client_ui_conversation::units::u118b::{
    ConversationLocation as WireLocation, ConversationLocationIndex, LocationStatus as WireStatus,
    SessionEventLike, SessionEventLikeEntry,
};
use dsh_client_ui_conversation::units::u121b::assembly::{
    SystemPromptState, inspect_system_prompt,
};
use dsh_client_ui_trajectory::units::u132a::Translator;
use dsh_client_ui_trajectory::units::u132b::{
    AssistantProviderMetadataView, AssistantState, CompactionRequestView, ConversationLocation,
    ConversationMatch, ConversationMatchResult, ConversationMatchRole, ConversationNode,
    ConversationNodeContext, ConversationPromptSnapshot, InboxState, LocationBoundary,
    LocationStatus, MessageNode, RequestPromptChange, RequestPromptChangeKind, RequestStatus,
    RequestView, RequestViewBase, SessionEvent, StepLocation, SystemPromptNode,
    TrajectoryAssistantDefinition, TrajectoryContribution, TrajectoryConversationViewNode,
    TrajectoryInboxDefinition, TrajectoryMessageDefinition, TrajectoryRequestHeaderState,
    TrajectorySnapshot, TrajectoryTurnEndDefinition, TurnEndState, TurnLocation, trajectory_node,
};
use dsh_client_ui_trajectory::units::u132c::{
    ToolState, TrajectorySnapshotBuilder, TrajectoryToolDefinition,
};
use dsh_client_ui_trajectory::units::u136b::{
    RecordState, TrajectoryRequestNumber, TrajectoryUsage,
};
use dsh_client_ui_trajectory::units::u140b::definitions as durable;
use serde_json::{Value, json};

const LIVE_CHUNK: &str = "assistant/live-chunk";

#[derive(Clone)]
struct Entry {
    event: SessionEvent,
    /// `surfaceOp` as delivered; absent on live chunks.
    surface: Option<Value>,
}

impl Entry {
    fn parse(value: &Value) -> Option<Self> {
        Some(Self {
            event: SessionEvent::new(
                value.get("seq")?.as_u64()? as f64,
                value.get("time").and_then(Value::as_f64).unwrap_or(0.0),
                value.get("type")?.as_str()?,
                value.get("data").cloned().unwrap_or(Value::Null),
            ),
            surface: value.get("surfaceOp").cloned(),
        })
    }

    fn live(&self) -> bool {
        self.event.event_type == LIVE_CHUNK
    }

    fn seq(&self) -> u64 {
        self.event.seq as u64
    }

    /// The event as `ui-conversation` reads it.
    fn wire(&self) -> Value {
        let mut value = json!({
            "type": self.event.event_type,
            "seq": self.event.seq as u64,
            "time": self.event.time as u64,
            "data": self.event.data,
        });
        if let Some(op) = &self.surface {
            value["surfaceOp"] = op.clone();
        }
        value
    }
}

struct Attempt {
    id: String,
    turn: u64,
    step: u64,
}

/// The loaded window of one followed session.
#[derive(Default)]
pub(super) struct Feed {
    entries: Vec<Entry>,
    attempt: Option<Attempt>,
    live: u32,
    has_older: bool,
}

fn history_records(value: &Value) -> Option<Vec<Entry>> {
    let entries: Vec<_> = value.get("records")?.as_array()?.iter()
        .map(|record| Entry::parse(record.get("event").unwrap_or(record)).filter(|entry| !entry.live()))
        .collect::<Option<_>>()?;
    entries.windows(2).all(|pair| pair[0].seq().checked_add(1) == Some(pair[1].seq()))
        .then_some(entries)
}

fn has_older(value: &Value, first: Option<u64>) -> bool {
    first.is_some_and(|first| first > 0 && value["hasMore"].as_bool().unwrap_or(true))
}

impl Feed {
    pub(super) fn first_seq(&self) -> Option<u64> {
        self.entries.first().filter(|entry| !entry.live()).map(Entry::seq)
    }

    pub(super) fn older_before(&self) -> Option<u64> {
        self.first_seq().filter(|_| self.has_older)
    }

    fn last_seq(&self) -> Option<u64> {
        self.entries.iter().rfind(|entry| !entry.live()).map(Entry::seq)
    }

    /// Older reads must abut the current prefix, even if live events arrived meanwhile.
    pub(super) fn prepend(&mut self, before: u64, value: &Value) -> bool {
        if self.older_before() != Some(before) {
            return false;
        }
        let Some(mut entries) = history_records(value) else { return false };
        if entries.last().and_then(|entry| entry.seq().checked_add(1)) != Some(before) {
            return false;
        }
        self.has_older = has_older(value, entries.first().map(Entry::seq));
        entries.append(&mut self.entries);
        self.entries = entries;
        true
    }

    pub(super) fn gap_before(&self, value: &Value) -> bool {
        value["type"] == "event" && self.last_seq().zip(value["event"]["seq"].as_u64())
            .is_some_and(|(last, next)| next > last.saturating_add(1))
    }

    /// Apply one `session/follow` message. Returns whether the window changed.
    pub(super) fn receive(&mut self, value: &Value) -> bool {
        match value.get("type").and_then(Value::as_str) {
            Some("snapshot") => {
                let Some(entries) = history_records(value) else { return false };
                let first = entries.first().map(Entry::seq);
                let last = entries.last().map(Entry::seq);
                if value["cursor"].as_i64().is_some_and(|cursor| {
                    cursor != last.map_or(-1, |seq| seq as i64)
                }) {
                    return false;
                }
                // A fresh suffix supersedes overlaps. Keep a loaded prefix only if it joins.
                self.entries.retain(|entry| !entry.live());
                let prefix = first.zip(last).zip(self.last_seq())
                    .filter(|&((first, last), held)| first <= held.saturating_add(1) && held <= last)
                    .map_or(0, |((first, _), _)| {
                        self.entries.partition_point(|entry| entry.seq() < first)
                    });
                if prefix == 0 {
                    self.has_older = has_older(value, first);
                }
                self.entries.truncate(prefix);
                self.entries.extend(entries);
                self.attempt = None;
                self.live = 0;
                if let Some(opening) = value
                    .get("assistantStream")
                    .and_then(|baseline| baseline.get("activeAttempt"))
                {
                    self.start(opening);
                    for record in opening
                        .get("stream")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        self.compact_record(record);
                    }
                }
                true
            }
            Some("event") => {
                let Some(entry) = value.get("event").and_then(Entry::parse) else {
                    return false;
                };
                if entry.live() || self.last_seq().is_some_and(|last| last.checked_add(1) != Some(entry.seq())) {
                    return false;
                }
                if matches!(
                    entry.event.event_type.as_str(),
                    "assistant/message" | "assistant/attempt"
                ) {
                    self.entries.retain(|entry| !entry.live());
                }
                self.live = 0;
                self.entries.push(entry);
                true
            }
            Some("assistant-stream") => self.frame(value.get("frame").unwrap_or(&Value::Null)),
            _ => false,
        }
    }

    fn start(&mut self, frame: &Value) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| !entry.live());
        self.live = 0;
        let number = |key| frame.get(key).and_then(Value::as_u64).unwrap_or(0);
        self.attempt = Some(Attempt {
            id: text(frame, "attemptId"),
            turn: number("turn"),
            step: number("step"),
        });
        self.entries.len() != before
    }

    fn frame(&mut self, frame: &Value) -> bool {
        match frame.get("type").and_then(Value::as_str) {
            Some("start") => self.start(frame),
            Some("chunk")
                if self
                    .attempt
                    .as_ref()
                    .is_some_and(|attempt| attempt.id == text(frame, "attemptId")) =>
            {
                let time = frame.get("time").and_then(Value::as_f64).unwrap_or(0.0);
                self.chunk(frame.get("chunk").cloned().unwrap_or(Value::Null), time);
                true
            }
            Some("end") if self.attempt.as_ref().is_some_and(|attempt| {
                frame["attemptId"].as_str() == Some(attempt.id.as_str())
            }) => {
                self.attempt = None;
                let abandoned = frame
                    .get("outcome")
                    .is_some_and(|outcome| text(outcome, "kind") == "abandoned");
                if abandoned {
                    self.entries.retain(|entry| !entry.live());
                }
                abandoned
            }
            _ => false,
        }
    }

    /// One record of the compact prefix of an attempt that was already live.
    fn compact_record(&mut self, record: &Value) {
        let time = record.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        let (kind, parts, field) = match record.get("type").and_then(Value::as_str) {
            Some("chunk") => {
                self.chunk(record.get("chunk").cloned().unwrap_or(Value::Null), time);
                return;
            }
            Some("text-chunks") => ("text-delta", "texts", "text"),
            Some("reasoning-chunks") => ("reasoning-delta", "texts", "text"),
            Some("tool-call-chunks") => ("tool-call-delta", "args", "argumentsDelta"),
            _ => return,
        };
        let joined: String = record
            .get(parts)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let mut chunk = json!({
            "type": kind,
            "index": record.get("index").cloned().unwrap_or(json!(0)),
        });
        for key in ["id", "name"] {
            if let Some(value) = record.get(key) {
                chunk[key] = value.clone();
            }
        }
        chunk[field] = joined.into();
        self.chunk(chunk, time);
    }

    fn chunk(&mut self, chunk: Value, time: f64) {
        if let Some(last) = self.entries.last_mut().filter(|last| last.live())
            && let Some(open) = last.event.data.get_mut("chunk")
            && merge(open, &chunk)
        {
            return;
        }
        let Some(attempt) = &self.attempt else {
            return;
        };
        let cursor = self
            .entries
            .iter()
            .rev()
            .find(|entry| !entry.live())
            .map_or(-1.0, |entry| entry.event.seq);
        self.live += 1;
        self.entries.push(Entry {
            event: SessionEvent::new(
                cursor + 1.0 - 1.0 / f64::from(self.live + 1),
                time,
                LIVE_CHUNK,
                json!({ "turn": attempt.turn, "step": attempt.step, "chunk": chunk }),
            ),
            surface: None,
        });
    }

    /// Replay the window through the trajectory definitions.
    pub(super) fn snapshot(&self) -> TrajectorySnapshot {
        let wire: Vec<SessionEventLikeEntry> = self
            .entries
            .iter()
            .map(|entry| {
                let event = SessionEventLike {
                    kind: entry.event.event_type.clone(),
                    seq: entry.event.seq,
                    time: entry.event.time as i64,
                    data: boundary_data(&entry.event),
                };
                if entry.live() {
                    SessionEventLikeEntry::transient(event)
                } else {
                    SessionEventLikeEntry::event(event)
                }
            })
            .collect();
        let mut index = ConversationLocationIndex::new();
        index.rebuild(&wire);
        let mut replay = Replay::default();
        for (entry, wire) in self.entries.iter().zip(&wire) {
            replay.accept(entry, location(index.location_of(wire.event_ref())));
        }
        TrajectorySnapshotBuilder::new().replace(&replay.nodes())
    }
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Append `next` to the delta `open` when both extend the same block.
fn merge(open: &mut Value, next: &Value) -> bool {
    let field = match open.get("type").and_then(Value::as_str) {
        Some("text-delta" | "reasoning-delta") => "text",
        Some("tool-call-delta") => "argumentsDelta",
        _ => return false,
    };
    if open.get("type") != next.get("type") || open.get("index") != next.get("index") {
        return false;
    }
    let Some(more) = next.get(field).and_then(Value::as_str) else {
        return false;
    };
    match open.get_mut(field) {
        Some(Value::String(text)) => {
            text.push_str(more);
            true
        }
        _ => false,
    }
}

/// The fields that place an event; the index copies what it is given.
fn boundary_data(event: &SessionEvent) -> Value {
    let mut data = serde_json::Map::new();
    for key in ["turn", "step", "callId", "reason"] {
        if let Some(value) = event.data.get(key) {
            data.insert(key.to_owned(), value.clone());
        }
    }
    Value::Object(data)
}

fn location(wire: WireLocation) -> ConversationLocation {
    let status = |status| match status {
        WireStatus::Open => LocationStatus::Open,
        WireStatus::Closed => LocationStatus::Closed,
        WireStatus::Unknown => LocationStatus::Unknown,
    };
    let boundary = |event: &Option<SessionEventLike>| {
        event.as_ref().map(|event| LocationBoundary {
            seq: event.seq,
            time: event.time as f64,
        })
    };
    let turn_of = |turn: &dsh_client_ui_conversation::units::u118b::TurnLocation| TurnLocation {
        turn: turn.turn as u32,
        end: boundary(&turn.end),
        status: status(turn.status),
    };
    match wire {
        WireLocation::Session => ConversationLocation::Session,
        WireLocation::Unresolved => ConversationLocation::Unresolved,
        WireLocation::Turn { turn } => ConversationLocation::Turn {
            turn: turn_of(&turn),
        },
        WireLocation::Step { turn, step } => ConversationLocation::Step {
            turn: turn_of(&turn),
            step: StepLocation {
                turn: step.turn as u32,
                step: step.step as u32,
                end: boundary(&step.end),
                status: status(step.status),
            },
        },
    }
}

/// Every context one definition assembled, in first-match order.
struct Contexts<S> {
    kind: &'static str,
    order: Vec<String>,
    by_id: HashMap<String, ConversationNodeContext<S>>,
}

impl<S> Contexts<S> {
    fn new(kind: &'static str) -> Self {
        Self {
            kind,
            order: Vec::new(),
            by_id: HashMap::new(),
        }
    }

    /// Feed one match to its context: a start event creates the state, and
    /// later updates change it.
    fn accept(
        &mut self,
        result: ConversationMatchResult,
        event: &SessionEvent,
        location: &ConversationLocation,
        start: impl FnOnce(&ConversationNodeContext<S>, &ConversationMatch) -> Option<S>,
        update: impl FnOnce(&ConversationNodeContext<S>, &ConversationMatch) -> S,
    ) {
        let context = self.by_id.entry(result.id.clone()).or_insert_with(|| {
            self.order.push(result.id.clone());
            ConversationNodeContext::new(self.kind, &result.id)
        });
        let found = ConversationMatch::new(event.clone(), result.role, location.clone());
        if result.role == ConversationMatchRole::Start && context.start.is_none() {
            context.start = Some(found.clone());
            context.state = start(context, &found);
        } else if context.state.is_some() {
            context.state = Some(update(context, &found));
        }
        context.matches.push(found);
    }

    fn build<'a>(
        &'a self,
        view: impl Fn(&ConversationNodeContext<S>) -> Option<TrajectoryConversationViewNode> + 'a,
    ) -> impl Iterator<Item = TrajectoryConversationViewNode> + 'a {
        self.order
            .iter()
            .filter_map(move |id| view(&self.by_id[id]))
    }
}

fn same_step(left: &ConversationLocation, right: &ConversationLocation) -> bool {
    use ConversationLocation::Step;
    matches!((left, right), (Step { turn: a, step: b }, Step { turn: c, step: d })
        if a.turn == c.turn && b.step == d.step)
}

/// The trajectory keeps prompt details as JSON.
fn to_json<T: serde::Serialize>(value: &Option<T>) -> Option<Value> {
    value.as_ref().and_then(|value| serde_json::to_value(value).ok())
}

struct Replay {
    messages: Contexts<MessageNode>,
    assistants: Contexts<AssistantState>,
    tools: Contexts<ToolState>,
    turn_ends: Contexts<TurnEndState>,
    compactions: HashMap<String, durable::CompactionState>,
    inbox: Option<InboxState>,
    system: Option<SystemPromptState>,
    /// The newest request header, whether logged or rebuilt after a prompt change.
    header: Option<TrajectoryRequestHeaderState>,
    /// `header` came from a prompt change that no logged request header followed yet.
    pending: bool,
    direct: Vec<TrajectoryConversationViewNode>,
}

impl Default for Replay {
    fn default() -> Self {
        Self {
            messages: Contexts::new(TrajectoryMessageDefinition::KIND),
            assistants: Contexts::new(TrajectoryAssistantDefinition::KIND),
            tools: Contexts::new(TrajectoryToolDefinition::KIND),
            turn_ends: Contexts::new(TrajectoryTurnEndDefinition::KIND),
            compactions: HashMap::new(),
            inbox: None,
            system: None,
            header: None,
            pending: false,
            direct: Vec::new(),
        }
    }
}

impl Replay {
    fn accept(&mut self, entry: &Entry, location: ConversationLocation) {
        let event = &entry.event;
        if let Some(result) = TrajectoryInboxDefinition::match_event_impl(event) {
            let found = ConversationMatch::new(event.clone(), result.role, location.clone());
            let context = ConversationNodeContext::new(TrajectoryInboxDefinition::KIND, &result.id);
            self.inbox = TrajectoryInboxDefinition
                .start(&context, &found, self.inbox.as_ref())
                .ok();
        }
        self.compaction(event);
        let replaces = entry.surface.as_ref().is_some_and(|op| op != "append");
        if let Some(result) = TrajectoryMessageDefinition::match_event_impl(event) {
            let inbox = self.inbox.as_ref();
            self.messages.accept(
                result,
                event,
                &location,
                |context, found| {
                    TrajectoryMessageDefinition
                        .start(context, found, inbox)
                        .ok()
                },
                |context, found| TrajectoryMessageDefinition.update(context, found),
            );
        }
        if let Some(result) = TrajectoryAssistantDefinition::match_event_impl(event) {
            self.assistants.accept(
                result,
                event,
                &location,
                |context, found| TrajectoryAssistantDefinition.start(context, found).ok(),
                |context, found| TrajectoryAssistantDefinition.update(context, found),
            );
        }
        if let Some(result) = TrajectoryToolDefinition::match_event_impl(event) {
            self.tools.accept(
                result,
                event,
                &location,
                |context, found| TrajectoryToolDefinition.start(context, found).ok(),
                |context, found| TrajectoryToolDefinition.update(context, found),
            );
        }
        if let Some(result) = TrajectoryTurnEndDefinition::match_event_impl(event) {
            self.turn_ends.accept(
                result,
                event,
                &location,
                |context, found| TrajectoryTurnEndDefinition.start(context, found).ok(),
                |context, found| TrajectoryTurnEndDefinition.update(context, found),
            );
        }
        if event.event_type == "system/message" || replaces {
            self.system_message(entry, &location);
        }
        if event.event_type == "request/header" {
            self.request_header(event, &location);
        }
        if event.event_type == "session/end-seed" {
            self.direct(
                "trajectory-session-end",
                event,
                &location,
                TrajectoryContribution::SessionEnd {
                    seq: event.seq,
                    time: event.time,
                },
            );
        }
    }

    /// Publish a contribution that one event settles on its own.
    fn direct(
        &mut self,
        kind: &str,
        event: &SessionEvent,
        location: &ConversationLocation,
        data: TrajectoryContribution,
    ) {
        let mut context = ConversationNodeContext::<()>::new(kind, &event.seq.to_string());
        context.start = Some(ConversationMatch::new(
            event.clone(),
            ConversationMatchRole::Start,
            location.clone(),
        ));
        self.direct.push(trajectory_node(&context, event.seq, data));
    }

    /// Collect the lifecycle of one compaction.
    fn compaction(&mut self, event: &SessionEvent) {
        if !event.event_type.starts_with("compaction/") && event.event_type != "user/message" {
            return;
        }
        let event = durable::TrajectoryEvent::new(
            event.event_type.clone(),
            event.seq as u64,
            event.time,
            event.data.clone(),
        );
        let Some((id, role)) = durable::trajectory_compaction_match(&event) else {
            return;
        };
        let found = durable::ConversationMatch {
            event,
            role,
            location: json!({ "kind": "unresolved" }),
        };
        match self.compactions.get(&id) {
            Some(state) => {
                let next = durable::trajectory_compaction_update(state, found);
                self.compactions.insert(id, next);
            }
            None => {
                if let Ok(state) = durable::trajectory_compaction_start(found) {
                    self.compactions.insert(id, state);
                }
            }
        }
    }

    /// `trajectory-system-message`: a changed prompt outside a request header
    /// starts a header of its own.
    fn system_message(&mut self, entry: &Entry, location: &ConversationLocation) {
        let event = &entry.event;
        let prior = self.system.take();
        let state = inspect_system_prompt(prior.as_ref(), &entry.wire());
        let prompt_of =
            |node: &dsh_client_ui_conversation::units::u117a::SystemPromptNode| SystemPromptNode {
                seq: node.seq as f64,
                time: node.time as f64,
                turn: node.turn,
                step: node.step,
                text: node.text.clone(),
                update: node.update,
                sections: to_json(&node.sections),
                message: to_json(&node.message),
            };
        let mut rebuilt = None;
        if state.uncertain {
            rebuilt = self
                .header
                .as_ref()
                .map(|header| (header, String::new(), None, None));
        } else if let Some(node) = &state.effective {
            let same = prior
                .as_ref()
                .and_then(|prior| prior.effective.as_ref())
                .is_some_and(|previous| {
                    previous.text == node.text && previous.sections == node.sections
                });
            let initial = state.introduced.as_ref().is_some_and(|node| !node.update);
            if !same && !initial {
                rebuilt = self.header.as_ref().map(|header| {
                    let change = RequestPromptChange {
                        seq: node.seq as f64,
                        time: node.time as f64,
                        kind: RequestPromptChangeKind::System,
                        previous: Some(Box::new(header.prompt.clone())),
                        rebuilt: node.rebuilt,
                        message: to_json(&node.message),
                    };
                    let sections = to_json(&node.sections);
                    (header, node.text.clone(), sections, Some(change))
                });
            }
        }
        if let Some((header, system, sections, change)) = rebuilt {
            let header = TrajectoryRequestHeaderState {
                seq: event.seq,
                time: event.time,
                prompt: ConversationPromptSnapshot {
                    system,
                    sections,
                    ..header.prompt.clone()
                },
                change,
                location: location.clone(),
            };
            self.header = Some(header.clone());
            self.pending = true;
            self.direct(
                "trajectory-system-message",
                event,
                location,
                TrajectoryContribution::RequestHeader { header },
            );
        } else if let Some(prompt) = state
            .introduced
            .as_ref()
            .filter(|prompt| !prompt.text.is_empty() || prompt.message.is_some())
            .filter(|_| entry.surface.as_ref().is_some_and(|op| op == "append"))
        {
            let prompt = prompt_of(prompt);
            self.direct(
                "trajectory-system-message",
                event,
                location,
                TrajectoryContribution::SystemPrompt { prompt },
            );
        }
        self.system = Some(state);
    }

    /// `trajectory-request-header` with the change `inspectRequestPrompt` finds.
    fn request_header(&mut self, event: &SessionEvent, location: &ConversationLocation) {
        let logged = event.data.get("header").unwrap_or(&Value::Null);
        let system = self
            .system
            .as_ref()
            .and_then(|state| state.effective.as_ref());
        let prompt = ConversationPromptSnapshot {
            config: logged.get("config").cloned().unwrap_or(Value::Null),
            system: system.map(|node| node.text.clone()).unwrap_or_default(),
            tools: logged
                .get("tools")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            sections: system.and_then(|node| to_json(&node.sections)),
        };
        let previous = self.header.as_ref().map(|header| &header.prompt);
        let system_changed = previous.is_some_and(|previous| previous.system != prompt.system)
            && system.is_none_or(|node| !node.update);
        let tools_changed = previous.is_some_and(|previous| previous.tools != prompt.tools);
        let kind = match previous {
            None => (event.data.get("reason").and_then(Value::as_str) == Some("initial"))
                .then_some(RequestPromptChangeKind::Initial),
            Some(_) => match (system_changed, tools_changed) {
                (true, true) => Some(RequestPromptChangeKind::SystemAndTools),
                (true, false) => Some(RequestPromptChangeKind::System),
                (false, true) => Some(RequestPromptChangeKind::Tools),
                (false, false) => None,
            },
        };
        let change = kind.map(|kind| {
            let (seq, time) = match system {
                Some(node) if previous.is_none() || system_changed => {
                    (node.seq as f64, node.time as f64)
                }
                _ => (event.seq, event.time),
            };
            RequestPromptChange {
                seq,
                time,
                kind,
                previous: previous.cloned().map(Box::new),
                rebuilt: (previous.is_none() || system_changed)
                    && system.is_some_and(|node| node.rebuilt),
                message: None,
            }
        });
        // A prompt update logged since the last request header. One step that
        // also changed the tools presents both against the state before it.
        let pending = self.header.as_ref().filter(|_| self.pending);
        let change = match (change, pending) {
            (None, Some(pending)) => pending.change.clone(),
            (Some(change), Some(pending))
                if change.kind == RequestPromptChangeKind::Tools
                    && same_step(&pending.location, location) =>
            {
                Some(match &pending.change {
                    Some(update) => RequestPromptChange {
                        kind: RequestPromptChangeKind::SystemAndTools,
                        ..update.clone()
                    },
                    None => change,
                })
            }
            (change, _) => change,
        };
        self.pending = false;
        let header = TrajectoryRequestHeaderState {
            seq: event.seq,
            time: event.time,
            prompt,
            change,
            location: location.clone(),
        };
        self.header = Some(header.clone());
        self.direct(
            "trajectory-request-header",
            event,
            location,
            TrajectoryContribution::RequestHeader { header },
        );
    }

    fn nodes(self) -> Vec<TrajectoryConversationViewNode> {
        let mut nodes = self.direct;
        nodes.extend(
            self.messages
                .build(|context| TrajectoryMessageDefinition.build_view_node(context)),
        );
        nodes.extend(
            self.assistants
                .build(|context| TrajectoryAssistantDefinition.build_view_node(context)),
        );
        nodes.extend(
            self.tools
                .build(|context| TrajectoryToolDefinition.build_view_node(context)),
        );
        nodes.extend(
            self.turn_ends
                .build(|context| TrajectoryTurnEndDefinition.build_view_node(context)),
        );
        for (id, state) in &self.compactions {
            if let Some(request) = durable::compaction_request_from_state(state) {
                let context = ConversationNodeContext::<()>::new("trajectory-compaction", id);
                nodes.push(trajectory_node(
                    &context,
                    request.start_seq as f64,
                    TrajectoryContribution::Compaction {
                        request: compaction_request(request),
                    },
                ));
            }
        }
        nodes
    }
}

fn compaction_request(
    request: dsh_client_ui_trajectory::units::u140b::contract::CompactionRequestView,
) -> CompactionRequestView {
    use dsh_client_ui_trajectory::units::u140b::contract::RequestStatus as Durable;
    CompactionRequestView {
        base: RequestViewBase {
            start_seq: request.start_seq as f64,
            started_at: request.started_at,
            completed_at: request.completed_at,
            status: match request.status {
                Durable::Running => RequestStatus::Running,
                Durable::Complete => RequestStatus::Complete,
                Durable::Error => RequestStatus::Error,
            },
            error: request.error,
            error_code: None,
            provider_metadata: request.provider_metadata.map(|metadata| {
                AssistantProviderMetadataView {
                    provider: text(&metadata, "provider"),
                    model: text(&metadata, "model"),
                }
            }),
            request_config: request.request_config,
            usage: request.usage,
            result_seq: request.result_seq.map(|seq| seq as f64),
        },
        turn: request.turn,
        step: request.step,
        replacement_seq: request.replacement_seq.map(|seq| seq as f64),
        summary: request.summary,
        raw_output: request.raw_output,
    }
}

fn usage(value: Option<&Value>) -> Option<TrajectoryUsage> {
    let value = value?;
    let read = |key| value.get(key).and_then(Value::as_f64);
    Some(TrajectoryUsage {
        input: read("inputTokens"),
        cache_read: read("cacheReadTokens"),
        cache_write: read("cacheWriteTokens"),
        output: read("outputTokens"),
        reasoning: read("reasoningTokens"),
    })
}

fn add(total: Option<TrajectoryUsage>, usage: Option<TrajectoryUsage>) -> Option<TrajectoryUsage> {
    let Some(usage) = usage else {
        return total;
    };
    let sum = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (None, None) => None,
        (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
    };
    let total = total.unwrap_or(TrajectoryUsage {
        input: None,
        cache_read: None,
        cache_write: None,
        output: None,
        reasoning: None,
    });
    Some(TrajectoryUsage {
        input: sum(total.input, usage.input),
        cache_read: sum(total.cache_read, usage.cache_read),
        cache_write: sum(total.cache_write, usage.cache_write),
        output: sum(total.output, usage.output),
        reasoning: sum(total.reasoning, usage.reasoning),
    })
}

/// `requestNumbers` of `TrajectoryView.tsx`: every provider request, numbered
/// in order, with its usage and the session's running total.
pub(super) fn request_numbers(
    snapshot: &TrajectorySnapshot,
    t: &Translator,
) -> Vec<TrajectoryRequestNumber> {
    let assistants: Vec<_> = snapshot
        .event_nodes
        .iter()
        .filter_map(|node| match node {
            ConversationNode::Assistant(node) if node.step > 0 => Some(node),
            _ => None,
        })
        .collect();
    let mut ordered: Vec<(f64, Option<&RequestView>, Option<_>)> = snapshot
        .requests
        .iter()
        .map(|request| {
            let node = match request {
                RequestView::Assistant(request) => assistants
                    .iter()
                    .rev()
                    .find(|node| (node.turn, node.step) == (request.turn, request.step))
                    .copied(),
                RequestView::Compaction(_) => None,
            };
            (request.start_seq(), Some(request), node)
        })
        .collect();
    for node in &assistants {
        let requested = snapshot.requests.iter().any(|request| {
            matches!(request, RequestView::Assistant(request)
                if (request.turn, request.step) == (node.turn, node.step))
        });
        if !requested {
            ordered.push((node.seq, None, Some(*node)));
        }
    }
    ordered.sort_by(|left, right| left.0.total_cmp(&right.0));
    let mut cumulative = None;
    let mut numbers = Vec::with_capacity(ordered.len());
    for (ix, (seq, request, node)) in ordered.into_iter().enumerate() {
        let number = ix as u32 + 1;
        let base = request.map(RequestView::base);
        let used = usage(
            base.and_then(|base| base.usage.as_ref())
                .or_else(|| node.and_then(|node| node.usage.as_ref())),
        );
        cumulative = add(cumulative, used);
        let state = |status| match status {
            RequestStatus::Running => RecordState::Running,
            RequestStatus::Complete => RecordState::Complete,
            RequestStatus::Error => RecordState::Error,
        };
        let mut entry = match request {
            Some(RequestView::Compaction(request)) => {
                let start = request.base.start_seq as u64;
                let group = t.t("group.compaction", &[("seq", &start.to_string())]);
                let mut entry =
                    TrajectoryRequestNumber::compaction(start, request.turn, group, number);
                entry.result_seq = (request.base.status != RequestStatus::Running).then_some(start);
                entry
            }
            request => {
                let assistant = match request {
                    Some(RequestView::Assistant(request)) => Some(request),
                    _ => None,
                };
                let Some((turn, step)) = assistant
                    .map(|request| (request.turn, request.step))
                    .or_else(|| node.map(|node| (node.turn, node.step)))
                else {
                    continue;
                };
                let group = t.t("group.step", &[("step", &step.to_string())]);
                let mut entry = TrajectoryRequestNumber::assistant(turn, step, group, number);
                entry.seq = Some(seq as u64);
                entry.result_seq = base
                    .and_then(|base| base.result_seq)
                    .or_else(|| node.map(|node| node.seq))
                    .map(|seq| seq as u64);
                entry.retry = assistant.and_then(|request| request.retry);
                entry.max_retries = assistant.and_then(|request| request.max_retries);
                entry.retry_delay_ms = assistant.and_then(|request| request.retry_delay_ms);
                entry
            }
        };
        entry.status = Some(match (base, node) {
            (Some(base), _) => state(base.status),
            (None, Some(node)) if node.interrupted => RecordState::Error,
            _ => RecordState::Complete,
        });
        entry.started_at = base.map(|base| base.started_at);
        entry.completed_at = match base {
            Some(base) => base.completed_at,
            None => node.map(|node| node.time),
        };
        entry.error = base.and_then(|base| base.error.clone());
        entry.error_code = base.and_then(|base| base.error_code.clone());
        let metadata = base
            .and_then(|base| base.provider_metadata.as_ref())
            .or_else(|| node.and_then(|node| node.provider_metadata.as_ref()));
        entry.provider = metadata.map(|metadata| metadata.provider.clone());
        entry.model = metadata.map(|metadata| metadata.model.clone());
        entry.request_config = base
            .and_then(|base| base.request_config.clone())
            .or_else(|| node.and_then(|node| node.request_config.clone()));
        entry.usage = used;
        entry.cumulative_usage = cumulative;
        numbers.push(entry);
    }
    numbers
}

#[cfg(test)]
#[test]
fn a_prompt_update_and_a_tool_change_in_one_step_share_a_record() {
    use serde_json::json;

    let system = |seq: u64, step: u32, text: &str, order: u32| {
        json!({"seq": seq, "time": seq, "type": "system/message", "surfaceOp": "append", "data": {
            "turn": 1, "step": step, "message": {"role": "system",
                "content": [{"type": "text", "text": text}],
                "source": {"kind": "system-prompt", "complete": true, "sections": [
                    {"name": "tools:sdk", "state": "active", "order": order, "contentIndex": 0}]}}}})
    };
    let header = |seq: u64, step: u32, reason: &str, tools: Value| {
        json!({"seq": seq, "time": seq, "type": "request/header", "data": {
            "turn": 1, "step": step, "reason": reason,
            "header": {"config": {"provider": "p", "model": "m"}, "tools": tools}}})
    };
    let read = json!({"name": "read", "description": "", "parameters": {}});
    let records: Vec<Value> = [
        json!({"seq": 1, "time": 1, "type": "turn/start", "data": {"turn": 1}}),
        system(2, 1, "old", 5000),
        header(3, 1, "initial", json!([])),
        system(4, 2, "new", 5000),
        header(5, 2, "tools", json!([read])),
    ]
    .into_iter()
    .map(|event| json!({"event": event}))
    .collect();
    let mut feed = Feed::default();
    assert!(feed.receive(&json!({"type": "snapshot", "records": records})));
    let mut replay = Replay::default();
    for entry in &feed.entries {
        let step = entry.event.data["step"].as_u64().unwrap_or(1) as u32;
        replay.accept(entry, ConversationLocation::open_step(1, step));
    }
    let last = replay.header.unwrap();
    let change = last.change.unwrap();
    assert_eq!(change.kind, RequestPromptChangeKind::SystemAndTools);
    assert_eq!(change.seq, 4.0);
    assert_eq!(change.previous.unwrap().system, "old");
    let message = change.message.unwrap();
    assert_eq!(message["changes"][0]["name"], "tools:sdk");
    assert_eq!(message["changes"][0]["change"], "updated");
    assert_eq!(last.prompt.sections.unwrap()[0]["text"], "new");
    assert_eq!(last.prompt.tools.len(), 1);
}

#[cfg(test)]
mod history_tests {
    use super::*;
    use dsh_client_ui_trajectory::units::u132a::TrajectoryLocale;
    use dsh_client_ui_trajectory::units::u132b::{TrajectoryLayoutInput, derive_trajectory_layout};

    fn log() -> Vec<Value> {
        let mut records = Vec::new();
        let mut record = |kind, data| {
            let seq = records.len();
            records.push(json!({"type": "event", "event": {
                "seq": seq, "time": 500 + seq * 30, "type": kind, "data": data, "surfaceOp": "append",
            }}));
        };
        for turn in 1..=3 {
            record("turn/start", json!({"turn": turn}));
            record("user/message", json!({"turn": turn, "message": {
                "id": format!("user-{turn}"), "role": "user", "source": {"kind": "human"},
                "content": [{"type": "text", "text": format!("Read fixture {turn}")}],
            }}));
            record("step/start", json!({"turn": turn, "step": 1}));
            if turn == 3 {
                break;
            }
            let call_id = format!("call-{turn}");
            record("assistant/message", json!({"turn": turn, "step": 1, "message": {
                "id": format!("assistant-{turn}"), "role": "assistant", "source": {"kind": "model"},
                "content": [{"type": "tool-call", "id": call_id, "name": "read", "arguments": "{}"}],
            }}));
            record("tool/result", json!({"turn": turn, "step": 1, "message": {
                "id": format!("result-{turn}"), "role": "tool", "source": {"kind": "tool", "callId": call_id},
                "content": [{"type": "text", "text": "fixture data"}],
            }}));
            record("step/end", json!({"turn": turn, "step": 1}));
            record("turn/end", json!({"turn": turn, "reason": {"kind": "completed"}}));
        }
        records
    }

    fn snapshot(records: &[Value], clipped: bool) -> Value {
        json!({"type": "snapshot", "cursor": records.last().unwrap()["event"]["seq"],
            "hasMore": clipped, "records": records,
            "assistantStream": {"activeAttempt": {"attemptId": "active", "turn": 3, "step": 1,
                "stream": [{"type": "text-chunks", "time": 1100, "index": 0, "texts": ["partial ", "text"]}]}},
        })
    }

    #[test]
    fn trajectory_older_pages_recover_the_whole_ledger_at_every_cut() {
        let records = log();
        let t = Translator::new(TrajectoryLocale::En);
        let layout = |feed: &Feed| {
            let view = feed.snapshot();
            (derive_trajectory_layout(&TrajectoryLayoutInput::from_snapshot(&view), &t), view.partial)
        };
        let mut whole = Feed::default();
        assert!(whole.receive(&snapshot(&records, false)));
        let expected = layout(&whole);
        assert!(!expected.0.is_empty() && expected.1.is_some());
        for cut in 1..records.len() {
            let mut feed = Feed::default();
            assert!(feed.receive(&snapshot(&records[cut..], true)));
            assert_eq!(feed.older_before(), Some(cut as u64));
            for first in (0..cut).rev() {
                assert!(feed.prepend(first as u64 + 1, &json!({
                    "records": records[first..=first], "hasMore": first > 0,
                })));
            }
            assert_eq!(feed.older_before(), None);
            assert_eq!(layout(&feed), expected, "at cut {cut}");
        }
    }

    #[test]
    fn trajectory_refresh_keeps_contiguous_rows_but_replaces_the_live_baseline() {
        let mut records = log();
        let mut feed = Feed::default();
        assert!(feed.receive(&snapshot(&records, false)));
        let chunk = |kind, fields: Value| json!({"type": "assistant-stream", "frame": {
            "type": kind, "attemptId": "active", "time": 1130, "chunk": fields,
        }});
        assert!(feed.receive(&chunk("chunk", json!({"type": "text-delta", "index": 0, "text": " discarded"}))));
        records[1]["event"]["data"]["message"]["content"][0]["text"] = "fresh overlapping row".into();
        assert!(feed.receive(&snapshot(&records[1..], true)));
        assert_eq!(feed.first_seq(), Some(0));
        assert_eq!(feed.older_before(), None);
        assert_eq!(feed.entries[1].event.data["message"]["content"][0]["text"], "fresh overlapping row");
        assert_eq!(feed.entries.last().unwrap().event.data["chunk"]["text"], "partial text");
        assert!(!feed.receive(records.last().unwrap()), "the snapshot already contains this record");

        let title = |seq| json!({"type": "event", "event": {
            "type": "session/title", "seq": seq, "time": 1200, "data": {"title": "Renamed while streaming"},
        }});
        assert!(feed.receive(&title(records.len())));
        assert!(feed.receive(&snapshot(&[title(records.len() + 1)], true)));
        let seqs: Vec<_> = feed.entries.iter().filter(|entry| !entry.live()).map(Entry::seq).collect();
        assert_eq!(seqs, (0..=records.len() as u64 + 1).collect::<Vec<_>>());
        assert_eq!(feed.entries.iter().filter(|entry| entry.live()).count(), 1);
    }

    #[test]
    fn trajectory_does_not_join_pages_across_a_gap_or_accept_a_stale_older_reply() {
        let records = log();
        let mut feed = Feed::default();
        assert!(feed.receive(&snapshot(&records[..3], false)));
        assert!(feed.gap_before(&records[7]));
        assert!(!feed.receive(&records[7]));
        assert!(feed.receive(&snapshot(&records[7..], true)));
        assert_eq!(feed.older_before(), Some(7));
        assert!(!feed.prepend(3, &json!({"records": records[..3]})));
        assert!(!feed.prepend(7, &json!({"records": records[3..6]})));
        assert!(feed.prepend(7, &json!({"records": records[3..7], "hasMore": true})));
        assert_eq!(feed.older_before(), Some(3));
    }
}
