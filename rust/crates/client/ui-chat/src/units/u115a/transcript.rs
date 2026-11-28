//! Transcript projection and GPUI rendering for the chat body.
//!
//! Conversation nodes become display rows: user bubbles, assistant
//! markdown, step-process groups (consecutive tool/context work between
//! assistant prose), retry/max-token notices, and turn errors.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};

use dsh_client_ui_conversation::units::u117a::assembler::ConversationSnapshot;
use dsh_client_ui_conversation::units::u117a::records::{
    AssistantBlock, CompactionProgress, ConversationNode, ToolCallBlock, content_text,
};
use dsh_client_ui_tool::units::u127a::{
    AskQuestionInputs, RunningPhase, RunningToolCall, ToolArgs as NativeToolArgs,
    ToolCallBlock as NativeToolCallBlock, ToolCallHead, ToolContentBlock,
    ToolError as NativeToolError, ToolResultNode as NativeToolResultNode, ToolRowActions,
    answer_entries, assemble_tool_row_with_ask_inputs, tool_row as render_native_tool_row,
};
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{App, ScrollHandle, Window};
use dsh_ui_prelude::locale::Catalog;
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, div, gpui, icon, px};

use crate::browser::{
    BrowserAssistantBlock, BrowserSurfaceRow, BrowserToolCall, BrowserTranscriptRow,
    BrowserTranscriptSnapshot,
};

use super::compaction_preview::{CompactionInteractionState, render_compaction_item};
use super::format::{RunDurationPart, reasoning_text};
use super::l10n::t;
use super::locale::t as locale_t;
use super::markdown_view::{MarkdownLinkHandler, compact_markdown_document, markdown_document};
use super::model::{
    AssistantBlock as ChatAssistantBlock, AssistantChatData, AssistantMessageNode, ProcessActivity,
    ProcessActivityCount, ProcessActivitySummary, TurnEndReason as ChatTurnEndReason,
    TurnProcessChatData, TurnStatus as ChatTurnStatus, TurnTailChatData,
};
use super::process::{activity, normalize_live_text, process_title, running_title, summarize};
use crate::units::u115a::model::CompactionSummaryNode;
use crate::units::u116b::controls::RowCallback;
use crate::units::u116b::process_group::{ProcessTitleActivity, render_process_group_header};
use crate::units::u116b::reasoning::{reasoning_row_model, render_reasoning_row};
use crate::units::u116b::turn_tail::{TurnTailViewModel, render_turn_tail_node};
use crate::units::u126a::commands::UiAction;
use crate::units::u126a::contracts::SystemPromptData;
use crate::units::u126a::running::render_running_status;
use crate::units::u126a::system_prompt::render_system_prompt_row;
use crate::units::u126a::user_content::{
    PreparedUserAttachment, PreparedUserContent, PreparedUserFile, UserContentSlots,
    render_user_content,
};

/// Shell-owned interaction state for one rendered turn-tail footer row. The
/// pure renderer stays platform-neutral while the shell supplies clipboard,
/// fork, usage disclosure, locale, and clock facts as plain values/callbacks.
pub struct TurnTailInteraction {
    pub view: TurnTailViewModel,
    pub copy_action: Rc<dyn Fn(&mut Window, &mut App)>,
    pub branch_action: Rc<dyn Fn(&mut Window, &mut App)>,
    pub usage_toggle: Rc<dyn Fn(&mut Window, &mut App)>,
    pub locale: Locale,
}

/// Shell-owned interaction state for one system-prompt disclosure. Identity is
/// the transcript row occurrence; the shell owns persistence across the
/// virtualized row's unmount/remount lifecycle.
pub struct SystemPromptInteraction {
    pub open: bool,
    pub toggle: Rc<dyn Fn(&mut Window, &mut App)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    User {
        seq: u64,
        content: PreparedUserContent,
    },
    Assistant {
        seq: u64,
        text: String,
        streaming: bool,
    },
    Reasoning {
        seq: u64,
        key: String,
        text: String,
        streaming: bool,
        language: String,
    },
    Process {
        seq: u64,
        title: String,
        running: Option<String>,
        calls: usize,
        activity: ProcessActivity,
    },
    /// Oracle-style collapsible process range reconstructed from browser rows.
    ProcessGroup {
        seq: u64,
        key: String,
        turn: u32,
        turn_disclosure_key: Option<String>,
        turn_always_open: bool,
        closed: bool,
        title: String,
        activity: Option<ProcessActivity>,
        running: bool,
        members: Vec<Row>,
    },
    Tool {
        seq: u64,
        call_id: String,
        name: String,
        phase: String,
        depth: usize,
        args_raw: String,
        result_text: String,
        is_error: bool,
        call: BrowserToolCall,
        ask_inputs: Rc<HashMap<String, AskQuestionInputs>>,
    },
    Compaction {
        seq: u64,
        summary_event_seq: Option<u64>,
        shadowed_item_count: Option<u64>,
        shadowed_token_count: Option<u64>,
        progress: Option<CompactionProgress>,
        manual: bool,
        fallback_summary: Option<String>,
    },
    Command {
        seq: u64,
        title: String,
        summary: String,
        state: String,
        body: Option<String>,
    },
    Notice {
        seq: u64,
        text: String,
    },
    /// Complete raw system prompt behind the oracle disclosure row.
    SystemPrompt {
        seq: u64,
        text: String,
        update: bool,
    },
    Error {
        seq: u64,
        text: String,
    },
    /// Turn-scoped process disclosure footer/control.
    TurnProcess {
        seq: u64,
        row: Box<crate::browser::BrowserTurnRow>,
    },
    /// Live or held running-turn tail indicator.
    RunningStatus {
        start_time_ms: Option<i64>,
        now_ms: i64,
        holding: bool,
    },
    /// Terminal fixed-duration/status control replacing the running Turn row.
    TurnStatus {
        seq: u64,
        label: String,
        duration: Vec<RunDurationPart>,
    },
    /// Completed-turn footer projected by the turn-tail accounting bridge.
    TurnTail {
        seq: u64,
        data: Box<TurnTailChatData>,
        has_later_chat_node: bool,
    },
}

impl Row {
    pub fn seq(&self) -> u64 {
        match self {
            Self::User { seq, .. }
            | Self::Assistant { seq, .. }
            | Self::Reasoning { seq, .. }
            | Self::Process { seq, .. }
            | Self::ProcessGroup { seq, .. }
            | Self::Tool { seq, .. }
            | Self::Compaction { seq, .. }
            | Self::Command { seq, .. }
            | Self::Notice { seq, .. }
            | Self::SystemPrompt { seq, .. }
            | Self::Error { seq, .. }
            | Self::TurnStatus { seq, .. }
            | Self::TurnTail { seq, .. }
            | Self::TurnProcess { seq, .. } => *seq,
            Self::RunningStatus { .. } => u64::MAX,
        }
    }
}

/// Turn-tail facts are derived in durable Session sequence coordinates, while
/// browser rows scale integer seqs to preserve fractional live positions.
/// Scale only the row ordering key; `data.seq` remains the exact fork boundary
/// sent back to the Session service.
pub fn scale_turn_tail_rows_for_browser(rows: Vec<Row>) -> Vec<Row> {
    rows.into_iter()
        .map(|row| match row {
            Row::TurnTail {
                seq,
                data,
                has_later_chat_node,
            } => Row::TurnTail {
                seq: seq.saturating_mul(crate::browser::SEQ_SCALE as u64),
                data,
                has_later_chat_node,
            },
            row => row,
        })
        .collect()
}

/// Merge completed-turn footer rows into transcript rows in durable order. At
/// an equal `turn/end` seq the footer follows the final content row, matching
/// the finalized-followup ordering of the oracle conversation-node pipeline.
pub fn merge_turn_tail_rows(rows: Vec<Row>, tails: Vec<Row>) -> Vec<Row> {
    let mut merged = Vec::with_capacity(rows.len() + tails.len());
    let mut tails = tails.into_iter().peekable();
    for row in rows {
        while tails.peek().is_some_and(|tail| tail.seq() < row.seq()) {
            merged.push(tails.next().expect("peeked tail"));
        }
        let mut same_seq = Vec::new();
        while tails.peek().is_some_and(|tail| tail.seq() == row.seq()) {
            same_seq.push(tails.next().expect("peeked tail"));
        }
        merged.push(row);
        merged.extend(same_seq);
    }
    merged.extend(tails);
    merged
}

#[derive(Default)]
struct Group<'a> {
    seq: Option<u64>,
    calls: Vec<&'a ToolCallBlock>,
    contexts: usize,
}

impl<'a> Group<'a> {
    fn flush(&mut self, rows: &mut Vec<Row>, lang: &str) {
        let Some(seq) = self.seq.take() else { return };
        let summary = summarize(&self.calls, self.contexts);
        rows.push(Row::Process {
            seq,
            title: process_title(&summary, lang),
            running: running_title(&summary, lang),
            calls: self.calls.len(),
            activity: summary
                .running
                .or_else(|| summary.counts.first().map(|count| count.kind))
                .unwrap_or(ProcessActivity::Tools),
        });
        self.calls.clear();
        self.contexts = 0;
    }
}

fn push_blocks(
    rows: &mut Vec<Row>,
    seq: u64,
    blocks: &[AssistantBlock],
    streaming: bool,
    lang: &str,
) {
    for (block_index, b) in blocks.iter().enumerate() {
        match b {
            AssistantBlock::Reasoning(r) if !r.trim().is_empty() => rows.push(Row::Reasoning {
                seq,
                key: format!("legacy:{seq}:{block_index}"),
                text: r.clone(),
                streaming,
                language: lang.to_owned(),
            }),
            AssistantBlock::Text(s) if !s.trim().is_empty() => rows.push(Row::Assistant {
                seq,
                text: s.clone(),
                streaming,
            }),
            _ => {}
        }
    }
}

/// Project a snapshot into display rows in durable event order.
pub fn rows(snapshot: &ConversationSnapshot, lang: &str) -> Vec<Row> {
    let mut out = Vec::new();
    let mut group = Group::default();
    for node in &snapshot.nodes {
        let seq = node.seq();
        match node {
            ConversationNode::Tool { block, .. } => {
                group.seq.get_or_insert(seq);
                group.calls.push(block);
            }
            ConversationNode::Context { .. } => {
                group.seq.get_or_insert(seq);
                group.contexts += 1;
            }
            ConversationNode::Assistant { blocks, .. } => {
                let has_prose = blocks
                    .iter()
                    .any(|b| matches!(b, AssistantBlock::Text(s) if !s.trim().is_empty()));
                if has_prose {
                    group.flush(&mut out, lang);
                }
                push_blocks(&mut out, seq, blocks, false, lang);
            }
            other => {
                group.flush(&mut out, lang);
                match other {
                    ConversationNode::User { content, .. }
                    | ConversationNode::Steering { content, .. } => out.push(Row::User {
                        seq,
                        content: PreparedUserContent {
                            text: content_text(content),
                            ..PreparedUserContent::default()
                        },
                    }),
                    ConversationNode::Compaction {
                        summary_event_seq,
                        shadowed_item_count,
                        shadowed_token_count,
                        progress,
                        ..
                    } => out.push(Row::Compaction {
                        seq,
                        summary_event_seq: *summary_event_seq,
                        shadowed_item_count: *shadowed_item_count,
                        shadowed_token_count: *shadowed_token_count,
                        progress: progress.clone(),
                        manual: false,
                        fallback_summary: None,
                    }),
                    ConversationNode::Command {
                        command_id: _,
                        name,
                        outcome,
                        compaction,
                        ..
                    } => {
                        if let Some(compaction) = compaction {
                            out.push(Row::Compaction {
                                seq,
                                summary_event_seq: compaction.summary_event_seq,
                                shadowed_item_count: compaction.shadowed_item_count,
                                shadowed_token_count: compaction.shadowed_token_count,
                                progress: None,
                                manual: true,
                                fallback_summary: outcome
                                    .as_ref()
                                    .and_then(|outcome| outcome.text.clone()),
                            });
                        } else {
                            let running = name.as_deref() == Some("compact");
                            let summary = match outcome {
                                None => {
                                    if running {
                                        t(lang, "message.compaction.running", &[])
                                    } else {
                                        t(lang, "command.running", &[])
                                    }
                                }
                                Some(outcome) => outcome.text.clone().unwrap_or_else(|| {
                                    if outcome.success {
                                        t(lang, "command.done", &[])
                                    } else {
                                        t(lang, "command.failed", &[])
                                    }
                                }),
                            };
                            let body = outcome
                                .as_ref()
                                .and_then(|outcome| outcome.text.clone())
                                .filter(|text| text.contains('\n'));
                            out.push(Row::Command {
                                seq,
                                title: name
                                    .clone()
                                    .unwrap_or_else(|| t(lang, "command.title", &[])),
                                summary,
                                state: match outcome {
                                    None => "running".into(),
                                    Some(outcome) if outcome.success => "ok".into(),
                                    Some(_) => "error".into(),
                                },
                                body,
                            });
                        }
                    }
                    ConversationNode::TurnMaxTokens { .. } => out.push(Row::Notice {
                        seq,
                        text: t(lang, "message.maxTokens", &[]),
                    }),
                    ConversationNode::ModelRetry { .. } => out.push(Row::Notice {
                        seq,
                        text: t(lang, "message.retry.started", &[]),
                    }),
                    ConversationNode::TurnError { message, .. } => out.push(Row::Error {
                        seq,
                        text: message.clone(),
                    }),
                    _ => {}
                }
            }
        }
    }
    group.flush(&mut out, lang);
    if let Some(p) = &snapshot.streaming {
        push_blocks(&mut out, u64::MAX, &p.blocks, true, lang);
    }
    out
}

fn browser_seq(seq: f64) -> u64 {
    (seq.max(0.0) * 1024.0).round() as u64
}

fn compact_json(value: &serde_json::Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "{}".into())
}

fn browser_first_result_text(call: &BrowserToolCall) -> Option<&str> {
    call.result_content.iter().find_map(|part| {
        (part.get("type").and_then(serde_json::Value::as_str) == Some("text"))
            .then(|| part.get("text").and_then(serde_json::Value::as_str))
            .flatten()
    })
}

fn browser_tool_call_name(call: &BrowserToolCall) -> &str {
    if call.phase == "result" {
        call.call.as_ref().map_or("", |head| head.name.as_str())
    } else {
        call.name.as_str()
    }
}

fn browser_timed_ask(call: &BrowserToolCall) -> bool {
    browser_tool_call_name(call) == "ask_user_question"
        && serde_json::from_str::<serde_json::Value>(&call.args_raw)
            .ok()
            .and_then(|args| args.get("timeout").and_then(serde_json::Value::as_u64))
            .is_some_and(|timeout| timeout > 0)
}

fn collect_browser_ask_calls<'a>(call: &'a BrowserToolCall, out: &mut Vec<&'a BrowserToolCall>) {
    if browser_timed_ask(call) {
        out.push(call);
    }
    for child in &call.sub_calls {
        collect_browser_ask_calls(child, out);
    }
}

fn browser_surface_answer(
    row: &BrowserSurfaceRow,
) -> Option<(
    String,
    Vec<dsh_client_ui_tool::units::u127a::AskUserQuestionAnswerItem>,
)> {
    let source = row.source.as_ref()?;
    if source.get("kind").and_then(serde_json::Value::as_str) != Some("user-question-reply") {
        return None;
    }
    let call_id = source.get("callId").and_then(serde_json::Value::as_str)?;
    let text = row.content.iter().find_map(|part| {
        (part.get("type").and_then(serde_json::Value::as_str) == Some("text"))
            .then(|| part.get("text").and_then(serde_json::Value::as_str))
            .flatten()
    })?;
    Some((call_id.to_owned(), answer_entries(text).unwrap_or_default()))
}

fn browser_pending_tool_result(call: &BrowserToolCall) -> bool {
    browser_first_result_text(call)
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|parsed| parsed.get("pending").and_then(serde_json::Value::as_bool))
        == Some(true)
}

/// Reconstruct the timed user-question projection facts representable in the
/// lossless browser rows. Admitted reply messages settle a pending timed call;
/// direct result answers settle immediately; otherwise an admitted/running timed
/// call remains answerable. Queued-but-unadmitted inbox entries are not present
/// in this transcript snapshot and remain an exactness gap.
fn browser_ask_question_inputs(
    snapshot: &BrowserTranscriptSnapshot,
) -> HashMap<String, AskQuestionInputs> {
    let mut replies = HashMap::new();
    for row in &snapshot.rows {
        if let BrowserTranscriptRow::Surface(surface) = row
            && let Some((call_id, answers)) = browser_surface_answer(surface)
        {
            replies.insert(call_id, answers);
        }
    }
    let mut out = HashMap::new();
    for row in &snapshot.rows {
        let BrowserTranscriptRow::Tool(tool_row) = row else {
            continue;
        };
        let mut calls = Vec::new();
        collect_browser_ask_calls(&tool_row.call, &mut calls);
        for call in calls {
            let first_result = browser_first_result_text(call);
            let direct = (call.phase == "result" && !call.is_error && call.error.is_none())
                .then(|| first_result.and_then(answer_entries))
                .flatten();
            let recovery_unknown = call
                .error
                .as_ref()
                .is_some_and(|error| error.code == "TOOL_OUTCOME_UNKNOWN");
            let continued =
                call.phase == "result" && (browser_pending_tool_result(call) || recovery_unknown);
            let reply = replies.get(&call.call_id).cloned();
            let (answerable, settled) = if let Some(answers) = direct {
                (false, Some(answers))
            } else if continued || call.phase == "start" {
                if let Some(answers) = reply {
                    (false, Some(answers))
                } else {
                    (true, None)
                }
            } else {
                // A terminal malformed/error result removes the question from
                // the oracle projection instead of leaving it answerable.
                continue;
            };
            out.insert(
                call.call_id.clone(),
                AskQuestionInputs {
                    answerable,
                    settled_answers: settled,
                    queued_reply: None,
                },
            );
        }
    }
    out
}

fn push_browser_tool(
    rows: &mut impl FnMut(Row),
    anchor_seq: f64,
    call: &BrowserToolCall,
    depth: usize,
    ask_inputs: Rc<HashMap<String, AskQuestionInputs>>,
) {
    let result_text = call
        .result_content
        .iter()
        .map(|part| {
            part.get("text")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| compact_json(part))
        })
        .collect::<Vec<_>>()
        .join("\n");
    rows(Row::Tool {
        // The oracle Tool conversation node anchors the complete recursive tree
        // at the lifecycle start, not at the root result time.
        seq: browser_seq(anchor_seq),
        call_id: call.call_id.clone(),
        name: call.name.clone(),
        phase: call.phase.clone(),
        depth,
        args_raw: call.args_raw.clone(),
        result_text,
        is_error: call.is_error,
        call: call.clone(),
        ask_inputs,
    });
    // Subcalls stay inside the root row. Oracle ToolCallBranch renders them in
    // the bordered nested container rather than as flat sibling transcript rows.
}

fn attachment_string(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    })
}

/// Partition user/steering content exactly like the oracle `contentParts`:
/// only `type:text` contributes prose (joined without a separator), valid
/// image/file blocks become ordered attachments, and every other block stays
/// in the bubble's explicit extra-block area. Event-level transport metadata
/// is never a fallback prose document.
fn browser_user_content(row: &BrowserSurfaceRow) -> PreparedUserContent {
    let mut texts = Vec::new();
    let mut attachments = Vec::new();
    let mut extra_blocks = Vec::new();
    for block in &row.content {
        let kind = block.get("type").and_then(serde_json::Value::as_str);
        if kind == Some("text") {
            if let Some(text) = block.get("text").and_then(serde_json::Value::as_str) {
                texts.push(text.to_owned());
                continue;
            }
        } else if kind == Some("image") {
            if let Some(image) = block.get("attachment") {
                attachments.push(PreparedUserAttachment::Image {
                    image: image.clone(),
                });
                continue;
            }
        } else if kind == Some("file") {
            if let Some(file) = block.get("attachment") {
                let name = attachment_string(file, &["name", "fileName", "filename", "path"])
                    .unwrap_or_default();
                let bytes = file
                    .get("bytes")
                    .and_then(serde_json::Value::as_u64)
                    .or_else(|| file.get("size").and_then(serde_json::Value::as_u64))
                    .unwrap_or(0);
                attachments.push(PreparedUserAttachment::File {
                    file: PreparedUserFile { name, bytes },
                });
                continue;
            }
        }
        extra_blocks.push(block.clone());
    }
    PreparedUserContent {
        text: texts.join(""),
        attachments,
        extra_blocks,
        reference_labels: Vec::new(),
    }
}

/// Extract only oracle content-part prose. Event-level transport metadata is
/// never a fallback prose document.
fn surface_content_text(row: &BrowserSurfaceRow) -> String {
    row.content
        .iter()
        .filter(|part| part.get("type").and_then(serde_json::Value::as_str) == Some("text"))
        .filter_map(|part| part.get("text").and_then(serde_json::Value::as_str))
        .collect::<Vec<_>>()
        .join("")
}

/// Display text for non-user surface notices without serializing transport
/// payloads into the transcript. Structured command/compaction rows are
/// handled before this fallback.
fn surface_notice_text(row: &BrowserSurfaceRow) -> String {
    let content = surface_content_text(row);
    if !content.is_empty() {
        return content;
    }
    row.data
        .as_ref()
        .and_then(|data| {
            data.get("message")
                .or_else(|| data.get("error"))
                .or_else(|| data.get("text"))
        })
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| row.kind.clone())
}

fn json_u64(value: Option<&serde_json::Value>) -> Option<u64> {
    value.and_then(serde_json::Value::as_u64)
}

fn compaction_progress(value: Option<&serde_json::Value>) -> Option<CompactionProgress> {
    match value?.get("status").and_then(serde_json::Value::as_str) {
        Some("running") => Some(CompactionProgress::Running),
        Some("interrupted") => Some(CompactionProgress::Interrupted),
        Some("ended") => Some(CompactionProgress::Ended {
            error: value?
                .get("error")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned),
        }),
        _ => None,
    }
}

/// Project the lossless browser transcript into native display rows. Unlike
/// [`rows`], this path does not collapse tool calls into process summaries.
/// Assistant request/provider/usage/timing facts stay in typed statistics,
/// turn-tail, and running-status surfaces rather than transcript text.
fn push_browser_row(
    out: &mut impl FnMut(Row),
    row: &BrowserTranscriptRow,
    lang: &str,
    ask_inputs: &Rc<HashMap<String, AskQuestionInputs>>,
) {
    match row {
        BrowserTranscriptRow::Assistant(row) => {
            for (block_index, block) in row.blocks.iter().enumerate() {
                match block {
                    BrowserAssistantBlock::Text { text } if !text.trim().is_empty() => {
                        out(Row::Assistant {
                            seq: browser_seq(row.anchor_seq),
                            text: text.clone(),
                            streaming: row.status == "running",
                        });
                    }
                    BrowserAssistantBlock::Reasoning { text } if !text.trim().is_empty() => {
                        out(Row::Reasoning {
                            seq: browser_seq(row.anchor_seq),
                            key: format!("{}:{block_index}", row.key),
                            text: text.clone(),
                            streaming: row.status == "running",
                            language: lang.to_owned(),
                        });
                    }
                    // Assistant usage/timing/request/provider facts stay in the
                    // lossless browser row for StatsPills, usage panels, and
                    // trajectory inspection; they are not transcript prose.
                    _ => {}
                }
            }
        }
        BrowserTranscriptRow::Tool(row) => {
            push_browser_tool(out, row.anchor_seq, &row.call, 0, ask_inputs.clone())
        }
        BrowserTranscriptRow::Turn(row) => out(Row::TurnProcess {
            seq: browser_seq(row.anchor_seq),
            row: Box::new(row.clone()),
        }),
        BrowserTranscriptRow::Surface(row) => {
            let seq = browser_seq(row.seq);
            match row.kind.as_str() {
                "user" | "steering" => out(Row::User {
                    seq,
                    content: browser_user_content(row),
                }),
                "context" => {
                    let body = surface_content_text(row)
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    let recall = row
                        .data
                        .as_ref()
                        .and_then(|data| data.get("producer"))
                        .and_then(serde_json::Value::as_str)
                        == Some("recall");
                    let title = if recall {
                        t(lang, "message.contextRecall", &[])
                    } else {
                        t(lang, "message.contextInjection", &[])
                    };
                    out(Row::Notice {
                        seq,
                        text: if body.is_empty() {
                            title
                        } else {
                            format!("{title} {body}")
                        },
                    });
                }
                "system-prompt" => {
                    let update = row
                        .data
                        .as_ref()
                        .and_then(|data| data.get("update"))
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false);
                    out(Row::SystemPrompt {
                        seq,
                        text: surface_content_text(row),
                        update,
                    });
                }
                "compaction" => out(Row::Compaction {
                    seq,
                    summary_event_seq: row
                        .data
                        .as_ref()
                        .and_then(|data| json_u64(data.get("summaryEventSeq"))),
                    shadowed_item_count: row
                        .data
                        .as_ref()
                        .and_then(|data| json_u64(data.get("shadowedItemCount"))),
                    shadowed_token_count: row
                        .data
                        .as_ref()
                        .and_then(|data| json_u64(data.get("shadowedTokenCount"))),
                    progress: compaction_progress(
                        row.data.as_ref().and_then(|data| data.get("progress")),
                    ),
                    manual: false,
                    fallback_summary: None,
                }),
                "manual-compaction" | "command" => {
                    let data = row.data.as_ref();
                    let compaction = data.and_then(|data| data.get("compaction"));
                    if row.kind == "manual-compaction"
                        && compaction.is_some_and(|value| !value.is_null())
                    {
                        let outcome_text = data
                            .and_then(|data| data.get("outcome"))
                            .and_then(|outcome| outcome.get("text"))
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned);
                        out(Row::Compaction {
                            seq,
                            summary_event_seq: compaction
                                .and_then(|data| json_u64(data.get("summaryEventSeq"))),
                            shadowed_item_count: compaction
                                .and_then(|data| json_u64(data.get("shadowedItemCount"))),
                            shadowed_token_count: compaction
                                .and_then(|data| json_u64(data.get("shadowedTokenCount"))),
                            progress: None,
                            manual: true,
                            fallback_summary: outcome_text,
                        });
                    } else {
                        let name = data
                            .and_then(|data| data.get("name"))
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned);
                        let outcome = data.and_then(|data| data.get("outcome"));
                        let outcome_present = outcome.is_some_and(|value| !value.is_null());
                        let success = outcome
                            .and_then(|outcome| outcome.get("success"))
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false);
                        let text = outcome
                            .and_then(|outcome| outcome.get("text"))
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned);
                        let compact = name.as_deref() == Some("compact");
                        let summary = if !outcome_present {
                            if compact {
                                t(lang, "message.compaction.running", &[])
                            } else {
                                t(lang, "command.running", &[])
                            }
                        } else {
                            text.clone().unwrap_or_else(|| {
                                if success {
                                    t(lang, "command.done", &[])
                                } else {
                                    t(lang, "command.failed", &[])
                                }
                            })
                        };
                        out(Row::Command {
                            seq,
                            title: name.unwrap_or_else(|| t(lang, "command.title", &[])),
                            summary,
                            state: if !outcome_present {
                                "running".into()
                            } else if success {
                                "ok".into()
                            } else {
                                "error".into()
                            },
                            body: text.filter(|text| text.contains('\n')),
                        });
                    }
                }
                "turn-error" => out(Row::Error {
                    seq,
                    text: row
                        .data
                        .as_ref()
                        .and_then(|data| data.get("message"))
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned)
                        .unwrap_or_else(|| t(lang, "message.turnError", &[])),
                }),
                "turn-max-tokens" => out(Row::Notice {
                    seq,
                    text: t(lang, "message.maxTokens", &[]),
                }),
                "model-retry" => out(Row::Notice {
                    seq,
                    text: t(lang, "message.retry.started", &[]),
                }),
                _ => {
                    // The oracle fallback is the localized event type only.
                    // Rows without the assembler's durable append-surface proof
                    // are control/projection state and must not become text.
                    if row.unknown_append_surface {
                        out(Row::Notice {
                            seq,
                            text: t(
                                lang,
                                "message.unknownSurface",
                                &[("type", row.kind.as_str())],
                            ),
                        });
                    }
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
struct BrowserTurnFacts {
    key: String,
    status_closed: bool,
    always_open: bool,
    end_seq: Option<f64>,
    start_seq: Option<f64>,
    control_anchor_seq: f64,
    process_start_seq: f64,
    answer_anchor_seq: Option<f64>,
    input_seqs: Vec<f64>,
}

fn browser_interleaved_input(facts: &BrowserTurnFacts) -> bool {
    let mut opening_human_anchor: Option<f64> = None;
    for seq in &facts.input_seqs {
        if facts
            .start_seq
            .is_some_and(|start| facts.control_anchor_seq == start)
            || *seq < facts.control_anchor_seq
        {
            opening_human_anchor =
                Some(opening_human_anchor.map_or(*seq, |anchor| anchor.max(*seq)));
        }
    }
    facts
        .input_seqs
        .iter()
        .any(|seq| opening_human_anchor.is_none_or(|opening| *seq > opening))
}

fn collect_browser_turn_facts(rows: &[BrowserTranscriptRow]) -> HashMap<u32, BrowserTurnFacts> {
    let mut facts: HashMap<u32, BrowserTurnFacts> = rows
        .iter()
        .filter_map(|row| {
            let BrowserTranscriptRow::Turn(row) = row else {
                return None;
            };
            let end_reason = browser_turn_end_reason(row);
            Some((
                row.turn,
                BrowserTurnFacts {
                    key: row.key.clone(),
                    status_closed: row.status == "closed",
                    always_open: row.status == "open"
                        || matches!(
                            end_reason,
                            Some(
                                ChatTurnEndReason::Aborted
                                    | ChatTurnEndReason::Interrupted
                                    | ChatTurnEndReason::Error
                            )
                        ),
                    end_seq: row.end_seq,
                    start_seq: row.start_seq,
                    control_anchor_seq: row.control_anchor_seq,
                    process_start_seq: row.process_start_seq,
                    answer_anchor_seq: row.answer_anchor_seq,
                    input_seqs: Vec::new(),
                },
            ))
        })
        .collect();
    for row in rows {
        let BrowserTranscriptRow::Surface(surface) = row else {
            continue;
        };
        if !matches!(surface.kind.as_str(), "user" | "steering") {
            continue;
        }
        if let Some(fact) = facts.values_mut().find(|fact| {
            fact.start_seq.is_none_or(|start| surface.seq >= start)
                && fact.end_seq.is_none_or(|end| surface.seq <= end)
        }) {
            fact.input_seqs.push(surface.seq);
        }
    }
    for fact in facts.values_mut() {
        fact.input_seqs.sort_by(|left, right| left.total_cmp(right));
        fact.always_open = fact.always_open || browser_interleaved_input(fact);
    }
    facts
}

fn browser_fact_contains_process_seq(
    facts: &BrowserTurnFacts,
    seq: f64,
    before_answer: bool,
) -> bool {
    seq >= facts.process_start_seq
        && facts.end_seq.is_none_or(|end| seq <= end)
        && (!before_answer || facts.answer_anchor_seq.is_none_or(|answer| seq < answer))
}

fn browser_fact_at_seq<'a>(
    facts: &'a HashMap<u32, BrowserTurnFacts>,
    seq: f64,
    before_answer: bool,
) -> Option<(u32, &'a BrowserTurnFacts)> {
    facts
        .iter()
        .find(|(_, fact)| browser_fact_contains_process_seq(fact, seq, before_answer))
        .map(|(turn, fact)| (*turn, fact))
}

const BROWSER_LIVE_TOOL_DETAIL_KEYS: &[&str] = &[
    "title",
    "description",
    "objective",
    "task",
    "task_name",
    "name",
    "question",
    "questions",
    "prompt",
    "message",
    "command",
    "cmd",
    "queries",
    "query",
    "pattern",
    "url",
    "uri",
    "file_path",
    "path",
    "target",
    "action",
    "status",
];

fn browser_detail_value(key: &str, value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => normalize_live_text(text),
        serde_json::Value::Array(items) if key == "questions" => items
            .iter()
            .filter_map(|item| item.get("question").and_then(serde_json::Value::as_str))
            .map(normalize_live_text)
            .find(|detail| !detail.is_empty())
            .unwrap_or_default(),
        serde_json::Value::Array(items) if items.iter().all(serde_json::Value::is_string) => {
            normalize_live_text(
                &items
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        }
        _ => String::new(),
    }
}

/// Oracle live-detail key priority over the lossless browser argument payload.
fn browser_live_tool_detail(call: &crate::browser::BrowserToolCall) -> String {
    if let Some(args) =
        dsh_client_ui_core::conversation::records::partial_json_object(&call.args_raw)
    {
        if let Some(detail) = BROWSER_LIVE_TOOL_DETAIL_KEYS
            .iter()
            .filter_map(|key| args.get(*key).map(|value| browser_detail_value(key, value)))
            .find(|detail| !detail.is_empty())
        {
            return detail;
        }
    }
    // A started call has sealed arguments, so the oracle falls back to the tool
    // name. While preparing, a later high-priority field can still arrive.
    (call.phase != "preparing")
        .then(|| normalize_live_text(&call.name))
        .unwrap_or_default()
}

fn increment_browser_activity(counts: &mut Vec<ProcessActivityCount>, kind: ProcessActivity) {
    match counts.iter_mut().find(|entry| entry.kind == kind) {
        Some(entry) => entry.count += 1,
        None => counts.push(ProcessActivityCount { kind, count: 1 }),
    }
}

fn visit_browser_process_tool(
    call: &crate::browser::BrowserToolCall,
    summary: &mut ProcessActivitySummary,
    seen: &mut HashSet<String>,
    running_time: &mut f64,
) {
    if !seen.insert(call.call_id.clone()) {
        return;
    }
    // A window-truncated settled root has no paired call head in the oracle and
    // contributes neither its category nor a live detail.
    let head = if call.phase == "result" {
        call.call.as_ref().map(|head| head.name.as_str())
    } else {
        Some(call.name.as_str())
    };
    if let Some(name) = head {
        let kind = activity(name);
        increment_browser_activity(&mut summary.counts, kind);
        if call.phase != "result" && call.time >= *running_time {
            *running_time = call.time;
            summary.running = Some(kind);
            summary.preparing = call.phase == "preparing";
            summary.running_detail = browser_live_tool_detail(call);
        }
    }
    for child in &call.sub_calls {
        visit_browser_process_tool(child, summary, seen, running_time);
    }
}

fn latest_browser_reasoning_detail(members: &[Row]) -> String {
    for row in members.iter().rev() {
        let Row::Reasoning {
            text,
            streaming: true,
            ..
        } = row
        else {
            continue;
        };
        let cleaned = reasoning_text(text);
        let bytes = cleaned.as_bytes();
        let mut paragraph_start = 0usize;
        let mut latest = String::new();
        while paragraph_start <= cleaned.len() {
            let mut paragraph_end = cleaned.len();
            let mut separator_end = cleaned.len();
            let mut scan = paragraph_start;
            while scan + 1 < cleaned.len() {
                if bytes[scan] == b'\n' {
                    let mut end = scan + 1;
                    while end < cleaned.len() && matches!(bytes[end], b'\t' | b' ' | b'\r' | b'\n')
                    {
                        end += 1;
                    }
                    if end > scan + 1 && bytes[end - 1] == b'\n' {
                        paragraph_end = scan;
                        separator_end = end;
                        break;
                    }
                }
                scan += 1;
            }
            let paragraph = cleaned[paragraph_start..paragraph_end].replace("**", "");
            let detail = normalize_live_text(&paragraph);
            if !detail.is_empty() {
                latest = detail;
            }
            if separator_end == cleaned.len() {
                break;
            }
            paragraph_start = separator_end;
        }
        if !latest.is_empty() {
            return latest;
        }
    }
    String::new()
}

/// Oracle `processActivity` over browser member rows: distinct recursive calls,
/// latest running call, reasoning detail, and context-only categorization.
fn browser_process_summary(
    members: &[Row],
    context_members: usize,
    non_context_members: usize,
) -> ProcessActivitySummary {
    let mut summary = ProcessActivitySummary::default();
    let mut seen = HashSet::new();
    let mut running_time = f64::NEG_INFINITY;
    for member in members {
        if let Row::Tool { call, .. } = member {
            visit_browser_process_tool(call, &mut summary, &mut seen, &mut running_time);
        }
    }
    if summary.running.is_none() {
        summary.running_detail = latest_browser_reasoning_detail(members);
    }
    if context_members > 0 && non_context_members == 0 {
        increment_browser_activity(&mut summary.counts, ProcessActivity::Context);
    }
    summary.counts.sort_by(|a, b| b.count.cmp(&a.count));
    summary
}

#[derive(Debug)]
struct PendingBrowserProcess {
    first_key: String,
    first_part: Option<&'static str>,
    seq: u64,
    turn: u32,
    turn_disclosure_key: Option<String>,
    turn_always_open: bool,
    turn_closed: bool,
    members: Vec<Row>,
    context_members: usize,
    non_context_members: usize,
}

struct BrowserProcessGrouper<'a> {
    facts: HashMap<u32, BrowserTurnFacts>,
    ask_inputs: Rc<HashMap<String, AskQuestionInputs>>,
    lang: &'a str,
    pending: Option<PendingBrowserProcess>,
}

impl<'a> BrowserProcessGrouper<'a> {
    fn new(snapshot: &BrowserTranscriptSnapshot, lang: &'a str) -> Self {
        Self {
            facts: collect_browser_turn_facts(&snapshot.rows),
            ask_inputs: Rc::new(browser_ask_question_inputs(snapshot)),
            lang,
            pending: None,
        }
    }

    fn tool_membership(&self, row: &crate::browser::BrowserToolRow) -> (bool, u32) {
        if row.call.turn != 0 {
            if let Some(facts) = self.facts.get(&row.call.turn) {
                return (
                    browser_fact_contains_process_seq(facts, row.anchor_seq, true),
                    row.call.turn,
                );
            }
            return (true, row.call.turn);
        }
        if let Some((turn, _)) = browser_fact_at_seq(&self.facts, row.anchor_seq, true) {
            return (true, turn);
        }
        // Exact settled rows can carry zero turn coordinates in a partial
        // window. Keep them process members so window truncation does not split
        // the visible run merely because the head event is outside the window.
        (true, self.pending.as_ref().map_or(0, |group| group.turn))
    }

    fn context_membership(&self, row: &crate::browser::BrowserSurfaceRow) -> (bool, u32) {
        if row.kind != "context" {
            return (false, 0);
        }
        if let Some((turn, _)) = browser_fact_at_seq(&self.facts, row.seq, true) {
            return (true, turn);
        }
        (self.facts.is_empty(), 0)
    }

    fn reasoning_membership(&self, row: &crate::browser::BrowserAssistantRow) -> (bool, u32) {
        if let Some(facts) = self.facts.get(&row.turn) {
            // Unlike tool/context members, reasoning in the answer Step joins
            // the process while its reply becomes the independent response row.
            return (
                row.anchor_seq >= facts.process_start_seq
                    && facts.end_seq.is_none_or(|end| row.anchor_seq <= end),
                row.turn,
            );
        }
        (true, row.turn)
    }

    fn add_member(
        &mut self,
        first_key: &str,
        first_part: Option<&'static str>,
        seq: u64,
        turn: u32,
        members: Vec<Row>,
        context: bool,
    ) -> Option<Row> {
        let flushed = if self
            .pending
            .as_ref()
            .is_some_and(|group| group.turn != turn)
        {
            self.flush(true)
        } else {
            None
        };
        if self.pending.is_none() {
            let facts = self.facts.get(&turn);
            self.pending = Some(PendingBrowserProcess {
                first_key: first_key.to_owned(),
                first_part,
                seq,
                turn,
                turn_disclosure_key: facts.map(|facts| format!("turn-process:{}", facts.key)),
                turn_always_open: facts.is_some_and(|facts| facts.always_open),
                turn_closed: facts.is_some_and(|facts| facts.status_closed),
                members: Vec::new(),
                context_members: 0,
                non_context_members: 0,
            });
        }
        if let Some(group) = self.pending.as_mut() {
            if context {
                group.context_members += 1;
            } else {
                group.non_context_members += 1;
            }
            group.members.extend(members);
        }
        flushed
    }

    fn flush(&mut self, closed: bool) -> Option<Row> {
        let group = self.pending.take()?;
        let mut summary = browser_process_summary(
            &group.members,
            group.context_members,
            group.non_context_members,
        );
        let effective_closed = closed || group.turn_closed;
        if effective_closed {
            summary.running = None;
            summary.running_detail.clear();
            summary.preparing = false;
        }
        let activity = if effective_closed {
            summary.counts.first().map(|count| count.kind)
        } else {
            summary.running
        };
        let mut title = if effective_closed {
            process_title(&summary, self.lang)
        } else {
            running_title(&summary, self.lang)
                .unwrap_or_else(|| t(self.lang, "message.stepProcess.thinking", &[]))
        };
        if !effective_closed && !summary.running_detail.is_empty() {
            title.push_str(&t(self.lang, "message.turnProcess.separator", &[]));
            title.push_str(&summary.running_detail);
        }
        let key = serde_json::to_string(&serde_json::json!([
            "process",
            group.first_key,
            group.first_part,
        ]))
        .unwrap_or_else(|_| format!("process:{}", group.first_key));
        Some(Row::ProcessGroup {
            seq: group.seq,
            key,
            turn: group.turn,
            turn_disclosure_key: group.turn_disclosure_key,
            turn_always_open: group.turn_always_open,
            closed: effective_closed,
            title,
            activity,
            running: !effective_closed,
            members: group.members,
        })
    }

    fn convert_boundary(&self, row: &BrowserTranscriptRow) -> Vec<Row> {
        let mut rows = Vec::new();
        push_browser_row(&mut |row| rows.push(row), row, self.lang, &self.ask_inputs);
        rows
    }

    fn accept(&mut self, row: &BrowserTranscriptRow) -> Vec<Row> {
        let mut out = Vec::new();
        match row {
            BrowserTranscriptRow::Assistant(assistant) => {
                let (reasoning_member, turn) = self.reasoning_membership(assistant);
                for converted in self.convert_boundary(row) {
                    let reasoning_key = match &converted {
                        Row::Reasoning { key, .. } => Some(key.clone()),
                        _ => None,
                    };
                    match converted {
                        Row::Reasoning { .. } if reasoning_member => {
                            let seq = converted.seq();
                            let part = Some("reasoning");
                            let key = reasoning_key.expect("reasoning rows carry a key");
                            if let Some(group) =
                                self.add_member(&key, part, seq, turn, vec![converted], false)
                            {
                                out.push(group);
                            }
                        }
                        Row::Reasoning { .. } => {
                            if let Some(group) = self.flush(true) {
                                out.push(group);
                            }
                            out.push(converted);
                        }
                        Row::Assistant { .. } => {
                            if let Some(group) = self.flush(true) {
                                out.push(group);
                            }
                            out.push(converted);
                        }
                        other => out.push(other),
                    }
                }
            }
            BrowserTranscriptRow::Tool(tool_row) => {
                let (member, turn) = self.tool_membership(tool_row);
                if member {
                    let mut members = Vec::new();
                    push_browser_tool(
                        &mut |row| members.push(row),
                        tool_row.anchor_seq,
                        &tool_row.call,
                        0,
                        self.ask_inputs.clone(),
                    );
                    if let Some(group) = self.add_member(
                        &tool_row.key,
                        None,
                        browser_seq(tool_row.anchor_seq),
                        turn,
                        members,
                        false,
                    ) {
                        out.push(group);
                    }
                } else {
                    if let Some(group) = self.flush(true) {
                        out.push(group);
                    }
                    out.extend(self.convert_boundary(row));
                }
            }
            BrowserTranscriptRow::Surface(surface) => {
                let (member, turn) = self.context_membership(surface);
                if member {
                    let members = self.convert_boundary(row);
                    if let Some(group) = self.add_member(
                        &surface.key,
                        None,
                        browser_seq(surface.seq),
                        turn,
                        members,
                        true,
                    ) {
                        out.push(group);
                    }
                } else {
                    if let Some(group) = self.flush(true) {
                        out.push(group);
                    }
                    out.extend(self.convert_boundary(row));
                }
            }
            BrowserTranscriptRow::Turn(_) => {
                if let Some(group) = self.flush(true) {
                    out.push(group);
                }
                out.extend(self.convert_boundary(row));
            }
        }
        out
    }

    fn finish(&mut self) -> Vec<Row> {
        self.flush(false).into_iter().collect()
    }
}

fn browser_rows_uncapped(snapshot: &BrowserTranscriptSnapshot, lang: &str) -> Vec<Row> {
    let mut out = Vec::new();
    let mut grouper = BrowserProcessGrouper::new(snapshot, lang);
    for row in &snapshot.rows {
        out.extend(grouper.accept(row));
    }
    out.extend(grouper.finish());
    out
}

fn truncate_within_budget(text: &mut String, max_bytes: usize) {
    let mut end = max_bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

fn clip_budget(text: &mut String, max_bytes: usize) {
    if text.len() <= max_bytes {
        return;
    }
    const ELLIPSIS_BYTES: usize = 3;
    if max_bytes <= ELLIPSIS_BYTES {
        truncate_within_budget(text, max_bytes);
        return;
    }
    truncate_within_budget(text, max_bytes - ELLIPSIS_BYTES);
    text.push('…');
}

fn clip_turn_tail_blocks(blocks: &mut Vec<ChatAssistantBlock>, max_bytes: usize) {
    let mut remaining = max_bytes;
    let mut kept = Vec::new();
    for block in std::mem::take(blocks) {
        let ChatAssistantBlock::Text { mut text } = block else {
            continue;
        };
        clip_budget(&mut text, remaining);
        remaining = remaining.saturating_sub(text.len());
        if !text.is_empty() {
            kept.push(ChatAssistantBlock::Text { text });
        }
    }
    *blocks = kept;
}

/// Apply the display payload budget to one row. Turn-tail footers keep only
/// the text blocks their copy action consumes; durable non-text content stays
/// in the Session event window rather than being duplicated into the footer.
pub fn enforce_row_budget(row: &mut Row, max_item_bytes: usize) {
    let field_budget = (max_item_bytes / 8).max(256);
    match row {
        Row::User { content, .. } => {
            clip_budget(&mut content.text, field_budget);
        }
        Row::Assistant { text, .. } => {
            clip_budget(text, field_budget);
        }
        Row::Tool {
            args_raw,
            result_text,
            ..
        } => {
            clip_budget(args_raw, field_budget);
            clip_budget(result_text, field_budget);
        }
        Row::Reasoning { text, .. }
        | Row::Notice { text, .. }
        | Row::SystemPrompt { text, .. }
        | Row::Error { text, .. } => {
            clip_budget(text, field_budget);
        }
        Row::Command {
            title,
            summary,
            body,
            ..
        } => {
            clip_budget(title, field_budget);
            clip_budget(summary, field_budget);
            if let Some(body) = body {
                clip_budget(body, field_budget);
            }
        }
        Row::Compaction {
            progress,
            fallback_summary,
            ..
        } => {
            if let Some(CompactionProgress::Ended { error: Some(error) }) = progress {
                clip_budget(error, field_budget);
            }
            if let Some(fallback_summary) = fallback_summary {
                clip_budget(fallback_summary, field_budget);
            }
        }
        Row::TurnTail { data, .. } => {
            let data = data.as_mut();
            if let Some(closing) = data.closing.as_mut() {
                closing.usage = None;
                clip_turn_tail_blocks(&mut closing.blocks, field_budget);
                if let Some(final_node) = closing.final_node.as_mut() {
                    final_node.usage = None;
                    final_node.blocks.clear();
                }
            }
        }
        Row::ProcessGroup { title, members, .. } => {
            clip_budget(title, field_budget);
            for member in members.iter_mut() {
                enforce_row_budget(member, max_item_bytes);
            }
            while members.len() > 1
                && members.iter().map(row_resident_bytes).sum::<usize>() > max_item_bytes
            {
                members.remove(0);
            }
        }
        Row::Process { .. }
        | Row::TurnProcess { .. }
        | Row::RunningStatus { .. }
        | Row::TurnStatus { .. } => {}
    }
}

fn json_resident_bytes(value: &serde_json::Value) -> usize {
    std::mem::size_of::<serde_json::Value>()
        + match value {
            serde_json::Value::String(text) => text.len(),
            serde_json::Value::Array(items) => items.iter().map(json_resident_bytes).sum(),
            serde_json::Value::Object(entries) => entries
                .iter()
                .map(|(key, value)| key.len() + json_resident_bytes(value))
                .sum(),
            _ => 0,
        }
}

fn chat_assistant_block_resident_bytes(block: &ChatAssistantBlock) -> usize {
    std::mem::size_of::<ChatAssistantBlock>()
        + match block {
            ChatAssistantBlock::Text { text } | ChatAssistantBlock::Reasoning { text } => {
                text.len()
            }
            ChatAssistantBlock::Image { attachment } => json_resident_bytes(attachment),
            ChatAssistantBlock::ToolCall {
                call_id,
                name,
                args_raw,
            } => call_id.len() + name.len() + args_raw.len(),
            ChatAssistantBlock::Other { block } => json_resident_bytes(block),
        }
}

fn assistant_message_resident_bytes(message: &AssistantMessageNode) -> usize {
    std::mem::size_of::<AssistantMessageNode>()
        + message.message_id.as_ref().map_or(0, String::len)
        + message
            .blocks
            .iter()
            .map(chat_assistant_block_resident_bytes)
            .sum::<usize>()
        + message.usage.as_ref().map_or(0, json_resident_bytes)
        + message
            .provider_metadata
            .as_ref()
            .map_or(0, |provider| provider.provider.len() + provider.model.len())
        + message.request_config.as_ref().map_or(0, |config| {
            config.provider.len()
                + config.model.len()
                + config.purpose.as_ref().map_or(0, String::len)
                + config.thinking.as_ref().map_or(0, String::len)
                + config.reasoning_effort.as_ref().map_or(0, String::len)
                + config.stop.iter().map(String::len).sum::<usize>()
        })
}

fn assistant_chat_resident_bytes(assistant: &AssistantChatData) -> usize {
    std::mem::size_of::<AssistantChatData>()
        + assistant
            .blocks
            .iter()
            .map(chat_assistant_block_resident_bytes)
            .sum::<usize>()
        + assistant.usage.as_ref().map_or(0, json_resident_bytes)
        + assistant
            .final_node
            .as_ref()
            .map_or(0, assistant_message_resident_bytes)
}

fn turn_tail_resident_bytes(data: &TurnTailChatData) -> usize {
    std::mem::size_of::<TurnTailChatData>()
        + data
            .closing
            .as_ref()
            .map_or(0, assistant_chat_resident_bytes)
        + data.token_usage.as_ref().map_or(0, |usage| {
            usage.routes.as_ref().map_or(0, |routes| {
                routes
                    .iter()
                    .map(|route| route.provider.len() + route.model.len())
                    .sum()
            })
        })
}

fn browser_tool_call_resident_bytes(call: &BrowserToolCall) -> usize {
    std::mem::size_of::<BrowserToolCall>()
        + call.call_id.len()
        + call.parent_call_id.as_ref().map_or(0, String::len)
        + call.name.len()
        + call.phase.len()
        + call.args_raw.len()
        + call
            .call
            .as_ref()
            .map_or(0, |head| head.name.len() + head.args_raw.len())
        + call
            .result_content
            .iter()
            .map(json_resident_bytes)
            .sum::<usize>()
        + call.error.as_ref().map_or(0, |error| {
            error.name.len() + error.code.len() + error.reason.as_ref().map_or(0, String::len)
        })
        + call.meta.as_ref().map_or(0, json_resident_bytes)
        + call
            .sub_calls
            .iter()
            .map(browser_tool_call_resident_bytes)
            .sum::<usize>()
}

/// Approximate resident cost of one projected row, including payload strings
/// retained by the row but excluding renderer-owned element state.
pub fn row_resident_bytes(row: &Row) -> usize {
    let text_bytes = match row {
        Row::User { content, .. } => {
            content.text.len()
                + content
                    .attachments
                    .iter()
                    .map(|attachment| match attachment {
                        PreparedUserAttachment::Image { image } => json_resident_bytes(image),
                        PreparedUserAttachment::File { file } => file.name.len() + 8,
                    })
                    .sum::<usize>()
                + content
                    .extra_blocks
                    .iter()
                    .map(json_resident_bytes)
                    .sum::<usize>()
        }
        Row::Assistant { text, .. } => text.len(),
        Row::Reasoning { text, language, .. } => text.len() + language.len(),
        Row::Notice { text, .. } | Row::SystemPrompt { text, .. } | Row::Error { text, .. } => {
            text.len()
        }
        Row::Process { title, running, .. } => {
            title.len() + running.as_ref().map_or(0, String::len)
        }
        Row::ProcessGroup {
            key,
            title,
            members,
            ..
        } => key.len() + title.len() + members.iter().map(row_resident_bytes).sum::<usize>(),
        Row::Tool {
            args_raw,
            result_text,
            call,
            ..
        } => args_raw.len() + result_text.len() + browser_tool_call_resident_bytes(call),
        Row::Compaction {
            progress,
            fallback_summary,
            ..
        } => {
            fallback_summary.as_ref().map_or(0, String::len)
                + match progress {
                    Some(CompactionProgress::Ended { error: Some(error) }) => error.len(),
                    _ => 0,
                }
        }
        Row::Command {
            title,
            summary,
            body,
            ..
        } => title.len() + summary.len() + body.as_ref().map_or(0, String::len),
        Row::RunningStatus { .. } | Row::TurnProcess { .. } => 0,
        Row::TurnStatus {
            label, duration, ..
        } => label.len() + duration.iter().map(|part| part.text.len()).sum::<usize>(),
        Row::TurnTail { data, .. } => turn_tail_resident_bytes(data),
    };
    std::mem::size_of::<Row>() + text_bytes
}

/// Project rows with a hard per-item byte ceiling. The shell combines this
/// with count and total-byte residency limits so transcript memory cannot grow
/// with unbounded result or metadata payloads.
pub fn browser_rows(snapshot: &BrowserTranscriptSnapshot, lang: &str) -> Vec<Row> {
    browser_rows_within(snapshot, lang, 64 * 1024)
}

pub fn browser_rows_within(
    snapshot: &BrowserTranscriptSnapshot,
    lang: &str,
    max_item_bytes: usize,
) -> Vec<Row> {
    let mut rows = browser_rows_uncapped(snapshot, lang);
    for row in &mut rows {
        enforce_row_budget(row, max_item_bytes);
    }
    rows
}

/// Shell-owned interaction binding for one compaction marker. The callback is
/// asynchronous in the shell; the row itself only starts the gesture and renders
/// the current epoch state.
#[derive(Clone)]
pub struct CompactionRowBinding {
    pub available: bool,
    pub interaction: CompactionInteractionState,
    pub open: RowCallback,
}

/// Compatibility disclosure store for the legacy browser-row adapter.
///
/// The GPUI shell currently renders rows through a pure list callback and does
/// not yet pass the Chat store into this adapter. Keep expansion state bounded
/// here so rows remain interactive; keys are stable row/call identities and the
/// store is an adapter seam rather than transcript data.
#[derive(Default)]
struct LegacyRowDisclosures {
    open: HashSet<String>,
    order: VecDeque<String>,
}

static LEGACY_ROW_DISCLOSURES: LazyLock<Mutex<LegacyRowDisclosures>> =
    LazyLock::new(|| Mutex::new(LegacyRowDisclosures::default()));

thread_local! {
    static PROCESS_SCROLL_HANDLES: RefCell<HashMap<String, ScrollHandle>> =
        RefCell::new(HashMap::new());
    static PROCESS_SCROLL_INITIAL: RefCell<HashMap<String, &'static str>> =
        RefCell::new(HashMap::new());
}

fn process_scroll_handle(key: &str) -> ScrollHandle {
    PROCESS_SCROLL_HANDLES.with(|handles| {
        handles
            .borrow_mut()
            .entry(key.to_owned())
            .or_insert_with(ScrollHandle::new)
            .clone()
    })
}

fn mark_process_scroll_initial(key: &str, position: &'static str) {
    PROCESS_SCROLL_INITIAL.with(|initial| {
        initial.borrow_mut().insert(key.to_owned(), position);
    });
}

fn take_process_scroll_initial(key: &str) -> Option<&'static str> {
    PROCESS_SCROLL_INITIAL.with(|initial| initial.borrow_mut().remove(key))
}

fn clear_process_scroll(key: &str) {
    PROCESS_SCROLL_HANDLES.with(|handles| {
        handles.borrow_mut().remove(key);
    });
    PROCESS_SCROLL_INITIAL.with(|initial| {
        initial.borrow_mut().remove(key);
    });
}

fn legacy_disclosures() -> std::sync::MutexGuard<'static, LegacyRowDisclosures> {
    LEGACY_ROW_DISCLOSURES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn legacy_row_open(key: &str) -> bool {
    legacy_disclosures().open.contains(key)
}

fn close_legacy_row(key: &str) {
    if key.starts_with("process-group:") {
        clear_process_scroll(key);
    }
    let mut disclosures = legacy_disclosures();
    disclosures.open.remove(key);
    disclosures.order.retain(|candidate| candidate != key);
}

fn close_legacy_member_disclosures(rows: &[Row]) {
    for row in rows {
        match row {
            Row::Reasoning { key, .. } => close_legacy_row(key),
            Row::Tool { call_id, depth, .. } => {
                close_legacy_row(&format!("tool:{call_id}:{depth}"));
            }
            Row::ProcessGroup { members, .. } => close_legacy_member_disclosures(members),
            _ => {}
        }
    }
}

fn toggle_legacy_row(key: String, window: &mut Window) {
    let mut disclosures = legacy_disclosures();
    if !disclosures.open.insert(key.clone()) {
        disclosures.open.remove(&key);
        disclosures.order.retain(|candidate| candidate != &key);
    } else {
        disclosures.order.push_back(key);
        while disclosures.order.len() > 512 {
            if let Some(oldest) = disclosures.order.pop_front() {
                disclosures.open.remove(&oldest);
            }
        }
    }
    drop(disclosures);
    window.refresh();
}

fn transcript_link_handler() -> MarkdownLinkHandler {
    Rc::new(|destination, _window, cx| {
        // Oracle MarkdownDelegate classification: settled local paths activate
        // through the file opener vocabulary, while only safe absolute URL
        // schemes are handed to the platform opener. The shell cannot yet
        // inject Chat's in-app file preview callback through this pure list
        // adapter, so the local fallback resolves workspace-relative paths and
        // opens the decoded file URL rather than treating the relative text as
        // a web URL.
        if let Some(file) = dsh_client_ui_primitives::units::u146c::parse_file_link(&destination) {
            let cwd = legacy_session_cwd();
            let resolved = dsh_client_ui_tool::units::u127a::resolve_workspace_path(
                cwd.as_deref(),
                &file.path,
            );
            cx.open_url(&file_url(&resolved));
            return;
        }
        let normalized = dsh_client_ui_primitives::units::u130c::normalize_uri(&destination);
        let safe = dsh_client_ui_primitives::units::u130c::sanitize_url(&normalized);
        if !safe.is_empty() {
            cx.open_url(&safe);
        }
    })
}

fn legacy_session_cwd() -> Option<String> {
    std::env::current_dir()
        .ok()
        .map(|path| path.to_string_lossy().into_owned())
}

fn legacy_home() -> Option<String> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .map(|path| path.to_string_lossy().into_owned())
}

fn file_url(path: &str) -> String {
    let mut encoded = String::from("file://");
    for byte in path.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*byte as char)
            }
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

fn legacy_tool_actions(key: &str) -> ToolRowActions {
    let toggle_key = key.to_owned();
    let cwd = legacy_session_cwd();
    ToolRowActions {
        toggle: Some(Rc::new(move |window, _cx| {
            toggle_legacy_row(toggle_key.clone(), window)
        })),
        open_file: Some(Rc::new(move |path, _line, _window, cx| {
            let resolved =
                dsh_client_ui_tool::units::u127a::resolve_workspace_path(cwd.as_deref(), &path);
            cx.open_url(&file_url(&resolved));
        })),
        inspect: None,
        open_url: Some(Rc::new(move |url, _window, cx| cx.open_url(&url))),
        // No question-panel provider reaches this pure transcript adapter.
        panel: None,
    }
}

fn first_line(text: &str) -> String {
    text.split_once('\n')
        .map(|(first, _)| first)
        .unwrap_or(text)
        .to_owned()
}

/// Oracle `latestCompletedParagraphFirstLine`: streaming previews advance only
/// when a paragraph's first line completes; settled rows use the first line.
fn reasoning_summary(text: &str, running: bool) -> String {
    if !running {
        return first_line(text).replace("**", "");
    }
    // Oracle `latestCompletedParagraphFirstLine`: a paragraph contributes its
    // first line only after that line is newline-terminated; the incomplete
    // trailing paragraph never leaks partial words into the streaming preview.
    let bytes = text.as_bytes();
    let mut summary = String::new();
    let mut paragraph_start = 0usize;
    let mut scan = 0usize;
    loop {
        let mut separator = None;
        while scan < bytes.len() {
            if bytes[scan] == b'\n' {
                let mut end = scan + 1;
                let mut count = 1usize;
                while end < bytes.len() {
                    let mut line_end = end;
                    while line_end < bytes.len() && matches!(bytes[line_end], b'\t' | b' ') {
                        line_end += 1;
                    }
                    if line_end < bytes.len() && bytes[line_end] == b'\r' {
                        line_end += 1;
                    }
                    if line_end < bytes.len() && bytes[line_end] == b'\n' {
                        count += 1;
                        end = line_end + 1;
                    } else {
                        break;
                    }
                }
                if count > 1 {
                    separator = Some((scan, end));
                    break;
                }
            }
            scan += 1;
        }
        let paragraph_end = separator.map_or(text.len(), |(start, _)| start);
        if let Some(newline) = text[paragraph_start..]
            .find('\n')
            .map(|offset| paragraph_start + offset)
            .filter(|newline| *newline <= paragraph_end)
        {
            let candidate = text[paragraph_start..newline].trim();
            if !candidate.is_empty() {
                summary = candidate.to_owned();
            }
        }
        let Some((_, end)) = separator else {
            break;
        };
        paragraph_start = end;
        scan = end;
    }
    summary.replace("**", "")
}

fn render_legacy_reasoning_row(
    key: &str,
    text: &str,
    streaming: bool,
    language: &str,
    cx: &App,
) -> gpui::AnyElement {
    // The native shell default is Standard work-details mode, whose oracle
    // policy previews settled reasoning. Use the shared ReasoningRow model and
    // renderer rather than maintaining a second summary/disclosure copy here.
    let model = reasoning_row_model(text, streaming, legacy_row_open(key), true);
    if model.hidden {
        return div().into_any_element();
    }
    let toggle_key = key.to_owned();
    let toggle: RowCallback = Rc::new(move |window, _cx| {
        toggle_legacy_row(toggle_key.clone(), window);
    });
    let locale = Locale::from_tag(language).unwrap_or_else(|| render_locale(cx));
    render_reasoning_row(key, &model, false, None, toggle, locale, cx)
}

fn render_locale(cx: &App) -> Locale {
    cx.try_global::<Catalog>()
        .map_or_else(Locale::detect, |catalog| catalog.locale())
}

fn render_command_status_row(
    title: &str,
    summary: &str,
    state: &str,
    body: Option<&str>,
    cx: &App,
) -> gpui::AnyElement {
    let c = cx.theme().palette;
    let color = match state {
        "error" => c.alias_state_error_primary,
        "ok" => c.alias_state_success_primary,
        _ => c.alias_label_tertiary,
    };
    let mut card = div().flex().flex_col().py(px(2.0)).child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(24.0))
            .rounded(px(6.0))
            .text_size(px(13.0))
            .child(div().flex_none().child(title.to_owned()))
            .child(
                div()
                    .flex_none()
                    .size(px(2.0))
                    .mx(px(8.0))
                    .rounded(px(1.0))
                    .bg(c.alias_label_caption),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(color)
                    .child(summary.to_owned()),
            ),
    );
    if let Some(body) = body {
        card = card.child(
            div()
                .mt(px(4.0))
                .pl(px(24.0))
                .text_size(px(12.0))
                .text_color(c.alias_label_secondary)
                .child(body.to_owned()),
        );
    }
    card.into_any_element()
}

/// Render a projected automatic compaction row. Landed checkpoints are the only
/// rows that can open a summary; progress rows deliberately have no action.
pub fn render_compaction_row(
    row: &Row,
    binding: Option<&CompactionRowBinding>,
    cx: &App,
) -> gpui::AnyElement {
    let Row::Compaction {
        seq,
        summary_event_seq,
        shadowed_item_count,
        shadowed_token_count,
        progress,
        manual,
        fallback_summary,
    } = row
    else {
        unreachable!("render_compaction_row requires Row::Compaction")
    };
    let locale = render_locale(cx);
    let node = CompactionSummaryNode {
        seq: *seq,
        time: 0,
        summary_event_seq: *summary_event_seq,
        shadowed_item_count: *shadowed_item_count,
        shadowed_token_count: *shadowed_token_count,
    };
    if let Some(progress) = progress.as_ref() {
        let title = locale_t(locale, "message.compaction.commandTitle");
        let (summary, state, body) = match progress {
            CompactionProgress::Running => (
                locale_t(locale, "message.compaction.running"),
                "running",
                None,
            ),
            CompactionProgress::Interrupted => {
                (locale_t(locale, "message.taskStopped"), "error", None)
            }
            CompactionProgress::Ended { error } => {
                let summary = error
                    .clone()
                    .unwrap_or_else(|| locale_t(locale, "command.done"));
                let body = error.as_deref().filter(|error| error.contains('\n'));
                let state = if error.is_some() { "error" } else { "ok" };
                (summary, state, body)
            }
        };
        return render_command_status_row(&title, &summary, state, body, cx);
    }
    let title = manual.then(|| locale_t(locale, "message.compaction.commandTitle"));
    let identity = format!("{}:{:?}", node.seq, node.summary_event_seq);
    let default_interaction = CompactionInteractionState::new(identity);
    let interaction = binding.map_or(&default_interaction, |binding| &binding.interaction);
    let noop: RowCallback = Rc::new(|_, _| {});
    let open = binding.map_or(&noop, |binding| &binding.open);
    render_compaction_item(
        &node,
        title.as_deref(),
        fallback_summary.as_deref(),
        binding.is_some_and(|binding| binding.available),
        interaction,
        open.clone(),
        locale,
        cx,
    )
}

/// Render one row with shell bindings for both compaction preview and the
/// interactive turn-tail footer.
pub fn render_row_with_interactions(
    row: &Row,
    compaction: Option<&CompactionRowBinding>,
    turn_tail: Option<&TurnTailInteraction>,
    system_prompt: Option<&SystemPromptInteraction>,
    cx: &App,
) -> gpui::AnyElement {
    if let Row::Compaction { .. } = row {
        return render_compaction_row(row, compaction, cx);
    }
    render_row_impl(row, turn_tail, system_prompt, cx)
}

/// Render one row with an optional shell compaction opener. [`render_row`]
/// remains the adapter for rows without compaction preview state.
pub fn render_row_with_compaction(
    row: &Row,
    binding: Option<&CompactionRowBinding>,
    cx: &App,
) -> gpui::AnyElement {
    render_row_with_interactions(row, binding, None, None, cx)
}

/// Project only the tail that fits the shell residency budget.
///
/// Rows are emitted through a bounded sink as the transcript is folded. Unlike
/// [`browser_rows_within`], this never materializes one display row for every
/// transcript row only to discard the older majority in the caller; peak row
/// projection memory is bounded by the budget plus the single row currently
/// being produced.
pub fn browser_rows_tail_within(
    snapshot: &BrowserTranscriptSnapshot,
    lang: &str,
    max_item_bytes: usize,
    max_items: usize,
    max_bytes: usize,
) -> Vec<Row> {
    if max_items == 0 || max_bytes <= std::mem::size_of::<Row>() {
        return Vec::new();
    }
    let mut out = VecDeque::new();
    let mut resident_bytes = 0usize;
    let mut emit = |mut row: Row| {
        enforce_row_budget(&mut row, max_item_bytes);
        let row_bytes = row_resident_bytes(&row);
        while !out.is_empty() && (out.len() >= max_items || resident_bytes + row_bytes > max_bytes)
        {
            if let Some(evicted) = out.pop_front() {
                resident_bytes = resident_bytes.saturating_sub(row_resident_bytes(&evicted));
            }
        }
        if row_bytes <= max_bytes
            && out.len() < max_items
            && resident_bytes + row_bytes <= max_bytes
        {
            resident_bytes += row_bytes;
            out.push_back(row);
        }
    };
    let mut grouper = BrowserProcessGrouper::new(snapshot, lang);
    for transcript_row in &snapshot.rows {
        for row in grouper.accept(transcript_row) {
            emit(row);
        }
    }
    for row in grouper.finish() {
        emit(row);
    }
    out.into_iter().collect()
}

/// Retain only the newest rows fitting count and total-byte residency budgets.
/// Rows must already be in durable order. This is shared by merged transcripts
/// because turn-tail rows are added after the bounded browser projection.
pub fn retain_rows_tail_within(rows: &mut Vec<Row>, max_items: usize, max_bytes: usize) {
    let mut resident_bytes = rows.iter().map(row_resident_bytes).sum::<usize>();
    let mut evict_front = 0usize;
    while rows.len() - evict_front > max_items || resident_bytes > max_bytes {
        if evict_front == rows.len() {
            break;
        }
        resident_bytes = resident_bytes.saturating_sub(row_resident_bytes(&rows[evict_front]));
        evict_front += 1;
    }
    if evict_front > 0 {
        rows.drain(..evict_front);
    }
}

/// Convert the lossless browser payload back into the ui-tool row slice used by
/// the oracle-derived native assembler.
fn browser_native_tool_block(call: &BrowserToolCall) -> NativeToolCallBlock {
    let sub_calls = call
        .sub_calls
        .iter()
        .map(browser_native_tool_block)
        .collect();
    if call.phase == "result" {
        let error = call.error.as_ref().map(|error| {
            let mut extra = BTreeMap::new();
            if let Some(reason) = &error.reason {
                extra.insert(
                    "reason".to_string(),
                    serde_json::Value::String(reason.clone()),
                );
            }
            NativeToolError {
                name: error.name.clone(),
                code: error.code.clone(),
                extra,
            }
        });
        NativeToolCallBlock::Result(NativeToolResultNode {
            kind: "tool-result".to_string(),
            seq: call.result_seq.unwrap_or_default() as i64,
            time: call.result_time.unwrap_or(call.time) as i64,
            call_id: call.call_id.clone(),
            parent_call_id: call.parent_call_id.clone(),
            name: call.name.clone(),
            args: NativeToolArgs::from_text(call.args_raw.clone()),
            call: call.call.as_ref().map(|head| ToolCallHead {
                name: head.name.clone(),
                args_raw: head.args_raw.clone(),
            }),
            call_time: call.call_time.map(|time| time as i64),
            content: call
                .result_content
                .iter()
                .filter_map(ToolContentBlock::from_value)
                .collect(),
            is_error: call.is_error,
            error,
            meta: call.meta.clone(),
            sub_calls,
        })
    } else {
        NativeToolCallBlock::Running(RunningToolCall {
            phase: if call.phase == "preparing" {
                RunningPhase::Preparing
            } else {
                RunningPhase::Start
            },
            call_id: call.call_id.clone(),
            parent_call_id: call.parent_call_id.clone(),
            name: call.name.clone(),
            args: if call.phase == "start" {
                NativeToolArgs::from_text(call.args_raw.clone())
            } else {
                NativeToolArgs::streaming(call.args_raw.clone())
            },
            args_raw: (call.phase == "start").then(|| call.args_raw.clone()),
            sub_calls,
        })
    }
}

/// Render one oracle `ToolCallBranch`: the atomic row followed by its recursive
/// subcalls inside the bordered 22px/8px nested container.
fn render_browser_tool_tree(
    call: &BrowserToolCall,
    depth: usize,
    cwd: Option<&str>,
    home: Option<&str>,
    locale: Locale,
    ask_inputs: &HashMap<String, AskQuestionInputs>,
    translate: &dsh_client_ui_tool::units::u127a::TranslateFn<'_>,
    cx: &App,
) -> gpui::AnyElement {
    let block = browser_native_tool_block(call);
    let tool_name = if call.phase == "result" {
        call.call.as_ref().map_or("", |head| head.name.as_str())
    } else {
        call.name.as_str()
    };
    let disclosure_key = format!("tool:{}:{depth}", call.call_id);
    let model = assemble_tool_row_with_ask_inputs(
        &block,
        tool_name,
        cwd,
        home,
        locale.code(),
        legacy_row_open(&disclosure_key),
        ask_inputs.get(&call.call_id),
        translate,
    );
    let actions = legacy_tool_actions(&disclosure_key);
    let mut root = div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(render_native_tool_row(&model, &actions, translate, cx));
    if call.phase != "preparing" && !call.sub_calls.is_empty() {
        root = root.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .mt(px(4.0))
                .mb(px(2.0))
                .ml(px(22.0))
                .pl(px(8.0))
                .border_l(px(0.5))
                .border_color(cx.theme().palette.alias_border_l2)
                .children(call.sub_calls.iter().map(|child| {
                    render_browser_tool_tree(
                        child,
                        depth + 1,
                        cwd,
                        home,
                        locale,
                        ask_inputs,
                        translate,
                        cx,
                    )
                })),
        );
    }
    root.into_any_element()
}

/// Render one row with the chat column geometry (16px gaps, 12px bubble padding).
/// Interactive turn tails require the shell-owned interaction state.
pub fn browser_turn_end_reason(row: &crate::browser::BrowserTurnRow) -> Option<ChatTurnEndReason> {
    match row
        .end_reason
        .as_ref()
        .and_then(|reason| reason.get("kind"))
        .and_then(serde_json::Value::as_str)
    {
        Some("aborted") => Some(ChatTurnEndReason::Aborted),
        Some("interrupted") => Some(ChatTurnEndReason::Interrupted),
        Some("error") => Some(ChatTurnEndReason::Error),
        Some("max-tokens" | "maxTokens") => Some(ChatTurnEndReason::MaxTokens),
        Some("completed") => Some(ChatTurnEndReason::Completed),
        _ => None,
    }
}

fn render_browser_turn_process_row(
    row: &crate::browser::BrowserTurnRow,
    cx: &App,
) -> gpui::AnyElement {
    let turn_status = match row.status.as_str() {
        "closed" => Some(ChatTurnStatus::Closed),
        "open" => Some(ChatTurnStatus::Open),
        _ => None,
    };
    let end_reason = browser_turn_end_reason(row);
    let data = TurnProcessChatData {
        turn: row.turn,
        control_anchor_seq: row.control_anchor_seq.round().max(0.0) as u64,
        process_start_seq: row.process_start_seq.round().max(0.0) as u64,
        answer_anchor_seq: row.answer_anchor_seq.map(|seq| seq.round().max(0.0) as u64),
        answer_step: row.answer_step,
        inline_reasoning: row.inline_reasoning,
        message_count: row.message_count,
        tool_call_count: row.tool_call_count,
        subagent_count: row.subagent_count,
        turn_status,
        end_reason,
        start_time_ms: row.start_time.map(|time| time.round() as i64),
        end_time_ms: row.end_time.map(|time| time.round() as i64),
    };
    let always_open = turn_status == Some(ChatTurnStatus::Open)
        || matches!(
            end_reason,
            Some(
                ChatTurnEndReason::Aborted
                    | ChatTurnEndReason::Interrupted
                    | ChatTurnEndReason::Error
            )
        );
    let has_content = row.inline_reasoning
        || row.message_count > 0
        || row.tool_call_count > 0
        || row.subagent_count > 0;
    let input = crate::units::u126a::turn_process_view::TurnProcessPresentation {
        data: &data,
        turn_status,
        end_reason,
        start_time_ms: data.start_time_ms,
        end_time_ms: data.end_time_ms,
        foldable: true,
        has_content,
        always_open,
    };
    let disclosure_key = format!("turn-process:{}", row.key);
    let open = always_open || legacy_row_open(&disclosure_key);
    let toggle_key = disclosure_key.clone();
    let toggle: UiAction = Rc::new(move |window, _cx| {
        toggle_legacy_row(toggle_key.clone(), window);
    });
    let locale = render_locale(cx);
    crate::units::u126a::turn_process_view::render_turn_process_footer(
        &input,
        open,
        Some(toggle),
        locale,
        cx,
    )
}

fn render_browser_process_group_row(
    key: &str,
    title: &str,
    activity: Option<ProcessActivity>,
    running: bool,
    closed: bool,
    turn_disclosure_key: Option<&str>,
    turn_always_open: bool,
    members: &[Row],
    interaction: Option<&TurnTailInteraction>,
    cx: &App,
) -> gpui::AnyElement {
    // The outer Turn footer owns process-member visibility for settled Turns.
    // A hidden group contributes no independent row; opening the footer reveals
    // the same stable group and its own disclosure state.
    if !turn_always_open
        && let Some(turn_key) = turn_disclosure_key
        && !legacy_row_open(turn_key)
    {
        let disclosure_key = format!("process-group:{key}");
        close_legacy_row(&disclosure_key);
        close_legacy_member_disclosures(members);
        return div().into_any_element();
    }
    let disclosure_key = format!("process-group:{key}");
    let open = legacy_row_open(&disclosure_key);
    let toggle_key = disclosure_key.clone();
    let live_at_open = running && !closed;
    let toggle: RowCallback = Rc::new(move |window, _cx| {
        if !legacy_row_open(&toggle_key) {
            mark_process_scroll_initial(&toggle_key, if live_at_open { "bottom" } else { "top" });
        }
        toggle_legacy_row(toggle_key.clone(), window);
    });
    let title_activity = activity
        .map(ProcessTitleActivity::Activity)
        .unwrap_or(ProcessTitleActivity::Thinking);
    let mut root = div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(render_process_group_header(
            &disclosure_key,
            title,
            title_activity,
            running && !closed,
            open,
            toggle,
            0.0,
            cx,
        ));
    if open {
        root = root.child({
            let scroll = process_scroll_handle(&disclosure_key);
            if take_process_scroll_initial(&disclosure_key) == Some("bottom") {
                scroll.scroll_to_bottom();
            }
            div()
                .id(dsh_ui_prelude::gpui::ElementId::Name(
                    format!("transcript-process-group-scroll-{key}").into(),
                ))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .max_h(px(400.0))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .children(
                    members
                        .iter()
                        .map(|member| render_row(member, interaction, cx)),
                )
        });
    }
    root.into_any_element()
}

fn process_icon(activity_kind: ProcessActivity) -> &'static str {
    match activity_kind {
        ProcessActivity::Read | ProcessActivity::ReadImage | ProcessActivity::WebFetch => {
            "browse-outline"
        }
        ProcessActivity::Search => "search-outline",
        ProcessActivity::Write | ProcessActivity::Edit => "edit-outline",
        ProcessActivity::Commands => "api-outline",
        ProcessActivity::Code => "code-outline",
        ProcessActivity::WebSearch => "globe-outline",
        ProcessActivity::Subagents => "agent-preset-outline",
        ProcessActivity::Plan => "plan-outline",
        ProcessActivity::Questions => "question-outline",
        ProcessActivity::Context => "context-injection-outline",
        ProcessActivity::Tools => "sparkle",
    }
}

pub fn render_row(
    row: &Row,
    interaction: Option<&TurnTailInteraction>,
    cx: &App,
) -> gpui::AnyElement {
    render_row_impl(row, interaction, None, cx)
}

fn render_row_impl(
    row: &Row,
    interaction: Option<&TurnTailInteraction>,
    system_prompt: Option<&SystemPromptInteraction>,
    cx: &App,
) -> gpui::AnyElement {
    let c = cx.theme().palette;
    match row {
        Row::TurnTail { data, .. } => {
            let interaction =
                interaction.expect("rendering a turn-tail row requires shell interaction state");
            render_turn_tail_node(
                &format!("shell-turn-tail-{}", data.turn),
                data,
                &interaction.view,
                None,
                Vec::new(),
                None,
                interaction.copy_action.clone(),
                interaction.branch_action.clone(),
                interaction.usage_toggle.clone(),
                interaction.locale,
                cx,
            )
        }
        Row::User { content, .. } => div()
            .flex()
            .justify_end()
            .child(render_user_content(
                content,
                false,
                false,
                &UserContentSlots::default(),
                render_locale(cx),
                cx,
            ))
            .into_any_element(),
        Row::Assistant { text, .. } => div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .min_w_0()
            .text_color(c.alias_label_primary)
            .text_size(px(14.0))
            .line_height(px(24.0))
            .child(markdown_document(
                text,
                Some(&transcript_link_handler()),
                cx,
            ))
            .into_any_element(),
        Row::Reasoning {
            key,
            text,
            streaming,
            language,
            ..
        } => render_legacy_reasoning_row(key, text, *streaming, language, cx),
        Row::TurnProcess { row: turn, .. } => render_browser_turn_process_row(turn, cx),
        Row::ProcessGroup {
            key,
            title,
            activity,
            running,
            closed,
            turn_disclosure_key,
            turn_always_open,
            members,
            ..
        } => render_browser_process_group_row(
            key,
            title,
            *activity,
            *running,
            *closed,
            turn_disclosure_key.as_deref(),
            *turn_always_open,
            members,
            interaction,
            cx,
        ),
        Row::Process {
            title,
            running,
            activity: process_activity,
            ..
        } => div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .h(px(24.0))
            .text_size(px(14.0))
            .line_height(px(24.0))
            .text_color(if running.is_some() {
                c.alias_label_deep_diving
            } else {
                c.alias_label_tertiary
            })
            .child(icon(process_icon(*process_activity)).size(14.0))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(running.clone().unwrap_or_else(|| title.clone())),
            )
            .into_any_element(),
        Row::Tool {
            depth,
            call,
            ask_inputs,
            ..
        } => {
            let locale = render_locale(cx);
            let catalog = dsh_client_ui_core::locale::MessageCatalog::new(locale);
            let translate = |key: &str, args: &[(&str, String)]| {
                let refs = args
                    .iter()
                    .map(|(name, value)| (*name, value.as_str()))
                    .collect::<Vec<_>>();
                catalog.text_with("conversation", key, &refs)
            };
            let cwd = legacy_session_cwd();
            let home = legacy_home();
            div()
                .pl(px((*depth as f32) * 16.))
                .child(render_browser_tool_tree(
                    call,
                    0,
                    cwd.as_deref(),
                    home.as_deref(),
                    locale,
                    ask_inputs,
                    &translate,
                    cx,
                ))
                .into_any_element()
        }
        Row::Command {
            title,
            summary,
            state,
            body,
            ..
        } => render_command_status_row(title, summary, state, body.as_deref(), cx),
        Row::Compaction { .. } => render_compaction_row(row, None, cx),
        Row::SystemPrompt { text, update, .. } => {
            let interaction = system_prompt.expect(
                "rendering a system-prompt row requires shell disclosure interaction state",
            );
            render_system_prompt_row(
                &SystemPromptData {
                    text: text.clone(),
                    update: Some(*update),
                },
                interaction.open,
                Some(interaction.toggle.clone()),
                render_locale(cx),
                cx,
            )
        }
        Row::Notice { text, .. } => div()
            .py(px(2.0))
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(c.alias_label_tertiary)
            .child(text.clone())
            .into_any_element(),
        Row::RunningStatus {
            start_time_ms,
            now_ms,
            holding,
        } => render_running_status(*start_time_ms, *now_ms, *holding, render_locale(cx), cx),
        Row::TurnStatus {
            label, duration, ..
        } => {
            let delta = cx.theme().typography.delta();
            let mut duration_font =
                dsh_ui_prelude::gpui::font(cx.theme().typography.code_family.clone());
            duration_font.features =
                dsh_ui_prelude::gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]));
            let mut content = div()
                .flex()
                .flex_row()
                .items_center()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label.clone());
            for part in duration {
                let fragment = div().child(part.text.clone());
                content = content.child(if part.numeric {
                    fragment.font(duration_font.clone()).into_any_element()
                } else {
                    fragment.into_any_element()
                });
            }
            div()
                .w_full()
                .h(px(33. + delta))
                .pb(px(8.))
                .border_b(px(0.5))
                .border_color(c.alias_border_l2)
                .text_size(px(cx.theme().typography.content_font_size))
                .line_height(px(24. + delta))
                .text_color(c.alias_label_tertiary)
                .child(content)
                .into_any_element()
        }
        Row::Error { text, .. } => div()
            .py(px(2.0))
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(c.alias_state_error_primary)
            .child(text.clone())
            .into_any_element(),
    }
}

/// The transcript column: rows stacked with 16px spacing inside the chat width.
pub fn render_transcript(snapshot: &ConversationSnapshot, lang: &str, cx: &App) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .w_full()
        .max_w(px(760.))
        .children(rows(snapshot, lang).iter().map(|r| render_row(r, None, cx)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_client_ui_conversation::units::u117a::assembler::{ConversationAssembler, Event};
    use dsh_ui_prelude::serde_json::json;

    fn ev(seq: u64, kind: &str, data: dsh_ui_prelude::serde_json::Value) -> Event {
        Event {
            kind: kind.into(),
            seq,
            time: seq as i64,
            data,
            surface_op: None,
        }
    }

    fn tail_row(seq: u64, turn: u32) -> Row {
        Row::TurnTail {
            seq,
            data: Box::new(TurnTailChatData {
                turn,
                seq,
                time: seq,
                closing: None,
                branch_unavailable: false,
                token_usage: None,
            }),
            has_later_chat_node: false,
        }
    }

    fn flatten_rows<'a>(rows: &'a [Row], out: &mut Vec<&'a Row>) {
        for row in rows {
            out.push(row);
            if let Row::ProcessGroup { members, .. } = row {
                flatten_rows(members, out);
            }
        }
    }

    fn flattened_rows(rows: &[Row]) -> Vec<&Row> {
        let mut out = Vec::new();
        flatten_rows(rows, &mut out);
        out
    }

    fn browser_result_call(
        head: Option<crate::browser::BrowserToolCallSummary>,
        call_time: Option<f64>,
        args_raw: &str,
    ) -> BrowserToolCall {
        BrowserToolCall {
            call_id: "call".into(),
            parent_call_id: None,
            name: "read".into(),
            turn: 1,
            step: 1,
            time: 30.0,
            phase: "result".into(),
            args_raw: args_raw.into(),
            call: head,
            call_time,
            result_seq: Some(3.0),
            result_time: Some(30.0),
            result_content: Vec::new(),
            is_error: false,
            error: None,
            meta: None,
            sub_calls: Vec::new(),
        }
    }

    fn browser_running_call(phase: &str, args_raw: &str) -> BrowserToolCall {
        BrowserToolCall {
            call_id: "call".into(),
            parent_call_id: None,
            name: "read".into(),
            turn: 1,
            step: 1,
            time: 10.0,
            phase: phase.into(),
            args_raw: args_raw.into(),
            call: None,
            call_time: None,
            result_seq: None,
            result_time: None,
            result_content: Vec::new(),
            is_error: false,
            error: None,
            meta: None,
            sub_calls: Vec::new(),
        }
    }

    #[test]
    fn native_tool_conversion_preserves_argument_streaming_state() {
        let preparing = browser_running_call("preparing", "{\"path\":\"a");
        let NativeToolCallBlock::Running(running) = browser_native_tool_block(&preparing) else {
            panic!("expected native running call");
        };
        assert_eq!(running.args, NativeToolArgs::streaming("{\"path\":\"a"));

        let started = browser_running_call("start", "{\"path\":\"a\"}");
        let NativeToolCallBlock::Running(running) = browser_native_tool_block(&started) else {
            panic!("expected native running call");
        };
        assert_eq!(running.args, NativeToolArgs::from_text("{\"path\":\"a\"}"));
    }

    #[test]
    fn native_tool_conversion_preserves_exact_call_edge_state() {
        let missing = browser_result_call(None, None, "{\"path\":\"a\"}");
        let NativeToolCallBlock::Result(result) = browser_native_tool_block(&missing) else {
            panic!("expected native result");
        };
        assert_eq!(result.call, None);
        assert_eq!(result.call_time, None);

        let paired = browser_result_call(
            Some(crate::browser::BrowserToolCallSummary {
                name: "read".into(),
                args_raw: "{\"path\":\"a\"}".into(),
            }),
            Some(10.0),
            "{\"path\":\"a\"}",
        );
        let NativeToolCallBlock::Result(result) = browser_native_tool_block(&paired) else {
            panic!("expected native result");
        };
        assert_eq!(
            result.call,
            Some(ToolCallHead {
                name: "read".into(),
                args_raw: "{\"path\":\"a\"}".into(),
            })
        );
        assert_eq!(result.call_time, Some(10));
    }

    #[test]
    fn browser_scaling_changes_only_the_ordering_key() {
        let scaled = scale_turn_tail_rows_for_browser(vec![tail_row(7, 1)]);
        let Row::TurnTail { seq, data, .. } = &scaled[0] else {
            panic!("expected turn tail");
        };
        assert_eq!(*seq, 7 * 1024);
        assert_eq!(data.seq, 7);
    }

    #[test]
    fn turn_tail_budget_bounds_copy_text_and_drops_duplicate_usage() {
        use crate::units::u115a::model::AssistantStatus;

        let long = "x".repeat(4096);
        let mut row = tail_row(9, 1);
        let Row::TurnTail { data, .. } = &mut row else {
            panic!("expected turn tail");
        };
        data.closing = Some(AssistantChatData {
            status: AssistantStatus::Settled,
            turn: 1,
            step: 1,
            blocks: vec![
                ChatAssistantBlock::Reasoning { text: long.clone() },
                ChatAssistantBlock::Text { text: long.clone() },
            ],
            time: 1,
            usage: Some(json!({"large": long.clone()})),
            final_node: Some(AssistantMessageNode {
                seq: 8,
                message_id: Some("m".into()),
                time: 1,
                turn: 1,
                step: 1,
                blocks: vec![ChatAssistantBlock::Text { text: long }],
                usage: Some(json!({"large": "usage"})),
                provider_metadata: None,
                request_config: None,
                timing: None,
                interrupted: false,
            }),
        });
        enforce_row_budget(&mut row, 1024);
        let Row::TurnTail { data, .. } = &row else {
            panic!("expected turn tail");
        };
        let closing = data.closing.as_ref().expect("closing");
        assert!(closing.usage.is_none());
        assert_eq!(closing.blocks.len(), 1);
        let ChatAssistantBlock::Text { text } = &closing.blocks[0] else {
            panic!("expected only copy text");
        };
        assert!(text.len() <= 256);
        let final_node = closing.final_node.as_ref().expect("final node");
        assert!(final_node.usage.is_none());
    }

    #[test]
    fn merged_tail_follows_same_position_rows_and_precedes_later_rows() {
        let tail = Row::TurnTail {
            seq: 91 * 1024,
            data: Box::new(TurnTailChatData {
                turn: 1,
                seq: 91,
                time: 91,
                closing: None,
                branch_unavailable: false,
                token_usage: None,
            }),
            has_later_chat_node: false,
        };
        let merged = merge_turn_tail_rows(
            vec![
                Row::Notice {
                    seq: 90 * 1024,
                    text: "before".into(),
                },
                Row::Notice {
                    seq: 91 * 1024,
                    text: "same".into(),
                },
                Row::Notice {
                    seq: 92 * 1024,
                    text: "after".into(),
                },
            ],
            vec![tail],
        );
        assert!(matches!(&merged[1], Row::Notice { text, .. } if text == "same"));
        assert!(matches!(&merged[2], Row::TurnTail { .. }));
        assert!(matches!(&merged[3], Row::Notice { text, .. } if text == "after"));
    }

    #[test]
    fn merged_tail_retention_respects_count_and_byte_budgets() {
        let tail = Row::TurnTail {
            seq: 92 * 1024,
            data: Box::new(TurnTailChatData {
                turn: 1,
                seq: 92,
                time: 92,
                closing: None,
                branch_unavailable: false,
                token_usage: None,
            }),
            has_later_chat_node: false,
        };
        assert!(row_resident_bytes(&tail) > std::mem::size_of::<Row>());
        let mut merged = merge_turn_tail_rows(
            vec![
                Row::Notice {
                    seq: 90 * 1024,
                    text: "before".into(),
                },
                Row::Notice {
                    seq: 91 * 1024,
                    text: "same".into(),
                },
            ],
            vec![tail],
        );
        retain_rows_tail_within(&mut merged, 2, usize::MAX);
        assert_eq!(merged.len(), 2);
        assert!(matches!(&merged[0], Row::Notice { text, .. } if text == "same"));
        assert!(matches!(&merged[1], Row::TurnTail { .. }));

        let tail_bytes = row_resident_bytes(&merged[1]);
        let mut only_tail = vec![merged[1].clone()];
        retain_rows_tail_within(&mut only_tail, 2, tail_bytes - 1);
        assert!(only_tail.is_empty());
    }

    #[test]
    fn automatic_compaction_projects_checkpoint_counts_and_progress() {
        let mut checkpoint = ev(
            4,
            "user/message",
            json!({"source":{"kind":"compact-checkpoint","compactionId":"c1"}}),
        );
        checkpoint.surface_op = Some(json!({"op":"replace","startSeq":1,"endSeq":2}));
        let assembled = ConversationAssembler::load([
            ev(1, "compaction/start", json!({"compactionId":"c1","turn":1})),
            ev(
                2,
                "compaction/summary",
                json!({"compactionId":"c1","shadowedSeqs":[1,2],"shadowedTokenCount":42}),
            ),
            checkpoint,
        ]);
        let projected = rows(&assembled.snapshot(), "en");
        assert!(matches!(
            projected.as_slice(),
            [Row::Compaction {
                seq: 4,
                summary_event_seq: Some(2),
                shadowed_item_count: Some(2),
                shadowed_token_count: Some(42),
                progress: None,
                manual: false,
                ..
            }]
        ));

        let running = ConversationAssembler::load([ev(
            1,
            "compaction/start",
            json!({"compactionId":"running","turn":1}),
        )]);
        assert!(matches!(
            rows(&running.snapshot(), "en").as_slice(),
            [Row::Compaction {
                progress: Some(CompactionProgress::Running),
                ..
            }]
        ));
    }

    #[test]
    fn manual_compaction_projects_command_then_checkpoint_marker() {
        let running = ConversationAssembler::load([ev(
            1,
            "command/run",
            json!({"commandId":"cmd","name":"compact"}),
        )]);
        assert!(matches!(
            rows(&running.snapshot(), "en").as_slice(),
            [Row::Command { state, .. }] if state.as_str() == "running"
        ));

        let mut checkpoint = ev(
            4,
            "user/message",
            json!({"source":{"kind":"compact-checkpoint","compactionId":"c1","sourceCommandId":"cmd"}}),
        );
        checkpoint.surface_op = Some(json!({"op":"replace","startSeq":1,"endSeq":2}));
        let landed = ConversationAssembler::load([
            ev(
                1,
                "command/run",
                json!({"commandId":"cmd","name":"compact"}),
            ),
            ev(
                2,
                "compaction/summary",
                json!({"sourceCommandId":"cmd","compactionId":"c1","shadowedSeqs":[1],"shadowedTokenCount":9}),
            ),
            checkpoint,
            ev(
                5,
                "command/done",
                json!({"commandId":"cmd","kind":"success","text":"compressed","sourceEventSeq":4}),
            ),
        ]);
        assert!(matches!(
            rows(&landed.snapshot(), "en").as_slice(),
            [Row::Compaction {
                seq: 4,
                summary_event_seq: Some(2),
                shadowed_item_count: Some(1),
                shadowed_token_count: Some(9),
                manual: true,
                fallback_summary: Some(fallback),
                ..
            }] if fallback.as_str() == "compressed"
        ));
    }

    fn rss_mib() -> Option<f64> {
        let output = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &std::process::id().to_string()])
            .output()
            .ok()?;
        String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse::<f64>()
            .ok()
            .map(|kib| kib / 1024.0)
    }

    #[test]
    #[ignore = "memory measurement harness; run explicitly"]
    fn browser_tail_projection_memory_stays_bounded() {
        let payload = "x".repeat(4 * 1024);
        let snapshot = BrowserTranscriptSnapshot {
            rows: (1..=4096)
                .map(|seq| browser_user_row(seq as f64, &payload))
                .collect(),
            running: false,
            revision: 4096,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };
        let before = rss_mib().expect("ps RSS unavailable");
        let rows = browser_rows_tail_within(&snapshot, "en", 64 * 1024, 256, usize::MAX);
        let during = rss_mib().expect("ps RSS unavailable");
        println!(
            "memsample transcript-projection before_mib={before:.1} during_mib={during:.1} rows={}",
            rows.len()
        );
        assert_eq!(rows.len(), 256);
        assert!(
            during - before < 8.0,
            "tail projection retained {:.1} MiB beyond the populated transcript snapshot",
            during - before
        );
    }

    #[test]
    fn groups_tools_between_prose() {
        let a = ConversationAssembler::load([
            ev(1, "turn/start", json!({"turn": 1})),
            ev(
                2,
                "user/message",
                json!({"id": "m1", "content": [{"type": "text", "text": "hi"}], "source": {"kind": "user"}}),
            ),
            ev(
                3,
                "tool/call",
                json!({"turn": 1, "step": 1, "callId": "c1", "name": "read", "arguments": "{\"path\":\"a\"}"}),
            ),
            ev(
                4,
                "tool/result",
                json!({"turn": 1, "step": 1, "message": {"source": {"callId": "c1"}, "content": [], "isError": false}}),
            ),
            ev(
                5,
                "assistant/message",
                json!({"turn": 1, "step": 2, "message": {"id": "a1", "content": [{"type": "text", "text": "done"}]}}),
            ),
            ev(6, "turn/end", json!({"turn": 1})),
        ]);
        let r = rows(&a.snapshot(), "en");
        assert!(matches!(&r[0], Row::User { content, .. } if content.text == "hi"));
        assert!(matches!(&r[1], Row::Process { calls: 1, .. }));
        assert!(matches!(&r[2], Row::Assistant { text, .. } if text == "done"));
    }

    #[test]
    fn reasoning_rows_retain_the_projection_language_for_rendered_chrome() {
        let assembled = ConversationAssembler::load([ev(
            1,
            "assistant/message",
            json!({"turn": 1, "step": 1, "message": {"id": "a1", "content": [{"type": "reasoning", "text": "思考"}]}}),
        )]);
        let projected = rows(&assembled.snapshot(), "zh");
        assert!(
            matches!(&projected[0], Row::Reasoning { language, .. } if language == "zh"),
            "reasoning row did not retain zh: {projected:?}"
        );
    }

    #[test]
    fn browser_projection_hides_control_splices_and_never_renders_assistant_metadata_json() {
        let snapshot = BrowserTranscriptSnapshot {
            rows: vec![
                browser_user_row(1.0, "visible user text"),
                BrowserTranscriptRow::Surface(BrowserSurfaceRow {
                    key: "unknown:agent/inbox/spliced:2".into(),
                    kind: "agent/inbox/spliced".into(),
                    seq: 2.0,
                    time: 20.0,
                    message_id: None,
                    content: Vec::new(),
                    attachments: Vec::new(),
                    source: None,
                    data: Some(json!({
                        "target":"next-turn",
                        "start":0,
                        "removedCount":0,
                        "inserted":[{"id":"steer-1"}]
                    })),
                    unknown_append_surface: false,
                }),
                BrowserTranscriptRow::Assistant(crate::browser::BrowserAssistantRow {
                    key: "assistant:running".into(),
                    anchor_seq: 3.0,
                    time: 30.0,
                    turn: 1,
                    step: 1,
                    status: "running".into(),
                    blocks: Vec::new(),
                    usage: None,
                    provider_metadata: None,
                    request_config: Some(json!({"provider":"deepseek","model":"chat"})),
                    timing: None,
                    interrupted: false,
                }),
                BrowserTranscriptRow::Assistant(crate::browser::BrowserAssistantRow {
                    key: "assistant:settled".into(),
                    anchor_seq: 4.0,
                    time: 40.0,
                    turn: 1,
                    step: 2,
                    status: "settled".into(),
                    blocks: vec![BrowserAssistantBlock::Text {
                        text: "visible assistant answer".into(),
                    }],
                    usage: Some(json!({"totalTokens":42})),
                    provider_metadata: None,
                    request_config: Some(json!({"provider":"deepseek","model":"chat"})),
                    timing: Some(crate::browser::BrowserAssistantTiming {
                        step_start_time: Some(30.0),
                        first_token_time: Some(31.0),
                        completed_time: 40.0,
                    }),
                    interrupted: false,
                }),
                BrowserTranscriptRow::Tool(crate::browser::BrowserToolRow {
                    key: "tool:read".into(),
                    anchor_seq: 5.0,
                    call: BrowserToolCall {
                        call_id: "read".into(),
                        parent_call_id: None,
                        name: "read".into(),
                        turn: 1,
                        step: 1,
                        time: 50.0,
                        phase: "result".into(),
                        args_raw: "{\"path\":\"visible.rs\"}".into(),
                        call: None,
                        call_time: None,
                        result_seq: Some(5.0),
                        result_time: Some(50.0),
                        result_content: vec![json!({"type":"text","text":"tool result text"})],
                        is_error: false,
                        error: None,
                        meta: None,
                        sub_calls: Vec::new(),
                    },
                }),
            ],
            running: false,
            revision: 4,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };

        let rows = browser_rows(&snapshot, "en");
        let flat_rows = flattened_rows(&rows);
        assert!(
            flat_rows.iter().any(|row| matches!(
                row,
                Row::User { content, .. } if content.text == "visible user text"
            )),
            "typed user rows must remain: {rows:?}"
        );
        assert!(
            flat_rows.iter().any(|row| matches!(
                row,
                Row::Assistant { text, .. } if text == "visible assistant answer"
            )),
            "typed assistant rows must remain: {rows:?}"
        );
        assert!(
            flat_rows.iter().any(|row| matches!(
                row,
                Row::Tool { name, result_text, .. } if name == "read" && result_text == "tool result text"
            )),
            "typed tool rows must remain: {rows:?}"
        );
        assert!(
            !flat_rows
                .iter()
                .any(|row| matches!(row, Row::Assistant { text, .. } if text.is_empty())),
            "metadata-only assistant rows are not user content: {rows:?}"
        );
        let transcript_text = flat_rows
            .iter()
            .filter_map(|row| match row {
                Row::User { content, .. } => Some(content.text.as_str()),
                Row::Assistant { text, .. }
                | Row::Notice { text, .. }
                | Row::Error { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        for forbidden in [
            "\"target\":\"next-turn\"",
            "\"start\":0",
            "removedCount",
            "requestConfig",
            "\"status\":\"running\"",
            "\"status\":\"settled\"",
            "totalTokens",
            "stepStartTime",
        ] {
            assert!(
                !transcript_text.contains(forbidden),
                "raw control/projection payload {forbidden} rendered in {transcript_text:?}"
            );
        }
    }

    #[test]
    fn unknown_append_surface_is_type_only_and_turn_error_is_typed() {
        let snapshot = BrowserTranscriptSnapshot {
            rows: vec![
                BrowserTranscriptRow::Surface(BrowserSurfaceRow {
                    key: "unknown:extension/message:1".into(),
                    kind: "extension/message".into(),
                    seq: 1.0,
                    time: 10.0,
                    message_id: None,
                    content: Vec::new(),
                    attachments: Vec::new(),
                    source: None,
                    data: Some(json!({"custom":{"secretShape":true}})),
                    unknown_append_surface: true,
                }),
                BrowserTranscriptRow::Surface(BrowserSurfaceRow {
                    key: "context:2".into(),
                    kind: "context".into(),
                    seq: 2.0,
                    time: 20.0,
                    message_id: None,
                    content: vec![json!({"type":"text","text":"typed\n context body"})],
                    attachments: Vec::new(),
                    source: None,
                    data: Some(json!({"producer":"instructions"})),
                    unknown_append_surface: false,
                }),
                BrowserTranscriptRow::Surface(BrowserSurfaceRow {
                    key: "turn-error:3".into(),
                    kind: "turn-error".into(),
                    seq: 3.0,
                    time: 30.0,
                    message_id: None,
                    content: Vec::new(),
                    attachments: Vec::new(),
                    source: None,
                    data: Some(json!({"turn":1,"step":1,"message":"model failed","code":"llm"})),
                    unknown_append_surface: false,
                }),
            ],
            running: false,
            revision: 2,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };
        let rows = browser_rows(&snapshot, "en");
        assert!(
            rows.iter().any(|row| matches!(
                row,
                Row::Notice { text, .. } if text == "Unknown surface event: extension/message"
            )),
            "unknown append surface must use the localized type-only oracle row: {rows:?}"
        );
        assert!(
            flattened_rows(&rows).iter().any(|row| matches!(
                row,
                Row::Notice { text, .. } if text == "Context injection typed context body"
            )),
            "context rows must keep a localized typed title and content: {rows:?}"
        );
        assert!(
            rows.iter().any(|row| matches!(
                row,
                Row::Error { text, .. } if text == "model failed"
            )),
            "turn errors must project their typed message: {rows:?}"
        );
        let visible = flattened_rows(&rows)
            .iter()
            .filter_map(|row| match row {
                Row::Notice { text, .. } | Row::Error { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!visible.contains("secretShape"));
        assert!(!visible.contains("\"code\":\"llm\""));
    }

    #[test]
    fn complete_turn_browser_pipeline_types_system_and_renders_settled_answer() {
        fn append(
            kind: &str,
            seq: f64,
            data: dsh_ui_prelude::serde_json::Value,
        ) -> crate::browser::BrowserEvent {
            let mut event = crate::browser::BrowserEvent::durable(kind, seq, seq * 10.0, data);
            event.surface_op = Some(json!("append"));
            event
        }
        let usage = json!({
            "inputTokens": 100,
            "outputTokens": 20,
            "totalTokens": 170,
            "cacheReadTokens": 50,
            "cacheWriteTokens": 0,
        });
        let mut assembler = crate::browser::BrowserTranscriptAssembler::new();
        assembler.apply(append(
            "system/message",
            1.0,
            json!({"turn":1,"step":1,"message":{"content":[{"type":"text","text":"system prompt"}],"source":{"kind":"runtime-context"}}}),
        ));
        assembler.apply(crate::browser::BrowserEvent::durable(
            "turn/start",
            2.0,
            20.0,
            json!({"turn":1}),
        ));
        assembler.apply(crate::browser::BrowserEvent::durable(
            "step/start",
            3.0,
            30.0,
            json!({"turn":1,"step":1}),
        ));
        assembler.apply(crate::browser::BrowserEvent::transient(
            "assistant/live-chunk",
            3.5,
            35.0,
            json!({"turn":1,"step":1,"chunk":{"type":"text-delta","index":0,"text":"hello"}}),
        ));
        assembler.apply(append(
            "assistant/message",
            4.0,
            json!({
                "turn":1,
                "step":1,
                "usage":usage.clone(),
                "stream":[{"type":"chunk","time":35,"chunk":{"type":"usage","usage":usage}}],
                "message":{"id":"m","role":"assistant","source":{"kind":"model","provider":"deepseek","model":"deepseek-chat"},"content":[{"type":"text","text":"hello"}]}
            }),
        ));
        assembler.apply(crate::browser::BrowserEvent::durable(
            "step/end",
            5.0,
            50.0,
            json!({"turn":1,"step":1}),
        ));
        assembler.apply(crate::browser::BrowserEvent::durable(
            "turn/end",
            6.0,
            60.0,
            json!({"turn":1,"reason":{"kind":"completed"}}),
        ));
        let rows = browser_rows(&assembler.snapshot(), "en");
        assert!(
            rows.iter().any(|row| matches!(row, Row::Assistant { text, streaming: false, .. } if text == "hello")),
            "settled append assistant must remain a visible markdown row: {rows:?}"
        );
        let visible_text = rows
            .iter()
            .filter_map(|row| match row {
                Row::Notice { text, .. } | Row::Error { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!visible_text.contains("Unknown surface event"));
        assert!(!visible_text.contains("system/message"));
    }

    #[test]
    fn typed_system_prompt_surface_is_typed_disclosure_not_unknown_or_json() {
        let snapshot = BrowserTranscriptSnapshot {
            rows: vec![BrowserTranscriptRow::Surface(BrowserSurfaceRow {
                key: "system-prompt:1".into(),
                kind: "system-prompt".into(),
                seq: 1.0,
                time: 10.0,
                message_id: None,
                content: vec![json!({"type":"text","text":"typed system body"})],
                attachments: Vec::new(),
                source: None,
                data: Some(json!({"update":false})),
                unknown_append_surface: false,
            })],
            running: false,
            revision: 1,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };
        let rows = browser_rows(&snapshot, "en");
        assert!(
            rows.iter().any(|row| matches!(
                row,
                Row::SystemPrompt { text, update: false, .. } if text == "typed system body"
            )),
            "system prompt must remain typed raw disclosure content: {rows:?}"
        );
        let visible = rows
            .iter()
            .filter_map(|row| match row {
                Row::Notice { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!visible.contains("Unknown surface event"));
        assert!(!visible.contains("\"update\""));
        assert!(!visible.contains("system/message"));
    }

    fn browser_user_row(seq: f64, text: &str) -> BrowserTranscriptRow {
        BrowserTranscriptRow::Surface(BrowserSurfaceRow {
            key: format!("user:{seq}"),
            kind: "user".into(),
            seq,
            time: seq,
            message_id: None,
            content: vec![json!({"type":"text","text":text})],
            attachments: Vec::new(),
            source: None,
            data: None,
            unknown_append_surface: false,
        })
    }

    #[test]
    fn assistant_transport_metadata_is_not_projected_as_transcript_text() {
        let BrowserTranscriptRow::Assistant(mut assistant) =
            browser_assistant_transcript_row(2.0, "settled", Vec::new())
        else {
            unreachable!()
        };
        assistant.usage = Some(json!({"inputTokens": 10, "outputTokens": 2}));
        assistant.request_config = Some(json!({"model": "deepseek-chat"}));
        assistant.timing = Some(crate::browser::BrowserAssistantTiming {
            step_start_time: Some(1.0),
            first_token_time: Some(2.0),
            completed_time: 3.0,
        });
        assistant.interrupted = true;
        let snapshot = BrowserTranscriptSnapshot {
            rows: vec![BrowserTranscriptRow::Assistant(assistant)],
            running: false,
            revision: 1,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };
        assert!(browser_rows(&snapshot, "en").is_empty());
    }

    #[test]
    fn user_content_partitions_text_attachments_and_extras_without_transport_fallback() {
        let mut row = browser_user_row(1.0, "first");
        let BrowserTranscriptRow::Surface(surface) = &mut row else {
            unreachable!()
        };
        surface.content = vec![
            json!({"type":"text","text":"first"}),
            json!({"type":"file","attachment":{"name":"notes.md","bytes":1024}}),
            json!({"type":"text","text":"second"}),
            json!({"type":"mutation","payload":{"op":"replace"}}),
        ];
        surface.data = Some(json!({"requestId":"must-not-leak"}));
        let rows = browser_rows(
            &BrowserTranscriptSnapshot {
                rows: vec![row],
                running: false,
                revision: 1,
                diagnostics: Vec::new(),
                turn_facts: Vec::new(),
            },
            "en",
        );
        let content = match rows.as_slice() {
            [Row::User { content, .. }] => content,
            other => panic!("unexpected rows: {other:?}"),
        };
        assert_eq!(content.text, "firstsecond");
        assert_eq!(content.attachments.len(), 1);
        assert!(matches!(
            &content.attachments[0],
            PreparedUserAttachment::File { file }
                if file.name == "notes.md" && file.bytes == 1024
        ));
        assert_eq!(content.extra_blocks.len(), 1);
        assert!(!content.text.contains("must-not-leak"));
    }

    fn browser_turn_row(status: &str) -> BrowserTranscriptRow {
        BrowserTranscriptRow::Turn(crate::browser::BrowserTurnRow {
            key: "turn:1".into(),
            anchor_seq: 1.001,
            turn: 1,
            status: status.into(),
            start_seq: Some(1.0),
            start_time: Some(1_000.0),
            end_seq: (status == "closed").then_some(8.0),
            end_time: (status == "closed").then_some(49_000.0),
            end_reason: (status == "closed").then(|| json!({"kind":"completed"})),
            control_anchor_seq: 1.0,
            process_start_seq: 1.0,
            answer_anchor_seq: Some(5.0),
            answer_step: Some(1),
            inline_reasoning: true,
            message_count: 1,
            tool_call_count: 1,
            subagent_count: 0,
        })
    }

    fn browser_tool_transcript_row(seq: f64, call: BrowserToolCall) -> BrowserTranscriptRow {
        BrowserTranscriptRow::Tool(crate::browser::BrowserToolRow {
            key: format!("tool:{seq}"),
            anchor_seq: seq,
            call,
        })
    }

    fn browser_assistant_transcript_row(
        seq: f64,
        status: &str,
        blocks: Vec<BrowserAssistantBlock>,
    ) -> BrowserTranscriptRow {
        BrowserTranscriptRow::Assistant(crate::browser::BrowserAssistantRow {
            key: format!("assistant:{seq}"),
            anchor_seq: seq,
            time: seq,
            turn: 1,
            step: 1,
            status: status.into(),
            blocks,
            usage: None,
            provider_metadata: None,
            request_config: None,
            timing: None,
            interrupted: false,
        })
    }

    #[test]
    fn browser_recursive_subcalls_stay_inside_the_root_tool_row() {
        let mut root = browser_result_call(
            Some(crate::browser::BrowserToolCallSummary {
                name: "task".into(),
                args_raw: "{}".into(),
            }),
            Some(20.0),
            "{}",
        );
        let mut child = browser_result_call(
            Some(crate::browser::BrowserToolCallSummary {
                name: "read".into(),
                args_raw: "{}".into(),
            }),
            Some(21.0),
            "{}",
        );
        child.call_id = "child".into();
        child.parent_call_id = Some(root.call_id.clone());
        root.sub_calls.push(child);
        let snapshot = BrowserTranscriptSnapshot {
            rows: vec![browser_tool_transcript_row(3.0, root)],
            running: false,
            revision: 1,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };
        let rows = browser_rows(&snapshot, "en");
        let flat_rows = flattened_rows(&rows);
        assert_eq!(
            flat_rows
                .iter()
                .filter(|row| matches!(row, Row::Tool { .. }))
                .count(),
            1
        );
        let tool_rows = flat_rows
            .iter()
            .filter_map(|row| match row {
                Row::Tool {
                    seq, depth, call, ..
                } => Some((seq, depth, call)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(
            matches!(tool_rows.as_slice(), [(seq, depth, call)] if **seq == browser_seq(3.0) && **depth == 0 && call.sub_calls.len() == 1)
        );
        assert!(
            rows.iter()
                .any(|row| matches!(row, Row::ProcessGroup { .. }))
        );
    }

    #[test]
    fn browser_timed_question_inputs_track_pending_and_admitted_reply_states() {
        let mut call = browser_result_call(
            Some(crate::browser::BrowserToolCallSummary {
                name: "ask_user_question".into(),
                args_raw: "{\"questions\":[{\"id\":\"q\",\"question\":\"pick\"}],\"timeout\":1000}"
                    .into(),
            }),
            Some(20.0),
            "{\"questions\":[{\"id\":\"q\",\"question\":\"pick\"}],\"timeout\":1000}",
        );
        call.name = "ask_user_question".into();
        call.result_content = vec![json!({"type":"text","text":"{\"pending\":true}"})];
        let pending_snapshot = BrowserTranscriptSnapshot {
            rows: vec![browser_tool_transcript_row(3.0, call.clone())],
            running: true,
            revision: 1,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };
        let pending_inputs = browser_ask_question_inputs(&pending_snapshot);
        assert!(
            pending_inputs
                .get("call")
                .is_some_and(|input| input.answerable)
        );

        let mut reply = browser_user_row(4.0, "{}");
        let BrowserTranscriptRow::Surface(surface) = &mut reply else {
            unreachable!()
        };
        surface.source = Some(json!({"kind":"user-question-reply","callId":"call"}));
        surface.content = vec![
            json!({"type":"text","text":"{\"answers\":[{\"id\":\"q\",\"selected\":[\"yes\"]}]}"}),
        ];
        let settled_snapshot = BrowserTranscriptSnapshot {
            rows: vec![browser_tool_transcript_row(3.0, call), reply],
            running: true,
            revision: 2,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };
        let settled_inputs = browser_ask_question_inputs(&settled_snapshot);
        let input = settled_inputs.get("call").expect("settled ask input");
        assert!(!input.answerable);
        assert_eq!(
            input
                .settled_answers
                .as_ref()
                .and_then(|answers| answers.first())
                .map(|answer| answer.selected.clone()),
            Some(vec!["yes".to_owned()])
        );
    }

    #[test]
    fn browser_process_group_reconstructs_reasoning_tool_range_before_reply() {
        let mut call = browser_result_call(
            Some(crate::browser::BrowserToolCallSummary {
                name: "read".into(),
                args_raw: "{\"file_path\":\"src/a.rs\"}".into(),
            }),
            Some(20.0),
            "{\"file_path\":\"src/a.rs\"}",
        );
        call.turn = 0;
        call.step = 0;
        let snapshot = BrowserTranscriptSnapshot {
            rows: vec![
                browser_turn_row("closed"),
                browser_user_row(2.0, "inspect this"),
                browser_tool_transcript_row(3.0, call),
                browser_assistant_transcript_row(
                    5.0,
                    "settled",
                    vec![
                        BrowserAssistantBlock::Reasoning {
                            text: "**inspect** the implementation".into(),
                        },
                        BrowserAssistantBlock::Text {
                            text: "done".into(),
                        },
                    ],
                ),
            ],
            running: false,
            revision: 1,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };
        let rows = browser_rows(&snapshot, "en");
        let group = rows
            .iter()
            .find_map(|row| match row {
                Row::ProcessGroup { .. } => Some(row),
                _ => None,
            })
            .expect("browser tools and reasoning form one process group");
        let Row::ProcessGroup {
            closed,
            members,
            title,
            turn_disclosure_key,
            ..
        } = group
        else {
            unreachable!()
        };
        assert!(*closed);
        assert_eq!(turn_disclosure_key.as_deref(), Some("turn-process:turn:1"));
        assert_eq!(title.as_str(), "Read files");
        assert!(members.iter().any(|row| matches!(row, Row::Tool { .. })));
        assert!(
            members
                .iter()
                .any(|row| matches!(row, Row::Reasoning { .. }))
        );
        assert!(
            rows.iter()
                .any(|row| matches!(row, Row::Assistant { text, .. } if text == "done"))
        );
    }

    #[test]
    fn browser_live_process_title_uses_sealed_argument_detail() {
        let snapshot = BrowserTranscriptSnapshot {
            rows: vec![browser_tool_transcript_row(
                3.0,
                browser_running_call("start", "{\"file_path\":\"src/a.rs\"}"),
            )],
            running: true,
            revision: 1,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };
        let rows = browser_rows(&snapshot, "en");
        assert!(matches!(
            rows.as_slice(),
            [Row::ProcessGroup {
                closed: false,
                title,
                running: true,
                ..
            }] if title.as_str() == "Reading files · src/a.rs"
        ));
    }

    #[test]
    fn reasoning_summary_matches_oracle_streaming_and_settled_forms() {
        assert_eq!(reasoning_summary("**first**\nrest", false), "first");
        assert_eq!(
            reasoning_summary(
                "first paragraph line\ncontinued\n\nsecond line partial",
                true
            ),
            "first paragraph line"
        );
        assert_eq!(
            reasoning_summary(
                "first paragraph line\ncontinued\n\nsecond line\ncontinued",
                true
            ),
            "second line"
        );
        assert_eq!(
            reasoning_summary("first paragraph line\ncontinued\n\n", true),
            "first paragraph line"
        );
    }

    #[test]
    fn tail_projection_preserves_order_within_count_and_byte_budgets() {
        let snapshot = BrowserTranscriptSnapshot {
            rows: (1..=32)
                .map(|seq| browser_user_row(seq as f64, &format!("row-{seq}")))
                .collect(),
            running: false,
            revision: 32,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
        };
        let rows = browser_rows_tail_within(&snapshot, "en", 64 * 1024, 5, usize::MAX);
        let texts: Vec<&str> = rows
            .iter()
            .map(|row| match row {
                Row::User { content, .. } => content.text.as_str(),
                other => panic!("unexpected row: {other:?}"),
            })
            .collect();
        assert_eq!(texts, ["row-28", "row-29", "row-30", "row-31", "row-32"]);

        let uncounted = browser_rows_tail_within(&snapshot, "en", 64 * 1024, 32, usize::MAX);
        let tail_two_bytes = uncounted[30..]
            .iter()
            .map(row_resident_bytes)
            .sum::<usize>();
        let byte_bounded = browser_rows_tail_within(&snapshot, "en", 64 * 1024, 32, tail_two_bytes);
        let byte_texts: Vec<&str> = byte_bounded
            .iter()
            .map(|row| match row {
                Row::User { content, .. } => content.text.as_str(),
                other => panic!("unexpected row: {other:?}"),
            })
            .collect();
        assert_eq!(byte_texts, ["row-31", "row-32"]);
        assert!(byte_bounded.iter().map(row_resident_bytes).sum::<usize>() <= tail_two_bytes);
    }
}
