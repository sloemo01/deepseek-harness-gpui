//! Logged messages other than the user's own: what their row says and the body
//! it opens (`ContextInjectionRow`, `ContextBody`).
//!
//! The producer declares a form. A form whose fields cannot be read shows the
//! text and the raw source fields instead.

use std::rc::Rc;

use dsh_client_ui_conversation::units::u117a::SystemMessageSections;
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{AnyElement, App, Div, IntoElement, ParentElement, SharedString, Styled, div, px};
use serde_json::Value;

use super::tool_cards;

const MAX_CHARS: usize = 20_000;
const MAX_ENTRIES: usize = 200;
/// `.body` height cap.
const BODY_MAX: f32 = 141.0;

/// Progress notes are model input, not user submissions or turn triggers.
pub(super) fn is_progress_source(kind: Option<&str>) -> bool {
    matches!(kind, Some("progress-reminder" | "progress-continuation"))
}

/// One logged message, compared by identity.
#[derive(Clone, Debug)]
pub(super) struct Injected(Rc<Value>, Option<SystemPromptView>);

#[derive(Clone, Debug)]
enum SystemPromptView {
    Fragment,
    Update(Rc<SystemMessageSections>),
}

impl PartialEq for Injected {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What the closed row shows. Everything after the title stays when it opens.
pub(super) struct Head {
    pub(super) title: SharedString,
    pub(super) glyph: &'static str,
    pub(super) details: Vec<SharedString>,
    pub(super) expandable: bool,
}

/// Tools a message made of nothing but tool changes adds and removes.
struct ToolChanges<'a> {
    added: Vec<&'a str>,
    removed: Vec<&'a str>,
}

impl Injected {
    pub(super) fn new(message: &Value) -> Self {
        Self(Rc::new(message.clone()), None)
    }

    /// `SystemPromptRow` of an update that names its sources.
    pub(super) fn system_update(message: SystemMessageSections) -> Self {
        Self(Rc::default(), Some(SystemPromptView::Update(Rc::new(message))))
    }

    /// The loaded message, when no earlier prompt is available for comparison.
    pub(super) fn system_fragment(message: &Value) -> Self {
        Self(Rc::new(message.clone()), Some(SystemPromptView::Fragment))
    }

    fn source(&self) -> &Value {
        &self.0["source"]
    }

    pub(super) fn is_progress_note(&self) -> bool {
        is_progress_source(self.source()["kind"].as_str())
    }

    fn tool_changes(&self) -> Option<ToolChanges<'_>> {
        let blocks = self.0["content"].as_array()?;
        let names = |kind: &str| -> Vec<&str> {
            blocks
                .iter()
                .filter(|block| block["type"] == kind)
                .filter_map(|block| block["toolName"].as_str())
                .collect()
        };
        let changes = ToolChanges {
            added: names("tool-addition"),
            removed: names("tool-removal"),
        };
        (!blocks.is_empty() && changes.added.len() + changes.removed.len() == blocks.len())
            .then_some(changes)
    }

    pub(super) fn head(&self, cx: &App) -> Head {
        if let Some(prompt) = &self.1 {
            let (title, details) = match prompt {
                SystemPromptView::Fragment => ("message.systemPrompt", Vec::new()),
                SystemPromptView::Update(update) => (
                    "message.systemPromptUpdate", section_summary(update, cx).into_iter().collect(),
                ),
            };
            return Head {
                title: cx.t("chat", title),
                glyph: "browse-outline",
                details,
                expandable: true,
            };
        }
        if let Some(changes) = self.tool_changes() {
            return changes.head(cx);
        }
        let source = self.source();
        let kind = source["kind"].as_str();
        let recall = kind == Some("session-reference");
        let label = match kind {
            Some("session-reference") => joined(&source["references"], "label"),
            Some("agent-instructions") => joined(&source["changes"], "path"),
            Some("skill-invocation") => text_of(source, "name").map(str::to_owned),
            _ => None,
        };
        let summary = (source["form"] == "notice")
            .then(|| text_of(source, "summary"))
            .flatten();
        Head {
            title: cx.t(
                "chat",
                if recall {
                    "message.contextRecall"
                } else {
                    "message.contextInjection"
                },
            ),
            glyph: if recall {
                "chat-lines-outline"
            } else {
                "context-injection-outline"
            },
            details: label
                .or_else(|| kind.map(str::to_owned))
                .into_iter()
                .chain(summary.map(str::to_owned))
                .map(SharedString::from)
                .collect(),
            expandable: true,
        }
    }

    /// The body under the open row, `indent` px from its left edge.
    pub(super) fn body(&self, key: &str, indent: f32, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        let parts = match (&self.1, self.tool_changes()) {
            (Some(SystemPromptView::Update(update)), _) => system_sections(update, cx),
            (Some(SystemPromptView::Fragment), _) => self.model_text(cx),
            (None, Some(changes)) => changes.body(cx),
            (None, None) => self.parts(cx),
        };
        let content = div()
            .flex()
            .flex_col()
            .pl(px(12.0))
            .pr(px(16.0))
            .pt(px(10.0))
            .pb(px(12.0))
            .children(parts);
        tool_cards::mono(div(), 16.0, cx)
            .mt(px(4.0))
            .mb(px(4.0))
            .ml(px(indent))
            .min_w_0()
            .rounded(px(radius::MD))
            .bg(p.alias_markdown_code_block)
            .whitespace_normal()
            .text_color(p.alias_label_tertiary)
            .child(tool_cards::capped(
                format!("{key}:context"),
                BODY_MAX,
                content,
                cx,
            ))
            .into_any_element()
    }

    /// The message's text blocks, joined as the model receives them, and any
    /// block this client does not know.
    fn model_text(&self, cx: &App) -> Vec<AnyElement> {
        let mut parts = Vec::new();
        let mut text = String::new();
        let flush = |text: &mut String, parts: &mut Vec<AnyElement>| {
            if !text.is_empty() {
                parts.push(paragraph(bounded(&std::mem::take(text), cx), cx));
            }
        };
        match &self.0["content"] {
            Value::String(content) => text.push_str(content),
            Value::Array(blocks) => {
                for block in blocks {
                    match block["text"].as_str().filter(|_| block["type"] == "text") {
                        Some(part) => text.push_str(part),
                        None => {
                            flush(&mut text, &mut parts);
                            parts.push(unknown_block(block, cx));
                        }
                    }
                }
            }
            _ => {}
        }
        flush(&mut text, &mut parts);
        parts
    }

    fn parts(&self, cx: &App) -> Vec<AnyElement> {
        let source = self.source();
        let formed = match source["form"].as_str() {
            Some("instructions") => instructions(source, cx).map(|files| (files, true)),
            Some("catalog") => catalog(source, cx).map(|entries| (entries, false)),
            Some("snapshot") => snapshot(source, cx).map(|sections| (sections, false)),
            Some("notice") => text_of(source, "summary").map(|_| (Vec::new(), true)),
            Some("relay") => text_of(source, "senderSessionId").map(|sender| {
                let from = cx.t_with("chat", "message.context.relay.from", &[("session", sender)]);
                (vec![caption(from, cx)], true)
            }),
            Some("recall") => recalls(source, cx).map(|sessions| (sessions, true)),
            _ => None,
        };
        match formed {
            Some((mut parts, with_text)) => {
                if with_text {
                    parts.extend(self.model_text(cx));
                } else {
                    parts.extend(
                        self.0["content"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|block| block["type"] != "text")
                            .map(|block| unknown_block(block, cx)),
                    );
                }
                parts
            }
            None => {
                let mut parts = self.model_text(cx);
                parts.extend(fields(source, cx));
                parts
            }
        }
    }
}

/// The sources an update names: up to two by name, more as a count.
fn section_summary(update: &SystemMessageSections, cx: &App) -> Option<SharedString> {
    let names: Vec<&str> = update.changes.iter().map(|change| &*change.name).collect();
    match names.len() {
        0 => None,
        1 | 2 => Some(names.join(", ").into()),
        count => Some(cx.t_with(
            "chat",
            "message.systemPromptSections",
            &[("count", &count.to_string())],
        )),
    }
}

/// `SystemSectionsBody`: what each source did, its notices, then its text.
fn system_sections(update: &SystemMessageSections, cx: &App) -> Vec<AnyElement> {
    let quiet = cx.theme().palette.alias_label_caption;
    let mut parts = Vec::new();
    if update.reset {
        parts.push(caption(cx.t("chat", "message.systemPromptReset"), cx));
    }
    for notice in &update.notices {
        parts.push(caption(bounded(notice, cx).into(), cx));
    }
    parts.push(
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(update.changes.iter().map(|change| {
                let key = format!("message.systemSection.{}", change.change.slug());
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_color(quiet)
                            .child(cx.t_with("chat", &key, &[("name", &change.name)])),
                    )
                    .children(
                        change
                            .notices
                            .iter()
                            .map(|notice| div().text_color(quiet).child(bounded(notice, cx))),
                    )
                    .children(
                        (!change.text.is_empty()).then(|| paragraph(bounded(&change.text, cx), cx)),
                    )
            }))
            .into_any_element(),
    );
    parts
}

impl ToolChanges<'_> {
    fn head(&self, cx: &App) -> Head {
        let (added, removed) = (self.added.len(), self.removed.len());
        let t = |key: &str, args: &[(&str, &str)]| cx.t_with("chat", key, args);
        let (title, details) = match (self.added.as_slice(), self.removed.as_slice()) {
            ([name], []) => (t("message.toolAdded", &[("name", name)]), Vec::new()),
            ([], [name]) => (t("message.toolRemoved", &[("name", name)]), Vec::new()),
            _ => {
                let (added, removed) = (added.to_string(), removed.to_string());
                let detail = if self.removed.is_empty() {
                    t("message.toolsAddedCount", &[("count", &added)])
                } else if self.added.is_empty() {
                    t("message.toolsRemovedCount", &[("count", &removed)])
                } else {
                    t(
                        "message.toolsChanged",
                        &[("added", &added), ("removed", &removed)],
                    )
                };
                (cx.t("chat", "message.toolsUpdated"), vec![detail])
            }
        };
        Head {
            title,
            glyph: "browse-outline",
            expandable: !details.is_empty(),
            details,
        }
    }

    fn body(&self, cx: &App) -> Vec<AnyElement> {
        [
            ("message.toolsAdded", &self.added),
            ("message.toolsRemoved", &self.removed),
        ]
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(key, names)| {
            div()
                .child(cx.t_with("chat", key, &[("names", &names.join(", "))]))
                .into_any_element()
        })
        .collect()
    }
}

/// A non-empty string field.
fn text_of<'a>(record: &'a Value, field: &str) -> Option<&'a str> {
    record[field].as_str().filter(|text| !text.is_empty())
}

/// The distinct `field` strings of a list, comma separated.
fn joined(list: &Value, field: &str) -> Option<String> {
    let mut names: Vec<&str> = Vec::new();
    for entry in list.as_array()? {
        if let Some(name) = text_of(entry, field)
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    (!names.is_empty()).then(|| names.join(", "))
}

fn bounded(text: &str, cx: &App) -> String {
    let total = text.encode_utf16().count();
    if total <= MAX_CHARS {
        return text.to_owned();
    }
    let kept: String = text.chars().take(MAX_CHARS).collect();
    let note = cx.t_with("chat", "json.truncated", &[("total", &total.to_string())]);
    format!("{kept}\n{note}")
}

fn paragraph(text: String, cx: &App) -> AnyElement {
    div()
        .min_w_0()
        .text_color(cx.theme().palette.alias_label_secondary)
        .child(text)
        .into_any_element()
}

fn caption(text: SharedString, cx: &App) -> AnyElement {
    div()
        .mb(px(6.0))
        .text_color(cx.theme().palette.alias_label_caption)
        .child(text)
        .into_any_element()
}

fn unknown_block(block: &Value, cx: &App) -> AnyElement {
    let json = serde_json::to_string_pretty(block).unwrap_or_default();
    div()
        .flex()
        .flex_col()
        .child(cx.t("chat", "message.unknownBlock"))
        .child(paragraph(bounded(&json, cx), cx))
        .into_any_element()
}

/// Every source field but its kind, as key and value columns.
fn fields(source: &Value, cx: &App) -> Option<AnyElement> {
    let p = cx.theme().palette;
    let rows: Vec<Div> = source
        .as_object()?
        .iter()
        .filter(|(key, _)| *key != "kind")
        .map(|(key, value)| {
            let value = match value {
                Value::String(text) => bounded(text, cx),
                other => bounded(&other.to_string(), cx),
            };
            div()
                .flex()
                .gap(px(8.0))
                .min_w_0()
                .child(
                    div()
                        .flex_none()
                        .min_w(px(96.0))
                        .text_color(p.alias_label_caption)
                        .child(key.clone()),
                )
                .child(div().flex_1().min_w_0().child(value))
        })
        .collect();
    (!rows.is_empty()).then(|| {
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .mt(px(8.0))
            .pt(px(8.0))
            .border_t(hairline())
            .border_color(p.alias_border_l2)
            .children(rows)
            .into_any_element()
    })
}

/// Reconciled instruction files and what happened to each.
fn instructions(source: &Value, cx: &App) -> Option<Vec<AnyElement>> {
    let p = cx.theme().palette;
    let baseline = source["baseline"] == true;
    let mut seen: Vec<&str> = Vec::new();
    let mut files = Vec::new();
    for change in source["changes"].as_array()? {
        let path = text_of(change, "path")?;
        let action = match change["action"].as_str()? {
            "remove" => "removed",
            "set" | "replace" if baseline => "loaded",
            "set" => "added",
            "replace" => "updated",
            _ => return None,
        };
        if seen.contains(&path) {
            continue;
        }
        seen.push(path);
        files.push(
            div()
                .flex()
                .items_baseline()
                .gap(px(6.0))
                .flex_none()
                .max_w_full()
                .child(
                    dsh_ui_prelude::components::truncated(path.to_owned())
                        .text_color(p.alias_label_secondary),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(p.alias_label_caption)
                        .child(cx.t("chat", &format!("message.context.instructions.{action}"))),
                ),
        );
    }
    (!files.is_empty()).then(|| {
        let files = div()
            .flex()
            .flex_wrap()
            .gap_x(px(12.0))
            .gap_y(px(4.0))
            .mb(px(8.0))
            .children(files);
        vec![files.into_any_element()]
    })
}

fn catalog(source: &Value, cx: &App) -> Option<Vec<AnyElement>> {
    let p = cx.theme().palette;
    let entries = source["entries"]
        .as_array()?
        .iter()
        .map(|entry| Some((text_of(entry, "name")?, entry["description"].as_str()?)))
        .collect::<Option<Vec<_>>>()?;
    let mut parts = Vec::new();
    if source["update"] == true {
        parts.push(caption(
            cx.t("chat", "message.context.catalog.replaced"),
            cx,
        ));
    }
    parts.push(
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(entries.iter().take(MAX_ENTRIES).map(|(name, description)| {
                div()
                    .flex()
                    .gap(px(8.0))
                    .min_w_0()
                    .child(
                        div()
                            .flex_none()
                            .text_color(p.alias_label_secondary)
                            .child(name.to_string()),
                    )
                    .child(truncated(description.replace('\n', " ")).flex_1())
            }))
            .into_any_element(),
    );
    if entries.len() > MAX_ENTRIES {
        let count = (entries.len() - MAX_ENTRIES).to_string();
        let more = cx.t_with("chat", "message.context.catalog.more", &[("count", &count)]);
        parts.push(caption(more, cx));
    }
    Some(parts)
}

fn snapshot(source: &Value, cx: &App) -> Option<Vec<AnyElement>> {
    let p = cx.theme().palette;
    let sections = source["sections"]
        .as_array()?
        .iter()
        .map(|section| Some((text_of(section, "name")?, section["text"].as_str()?)))
        .collect::<Option<Vec<_>>>()?;
    if sections.is_empty() {
        return None;
    }
    Some(vec![
        caption(cx.t("chat", "message.context.snapshot.supersedes"), cx),
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(sections.into_iter().map(|(name, text)| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_color(p.alias_label_caption)
                            .child(name.to_owned()),
                    )
                    .child(paragraph(bounded(text, cx), cx))
            }))
            .into_any_element(),
    ])
}

/// Recalled sessions and how much of each was kept.
fn recalls(source: &Value, cx: &App) -> Option<Vec<AnyElement>> {
    let p = cx.theme().palette;
    let mut rows = Vec::new();
    for reference in source["references"].as_array()? {
        let label = text_of(reference, "label")?;
        let retained = reference["retainedMessages"].as_u64()?.to_string();
        let omitted = reference["omittedMessages"].as_u64()?.to_string();
        let cut = reference["truncated"].as_bool()?;
        let counts = cx.t_with(
            "chat",
            "message.context.recall.counts",
            &[("retained", &retained), ("omitted", &omitted)],
        );
        let cut = cut.then(|| cx.t("chat", "message.context.recall.truncated"));
        rows.push(
            div()
                .flex()
                .gap(px(8.0))
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .text_color(p.alias_label_secondary)
                        .child(label.to_owned()),
                )
                .children([Some(counts), cut].into_iter().flatten().map(|text| {
                    div()
                        .flex_none()
                        .text_color(p.alias_label_caption)
                        .child(text)
                })),
        );
    }
    (!rows.is_empty()).then(|| {
        let rows = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .mb(px(8.0))
            .children(rows);
        vec![rows.into_any_element()]
    })
}
