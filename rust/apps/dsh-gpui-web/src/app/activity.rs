//! Per-turn process activity from raw Session events: the oracle
//! `StepProcess` rows (context injection, Think, Bash, Read, Edit, …) and the
//! completed-turn summary ("Ran commands, read files, edited files").
//!
//! Tool classification and summary keys mirror the oracle `tool-call-model`
//! (`TOOL_VARIANTS` and `deriveSummary`), as ported in the Leptos client.

use std::collections::{BTreeMap, HashMap};

use gpui::SharedString;
use serde_json::Value;

/// Retained turns; older turns lose their step rows, not their transcript.
const MAX_TURNS: usize = 64;
/// Retained steps per turn.
const MAX_STEPS: usize = 64;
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

/// Tense of an activity label: running now, about to run, or finished.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tense {
    Live,
    Prepare,
    Done,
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

    /// `chat` key of this activity's label in one tense. Thinking has no
    /// prepare form and falls back to "Preparing tool calls".
    pub(super) fn label_key(self, tense: Tense) -> String {
        match (tense, self) {
            (Tense::Live, _) => format!("message.stepProcess.{}", self.slug()),
            (Tense::Prepare, Self::Thinking | Self::Context | Self::Notice) => {
                "message.stepProcess.prepare.tools".to_owned()
            }
            (Tense::Prepare, _) => format!("message.stepProcess.prepare.{}", self.slug()),
            (Tense::Done, _) => format!("message.stepProcess.done.{}", self.slug()),
        }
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

/// Row title for one step: Think, Context injection, or the tool card title.
/// Titles of tools whose oracle rows are not in the generic title table.
fn tool_label(name: &str) -> Option<SharedString> {
    let label = match name {
        "skill" | "use_skill" => "Skill",
        "workflow" => "Workflow",
        "subagent" | "subagent_fork" => "Subagent",
        "job_list" | "job_output" | "job_kill" => "Jobs",
        _ => return None,
    };
    Some(label.into())
}

pub(super) fn row_title(step: &Step) -> (&'static str, &'static str) {
    match step.kind {
        StepKind::Context => ("chat", "message.contextInjection"),
        StepKind::Thinking => ("chat", "message.think"),
        _ => match step.tool.as_ref().map(|tool| tool.as_ref()) {
            Some("bash" | "pwsh") => ("conversation", "tool.title.bash"),
            Some("read" | "read_image" | "web_fetch") => ("conversation", "tool.title.read"),
            Some("grep" | "glob" | "web_search") => ("conversation", "tool.title.search"),
            Some("write") => ("conversation", "tool.title.write"),
            Some("edit") => ("conversation", "tool.title.edit"),
            Some("apply_patch") => ("conversation", "tool.title.applyPatch"),
            Some("run_code") => ("conversation", "tool.title.code"),
            _ => ("conversation", "tool.title.generic"),
        },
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
        [first, second] => t(
            "message.stepProcess.joinTwo",
            &[("first", first), ("second", &lower(second))],
        ),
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
    call_id: Option<String>,
    /// Bash command line, shown on the approval card.
    command: Option<SharedString>,
    /// File a write or edit call produced, as the model spelled it.
    produced: Option<SharedString>,
    /// Session event sequence and block rank (reasoning < text < tool call)
    /// that order this step against interim replies.
    pub(super) seq: i64,
    pub(super) rank: u8,
    /// Row title overriding the tool-derived one (lifecycle notices, skills).
    pub(super) label: Option<SharedString>,
    /// Expansion body: the full reasoning text, or a failed call's error.
    pub(super) detail: Option<SharedString>,
    /// Edit rows: bytes written and `+added -deleted` line counts.
    pub(super) diff: Option<EditDiff>,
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
    pub(super) added: u64,
    pub(super) deleted: u64,
}

#[derive(Default)]
pub(super) struct Activity {
    /// `workspace/changes` sequence per turn, and its fetched file list.
    changes_seq: HashMap<u64, i64>,
    changes: HashMap<u64, Vec<ChangedFile>>,
    turns: BTreeMap<u64, Vec<Step>>,
    /// Workspace root that path summaries display relative to.
    cwd: Option<String>,
    turn_by_start_seq: HashMap<i64, u64>,
    started_at: HashMap<u64, i64>,
    current: Option<u64>,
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

impl Activity {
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
        match kind {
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
                        self.turn_by_start_seq.retain(|_, turn| *turn != oldest);
                    }
                }
            }
            "turn/end" => {
                let reason = data.pointer("/reason/kind").and_then(Value::as_str);
                let notice = match reason {
                    Some("max-tokens" | "length") => {
                        Some(("Max tokens", "The reply hit the output limit", true))
                    }
                    Some("error") => Some(("Turn error", "The turn ended with an error", true)),
                    _ => None,
                };
                if let Some((label, summary, error)) = notice {
                    self.push_notice(event, label, summary, error);
                }
                self.current = None;
            }
            "compaction/start" => {
                self.push_notice(event, "Compaction", "Compacting context…", false)
            }
            "compaction/summary" => {
                let tokens = data
                    .get("shadowedTokenCount")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                self.push_notice(
                    event,
                    "Compaction",
                    &format!("Compacted {tokens} tokens"),
                    false,
                );
            }
            "compaction/end" => {
                if let Some(error) = data.get("error").filter(|error| !error.is_null()) {
                    let text = error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("Compaction failed");
                    self.push_notice(event, "Compaction", text, true);
                }
            }
            "llm/retry" => {
                let retry = data.get("retry").and_then(Value::as_u64).unwrap_or(0);
                let max = data.get("maxRetries").and_then(Value::as_u64);
                let delay = data.get("delayMs").and_then(Value::as_u64).unwrap_or(0);
                let cause = data
                    .pointer("/failure/message")
                    .and_then(Value::as_str)
                    .unwrap_or("request failed");
                let attempt = max.map_or_else(|| retry.to_string(), |max| format!("{retry}/{max}"));
                self.push_notice(
                    event,
                    "Retrying request",
                    &format!("attempt {attempt} in {delay} ms · {cause}"),
                    false,
                );
            }
            "job/registered" => {
                let label = data.get("label").and_then(Value::as_str).unwrap_or("job");
                self.push_notice(event, "Job", &format!("started · {label}"), false);
            }
            "job/settled" => {
                let label = data.get("label").and_then(Value::as_str).unwrap_or("job");
                let status = data
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("completed");
                self.push_notice(
                    event,
                    "Job",
                    &format!("{status} · {label}"),
                    status == "failed",
                );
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
                let source = data.pointer("/source/kind").and_then(Value::as_str);
                if let Some(source) =
                    source.filter(|source| !matches!(*source, "user" | "user-question-reply"))
                    && let Some(steps) = self.steps_mut()
                {
                    steps.push(Step {
                        kind: StepKind::Context,
                        tool: None,
                        summary: source.to_owned().into(),
                        error: false,
                        call_id: None,
                        command: None,
                        produced: None,
                        seq: event.get("seq").and_then(Value::as_i64).unwrap_or_default(),
                        rank: 0,
                        label: None,
                        detail: None,
                        diff: None,
                    });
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
                                summary: clip(text),
                                error: false,
                                call_id: None,
                                command: None,
                                produced: None,
                                seq: event.get("seq").and_then(Value::as_i64).unwrap_or_default(),
                                rank: 0,
                                label: None,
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
                                call_id: block.get("id").and_then(Value::as_str).map(Into::into),
                                command: arg("command").map(clip),
                                produced: matches!(kind, StepKind::Write | StepKind::Edit)
                                    .then(|| arg("path").or_else(|| arg("file_path")))
                                    .flatten()
                                    .map(|path| SharedString::from(path.to_owned())),
                                seq: event.get("seq").and_then(Value::as_i64).unwrap_or_default(),
                                rank: 2,
                                label: tool_label(name),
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
                        return;
                    }
                }
            }
            _ => {}
        }
    }

    fn push_notice(&mut self, event: &Value, label: &str, summary: &str, error: bool) {
        let seq = event.get("seq").and_then(Value::as_i64).unwrap_or_default();
        if let Some(steps) = self.steps_mut() {
            steps.push(Step {
                kind: StepKind::Notice,
                tool: None,
                summary: clip(summary),
                error,
                call_id: None,
                command: None,
                produced: None,
                detail: None,
                diff: None,
                seq,
                rank: 1,
                label: Some(label.to_owned().into()),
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

    pub(super) fn steps(&self, turn: u64) -> &[Step] {
        self.turns.get(&turn).map_or(&[], Vec::as_slice)
    }

    pub(super) fn started_at(&self, turn: u64) -> Option<i64> {
        self.started_at.get(&turn).copied()
    }

    /// Activity of the newest step in the running turn, defaulting to thinking.
    pub(super) fn live_kind(&self, turn: u64) -> StepKind {
        self.steps(turn)
            .iter()
            .rev()
            .find(|step| step.kind != StepKind::Context)
            .map_or(StepKind::Thinking, |step| step.kind)
    }
}

/// Done-tense activities of one process group: ranked by distinct tool-call
/// count (ties by first appearance); thinking and context are named only when
/// no tool ran.
pub(super) fn group_kinds(steps: &[&Step]) -> Vec<StepKind> {
    let mut counts: Vec<(StepKind, usize)> = Vec::new();
    let tools = steps.iter().any(|step| {
        !matches!(
            step.kind,
            StepKind::Thinking | StepKind::Context | StepKind::Notice
        )
    });
    for step in steps {
        if tools
            && matches!(
                step.kind,
                StepKind::Thinking | StepKind::Context | StepKind::Notice
            )
        {
            continue;
        }
        match counts.iter_mut().find(|(kind, _)| *kind == step.kind) {
            Some((_, count)) => *count += 1,
            None => counts.push((step.kind, 1)),
        }
    }
    // Stable sort keeps first appearance among equal counts.
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    counts.into_iter().map(|(kind, _)| kind).collect()
}
