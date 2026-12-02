//! Per-turn process activity from raw Session events: the oracle
//! `StepProcess` rows (context injection, Think, Bash, Read, Edit, …) and the
//! completed-turn summary ("Ran commands, read files, edited files").
//!
//! Tool classification and summary keys mirror the oracle `tool-call-model`
//! (`TOOL_VARIANTS` and `deriveSummary`), as ported in the Leptos client.

use std::collections::{BTreeMap, HashMap};

pub(super) use dsh_client_ui_core::chat::model::TurnTokenUsage as TurnUsage;
use dsh_client_ui_core::chat::turn_usage::{derive_turn_token_usage, last_stream_usage};
use dsh_client_ui_core::conversation::{ConversationAssembler, ConversationNode, Event};
use gpui::SharedString;
use serde_json::Value;

/// Retained turns; older turns lose their step rows, not their transcript or
/// their start sequence, which numbers their rows.
const MAX_TURNS: usize = 64;
/// Retained steps per turn.
const MAX_STEPS: usize = 512;
const PREVIEW_LINES: usize = 24;
const PREVIEW_CHARS: usize = 2000;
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
    Tools,
    /// Lifecycle rows from log events: compaction, retries, jobs, turn failures.
    Notice,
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
            "run_code" => Self::Code,
            "web_search" => Self::WebSearch,
            "web_fetch" => Self::WebFetch,
            "subagent" => Self::Subagents,
            _ if name.starts_with("subagent_") => Self::Subagents,
            "todo_write" | "create_goal" | "update_goal" | "get_goal" => Self::Plan,
            "ask_user_question" | "request_user_input" => Self::Questions,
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
            Self::Tools => "tools",
            Self::Notice => "context",
        }
    }

    /// Title of a group whose latest running work is this activity.
    pub(super) fn live_label_key(self, preparing: bool) -> String {
        let slug = match self {
            Self::Context | Self::Notice => "thinking",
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
            Self::Read | Self::ReadImage | Self::WebFetch => "browse-outline",
            Self::Search => "search-outline",
            Self::Write | Self::Edit => "edit-outline",
            Self::Commands => "api-outline",
            Self::Code => "code-outline",
            Self::WebSearch => "globe-outline",
            Self::Subagents => "agent-preset-outline",
            Self::Plan => "plan-outline",
            Self::Questions => "question-outline",
            Self::Tools => "sparkle",
            Self::Notice => "refresh-outline",
        }
    }
}

/// Locale `(namespace, key)` of a step's row title: Think, Context
/// injection, or the tool card title; `None` names the tool itself.
pub(super) fn row_title(step: &Step) -> Option<(&'static str, &'static str)> {
    let conversation = |key| Some(("conversation", key));
    match step.kind {
        StepKind::Context => Some(("chat", "message.contextInjection")),
        StepKind::Thinking => Some(("chat", "message.think")),
        StepKind::Notice => step.notice.as_ref().map(Notice::title),
        _ => match step.tool.as_ref().map(|tool| tool.as_ref()) {
            Some("bash") => conversation("tool.title.bash"),
            Some("pwsh") => conversation("tool.title.pwsh"),
            Some("read") => conversation("tool.title.read"),
            Some("read_image") => conversation("tool.title.readImage"),
            Some("web_fetch") => conversation("tool.title.webFetch"),
            Some("grep") => conversation("tool.title.grep"),
            Some("glob") => conversation("tool.title.glob"),
            Some("web_search") => conversation("tool.title.webSearch"),
            Some("write") => conversation("tool.title.write"),
            Some("edit") => conversation("tool.title.edit"),
            Some("apply_patch") => conversation("tool.title.applyPatch"),
            Some("run_code") => conversation("tool.title.code"),
            Some("create_goal") => conversation("tool.title.createGoal"),
            Some("get_goal") => conversation("tool.title.getGoal"),
            Some("update_goal") => conversation("tool.title.updateGoal"),
            Some("ask_user_question" | "request_user_input") => conversation("ask.rowTitle"),
            Some("workflow") => conversation("tool.title.workflow"),
            Some("skill" | "use_skill") => Some(("skill", "row.title")),
            Some("job_list" | "job_output" | "job_kill") => Some(("job", "list.aria")),
            Some("subagent" | "subagent_fork") => Some(("settings.subagent", "subagentTitle")),
            Some(_) => None,
            None => conversation("tool.title.generic"),
        },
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
    },
}

impl Notice {
    /// Locale `(namespace, key)` of the row title.
    pub(super) fn title(&self) -> (&'static str, &'static str) {
        match self {
            Self::CompactionRunning | Self::Compacted { .. } | Self::CompactionFailed(_) => {
                ("chat", "message.compaction")
            }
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

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Step {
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
    /// Bash command line, shown on the approval card.
    command: Option<SharedString>,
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
    /// Expansion body: the full reasoning text, or a failed call's error.
    pub(super) detail: Option<SharedString>,
    /// Edit rows: bytes written and `+added -deleted` line counts.
    pub(super) diff: Option<EditDiff>,
}

impl Step {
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
        let mut paragraph_start = true;
        let mut summary = "";
        for line in text.split_inclusive('\n') {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                paragraph_start = true;
            } else if paragraph_start {
                paragraph_start = false;
                if line.ends_with('\n') {
                    summary = trimmed;
                }
            }
        }
        Some(Self {
            kind: StepKind::Thinking,
            tool: None,
            summary: summary.replace("**", "").into(),
            error: false,
            awaiting_result: false,
            preparing: false,
            streaming: true,
            live_detail: SharedString::default(),
            call_id: None,
            command: None,
            produced: None,
            seq: 0,
            rank: 0,
            notice: None,
            parent: None,
            detail: Some(text.to_owned().into()),
            diff: None,
        })
    }

    /// A call whose arguments are still streaming.
    pub(super) fn preparing(name: &str) -> Self {
        Self {
            kind: StepKind::of_tool(name),
            tool: Some(name.to_owned().into()),
            summary: SharedString::default(),
            error: false,
            awaiting_result: true,
            preparing: true,
            streaming: false,
            live_detail: SharedString::default(),
            call_id: None,
            command: None,
            produced: None,
            seq: 0,
            rank: 2,
            notice: None,
            parent: None,
            detail: None,
            diff: None,
        }
    }

    /// Last non-empty paragraph of streaming reasoning, for a group's title.
    fn reasoning_detail(&self) -> SharedString {
        let Some(text) = self.detail.as_ref().filter(|_| self.streaming) else {
            return SharedString::default();
        };
        let mut paragraph: Vec<&str> = Vec::new();
        for line in text.lines().rev() {
            if !line.trim().is_empty() {
                paragraph.push(line);
            } else if !paragraph.is_empty() {
                break;
            }
        }
        paragraph.reverse();
        one_line(&paragraph.join(" ").replace("**", ""))
    }
}

/// Live title of a process group: its latest running call, or thinking.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct LiveTitle {
    pub(super) kind: StepKind,
    pub(super) preparing: bool,
    pub(super) detail: SharedString,
}

pub(super) fn live_title(steps: &[&Step]) -> LiveTitle {
    match steps.iter().rev().find(|step| step.awaiting_result) {
        Some(step) => LiveTitle {
            kind: step.kind,
            preparing: step.preparing,
            detail: step.live_detail.clone(),
        },
        None => LiveTitle {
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
    const KEYS: [&str; 22] = [
        "title", "description", "objective", "task", "task_name", "name", "question", "questions",
        "prompt", "message", "command", "cmd", "queries", "query", "pattern", "url", "uri",
        "file_path", "path", "target", "action", "status",
    ];
    KEYS.iter()
        .filter_map(|key| {
            let text = match args?.get(*key)? {
                Value::String(text) => one_line(text),
                Value::Array(items) if *key == "questions" => items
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
        })
        .next()
        .unwrap_or_else(|| one_line(name))
}

#[test]
fn live_titles_follow_the_latest_running_call() {
    let thinking = Step::live_reasoning("First part\n\n**Now** edit\nthe file").unwrap();
    let title = live_title(&[&thinking]);
    assert_eq!(title.kind, StepKind::Thinking);
    assert_eq!(title.detail.as_ref(), "Now edit the file");
    let call = Step::preparing("bash");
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
    let streaming = Step::live_reasoning(&format!("{long_line}\nMore")).unwrap();
    assert_eq!(streaming.summary.as_ref(), long_line.trim_end());
    assert!(Step::live_reasoning("<signature>unclosed").is_none());
}

/// Size and line counts an edit row shows beside its path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct EditDiff {
    pub(super) bytes: usize,
    pub(super) added: usize,
    pub(super) deleted: usize,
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

fn count_lines(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count().max(1)
    }
}

/// Line counts of an `apply_patch` input: `+`/`-` lines outside file headers.
fn patch_counts(patch: &str) -> (usize, usize) {
    patch.lines().fold((0, 0), |(added, deleted), line| {
        if line.starts_with("+++") || line.starts_with("---") {
            (added, deleted)
        } else if line.starts_with('+') {
            (added + 1, deleted)
        } else if line.starts_with('-') {
            (added, deleted + 1)
        } else {
            (added, deleted)
        }
    })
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

/// Source family glyph and title of a turn trigger (`turn-trigger.ts`).
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Trigger {
    pub(super) title: &'static str,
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
        let text = match data.get("content") {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Array(blocks)) => blocks
                .iter()
                .filter_map(|block| block.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        let source = data.get("source");
        let (title, glyph, compact) = match kind {
            "retry" if text.is_empty() => ("message.continuation.requested", "play-outline", true),
            "retry" => ("message.trigger.request", "context-injection-outline", false),
            "goal" => ("message.trigger.goal", "goal-outline", false),
            "agent-message" => ("message.trigger.agent", "paper-plane-outline", false),
            "team-message" => ("message.trigger.team", "agent-preset-outline", false),
            "subagent-settled" => (
                match source
                    .and_then(|source| source.get("stopReason"))
                    .and_then(Value::as_str)
                {
                    None | Some("") => "message.trigger.subagent",
                    Some("completed") => "message.trigger.subagent.completed",
                    Some("aborted") => "message.trigger.subagent.aborted",
                    Some("error") => "message.trigger.subagent.error",
                    Some("max-tokens") => "message.trigger.subagent.maxTokens",
                    Some("refusal") => "message.trigger.subagent.refusal",
                    Some(_) => "message.trigger.subagent.unknown",
                },
                "users-outline",
                false,
            ),
            "webhook"
                if source
                    .and_then(|source| source.get("provider"))
                    .and_then(Value::as_str)
                    == Some("github") =>
            {
                ("message.trigger.github", "branch-outline", false)
            }
            "webhook" => ("message.trigger.webhook", "globe-outline", false),
            "schedule" => ("message.trigger.schedule", "clock-outline", false),
            "tool-jobs" => ("message.trigger.job", "queue-outline", false),
            "cordis-host-runner" => ("message.trigger.plugin", "cordis-plugin-outline", false),
            "user" | "user-question-reply" => return None,
            _ => ("message.trigger.request", "context-injection-outline", false),
        };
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
        let heading = markdown.trim().strip_prefix('#')?;
        if call_id.is_empty() || !heading.starts_with(char::is_whitespace) {
            return None;
        }
        let title = heading.trim_start().split(['\r', '\n']).next()?;
        (!title.is_empty()).then(|| Self {
            call_id: call_id.to_owned().into(),
            title: title.to_owned().into(),
            markdown: markdown.to_owned().into(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Steering {
    pub turn: u64,
    pub after_process: bool,
    pub batch_start: bool,
}

#[cfg(test)]
#[test]
fn next_step_claim_marks_only_its_first_human_after_process() {
    use serde_json::json;

    let mut activity = Activity::default();
    let message = |id: &str| json!({"id": id, "source": {"kind": "user"}});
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

#[derive(Default)]
struct SteeringInbox {
    pending: Vec<(String, bool)>,
    claimed: std::collections::HashSet<String>,
    first_human: Option<String>,
}

impl SteeringInbox {
    fn splice(&mut self, data: &Value) {
        let Some(start) = data["start"].as_u64().and_then(|n| usize::try_from(n).ok()) else {
            return;
        };
        let removed = data["removedCount"].as_u64().unwrap_or_default();
        let end = start.saturating_add(usize::try_from(removed).unwrap_or(usize::MAX));
        if end > self.pending.len() {
            return;
        }
        let inserted = data["inserted"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|message| {
                let id = message["id"].as_str()?.to_owned();
                let human = message.pointer("/source/kind").and_then(Value::as_str) == Some("user");
                Some((id, human))
            })
            .collect::<Vec<_>>();
        if removed > 0 && data["outcome"] != "canceled" {
            let claimed = self
                .pending
                .splice(start..end, inserted)
                .collect::<Vec<_>>();
            self.first_human = claimed
                .iter()
                .find(|(_, human)| *human)
                .map(|(id, _)| id.clone());
            self.claimed = claimed.into_iter().map(|(id, _)| id).collect();
        } else {
            for (id, _) in &inserted {
                self.claimed.remove(id);
            }
            self.pending.splice(start..end, inserted).for_each(drop);
        }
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
    current: Option<u64>,
    steering_inbox: SteeringInbox,
    queue: super::queue::Queue,
    steering: BTreeMap<i64, Steering>,
    process_evidence: Option<u64>,
}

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

/// Bounded expansion body of a tool result: the first lines and characters.
fn preview(text: &str) -> SharedString {
    let mut out = String::new();
    for (ix, line) in text.lines().take(PREVIEW_LINES).enumerate() {
        if ix > 0 {
            out.push('\n');
        }
        out.push_str(line);
        if out.len() >= PREVIEW_CHARS {
            let cut = (0..=PREVIEW_CHARS)
                .rev()
                .find(|at| out.is_char_boundary(*at))
                .unwrap_or(0);
            out.truncate(cut);
            out.push('…');
            return out.into();
        }
    }
    if text.lines().count() > PREVIEW_LINES {
        out.push_str("\n…");
    }
    out.into()
}

fn result_text(message: &Value) -> String {
    message
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| block.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

impl Step {
    pub(super) fn call_id(&self) -> Option<&str> {
        self.call_id.as_deref()
    }
}

impl Activity {
    /// Messages waiting for the running turn to end.
    pub(super) fn queue(&self) -> &super::queue::Queue {
        &self.queue
    }

    pub(super) fn steering(&self, seq: i64) -> Option<Steering> {
        self.steering.get(&seq).copied()
    }

    pub(super) fn manual_compactions(&self) -> &[ConversationNode] {
        self.manual_compactions.nodes()
    }

    pub(super) fn clear(&mut self) {
        let cwd = self.cwd.take();
        *self = Self {
            cwd,
            ..Self::default()
        };
    }

    /// Workspace root for relative path summaries; set before events fold in.
    pub(super) fn set_cwd(&mut self, cwd: Option<String>) {
        self.cwd = cwd;
    }

    fn steps_mut(&mut self) -> Option<&mut Vec<Step>> {
        let turn = self.current?;
        let steps = self.turns.entry(turn).or_default();
        (steps.len() < MAX_STEPS).then_some(steps)
    }

    /// Fold one raw Session event (`{type, seq, time, data}`).
    pub(super) fn apply(&mut self, event: &Value) {
        let kind = event
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let data = event.get("data").unwrap_or(&Value::Null);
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
        match kind {
            "agent/inbox/spliced" if data["target"] == "next-step" => {
                self.steering_inbox.splice(data);
            }
            "agent/inbox/spliced" if data["target"] == "next-turn" => self.queue.splice(data),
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
                self.turns.entry(turn).or_default();
                while self.turns.len() > MAX_TURNS {
                    if let Some((&oldest, _)) = self.turns.iter().next() {
                        self.turns.remove(&oldest);
                        self.started_at.remove(&oldest);
                        self.triggers.remove(&oldest);
                        self.outcomes.remove(&oldest);
                        self.humans.remove(&oldest);
                        self.usage.remove(&oldest);
                        self.presented.remove(&oldest);
                        self.plans.remove(&oldest);
                        self.durations.remove(&oldest);
                    }
                }
            }
            "turn/end" => {
                let turn = data.get("turn").and_then(Value::as_u64).or(self.current);
                let usage =
                    derive_turn_token_usage(self.usage_events.iter().map(|(kind, data)| (*kind, data)));
                self.usage_events.clear();
                let reason = data.pointer("/reason/kind").and_then(Value::as_str);
                if let Some(turn) = turn {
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
                    // Unanswered calls and a retry still counting down were
                    // abandoned with the turn.
                    if let Some(steps) = self.turns.get_mut(&turn) {
                        for step in steps {
                            step.awaiting_result = false;
                            if let Some(Notice::Retry {
                                started, cancelled, ..
                            }) = &mut step.notice
                                && !*started
                            {
                                *cancelled = true;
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
                self.push_notice(event, Notice::Compacted { items, tokens });
            }
            "compaction/end" => {
                if let Some(error) = data.get("error").filter(|error| !error.is_null()) {
                    let text = error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    self.push_notice(event, Notice::CompactionFailed(text.to_owned()));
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
                        deadline_ms: js_sys::Date::now() as i64 + delay_ms as i64,
                        started: false,
                        cancelled: false,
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
                    if let Some(Notice::Retry { started, .. }) = steps
                        .iter_mut()
                        .rev()
                        .filter_map(|step| step.notice.as_mut())
                        .find(|notice| matches!(notice, Notice::Retry { id: found, .. } if found == id))
                    {
                        *started = true;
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
                if let Some(id) = data["id"].as_str() {
                    self.queue.delivered(id);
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
                        self.humans.insert(turn);
                    }
                    return;
                }
                let Some(source) = source else {
                    return;
                };
                // A waking notice opens a turn no human message claims; it is
                // only a trigger once the turn ends up without human input.
                if let Some(turn) = self.current
                    && let Some(mut trigger) = Trigger::from_message(source, data, time)
                    && !self.triggers.contains_key(&turn)
                {
                    trigger.seq = seq;
                    self.triggers.insert(turn, trigger);
                }
                if let Some(steps) = self.steps_mut() {
                    steps.push(Step {
                        kind: StepKind::Context,
                        tool: None,
                        summary: source.to_owned().into(),
                        error: false,
                        awaiting_result: false,
                        preparing: false,
                        streaming: false,
                        live_detail: SharedString::default(),
                        call_id: None,
                        command: None,
                        produced: None,
                        seq,
                        rank: 0,
                        notice: None,
                        parent: None,
                        detail: None,
                        diff: None,
                    });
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
                let text = data
                    .get("content")
                    .and_then(Value::as_array)
                    .map(|blocks| {
                        blocks
                            .iter()
                            .filter_map(|block| block.get("text").and_then(Value::as_str))
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_default();
                let existing = self.turns.values_mut().rev().find_map(|steps| {
                    steps
                        .iter_mut()
                        .find(|step| step.call_id.as_deref() == Some(call_id))
                });
                if let Some(step) = existing {
                    step.error = failed;
                    step.awaiting_result = !settled;
                    if !text.trim().is_empty() {
                        step.detail = Some(preview(text.trim()));
                    }
                    return;
                }
                let step_kind = StepKind::of_tool(name);
                let raw = data
                    .get("arguments")
                    .map(Value::to_string)
                    .unwrap_or_default();
                let step = Step {
                    kind: step_kind,
                    tool: Some(name.to_owned().into()),
                    summary: tool_summary(step_kind, &raw),
                    error: failed,
                    awaiting_result: !settled,
                    preparing: false,
                    streaming: false,
                    live_detail: live_tool_detail(name, data.get("arguments")),
                    call_id: Some(call_id.to_owned()),
                    command: None,
                    produced: None,
                    seq,
                    rank: 2,
                    notice: None,
                    parent: Some(parent.to_owned()),
                    detail: (!text.trim().is_empty()).then(|| preview(text.trim())),
                    diff: None,
                };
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
                            Step {
                                kind: StepKind::Thinking,
                                tool: None,
                                summary: clip(text).replace("**", "").into(),
                                error: false,
                                awaiting_result: false,
                                preparing: false,
                                streaming: false,
                                live_detail: SharedString::default(),
                                call_id: None,
                                command: None,
                                produced: None,
                                seq: event.get("seq").and_then(Value::as_i64).unwrap_or_default(),
                                rank: 0,
                                notice: None,
                        parent: None,
                                detail: Some(text.trim().to_owned().into()),
                                diff: None,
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
                            let diff = match (name, kind) {
                                ("edit", _) => {
                                    let new = arg("new_string").unwrap_or_default();
                                    Some(EditDiff {
                                        bytes: new.len(),
                                        added: count_lines(new),
                                        deleted: count_lines(arg("old_string").unwrap_or_default()),
                                    })
                                }
                                ("apply_patch", _) => {
                                    let (added, deleted) =
                                        patch_counts(arg("input").unwrap_or_default());
                                    Some(EditDiff {
                                        bytes: arg("input").map_or(0, str::len),
                                        added,
                                        deleted,
                                    })
                                }
                                _ => None,
                            };
                            Step {
                                kind,
                                tool: Some(name.to_owned().into()),
                                summary,
                                detail: None,
                                diff,
                                error: false,
                                awaiting_result: true,
                                preparing: false,
                                streaming: false,
                                live_detail: live_tool_detail(name, args.as_ref()),
                                call_id: block.get("id").and_then(Value::as_str).map(Into::into),
                                command: arg("command").map(clip),
                                produced: matches!(kind, StepKind::Write | StepKind::Edit)
                                    .then(|| arg("path").or_else(|| arg("file_path")))
                                    .flatten()
                                    .map(|path| SharedString::from(path.to_owned())),
                                seq: event.get("seq").and_then(Value::as_i64).unwrap_or_default(),
                                rank: 2,
                                notice: None,
                                parent: None,
                            }
                        }
                        _ => continue,
                    };
                    if let Some(steps) = self.steps_mut() {
                        steps.push(step);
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
                let Some(call_id) = message.get("toolCallId").and_then(Value::as_str) else {
                    return;
                };
                let text = result_text(message);
                for steps in self.turns.values_mut().rev() {
                    if let Some(step) = steps
                        .iter_mut()
                        .rev()
                        .find(|step| step.call_id.as_deref() == Some(call_id))
                    {
                        if !text.trim().is_empty() {
                            if failed {
                                step.summary = clip(&text);
                            }
                            step.detail = Some(preview(text.trim()));
                        }
                        step.error = failed;
                        step.awaiting_result = false;
                        return;
                    }
                }
            }
            _ => {}
        }
    }

    fn push_notice(&mut self, event: &Value, notice: Notice) {
        let seq = event.get("seq").and_then(Value::as_i64).unwrap_or_default();
        if let Some(steps) = self.steps_mut() {
            steps.push(Step {
                kind: StepKind::Notice,
                tool: None,
                summary: SharedString::default(),
                error: notice.is_error(),
                awaiting_result: false,
                preparing: false,
                streaming: false,
                live_detail: SharedString::default(),
                call_id: None,
                command: None,
                produced: None,
                detail: None,
                diff: None,
                seq,
                rank: 1,
                notice: Some(notice),
                parent: None,
            });
        }
    }

    /// Command line of the tool call with `call_id`, if it ran one.
    pub(super) fn command_of(&self, call_id: &str) -> Option<SharedString> {
        self.turns
            .values()
            .rev()
            .flat_map(|steps| steps.iter().rev())
            .find(|step| step.call_id.as_deref() == Some(call_id))
            .and_then(|step| step.command.clone())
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

    pub(super) fn outcome(&self, turn: u64) -> Option<&TurnOutcome> {
        self.outcomes.get(&turn)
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

    pub(super) fn started_at(&self, turn: u64) -> Option<i64> {
        self.started_at.get(&turn).copied()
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
            StepKind::Thinking | StepKind::Context | StepKind::Notice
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
