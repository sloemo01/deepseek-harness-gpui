//! Recorded tool calls and the row each tool draws from them (`ToolRow` and
//! the keyed tool views).
//!
//! A call is immutable: its result replaces the whole record, so equal rows
//! compare by pointer and the derived row is computed once.

use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use dsh_client_ui_primitives::units::u129b::AnsiLine;
use dsh_client_ui_primitives::units::u130a::diff_block;
use dsh_experimental_timeline::units::u053b::records::TaskReceipt;
use dsh_client_ui_tool::units::u127a::assembly::assemble_tool_row_header;
use dsh_client_ui_tool::units::u127a::{
    AskQuestionCardModel, ImageCardModel, LocalizedTerminalCardModel, PlanItemLike, ReadCardModel,
    RunningPhase, RunningToolCall, SearchCardModel, TodoBaseline, TodoItem, ToolArgs,
    ToolCallBlock, ToolCallHead, ToolContentBlock, ToolDetailsModel, ToolError, ToolResultNode,
    ToolRowFileTarget, ToolRowState, ToolRowVariant, TranslateFn, WebCardModelProps,
    assemble_tool_row, format_tool_body, is_background_shell_call,
    is_settled_persistent_shell_call, is_statusless_shell_call, localize_auto_review_denial,
    localize_terminal_card_model, parsed_tool_call, plan_summary, read_call_line,
    terminal_exit_label, terminal_failed, todo_diff_model, tool_row_model,
};
use dsh_client_ui_tool::units::u127d::rows::office_row_model;
use dsh_ui_prelude::{Catalog, Localize};
use gpui::{App, SharedString};
use serde_json::Value;

use super::computer_use;
use super::message_images::{Attached, from_result};

thread_local! {
    /// Home directory of the connected host, abbreviated to `~` in paths.
    static HOME: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(super) fn set_home(home: Option<String>) {
    HOME.with_borrow_mut(|current| *current = home);
}

type CachedView = RefCell<Option<(String, Option<String>, Option<&'static str>, Rc<View>)>>;

struct Record {
    /// Another one for every change of a call.
    version: Cell<u64>,
    name: String,
    /// A settled block keeps only the call head and small result facts.
    block: ToolCallBlock,
    /// The same exact-sized event the conversation keeps for history replay.
    result_event: RefCell<Option<Arc<str>>>,
    access: Cell<ResultAccess>,
    /// Checked before narrowing raw result blocks into displayable content.
    protected_result: bool,
    cwd: Option<String>,
    /// List the preceding `todo_write` left, for this one's comparison.
    previous_todos: Option<Vec<TodoItem>>,
    head: CachedView,
    view: CachedView,
}

impl Record {
    fn full_block(&self) -> Cow<'_, ToolCallBlock> {
        let saved = self.result_event.borrow();
        let (Some(raw), ToolCallBlock::Result(head)) = (saved.as_ref(), &self.block) else {
            return Cow::Borrowed(&self.block);
        };
        let Ok(mut event) = serde_json::from_str::<Value>(raw) else {
            return Cow::Borrowed(&self.block);
        };
        let direct = event["type"] == "tool/result";
        let data = &mut event["data"];
        let content = if direct { data.pointer("/message/content") } else { data.get("content") };
        let mut result = head.clone();
        result.content = result_content(content);
        result.error = result_error(data.get("error"));
        result.meta = data.as_object_mut().and_then(|data| data.remove("meta")).filter(|meta| !meta.is_null());
        Cow::Owned(ToolCallBlock::Result(result))
    }
}

#[derive(Clone)]
pub(super) struct ToolCall(Rc<Record>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ResultAccess {
    Present,
    Evicted,
    Loading,
    Failed,
}

fn next_version() -> u64 {
    thread_local!(static LAST: Cell<u64> = const { Cell::new(0) });
    let version = LAST.get() + 1;
    LAST.set(version);
    version
}

impl PartialEq for ToolCall {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for ToolCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ToolCall").field(&self.0.block).finish()
    }
}

/// Fields of a `tool/result` or `tool/ptc-dispatch` event.
pub(super) struct Settled<'a> {
    pub(super) content: Option<&'a Value>,
    pub(super) is_error: bool,
    pub(super) error: Option<&'a Value>,
    pub(super) meta: Option<&'a Value>,
    pub(super) seq: i64,
    pub(super) time: i64,
    pub(super) previous_todos: Option<Vec<TodoItem>>,
}

impl ToolCall {
    fn new(
        name: &str,
        block: ToolCallBlock,
        cwd: Option<String>,
        previous_todos: Option<Vec<TodoItem>>,
        protected_result: bool,
        result_event: Option<Arc<str>>,
    ) -> Self {
        Self(Rc::new(Record {
            version: Cell::new(next_version()),
            name: name.to_owned(),
            block,
            result_event: RefCell::new(result_event),
            access: Cell::new(ResultAccess::Present),
            protected_result,
            cwd,
            previous_todos,
            head: RefCell::default(),
            view: RefCell::default(),
        }))
    }

    /// A call whose arguments are still streaming.
    pub(super) fn preparing(name: &str, args: ToolArgs, cwd: Option<&str>) -> Self {
        let block = ToolCallBlock::Running(RunningToolCall {
            phase: RunningPhase::Preparing,
            call_id: String::new(),
            parent_call_id: None,
            name: name.to_owned(),
            args,
            args_raw: None,
            sub_calls: Vec::new(),
        });
        Self::new(name, block, cwd.map(str::to_owned), None, false, None)
    }

    pub(super) fn started(
        call_id: &str,
        name: &str,
        raw: &str,
        parent: Option<&str>,
        cwd: Option<&str>,
    ) -> Self {
        let block = ToolCallBlock::Running(RunningToolCall {
            phase: RunningPhase::Start,
            call_id: call_id.to_owned(),
            parent_call_id: parent.map(str::to_owned),
            name: name.to_owned(),
            args: ToolArgs::from_text(raw),
            args_raw: Some(raw.to_owned()),
            sub_calls: Vec::new(),
        });
        Self::new(name, block, cwd.map(str::to_owned), None, false, None)
    }

    #[cfg(test)]
    pub(super) fn settled(&self, settled: Settled<'_>) -> Self {
        self.settle(settled, None)
    }

    pub(super) fn settled_from_event(&self, settled: Settled<'_>, event: &Arc<str>) -> Self {
        self.settle(settled, Some(event.clone()))
    }

    fn settle(&self, settled: Settled<'_>, result_event: Option<Arc<str>>) -> Self {
        let record = &self.0;
        let raw = match &record.block {
            ToolCallBlock::Running(call) => call.args_raw.clone().unwrap_or_default(),
            ToolCallBlock::Result(result) => result
                .call
                .as_ref()
                .map(|call| call.args_raw.clone())
                .unwrap_or_default(),
        };
        // Check the original envelope. ToolContentBlock drops unrecognized
        // items, which must not discard a privacy flag on a sibling of an image.
        let protected_result = computer_use::owns(&record.name) && (
            [settled.content, settled.meta, settled.error].into_iter().flatten().any(computer_use::sensitive)
                || settled.content.is_some_and(|content| !content.is_null() && content.as_array().is_none_or(|items| {
                    items.iter().any(|item| !item.get("type").or_else(|| item.get("kind")).is_some_and(Value::is_string))
                }))
        );
        let (content, error, meta) = if result_event.is_some() {
            (Vec::new(), summary_error(settled.error), summary_meta(settled.meta))
        } else {
            (result_content(settled.content), result_error(settled.error),
                settled.meta.filter(|meta| !meta.is_null()).cloned())
        };
        let block = ToolCallBlock::Result(ToolResultNode {
            kind: "tool-result".to_owned(),
            seq: settled.seq,
            time: settled.time,
            call_id: record.block.call_id().to_owned(),
            parent_call_id: record.block.parent_call_id().map(str::to_owned),
            name: record.name.clone(),
            args: record.block.args().clone(),
            call: Some(ToolCallHead {
                name: record.name.clone(),
                args_raw: raw,
            }),
            call_time: None,
            content,
            is_error: settled.is_error,
            error,
            meta,
            sub_calls: Vec::new(),
        });
        Self::new(
            &record.name,
            block,
            record.cwd.clone(),
            settled.previous_todos,
            protected_result,
            result_event,
        )
    }

    /// A call its turn ended without answering.
    pub(super) fn interrupted(&self) -> Self {
        self.settle(Settled {
            content: None,
            is_error: true,
            error: Some(&serde_json::json!({ "name": "AbortError", "code": "interrupted" })),
            meta: None,
            seq: 0,
            time: 0,
            previous_todos: None,
        }, None)
    }

    /// The shell command of this call, or the text it types into a terminal.
    pub(super) fn command(&self) -> Option<String> {
        let raw = match &self.0.block {
            ToolCallBlock::Running(call) => call.args_raw.as_deref()?,
            _ => return None,
        };
        let args: Value = serde_json::from_str(raw).ok()?;
        let key = if self.0.name == "terminal_send" {
            "text"
        } else {
            "command"
        };
        args[key]
            .as_str()
            .filter(|command| !command.is_empty())
            .map(str::to_owned)
    }

    /// The list a successful `todo_write` left.
    pub(super) fn todos(&self) -> Option<Vec<TodoItem>> {
        if self.0.name != "todo_write" || self.0.block.result()?.is_error {
            return None;
        }
        let (_, args) = parsed_tool_call(&self.0.block)?;
        args.get("todos")?
            .as_array()?
            .iter()
            .map(|todo| {
                Some(TodoItem {
                    content: todo["content"].as_str()?.to_owned(),
                    status: todo["status"].as_str()?.to_owned(),
                })
            })
            .collect()
    }

    pub(super) fn call_id(&self) -> &str {
        self.0.block.call_id()
    }

    pub(super) fn result_seq(&self) -> Option<i64> {
        Some(self.0.block.result()?.seq)
    }

    pub(super) fn access(&self) -> ResultAccess {
        self.0.access.get()
    }

    pub(super) fn can_evict_result(&self) -> bool {
        self.access() == ResultAccess::Present && self.0.result_event.borrow().is_some()
            && !matches!(self.name(), "ask_user_question" | "todo_write" | "codex_image_generate" | "codex_sketch")
            && !super::cordis_cards::owns(self.name())
    }

    pub(super) fn evict_result(&self, cx: &App) -> bool {
        if !self.can_evict_result() {
            return false;
        }
        // Preserve the complete header, including classified output and exact
        // diff totals, before giving up its source.
        self.head(cx);
        self.0.result_event.borrow_mut().take();
        self.0.access.set(ResultAccess::Evicted);
        self.release_body();
        self.0.version.set(next_version());
        true
    }

    pub(super) fn begin_result_read(&self, retry: bool) -> bool {
        if self.access() == ResultAccess::Evicted || retry && self.access() == ResultAccess::Failed {
            self.0.access.set(ResultAccess::Loading);
            true
        } else {
            false
        }
    }

    pub(super) fn finish_result_read(&self, raw: Option<Arc<str>>) {
        debug_assert!(self.access() == ResultAccess::Loading);
        self.0.access.set(if raw.is_some() { ResultAccess::Present } else { ResultAccess::Failed });
        *self.0.result_event.borrow_mut() = raw;
        self.0.version.set(next_version());
    }

    /// State, description and localized Auto-review denial of a program call,
    /// for its `ProgramCallRow` header.
    pub(super) fn program_parts(&self, cx: &App) -> (ToolRowState, String, Option<String>) {
        let home = HOME.with_borrow(Clone::clone);
        let model = tool_row_model(
            &self.0.name,
            &self.0.block,
            self.0.cwd.as_deref(),
            home.as_deref(),
            None,
        );
        let t = |key: &str, args: &[(&str, String)]| {
            let args: Vec<(&str, &str)> = args
                .iter()
                .map(|(name, value)| (*name, value.as_str()))
                .collect();
            cx.t_with("conversation", key, &args).to_string()
        };
        let denial = model
            .auto_review_denial
            .as_ref()
            .map(|denial| localize_auto_review_denial(denial, &t).summary);
        (model.state, model.summary, denial)
    }

    /// This call for a plugin that draws its tool's calls, as the chat row `key`.
    pub(super) fn for_plugin(&self, key: &str) -> super::plugin_bridge::ToolCallRow {
        let (call, row) = (self.clone(), key.to_owned());
        super::plugin_bridge::ToolCallRow {
            key: format!("tool:{key}"),
            name: self.0.name.clone(),
            live: !self.0.block.is_result(),
            version: self.0.version.get(),
            read: Rc::new(move || (call.access() == ResultAccess::Present).then(|| call.page_value(&row).to_string())),
        }
    }

    /// The call with the fields the Web client gives a tool's view
    /// (`ToolCallOwnerProps`); `args` is its text, which the page reads.
    fn page_value(&self, row: &str) -> Value {
        let record = &self.0;
        let home = HOME.with_borrow(Clone::clone);
        // A call has no id while its arguments come in.
        let id = Some(record.block.call_id()).filter(|id| !id.is_empty()).unwrap_or(row);
        let mut block = serde_json::json!({ "callId": id, "name": record.name, "subCalls": [] });
        if let Some(parent) = record.block.parent_call_id() {
            block["parentCallId"] = parent.into();
        }
        let full = record.full_block();
        let (phase, args, denied) = match full.as_ref() {
            ToolCallBlock::Running(call) => {
                let phase = if call.phase == RunningPhase::Preparing { "preparing" } else { "start" };
                block["phase"] = phase.into();
                for (name, value) in [("turn", 0), ("step", 0), ("time", 0)] {
                    block[name] = value.into();
                }
                if let Some(raw) = &call.args_raw {
                    block["argsRaw"] = raw.as_str().into();
                }
                (phase, call.args_raw.as_deref().unwrap_or(call.args.source()), false)
            }
            ToolCallBlock::Result(result) => {
                let raw = result.call.as_ref().map_or("", |call| &call.args_raw);
                block["kind"] = "tool-result".into();
                block["seq"] = result.seq.into();
                block["time"] = result.time.into();
                block["call"] = serde_json::json!({ "name": record.name, "argsRaw": raw });
                block["callTime"] = result.call_time.into();
                block["content"] = result.content.iter().map(|item| item.to_value()).collect();
                block["isError"] = result.is_error.into();
                if let Some(error) = &result.error {
                    let mut fields: serde_json::Map<String, Value> = error.extra.clone().into_iter().collect();
                    fields.insert("name".to_owned(), error.name.as_str().into());
                    fields.insert("code".to_owned(), error.code.as_str().into());
                    block["error"] = fields.into();
                }
                if let Some(meta) = &result.meta {
                    block["meta"] = meta.clone();
                }
                let denied = tool_row_model(&record.name, &record.block, record.cwd.as_deref(), home.as_deref(), None)
                    .auto_review_denial
                    .is_some();
                ("result", raw, denied)
            }
        };
        serde_json::json!({
            "callId": id,
            "toolName": record.name,
            "phase": phase,
            "cwd": record.cwd,
            "home": home,
            "args": args,
            "sealed": phase != "preparing",
            "denied": denied,
            "block": block,
        })
    }

    /// The wire tool name.
    pub(super) fn name(&self) -> &str {
        &self.0.name
    }

    /// A temporary block for a card or the plugin wire projection.
    pub(super) fn block(&self) -> Cow<'_, ToolCallBlock> {
        self.0.full_block()
    }

    #[cfg(test)]
    pub(super) fn retained_card_lines(&self) -> usize {
        [&self.0.head, &self.0.view].into_iter().map(|cache| {
            cache.borrow().as_ref().map_or(0, |(_, _, _, view)| match &view.body {
                Some(Body::Read(model)) => model.lines.len(),
                Some(Body::Terminal { lines, .. }) => lines.get().map_or(0, Vec::len),
                Some(Body::Diff { rows, .. }) => rows.len(),
                _ => 0,
            })
        }).sum()
    }

    /// The row this call draws in the current language.
    pub(super) fn view(&self, cx: &App) -> Rc<View> {
        self.cached_view(cx, true, &self.0.view)
    }

    pub(super) fn head(&self, cx: &App) -> Rc<View> {
        self.cached_view(cx, false, &self.0.head)
    }

    pub(super) fn release_body(&self) {
        self.0.view.borrow_mut().take();
    }

    fn cached_view(&self, cx: &App, with_body: bool, cache: &CachedView) -> Rc<View> {
        let locale = cx.global::<Catalog>().locale().code();
        let home = HOME.with_borrow(Clone::clone);
        let platform = (self.name() == "cua").then(|| computer_use::platform(cx)).flatten();
        if let Some((cached, cached_home, cached_platform, view)) = cache.borrow().as_ref()
            && (self.access() != ResultAccess::Present
                || *cached_platform == platform && cached == locale && *cached_home == home)
        {
            return view.clone();
        }
        let t = |key: &str, args: &[(&str, String)]| {
            let args: Vec<(&str, &str)> = args
                .iter()
                .map(|(name, value)| (*name, value.as_str()))
                .collect();
            cx.t_with("conversation", key, &args).to_string()
        };
        let mut view = View::derive_mode(&self.0, home.as_deref(), locale, &t, platform, with_body);
        if matches!(self.0.name.as_str(), "skill" | "use_skill") {
            view.title = cx.t("skill", "row.title");
            view.glyph = "skill-outline";
        }
        let view = Rc::new(view);
        *cache.borrow_mut() = Some((locale.to_owned(), home, platform, view.clone()));
        view
    }
}

fn text_of(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn result_content(content: Option<&Value>) -> Vec<ToolContentBlock> {
    content.and_then(Value::as_array).into_iter().flatten().filter_map(ToolContentBlock::from_value).collect()
}

fn result_error(error: Option<&Value>) -> Option<ToolError> {
    let error = error?.as_object()?;
    Some(ToolError {
        name: text_of(error.get("name")),
        code: text_of(error.get("code")),
        extra: error.iter().filter(|(key, _)| !matches!(key.as_str(), "name" | "code"))
            .map(|(key, value)| (key.clone(), value.clone())).collect(),
    })
}

fn summary_error(error: Option<&Value>) -> Option<ToolError> {
    let error = error?.as_object()?;
    let name = text_of(error.get("name"));
    let code = text_of(error.get("code"));
    let mut extra = std::collections::BTreeMap::new();
    if name == "AutoReviewDeniedError" && code == "AUTO_REVIEW_DENIED"
        && let Some(reason) = error.get("reason").and_then(Value::as_str)
    {
        extra.insert("reason".into(), reason.into());
    }
    Some(ToolError { name, code, extra })
}

fn summary_meta(meta: Option<&Value>) -> Option<Value> {
    let meta = meta?.as_object()?;
    let facts: serde_json::Map<_, _> = ["path", "stopped", "offset", "totalLines", "exitCode"]
        .into_iter().filter_map(|key| {
            let value = meta.get(key)?;
            (!value.is_array() && !value.is_object()).then(|| (key.to_owned(), value.clone()))
        }).collect();
    (!facts.is_empty()).then_some(Value::Object(facts))
}

/// What pressing the summary opens.
#[derive(Debug)]
pub(super) enum Link {
    None,
    File { path: String, line: Option<u64> },
    /// One inline list. Its paths become links only after a successful result.
    Files(Vec<ToolRowFileTarget>),
    Url(String),
}

/// Expanded content; cards replace the input and output text.
#[derive(Debug)]
pub(super) enum Body {
    Ask(AskQuestionCardModel),
    Terminal {
        model: LocalizedTerminalCardModel,
        /// Parsed when the card first shows.
        lines: OnceCell<Vec<AnsiLine>>,
        exit: Option<SharedString>,
    },
    Diff {
        rows: Vec<diff_block::DiffRow>,
        /// Files in card order; one shared language names the card.
        paths: Vec<String>,
        failure: Option<SharedString>,
    },
    Read(ReadCardModel),
    Image {
        model: ImageCardModel,
        pictures: Rc<[Attached]>,
    },
    Search(SearchCardModel),
    Web(WebCardModelProps),
    Details(ToolDetailsModel),
    /// A protocol `cua` call, direct or nested. Format arguments only on expansion.
    Action {
        raw: Option<SharedString>,
        input: OnceCell<SharedString>,
        output: Option<SharedString>,
        pictures: Rc<[Attached]>,
    },
    /// A computer-use call: its screenshots, then what the driver reported.
    Computer {
        pictures: Rc<[Attached]>,
        output: Option<SharedString>,
    },
    /// The Timeline tool card of `timeline_tasks` (`tool.call.toolview`).
    Timeline(TaskReceipt),
    Text {
        program: Option<String>,
        input: Option<SharedString>,
        output: Option<SharedString>,
        pictures: Rc<[Attached]>,
    },
}

impl Body {
    /// The pictures an opened row shows.
    #[cfg(test)]
    pub(super) fn pictures(&self) -> &[Attached] {
        match self {
            Self::Image { pictures, .. }
            | Self::Action { pictures, .. }
            | Self::Computer { pictures, .. }
            | Self::Text { pictures, .. } => pictures,
            _ => &[],
        }
    }
}

#[derive(Debug)]
pub(super) struct View {
    pub(super) title: SharedString,
    pub(super) strong_title: bool,
    pub(super) glyph: &'static str,
    pub(super) state: ToolRowState,
    pub(super) summary: SharedString,
    /// Summary while open, when it differs.
    pub(super) open_summary: Option<SharedString>,
    pub(super) suffix: Option<SharedString>,
    /// Exit status of a command that ended badly.
    pub(super) exit: Option<SharedString>,
    pub(super) link: Link,
    /// Added and removed lines.
    pub(super) totals: Option<(usize, usize)>,
    pub(super) expandable: bool,
    pub(super) pictured: bool,
    pub(super) body: Option<Body>,
}

/// The saved task receipt of a `timeline_tasks` result, when the Host sent one.
fn timeline_receipt(block: &ToolCallBlock) -> Option<TaskReceipt> {
    let result = block.result()?;
    if result.is_error {
        return None;
    }
    let meta = result.meta.as_ref()?;
    serde_json::from_value(meta.get("timeline")?.clone()).ok()
}

/// Tools whose arguments only repeat what the row and its card already show.
fn hides_input(name: &str, single_file: bool) -> bool {
    single_file
        || matches!(
            name,
            "edit"
                | "write"
                | "apply_patch"
                | "grep"
                | "glob"
                | "read"
                | "read_image"
                | "web_search"
                | "web_fetch"
        )
}

fn glyph(name: &str, variant: ToolRowVariant) -> &'static str {
    match name {
        "todo_write" => "checklist-outline",
        "web_search" => "globe-outline",
        "web_fetch" | "office_render" | "office_convert" | "office_recalculate" => "browse-outline",
        "ask_user_question" | "request_user_input" => "question-outline",
        "subagent"
        | "subagent_fork"
        | "list_subagent_models"
        | "spawn_teammate"
        | "list_agents"
        | "send_message"
        | "session_send_message"
        | "interrupt_agent"
        | "wait_agent" => "users-outline",
        "workflow" | "ralph" => "branch-outline",
        "lsp" => "search-outline",
        _ if name.starts_with("schedule_") => "clock-outline",
        _ if name.ends_with("_goal") => "goal-outline",
        _ if name.starts_with("cordis_") => "cordis-plugin-outline",
        _ if name.starts_with("terminal_") => "code-outline",
        _ if name.starts_with("session_") => "search-outline",
        _ if name.starts_with("job_") || name.starts_with("team_task_") => "checklist-outline",
        _ => match variant {
            ToolRowVariant::Search => "search-outline",
            ToolRowVariant::Read => "browse-outline",
            ToolRowVariant::Bash => "api-outline",
            ToolRowVariant::Write | ToolRowVariant::Edit => "edit-outline",
            ToolRowVariant::Code => "code-outline",
            ToolRowVariant::Others => "sparkle",
        },
    }
}

/// First line of a subagent's description, or of its prompt.
fn task_summary(block: &ToolCallBlock) -> String {
    ["description", "prompt"]
        .iter()
        .filter_map(|key| block.args().text(key))
        .map(|text| {
            text.trim_start()
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned()
        })
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

/// What a workflow says it does. DSH's own tool has that in an argument, that
/// of Claude Code in the literal `meta` at the start of the script.
fn workflow_about(args: &serde_json::Map<String, Value>) -> Option<String> {
    if let Some(about) = args.get("meta").and_then(|meta| meta["description"].as_str()) {
        return Some(about.to_owned());
    }
    let (_, meta) = args.get("script")?.as_str()?.split_once("meta")?;
    let (_, rest) = meta.split_once("description")?;
    let (_, value) = rest.split_once(':')?;
    let mut value = value.trim_start().chars();
    let quote = value.next().filter(|sign| "'\"`".contains(*sign))?;
    let mut about = String::new();
    while let Some(sign) = value.next() {
        match sign {
            '\\' => about.extend(value.next()),
            _ if sign == quote => return Some(about).filter(|about| !about.is_empty()),
            _ => about.push(sign),
        }
    }
    None
}

/// Size of the text an edit or write carries, rounded up.
fn kilobytes(block: &ToolCallBlock) -> Option<usize> {
    let lengths: Vec<usize> = ["content", "old_string", "new_string", "input"]
        .iter()
        .filter_map(|key| block.args().string_length(key))
        .collect();
    (!lengths.is_empty()).then(|| lengths.iter().sum::<usize>().div_ceil(1024))
}

fn fetch_failure(code: &str) -> Option<&'static str> {
    Some(match code {
        "WEB_FETCH_DNS_FAILED" => "tool.webFetch.failure.dns",
        "WEB_FETCH_CONNECTION_REFUSED" => "tool.webFetch.failure.refused",
        "WEB_FETCH_CONNECTION_TIMEOUT" => "tool.webFetch.failure.connectionTimeout",
        "WEB_FETCH_CERTIFICATE_INVALID" => "tool.webFetch.failure.certificate",
        "WEB_FETCH_CONNECTION_INTERRUPTED" => "tool.webFetch.failure.interrupted",
        "WEB_FETCH_NETWORK_UNREACHABLE" => "tool.webFetch.failure.unreachable",
        "WEB_FETCH_NETWORK_ERROR" => "tool.webFetch.failure.network",
        _ => return None,
    })
}

/// "1/3 completed · current item", and how many more items run beside it.
fn todo_summary(block: &ToolCallBlock, t: &TranslateFn<'_>) -> Option<(String, usize)> {
    let (_, args) = parsed_tool_call(block)?;
    let items: Vec<PlanItemLike> = args
        .get("todos")?
        .as_array()?
        .iter()
        .map(|item| {
            item.is_object().then(|| PlanItemLike {
                content: item["content"].as_str().map(str::to_owned),
                status: item["status"].as_str().map(str::to_owned),
                active_form: None,
            })
        })
        .collect::<Option<_>>()?;
    let (done, total, active, extra) = plan_summary(&items);
    let head = t(
        "todo.completed",
        &[("done", done.to_string()), ("total", total.to_string())],
    );
    Some(match active {
        Some(active) => (format!("{head} · {active}"), extra),
        None => (head, extra),
    })
}

/// The rc.4 action card shows a name and size, never a serialized image or
/// its attachment reference. Text is already part of the saved transcript.
fn action_output(result: &ToolResultNode, locale: &str) -> String {
    let mut parts = Vec::new();
    for item in &result.content {
        if item.kind == "image" {
            let Some(image) = &item.attachment else { continue };
            let name = image["name"].as_str().or_else(|| image["attachmentId"].as_str()).unwrap_or_default();
            let size = computer_use::copy::text(locale, "row.imageSize", &[
                ("width", &image["width"].to_string()), ("height", &image["height"].to_string()),
                ("bytes", &image["bytes"].to_string()),
            ]);
            parts.push(format!("{name} ({size})"));
        } else if let Some(text) = &item.text {
            parts.push(text.clone());
        } else if item.attachment.is_none() {
            if let Ok(text) = serde_json::to_string_pretty(&item.to_value()) {
                parts.push(text);
            }
        }
    }
    if parts.is_empty() && let Some(error) = &result.error {
        parts.push(format!("{}: {}", error.name, error.code));
    }
    parts.join("\n")
}

impl View {
    /// Both protocols must pass the same gate before deriving *any* displayed
    /// arguments, summaries, generic details, inspection links or image sources.
    fn computer(
        record: &Record, block: &ToolCallBlock, locale: &str, platform: Option<&str>, denied: bool, with_body: bool,
    ) -> Self {
        use computer_use::copy::text;
        let name = record.name.as_str();
        let (state, raw) = match block {
            ToolCallBlock::Running(call) => (
                if call.phase == RunningPhase::Preparing { ToolRowState::Preparing } else { ToolRowState::Running },
                call.args_raw.as_deref(),
            ),
            ToolCallBlock::Result(result) => {
                let state = if result.error.as_ref().is_some_and(|error| error.code == "interrupted") {
                    ToolRowState::Stopped
                } else if result.is_error || denied {
                    ToolRowState::Error
                } else {
                    ToolRowState::Ok
                };
                (state, result.call.as_ref().map(|call| call.args_raw.as_str()))
            }
        };
        let args = raw.and_then(|raw| serde_json::from_str::<Value>(raw).ok());
        let safe = !denied && !record.protected_result && args.as_ref().is_some_and(|args| {
            args.is_object() && !computer_use::sensitive(args)
                && (name != "cua" || (args["method"].as_str().is_some_and(|method| !method.is_empty())
                    && args.get("params").is_none_or(Value::is_object)))
        });
        if !safe {
            // A completed method can still provide a static localized label
            // while streaming. Never include literals or held modifiers here.
            let (title, glyph) = if name == "cua" {
                let method = block.args().complete("method").then(|| block.args().text("method")).flatten();
                let clean = ToolArgs::from_text(serde_json::json!({"method":method}).to_string());
                let (title, _, glyph, _) = computer_use::action(&clean, locale, platform);
                (title, glyph)
            } else {
                (computer_use::title(name, locale).unwrap_or_default().to_owned(), computer_use::glyph(name))
            };
            let summary = match state {
                ToolRowState::Stopped => text(locale, "row.stopped", &[]),
                ToolRowState::Error => text(locale, "row.failed", &[]),
                _ => String::new(),
            };
            return Self {
                title: title.into(), strong_title: false, glyph, state, summary: summary.into(),
                open_summary: None, suffix: None, exit: None, link: Link::None, totals: None,
                expandable: false, pictured: false, body: None,
            };
        }
        let result = block.result();
        if name != "cua" {
            let title = computer_use::title(name, locale).unwrap_or_default();
            let summary = match state {
                ToolRowState::Stopped => text(locale, "row.stopped", &[]),
                ToolRowState::Error => text(locale, "row.failed", &[]),
                _ => computer_use::summary(name, args.as_ref().and_then(Value::as_object),
                    result.and_then(|result| result.meta.as_ref()), Some(locale)),
            };
            let pictures = if state == ToolRowState::Ok { result_pictures(result) } else { Rc::from([]) };
            let pictured = !pictures.is_empty();
            let has_text = result.is_some_and(|r| r.content.iter().any(|item| item.text.is_some()));
            let expandable = pictured || has_text;
            let body = (expandable && with_body).then(|| {
                let output = has_text.then(|| result.into_iter().flat_map(|r| &r.content)
                    .filter_map(|item| item.text.as_deref()).collect::<Vec<_>>().join("\n").into());
                Body::Computer { pictures, output }
            });
            return Self {
                title: title.into(), strong_title: false, glyph: computer_use::glyph(name), state,
                summary: summary.into(), open_summary: None, suffix: None, exit: None, link: Link::None,
                totals: None, expandable, pictured, body,
            };
        }
        let (title, detail, glyph, screenshot) = computer_use::action(block.args(), locale, platform);
        let output = if with_body || state == ToolRowState::Error {
            result.map(|r| action_output(r, locale)).unwrap_or_default()
        } else { String::new() };
        let summary = match state {
            ToolRowState::Preparing => String::new(),
            ToolRowState::Stopped => text(locale, "row.stopped", &[]),
            ToolRowState::Error => match output.lines().next().unwrap_or_default() {
                "" => text(locale, "row.failed", &[]),
                reason => text(locale, "row.failedWith", &[("reason", reason)]),
            },
            _ => detail,
        };
        let expandable = state != ToolRowState::Preparing && (raw.is_some() || !output.is_empty());
        let pictures = if screenshot && state == ToolRowState::Ok { result_pictures(result) } else { Rc::from([]) };
        let pictured = expandable && !pictures.is_empty();
        let body = (expandable && with_body).then(|| {
            Body::Action {
                raw: raw.map(|raw| SharedString::from(raw.to_owned())), input: OnceCell::new(), pictures,
                output: (!output.is_empty()).then(|| output.into()),
            }
        });
        Self {
            title: title.into(), strong_title: false, glyph, state, summary: summary.into(),
            open_summary: None, suffix: None, exit: None, link: Link::None, totals: None,
            expandable, pictured, body,
        }
    }

    #[cfg(test)]
    fn derive(record: &Record, home: Option<&str>, locale: &str, t: &TranslateFn<'_>, platform: Option<&str>) -> Self {
        Self::derive_mode(record, home, locale, t, platform, true)
    }

    fn derive_mode(
        record: &Record, home: Option<&str>, locale: &str, t: &TranslateFn<'_>, platform: Option<&str>, with_body: bool,
    ) -> Self {
        let full = record.full_block();
        let (block, name) = (full.as_ref(), record.name.as_str());
        let cwd = record.cwd.as_deref();
        let denial = tool_row_model(name, &record.block, cwd, home, None).auto_review_denial;
        if computer_use::owns(name) {
            return Self::computer(record, block, locale, platform, denial.is_some(), with_body);
        }
        let mut row = if with_body { assemble_tool_row(block, name, cwd, home, locale, true, t) }
            else { assemble_tool_row_header(block, name, cwd, home, locale, t) };
        let shell = matches!(name, "bash" | "pwsh");
        let mut suffix = None;

        if let Some(denial) = denial {
            let denial = localize_auto_review_denial(&denial, t);
            row.body_raw = None;
            row.output = Some(denial.output);
            row.error_summary = Some(denial.summary);
        }
        if hides_input(name, row.file_path.is_some()) {
            row.body_raw = None;
        }
        if row.state == ToolRowState::Ok && row.terminal.as_ref().is_some_and(terminal_failed) {
            row.state = ToolRowState::Error;
        }

        match name {
            "edit" | "write" | "apply_patch" => {
                suffix = kilobytes(block)
                    .filter(|_| !row.summary.is_empty())
                    .map(|size| t("tool.preparing.content", &[("kilobytes", size.to_string())]));
            }
            "read" | "read_image" => row.file_path_line = read_call_line(block),
            "timeline_tasks" => {
                row.title = dsh_experimental_timeline::units::u057c::copy::translate(
                    locale, "taskUpdate", &[],
                );
            }
            "grep" => row.title = t("tool.title.grep", &[]),
            "glob" => row.title = t("tool.title.glob", &[]),
            "web_search" => row.title = t("tool.title.webSearch", &[]),
            "office_render" | "office_convert" | "office_recalculate" => {
                let (title, summary, path) = office_row_model(name, block, cwd, home);
                row.title = t(title, &[]);
                row.summary = summary;
                row.file_path = path;
                row.body_raw = None;
                // Page images flatten to JSON references, which are not shown.
                if let Some(result) = block.result() {
                    let text: Vec<&str> = result
                        .content
                        .iter()
                        .filter(|content| content.kind == "text")
                        .filter_map(|content| content.text.as_deref())
                        .collect();
                    row.output = (!text.is_empty()).then(|| text.join("\n"));
                }
            }
            "web_fetch" => {
                row.title = t("tool.title.webFetch", &[]);
                if let Some(key) = block
                    .result()
                    .and_then(|result| result.error.as_ref())
                    .and_then(|error| fetch_failure(&error.code))
                {
                    row.error_summary = Some(t(key, &[]));
                }
            }
            "subagent" | "subagent_fork" => {
                row.summary = task_summary(block);
                if let Some(details) = &mut row.details {
                    details.expanded_summary = Some(row.summary.clone());
                }
            }
            "workflow" => {
                let args = parsed_tool_call(block).map(|(_, args)| args);
                if let Some(about) = args.as_ref().and_then(workflow_about) {
                    row.summary = about;
                }
            }
            "wait_agent" => {
                if let Some(summary) = row
                    .details
                    .as_ref()
                    .and_then(|details| details.summary.clone())
                {
                    row.title = summary;
                }
                row.summary = String::new();
            }
            "todo_write" => {
                let baseline = TodoBaseline {
                    todos: record.previous_todos.clone(),
                };
                let diff = todo_diff_model(block, Some(&baseline), false, t);
                let mut parts = Vec::new();
                row.details = diff.map(|(details, summary)| {
                    parts.extend(summary);
                    details
                });
                if let Some((summary, extra)) = todo_summary(block, t) {
                    row.summary = summary;
                    if extra > 0 {
                        parts.push(format!("+{extra}"));
                    }
                }
                suffix = (!parts.is_empty()).then(|| parts.join(" · "));
            }
            "lsp" | "cordis_inspect" => {
                let args = parsed_tool_call(block).map(|(_, args)| args);
                let operation = args
                    .as_ref()
                    .and_then(|args| args.get("operation"))
                    .and_then(Value::as_str);
                let key = match (name, operation) {
                    ("lsp", Some("goToDefinition")) => Some("tool.title.findDefinition"),
                    ("lsp", Some("findReferences")) => Some("tool.title.findReferences"),
                    ("lsp", Some("goToImplementation")) => Some("tool.title.findImplementation"),
                    ("lsp", Some("hover")) => Some("tool.title.hoverSymbol"),
                    ("lsp", _) => None,
                    _ if args.as_ref().is_some_and(|args| args.contains_key("query")) => {
                        Some("tool.title.queryRuntime")
                    }
                    _ => Some("tool.title.inspectProviders"),
                };
                if let Some(key) = key {
                    row.title = t(key, &[]);
                }
            }
            _ => {}
        }
        if let Some(details) = row
            .details
            .as_ref()
            .filter(|details| details.summary.is_none())
            && !matches!(
                name,
                "todo_write" | "wait_agent" | "subagent" | "subagent_fork"
            )
        {
            let named = details
                .items
                .first()
                .and_then(|item| item.title.clone())
                .or_else(|| details.empty.clone());
            row.summary = named.unwrap_or(row.summary);
        }

        let exit: Option<SharedString> =
            terminal_exit_label(row.terminal.as_ref(), t).map(Into::into);
        let terminal = row
            .terminal
            .as_ref()
            .map(|terminal| localize_terminal_card_model(terminal, t));
        let normal = terminal
            .as_ref()
            .and_then(|terminal| terminal.description.clone())
            .unwrap_or_else(|| row.summary.clone());
        let summary = match row.state {
            ToolRowState::Error if exit.is_none() => {
                row.error_summary.clone().unwrap_or_else(|| normal.clone())
            }
            ToolRowState::Stopped if shell => t("bash.stopped", &[]),
            _ => normal,
        };
        let cue = matches!(row.state, ToolRowState::Error | ToolRowState::Stopped);
        let open_summary = row
            .details
            .as_ref()
            .filter(|_| row.state != ToolRowState::Error)
            .and_then(|details| details.expanded_summary.clone())
            .filter(|open| *open != summary)
            .map(SharedString::from);

        let hunks: Option<Vec<diff_block::DiffHunk>> = row.diff.as_ref().map(|diff| {
            diff.card
                .diffs
                .iter()
                .map(|hunk| {
                    diff_block::DiffHunk::new(
                        hunk.path.clone(),
                        hunk.old_text.clone(),
                        hunk.new_text.clone(),
                    )
                })
                .collect()
        });
        let totals = hunks
            .as_ref()
            .filter(|_| !cue)
            .map(|hunks| diff_block::diff_totals(hunks));

        let pictures = if row.state == ToolRowState::Ok && !record.protected_result {
            result_pictures(block.result())
        } else { Rc::from([]) };
        // A row that holds its picture opens it in place, wherever it is
        // clicked; the file is linked beside the picture.
        let link = if cue || exit.is_some() || (row.image.is_some() && !pictures.is_empty()) {
            Link::None
        } else if let Some(targets) = row.file_targets {
            Link::Files(targets)
        } else if let Some(path) = row.file_path {
            Link::File {
                path,
                line: row.file_path_line.map(|line| line as u64),
            }
        } else if let Some(url) = row.href {
            Link::Url(url)
        } else {
            Link::None
        };

        let receipt = (row.state != ToolRowState::Preparing && row.ask_question.is_none())
            .then(|| timeline_receipt(block)).flatten();
        // A plain command keeps its raw text only where no terminal card can represent it.
        let shown = !shell || cue || is_background_shell_call(block)
            || is_settled_persistent_shell_call(block) || is_statusless_shell_call(block);
        let input = row.body_raw.as_deref().filter(|raw| !raw.is_empty());
        let structured = row.ask_question.is_some() || receipt.is_some() || terminal.is_some()
            || hunks.is_some() || row.read.is_some() || row.image.is_some() || row.search.is_some()
            || row.web.is_some() || row.details.is_some();
        let expandable = row.state != ToolRowState::Preparing
            && (structured || shown && (input.is_some() || row.output.is_some() || !pictures.is_empty()));
        let pictured = expandable && !pictures.is_empty()
            && (!structured || row.image.is_some() && row.ask_question.is_none() && receipt.is_none());
        let output = row.output.map(SharedString::from);
        let body = if !with_body || !expandable {
            None
        } else if let Some(ask) = row.ask_question {
            Some(Body::Ask(ask))
        } else if let Some(receipt) = receipt {
            Some(Body::Timeline(receipt))
        } else if let Some(model) = terminal {
            Some(Body::Terminal {
                lines: OnceCell::new(),
                exit: exit.clone(),
                model,
            })
        } else if let Some(hunks) = hunks {
            Some(Body::Diff {
                rows: diff_block::build_rows(&hunks),
                paths: hunks.into_iter().map(|hunk| hunk.path).collect(),
                failure: output.filter(|_| row.state == ToolRowState::Error),
            })
        } else if let Some(read) = row.read {
            Some(Body::Read(read))
        } else if let Some(image) = row.image {
            Some(Body::Image { model: image, pictures })
        } else if let Some(search) = row.search {
            Some(Body::Search(search))
        } else if let Some(web) = row.web {
            Some(Body::Web(web))
        } else if let Some(details) = row.details {
            Some(Body::Details(details))
        } else {
            let input = input.and_then(|raw| format_tool_body(row.variant, raw));
            let (program, input) = if row.variant == ToolRowVariant::Code {
                (input, None)
            } else {
                (None, input.map(SharedString::from))
            };
            (shown
                && (program.is_some()
                    || input.is_some()
                    || output.is_some()
                    || !pictures.is_empty()))
            .then_some(
                Body::Text {
                    program,
                    input,
                    output,
                    pictures,
                },
            )
        };

        Self {
            title: row.title.into(),
            strong_title: name.starts_with("cordis_"),
            glyph: glyph(name, row.variant),
            state: row.state,
            summary: summary.into(),
            open_summary,
            suffix: suffix.filter(|_| !cue).map(Into::into),
            exit,
            link,
            totals,
            expandable,
            pictured,
            body,
        }
    }
}

fn result_pictures(result: Option<&ToolResultNode>) -> Rc<[Attached]> {
    let blocks: Vec<_> = result.into_iter().flat_map(|r| &r.content)
        .filter(|item| item.kind == "image").map(ToolContentBlock::to_value).collect();
    from_result(&blocks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(key: &str, args: &[(&str, String)]) -> String {
        args.iter()
            .fold(key.to_owned(), |text, (_, value)| format!("{text} {value}"))
    }

    /// Heap bytes of a value apart from the slot that holds the value itself.
    fn json_heap(value: &Value) -> usize {
        match value {
            Value::String(text) => text.capacity(),
            Value::Array(items) => items.capacity() * std::mem::size_of::<Value>()
                + items.iter().map(json_heap).sum::<usize>(),
            Value::Object(fields) => fields.iter().map(|(key, value)| {
                std::mem::size_of::<(String, Value)>() + key.capacity() + json_heap(value)
            }).sum(),
            _ => 0,
        }
    }

    /// The buffers and nodes retained by this read-only fixture, including a painted card.
    fn retained_read_bytes(turn: &super::super::composer::Turn) -> usize {
        let events = turn.events.capacity() * std::mem::size_of::<super::super::history::Entry>()
            + turn.events.iter().map(|saved| saved.raw.len() + 2 * std::mem::size_of::<usize>()).sum::<usize>();
        let steps = turn.activity.steps(1);
        let calls = steps.iter().map(|step| {
            let call = step.call.as_ref().unwrap();
            let record = &*call.0;
            let result = record.block.result().unwrap();
            let content = result.content.capacity() * std::mem::size_of::<ToolContentBlock>()
                + result.content.iter().filter_map(|item| item.text.as_ref()).map(String::capacity).sum::<usize>();
            let card = record.view.borrow().as_ref().map_or(0, |(_, _, _, view)| {
                let Some(Body::Read(read)) = &view.body else { panic!("the fixture painted a read card") };
                std::mem::size_of::<View>() + read.label.capacity()
                    + read.lines.capacity() * std::mem::size_of_val(&read.lines[0])
                    + read.lines.iter().map(|line| line.text.capacity()).sum::<usize>()
            });
            std::mem::size_of::<Record>() + record.name.capacity() + result.name.capacity()
                + result.call_id.capacity() + result.args.source().len()
                + result.call.as_ref().map_or(0, |head| head.args_raw.capacity() + head.name.capacity())
                + step.summary.len() + step.live_detail.len() + step.call_id().map_or(0, str::len)
                + content + result.meta.as_ref().map_or(0, json_heap) + card
        }).sum::<usize>();
        events + std::mem::size_of_val(steps) + calls
    }

    #[test]
    fn a_chat_retains_one_copy_of_each_read_result() {
        use super::super::composer::Turn;
        use serde_json::json;
        let mut turn = Turn::new();
        let keep = |turn: &mut Turn, event: Value| turn.fold_record(&event);
        let line = "The test fixture contains ordinary file text. ".repeat(2);
        let lines: Vec<_> = (1..=50).map(|number| json!({"number": number, "text": line})).collect();
        let body = (1..=50).map(|n| format!("{n}: {line}")).collect::<Vec<_>>().join("\n");
        let content = format!("<path>/work/test.txt</path>\n<type>file</type>\n<content>\n{body}\n</content>");
        keep(&mut turn, json!({"seq": 0, "time": 0, "type": "turn/start", "data": {"turn": 1}}));
        for n in 0..300 {
            let id = format!("read-{n}");
            keep(&mut turn, json!({"seq": n * 2 + 1, "type": "assistant/message", "data": {"turn": 1, "message": {
                "content": [{"type": "tool-call", "id": id, "name": "read", "arguments": {"file_path": "test.txt"}}]
            }}}));
            keep(&mut turn, json!({"seq": n * 2 + 2, "type": "tool/result", "data": {"turn": 1, "message": {
                "source": {"callId": id}, "content": [{"type": "text", "text": content}]
            }, "meta": {"path": "/work/test.txt", "offset": 1, "totalLines": 50, "lines": lines}}}));
        }
        assert_eq!(turn.activity.steps(1).len(), 300);
        for (n, step) in turn.activity.steps(1).iter().enumerate() {
            let shared = step.call.as_ref().unwrap().0.result_event.borrow();
            assert!(Arc::ptr_eq(shared.as_ref().unwrap(), &turn.events[2 * n + 2].raw));
        }
        let last = turn.activity.steps(1).last().unwrap().call.as_ref().unwrap();
        let painted = View::derive(&last.0, None, "en", &keys, None);
        assert!(matches!(&painted.body, Some(Body::Read(card)) if card.lines.len() == 50));
        *last.0.view.borrow_mut() = Some(("en".into(), None, None, Rc::new(painted)));
        let log_bytes: usize = turn.events.iter().map(|saved| saved.raw.len()).sum();
        let retained = retained_read_bytes(&turn);
        eprintln!("retained {retained} bytes for {log_bytes} bytes of events");
        assert!(retained * 10 <= log_bytes * 13, "retained {retained} bytes for {log_bytes} bytes of events");
    }

    fn result(name: &str, args: Value, text: &str, is_error: bool, meta: Value) -> View {
        let content = serde_json::json!([{ "type": "text", "text": text }]);
        let call = ToolCall::started("c1", name, &args.to_string(), None, Some("/work")).settled(
            Settled {
                content: Some(&content),
                is_error,
                error: None,
                meta: Some(&meta),
                seq: 2,
                time: 2,
                previous_todos: None,
            },
        );
        View::derive(&call.0, None, "en", &keys, None)
    }

    #[test]
    fn a_workflow_says_what_it_does_and_not_how_its_script_begins() {
        let summary = |args: Value| {
            let call = ToolCall::started("c1", "workflow", &args.to_string(), None, None);
            View::derive(&call.0, None, "en", &keys, None).summary
        };
        let script = r#"export const meta = {
  name: 'look',
  description: 'Look at the parser\'s errors',
}
phase('Look')"#;
        assert_eq!(
            summary(serde_json::json!({ "script": script })),
            "Look at the parser's errors"
        );
        let own = serde_json::json!({
            "script": "phase('Look')", "meta": { "name": "look", "description": "Look around" },
        });
        assert_eq!(summary(own), "Look around");
        // A saved workflow is called by its name.
        assert_eq!(summary(serde_json::json!({ "name": "review" })), "review");
        let without = serde_json::json!({ "script": "phase('Look')\nmore" });
        assert_eq!(summary(without), "phase('Look')");
    }

    #[test]
    fn a_plugin_gets_a_call_the_way_the_web_client_gives_it() {
        let running = ToolCall::started("c1", "render_ui", r#"{"title":"Plan"}"#, None, Some("/work"));
        let value = running.page_value("row");
        assert_eq!(
            [&value["callId"], &value["phase"], &value["block"]["phase"], &value["args"], &value["cwd"]],
            ["c1", "start", "start", r#"{"title":"Plan"}"#, "/work"]
        );
        assert!(value["sealed"].as_bool().unwrap() && value["block"].get("meta").is_none());
        let content = serde_json::json!([{ "type": "text", "text": "shown" }]);
        let meta = serde_json::json!({ "title": "Plan" });
        let done = running.settled(Settled {
            content: Some(&content),
            is_error: false,
            error: None,
            meta: Some(&meta),
            seq: 7,
            time: 9,
            previous_todos: None,
        });
        let value = done.page_value("row");
        let block = &value["block"];
        assert_eq!([&value["phase"], &block["kind"]], ["result", "tool-result"]);
        assert_eq!((&block["meta"], &block["content"], block["seq"].as_u64()), (&meta, &content, Some(7)));
        assert_eq!(block["call"]["argsRaw"], r#"{"title":"Plan"}"#);
        assert_eq!((value["denied"].as_bool(), block["isError"].as_bool()), (Some(false), Some(false)));
        assert_ne!(done.0.version, running.0.version, "the page hears of the result");
    }

    #[test]
    fn journal_backed_results_keep_the_existing_plugin_json_bytes() {
        use serde_json::json;
        let meta: Value = serde_json::from_str(r#"{"z":2.5,"a":[-0.0,9007199254740993],"test":1.0}"#).unwrap();
        let error = json!({"message": "fixture", "code": "TEST", "info": {"q":1.0, "p":-0.0}, "name": "Error"});
        let content = json!([
            {"type":"text", "text":"fixture", "z":{"foo":1.5, "bar":1.0}, "a":-0.0},
            {"kind":"image", "attachment":{"height":10,"width":20,"attachmentId":"fixture"}}
        ]);
        for (kind, data) in [
            ("tool/result", json!({"error": error, "meta": meta, "message": {"content": content}})),
            ("tool/ptc-dispatch", json!({"error": error, "meta": meta, "content": content})),
        ] {
            let raw = Arc::from(json!({"seq": 7, "time": 8, "type": kind, "data": data}).to_string());
            let head = ToolCall::started("c1", "render_ui", r#"{"text":"fixture"}"#, Some("parent"), None);
            let settled = || Settled { content: Some(&content), is_error: true, error: Some(&error),
                meta: Some(&meta), seq: 7, time: 8, previous_todos: None };
            let old = head.settled(settled());
            let shared = head.settled_from_event(settled(), &raw);
            assert_eq!((shared.for_plugin("row").read)(), (old.for_plugin("row").read)());
            assert!(shared.0.block.result().unwrap().content.is_empty());
        }
    }

    #[test]
    fn a_saved_sensitive_result_is_checked_before_discarding_its_json_tree() {
        use serde_json::json;
        let content = json!([
            {"type":"image", "attachment":{"attachmentId":"fixture"}},
            {"type": null, "private": {"sensitive": true}}
        ]);
        let raw = Arc::from(json!({"seq": 3, "type": "tool/ptc-dispatch", "data": {"content": content}}).to_string());
        let call = ToolCall::started("c1", "cua", r#"{"method":"screenshot"}"#, Some("program"), None)
            .settled_from_event(Settled { content: Some(&content), is_error: false, error: None,
                meta: None, seq: 3, time: 3, previous_todos: None }, &raw);
        assert!(call.0.protected_result);
        let view = View::derive(&call.0, None, "en", &keys, None);
        assert!(view.body.is_none());
        assert!(matches!(view.link, Link::None));
    }

    #[test]
    fn a_failing_command_keeps_its_description_beside_the_exit_status() {
        let view = result(
            "bash",
            serde_json::json!({ "command": "exit 3", "description": "Fail" }),
            "(no output)\n[exit code: 3]",
            false,
            serde_json::json!({ "cwd": "/work" }),
        );
        assert_eq!(view.state, ToolRowState::Error);
        assert_eq!(view.summary.as_ref(), "Fail");
        assert_eq!(view.exit.as_ref().map(|exit| exit.as_ref()), Some("terminal.exitCode 3"));
        assert!(matches!(view.body, Some(Body::Terminal { .. })));
    }

    #[test]
    fn header_facts_match_the_opened_cards_without_their_content() {
        use serde_json::json;
        let terminal = json!([{"type":"text", "text":"fixture output\n[exit code: 3]"}]);
        let diff = json!({"path":"/work/a.py", "diffs":[{"path":"/work/a.py", "oldText":"a", "newText":"a\nb"}]});
        let pictured = json!([{"type":"image", "attachment":{"attachmentId":"fixture"}}]);
        for (name, args, content, meta) in [
            ("bash", r#"{"command":"exit 3","description":"Fail"}"#, &terminal, None),
            ("edit", r#"{"file_path":"a.py","old_string":"a","new_string":"a\nb"}"#,
                &Value::Null, Some(&diff)),
            ("fixture", "{}", &pictured, None),
        ] {
            let call = ToolCall::started("test", name, args, None, Some("/work")).settled(Settled {
                content: Some(content), is_error: false, error: None, meta, seq: 1, time: 1, previous_todos: None,
            });
            let head = View::derive_mode(&call.0, None, "en", &keys, None, false);
            let open = View::derive(&call.0, None, "en", &keys, None);
            assert!(head.body.is_none() && open.body.is_some() && head.expandable);
            assert_eq!((&head.title, &head.summary, &head.exit, head.totals, head.state),
                (&open.title, &open.summary, &open.exit, open.totals, open.state));
            assert_eq!(head.pictured, open.body.as_ref().is_some_and(|body| !body.pictures().is_empty()));
        }
    }

    #[test]
    fn an_opened_step_holds_the_pictures_of_its_result() {
        let content = serde_json::json!([
            { "type": "text", "text": "<path>/work/a.png</path>\n<type>image</type>\n<content>\nimage/png, 800x600px, 9 bytes\n</content>" },
            { "type": "image", "attachment": { "attachmentId": "a1", "mediaType": "image/png", "bytes": 9, "width": 800, "height": 600 } },
        ]);
        let view = |name: &str, args: &str, is_error| {
            let meta = serde_json::json!({ "path": "/work/a.png" });
            let call = ToolCall::started("c1", name, args, None, Some("/work")).settled(Settled {
                content: Some(&content),
                is_error,
                error: None,
                meta: Some(&meta),
                seq: 2,
                time: 2,
                previous_todos: None,
            });
            View::derive(&call.0, None, "en", &keys, None)
        };
        let read = view("read_image", r#"{"file_path":"a.png"}"#, false);
        let Some(Body::Image { pictures, .. }) = &read.body else { panic!("{:?}", read.body) };
        assert_eq!(pictures.len(), 1);
        assert!(matches!(read.link, Link::None), "a click on the name opens the row");
        let other = view("mcp__browser__shot", r#"{"tab":1}"#, false);
        let Some(Body::Text { pictures, .. }) = &other.body else { panic!("{:?}", other.body) };
        assert_eq!(pictures.len(), 1);
        assert_eq!(other.body.as_ref().map(|body| body.pictures().len()), Some(1));
        let failed = view("mcp__browser__shot", r#"{"tab":1}"#, true);
        assert!(!matches!(&failed.body, Some(Body::Text { pictures, .. }) if !pictures.is_empty()));
    }

    #[test]
    fn a_computer_use_row_shows_the_application_and_its_screenshot() {
        let content = serde_json::json!([
            { "type": "text", "text": "[0] window" },
            { "type": "image", "attachment": { "attachmentId": "a1", "mediaType": "image/jpeg", "bytes": 9, "width": 800, "height": 600 } },
        ]);
        let call = ToolCall::started("c1", "cua_driver_native__get_window_state", r#"{"pid":1,"window_id":2}"#, None, None)
            .settled(Settled {
                content: Some(&content),
                is_error: false,
                error: None,
                meta: Some(&serde_json::json!({ "application": "Notes" })),
                seq: 2,
                time: 2,
                previous_todos: None,
            });
        let view = View::derive(&call.0, None, "en", &keys, None);
        assert_eq!((view.title.as_ref(), view.summary.as_ref()), ("Read window", "Notes"));
        let Some(Body::Computer { pictures, output }) = view.body else { panic!("{:?}", view.body) };
        assert_eq!((pictures.len(), output.as_ref().map(AsRef::as_ref)), (1, Some("[0] window")));
    }

    #[test]
    fn cua_direct_and_program_children_share_disclosure_and_localized_outcomes() {
        let raw = r#"{"method":"click","params":{"mouseButton":"right","clickCount":2}}"#;
        let direct = ToolCall::started("a", "cua", raw, None, None);
        let child = ToolCall::started("b", "cua", raw, Some("program"), None);
        assert_eq!(child.block().parent_call_id(), Some("program"));
        assert!(super::super::program_call::is_program("cua_run_code"));
        let view = |call: &ToolCall| View::derive(&call.0, None, "en", &keys, None);
        let original = view(&direct);
        let nested = view(&child);
        assert_eq!(original.title, nested.title);
        assert_eq!(original.glyph, "cursor-outline");
        assert_eq!(original.title.as_ref(), computer_use::copy::text("en", "action.rightDoubleClick", &[]).as_str());
        assert!(matches!(nested.body, Some(Body::Action { ref input, .. }) if input.get().is_none()));
        let stopped = view(&child.interrupted());
        assert_eq!(stopped.state, ToolRowState::Stopped);
        assert_eq!(stopped.summary.as_ref(), "Stopped");
        let failed = result("cua", serde_json::json!({"method":"click"}), "No match\nmore", true, Value::Null);
        assert_eq!(failed.summary.as_ref(), "Failed: No match");
    }

    #[test]
    fn cua_preparing_and_sensitive_calls_do_not_expose_arguments() {
        let partial = ToolCall::preparing("cua", ToolArgs::from_text(r#"{"method":"cl"#), None);
        let view = View::derive(&partial.0, None, "en", &keys, None);
        assert_eq!(view.title.as_ref(), "Computer use");
        assert!(view.body.is_none() && view.summary.is_empty());
        let hidden = result("cua", serde_json::json!({"method":"typeText","params":{"text":"sample","secure":true}}), "sample", false, Value::Null);
        assert!(hidden.body.is_none() && hidden.summary.is_empty());
    }

    #[test]
    fn protected_or_malformed_computer_calls_never_offer_echoes_or_screenshots() {
        let content = serde_json::json!([
            {"type":"text","text":"synthetic echo"},
            {"type":"image","attachment":{"attachmentId":"fixture"}},
        ]);
        let native = "cua_driver_native__type_text";
        for (name, raw, meta, marked, failed) in [
            (native, r#"{"text":"synthetic echo","secure":true}"#, Value::Null, false, false),
            (native, r#"{"text":"synthetic echo"# , Value::Null, false, true),
            (native, r#"{"text":"synthetic echo"}"#, serde_json::json!({"redacted":true}), false, false),
            (native, r#"{"text":"synthetic echo","subRole":"axSECURETextField"}"#, Value::Null, false, false),
            (native, "{}", Value::Null, true, false),
            ("cua", r#"{"method":"screenshot"}"#, Value::Null, true, false),
            ("cua", r#"{"method":"screenshot","params":[]}"#, Value::Null, false, false),
            ("cua", r#"{"method":"screenshot"}"#, serde_json::json!({"sensitive":true}), false, true),
        ] {
            let mut blocks = content.clone();
            if marked { blocks[0]["sensitive"] = Value::Bool(true); }
            let call = ToolCall::started("c", name, raw, Some("program"), None).settled(Settled {
                content: Some(&blocks), is_error: failed, error: None, meta: Some(&meta),
                seq: 1, time: 1, previous_todos: None,
            });
            let view = View::derive(&call.0, None, "en", &keys, None);
            assert_eq!(view.summary.as_ref(), if failed { "Failed" } else { "" });
            assert!(view.body.is_none() && view.open_summary.is_none());
            assert!(matches!(view.link, Link::None));
        }
    }

    #[test]
    fn cua_only_successful_screenshots_offer_the_stored_gallery() {
        let content = serde_json::json!([{"type":"image","attachment":{"attachmentId":"a1","name":"sample.png","mediaType":"image/png","bytes":9,"width":8,"height":6}}]);
        for (method, is_error, count) in [("screenshot", false, 1), ("screenshot", true, 0), ("getState", false, 0)] {
            let raw = serde_json::json!({"method":method}).to_string();
            let call = ToolCall::started("c", "cua", &raw, Some("program"), None).settled(Settled {
                content: Some(&content), is_error, error: None, meta: None, seq: 2, time: 2, previous_todos: None,
            });
            let view = View::derive(&call.0, None, "en", &keys, None);
            let Some(Body::Action { pictures, output, .. }) = view.body else { panic!("no action body") };
            assert_eq!(pictures.len(), count);
            assert_eq!(output.expect("attachment description"), "sample.png (8x6px, 9 bytes)");
        }
    }

    #[test]
    fn an_edit_links_its_file_and_counts_changed_lines() {
        let view = result(
            "edit",
            serde_json::json!({ "file_path": "a.py", "old_string": "x", "new_string": "y\nz" }),
            "updated",
            false,
            serde_json::json!({
                "path": "/work/a.py",
                "diffs": [{ "path": "/work/a.py", "oldText": "x", "newText": "y\nz" }],
            }),
        );
        assert_eq!(view.totals, Some((2, 1)));
        assert!(matches!(view.link, Link::File { ref path, .. } if path == "/work/a.py"));
        assert!(matches!(view.body, Some(Body::Diff { .. })));
    }

    #[test]
    fn searches_and_fetches_have_their_own_titles() {
        for (name, title) in [
            ("grep", "tool.title.grep"),
            ("glob", "tool.title.glob"),
            ("web_search", "tool.title.webSearch"),
            ("web_fetch", "tool.title.webFetch"),
        ] {
            let view = result(name, serde_json::json!({}), "", false, Value::Null);
            assert_eq!(view.title.as_ref(), title);
        }
    }

    #[test]
    fn an_abandoned_call_reads_as_stopped() {
        let call = ToolCall::started("c1", "bash", r#"{"command":"sleep 9"}"#, None, None);
        let view = View::derive(&call.interrupted().0, None, "en", &keys, None);
        assert_eq!(view.state, ToolRowState::Stopped);
        assert_eq!(view.summary.as_ref(), "bash.stopped");
    }
}
