//! Neutral transcript event folding and row projection.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::borrow::Borrow;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    #[serde(default)]
    pub agent_available: bool,
    pub session_id: String,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub blank: bool,
    #[serde(default)]
    pub parent_session_id: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub projections: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionWireEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    pub seq: i64,
    pub time: i64,
    #[serde(default)]
    pub data: Value,
    #[serde(default)]
    pub ignorable: Option<bool>,
}

impl Default for SessionWireEvent {
    fn default() -> Self {
        Self {
            event_type: String::new(),
            seq: 0,
            time: 0,
            data: Value::Null,
            ignorable: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionEventEntry {
    #[serde(rename = "type")]
    pub entry_type: String,
    pub event: SessionWireEvent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SessionFollowFrame {
    Snapshot {
        cursor: i64,
        records: Vec<SessionEventEntry>,
        #[serde(rename = "hasMore")]
        has_more: bool,
        #[serde(default)]
        projections: Value,
        #[serde(default, rename = "assistantStream")]
        assistant_stream: Option<Value>,
    },
    Event {
        event: SessionWireEvent,
    },
    #[serde(rename = "assistant-stream")]
    AssistantStream {
        frame: Value,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranscriptRowKind {
    User,
    Assistant,
    Reasoning,
    Process,
    Notice,
    Error,
    Approval,
    Question,
    PlanReview,
    Feedback,
}

/// Structured row content. `Raw` is user/model/tool data; every other variant
/// is product chrome that renderers must translate through typed dictionaries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranscriptRowContent {
    Raw(String),
    /// A person's message with its `image` and `file` content blocks.
    UserMessage { text: String, attachments: Vec<Value> },
    ToolRunning { name: String },
    ToolResult { text: Option<String> },
    ToolLifecycle { event: String },
    TurnStarted,
    TurnFinished,
    CommandRunning {
        id: Option<String>,
        name: String,
        args: Option<String>,
    },
    CommandFinished {
        id: Option<String>,
        text: Option<String>,
        error: bool,
    },
    AgentError {
        message: Option<String>,
        ends_turn: bool,
    },
    ToolCalling {
        name: String,
        /// Argument text received so far.
        arguments: String,
    },
    Group(Vec<TranscriptRowContent>),
}

impl TranscriptRowContent {
    /// Raw text when this content is exactly one data payload. Template and
    /// grouped content intentionally have no raw-text interpretation.
    pub fn raw_text(&self) -> Option<&str> {
        match self {
            Self::Raw(text) => Some(text),
            Self::UserMessage { text, .. } if !text.is_empty() => Some(text),
            _ => None,
        }
    }
}

/// Machine-readable row metadata. Renderers translate these variants through
/// the locale catalog rather than treating projection internals as copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranscriptRowDetail {
    ProcessSteps(usize),
    Streaming,
    /// Interactive-row context such as a call identifier, approval reason, or
    /// feedback note. Renderers present it as-is; it carries no chrome copy.
    Note(String),
}

/// Usage and elapsed-time metadata carried by the assistant row that ended a
/// model turn. Duration is filled when the matching `turn/end` event arrives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptTurnStats {
    pub turn: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub duration_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptRow {
    pub key: String,
    pub kind: TranscriptRowKind,
    pub content: TranscriptRowContent,
    pub detail: Option<TranscriptRowDetail>,
    pub stats: Option<TranscriptTurnStats>,
    pub seq: Option<i64>,
    /// Session-event time in Unix milliseconds; live stream rows have none.
    pub time: Option<i64>,
    pub streaming: bool,
    /// `message.id` of the durable assistant message a text row came from; read aloud addresses replies by it.
    pub message_id: Option<String>,
}

impl TranscriptRow {
    fn durable(
        kind: TranscriptRowKind,
        seq: i64,
        ordinal: usize,
        content: TranscriptRowContent,
    ) -> Self {
        Self {
            key: format!("seq:{seq}:{ordinal}"),
            kind,
            content,
            detail: None,
            stats: None,
            seq: Some(seq),
            time: None,
            streaming: false,
            message_id: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct LiveStreamBlock {
    kind: Option<TranscriptRowKind>,
    text: String,
    tool_name: Option<String>,
}

/// Explicit render-cache memory policy. The durable Session log remains
/// authoritative; this projection is a bounded view model rather than a second
/// unbounded copy of transcript or stream content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TranscriptMemoryBudget {
    pub max_rows: usize,
    pub max_bytes: usize,
    pub max_live_blocks: usize,
    pub max_live_block_bytes: usize,
}

pub const DEFAULT_TRANSCRIPT_MEMORY_BUDGET: TranscriptMemoryBudget = TranscriptMemoryBudget {
    max_rows: 2048,
    max_bytes: 4 * 1024 * 1024,
    max_live_blocks: 64,
    max_live_block_bytes: 256 * 1024,
};

impl Default for TranscriptMemoryBudget {
    fn default() -> Self {
        DEFAULT_TRANSCRIPT_MEMORY_BUDGET
    }
}

/// Deterministic accounting for the bounded transcript render cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TranscriptMemoryReport {
    pub rows: usize,
    pub bytes: usize,
    pub dropped_rows: usize,
    pub truncated_bytes: usize,
}

fn content_bytes(content: &TranscriptRowContent) -> usize {
    match content {
        TranscriptRowContent::Raw(text) => text.len(),
        TranscriptRowContent::UserMessage { text, .. } => text.len(),
        TranscriptRowContent::ToolRunning { name } => name.len(),
        TranscriptRowContent::ToolResult { text } => text.as_ref().map_or(0, String::len),
        TranscriptRowContent::ToolLifecycle { event } => event.len(),
        TranscriptRowContent::TurnStarted | TranscriptRowContent::TurnFinished => 0,
        TranscriptRowContent::CommandRunning { id, name, args } => {
            name.len() + id.as_ref().map_or(0, String::len) + args.as_ref().map_or(0, String::len)
        }
        TranscriptRowContent::CommandFinished { id, text, .. } => {
            id.as_ref().map_or(0, String::len) + text.as_ref().map_or(0, String::len)
        }
        TranscriptRowContent::AgentError { message, .. } => message.as_ref().map_or(0, String::len),
        TranscriptRowContent::ToolCalling { name, arguments } => name.len() + arguments.len(),
        TranscriptRowContent::Group(entries) => entries.iter().map(content_bytes).sum(),
    }
}

fn detail_bytes(detail: &TranscriptRowDetail) -> usize {
    match detail {
        TranscriptRowDetail::ProcessSteps(_) | TranscriptRowDetail::Streaming => 8,
        TranscriptRowDetail::Note(note) => note.len(),
    }
}

fn row_bytes(row: &TranscriptRow) -> usize {
    row.key.len()
        + content_bytes(&row.content)
        + row.detail.as_ref().map_or(0, detail_bytes)
        + row.stats.as_ref().map_or(0, |_| 40)
        + row.seq.map_or(0, |_| 8)
}

fn projection_bytes(rows: &[TranscriptRow]) -> usize {
    rows.iter().map(row_bytes).sum()
}

fn truncate_utf8_bytes(text: &str, max_bytes: usize) -> (String, usize) {
    if text.len() <= max_bytes {
        return (text.to_owned(), 0);
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_owned(), text.len() - end)
}

/// Last turn boundary removed from the front of the projected window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DroppedTurnBoundary {
    Start(i64),
    End,
}

/// Reconnect-safe transcript projection. A snapshot replaces durable state;
/// event sequence numbers are never appended twice. Cursorless assistant stream
/// rows are transient and vanish when their attempt commits or is abandoned.
#[derive(Clone, Debug)]
pub struct TranscriptProjection {
    pub rows: Vec<TranscriptRow>,
    pub budget: TranscriptMemoryBudget,
    seen_sequences: HashSet<i64>,
    turn_starts: BTreeMap<u64, i64>,
    turn_ends: BTreeMap<u64, i64>,
    live_attempt_id: Option<String>,
    live_blocks: BTreeMap<usize, LiveStreamBlock>,
    dropped_rows: usize,
    dropped_turn_boundary: Option<DroppedTurnBoundary>,
    truncated_bytes: usize,
}

impl Default for TranscriptProjection {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            budget: TranscriptMemoryBudget::default(),
            seen_sequences: HashSet::new(),
            turn_starts: BTreeMap::new(),
            turn_ends: BTreeMap::new(),
            live_attempt_id: None,
            live_blocks: BTreeMap::new(),
            dropped_rows: 0,
            dropped_turn_boundary: None,
            truncated_bytes: 0,
        }
    }
}

impl TranscriptProjection {
    pub fn apply_frame(&mut self, frame: SessionFollowFrame) {
        match frame {
            SessionFollowFrame::Snapshot {
                records,
                assistant_stream,
                ..
            } => {
                self.replace_events(records.iter().map(|record| &record.event));
                if let Some(stream) = assistant_stream {
                    self.apply_assistant_baseline(&stream);
                }
            }
            SessionFollowFrame::Event { event } => self.append_event(&event),
            SessionFollowFrame::AssistantStream { frame } => self.apply_assistant_frame(&frame),
        }
    }

    /// Replace the durable rows with `events`, ascending by sequence, and drop
    /// any live assistant stream; a follow snapshot does this before applying
    /// its assistant baseline.
    pub fn replace_events<'a>(&mut self, events: impl IntoIterator<Item = &'a SessionWireEvent>) {
        self.rows.clear();
        self.seen_sequences.clear();
        self.turn_starts.clear();
        self.turn_ends.clear();
        self.dropped_rows = 0;
        self.dropped_turn_boundary = None;
        self.live_attempt_id = None;
        self.live_blocks.clear();
        for event in events {
            self.append_event(event);
        }
    }

    pub fn append_event(&mut self, event: &SessionWireEvent) {
        if self.fold_event(event) {
            self.enforce_memory_budget();
        }
    }

    fn fold_event(&mut self, event: &SessionWireEvent) -> bool {
        if event.seq >= 0 && !self.seen_sequences.insert(event.seq) {
            return false;
        }
        if self.live_committed_by(event) {
            self.clear_live();
        }
        if event.event_type == "turn/start"
            && let Some(turn) = event.data.get("turn").and_then(Value::as_u64)
        {
            self.turn_starts.insert(turn, event.time);
        }
        if event.event_type == "turn/end" {
            self.complete_turn_stats(event);
        }
        let mut rows = project_event(event);
        for row in &mut rows {
            row.time = Some(event.time);
        }
        self.append_projected_rows(rows);
        true
    }

    /// Insert an older history page ahead of the projected window. `events`
    /// ascend by sequence and end before the window's first event; already
    /// projected sequences are skipped. The reader asked for the page, so the
    /// memory budget grows to hold it beside the default window.
    pub fn prepend_events(&mut self, events: impl IntoIterator<Item = impl Borrow<SessionWireEvent>>) {
        let mut older = Self::default();
        for event in events {
            let event = event.borrow();
            if event.seq >= 0 && self.seen_sequences.contains(&event.seq) {
                continue;
            }
            // The requested page will be kept in full. Count its bytes once after merging.
            older.fold_event(event);
        }
        // A turn that began in the older page and ended in the window gets
        // its duration once both ends are known.
        let mut rows = std::mem::take(&mut older.rows);
        rows.append(&mut self.rows);
        self.rows = rows;
        self.seen_sequences.extend(older.seen_sequences);
        self.turn_ends.extend(older.turn_ends);
        for (turn, start) in older.turn_starts {
            if self.turn_starts.insert(turn, start).is_none()
                && let Some(end) = self.turn_ends.get(&turn).copied()
            {
                self.set_turn_duration(turn, start, end);
            }
        }
        let default = TranscriptMemoryBudget::default();
        self.budget.max_rows = self.budget.max_rows.max(self.rows.len() + default.max_rows);
        self.budget.max_bytes =
            self.budget.max_bytes.max(projection_bytes(&self.rows) + default.max_bytes);
    }

    /// Whether the memory budget dropped rows from the start of the window.
    pub fn dropped(&self) -> bool {
        self.dropped_rows > 0
    }

    pub fn dropped_rows(&self) -> usize {
        self.dropped_rows
    }

    pub fn dropped_turn_boundary(&self) -> Option<DroppedTurnBoundary> {
        self.dropped_turn_boundary
    }

    /// Forget which events the rows the budget dropped came from, so
    /// [`Self::prepend_events`] can project them again.
    pub fn reopen_dropped(&mut self) {
        if std::mem::take(&mut self.dropped_rows) == 0 {
            return;
        }
        self.dropped_turn_boundary = None;
        match self.rows.iter().find_map(|row| row.seq) {
            Some(first) => self.seen_sequences.retain(|seq| *seq >= first),
            None => self.seen_sequences.clear(),
        }
    }

    fn complete_turn_stats(&mut self, event: &SessionWireEvent) {
        let Some(turn) = event.data.get("turn").and_then(Value::as_u64) else {
            return;
        };
        self.turn_ends.insert(turn, event.time);
        let Some(start) = self.turn_starts.get(&turn).copied() else {
            return;
        };
        self.set_turn_duration(turn, start, event.time);
    }

    fn set_turn_duration(&mut self, turn: u64, start: i64, end: i64) {
        let duration_ms = end
            .saturating_sub(start)
            .max(1000)
            .try_into()
            .unwrap_or(u64::MAX);
        for row in &mut self.rows {
            if let Some(stats) = &mut row.stats
                && stats.turn == turn
            {
                stats.duration_ms = Some(duration_ms);
            }
        }
    }

    /// Current deterministic render-cache accounting. `bytes` includes row keys,
    /// visible text/details, and fixed sequence metadata, not allocator overhead.
    pub fn memory_report(&self) -> TranscriptMemoryReport {
        TranscriptMemoryReport {
            rows: self.rows.len(),
            bytes: projection_bytes(&self.rows),
            dropped_rows: self.dropped_rows,
            truncated_bytes: self.truncated_bytes,
        }
    }

    /// Enforce the explicit render-cache ceiling. Oldest rows leave the view;
    /// replaying the authoritative Session log reconstructs the same bounded tail.
    pub fn enforce_memory_budget(&mut self) {
        let mut bytes = projection_bytes(&self.rows);
        let excess = self.rows.len().saturating_sub(self.budget.max_rows);
        if excess == 0 && bytes <= self.budget.max_bytes {
            return;
        }
        let block = (self.budget.max_rows / 8).clamp(1, 256);
        let minimum = excess.max(block).min(self.rows.len());
        let mut drop = 0;
        let mut last_seq = None;
        for row in &self.rows {
            // Replay deduplicates whole events, so never keep just the suffix
            // of an event whose projection spans several rows.
            if drop >= minimum && bytes <= self.budget.max_bytes
                && (last_seq.is_none() || last_seq != row.seq)
            {
                break;
            }
            match row.content {
                TranscriptRowContent::TurnStarted => {
                    self.dropped_turn_boundary = row.seq.map(DroppedTurnBoundary::Start);
                }
                TranscriptRowContent::TurnFinished | TranscriptRowContent::AgentError { ends_turn: true, .. } => {
                    self.dropped_turn_boundary = Some(DroppedTurnBoundary::End);
                }
                _ => {}
            }
            bytes -= row_bytes(row);
            drop += 1;
            last_seq = row.seq;
        }
        self.dropped_rows += drop;
        self.rows.drain(..drop);
    }

    /// Fold contiguous process rows into one activity group. Individual tool
    /// events remain independently keyed in the durable log; grouping is only
    /// a view concern and therefore does not disturb replay identity.
    fn append_projected_rows(&mut self, rows: Vec<TranscriptRow>) {
        for row in rows {
            if row.kind == TranscriptRowKind::Process
                && let Some(last) = self.rows.last_mut()
                && last.kind == TranscriptRowKind::Process
                && !last.streaming
            {
                let existing =
                    std::mem::replace(&mut last.content, TranscriptRowContent::Group(Vec::new()));
                last.content = match existing {
                    TranscriptRowContent::Group(mut entries) => {
                        entries.push(row.content);
                        TranscriptRowContent::Group(entries)
                    }
                    first => TranscriptRowContent::Group(vec![first, row.content]),
                };
                let count = match &last.detail {
                    Some(TranscriptRowDetail::ProcessSteps(count)) => *count,
                    _ => 1,
                } + 1;
                last.detail = Some(TranscriptRowDetail::ProcessSteps(count));
                continue;
            }
            self.rows.push(row);
        }
    }

    fn live_committed_by(&self, event: &SessionWireEvent) -> bool {
        self.live_attempt_id.is_some()
            && matches!(
                event.event_type.as_str(),
                "assistant/message" | "assistant/attempt"
            )
    }

    /// Replace only the transient assistant state after extending a durable page.
    pub fn replace_assistant_baseline(&mut self, baseline: Option<&Value>) {
        self.clear_live();
        if let Some(baseline) = baseline {
            self.apply_assistant_baseline(baseline);
        }
    }

    fn apply_assistant_baseline(&mut self, baseline: &Value) {
        let Some(active) = baseline.get("activeAttempt") else {
            return;
        };
        let attempt_id = active
            .get("attemptId")
            .and_then(Value::as_str)
            .unwrap_or("live")
            .to_owned();
        self.start_live_attempt(&attempt_id);
        if let Some(items) = active.get("stream").and_then(Value::as_array) {
            for item in items {
                for chunk in expand_compact_stream_record(item) {
                    self.apply_stream_chunk(&chunk);
                }
            }
        }
        self.sync_live_rows();
    }

    fn apply_assistant_frame(&mut self, frame: &Value) {
        match frame.get("type").and_then(Value::as_str) {
            Some("start") => {
                let id = frame
                    .get("attemptId")
                    .and_then(Value::as_str)
                    .unwrap_or("live");
                self.start_live_attempt(id);
            }
            Some("chunk") => {
                let id = frame
                    .get("attemptId")
                    .and_then(Value::as_str)
                    .unwrap_or("live");
                if self.live_attempt_id.as_deref() != Some(id) {
                    self.start_live_attempt(id);
                }
                let chunk = frame.get("chunk").unwrap_or(&Value::Null);
                self.apply_stream_chunk(chunk);
                if chunk.get("type").and_then(Value::as_str) != Some("text-delta")
                    || !self.extend_single_live_row(id)
                {
                    self.sync_live_rows();
                }
            }
            Some("end") => {
                let id = frame
                    .get("attemptId")
                    .and_then(Value::as_str)
                    .unwrap_or("live");
                if self.live_attempt_id.as_deref() == Some(id) {
                    self.clear_live();
                }
            }
            _ => {}
        }
    }

    fn start_live_attempt(&mut self, attempt_id: &str) {
        self.clear_live();
        self.live_attempt_id = Some(attempt_id.to_owned());
        self.live_blocks.clear();
    }

    fn clear_live(&mut self) {
        self.rows.retain(|row| !row.key.starts_with("live:"));
        self.live_attempt_id = None;
        self.live_blocks.clear();
    }

    fn push_live_text(
        block: &mut LiveStreamBlock,
        text: &str,
        budget: TranscriptMemoryBudget,
    ) -> usize {
        let remaining = budget.max_live_block_bytes.saturating_sub(block.text.len());
        let mut accepted = text.len().min(remaining);
        while !text.is_char_boundary(accepted) {
            accepted -= 1;
        }
        block.text.push_str(&text[..accepted]);
        text.len() - accepted
    }

    fn apply_stream_chunk(&mut self, chunk: &Value) {
        let index = chunk.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
        if !self.live_blocks.contains_key(&index)
            && self.live_blocks.len() >= self.budget.max_live_blocks
        {
            self.truncated_bytes += chunk.to_string().len();
            return;
        }
        let budget = self.budget;
        let mut truncated = 0usize;
        let block = self.live_blocks.entry(index).or_default();
        match chunk.get("type").and_then(Value::as_str) {
            Some("block-start") => {
                block.kind = Some(match chunk.get("blockType").and_then(Value::as_str) {
                    Some("reasoning") => TranscriptRowKind::Reasoning,
                    Some("tool-call") => TranscriptRowKind::Process,
                    _ => TranscriptRowKind::Assistant,
                });
            }
            Some("text-delta") => {
                block.kind.get_or_insert(TranscriptRowKind::Assistant);
                if let Some(text) = chunk.get("text").and_then(Value::as_str) {
                    truncated += Self::push_live_text(block, text, budget);
                }
            }
            Some("reasoning-delta") => {
                block.kind = Some(TranscriptRowKind::Reasoning);
                if let Some(text) = chunk.get("text").and_then(Value::as_str) {
                    truncated += Self::push_live_text(block, text, budget);
                }
            }
            Some("tool-call-delta") => {
                block.kind = Some(TranscriptRowKind::Process);
                if let Some(name) = chunk.get("name").and_then(Value::as_str) {
                    block.tool_name = Some(name.into());
                }
                block.tool_name.get_or_insert_with(|| "tool".into());
                if let Some(text) = chunk.get("argumentsDelta").and_then(Value::as_str) {
                    truncated += Self::push_live_text(block, text, budget);
                }
            }
            Some("block-end") => {
                let end_block = chunk.get("block").unwrap_or(&Value::Null);
                match end_block.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        block.kind = Some(TranscriptRowKind::Assistant);
                        let (text, dropped) = truncate_utf8_bytes(
                            end_block
                                .get("text")
                                .and_then(Value::as_str)
                                .unwrap_or_default(),
                            budget.max_live_block_bytes,
                        );
                        block.text = text;
                        truncated += dropped;
                    }
                    Some("reasoning") => {
                        block.kind = Some(TranscriptRowKind::Reasoning);
                        let (text, dropped) = truncate_utf8_bytes(
                            end_block
                                .get("text")
                                .and_then(Value::as_str)
                                .unwrap_or_default(),
                            budget.max_live_block_bytes,
                        );
                        block.text = text;
                        truncated += dropped;
                    }
                    Some("tool-call") => {
                        block.kind = Some(TranscriptRowKind::Process);
                        let arguments = match end_block.get("arguments") {
                            Some(Value::String(text)) => text.clone(),
                            Some(value) => value.to_string(),
                            None => std::mem::take(&mut block.text),
                        };
                        let (text, dropped) =
                            truncate_utf8_bytes(&arguments, budget.max_live_block_bytes);
                        block.tool_name = Some(
                            end_block
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("tool")
                                .into(),
                        );
                        block.text = text;
                        truncated += dropped;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        self.truncated_bytes += truncated;
    }

    // A single text block normally extends the final row. Rows and budgets are
    // public, so verify the old projection before reusing its buffer. Keep the
    // full rebuild for changed rows, empty content and multi-block streams.
    fn extend_single_live_row(&mut self, id: &str) -> bool {
        if self.live_blocks.len() != 1 {
            return false;
        }
        let Some((index, block)) = self.live_blocks.first_key_value() else {
            return false;
        };
        let Some((row, history)) = self.rows.split_last_mut() else {
            return false;
        };
        if !row.streaming
            || row.kind != TranscriptRowKind::Assistant
            || block.kind != Some(TranscriptRowKind::Assistant)
            || row.seq.is_some()
            || row.time.is_some()
            || row.stats.is_some()
            || row.detail != Some(TranscriptRowDetail::Streaming)
            || row.key != format!("live:{id}:{index}")
            || history.iter().any(|older| older.key.starts_with("live:"))
            || block.text.trim_start().is_empty()
        {
            return false;
        }
        let TranscriptRowContent::Raw(text) = &mut row.content else {
            return false;
        };
        let Some(suffix) = block.text.strip_prefix(text.as_str()) else {
            return false;
        };
        text.push_str(suffix);
        self.enforce_memory_budget();
        true
    }

    fn sync_live_rows(&mut self) {
        let Some(attempt_id) = self.live_attempt_id.clone() else {
            return;
        };
        self.rows.retain(|row| !row.key.starts_with("live:"));
        for (index, block) in &self.live_blocks {
            if block.text.trim().is_empty() && block.tool_name.is_none() {
                continue;
            }
            let kind = block.kind.clone().unwrap_or(TranscriptRowKind::Assistant);
            let content = if kind == TranscriptRowKind::Process {
                TranscriptRowContent::ToolCalling {
                    name: block.tool_name.clone().unwrap_or_else(|| "tool".into()),
                    arguments: block.text.clone(),
                }
            } else {
                TranscriptRowContent::Raw(block.text.clone())
            };
            self.rows.push(TranscriptRow {
                key: format!("live:{attempt_id}:{index}"),
                kind,
                content,
                detail: Some(TranscriptRowDetail::Streaming),
                stats: None,
                seq: None,
                time: None,
                streaming: true,
                message_id: None,
            });
        }
        self.enforce_memory_budget();
    }
}

fn expand_compact_stream_record(record: &Value) -> Vec<Value> {
    match record.get("type").and_then(Value::as_str) {
        Some("chunk") => record.get("chunk").cloned().into_iter().collect::<Vec<_>>(),
        Some("text-chunks") | Some("reasoning-chunks") => {
            let delta_type = if record.get("type").and_then(Value::as_str) == Some("text-chunks") {
                "text-delta"
            } else {
                "reasoning-delta"
            };
            let index = record.get("index").cloned().unwrap_or(json!(0));
            record
                .get("texts")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|text| json!({"type":delta_type,"index":index,"text":text}))
                .collect()
        }
        Some("tool-call-chunks") => {
            let index = record.get("index").cloned().unwrap_or(json!(0));
            let id = record.get("id").cloned().unwrap_or(Value::Null);
            let name = record.get("name").cloned();
            record
                .get("args")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|arguments| {
                    let mut chunk = json!({
                        "type":"tool-call-delta",
                        "index":index,
                        "id":id,
                        "argumentsDelta":arguments,
                    });
                    if let Some(name) = &name {
                        chunk["name"] = name.clone();
                    }
                    chunk
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

fn object_arguments(data: &Value) -> Option<Value> {
    if let Some(raw) = data.get("arguments").and_then(Value::as_str) {
        return serde_json::from_str(raw).ok();
    }
    data.get("arguments").cloned().filter(Value::is_object)
}

fn question_title(arguments: &Value) -> Option<String> {
    if let Some(question) = arguments.get("question").and_then(Value::as_str) {
        return Some(question.to_owned());
    }
    arguments
        .get("questions")
        .and_then(Value::as_array)?
        .first()?
        .get("question")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn plan_title(markdown: &str) -> Option<String> {
    let text = markdown.trim().strip_prefix('#')?;
    if !text.starts_with(char::is_whitespace) {
        return None;
    }
    let title = text.trim_start().split(['\r', '\n']).next()?.trim();
    (!title.is_empty()).then(|| title.to_owned())
}

fn call_detail(data: &Value) -> Option<String> {
    data.get("callId")
        .or_else(|| data.get("subCallId"))
        .and_then(Value::as_str)
        .map(|id| format!("call {id}"))
}

fn interactive_row(
    kind: TranscriptRowKind,
    seq: i64,
    text: String,
    detail: Option<String>,
) -> Vec<TranscriptRow> {
    let mut row = TranscriptRow::durable(
        kind,
        seq,
        0,
        TranscriptRowContent::Raw(truncate(&text, 400)),
    );
    row.detail = detail.map(|detail| TranscriptRowDetail::Note(truncate(&detail, 400)));
    vec![row]
}

/// Project the interactive card identities carried by tool-call events. The
/// generic Tool row remains the fallback for unrelated or malformed calls.
fn project_interactive_tool_call(event: &SessionWireEvent) -> Option<Vec<TranscriptRow>> {
    if !matches!(
        event.event_type.as_str(),
        "tool/call" | "tool/ptc-dispatch-start" | "tool/ptc-dispatch"
    ) {
        return None;
    }
    let data = &event.data;
    let name = data.get("name")?.as_str()?;
    let arguments = object_arguments(data).unwrap_or(Value::Null);
    match name {
        "ask_user_question" | "request_user_input" => Some(interactive_row(
            TranscriptRowKind::Question,
            event.seq,
            question_title(&arguments).unwrap_or_else(|| "Question".into()),
            call_detail(data),
        )),
        "exit_plan_mode" => {
            let markdown = arguments.get("plan").and_then(Value::as_str)?;
            Some(interactive_row(
                TranscriptRowKind::PlanReview,
                event.seq,
                plan_title(markdown).unwrap_or_else(|| "Plan review".into()),
                call_detail(data),
            ))
        }
        _ => None,
    }
}

fn project_approval_request(event: &SessionWireEvent) -> Vec<TranscriptRow> {
    let data = &event.data;
    let request = data.get("request").unwrap_or(data);
    let tool = request
        .get("toolName")
        .and_then(Value::as_str)
        .unwrap_or("tool");
    let reason = request
        .get("displayReason")
        .and_then(|value| {
            value
                .as_str()
                .or_else(|| value.get("en").and_then(Value::as_str))
        })
        .or_else(|| request.get("reason").and_then(Value::as_str))
        .map(str::to_owned);
    interactive_row(
        TranscriptRowKind::Approval,
        event.seq,
        format!("Approval required: {tool}"),
        reason.or_else(|| call_detail(request)),
    )
}

fn project_feedback_event(event: &SessionWireEvent) -> Vec<TranscriptRow> {
    let data = &event.data;
    match event.event_type.as_str() {
        "feedback/message-put" => {
            let item = data.get("item").unwrap_or(&Value::Null);
            let rating = item
                .get("rating")
                .and_then(Value::as_str)
                .unwrap_or("recorded");
            let note = item.get("note").and_then(Value::as_str);
            interactive_row(
                TranscriptRowKind::Feedback,
                event.seq,
                format!("Feedback recorded: {rating}"),
                note.map(str::to_owned),
            )
        }
        "feedback/message-delete" => interactive_row(
            TranscriptRowKind::Feedback,
            event.seq,
            "Feedback removed".into(),
            data.get("messageId")
                .and_then(Value::as_str)
                .map(|id| format!("message {id}")),
        ),
        _ => Vec::new(),
    }
}

/// Project one durable event to display rows. Content stays text-only here;
/// adapters must never interpolate raw HTML.
pub fn project_event(event: &SessionWireEvent) -> Vec<TranscriptRow> {
    let data = &event.data;
    match event.event_type.as_str() {
        "user/message" => {
            let source_kind = data.pointer("/source/kind").and_then(Value::as_str);
            let row_kind = match source_kind {
                Some("user") => TranscriptRowKind::User,
                Some("user-question-reply") => TranscriptRowKind::Question,
                _ => return Vec::new(),
            };
            message_content(data.get("content"))
                .map(|content| {
                    vec![TranscriptRow::durable(
                        row_kind,
                        event.seq,
                        0,
                        TranscriptRowContent::UserMessage {
                            text: content.text,
                            attachments: content.files,
                        },
                    )]
                })
                .unwrap_or_default()
        }
        "assistant/message" => project_assistant_message(event),
        "approval/request" | "approval/requested" => project_approval_request(event),
        "feedback/message-put" | "feedback/message-delete" => project_feedback_event(event),
        "tool/call" | "tool/ptc-dispatch-start" | "tool/ptc-dispatch"
            if project_interactive_tool_call(event).is_some() =>
        {
            project_interactive_tool_call(event).unwrap_or_default()
        }
        "tool/call" => {
            let name = data.get("name").and_then(Value::as_str).unwrap_or("tool");
            vec![TranscriptRow::durable(
                TranscriptRowKind::Process,
                event.seq,
                0,
                TranscriptRowContent::ToolRunning { name: name.into() },
            )]
        }
        "tool/result" => {
            let is_error = data
                .get("isError")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let text = content_plain_text(data.get("content")).map(|text| truncate(&text, 400));
            vec![TranscriptRow::durable(
                if is_error {
                    TranscriptRowKind::Error
                } else {
                    TranscriptRowKind::Process
                },
                event.seq,
                0,
                TranscriptRowContent::ToolResult { text },
            )]
        }
        kind if kind.starts_with("tool/") => {
            let label = kind.strip_prefix("tool/").unwrap_or(kind).replace('-', " ");
            vec![TranscriptRow::durable(
                TranscriptRowKind::Process,
                event.seq,
                0,
                TranscriptRowContent::ToolLifecycle { event: label },
            )]
        }
        "turn/start" => vec![TranscriptRow::durable(
            TranscriptRowKind::Notice,
            event.seq,
            0,
            TranscriptRowContent::TurnStarted,
        )],
        "turn/end" => {
            if data.pointer("/reason/kind").and_then(Value::as_str) == Some("error") {
                let mut row = TranscriptRow::durable(
                    TranscriptRowKind::Error,
                    event.seq,
                    0,
                    TranscriptRowContent::AgentError {
                        ends_turn: true,
                        message: Some(
                            data.pointer("/reason/error/message")
                                .and_then(Value::as_str)
                                .unwrap_or("Turn failed")
                                .to_owned(),
                        ),
                    },
                );
                row.detail = data
                    .pointer("/reason/error/code")
                    .and_then(Value::as_str)
                    .map(|code| TranscriptRowDetail::Note(code.to_owned()));
                vec![row]
            } else {
                vec![TranscriptRow::durable(
                    TranscriptRowKind::Notice,
                    event.seq,
                    0,
                    TranscriptRowContent::TurnFinished,
                )]
            }
        }
        "command/run" => vec![TranscriptRow::durable(
            TranscriptRowKind::Notice,
            event.seq,
            0,
            TranscriptRowContent::CommandRunning {
                id: data
                    .get("commandId")
                    .and_then(Value::as_str)
                    .map(Into::into),
                name: data
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("command")
                    .into(),
                args: data.get("args").and_then(Value::as_str).map(Into::into),
            },
        )],
        "command/done" => vec![TranscriptRow::durable(
            TranscriptRowKind::Notice,
            event.seq,
            0,
            TranscriptRowContent::CommandFinished {
                id: data
                    .get("commandId")
                    .and_then(Value::as_str)
                    .map(Into::into),
                text: data.get("text").and_then(Value::as_str).map(Into::into),
                error: data.get("kind").and_then(Value::as_str) == Some("error"),
            },
        )],
        "session/error" | "agent/error" => vec![TranscriptRow::durable(
            TranscriptRowKind::Error,
            event.seq,
            0,
            TranscriptRowContent::AgentError {
                ends_turn: false,
                message: data.get("message").and_then(Value::as_str).map(Into::into),
            },
        )],
        _ => Vec::new(),
    }
}

fn assistant_turn_stats(data: &Value) -> Option<TranscriptTurnStats> {
    let usage = data.get("usage")?;
    Some(TranscriptTurnStats {
        turn: data.get("turn").and_then(Value::as_u64).unwrap_or(1),
        input_tokens: usage
            .get("inputTokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        output_tokens: usage
            .get("outputTokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        total_tokens: usage
            .get("totalTokens")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        duration_ms: None,
    })
}

fn project_assistant_message(event: &SessionWireEvent) -> Vec<TranscriptRow> {
    let mut rows = Vec::new();
    let blocks = event
        .data
        .pointer("/message/content")
        .and_then(Value::as_array);
    let Some(blocks) = blocks else { return rows };
    let mut turn_stats = assistant_turn_stats(&event.data);
    for (ordinal, block) in blocks.iter().enumerate() {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                let mut row = TranscriptRow::durable(
                    TranscriptRowKind::Assistant,
                    event.seq,
                    ordinal,
                    TranscriptRowContent::Raw(
                        block
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .into(),
                    ),
                );
                if row.stats.is_none() {
                    row.stats = turn_stats.take();
                }
                row.message_id = event.data.pointer("/message/id").and_then(Value::as_str).map(str::to_owned);
                rows.push(row);
            }
            Some("reasoning") => rows.push(TranscriptRow::durable(
                TranscriptRowKind::Reasoning,
                event.seq,
                ordinal,
                TranscriptRowContent::Raw(
                    block
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .into(),
                ),
            )),
            Some("tool-call") => rows.push(TranscriptRow::durable(
                TranscriptRowKind::Process,
                event.seq,
                ordinal,
                TranscriptRowContent::ToolCalling {
                    name: block
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("tool")
                        .into(),
                    arguments: String::new(),
                },
            )),
            _ => {}
        }
    }
    rows
}

struct MessageContent {
    text: String,
    files: Vec<Value>,
}

fn content_parts(content: Option<&Value>) -> Option<(String, Vec<Value>)> {
    let items = content?.as_array()?;
    let mut text = String::new();
    let mut files = Vec::new();
    for item in items {
        match item.get("type").and_then(Value::as_str) {
            Some("text") => {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(item.get("text").and_then(Value::as_str).unwrap_or_default());
            }
            Some("image") | Some("file") => files.push(item.clone()),
            _ => {}
        }
    }
    (!text.trim().is_empty() || !files.is_empty()).then_some((text, files))
}

fn message_content(content: Option<&Value>) -> Option<MessageContent> {
    content_parts(content).map(|(text, files)| MessageContent { text, files })
}

fn content_plain_text(content: Option<&Value>) -> Option<String> {
    content_parts(content).and_then(|(text, _)| (!text.trim().is_empty()).then_some(text))
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.into();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn command_run_and_done_keep_separate_rows_for_disclosure() {
        let mut projection = TranscriptProjection::default();
        for (seq, event_type, data) in [
            (1, "command/run", json!({"commandId":"cmd","name":"goal","args":" Add a regression test"})),
            (2, "command/done", json!({"commandId":"cmd","kind":"success","text":"Goal created\nStatus: active"})),
        ] {
            projection.apply_frame(SessionFollowFrame::Event {
                event: SessionWireEvent {
                    event_type: event_type.into(), seq, time: 0, data, ignorable: None,
                },
            });
        }
        assert_eq!(projection.rows.len(), 2);
        assert!(matches!(&projection.rows[0].content, TranscriptRowContent::CommandRunning {
            id: Some(id), name, args: Some(args),
        } if id == "cmd" && name == "goal" && args == " Add a regression test"));
        assert!(matches!(&projection.rows[1].content, TranscriptRowContent::CommandFinished {
            id: Some(id), text: Some(text), error: false,
        } if id == "cmd" && text == "Goal created\nStatus: active"));
    }

    use super::*;
    use serde_json::json;

    #[test]
    fn live_text_extension_matches_a_rebuild_after_each_chunk() {
        let mut p = TranscriptProjection::default();
        p.budget.max_live_block_bytes = 11;
        let mut oracle = p.clone();
        oracle.start_live_attempt("x");
        for (i, chunk) in [
            json!({"type":"text-delta","text":" "}),
            json!({"type":"text-delta","text":"abc"}),
            json!({"type":"text-delta","text":"東京"}),
            json!({"type":"text-delta","text":"🌙"}),
            json!({"type":"text-delta","text":"!"}),
            json!({"type":"text-delta","text":"too long"}),
            json!({"type":"reasoning-delta","index":1,"text":"thought"}),
            json!({"type":"text-delta","index":0,"text":"another"}),
            json!({"type":"block-start","index":2,"blockType":"tool-call"}),
            json!({"type":"text-delta","index":2,"text":"argument"}),
        ].into_iter().enumerate() {
            if i == 4 {
                p.rows[0].content = TranscriptRowContent::Raw("stale".into());
            }
            if i == 5 {
                p.budget.max_bytes = 4;
                oracle.budget = p.budget;
            }
            if i == 6 {
                p.budget.max_bytes = 1024;
                oracle.budget = p.budget;
            }
            oracle.apply_stream_chunk(&chunk);
            oracle.sync_live_rows();
            p.apply_assistant_frame(&json!({"type":"chunk","attemptId":"x","chunk":chunk}));
            assert_eq!(p.rows, oracle.rows, "chunk {i}");
            assert_eq!(p.memory_report(), oracle.memory_report(), "chunk {i}");
        }
        p.apply_assistant_frame(&json!({"type":"end","attemptId":"x"}));
        assert!(p.rows.is_empty());
    }

    #[test]
    fn follow_frame_accepts_central_assistant_stream_wire_tag() {
        let frame: SessionFollowFrame = serde_json::from_value(json!({
            "type": "assistant-stream",
            "frame": {"type":"chunk","index":0}
        }))
        .expect("central assistant-stream frame");
        assert!(matches!(frame, SessionFollowFrame::AssistantStream { .. }));
        assert_eq!(
            serde_json::to_value(SessionFollowFrame::AssistantStream { frame: json!({}) }).unwrap()
                ["type"],
            json!("assistant-stream")
        );
    }

    #[test]
    fn duplicate_sequences_are_not_duplicated() {
        let event = SessionWireEvent {
            event_type: "user/message".into(),
            seq: 1,
            time: 0,
            data: json!({"content":[{"type":"text","text":"hello"}],"source":{"kind":"user"}}),
            ignorable: None,
        };
        let mut projection = TranscriptProjection::default();
        projection.append_event(&event);
        projection.append_event(&event);
        assert_eq!(projection.rows.len(), 1);
    }

    #[test]
    fn failed_turn_end_projects_visible_error() {
        let rows = project_event(&SessionWireEvent {
            event_type: "turn/end".into(),
            seq: 9,
            time: 0,
            data: json!({"turn":1,"reason":{"kind":"error","error":{"code":"PROVIDER_AUTH","message":"provider credential rejected","status":401}}}),
            ignorable: None,
        });
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, TranscriptRowKind::Error);
        assert_eq!(
            rows[0].content,
            TranscriptRowContent::AgentError {
                ends_turn: true,
                message: Some("provider credential rejected".into())
            }
        );
        assert_eq!(
            rows[0].detail,
            Some(TranscriptRowDetail::Note("PROVIDER_AUTH".into()))
        );
    }

    #[test]
    fn snapshot_replaces_reconnect_rows() {
        let event = SessionWireEvent {
            event_type: "user/message".into(),
            seq: 2,
            time: 0,
            data: json!({"content":[{"type":"text","text":"new"}],"source":{"kind":"user"}}),
            ignorable: None,
        };
        let mut projection = TranscriptProjection::default();
        projection.apply_frame(SessionFollowFrame::Snapshot {
            cursor: 2,
            records: vec![SessionEventEntry {
                entry_type: "event".into(),
                event,
            }],
            has_more: false,
            projections: Value::Null,
            assistant_stream: None,
        });
        assert_eq!(projection.rows.len(), 1);
        assert_eq!(projection.rows[0].content.raw_text(), Some("new"));
    }

    #[test]
    fn a_saved_reply_row_carries_its_message_id() {
        let mut projection = TranscriptProjection::default();
        projection.append_event(&SessionWireEvent {
            event_type: "assistant/message".into(),
            seq: 2,
            time: 2_500,
            data: json!({
                "turn": 1,
                "step": 1,
                "message": {"id": "reply-1", "content": [{"type": "text", "text": "answer"}]}
            }),
            ignorable: None,
        });
        let row = &projection.rows[0];
        assert_eq!(row.message_id.as_deref(), Some("reply-1"));
        assert!(!row.streaming);
        assert_eq!(row.seq, Some(2));
    }

    #[test]
    fn assistant_usage_stats_complete_at_turn_end() {
        let mut projection = TranscriptProjection::default();
        for (event_type, seq, time, data) in [
            ("turn/start", 1, 1_000, json!({"turn":1})),
            (
                "assistant/message",
                2,
                2_500,
                json!({
                    "turn":1,
                    "step":1,
                    "message":{"content":[{"type":"text","text":"answer"}]},
                    "usage":{"inputTokens":3,"outputTokens":5,"totalTokens":8}
                }),
            ),
            ("turn/end", 3, 4_500, json!({"turn":1})),
        ] {
            projection.append_event(&SessionWireEvent {
                event_type: event_type.into(),
                seq,
                time,
                data,
                ignorable: None,
            });
        }
        let stats = projection
            .rows
            .iter()
            .find_map(|row| row.stats.as_ref())
            .expect("assistant usage stats");
        assert_eq!(stats.input_tokens, 3);
        assert_eq!(stats.output_tokens, 5);
        assert_eq!(stats.total_tokens, 8);
        assert_eq!(stats.duration_ms, Some(3_500));
    }

    #[test]
    fn prepended_history_precedes_the_window_and_completes_its_turn() {
        let wire = |event_type: &str, seq, time, data| SessionWireEvent {
            event_type: event_type.into(),
            seq,
            time,
            data,
            ignorable: None,
        };
        let reply = |seq, text: &str| {
            wire(
                "assistant/message",
                seq,
                2_500,
                json!({
                    "turn": 1,
                    "step": 1,
                    "message": {"content": [{"type": "text", "text": text}]},
                    "usage": {"inputTokens": 1, "outputTokens": 1, "totalTokens": 2}
                }),
            )
        };
        let mut projection = TranscriptProjection::default();
        projection.append_event(&reply(3, "window"));
        projection.append_event(&wire("turn/end", 4, 4_500, json!({"turn": 1})));
        assert_eq!(projection.rows[0].stats.as_ref().unwrap().duration_ms, None);

        projection.prepend_events(&[
            wire("turn/start", 1, 1_000, json!({"turn": 1})),
            reply(2, "older"),
            // Already projected: skipped rather than duplicated.
            reply(3, "window"),
        ]);
        let texts: Vec<_> = projection
            .rows
            .iter()
            .filter_map(|row| match &row.content {
                TranscriptRowContent::Raw(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["older", "window"]);
        let window = projection
            .rows
            .iter()
            .rfind(|row| row.stats.is_some())
            .and_then(|row| row.stats.as_ref())
            .unwrap();
        assert_eq!(window.duration_ms, Some(3_500));
    }

    #[test]
    fn older_history_stays_beyond_the_default_budget() {
        let reply = |seq: i64| SessionWireEvent {
            event_type: "assistant/message".into(),
            seq,
            time: 0,
            data: json!({"turn": 1, "step": 1, "message": {"content": [{"type": "text", "text": format!("reply {seq}")}]}}),
            ignorable: None,
        };
        let mut projection = TranscriptProjection::default();
        projection.budget.max_rows = 3;
        for seq in 10..15 {
            projection.append_event(&reply(seq));
        }
        assert!(projection.dropped());
        projection.reopen_dropped();
        let events: Vec<_> = (5..15).map(reply).collect();
        projection.prepend_events(&events);
        let seqs: Vec<_> = projection.rows.iter().filter_map(|row| row.seq).collect();
        assert_eq!(seqs, (5..15).collect::<Vec<i64>>());
        projection.append_event(&reply(15));
        assert_eq!(projection.rows.first().and_then(|row| row.seq), Some(5));
    }

    #[test]
    fn a_long_requested_page_is_kept_in_full_beside_the_live_tail() {
        let reply = |seq| SessionWireEvent {
            event_type: "assistant/message".into(),
            seq,
            data: json!({"turn": 1, "step": seq, "message": {
                "content": [{"type": "text", "text": format!("reply {seq}")}]
            }}),
            ..Default::default()
        };
        let mut projection = TranscriptProjection::default();
        projection.budget.max_rows = 2;
        projection.append_event(&reply(5_001));
        projection.prepend_events((1..=5_001).map(reply));
        projection.append_event(&reply(5_002));
        assert!(projection.rows.iter().filter_map(|row| row.seq).eq(1..=5_002));
        assert!(!projection.dropped());
    }

    #[test]
    fn contiguous_process_rows_are_grouped() {
        let mut projection = TranscriptProjection::default();
        for (seq, name) in [(1, "read"), (2, "write")] {
            projection.append_event(&SessionWireEvent {
                event_type: "tool/call".into(),
                seq,
                time: 0,
                data: json!({"name":name}),
                ignorable: None,
            });
        }
        assert_eq!(projection.rows.len(), 1);
        assert_eq!(
            projection.rows[0].detail,
            Some(TranscriptRowDetail::ProcessSteps(2))
        );
        let TranscriptRowContent::Group(entries) = &projection.rows[0].content else {
            panic!("contiguous process rows must group");
        };
        assert_eq!(
            entries,
            &[
                TranscriptRowContent::ToolRunning {
                    name: "read".into()
                },
                TranscriptRowContent::ToolRunning {
                    name: "write".into()
                },
            ]
        );
    }

    #[test]
    fn live_tool_call_rows_are_structured_instead_of_english_copy() {
        let mut projection = TranscriptProjection::default();
        projection.apply_frame(SessionFollowFrame::AssistantStream {
            frame: json!({"type":"start","attemptId":"a1","revision":1,"startedAfterSeq":0,"turn":1,"step":1}),
        });
        projection.apply_frame(SessionFollowFrame::AssistantStream {
            frame: json!({"type":"chunk","attemptId":"a1","revision":1,"index":0,"time":1,"chunk":{"type":"tool-call-delta","index":0,"name":"read","argumentsDelta":"{\"file_path\""}}),
        });
        projection.apply_frame(SessionFollowFrame::AssistantStream {
            frame: json!({"type":"chunk","attemptId":"a1","revision":2,"index":1,"time":2,"chunk":{"type":"tool-call-delta","index":0,"argumentsDelta":":\"a.rs"}}),
        });
        assert_eq!(projection.rows.len(), 1);
        assert_eq!(
            projection.rows[0].content,
            TranscriptRowContent::ToolCalling {
                name: "read".into(),
                arguments: r#"{"file_path":"a.rs"#.into(),
            }
        );
        assert!(projection.rows[0].streaming);
    }

    #[test]
    fn user_attachments_are_structured_instead_of_english_placeholders() {
        let event = SessionWireEvent {
            event_type: "user/message".into(),
            seq: 1,
            time: 0,
            data: json!({"content":[{"type":"text","text":"look"},{"type":"image","url":"https://example.test/image.png"}],"source":{"kind":"user"}}),
            ignorable: None,
        };
        let rows = project_event(&event);
        assert_eq!(
            rows[0].content,
            TranscriptRowContent::UserMessage {
                text: "look".into(),
                attachments: vec![json!({"type":"image","url":"https://example.test/image.png"})],
            }
        );
    }

    #[test]
    fn compact_assistant_baseline_expands_text_and_reasoning() {
        let mut projection = TranscriptProjection::default();
        projection.apply_frame(SessionFollowFrame::Snapshot {
            cursor: 0,
            records: vec![],
            has_more: false,
            projections: Value::Null,
            assistant_stream: Some(json!({
                "revision": 1,
                "activeAttempt": {
                    "attemptId": "a1",
                    "startedAfterSeq": 0,
                    "turn": 1,
                    "step": 1,
                    "nextIndex": 2,
                    "stream": [
                        {"type":"text-chunks","time0":1,"index":0,"dt":[],"texts":["hel","lo"]},
                        {"type":"reasoning-chunks","time0":1,"index":1,"dt":[],"texts":["think"]}
                    ]
                }
            })),
        });
        assert_eq!(projection.rows.len(), 2);
        assert!(
            projection
                .rows
                .iter()
                .any(|row| row.kind == TranscriptRowKind::Assistant
                    && row.content.raw_text() == Some("hello"))
        );
        assert!(
            projection
                .rows
                .iter()
                .any(|row| row.kind == TranscriptRowKind::Reasoning
                    && row.content.raw_text() == Some("think"))
        );
    }

    #[test]
    fn assistant_end_retires_transient_rows() {
        let mut projection = TranscriptProjection::default();
        projection.apply_frame(SessionFollowFrame::AssistantStream {
            frame: json!({"type":"start","attemptId":"a1","revision":1,"startedAfterSeq":0,"turn":1,"step":1}),
        });
        projection.apply_frame(SessionFollowFrame::AssistantStream {
            frame: json!({"type":"chunk","attemptId":"a1","revision":1,"index":0,"time":1,"chunk":{"type":"text-delta","index":0,"text":"live"}}),
        });
        assert!(projection.rows.iter().any(|row| row.streaming));
        projection.apply_frame(SessionFollowFrame::AssistantStream {
            frame: json!({"type":"end","attemptId":"a1","revision":1,"index":1,"outcome":{"kind":"abandoned"}}),
        });
        assert!(projection.rows.iter().all(|row| !row.streaming));
    }

    #[test]
    fn streamed_turn_reconnects_without_duplicate_rows() {
        let mut projection = TranscriptProjection::default();
        let user = SessionWireEvent {
            event_type: "user/message".into(),
            seq: 1,
            time: 1,
            data: json!({"content":[{"type":"text","text":"hello"}],"source":{"kind":"user"}}),
            ignorable: None,
        };
        let assistant = SessionWireEvent {
            event_type: "assistant/message".into(),
            seq: 2,
            time: 2,
            data: json!({"message":{"content":[{"type":"text","text":"answer"}]},"turn":1,"step":1}),
            ignorable: None,
        };
        projection.append_event(&user);
        projection.apply_frame(SessionFollowFrame::AssistantStream {
            frame: json!({"type":"start","attemptId":"a1","revision":1,"startedAfterSeq":1,"turn":1,"step":1}),
        });
        projection.apply_frame(SessionFollowFrame::AssistantStream {
            frame: json!({"type":"chunk","attemptId":"a1","revision":1,"index":0,"time":2,"chunk":{"type":"text-delta","index":0,"text":"ans"}}),
        });
        assert!(projection.rows.iter().any(|row| row.streaming));
        projection.append_event(&assistant);
        projection.append_event(&assistant);
        assert_eq!(
            projection
                .rows
                .iter()
                .filter(|row| row.content.raw_text() == Some("answer"))
                .count(),
            1
        );
        assert!(projection.rows.iter().all(|row| !row.streaming));

        projection.apply_frame(SessionFollowFrame::Snapshot {
            cursor: 2,
            records: vec![
                SessionEventEntry {
                    entry_type: "event".into(),
                    event: user,
                },
                SessionEventEntry {
                    entry_type: "event".into(),
                    event: assistant,
                },
            ],
            has_more: false,
            projections: Value::Null,
            assistant_stream: None,
        });
        assert_eq!(projection.rows.len(), 2);
        assert_eq!(projection.rows[0].kind, TranscriptRowKind::User);
        assert_eq!(projection.rows[1].kind, TranscriptRowKind::Assistant);
    }

    #[test]
    fn interaction_and_feedback_events_have_dedicated_row_states() {
        let question = SessionWireEvent {
            event_type: "tool/call".into(),
            seq: 10,
            time: 1,
            data: json!({"callId":"q1","name":"ask_user_question","arguments":"{\"questions\":[{\"question\":\"Choose one\"}]}"}),
            ignorable: None,
        };
        let rows = project_event(&question);
        assert_eq!(rows[0].kind, TranscriptRowKind::Question);
        assert_eq!(rows[0].content.raw_text(), Some("Choose one"));
        assert_eq!(
            rows[0].detail,
            Some(TranscriptRowDetail::Note("call q1".into()))
        );

        let plan = SessionWireEvent {
            event_type: "tool/ptc-dispatch".into(),
            seq: 11,
            time: 2,
            data: json!({"subCallId":"p1","name":"exit_plan_mode","arguments":{"plan":"# Ship safely\n\nbody"}}),
            ignorable: None,
        };
        let rows = project_event(&plan);
        assert_eq!(rows[0].kind, TranscriptRowKind::PlanReview);
        assert_eq!(rows[0].content.raw_text(), Some("Ship safely"));

        let approval = SessionWireEvent {
            event_type: "approval/request".into(),
            seq: 12,
            time: 3,
            data: json!({"toolName":"shell","reason":"needs host access","callId":"a1"}),
            ignorable: None,
        };
        let rows = project_event(&approval);
        assert_eq!(rows[0].kind, TranscriptRowKind::Approval);
        assert_eq!(
            rows[0].detail,
            Some(TranscriptRowDetail::Note("needs host access".into()))
        );

        let feedback = SessionWireEvent {
            event_type: "feedback/message-put".into(),
            seq: 13,
            time: 4,
            data: json!({"sessionId":"s","item":{"messageId":"m","rating":"negative","note":"wrong answer"}}),
            ignorable: None,
        };
        let rows = project_event(&feedback);
        assert_eq!(rows[0].kind, TranscriptRowKind::Feedback);
        assert_eq!(
            rows[0].detail,
            Some(TranscriptRowDetail::Note("wrong answer".into()))
        );

        let reply = SessionWireEvent {
            event_type: "user/message".into(),
            seq: 14,
            time: 5,
            data: json!({"content":[{"type":"text","text":"answer"}],"source":{"kind":"user-question-reply","callId":"q1","outcome":"answered"}}),
            ignorable: None,
        };
        assert_eq!(project_event(&reply)[0].kind, TranscriptRowKind::Question);
    }

    #[test]
    fn transcript_projection_reports_and_enforces_memory_budget() {
        let mut projection = TranscriptProjection {
            budget: TranscriptMemoryBudget {
                max_rows: 2,
                max_bytes: 1024,
                max_live_blocks: 1,
                max_live_block_bytes: 4,
            },
            ..TranscriptProjection::default()
        };
        for seq in 1..=3 {
            projection.append_event(&SessionWireEvent {
                event_type: "user/message".into(),
                seq,
                time: 0,
                data: json!({"content":[{"type":"text","text":"hello"}],"source":{"kind":"user"}}),
                ignorable: None,
            });
        }
        let report = projection.memory_report();
        assert_eq!(report.rows, 2);
        assert_eq!(report.dropped_rows, 1);

        projection.apply_frame(SessionFollowFrame::AssistantStream {
            frame: json!({"type":"start","attemptId":"a1"}),
        });
        projection.apply_frame(SessionFollowFrame::AssistantStream {
            frame: json!({"type":"chunk","attemptId":"a1","chunk":{"type":"text-delta","index":0,"text":"abcdef🐳"}}),
        });
        assert_eq!(projection.memory_report().truncated_bytes, 6);
    }
}
