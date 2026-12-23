//! The `tool-terminal` plugin: six model-facing persistent PTY tools.
//!
//! Port of `packages/experimental/tool-terminal/src/index.ts` `apply()`. The
//! behaviour library in [`crate::units::u078a`] owns the model-visible copy, the
//! compiled schemas, and byte-bounded rendering; this module owns the composed
//! row: config resolution, the `tool:pty` prompt section, the six tool
//! definitions, and their bodies over the native `terminals`, `tools`,
//! `systemPrompt`, and `workingDirectory` services.
//!
//! Owner identity is the exact executing Agent, as in the oracle's
//! `exec.agent`; generic `ctx.jobs` owns background ids and collection, so the
//! background send path resolves an optional [`TerminalJobsService`] and
//! otherwise raises the oracle's own "background terminal sends require
//! @deepseek-ai/dsh-jobs and @deepseek-ai/dsh-tool-jobs" context error.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_agent::Agent;
use dsh_core_system_prompt::units::u042a::{ContributionText, PromptSection, SystemPrompt};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::contracts::{
    ContentBlock, HarnessError, ToolContextUnavailableError, ToolDefinition, ToolExecutionResult,
    ToolResult, ToolRunContext, ToolSignal, tool_args_error,
};
use dsh_core_tools::units::u022b::presentation::{
    GenericCallView, TerminalCallView, TerminalResultView, ToolCallKind, ToolCallView,
    ToolResultView,
};
use dsh_core_tools::units::u022b::schema::{DefineToolOptions, define_tool};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Map, Value, json};
use dsh_session_working_directory::units::u030c::{
    AgentFacade, CancellationToken as WorkingDirectoryCancellation, LiveWorkingDirectoryAgent,
    WorkingDirectoryService,
};
use dsh_terminal_terminal::units::u114b::{
    OwnerId, ReadRequest, SendRequest, SessionId, SessionSnapshot as TerminalSessionSnapshot, Signal,
    SpawnRequest, Status, TerminalError, TerminalService, WaitReason,
};

use crate::units::u078a as pty;

/// Cordis plugin identity (`export const name`).
pub const NAME: &str = "tool-terminal";

/// Services the row requires (`export const inject`), in source order.
pub const INJECT: [&str; 4] = ["terminals", "tools", "systemPrompt", "workingDirectory"];

/// Section name of the terminal usage guidance.
pub const SECTION_NAME: &str = "tool:pty";
/// Owner-table key of the section placement (`TOOL_PTY`).
pub const ORDER_KEY: &str = "TOOL_PTY";

/// Service key of the PTY registry the row injects.
pub const TERMINALS_SERVICE_KEY: &str = "terminals";
/// Service key of the tool registry the row injects.
pub const TOOLS_SERVICE_KEY: &str = "tools";
/// Service key of the prompt registry the row injects.
pub const SYSTEM_PROMPT_SERVICE_KEY: &str = "systemPrompt";
/// Service key of the working-directory service the row injects.
pub const WORKING_DIRECTORY_SERVICE_KEY: &str = "workingDirectory";
/// Service key of the optional background-job starter.
pub const TERMINAL_JOBS_SERVICE_KEY: &str = "terminalJobs";

/// The oracle's `ToolContextUnavailableError` text when a background send is
/// requested without a background-job registry.
pub const BACKGROUND_JOBS_UNAVAILABLE: &str =
    "background terminal sends require @deepseek-ai/dsh-jobs and @deepseek-ai/dsh-tool-jobs";

/// Wait-reason text of [`WaitReason::StdinRead`].
pub const STDIN_READ: &str = "stdin_read";
/// Wait-reason text of [`WaitReason::InferredIdle`].
pub const INFERRED_IDLE: &str = "inferred_idle";
/// Wait-reason text of [`WaitReason::Timeout`].
pub const TIMEOUT: &str = "timeout";
/// Wait-reason text of [`WaitReason::SessionExit`].
pub const SESSION_EXIT: &str = "session_exit";

/// `ResolvedConfig` of the tool consumer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedConfig {
    /// Whether `run_in_background` is exposed and accepted.
    pub enable_run_in_background: bool,
    /// Maximum UTF-8 bytes in one complete terminal or task-output result.
    pub max_result_bytes: usize,
}

impl Default for ResolvedConfig {
    fn default() -> Self {
        Self {
            enable_run_in_background: true,
            max_result_bytes: pty::DEFAULT_MAX_RESULT_BYTES,
        }
    }
}

impl ResolvedConfig {
    /// Parse one composed row's `Config`, applying both schema defaults and the
    /// `apply()` range check.
    ///
    /// # Errors
    /// Fails on a non-object config, a non-boolean `enableRunInBackground`, a
    /// non-integer `maxResultBytes`, or a `maxResultBytes` outside
    /// `[MIN_MAX_RESULT_BYTES, Number.MAX_SAFE_INTEGER]`.
    pub fn from_value(value: &Value) -> Result<Self> {
        let empty = Value::Object(Map::new());
        let config = if value.is_null() { &empty } else { value };
        let object = config
            .as_object()
            .ok_or_else(|| anyhow!("expected object but got {}", js_display(config)))?;
        let enable_run_in_background = match object.get("enableRunInBackground") {
            None | Some(Value::Null) => true,
            Some(Value::Bool(value)) => *value,
            Some(other) => {
                return Err(anyhow!(
                    "$.enableRunInBackground expected boolean but got {}",
                    js_display(other)
                ));
            }
        };
        let max_result_bytes = match object.get("maxResultBytes") {
            None | Some(Value::Null) => pty::DEFAULT_MAX_RESULT_BYTES,
            Some(Value::Number(number)) => {
                let value = number
                    .as_f64()
                    .ok_or_else(|| anyhow!("$.maxResultBytes expected number but got {number}"))?;
                if value.fract() != 0.0 {
                    return Err(anyhow!(
                        "$.maxResultBytes expected integer but got {}",
                        js_display(&Value::Number(number.clone()))
                    ));
                }
                pty::validate_max_result_bytes(value as i64).map_err(|error| anyhow!(error))?
            }
            Some(other) => {
                return Err(anyhow!(
                    "$.maxResultBytes expected number but got {}",
                    js_display(other)
                ));
            }
        };
        Ok(Self {
            enable_run_in_background,
            max_result_bytes,
        })
    }
}

fn js_display(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => format!("{value:?}"),
        Value::Array(values) => values.len().to_string(),
        Value::Object(_) => "object".into(),
    }
}

/// One background send handed to the job registry.
pub struct TerminalBackgroundSend {
    /// Owner-local display label (`f"{sessionId}: {text}"`).
    pub label: String,
    /// Calling tool-call identity.
    pub call_id: String,
    /// Owning Agent identity.
    pub owner: String,
    /// Output cap forwarded to the registry.
    pub output_limit_bytes: usize,
    /// Session the send targets.
    pub session_id: SessionId,
    /// Exact text and submit behaviour forwarded to `terminals.startSend`.
    pub request: SendRequest,
    /// Terminal service the job drives; the operation starts inside the job run.
    pub terminals: Arc<TerminalService>,
    /// Owner identity used by the service call.
    pub owner_id: OwnerId,
}

/// Narrow background-job starter the row consumes when the composition has a
/// job registry (`ctx.get('jobs')` in the oracle).
pub trait TerminalJobs: Send + Sync {
    /// Start one background send and return its job id.
    fn start_terminal_send(&self, send: TerminalBackgroundSend) -> Result<String, String>;
}

/// Service type the composition provides under [`TERMINAL_JOBS_SERVICE_KEY`].
#[derive(Clone)]
pub struct TerminalJobsService(pub Arc<dyn TerminalJobs>);

/// The row: one validated configuration and its six tools.
pub struct ToolTerminalPlugin {
    config: ResolvedConfig,
}

impl ToolTerminalPlugin {
    /// Build from a resolved configuration.
    pub fn new(config: ResolvedConfig) -> Self {
        Self { config }
    }

    /// Parse one composed row's config and build the plugin.
    ///
    /// # Errors
    /// Fails with [`ResolvedConfig::from_value`]'s diagnostics.
    pub fn parse(config: Value) -> Result<Self> {
        Ok(Self::new(ResolvedConfig::from_value(&config)?))
    }

    /// The configuration this activation was mounted with.
    pub fn config(&self) -> ResolvedConfig {
        self.config
    }
}

#[async_trait]
impl Plugin for ToolTerminalPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let terminals = ctx
            .get::<TerminalService>(TERMINALS_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{NAME}: missing required service {TERMINALS_SERVICE_KEY}"))?;
        let tools = ctx
            .get::<ToolRegistry>(TOOLS_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{NAME}: missing required service {TOOLS_SERVICE_KEY}"))?;
        let prompt = ctx
            .get::<SystemPrompt>(SYSTEM_PROMPT_SERVICE_KEY)
            .ok_or_else(|| {
                anyhow!("{NAME}: missing required service {SYSTEM_PROMPT_SERVICE_KEY}")
            })?;
        let working_directory = ctx
            .get::<WorkingDirectoryService>(WORKING_DIRECTORY_SERVICE_KEY)
            .ok_or_else(|| {
                anyhow!("{NAME}: missing required service {WORKING_DIRECTORY_SERVICE_KEY}")
            })?;
        let jobs = ctx
            .get::<TerminalJobsService>(TERMINAL_JOBS_SERVICE_KEY)
            .map(|service| Arc::clone(&service.0));

        // `ctx.systemPrompt.section({ name: 'tool:pty', order: getSectionOrder('TOOL_PTY') })`
        let order = prompt
            .get_section_order(ORDER_KEY)
            .ok_or_else(|| anyhow!("{NAME}: {ORDER_KEY} has no central section order"))?;
        prompt
            .section(
                ctx,
                None,
                PromptSection {
                    name: SECTION_NAME.to_owned(),
                    order,
                    text: ContributionText::Static(pty::SYSTEM_PROMPT_TEXT.to_owned()),
                    interpolate: None,
                    complete: None,
                    replacement: None,
                    retirement: Some(pty::SYSTEM_PROMPT_RETIREMENT.to_owned()),
                },
            )
            .map_err(|error| anyhow!("{NAME}: {error}"))?;

        let services = Services {
            terminals,
            working_directory,
            jobs,
            config: self.config,
        };
        for definition in definitions(&services) {
            let registration = tools
                .register(Arc::new(definition))
                .map_err(|error| anyhow!("{NAME}: {error}"))?;
            let disposer = Arc::new(std::sync::Mutex::new(registration));
            ctx.effect(move || async move {
                if let Ok(mut registration) = disposer.lock() {
                    registration.dispose();
                }
            })?;
        }
        Ok(())
    }
}

/// Resolved services one activation's tool bodies close over.
#[derive(Clone)]
struct Services {
    terminals: Arc<TerminalService>,
    working_directory: Arc<WorkingDirectoryService>,
    jobs: Option<Arc<dyn TerminalJobs>>,
    config: ResolvedConfig,
}

/// The six definitions in source registration order.
fn definitions(services: &Services) -> Vec<ToolDefinition> {
    vec![
        terminal_open(services.clone()),
        terminal_send(services.clone()),
        terminal_read(services.clone()),
        terminal_signal(services.clone()),
        terminal_close(services.clone()),
        terminal_list(services.clone()),
    ]
}

fn text_block(text: impl Into<String>) -> ContentBlock {
    ContentBlock::Text {
        text: text.into(),
        extra: Map::new(),
    }
}

/// Content blocks of one bounded text result.
fn render_text(text: &str, max_bytes: usize) -> Result<Vec<ContentBlock>, HarnessError> {
    Ok(vec![text_block(pty::bound_terminal_text(text, max_bytes))])
}

/// Map a working-directory failure onto the harness error channel.
fn working_directory_failure(
    error: dsh_session_working_directory::units::u030c::HarnessError,
) -> HarnessError {
    HarnessError {
        message: error.message,
        code: (!error.code.is_empty()).then_some(error.code),
        name: Some(error.name),
        reason: error.cause,
    }
}

fn wait_reason_text(reason: WaitReason) -> &'static str {
    match reason {
        WaitReason::StdinRead => STDIN_READ,
        WaitReason::InferredIdle => INFERRED_IDLE,
        WaitReason::Timeout => TIMEOUT,
        WaitReason::SessionExit => SESSION_EXIT,
    }
}

fn status_json(status: &Status) -> Value {
    match status {
        Status::Running => json!({"kind": "running"}),
        Status::Exited {
            exit_code,
            signal,
        } => json!({
            "kind": "exited",
            "exitCode": exit_code,
            "signal": signal,
        }),
    }
}

fn snapshot_json(snapshot: &TerminalSessionSnapshot) -> Value {
    let mut map = Map::new();
    map.insert("sessionId".into(), json!(snapshot.id.to_string()));
    if let Some(name) = &snapshot.name {
        map.insert("name".into(), json!(name));
    }
    map.insert("type".into(), json!(snapshot.backend));
    if let Some(pid) = snapshot.pid {
        map.insert("pid".into(), json!(pid));
    }
    map.insert("status".into(), status_json(&snapshot.status));
    Value::Object(map)
}

fn agent_of(exec: &ToolRunContext) -> Result<Arc<Agent>, HarnessError> {
    exec.agent.clone().ok_or_else(|| {
        ToolContextUnavailableError::new(pty::CONTEXT_ERROR).into_harness_error()
    })
}

/// The registry-issued id, or the oracle's argument error for an empty value.
///
/// The oracle brands any non-empty string and lets the registry report an
/// unknown session. The native id is a typed minted value, so a value the
/// registry cannot have minted is reported as the same unknown-session failure.
fn session_id(value: &str) -> Result<SessionId, HarnessError> {
    if value.is_empty() {
        return Err(tool_args_error(&[
            pty::EMPTY_SESSION_ID_ERROR.to_owned(),
        ]));
    }
    value.parse::<SessionId>().map_err(|_| {
        terminal_failure(TerminalError::new(
            dsh_terminal_terminal::units::u114b::error_codes::NO_SESSION,
            format!("unknown PTY session {value}"),
        ))
    })
}

fn signal_of(value: &str) -> Result<Signal, HarnessError> {
    Ok(match value {
        "SIGINT" => Signal::Int,
        "SIGTERM" => Signal::Term,
        "SIGKILL" => Signal::Kill,
        "SIGTSTP" => Signal::Tstp,
        "SIGHUP" => Signal::Hup,
        other => {
            return Err(tool_args_error(&[
                format!("signal must be one of SIGINT, SIGTERM, SIGKILL, SIGTSTP, SIGHUP but got {other:?}"),
            ]));
        }
    })
}

fn owner_of(agent: &Arc<Agent>) -> OwnerId {
    OwnerId(agent.id().to_string())
}

fn agent_facade(agent: &Arc<Agent>) -> Arc<dyn AgentFacade> {
    LiveWorkingDirectoryAgent::new(Arc::clone(agent)).into_facade()
}

/// Bridge the tool call's cancellation into the working-directory service's
/// token: aborts the derived token when the call is cancelled.
fn working_directory_signal(signal: &ToolSignal) -> Option<WorkingDirectoryCancellation> {
    if signal.aborted() {
        let token = WorkingDirectoryCancellation::new();
        token.abort(working_directory_abort());
        return Some(token);
    }
    let token = WorkingDirectoryCancellation::new();
    let bridged = token.clone();
    let signal = signal.clone();
    dsh_prelude::tokio::spawn(async move {
        signal.wait().await;
        bridged.abort(working_directory_abort());
    });
    Some(token)
}

/// Cancellation reason handed to the working-directory service.
fn working_directory_abort() -> dsh_session_working_directory::units::u030c::HarnessError {
    dsh_session_working_directory::units::u030c::HarnessError::plain(pty::SEND_ABORTED_MESSAGE)
}

/// The oracle's `sendAborted()`: the tool registry records an aborted call.
fn send_aborted() -> HarnessError {
    HarnessError::named(
        "AbortError",
        pty::SEND_ABORTED_MESSAGE,
        dsh_core_tools::units::u022b::contracts::TOOL_ABORTED,
    )
}

/// Map a registry failure onto the harness error channel, keeping its name,
/// machine-routable code, and message.
fn terminal_failure(error: TerminalError) -> HarnessError {
    HarnessError {
        message: error.message,
        code: (!error.code.is_empty()).then(|| error.code.to_owned()),
        name: Some(error.name.to_owned()),
        reason: None,
    }
}

fn terminal_session_schema() -> Value {
    json!({
        "oneOf": [
            {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "kind": {"type": "string", "required": true, "const": "running"},
                },
            },
            {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "kind": {"type": "string", "required": true, "const": "exited"},
                    "exitCode": {"required": true, "oneOf": [{"type": "integer"}, {"type": "null"}]},
                    "signal": {"required": true, "oneOf": [{"type": "string"}, {"type": "null"}]},
                },
            },
        ],
    })
}

fn session_properties() -> Value {
    json!({
        "sessionId": {"type": "string", "required": true},
        "name": {"type": "string"},
        "type": {"type": "string", "required": true},
        "pid": {"type": "integer"},
        "status": merge_terminal_status(),
    })
}

fn merge_terminal_status() -> Value {
    let mut status = terminal_session_schema();
    if let Some(object) = status.as_object_mut() {
        object.insert("required".into(), json!(true));
    }
    status
}

fn session_snapshot_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": session_properties(),
    })
}

fn terminal_open(services: Services) -> ToolDefinition {
    let render_services = services.clone();
    let execute_services = services;
    define_tool(DefineToolOptions {
        name: "terminal_open".into(),
        description: pty::TERMINAL_OPEN_DESCRIPTION.into(),
        parameters: json!({
            "type": {"type": "string", "required": true, "description": "Registered terminal backend type, usually \"shell\"."},
            "name": {"type": "string", "description": "Optional owner-local display name such as \"main\" or \"gdb\"."},
            "cwd": {"type": "string", "description": "Initial working directory, relative to the Session current directory when not absolute."},
        }),
        output_schema: {
            let mut properties = session_properties();
            if let Some(object) = properties.as_object_mut() {
                object.insert(
                    "motd".into(),
                    json!({"type": "string", "required": true}),
                );
            }
            json!({
                "type": "object",
                "additionalProperties": false,
                "properties": properties,
            })
        },
        render: Arc::new(move |_args, value| {
            let text = pty::render_spawn(
                value["sessionId"].as_str().unwrap_or_default(),
                value["name"].as_str(),
                value["type"].as_str().unwrap_or_default(),
                value["motd"].as_str().unwrap_or_default(),
                render_services.config.max_result_bytes,
            );
            render_text(&text, render_services.config.max_result_bytes)
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: None,
        execute: Arc::new(move |args, exec| {
            let services = execute_services.clone();
            Box::pin(async move {
                let backend = args["type"].as_str().unwrap_or_default().to_owned();
                if backend.is_empty() {
                    return Err(tool_args_error(&[
                        pty::EMPTY_TYPE_ERROR.to_owned(),
                    ]));
                }
                let agent = agent_of(&exec)?;
                let owner = owner_of(&agent);
                let signal = exec.signal();
                let cwd = services
                    .working_directory
                    .ensure(agent_facade(&agent), working_directory_signal(&signal))
                    .await
                    .map_err(working_directory_failure)?;
                let cwd = match args.get("cwd").and_then(Value::as_str) {
                    None => cwd,
                    Some(relative) => {
                        let path = std::path::Path::new(&relative);
                        if path.is_absolute() {
                            relative.to_owned()
                        } else {
                            std::path::Path::new(&cwd)
                                .join(path)
                                .to_string_lossy()
                                .into_owned()
                        }
                    }
                };
                let spawned = services
                    .terminals
                    .spawn(
                        &owner,
                        SpawnRequest {
                            backend: backend.clone(),
                            name: args
                                .get("name")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                            cwd: Some(cwd.into()),
                        },
                        &dsh_fs_cancellation(signal),
                    )
                    .await
                    .map_err(terminal_failure)?;
                Ok(json!({
                    "sessionId": spawned.session.id.to_string(),
                    "name": spawned.session.name,
                    "type": spawned.session.backend,
                    "pid": spawned.session.pid,
                    "status": status_json(&spawned.session.status),
                    "motd": spawned.motd,
                }))
            })
        }),
        project_content: None,
        finalize_content: Some(Arc::new(|_exec, result: &ToolExecutionResult| {
            finalize_text(result)
        })),
        present_call: Some(Arc::new(|args: &Value| {
            let parsed = args;
            let title = format!(
                "Open terminal {}",
                parsed
                    .get("name")
                    .and_then(Value::as_str)
                    .or_else(|| parsed.get("type").and_then(Value::as_str))
                    .unwrap_or_default()
            );
            Some(ToolCallView::Generic(GenericCallView {
                title,
                kind: Some(ToolCallKind::Execute),
                ..GenericCallView::default()
            }))
        })),
        present_result: None,
    })
    .expect("terminal_open schema compiles")
}

/// `finalizeContent`: the single text block of a complete result, unchanged.
fn finalize_text(
    result: &ToolExecutionResult,
) -> Result<Option<Vec<ContentBlock>>, HarnessError> {
    if result.content.len() != 1 {
        return Ok(None);
    }
    match &result.content[0] {
        ContentBlock::Text { text, .. } => Ok(Some(vec![text_block(text.clone())])),
        _ => Ok(None),
    }
}

fn dsh_fs_cancellation(signal: ToolSignal) -> dsh_terminal_terminal::units::u114b::CancellationToken {
    let token = dsh_terminal_terminal::units::u114b::CancellationToken::new();
    if signal.aborted() {
        token.cancel();
        return token;
    }
    let bridged = token.clone();
    dsh_prelude::tokio::spawn(async move {
        signal.wait().await;
        bridged.cancel();
    });
    token
}

fn terminal_send(services: Services) -> ToolDefinition {
    let enable_background = services.config.enable_run_in_background;
    let description = pty::terminal_send_description(enable_background);
    let parameters = if enable_background {
        json!({
            "sessionId": {"type": "string", "required": true, "description": "Terminal session id returned by terminal_open or terminal_list."},
            "text": {"type": "string", "required": true, "description": "UTF-8 text to write to the terminal."},
            "submit": {"type": "boolean", "description": "Submit Enter after text (default true). Set false for control characters or incomplete REPL input."},
            "run_in_background": {"type": "boolean", "description": "Return a job id immediately; collect with job_output or stop with job_kill."},
        })
    } else {
        json!({
            "sessionId": {"type": "string", "required": true, "description": "Terminal session id returned by terminal_open or terminal_list."},
            "text": {"type": "string", "required": true, "description": "UTF-8 text to write to the terminal."},
            "submit": {"type": "boolean", "description": "Submit Enter after text (default true). Set false for control characters or incomplete REPL input."},
        })
    };
    let render_services = services.clone();
    let execute_services = services;
    define_tool(DefineToolOptions {
        name: "terminal_send".into(),
        description,
        parameters,
        output_schema: json!({
            "oneOf": [
                {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "kind": {"type": "string", "required": true, "const": "background"},
                        "jobId": {"type": "string", "required": true},
                    },
                },
                {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "kind": {"type": "string", "required": true, "const": "foreground"},
                        "viewport": {"type": "string", "required": true},
                        "waitReason": {
                            "type": "string",
                            "required": true,
                            "enum": pty::WAIT_REASONS.to_vec(),
                        },
                        "sessionStatus": merge_terminal_status(),
                        "truncated": {"type": "boolean", "required": true},
                    },
                },
            ],
        }),
        render: Arc::new(move |_args, value| {
            let max_bytes = render_services.config.max_result_bytes;
            if value["kind"].as_str() == Some("background") {
                let text = pty::render_background(value["jobId"].as_str().unwrap_or_default());
                return render_text(&text, max_bytes);
            }
            let text = pty::render_send(
                value["viewport"].as_str().unwrap_or_default(),
                value["waitReason"].as_str().unwrap_or_default(),
                &status_of_json(&value["sessionStatus"]),
                value["truncated"].as_bool().unwrap_or(false),
                max_bytes,
            );
            render_text(&text, max_bytes)
        }),
        presentation_meta: Some(Arc::new(|_args, value| {
            if value["kind"].as_str() != Some("foreground") {
                return Ok(Value::Null);
            }
            Ok(json!({
                "viewport": value["viewport"],
                "waitReason": value["waitReason"],
                "sessionStatus": value["sessionStatus"],
                "truncated": value["truncated"],
            }))
        })),
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: None,
        execute: Arc::new(move |args, exec| {
            let services = execute_services.clone();
            Box::pin(async move {
                let agent = agent_of(&exec)?;
                let owner = owner_of(&agent);
                let id = session_id(args["sessionId"].as_str().unwrap_or_default())?;
                let text = args["text"].as_str().unwrap_or_default().to_owned();
                let submit = args
                    .get("submit")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let background = args
                    .get("run_in_background")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if background {
                    if !enable_background {
                        return Err(tool_args_error(&[
                            pty::BACKGROUND_DISABLED_ERROR.to_owned(),
                        ]));
                    }
                    let jobs = services.jobs.as_ref().ok_or_else(|| {
                        ToolContextUnavailableError::new(BACKGROUND_JOBS_UNAVAILABLE)
                            .into_harness_error()
                    })?;
                    let job_id = jobs
                        .start_terminal_send(TerminalBackgroundSend {
                            label: pty::job_label(&id.to_string(), &text),
                            call_id: exec.call_id.clone(),
                            owner: owner.0.clone(),
                            output_limit_bytes: services.config.max_result_bytes,
                            session_id: id,
                            request: SendRequest {
                                text,
                                submit,
                                cancellation: dsh_fs_cancellation(exec.signal()),
                            },
                            terminals: Arc::clone(&services.terminals),
                            owner_id: owner,
                        })
                        .map_err(|error| HarnessError::named("JobError", error, "JOB_FAILED"))?;
                    return Ok(json!({"kind": "background", "jobId": job_id}));
                }
                let signal = exec.signal();
                let operation = services
                    .terminals
                    .start_send(
                        &owner,
                        id,
                        SendRequest {
                            text,
                            submit,
                            cancellation: dsh_fs_cancellation(signal.clone()),
                        },
                    )
                    .map_err(terminal_failure)?;
                let result = operation.done().await.map_err(terminal_failure)?;
                if signal.aborted() {
                    return Err(send_aborted());
                }
                Ok(json!({
                    "kind": "foreground",
                    "viewport": result.viewport,
                    "waitReason": wait_reason_text(result.wait_reason),
                    "sessionStatus": status_json(&result.session_status),
                    "truncated": result.truncated,
                }))
            })
        }),
        project_content: None,
        finalize_content: Some(Arc::new(|_exec, result: &ToolExecutionResult| {
            finalize_text(result)
        })),
        present_call: Some(Arc::new(|args: &Value| {
            if args.get("run_in_background").and_then(Value::as_bool) == Some(true) {
                return Some(ToolCallView::Generic(GenericCallView {
                    title: format!(
                        "Send to terminal {} in background",
                        args["sessionId"].as_str().unwrap_or_default()
                    ),
                    kind: Some(ToolCallKind::Execute),
                    raw_input: args.get("text").cloned(),
                    ..GenericCallView::default()
                }));
            }
            Some(ToolCallView::Terminal(TerminalCallView {
                title: match args["text"].as_str() {
                    Some(text) if !text.is_empty() => text.to_owned(),
                    _ => "(send input)".into(),
                },
                description: Some(format!(
                    "Terminal {}",
                    args["sessionId"].as_str().unwrap_or_default()
                )),
                cwd: None,
            }))
        })),
        present_result: Some(Arc::new(|args: &Value, result: &ToolResult| {
            if args.get("run_in_background").and_then(Value::as_bool) == Some(true)
                || result.is_error
            {
                return None;
            }
            if result.content.len() != 1 {
                return None;
            }
            match &result.content[0] {
                ContentBlock::Text { text, .. } => {
                    Some(ToolResultView::Terminal(TerminalResultView {
                        title: None,
                        output: Some(text.clone()),
                        exit_code: None,
                        signal: None,
                    }))
                }
                _ => None,
            }
        })),
    })
    .expect("terminal_send schema compiles")
}

fn status_of_json(value: &Value) -> pty::SessionStatus {
    match value["kind"].as_str() {
        Some("exited") => pty::SessionStatus::Exited {
            exit_code: value["exitCode"].as_i64(),
            signal: value["signal"].as_str().map(str::to_owned),
        },
        _ => pty::SessionStatus::Running,
    }
}

fn terminal_read(services: Services) -> ToolDefinition {
    let render_services = services.clone();
    let execute_services = services;
    define_tool(DefineToolOptions {
        name: "terminal_read".into(),
        description: pty::TERMINAL_READ_DESCRIPTION.into(),
        parameters: json!({
            "sessionId": {"type": "string", "required": true, "description": "Terminal session id."},
            "offset": {"type": "number", "description": "Newest-relative line offset (default 0)."},
            "count": {"type": "number", "description": "Requested line count (default 500; backend caps apply)."},
        }),
        output_schema: json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "text": {"type": "string", "required": true},
                "totalLines": {"type": "integer", "required": true},
                "lineBegin": {"type": "integer", "required": true},
                "lineEnd": {"type": "integer", "required": true},
                "truncated": {"type": "boolean", "required": true},
            },
        }),
        render: Arc::new(move |_args, value| {
            let text = pty::render_read(
                value["text"].as_str().unwrap_or_default(),
                value["totalLines"].as_u64().unwrap_or_default(),
                value["lineBegin"].as_u64().unwrap_or_default(),
                value["lineEnd"].as_u64().unwrap_or_default(),
                value["truncated"].as_bool().unwrap_or(false),
                render_services.config.max_result_bytes,
            );
            render_text(&text, render_services.config.max_result_bytes)
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: None,
        execute: Arc::new(move |args, exec| {
            let services = execute_services.clone();
            Box::pin(async move {
                let agent = agent_of(&exec)?;
                let owner = owner_of(&agent);
                let id = session_id(args["sessionId"].as_str().unwrap_or_default())?;
                let result = services
                    .terminals
                    .read(
                        &owner,
                        id,
                        ReadRequest {
                            offset: args.get("offset").and_then(Value::as_u64).map(|v| v as usize),
                            count: args.get("count").and_then(Value::as_u64).map(|v| v as usize),
                        },
                    )
                    .map_err(terminal_failure)?;
                Ok(json!({
                    "text": result.text,
                    "totalLines": result.total_lines,
                    "lineBegin": result.line_begin,
                    "lineEnd": result.line_end,
                    "truncated": result.truncated,
                }))
            })
        }),
        project_content: None,
        finalize_content: Some(Arc::new(|_exec, result: &ToolExecutionResult| {
            finalize_text(result)
        })),
        present_call: Some(Arc::new(|args: &Value| {
            Some(ToolCallView::Generic(GenericCallView {
                title: format!(
                    "Read terminal {}",
                    args["sessionId"].as_str().unwrap_or_default()
                ),
                kind: Some(ToolCallKind::Read),
                raw_input: Some(args.clone()),
                ..GenericCallView::default()
            }))
        })),
        present_result: None,
    })
    .expect("terminal_read schema compiles")
}

fn terminal_signal(services: Services) -> ToolDefinition {
    let render_services = services.clone();
    let execute_services = services;
    define_tool(DefineToolOptions {
        name: "terminal_signal".into(),
        description: pty::TERMINAL_SIGNAL_DESCRIPTION.into(),
        parameters: json!({
            "sessionId": {"type": "string", "required": true, "description": "Terminal session id."},
            "signal": {
                "type": "string",
                "required": true,
                "enum": pty::ALLOWED_SIGNALS.to_vec(),
                "description": "Signal to deliver. Shell-targeted SIGKILL is rejected; use terminal_close.",
            },
        }),
        output_schema: json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "delivered": {"type": "boolean", "required": true, "const": true},
                "targetPgid": {"type": "integer", "required": true},
            },
        }),
        render: Arc::new(move |args, value| {
            let text = pty::render_signal(
                args["signal"].as_str().unwrap_or_default(),
                value["targetPgid"].as_i64().unwrap_or_default(),
            );
            render_text(&text, render_services.config.max_result_bytes)
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: None,
        execute: Arc::new(move |args, exec| {
            let services = execute_services.clone();
            Box::pin(async move {
                let agent = agent_of(&exec)?;
                let owner = owner_of(&agent);
                let id = session_id(args["sessionId"].as_str().unwrap_or_default())?;
                let signal = signal_of(args["signal"].as_str().unwrap_or_default())?;
                let target = services
                    .terminals
                    .signal(&owner, id, signal)
                    .await
                    .map_err(terminal_failure)?;
                Ok(json!({"delivered": true, "targetPgid": target}))
            })
        }),
        project_content: None,
        finalize_content: Some(Arc::new(|_exec, result: &ToolExecutionResult| {
            finalize_text(result)
        })),
        present_call: Some(Arc::new(|args: &Value| {
            Some(ToolCallView::Generic(GenericCallView {
                title: format!(
                    "Signal terminal {}",
                    args["sessionId"].as_str().unwrap_or_default()
                ),
                kind: Some(ToolCallKind::Execute),
                raw_input: Some(args.clone()),
                ..GenericCallView::default()
            }))
        })),
        present_result: None,
    })
    .expect("terminal_signal schema compiles")
}

fn terminal_close(services: Services) -> ToolDefinition {
    let render_services = services.clone();
    let execute_services = services;
    define_tool(DefineToolOptions {
        name: "terminal_close".into(),
        description: pty::TERMINAL_CLOSE_DESCRIPTION.into(),
        parameters: json!({
            "sessionId": {"type": "string", "required": true, "description": "Terminal session id."},
        }),
        output_schema: json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "sessionId": {"type": "string", "required": true},
                "outcome": {
                    "type": "string",
                    "required": true,
                    "enum": ["closed", "already-closing"],
                },
            },
        }),
        render: Arc::new(move |_args, value| {
            let text = pty::render_close(
                value["sessionId"].as_str().unwrap_or_default(),
                value["outcome"].as_str() == Some("closed"),
            );
            render_text(&text, render_services.config.max_result_bytes)
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: None,
        execute: Arc::new(move |args, exec| {
            let services = execute_services.clone();
            Box::pin(async move {
                let agent = agent_of(&exec)?;
                let owner = owner_of(&agent);
                let id = session_id(args["sessionId"].as_str().unwrap_or_default())?;
                let closed = services
                    .terminals
                    .kill(&owner, id, "model request")
                    .await
                    .map_err(terminal_failure)?;
                Ok(json!({
                    "sessionId": id.to_string(),
                    "outcome": if closed { "closed" } else { "already-closing" },
                }))
            })
        }),
        project_content: None,
        finalize_content: Some(Arc::new(|_exec, result: &ToolExecutionResult| {
            finalize_text(result)
        })),
        present_call: Some(Arc::new(|args: &Value| {
            Some(ToolCallView::Generic(GenericCallView {
                title: format!(
                    "Close terminal {}",
                    args["sessionId"].as_str().unwrap_or_default()
                ),
                kind: Some(ToolCallKind::Delete),
                ..GenericCallView::default()
            }))
        })),
        present_result: None,
    })
    .expect("terminal_close schema compiles")
}

fn terminal_list(services: Services) -> ToolDefinition {
    let render_services = services.clone();
    let execute_services = services;
    define_tool(DefineToolOptions {
        name: "terminal_list".into(),
        description: pty::TERMINAL_LIST_DESCRIPTION.into(),
        parameters: json!({}),
        output_schema: json!({
            "type": "array",
            "items": session_snapshot_schema(),
        }),
        render: Arc::new(move |_args, value| {
            let rows: Vec<pty::SessionSnapshot> = value
                .as_array()
                .map(|entries| {
                    entries
                        .iter()
                        .map(|entry| pty::SessionSnapshot {
                            session_id: entry["sessionId"].as_str().unwrap_or_default().into(),
                            name: entry["name"].as_str().map(str::to_owned),
                            type_: entry["type"].as_str().unwrap_or_default().into(),
                            pid: entry["pid"].as_i64(),
                            status: status_of_json(&entry["status"]),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let text = pty::render_list(&rows, render_services.config.max_result_bytes);
            render_text(&text, render_services.config.max_result_bytes)
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: None,
        execute: Arc::new(move |_args, exec| {
            let services = execute_services.clone();
            Box::pin(async move {
                let agent = agent_of(&exec)?;
                let owner = owner_of(&agent);
                let rows: Vec<Value> = services
                    .terminals
                    .list(&owner)
                    .iter()
                    .map(snapshot_json)
                    .collect();
                Ok(Value::Array(rows))
            })
        }),
        project_content: None,
        finalize_content: Some(Arc::new(|_exec, result: &ToolExecutionResult| {
            finalize_text(result)
        })),
        present_call: Some(Arc::new(|_args: &Value| {
            Some(ToolCallView::Generic(GenericCallView {
                title: "List terminal sessions".into(),
                kind: Some(ToolCallKind::Read),
                ..GenericCallView::default()
            }))
        })),
        present_result: None,
    })
    .expect("terminal_list schema compiles")
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_core_tools::units::u022b::contracts::ToolExecutionInput;
    use dsh_prelude::serde_json::json;

    const TOOL_NAMES: [&str; 6] = [
        "terminal_open",
        "terminal_send",
        "terminal_read",
        "terminal_signal",
        "terminal_close",
        "terminal_list",
    ];

    struct ServicesProvider {
        terminals: Arc<TerminalService>,
        tools: Arc<ToolRegistry>,
        prompt: Arc<SystemPrompt>,
        working_directory: Arc<WorkingDirectoryService>,
    }

    #[async_trait]
    impl Plugin for ServicesProvider {
        fn name(&self) -> &'static str {
            "tool-terminal-services"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(TERMINALS_SERVICE_KEY, Arc::clone(&self.terminals))?;
            ctx.provide(TOOLS_SERVICE_KEY, Arc::clone(&self.tools))?;
            ctx.provide(SYSTEM_PROMPT_SERVICE_KEY, Arc::clone(&self.prompt))?;
            ctx.provide(
                WORKING_DIRECTORY_SERVICE_KEY,
                Arc::clone(&self.working_directory),
            )?;
            Ok(())
        }
    }

    struct Harness {
        runtime: dsh_cordis::Runtime,
        tools: Arc<ToolRegistry>,
        prompt: Arc<SystemPrompt>,
    }

    async fn mounted(config: Value) -> Harness {
        let tools = Arc::new(ToolRegistry::new());
        let prompt = Arc::new(SystemPrompt::new());
        let working_directory = WorkingDirectoryService::new(
            Arc::new(dsh_session_working_directory::units::u030c::HostFsFacade),
            Default::default(),
            || std::env::temp_dir().to_string_lossy().into_owned(),
            None,
        )
        .expect("working directory service");
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&ServicesProvider {
                terminals: Arc::new(TerminalService::default()),
                tools: Arc::clone(&tools),
                prompt: Arc::clone(&prompt),
                working_directory,
            })
            .await
            .unwrap();
        runtime
            .mount(&ToolTerminalPlugin::parse(config).unwrap())
            .await
            .unwrap();
        Harness {
            runtime,
            tools,
            prompt,
        }
    }

    fn definition(harness: &Harness, name: &str) -> Arc<ToolDefinition> {
        harness
            .tools
            .get(name, None)
            .unwrap_or_else(|| panic!("{name} is registered"))
    }

    #[test]
    fn config_defaults_and_range_checks_match_the_schema() {
        assert_eq!(
            ResolvedConfig::from_value(&Value::Null).unwrap(),
            ResolvedConfig::default()
        );
        assert_eq!(
            ResolvedConfig::from_value(&json!({
                "enableRunInBackground": false,
                "maxResultBytes": 64,
            }))
            .unwrap(),
            ResolvedConfig {
                enable_run_in_background: false,
                max_result_bytes: 64,
            }
        );
        assert_eq!(
            ResolvedConfig::from_value(&json!({"maxResultBytes": 63}))
                .unwrap_err()
                .to_string(),
            "tool-terminal: maxResultBytes must be a safe integer of at least 64"
        );
        assert!(
            ResolvedConfig::from_value(&json!({"enableRunInBackground": "yes"})).is_err(),
            "a non-boolean toggle is rejected"
        );
    }

    #[tokio::test]
    async fn apply_registers_six_tools_and_the_pty_prompt_section() {
        let harness = mounted(json!({})).await;
        for name in TOOL_NAMES {
            assert!(
                harness.tools.get(name, None).is_some(),
                "{name} is registered"
            );
        }
        let assembly = harness.prompt.assemble(None).expect("prompt assembles");
        let section = assembly
            .sections
            .iter()
            .find(|section| section.name == SECTION_NAME)
            .expect("tool:pty section registered");
        assert_eq!(section.text, pty::SYSTEM_PROMPT_TEXT);
        assert_eq!(section.order, 1700, "TOOL_PTY placement");
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn each_missing_service_fails_loudly() {
        for (service, provider) in [
            ("terminals", 0_usize),
            ("tools", 1),
            ("systemPrompt", 2),
            ("workingDirectory", 3),
        ] {
            let mut runtime = dsh_cordis::Runtime::new();
            runtime
                .mount(&PartialServices { skip: provider })
                .await
                .unwrap();
            let error = runtime
                .mount(&ToolTerminalPlugin::parse(json!({})).unwrap())
                .await
                .unwrap_err();
            assert!(
                format!("{error:#}")
                    .contains(&format!("tool-terminal: missing required service {service}")),
                "{error:#}"
            );
        }
    }

    struct PartialServices {
        skip: usize,
    }

    #[async_trait]
    impl Plugin for PartialServices {
        fn name(&self) -> &'static str {
            "tool-terminal-partial-services"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            if self.skip != 0 {
                ctx.provide(TERMINALS_SERVICE_KEY, Arc::new(TerminalService::default()))?;
            }
            if self.skip != 1 {
                ctx.provide(TOOLS_SERVICE_KEY, Arc::new(ToolRegistry::new()))?;
            }
            if self.skip != 2 {
                ctx.provide(SYSTEM_PROMPT_SERVICE_KEY, Arc::new(SystemPrompt::new()))?;
            }
            if self.skip != 3 {
                let service = WorkingDirectoryService::new(
                    Arc::new(dsh_session_working_directory::units::u030c::HostFsFacade),
                    Default::default(),
                    || std::env::temp_dir().to_string_lossy().into_owned(),
                    None,
                )
                .expect("working directory service");
                ctx.provide(WORKING_DIRECTORY_SERVICE_KEY, Arc::new(service))?;
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn every_tool_requires_an_initiating_agent() {
        let harness = mounted(json!({})).await;
        let valid = [
            ("terminal_open", json!({"type": "shell"})),
            ("terminal_send", json!({"sessionId": "pty-1", "text": "ls"})),
            ("terminal_read", json!({"sessionId": "pty-1"})),
            (
                "terminal_signal",
                json!({"sessionId": "pty-1", "signal": "SIGINT"}),
            ),
            ("terminal_close", json!({"sessionId": "pty-1"})),
            ("terminal_list", json!({})),
        ];
        for (name, arguments) in valid {
            let result = harness
                .tools
                .execute_input(ToolExecutionInput::root(
                    "call-1",
                    name,
                    arguments,
                    ToolSignal::new(),
                ))
                .await;
            let error = result.error.expect("agent-less calls fail");
            assert_eq!(error.message, pty::CONTEXT_ERROR, "{name}");
            let info = error.info.expect("coded failure");
            assert_eq!(info.name, "ToolContextUnavailableError");
            assert_eq!(info.code, "TOOL_CONTEXT_UNAVAILABLE");
        }
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn empty_arguments_are_rejected_with_the_source_diagnostics() {
        let harness = mounted(json!({})).await;
        // `terminal_open` validates its `type` before requiring an Agent.
        let result = harness
            .tools
            .execute_input(ToolExecutionInput::root(
                "call-1",
                "terminal_open",
                json!({"type": ""}),
                ToolSignal::new(),
            ))
            .await;
        let error = result.error.expect("an empty type fails");
        let info = error.info.as_ref().expect("coded failure");
        assert_eq!(info.code, "INVALID_ARGS");
        assert_eq!(
            error.message,
            dsh_core_tools::units::u022b::contracts::ToolArgsError::new(vec![
                pty::EMPTY_TYPE_ERROR.to_owned()
            ])
            .to_string()
        );
        harness.runtime.shutdown().await;

        // `terminal_send` resolves the Agent first, exactly as the oracle does,
        // so the empty-id diagnostic is asserted on the helper directly.
        let error = session_id("").unwrap_err();
        let info = error.info().expect("coded failure");
        assert_eq!(info.code, "INVALID_ARGS");
        assert_eq!(
            error.message,
            dsh_core_tools::units::u022b::contracts::ToolArgsError::new(vec![
                pty::EMPTY_SESSION_ID_ERROR.to_owned()
            ])
            .to_string()
        );
    }

    #[tokio::test]
    async fn a_value_the_registry_cannot_have_minted_reports_an_unknown_session() {
        let harness = mounted(json!({})).await;
        let result = harness
            .tools
            .execute_input(ToolExecutionInput::root(
                "call-1",
                "terminal_read",
                json!({"sessionId": "not-a-session"}),
                ToolSignal::new(),
            ))
            .await;
        // The agent gate is checked first, so an agent-less call reports the
        // context error before id resolution. This asserts the id helper itself.
        assert!(result.error.is_some());
        let failure = session_id("not-a-session").unwrap_err();
        assert_eq!(failure.message, "unknown PTY session not-a-session");
        assert_eq!(
            failure.code.as_deref(),
            Some(dsh_terminal_terminal::units::u114b::error_codes::NO_SESSION)
        );
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn render_wiring_matches_the_unit_copy() {
        let harness = mounted(json!({})).await;
        let spawn = definition(&harness, "terminal_open");
        let blocks = (spawn.output.render)(
            &json!({}),
            &json!({
                "sessionId": "pty-1",
                "name": "main",
                "type": "shell",
                "pid": 4242,
                "status": {"kind": "running"},
                "motd": "welcome",
            }),
        )
        .unwrap();
        match &blocks[0] {
            ContentBlock::Text { text, .. } => assert_eq!(
                text,
                "started terminal session pty-1 (main) [type: shell]\nwelcome"
            ),
            other => panic!("expected one text block, got {other:?}"),
        }

        let send = definition(&harness, "terminal_send");
        let blocks = (send.output.render)(
            &json!({}),
            &json!({
                "kind": "foreground",
                "viewport": "output text",
                "waitReason": "inferred_idle",
                "sessionStatus": {"kind": "running"},
                "truncated": false,
            }),
        )
        .unwrap();
        match &blocks[0] {
            ContentBlock::Text { text, .. } => assert_eq!(
                text,
                "output text\n[wait: inferred_idle]\n[session: running]"
            ),
            other => panic!("expected one text block, got {other:?}"),
        }

        let read = definition(&harness, "terminal_read");
        let blocks = (read.output.render)(
            &json!({}),
            &json!({
                "text": "line1\nline2",
                "totalLines": 10,
                "lineBegin": 3,
                "lineEnd": 4,
                "truncated": false,
            }),
        )
        .unwrap();
        match &blocks[0] {
            ContentBlock::Text { text, .. } => {
                assert_eq!(text, "line1\nline2\n[lines: 3-4 of 10]");
            }
            other => panic!("expected one text block, got {other:?}"),
        }

        let list = definition(&harness, "terminal_list");
        let blocks = (list.output.render)(&json!({}), &json!([])).unwrap();
        match &blocks[0] {
            ContentBlock::Text { text, .. } => assert_eq!(text, "(no terminal sessions)"),
            other => panic!("expected one text block, got {other:?}"),
        }

        let close = definition(&harness, "terminal_close");
        let blocks = (close.output.render)(
            &json!({}),
            &json!({"sessionId": "pty-1", "outcome": "closed"}),
        )
        .unwrap();
        match &blocks[0] {
            ContentBlock::Text { text, .. } => assert_eq!(text, "closed terminal session pty-1"),
            other => panic!("expected one text block, got {other:?}"),
        }

        let signal = definition(&harness, "terminal_signal");
        let blocks = (signal.output.render)(
            &json!({"signal": "SIGINT"}),
            &json!({"delivered": true, "targetPgid": 777}),
        )
        .unwrap();
        match &blocks[0] {
            ContentBlock::Text { text, .. } => {
                assert_eq!(text, "delivered SIGINT to foreground process group 777");
            }
            other => panic!("expected one text block, got {other:?}"),
        }
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn background_mode_follows_configuration_in_the_schema_and_description() {
        let enabled = mounted(json!({})).await;
        let send = definition(&enabled, "terminal_send");
        assert!(
            send.parameters["properties"]
                .get("run_in_background")
                .is_some()
        );
        assert!(send.description.ends_with("job_output/job_kill."));
        enabled.runtime.shutdown().await;

        let disabled = mounted(json!({"enableRunInBackground": false})).await;
        let send = definition(&disabled, "terminal_send");
        assert!(
            send.parameters["properties"]
                .get("run_in_background")
                .is_none()
        );
        assert!(!send.description.contains("Background mode"));
        disabled.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn output_is_head_bounded_by_max_result_bytes() {
        let harness = mounted(json!({"maxResultBytes": 64})).await;
        let list = definition(&harness, "terminal_list");
        let long = "x".repeat(4096);
        let blocks = (list.output.render)(
            &json!({}),
            &json!([{
                "sessionId": "pty-1",
                "type": long,
                "status": {"kind": "running"},
            }]),
        )
        .unwrap();
        match &blocks[0] {
            ContentBlock::Text { text, .. } => {
                assert!(text.len() <= 64, "{}", text.len());
                assert!(text.ends_with(pty::TRUNCATED));
            }
            other => panic!("expected one text block, got {other:?}"),
        }
        harness.runtime.shutdown().await;
    }

    /// One live Agent over an in-memory session; no worker, no model.
    fn test_agent() -> Arc<Agent> {
        use dsh_core::session_header::SessionHeader;
        use dsh_core_agent::units::u031b::AgentOptions;
        use dsh_core_session::units::u023a::LiveSession;
        let header = SessionHeader::new(dsh_core::ids::SessionId::from("terminal-tools"), 1_700_000_000_000);
        let session = LiveSession::new(header, Vec::new()).expect("in-memory session");
        Agent::compose(session, AgentOptions::default()).expect("agent composes")
    }

    #[tokio::test]
    async fn an_owner_scoped_call_reaches_the_pty_registry() {
        let harness = mounted(json!({})).await;
        let agent = test_agent();
        let mut input = ToolExecutionInput::root(
            "call-1",
            "terminal_list",
            json!({}),
            ToolSignal::new(),
        );
        input.agent = Some(Arc::clone(&agent));
        let result = harness.tools.execute_input(input).await;
        assert!(
            result.error.is_none(),
            "listing a fresh owner succeeds: {:?}",
            result.error
        );
        assert_eq!(result.value, Some(json!([])));

        // An id the registry cannot have minted reports the registry's own
        // unknown-session failure rather than a schema violation.
        let mut input = ToolExecutionInput::root(
            "call-2",
            "terminal_read",
            json!({"sessionId": "pty-9"}),
            ToolSignal::new(),
        );
        input.agent = Some(agent);
        let result = harness.tools.execute_input(input).await;
        let error = result.error.expect("an unknown session fails");
        assert_eq!(error.message, "unknown PTY session pty-9");
        assert_eq!(
            error.info.expect("coded failure").code,
            dsh_terminal_terminal::units::u114b::error_codes::NO_SESSION
        );
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn presentation_views_match_the_source_cards() {
        let harness = mounted(json!({})).await;
        let open = definition(&harness, "terminal_open");
        let view = (open.present_call.as_ref().unwrap())(&json!({"name": "main", "type": "shell"}))
            .expect("generic card");
        assert_eq!(
            dsh_prelude::serde_json::to_value(&view).unwrap(),
            json!({"card": "generic", "title": "Open terminal main", "kind": "execute"})
        );

        let send = definition(&harness, "terminal_send");
        let view = (send.present_call.as_ref().unwrap())(
            &json!({"sessionId": "pty-1", "text": "ls -la"}),
        )
        .expect("terminal card");
        assert_eq!(
            dsh_prelude::serde_json::to_value(&view).unwrap(),
            json!({"card": "terminal", "title": "ls -la", "description": "Terminal pty-1"})
        );

        let background = (send.present_call.as_ref().unwrap())(
            &json!({"sessionId": "pty-1", "text": "ls", "run_in_background": true}),
        )
        .unwrap();
        assert_eq!(
            dsh_prelude::serde_json::to_value(&background).unwrap(),
            json!({
                "card": "generic",
                "title": "Send to terminal pty-1 in background",
                "kind": "execute",
                "rawInput": "ls",
            })
        );
        harness.runtime.shutdown().await;
    }
}
