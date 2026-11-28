//! Browser transcript render components.
//!
//! The Rust port cannot add the upstream Leptos crate without changing the
//! shared dependency graph, so the browser lane owns a small typed view tree
//! with the same component boundaries and SSR output contract. The WASM host
//! adapter lowers these nodes into Leptos views; row structure, keys, ARIA
//! attributes, metadata exposure, and recursive tool/attachment composition are
//! fixed here rather than in each host.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::browser::{
    AttachmentRow, BrowserAssistantBlock, BrowserAssistantRow, BrowserSurfaceRow, BrowserToolCall,
    BrowserToolRow, BrowserTranscriptRow, BrowserTranscriptSnapshot, BrowserTurnEndReason,
};
use crate::units::u115a::format::format_run_duration;
use crate::units::u115a::l10n::t;
use dsh_ui_prelude::Locale;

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
/// metadata, timing, interruption state, and raw provider extensions.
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

/// Render one recursive tool call. PTC child dispatches use the same component,
/// preserving the oracle tree rather than flattening process state.
pub fn tool_call_component(call: &BrowserToolCall) -> BrowserViewNode {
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
    if let Some(meta) = &call.meta {
        children.push(
            BrowserViewNode::element("details")
                .attr("class", "dsh-chat-tool-metadata")
                .child(
                    BrowserViewNode::element("summary")
                        .child(BrowserViewNode::text("Tool metadata")),
                )
                .child(
                    BrowserViewNode::element("pre").child(BrowserViewNode::text(json_text(meta))),
                ),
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

/// Optional advanced card contribution seam. A returned node replaces only the
/// inner advanced-card region; ordinary transcript rows remain available.
pub type BrowserCardRenderer<'a> = dyn Fn(&BrowserTranscriptRow) -> Option<BrowserViewNode> + 'a;

#[derive(Default)]
pub struct TranscriptRenderSlots<'a> {
    pub advanced_row_card: Option<&'a BrowserCardRenderer<'a>>,
}

/// Render every transcript row in stable sequence order.
pub fn transcript_component(
    snapshot: &BrowserTranscriptSnapshot,
    slots: &TranscriptRenderSlots<'_>,
) -> BrowserViewNode {
    let mut ordered: Vec<(f64, BrowserViewNode)> = Vec::new();
    for row in &snapshot.rows {
        let (seq, fallback) = match row {
            BrowserTranscriptRow::Assistant(row) => (row.anchor_seq, assistant_component(row)),
            BrowserTranscriptRow::Tool(row) => (row.anchor_seq, tool_component(row)),
            BrowserTranscriptRow::Surface(row) => (row.seq, surface_component(row)),
        };
        let node = if let Some(renderer) = slots.advanced_row_card {
            renderer(row).unwrap_or(fallback)
        } else {
            fallback
        };
        ordered.push((seq, node));
    }
    for fact in &snapshot.turn_facts {
        let Some(reason) = fact.end_reason else {
            continue;
        };
        let label = if matches!(
            reason,
            BrowserTurnEndReason::Aborted | BrowserTurnEndReason::Interrupted
        ) {
            t("en", "message.stopped", &[])
        } else if reason == BrowserTurnEndReason::Error {
            t("en", "message.turnProcess.failed", &[])
        } else if let (Some(start), Some(end)) = (fact.start_time, fact.end_time) {
            let duration: String =
                format_run_duration((end - start).max(1000.0) as i64, Locale::detect())
                    .into_iter()
                    .map(|part| part.text)
                    .collect();
            format!("{}{duration}", t("en", "message.turnProcess.took", &[]))
        } else {
            t("en", "message.turnProcess.worked", &[])
        };
        ordered.push((
            fact.end_seq.unwrap_or(f64::MAX),
            BrowserViewNode::element("footer")
                .attr("class", "dsh-chat-turn-process")
                .attr("data-turn", fact.turn.to_string())
                .attr(
                    "style",
                    "display:flex;align-items:center;box-sizing:border-box;width:100%;height:calc(33px + var(--dsh-content-font-delta,0px));padding-bottom:8px;border-bottom:0.5px solid var(--dsw-alias-border-l2);font-size:var(--dsh-content-font-size,14px);line-height:calc(24px + var(--dsh-content-font-delta,0px));color:var(--dsw-alias-label-tertiary);",
                )
                .child(BrowserViewNode::text(label)),
        ));
    }
    ordered.sort_by(|left, right| left.0.total_cmp(&right.0));
    let mut section = BrowserViewNode::element("section")
        .attr("class", "dsh-chat-transcript")
        .attr("data-running", snapshot.running.to_string())
        .attr("data-revision", snapshot.revision.to_string())
        .attr("role", "log")
        .attr("aria-live", if snapshot.running { "polite" } else { "off" })
        .attr(
            "style",
            "display:flex;flex-direction:column;gap:16px;width:100%;max-width:var(--dsh-chat-content-width,760px);margin:0 auto;",
        )
        .children(ordered.into_iter().map(|(_, node)| node));
    if snapshot.running {
        let start = snapshot
            .turn_facts
            .iter()
            .rev()
            .find(|fact| fact.end_time.is_none())
            .and_then(|fact| fact.start_time)
            .unwrap_or_default() as i64;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(start);
        let duration: String = format_run_duration((now - start).max(1000), Locale::detect())
            .into_iter()
            .map(|part| part.text)
            .collect();
        let label = if start > 0 {
            t("en", "chat.deepDivingFor", &[("duration", &duration)])
        } else {
            t("en", "chat.deepDiving", &[])
        };
        section = section.child(
            BrowserViewNode::element("div")
                .attr("class", "dsh-chat-running-status")
                .attr("data-start-time", start.to_string())
                .attr(
                    "style",
                    "position:relative;display:flex;align-items:center;gap:6px;height:28px;margin-top:4px;padding-top:4px;border-top:0.5px solid var(--dsw-alias-border-l1);font-size:12px;line-height:calc(22px + var(--dsh-content-font-delta,0px));color:var(--dsw-alias-label-deep-diving);",
                )
                .child(BrowserViewNode::text(label)),
        );
    }
    section
}

/// Render SSR/static HTML for smoke tests and non-hydrated browser loading.
pub fn transcript_html(snapshot: &BrowserTranscriptSnapshot) -> String {
    transcript_component(snapshot, &TranscriptRenderSlots::default()).to_html()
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
        let html = transcript_component(&assembler.snapshot(), &slots).to_html();
        assert!(html.contains("advanced"));
        assert!(!html.contains("dsh-chat-surface-user"));
    }
}
