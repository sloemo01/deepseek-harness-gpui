//! Per-turn process activity from raw Session events: the oracle
//! `StepProcess` rows (context injection, Think, Bash, Read, Edit, …) and the
//! completed-turn summary ("Ran commands, read files, edited files").
//!
//! Tool classification and summary keys mirror the oracle `tool-call-model`
//! (`TOOL_VARIANTS` and `deriveSummary`), as ported in the Leptos client.

use std::{
    collections::{BTreeMap, HashMap},
    ops::{Deref, DerefMut},
    rc::Rc,
    sync::Arc,
};

pub(super) use dsh_client_ui_core::chat::model::TurnTokenUsage as TurnUsage;
use dsh_client_ui_core::chat::turn_usage::{derive_turn_token_usage, last_stream_usage};
use dsh_client_ui_core::conversation::{ConversationAssembler, ConversationNode, Event};
use dsh_client_ui_tool::units::u127a::{TodoItem, ToolArgs};
use dsh_ui_prelude::markdown;
use gpui::SharedString;
use serde_json::Value;

use super::context_row::Injected;
use super::message_images::{Attached, from_blocks, with_original};
use dsh_client_ui_conversation::units::u121b::assembly::{
    SystemPromptState, inspect_system_prompt,
};
use dsh_client_ui_core::interaction::{QuestionReplyPairs, question_reply_pairs};
#[cfg(test)]
use dsh_client_ui_core::interaction::question_reply_values;
use super::tool_call::{Settled, ToolCall};

const MAX_SUMMARY_CHARS: usize = 240;

/// The oracle `dsh-client-ui-chat` activity kinds; `Context` is the separate
/// context-injection row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum StepKind {
    Context,
    Thinking,
    Read,
    ReadImage,
    Write,
    Search,
    Edit,
    Commands,
    Code,
    WebSearch,
    WebFetch,
    Subagents,
    Plan,
    Questions,
    Computer,
    Tools,
    /// Lifecycle rows from log events: compaction, retries, jobs, turn failures.
    Notice,
    /// An update to the system prompt inside the history.
    SystemPrompt,
}

impl StepKind {
    /// Oracle `activity(name)`.
    pub(super) fn of_tool(name: &str) -> Self {
        match name {
            "read" => Self::Read,
            "read_image" => Self::ReadImage,
            "grep" | "glob" => Self::Search,
            _ if name.ends_with("_inspect") => Self::Search,
            "write" => Self::Write,
            "edit" | "apply_patch" => Self::Edit,
            "bash" | "pwsh" | "exec_command" | "write_stdin" => Self::Commands,
            _ if name.starts_with("terminal_") => Self::Commands,
            "run_code" | "cua_run_code" => Self::Code,
            "web_search" => Self::WebSearch,
            "web_fetch" => Self::WebFetch,
            "subagent" => Self::Subagents,
            _ if name.starts_with("subagent_") => Self::Subagents,
            "todo_write" | "create_goal" | "update_goal" | "get_goal" => Self::Plan,
            "ask_user_question" | "request_user_input" => Self::Questions,
            _ if super::computer_use::owns(name) => Self::Computer,
            _ => Self::Tools,
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Self::Context => "context",
            Self::Thinking => "thinking",
            Self::Read => "read",
            Self::ReadImage => "readImage",
            Self::Write => "write",
            Self::Search => "search",
            Self::Edit => "edit",
            Self::Commands => "commands",
            Self::Code => "code",
            Self::WebSearch => "webSearch",
            Self::WebFetch => "webFetch",
            Self::Subagents => "subagents",
            Self::Plan => "plan",
            Self::Questions => "questions",
            Self::Computer | Self::Tools => "tools",
            Self::Notice | Self::SystemPrompt => "context",
        }
    }

    /// Title of a group whose latest running work is this activity.
    pub(super) fn live_label_key(self, preparing: bool) -> String {
        let slug = match self {
            Self::Context | Self::Notice | Self::SystemPrompt => "thinking",
            kind => kind.slug(),
        };
        if preparing {
            format!("message.stepProcess.prepare.{slug}")
        } else {
            format!("message.stepProcess.{slug}")
        }
    }

    pub(super) fn done_label_key(self) -> String {
        format!("message.stepProcess.done.{}", self.slug())
    }

    /// Native catalog glyph, as `ui-chat` `process_activity_icon`.
    pub(super) fn glyph(self) -> &'static str {
        match self {
            Self::Context => "context-injection-outline",
            Self::Thinking => "think-outline",
            Self::Read | Self::ReadImage | Self::WebFetch | Self::SystemPrompt => {
                "browse-outline"
            }
            Self::Search => "search-outline",
            Self::Write | Self::Edit => "edit-outline",
            Self::Commands => "api-outline",
            Self::Code => "code-outline",
            Self::WebSearch => "globe-outline",
            Self::Subagents => "agent-preset-outline",
            Self::Plan => "plan-outline",
            Self::Questions => "question-outline",
            Self::Computer => super::computer_use::GLYPH,
            Self::Tools => "sparkle",
            Self::Notice => "refresh-outline",
        }
    }
}

/// Locale `(namespace, key)` of a step's row title: Think or a lifecycle row;
/// tool and context rows title themselves.
pub(super) fn row_title(step: &Step) -> Option<(&'static str, &'static str)> {
    match step.kind {
        StepKind::Thinking => Some(("chat", "message.think")),
        StepKind::Notice => step.notice.as_ref().map(Notice::title),
        _ => None,
    }
}

/// Lifecycle row from a log event; copy and glyph resolve at render time.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Notice {
    CompactionRunning,
    Compacted {
        items: Option<u64>,
        tokens: u64,
    },
    CompactionFailed(String),
    /// `llm/retry`: the scheduled delay counts down from the first sight of the event.
    Retry {
        id: String,
        retry: u64,
        /// `None` for unlimited retry modes (`∞`).
        max: Option<u64>,
        delay_ms: f64,
        message: String,
        code: String,
        deadline_ms: i64,
        started: bool,
        cancelled: bool,
        /// The retried request is still running.
        in_flight: bool,
        /// The turn ended with an error in the step this retry ran in.
        failed: bool,
        turn: u64,
        step: u64,
    },
}

impl Notice {
    /// Locale `(namespace, key)` of the row title.
    pub(super) fn title(&self) -> (&'static str, &'static str) {
        match self {
            Self::CompactionRunning | Self::CompactionFailed(_) => {
                ("chat", "message.compaction.commandTitle")
            }
            Self::Compacted { .. } => ("chat", "message.compaction"),
            Self::Retry { .. } => ("chat", "message.retry.active"),
        }
    }

    /// Native glyph: warning for failures, the context glyph the compaction
    /// marker uses, and the command-status glyph for the other lifecycle rows.
    pub(super) fn glyph(&self) -> &'static str {
        match self {
            Self::CompactionFailed(_) => "warning-outline",
            _ => "api-outline",
        }
    }

    /// Whether the summary reads as an error.
    pub(super) fn is_error(&self) -> bool {
        matches!(self, Self::CompactionFailed(_))
    }
}

/// Compose activity labels as the oracle step title: one label, "{first} and
/// {second}", a comma list, or "{title}, etc." beyond three. Later labels
/// start lowercase.
pub(super) fn compose_labels(
    labels: &[String],
    t: impl Fn(&str, &[(&str, &str)]) -> String,
) -> String {
    let lower = |text: &str| {
        let mut chars = text.chars();
        chars.next().map_or_else(String::new, |first| {
            first.to_lowercase().chain(chars).collect()
        })
    };
    match labels {
        [] => String::new(),
        [one] => one.clone(),
        [first, second] => {
            let prefix = t("message.stepProcess.sharedPrefix", &[]);
            let second = if !prefix.is_empty() && first.starts_with(&prefix) {
                second.strip_prefix(prefix.as_str()).unwrap_or(second)
            } else {
                second
            };
            t(
                "message.stepProcess.joinTwo",
                &[("first", first), ("second", &lower(second))],
            )
        }
        _ => {
            let comma = t("message.stepProcess.comma", &[]);
            let shown = labels.len().min(3);
            let mut title = labels[0].clone();
            for label in &labels[1..shown] {
                title.push_str(&comma);
                title.push_str(&lower(label));
            }
            if labels.len() > shown {
                t("message.stepProcess.more", &[("title", &title)])
            } else {
                title
            }
        }
    }
}

/// The folded step and its displayed rows share the same content until one changes.
#[derive(Clone, Debug)]
pub(super) struct Step(Rc<StepContent>);

impl Deref for Step {
    type Target = StepContent;

    fn deref(&self) -> &StepContent {
        &self.0
    }
}

impl DerefMut for Step {
    fn deref_mut(&mut self) -> &mut StepContent {
        Rc::make_mut(&mut self.0)
    }
}

impl PartialEq for Step {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct StepContent {
    pub(super) kind: StepKind,
    /// Tool name for generic tools, used as the title.
    pub(super) tool: Option<SharedString>,
    pub(super) summary: SharedString,
    pub(super) error: bool,
    pub(super) awaiting_result: bool,
    /// The model is still writing this call's arguments.
    pub(super) preparing: bool,
    /// Reasoning that is still streaming.
    pub(super) streaming: bool,
    /// One-line task a running group's title shows for this call.
    pub(super) live_detail: SharedString,
    call_id: Option<String>,
    /// File a write or edit call produced, as the model spelled it.
    produced: Option<SharedString>,
    /// Session event sequence and block rank (reasoning < text < tool call)
    /// that order this step against interim replies.
    pub(super) seq: i64,
    pub(super) rank: u8,
    /// Lifecycle notice payload; its title, summary and glyph come from the
    /// locale dictionaries at render time.
    pub(super) notice: Option<Notice>,
    /// Call id of the tool call that dispatched this one (PTC sub-calls).
    pub(super) parent: Option<String>,
    /// Full reasoning text.
    pub(super) detail: Option<SharedString>,
    /// The call and, once it arrives, its result.
    pub(super) call: Option<ToolCall>,
    /// Only canonical attachment blocks from completed image calls, never request paths.
    pub(super) generated: Rc<[Attached]>,
    /// The logged message of a Context step.
    pub(super) context: Option<Injected>,
}

fn original_image(data: &Value) -> Option<Rc<Value>> {
    let meta = data.get("meta")?;
    (meta["kind"] == "codex-subscription-image" && meta["schemaVersion"] == 1)
        .then(|| Rc::new(meta["original"].clone()))
}

/// `data` is the logged event, which carries the record of the original.
pub(super) fn generated_images(name: &str, message: &Value, data: &Value, failed: bool) -> Rc<[Attached]> {
    // A sketch is an output once it is finished; its previews are not
    // (image-conversation-node.js:7).
    let drawn = name == "codex_sketch" && data["meta"]["kind"] == "codex-subscription-sketch-finish";
    if failed || !(name == "codex_image_generate" || drawn) {
        return Rc::default();
    }
    let blocks = message["content"].as_array().into_iter().flatten();
    with_original(
        from_blocks(blocks.filter(|block| block["type"] == "image")),
        original_image(data),
    )
}

#[test]
fn preview_only_uses_completed_image_results() {
    let message = serde_json::json!({"content":[{"type":"image","attachment":{"attachmentId":"fixture"}}]});
    assert_eq!(generated_images("codex_image_generate", &message, &message, false).len(), 1);
    assert!(generated_images("codex_image_generate", &message, &message, true).is_empty());
    assert!(generated_images("other", &message, &message, false).is_empty());
    let sketch = |kind| serde_json::json!({"meta":{"kind":kind}});
    let shown = |kind| generated_images("codex_sketch", &message, &sketch(kind), false).len();
    assert_eq!(shown("codex-subscription-sketch-finish"), 1);
    assert_eq!(shown("codex-subscription-sketch"), 0);
}

impl StepContent {
    fn new(kind: StepKind) -> Self {
        Self {
            kind,
            tool: None,
            summary: SharedString::default(),
            error: false,
            awaiting_result: false,
            preparing: false,
            streaming: false,
            live_detail: SharedString::default(),
            call_id: None,
            produced: None,
            seq: 0,
            rank: 0,
            notice: None,
            parent: None,
            detail: None,
            generated: Rc::default(),
            call: None,
            context: None,
        }
    }

    fn shared(self) -> Step {
        Step(Rc::new(self))
    }
}

impl Step {
    pub(super) fn new(kind: StepKind) -> Self {
        StepContent::new(kind).shared()
    }

    pub(super) fn live_reasoning(text: &str) -> Option<Self> {
        let text = if let Some(signature) = text.strip_prefix("<signature>") {
            signature
                .split_once("</signature>")?
                .1
                .trim_start_matches(['\r', '\n'])
        } else if "<signature>".starts_with(text) {
            return None;
        } else {
            text
        };
        if text.trim().is_empty() {
            return None;
        }
        Some(StepContent {
            summary: markdown::newest_line(text).into(),
            streaming: true,
            detail: Some(text.to_owned().into()),
            ..StepContent::new(StepKind::Thinking)
        }.shared())
    }

    /// Reasoning of an unfinished message that a later block already follows.
    pub(super) fn written(mut self, preview: bool) -> Self {
        self.streaming = false;
        self.summary = match &self.detail {
            Some(text) if preview => clip(&markdown::first_line(text)),
            _ => SharedString::default(),
        };
        self
    }

    /// A call whose arguments are still streaming.
    fn preparing(name: &str, arguments: &str, cwd: Option<&str>) -> Self {
        let args = ToolArgs::streaming(arguments);
        StepContent {
            live_detail: preparing_detail(name, &args),
            tool: Some(name.to_owned().into()),
            awaiting_result: true,
            preparing: true,
            rank: 2,
            call: Some(ToolCall::preparing(name, args, cwd)),
            ..StepContent::new(StepKind::of_tool(name))
        }.shared()
    }

    /// Last non-empty paragraph of streaming reasoning, for a group's title.
    fn reasoning_detail(&self) -> SharedString {
        let Some(text) = self.detail.as_ref().filter(|_| self.streaming) else {
            return SharedString::default();
        };
        one_line(&markdown::newest_passage(text))
    }
}

/// Live title of a process group: its latest running call, or thinking.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct LiveTitle {
    pub(super) kind: StepKind,
    pub(super) preparing: bool,
    pub(super) detail: SharedString,
    /// Ranked finished work while the model thinks about its next step.
    pub(super) done: Vec<StepKind>,
}

pub(super) fn live_title(steps: &[&Step]) -> LiveTitle {
    match steps.iter().rev().find(|step| step.awaiting_result) {
        Some(step) => LiveTitle {
            kind: step.kind,
            preparing: step.preparing,
            detail: step.live_detail.clone(),
            done: Vec::new(),
        },
        None => LiveTitle {
            done: group_kinds(steps),
            kind: StepKind::Thinking,
            preparing: false,
            detail: steps
                .iter()
                .rev()
                .map(|step| step.reasoning_detail())
                .find(|detail| !detail.is_empty())
                .unwrap_or_default(),
        },
    }
}

const LIVE_DETAIL_CHARS: usize = 160;

/// Collapse whitespace and cap at [`LIVE_DETAIL_CHARS`].
fn one_line(text: &str) -> SharedString {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= LIVE_DETAIL_CHARS {
        return text.into();
    }
    let cut: String = text.chars().take(LIVE_DETAIL_CHARS - 1).collect();
    format!("{}…", cut.trim_end()).into()
}

/// Oracle `liveToolDetail`: the first detail argument with text, or the tool's name.
fn live_tool_detail(name: &str, args: Option<&Value>) -> SharedString {
    if super::computer_use::owns(name) {
        let args = args.and_then(Value::as_object);
        return one_line(&super::computer_use::summary(name, args, None, None));
    }
    DETAIL_KEYS
        .iter()
        .find_map(|key| detail_text(key, args?.get(*key)?))
        .unwrap_or_else(|| one_line(name))
}

const DETAIL_KEYS: [&str; 22] = [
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

fn detail_text(key: &str, value: &Value) -> Option<SharedString> {
    let text = match value {
        Value::String(text) => one_line(text),
        Value::Array(items) if key == "questions" => items
            .iter()
            .filter_map(|item| item.get("question")?.as_str())
            .map(one_line)
            .find(|text| !text.is_empty())?,
        Value::Array(items) => {
            let items: Option<Vec<&str>> = items.iter().map(Value::as_str).collect();
            one_line(&items?.join(", "))
        }
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

/// [`live_tool_detail`] while the arguments stream: the tool's name stands in
/// only once no further argument can arrive.
fn preparing_detail(name: &str, args: &ToolArgs) -> SharedString {
    if super::computer_use::owns(name) {
        return SharedString::default();
    }
    let present = args.keys();
    DETAIL_KEYS
        .iter()
        .filter(|key| present.iter().any(|name| name == *key))
        .find_map(|key| {
            let value = args.text(key).map(Value::String).or_else(|| args.value(key))?;
            detail_text(key, &value)
        })
        .unwrap_or_else(|| {
            if args.closed() {
                one_line(name)
            } else {
                SharedString::default()
            }
        })
}

#[test]
fn live_titles_follow_the_latest_running_call() {
    let thinking = Step::live_reasoning("First part\n\n**Now** edit\nthe file").unwrap();
    let title = live_title(&[&thinking]);
    assert_eq!(title.kind, StepKind::Thinking);
    assert_eq!(title.detail.as_ref(), "Now edit the file");
    let call = Step::preparing("bash", "{\"command\":\"ls", None);
    let title = live_title(&[&thinking, &call]);
    assert_eq!((title.kind, title.preparing), (StepKind::Commands, true));
    let args = serde_json::json!({ "command": "ls\n -la", "description": "" });
    assert_eq!(live_tool_detail("bash", Some(&args)).as_ref(), "ls -la");
    assert_eq!(live_tool_detail("list_agents", None).as_ref(), "list_agents");
}

#[test]
fn live_reasoning_previews_only_complete_first_lines() {
    let partial = Step::live_reasoning("First line without newline").unwrap();
    assert!(partial.summary.is_empty());
    let streaming = Step::live_reasoning("First\n\n**Second**\nMore\n\nPartial").unwrap();
    assert_eq!(streaming.kind, StepKind::Thinking);
    assert_eq!(streaming.summary.as_ref(), "Second");
    let long_line = "long reasoning ".repeat(30);
    let written = streaming.written(true);
    assert!(!written.streaming);
    assert_eq!(written.summary.as_ref(), "First");
    assert!(written.written(false).summary.is_empty());
    let streaming = Step::live_reasoning(&format!("{long_line}\nMore")).unwrap();
    assert_eq!(streaming.summary.as_ref(), long_line.trim_end());
    assert!(Step::live_reasoning("<signature>unclosed").is_none());
}

/// Path relative to the workspace root, or the path unchanged outside it.
fn relativize(path: &str, cwd: Option<&str>) -> String {
    cwd.map(|cwd| cwd.trim_end_matches('/'))
        .and_then(|cwd| path.strip_prefix(cwd))
        .and_then(|rest| rest.strip_prefix('/'))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(path)
        .to_owned()
}

/// One file listed by a turn's `workspace/changes` summary.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct ChangedFile {
    pub(super) display: SharedString,
    pub(super) path: SharedString,
    pub(super) added: u64,
    pub(super) deleted: u64,
    /// `deliverables` text shown instead of line counts.
    pub(super) uncounted: Option<&'static str>,
}

/// Terminal state of a turn that did not complete normally.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum TurnOutcome {
    Error {
        code: Option<String>,
        message: String,
    },
    MaxTokens,
    Stopped,
}

/// File a successful `present` call declared for the turn.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct PresentedFile {
    /// Declaring event sequence and the file's index in that event.
    pub(super) seq: i64,
    pub(super) index: usize,
    pub(super) path: SharedString,
    pub(super) description: Option<SharedString>,
}

/// Locale-owned labels shared by visible triggers and old navigation previews.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TriggerCaption {
    Retry, Request, Goal, Agent, Team, Job, Subagent, SubagentCompleted,
    SubagentAborted, SubagentError, SubagentMaxTokens, SubagentRefusal,
    SubagentUnknown, Github, Webhook, Schedule, Plugin,
}

impl TriggerCaption {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Retry => "message.continuation.requested",
            Self::Request => "message.trigger.request",
            Self::Goal => "message.trigger.goal",
            Self::Agent => "message.trigger.agent",
            Self::Team => "message.trigger.team",
            Self::Job => "message.trigger.job",
            Self::Subagent => "message.trigger.subagent",
            Self::SubagentCompleted => "message.trigger.subagent.completed",
            Self::SubagentAborted => "message.trigger.subagent.aborted",
            Self::SubagentError => "message.trigger.subagent.error",
            Self::SubagentMaxTokens => "message.trigger.subagent.maxTokens",
            Self::SubagentRefusal => "message.trigger.subagent.refusal",
            Self::SubagentUnknown => "message.trigger.subagent.unknown",
            Self::Github => "message.trigger.github",
            Self::Webhook => "message.trigger.webhook",
            Self::Schedule => "message.trigger.schedule",
            Self::Plugin => "message.trigger.plugin",
        }
    }

    fn style(kind: &str, detail: Option<&str>) -> (Self, &'static str, bool) {
        match kind {
            "retry" if detail == Some("empty") => (Self::Retry, "play-outline", true),
            "goal" => (Self::Goal, "goal-outline", false),
            "agent-message" => (Self::Agent, "paper-plane-outline", false),
            "team-message" => (Self::Team, "agent-preset-outline", false),
            "claude-code-continues" if detail == Some("job") => (Self::Job, "queue-outline", false),
            "subagent-settled" | "claude-code-continues" => (
                match detail {
                    None | Some("") => Self::Subagent,
                    Some("completed") => Self::SubagentCompleted,
                    Some("aborted") => Self::SubagentAborted,
                    Some("error") => Self::SubagentError,
                    Some("max-tokens") => Self::SubagentMaxTokens,
                    Some("refusal") => Self::SubagentRefusal,
                    Some(_) => Self::SubagentUnknown,
                },
                "users-outline", false,
            ),
            "webhook" if detail == Some("github") => (Self::Github, "branch-outline", false),
            "webhook" => (Self::Webhook, "globe-outline", false),
            "schedule" => (Self::Schedule, "clock-outline", false),
            "tool-jobs" => (Self::Job, "queue-outline", false),
            "cordis-host-runner" => (Self::Plugin, "cordis-plugin-outline", false),
            _ => (Self::Request, "context-injection-outline", false),
        }
    }

    pub(super) fn outline(source: &Value) -> Option<Self> {
        let kind = source["kind"].as_str().filter(|kind| !kind.is_empty())?;
        Some(Self::style(kind, source["detail"].as_str()).0)
    }
}

/// Source family glyph and title of a turn trigger (`turn-trigger.ts`).
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Trigger {
    pub(super) title: TriggerCaption,
    pub(super) glyph: &'static str,
    /// Retry continuation receipt: one compact line, no body.
    pub(super) compact: bool,
    pub(super) text: SharedString,
    pub(super) time: Option<i64>,
    /// Sequence of the waking message, which also records a context step.
    pub(super) seq: i64,
}

impl Trigger {
    /// Trigger for a waking message source, or `None` for user input and
    /// sources the oracle shows as plain context.
    fn from_message(kind: &str, data: &Value, time: Option<i64>) -> Option<Self> {
        if super::context_row::is_progress_source(Some(kind)) || matches!(kind, "user" | "user-question-reply") {
            return None;
        }
        let text = match data.get("content") {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Array(blocks)) => blocks
                .iter()
                .filter_map(|block| block.get("text").and_then(Value::as_str))
                .collect(),
            _ => String::new(),
        };
        let source = &data["source"];
        let detail = match kind {
            "retry" => text.is_empty().then_some("empty"),
            "claude-code-continues" if matches!(source["work"].as_str(), Some("command" | "workflow")) => Some("job"),
            "subagent-settled" | "claude-code-continues" => source["stopReason"].as_str(),
            "webhook" => source["provider"].as_str(),
            _ => None,
        };
        let (title, glyph, compact) = TriggerCaption::style(kind, detail);
        Some(Self {
            title,
            glyph,
            compact,
            text: text.into(),
            time,
            seq: 0,
        })
    }
}

#[cfg(test)]
mod trigger_tests {
    use super::*;

    #[test]
    fn claude_going_on_names_the_work_that_ended() {
        let title = |work: &str| {
            let source = serde_json::json!({
                "kind": "claude-code-continues", "work": work, "stopReason": "completed"
            });
            let message = serde_json::json!({ "content": "It ended.", "source": source });
            let trigger = Trigger::from_message("claude-code-continues", &message, None);
            trigger.unwrap().title.key()
        };
        assert_eq!(title("command"), "message.trigger.job");
        assert_eq!(title("workflow"), "message.trigger.job");
        assert_eq!(title("agent"), "message.trigger.subagent.completed");
    }
}

fn usage_event(kind: &str, data: &Value) -> Option<(&'static str, Value)> {
    let kind = match kind {
        "turn/start" => "turn/start",
        "turn/end" => "turn/end",
        "step/start" => "step/start",
        "step/end" => "step/end",
        "assistant/attempt" => "assistant/attempt",
        "assistant/message" => "assistant/message",
        "llm/retry" => "llm/retry",
        "llm/retry-started" => "llm/retry-started",
        _ => return None,
    };
    let mut facts = serde_json::json!({ "turn": data["turn"], "step": data["step"] });
    if matches!(kind, "assistant/attempt" | "assistant/message") {
        if let Some(usage) = last_stream_usage(&data["stream"]) {
            facts["stream"] = serde_json::json!([{
                "type": "chunk", "chunk": { "type": "usage", "usage": usage }
            }]);
        }
        if kind == "assistant/message" {
            facts["usage"] = data["usage"].clone();
            facts["message"] = serde_json::json!({ "source": data["message"]["source"] });
        }
    }
    Some((kind, facts))
}

#[test]
fn usage_requires_a_complete_sample_for_every_retry_attempt() {
    for first_total in [None, Some(7)] {
        let mut activity = Activity::default();
        let turn = serde_json::json!({ "turn": 1 });
        let step = serde_json::json!({ "turn": 1, "step": 1 });
        let apply = |activity: &mut Activity, kind, data| {
            activity.apply(&serde_json::json!({ "type": kind, "data": data }));
        };
        apply(&mut activity, "turn/start", turn.clone());
        apply(&mut activity, "step/start", step.clone());
        let mut attempt = step.clone();
        if let Some(total) = first_total {
            attempt["stream"] = serde_json::json!([{
                "type": "chunk",
                "chunk": { "type": "usage", "usage": {
                    "inputTokens": 5, "outputTokens": 2, "totalTokens": total
                }}
            }]);
        }
        apply(&mut activity, "assistant/attempt", attempt);
        apply(&mut activity, "llm/retry", step.clone());
        apply(&mut activity, "llm/retry-started", step.clone());
        let mut message = step.clone();
        message["usage"] = serde_json::json!({
            "inputTokens": 3, "outputTokens": 10, "totalTokens": 13
        });
        apply(&mut activity, "assistant/message", message);
        apply(&mut activity, "step/end", step);
        assert!(activity.usage(1).is_none());
        apply(&mut activity, "turn/end", turn);
        assert_eq!(
            activity.usage(1).map(|usage| usage.total_tokens),
            first_total.map(|total| total + 13),
        );
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct SubmittedPlan {
    pub(super) call_id: SharedString,
    pub(super) title: SharedString,
    pub(super) markdown: SharedString,
}

impl SubmittedPlan {
    fn from_event(kind: &str, data: &Value) -> Option<Self> {
        if data["name"] != "exit_plan_mode" {
            return None;
        }
        let native_args;
        let (call_id, args) = match kind {
            "tool/call" => {
                native_args = serde_json::from_str::<Value>(data["arguments"].as_str()?).ok()?;
                (data["callId"].as_str()?, &native_args)
            }
            "tool/ptc-dispatch-start" | "tool/ptc-dispatch" => {
                (data["subCallId"].as_str()?, &data["arguments"])
            }
            _ => return None,
        };
        let markdown = args["plan"].as_str()?;
        let title = if args["planFilePath"].is_string() {
            // Claude Code writes its plans freely.
            markdown.trim().lines().next()?.trim_start_matches('#').trim()
        } else {
            let heading = markdown.trim().strip_prefix('#')?;
            if !heading.starts_with(char::is_whitespace) {
                return None;
            }
            heading.trim_start().split(['\r', '\n']).next()?
        };
        if call_id.is_empty() {
            return None;
        }
        (!title.is_empty()).then(|| Self {
            call_id: call_id.to_owned().into(),
            title: title.to_owned().into(),
            markdown: markdown.to_owned().into(),
        })
    }
}

#[cfg(test)]
mod submitted_plan_tests {
    use super::{SubmittedPlan, Value};
    use serde_json::json;

    /// DSH's own plans start with a heading, which the call checks. Claude Code
    /// takes any text and names the file it keeps the plan in.
    #[test]
    fn a_plan_of_claude_needs_no_heading() {
        let title = |arguments: Value| {
            let call = json!({
                "name": "exit_plan_mode",
                "callId": "call-1",
                "arguments": arguments.to_string(),
            });
            SubmittedPlan::from_event("tool/call", &call).map(|plan| plan.title.to_string())
        };
        let file = "/home/user/.claude/plans/a.md";
        let own = |plan: &str| title(json!({ "plan": plan, "planFilePath": file }));
        assert_eq!(own("Look first.\nThen tidy up.").as_deref(), Some("Look first."));
        assert_eq!(own("## Tidy up\n\n1. Look").as_deref(), Some("Tidy up"));
        assert_eq!(title(json!({ "plan": "Look first." })), None);
        let heading = json!({ "plan": "# Tidy up\n\n1. Look" });
        assert_eq!(title(heading).as_deref(), Some("Tidy up"));
    }
}

/// Where an answered question batch stands in its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AnswerPlace {
    /// The answer opened the turn.
    Opening,
    /// The answer reached a running turn after its question had timed out.
    Interleaved,
    /// The question's own result.
    Result,
}

/// One submitted batch of answers to `ask_user_question`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Answers {
    pub call_id: String,
    pub seq: i64,
    pub time: Option<i64>,
    pub place: AnswerPlace,
    pub pairs: QuestionReplyPairs,
    /// The recorded payload, for a batch whose pairs are unreadable.
    pub text: SharedString,
}

/// The questions of a call that shows its answers in the chat; a plan review
/// has its own card.
fn asked_questions(args: &Value) -> Option<Value> {
    let questions = args["questions"].as_array().filter(|all| !all.is_empty())?;
    let mut ids = std::collections::HashSet::new();
    questions
        .iter()
        .all(|question| {
            question["question"].is_string()
                && question["id"].as_str().is_some_and(|id| ids.insert(id))
                && question["intent"]["kind"] != "plan-review"
        })
        .then(|| Value::Array(questions.clone()))
}

/// Pair a settled result with its questions. A result that does not answer
/// every question stays an ordinary tool row.
fn result_pairs(questions: &Value, text: &str) -> Option<QuestionReplyPairs> {
    let result: Value = serde_json::from_str(text).ok()?;
    let answers = result["answers"].as_array()?;
    let asked = questions.as_array()?;
    let mut left: std::collections::HashSet<&str> = asked
        .iter()
        .filter_map(|question| question["id"].as_str())
        .collect();
    let complete = result["pending"] != true
        && answers.len() == asked.len()
        && answers.iter().all(|answer| {
            answer["id"].as_str().is_some_and(|id| left.remove(id))
                && answer["selected"]
                    .as_array()
                    .is_some_and(|all| all.iter().all(Value::is_string))
                && answer
                    .get("custom")
                    .is_none_or(|custom| custom.is_string())
        });
    complete.then(|| {
        question_reply_pairs(
            &serde_json::json!({ "questions": questions, "answers": answers }).to_string(),
        )
    })
}

#[cfg(test)]
#[test]
fn answers_pair_with_the_questions_of_their_call() {
    use serde_json::json;

    let questions = json!([{ "id": "a", "question": "Which?" }, { "id": "b", "question": "More?" }]);
    let call = json!({ "turn": 1, "callId": "c", "name": "ask_user_question",
        "arguments": json!({ "questions": questions }).to_string() });
    let result = |text: Value| {
        json!({ "turn": 1, "message": { "source": { "kind": "tool", "callId": "c" },
            "content": [{ "type": "text", "text": text.to_string() }] } })
    };
    let answered = |text: Value| {
        let mut activity = Activity::default();
        for (seq, kind, data) in [
            (1, "turn/start", json!({ "turn": 1 })),
            (2, "tool/call", call.clone()),
            (3, "tool/result", result(text)),
        ] {
            activity.apply(&json!({ "seq": seq, "type": kind, "data": data, "surfaceOp": "append" }));
        }
        activity.answers(1).to_vec()
    };
    let batch = answered(json!({ "answers": [
        { "id": "a", "selected": ["Table"] }, { "id": "b", "selected": [], "custom": " mine " },
    ] }));
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0].place, AnswerPlace::Result);
    assert_eq!(question_reply_values(&batch[0].pairs, "b"), ["mine"]);
    assert!(answered(json!({ "pending": true, "answers": [] })).is_empty());
    assert!(answered(json!({ "answers": [{ "id": "a", "selected": [] }] })).is_empty());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Steering {
    pub turn: u64,
    pub after_process: bool,
    pub batch_start: bool,
}

#[cfg(test)]
#[test]
fn every_call_of_a_long_session_keeps_its_row() {
    use serde_json::json;

    let mut activity = Activity::default();
    let mut seq = 0;
    let mut apply = |kind: &str, data: Value| {
        seq += 1;
        activity.apply(&json!({"seq": seq, "type": kind, "data": data, "surfaceOp": "append"}));
    };
    for (turn, calls) in (1..=100).map(|turn| (turn, if turn == 100 { 2000 } else { 1 })) {
        apply("turn/start", json!({"turn": turn}));
        for call in 0..calls {
            let id = format!("{turn}-{call}");
            apply("assistant/message", json!({"message": {"content": [
                {"type": "tool-call", "id": id, "name": "read", "arguments": "{}"}
            ]}}));
            apply("tool/result", json!({"message": {"source": {"kind": "tool", "callId": id}, "content": []}}));
        }
        apply("turn/end", json!({"turn": turn, "reason": {"kind": "completed"}}));
    }
    assert_eq!(activity.steps(1).len(), 1);
    assert_eq!(activity.steps(100).len(), 2000);
    assert!(activity.steps(100).iter().all(|step| !step.awaiting_result));
}

#[cfg(test)]
#[test]
fn a_running_turn_tells_when_it_is_a_second_older() {
    use serde_json::json;

    let mut activity = Activity::default();
    assert_eq!(activity.to_next_second(5_000).as_millis(), 1_000);
    activity.apply(&json!({"seq": 1, "time": 10_250, "type": "turn/start", "data": {"turn": 1}}));
    assert_eq!(activity.to_next_second(10_250).as_millis(), 1_000);
    assert_eq!(activity.to_next_second(12_900).as_millis(), 350);
    // The Host's clock can be ahead.
    assert_eq!(activity.to_next_second(10_000).as_millis(), 250);
}

#[cfg(test)]
#[test]
fn a_prompt_update_adds_one_row_and_the_first_prompt_none() {
    use serde_json::json;

    let mut activity = Activity::default();
    let system = |seq: u64, text: &str| {
        json!({"seq": seq, "type": "system/message", "surfaceOp": "append", "data": {
            "turn": 1, "step": seq, "message": {"content": [{"type": "text", "text": text}],
                "source": {"kind": "system-prompt", "sections": [
                    {"name": "tools:sdk", "state": "active", "order": 5000, "contentIndex": 0}]}}}})
    };
    activity.apply(&json!({"seq": 0, "type": "turn/start", "data": {"turn": 1}}));
    activity.apply(&system(1, "old"));
    assert!(activity.steps(1).is_empty());
    activity.apply(&system(2, "new"));
    assert_eq!(activity.steps(1).len(), 1);
    assert!(activity.steps(1)[0].kind == StepKind::SystemPrompt);
}

#[cfg(test)]
#[test]
fn a_retry_stays_in_flight_until_its_step_closes() {
    use serde_json::json;

    let run = |tail: &[(&str, Value)]| {
        let mut activity = Activity::default();
        let mut events = vec![
            ("turn/start", json!({"turn": 1})),
            ("step/start", json!({"turn": 1, "step": 2})),
            ("llm/retry", json!({"turn": 1, "step": 2, "retryId": "r", "retry": 1, "delayMs": 500,
                "mode": "normal", "maxRetries": 3, "failure": {"code": "NETWORK", "message": "x"}})),
            ("llm/retry-started", json!({"turn": 1, "step": 2, "retryId": "r", "retry": 1})),
        ];
        events.extend_from_slice(tail);
        for (seq, (kind, data)) in events.into_iter().enumerate() {
            activity.apply(&json!({"seq": seq, "type": kind, "data": data}));
        }
        let state = activity.steps(1).iter().find_map(|step| match &step.notice {
            Some(Notice::Retry { in_flight, failed, cancelled, .. }) => {
                Some((*in_flight, *failed, *cancelled))
            }
            _ => None,
        });
        state.unwrap()
    };
    let closed = ("step/end", json!({"turn": 1, "step": 2}));
    let error = ("turn/end", json!({"turn": 1, "reason": {"kind": "error", "error": {}}}));
    assert_eq!(run(&[]), (true, false, false));
    assert_eq!(run(&[closed.clone()]), (false, false, false));
    assert_eq!(run(&[closed.clone(), error.clone()]), (false, true, false));
    // A later step failed, so this retry did not.
    let later = ("step/start", json!({"turn": 1, "step": 3}));
    assert_eq!(run(&[closed, later, error]), (false, false, false));
}

#[cfg(test)]
#[test]
fn a_compaction_has_one_row_that_says_how_it_ended() {
    use serde_json::json;

    let row = |tail: &[(&str, Value)]| {
        let mut activity = Activity::default();
        let mut events = vec![
            ("turn/start", json!({"turn": 1})),
            ("step/start", json!({"turn": 1, "step": 1})),
            ("compaction/start", json!({"compactionId": "c", "turn": 1})),
        ];
        events.extend_from_slice(tail);
        for (seq, (kind, data)) in events.into_iter().enumerate() {
            activity.apply(&json!({"seq": seq, "type": kind, "data": data}));
        }
        let steps = activity.steps(1).iter();
        let mut rows = steps.filter_map(|step| Some((step.notice.clone()?, step.error)));
        let row = rows.next().unwrap();
        assert!(rows.next().is_none());
        row
    };
    let end = ("compaction/end", json!({"compactionId": "c", "turn": 1}));
    let summary = json!({"compactionId": "c", "turn": 1, "shadowedTokenCount": 9, "shadowedSeqs": [1, 2]});
    let failed = json!({"compactionId": "c", "turn": 1, "error": "no room"});
    assert!(matches!(row(&[]), (Notice::CompactionRunning, false)));
    assert!(matches!(row(&[end.clone()]), (Notice::Compacted { items: None, .. }, false)));
    assert!(matches!(
        row(&[("compaction/summary", summary), end]),
        (Notice::Compacted { items: Some(2), tokens: 9 }, false)
    ));
    let (notice, error) = row(&[("compaction/end", failed)]);
    assert!(error && matches!(notice, Notice::CompactionFailed(text) if text == "no room"));
}

#[cfg(test)]
#[test]
fn both_program_tools_count_as_code() {
    assert_eq!(StepKind::of_tool("run_code"), StepKind::Code);
    assert_eq!(StepKind::of_tool("cua_run_code"), StepKind::Code);
}

/// The status under the conversation counts from the last message a person sent.
#[cfg(test)]
#[test]
fn a_message_sent_into_a_running_turn_starts_the_wait_over() {
    use serde_json::json;

    let mut activity = Activity::default();
    let mut apply = |time: i64, kind, data| {
        activity.apply(&json!({"seq": time, "time": time, "type": kind, "data": data, "surfaceOp": "append"}));
        (activity.asked_at(1), activity.to_next_second(64_300).as_millis())
    };
    let into = |target: &str, id: &str, source: &str| {
        json!({"target": target, "start": 0, "inserted": [{"id": id, "source": {"kind": source}, "content": []}]})
    };
    assert_eq!(apply(1_000, "turn/start", json!({"turn": 1})), (Some(1_000), 700));
    let queued = apply(20_000, "agent/inbox/spliced", into("next-turn", "later", "user"));
    assert_eq!(queued.0, Some(1_000), "a queued message waits for the next turn");
    let notice = apply(30_000, "agent/inbox/spliced", into("next-step", "job", "job"));
    assert_eq!(notice.0, Some(1_000), "nobody sent this one");
    let steered = apply(62_500, "agent/inbox/spliced", into("next-step", "now", "user"));
    assert_eq!(steered, (Some(62_500), 200));
    let taken = json!({"target": "next-step", "start": 0, "removedCount": 2, "inserted": []});
    assert_eq!(apply(70_000, "agent/inbox/spliced", taken).0, Some(62_500));
    let logged = json!({"id": "now", "source": {"kind": "user"}, "content": []});
    assert_eq!(apply(70_001, "user/message", logged).0, Some(62_500), "read later, but sent before");

    apply(90_000, "turn/end", json!({"turn": 1, "reason": {"kind": "completed"}}));
    assert_eq!(activity.duration(1), Some(89_000), "the turn's own time stays whole");
    activity.apply(&json!({"seq": 9, "time": 95_000, "type": "turn/start", "data": {"turn": 2}}));
    assert_eq!(activity.asked_at(2), Some(95_000));
}

#[cfg(test)]
#[test]
fn next_step_claim_marks_only_its_first_human_after_process() {
    use serde_json::json;

    let mut activity = Activity::default();
    let message = |id: &str| {
        json!({"id": id, "source": {"kind": "user"}, "content": [{"type": "text", "text": id}]})
    };
    let mut apply = |seq, kind, data| {
        activity.apply(&json!({"seq": seq, "type": kind, "data": data, "surfaceOp": "append"}));
    };
    apply(1, "turn/start", json!({"turn": 1}));
    apply(2, "user/message", message("opening"));
    apply(3, "tool/result", json!({"turn": 1, "step": 1}));
    apply(
        4,
        "agent/inbox/spliced",
        json!({
            "target": "next-step", "start": 0,
            "inserted": [{"id": "context", "source": {"kind": "context"}}, message("one"), message("two")]
        }),
    );
    assert_eq!(
        activity
            .waiting_steering()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        ["one", "two"]
    );
    let mut apply = |seq, kind, data| {
        activity.apply(&json!({"seq": seq, "type": kind, "data": data, "surfaceOp": "append"}));
    };
    apply(
        5,
        "agent/inbox/spliced",
        json!({
            "target": "next-step", "start": 0, "removedCount": 3, "inserted": []
        }),
    );
    apply(6, "user/message", message("one"));
    apply(7, "user/message", message("two"));
    assert_eq!(activity.steering(2), None);
    assert_eq!(
        activity.steering(6),
        Some(Steering {
            turn: 1,
            after_process: true,
            batch_start: true
        })
    );
    assert_eq!(
        activity.steering(7),
        Some(Steering {
            turn: 1,
            after_process: true,
            batch_start: false
        })
    );
}

/// Request that submitted a message.
fn request_of(message: &Value) -> Option<String> {
    Some(message.pointer("/source/rpcId")?.as_str()?.to_owned())
}

/// A person's message the running turn has not read yet.
#[derive(Clone)]
pub(super) struct Waiting {
    pub text: SharedString,
    pub time: Option<i64>,
    pub attached: Rc<[Attached]>,
}

#[derive(Default)]
struct SteeringInbox {
    /// Waiting messages in delivery order. `None` holds the place of one that
    /// was queued before the loaded events.
    pending: Vec<Option<(String, Option<Waiting>)>>,
    /// A person's messages that the turn took and has not logged yet. A step
    /// starts in between.
    taken: Vec<(String, Waiting)>,
    claimed: std::collections::HashSet<String>,
    first_human: Option<String>,
}

impl SteeringInbox {
    fn splice(&mut self, data: &Value, time: Option<i64>) {
        let Some(start) = data["start"].as_u64().and_then(|n| usize::try_from(n).ok()) else {
            return;
        };
        let removed = data["removedCount"].as_u64().unwrap_or_default();
        let start = start.min(10_000);
        if start > self.pending.len() {
            self.pending.resize_with(start, || None);
        }
        let end = start
            .saturating_add(usize::try_from(removed).unwrap_or(usize::MAX))
            .min(self.pending.len());
        let inserted = data["inserted"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|message| {
                let id = message["id"].as_str()?.to_owned();
                let human = message.pointer("/source/kind").and_then(Value::as_str) == Some("user");
                let waiting = human.then(|| Waiting {
                    text: super::queue::Queued::from_wire(message)
                        .map(|queued| queued.text.into())
                        .unwrap_or_default(),
                    time,
                    attached: from_blocks(message["content"].as_array().into_iter().flatten()),
                });
                Some((id, waiting))
            })
            .collect::<Vec<_>>();
        if removed > 0 && data["outcome"] != "canceled" {
            let claimed = self.pending.splice(start..end, inserted).collect::<Vec<_>>();
            // Behind an unknown entry nobody can tell which human message was first.
            self.first_human = claimed
                .iter()
                .map_while(Option::as_ref)
                .find(|(_, waiting)| waiting.is_some())
                .map(|(id, _)| id.clone());
            self.claimed = claimed.iter().flatten().map(|(id, _)| id.clone()).collect();
            self.taken.extend(claimed.into_iter().flatten().filter_map(|(id, waiting)| Some((id, waiting?))));
        } else {
            for (id, _) in inserted.iter().flatten() {
                self.claimed.remove(id);
            }
            self.pending.splice(start..end, inserted).for_each(drop);
        }
    }
}

/// Start and accounting records omitted before the first loaded history event.
#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OpeningTurn {
    turn: u64,
    pub(super) start_seq: i64,
    started_at: i64,
    /// The person's last steering message before the page, while the turn ran.
    #[serde(default)]
    last_steering: Option<OpeningSteeringTime>,
    #[serde(default)]
    usage_prefix: Vec<UsageRecord>,
    /// The page starts with the turn itself, so only what waited is missing.
    #[serde(default)]
    inbox_only: bool,
    #[serde(default)]
    inbox_prefix: Vec<inbox_base::HistoryInboxRecord>,
}

#[derive(Clone, serde::Deserialize)]
struct OpeningSteeringTime {
    seq: i64,
    time: i64,
}

#[derive(Clone, serde::Deserialize)]
struct UsageRecord {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    seq: Option<i64>,
    data: Value,
}

impl OpeningTurn {
    pub(super) fn accepts_first_seq(&self, seq: i64) -> bool {
        if self.inbox_only { self.start_seq == seq } else { self.start_seq < seq }
    }

    /// Paging within this turn can reuse the preceding usage records. Older
    /// Hosts without per-record sequences still have to send a new prefix.
    pub(super) fn can_clip_usage(&self) -> bool {
        !self.inbox_only && self.usage_prefix.iter().all(|record| record.seq.is_some())
    }

    pub(super) fn before(mut self, seq: i64) -> Option<Self> {
        if self.start_seq >= seq || !self.can_clip_usage() {
            return None;
        }
        self.usage_prefix.retain(|record| record.seq.is_some_and(|record| record < seq));
        self.last_steering = self.last_steering.filter(|steering| steering.seq < seq);
        self.inbox_prefix.retain(|event| event.seq < seq);
        Some(self)
    }
}

#[derive(Default)]
pub(super) struct Activity {
    manual_compactions: ConversationAssembler,
    /// `workspace/changes` sequence per turn, and its fetched file list.
    changes_seq: HashMap<u64, i64>,
    changes: HashMap<u64, Vec<ChangedFile>>,
    turns: BTreeMap<u64, Vec<Step>>,
    /// Workspace root that path summaries display relative to.
    cwd: Option<String>,
    turn_by_start_seq: HashMap<i64, u64>,
    /// Non-human message that began each turn.
    triggers: HashMap<u64, Trigger>,
    outcomes: HashMap<u64, TurnOutcome>,
    /// Turns the app's end cut off; the log holds no real end for them.
    cut_off: std::collections::HashSet<u64>,
    /// Requests whose message is logged or waits as steering.
    requests: std::collections::HashSet<String>,
    /// Turns that carry a human message.
    humans: std::collections::HashSet<u64>,
    usage: HashMap<u64, TurnUsage>,
    usage_events: Vec<(&'static str, Value)>,
    presented: HashMap<u64, Vec<PresentedFile>>,
    plans: HashMap<u64, Vec<SubmittedPlan>>,
    durations: HashMap<u64, u64>,
    /// Sequence of the latest inherited `session/end-seed` marker.
    inherited_seq: Option<i64>,
    started_at: HashMap<u64, i64>,
    /// When a person last sent a message into the running turn.
    asked_at: Option<i64>,
    current: Option<u64>,
    /// Turn already in progress at the history cut, even once it finishes.
    leading_turn: Option<u64>,
    saw_turn_boundary: bool,
    /// Position of the first event of the page that was read.
    first_record_seq: Option<i64>,
    leading_prompt: Option<i64>,
    steering_inbox: SteeringInbox,
    queue: super::queue::Queue,
    /// What waited when the Host sent the chat.
    inbox_base: Option<Rc<inbox_base::InboxBase>>,
    /// The two fields above continue from `inbox_base`.
    inbox_adopted: bool,
    /// Messages of a person that the current turn took from the queue and has
    /// not logged yet.
    opening: Vec<super::queue::Queued>,
    /// No step of the current turn began yet. From then on the queue changes
    /// by hand.
    unopened: bool,
    /// Messages of turns that ended before they read them. The log keeps
    /// these only as inbox events.
    unread: HashMap<u64, Vec<super::queue::Queued>>,
    steering: BTreeMap<i64, Steering>,
    process_evidence: Option<u64>,
    /// System prompt instructions per source, up to the latest event.
    system: Option<SystemPromptState>,
    /// Number of the step that started last.
    latest_step: u64,
    /// Questions of each `ask_user_question` call.
    asked: HashMap<String, Value>,
    answers: HashMap<u64, Vec<Answers>>,
}

mod inbox_base;

fn first_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

fn clip(text: &str) -> SharedString {
    let line = first_line(text);
    match line.char_indices().nth(MAX_SUMMARY_CHARS) {
        Some((ix, _)) => format!("{}…", &line[..ix]).into(),
        None => line.to_owned().into(),
    }
}

/// Oracle `deriveSummary`: per-variant key preference, then the first
/// non-empty string argument, then the raw first line.
fn tool_summary(kind: StepKind, raw: &str) -> SharedString {
    let keys: &[&str] = match kind {
        StepKind::Commands => &["description", "command"],
        StepKind::Read | StepKind::ReadImage | StepKind::WebFetch => &["path", "file_path", "url"],
        StepKind::Search | StepKind::WebSearch => &["query", "pattern", "url"],
        StepKind::Write | StepKind::Edit => &["path", "file_path"],
        StepKind::Code => &["description"],
        _ => &[],
    };
    let Ok(Value::Object(args)) = serde_json::from_str::<Value>(raw) else {
        return clip(raw);
    };
    keys.iter()
        .filter_map(|key| args.get(*key).and_then(Value::as_str))
        .chain(args.values().filter_map(Value::as_str))
        .find(|value| !value.trim().is_empty())
        .map_or_else(|| clip(raw), clip)
}

/// Result fields of `event`; `content` is read from `message`.
fn result_of<'a>(
    event: &Value,
    data: &'a Value,
    message: &'a Value,
    is_error: bool,
    previous_todos: Option<Vec<TodoItem>>,
) -> Settled<'a> {
    Settled {
        content: message.get("content"),
        is_error,
        error: data.get("error"),
        meta: data.get("meta"),
        seq: event["seq"].as_i64().unwrap_or_default(),
        time: event["time"].as_i64().unwrap_or_default(),
        previous_todos,
    }
}

impl Step {
    pub(super) fn call_id(&self) -> Option<&str> {
        self.call_id.as_deref()
    }
}

impl Activity {
    /// Messages waiting for the running turn to end.
    pub(super) fn queue(&self) -> &super::queue::Queue {
        self.unadopted_inbox().map_or(&self.queue, |base| &base.queue)
    }

    /// A person's messages the running turn has not read or logged yet, oldest first.
    pub(super) fn waiting_steering(&self) -> impl Iterator<Item = (&str, &Waiting)> {
        let inbox = &self.steering_inbox;
        let pending = self.unadopted_inbox().map_or(&inbox.pending, |base| &base.steering.pending);
        let pending = pending.iter().flatten().filter_map(|(id, waiting)| Some((id.as_str(), waiting.as_ref()?)));
        let taken = inbox.taken.iter().map(|(id, waiting)| (id.as_str(), waiting));
        taken
            .chain(pending)
            .filter(|(_, waiting)| !waiting.text.is_empty() || !waiting.attached.is_empty())
    }

    pub(super) fn steering(&self, seq: i64) -> Option<Steering> {
        self.steering.get(&seq).copied()
    }

    pub(super) fn manual_compactions(&self) -> &[ConversationNode] {
        self.manual_compactions.nodes()
    }

    pub(super) fn clear(&mut self) {
        let cwd = self.cwd.take();
        let inbox = self.inbox_base.take();
        *self = Self {
            cwd,
            ..Self::default()
        };
        self.hold_inbox(inbox);
    }

    pub(super) fn seed_history(&mut self, opening: Option<&OpeningTurn>) {
        let Some(opening) = opening else { return };
        self.seed_inbox_history(&opening.inbox_prefix);
        if opening.inbox_only {
            return;
        }
        self.begin_leading_turn(opening.turn);
        self.started_at.insert(opening.turn, opening.started_at);
        self.asked_at = opening.last_steering.as_ref().map(|steering| steering.time);
        self.latest_step = opening.usage_prefix.iter().rev()
            .find(|record| record.kind == "step/start")
            .and_then(|record| record.data["step"].as_u64())
            .unwrap_or_default();
        self.turn_by_start_seq.insert(opening.start_seq, opening.turn);
        self.usage_events.extend(opening.usage_prefix.iter()
            .filter_map(|record| usage_event(&record.kind, &record.data)));
    }

    fn begin_leading_turn(&mut self, turn: u64) {
        self.leading_turn = Some(turn);
        self.current = Some(turn);
        self.turns.entry(turn).or_default();
    }

    pub(super) fn leading_turn(&self) -> Option<u64> {
        self.leading_turn
    }

    pub(super) fn is_leading_prompt(&self, seq: Option<i64>) -> bool {
        self.leading_prompt.is_some() && self.leading_prompt == seq
    }

    /// Whether the log or the steering list shows the message `request` sent.
    pub(super) fn observed(&self, request: &str) -> bool {
        self.requests.contains(request)
    }

    /// A call whose arguments are still streaming.
    pub(super) fn preparing(&self, name: &str, arguments: &str) -> Step {
        Step::preparing(name, arguments, self.cwd.as_deref())
    }

    /// Workspace root for relative path summaries; set before events fold in.
    pub(super) fn set_cwd(&mut self, cwd: Option<String>) {
        self.cwd = cwd;
    }

    fn steps_mut(&mut self) -> Option<&mut Vec<Step>> {
        let turn = self.current?;
        Some(self.turns.entry(turn).or_default())
    }

    #[cfg(test)]
    pub(super) fn apply(&mut self, event: &Value) {
        self.apply_saved(event, &Arc::from(event.to_string()));
    }

    /// Fold one raw Session event. A result borrows the history's text, not its JSON tree.
    pub(super) fn apply_saved(&mut self, event: &Value, saved: &Arc<str>) {
        self.apply_record(event, saved, None);
    }

    pub(super) fn apply_record(&mut self, event: &Value, saved: &Arc<str>, replay: Option<&ToolCall>) {
        let kind = event
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let data = event.get("data").unwrap_or(&Value::Null);
        self.first_record_seq = self.first_record_seq.or_else(|| event["seq"].as_i64());
        self.adopt_inbox(event);
        // Old Hosts do not send the opening turn. Infer it from a turn-local
        // record, but never reopen an ended turn because a late event cites it.
        if !self.saw_turn_boundary && self.current.is_none()
            && matches!(kind, "step/start" | "step/end" | "user/message" | "assistant/attempt" | "assistant/message"
                | "tool/call" | "tool/result" | "tool/ptc-dispatch-start" | "tool/ptc-dispatch"
                | "llm/retry" | "llm/retry-started" | "turn/end")
            && let Some(turn) = data["turn"].as_u64()
        {
            self.begin_leading_turn(turn);
        }
        self.saw_turn_boundary |= matches!(kind, "turn/start" | "turn/end");
        if matches!(kind, "tool/call" | "llm/retry")
            || kind == "tool/result" && event["surfaceOp"] == "append"
            || kind == "assistant/message"
                && event["surfaceOp"] == "append"
                && data
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .is_some_and(|blocks| {
                        blocks.iter().any(|block| match block["type"].as_str() {
                            Some("tool-call") | None => false,
                            Some("text" | "reasoning") => block["text"]
                                .as_str()
                                .is_some_and(|text| !text.trim().is_empty()),
                            Some(_) => true,
                        })
                    })
        {
            self.process_evidence = data["turn"].as_u64();
        }
        if kind == "turn/start" {
            self.usage_events.clear();
        }
        if let Some(record) = usage_event(kind, data) {
            self.usage_events.push(record);
        }
        self.record_answers(kind, data, event);
        if let Some(turn) = self.current
            && let Some(plan) = SubmittedPlan::from_event(kind, data)
            && !self
                .plans
                .values()
                .flatten()
                .any(|old| old.call_id == plan.call_id)
        {
            self.plans.entry(turn).or_default().push(plan);
        }
        let manual_compaction_event = match kind {
            "command/run" => data["name"] == "compact",
            "command/done" => data["commandId"].as_str().is_some_and(|id| {
                self.manual_compactions.nodes().iter().any(|node| {
                    matches!(node, ConversationNode::Command { command_id, .. } if command_id == id)
                })
            }),
            "compaction/start" | "compaction/summary" | "compaction/end" => {
                data["sourceCommandId"].is_string()
            }
            "user/message" => {
                data.pointer("/source/kind").and_then(Value::as_str) == Some("compact-checkpoint")
                    && data.pointer("/source/sourceCommandId").is_some()
            }
            _ => false,
        };
        if manual_compaction_event && let Some(seq) = event["seq"].as_u64() {
            self.manual_compactions.apply(&Event {
                kind: kind.to_owned(),
                seq,
                time: event["time"].as_i64().unwrap_or_default(),
                data: data.clone(),
                surface_op: event.get("surfaceOp").cloned(),
            });
            return;
        }
        let messages = match kind {
            "agent/inbox/spliced" => data["inserted"].as_array().map_or(&[][..], Vec::as_slice),
            "user/message" => std::slice::from_ref(data),
            _ => &[],
        };
        for message in messages {
            if let Some(request) = request_of(message) {
                super::message_images::arrived(&request, &message["content"]);
            }
        }
        if kind != "system/message" && event["surfaceOp"].is_object() && self.system.is_some() {
            self.system = Some(inspect_system_prompt(self.system.as_ref(), event));
        }
        match kind {
            "agent/inbox/spliced" if data["target"] == "next-step" => {
                self.requests.extend(
                    data["inserted"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|message| request_of(message)),
                );
                let sent = data["inserted"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|message| message.pointer("/source/kind").and_then(Value::as_str) == Some("user"));
                if sent {
                    self.asked_at = event["time"].as_i64();
                }
                self.steering_inbox.splice(data, event["time"].as_i64());
            }
            "agent/inbox/spliced" if data["target"] == "next-turn" => {
                let left = self.queue.splice(data);
                if self.unopened && data["outcome"] != "canceled" {
                    self.opening.extend(left.into_iter().filter(|row| row.by_person));
                }
            }
            "turn/start" => {
                let Some(turn) = data.get("turn").and_then(Value::as_u64) else {
                    return;
                };
                if let Some(seq) = event.get("seq").and_then(Value::as_i64) {
                    self.turn_by_start_seq.insert(seq, turn);
                }
                if let Some(time) = event.get("time").and_then(Value::as_i64) {
                    self.started_at.insert(turn, time);
                }
                self.current = Some(turn);
                self.asked_at = None;
                self.latest_step = 0;
                self.steering_inbox.taken.clear();
                self.opening.clear();
                self.unopened = true;
                self.turns.entry(turn).or_default();
            }
            "turn/end" => {
                let turn = data.get("turn").and_then(Value::as_u64).or(self.current);
                let usage =
                    derive_turn_token_usage(self.usage_events.iter().map(|(kind, data)| (*kind, data)));
                self.usage_events.clear();
                let reason = data.pointer("/reason/kind").and_then(Value::as_str);
                let unread = std::mem::take(&mut self.opening);
                self.unopened = false;
                self.steering_inbox.taken.clear();
                if let Some(turn) = turn {
                    if !unread.is_empty() && !self.humans.contains(&turn) {
                        self.requests.extend(unread.iter().filter_map(|row| row.request.clone()));
                        self.humans.insert(turn);
                        self.unread.insert(turn, unread);
                    }
                    if let Some(usage) = usage {
                        self.usage.insert(turn, usage);
                    }
                    let duration = event["time"]
                        .as_i64()
                        .zip(self.started_at.get(&turn).copied())
                        .map_or(0, |(end, start)| end.saturating_sub(start).max(0) as u64);
                    self.durations.insert(turn, duration.max(1000));
                    let outcome = match reason {
                        Some("max-tokens" | "length") => Some(TurnOutcome::MaxTokens),
                        Some("aborted" | "interrupted") => Some(TurnOutcome::Stopped),
                        Some("error") => Some(TurnOutcome::Error {
                            code: data
                                .pointer("/reason/error/code")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                            message: data
                                .pointer("/reason/error/message")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned(),
                        }),
                        _ => None,
                    };
                    if let Some(outcome) = outcome {
                        self.outcomes.insert(turn, outcome);
                    }
                    if reason == Some("interrupted") {
                        self.cut_off.insert(turn);
                    }
                    // Unanswered calls and a retry still counting down were
                    // abandoned with the turn.
                    if let Some(steps) = self.turns.get_mut(&turn) {
                        for step in steps {
                            if step.awaiting_result {
                                step.awaiting_result = false;
                                if let Some(call) = &step.call {
                                    step.call = Some(call.interrupted());
                                }
                            }
                            if matches!(step.notice, Some(Notice::Retry { .. }))
                                && let Some(Notice::Retry {
                                started,
                                cancelled,
                                in_flight,
                                failed,
                                step,
                                ..
                            }) = &mut step.notice
                            {
                                *cancelled |= !*started;
                                *in_flight = false;
                                *failed = *started
                                    && reason == Some("error")
                                    && *step == self.latest_step;
                            }
                        }
                    }
                }
                self.current = None;
            }
            "compaction/start" => self.push_notice(event, Notice::CompactionRunning),
            "compaction/summary" => {
                let tokens = data
                    .get("shadowedTokenCount")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let items = data
                    .get("shadowedSeqs")
                    .and_then(Value::as_array)
                    .map(|seqs| seqs.len() as u64);
                self.end_compaction(event, Notice::Compacted { items, tokens });
            }
            "compaction/end" => {
                if let Some(error) = data.get("error").filter(|error| !error.is_null()) {
                    let text = error.as_str().unwrap_or_default().to_owned();
                    self.end_compaction(event, Notice::CompactionFailed(text));
                } else if let Some(step) = self.running_compaction() {
                    // Claude Code keeps its summary to itself.
                    step.notice = Some(Notice::Compacted { items: None, tokens: 0 });
                }
            }
            "step/start" => {
                self.unopened = false;
                self.latest_step = data.get("step").and_then(Value::as_u64).unwrap_or(0);
            }
            "step/end" => {
                let closed = data.get("step").and_then(Value::as_u64);
                for step in self.steps_mut().into_iter().flatten() {
                    if let Some(Notice::Retry {
                        started,
                        cancelled,
                        in_flight,
                        step,
                        ..
                    }) = &mut step.notice
                        && Some(*step) == closed
                    {
                        *cancelled |= !*started;
                        *in_flight = false;
                    }
                }
            }
            "llm/retry" => {
                let delay_ms = data.get("delayMs").and_then(Value::as_f64).unwrap_or(0.0);
                let id = data
                    .get("retryId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let notice = Notice::Retry {
                        id: id.clone(),
                        retry: data.get("retry").and_then(Value::as_u64).unwrap_or(0),
                        max: (data.get("mode").and_then(Value::as_str) == Some("normal"))
                            .then(|| data.get("maxRetries").and_then(Value::as_u64))
                            .flatten(),
                        delay_ms,
                        message: data
                            .pointer("/failure/message")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        code: data
                            .pointer("/failure/code")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        deadline_ms: crate::platform::date_now() as i64 + delay_ms as i64,
                        started: false,
                        cancelled: false,
                        in_flight: false,
                        failed: false,
                        turn: data.get("turn").and_then(Value::as_u64).unwrap_or(0),
                        step: data.get("step").and_then(Value::as_u64).unwrap_or(0),
                    };
                // Attempts of one chain share a row where the first one failed.
                let chain = self.current.and_then(|turn| {
                    self.turns
                        .get_mut(&turn)?
                        .iter_mut()
                        .filter_map(|step| step.notice.as_mut())
                        .find(|notice| {
                            !id.is_empty()
                                && matches!(notice, Notice::Retry { id: found, .. } if *found == id)
                        })
                });
                match chain {
                    Some(existing) => *existing = notice,
                    None => self.push_notice(event, notice),
                }
            }
            "llm/retry-started" => {
                let id = data.get("retryId").and_then(Value::as_str).unwrap_or_default();
                for steps in self.turns.values_mut().rev() {
                    if let Some(Notice::Retry {
                        started, in_flight, ..
                    }) = steps
                        .iter_mut()
                        .rev()
                        .filter_map(|step| step.notice.as_mut())
                        .find(|notice| matches!(notice, Notice::Retry { id: found, .. } if found == id))
                    {
                        *started = true;
                        *in_flight = true;
                        break;
                    }
                }
            }
            "workspace/changes" => {
                if let (Some(turn), Some(seq)) = (
                    data.get("turn").and_then(Value::as_u64),
                    event.get("seq").and_then(Value::as_i64),
                ) {
                    self.changes_seq.insert(turn, seq);
                    self.changes.remove(&turn);
                }
            }
            "user/message" => {
                self.requests.extend(request_of(data));
                if let Some(id) = data["id"].as_str() {
                    self.queue.delivered(id);
                    self.opening.retain(|row| row.id != id);
                    self.steering_inbox.taken.retain(|(taken, _)| taken != id);
                }
                let source = data.pointer("/source/kind").and_then(Value::as_str);
                let time = event.get("time").and_then(Value::as_i64);
                let seq = event.get("seq").and_then(Value::as_i64).unwrap_or_default();
                let admitted = if source == Some("user")
                    && event["surfaceOp"] == "append"
                    && let Some(turn) = self.current
                    && let Some(id) = data["id"].as_str()
                    && self.steering_inbox.claimed.contains(id)
                {
                    let after_process = self.process_evidence == Some(turn);
                    self.steering.insert(
                        seq,
                        Steering {
                            turn,
                            after_process,
                            batch_start: after_process
                                && self.steering_inbox.first_human.as_deref() == Some(id),
                        },
                    );
                    true
                } else {
                    false
                };
                if matches!(source, Some("user" | "user-question-reply")) {
                    if !admitted && let Some(turn) = self.current {
                        if !self.saw_turn_boundary && self.leading_prompt.is_none()
                            && self.process_evidence != Some(turn)
                        {
                            self.leading_prompt = event["seq"].as_i64();
                        }
                        self.humans.insert(turn);
                    }
                    return;
                }
                let Some(source) = source else {
                    return;
                };
                // A waking notice opens a turn no human message claims; it is
                // only a trigger once the turn ends up without human input.
                // `/plan <message>` steers both, and the message opens the turn.
                let beside_human = self.steering_inbox.first_human.is_some()
                    && data["id"].as_str().is_some_and(|id| self.steering_inbox.claimed.contains(id));
                if !beside_human
                    && let Some(turn) = self.current
                    && let Some(mut trigger) = Trigger::from_message(source, data, time)
                    && !self.triggers.contains_key(&turn)
                {
                    trigger.seq = seq;
                    self.triggers.insert(turn, trigger);
                }
                if let Some(steps) = self.steps_mut() {
                    steps.push(StepContent {
                        context: Some(Injected::new(data)),
                        seq,
                        ..StepContent::new(StepKind::Context)
                    }.shared());
                }
            }
            "system/message" => {
                // Only the start of the first turn may be missing in front of the first prompt.
                let missing_prior = self.first_record_seq
                    .is_some_and(|seq| seq > 0 && !(seq == 1 && self.turn_by_start_seq.contains_key(&0)))
                    && self.system.as_ref().is_none_or(|state| state.uncertain);
                self.system = Some(inspect_system_prompt(self.system.as_ref(), event));
                let update = self.system.as_ref()
                    .and_then(|state| state.introduced.as_ref()?.message.clone())
                    .map(Injected::system_update)
                    .or_else(|| data.get("message")
                        .filter(|message| missing_prior && message.get("content").is_some())
                        .map(Injected::system_fragment));
                let seq = event.get("seq").and_then(Value::as_i64).unwrap_or_default();
                if let (Some(update), Some(steps)) = (update, self.steps_mut()) {
                    steps.push(StepContent {
                        context: Some(update),
                        seq,
                        ..StepContent::new(StepKind::SystemPrompt)
                    }.shared());
                }
            }
            "developer/message" => {
                let seq = event.get("seq").and_then(Value::as_i64).unwrap_or_default();
                if let (Some(message), Some(steps)) = (data.get("message"), self.steps_mut()) {
                    steps.push(StepContent {
                        context: Some(Injected::new(message)),
                        seq,
                        ..StepContent::new(StepKind::Context)
                    }.shared());
                }
            }
            "session/end-seed" => {
                if data.get("inherited").and_then(Value::as_bool) == Some(true) {
                    self.inherited_seq = event.get("seq").and_then(Value::as_i64);
                }
            }
            "deliverables/presented" => {
                let Some(turn) = data.get("turn").and_then(Value::as_u64) else {
                    return;
                };
                let files = self.presented.entry(turn).or_default();
                let seq = event.get("seq").and_then(Value::as_i64).unwrap_or_default();
                for (index, file) in data
                    .get("files")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    let Some(path) = file
                        .get("path")
                        .and_then(Value::as_str)
                        .filter(|path| !path.trim().is_empty())
                    else {
                        continue;
                    };
                    files.push(PresentedFile {
                        seq,
                        index,
                        path: path.to_owned().into(),
                        description: file
                            .get("description")
                            .and_then(Value::as_str)
                            .map(|text| text.to_owned().into()),
                    });
                }
            }
            "tool/ptc-dispatch-start" | "tool/ptc-dispatch" => {
                let (Some(parent), Some(call_id), Some(name)) = (
                    data.get("parentCallId").and_then(Value::as_str),
                    data.get("subCallId").and_then(Value::as_str),
                    data.get("name").and_then(Value::as_str),
                ) else {
                    return;
                };
                let seq = event.get("seq").and_then(Value::as_i64).unwrap_or_default();
                let settled = kind == "tool/ptc-dispatch";
                let failed = settled
                    && data
                        .get("isError")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                let existing = self.turns.values_mut().rev().find_map(|steps| {
                    steps
                        .iter_mut()
                        .find(|step| step.call_id.as_deref() == Some(call_id))
                });
                if let Some(step) = existing {
                    let step = &mut **step;
                    step.error = failed;
                    step.awaiting_result = !settled;
                    if settled && let Some(call) = &step.call {
                        step.generated = generated_images(name, data, data, failed);
                        step.call = Some(replay.cloned().unwrap_or_else(|| {
                            call.settled_from_event(result_of(event, data, data, failed, None), saved)
                        }));
                    }
                    return;
                }
                let step_kind = StepKind::of_tool(name);
                let raw = data
                    .get("arguments")
                    .map(Value::to_string)
                    .unwrap_or_default();
                let started =
                    ToolCall::started(call_id, name, &raw, Some(parent), self.cwd.as_deref());
                let call = if settled {
                    replay.cloned().unwrap_or_else(|| {
                        started.settled_from_event(result_of(event, data, data, failed, None), saved)
                    })
                } else {
                    started
                };
                let step = StepContent {
                    tool: Some(name.to_owned().into()),
                    summary: tool_summary(step_kind, &raw),
                    error: failed,
                    generated: generated_images(name, data, data, failed || !settled),
                    awaiting_result: !settled,
                    live_detail: live_tool_detail(name, data.get("arguments")),
                    call_id: Some(call_id.to_owned()),
                    seq,
                    rank: 2,
                    parent: Some(parent.to_owned()),
                    call: Some(call),
                    ..StepContent::new(step_kind)
                }.shared();
                if let Some(steps) = self.steps_mut() {
                    steps.push(step);
                }
            }
            "assistant/message" => {
                let Some(blocks) = data.pointer("/message/content").and_then(Value::as_array)
                else {
                    return;
                };
                for block in blocks {
                    let step = match block.get("type").and_then(Value::as_str) {
                        Some("reasoning" | "thinking") => {
                            let text = block
                                .get("text")
                                .and_then(Value::as_str)
                                .unwrap_or_default();
                            if text.trim().is_empty() {
                                continue;
                            }
                            StepContent {
                                summary: clip(&markdown::first_line(text)),
                                seq: event.get("seq").and_then(Value::as_i64).unwrap_or_default(),
                                detail: Some(text.trim().to_owned().into()),
                                ..StepContent::new(StepKind::Thinking)
                            }
                        }
                        Some("tool-call") => {
                            let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
                            let kind = StepKind::of_tool(name);
                            let raw = match block.get("arguments") {
                                Some(Value::String(raw)) => raw.clone(),
                                Some(other) => other.to_string(),
                                None => String::new(),
                            };
                            let args = serde_json::from_str::<Value>(&raw).ok();
                            let arg = |key: &str| {
                                args.as_ref()
                                    .and_then(|args| args.get(key))
                                    .and_then(Value::as_str)
                            };
                            let mut summary = tool_summary(kind, &raw);
                            if matches!(kind, StepKind::Read | StepKind::Edit | StepKind::Write)
                                && let Some(path) = arg("path").or_else(|| arg("file_path"))
                            {
                                summary = relativize(path, self.cwd.as_deref()).into();
                            }
                            let call_id = block.get("id").and_then(Value::as_str);
                            StepContent {
                                tool: Some(name.to_owned().into()),
                                summary,
                                call: Some(ToolCall::started(
                                    call_id.unwrap_or_default(),
                                    name,
                                    &raw,
                                    None,
                                    self.cwd.as_deref(),
                                )),
                                awaiting_result: true,
                                live_detail: live_tool_detail(name, args.as_ref()),
                                call_id: call_id.map(Into::into),
                                produced: matches!(kind, StepKind::Write | StepKind::Edit)
                                    .then(|| arg("path").or_else(|| arg("file_path")))
                                    .flatten()
                                    .map(|path| SharedString::from(path.to_owned())),
                                seq: event.get("seq").and_then(Value::as_i64).unwrap_or_default(),
                                rank: 2,
                                ..StepContent::new(kind)
                            }
                        }
                        _ => continue,
                    };
                    if let Some(steps) = self.steps_mut() {
                        steps.push(step.shared());
                    }
                }
            }
            "tool/result" => {
                let message = data.get("message").unwrap_or(&Value::Null);
                let failed = data
                    .get("isError")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    || message
                        .get("isError")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                let Some(call_id) = message
                    .pointer("/source/callId")
                    .or_else(|| message.get("toolCallId"))
                    .and_then(Value::as_str)
                else {
                    return;
                };
                if let Some((turn, index)) = self.result_target(call_id) {
                    let previous_todos = self.turns[&turn][index].call.as_ref()
                        .filter(|call| call.name() == "todo_write").and_then(|_| self.latest_todos());
                    let step = &mut *self.turns.get_mut(&turn).expect("located result's turn")[index];
                    step.error = failed;
                    step.awaiting_result = false;
                    if let Some(call) = &step.call {
                        step.generated = generated_images(call.name(), message, data, failed);
                        let result = result_of(event, data, message, failed, previous_todos);
                        step.call = Some(replay.cloned().unwrap_or_else(|| call.settled_from_event(result, saved)));
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn settled_calls(&self) -> impl Iterator<Item = &ToolCall> {
        self.turns.values().flatten().filter(|step| !step.awaiting_result && !step.streaming)
            .filter_map(|step| step.call.as_ref())
    }

    /// The list the newest settled `todo_write` left.
    fn latest_todos(&self) -> Option<Vec<TodoItem>> {
        self.turns
            .values()
            .rev()
            .flat_map(|steps| steps.iter().rev())
            .find_map(|step| step.call.as_ref()?.todos())
    }

    fn running_compaction(&mut self) -> Option<&mut Step> {
        let mut steps = self.steps_mut()?.iter_mut().rev();
        steps.find(|step| matches!(step.notice, Some(Notice::CompactionRunning)))
    }

    /// The row of the start says how it ended, so it stays where it is.
    fn end_compaction(&mut self, event: &Value, notice: Notice) {
        let Some(step) = self.running_compaction() else {
            return self.push_notice(event, notice);
        };
        step.error = notice.is_error();
        step.notice = Some(notice);
    }

    fn push_notice(&mut self, event: &Value, notice: Notice) {
        let seq = event.get("seq").and_then(Value::as_i64).unwrap_or_default();
        if let Some(steps) = self.steps_mut() {
            steps.push(StepContent {
                error: notice.is_error(),
                seq,
                rank: 1,
                notice: Some(notice),
                ..StepContent::new(StepKind::Notice)
            }.shared());
        }
    }

    /// Command line of the tool call with `call_id`, if it ran one.
    pub(super) fn command_of(&self, call_id: &str) -> Option<SharedString> {
        self.turns
            .values()
            .rev()
            .flat_map(|steps| steps.iter().rev())
            .filter(|step| step.call_id.as_deref() == Some(call_id))
            .find_map(|step| step.call.as_ref()?.command())
            .map(Into::into)
    }

    /// Turns whose change summary is announced but not fetched yet.
    pub(super) fn missing_changes(&self) -> Vec<(u64, i64)> {
        self.changes_seq
            .iter()
            .filter(|(turn, _)| !self.changes.contains_key(turn))
            .map(|(turn, seq)| (*turn, *seq))
            .collect()
    }

    pub(super) fn set_changes(&mut self, turn: u64, files: Vec<ChangedFile>) {
        if self.changes_seq.contains_key(&turn) {
            self.changes.insert(turn, files);
        }
    }

    /// Answered question batches of a turn, oldest first.
    pub(super) fn answers(&self, turn: u64) -> &[Answers] {
        self.answers.get(&turn).map_or(&[], Vec::as_slice)
    }

    fn record_answers(&mut self, kind: &str, data: &Value, event: &Value) {
        let question = data["name"] == "ask_user_question";
        let appended = event["surfaceOp"] == "append";
        let text = |content: &Value| match content.as_array().map(Vec::as_slice) {
            Some([only]) if only["type"] == "text" => only["text"].as_str().map(str::to_owned),
            _ => None,
        };
        let (call_id, place, text, pairs) = match kind {
            "tool/call" if question => {
                let questions = data["arguments"]
                    .as_str()
                    .and_then(|raw| serde_json::from_str(raw).ok())
                    .and_then(|args| asked_questions(&args));
                if let (Some(id), Some(questions)) = (data["callId"].as_str(), questions) {
                    self.asked.insert(id.to_owned(), questions);
                }
                return;
            }
            "tool/ptc-dispatch-start" if question => {
                let questions = asked_questions(&data["arguments"]);
                if let (Some(id), Some(questions)) = (data["subCallId"].as_str(), questions) {
                    self.asked.insert(id.to_owned(), questions);
                }
                return;
            }
            "tool/result" | "tool/ptc-dispatch" => {
                let (result, id) = if kind == "tool/result" {
                    let message = &data["message"];
                    (message, &message["source"]["callId"])
                } else {
                    (data, &data["subCallId"])
                };
                let Some(id) = id.as_str() else { return };
                let Some(questions) = self.asked.get(id) else {
                    return;
                };
                if result["isError"] == true || kind == "tool/result" && !appended {
                    return;
                }
                let Some(text) = text(&result["content"]) else {
                    return;
                };
                let Some(pairs) = result_pairs(questions, &text) else {
                    return;
                };
                (id, AnswerPlace::Result, text, pairs)
            }
            "user/message" if appended && data["source"]["kind"] == "user-question-reply" => {
                let source = &data["source"];
                let Some(id) = source["callId"]
                    .as_str()
                    .filter(|_| source["outcome"] == "answered")
                else {
                    return;
                };
                let text = data["content"]
                    .as_array()
                    .and_then(|blocks| blocks.iter().find(|block| block["type"] == "text"))
                    .and_then(|block| block["text"].as_str())
                    .unwrap_or_default()
                    .to_owned();
                let place = if self.process_evidence == self.current {
                    AnswerPlace::Interleaved
                } else {
                    AnswerPlace::Opening
                };
                let pairs = question_reply_pairs(&text);
                (id, place, text, pairs)
            }
            _ => return,
        };
        let Some(turn) = self.current else { return };
        self.answers.entry(turn).or_default().push(Answers {
            call_id: call_id.to_owned(),
            seq: event["seq"].as_i64().unwrap_or_default(),
            time: event["time"].as_i64(),
            place,
            pairs,
            text: text.into(),
        });
    }

    pub(super) fn changes_seq(&self, turn: u64) -> Option<i64> {
        self.changes_seq.get(&turn).copied()
    }

    pub(super) fn changes(&self, turn: u64) -> &[ChangedFile] {
        self.changes.get(&turn).map_or(&[], Vec::as_slice)
    }

    /// Turn number whose `turn/start` event carried `seq`.
    pub(super) fn turn_of_start(&self, seq: i64) -> Option<u64> {
        self.turn_by_start_seq.get(&seq).copied()
    }

    /// Paths the turn's write and edit calls produced, for file chips.
    pub(super) fn produced(&self, turn: u64) -> Vec<SharedString> {
        let mut paths: Vec<SharedString> = Vec::new();
        for path in self
            .steps(turn)
            .iter()
            // Oracle `deliverablesDefinition`: only a mutation whose result
            // arrived without an error produces its path.
            .filter(|step| !step.awaiting_result && !step.error)
            .filter_map(|step| step.produced.as_ref())
        {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
        paths
    }

    /// A turn started and has not ended.
    pub(super) fn is_running(&self) -> bool {
        self.current.is_some()
    }

    pub(super) fn is_current(&self, turn: u64) -> bool {
        self.current == Some(turn)
    }

    pub(super) fn current_turn(&self) -> Option<u64> {
        self.current
    }

    /// Whether an arriving record can leave the earlier rendered groups alone.
    /// Tool results use the actual call lookup, not the record's turn field.
    pub(super) fn changes_only_turn(&self, event: &Value, turn: u64) -> bool {
        if !self.is_current(turn) { return false; }
        let data = &event["data"];
        match event["type"].as_str() {
            Some("assistant/message" | "assistant/attempt" | "step/start" | "step/end" | "tool/call") => {
                data["turn"].as_u64() == Some(turn)
            }
            Some("tool/result") => {
                let message = &data["message"];
                message.pointer("/source/callId").or_else(|| message.get("toolCallId"))
                    .and_then(Value::as_str)
                    .and_then(|id| self.result_target(id))
                    .is_some_and(|(target, _)| target == turn)
            }
            _ => false,
        }
    }

    fn result_target(&self, call_id: &str) -> Option<(u64, usize)> {
        self.turns.iter().rev().find_map(|(&turn, steps)| {
            steps.iter().rposition(|step| step.call_id.as_deref() == Some(call_id))
                .map(|index| (turn, index))
        })
    }

    pub(super) fn is_running_clipped_turn(&self) -> bool {
        self.leading_turn.is_some() && self.leading_turn == self.current
    }

    /// How long it takes at `now` until the wait since [`Self::asked_at`] is a second longer.
    pub(super) fn to_next_second(&self, now: i64) -> std::time::Duration {
        let started = self.current.and_then(|turn| self.asked_at(turn)).unwrap_or(now);
        std::time::Duration::from_millis(1_000 - (now - started).rem_euclid(1_000) as u64)
    }

    /// The newest turn, once it has ended.
    pub(super) fn settled(&self) -> Option<u64> {
        self.turns.keys().next_back().copied().filter(|_| !self.is_running())
    }

    /// Sequence of the `turn/start` event of `turn`.
    pub(super) fn start_seq(&self, turn: u64) -> Option<i64> {
        self.turn_by_start_seq
            .iter()
            .find_map(|(seq, started)| (*started == turn).then_some(*seq))
    }

    /// Whether the newest turn ended in a failure the user may continue from
    /// (`conversationContinuation`'s `CONTINUABLE_FAILURES`).
    pub(super) fn continuable(&self) -> bool {
        const CONTINUABLE: [&str; 6] = [
            "RATE_LIMIT",
            "SERVER",
            "TIMEOUT",
            "TRANSPORT",
            "EMPTY_RESPONSE",
            "STREAM_CLOSED",
        ];
        let Some(newest) = self.turns.keys().next_back() else {
            return false;
        };
        matches!(
            self.outcomes.get(newest),
            Some(TurnOutcome::Error { code, .. })
                if CONTINUABLE.contains(&code.as_deref().unwrap_or(""))
        )
    }

    pub(super) fn cut_off(&self, turn: u64) -> bool {
        self.cut_off.contains(&turn)
    }

    pub(super) fn outcome(&self, turn: u64) -> Option<&TurnOutcome> {
        self.outcomes.get(&turn)
    }

    /// The messages `turn` ended without reading.
    pub(super) fn unread(&self, turn: u64) -> &[super::queue::Queued] {
        self.unread.get(&turn).map_or(&[], Vec::as_slice)
    }

    /// When `turn` began.
    pub(super) fn began(&self, turn: u64) -> Option<i64> {
        self.started_at.get(&turn).copied()
    }

    /// Trigger of a turn no human message started.
    pub(super) fn trigger(&self, turn: u64) -> Option<&Trigger> {
        self.triggers
            .get(&turn)
            .filter(|_| !self.humans.contains(&turn))
    }

    /// Whether `step` is the context row of the turn's trigger card.
    pub(super) fn is_trigger_step(&self, turn: u64, step: &Step) -> bool {
        step.kind == StepKind::Context
            && self
                .trigger(turn)
                .is_some_and(|trigger| trigger.seq == step.seq)
    }

    pub(super) fn usage(&self, turn: u64) -> Option<&TurnUsage> {
        self.usage.get(&turn)
    }

    /// Every declared file across the retained turns.
    pub(super) fn all_presented(&self) -> impl Iterator<Item = &PresentedFile> {
        self.presented.values().flatten()
    }

    pub(super) fn presented(&self, turn: u64) -> &[PresentedFile] {
        self.presented.get(&turn).map_or(&[], Vec::as_slice)
    }

    pub(super) fn settled_plans(&self, turn: u64) -> &[SubmittedPlan] {
        if self.durations.contains_key(&turn) {
            self.plans.get(&turn).map_or(&[], Vec::as_slice)
        } else {
            &[]
        }
    }

    pub(super) fn duration(&self, turn: u64) -> Option<u64> {
        self.durations.get(&turn).copied()
    }

    pub(super) fn inherited_seq(&self) -> Option<i64> {
        self.inherited_seq
    }

    pub(super) fn steps(&self, turn: u64) -> &[Step] {
        self.turns.get(&turn).map_or(&[], Vec::as_slice)
    }

    /// When the wait for the running `turn` began: with the last message a
    /// person sent into it, or with the turn.
    pub(super) fn asked_at(&self, turn: u64) -> Option<i64> {
        let sent = self.asked_at.filter(|_| self.current == Some(turn));
        sent.or_else(|| self.started_at.get(&turn).copied())
    }
}

/// Done-tense activities of one process group, as the oracle's
/// `processActivity`: tool categories ranked by distinct call count (ties by
/// first appearance). A group whose members are all Context reports one
/// Context category; Context, Thinking and Notice members beside other members
/// add no category, and a group with no tool and a non-Context member reads as
/// plain analysis.
pub(super) fn group_kinds(steps: &[&Step]) -> Vec<StepKind> {
    let mut counts: Vec<(StepKind, usize)> = Vec::new();
    for step in steps {
        if matches!(
            step.kind,
            StepKind::Thinking
                | StepKind::Context
                | StepKind::Notice
                | StepKind::SystemPrompt
        ) {
            continue;
        }
        match counts.iter_mut().find(|(kind, _)| *kind == step.kind) {
            Some((_, count)) => *count += 1,
            None => counts.push((step.kind, 1)),
        }
    }
    if counts.is_empty() {
        let all_context =
            !steps.is_empty() && steps.iter().all(|step| step.kind == StepKind::Context);
        return vec![if all_context {
            StepKind::Context
        } else {
            StepKind::Thinking
        }];
    }
    // Stable sort keeps first appearance among equal counts.
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    counts.into_iter().map(|(kind, _)| kind).collect()
}
