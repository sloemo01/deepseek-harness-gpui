//! Transcript projection and GPUI rendering for the chat body.
//!
//! Conversation nodes become display rows: user bubbles, assistant
//! markdown, step-process groups (consecutive tool/context work between
//! assistant prose), retry/max-token notices, and turn errors.

use std::collections::VecDeque;
use std::rc::Rc;

use dsh_client_ui_conversation::units::u117a::assembler::ConversationSnapshot;
use dsh_client_ui_conversation::units::u117a::records::{
    AssistantBlock, CompactionProgress, ConversationNode, ToolCallBlock, content_text,
};
use dsh_client_ui_user_questions::units::u123b::{question_reply_bubble, question_reply_clipboard};
use dsh_client_ui_user_questions::units::u123c::reply::{
    QuestionReplyData, call_questions, reply_pairs_of, settled_reply_data,
};
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{App, StyledText, Window};
use dsh_ui_prelude::locale::Catalog;
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, div, gpui, icon, metrics::radius, px};

use crate::browser::{
    BrowserAssistantBlock, BrowserAssistantRow, BrowserSurfaceRow, BrowserToolCall,
    BrowserTranscriptRow, BrowserTranscriptSnapshot,
};
use dsh_client_ui_core::locale::MessageCatalog;
use dsh_client_ui_tool::units::u127a::{
    RunningPhase, RunningToolCall, ToolArgs, ToolCallBlock as ExactToolCallBlock, ToolCallHead,
    ToolContentBlock, ToolError as ExactToolError, ToolResultNode, ToolRowActions,
    render_assembled_tool_row,
};

use super::compaction_preview::{CompactionInteractionState, render_compaction_item};
use super::format::RunDurationPart;
use super::l10n::t;
use super::locale::t as locale_t;
use super::markdown_view::markdown_document;
use super::model::{
    AssistantBlock as ChatAssistantBlock, AssistantChatData, AssistantMessageNode, ProcessActivity,
    TurnTailChatData,
};
use super::process::{activity, process_title, running_title, summarize};
use crate::units::u115a::model::CompactionSummaryNode;
use crate::units::u116b::controls::RowCallback;
use crate::units::u116b::message_actions::{
    BranchAction, MessageClockSide, MessageIconActionsModel, render_message_icon_actions,
};
use crate::units::u116b::reasoning::{reasoning_row_model, render_reasoning_row};
use crate::units::u116b::turn_tail::{TurnTailViewModel, render_turn_tail_node};
use crate::units::u126a::contracts::SystemPromptData;
use crate::units::u126a::running::render_running_status;
use crate::units::u126a::system_prompt::render_system_prompt_row;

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

/// Shell-owned expansion state for a process disclosure row (reasoning, skill,
/// or generic tool call). Identity is owned by the transcript host so expansion
/// survives virtualization; rows remain collapsed by default.
pub struct ProcessRowInteraction {
    pub open: bool,
    pub toggle: RowCallback,
    pub inspect: Option<RowCallback>,
}

pub struct QuestionReplyInteraction {
    pub copied: bool,
    pub copy: RowCallback,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    User {
        seq: u64,
        text: String,
        attachments: Vec<String>,
        actions_visible: bool,
    },
    QuestionReply {
        seq: u64,
        data: Box<QuestionReplyData>,
    },
    Assistant {
        seq: u64,
        text: String,
        streaming: bool,
    },
    Reasoning {
        seq: u64,
        text: String,
        language: String,
        running: bool,
    },
    Process {
        seq: u64,
        title: String,
        running: Option<String>,
        calls: usize,
        activity: ProcessActivity,
    },
    Tool {
        seq: u64,
        call_id: String,
        name: String,
        phase: String,
        depth: usize,
        args_raw: String,
        result_text: String,
        result_content: Vec<serde_json::Value>,
        is_error: bool,
        metadata: Option<String>,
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
    /// Injected model-history context behind the oracle ContextInjectionRow
    /// disclosure chrome. Unlike the grouped projection, the lossless browser
    /// mirror keeps every injection as its own row in durable order.
    Context {
        seq: u64,
        node: Box<crate::units::u115a::model::ContextMessageNode>,
    },
    Error {
        seq: u64,
        text: String,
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
        message_count: Option<u32>,
        tool_call_count: Option<u32>,
        subagent_count: Option<u32>,
    },
    /// Completed-turn footer projected by the turn-tail accounting bridge.
    TurnTail {
        seq: u64,
        data: Box<TurnTailChatData>,
        has_later_chat_node: bool,
    },
    /// Divider between a forked Session's inherited history and its own
    /// messages, anchored at the latest inherited end-seed marker.
    InheritedHistory {
        seq: u64,
    },
}

impl Row {
    pub fn seq(&self) -> u64 {
        match self {
            Self::User { seq, .. }
            | Self::QuestionReply { seq, .. }
            | Self::Assistant { seq, .. }
            | Self::Reasoning { seq, .. }
            | Self::Process { seq, .. }
            | Self::Tool { seq, .. }
            | Self::Compaction { seq, .. }
            | Self::Command { seq, .. }
            | Self::Notice { seq, .. }
            | Self::SystemPrompt { seq, .. }
            | Self::Context { seq, .. }
            | Self::Error { seq, .. }
            | Self::TurnStatus { seq, .. }
            | Self::InheritedHistory { seq }
            | Self::TurnTail { seq, .. } => *seq,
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
    for (index, b) in blocks.iter().enumerate() {
        match b {
            AssistantBlock::Reasoning(r) if !r.trim().is_empty() => rows.push(Row::Reasoning {
                seq,
                text: r.clone(),
                language: lang.to_owned(),
                running: streaming && index + 1 == blocks.len(),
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
                        text: content_text(content),
                        attachments: Vec::new(),
                        actions_visible: true,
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
    mark_user_action_visibility(&mut out);
    out
}

fn mark_user_action_visibility(rows: &mut [Row]) {
    let mut later_user = false;
    for row in rows.iter_mut().rev() {
        if let Row::User {
            actions_visible, ..
        } = row
        {
            *actions_visible = !later_user;
            later_user = true;
        }
    }
}

fn browser_seq(seq: f64) -> u64 {
    (seq.max(0.0) * 1024.0).round() as u64
}

fn compact_json(value: &serde_json::Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "{}".into())
}

fn push_browser_tool(rows: &mut impl FnMut(Row), call: &BrowserToolCall, depth: usize) {
    let flattened_result_text = call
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
    let result_text = if flattened_result_text.is_empty() {
        call.error
            .as_ref()
            .map(|error| format!("{}: {}", error.name, error.code))
            .unwrap_or_default()
    } else {
        flattened_result_text
    };
    let mut metadata = serde_json::Map::new();
    if let Some(seq) = call.result_seq {
        metadata.insert("resultSeq".into(), seq.into());
    }
    if let Some(time) = call.result_time {
        metadata.insert("resultTime".into(), time.into());
    }
    if let Some(error) = &call.error {
        metadata.insert(
            "error".into(),
            serde_json::json!({"name": error.name, "code": error.code, "reason": error.reason}),
        );
    }
    if let Some(meta) = &call.meta {
        metadata.insert("meta".into(), meta.clone());
    }
    let metadata = if metadata.is_empty() {
        None
    } else {
        Some(compact_json(&serde_json::Value::Object(metadata)))
    };
    rows(Row::Tool {
        seq: browser_seq(call.result_seq.unwrap_or(call.time)),
        call_id: call.call_id.clone(),
        name: call.name.clone(),
        phase: call.phase.clone(),
        depth,
        args_raw: call.args_raw.clone(),
        result_text,
        result_content: call.result_content.clone(),
        is_error: call.is_error,
        metadata,
    });
    if let Some((seq, data)) = browser_tool_question_reply(call) {
        rows(Row::QuestionReply {
            seq,
            data: Box::new(data),
        });
    }
    for child in &call.sub_calls {
        push_browser_tool(rows, child, depth + 1);
    }
}

fn browser_tool_question_reply(call: &BrowserToolCall) -> Option<(u64, QuestionReplyData)> {
    let head = call.call.as_ref()?;
    if head.name != "ask_user_question" || call.is_error {
        return None;
    }
    let [content] = call.result_content.as_slice() else {
        return None;
    };
    if content["type"] != "text" {
        return None;
    }
    let questions = call_questions(&serde_json::from_str(&head.args_raw).ok()?)?;
    let data = settled_reply_data(
        &questions,
        content["text"].as_str()?,
        &call.call_id,
        call.result_time? as u64,
    )?;
    Some((browser_seq(call.result_seq?), data))
}

fn surface_content_text(row: &BrowserSurfaceRow) -> String {
    row.content
        .iter()
        .filter_map(|part| part.get("text").and_then(serde_json::Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

fn surface_display_text(row: &BrowserSurfaceRow) -> String {
    let content = surface_content_text(row);
    if !content.is_empty() {
        content
    } else if let Some(data) = &row.data {
        compact_json(data)
    } else {
        row.content
            .iter()
            .map(compact_json)
            .collect::<Vec<_>>()
            .join("\n")
    }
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
fn push_browser_row(out: &mut impl FnMut(Row), row: &BrowserTranscriptRow, lang: &str) {
    match row {
        BrowserTranscriptRow::Assistant(row) => {
            for (index, block) in row.blocks.iter().enumerate() {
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
                            text: text.clone(),
                            language: lang.to_owned(),
                            running: row.status == "running" && index + 1 == row.blocks.len(),
                        });
                    }
                    _ => {}
                }
            }
        }
        BrowserTranscriptRow::Tool(row) => push_browser_tool(out, &row.call, 0),
        // Turn chrome is composed by the shell from exact turn evidence so it
        // can coalesce open/holding/closed states without emitting a second
        // footer from the lossless row mirror. Browser SSR renders this row
        // directly through `leptos::turn_component_locale`.
        BrowserTranscriptRow::Turn(_) => {}
        BrowserTranscriptRow::Surface(row) => {
            let seq = browser_seq(row.seq);
            match row.kind.as_str() {
                "user" | "steering" => out(Row::User {
                    seq,
                    text: surface_display_text(row),
                    attachments: row
                        .attachments
                        .iter()
                        .take(4)
                        .map(|attachment| {
                            let label = attachment
                                .name
                                .clone()
                                .or_else(|| attachment.path.clone())
                                .or_else(|| attachment.url.clone())
                                .unwrap_or_else(|| attachment.kind.clone());
                            format!("{} {}", label, compact_json(&attachment.raw))
                        })
                        .collect(),
                    actions_visible: true,
                }),
                "context" => {
                    let source = row.source.clone().unwrap_or(serde_json::Value::Null);
                    if source["kind"] == "user-question-reply"
                        && source["outcome"] == "answered"
                        && let Some(call_id) = source["callId"].as_str()
                    {
                        let text = surface_content_text(row);
                        let pairs = reply_pairs_of(&text);
                        out(Row::QuestionReply {
                            seq,
                            data: Box::new(QuestionReplyData {
                                call_id: call_id.into(),
                                outcome: "answered".into(),
                                questions: pairs.questions,
                                answers: pairs.answers,
                                text,
                                time: row.time as u64,
                            }),
                        });
                        return;
                    }
                    let producer = crate::units::u115c::context_producer(&source);
                    let form = crate::units::u115c::context_form(&source);
                    let content = row
                        .content
                        .iter()
                        .map(|part| {
                            serde_json::from_value::<crate::units::u115a::model::ContentBlock>(
                                part.clone(),
                            )
                            .unwrap_or_else(|_| {
                                crate::units::u115a::model::ContentBlock::Other(part.clone())
                            })
                        })
                        .collect();
                    out(Row::Context {
                        seq,
                        node: Box::new(crate::units::u115a::model::ContextMessageNode {
                            seq,
                            time: row.time as u64,
                            content,
                            source,
                            producer: crate::units::u115a::model::ContextProducerView {
                                role: match producer.role {
                                    crate::units::u115c::ContextRole::Recall => "recall".into(),
                                    _ => "inject".into(),
                                },
                                producer: producer.label.clone().unwrap_or_default(),
                            },
                            form: form.map(|form| form.as_str().to_owned()),
                        }),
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

/// Emit the inherited-history divider ahead of the first row anchored after
/// the latest inherited end-seed marker, mirroring the oracle's single divider
/// Node at the marker seq. Sessions without inherited history emit nothing.
fn push_inherited_divider_before(
    out: &mut impl FnMut(Row),
    divider_pending: &mut Option<f64>,
    anchor_seq: f64,
) {
    if let Some(marker) = *divider_pending
        && anchor_seq > marker
    {
        out(Row::InheritedHistory {
            seq: browser_seq(marker),
        });
        *divider_pending = None;
    }
}

fn flush_inherited_divider(out: &mut impl FnMut(Row), divider_pending: &mut Option<f64>) {
    if let Some(marker) = divider_pending.take() {
        out(Row::InheritedHistory {
            seq: browser_seq(marker),
        });
    }
}

fn browser_rows_uncapped(snapshot: &BrowserTranscriptSnapshot, lang: &str) -> Vec<Row> {
    let mut out = Vec::new();
    let mut divider_pending = snapshot.inherited_seed_seq;
    for row in &snapshot.rows {
        push_inherited_divider_before(
            &mut |row| out.push(row),
            &mut divider_pending,
            row.anchor_seq(),
        );
        push_browser_row(&mut |row| out.push(row), row, lang);
    }
    flush_inherited_divider(&mut |row| out.push(row), &mut divider_pending);
    mark_user_action_visibility(&mut out);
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
        Row::User {
            text, attachments, ..
        } => {
            clip_budget(text, field_budget);
            for attachment in attachments {
                clip_budget(attachment, field_budget);
            }
        }
        Row::Assistant { text, .. } => {
            clip_budget(text, field_budget);
        }
        Row::QuestionReply { data, .. } => {
            clip_budget(&mut data.text, field_budget);
        }
        Row::Reasoning { text, language, .. } => {
            clip_budget(text, field_budget);
            clip_budget(language, 32);
        }
        Row::Notice { text, .. } | Row::SystemPrompt { text, .. } | Row::Error { text, .. } => {
            clip_budget(text, field_budget);
        }
        Row::Context { node, .. } => {
            // Model-facing text is bounded again at the disclosure body; the
            // row budget only keeps one injection from dominating residency.
            let mut remaining = field_budget;
            for block in node.content.iter_mut() {
                if let crate::units::u115a::model::ContentBlock::Text { text } = block {
                    clip_budget(text, remaining.max(256));
                    remaining = remaining.saturating_sub(text.len());
                }
            }
        }
        Row::Process { title, running, .. } => {
            clip_budget(title, field_budget);
            if let Some(running) = running {
                clip_budget(running, field_budget);
            }
        }
        Row::Tool {
            args_raw,
            result_text,
            result_content,
            metadata,
            ..
        } => {
            clip_budget(args_raw, field_budget);
            clip_budget(result_text, field_budget);
            if let Some(metadata) = metadata {
                clip_budget(metadata, field_budget);
            }
            let mut remaining = field_budget;
            result_content.retain_mut(|part| {
                let bytes = serde_json::to_string(part).map_or(0, |text| text.len());
                if bytes <= remaining {
                    remaining -= bytes;
                    true
                } else {
                    false
                }
            });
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
        Row::Process { .. }
        | Row::RunningStatus { .. }
        | Row::TurnStatus { .. }
        | Row::InheritedHistory { .. } => {}
    }
}

/// Compose the closed-turn process label and duration fragments as one shaped
/// inline flow, mirroring the oracle JSX's single `<span class=label>` run:
/// whitespace inside units and the localized prefix survives exactly because
/// no element boundary interrupts the shaped text. Numeric fragments carry
/// the code family with tabular figures (`tnum`); prose keeps the text family.
pub fn duration_label_styled_text(
    label: &str,
    parts: &[RunDurationPart],
    color: gpui::Hsla,
    cx: &App,
) -> StyledText {
    let mut text = String::with_capacity(
        label.len() + parts.iter().map(|part| part.text.len()).sum::<usize>(),
    );
    text.push_str(label);
    for part in parts {
        text.push_str(&part.text);
    }
    let text_font = gpui::font(cx.theme().typography.text_family.clone());
    let mut code_font = gpui::font(cx.theme().typography.code_family.clone());
    code_font.features = gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]));
    let mut runs = Vec::with_capacity(parts.len() + 1);
    if !label.is_empty() || parts.is_empty() {
        runs.push(gpui::TextRun {
            len: label.len(),
            font: text_font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    for part in parts {
        runs.push(gpui::TextRun {
            len: part.text.len(),
            font: if part.numeric {
                code_font.clone()
            } else {
                text_font.clone()
            },
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    StyledText::new(text).with_runs(runs)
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

/// Approximate resident cost of one projected row, including payload strings
/// retained by the row but excluding renderer-owned element state.
pub fn row_resident_bytes(row: &Row) -> usize {
    let text_bytes = match row {
        Row::User {
            text, attachments, ..
        } => text.len() + attachments.iter().map(String::len).sum::<usize>(),
        Row::Assistant { text, .. } => text.len(),
        Row::QuestionReply { data, .. } => {
            data.text.len()
                + data.call_id.len()
                + data.outcome.len()
                + data
                    .questions
                    .iter()
                    .map(|q| {
                        q.id.len() + q.question.len() + q.header.as_ref().map_or(0, String::len)
                    })
                    .sum::<usize>()
                + data
                    .answers
                    .iter()
                    .map(|a| {
                        a.id.len()
                            + a.selected.iter().map(String::len).sum::<usize>()
                            + a.custom.as_ref().map_or(0, String::len)
                    })
                    .sum::<usize>()
        }
        Row::Reasoning { text, language, .. } => text.len() + language.len(),
        Row::Notice { text, .. } | Row::SystemPrompt { text, .. } | Row::Error { text, .. } => {
            text.len()
        }
        Row::Context { node, .. } => {
            node.content
                .iter()
                .map(|block| match block {
                    crate::units::u115a::model::ContentBlock::Text { text } => text.len(),
                    other => serde_json::to_string(other).map_or(0, |text| text.len()),
                })
                .sum::<usize>()
                + serde_json::to_string(&node.source).map_or(0, |text| text.len())
        }
        Row::Process { title, running, .. } => {
            title.len() + running.as_ref().map_or(0, String::len)
        }
        Row::Tool {
            args_raw,
            result_text,
            result_content,
            metadata,
            ..
        } => {
            args_raw.len()
                + result_text.len()
                + metadata.as_ref().map_or(0, String::len)
                + result_content
                    .iter()
                    .map(|part| serde_json::to_string(part).map_or(0, |text| text.len()))
                    .sum::<usize>()
        }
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
        Row::RunningStatus { .. } | Row::InheritedHistory { .. } => 0,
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
    process: Option<&ProcessRowInteraction>,
    question_reply: Option<&QuestionReplyInteraction>,
    cx: &App,
) -> gpui::AnyElement {
    if let Row::Compaction { .. } = row {
        return render_compaction_row(row, compaction, cx);
    }
    render_row_impl(row, turn_tail, system_prompt, process, question_reply, cx)
}

/// Render one row with an optional shell compaction opener. [`render_row`]
/// remains the adapter for rows without compaction preview state.
pub fn render_row_with_compaction(
    row: &Row,
    binding: Option<&CompactionRowBinding>,
    cx: &App,
) -> gpui::AnyElement {
    render_row_with_interactions(row, binding, None, None, None, None, cx)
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
    let mut divider_pending = snapshot.inherited_seed_seq;
    for transcript_row in &snapshot.rows {
        let mut emit = |mut row: Row| {
            enforce_row_budget(&mut row, max_item_bytes);
            let row_bytes = row_resident_bytes(&row);
            while !out.is_empty()
                && (out.len() >= max_items || resident_bytes + row_bytes > max_bytes)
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
        push_inherited_divider_before(&mut emit, &mut divider_pending, transcript_row.anchor_seq());
        push_browser_row(&mut emit, transcript_row, lang);
    }
    {
        let mut emit = |row: Row| {
            let row_bytes = row_resident_bytes(&row);
            while !out.is_empty()
                && (out.len() >= max_items || resident_bytes + row_bytes > max_bytes)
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
        flush_inherited_divider(&mut emit, &mut divider_pending);
    }
    let mut rows: Vec<_> = out.into_iter().collect();
    mark_user_action_visibility(&mut rows);
    rows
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

fn process_icon_px(activity_kind: ProcessActivity) -> f32 {
    match activity_kind {
        ProcessActivity::Commands
        | ProcessActivity::WebSearch
        | ProcessActivity::Plan
        | ProcessActivity::Questions => 16.0,
        ProcessActivity::Read
        | ProcessActivity::ReadImage
        | ProcessActivity::Search
        | ProcessActivity::Write
        | ProcessActivity::Edit
        | ProcessActivity::Code
        | ProcessActivity::WebFetch
        | ProcessActivity::Subagents
        | ProcessActivity::Tools
        | ProcessActivity::Context => 14.0,
    }
}

fn first_line(text: &str) -> &str {
    text.split_once('\n').map_or(text, |(first, _)| first)
}

fn strip_markdown_strong(text: &str) -> String {
    text.replace("**", "")
}

fn process_toggle_key(action: RowCallback) -> impl Fn(&gpui::KeyDownEvent, &mut Window, &mut App) {
    move |event, window, cx| {
        if event.is_held || !matches!(event.keystroke.key.as_str(), "enter" | "space") {
            return;
        }
        cx.stop_propagation();
        action(window, cx);
    }
}

/// Shared DisclosureRow chrome used by Think and Skill rows. This mirrors the
/// oracle's 24px tertiary row, 16px leading slot, 6px gap, 14px glyph, lazy body,
/// whole-row click, and Enter/Space keyboard toggling.
fn disclosure_process_row(
    id: String,
    glyph: &'static str,
    title: String,
    summary: String,
    summary_error: bool,
    open: bool,
    expandable: bool,
    toggle: RowCallback,
    body: Option<gpui::AnyElement>,
    cx: &App,
) -> gpui::AnyElement {
    let p = cx.theme().palette;
    let delta = cx.theme().typography.delta();
    let row_height = 24.0 + delta;
    let icon_size = 14.0 + delta;
    let leading_size = 16.0 + delta;
    let group = format!("process-row-{id}");
    let ink = if summary_error {
        p.alias_state_error_primary
    } else {
        p.alias_label_tertiary
    };
    let leading = if open {
        icon("chevron-up-outline")
            .size(icon_size)
            .color(ink)
            .into_any_element()
    } else {
        div()
            .relative()
            .size(px(leading_size))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .child(
                div()
                    .group_hover(group.clone(), |style| {
                        style.opacity(if expandable { 0.0 } else { 1.0 })
                    })
                    .child(icon(glyph).size(icon_size).color(ink)),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.0)
                    .group_hover(group.clone(), |style| {
                        style.opacity(if expandable { 1.0 } else { 0.0 })
                    })
                    .child(icon("chevron-down-outline").size(icon_size).color(ink)),
            )
            .into_any_element()
    };
    let mut header = div()
        .id(gpui::SharedString::from(format!("process-row-{id}")))
        .group(group.clone())
        .flex()
        .flex_row()
        .items_center()
        .h(px(row_height))
        .min_w_0()
        .overflow_hidden()
        .text_size(px(cx.theme().typography.secondary_size()))
        .line_height(px(row_height))
        .text_color(p.alias_label_tertiary)
        .child(div().flex_none().child(leading))
        .child(div().flex_none().ml(px(6.0)).text_color(ink).child(title));
    if !summary.is_empty() {
        header = header
            .child(
                div()
                    .flex_none()
                    .mx(px(8.0))
                    .size(px(2.0))
                    .rounded_full()
                    .bg(p.alias_label_tertiary),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(ink)
                    .child(summary),
            );
    }
    if expandable {
        header = header
            .cursor_pointer()
            .focusable()
            .tab_index(0)
            .focus_ring(cx)
            .hover(|style| style.text_color(p.alias_label_secondary))
            .on_click({
                let toggle = toggle.clone();
                move |_, window, cx| toggle(window, cx)
            })
            .on_key_down(process_toggle_key(toggle));
    }
    let mut root = div().flex().flex_col().min_w_0().w_full().child(header);
    if open {
        if let Some(body) = body {
            root = root.child(body);
        }
    }
    root.into_any_element()
}

fn exact_error_from_metadata(metadata: Option<&str>) -> Option<ExactToolError> {
    let value = serde_json::from_str::<serde_json::Value>(metadata?).ok()?;
    let error = value.get("error")?.as_object()?;
    let mut extra = std::collections::BTreeMap::new();
    if let Some(reason) = error.get("reason").and_then(serde_json::Value::as_str) {
        extra.insert("reason".into(), serde_json::Value::String(reason.into()));
    }
    Some(ExactToolError {
        name: error.get("name")?.as_str()?.into(),
        code: error.get("code")?.as_str()?.into(),
        extra,
    })
}

fn exact_meta_from_metadata(metadata: Option<&str>) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(metadata?)
        .ok()?
        .get("meta")
        .cloned()
}

#[allow(clippy::too_many_arguments)]
fn exact_tool_block(
    seq: u64,
    call_id: &str,
    name: &str,
    phase: &str,
    args_raw: &str,
    result_content: &[serde_json::Value],
    is_error: bool,
    metadata: Option<&str>,
) -> ExactToolCallBlock {
    let durable_seq = (seq / 1024) as i64;
    if phase == "result" {
        ExactToolCallBlock::Result(ToolResultNode {
            kind: "tool-result".into(),
            seq: durable_seq,
            time: durable_seq,
            call_id: call_id.into(),
            parent_call_id: None,
            name: name.into(),
            args: ToolArgs::from_text(args_raw),
            call: Some(ToolCallHead {
                name: name.into(),
                args_raw: args_raw.into(),
            }),
            call_time: Some(durable_seq),
            content: result_content
                .iter()
                .filter_map(ToolContentBlock::from_value)
                .collect(),
            is_error,
            error: exact_error_from_metadata(metadata),
            meta: exact_meta_from_metadata(metadata),
            sub_calls: Vec::new(),
        })
    } else {
        ExactToolCallBlock::Running(RunningToolCall {
            phase: if phase == "preparing" {
                RunningPhase::Preparing
            } else {
                RunningPhase::Start
            },
            call_id: call_id.into(),
            parent_call_id: None,
            name: name.into(),
            args: ToolArgs::streaming(args_raw),
            args_raw: Some(args_raw.into()),
            sub_calls: Vec::new(),
        })
    }
}

fn translate_conversation<'a>(cx: &'a App) -> impl Fn(&str, &[(&str, String)]) -> String + 'a {
    let locale = render_locale(cx);
    move |key, args| {
        let pairs = args
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect::<Vec<_>>();
        MessageCatalog::new(locale).text_with("conversation", key, &pairs)
    }
}

fn translate_skill(cx: &App, key: &str) -> String {
    MessageCatalog::new(render_locale(cx)).text("skill", key)
}

fn reasoning_row(
    seq: u64,
    text: &str,
    language: &str,
    running: bool,
    interaction: Option<&ProcessRowInteraction>,
    cx: &App,
) -> gpui::AnyElement {
    let open = interaction.is_some_and(|state| state.open);
    let noop: RowCallback = Rc::new(|_, _| {});
    let toggle = interaction.map_or(noop.clone(), |state| state.toggle.clone());
    let model = reasoning_row_model(text, running, open, true);
    let locale = Locale::from_tag(language).unwrap_or_default();
    render_reasoning_row(&format!("flat-{seq}"), &model, None, toggle, locale, cx)
}

fn skill_row(
    seq: u64,
    name: &str,
    args_raw: &str,
    result_text: &str,
    is_error: bool,
    interaction: Option<&ProcessRowInteraction>,
    cx: &App,
) -> gpui::AnyElement {
    let delta = cx.theme().typography.delta();
    let skill_name = serde_json::from_str::<serde_json::Value>(args_raw)
        .ok()
        .and_then(|args| {
            args.get("name")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| {
            if args_raw.is_empty() {
                String::new()
            } else {
                first_line(args_raw).to_owned()
            }
        });
    let output = if result_text.is_empty() {
        None
    } else {
        Some(result_text.to_owned())
    };
    let error_summary =
        is_error.then(|| output.as_deref().map(first_line).unwrap_or("").to_owned());
    let summary = error_summary.clone().unwrap_or(skill_name);
    let open = interaction.is_some_and(|state| state.open) && output.is_some();
    let noop: RowCallback = Rc::new(|_, _| {});
    let toggle = interaction.map_or(noop.clone(), |state| state.toggle.clone());
    let body = open.then(|| {
        let p = cx.theme().palette;
        div()
            .mt(px(4.0))
            .mb(px(4.0))
            .ml(px(4.0))
            .max_h(px(260.0))
            .overflow_hidden()
            .rounded(px(radius::MD))
            .border(px(0.5))
            .border_color(p.alias_border_l2)
            .bg(p.alias_markdown_code_block)
            .child(
                div()
                    .px(px(12.0))
                    .pt(px(8.0))
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(p.alias_label_tertiary)
                    .child(translate_skill(cx, "row.instructions").to_uppercase()),
            )
            .child(
                div()
                    .px(px(12.0))
                    .pt(px(4.0))
                    .pb(px(12.0))
                    .whitespace_normal()
                    .text_color(p.alias_label_secondary)
                    .font_family(cx.theme().typography.text_family.clone())
                    .text_size(px(13.0))
                    .line_height(px(20.0 + delta))
                    .child(output.clone().unwrap_or_default()),
            )
            .into_any_element()
    });
    disclosure_process_row(
        format!("skill-{seq}-{name}"),
        "skill-outline",
        translate_skill(cx, "row.title"),
        summary,
        is_error,
        open,
        output.is_some(),
        toggle,
        body,
        cx,
    )
}

#[allow(clippy::too_many_arguments)]
fn native_tool_row(
    seq: u64,
    call_id: &str,
    name: &str,
    phase: &str,
    depth: usize,
    args_raw: &str,
    result_text: &str,
    result_content: &[serde_json::Value],
    is_error: bool,
    metadata: Option<&str>,
    interaction: Option<&ProcessRowInteraction>,
    cx: &App,
) -> gpui::AnyElement {
    if name == "skill" {
        return skill_row(
            seq,
            call_id,
            args_raw,
            result_text,
            is_error,
            interaction,
            cx,
        );
    }
    let block = exact_tool_block(
        seq,
        call_id,
        name,
        phase,
        args_raw,
        result_content,
        is_error,
        metadata,
    );
    let locale = render_locale(cx).code().to_owned();
    let translate = translate_conversation(cx);
    let actions = ToolRowActions {
        toggle: interaction.and_then(|state| {
            if state.open || phase == "result" || !args_raw.is_empty() {
                Some(state.toggle.clone())
            } else {
                None
            }
        }),
        open_file: None,
        inspect: interaction.and_then(|state| state.inspect.clone()),
        open_url: None,
        panel: None,
    };
    let row = render_assembled_tool_row(
        &block,
        name,
        None,
        None,
        &locale,
        interaction.is_some_and(|state| state.open),
        &actions,
        &translate,
        cx,
    );
    div()
        .id(gpui::SharedString::from(format!(
            "transcript-tool-{call_id}"
        )))
        .pl(px((depth as f32) * 16.0))
        .child(row)
        .into_any_element()
}

/// Render one row with the oracle transcript geometry. Interactive turn tails
/// require the shell-owned interaction state.
pub fn render_row(
    row: &Row,
    interaction: Option<&TurnTailInteraction>,
    cx: &App,
) -> gpui::AnyElement {
    render_row_impl(row, interaction, None, None, None, cx)
}

/// Oracle MessageItem InheritedHistoryNodeView: hairline – branch glyph caption
/// – hairline, padding 2px 0 20px, tertiary ink, font-delta-aware glyph edge.
pub fn render_inherited_history_divider(cx: &App) -> gpui::AnyElement {
    let c = cx.theme().palette;
    let delta = cx.theme().typography.delta();
    let locale = render_locale(cx);
    let line = || {
        div()
            .flex_1()
            .min_w(px(16.0))
            .h(px(0.5))
            .bg(c.alias_border_l2)
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .pt(px(2.0))
        .pb(px(20.0))
        .child(line())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .text_color(c.alias_label_tertiary)
                .child(icon("branch-outline").size(14.0 + delta))
                .child(
                    div()
                        .text_size(px(13.0 + delta))
                        .line_height(px(24.0 + delta))
                        .child(locale_t(locale, "message.inheritedHistory")),
                ),
        )
        .child(line())
        .into_any_element()
}

fn render_row_impl(
    row: &Row,
    interaction: Option<&TurnTailInteraction>,
    system_prompt: Option<&SystemPromptInteraction>,
    process: Option<&ProcessRowInteraction>,
    question_reply: Option<&QuestionReplyInteraction>,
    cx: &App,
) -> gpui::AnyElement {
    let c = cx.theme().palette;
    match row {
        Row::QuestionReply { data, .. } => {
            let locale = render_locale(cx);
            if let Some(interaction) = question_reply {
                return question_reply_bubble(
                    data,
                    locale,
                    interaction.copied,
                    interaction.copy.clone(),
                    cx,
                );
            }
            let text = question_reply_clipboard(data, locale);
            question_reply_bubble(
                data,
                locale,
                false,
                Rc::new(move |_, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                }),
                cx,
            )
        }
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
        Row::User {
            seq,
            text,
            attachments,
            actions_visible,
            ..
        } => {
            let mut stack = div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(8.0))
                .max_w(px(525.0));
            if !attachments.is_empty() {
                stack = stack.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(8.0))
                        .children(attachments.iter().map(|attachment| {
                            div()
                                .w(px(240.0))
                                .min_h(px(64.0))
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(px(dsh_ui_prelude::metrics::radius::LG))
                                .border(px(0.5))
                                .border_color(c.alias_border_l2)
                                .bg(c.specific_input_major)
                                .text_size(px(14.0))
                                .line_height(px(22.0))
                                .text_color(c.alias_label_primary)
                                .child(attachment.clone())
                        })),
                );
            }
            if !text.is_empty() {
                stack = stack.child(
                    div()
                        .max_w_full()
                        .px(px(16.0))
                        .py(px(10.0))
                        .rounded(px(dsh_ui_prelude::metrics::radius::XL))
                        .bg(c.specific_bubble)
                        .text_color(c.alias_label_primary)
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .child(text.clone()),
                );
            }
            let copy_text = text.clone();
            let copy_action: RowCallback = Rc::new(move |_window, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy_text.clone()));
            });
            let mut action_model =
                MessageIconActionsModel::new(text.clone(), None, 0, MessageClockSide::Start);
            action_model.branch = BranchAction::Hidden;
            let actions = render_message_icon_actions(
                &format!("transcript-user-{seq}"),
                &action_model,
                copy_action,
                None,
                Vec::new(),
                None,
                render_locale(cx),
                cx,
            );
            let mut action_row = div().child(actions);
            if !actions_visible {
                action_row = action_row
                    .opacity(0.0)
                    .group_hover("user-message-row", |style| style.opacity(1.0));
            }
            div()
                .group("user-message-row")
                .w_full()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(6.0))
                .child(stack)
                .child(action_row)
                .into_any_element()
        }
        Row::Assistant { text, .. } => div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .min_w_0()
            .text_color(c.alias_label_primary)
            .text_size(px(14.0))
            .line_height(px(24.0))
            .child(markdown_document(text, None, cx))
            .into_any_element(),
        Row::Reasoning {
            seq,
            text,
            language,
            running,
        } => reasoning_row(*seq, text, language, *running, process, cx),
        Row::Process {
            seq,
            title,
            running,
            activity: process_activity,
            ..
        } => {
            if let Some(state) = process {
                return disclosure_process_row(
                    format!("group-{seq}"),
                    process_icon(*process_activity),
                    running.as_ref().unwrap_or(title).clone(),
                    String::new(),
                    false,
                    state.open,
                    true,
                    state.toggle.clone(),
                    None,
                    cx,
                );
            }
            let delta = cx.theme().typography.delta();
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .h(px(24.0 + delta))
                .text_size(px(cx.theme().typography.content_font_size))
                .line_height(px(24.0 + delta))
                .text_color(if running.is_some() {
                    c.alias_label_shimmer
                } else {
                    c.alias_label_tertiary
                })
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(16.0 + delta))
                        .child(
                            icon(process_icon(*process_activity))
                                .size(process_icon_px(*process_activity) + delta),
                        ),
                )
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(running.clone().unwrap_or_else(|| title.clone())),
                )
                .into_any_element()
        }
        Row::Tool {
            seq,
            call_id,
            name,
            phase,
            depth,
            args_raw,
            result_text,
            result_content,
            is_error,
            metadata,
            ..
        } => native_tool_row(
            *seq,
            call_id,
            name,
            phase,
            *depth,
            args_raw,
            result_text,
            result_content,
            *is_error,
            metadata.as_deref(),
            process,
            cx,
        ),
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
        Row::InheritedHistory { .. } => render_inherited_history_divider(cx),
        Row::RunningStatus {
            start_time_ms,
            now_ms,
            holding,
        } => render_running_status(*start_time_ms, *now_ms, *holding, render_locale(cx), cx),
        Row::TurnStatus {
            seq,
            label,
            duration,
            message_count,
            tool_call_count,
            subagent_count,
            ..
        } => {
            let delta = cx.theme().typography.delta();
            let locale = render_locale(cx);
            let replacement_status = label == &locale_t(locale, "message.stopped")
                || label == &locale_t(locale, "message.turnProcess.failed");
            let disclosure = if replacement_status { None } else { process };
            let mut content = div()
                .flex()
                .flex_row()
                .items_center()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(duration_label_styled_text(
                    label,
                    duration,
                    c.alias_label_tertiary.into(),
                    cx,
                ));
            if let Some(state) = disclosure {
                let chevron = dsh_ui_prelude::gpui::svg()
                    .path(dsh_ui_prelude::icons::icon_asset_path(
                        "chevron-down-outline",
                        dsh_ui_prelude::icons::IconWeight::Regular,
                    ))
                    .size(px(14.0))
                    .text_color(c.alias_label_tertiary)
                    .with_transformation(dsh_ui_prelude::gpui::Transformation::rotate(
                        dsh_ui_prelude::gpui::radians(if state.open {
                            std::f32::consts::PI
                        } else {
                            0.0
                        }),
                    ));
                content = content.child(div().flex_none().ml(px(4.0)).child(chevron));
            }
            let mut root = div()
                .id(("turn-process-row", *seq))
                .w_full()
                .h(px(33. + delta))
                .pb(px(8.))
                .border_b(px(0.5))
                .border_color(c.alias_border_l2)
                .text_size(px(cx.theme().typography.content_font_size))
                .line_height(px(24. + delta))
                .text_color(c.alias_label_tertiary)
                .child(content);
            if let (Some(messages), Some(tool_calls), Some(subagents)) =
                (*message_count, *tool_call_count, *subagent_count)
            {
                root = root.debug_selector(move || {
                    format!(
                        "turn-process messages={messages} tool-calls={tool_calls} subagents={subagents}"
                    )
                    .into()
                });
            }
            if let Some(state) = disclosure {
                let toggle = state.toggle.clone();
                root = root
                    .cursor_pointer()
                    .focusable()
                    .tab_index(0)
                    .focus_ring(cx)
                    .hover(|style| style.text_color(c.alias_label_secondary))
                    .on_click(move |_, window, cx| toggle(window, cx))
                    .on_key_down(process_toggle_key(state.toggle.clone()));
            }
            root.into_any_element()
        }
        Row::Context { seq, node } => {
            let open = process.is_some_and(|state| state.open);
            let noop: RowCallback = Rc::new(|_, _| {});
            let toggle = process.map_or(noop, |state| state.toggle.clone());
            crate::units::u116b::context_injection::render_context_injection_row(
                &format!("transcript-{seq}"),
                node,
                open,
                toggle,
                render_locale(cx),
                cx,
            )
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
    use crate::browser::{BrowserEvent, BrowserTranscriptAssembler};
    use dsh_client_ui_conversation::units::u117a::assembler::{ConversationAssembler, Event};
    use dsh_ui_prelude::serde_json::json;

    #[test]
    fn only_the_trailing_reasoning_block_shimmers_while_streaming() {
        let mut rows = Vec::new();
        let blocks = [
            AssistantBlock::Reasoning("first".into()),
            AssistantBlock::Reasoning("second".into()),
        ];
        push_blocks(&mut rows, 1, &blocks, true, "en");
        assert!(matches!(
            rows.as_slice(),
            [
                Row::Reasoning { running: false, .. },
                Row::Reasoning { running: true, .. }
            ]
        ));
        rows.clear();
        push_blocks(&mut rows, 1, &blocks, false, "en");
        assert!(matches!(
            rows.as_slice(),
            [
                Row::Reasoning { running: false, .. },
                Row::Reasoning { running: false, .. }
            ]
        ));
    }
    #[test]
    fn answered_ask_has_a_separate_reply_at_the_result() {
        let mut assembler = BrowserTranscriptAssembler::new();
        let arguments = serde_json::json!({
            "questions": [{"id":"label","header":"Label selection","question":"Which label?"}]
        });
        let append = |kind, seq, data| BrowserEvent {
            surface_op: Some(json!("append")),
            ..BrowserEvent::durable(kind, seq, seq * 10.0, data)
        };
        assembler.apply(append(
            "tool/call",
            2.0,
            serde_json::json!({
                "turn":1,"step":1,"callId":"ask","name":"ask_user_question",
                "arguments":arguments.to_string()
            }),
        ));
        assert!(
            !browser_rows(&assembler.snapshot(), "en")
                .iter()
                .any(|row| matches!(row, Row::QuestionReply { .. }))
        );
        assembler.apply(append(
            "tool/result", 5.0,
            serde_json::json!({
                "turn":1,"step":1,"message":{"source":{"callId":"ask"},"content":[
                    {"type":"text","text":r#"{"answers":[{"id":"label","selected":["Read Result"]}]}"#}
                ],"isError":false}
            }),
        ));
        let rows = browser_rows(&assembler.snapshot(), "en");
        assert!(matches!(rows.as_slice(), [
            Row::Tool { .. }, Row::QuestionReply { seq, data }
        ] if *seq == browser_seq(5.0) && data.time == 50
            && data.questions[0].question == "Which label?"
            && data.answers[0].selected == ["Read Result"]));
    }
    #[test]
    fn inherited_end_seed_projects_one_divider_at_the_boundary() {
        let mut assembler = BrowserTranscriptAssembler::new();
        let user = |seq, text| BrowserEvent {
            surface_op: Some(json!("append")),
            ..BrowserEvent::durable(
                "user/message",
                seq,
                seq * 10.0,
                json!({"content":[{"type":"text","text":text}],"source":{"kind":"user"}}),
            )
        };
        assembler.apply(user(2.0, "inherited"));
        assembler.apply(user(4.0, "still inherited"));
        assembler.apply(BrowserEvent::durable(
            "session/end-seed",
            5.0,
            50.0,
            json!({"inherited": true}),
        ));
        assembler.apply(user(7.0, "own"));
        let rows = browser_rows(&assembler.snapshot(), "en");
        assert!(matches!(
            rows.as_slice(),
            [
                Row::User { .. },
                Row::User { .. },
                Row::InheritedHistory { seq },
                Row::User { .. },
            ] if *seq == browser_seq(5.0)
        ));
    }

    #[test]
    fn non_inherited_end_seed_and_missing_marker_project_no_divider() {
        let mut assembler = BrowserTranscriptAssembler::new();
        let user = |seq, text| BrowserEvent {
            surface_op: Some(json!("append")),
            ..BrowserEvent::durable(
                "user/message",
                seq,
                seq * 10.0,
                json!({"content":[{"type":"text","text":text}],"source":{"kind":"user"}}),
            )
        };
        assembler.apply(user(2.0, "only"));
        assert!(
            !browser_rows(&assembler.snapshot(), "en")
                .iter()
                .any(|row| matches!(row, Row::InheritedHistory { .. }))
        );
        assembler.apply(BrowserEvent::durable(
            "session/end-seed",
            3.0,
            30.0,
            json!({}),
        ));
        assembler.apply(user(4.0, "after unmarked seed"));
        assert!(
            !browser_rows(&assembler.snapshot(), "en")
                .iter()
                .any(|row| matches!(row, Row::InheritedHistory { .. }))
        );
    }

    #[test]
    fn inherited_divider_is_the_tail_row_when_the_cut_is_the_window_end() {
        let mut assembler = BrowserTranscriptAssembler::new();
        assembler.apply(BrowserEvent {
            surface_op: Some(json!("append")),
            ..BrowserEvent::durable(
                "user/message",
                2.0,
                20.0,
                json!({"content":[{"type":"text","text":"inherited"}],"source":{"kind":"user"}}),
            )
        });
        assembler.apply(BrowserEvent::durable(
            "session/end-seed",
            5.0,
            50.0,
            json!({"inherited": true}),
        ));
        let rows = browser_rows(&assembler.snapshot(), "en");
        assert!(matches!(
            rows.as_slice(),
            [Row::User { .. }, Row::InheritedHistory { .. }]
        ));
    }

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
            inherited_seed_seq: None,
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
        assert!(matches!(&r[0], Row::User { text, .. } if text == "hi"));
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
            inherited_seed_seq: None,
        };

        let rows = browser_rows(&snapshot, "en");
        assert!(
            rows.iter().any(|row| matches!(
                row,
                Row::User { text, .. } if text == "visible user text"
            )),
            "typed user rows must remain: {rows:?}"
        );
        assert!(
            rows.iter().any(|row| matches!(
                row,
                Row::Assistant { text, .. } if text == "visible assistant answer"
            )),
            "typed assistant rows must remain: {rows:?}"
        );
        assert!(
            rows.iter().any(|row| matches!(
                row,
                Row::Tool { name, result_text, .. } if name == "read" && result_text == "tool result text"
            )),
            "typed tool rows must remain: {rows:?}"
        );
        assert!(
            !rows
                .iter()
                .any(|row| matches!(row, Row::Assistant { text, .. } if text.is_empty())),
            "metadata-only assistant rows are not user content: {rows:?}"
        );
        let transcript_text = rows
            .iter()
            .filter_map(|row| match row {
                Row::User { text, .. }
                | Row::Assistant { text, .. }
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
            inherited_seed_seq: None,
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
            rows.iter().any(|row| matches!(
                row,
                Row::Context { node, .. }
                    if node.content
                        == vec![crate::units::u115a::model::ContentBlock::Text {
                            text: "typed\n context body".into(),
                        }]
            )),
            "context rows must project as exact context-injection rows with lossless content: {rows:?}"
        );
        assert!(
            rows.iter().any(|row| matches!(
                row,
                Row::Error { text, .. } if text == "model failed"
            )),
            "turn errors must project their typed message: {rows:?}"
        );
        let visible = rows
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
    fn typed_system_prompt_surface_is_localized_content_not_unknown_or_json() {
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
            inherited_seed_seq: None,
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
    fn user_actions_follow_oracle_active_descendant_visibility() {
        let snapshot = BrowserTranscriptSnapshot {
            rows: vec![
                browser_user_row(1.0, "first"),
                BrowserTranscriptRow::Assistant(BrowserAssistantRow {
                    key: "assistant:1".into(),
                    anchor_seq: 2.0,
                    time: 2.0,
                    turn: 1,
                    step: 1,
                    status: "done".into(),
                    blocks: vec![BrowserAssistantBlock::Text {
                        text: "answer".into(),
                    }],
                    usage: None,
                    provider_metadata: None,
                    request_config: None,
                    timing: None,
                    interrupted: false,
                }),
                browser_user_row(3.0, "latest"),
                BrowserTranscriptRow::Assistant(BrowserAssistantRow {
                    key: "assistant:2".into(),
                    anchor_seq: 4.0,
                    time: 4.0,
                    turn: 2,
                    step: 1,
                    status: "done".into(),
                    blocks: vec![BrowserAssistantBlock::Text {
                        text: "second answer".into(),
                    }],
                    usage: None,
                    provider_metadata: None,
                    request_config: None,
                    timing: None,
                    interrupted: false,
                }),
            ],
            running: true,
            revision: 3,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
            inherited_seed_seq: None,
        };
        let rows = browser_rows(&snapshot, "en");
        let visibility = rows
            .iter()
            .filter_map(|row| match row {
                Row::User {
                    text,
                    actions_visible,
                    ..
                } => Some((text.as_str(), *actions_visible)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(visibility, [("first", false), ("latest", true)]);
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
            inherited_seed_seq: None,
        };
        let rows = browser_rows_tail_within(&snapshot, "en", 64 * 1024, 5, usize::MAX);
        let texts: Vec<&str> = rows
            .iter()
            .map(|row| match row {
                Row::User { text, .. } => text.as_str(),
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
                Row::User { text, .. } => text.as_str(),
                other => panic!("unexpected row: {other:?}"),
            })
            .collect();
        assert_eq!(byte_texts, ["row-31", "row-32"]);
        assert!(byte_bounded.iter().map(row_resident_bytes).sum::<usize>() <= tail_two_bytes);
    }
    #[test]
    fn exact_generic_tool_model_preserves_wire_summary_and_error_line() {
        let block = exact_tool_block(
            5 * 1024,
            "call-1",
            "mcp__tinyfish__browse",
            "result",
            "{\"description\":\"Inspect GitHub\\nignored\",\"url\":\"https://example.com\"}",
            &[json!({"type":"text","text":"Error: first failure\nsecond failure"})],
            true,
            None,
        );
        let model = dsh_client_ui_tool::units::u127a::tool_row_model(
            "mcp__tinyfish__browse",
            &block,
            None,
            None,
            None,
        );
        assert_eq!(model.title_key, "tool.title.generic");
        assert_eq!(model.summary, "mcp__tinyfish__browse · Inspect GitHub");
        assert_eq!(model.error_summary.as_deref(), Some("Error: first failure"));
        assert_eq!(
            model.output.as_deref(),
            Some("Error: first failure\nsecond failure")
        );
    }

    #[test]
    fn reasoning_summary_is_first_line_without_strong_markers() {
        assert_eq!(
            strip_markdown_strong(first_line("**Plan** first\n**detail** second")),
            "Plan first"
        );
    }

    #[test]
    fn tool_row_residency_counts_structured_result_content() {
        let row = Row::Tool {
            seq: 1,
            call_id: "call".into(),
            name: "tool".into(),
            phase: "result".into(),
            depth: 0,
            args_raw: String::new(),
            result_text: String::new(),
            result_content: vec![json!({"type":"text","text":"abc"})],
            is_error: false,
            metadata: None,
        };
        assert!(row_resident_bytes(&row) >= std::mem::size_of::<Row>() + 27);
    }
}
