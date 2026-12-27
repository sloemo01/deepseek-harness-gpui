//! The five model-facing Timeline tools.
//!
//! Port of `installTools` in `packages/experimental/timeline/src/tools.ts`. Each
//! definition keeps the oracle's name, description, parameter shorthand tree,
//! output schema, call card, and error text; execution delegates to the
//! behaviour library in `units::u053a` over the session-scoped store so the
//! model-visible text and the durable log cannot diverge.

use std::sync::{Arc, Mutex};

use dsh_core_agent::Agent;
use dsh_core_tools::units::u022a::{ToolRegistration, ToolRegistry};
use dsh_core_tools::units::u022b::{
    BoxFuture, ContentBlock, DefineToolOptions, ExecuteFn, GenericCallView, HarnessError,
    IsConcurrencySafeFn, PresentCallFn, RenderFn, ToolCallKind, ToolCallView, ToolDefinition,
    ToolRunContext, define_tool,
};
use dsh_prelude::serde_json::{Value, json};

use super::storage::TimelineService;
use crate::units::u053a::{TimelineReadArgs, TimelineStore, TimelineToolRuntime};
use crate::units::u053b::{Config, TaskPatch, TimelineError, Tree, prioritized_tasks};

/// The tool that starts and selects task trees.
pub const TREE_TOOL: &str = "timeline_tree";
/// The tool that patches tasks.
pub const TASKS_TOOL: &str = "timeline_tasks";
/// The tool that lists remaining work.
pub const PULL_TOOL: &str = "timeline_pull";
/// The tool that reads plans, reports, and discussions.
pub const READ_TOOL: &str = "timeline_read";
/// The tool that saves one discussion reply.
pub const REPLY_TOOL: &str = "timeline_reply";

/// Every planning tool this row registers, in registration order.
pub const PLANNING_TOOLS: [&str; 5] = [TREE_TOOL, TASKS_TOOL, PULL_TOOL, READ_TOOL, REPLY_TOOL];

const TREE_DESCRIPTION: &str = "Start and select a new task tree, or select an existing tree for \
     the goal. Add or edit tasks with timeline_tasks.";

const TASKS_DESCRIPTION_HEAD: &str = "Patch tasks in one tree. Send parents and children in the \
     same batch when adding a branch. Groups derive status and progress from their leaves. The \
     batch is atomic and omitted tasks and fields stay unchanged.";

const PULL_DESCRIPTION: &str = "Check what remains before closing the current goal. Returns \
     active or pending leaves in priority order, or blocked leaves if none are runnable. Paused \
     leaves are counted but never suggested.";

const READ_DESCRIPTION: &str = "Read the selected plan, its discussions, and up to three recent \
     reports. Filter by task for details or status for a short leaf list. Read a report or \
     discussion by ID with report or annotation alone.";

const REPLY_DESCRIPTION: &str = "Save one reply after addressing a discussion. For pause or \
     continue, record the requested state on affected leaves before confirming it, or reply with \
     the blocker. A reply alone leaves task state unchanged.";

/// Renderer shared by every tool: the single `content` string.
fn text_render() -> Arc<RenderFn> {
    Arc::new(|_args: &Value, value: &Value| {
        let content = value
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or_default();
        Ok(vec![ContentBlock::text_block(content.to_owned())])
    })
}

fn output_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": { "content": { "type": "string", "required": true } },
    })
}

fn task_output_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "content": { "type": "string", "required": true },
            "receipt": { "type": "json", "required": true },
        },
    })
}

fn tree_parameters() -> Value {
    json!({
        "action": { "type": "string", "required": true, "enum": ["start", "select"] },
        "id": {
            "type": "string",
            "description": "Existing tree ID. Required for select. The host assigns IDs on start.",
        },
        "title": {
            "type": "string",
            "description": "For start only. Required short goal label, usually 2–5 words, at most 120 characters.",
        },
        "description": {
            "type": "string",
            "description": "For start only. Optional purpose, at most 320 characters.",
        },
    })
}

fn task_parameters() -> Value {
    json!({
        "tree": {
            "type": "string",
            "description": "Existing tree ID. Defaults to the selected tree. The write selects this tree.",
        },
        "tasks": {
            "type": "array",
            "required": true,
            "description": "Nonempty batch. New tasks need id and title; updates need id and changed fields.",
            "items": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "id": {
                        "type": "string",
                        "required": true,
                        "description": "Stable task ID within this tree, 1–80 characters. Example: check-save. Reuse it for updates.",
                    },
                    "parent": {
                        "oneOf": [{ "type": "string" }, { "type": "null" }],
                        "description": "Parent task ID in this tree. Omit for a new root or to keep the parent on update. Use null to move to the root.",
                    },
                    "title": {
                        "type": "string",
                        "description": "Required for new tasks: 1–120 characters. Optional for updates.",
                    },
                    "description": { "type": "string", "description": "Task scope, at most 320 characters." },
                    "status": {
                        "type": "string",
                        "enum": ["pending", "active", "paused", "blocked", "done", "retired"],
                        "description": "Leaf state. pending means not started, paused means deferred, blocked means waiting for a dependency, and retired means removed from the plan. For groups, omit status unless retiring with subtree: true.",
                    },
                    "done": {
                        "type": "array",
                        "items": { "type": "number" },
                        "description": "Leaf only. [completed, total], with 0 ≤ completed ≤ total and total > 0. If status is omitted, this sets pending, active, or done. Status done completes all units.",
                    },
                    "weight": {
                        "type": "number",
                        "description": "Relative effort among siblings, including top-level tasks. A group’s weight covers all its work. Children divide that share. A group with weight 3 beside a task with weight 1 keeps its 75% share when you split its existing work into children. Use positive numbers, including fractions. New tasks default to 1.",
                    },
                    "note": {
                        "type": "string",
                        "description": "Brief result or reason, at most 400 characters. Name what changed. Required when updating status, done, parent, or weight on an existing task, or entering paused, blocked, or retired.",
                    },
                    "details": {
                        "type": "string",
                        "description": "Explain the result, evidence, limits, and impact on the goal in 2–4 self-contained sentences, at most 4000 characters.",
                    },
                    "subtree": {
                        "type": "boolean",
                        "description": "With status retired, retire all descendants too. Omit for other updates.",
                    },
                },
            },
        },
    })
}

fn pull_parameters(config: &Config) -> Value {
    json!({
        "tree": {
            "type": "string",
            "description": "Existing tree for the current goal; defaults to the selected tree. Does not select it.",
        },
        "limit": {
            "type": "integer",
            "description": format!(
                "Maximum suggestions, 1–{}. Default {}. hasMore indicates more candidates in the same category.",
                config.max_tasks,
                config.max_tasks.min(12)
            ),
        },
    })
}

fn read_parameters() -> Value {
    json!({
        "tree": {
            "type": "string",
            "description": "Optional existing tree ID to inspect without selecting it.",
        },
        "task": {
            "type": "string",
            "description": "Task ID in that tree. Returns its details, metrics, and discussions alongside the plan and report overview.",
        },
        "report": { "type": "string", "description": "Inspect one saved report and its discussion." },
        "annotation": {
            "type": "string",
            "description": "Saved discussion or pause/continue request ID; use alone.",
        },
        "status": {
            "type": "string",
            "enum": ["unfinished", "pending", "active", "paused", "blocked", "done", "retired"],
            "description": "Leaf filter; unfinished includes pending, active, paused and blocked. Cannot combine with task.",
        },
        "limit": {
            "type": "integer",
            "description": "Maximum leaves in a status query, 1–50. Default 12. Used alone, filters to unfinished leaves.",
        },
    })
}

fn reply_parameters() -> Value {
    json!({
        "id": {
            "type": "string",
            "required": true,
            "description": "Discussion ID from the reply reference or timeline_read.",
        },
        "text": {
            "type": "string",
            "required": true,
            "description": "Brief, self-contained result or blocker, usually 1–3 sentences, at most 4000 characters. Saved replies cannot be replaced.",
        },
    })
}

fn timeline_error(error: TimelineError) -> HarnessError {
    HarnessError::named(
        "TimelineError",
        error.message,
        error.code.unwrap_or("TIMELINE_INVALID_ARGUMENT"),
    )
}

fn require_agent(exec: &ToolRunContext, tool: &str) -> Result<Arc<Agent>, HarnessError> {
    exec.agent.clone().ok_or_else(|| {
        timeline_error(TimelineError::new(format!(
            "{tool} requires an agent session"
        )))
    })
}

fn present(title: &'static str, kind: ToolCallKind, raw: Option<Value>) -> Option<ToolCallView> {
    Some(ToolCallView::Generic(GenericCallView {
        title: title.to_owned(),
        kind: Some(kind),
        raw_input: raw,
        ..GenericCallView::default()
    }))
}

fn not_concurrency_safe() -> Option<Arc<IsConcurrencySafeFn>> {
    Some(Arc::new(|_args: &Value| false))
}

/// Build one patch batch from the model's argument array.
///
/// `weight` is the model-facing name of the stored `timeShare`; every other
/// field keeps the oracle's `patchSchema` bounds and rejects unknown keys the
/// way the strict zod object does.
fn parse_patches(value: &Value) -> Result<Vec<TaskPatch>, HarnessError> {
    let Some(items) = value.as_array() else {
        return Err(invalid_argument("tasks", "Expected array"));
    };
    let mut patches = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Some(object) = item.as_object() else {
            return Err(invalid_argument(
                &format!("tasks.{index}"),
                "Expected object",
            ));
        };
        for key in object.keys() {
            if !matches!(
                key.as_str(),
                "id" | "parent"
                    | "title"
                    | "description"
                    | "status"
                    | "done"
                    | "weight"
                    | "note"
                    | "details"
                    | "subtree"
            ) {
                return Err(invalid_argument(
                    &format!("tasks.{index}"),
                    &format!("Unrecognized key(s) in object: '{key}'"),
                ));
            }
        }
        let field = |name: &str| format!("tasks.{index}.{name}");
        let id = object
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty() && id.len() <= 80)
            .ok_or_else(|| invalid_argument(&field("id"), "Expected a 1–80 character id"))?;
        if let Some(parent) = object.get("parent")
            && !parent.is_null()
            && parent
                .as_str()
                .is_none_or(|parent| parent.trim().is_empty() || parent.len() > 80)
        {
            return Err(invalid_argument(
                &field("parent"),
                "Expected a 1–80 character id or null",
            ));
        }
        if let Some(title) = object.get("title")
            && title
                .as_str()
                .is_none_or(|title| title.trim().is_empty() || title.len() > 120)
        {
            return Err(invalid_argument(
                &field("title"),
                "Expected 1–120 characters",
            ));
        }
        if let Some(description) = object.get("description")
            && description.as_str().is_none_or(|text| text.len() > 320)
        {
            return Err(invalid_argument(
                &field("description"),
                "Expected at most 320 characters",
            ));
        }
        if let Some(note) = object.get("note")
            && note.as_str().is_none_or(|text| text.len() > 400)
        {
            return Err(invalid_argument(
                &field("note"),
                "Expected at most 400 characters",
            ));
        }
        if let Some(details) = object.get("details")
            && details.as_str().is_none_or(|text| text.len() > 4000)
        {
            return Err(invalid_argument(
                &field("details"),
                "Expected at most 4000 characters",
            ));
        }
        if let Some(weight) = object.get("weight")
            && weight
                .as_f64()
                .is_none_or(|value| !value.is_finite() || value <= 0.0)
        {
            return Err(invalid_argument(
                &field("weight"),
                "Expected a positive number",
            ));
        }
        let mut patch = object.clone();
        patch.insert("id".to_owned(), Value::String(id.to_owned()));
        if let Some(weight) = patch.remove("weight") {
            patch.insert("timeShare".to_owned(), weight);
        }
        let patch: TaskPatch = serde_json::from_value(Value::Object(patch))
            .map_err(|error| invalid_argument(&format!("tasks.{index}"), &error.to_string()))?;
        patches.push(patch);
    }
    Ok(patches)
}

fn invalid_argument(field: &str, message: &str) -> HarnessError {
    timeline_error(TimelineError::invalid_argument(format!(
        "Invalid Timeline argument. {field}: {message}"
    )))
}

/// The `timeline_tree` definition.
fn tree_tool(service: Arc<TimelineService>) -> Result<ToolDefinition, HarnessError> {
    let render = text_render();
    let execute: Arc<ExecuteFn> = Arc::new(move |args: Value, exec: ToolRunContext| {
        let service = Arc::clone(&service);
        let call_id = exec.call_id.clone();
        Box::pin(async move {
            let agent = require_agent(&exec, TREE_TOOL)?;
            let session = agent.session();
            let action = args
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let id = args.get("id").and_then(Value::as_str).map(str::to_owned);
            let title = args.get("title").and_then(Value::as_str).map(str::to_owned);
            let description = args
                .get("description")
                .and_then(Value::as_str)
                .map(str::to_owned);
            service
                .with_store(&session, |store, config| {
                    let mut runtime = TimelineToolRuntime::new(store, config);
                    runtime.timeline_tree(
                        &call_id,
                        &action,
                        id.as_deref(),
                        title.as_deref(),
                        description.as_deref(),
                    )
                })
                .await
                .map_err(timeline_error)
        }) as BoxFuture<'static, Result<Value, HarnessError>>
    });
    define_tool(DefineToolOptions {
        name: TREE_TOOL.to_owned(),
        description: TREE_DESCRIPTION.to_owned(),
        parameters: tree_parameters(),
        output_schema: output_schema(),
        render,
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: not_concurrency_safe(),
        execute,
        project_content: None,
        finalize_content: None,
        present_call: Some(Arc::new(|args: &Value| {
            present(
                "Timeline task tree",
                ToolCallKind::Other,
                args.get("title").or_else(|| args.get("id")).cloned(),
            )
        }) as Arc<PresentCallFn>),
        present_result: None,
    })
}

/// The `timeline_tasks` definition. `config` only supplies the current
/// `taskPrompt` suffix; [`TimelineTools::refresh`] re-registers it after a
/// settings change because native tool descriptions are immutable.
fn tasks_tool(
    service: Arc<TimelineService>,
    config: &Config,
) -> Result<ToolDefinition, HarnessError> {
    let render = text_render();
    let execute: Arc<ExecuteFn> = Arc::new(move |args: Value, exec: ToolRunContext| {
        let service = Arc::clone(&service);
        let call_id = exec.call_id.clone();
        Box::pin(async move {
            let agent = require_agent(&exec, TASKS_TOOL)?;
            let session = agent.session();
            let patches = parse_patches(args.get("tasks").unwrap_or(&Value::Null))?;
            let tree = args.get("tree").and_then(Value::as_str).map(str::to_owned);
            service
                .with_store(&session, |store, config| {
                    let mut runtime = TimelineToolRuntime::new(store, config);
                    runtime.timeline_tasks(&call_id, tree.as_deref(), &patches)
                })
                .await
                .map_err(timeline_error)
        }) as BoxFuture<'static, Result<Value, HarnessError>>
    });
    let render_for_output = Arc::clone(&render);
    define_tool(DefineToolOptions {
        name: TASKS_TOOL.to_owned(),
        description: task_description(&config.task_prompt),
        parameters: task_parameters(),
        output_schema: task_output_schema(),
        render: render_for_output,
        presentation_meta: Some(Arc::new(|_args: &Value, value: &Value| {
            Ok(json!({ "timeline": value.get("receipt").cloned().unwrap_or(Value::Null) }))
        })),
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: not_concurrency_safe(),
        execute,
        project_content: None,
        finalize_content: None,
        present_call: Some(Arc::new(|args: &Value| {
            present(
                "Update Timeline tasks",
                ToolCallKind::Other,
                args.get("tasks").cloned(),
            )
        }) as Arc<PresentCallFn>),
        present_result: None,
    })
}

/// The oracle's live `description` accessor for `timeline_tasks`.
pub fn task_description(task_prompt: &str) -> String {
    let prompt = task_prompt.trim();
    if prompt.is_empty() {
        TASKS_DESCRIPTION_HEAD.to_owned()
    } else {
        format!("{TASKS_DESCRIPTION_HEAD}\n\nTask writing guidance:\n{prompt}")
    }
}

fn pull_tool(
    service: Arc<TimelineService>,
    config: &Config,
) -> Result<ToolDefinition, HarnessError> {
    let render = text_render();
    let execute: Arc<ExecuteFn> = Arc::new(move |args: Value, exec: ToolRunContext| {
        let service = Arc::clone(&service);
        Box::pin(async move {
            let agent = require_agent(&exec, PULL_TOOL)?;
            let session = agent.session();
            let config = service.config();
            let state = service.state_of(&session);
            let mut store = TimelineStore::recover(state, Vec::new(), config.clone());
            let runtime = TimelineToolRuntime::new(&mut store, &config);
            let tree = args.get("tree").and_then(Value::as_str).map(str::to_owned);
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .map(|limit| limit as usize);
            runtime
                .timeline_pull(tree.as_deref(), limit)
                .map_err(timeline_error)
        }) as BoxFuture<'static, Result<Value, HarnessError>>
    });
    define_tool(DefineToolOptions {
        name: PULL_TOOL.to_owned(),
        description: PULL_DESCRIPTION.to_owned(),
        parameters: pull_parameters(config),
        output_schema: output_schema(),
        render,
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: not_concurrency_safe(),
        execute,
        project_content: None,
        finalize_content: None,
        present_call: Some(Arc::new(|_args: &Value| {
            present("Check next work", ToolCallKind::Read, None)
        }) as Arc<PresentCallFn>),
        present_result: None,
    })
}

fn read_tool(service: Arc<TimelineService>) -> Result<ToolDefinition, HarnessError> {
    let render = text_render();
    let execute: Arc<ExecuteFn> = Arc::new(move |args: Value, exec: ToolRunContext| {
        let service = Arc::clone(&service);
        Box::pin(async move {
            let agent = require_agent(&exec, READ_TOOL)?;
            let session = agent.session();
            let config = service.config();
            let state = service.state_of(&session);
            let mut store = TimelineStore::recover(state, Vec::new(), config.clone());
            let runtime = TimelineToolRuntime::new(&mut store, &config);
            let read = TimelineReadArgs {
                tree: args.get("tree").and_then(Value::as_str).map(str::to_owned),
                task: args.get("task").and_then(Value::as_str).map(str::to_owned),
                report: args
                    .get("report")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                annotation: args
                    .get("annotation")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                status: args
                    .get("status")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                limit: args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map(|limit| limit as usize),
            };
            runtime.timeline_read(read).map_err(timeline_error)
        }) as BoxFuture<'static, Result<Value, HarnessError>>
    });
    define_tool(DefineToolOptions {
        name: READ_TOOL.to_owned(),
        description: READ_DESCRIPTION.to_owned(),
        parameters: read_parameters(),
        output_schema: output_schema(),
        render,
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: not_concurrency_safe(),
        execute,
        project_content: None,
        finalize_content: None,
        present_call: Some(Arc::new(|_args: &Value| {
            present("Read Timeline", ToolCallKind::Read, None)
        }) as Arc<PresentCallFn>),
        present_result: None,
    })
}

fn reply_tool(service: Arc<TimelineService>) -> Result<ToolDefinition, HarnessError> {
    let render = text_render();
    let execute: Arc<ExecuteFn> = Arc::new(move |args: Value, exec: ToolRunContext| {
        let service = Arc::clone(&service);
        Box::pin(async move {
            let agent = require_agent(&exec, REPLY_TOOL)?;
            let session = agent.session();
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let text = args
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            service
                .with_store(&session, |store, config| {
                    let mut runtime = TimelineToolRuntime::new(store, config);
                    runtime.timeline_reply(&id, &text)
                })
                .await
                .map_err(timeline_error)
        }) as BoxFuture<'static, Result<Value, HarnessError>>
    });
    define_tool(DefineToolOptions {
        name: REPLY_TOOL.to_owned(),
        description: REPLY_DESCRIPTION.to_owned(),
        parameters: reply_parameters(),
        output_schema: output_schema(),
        render,
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: not_concurrency_safe(),
        execute,
        project_content: None,
        finalize_content: None,
        present_call: Some(Arc::new(|_args: &Value| {
            present("Reply to Timeline annotation", ToolCallKind::Other, None)
        }) as Arc<PresentCallFn>),
        present_result: None,
    })
}

/// Registrations owned by this plugin activation.
pub struct TimelineTools {
    registry: Arc<ToolRegistry>,
    service: Arc<TimelineService>,
    /// The four registrations that never change shape. Dropping them removes
    /// the tools from the registry.
    _registrations: Mutex<Vec<ToolRegistration>>,
    tasks: Mutex<Option<ToolRegistration>>,
}

impl TimelineTools {
    /// Register all five tools in oracle order.
    pub fn register(
        registry: Arc<ToolRegistry>,
        service: Arc<TimelineService>,
    ) -> Result<Self, HarnessError> {
        let config = service.config();
        let mut registrations = Vec::with_capacity(5);
        registrations.push(registry.register(Arc::new(tree_tool(Arc::clone(&service))?))?);
        let tasks = registry.register(Arc::new(tasks_tool(Arc::clone(&service), &config)?))?;
        registrations.push(registry.register(Arc::new(pull_tool(Arc::clone(&service), &config)?))?);
        registrations.push(registry.register(Arc::new(read_tool(Arc::clone(&service))?))?);
        registrations.push(registry.register(Arc::new(reply_tool(Arc::clone(&service))?))?);
        Ok(Self {
            registry,
            service,
            _registrations: Mutex::new(registrations),
            tasks: Mutex::new(Some(tasks)),
        })
    }

    /// Re-register `timeline_tasks` so its description reflects the live
    /// `taskPrompt`. The loader's live-config path disposes and re-applies the
    /// row instead, which reaches the same definition; this remains for
    /// compositions that update the service in place.
    pub fn refresh(&self) -> Result<(), HarnessError> {
        let description = task_description(&self.service.config().task_prompt);
        let mut current = self.tasks.lock().expect("timeline task tool poisoned");
        if current
            .as_ref()
            .is_some_and(|registration| registration.definition().description == description)
        {
            return Ok(());
        }
        current.take();
        let definition = tasks_tool(Arc::clone(&self.service), &self.service.config())?;
        *current = Some(self.registry.register(Arc::new(definition))?);
        Ok(())
    }
}

/// Priorities of the active trees, for the guidance and reminder text.
pub fn prioritized_rows(trees: &[Tree]) -> Vec<Value> {
    let pairs: Vec<(String, Vec<crate::units::u053b::Task>)> = trees
        .iter()
        .map(|tree| (tree.id.clone(), tree.tasks.clone()))
        .collect();
    prioritized_tasks(&pairs, 12)
        .into_iter()
        .map(|task| serde_json::to_value(task).unwrap_or(Value::Null))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_task_description_appends_the_live_prompt() {
        assert_eq!(task_description(""), TASKS_DESCRIPTION_HEAD);
        assert_eq!(
            task_description("  keep notes short  "),
            format!("{TASKS_DESCRIPTION_HEAD}\n\nTask writing guidance:\nkeep notes short")
        );
    }

    #[test]
    fn pull_description_carries_the_configured_limit() {
        let config = Config::default();
        let parameters = pull_parameters(&config);
        let limit = parameters["limit"]["description"].as_str().unwrap();
        assert!(limit.starts_with("Maximum suggestions, 1–500. Default 12."));
    }

    #[test]
    fn weight_is_renamed_to_time_share() {
        let patches = parse_patches(&json!([{ "id": "a", "title": "A", "weight": 2.5 }])).unwrap();
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].time_share, Some(2.5));
    }

    #[test]
    fn unknown_patch_keys_are_rejected() {
        let error = parse_patches(&json!([{ "id": "a", "title": "A", "extra": 1 }])).unwrap_err();
        assert!(
            error
                .message
                .contains("Unrecognized key(s) in object: 'extra'")
        );
    }

    #[test]
    fn patch_bounds_follow_the_oracle() {
        assert!(parse_patches(&json!([{ "id": "a", "title": " " }])).is_err());
        assert!(parse_patches(&json!([{ "id": "a", "weight": 0 }])).is_err());
        assert!(parse_patches(&json!([{ "id": "a", "details": "x".repeat(4001) }])).is_err());
    }

    #[test]
    fn the_task_description_refresh_is_idempotent_for_equal_prompts() {
        // Exercised through the description builder because registering a tool
        // needs a live registry; the registry path is covered by app-boot tests.
        assert_eq!(task_description("p"), task_description(" p "));
    }

    #[test]
    fn tool_names_and_shapes_match_the_oracle() {
        assert_eq!(
            PLANNING_TOOLS,
            [
                "timeline_tree",
                "timeline_tasks",
                "timeline_pull",
                "timeline_read",
                "timeline_reply"
            ]
        );
        let schema = task_output_schema();
        assert_eq!(schema["properties"]["receipt"]["type"], "json");
        assert_eq!(schema["additionalProperties"], false);
    }
}
