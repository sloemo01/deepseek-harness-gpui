//! Transcript projection and GPUI rendering for the chat body.
//!
//! Conversation nodes become display rows: user bubbles, assistant
//! markdown, step-process groups (consecutive tool/context work between
//! assistant prose), retry/max-token notices, and turn errors.

use dsh_client_ui_conversation::units::u117a::assembler::ConversationSnapshot;

use crate::browser::{
    BrowserAssistantBlock, BrowserSurfaceRow, BrowserToolCall, BrowserTranscriptRow,
    BrowserTranscriptSnapshot, BrowserTurnEndReason, BrowserTurnFacts,
};
use dsh_client_ui_conversation::units::u117a::records::{
    AssistantBlock, ConversationNode, ToolCallBlock, content_text,
};
use dsh_ui_prelude::gpui::App;
use dsh_ui_prelude::gpui::prelude::*;
use dsh_ui_prelude::{ActiveTheme, Locale, div, gpui, icon, px};

use super::format::format_run_duration;
use super::l10n::t;
use super::markdown_view::markdown_document;
use super::model::{
    ProcessActivity, ProcessActivityCount, ProcessActivitySummary, TurnTailChatData,
};
use super::process::{activity, normalize_live_text, process_title, running_title, summarize};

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
        text: String,
        language: String,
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
        is_error: bool,
        metadata: Option<String>,
    },
    Notice {
        seq: u64,
        text: String,
    },
    Error {
        seq: u64,
        text: String,
    },
    /// Completed-turn footer projected by the turn-tail accounting bridge.
    TurnTail {
        seq: u64,
        data: Box<TurnTailChatData>,
        has_later_chat_node: bool,
    },
    /// Completed Turn process control (`TurnProcessNodeView`). The label is
    /// locale-owned at projection time because this legacy row adapter has no
    /// per-render locale parameter.
    TurnProcess {
        seq: u64,
        turn: u32,
        label: String,
        can_collapse: bool,
    },
    /// Live elapsed indicator after the running Turn's content.
    Running {
        seq: u64,
        start_time_ms: Option<i64>,
        language: String,
    },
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
    for b in blocks {
        match b {
            AssistantBlock::Reasoning(r) if !r.trim().is_empty() => rows.push(Row::Reasoning {
                seq,
                text: r.clone(),
                language: lang.to_owned(),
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
                    }),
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

fn push_browser_tool(rows: &mut Vec<Row>, call: &BrowserToolCall, depth: usize) {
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
    rows.push(Row::Tool {
        seq: browser_seq(call.result_seq.unwrap_or(call.time)),
        call_id: call.call_id.clone(),
        name: call.name.clone(),
        phase: call.phase.clone(),
        depth,
        args_raw: call.args_raw.clone(),
        result_text,
        is_error: call.is_error,
        metadata,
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

/// Project the lossless browser transcript into native display rows. Unlike
/// [`rows`], this path does not collapse tool calls into process summaries and
/// carries attachment/request/provider/tool metadata through to the renderer.
fn browser_tool_summary<'a>(
    calls: &[&'a BrowserToolCall],
    contexts: usize,
) -> ProcessActivitySummary {
    let mut summary = ProcessActivitySummary::default();
    let mut seen = std::collections::BTreeSet::new();
    fn bump(counts: &mut Vec<ProcessActivityCount>, kind: ProcessActivity) {
        match counts.iter_mut().find(|entry| entry.kind == kind) {
            Some(entry) => entry.count += 1,
            None => counts.push(ProcessActivityCount { kind, count: 1 }),
        }
    }
    fn walk(
        call: &BrowserToolCall,
        summary: &mut ProcessActivitySummary,
        seen: &mut std::collections::BTreeSet<String>,
    ) {
        if !seen.insert(call.call_id.clone()) {
            return;
        }
        let kind = activity(&call.name);
        bump(&mut summary.counts, kind);
        if call.phase != "result" {
            summary.running = Some(kind);
            summary.preparing = call.phase == "preparing";
            if let Ok(args) = serde_json::from_str::<serde_json::Value>(&call.args_raw)
                && let Some(object) = args.as_object()
            {
                summary.running_detail = [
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
                ]
                .iter()
                .filter_map(|key| object.get(*key).and_then(serde_json::Value::as_str))
                .map(normalize_live_text)
                .find(|detail| !detail.is_empty())
                .unwrap_or_default();
            }
        }
        for child in &call.sub_calls {
            walk(child, summary, seen);
        }
    }
    for call in calls {
        walk(call, &mut summary, &mut seen);
    }
    for _ in 0..contexts {
        bump(&mut summary.counts, ProcessActivity::Context);
    }
    summary.counts.sort_by(|a, b| b.count.cmp(&a.count));
    summary
}

#[derive(Default)]
struct BrowserGroup<'a> {
    seq: Option<u64>,
    calls: Vec<&'a BrowserToolCall>,
    contexts: usize,
}

impl<'a> BrowserGroup<'a> {
    fn flush(&mut self, rows: &mut Vec<Row>, lang: &str) {
        let Some(seq) = self.seq.take() else { return };
        let summary = browser_tool_summary(&self.calls, self.contexts);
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

fn turn_process_label(fact: &BrowserTurnFacts, lang: &str) -> Option<String> {
    let reason = fact.end_reason?;
    let stopped = matches!(
        reason,
        BrowserTurnEndReason::Aborted | BrowserTurnEndReason::Interrupted
    );
    if stopped {
        return Some(t(lang, "message.stopped", &[]));
    }
    if reason == BrowserTurnEndReason::Error {
        return Some(t(lang, "message.turnProcess.failed", &[]));
    }
    match (fact.start_time, fact.end_time) {
        (Some(start), Some(end)) => {
            let elapsed = (end - start).max(1000.0) as i64;
            let duration: String = format_run_duration(
                elapsed,
                dsh_ui_prelude::Locale::from_tag(lang).unwrap_or_default(),
            )
            .into_iter()
            .map(|part| part.text)
            .collect();
            Some(format!(
                "{}{duration}",
                t(lang, "message.turnProcess.took", &[])
            ))
        }
        _ => Some(t(lang, "message.turnProcess.worked", &[])),
    }
}

fn row_seq(row: &Row) -> u64 {
    match row {
        Row::User { seq, .. }
        | Row::Assistant { seq, .. }
        | Row::Reasoning { seq, .. }
        | Row::Process { seq, .. }
        | Row::Tool { seq, .. }
        | Row::Notice { seq, .. }
        | Row::Error { seq, .. }
        | Row::TurnTail { seq, .. }
        | Row::TurnProcess { seq, .. }
        | Row::Running { seq, .. } => *seq,
    }
}

/// Project the lossless browser transcript into native display rows. Tool work
/// is grouped exactly at the visual boundary instead of exposing raw payloads;
/// metadata remains in the bounded row projection for diagnostics and advanced
/// cards but is not dumped into the user-visible transcript.
fn browser_rows_uncapped(snapshot: &BrowserTranscriptSnapshot, lang: &str) -> Vec<Row> {
    let mut out = Vec::new();
    let mut group = BrowserGroup::default();
    for row in &snapshot.rows {
        match row {
            BrowserTranscriptRow::Tool(row) => {
                group.seq.get_or_insert(browser_seq(row.anchor_seq));
                group.calls.push(&row.call);
            }
            BrowserTranscriptRow::Surface(surface) if surface.kind == "context" => {
                group.seq.get_or_insert(browser_seq(surface.seq));
                group.contexts += 1;
            }
            BrowserTranscriptRow::Assistant(row) => {
                let has_reply = row.blocks.iter().any(|block| matches!(block, BrowserAssistantBlock::Text { text } if !text.trim().is_empty()));
                if has_reply {
                    group.flush(&mut out, lang);
                }
                let metadata = assistant_metadata(row);
                for block in &row.blocks {
                    match block {
                        BrowserAssistantBlock::Text { text } if !text.trim().is_empty() => {
                            out.push(Row::Assistant {
                                seq: browser_seq(row.anchor_seq),
                                text: text.clone(),
                                streaming: row.status == "running",
                                metadata: metadata.clone(),
                            });
                        }
                        BrowserAssistantBlock::Reasoning { text } if !text.trim().is_empty() => {
                            out.push(Row::Reasoning {
                                seq: browser_seq(row.anchor_seq),
                                text: text.clone(),
                                language: lang.to_owned(),
                            });
                        }
                        _ => {}
                    }
                }
            }
            BrowserTranscriptRow::Surface(row) => {
                group.flush(&mut out, lang);
                let seq = browser_seq(row.seq);
                match row.kind.as_str() {
                    "user" | "steering" => out.push(Row::User {
                        seq,
                        text: surface_display_text(row),
                        attachments: row
                            .attachments
                            .iter()
                            .take(4)
                            .map(|attachment| {
                                attachment
                                    .name
                                    .clone()
                                    .or_else(|| attachment.path.clone())
                                    .or_else(|| attachment.url.clone())
                                    .unwrap_or_else(|| attachment.kind.clone())
                            })
                            .collect(),
                    }),
                    "turn-error" => out.push(Row::Error {
                        seq,
                        text: surface_display_text(row),
                    }),
                    "turn-max-tokens" => out.push(Row::Notice {
                        seq,
                        text: t(lang, "message.maxTokens", &[]),
                    }),
                    "model-retry" => out.push(Row::Notice {
                        seq,
                        text: t(lang, "message.retry.started", &[]),
                    }),
                    "command" | "compaction" => out.push(Row::Notice {
                        seq,
                        text: surface_display_text(row),
                    }),
                    _ => {}
                }
            }
        }
    }
    group.flush(&mut out, lang);
    for fact in &snapshot.turn_facts {
        if fact.end_time.is_none() {
            continue;
        }
        let Some(label) = turn_process_label(fact, lang) else {
            continue;
        };
        out.push(Row::TurnProcess {
            seq: browser_seq(fact.end_seq.unwrap_or_default()),
            turn: fact.turn,
            label,
            can_collapse: fact.message_count + fact.tool_call_count + fact.subagent_count > 0,
        });
    }
    if snapshot.running {
        let latest_open = snapshot
            .turn_facts
            .iter()
            .rev()
            .find(|fact| fact.end_time.is_none());
        out.push(Row::Running {
            seq: u64::MAX,
            start_time_ms: latest_open
                .and_then(|fact| fact.start_time)
                .map(|time| time as i64),
            language: lang.to_owned(),
        });
    }
    out.sort_by_key(row_seq);
    out
}

fn clip_budget(text: &mut String, max_bytes: usize) {
    if text.len() <= max_bytes {
        return;
    }
    let mut end = max_bytes.saturating_sub(1);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push('…');
}

fn enforce_row_budget(row: &mut Row, max_item_bytes: usize) {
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
        Row::Process { .. }
        | Row::TurnTail { .. }
        | Row::TurnProcess { .. }
        | Row::Running { .. } => {}
    }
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

fn process_icon(activity: ProcessActivity) -> &'static str {
    match activity {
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

fn running_duration_text(start_time_ms: Option<i64>, now_ms: i64, language: &str) -> String {
    let elapsed = start_time_ms.map_or(1000, |start| (now_ms - start).max(1000));
    format_run_duration(elapsed, Locale::from_tag(language).unwrap_or_default())
        .into_iter()
        .map(|part| part.text)
        .collect()
}

/// Render one row using the oracle transcript geometry: 525px/82% user
/// bubble, full-width markdown assistant prose, 24px process rows, footer
/// dividers, locale-owned elapsed text, and no raw event payload dumps.
pub fn render_row(row: &Row, cx: &App) -> gpui::AnyElement {
    let c = cx.theme().palette;
    match row {
        Row::User {
            text, attachments, ..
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
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(6.0))
                .child(stack)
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
        Row::Reasoning { text, language, .. } => {
            let preview = text
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(160)
                .collect::<String>();
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .h(px(24.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(c.alias_label_secondary)
                .child(icon("think-outline").size(14.0))
                .child(t(language, "message.think", &[]))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(c.alias_label_tertiary)
                        .child(preview),
                )
                .into_any_element()
        }
        Row::Process {
            title,
            running,
            activity,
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
            .child(icon(process_icon(*activity)).size(14.0))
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
            name,
            phase,
            depth,
            is_error,
            ..
        } => div()
            .pl(px((*depth as f32) * 16.0 + 22.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .h(px(24.0))
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(if *is_error {
                c.alias_state_error_primary
            } else {
                c.alias_label_secondary
            })
            .child(icon(process_icon(activity(name))).size(14.0))
            .child(format!("{phase} · {name}"))
            .into_any_element(),
        Row::Notice { text, .. } => div()
            .py(px(2.0))
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(c.alias_label_tertiary)
            .child(text.clone())
            .into_any_element(),
        Row::TurnTail { data, .. } => div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .h(px(28.0))
            .ml(px(-6.0))
            .text_color(c.alias_label_tertiary)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(px(dsh_ui_prelude::metrics::radius::SM))
                    .child(icon("copy-outline").size(16.0)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(px(dsh_ui_prelude::metrics::radius::SM))
                    .opacity(if data.branch_unavailable { 0.4 } else { 1.0 })
                    .child(icon("branch-outline").size(16.0)),
            )
            .into_any_element(),
        Row::TurnProcess {
            label,
            can_collapse,
            ..
        } => {
            let mut body = div()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .min_w_0()
                .h(px(33.0))
                .pb(px(8.0))
                .border_b(px(0.5))
                .border_color(c.alias_border_l2)
                .text_size(px(14.0))
                .line_height(px(24.0))
                .text_color(c.alias_label_tertiary)
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label.clone()),
                );
            if *can_collapse {
                body = body.child(
                    div()
                        .ml(px(4.0))
                        .flex_none()
                        .child(icon("chevron-down-outline").size(14.0)),
                );
            }
            body.into_any_element()
        }
        Row::Running {
            start_time_ms,
            language,
            ..
        } => {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis() as i64)
                .unwrap_or(0);
            let duration = running_duration_text(*start_time_ms, now_ms, language);
            let label = if start_time_ms.is_some() {
                t(language, "chat.deepDivingFor", &[("duration", &duration)])
            } else {
                t(language, "chat.deepDiving", &[])
            };
            div()
                .relative()
                .flex()
                .flex_col()
                .items_start()
                .text_size(px(12.0))
                .line_height(px(22.0))
                .text_color(c.alias_label_deep_diving)
                .child(
                    div()
                        .absolute()
                        .top(px(-4.0))
                        .left_0()
                        .right_0()
                        .h(px(0.5))
                        .bg(c.alias_border_l1),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .mt(px(4.0))
                        .h(px(28.0))
                        .child(
                            gpui::img("assets/ui-chat/running-whale@2x.png")
                                .size(px(14.0))
                                .flex_none(),
                        )
                        .child(div().min_w_0().child(label)),
                )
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
        .children(rows(snapshot, lang).iter().map(|r| render_row(r, cx)))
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
        }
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
        let a = ConversationAssembler::load([ev(
            1,
            "assistant/message",
            json!({"turn": 1, "step": 1, "message": {"id": "a1", "content": [{"type": "reasoning", "text": "思考"}]}}),
        )]);
        let r = rows(&a.snapshot(), "zh");
        assert!(
            matches!(&r[0], Row::Reasoning { language, .. } if language == "zh"),
            "reasoning row did not retain zh: {r:?}"
        );
    }
}
