//! Recorded tool calls and the row each tool draws from them (`ToolRow` and
//! the keyed tool views).
//!
//! A call is immutable: its result replaces the whole record, so equal rows
//! compare by pointer and the derived row is computed once.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use dsh_client_ui_primitives::units::u129b::{
    AnsiLine, terminal_lines_empty, visible_terminal_lines,
};
use dsh_client_ui_primitives::units::u130a::diff_block;
use dsh_client_ui_tool::units::u127a::{
    AskQuestionCardModel, ImageCardModel, LocalizedTerminalCardModel, PlanItemLike, ReadCardModel,
    RunningPhase, RunningToolCall, SearchCardModel, TodoBaseline, TodoItem, ToolArgs,
    ToolCallBlock, ToolCallHead, ToolContentBlock, ToolDetailsModel, ToolError, ToolResultNode,
    ToolRowFileTarget, ToolRowState, ToolRowVariant, TranslateFn, WebCardModelProps,
    assemble_tool_row, format_tool_body, is_background_shell_call,
    is_settled_persistent_shell_call, is_spilled_shell_call, localize_auto_review_denial,
    localize_terminal_card_model, parsed_tool_call, plan_summary, read_call_line,
    terminal_exit_label, terminal_failed, todo_diff_model, tool_row_model,
};
use dsh_client_ui_tool::units::u127d::rows::office_row_model;
use dsh_ui_prelude::{Catalog, Localize};
use gpui::{App, SharedString};
use serde_json::Value;

thread_local! {
    /// Home directory of the connected host, abbreviated to `~` in paths.
    static HOME: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(super) fn set_home(home: Option<String>) {
    HOME.with_borrow_mut(|current| *current = home);
}

struct Record {
    name: String,
    block: ToolCallBlock,
    cwd: Option<String>,
    /// List the preceding `todo_write` left, for this one's comparison.
    previous_todos: Option<Vec<TodoItem>>,
    view: RefCell<Option<(String, Option<String>, Rc<View>)>>,
}

#[derive(Clone)]
pub(super) struct ToolCall(Rc<Record>);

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
    ) -> Self {
        Self(Rc::new(Record {
            name: name.to_owned(),
            block,
            cwd,
            previous_todos,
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
        Self::new(name, block, cwd.map(str::to_owned), None)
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
        Self::new(name, block, cwd.map(str::to_owned), None)
    }

    pub(super) fn settled(&self, settled: Settled<'_>) -> Self {
        let record = &self.0;
        let raw = match &record.block {
            ToolCallBlock::Running(call) => call.args_raw.clone().unwrap_or_default(),
            ToolCallBlock::Result(result) => result
                .call
                .as_ref()
                .map(|call| call.args_raw.clone())
                .unwrap_or_default(),
        };
        let error = settled
            .error
            .and_then(Value::as_object)
            .map(|error| ToolError {
                name: text_of(error.get("name")),
                code: text_of(error.get("code")),
                extra: error
                    .iter()
                    .filter(|(key, _)| !matches!(key.as_str(), "name" | "code"))
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect(),
            });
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
            content: settled
                .content
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(ToolContentBlock::from_value)
                .collect(),
            is_error: settled.is_error,
            error,
            meta: settled.meta.filter(|meta| !meta.is_null()).cloned(),
            sub_calls: Vec::new(),
        });
        Self::new(
            &record.name,
            block,
            record.cwd.clone(),
            settled.previous_todos,
        )
    }

    /// A call its turn ended without answering.
    pub(super) fn interrupted(&self) -> Self {
        self.settled(Settled {
            content: None,
            is_error: true,
            error: Some(&serde_json::json!({ "name": "AbortError", "code": "interrupted" })),
            meta: None,
            seq: 0,
            time: 0,
            previous_todos: None,
        })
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

    /// The row this call draws in the current language.
    pub(super) fn view(&self, cx: &App) -> Rc<View> {
        let locale = cx.global::<Catalog>().locale().code();
        let home = HOME.with_borrow(Clone::clone);
        if let Some((cached, cached_home, view)) = self.0.view.borrow().as_ref()
            && cached == locale
            && *cached_home == home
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
        let mut view = View::derive(&self.0, home.as_deref(), locale, &t);
        if matches!(self.0.name.as_str(), "skill" | "use_skill") {
            view.title = cx.t("skill", "row.title");
            view.glyph = "skill-outline";
        }
        let view = Rc::new(view);
        *self.0.view.borrow_mut() = Some((locale.to_owned(), home, view.clone()));
        view
    }
}

fn text_of(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// What pressing the summary opens.
#[derive(Debug)]
pub(super) enum Link {
    None,
    File { path: String, line: Option<u64> },
    Files(Vec<ToolRowFileTarget>),
    Url(String),
}

/// Expanded content; cards replace the input and output text.
#[derive(Debug)]
pub(super) enum Body {
    Ask(AskQuestionCardModel),
    Terminal {
        model: LocalizedTerminalCardModel,
        lines: Vec<AnsiLine>,
        empty: bool,
        exit: Option<SharedString>,
    },
    Diff {
        rows: Vec<diff_block::DiffRow>,
        /// Files in card order; one shared language names the card.
        paths: Vec<String>,
        failure: Option<SharedString>,
    },
    Read(ReadCardModel),
    Image(ImageCardModel),
    Search(SearchCardModel),
    Web(WebCardModelProps),
    Details(ToolDetailsModel),
    Text {
        program: Option<String>,
        input: Option<SharedString>,
        output: Option<SharedString>,
    },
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
    pub(super) body: Option<Body>,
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

impl View {
    fn derive(record: &Record, home: Option<&str>, locale: &str, t: &TranslateFn<'_>) -> Self {
        let (block, name) = (&record.block, record.name.as_str());
        let cwd = record.cwd.as_deref();
        let mut row = assemble_tool_row(block, name, cwd, home, locale, true, t);
        let shell = matches!(name, "bash" | "pwsh");
        let mut suffix = None;

        if let Some(denial) = tool_row_model(name, block, cwd, home, None).auto_review_denial {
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

        let link = if cue || exit.is_some() {
            Link::None
        } else if let Some(targets) = row
            .file_targets
            .filter(|targets| targets.iter().any(|target| target.file_path.is_some()))
            .filter(|_| row.state == ToolRowState::Ok)
        {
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

        let output = row.output.map(SharedString::from);
        let body = if row.state == ToolRowState::Preparing {
            None
        } else if let Some(ask) = row.ask_question {
            Some(Body::Ask(ask))
        } else if let Some(model) = terminal {
            let lines = visible_terminal_lines(model.card.output.as_deref().unwrap_or_default());
            Some(Body::Terminal {
                empty: terminal_lines_empty(&lines),
                lines,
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
            Some(Body::Image(image))
        } else if let Some(search) = row.search {
            Some(Body::Search(search))
        } else if let Some(web) = row.web {
            Some(Body::Web(web))
        } else if let Some(details) = row.details {
            Some(Body::Details(details))
        } else {
            // A plain command keeps its raw text only where the terminal card
            // cannot represent the result.
            let shown = !shell
                || cue
                || is_background_shell_call(block)
                || is_settled_persistent_shell_call(block)
                || is_spilled_shell_call(block);
            let input = row
                .body_raw
                .as_deref()
                .and_then(|raw| format_tool_body(row.variant, raw));
            let (program, input) = if row.variant == ToolRowVariant::Code {
                (input, None)
            } else {
                (None, input.map(SharedString::from))
            };
            (shown && (program.is_some() || input.is_some() || output.is_some())).then_some(
                Body::Text {
                    program,
                    input,
                    output,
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
            body,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(key: &str, args: &[(&str, String)]) -> String {
        args.iter()
            .fold(key.to_owned(), |text, (_, value)| format!("{text} {value}"))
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
        View::derive(&call.0, None, "en", &keys)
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
        let view = View::derive(&call.interrupted().0, None, "en", &keys);
        assert_eq!(view.state, ToolRowState::Stopped);
        assert_eq!(view.summary.as_ref(), "bash.stopped");
    }
}
