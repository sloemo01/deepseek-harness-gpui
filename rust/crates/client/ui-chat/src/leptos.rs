//! Browser transcript render components.
//!
//! The Rust port cannot add the upstream Leptos crate without changing the
//! shared dependency graph, so the browser lane owns a small typed view tree
//! with the same component boundaries and SSR output contract. The WASM host
//! adapter lowers these nodes into Leptos views; row structure, keys, ARIA
//! attributes and recursive tool/attachment composition are
//! fixed here rather than in each host.

use std::collections::BTreeMap;

use serde_json::Value;

use dsh_client_ui_core::chat::format::format_run_duration;
use dsh_client_ui_core::chat::locale::{t, t_with};
use dsh_client_ui_core::locale::Locale;

use crate::browser::{
    AttachmentRow, BrowserAssistantBlock, BrowserAssistantRow, BrowserSurfaceRow, BrowserToolCall,
    BrowserToolRow, BrowserTranscriptRow, BrowserTranscriptSnapshot, BrowserTurnEndReason,
    BrowserTurnRow,
};
use crate::units::u115a::stats_pills::{ComposerStatsOpen, StatId, StatPillModel};
use dsh_client_ui_conversation::units::u117a::l10n::t as context_t;
use dsh_client_ui_conversation::units::u117c::context_meter::{
    ContextBreakdownColor, ContextMeterState, format_tokens as format_context_tokens,
};

/// Renderer-independent browser view node lowered by the WASM host.
#[derive(Clone, Debug, PartialEq)]
pub enum BrowserViewNode {
    Element {
        tag: &'static str,
        key: Option<String>,
        attrs: BTreeMap<String, String>,
        children: Vec<BrowserViewNode>,
    },
    Text(String),
    Empty,
}

impl BrowserViewNode {
    pub fn element(tag: &'static str) -> Self {
        Self::Element {
            tag,
            key: None,
            attrs: BTreeMap::new(),
            children: Vec::new(),
        }
    }

    pub fn key(mut self, key_value: impl Into<String>) -> Self {
        if let Self::Element { key, .. } = &mut self {
            *key = Some(key_value.into());
        }
        self
    }

    pub fn attr(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        if let Self::Element { attrs, .. } = &mut self {
            attrs.insert(name.into(), value.into());
        }
        self
    }

    pub fn child(mut self, child: BrowserViewNode) -> Self {
        if let Self::Element { children, .. } = &mut self {
            children.push(child);
        }
        self
    }

    pub fn children(mut self, additions: impl IntoIterator<Item = BrowserViewNode>) -> Self {
        if let Self::Element { children, .. } = &mut self {
            children.extend(additions);
        }
        self
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    /// Serialize as standards-compliant HTML. Text and attribute values are
    /// escaped; rendering a view tree never treats transcript text as markup.
    pub fn to_html(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Text(text) => escape_html(text),
            Self::Element {
                tag,
                key,
                attrs,
                children,
            } => {
                let mut html = String::new();
                html.push('<');
                html.push_str(tag);
                if let Some(key) = key {
                    html.push_str(" data-key=\"");
                    html.push_str(&escape_attr(key));
                    html.push('"');
                }
                for (name, value) in attrs {
                    html.push(' ');
                    html.push_str(name);
                    html.push_str("=\"");
                    html.push_str(&escape_attr(value));
                    html.push('"');
                }
                html.push('>');
                for child in children {
                    html.push_str(&child.to_html());
                }
                html.push_str("</");
                html.push_str(tag);
                html.push('>');
                html
            }
        }
    }
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_attr(text: &str) -> String {
    escape_html(text)
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn json_text(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "<invalid json>".into())
}

fn text_blocks(blocks: &[BrowserAssistantBlock], kind: &'static str) -> Vec<BrowserViewNode> {
    blocks
        .iter()
        .filter_map(|block| {
            let (class, text) = match block {
                BrowserAssistantBlock::Text { text } => ("text", text.clone()),
                BrowserAssistantBlock::Reasoning { text } => ("reasoning", text.clone()),
                BrowserAssistantBlock::Image { .. } | BrowserAssistantBlock::ToolCall { .. } => {
                    return None;
                }
                BrowserAssistantBlock::Other { block } => ("other", json_text(block)),
            };
            Some(
                BrowserViewNode::element("div")
                    .attr("class", format!("dsh-chat-{kind}-{class}"))
                    .child(BrowserViewNode::text(text)),
            )
        })
        .collect()
}

fn content_text(content: &[Value]) -> Vec<BrowserViewNode> {
    content
        .iter()
        .map(|block| {
            let kind = block
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let text = block
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| json_text(block));
            BrowserViewNode::element("div")
                .attr("class", format!("dsh-chat-content-{kind}"))
                .child(BrowserViewNode::text(text))
        })
        .collect()
}

/// Render one attachment row before any advanced resource preview card exists.
pub fn attachment_component(attachment: &AttachmentRow) -> BrowserViewNode {
    let label = attachment
        .name
        .clone()
        .or_else(|| attachment.path.clone())
        .or_else(|| attachment.url.clone())
        .unwrap_or_else(|| attachment.kind.clone());
    let mut details = Vec::new();
    if let Some(mime) = &attachment.mime_type {
        details.push(mime.clone());
    }
    if let Some(size) = attachment.size {
        details.push(format!("{size} bytes"));
    }
    if !details.is_empty() {
        details.insert(0, String::new());
    }
    BrowserViewNode::element("div")
        .attr(
            "class",
            format!(
                "dsh-chat-attachment dsh-chat-attachment-{}",
                attachment.kind
            ),
        )
        .attr("data-attachment-kind", attachment.kind.clone())
        .child(
            BrowserViewNode::element("span")
                .attr("class", "dsh-chat-attachment-label")
                .child(BrowserViewNode::text(label)),
        )
        .child(
            BrowserViewNode::element("span")
                .attr("class", "dsh-chat-attachment-meta")
                .child(BrowserViewNode::text(
                    details.join(" · ").trim_start_matches(" · ").to_owned(),
                )),
        )
        .child(
            BrowserViewNode::element("details")
                .attr("class", "dsh-chat-attachment-raw")
                .child(
                    BrowserViewNode::element("summary")
                        .child(BrowserViewNode::text("Attachment data")),
                )
                .child(
                    BrowserViewNode::element("pre")
                        .child(BrowserViewNode::text(json_text(&attachment.raw))),
                ),
        )
}

fn attachment_list(attachments: &[AttachmentRow]) -> BrowserViewNode {
    if attachments.is_empty() {
        return BrowserViewNode::Empty;
    }
    BrowserViewNode::element("div")
        .attr("class", "dsh-chat-attachments")
        .children(attachments.iter().map(attachment_component))
}

/// Render the full assistant row, including reasoning, usage, provider/request
/// interruption state and raw provider extensions as data attributes.
pub fn assistant_component(row: &BrowserAssistantRow) -> BrowserViewNode {
    let mut body = Vec::new();
    body.push(
        BrowserViewNode::element("div")
            .attr("class", "dsh-chat-assistant-blocks")
            .children(text_blocks(&row.blocks, "assistant")),
    );
    let tool_refs: Vec<_> = row
        .blocks
        .iter()
        .filter_map(|block| match block {
            BrowserAssistantBlock::ToolCall {
                call_id,
                name,
                args_raw,
            } => Some((call_id, name, args_raw)),
            _ => None,
        })
        .collect();
    if !tool_refs.is_empty() {
        body.push(
            BrowserViewNode::element("div")
                .attr("class", "dsh-chat-assistant-tool-references")
                .children(tool_refs.into_iter().map(|(call_id, name, args_raw)| {
                    BrowserViewNode::element("div")
                        .attr("class", "dsh-chat-tool-reference")
                        .attr("data-call-id", call_id.clone())
                        .child(BrowserViewNode::text(format!("{name}: {args_raw}")))
                })),
        );
    }
    body.push(attachment_list(&crate::browser::attachment_rows(
        &row.blocks
            .iter()
            .filter_map(|block| match block {
                BrowserAssistantBlock::Image { attachment } => Some(serde_json::json!({
                    "type": "image",
                    "attachment": attachment,
                })),
                _ => None,
            })
            .collect::<Vec<_>>(),
    )));
    BrowserViewNode::element("article")
        .key(row.key.clone())
        .attr(
            "class",
            format!(
                "dsh-chat-row dsh-chat-assistant dsh-chat-status-{}",
                row.status
            ),
        )
        .attr(
            "style",
            "min-width:0;color:var(--dsw-alias-label-primary);font-size:var(--dsh-content-font-size,14px);line-height:calc(24px + var(--dsh-content-font-delta,0px));",
        )
        .attr("data-turn", row.turn.to_string())
        .attr("data-step", row.step.to_string())
        .attr("data-status", row.status.clone())
        .attr(
            "aria-label",
            format!("Assistant turn {} step {}", row.turn, row.step),
        )
        .children(body)
}

fn phase_label(call: &BrowserToolCall) -> &'static str {
    match call.phase.as_str() {
        "preparing" => "Preparing",
        "start" => "Running",
        "result" if call.is_error => "Failed",
        "result" => "Completed",
        _ => "Tool",
    }
}

/// Whether the oracle seats this tool in the keyed bash terminal row.
pub fn is_shell_row_tool(name: &str) -> bool {
    matches!(name, "bash" | "pwsh" | "terminal_send")
}

fn flatten_result_text(content: &[Value]) -> String {
    let mut parts = Vec::new();
    for part in content {
        if part.get("type").and_then(Value::as_str) == Some("text") {
            if let Some(text) = part.get("text").and_then(Value::as_str) {
                parts.push(text.to_owned());
            }
        }
    }
    parts.join("\n")
}

/// Render one recursive tool call. PTC child dispatches use the same component,
/// preserving the oracle tree rather than flattening process state.
pub fn tool_call_component(call: &BrowserToolCall) -> BrowserViewNode {
    if is_shell_row_tool(&call.name) {
        let input = crate::browser_detail::BashRowInput {
            call_id: call.call_id.clone(),
            parent_call_id: call.parent_call_id.clone(),
            name: call.name.clone(),
            arguments: if call.args_raw.is_empty() {
                call.call
                    .as_ref()
                    .map(|head| head.args_raw.clone())
                    .unwrap_or_default()
            } else {
                call.args_raw.clone()
            },
            result_text: flatten_result_text(&call.result_content),
            is_error: call.is_error,
            phase: call.phase.clone(),
            meta: call.meta.clone(),
            session_cwd: None,
        };
        let view = crate::browser_detail::bash_row_view(&input);
        let mut row = crate::browser_detail::bash_row_component(&view, false, true);
        if !call.sub_calls.is_empty() {
            row = row.child(
                BrowserViewNode::element("div")
                    .attr("class", "dsh-chat-tool-subcalls")
                    .children(call.sub_calls.iter().map(tool_call_component)),
            );
        }
        return BrowserViewNode::element("div")
            .key(format!("tool-call:{}", call.call_id))
            .attr("class", "bsh-seat")
            .attr("data-call-id", call.call_id.clone())
            .child(row);
    }
    return tool_call_component_generic(call);
}

/// Pre-keyed-row generic tool tree (IN/OUT fallback for non-shell tools).
pub fn tool_call_component_generic(call: &BrowserToolCall) -> BrowserViewNode {
    let mut children = vec![
        BrowserViewNode::element("summary")
            .attr("class", "dsh-chat-tool-summary")
            .child(BrowserViewNode::text(format!(
                "{} · {}",
                phase_label(call),
                call.name
            ))),
        BrowserViewNode::element("div")
            .attr("class", "dsh-chat-tool-arguments")
            .child(
                BrowserViewNode::element("pre").child(BrowserViewNode::text(call.args_raw.clone())),
            ),
    ];
    if !call.result_content.is_empty() {
        children.push(
            BrowserViewNode::element("div")
                .attr("class", "dsh-chat-tool-result")
                .children(call.result_content.iter().map(|part| {
                    BrowserViewNode::element("div")
                        .attr(
                            "class",
                            format!(
                                "dsh-chat-tool-result-part-{}",
                                part.get("type")
                                    .and_then(Value::as_str)
                                    .unwrap_or("unknown")
                            ),
                        )
                        .child(BrowserViewNode::text(
                            part.get("text")
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                                .unwrap_or_else(|| json_text(part)),
                        ))
                })),
        );
    }
    if let Some(error) = &call.error {
        children.push(
            BrowserViewNode::element("div")
                .attr("class", "dsh-chat-tool-error")
                .attr("role", "alert")
                .child(BrowserViewNode::text(format!(
                    "{}{}",
                    error.code,
                    error
                        .reason
                        .as_ref()
                        .map(|reason| format!(": {reason}"))
                        .unwrap_or_default()
                ))),
        );
    }
    if !call.sub_calls.is_empty() {
        children.push(
            BrowserViewNode::element("div")
                .attr("class", "dsh-chat-tool-subcalls")
                .children(call.sub_calls.iter().map(tool_call_component)),
        );
    }
    BrowserViewNode::element("details")
        .key(format!("tool-call:{}", call.call_id))
        .attr(
            "class",
            format!("dsh-chat-tool-call dsh-chat-tool-phase-{}", call.phase),
        )
        .attr("data-call-id", call.call_id.clone())
        .attr(
            "data-parent-call-id",
            call.parent_call_id.clone().unwrap_or_default(),
        )
        .children(children)
}

/// Render a tool row before advanced tool cards. Advanced cards can replace the
/// nested `tool_call_component` output through [`TranscriptRenderSlots`], never
/// the row identity or recursive fallback.
pub fn tool_component(row: &BrowserToolRow) -> BrowserViewNode {
    BrowserViewNode::element("article")
        .key(row.key.clone())
        .attr("class", "dsh-chat-row dsh-chat-tool")
        .attr("data-call-id", row.call.call_id.clone())
        .attr("aria-label", format!("Tool call {}", row.call.name))
        .child(tool_call_component(&row.call))
}

/// Exact regular chevron-down artwork from `ui-primitives/src/icons/artwork.ts`.
/// The open state is the same glyph rotated by stylesheet, matching the oracle.
fn chevron_down_component() -> BrowserViewNode {
    BrowserViewNode::element("svg")
        .attr("class", "dsh-chat-turn-chevron")
        .attr("viewBox", "1 1 14 14")
        .attr("fill", "none")
        .attr("aria-hidden", "true")
        .child(
            BrowserViewNode::element("path")
                .attr(
                    "d",
                    "M4 6L7.29289 9.29289C7.68342 9.68342 8.31658 9.68342 8.70711 9.29289L12 6",
                )
                .attr("stroke", "currentColor")
                .attr("vector-effect", "non-scaling-stroke"),
        )
}

fn turn_end_reason_kind(row: &BrowserTurnRow) -> Option<&str> {
    row.end_reason
        .as_ref()
        .and_then(|reason| reason.get("kind"))
        .and_then(Value::as_str)
}

fn turn_duration_parts(
    row: &BrowserTurnRow,
    locale: Locale,
) -> Option<Vec<dsh_client_ui_core::chat::format::RunDurationPart>> {
    if row.status != "closed" {
        return None;
    }
    let reason = turn_end_reason_kind(row);
    if matches!(reason, Some("aborted" | "interrupted" | "error")) {
        return None;
    }
    let (Some(start), Some(end)) = (row.start_time, row.end_time) else {
        return None;
    };
    let elapsed = (end - start) as i64;
    Some(format_run_duration(elapsed.max(1000), locale))
}

fn turn_announcement(row: &BrowserTurnRow, locale: Locale) -> String {
    match turn_end_reason_kind(row) {
        Some("aborted" | "interrupted") => t(locale, "message.stopped"),
        Some("error") => t(locale, "message.turnProcess.failed"),
        _ => t(locale, "message.turnProcess.worked"),
    }
}

fn turn_label(row: &BrowserTurnRow, locale: Locale) -> String {
    match turn_end_reason_kind(row) {
        Some("aborted" | "interrupted") => t(locale, "message.stopped"),
        Some("error") => t(locale, "message.turnProcess.failed"),
        _ if turn_duration_parts(row, locale).is_some() => t(locale, "message.turnProcess.took"),
        _ => t(locale, "message.turnProcess.worked"),
    }
}

/// Render the turn-scoped process disclosure with the oracle's completed-turn
/// elapsed-time contract. Numeric duration fragments carry the code/tabular
/// digit class and inline fallback style so SSR is correct before host CSS is
/// installed. Counts and sequence anchors remain available as data attributes
/// for navigation, fork, copy, and collapse adapters.
pub fn turn_component(row: &BrowserTurnRow) -> BrowserViewNode {
    turn_component_locale(row, Locale::En)
}

pub fn turn_component_locale(row: &BrowserTurnRow, locale: Locale) -> BrowserViewNode {
    if row.status != "closed" {
        return BrowserViewNode::Empty;
    }
    let has_process_content = row.message_count + row.tool_call_count + row.subagent_count > 0;
    let always_open = matches!(
        turn_end_reason_kind(row),
        Some("aborted" | "interrupted" | "error")
    );
    let can_collapse = has_process_content && !always_open;
    // SSR has no owner interaction state. An eligible closed Turn uses the
    // oracle's initial collapsed state; expanding is hydrated by the host.
    let open = false;
    let label = turn_label(row, locale);
    let mut label_children = vec![BrowserViewNode::text(label)];
    if let Some(parts) = turn_duration_parts(row, locale) {
        label_children.extend(parts.into_iter().map(|part| {
            let span = BrowserViewNode::element("span").child(BrowserViewNode::text(part.text));
            if part.numeric {
                span.attr("class", "dsh-chat-duration-number")
                    .attr(
                        "style",
                        "font-family: var(--ds-font-family-code, monospace); font-variant-numeric: tabular-nums;",
                    )
            } else {
                span
            }
        }));
    }

    let mut button = BrowserViewNode::element("button")
        .attr("type", "button")
        .attr("class", "dsh-chat-turn-button")
        .attr("data-turn-process", row.turn.to_string())
        .attr("data-turn-process-messages", row.message_count.to_string())
        .attr(
            "data-turn-process-tool-calls",
            row.tool_call_count.to_string(),
        )
        .attr(
            "data-turn-process-subagents",
            row.subagent_count.to_string(),
        )
        .child(
            BrowserViewNode::element("span")
                .attr("class", "dsh-chat-turn-label")
                .children(label_children),
        );
    if open {
        button = button.attr("data-open", "");
    }
    if has_process_content {
        button = button.attr("aria-expanded", open.to_string());
    }
    if !can_collapse {
        button = button.attr("disabled", "disabled");
    }
    if can_collapse {
        button = button.child(chevron_down_component());
    }

    BrowserViewNode::element("article")
        .key(row.key.clone())
        .attr(
            "class",
            format!("dsh-chat-row dsh-chat-turn dsh-chat-turn-{}", row.status),
        )
        .attr("data-turn", row.turn.to_string())
        .attr("data-status", row.status.clone())
        .attr(
            "data-control-anchor-seq",
            row.control_anchor_seq.to_string(),
        )
        .attr("data-process-start-seq", row.process_start_seq.to_string())
        .attr(
            "data-answer-anchor-seq",
            row.answer_anchor_seq
                .map(|seq| seq.to_string())
                .unwrap_or_default(),
        )
        .attr("aria-label", format!("Turn {} process", row.turn))
        .child(
            BrowserViewNode::element("span")
                .attr("class", "dsh-visually-hidden")
                .attr("role", "status")
                .attr("aria-live", "polite")
                .attr("aria-atomic", "true")
                .child(BrowserViewNode::text(turn_announcement(row, locale))),
        )
        .child(button)
}

fn surface_title(row: &BrowserSurfaceRow) -> &'static str {
    match row.kind.as_str() {
        "user" => "User",
        "steering" => "Steering",
        "context" => "Context",
        "model-retry" => "Retry",
        "turn-error" => "Turn error",
        "turn-max-tokens" => "Maximum tokens",
        "command" => "Command",
        "compaction" => "Compaction",
        _ => "Conversation event",
    }
}

/// Render user/turn/context/command/compaction/retry/error/unknown rows.
pub fn surface_component(row: &BrowserSurfaceRow) -> BrowserViewNode {
    if row.kind == "user" || row.kind == "steering" {
        return BrowserViewNode::element("article")
            .key(row.key.clone())
            .attr(
                "class",
                format!("dsh-chat-row dsh-chat-surface dsh-chat-surface-{}", row.kind),
            )
            .attr(
                "style",
                "display:flex;flex-direction:column;align-items:flex-end;gap:6px;",
            )
            .child(attachment_list(&row.attachments))
            .child(
                BrowserViewNode::element("div")
                    .attr("class", "dsh-chat-user-bubble")
                    .attr(
                        "style",
                        "max-width:min(82%,525px);background:var(--dsw-specific-bubble);border-radius:var(--dsw-radius-xl);padding:10px 16px;font-size:var(--dsh-content-font-size,14px);line-height:calc(22px + var(--dsh-content-font-delta,0px));color:var(--dsw-alias-label-primary);white-space:pre-wrap;word-break:break-word;",
                    )
                    .children(content_text(&row.content)),
            );
    }
    let mut children = vec![
        BrowserViewNode::element("header")
            .attr("class", "dsh-chat-surface-heading")
            .child(BrowserViewNode::text(surface_title(row))),
        BrowserViewNode::element("div")
            .attr("class", "dsh-chat-surface-content")
            .children(content_text(&row.content)),
        attachment_list(&row.attachments),
    ];
    if let Some(data) = &row.data {
        children.push(
            BrowserViewNode::element("details")
                .attr("class", "dsh-chat-surface-data")
                .child(
                    BrowserViewNode::element("summary").child(BrowserViewNode::text("Event data")),
                )
                .child(
                    BrowserViewNode::element("pre").child(BrowserViewNode::text(json_text(data))),
                ),
        );
    }
    BrowserViewNode::element("article")
        .key(row.key.clone())
        .attr(
            "class",
            format!(
                "dsh-chat-row dsh-chat-surface dsh-chat-surface-{}",
                row.kind
            ),
        )
        .attr("data-event-kind", row.kind.clone())
        .attr(
            "aria-label",
            format!("{} at sequence {}", surface_title(row), row.seq),
        )
        .children(children)
}

const STAT_POSITION_TRY_CSS: &str = r"@position-try --dsh-stat-window {
  position-area: none;
  top: max(12px, var(--dsh-frame-overlay-top, 12px));
  bottom: max(12px, calc(anchor(top) + 8px));
  left: 12px;
  right: 12px;
  margin: 0;
  align-self: safe end;
  justify-self: safe end;
}
@position-try --dsh-stat-opposite {
  top: max(12px, calc(anchor(bottom) + 8px));
  bottom: 12px;
  align-self: start;
}
@position-try --dsh-stat-wide-opposite {
  top: max(12px, calc(anchor(bottom) + 8px));
  bottom: 12px;
  left: 12px;
  right: 12px;
  align-self: start;
  justify-self: safe end;
}
@position-try --dsh-stat-tall {
  position-area: none;
  top: max(12px, var(--dsh-frame-overlay-top, 12px));
  bottom: 12px;
  left: max(12px, anchor(left));
  right: 12px;
  margin: 0;
  align-self: safe start;
  justify-self: start;
}
@position-try --dsh-stat-viewport {
  position-area: none;
  inset: max(12px, var(--dsh-frame-overlay-top, 12px)) 12px 12px;
  margin: 0;
  align-self: safe start;
  justify-self: safe end;
}";

const CONTEXT_POSITION_TRY_CSS: &str = r"@position-try --dsh-context-window {
  position-area: none;
  top: max(12px, var(--dsh-frame-overlay-top, 12px));
  bottom: max(12px, calc(anchor(top) + 8px));
  left: 12px;
  right: 12px;
  margin: 0;
  align-self: safe end;
  justify-self: safe end;
}
@position-try --dsh-context-opposite {
  top: max(12px, calc(anchor(bottom) + 8px));
  bottom: 12px;
  align-self: start;
}
@position-try --dsh-context-wide-opposite {
  top: max(12px, calc(anchor(bottom) + 8px));
  bottom: 12px;
  left: 12px;
  right: 12px;
  align-self: start;
  justify-self: safe end;
}
@position-try --dsh-context-tall {
  position-area: none;
  top: max(12px, var(--dsh-frame-overlay-top, 12px));
  bottom: 12px;
  left: max(12px, anchor(left));
  right: 12px;
  margin: 0;
  align-self: safe start;
  justify-self: start;
}
@position-try --dsh-context-viewport {
  position-area: none;
  inset: max(12px, var(--dsh-frame-overlay-top, 12px)) 12px 12px;
  margin: 0;
  align-self: safe start;
  justify-self: safe end;
}";

/// Oracle `@position-try` fallback resource for the two statistics panels.
/// The host emits it once beside the portaled panel layer.
pub fn stats_popover_positioning_styles() -> BrowserViewNode {
    BrowserViewNode::element("style")
        .attr("data-dsh-stats-positioning", "")
        .child(BrowserViewNode::text(STAT_POSITION_TRY_CSS))
}

/// Oracle `@position-try` fallback resource for the context-breakdown panel.
pub fn context_popover_positioning_styles() -> BrowserViewNode {
    BrowserViewNode::element("style")
        .attr("data-dsh-context-positioning", "")
        .child(BrowserViewNode::text(CONTEXT_POSITION_TRY_CSS))
}

/// One trigger plus the panel a browser host portals to `document.body`.
#[derive(Clone, Debug, PartialEq)]
pub struct AnchoredBrowserPopover {
    pub trigger: BrowserViewNode,
    pub portaled_panel: Option<BrowserViewNode>,
}

fn browser_icon(paths: &[(&str, bool)]) -> BrowserViewNode {
    BrowserViewNode::element("svg")
        .attr("viewBox", "0 0 16 16")
        .attr("fill", "none")
        .attr("aria-hidden", "true")
        .attr("style", "width:14px;height:14px;flex:none;display:block;")
        .children(paths.iter().map(|(d, filled)| {
            let mut path = BrowserViewNode::element("path").attr("d", *d);
            if *filled {
                path = path.attr("fill", "currentColor");
            } else {
                path = path
                    .attr("vector-effect", "non-scaling-stroke")
                    .attr("stroke", "currentColor");
            }
            path
        }))
}

fn stat_icon(stat: StatId) -> BrowserViewNode {
    match stat {
        StatId::Activity => browser_icon(&[
            (
                "M3.4041 13.096C2.49514 12.187 1.87614 11.0288 1.62537 9.76798C1.37459 8.50716 1.50331 7.20028 1.99525 6.01261C2.48719 4.82494 3.32025 3.80981 4.3891 3.09557C5.45795 2.38134 6.71458 2.00008 8.0001 2C9.28563 2.00008 10.5423 2.38134 11.6111 3.09557C12.68 3.80981 13.513 4.82494 14.005 6.01261C14.4969 7.20028 14.6256 8.50716 14.3748 9.76798C14.1241 11.0288 13.5051 12.187 12.5961 13.096",
                false,
            ),
            ("M8 8.49994L11.6114 4.88855", false),
            (
                "M8 9.75C8.69036 9.75 9.25 9.19036 9.25 8.5C9.25 7.80964 8.69036 7.25 8 7.25C7.30964 7.25 6.75 7.80964 6.75 8.5C6.75 9.19036 7.30964 9.75 8 9.75Z",
                true,
            ),
        ]),
        StatId::Usage => browser_icon(&[
            (
                "M13.1967 5.1869C13.7232 4.77378 14.0003 4.30517 14.0001 3.82819C14.0003 3.3512 13.7232 2.88259 13.1967 2.46947C12.6702 2.05635 11.9128 1.71328 11.0006 1.47475C10.0885 1.23621 9.05371 1.11062 8.00039 1.1106C6.94707 1.11057 5.9123 1.23612 5.00009 1.47461C4.08742 1.71301 3.32948 2.05604 2.80249 2.46919C2.2755 2.88235 1.99805 3.35106 1.99805 3.82819C1.99805 4.30531 2.2755 4.77402 2.80249 5.18718C3.32948 5.60033 4.08742 5.94336 5.00009 6.18176C5.9123 6.42025 6.94707 6.5458 8.00039 6.54578C9.05371 6.54575 10.0885 6.42016 11.0006 6.18163C11.9128 5.94309 12.6702 5.60002 13.1967 5.1869Z",
                false,
            ),
            ("M2 3.80371V11.7848", false),
            ("M14 3.80371V11.7848", false),
            (
                "M2 7.81396C2 8.60524 2.63214 9.36411 3.75736 9.92363C4.88258 10.4832 6.4087 10.7975 8 10.7975C9.5913 10.7975 11.1174 10.4832 12.2426 9.92363C13.3679 9.36411 14 8.60524 14 7.81396",
                false,
            ),
            (
                "M2 11.7847C2 12.6081 2.63214 13.3977 3.75736 13.98C4.88258 14.5622 6.4087 14.8893 8 14.8893C9.5913 14.8893 11.1174 14.5622 12.2426 13.98C13.3679 13.3977 14 12.6081 14 11.7847",
                false,
            ),
        ]),
    }
}

fn stat_label(model: &StatPillModel) -> BrowserViewNode {
    let mut label = BrowserViewNode::element("span").attr(
        "style",
        "min-width:0;overflow:hidden;text-overflow:ellipsis;",
    );
    for (index, segment) in model.segments.iter().enumerate() {
        if index > 0 {
            label = label.child(
                BrowserViewNode::element("span")
                    .attr("aria-hidden", "true")
                    .attr(
                        "style",
                        "color:var(--dsw-alias-separator-primary);margin:0 6px;",
                    )
                    .child(BrowserViewNode::text("·")),
            );
        }
        label = label.child(BrowserViewNode::text(segment.clone()));
    }
    label
}

fn stat_pill_body(model: &StatPillModel, open: bool) -> BrowserViewNode {
    let interactive = model.interactive;
    let base = "display:inline-flex;align-items:center;gap:6px;box-sizing:border-box;max-width:100%;padding:1px 8px;border:none;border-radius:var(--dsw-radius-sm);font:inherit;font-variant-numeric:tabular-nums;line-height:inherit;white-space:nowrap;";
    let style = format!(
        "{base}background:{};color:{};{}",
        if open {
            "var(--dsw-alias-interactive-bg-hover)"
        } else {
            "transparent"
        },
        if open {
            "var(--dsw-alias-label-secondary)"
        } else {
            "var(--dsw-alias-label-tertiary)"
        },
        if interactive { "cursor:pointer;" } else { "" },
    );
    let mut pill = BrowserViewNode::element(if interactive { "button" } else { "span" })
        .attr("class", "dsh-composer-stat-pill")
        .attr("style", style)
        .attr(
            "data-stats-action",
            if interactive { "toggle" } else { "pin" },
        )
        .child(stat_icon(model.stat))
        .child(stat_label(model));
    if interactive {
        pill = pill
            .attr("type", "button")
            .attr("aria-haspopup", "dialog")
            .attr("aria-expanded", open.to_string())
            .attr("aria-label", model.text.clone());
    }
    pill
}

fn stat_dialog_browser_component(model: &StatPillModel, anchor_name: &str) -> BrowserViewNode {
    let mut title = BrowserViewNode::element("div")
        .attr("style", "display:flex;justify-content:space-between;gap:16px;margin-bottom:8px;color:var(--dsw-alias-label-primary);font-weight:500;")
        .child(
            BrowserViewNode::element("span")
                .attr("style", "display:inline-flex;align-items:center;gap:6px;min-width:0;")
                .child(stat_icon(model.stat))
                .child(BrowserViewNode::text(model.title.clone())),
        );
    if let Some(value) = &model.title_value {
        title = title.child(
            BrowserViewNode::element("span")
                .attr("style", "font-variant-numeric:tabular-nums;")
                .child(BrowserViewNode::text(value.clone())),
        );
    }
    let details = BrowserViewNode::element("dl")
        .attr("data-session-stats-details", model.stat.as_str())
        .attr("style", "display:grid;grid-template-columns:minmax(76px,auto) minmax(0,1fr);gap:6px 16px;margin:0;color:var(--dsw-alias-label-tertiary);")
        .children(model.rows.iter().flat_map(|row| {
            [
                BrowserViewNode::element("dt")
                    .attr("style", "min-width:0;margin:0;")
                    .child(BrowserViewNode::text(row.label.clone())),
                BrowserViewNode::element("dd")
                    .attr("style", "min-width:0;margin:0;color:var(--dsw-alias-label-secondary);font-variant-numeric:tabular-nums;text-align:right;")
                    .child(BrowserViewNode::text(row.value.clone())),
            ]
        }));
    BrowserViewNode::element("div")
        .attr("role", "dialog")
        .attr("aria-label", model.title.clone())
        .attr("data-stats-dialog", model.stat.as_str())
        .attr("style", format!(
            "position:fixed;z-index:1100;box-sizing:border-box;width:max-content;min-width:min(300px,calc(100vw - 24px));max-width:min(440px,calc(100vw - 24px));padding:16px;border:0;border-radius:var(--dsw-radius-lg);background:var(--dsw-specific-menu);backdrop-filter:var(--dsw-menu-backdrop-filter);box-shadow:var(--dsw-elevation-prominent);font-size:12px;line-height:18px;color:var(--dsw-alias-label-secondary);cursor:default;max-height:calc(100dvh - 12px - max(12px,var(--dsh-frame-overlay-top,12px)));overflow-x:hidden;overflow-y:auto;position-area:none;top:max(12px,var(--dsh-frame-overlay-top,12px));bottom:max(12px,calc(anchor(top) + 8px));left:max(12px,anchor(left));right:12px;position-try-fallbacks:--dsh-stat-window,--dsh-stat-opposite,--dsh-stat-wide-opposite,--dsh-stat-tall,--dsh-stat-viewport;position-anchor:{anchor_name};align-self:end;justify-self:start;height:fit-content;min-height:0;margin:0;"
        ))
        .child(title)
        .child(
            BrowserViewNode::element("div")
                .attr("aria-hidden", "true")
                .attr("style", "margin-bottom:10px;border-top:0.5px solid var(--dsw-alias-border-l2);"),
        )
        .child(details)
}

/// Render one composer statistics trigger and the portal body it opens.
pub fn stat_pill_browser_component(
    model: &StatPillModel,
    open: bool,
    anchor_name: &str,
) -> AnchoredBrowserPopover {
    AnchoredBrowserPopover {
        trigger: BrowserViewNode::element("span")
            .attr("data-composer-stat", model.stat.as_str())
            .attr("style", format!(
                "display:inline-flex;min-width:0;font-size:calc(var(--dsh-content-font-size-secondary,13px) - 1px);line-height:calc(20px + var(--dsh-content-font-delta-secondary,0px));anchor-name:{anchor_name};"
            ))
            .child(stat_pill_body(model, open)),
        portaled_panel: (open && model.interactive)
            .then(|| stat_dialog_browser_component(model, anchor_name)),
    }
}

/// Render the two built-in dock pills. `ComposerStatsOpen` guarantees that at
/// most one portaled dialog is emitted.
pub fn stats_pills_browser_components(
    activity: Option<&StatPillModel>,
    usage: Option<&StatPillModel>,
    open: ComposerStatsOpen,
) -> Vec<AnchoredBrowserPopover> {
    let mut out = Vec::new();
    if let Some(model) = activity {
        out.push(stat_pill_browser_component(
            model,
            open.activity,
            "--dsh-stat-activity",
        ));
    }
    if let Some(model) = usage {
        out.push(stat_pill_browser_component(
            model,
            open.usage,
            "--dsh-stat-usage",
        ));
    }
    out
}

fn context_ring_browser(percent: u64) -> BrowserViewNode {
    let circumference = 2.0 * std::f64::consts::PI * 5.5;
    BrowserViewNode::element("svg")
        .attr("viewBox", "0 0 14 14")
        .attr("width", "14")
        .attr("height", "14")
        .attr("aria-hidden", "true")
        .child(
            BrowserViewNode::element("circle")
                .attr("cx", "7")
                .attr("cy", "7")
                .attr("r", "5.5")
                .attr("fill", "none")
                .attr("stroke", "var(--dsw-alias-border-l3)")
                .attr("stroke-width", "2"),
        )
        .child(
            BrowserViewNode::element("circle")
                .attr("cx", "7")
                .attr("cy", "7")
                .attr("r", "5.5")
                .attr("fill", "none")
                .attr("stroke", "var(--dsw-alias-label-tertiary)")
                .attr("stroke-width", "2")
                .attr("stroke-linecap", "round")
                .attr(
                    "stroke-dasharray",
                    format!(
                        "{} {}",
                        circumference * percent as f64 / 100.0,
                        circumference
                    ),
                )
                .attr("transform", "rotate(-90 7 7)"),
        )
}

fn context_color(color: Option<ContextBreakdownColor>) -> &'static str {
    match color {
        Some(ContextBreakdownColor::System) => "var(--dsw-alias-chart-system)",
        Some(ContextBreakdownColor::Tools) => "var(--dsw-alias-chart-tools)",
        Some(ContextBreakdownColor::Messages) => "var(--dsw-alias-chart-messages)",
        None => "var(--dsw-alias-label-tertiary)",
    }
}

/// Render the ContextMeter trigger plus its optional portaled breakdown panel.
pub fn context_meter_browser_component(
    state: &ContextMeterState,
    language: &str,
    anchor_name: &str,
) -> Option<AnchoredBrowserPopover> {
    let occupancy = state.occupancy()?;
    let reading = format!("{}%", occupancy.percent);
    let aria = context_t(language, "context.aria", &[("percent", &reading)]);
    let trigger = BrowserViewNode::element("span")
        .attr("style", format!("display:inline-flex;flex:none;anchor-name:{anchor_name};"))
        .child(
            BrowserViewNode::element("button")
                .attr("type", "button")
                .attr("aria-label", aria)
                .attr("aria-haspopup", "dialog")
                .attr("aria-expanded", state.open.to_string())
                .attr("data-context-meter-action", "toggle")
                .attr("style", format!(
                    "display:inline-flex;align-items:center;gap:6px;flex:none;padding:1px 8px;border:none;border-radius:var(--dsw-radius-sm);background:{};color:{};font-family:inherit;font-size:calc(var(--dsh-content-font-size-secondary,13px) - 1px);font-weight:400;font-variant-numeric:tabular-nums;line-height:calc(20px + var(--dsh-content-font-delta-secondary,0px));white-space:nowrap;cursor:pointer;",
                    if state.open { "var(--dsw-alias-interactive-bg-hover)" } else { "transparent" },
                    if state.open { "var(--dsw-alias-label-secondary)" } else { "var(--dsw-alias-label-tertiary)" },
                ))
                .child(context_ring_browser(occupancy.percent))
                .child(BrowserViewNode::element("span").child(BrowserViewNode::text(reading))),
        );
    let panel = state.open.then(|| {
        let (before, percent, after) = state.headline_parts(language);
        let figures = format!(
            "~{} / {}",
            format_context_tokens(occupancy.used_tokens, language),
            format_context_tokens(occupancy.context_window, language)
        );
        let mut header = BrowserViewNode::element("div").attr("style", "display:flex;align-items:center;gap:6px;");
        for (text, strong) in [(before, false), (percent, true), (after, false)] {
            if !text.is_empty() {
                header = header.child(
                    BrowserViewNode::element("span")
                        .attr("style", if strong {
                            "font-weight:500;color:var(--dsw-alias-label-primary);"
                        } else {
                            "color:var(--dsw-alias-label-tertiary);"
                        })
                        .child(BrowserViewNode::text(text)),
                );
            }
        }
        header = header.child(
            BrowserViewNode::element("span")
                .attr("style", "margin-left:auto;font-weight:500;font-variant-numeric:tabular-nums;color:var(--dsw-alias-label-primary);")
                .child(BrowserViewNode::text(figures)),
        );
        let bar = BrowserViewNode::element("div")
            .attr("style", "display:flex;gap:1px;margin:10px 0 12px;height:4px;border-radius:999px;background:var(--dsw-alias-interactive-bg-hover);overflow:hidden;")
            .children(state.segments().into_iter().map(|segment| {
                BrowserViewNode::element("div").attr("style", format!(
                    "flex:none;min-width:2px;height:100%;border-radius:1px;width:{}%;background:{};",
                    segment.width_percent,
                    context_color(segment.color),
                ))
            }));
        let mut panel = BrowserViewNode::element("div")
            .attr("role", "dialog")
            .attr("aria-label", context_t(language, "context.used", &[]))
            .attr("data-context-meter-panel", "")
            .attr("style", format!(
                "position:fixed;z-index:1100;box-sizing:border-box;width:min(264px,calc(100vw - 24px));padding:12px;border:0;border-radius:var(--dsw-radius-lg);background:var(--dsw-specific-menu);backdrop-filter:var(--dsw-menu-backdrop-filter);box-shadow:var(--dsw-elevation-prominent);font-size:12px;line-height:20px;color:var(--dsw-alias-label-secondary);cursor:default;max-width:calc(100vw - 24px);max-height:calc(100dvh - 12px - max(12px,var(--dsh-frame-overlay-top,12px)));overflow-x:hidden;overflow-y:auto;position-area:none;top:max(12px,var(--dsh-frame-overlay-top,12px));bottom:max(12px,calc(anchor(top) + 8px));left:max(12px,anchor(left));right:12px;position-try-fallbacks:--dsh-context-window,--dsh-context-opposite,--dsh-context-wide-opposite,--dsh-context-tall,--dsh-context-viewport;position-anchor:{anchor_name};align-self:end;justify-self:start;height:fit-content;min-height:0;margin:0;"
            ))
            .child(header)
            .child(bar);
        if let Some(breakdown) = state.breakdown {
            let rows = [
                ("context.system", ContextBreakdownColor::System, breakdown.system_tokens),
                ("context.tools", ContextBreakdownColor::Tools, breakdown.tools_tokens),
                ("context.messages", ContextBreakdownColor::Messages, breakdown.message_tokens),
            ];
            panel = panel.child(
                BrowserViewNode::element("dl")
                    .attr("style", "margin:6px 0 0;")
                    .children(rows.into_iter().map(|(key, color, tokens)| {
                        BrowserViewNode::element("div")
                            .attr("style", "display:flex;align-items:center;justify-content:space-between;gap:12px;padding:2px 0;")
                            .child(
                                BrowserViewNode::element("dt")
                                    .attr("style", "color:var(--dsw-alias-label-secondary);")
                                    .child(
                                        BrowserViewNode::element("span")
                                            .attr("aria-hidden", "true")
                                            .attr("style", format!("display:inline-block;margin-right:6px;width:8px;height:8px;border-radius:2px;background:{};vertical-align:baseline;", context_color(Some(color)))),
                                    )
                                    .child(BrowserViewNode::text(context_t(language, key, &[]))),
                            )
                            .child(
                                BrowserViewNode::element("dd")
                                    .attr("style", "margin:0;font-variant-numeric:tabular-nums;color:var(--dsw-alias-label-primary);")
                                    .child(BrowserViewNode::text(format!("~{}", format_context_tokens(tokens, language)))),
                            )
                    })),
            );
        }
        panel
    });
    Some(AnchoredBrowserPopover {
        trigger,
        portaled_panel: panel,
    })
}

/// Locale and host presentation inputs for one browser transcript render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TranscriptRenderOptions<'a> {
    /// BCP-47 tag owned by the host locale seat.
    pub language: &'a str,
}

impl Default for TranscriptRenderOptions<'_> {
    fn default() -> Self {
        Self { language: "en" }
    }
}

/// Optional advanced card contribution seam. A returned node replaces only the
/// inner advanced-card region; ordinary transcript rows remain available.
pub type BrowserCardRenderer<'a> = dyn Fn(&BrowserTranscriptRow) -> Option<BrowserViewNode> + 'a;

#[derive(Default)]
pub struct TranscriptRenderSlots<'a> {
    pub advanced_row_card: Option<&'a BrowserCardRenderer<'a>>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn running_duration_label(start_time_ms: Option<i64>, now_ms: i64, locale: Locale) -> String {
    let Some(start) = start_time_ms else {
        return t(locale, "chat.deepDiving");
    };
    let duration = format_run_duration((now_ms - start).max(1000), locale)
        .into_iter()
        .map(|part| part.text)
        .collect::<String>();
    t_with(locale, "chat.deepDivingFor", &[("duration", duration)])
}

fn running_whale_tail_component() -> BrowserViewNode {
    const REST_PATH: &str = "M8.844 13.742C8.967 12.328 8.45 10.4 8.45 9.65C8.45 8.94 8.88 8.43 9.6 8.43C11.285 8.43 12.106 8.281 12.685 8.104C13.71 7.791 14.585 6.768 15.055 5.945C15.137 5.803 14.99 5.641 14.829 5.671C13.829 5.86 12.828 5.376 11.827 4.978C10.659 4.514 9.491 4.707 8.935 4.876C8.805 4.915 8.658 4.819 8.636 4.686C8.468 3.643 7.405 2.615 5.498 2.238C4.54 2.048 3.748 1.574 3.347 1.202C3.252 1.113 3.088 1.125 3.03 1.242C2.628 2.059 2.168 3.82 5.248 6.115C5.82 6.494 6.31 6.785 6.574 7.637C6.72 8.104 6.157 9.168 6.061 9.368C5.157 11.27 5.089 12.19 4.926 13.742";
    BrowserViewNode::element("span")
        .attr("class", "dsh-chat-running-icon")
        .attr("aria-hidden", "true")
        .attr(
            "style",
            "position:relative;display:inline-flex;flex:none;width:calc(14px + var(--dsh-content-font-delta,0px));height:calc(14px + var(--dsh-content-font-delta,0px));contain:strict;overflow:hidden;",
        )
        .child(
            BrowserViewNode::element("svg")
                .attr("width", "100%")
                .attr("height", "100%")
                .attr("viewBox", "0 0 16 16")
                .attr("fill", "none")
                .child(
                    BrowserViewNode::element("path")
                        .attr("d", REST_PATH)
                        .attr("stroke", "currentColor")
                        .attr("stroke-width", "1"),
                ),
        )
}

/// Render the running/holding tail slot. While holding, the element preserves
/// layout but hides and silences its contents; when the closing Turn projection
/// arrives in the same snapshot, `holding` becomes false and this slot is no
/// longer emitted, so the action/process row replaces it without a gap.
pub fn running_status_component(
    start_time_ms: Option<i64>,
    holding: bool,
    divider_visible: bool,
    locale: Locale,
    now_ms: i64,
) -> BrowserViewNode {
    let label = running_duration_label(start_time_ms, now_ms, locale);
    let mut node = BrowserViewNode::element("div")
        .attr("class", "dsh-chat-running")
        .attr("data-chat-running", "")
        .attr(
            "style",
            "position:relative;display:flex;flex-direction:column;align-items:flex-start;font-size:calc(var(--dsh-content-font-size,14px) - 2px);line-height:calc(22px + var(--dsh-content-font-delta,0px));color:var(--dsw-alias-label-deep-diving);",
        )
        .attr(
            "data-start-time-ms",
            start_time_ms
                .map(|time| time.to_string())
                .unwrap_or_default(),
        );
    if divider_visible {
        node = node.attr("data-divider", "visible");
    }
    if holding {
        node = node.attr("data-holding", "").attr("aria-hidden", "true");
        return node;
    }
    node.child(
        BrowserViewNode::element("span")
            .attr("class", "dsh-visually-hidden")
            .attr("role", "status")
            .attr("aria-live", "polite")
            .attr("aria-atomic", "true")
            .attr(
                "style",
                "position:absolute;width:1px;height:1px;padding:0;margin:-1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap;border:0;",
            )
            .child(BrowserViewNode::text(t(locale, "chat.deepDiving"))),
    )
    .child(
        BrowserViewNode::element("span")
            .attr("class", "dsh-chat-running-divider")
            .attr("aria-hidden", "true")
            .attr(
                "style",
                "position:absolute;top:-4px;left:0;right:0;height:0.5px;background:var(--dsw-alias-border-l1);pointer-events:none;",
            ),
    )
    .child(
        BrowserViewNode::element("span")
            .attr("class", "dsh-chat-running-content")
            .attr(
                "style",
                "display:inline-flex;align-items:center;min-width:0;gap:6px;margin-top:4px;height:calc(28px + var(--dsh-content-font-delta,0px));",
            )
            .child(running_whale_tail_component())
            .child(
                BrowserViewNode::element("span")
                    .attr("class", "dsh-chat-running-text")
                    .attr("style", "min-width:0;font-variant-numeric:tabular-nums;")
                    .child(BrowserViewNode::text(label)),
            ),
    )
}

fn turn_fact_component(fact: &crate::browser::BrowserTurnFacts, locale: Locale) -> BrowserViewNode {
    let Some(reason) = fact.end_reason else {
        return BrowserViewNode::Empty;
    };
    let kind = match reason {
        BrowserTurnEndReason::Completed => "completed",
        BrowserTurnEndReason::Aborted => "aborted",
        BrowserTurnEndReason::Interrupted => "interrupted",
        BrowserTurnEndReason::Error => "error",
        BrowserTurnEndReason::MaxTokens => "max-tokens",
    };
    let anchor_seq = fact.end_seq.unwrap_or(f64::MAX);
    let row = BrowserTurnRow {
        key: format!("turn-fact:{}", fact.turn),
        anchor_seq,
        turn: fact.turn,
        status: "closed".into(),
        start_seq: fact.start_seq,
        start_time: fact.start_time,
        end_seq: fact.end_seq,
        end_time: fact.end_time,
        end_reason: Some(serde_json::json!({"kind": kind})),
        control_anchor_seq: anchor_seq,
        process_start_seq: fact.start_seq.unwrap_or(anchor_seq),
        answer_anchor_seq: None,
        answer_step: None,
        inline_reasoning: true,
        message_count: fact.message_count,
        tool_call_count: fact.tool_call_count,
        subagent_count: fact.subagent_count,
    };
    turn_component_locale(&row, locale)
}

/// Render every transcript row in stable sequence order, then the running tail
/// slot while it is still owned by the Session runtime.
pub fn transcript_component(
    snapshot: &BrowserTranscriptSnapshot,
    slots: &TranscriptRenderSlots<'_>,
    options: TranscriptRenderOptions<'_>,
) -> BrowserViewNode {
    let locale = Locale::from_tag(options.language).unwrap_or_default();
    transcript_component_locale_at(snapshot, slots, locale, now_ms())
}

pub fn transcript_component_locale(
    snapshot: &BrowserTranscriptSnapshot,
    slots: &TranscriptRenderSlots<'_>,
    locale: Locale,
) -> BrowserViewNode {
    transcript_component_locale_at(snapshot, slots, locale, now_ms())
}

pub fn transcript_component_locale_at(
    snapshot: &BrowserTranscriptSnapshot,
    slots: &TranscriptRenderSlots<'_>,
    locale: Locale,
    clock_ms: i64,
) -> BrowserViewNode {
    let exact_turns = snapshot
        .rows
        .iter()
        .filter_map(|row| match row {
            BrowserTranscriptRow::Turn(row) => Some(row.turn),
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut ordered: Vec<(f64, BrowserViewNode)> = Vec::new();
    for row in &snapshot.rows {
        let fallback = match row {
            BrowserTranscriptRow::Assistant(row) => assistant_component(row),
            BrowserTranscriptRow::Tool(row) => tool_component(row),
            BrowserTranscriptRow::Turn(row) => turn_component_locale(row, locale),
            BrowserTranscriptRow::Surface(row) => surface_component(row),
        };
        let node = if let Some(renderer) = slots.advanced_row_card {
            renderer(row).unwrap_or(fallback)
        } else {
            fallback
        };
        ordered.push((row.anchor_seq(), node));
    }
    for fact in &snapshot.turn_facts {
        if exact_turns.contains(&fact.turn) {
            continue;
        }
        let node = turn_fact_component(fact, locale);
        if node != BrowserViewNode::Empty {
            ordered.push((fact.end_seq.unwrap_or(f64::MAX), node));
        }
    }
    ordered.sort_by(|left, right| left.0.total_cmp(&right.0));
    let mut children = ordered
        .into_iter()
        .map(|(_, node)| node)
        .collect::<Vec<_>>();

    let latest_open_turn = snapshot
        .rows
        .iter()
        .filter_map(|row| match row {
            BrowserTranscriptRow::Turn(row) if row.status == "open" => Some(row),
            _ => None,
        })
        .max_by_key(|row| row.turn);
    let latest_open_fact = snapshot
        .turn_facts
        .iter()
        .filter(|fact| fact.end_time.is_none())
        .max_by_key(|fact| fact.turn);
    let start_time = latest_open_turn
        .and_then(|row| row.start_time)
        .or_else(|| latest_open_fact.and_then(|fact| fact.start_time))
        .map(|time| time as i64);
    let holding = !snapshot.running && (latest_open_turn.is_some() || latest_open_fact.is_some());
    if snapshot.running || holding {
        let divider_visible = snapshot.rows.last().is_some_and(|row| match row {
            BrowserTranscriptRow::Assistant(_)
            | BrowserTranscriptRow::Tool(_)
            | BrowserTranscriptRow::Turn(_) => true,
            BrowserTranscriptRow::Surface(row) => {
                !matches!(row.kind.as_str(), "user" | "steering" | "turn-trigger")
            }
        });
        children.push(running_status_component(
            start_time,
            holding,
            divider_visible,
            locale,
            clock_ms,
        ));
    }
    BrowserViewNode::element("section")
        .attr("class", "dsh-chat-transcript")
        .attr("data-running", snapshot.running.to_string())
        .attr("data-revision", snapshot.revision.to_string())
        .attr("role", "log")
        .attr("aria-live", if snapshot.running { "polite" } else { "off" })
        .attr(
            "style",
            "display:flex;flex-direction:column;gap:16px;width:100%;max-width:var(--dsh-chat-content-width,760px);margin:0 auto;",
        )
        .children(children)
}

/// Render SSR/static HTML for smoke tests and non-hydrated browser loading.
pub fn transcript_html(snapshot: &BrowserTranscriptSnapshot) -> String {
    transcript_html_for_locale(snapshot, "en")
}

/// Render SSR/static HTML through the host's selected locale seat.
pub fn transcript_html_for_locale(snapshot: &BrowserTranscriptSnapshot, language: &str) -> String {
    transcript_component(
        snapshot,
        &TranscriptRenderSlots::default(),
        TranscriptRenderOptions { language },
    )
    .to_html()
}

pub fn transcript_html_locale(snapshot: &BrowserTranscriptSnapshot, locale: Locale) -> String {
    transcript_component_locale(snapshot, &TranscriptRenderSlots::default(), locale).to_html()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::{BrowserEvent, BrowserTranscriptAssembler};
    use serde_json::json;

    #[test]
    fn transcript_html_escapes_content_and_exposes_rows() {
        let mut assembler = BrowserTranscriptAssembler::new();
        let mut user = BrowserEvent::durable(
            "user/message",
            1.0,
            10.0,
            json!({"id":"u","content":[{"type":"text","text":"<script>"}],"source":{}}),
        );
        user.surface_op = Some(Value::String("append".into()));
        assembler.apply(user);
        let html = transcript_html(&assembler.snapshot());
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("role=\"log\""));
        assert!(html.contains("dsh-chat-surface-user"));
    }

    fn completed_turn_row(elapsed_ms: i64, reason_kind: &str) -> crate::browser::BrowserTurnRow {
        crate::browser::BrowserTurnRow {
            key: "turn-process:1".into(),
            anchor_seq: 0.9,
            turn: 1,
            status: "closed".into(),
            start_seq: Some(1.0),
            start_time: Some(1_000.0),
            end_seq: Some(2.0),
            end_time: Some(1_000.0 + elapsed_ms as f64),
            end_reason: Some(json!({"kind": reason_kind})),
            control_anchor_seq: 1.0,
            process_start_seq: 1.0,
            answer_anchor_seq: Some(2.0),
            answer_step: Some(1),
            inline_reasoning: false,
            message_count: 0,
            tool_call_count: 1,
            subagent_count: 0,
        }
    }

    #[test]
    fn completed_turn_uses_whole_second_tabular_duration_without_leading_zeroes() {
        let html = turn_component(&completed_turn_row(48_999, "completed")).to_html();
        assert!(html.contains("Completed in "));
        assert!(html.contains(">48</span><span>s</span>"));
        assert!(html.contains("font-variant-numeric: tabular-nums"));
        assert!(html.contains("dsh-chat-turn-chevron"));
        assert!(html.contains("M4 6L7.29289"));
        assert!(!html.contains("Process data"));
        assert!(!html.contains("dsh-chat-turn-metadata"));
        assert!(!html.contains(">04</span>"));

        let html = turn_component(&completed_turn_row(65_000, "completed")).to_html();
        assert!(html.contains(">1</span><span>m </span>"));
        assert!(html.contains(">5</span><span>s</span>"));
        assert!(!html.contains(">05</span>"));
    }

    #[test]
    fn stopped_failed_and_startless_turns_use_oracle_status_variants() {
        assert!(
            turn_component(&completed_turn_row(48_000, "aborted"))
                .to_html()
                .contains("Stopped")
        );
        assert!(
            turn_component(&completed_turn_row(48_000, "interrupted"))
                .to_html()
                .contains("Stopped")
        );
        assert!(
            turn_component(&completed_turn_row(48_000, "error"))
                .to_html()
                .contains("Failed")
        );
        assert!(
            turn_component(&completed_turn_row(48_000, "error"))
                .to_html()
                .contains("disabled=\"disabled\"")
        );
        let mut startless = completed_turn_row(48_000, "completed");
        startless.start_time = None;
        let html = turn_component(&startless).to_html();
        assert!(html.contains("Completed"));
        assert!(!html.contains("Completed in "));
    }

    #[test]
    fn running_slot_holds_open_turn_then_disappears_when_closed_row_arrives() {
        let mut open = completed_turn_row(48_000, "completed");
        open.status = "open".into();
        open.end_seq = None;
        open.end_time = None;
        open.end_reason = None;
        let snapshot = crate::browser::BrowserTranscriptSnapshot {
            rows: vec![BrowserTranscriptRow::Turn(open.clone())],
            running: false,
            revision: 1,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
            inherited_seed_seq: None,
        };
        let html = transcript_component_locale_at(
            &snapshot,
            &TranscriptRenderSlots::default(),
            Locale::En,
            49_000,
        )
        .to_html();
        assert!(html.contains("data-chat-running"));
        assert!(html.contains("data-holding"));
        assert!(!html.contains("Deep diving for"));

        let mut closed = open;
        closed.status = "closed".into();
        closed.end_seq = Some(2.0);
        closed.end_time = Some(49_000.0);
        closed.end_reason = Some(json!({"kind":"completed"}));
        let snapshot = crate::browser::BrowserTranscriptSnapshot {
            rows: vec![BrowserTranscriptRow::Turn(closed)],
            running: false,
            revision: 2,
            diagnostics: Vec::new(),
            turn_facts: Vec::new(),
            inherited_seed_seq: None,
        };
        let html = transcript_component_locale_at(
            &snapshot,
            &TranscriptRenderSlots::default(),
            Locale::En,
            50_000,
        )
        .to_html();
        assert!(!html.contains("data-chat-running"));
        assert!(html.contains("Completed in "));
    }

    #[test]
    fn advanced_slot_replaces_row_body_but_keeps_extension_output() {
        let mut assembler = BrowserTranscriptAssembler::new();
        let mut user = BrowserEvent::durable(
            "user/message",
            1.0,
            10.0,
            json!({"id":"u","content":[{"type":"text","text":"hello"}],"source":{}}),
        );
        user.surface_op = Some(Value::String("append".into()));
        assembler.apply(user);
        let custom = |_row: &BrowserTranscriptRow| {
            Some(BrowserViewNode::element("article").child(BrowserViewNode::text("advanced")))
        };
        let slots = TranscriptRenderSlots {
            advanced_row_card: Some(&custom),
        };
        let html = transcript_component(
            &assembler.snapshot(),
            &slots,
            TranscriptRenderOptions::default(),
        )
        .to_html();
        assert!(html.contains("advanced"));
        assert!(!html.contains("dsh-chat-surface-user"));
    }

    #[test]
    fn locale_owned_browser_footer_and_running_whale_are_rendered() {
        let snapshot = BrowserTranscriptSnapshot {
            rows: Vec::new(),
            running: true,
            revision: 1,
            diagnostics: Vec::new(),
            turn_facts: vec![
                crate::browser::BrowserTurnFacts {
                    turn: 1,
                    start_seq: Some(1.0),
                    start_time: Some(1_000.0),
                    end_seq: Some(2.0),
                    end_time: Some(62_000.0),
                    end_reason: Some(crate::browser::BrowserTurnEndReason::Completed),
                    message_count: 1,
                    tool_call_count: 0,
                    subagent_count: 0,
                },
                crate::browser::BrowserTurnFacts {
                    turn: 2,
                    start_seq: Some(3.0),
                    start_time: Some(63_000.0),
                    end_seq: None,
                    end_time: None,
                    end_reason: None,
                    message_count: 0,
                    tool_call_count: 0,
                    subagent_count: 0,
                },
            ],
            inherited_seed_seq: None,
        };
        let html = transcript_html_for_locale(&snapshot, "zh");
        assert!(html.contains("已完成，用时"));
        assert!(html.contains("深度求索中"));
        assert!(html.contains("dsh-chat-running-icon"));
        assert!(html.contains("M8.844 13.742"));
    }

    #[test]
    fn stats_browser_adapter_preserves_anchor_geometry_and_portal_split() {
        let model = StatPillModel {
            stat: StatId::Usage,
            segments: vec!["1.2K in".into(), "300 out".into()],
            text: "1.2K in · 300 out".into(),
            interactive: true,
            title: "Token usage".into(),
            title_value: Some("1.5K".into()),
            rows: vec![crate::units::u115a::stats_pills::StatDialogRow {
                label: "Input".into(),
                value: "1.2K".into(),
            }],
        };
        let popovers = stats_pills_browser_components(
            None,
            Some(&model),
            ComposerStatsOpen {
                activity: false,
                usage: true,
            },
        );
        assert_eq!(popovers.len(), 1);
        let trigger = popovers[0].trigger.to_html();
        let panel = popovers[0]
            .portaled_panel
            .as_ref()
            .expect("open usage dialog")
            .to_html();
        assert!(trigger.contains("anchor-name:--dsh-stat-usage"));
        assert!(trigger.contains("aria-haspopup=\"dialog\""));
        assert!(panel.contains("role=\"dialog\""));
        assert!(panel.contains("min-width:min(300px,calc(100vw - 24px))"));
        assert!(panel.contains("max-width:min(440px,calc(100vw - 24px))"));
        assert!(panel.contains("position-anchor:--dsh-stat-usage"));
        assert!(panel.contains("position-try-fallbacks:--dsh-stat-window"));
        assert!(
            stats_popover_positioning_styles()
                .to_html()
                .contains("@position-try --dsh-stat-viewport")
        );
        assert!(panel.contains("data-session-stats-details=\"usage\""));
    }

    #[test]
    fn context_browser_adapter_renders_ring_breakdown_and_viewport_clamps() {
        let state = ContextMeterState {
            pressure: Some(
                dsh_llm_token_meter::units::u090b::ContextPressureProjection {
                    pressure_tokens: Some(32_000),
                    projected_tokens: None,
                    context_window: Some(128_000),
                },
            ),
            breakdown: Some(
                dsh_llm_token_meter::units::u090b::ContextBreakdownProjection {
                    system_tokens: 8_000,
                    tools_tokens: 8_000,
                    message_tokens: 16_000,
                },
            ),
            open: true,
        };
        let rendered = context_meter_browser_component(&state, "en", "--dsh-context-meter")
            .expect("occupied context meter");
        let trigger = rendered.trigger.to_html();
        let panel = rendered
            .portaled_panel
            .as_ref()
            .expect("open context dialog")
            .to_html();
        assert!(trigger.contains("aria-expanded=\"true\""));
        assert!(trigger.contains("stroke-dasharray"));
        assert!(trigger.contains("25%"));
        assert!(panel.contains("width:min(264px,calc(100vw - 24px))"));
        assert!(panel.contains("max-height:calc(100dvh - 12px"));
        assert!(panel.contains("position-try-fallbacks:--dsh-context-window"));
        assert!(
            context_popover_positioning_styles()
                .to_html()
                .contains("@position-try --dsh-context-viewport")
        );
        assert!(panel.contains("var(--dsw-alias-chart-system)"));
        assert!(panel.contains("var(--dsw-alias-chart-messages)"));
    }
}
