//! Transcript projection and GPUI rendering for the chat body.
//!
//! Conversation nodes become display rows: user bubbles, assistant
//! markdown, step-process groups (consecutive tool/context work between
//! assistant prose), retry/max-token notices, and turn errors.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};

use dsh_client_ui_conversation::units::u117a::assembler::ConversationSnapshot;
use dsh_client_ui_conversation::units::u117a::records::{
    AssistantBlock, CompactionProgress, ConversationNode, ToolCallBlock, content_text,
};
use dsh_client_ui_tool::units::u127a::{
    RunningPhase, RunningToolCall, ToolArgs as NativeToolArgs,
    ToolCallBlock as NativeToolCallBlock, ToolCallHead, ToolContentBlock,
    ToolError as NativeToolError, ToolResultNode as NativeToolResultNode, ToolRowActions,
    assemble_tool_row, tool_row as render_native_tool_row,
};
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::gpui::{App, Window};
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
use super::markdown_view::{MarkdownLinkHandler, markdown_document};
use super::model::{
    AssistantBlock as ChatAssistantBlock, AssistantChatData, AssistantMessageNode,
    TurnEndReason as ChatTurnEndReason, TurnProcessChatData, TurnStatus as ChatTurnStatus,
    TurnTailChatData,
};
use super::process::{process_title, running_title, summarize};
use crate::units::u115a::model::CompactionSummaryNode;
use crate::units::u116b::controls::RowCallback;
use crate::units::u116b::turn_tail::{TurnTailViewModel, render_turn_tail_node};
use crate::units::u126a::commands::UiAction;
use crate::units::u126a::running::render_running_status;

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

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    User {
        seq: u64,
        text: String,
        attachments: Vec<String>,
    },
    Assistant {
        seq: u64,
        text: String,
        streaming: bool,
        metadata: Option<String>,
    },
    Reasoning {
        seq: u64,
        key: String,
        text: String,
        streaming: bool,
    },
    Process {
        seq: u64,
        title: String,
        running: Option<String>,
        calls: usize,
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
        metadata: Option<String>,
        call: BrowserToolCall,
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
            | Self::Tool { seq, .. }
            | Self::Compaction { seq, .. }
            | Self::Command { seq, .. }
            | Self::Notice { seq, .. }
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
        });
        self.calls.clear();
        self.contexts = 0;
    }
}

fn push_blocks(rows: &mut Vec<Row>, seq: u64, blocks: &[AssistantBlock], streaming: bool) {
    for (block_index, b) in blocks.iter().enumerate() {
        match b {
            AssistantBlock::Reasoning(r) if !r.trim().is_empty() => rows.push(Row::Reasoning {
                seq,
                key: format!("legacy:{seq}:{block_index}"),
                text: r.clone(),
                streaming,
            }),
            AssistantBlock::Text(s) if !s.trim().is_empty() => rows.push(Row::Assistant {
                seq,
                text: s.clone(),
                streaming,
                metadata: None,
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
                push_blocks(&mut out, seq, blocks, false);
            }
            other => {
                group.flush(&mut out, lang);
                match other {
                    ConversationNode::User { content, .. }
                    | ConversationNode::Steering { content, .. } => out.push(Row::User {
                        seq,
                        text: content_text(content),
                        attachments: Vec::new(),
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
        push_blocks(&mut out, u64::MAX, &p.blocks, true);
    }
    out
}

fn browser_seq(seq: f64) -> u64 {
    (seq.max(0.0) * 1024.0).round() as u64
}

fn compact_json(value: &serde_json::Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "{}".into())
}

fn assistant_metadata(row: &crate::browser::BrowserAssistantRow) -> Option<String> {
    let mut metadata = serde_json::Map::new();
    metadata.insert("status".into(), row.status.clone().into());
    if let Some(usage) = &row.usage {
        metadata.insert("usage".into(), usage.clone());
    }
    if let Some(provider) = &row.provider_metadata {
        metadata.insert(
            "provider".into(),
            serde_json::json!({"provider": provider.provider, "model": provider.model}),
        );
    }
    if let Some(config) = &row.request_config {
        metadata.insert("requestConfig".into(), config.clone());
    }
    if let Some(timing) = &row.timing {
        metadata.insert(
            "timing".into(),
            serde_json::json!({
                "stepStartTime": timing.step_start_time,
                "firstTokenTime": timing.first_token_time,
                "completedTime": timing.completed_time,
            }),
        );
    }
    if row.interrupted {
        metadata.insert("interrupted".into(), true.into());
    }
    let value = serde_json::Value::Object(metadata);
    (value != serde_json::json!({"status": row.status})).then(|| compact_json(&value))
}

fn push_browser_tool(rows: &mut impl FnMut(Row), call: &BrowserToolCall, depth: usize) {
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
        is_error: call.is_error,
        metadata,
        call: call.clone(),
    });
    for child in &call.sub_calls {
        push_browser_tool(rows, child, depth + 1);
    }
}

fn surface_display_text(row: &BrowserSurfaceRow) -> String {
    let content = row
        .content
        .iter()
        .filter_map(|part| part.get("text").and_then(serde_json::Value::as_str))
        .collect::<Vec<_>>()
        .join("\n");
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
/// [`rows`], this path does not collapse tool calls into process summaries and
/// carries attachment/request/provider/tool metadata through to the renderer.
fn push_browser_row(out: &mut impl FnMut(Row), row: &BrowserTranscriptRow, lang: &str) {
    match row {
        BrowserTranscriptRow::Assistant(row) => {
            let metadata = assistant_metadata(row);
            let mut visible_text = false;
            for (block_index, block) in row.blocks.iter().enumerate() {
                match block {
                    BrowserAssistantBlock::Text { text } if !text.trim().is_empty() => {
                        visible_text = true;
                        out(Row::Assistant {
                            seq: browser_seq(row.anchor_seq),
                            text: text.clone(),
                            streaming: row.status == "running",
                            metadata: metadata.clone(),
                        });
                    }
                    BrowserAssistantBlock::Reasoning { text } if !text.trim().is_empty() => {
                        out(Row::Reasoning {
                            seq: browser_seq(row.anchor_seq),
                            key: format!("{}:{block_index}", row.key),
                            text: text.clone(),
                            streaming: row.status == "running",
                        });
                    }
                    _ => {}
                }
            }
            if !visible_text && metadata.is_some() {
                out(Row::Assistant {
                    seq: browser_seq(row.anchor_seq),
                    text: String::new(),
                    streaming: row.status == "running",
                    metadata,
                });
            }
        }
        BrowserTranscriptRow::Tool(row) => push_browser_tool(out, &row.call, 0),
        BrowserTranscriptRow::Turn(row) => out(Row::TurnProcess {
            seq: browser_seq(row.anchor_seq),
            row: Box::new(row.clone()),
        }),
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
                }),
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
                    text: surface_display_text(row),
                }),
                "turn-max-tokens" => out(Row::Notice {
                    seq,
                    text: t(lang, "message.maxTokens", &[]),
                }),
                "model-retry" => out(Row::Notice {
                    seq,
                    text: t(lang, "message.retry.started", &[]),
                }),
                _ => out(Row::Notice {
                    seq,
                    text: surface_display_text(row),
                }),
            }
        }
    }
}

fn browser_rows_uncapped(snapshot: &BrowserTranscriptSnapshot, lang: &str) -> Vec<Row> {
    let mut out = Vec::new();
    for row in &snapshot.rows {
        push_browser_row(&mut |row| out.push(row), row, lang);
    }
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
        Row::Assistant { text, metadata, .. } => {
            clip_budget(text, field_budget);
            if let Some(metadata) = metadata {
                clip_budget(metadata, field_budget);
            }
        }
        Row::Tool {
            args_raw,
            result_text,
            metadata,
            ..
        } => {
            clip_budget(args_raw, field_budget);
            clip_budget(result_text, field_budget);
            if let Some(metadata) = metadata {
                clip_budget(metadata, field_budget);
            }
        }
        Row::Reasoning { text, .. } | Row::Notice { text, .. } | Row::Error { text, .. } => {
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

/// Approximate resident cost of one projected row, including payload strings
/// retained by the row but excluding renderer-owned element state.
pub fn row_resident_bytes(row: &Row) -> usize {
    let text_bytes = match row {
        Row::User {
            text, attachments, ..
        } => text.len() + attachments.iter().map(String::len).sum::<usize>(),
        Row::Assistant { text, metadata, .. } => {
            text.len() + metadata.as_ref().map_or(0, String::len)
        }
        Row::Reasoning { text, .. } | Row::Notice { text, .. } | Row::Error { text, .. } => {
            text.len()
        }
        Row::Process { title, running, .. } => {
            title.len() + running.as_ref().map_or(0, String::len)
        }
        Row::Tool {
            args_raw,
            result_text,
            metadata,
            ..
        } => args_raw.len() + result_text.len() + metadata.as_ref().map_or(0, String::len),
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

fn legacy_disclosures() -> std::sync::MutexGuard<'static, LegacyRowDisclosures> {
    LEGACY_ROW_DISCLOSURES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn legacy_row_open(key: &str) -> bool {
    legacy_disclosures().open.contains(key)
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
    Rc::new(|destination, _window, cx| cx.open_url(&destination))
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
    let mut summary = String::new();
    let mut paragraph_start = 0usize;
    let bytes = text.as_bytes();
    while paragraph_start <= text.len() {
        let mut separator_end = text.len();
        let mut paragraph_end = text.len();
        let mut scan = paragraph_start;
        while scan + 1 < text.len() {
            if bytes[scan] == b'\n' {
                let mut end = scan + 1;
                while end < text.len() && matches!(bytes[end], b'\t' | b' ' | b'\r' | b'\n') {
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
        let paragraph = &text[paragraph_start..paragraph_end];
        if let Some(line) = paragraph
            .lines()
            .next()
            .map(str::trim)
            .filter(|line| !line.is_empty())
        {
            summary = line.to_owned();
        }
        if separator_end == text.len() {
            break;
        }
        paragraph_start = separator_end;
    }
    summary.replace("**", "")
}

fn render_legacy_reasoning_row(
    key: &str,
    text: &str,
    streaming: bool,
    cx: &App,
) -> gpui::AnyElement {
    let prepared = reasoning_text(text);
    if prepared != text && prepared.trim().is_empty() {
        return div().into_any_element();
    }
    let p = cx.theme().palette;
    let open = legacy_row_open(key);
    let summary = reasoning_summary(prepared, streaming);
    let show_preview = !open && !summary.is_empty() && true;
    let locale = render_locale(cx);
    let links = transcript_link_handler();
    let mut header = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .h(px(24.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(if streaming {
            p.alias_label_deep_diving
        } else {
            p.alias_label_secondary
        })
        .child(icon("think-outline").size(14.0))
        .child(locale_t(locale, "message.think"));
    if show_preview {
        header = header.child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(p.alias_label_tertiary)
                .child(summary),
        );
    }
    header = header.child(
        div().ml_auto().text_color(p.alias_label_tertiary).child(
            icon(if open {
                "chevron-up-outline"
            } else {
                "chevron-down-outline"
            })
            .size(14.0),
        ),
    );
    let mut body = div().flex().flex_col().gap(px(4.0)).child(header);
    if open {
        body = body.child(
            div()
                .pl(px(20.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_secondary)
                .child(markdown_document(prepared, Some(&links), cx)),
        );
    }
    let key_click = key.to_owned();
    let key_key = key.to_owned();
    div()
        .id(dsh_ui_prelude::gpui::ElementId::Name(
            format!("legacy-reasoning-{key}").into(),
        ))
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .cursor_pointer()
        .on_click(move |_, window, _cx| toggle_legacy_row(key_click.clone(), window))
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                toggle_legacy_row(key_key.clone(), window);
            }
        })
        .child(body)
        .into_any_element()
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
    cx: &App,
) -> gpui::AnyElement {
    if let Row::Compaction { .. } = row {
        return render_compaction_row(row, compaction, cx);
    }
    render_row(row, turn_tail, cx)
}

/// Render one row with an optional shell compaction opener. [`render_row`]
/// remains the adapter for rows without compaction preview state.
pub fn render_row_with_compaction(
    row: &Row,
    binding: Option<&CompactionRowBinding>,
    cx: &App,
) -> gpui::AnyElement {
    render_row_with_interactions(row, binding, None, cx)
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
        push_browser_row(&mut emit, transcript_row, lang);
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

fn render_row(row: &Row, interaction: Option<&TurnTailInteraction>, cx: &App) -> gpui::AnyElement {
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
        Row::User {
            text, attachments, ..
        } => div()
            .flex()
            .justify_end()
            .child(
                div()
                    .max_w(px(560.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(dsh_ui_prelude::metrics::radius::XL))
                    .bg(c.alias_card_fill)
                    .text_color(c.alias_label_primary)
                    .child(text.clone())
                    .children(attachments.iter().map(|attachment| {
                        div()
                            .text_size(px(12.))
                            .text_color(c.alias_label_secondary)
                            .child(attachment.clone())
                    })),
            )
            .into_any_element(),
        Row::Assistant { text, metadata, .. } => div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .text_color(c.alias_label_primary)
            .child(markdown_document(
                text,
                Some(&transcript_link_handler()),
                cx,
            ))
            .children(metadata.iter().map(|metadata| {
                div()
                    .text_size(px(11.))
                    .text_color(c.alias_label_secondary)
                    .child(metadata.clone())
            }))
            .into_any_element(),
        Row::Reasoning {
            key,
            text,
            streaming,
            ..
        } => render_legacy_reasoning_row(key, text, *streaming, cx),
        Row::TurnProcess { row: turn, .. } => render_browser_turn_process_row(turn, cx),
        Row::Process { title, running, .. } => div()
            .text_size(px(13.))
            .text_color(c.alias_label_secondary)
            .child(running.clone().unwrap_or_else(|| title.clone()))
            .into_any_element(),
        Row::Tool {
            name, depth, call, ..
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
            let block = browser_native_tool_block(call);
            let disclosure_key = format!("tool:{}:{depth}", call.call_id);
            let cwd = legacy_session_cwd();
            let home = legacy_home();
            let model = assemble_tool_row(
                &block,
                name,
                cwd.as_deref(),
                home.as_deref(),
                locale.code(),
                legacy_row_open(&disclosure_key),
                &translate,
            );
            let actions = legacy_tool_actions(&disclosure_key);
            div()
                .pl(px((*depth as f32) * 16.))
                .child(render_native_tool_row(&model, &actions, &translate, cx))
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
        Row::Notice { text, .. } => div()
            .text_size(px(13.))
            .text_color(c.alias_label_secondary)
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
            let mut content = div()
                .flex()
                .flex_row()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label.clone());
            for part in duration {
                let fragment = div().child(part.text.clone());
                content = content.child(if part.numeric {
                    fragment
                        .font_family("ui-monospace, SFMono-Regular, Menlo, Consolas, monospace")
                        .into_any_element()
                } else {
                    fragment.into_any_element()
                });
            }
            div()
                .h(px(33.))
                .pb(px(8.))
                .border_b(px(0.5))
                .border_color(c.alias_border_l2)
                .text_size(px(13.))
                .line_height(px(24.))
                .text_color(c.alias_label_tertiary)
                .child(content)
                .into_any_element()
        }
        Row::Error { text, .. } => div()
            .text_size(px(13.))
            .text_color(c.alias_state_warn_primary)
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
        })
    }

    #[test]
    fn reasoning_summary_matches_oracle_streaming_and_settled_forms() {
        assert_eq!(reasoning_summary("**first**\nrest", false), "first");
        assert_eq!(
            reasoning_summary(
                "first paragraph line\ncontinued\n\nsecond line partial",
                true
            ),
            "second line partial"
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
}
