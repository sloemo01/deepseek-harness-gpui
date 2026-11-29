//! Browser-session transcript projection shared by the Leptos adapter.
//!
//! The durable Session event log is the input. This projection owns only
//! display state: tool lifecycle correlation, turn-boundary evidence, bounded
//! row retention, and the exact status/duration decisions used by the chat
//! chrome. It deliberately has no DOM, networking, or host dependencies.

use serde_json::Value;

use crate::chat::format::{RunDurationPart, format_run_duration};
use crate::chat::locale::{t, t_with};
use crate::conversation::browser::SessionWireEvent;
use crate::locale::Locale;

/// Browser transcript rows retained at once. The browser product pages older
/// history rather than keeping the complete durable log resident in the view.
pub const BROWSER_TRANSCRIPT_MAX_ROWS: usize = 128;
/// Approximate row payload budget. Text is uncapped only below this total.
pub const BROWSER_TRANSCRIPT_MAX_BYTES: usize = 1024 * 1024;
/// One tool argument/result payload cannot consume the complete budget.
pub const BROWSER_TRANSCRIPT_MAX_FIELD_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowserTranscriptBudget {
    pub max_rows: usize,
    pub max_bytes: usize,
    pub max_field_bytes: usize,
}

impl Default for BrowserTranscriptBudget {
    fn default() -> Self {
        Self {
            max_rows: BROWSER_TRANSCRIPT_MAX_ROWS,
            max_bytes: BROWSER_TRANSCRIPT_MAX_BYTES,
            max_field_bytes: BROWSER_TRANSCRIPT_MAX_FIELD_BYTES,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrowserTurnUsage {
    pub total_tokens: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub uncached_input_tokens: u64,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub routes: Vec<(String, String)>,
}

impl BrowserTurnUsage {
    pub fn from_value(value: &Value) -> Option<Self> {
        let total = value.get("totalTokens").and_then(Value::as_u64)?;
        let input = value
            .get("inputTokens")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let output = value
            .get("outputTokens")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let routes = value
            .get("routes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|route| {
                Some((
                    route.get("provider").and_then(Value::as_str)?.to_owned(),
                    route.get("model").and_then(Value::as_str)?.to_owned(),
                ))
            })
            .collect();
        Some(Self {
            total_tokens: total,
            input_tokens: input,
            output_tokens: output,
            uncached_input_tokens: value
                .get("uncachedInputTokens")
                .and_then(Value::as_u64)
                .unwrap_or(input),
            cache_read_tokens: value.get("cacheReadTokens").and_then(Value::as_u64),
            cache_write_tokens: value.get("cacheWriteTokens").and_then(Value::as_u64),
            reasoning_tokens: value.get("reasoningTokens").and_then(Value::as_u64),
            routes,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrowserUserRow {
    pub key: String,
    pub seq: f64,
    pub time_ms: i64,
    pub text: String,
    pub attachment_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrowserAssistantRow {
    pub key: String,
    pub seq: f64,
    pub time_ms: i64,
    pub turn: u64,
    pub step: u64,
    pub text: String,
    pub reasoning: String,
    pub streaming: bool,
    pub interrupted: bool,
    pub usage: Option<BrowserTurnUsage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserToolPhase {
    Preparing,
    Running,
    Completed,
    Failed,
}

impl BrowserToolPhase {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Preparing => "preparing",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrowserToolRow {
    pub key: String,
    pub seq: f64,
    pub time_ms: i64,
    pub call_id: String,
    pub parent_call_id: Option<String>,
    pub turn: u64,
    pub step: u64,
    pub name: String,
    pub phase: BrowserToolPhase,
    pub arguments: String,
    pub result_text: String,
    pub error: Option<String>,
    pub sub_calls: Vec<BrowserToolRow>,
}

impl BrowserToolRow {
    fn bytes(&self) -> usize {
        self.name.len()
            + self.arguments.len()
            + self.result_text.len()
            + self.error.as_ref().map_or(0, String::len)
            + self.sub_calls.iter().map(Self::bytes).sum::<usize>()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserTurnEndKind {
    Completed,
    Aborted,
    Interrupted,
    Error,
    MaxTokens,
    Other(String),
}

impl BrowserTurnEndKind {
    pub fn parse(value: &Value) -> Self {
        let kind = value
            .get("kind")
            .and_then(Value::as_str)
            .or_else(|| value.as_str())
            .unwrap_or("completed");
        match kind {
            "completed" => Self::Completed,
            "aborted" => Self::Aborted,
            "interrupted" => Self::Interrupted,
            "error" => Self::Error,
            "max-tokens" | "maxTokens" => Self::MaxTokens,
            other => Self::Other(other.to_owned()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrowserTurnRow {
    pub key: String,
    pub seq: f64,
    pub turn: u64,
    pub start_time_ms: Option<i64>,
    pub end_time_ms: i64,
    pub end_kind: BrowserTurnEndKind,
    pub message_count: u32,
    pub tool_call_count: u32,
    pub subagent_count: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrowserSurfaceRow {
    pub key: String,
    pub seq: f64,
    pub time_ms: i64,
    pub kind: String,
    pub text: String,
    pub data: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BrowserChatRow {
    User(BrowserUserRow),
    Assistant(BrowserAssistantRow),
    Tool(BrowserToolRow),
    Turn(BrowserTurnRow),
    Surface(BrowserSurfaceRow),
}

impl BrowserChatRow {
    pub fn key(&self) -> &str {
        match self {
            Self::User(row) => &row.key,
            Self::Assistant(row) => &row.key,
            Self::Tool(row) => &row.key,
            Self::Turn(row) => &row.key,
            Self::Surface(row) => &row.key,
        }
    }

    pub fn seq(&self) -> f64 {
        match self {
            Self::User(row) => row.seq,
            Self::Assistant(row) => row.seq,
            Self::Tool(row) => row.seq,
            Self::Turn(row) => row.seq,
            Self::Surface(row) => row.seq,
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Self::User(row) => row.text.len(),
            Self::Assistant(row) => row.text.len() + row.reasoning.len(),
            Self::Tool(row) => row.bytes(),
            Self::Turn(_) => 64,
            Self::Surface(row) => row.text.len() + row.kind.len(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrowserTranscriptProjection {
    pub rows: Vec<BrowserChatRow>,
    /// Newest turn whose start is present and whose end is not. The browser
    /// uses this for the running/holding tail slot.
    pub open_turn_start_time_ms: Option<i64>,
    pub open_turn: Option<u64>,
    pub dropped_rows: usize,
    pub truncated_bytes: usize,
}

fn integer_time(value: &Value) -> i64 {
    value
        .get("time")
        .and_then(Value::as_i64)
        .or_else(|| value.get("time").and_then(Value::as_f64).map(|v| v as i64))
        .unwrap_or_default()
}

fn event_parts(record: &Value) -> Option<(&Value, &str, f64, i64, &Value)> {
    static NULL: Value = Value::Null;
    let event = record.get("event").unwrap_or(record);
    let kind = event.get("type").and_then(Value::as_str)?;
    let seq = event.get("seq").and_then(Value::as_f64).unwrap_or_default();
    let time = integer_time(event);
    let data = event.get("data").unwrap_or(&NULL);
    Some((event, kind, seq, time, data))
}

pub fn browser_branch_at(
    events: &[SessionWireEvent],
    turn: u64,
    sequence: i64,
) -> Option<(i64, bool)> {
    let mut available = true;
    for event in events.iter().filter(|event| {
        event.seq > sequence && event.data.get("turn").and_then(Value::as_u64) == Some(turn)
    }) {
        match event.event_type.as_str() {
            "turn/end" => {
                return Some((
                    event.seq,
                    available && turn_reason_kind(&event.data) != BrowserTurnEndKind::Error,
                ));
            }
            "assistant/message" => {
                let (text, _, _) = content_text(
                    event
                        .data
                        .pointer("/message/content")
                        .unwrap_or(&Value::Null),
                );
                if !text.trim().is_empty() {
                    return None;
                }
                available = false;
            }
            "tool/call" | "llm/retry" => available = false,
            _ => {}
        }
    }
    None
}

fn cap_text(
    text: impl Into<String>,
    budget: BrowserTranscriptBudget,
    truncated: &mut usize,
) -> String {
    let text = text.into();
    if text.len() <= budget.max_field_bytes {
        return text;
    }
    let mut end = budget.max_field_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    *truncated += text.len() - end;
    text[..end].to_owned()
}

fn stringify_arguments(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(other) if !other.is_null() => serde_json::to_string(other).unwrap_or_default(),
        _ => String::new(),
    }
}

fn content_text(content: &Value) -> (String, String, usize) {
    let mut text = Vec::new();
    let mut reasoning = Vec::new();
    let mut attachments = 0usize;
    for block in content.as_array().into_iter().flatten() {
        match block
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "text" => text.push(
                block
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            ),
            "reasoning" | "thinking" => reasoning.push(
                block
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            ),
            "image" | "file" | "attachment" => attachments += 1,
            _ => {}
        }
    }
    (text.join("\n"), reasoning.join("\n"), attachments)
}

fn result_text(content: &Value) -> String {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

fn row_is_tool(row: &mut BrowserChatRow) -> Option<&mut BrowserToolRow> {
    match row {
        BrowserChatRow::Tool(tool) => Some(tool),
        _ => None,
    }
}

fn find_tool_mut<'a>(
    rows: &'a mut [BrowserChatRow],
    call_id: &str,
) -> Option<&'a mut BrowserToolRow> {
    for row in rows {
        if let Some(tool) = row_is_tool(row) {
            if tool.call_id == call_id {
                return Some(tool);
            }
            if let Some(found) = find_tool_in_vec_mut(&mut tool.sub_calls, call_id) {
                return Some(found);
            }
        }
    }
    None
}

fn find_tool_in_vec_mut<'a>(
    rows: &'a mut [BrowserToolRow],
    call_id: &str,
) -> Option<&'a mut BrowserToolRow> {
    for tool in rows {
        if tool.call_id == call_id {
            return Some(tool);
        }
        if let Some(found) = find_tool_in_vec_mut(&mut tool.sub_calls, call_id) {
            return Some(found);
        }
    }
    None
}

fn push_row(
    rows: &mut Vec<BrowserChatRow>,
    row: BrowserChatRow,
    budget: BrowserTranscriptBudget,
    dropped_rows: &mut usize,
) {
    rows.push(row);
    while rows.len() > budget.max_rows {
        rows.remove(0);
        *dropped_rows += 1;
    }
    while rows.iter().map(BrowserChatRow::bytes).sum::<usize>() > budget.max_bytes && rows.len() > 1
    {
        rows.remove(0);
        *dropped_rows += 1;
    }
}

fn turn_reason_kind(data: &Value) -> BrowserTurnEndKind {
    BrowserTurnEndKind::parse(data.get("reason").unwrap_or(&Value::Null))
}

/// Project the bounded object-event window returned by `session/events`.
/// Input order is trusted as window order; row output is sorted by fractional
/// sequence with stable keys, matching the chat oracle's total row ordering.
pub fn project_browser_transcript(
    records: &[Value],
    budget: BrowserTranscriptBudget,
) -> BrowserTranscriptProjection {
    let mut projection = BrowserTranscriptProjection::default();
    let mut rows = Vec::new();
    let mut turn_starts = std::collections::BTreeMap::<u64, (f64, i64)>::new();
    let mut turn_ends = std::collections::BTreeMap::<u64, (f64, i64, BrowserTurnEndKind)>::new();
    let mut message_counts = std::collections::BTreeMap::<u64, u32>::new();
    let mut tool_counts = std::collections::BTreeMap::<u64, (u32, u32)>::new();

    for record in records {
        let Some((_event, kind, seq, time, data)) = event_parts(record) else {
            continue;
        };
        let turn = data.get("turn").and_then(Value::as_u64).unwrap_or(1);
        match kind {
            "turn/start" => {
                turn_starts.entry(turn).or_insert((seq, time));
            }
            "turn/end" => {
                turn_ends
                    .entry(turn)
                    .or_insert((seq, time, turn_reason_kind(data)));
                let reason = &data["reason"];
                let failure = match reason["kind"].as_str() {
                    Some("error") => {
                        let error = &reason["error"];
                        let code = error.get("code").and_then(Value::as_str);
                        let message = if code == Some("AUTH") {
                            ""
                        } else {
                            error
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                        };
                        Some((code, message))
                    }
                    Some("interrupted") => Some((Some("INTERRUPTED"), "")),
                    Some("aborted")
                        if reason.pointer("/reason/kind").and_then(Value::as_str)
                            == Some("hook")
                            && reason.pointer("/reason/reason").and_then(Value::as_str)
                                == Some("deepseek-account/signed-out") =>
                    {
                        Some((Some("ACCOUNT_SIGNED_OUT"), ""))
                    }
                    _ => None,
                };
                if let Some((code, message)) = failure {
                    let text = cap_text(message, budget, &mut projection.truncated_bytes);
                    push_row(
                        &mut rows,
                        BrowserChatRow::Surface(BrowserSurfaceRow {
                            key: format!("turn-error:{seq}"),
                            seq,
                            time_ms: time,
                            kind: "turn-error".into(),
                            text,
                            data: serde_json::json!({ "code": code }),
                        }),
                        budget,
                        &mut projection.dropped_rows,
                    );
                }
            }
            "user/message" => {
                let source_kind = data
                    .get("source")
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str);
                if source_kind == Some("user-question-reply")
                    && data.pointer("/source/outcome").and_then(Value::as_str) == Some("answered")
                {
                    let (text, _, _) = content_text(data.get("content").unwrap_or(&Value::Null));
                    push_row(
                        &mut rows,
                        BrowserChatRow::Surface(BrowserSurfaceRow {
                            key: format!("question-reply:{seq}"),
                            seq,
                            time_ms: time,
                            kind: "question-reply".into(),
                            text,
                            data: data.clone(),
                        }),
                        budget,
                        &mut projection.dropped_rows,
                    );
                    continue;
                }
                if source_kind.is_some_and(|kind| kind != "user" && kind != "retry") {
                    continue;
                }
                let (text, _, attachments) =
                    content_text(data.get("content").unwrap_or(&Value::Null));
                if text.trim().is_empty() && attachments == 0 {
                    continue;
                }
                let text = cap_text(text, budget, &mut projection.truncated_bytes);
                push_row(
                    &mut rows,
                    BrowserChatRow::User(BrowserUserRow {
                        key: format!("user:{seq}"),
                        seq,
                        time_ms: time,
                        text,
                        attachment_count: attachments,
                    }),
                    budget,
                    &mut projection.dropped_rows,
                );
            }
            "assistant/message" => {
                let message = data.get("message").unwrap_or(data);
                let (text, reasoning, _) =
                    content_text(message.get("content").unwrap_or(&Value::Null));
                if text.trim().is_empty() && reasoning.trim().is_empty() {
                    continue;
                }
                *message_counts.entry(turn).or_default() += 1;
                let step = data.get("step").and_then(Value::as_u64).unwrap_or(1);
                push_row(
                    &mut rows,
                    BrowserChatRow::Assistant(BrowserAssistantRow {
                        key: format!("assistant:{turn}:{step}:{seq}"),
                        seq,
                        time_ms: time,
                        turn,
                        step,
                        text: cap_text(text, budget, &mut projection.truncated_bytes),
                        reasoning: cap_text(reasoning, budget, &mut projection.truncated_bytes),
                        streaming: false,
                        interrupted: message
                            .get("interrupted")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        usage: BrowserTurnUsage::from_value(
                            data.get("usage").unwrap_or(&Value::Null),
                        ),
                    }),
                    budget,
                    &mut projection.dropped_rows,
                );
            }
            "tool/call" => {
                let call_id = data
                    .get("callId")
                    .and_then(Value::as_str)
                    .or_else(|| data.get("call_id").and_then(Value::as_str))
                    .unwrap_or_default()
                    .to_owned();
                if call_id.is_empty() {
                    continue;
                }
                let name = data
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("tool")
                    .to_owned();
                let subagent = name.starts_with("subagent") || name == "agent" || name == "task";
                let counts = tool_counts.entry(turn).or_default();
                if subagent {
                    counts.1 += 1;
                } else {
                    counts.0 += 1;
                }
                if find_tool_mut(&mut rows, &call_id).is_some() {
                    continue;
                }
                let arguments = cap_text(
                    stringify_arguments(data.get("arguments").or_else(|| data.get("args"))),
                    budget,
                    &mut projection.truncated_bytes,
                );
                push_row(
                    &mut rows,
                    BrowserChatRow::Tool(BrowserToolRow {
                        key: format!("tool:{call_id}"),
                        seq,
                        time_ms: time,
                        call_id,
                        parent_call_id: data
                            .get("parentCallId")
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                        turn,
                        step: data.get("step").and_then(Value::as_u64).unwrap_or(1),
                        name,
                        phase: BrowserToolPhase::Running,
                        arguments,
                        result_text: String::new(),
                        error: None,
                        sub_calls: Vec::new(),
                    }),
                    budget,
                    &mut projection.dropped_rows,
                );
            }
            "tool/ptc-dispatch-start" | "tool/ptc-dispatch" => {
                let call_id = data
                    .get("subCallId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let root_id = data
                    .get("rootCallId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                if call_id.is_empty() || root_id.is_empty() {
                    continue;
                }
                let exists = find_tool_mut(&mut rows, &call_id).is_some();
                if !exists {
                    let child = BrowserToolRow {
                        key: format!("tool:{call_id}"),
                        seq,
                        time_ms: time,
                        call_id: call_id.clone(),
                        parent_call_id: data
                            .get("parentCallId")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                            .or(Some(root_id.clone())),
                        turn,
                        step: data.get("step").and_then(Value::as_u64).unwrap_or(1),
                        name: data
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("tool")
                            .to_owned(),
                        phase: BrowserToolPhase::Running,
                        arguments: cap_text(
                            stringify_arguments(data.get("arguments")),
                            budget,
                            &mut projection.truncated_bytes,
                        ),
                        result_text: String::new(),
                        error: None,
                        sub_calls: Vec::new(),
                    };
                    if let Some(root) = find_tool_mut(&mut rows, &root_id) {
                        root.sub_calls.push(child);
                    }
                }
                if kind == "tool/ptc-dispatch"
                    && let Some(tool) = find_tool_mut(&mut rows, &call_id)
                {
                    tool.phase = BrowserToolPhase::Completed;
                    tool.result_text = cap_text(
                        result_text(data.get("content").unwrap_or(&Value::Null)),
                        budget,
                        &mut projection.truncated_bytes,
                    );
                }
            }
            "tool/result" => {
                let message = data.get("message").unwrap_or(data);
                let call_id = message
                    .get("source")
                    .and_then(|source| source.get("callId"))
                    .and_then(Value::as_str)
                    .or_else(|| data.get("callId").and_then(Value::as_str))
                    .unwrap_or_default()
                    .to_owned();
                if call_id.is_empty() {
                    continue;
                }
                let is_error = message
                    .get("isError")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let text = cap_text(
                    result_text(message.get("content").unwrap_or(&Value::Null)),
                    budget,
                    &mut projection.truncated_bytes,
                );
                if let Some(tool) = find_tool_mut(&mut rows, &call_id) {
                    tool.phase = if is_error {
                        BrowserToolPhase::Failed
                    } else {
                        BrowserToolPhase::Completed
                    };
                    tool.result_text = text;
                    tool.error = is_error.then(|| {
                        data.get("error")
                            .and_then(|error| error.get("code"))
                            .and_then(Value::as_str)
                            .unwrap_or("error")
                            .to_owned()
                    });
                }
            }
            "turn/error" => {
                let text = data
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                push_row(
                    &mut rows,
                    BrowserChatRow::Surface(BrowserSurfaceRow {
                        key: format!("turn-error:{seq}"),
                        seq,
                        time_ms: time,
                        kind: "turn-error".into(),
                        text,
                        data: data.clone(),
                    }),
                    budget,
                    &mut projection.dropped_rows,
                );
            }
            "turn/max-tokens" => {
                push_row(
                    &mut rows,
                    BrowserChatRow::Surface(BrowserSurfaceRow {
                        key: format!("turn-max-tokens:{seq}"),
                        seq,
                        time_ms: time,
                        kind: "turn-max-tokens".into(),
                        text: String::new(),
                        data: data.clone(),
                    }),
                    budget,
                    &mut projection.dropped_rows,
                );
            }
            _ => {}
        }
    }

    for (turn, (end_seq, end_time, end_kind)) in &turn_ends {
        let start = turn_starts.get(turn).copied();
        let counts = tool_counts.get(turn).copied().unwrap_or_default();
        push_row(
            &mut rows,
            BrowserChatRow::Turn(BrowserTurnRow {
                key: format!("turn-process:{turn}"),
                seq: *end_seq,
                turn: *turn,
                start_time_ms: start.map(|(_, time)| time),
                end_time_ms: *end_time,
                end_kind: end_kind.clone(),
                message_count: message_counts.get(turn).copied().unwrap_or_default(),
                tool_call_count: counts.0,
                subagent_count: counts.1,
            }),
            budget,
            &mut projection.dropped_rows,
        );
    }

    projection.open_turn = turn_starts
        .iter()
        .filter(|(turn, _)| !turn_ends.contains_key(*turn))
        .max_by_key(|(turn, _)| *turn)
        .map(|(turn, _)| *turn);
    projection.open_turn_start_time_ms = projection
        .open_turn
        .and_then(|turn| turn_starts.get(&turn).map(|(_, time)| *time));
    rows.sort_by(|left, right| {
        left.seq()
            .partial_cmp(&right.seq())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                matches!(right, BrowserChatRow::Turn(_))
                    .cmp(&matches!(left, BrowserChatRow::Turn(_)))
            })
            .then_with(|| left.key().cmp(right.key()))
    });
    projection.rows = rows;
    projection
}

/// Footer label decision exactly matching the oracle: stopped and failed
/// replace elapsed time; every other closed end retains whole-second elapsed
/// time when both durable boundaries are present.
pub fn browser_turn_status_content(
    row: &BrowserTurnRow,
    locale: Locale,
) -> (String, Vec<RunDurationPart>) {
    let stopped = matches!(
        row.end_kind,
        BrowserTurnEndKind::Aborted | BrowserTurnEndKind::Interrupted
    );
    let failed = row.end_kind == BrowserTurnEndKind::Error;
    let elapsed = row
        .start_time_ms
        .map(|start| (row.end_time_ms - start).max(1000));
    let duration = match (elapsed, stopped, failed) {
        (Some(ms), false, false) => format_run_duration(ms, locale),
        _ => Vec::new(),
    };
    let label = if stopped {
        t(locale, "message.stopped")
    } else if failed {
        t(locale, "message.turnProcess.failed")
    } else if duration.is_empty() {
        t(locale, "message.turnProcess.worked")
    } else {
        t(locale, "message.turnProcess.took")
    };
    (label, duration)
}

/// Running-tail label. Negative clock skew clamps through the shared duration
/// formatter and the minimum visible elapsed time is one second.
pub fn browser_running_status_label(
    start_time_ms: Option<i64>,
    now_ms: i64,
    locale: Locale,
) -> String {
    let Some(start) = start_time_ms else {
        return t(locale, "chat.deepDiving");
    };
    let duration = format_run_duration((now_ms - start).max(1000), locale)
        .into_iter()
        .map(|part| part.text)
        .collect::<String>();
    t_with(locale, "chat.deepDivingFor", &[("duration", duration)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(kind: &str, seq: f64, time: i64, data: Value) -> Value {
        json!({"event":{"type":kind,"seq":seq,"time":time,"data":data}})
    }

    fn turn_row(kind: BrowserTurnEndKind, start: Option<i64>, end: i64) -> BrowserTurnRow {
        BrowserTurnRow {
            key: "turn-process:1".into(),
            seq: 2.0,
            turn: 1,
            start_time_ms: start,
            end_time_ms: end,
            end_kind: kind,
            message_count: 0,
            tool_call_count: 1,
            subagent_count: 0,
        }
    }

    fn plain_status(row: &BrowserTurnRow) -> String {
        let (label, parts) = browser_turn_status_content(row, Locale::En);
        format!(
            "{}{}",
            label,
            parts.into_iter().map(|part| part.text).collect::<String>()
        )
    }

    #[test]
    fn completed_status_uses_whole_seconds_without_leading_zeroes() {
        assert_eq!(
            plain_status(&turn_row(
                BrowserTurnEndKind::Completed,
                Some(1_000),
                49_999
            )),
            "Completed in 48s"
        );
        assert_eq!(
            plain_status(&turn_row(BrowserTurnEndKind::Completed, Some(0), 65_000)),
            "Completed in 1m 5s"
        );
        assert!(
            !plain_status(&turn_row(BrowserTurnEndKind::Completed, Some(0), 65_000)).contains("05")
        );
    }

    #[test]
    fn stopped_failed_and_missing_start_variants_replace_or_omit_elapsed() {
        for kind in [BrowserTurnEndKind::Aborted, BrowserTurnEndKind::Interrupted] {
            assert_eq!(
                plain_status(&turn_row(kind, Some(1_000), 49_000)),
                "Stopped"
            );
        }
        assert_eq!(
            plain_status(&turn_row(BrowserTurnEndKind::Error, Some(1_000), 49_000)),
            "Failed"
        );
        assert_eq!(
            plain_status(&turn_row(BrowserTurnEndKind::Completed, None, 49_000)),
            "Completed"
        );
        assert_eq!(
            plain_status(&turn_row(
                BrowserTurnEndKind::MaxTokens,
                Some(1_000),
                49_000
            )),
            "Completed in 48s"
        );
    }

    #[test]
    fn branch_uses_turn_end_and_failure_replays_from_the_same_boundary() {
        let records = [
            event(
                "assistant/message",
                1.0,
                1_000,
                json!({"turn":1,"message":{"content":[{"type":"text","text":"Opening"}]}}),
            ),
            event(
                "assistant/message",
                2.0,
                2_000,
                json!({"turn":1,"message":{"content":[{"type":"text","text":"Closing"}]}}),
            ),
            event(
                "turn/end",
                3.0,
                3_000,
                json!({"turn":1,"reason":{"kind":"completed"}}),
            ),
            event(
                "assistant/message",
                4.0,
                4_000,
                json!({"turn":2,"message":{"content":[{"type":"text","text":"Partial"}]}}),
            ),
            event(
                "turn/end",
                5.0,
                5_000,
                json!({"turn":2,"reason":{"kind":"error","error":{"code":"AUTH","message":"Authentication failed"}}}),
            ),
        ];
        let events = records
            .iter()
            .map(|record| {
                let (_, kind, seq, time, data) = event_parts(record).unwrap();
                SessionWireEvent {
                    event_type: kind.to_owned(),
                    seq: seq as i64,
                    time,
                    data: data.clone(),
                    ignorable: None,
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(browser_branch_at(&events, 1, 1), None);
        assert_eq!(browser_branch_at(&events, 1, 2), Some((3, true)));
        assert_eq!(browser_branch_at(&events, 2, 4), Some((5, false)));
        let projection = project_browser_transcript(&records, BrowserTranscriptBudget::default());
        assert!(projection.rows.iter().any(|row| matches!(row,
            BrowserChatRow::Surface(row) if row.kind == "turn-error"
                && row.seq == 5.0 && row.text.is_empty() && row.data["code"] == "AUTH"
        )));
        assert!(matches!(&projection.rows[projection.rows.len() - 2..],
            [BrowserChatRow::Turn(turn), BrowserChatRow::Surface(error)]
                if turn.turn == 2 && error.kind == "turn-error"
        ));
    }

    #[test]
    fn projection_correlates_tools_usage_turns_and_open_running_start() {
        let records = vec![
            event("turn/start", 1.0, 1_000, json!({"turn":1})),
            event("step/start", 2.0, 1_100, json!({"turn":1,"step":1})),
            event(
                "tool/call",
                3.0,
                1_200,
                json!({"turn":1,"step":1,"callId":"c","name":"read","arguments":{"path":"a"}}),
            ),
            event(
                "tool/result",
                4.0,
                2_000,
                json!({"turn":1,"step":1,"message":{"source":{"callId":"c"},"content":[{"type":"text","text":"ok"}],"isError":false}}),
            ),
            event(
                "assistant/message",
                5.0,
                3_000,
                json!({"turn":1,"step":1,"usage":{"inputTokens":20,"outputTokens":10,"totalTokens":30},"message":{"content":[{"type":"reasoning","text":"because"},{"type":"text","text":"answer"}]}}),
            ),
            event(
                "turn/end",
                6.0,
                49_000,
                json!({"turn":1,"reason":{"kind":"completed"}}),
            ),
            event("turn/start", 7.0, 50_000, json!({"turn":2})),
        ];
        let projection = project_browser_transcript(&records, BrowserTranscriptBudget::default());
        assert!(projection.rows.iter().any(|row| matches!(row, BrowserChatRow::Tool(tool) if tool.phase == BrowserToolPhase::Completed && tool.result_text == "ok")));
        assert!(projection.rows.iter().any(|row| matches!(row, BrowserChatRow::Assistant(assistant) if assistant.reasoning == "because" && assistant.usage.as_ref().is_some_and(|usage| usage.total_tokens == 30))));
        let turn = projection
            .rows
            .iter()
            .find_map(|row| match row {
                BrowserChatRow::Turn(row) => Some(row),
                _ => None,
            })
            .expect("turn row");
        assert_eq!(plain_status(turn), "Completed in 48s");
        assert_eq!(projection.open_turn, Some(2));
        assert_eq!(projection.open_turn_start_time_ms, Some(50_000));
    }

    #[test]
    fn running_label_ticks_whole_seconds_and_clamps_to_one_second() {
        assert_eq!(
            browser_running_status_label(None, 0, Locale::En),
            "Deep diving"
        );
        assert_eq!(
            browser_running_status_label(Some(1_000), 1_000, Locale::En),
            "Deep diving for 1s ···"
        );
        assert_eq!(
            browser_running_status_label(Some(1_000), 49_999, Locale::En),
            "Deep diving for 48s ···"
        );
    }

    #[test]
    fn projection_bounds_rows_and_field_bytes() {
        let budget = BrowserTranscriptBudget {
            max_rows: 2,
            max_bytes: 1024,
            max_field_bytes: 8,
        };
        let records = vec![
            event(
                "user/message",
                1.0,
                1,
                json!({"content":[{"type":"text","text":"abcdefghijklmnopqrstuvwxyz"}],"source":{"kind":"user"}}),
            ),
            event(
                "user/message",
                2.0,
                2,
                json!({"content":[{"type":"text","text":"two"}],"source":{"kind":"user"}}),
            ),
            event(
                "user/message",
                3.0,
                3,
                json!({"content":[{"type":"text","text":"three"}],"source":{"kind":"user"}}),
            ),
        ];
        let projection = project_browser_transcript(&records, budget);
        assert_eq!(projection.rows.len(), 2);
        assert_eq!(projection.dropped_rows, 1);
        assert!(projection.truncated_bytes > 0);
    }
}
