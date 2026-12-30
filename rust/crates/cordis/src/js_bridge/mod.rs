//! Versioned hybrid JavaScript compatibility bridge facade.
//!
//! Keeps the Rust core (`Runtime`, `Context`, `EffectBag`, `Waterfall`) native
//! while isolating legacy `cordis.yml` `!!js` evaluation and existing JS plugin
//! execution behind the replaceable [`JsBridge`] trait.

mod late_registrations;
mod node_worker;
mod plugin_processes;
#[cfg(test)]
mod page_config;
mod remote_endpoints;
mod settings_forms;
#[cfg(unix)]
mod sync_channel;
mod worker_idle;
mod preset_text;
mod yaml_dialect;

pub use late_registrations::{LateRegistrations, is_worker_change, repeat_worker_change};
pub use node_worker::{HostProgram, NodeJsBridge, NodeJsBridgeConfig, host_hears};
pub use plugin_processes::{end_plugin_processes, own_plugin_process_groups};
pub use remote_endpoints::{PageBytes, PageFailure, PageReply, PluginEndpoint};
pub use worker_idle::{
    JsIdleEligibility, JsIdleRow, in_exclusive_call, signals as worker_idle_signals, within_worker_service_call,
};
pub use preset_text::stringify_preset_yaml;
pub use yaml_dialect::{
    JS_EXPR_KEY, contains_js_expr, is_js_expr, js_expr_node, parse_entry_yaml,
    stringify_entry_yaml, validate_entry_options,
};

use crate::{Context, ContextError, Plugin};
use dsh_prelude::{
    async_trait,
    serde::{Deserialize, Serialize},
    serde_json::{Map, Value},
    thiserror,
};

/// Host operations exposed to one in-flight JavaScript tool execution.
///
/// Implementations live on the native side of the mirror and own the live
/// Agent/Session objects that cannot cross the JSON transport. Method names
/// are oracle service methods (`workingDirectory.ensure`, for example); the
/// worker invokes them only while the owning tool execution is active.
#[async_trait]
pub trait JsToolInvocationHost: Send + Sync {
    /// Invoke one oracle service method. Arguments and results are lossless
    /// JSON values; object identity facts needed by the implementation are
    /// resolved from the invocation captured on the native side.
    async fn invoke_service(
        &self,
        service: &str,
        method: &str,
        args: Value,
    ) -> Result<Value, String>;
}
use std::{borrow::Cow, collections::BTreeMap, path::PathBuf, sync::Arc};

/// Current protocol version of the JS compatibility bridge facade.
pub const JS_BRIDGE_PROTOCOL_VERSION: u32 = 1;

/// Canonical Cordis service key under which a [`JsBridge`] handle is registered.
pub const JS_BRIDGE_SERVICE_KEY: &str = "cordis.jsBridge";

/// Canonical Cordis service key under which a [`JsToolMirror`] implementation
/// is mounted by the owning native tools composition. When present,
/// [`JsBridgePlugin`] mirrors captured tool registrations into it during
/// activation, exactly where the oracle's `ctx.tools.register` commits.
pub const JS_TOOL_MIRROR_SERVICE_KEY: &str = "cordis.jsToolMirror";

/// Proves from source alone that importing and applying a Host module does
/// nothing, so a Loader row can mount without importing it.
pub trait JsActivationPolicy: Send + Sync {
    /// `Some(name)` when `entry_file` is provably inert; `name` is the module's
    /// exported `name`, if it has one.
    fn inert(&self, entry_file: &std::path::Path) -> Option<Option<String>>;

    /// Whether `specifier` may be inert or deferrable at all. `false` skips the
    /// entry resolution round trip for rows already known to load eagerly.
    fn may_defer(&self, _specifier: &str) -> bool {
        true
    }

    /// The snapshot key of a row whose entry is re-proved a lazy candidate:
    /// it covers the package's reachable Host code, the row, the specifier
    /// and the config. `None` keeps the row eager.
    fn lazy_key(
        &self,
        _entry_file: &std::path::Path,
        _row: &str,
        _specifier: &str,
        _config: &Value,
    ) -> Option<String> {
        None
    }

    /// Whether `row` has a recorded snapshot at all: rows without one skip
    /// the entry resolution and the key digest entirely.
    fn has_snapshot(&self, _row: &str) -> bool {
        true
    }

    /// The recorded snapshot for `key`, unless it was promoted to eager.
    fn load_snapshot(&self, _key: &str) -> Option<JsLazySnapshot> {
        None
    }

    /// Persist a snapshot; ignored for a promoted key.
    fn store_snapshot(&self, _key: &str, _snapshot: &JsLazySnapshot) {}

    /// Load this key eagerly from now on and never record it again.
    fn promote(&self, _key: &str) {}
}

/// What a deferred row registers, recorded from an eager activation that
/// registered nothing else, replayed as stand-ins on later boots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsLazySnapshot {
    pub resolved_name: String,
    pub declared_inject: Vec<String>,
    pub tools: Vec<JsToolCapture>,
    pub commands: Vec<JsCommandCapture>,
}

/// A row the Loader mounts from its snapshot instead of importing it.
#[derive(Debug, Clone, PartialEq)]
pub struct JsLazyModule {
    pub key: String,
    pub snapshot: JsLazySnapshot,
}

/// Activates a deferred row on first use and names the live callback that
/// replaces one stand-in placeholder.
#[async_trait]
pub trait JsLazyTarget: Send + Sync {
    /// `placeholder` is `tool<US>name` or `command<US>name`.
    async fn live_callback(&self, placeholder: &str) -> Result<String, JsBridgeError>;

    /// The worker every live activation ran in is gone: forget the stale
    /// activation id and callback map so the next use wakes into the fresh
    /// worker instead of translating to dead callback ids. Default no-op
    /// keeps non-row targets implementable.
    async fn reset_for_worker_exit(&self) {}

    /// One activity sample for host recycling decisions — see
    /// [`NodeJsBridge::lazy_target_activity`]. Default: unknown.
    fn activity(&self) -> JsLazyTargetActivity {
        JsLazyTargetActivity::default()
    }
}

/// What the host needs to decide whether a lazy row may cool or its worker
/// may recycle: whether a live activation exists, its id, and the last use
/// time (unix millis) of any stand-in belonging to the target.
#[derive(Debug, Clone, Default)]
pub struct JsLazyTargetActivity {
    pub live_activation_id: Option<String>,
    pub last_use_unix_ms: Option<u64>,
}

/// The stand-in callback id of `name` on lazy target `target`.
pub fn lazy_callback_id(target: &str, kind: &str, name: &str) -> String {
    format!("lazy\u{1f}{target}\u{1f}{kind}\u{1f}{name}")
}

/// `(target, "kind<US>name")` of a stand-in callback id.
pub fn parse_lazy_callback_id(callback_id: &str) -> Option<(&str, &str)> {
    callback_id.strip_prefix("lazy\u{1f}")?.split_once('\u{1f}')
}

/// The snapshot an eager activation can be replayed from: only tools and
/// commands without routing scopes or availability predicates, no services,
/// no other captures and no other effects.
pub fn lazy_snapshot_of(activation: &JsActivation) -> Option<JsLazySnapshot> {
    let replayable = activation.other_effects == Some(0)
        && activation.provided_services.is_empty()
        && activation.prompt_section_captures.is_empty()
        && activation.web_route_captures.is_empty()
        && activation.web_index_tap_captures.is_empty()
        && activation.web_upgrade_captures.is_empty()
        && activation.llm_adapter_captures.is_empty()
        && activation.llm_directory_captures.is_empty()
        && activation.agent_preset_captures.is_empty()
        && !(activation.tool_captures.is_empty() && activation.command_captures.is_empty())
        && activation
            .tool_captures
            .iter()
            // The worker writes a tool's guidance into the prompt, so a row
            // that is not loaded there would lose it.
            .all(|tool| tool.routing_key.is_none() && !tool.has_when && tool.guidance.is_none())
        && activation
            .command_captures
            .iter()
            .all(|command| command.routing_key.is_none());
    replayable.then(|| JsLazySnapshot {
        resolved_name: activation.resolved_name.clone(),
        declared_inject: activation.declared_inject.clone(),
        tools: activation.tool_captures.clone(),
        commands: activation.command_captures.clone(),
    })
}

/// Whether two snapshots describe the same registrations, ignoring the
/// callback ids each activation assigns.
pub fn same_registrations(a: &JsLazySnapshot, b: &JsLazySnapshot) -> bool {
    let tools = |s: &JsLazySnapshot| {
        s.tools
            .iter()
            .map(|t| JsToolCapture { callback_id: String::new(), ..t.clone() })
            .collect::<Vec<_>>()
    };
    let commands = |s: &JsLazySnapshot| {
        s.commands
            .iter()
            .map(|c| JsCommandCapture { callback_id: String::new(), ..c.clone() })
            .collect::<Vec<_>>()
    };
    a.declared_inject == b.declared_inject && tools(a) == tools(b) && commands(a) == commands(b)
}

/// Native mirror sink for captured JS tool registrations.
///
/// Implemented by the canonical tool-registry owner (see
/// `dsh-core-tools::units::u022a::js_mirror`); the cordis crate deliberately
/// depends on none of the tool wire types, so the registry side implements
/// this object-safe seam.
pub trait JsToolMirror: Send + Sync {
    /// Ask plugins about every tool call from now on, also those of plugins
    /// that never register a tool.
    fn attach_hooks(&self, _bridge: &Arc<dyn JsBridge>) {}

    /// Mirror one capture and return the activating fiber's removal effect.
    fn mirror_tool(
        &self,
        capture: &JsToolCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<Box<dyn FnOnce() + Send>, String>;
}

/// Native mirror sink for captured JS human-command registrations.
///
/// Implemented by the canonical commands runtime owner; the cordis crate keeps
/// the object-safe seam dependency-free exactly like [`JsToolMirror`].
pub trait JsCommandMirror: Send + Sync {
    /// Mirror one captured registration into the native command registry. The
    /// returned disposer owns the registration for the activating fiber.
    fn mirror_command(
        &self,
        capture: &JsCommandCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<Box<dyn FnOnce() + Send>, String>;
}

/// Sized service wrapper publishing one [`JsCommandMirror`] on a native
/// [`crate::Context`] (trait objects cannot be provided directly).
pub struct JsCommandMirrorService(pub Arc<dyn JsCommandMirror>);

/// Registers agent preset definitions captured from a JS activation on the
/// native preset registry, owned by the activating plugin's context.
#[async_trait]
pub trait JsAgentPresetMirror: Send + Sync {
    /// Register `definition` as an effect of `ctx`.
    ///
    /// @param ctx - the activating plugin's context, which owns the preset.
    /// @param definition - the JSON preset definition the plugin passed.
    /// @returns an error when the definition is invalid or duplicates a preset.
    async fn mirror_preset(&self, ctx: &Context, definition: &Value) -> anyhow::Result<()>;
}

/// Sized service wrapper publishing one [`JsAgentPresetMirror`].
pub struct JsAgentPresetMirrorService(pub Arc<dyn JsAgentPresetMirror>);

/// Canonical Cordis service key of the [`JsAgentPresetMirror`].
pub const JS_AGENT_PRESET_MIRROR_SERVICE_KEY: &str = "cordis.jsAgentPresetMirror";

/// Canonical Cordis service key under which the native commands composition
/// mounts its [`JsCommandMirror`].
pub const JS_COMMAND_MIRROR_SERVICE_KEY: &str = "cordis.jsCommandMirror";

/// One approval question projected back out of the isolated JavaScript worker.
///
/// `agent_id` is the live native Agent/Session identity. `cancellation` is
/// carried as a worker correlation id rather than as a JavaScript object; the
/// worker sends a separate cancellation notification when the original tool
/// signal aborts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsApprovalRequest {
    pub request_id: String,
    pub agent_id: String,
    pub tool_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_reason: Option<Value>,
}

/// Native owner answering worker-projected approval requests.
pub trait JsApprovalHandler: Send + Sync {
    fn request(
        &self,
        request: JsApprovalRequest,
    ) -> futures::future::BoxFuture<'static, Result<String, String>>;

    fn cancel(&self, _request_id: &str) {}
}

/// What the worker hears of a call no handler owns. The log names each such
/// service once: a plugin often hides the failure and goes on without it.
fn unknown_service_call(service: &str) -> String {
    static NAMED: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
    if NAMED.lock().is_ok_and(|mut named| named.insert(service.to_owned())) {
        dsh_prelude::tracing::warn!(service, "a plugin called a service of the app that nothing here answers");
    }
    format!("unknown worker service call {service}")
}

/// Native owner answering worker-originated oracle service operations outside
/// mirrored tool executions.
///
/// Oracle service surfaces such as `ctx.subagents` and `ctx.agents` are live
/// in-process objects in the TypeScript runtime; inside the isolated worker
/// they appear as projections whose operations cross the transport here.
/// `service` names the projection operation (`subagents/startActivation`, for
/// example). Implementations resolve live Agent/Session identity facts —
/// which cannot cross the JSON transport as objects — against the canonical
/// native registries, preserving the oracle's exact-live authority rule.
#[async_trait]
pub trait JsHostServiceHandler: Send + Sync {
    /// Invoke one projection operation, or return `Ok(None)` when this handler
    /// does not own the named operation.
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String>;

    /// Answer an operation whose rc.3 member returns its value directly, or
    /// return `None` when this handler does not own it. The worker is blocked
    /// until this returns, so it must not wait for the worker (see
    /// `sync_channel`).
    fn call_sync(&self, _service: &str, _params: &Value) -> Option<Result<Value, String>> {
        None
    }

    /// The worker process exited or was shut down. Every worker-side owner of
    /// what this handler holds for the worker (session handles, credential
    /// flows, attempts) is gone, so release it now instead of at process exit.
    fn worker_exited(&self) {}

    /// The worker was stopped while idle and is replayed on the next demand
    /// (`NodeJsBridge::suspend_if_idle`). Registrations made through this
    /// handler stay valid across the stop; release only per-run leftovers
    /// such as open streams or handles.
    fn worker_suspended(&self) {}

    /// Why the worker must not be stopped while idle, or `None`.
    fn idle_pin(&self) -> Option<String> {
        None
    }
}

/// One edited row of a running profile.
#[derive(Debug, Clone, Copy)]
pub struct JsRowConfigEdit<'a> {
    pub id: &'a str,
    /// The composed config the row runs with, expressions unevaluated.
    pub previous: &'a Value,
    /// The composed config it is to run with.
    pub config: &'a Value,
    /// `config` with its expressions evaluated.
    pub resolved: &'a Value,
}

/// Sized service wrapper publishing one [`JsToolMirror`] on a native
/// [`crate::Context`] (trait objects cannot be provided directly).
pub struct JsToolMirrorService(pub Arc<dyn JsToolMirror>);

/// Version tag exposed by every [`JsBridge`] implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum JsBridgeVersion {
    V1,
}

impl JsBridgeVersion {
    pub const fn as_u32(self) -> u32 {
        match self {
            Self::V1 => JS_BRIDGE_PROTOCOL_VERSION,
        }
    }
}

/// 1-based source position inside a `cordis.yml` or patch document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLocation {
    pub filename: Option<String>,
    pub line: usize,
    pub column: usize,
}

impl std::fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.filename {
            Some(file) => write!(f, "{file}:{}:{}", self.line, self.column),
            None => write!(f, "{}:{}", self.line, self.column),
        }
    }
}

/// One rejected entry option from [`validate_entry_options`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub message: String,
    pub path: Vec<String>,
}

/// Typed, structured failures produced by the JS compatibility bridge.
#[derive(Debug, thiserror::Error)]
pub enum JsBridgeError {
    #[error("JS compatibility bridge unavailable for {operation}: {reason}")]
    BridgeUnavailable {
        operation: &'static str,
        reason: String,
    },

    #[error("invalid cordis YAML: {message}")]
    YamlParse {
        message: String,
        location: Option<SourceLocation>,
    },

    #[error("invalid entry options ({} issue(s))", issues.len())]
    EntryValidation { issues: Vec<ValidationIssue> },

    #[error("failed to evaluate !!js expression `{expr}`: {message}")]
    ExpressionEval {
        expr: String,
        message: String,
        stack: Option<String>,
        location: Option<SourceLocation>,
    },

    #[error("cannot find plugin module `{specifier}`: {message}")]
    ModuleNotFound {
        specifier: String,
        message: String,
        location: Option<SourceLocation>,
    },

    #[error("failed to import plugin `{specifier}`: {message}")]
    PluginImport {
        specifier: String,
        message: String,
        stack: Option<String>,
    },

    #[error("plugin `{plugin_id}` ({specifier}) failed during apply: {message}")]
    PluginApply {
        plugin_id: String,
        specifier: String,
        message: String,
        stack: Option<String>,
    },

    #[error("plugin `{plugin_id}` failed during disposal: {message}")]
    PluginDispose { plugin_id: String, message: String },

    #[error("plugin `{plugin_id}` missing required service `{dependency}`")]
    MissingDependency {
        plugin_id: String,
        dependency: String,
    },

    #[error(transparent)]
    Context(#[from] ContextError),

    #[error("Plugins: {message}")]
    RuntimeTransport { message: String },

    /// A session mirror suffix was computed for worker generation `expected`
    /// but `current` would serve it; the caller resends the full history.
    #[error("plugin worker restarted (generation {expected} -> {current}); resend the session mirror")]
    WorkerRestarted { expected: u64, current: u64 },

    /// The failure of a tool or command itself. `identity` is the `(name, code)` of a thrown
    /// `HarnessError` and absent for any other error.
    #[error("{message}")]
    CallbackFailed {
        message: String,
        identity: Option<(String, String)>,
    },
}

/// Result of evaluating a `!!js` expression, preserving JS `undefined`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EvalValue {
    Undefined,
    Value(Value),
}

impl EvalValue {
    /// JavaScript `Boolean(value)` truthiness semantics for `disabled: !!js ...`.
    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Undefined => false,
            Self::Value(Value::Null) => false,
            Self::Value(Value::Bool(b)) => *b,
            Self::Value(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
            Self::Value(Value::String(s)) => !s.is_empty(),
            Self::Value(Value::Array(_)) | Self::Value(Value::Object(_)) => true,
        }
    }

    pub fn into_json(self) -> Value {
        match self {
            Self::Undefined => Value::Null,
            Self::Value(v) => v,
        }
    }
}

/// Wrapper for JSON-serializable service values shared between Rust and JS plugins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsServiceValue(pub Value);

/// A native service whose JSON value is read again for every plugin that
/// activates, for facts that still change while plugins load.
pub struct JsServiceSource(pub Box<dyn Fn() -> Value + Send + Sync>);

/// Evaluation scope supplied to `!!js` expressions and JS plugin `apply`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EvalScope {
    pub env: BTreeMap<String, String>,
    pub cwd: Option<PathBuf>,
    pub dsh_home: Option<PathBuf>,
    pub services: BTreeMap<String, Value>,
    pub service_names: Vec<String>,
    #[serde(default)]
    pub isolation_realms: BTreeMap<String, String>,
}

impl EvalScope {
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshot all currently registered services on a native Rust [`Context`].
    ///
    /// Services published as [`JsServiceValue`] or [`JsServiceSource`] expose their JSON value; other
    /// native Rust services record their presence in `service_names` so
    /// expressions like `!!js "!ctx.get('profileContext')"` observe them.
    pub fn from_context(ctx: &Context) -> Self {
        let mut scope = Self::default();
        scope.merge_context(ctx);
        scope
    }

    pub fn merge_context(&mut self, ctx: &Context) {
        let names = ctx.service_names();
        for name in names {
            if !self.service_names.contains(&name) {
                self.service_names.push(name.clone());
            }
            if let Some(source) = ctx.get_str::<JsServiceSource>(&name) {
                self.services.insert(name, (source.0)());
            } else if let Some(js_val) = ctx.get_str::<JsServiceValue>(&name) {
                self.services.insert(name, js_val.0.clone());
            }
        }
        self.service_names.sort();
        self.service_names.dedup();
    }

    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    pub fn with_cwd(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    pub fn with_dsh_home(mut self, home: impl Into<PathBuf>) -> Self {
        self.dsh_home = Some(home.into());
        self
    }

    pub fn with_service(mut self, name: impl Into<String>, value: Value) -> Self {
        let name = name.into();
        if !self.service_names.contains(&name) {
            self.service_names.push(name.clone());
        }
        self.services.insert(name, value);
        self
    }

    pub fn service_key<'a>(&self, name: &'a str) -> Cow<'a, str> {
        match self.isolation_realms.get(name) {
            Some(realm) => Cow::Owned(format!("cordis-js-isolate:{realm}:{name}")),
            None => Cow::Borrowed(name),
        }
    }
}

/// Static metadata extracted when inspecting a JS plugin module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsPluginMetadata {
    pub specifier: String,
    pub resolved_name: String,
    pub declared_inject: Vec<String>,
    pub has_default_export: bool,
}

/// Configuration for loading and mounting one existing JS plugin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsPluginSpec {
    pub id: String,
    pub specifier: String,
    pub base_url: Option<String>,
    pub config: Value,
    pub disabled: Option<Value>,
    pub inject: Vec<String>,
    /// Keep the plugin when its start fails and say so in
    /// [`JsActivation::failure`]. Otherwise the failure is the result.
    #[serde(default)]
    pub keep_failed: bool,
}

impl JsPluginSpec {
    pub fn new(id: impl Into<String>, specifier: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            specifier: specifier.into(),
            base_url: None,
            config: Value::Object(Map::new()),
            disabled: None,
            inject: Vec::new(),
            keep_failed: false,
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = Some(base_url.into());
        self
    }

    pub fn with_config(mut self, config: Value) -> Self {
        self.config = config;
        self
    }

    pub fn with_disabled(mut self, disabled: Value) -> Self {
        self.disabled = Some(disabled);
        self
    }

    pub fn with_inject(mut self, inject: Vec<String>) -> Self {
        self.inject = inject;
        self
    }
}

/// Structured log level captured from a JS plugin's `ctx.logger`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JsLogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

/// Structured log entry captured during JS plugin activation or disposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsLogRecord {
    pub level: JsLogLevel,
    pub message: String,
}

/// One tool registration captured from a JS plugin's `ctx.tools.register` call.
///
/// Function-valued facets (execute, render, presenters) stay live inside the
/// bridge backend under `callback_id`; every serialized facet is the exact
/// oracle `defineTool` projection (compiled JSON Schema parameters and output).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsToolCapture {
    pub callback_id: String,
    #[serde(default)]
    pub routing_key: Option<u64>,
    pub name: String,
    pub description: String,
    pub parameters: Map<String, Value>,
    pub output_schema: Value,
    #[serde(default)]
    pub timeout_ms: Option<f64>,
    #[serde(default)]
    pub defer_loading: Option<bool>,
    #[serde(default)]
    pub has_render: bool,
    #[serde(default)]
    pub has_presentation_meta: bool,
    /// Which of [`JsBridge::ask_tool`]'s questions the tool answers itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<String>,
    /// Registered with an availability predicate (`options.when`), which
    /// lives in the worker; such tools cannot be replayed as stand-ins.
    #[serde(default)]
    pub has_when: bool,
    /// The prompt section the tool brings along.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guidance: Option<JsToolGuidance>,
    /// An entry of the root registry one agent selected.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub root: bool,
}

/// `ToolDefinition.guidance` (0.3.0-rc.4): instructions shown while the tool is
/// registered for the chat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsToolGuidance {
    #[serde(default)]
    pub section: Option<String>,
    /// Key of the section order table, such as `TOOL_READ`.
    pub order: String,
    /// Absent for a function text, which only the worker can evaluate.
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub retirement: Option<String>,
}

/// One human-command registration captured from a JS plugin's
/// `ctx.commands.register` call.
///
/// The handler closure stays live inside the bridge backend under
/// `callback_id`; the metadata crossing here is the exact immutable discovery
/// projection the oracle registry validates before committing the registration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsCommandCapture {
    pub callback_id: String,
    /// The agent whose `agent.ctx` registered it: a variant for it alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub routing_key: Option<u64>,
    #[serde(default)]
    pub definition_id: Option<String>,
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub input: Option<Value>,
    #[serde(default)]
    pub record_input: Option<bool>,
}

/// Serializable invocation facts passed to one captured command handler.
///
/// The oracle invocation carries the exact live Agent, its admitted attachment
/// blocks, and an AbortSignal. Live session authority remains native; the
/// worker receives the identity/header projection plugins read, while the
/// signal crosses as the invocation correlation id used by `abort_invocation`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsCommandInvocationFacts {
    pub command_id: String,
    pub raw_input: String,
    #[serde(default)]
    pub attachments: Value,
    #[serde(default)]
    pub agent: Value,
}

/// One system-prompt section captured from a JS plugin's
/// `ctx.systemPrompt.section` call. The `text` callback stays inside the
/// bridge backend under `callback_id` when the section text is dynamic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsPromptSectionCapture {
    pub callback_id: String,
    pub name: String,
    #[serde(default)]
    pub order: Option<f64>,
    #[serde(default)]
    pub static_text: Option<String>,
    #[serde(default)]
    pub retirement: Option<String>,
}

/// Facts about one tool invocation as seen by the oracle `ToolRunContext`.
/// Serializable identity and cancellation facts cross the bridge; the worker
/// reconstructs the operative `exec` surface (signal, deferContext,
/// concludeTurn) around them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsToolExecFacts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<u64>,
    /// Whether a model step made this call.
    #[serde(default)]
    pub in_step: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default)]
    pub capture_file_intents: bool,
}

/// Outcome of invoking one JS tool `execute` callback.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsToolInvokeOutcome {
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub sandbox_rejection: Option<String>,
    #[serde(default)]
    pub deferred_contexts: Vec<Value>,
    #[serde(default)]
    pub concludes_turn: bool,
}

/// One `webServer.register`/`registerFallback` call captured from a JS plugin.
///
/// The route handler or resource closure stays live inside the bridge backend
/// under `callback_id`; every serialized facet is the exact oracle route
/// projection the worker observed. `kind` is the oracle route match kind
/// (`exact` or `prefix`) or `fallback` for the fallback seat. `auth` is the
/// static oracle policy; an omitted policy is the oracle default (`required`)
/// and a function selector cannot cross the bridge, so the worker resolves it
/// to `required` at capture time and that conservative projection is recorded
/// here as `required`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsWebRouteCapture {
    pub callback_id: String,
    pub kind: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub auth: Option<String>,
    /// True when the oracle registration was resource-shaped (Fetch
    /// `Request`/`Response`); false when it was a raw node handler route, which
    /// the worker adapts through its synthetic request/response plane.
    pub resource_style: bool,
}

/// Serializable facts of the admitted Peer passed to one captured web route.
///
/// The oracle passes the live Peer object across the same process. The native
/// webserver facade exposes identity, liveness and the admitted principal's
/// kind to route owners; the worker rehydrates them into the oracle-shaped
/// `id`/`signal.aborted`/`principal.kind` projection. Interaction and
/// disposal authority stay host-owned.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsWebPeer {
    pub id: String,
    #[serde(default)]
    pub signal_aborted: bool,
    /// Kind of the admitted Peer's principal (such as `owner`), as its
    /// protocol owner recorded it; absent when unknown.
    /// Oracle route fences such as `peer.principal?.kind === 'owner'` read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_kind: Option<String>,
}

/// One HTTP request projected into the bridge backend for a captured route.
///
/// Mirrors the oracle's Fetch `Request` reconstruction: the URL is the request
/// target resolved against the placeholder origin, headers repeat in wire
/// order, and the body crosses as base64 because the transport is JSON. `peer`
/// is present exactly when oracle admission selected a live Peer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsWebRouteRequest {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_base64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer: Option<JsWebPeer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_addr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_addr: Option<String>,
    /// The attached socket that takes the body of an answer still being
    /// written. Without one the answer comes back whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream_id: Option<String>,
}

/// One HTTP response produced by a captured route inside the bridge backend.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsWebRouteResponse {
    pub status: u16,
    /// No listener of `webserver/request` answered: the host's routes do.
    #[serde(default)]
    pub passed: bool,
    #[serde(default)]
    pub status_text: Option<String>,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body_base64: Option<String>,
    /// A large body, as a file the receiver removes.
    #[serde(default)]
    pub body_file: Option<String>,
    /// The body comes through the request's `stream_id`.
    #[serde(default)]
    pub streamed: bool,
}

/// How the worker resolves one positional Remote argument before the call.
/// `Agent` and `Session` mirror the oracle `TypertLookupMap` entries: the wire
/// carries the Session id and the Gateway hands the method the live object.
/// `Optional` is a JSON value whose absence, sent as `null`, reaches the
/// method as `undefined`, for a trailing `name?:` parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JsRemoteParameter {
    Json,
    Agent,
    Session,
    Optional,
}

/// One Remote method invocation on a `TypertRemoteService` living in the
/// bridge backend, addressed by its exact Cordis service key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsRemoteCall {
    pub service_key: String,
    pub namespace: String,
    pub method: String,
    /// Positional wire values, one per entry of `parameters`.
    pub args: Vec<Value>,
    pub parameters: Vec<JsRemoteParameter>,
    /// Whether the method declares a trailing `signal: AbortSignal`.
    pub cancellation: bool,
    /// Correlates `abort_invocation` with this call's signal.
    pub invocation_id: String,
}

/// One operation of the JS-worker Remote proxy. Streams are pull based: the
/// worker keeps the async iterator under `stream_id` until it finishes or is
/// closed, and closing aborts the call's signal before `return()`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "camelCase")]
pub enum JsRemoteRequest {
    Call(JsRemoteCall),
    StreamStart(JsRemoteCall),
    #[serde(rename_all = "camelCase")]
    StreamNext { stream_id: String },
    #[serde(rename_all = "camelCase")]
    StreamClose { stream_id: String },
}

/// The worker's answer to one [`JsRemoteRequest`]. Failures thrown as
/// `RemoteError` keep their code and details; other throws fold to
/// `gateway/internal` like the oracle Gateway.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum JsRemoteReply {
    /// A unary result or one stream item.
    Ok {
        #[serde(default)]
        value: Value,
    },
    #[serde(rename_all = "camelCase")]
    Opened { stream_id: String },
    Done,
    Failure {
        code: String,
        message: String,
        #[serde(default)]
        details: serde_json::Map<String, Value>,
    },
    /// The service (or method) is not live in the backend, e.g. its plugin is
    /// disabled. `reason` is `service`, `method`, or `binding`.
    Unavailable { reason: String, message: String },
}

/// One `webServer.tapIndex` call captured from a JS plugin.
///
/// The html-to-html transform stays live in the bridge backend under
/// `callback_id`. It carries no other serializable state: the oracle contract
/// is a pure document transform and every input document crosses at invocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsWebIndexTapCapture {
    pub callback_id: String,
}

/// One LLM adapter registration captured from a JS plugin's
/// `ctx.llm.registerAdapter` call. The adapter object and its closures remain
/// live inside the bridge backend under `callback_id`; provider metadata and
/// fully resolved retry policies are plain oracle facts safe to serialize.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsLlmAdapterCapture {
    pub callback_id: String,
    #[serde(default)]
    pub providers: Vec<String>,
    #[serde(default)]
    pub provider_names: BTreeMap<String, String>,
    #[serde(default)]
    pub retry_policies: BTreeMap<String, Value>,
}

/// One configurable-provider directory registration captured from a JS
/// plugin's `ctx.llm.registerConfigurableProviders` call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsLlmDirectoryCapture {
    #[serde(default)]
    pub entries: Vec<Value>,
}

/// Native mirror sink for captured JS LLM adapter registrations.
///
/// Implemented by the canonical LLM runtime owner; the cordis crate cannot
/// depend on that crate because the runtime already depends on cordis for its
/// service plugin. This object-safe seam preserves the same dependency
/// direction as the tool and web mirrors.
pub trait JsLlmMirror: Send + Sync {
    /// Mirror one captured adapter registration into the native LLM runtime.
    /// The implementation retains route ownership for the native runtime
    /// lifetime and dispatches adapter operations back through `bridge`.
    fn mirror_adapter(
        &self,
        capture: &JsLlmAdapterCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<(), String>;

    /// Mirror one captured configurable-provider directory registration and
    /// return the activating fiber's removal effect.
    fn mirror_directory(
        &self,
        capture: &JsLlmDirectoryCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<Box<dyn FnOnce() + Send>, String> {
        let _ = (capture, bridge);
        Ok(Box::new(|| {}))
    }
}

/// Native owner receiving post-activation worker topology changes. Initial
/// activation captures are mirrored atomically by [`JsLlmMirror`]; this handler
/// keeps live handles synchronized when oracle registration handles invoke
/// `replace` or disposal after activation.
pub trait JsLlmTopologyHandler: Send + Sync {
    fn replace_adapter(&self, capture: &JsLlmAdapterCapture) -> Result<(), String>;
    fn dispose_adapter(&self, callback_id: &str) -> Result<(), String>;

    /// The worker ended: drop every mirrored adapter. They ran in it, and it
    /// can no longer ask for their disposal.
    fn worker_exited(&self) {}
}

/// Sized service wrapper publishing one [`JsLlmMirror`] on a native
/// [`crate::Context`] (trait objects cannot be provided directly).
pub struct JsLlmMirrorService(pub Arc<dyn JsLlmMirror>);

/// Canonical Cordis service key under which a [`JsLlmMirror`] implementation
/// is mounted by the owning native LLM runtime composition.
pub const JS_LLM_MIRROR_SERVICE_KEY: &str = "cordis.jsLlmMirror";

/// One `webServer.registerUpgrade` call captured from a JS plugin.
///
/// The upgrade handler closure stays live in the bridge backend under
/// `callback_id`. `path` is the oracle exact pathname and `auth` the static
/// oracle policy projection, resolved exactly like [`JsWebRouteCapture`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsWebUpgradeCapture {
    pub callback_id: String,
    pub path: String,
    #[serde(default)]
    pub auth: Option<String>,
}

/// One admitted upgrade projected into the bridge backend for a captured
/// upgrade handler.
///
/// Carries the serializable half of the oracle upgrade dispatch: the request
/// target, method, headers, already-read head bytes, and the native socket's
/// correlation id. The live byte stream itself stays owned by the native
/// transport; worker socket operations use `socket_id` and the bridge tunnels
/// bytes in both directions with bounded per-connection queues.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsWebUpgradeRequest {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// Base64 bytes the transport already read past the HTTP headers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_base64: Option<String>,
    /// Native upgraded-socket correlation id for this invocation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub socket_id: Option<String>,
    /// Admitted Peer facts, present exactly when upgrade admission selected one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer: Option<JsWebPeer>,
    /// The caller's socket address, `ip:port`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_addr: Option<String>,
}

/// Native write-side owner of one upgraded byte stream.
///
/// The worker calls these operations through service frames when the oracle
/// handler writes, ends, destroys, pauses, or resumes its Duplex.
/// Implementations are the live transport facade; all queueing bounds are
/// owned there, not in the bridge.
#[async_trait]
pub trait JsWebUpgradeSocketSink: Send + Sync {
    async fn write(&self, bytes: Vec<u8>) -> Result<(), String>;
    async fn end(&self) -> Result<(), String>;
    async fn destroy(&self) -> Result<(), String>;
    async fn pause(&self) -> Result<(), String>;
    async fn resume(&self) -> Result<(), String>;
}

/// Native mirror sink for captured JS web route registrations.
///
/// Implemented by the canonical host-webserver owner (see
/// `dsh-host-webserver::units::u007c::js_mirror`); the cordis crate deliberately
/// depends on none of the webserver types, so the registry side implements
/// this object-safe seam exactly like [`JsToolMirror`].
pub trait JsWebRouteMirror: Send + Sync {
    /// Mirror one captured registration into the native webserver route table.
    /// The implementation retains the registration ownership for exactly the
    /// native runtime lifetime and dispatches requests back through `bridge`.
    fn mirror_route(
        &self,
        capture: &JsWebRouteCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<(), String>;

    /// Mirror one captured upgrade registration into the native webserver
    /// upgrade table. The implementation retains the registration ownership
    /// for exactly the native runtime lifetime and dispatches admitted
    /// upgrades back through `bridge`.
    fn mirror_upgrade(
        &self,
        capture: &JsWebUpgradeCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<(), String>;

    /// Mirror one captured index transform into the native webserver index
    /// chain. The implementation preserves global registration order relative
    /// to other activations by mirroring at the same point activation commits.
    fn mirror_index_tap(
        &self,
        capture: &JsWebIndexTapCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<(), String>;

    /// Dispose one mirrored registration by callback id. Oracle registration
    /// effects own disposal, so post-activation topology traffic needs the same
    /// reverse operation as initial activation mirroring.
    fn dispose_capture(&self, callback_id: &str) -> Result<(), String> {
        let _ = callback_id;
        Err("web route topology disposal is unsupported".to_owned())
    }

    /// The worker ended: drop every mirrored registration. Their handlers ran
    /// in it, and it can no longer ask for their disposal.
    fn worker_exited(&self) {}
}

/// Sized service wrapper publishing one [`JsWebRouteMirror`] on a native
/// [`crate::Context`] (trait objects cannot be provided directly).
pub struct JsWebRouteMirrorService(pub Arc<dyn JsWebRouteMirror>);

/// Canonical Cordis service key under which a [`JsWebRouteMirror`]
/// implementation is mounted by the owning native webserver composition. When
/// present, [`JsBridgePlugin`] mirrors captured route registrations into it
/// during activation, exactly where the oracle's `ctx.webServer.register`
/// commits.
pub const JS_WEB_ROUTE_MIRROR_SERVICE_KEY: &str = "cordis.jsWebRouteMirror";

/// Why a plugin's start failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsStartFailure {
    pub message: String,
    #[serde(default)]
    pub stack: Option<String>,
}

/// What the start of a [`JsBridgePlugin`] that is kept all the same failed
/// with, once it is mounted.
#[derive(Default)]
pub struct FailedStart(std::sync::Mutex<Option<JsBridgeError>>);

impl FailedStart {
    pub fn take(&self) -> Option<JsBridgeError> {
        self.0.lock().expect("failed start poisoned").take()
    }
}

/// Result of activating one JS plugin inside the bridge backend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsActivation {
    /// Disposers `apply` registered beyond tool and command registrations and
    /// loader bookkeeping: listeners, effects, injections. `None` from a
    /// worker that does not count them.
    #[serde(default)]
    pub other_effects: Option<usize>,
    pub activation_id: String,
    pub resolved_name: String,
    /// The start failed and what it registered is undone, but the plugin stays
    /// until it is disposed: it may still add listeners and plugins.
    #[serde(default)]
    pub failure: Option<JsStartFailure>,
    pub declared_inject: Vec<String>,
    pub provided_services: BTreeMap<String, Value>,
    pub effect_count: usize,
    pub logs: Vec<JsLogRecord>,
    #[serde(default)]
    pub tool_captures: Vec<JsToolCapture>,
    #[serde(default)]
    pub command_captures: Vec<JsCommandCapture>,
    #[serde(default)]
    pub prompt_section_captures: Vec<JsPromptSectionCapture>,
    #[serde(default)]
    pub web_route_captures: Vec<JsWebRouteCapture>,
    #[serde(default)]
    pub web_index_tap_captures: Vec<JsWebIndexTapCapture>,
    #[serde(default)]
    pub llm_adapter_captures: Vec<JsLlmAdapterCapture>,
    #[serde(default)]
    pub llm_directory_captures: Vec<JsLlmDirectoryCapture>,
    #[serde(default)]
    pub web_upgrade_captures: Vec<JsWebUpgradeCapture>,
    /// Preset definitions passed to `ctx.agentPresets.register` during apply.
    #[serde(default)]
    pub agent_preset_captures: Vec<Value>,
    /// Cross-kind registration order stamped at capture time. Ordering
    /// decides precedence when names overlap, and callback ids only exist for
    /// invocable captures, so the worker streams one ordered list instead.
    #[serde(default)]
    pub capture_order: Vec<JsCaptureOrderEntry>,
    /// Runtime-guard verdict for the on-demand loader: resident plugins must
    /// never start asleep; violations name the apply-time effects that
    /// pinned the plugin resident.
    #[serde(default)]
    pub guard_verdict: Option<JsGuardVerdict>,
    /// Apply-time listener registrations kept through settle, in ordinal
    /// order — the session-lazy slot machinery's replay data.
    #[serde(default)]
    pub listener_records: Vec<JsListenerRecord>,
}

/// One apply-time listener registration, recorded for slot replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsListenerRecord {
    pub event: Option<String>,
    #[serde(default)]
    pub symbol_event: bool,
    #[serde(default)]
    pub prepend: bool,
    #[serde(default)]
    pub global: bool,
    #[serde(default)]
    pub once: bool,
    /// Whether the registration happened in apply's synchronous part —
    /// slot replay ordering is exact only for these.
    #[serde(default)]
    pub sync: bool,
    pub ordinal: usize,
    pub context_kind: String,
}

/// One capture in the cross-kind registration stream the worker stamps at
/// push time; `sequence` is monotonic within an activation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsCaptureOrderEntry {
    pub kind: String,
    #[serde(default)]
    pub name: String,
    pub sequence: u64,
}

/// Worker runtime-guard verdict for one activation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsGuardVerdict {
    pub resident: bool,
    #[serde(default)]
    pub violations: Vec<String>,
}

/// Outcome of disposing one JS plugin activation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsDisposeReport {
    pub disposed_effects: usize,
    pub errors: Vec<String>,
    pub logs: Vec<JsLogRecord>,
}

/// Versioned, replaceable boundary for legacy JS compatibility.
///
/// The Rust core depends only on this trait; concrete engines (such as
/// [`NodeJsBridge`] or [`DisabledJsBridge`]) remain isolated behind it.
#[async_trait]
pub trait JsBridge: Send + Sync {
    fn version(&self) -> JsBridgeVersion {
        JsBridgeVersion::V1
    }

    fn backend_name(&self) -> &'static str;

    /// Evaluate a single `!!js` expression against `scope`.
    async fn eval_expression(
        &self,
        expr: &str,
        scope: &EvalScope,
    ) -> Result<EvalValue, JsBridgeError>;

    async fn invoke_cordis_inspect(
        &self,
        invocation_id: &str,
        request: Value,
    ) -> Result<Value, JsBridgeError> {
        let _ = (invocation_id, request);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "invoke_cordis_inspect",
            reason: format!(
                "{} backend does not host Cordis inspection",
                self.backend_name()
            ),
        })
    }

    /// Resolve and inspect a JS plugin module without running `apply`.
    async fn inspect_plugin(
        &self,
        specifier: &str,
        base_url: Option<&str>,
    ) -> Result<JsPluginMetadata, JsBridgeError>;

    /// Give a running row an edited config without starting it again. `false`
    /// when that cannot be done and the row has to be mounted again.
    async fn commit_row_config(&self, _edit: JsRowConfigEdit<'_>) -> bool {
        false
    }

    /// Call one of the plugin worker's own named functions, starting a worker
    /// that stopped while idle.
    async fn call_worker_by_name(&self, _name: &str, _args: Value) -> Result<Value, String> {
        Err("no plugin worker runs".to_owned())
    }

    /// The settings of a row the Host runs, after the plugins' `internal/config`
    /// listeners. `None` when they leave them as they are.
    async fn resolve_row_config(&self, _id: &str, _name: &str, _config: &Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    /// Pass a preset of the app through the plugins' `internal/config`
    /// listeners and the `agentPresets.register` that a plugin put in place.
    /// `None` when none changed it; null when it keeps the preset out.
    async fn rewrite_preset(&self, _definition: &Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    /// Answer a page's `create` or `fork` with what a plugin put in place of
    /// that method of `sessionController`: `{ value }`, or `{ failure }` with
    /// its code, message and details. `None` when no plugin replaced it.
    async fn call_replaced_session_method(&self, _method: &str, _request: &Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    /// Metadata for a module proven inert at the exact file `activate_plugin`
    /// would import, found without importing it. `None` means import as usual.
    async fn inert_module(
        &self,
        _specifier: &str,
        _base_url: Option<&str>,
    ) -> Option<JsPluginMetadata> {
        None
    }

    /// The recorded snapshot of a deferrable row, re-proved at the exact file
    /// `activate_plugin` would import. `None` means activate as usual.
    async fn lazy_module(
        &self,
        _row: &str,
        _specifier: &str,
        _base_url: Option<&str>,
        _config: &Value,
    ) -> Option<JsLazyModule> {
        None
    }

    /// Record a snapshot from an eager activation when it qualifies.
    async fn record_lazy(
        &self,
        _row: &str,
        _specifier: &str,
        _base_url: Option<&str>,
        _config: &Value,
        _activation: &JsActivation,
    ) {
    }

    /// Load the row behind `key` eagerly from now on.
    fn promote_lazy(&self, _key: &str) {}

    /// Push one mirror-maintenance event into a running backend.
    async fn push_event(&self, _name: &str, _args: Value) {}

    /// The rows of a worker that ended are about to be activated again. Live
    /// agents are announced to them only at [`Self::finish_remount`], so a row
    /// activated late still sees every one.
    async fn begin_remount(&self) {}

    /// Every row that could be activated again is: announce the live agents
    /// and give each its pending messages back.
    async fn finish_remount(&self) {}

    /// Generation of the worker that serves the next call. It changes
    /// whenever a worker process ends, so per-worker mirrors (the session
    /// event cursor) restart from zero.
    fn worker_generation(&self) -> u64 {
        0
    }

    /// Route stand-in callback ids of `target` to it until unregistered.
    fn register_lazy_target(&self, _target: &str, _handler: Arc<dyn JsLazyTarget>) {}

    /// Add a prefix-scoped owner for worker service calls, answered ahead of
    /// the primary handler. Backends without worker service mediation do not
    /// host owner projections at all.
    fn add_host_service_handler(&self, _handler: Arc<dyn JsHostServiceHandler>) {}

    fn unregister_lazy_target(&self, _target: &str) {}

    /// Load and run a JS plugin's `apply(ctx, config)` (or default service class).
    ///
    /// On failure, the implementation must roll back any JS-side effects
    /// registered before the error.
    async fn activate_plugin(
        &self,
        spec: &JsPluginSpec,
        scope: &EvalScope,
    ) -> Result<JsActivation, JsBridgeError>;

    /// Dispose an active JS plugin, running its JS-side `ctx.effect` disposers LIFO.
    async fn dispose_plugin(&self, activation_id: &str) -> Result<JsDisposeReport, JsBridgeError>;

    /// Resolve the tools hidden by route predicates for this agent's next step.
    async fn unavailable_agent_tools(
        &self,
        _agent_id: &str,
        _routing_key: Option<u64>,
        _model_selection: Value,
        _native_tools: Value,
        _session: JsSessionSuffix,
    ) -> Result<Vec<String>, JsBridgeError> {
        Ok(Vec::new())
    }

    /// Invoke the `agent/pre-step` waterfall listeners captured inside the
    /// bridge backend. Backends without an event bridge fail loud rather than
    /// silently dropping oracle context injections.
    async fn invoke_agent_pre_step(
        &self,
        invocation: JsPreStepInvocation,
        host: Arc<dyn JsToolInvocationHost>,
    ) -> Result<JsPreStepOutcome, JsBridgeError> {
        let _ = (invocation, host);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "invoke_agent_pre_step",
            reason: format!(
                "{} backend does not capture agent pre-step listeners",
                self.backend_name()
            ),
        })
    }

    async fn set_web_app_url(&self, url: &str) -> Result<(), JsBridgeError> {
        let _ = url;
        Err(JsBridgeError::BridgeUnavailable {
            operation: "set_web_app_url",
            reason: format!(
                "{} backend does not project Web startup",
                self.backend_name()
            ),
        })
    }

    /// Whether a plugin listens to the Host event `name`. Events the Host
    /// sends only on demand (`agent/status`, `tools/execute`, …) check this
    /// first. A stopped worker answers for the plugins it will restore.
    fn listens_to(&self, _name: &str) -> bool {
        false
    }

    /// Whether a plugin listened to `name` in a worker run that ended, and none
    /// has since: what it guarded must not go on without it.
    fn lost_listener(&self, _name: &str) -> bool {
        false
    }

    /// Emit one named waterfall on the worker's own event plane and return its
    /// outcome. `input` is the serializable waterfall payload (for
    /// `tools/pre-execute`, the execution facts); the worker chains its local
    /// listeners exactly as the oracle's in-process plane does and the return
    /// value is the chain's final output. `fallback` is the oracle emitter's
    /// default for the event — the chain settles on it when no listener
    /// decides — so `tools/pre-execute` passes `{kind: "allow"}`. `host`
    /// answers what the hook asks of the Host meanwhile (`tools/execute` runs
    /// the tool body through it); such a hook has no time limit. Backends
    /// without a worker event plane fail loud.
    async fn invoke_waterfall(
        &self,
        invocation_id: &str,
        name: &str,
        input: Value,
        fallback: Value,
        host: Option<Arc<dyn JsToolInvocationHost>>,
    ) -> Result<Value, JsBridgeError> {
        let _ = (invocation_id, name, input, fallback, host);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "invoke_waterfall",
            reason: format!(
                "{} backend does not emit worker event waterfalls",
                self.backend_name()
            ),
        })
    }

    /// Invoke one captured tool's `execute` callback inside the bridge backend.
    ///
    /// `invocation_id` correlates cooperative cancellation through
    /// [`JsBridge::abort_invocation`]; `facts` carries the serializable
    /// `ToolRunContext` identity.
    async fn invoke_tool(
        &self,
        callback_id: &str,
        invocation_id: &str,
        args: Value,
        facts: JsToolExecFacts,
        host: Option<Arc<dyn JsToolInvocationHost>>,
    ) -> Result<JsToolInvokeOutcome, JsBridgeError> {
        let _ = (callback_id, invocation_id, args, facts, host);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "invoke_tool",
            reason: format!(
                "{} backend does not capture tool callbacks",
                self.backend_name()
            ),
        })
    }

    /// Invoke one captured command handler inside the bridge backend.
    ///
    /// The native commands runtime owns parsing, attachment admission, and
    /// lifecycle logging. This operation is only the oracle handler callback;
    /// its return value is the oracle `CommandResult` JSON object.
    async fn invoke_command(
        &self,
        callback_id: &str,
        invocation_id: &str,
        facts: JsCommandInvocationFacts,
    ) -> Result<Value, JsBridgeError> {
        let _ = (callback_id, invocation_id, facts);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "invoke_command",
            reason: format!(
                "{} backend does not capture command callbacks",
                self.backend_name()
            ),
        })
    }

    /// Cooperatively abort one in-flight tool or command invocation.
    async fn abort_invocation(
        &self,
        invocation_id: &str,
        reason: Option<String>,
    ) -> Result<(), JsBridgeError> {
        let _ = (invocation_id, reason);
        Ok(())
    }

    /// Invoke one captured web route's handler or resource closure inside the
    /// bridge backend. In the oracle the closure runs in-process against the
    /// live socket exchange; here the serializable request facts cross into
    /// the worker and the closure's response crosses back, so the worker's own
    /// JavaScript performs exactly the oracle's routing behavior.
    async fn invoke_web_route(
        &self,
        callback_id: &str,
        request: JsWebRouteRequest,
    ) -> Result<JsWebRouteResponse, JsBridgeError> {
        let _ = (callback_id, request);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "invoke_web_route",
            reason: format!(
                "{} backend does not capture web route callbacks",
                self.backend_name()
            ),
        })
    }

    /// Invoke one captured upgrade handler inside the bridge backend.
    ///
    /// In the oracle the handler runs in-process against the live upgraded
    /// socket. Here the serializable request facts cross into the worker and
    /// the worker's own JavaScript closure performs the oracle's negotiation
    /// behavior against a Duplex projection; bytes tunnel through the socket
    /// correlation id carried by the request.
    async fn invoke_web_upgrade(
        &self,
        callback_id: &str,
        request: JsWebUpgradeRequest,
    ) -> Result<(), JsBridgeError> {
        let _ = (callback_id, request);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "invoke_web_upgrade",
            reason: format!(
                "{} backend does not capture web upgrade callbacks",
                self.backend_name()
            ),
        })
    }

    /// Attach the native write-side owner for one upgraded byte stream.
    ///
    /// Attachment lifetime is connection lifetime. Implementations keep one
    /// entry per live connection (bounded by the listener's connection set)
    /// and removal is RAII cleanup after either side closes. Duplicate live
    /// ids are a composition/transport defect and must fail rather than
    /// replacing the owner, which could route bytes onto the wrong socket.
    fn attach_web_upgrade_socket(
        &self,
        socket_id: &str,
        socket: Arc<dyn JsWebUpgradeSocketSink>,
    ) -> Result<(), String> {
        let _ = (socket_id, socket);
        Err(format!(
            "{} backend does not tunnel web upgrade sockets",
            self.backend_name()
        ))
    }

    /// Detach one upgraded byte stream after close. Missing entries are a
    /// no-op because either side may observe close first.
    fn detach_web_upgrade_socket(&self, socket_id: &str) {
        let _ = socket_id;
    }

    /// Push one transport-originated socket event into the worker. `event` is
    /// `data` (base64 payload), `end` (peer EOF half-close), or `error`
    /// (terminal diagnostic payload). Backends without a live worker treat
    /// this as a no-op because socket close racing worker shutdown must never
    /// resurrect the process.
    async fn push_web_upgrade_socket_event(
        &self,
        socket_id: &str,
        event: &str,
        payload: Option<String>,
    ) -> Result<(), JsBridgeError> {
        let _ = (socket_id, event, payload);
        Ok(())
    }

    /// Let the running worker's plugins add to the page's `rows`, as listeners
    /// of `webserver/index-inject`; the whole table comes back.
    async fn collect_desktop_index_injections(
        &self,
        peer_id: &str,
        rows: Vec<Value>,
    ) -> Result<Vec<Value>, JsBridgeError> {
        let _ = peer_id;
        Ok(rows)
    }

    /// Invoke one captured raw index transform inside the bridge backend.
    /// The oracle function is a pure synchronous html-to-html transform; the
    /// future represents only cross-process transport, not a widened plugin
    /// contract.
    async fn invoke_web_index_tap(
        &self,
        callback_id: &str,
        html: &str,
    ) -> Result<String, JsBridgeError> {
        let _ = (callback_id, html);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "invoke_web_index_tap",
            reason: format!(
                "{} backend does not capture web index taps",
                self.backend_name()
            ),
        })
    }

    /// Invoke one captured tool's `output.render` callback. Rendering is
    /// pure and synchronous in the oracle, so no invocation tracking applies.
    async fn render_tool(
        &self,
        callback_id: &str,
        args: Value,
        value: Value,
    ) -> Result<Value, JsBridgeError> {
        let _ = (callback_id, args, value);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "render_tool",
            reason: format!(
                "{} backend does not capture tool callbacks",
                self.backend_name()
            ),
        })
    }

    /// Invoke the pure metadata projection for a captured tool result.
    async fn project_tool_meta(
        &self,
        callback_id: &str,
        args: Value,
        value: Value,
    ) -> Result<Value, JsBridgeError> {
        let _ = (callback_id, args, value);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "project_tool_meta",
            reason: format!(
                "{} backend does not capture tool callbacks",
                self.backend_name()
            ),
        })
    }

    /// Ask a captured tool's own `projectContent`, `finalizeContent` or
    /// `isConcurrencySafe`. `input` holds the member's arguments: `args` for the
    /// last one, the call (`exec`) and its `result` for the others. Null when
    /// the tool leaves the result as it is.
    async fn ask_tool(
        &self,
        callback_id: &str,
        question: &str,
        input: Value,
    ) -> Result<Value, JsBridgeError> {
        let _ = (callback_id, question, input);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "ask_tool",
            reason: format!(
                "{} backend does not capture tool callbacks",
                self.backend_name()
            ),
        })
    }

    /// Invoke one operation on a captured JS LLM adapter. `operation` is the
    /// bridge wire verb (`listModels`, `resolveModel`, `streamStart`,
    /// `streamNext`, or `streamClose`); payload and result use the exact
    /// camelCase oracle JSON shapes.
    async fn invoke_llm_adapter(
        &self,
        callback_id: &str,
        operation: &str,
        payload: Value,
    ) -> Result<Value, JsBridgeError> {
        let _ = (callback_id, operation, payload);
        Err(JsBridgeError::BridgeUnavailable {
            operation: "invoke_llm_adapter",
            reason: format!(
                "{} backend does not capture llm adapters",
                self.backend_name()
            ),
        })
    }

    /// Serve one Remote endpoint from a `TypertRemoteService` registered in the
    /// bridge backend. Backends that host no JS services report the service
    /// as unavailable, exactly like a disabled plugin.
    async fn invoke_remote(&self, request: JsRemoteRequest) -> Result<JsRemoteReply, JsBridgeError> {
        let _ = request;
        Ok(JsRemoteReply::Unavailable {
            reason: "service".to_owned(),
            message: format!("{} backend hosts no Remote services", self.backend_name()),
        })
    }

    /// Run one native model request through JS `llm/stream` listeners.
    /// `operation` is `begin` (payload `{ options }`; returns `{ scopeId }`, or
    /// `{ passthrough: true }` when no listener exists or no worker runs),
    /// `send` (`{ scopeId, request: { url, method, headers, bodyBase64 } }`;
    /// returns `{ status, headers }`), `next` (`{ scopeId }`; returns
    /// `{ done, chunkBase64 }`), or `close` (`{ scopeId }`).
    async fn invoke_model_fetch(
        &self,
        operation: &str,
        payload: Value,
    ) -> Result<Value, JsBridgeError> {
        let _ = payload;
        if operation == "begin" {
            return Ok(serde_json::json!({ "passthrough": true }));
        }
        Err(JsBridgeError::BridgeUnavailable {
            operation: "invoke_model_fetch",
            reason: format!("{} backend does not run llm/stream listeners", self.backend_name()),
        })
    }

    /// Install the native topology owner for post-activation LLM registration
    /// updates. Backends without worker-originated service calls may leave this
    /// as a no-op; the node backend implements it.
    fn set_llm_topology_handler(&self, _handler: Option<Arc<dyn JsLlmTopologyHandler>>) {}

    /// The registrations plugins make and end while they run, where supported.
    fn late_registrations(&self) -> Option<&LateRegistrations> {
        None
    }

    /// Install the native web-route mirror for post-activation registrations.
    /// The bridge clone is supplied alongside the mirror so the mirror can
    /// dispatch requests back into the same worker without a cyclic bridge
    /// dependency inside the backend itself.
    fn set_web_route_mirror(&self, _mirror: Arc<dyn JsWebRouteMirror>, _bridge: Arc<dyn JsBridge>) {
    }

    /// Dispose any remaining activations and release backend resources.
    async fn shutdown(&self) -> Result<(), JsBridgeError>;
}

/// Native-only bridge implementation that fails loud whenever legacy JS is required.
#[derive(Debug, Default, Clone)]
pub struct DisabledJsBridge {
    reason: Option<String>,
}

impl DisabledJsBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_reason(reason: impl Into<String>) -> Self {
        Self {
            reason: Some(reason.into()),
        }
    }

    fn unavailable(&self, operation: &'static str) -> JsBridgeError {
        JsBridgeError::BridgeUnavailable {
            operation,
            reason: self
                .reason
                .clone()
                .unwrap_or_else(|| "JavaScript compatibility bridge is disabled".to_owned()),
        }
    }
}

#[async_trait]
impl JsBridge for DisabledJsBridge {
    fn backend_name(&self) -> &'static str {
        "disabled"
    }

    async fn eval_expression(
        &self,
        _expr: &str,
        _scope: &EvalScope,
    ) -> Result<EvalValue, JsBridgeError> {
        Err(self.unavailable("eval_expression"))
    }

    async fn inspect_plugin(
        &self,
        _specifier: &str,
        _base_url: Option<&str>,
    ) -> Result<JsPluginMetadata, JsBridgeError> {
        Err(self.unavailable("inspect_plugin"))
    }

    async fn activate_plugin(
        &self,
        _spec: &JsPluginSpec,
        _scope: &EvalScope,
    ) -> Result<JsActivation, JsBridgeError> {
        Err(self.unavailable("activate_plugin"))
    }

    async fn dispose_plugin(&self, _activation_id: &str) -> Result<JsDisposeReport, JsBridgeError> {
        Ok(JsDisposeReport::default())
    }

    async fn shutdown(&self) -> Result<(), JsBridgeError> {
        Ok(())
    }
}

/// High-level facade for `cordis.yml` `!!js` interpolation, `disabled` evaluation,
/// and JS plugin execution.
#[derive(Clone)]
pub struct JsCompatFacade {
    bridge: Arc<dyn JsBridge>,
}

impl JsCompatFacade {
    pub fn new(bridge: Arc<dyn JsBridge>) -> Self {
        Self { bridge }
    }

    pub fn bridge(&self) -> &Arc<dyn JsBridge> {
        &self.bridge
    }

    pub fn version(&self) -> JsBridgeVersion {
        self.bridge.version()
    }

    /// Recursively evaluate `!!js` expression nodes inside `value`.
    ///
    /// Pure native values without any `!!js` nodes bypass the JS bridge completely.
    pub async fn interpolate_value(
        &self,
        value: &Value,
        scope: &EvalScope,
    ) -> Result<Value, JsBridgeError> {
        if !contains_js_expr(value) {
            return Ok(value.clone());
        }
        self.interpolate_inner(value, scope)
            .await
            .map(EvalValue::into_json)
    }

    fn interpolate_inner<'a>(
        &'a self,
        value: &'a Value,
        scope: &'a EvalScope,
    ) -> crate::BoxFuture<'a, Result<EvalValue, JsBridgeError>> {
        Box::pin(async move {
            if let Some(expr) = is_js_expr(value) {
                return self.bridge.eval_expression(expr, scope).await;
            }
            match value {
                Value::Array(items) => {
                    let mut out = Vec::with_capacity(items.len());
                    for item in items {
                        let resolved = self.interpolate_inner(item, scope).await?;
                        out.push(resolved.into_json());
                    }
                    Ok(EvalValue::Value(Value::Array(out)))
                }
                Value::Object(map) => {
                    let mut out = Map::with_capacity(map.len());
                    for (key, item) in map {
                        match self.interpolate_inner(item, scope).await? {
                            EvalValue::Undefined => {
                                // Match JSON/Schemastery semantics: undefined object fields are omitted.
                            }
                            EvalValue::Value(v) => {
                                out.insert(key.clone(), v);
                            }
                        }
                    }
                    Ok(EvalValue::Value(Value::Object(out)))
                }
                primitive => Ok(EvalValue::Value(primitive.clone())),
            }
        })
    }

    /// Evaluate an entry's `disabled` option (`bool` or `!!js` expression)
    /// matching `vendor/loader/src/config/entry.ts:_resolveDisabled`.
    pub async fn resolve_disabled(
        &self,
        disabled: Option<&Value>,
        scope: &EvalScope,
    ) -> Result<bool, JsBridgeError> {
        match disabled {
            None | Some(Value::Null) => Ok(false),
            Some(Value::Bool(flag)) => Ok(*flag),
            Some(node) if is_js_expr(node).is_some() => {
                let expr = is_js_expr(node).expect("checked js expr");
                let value = self.bridge.eval_expression(expr, scope).await?;
                Ok(value.is_truthy())
            }
            Some(_) => Err(JsBridgeError::EntryValidation {
                issues: vec![ValidationIssue {
                    message: "disabled must be a boolean".to_owned(),
                    path: vec!["disabled".to_owned()],
                }],
            }),
        }
    }
}

/// Session facts and committed events the worker has not mirrored yet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsSessionSuffix {
    pub session_cwd: Option<String>,
    pub parent_session_id: Option<String>,
    pub delegation_depth: Option<u64>,
    pub session_events: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherited_event_count: Option<u64>,
    /// Worker generation `session_events` was cut for; a backend serving a
    /// different generation answers [`JsBridgeError::WorkerRestarted`].
    #[serde(skip)]
    pub worker_generation: Option<u64>,
}

/// Serializable request facts for one native `agent/pre-step` waterfall.
///
/// The oracle listeners run inside the JavaScript compatibility worker. The
/// native loop remains the waterfall owner: it supplies the claimed batch,
/// the already-computed downstream fallback (including runtime context), and
/// a suffix of committed session events needed by session projections. No
/// worker-side cache is authoritative; the suffix is reconciled by sequence
/// and retained only as the mirror of the durable Session log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsPreStepInvocation {
    pub agent_id: String,
    pub scope_key: String,
    pub session_cwd: Option<String>,
    pub parent_session_id: Option<String>,
    pub delegation_depth: Option<u64>,
    pub next_step_inbox: Vec<Value>,
    pub turn: u64,
    pub step: u64,
    pub model_selection: Value,
    /// Claimed input carried by the original waterfall payload.
    pub messages: Vec<Value>,
    /// Native downstream fallback input messages. The worker fallback returns
    /// exactly these messages in an `enter` decision.
    pub fallback_messages: Vec<Value>,
    /// Committed session-event suffix not yet mirrored by this composer.
    pub session_events: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherited_event_count: Option<u64>,
    /// Exact agent-preset generation key when the activation realm carries one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routing_key: Option<u64>,
    /// Project only the runtime-context snapshot (the retry-attempt path):
    /// the worker skips the `agent/pre-step` waterfall and returns an `enter`
    /// decision carrying the fallback messages plus any new snapshot.
    #[serde(default)]
    pub runtime_context_only: bool,
    /// The Host's own prompt contributions, so that plugins assemble one
    /// prompt with them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_prompt: Option<JsNativePrompt>,
    /// Worker generation `session_events` was cut for (see [`JsSessionSuffix`]).
    #[serde(skip)]
    pub worker_generation: Option<u64>,
}

/// Rendered Host prompt contributions: `sections` in the plugin API's
/// assembled-section form, and every runtime context by name, with empty text
/// for one that currently says nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsNativePrompt {
    pub sections: Vec<Value>,
    pub contexts: Vec<JsPromptContext>,
    /// The chat's mode or a Host plugin keeps every optional context out.
    #[serde(default)]
    pub runtime_context_suppressed: bool,
}

/// One rendered runtime context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsPromptContext {
    pub name: String,
    pub text: String,
    /// Rendered text is never interpolated again.
    #[serde(default)]
    pub interpolate: bool,
    /// Stays when optional contexts are suppressed.
    #[serde(default)]
    pub required: bool,
}

/// The serializable decision returned by the worker-mediated pre-step waterfall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsPreStepOutcome {
    pub decision: Value,
    #[serde(default)]
    pub prompt_sections: Vec<Value>,
    /// The nonempty runtime contexts of the prompt assembled from
    /// `native_prompt`; `prompt_sections` then holds all of its sections.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_contexts: Option<Vec<JsPromptContext>>,
    /// `runtime_contexts` holds required contexts only: a Host context missing
    /// from it was left out, not unchanged.
    #[serde(default)]
    pub runtime_context_suppressed: bool,
}

/// Native Cordis plugin that mounts a [`JsCompatFacade`] service onto a [`crate::Runtime`].
///
/// The owning provider shuts down its backend during runtime teardown (after
/// all consumer JS plugins dispose). Scoped runtimes use [`JsBridgeProvider::shared`]
/// for the same facade without owning the process-wide worker: their disposal
/// must not erase live service objects belonging to the root realm or other
/// still-active scoped realms.
pub struct JsBridgeProvider {
    facade: Arc<JsCompatFacade>,
    shutdown_on_dispose: bool,
}

impl JsBridgeProvider {
    pub fn new(bridge: Arc<dyn JsBridge>) -> Self {
        Self {
            facade: Arc::new(JsCompatFacade::new(bridge)),
            shutdown_on_dispose: true,
        }
    }

    /// Mount the facade for a runtime whose lifetime is nested inside the
    /// runtime that owns `bridge`. The backend remains alive when this scope
    /// is disposed; the owning provider shuts it down at process teardown.
    pub fn shared(bridge: Arc<dyn JsBridge>) -> Self {
        Self {
            facade: Arc::new(JsCompatFacade::new(bridge)),
            shutdown_on_dispose: false,
        }
    }

    pub fn facade(&self) -> Arc<JsCompatFacade> {
        self.facade.clone()
    }
}

#[async_trait]
impl Plugin for JsBridgeProvider {
    fn name(&self) -> &'static str {
        "cordis-js-bridge-provider"
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        if self.shutdown_on_dispose {
            let bridge = self.facade.bridge().clone();
            ctx.effect(move || async move {
                if let Err(err) = bridge.shutdown().await {
                    tracing::warn!(%err, "JS compatibility bridge shutdown failed");
                }
            })?;
        }
        ctx.provide(JS_BRIDGE_SERVICE_KEY, self.facade.clone())?;
        Ok(())
    }
}

/// Adapter that mounts an existing JS plugin on a native Rust [`crate::Runtime`]
/// while preserving native rollback, service-collision, and LIFO disposal semantics.
pub struct JsBridgePlugin {
    spec: JsPluginSpec,
    scope_overrides: EvalScope,
    explicit_facade: Option<Arc<JsCompatFacade>>,
    metadata: Option<JsPluginMetadata>,
    inert: bool,
    lazy: Option<JsLazyModule>,
    failed_start: Option<Arc<FailedStart>>,
}

impl JsBridgePlugin {
    pub fn new(spec: JsPluginSpec) -> Self {
        Self {
            spec,
            scope_overrides: EvalScope::default(),
            explicit_facade: None,
            metadata: None,
            inert: false,
            lazy: None,
            failed_start: None,
        }
    }

    /// Mount the plugin even if its start fails, as the original does, and
    /// leave the failure in `failed_start`. Unmounting it ends what it does.
    pub fn keep_failed(mut self, failed_start: Arc<FailedStart>) -> Self {
        self.spec.keep_failed = true;
        self.failed_start = Some(failed_start);
        self
    }

    /// Mount from a recorded snapshot: stand-ins now, the module on first use.
    pub fn with_lazy(mut self, lazy: Option<JsLazyModule>) -> Self {
        self.lazy = lazy;
        self
    }

    /// The module was proven inert ([`JsBridge::inert_module`]): the row
    /// mounts after its `disabled` and injection checks without importing it.
    pub fn with_inert(mut self, inert: bool) -> Self {
        self.inert = inert;
        self
    }

    pub fn with_scope(mut self, scope: EvalScope) -> Self {
        self.scope_overrides = scope;
        self
    }

    pub fn with_facade(mut self, facade: Arc<JsCompatFacade>) -> Self {
        self.explicit_facade = Some(facade);
        self
    }

    /// Reuse metadata already inspected for this exact module resolution.
    /// Loader resolution inspects before dependency scheduling; importing the
    /// same cached module a second time only repeats bridge traffic.
    pub fn with_metadata(mut self, metadata: JsPluginMetadata) -> Self {
        self.metadata = Some(metadata);
        self
    }

    fn resolve_facade(&self, ctx: &Context) -> Result<Arc<JsCompatFacade>, JsBridgeError> {
        if let Some(facade) = &self.explicit_facade {
            return Ok(facade.clone());
        }
        ctx.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .ok_or_else(|| JsBridgeError::BridgeUnavailable {
                operation: "mount_js_plugin",
                reason: format!(
                    "no `{JS_BRIDGE_SERVICE_KEY}` service is mounted on the Cordis runtime"
                ),
            })
    }
}

#[async_trait]
impl Plugin for JsBridgePlugin {
    fn name(&self) -> &'static str {
        "cordis-js-plugin"
    }

    fn display_name(&self) -> Cow<'_, str> {
        Cow::Owned(format!("{} ({})", self.spec.id, self.spec.specifier))
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        let facade = self.resolve_facade(ctx)?;
        let mut scope = self.scope_overrides.clone();
        scope.merge_context(ctx);

        // 1. Evaluate `disabled` against the loader/current context before importing.
        if facade
            .resolve_disabled(self.spec.disabled.as_ref(), &scope)
            .await?
        {
            return Ok(());
        }

        // 2. Enforce entry-declared injections against the native Rust Context.
        for dep in &self.spec.inject {
            if !ctx.has(&scope.service_key(dep)) {
                return Err(JsBridgeError::MissingDependency {
                    plugin_id: self.spec.id.clone(),
                    dependency: dep.clone(),
                }
                .into());
            }
        }

        // 3. Inspect module metadata to verify module-declared injections before apply.
        let metadata = match &self.metadata {
            Some(metadata) => metadata.clone(),
            None => {
                facade
                    .bridge()
                    .inspect_plugin(&self.spec.specifier, self.spec.base_url.as_deref())
                    .await?
            }
        };
        for dep in &metadata.declared_inject {
            if !ctx.has(&scope.service_key(dep)) {
                return Err(JsBridgeError::MissingDependency {
                    plugin_id: self.spec.id.clone(),
                    dependency: dep.clone(),
                }
                .into());
            }
        }

        // 3b. A proven-inert module has nothing to import, apply or mirror.
        if self.inert {
            return Ok(());
        }

        let late = facade.bridge().clone();
        if let Some(late) = late.late_registrations() {
            late.arm(&self.spec.id, ctx, facade.bridge())?;
        }

        // 3c. A deferred row mounts its recorded registrations as stand-ins.
        if let Some(lazy) = &self.lazy {
            return mount_lazy_row(ctx, &facade, &scope, &self.spec, lazy);
        }

        // 4. Interpolate `!!js` expressions inside plugin config after injections are verified.
        let interpolated_config = facade.interpolate_value(&self.spec.config, &scope).await?;
        let mut resolved_spec = self.spec.clone();
        resolved_spec.config = interpolated_config;

        // 5. Activate the JS plugin in the isolated bridge backend.
        let activation = facade
            .bridge()
            .activate_plugin(&resolved_spec, &scope)
            .await?;

        if let Some(verdict) = &activation.guard_verdict {
            tracing::info!(
                row = %self.spec.id,
                resident = verdict.resident,
                violations = ?verdict.violations,
                "guard verdict for activation"
            );
        }

        // 6. Register JS disposal immediately as a native Cordis effect BEFORE any fallible
        //    service publication, so collisions or later errors roll back the JS activation LIFO.
        let dispose_bridge = facade.bridge().clone();
        let activation_id = activation.activation_id.clone();
        ctx.effect(move || async move {
            if let Err(err) = dispose_bridge.dispose_plugin(&activation_id).await {
                tracing::error!(%err, "failed to dispose JS plugin activation");
            }
        })?;
        if let Some(failure) = activation.failure {
            let error = JsBridgeError::PluginApply {
                plugin_id: self.spec.id.clone(),
                specifier: self.spec.specifier.clone(),
                message: failure.message,
                stack: failure.stack,
            };
            let Some(kept) = &self.failed_start else { return Err(error.into()) };
            *kept.0.lock().expect("failed start poisoned") = Some(error);
            return Ok(());
        }

        // 7. Mirror captured native-service registrations. In the oracle the
        //    registration commits inside `apply` itself, so a mirror failure
        //    must fail the activation and roll the JS side back through the
        //    effect installed above. When no mirror is mounted the captures
        //    stay inside the worker and tools remain unreachable natively;
        //    that composition gap is loud in boot diagnostics rather than here.
        if !activation.tool_captures.is_empty()
            && let Some(mirror) = ctx.get_str::<JsToolMirrorService>(JS_TOOL_MIRROR_SERVICE_KEY)
        {
            for capture in &activation.tool_captures {
                own_registration(ctx, facade.bridge(), &capture.callback_id, || {
                    mirror.0.mirror_tool(capture, facade.bridge().clone())
                })?;
            }
        }
        if !activation.command_captures.is_empty()
            && let Some(mirror) =
                ctx.get_str::<JsCommandMirrorService>(JS_COMMAND_MIRROR_SERVICE_KEY)
        {
            for capture in &activation.command_captures {
                own_registration(ctx, facade.bridge(), &capture.callback_id, || {
                    mirror.0.mirror_command(capture, facade.bridge().clone())
                })?;
            }
        }
        if let Some(mirror) =
            ctx.get_str::<JsWebRouteMirrorService>(JS_WEB_ROUTE_MIRROR_SERVICE_KEY)
        {
            // Dynamic oracle registrations do not all occur inside activation:
            // deferred inject callbacks and later service-binding events can
            // register routes after the activation frame serializes. Arm the
            // bridge-side topology sink before any post-activation worker frame
            // can arrive; initial captures below remain atomic with activation.
            facade
                .bridge()
                .set_web_route_mirror(mirror.0.clone(), facade.bridge().clone());
            for capture in &activation.web_route_captures {
                mirror
                    .0
                    .mirror_route(capture, facade.bridge().clone())
                    .map_err(anyhow::Error::msg)?;
            }
            for capture in &activation.web_index_tap_captures {
                mirror
                    .0
                    .mirror_index_tap(capture, facade.bridge().clone())
                    .map_err(anyhow::Error::msg)?;
            }
            for capture in &activation.web_upgrade_captures {
                mirror
                    .0
                    .mirror_upgrade(capture, facade.bridge().clone())
                    .map_err(anyhow::Error::msg)?;
            }
        }
        if (!activation.llm_adapter_captures.is_empty()
            || !activation.llm_directory_captures.is_empty())
            && let Some(mirror) = ctx.get_str::<JsLlmMirrorService>(JS_LLM_MIRROR_SERVICE_KEY)
        {
            for capture in &activation.llm_adapter_captures {
                mirror
                    .0
                    .mirror_adapter(capture, facade.bridge().clone())
                    .map_err(anyhow::Error::msg)?;
            }
            for capture in &activation.llm_directory_captures {
                let dispose = mirror
                    .0
                    .mirror_directory(capture, facade.bridge().clone())
                    .map_err(anyhow::Error::msg)?;
                ctx.effect(move || async move { dispose() })?;
            }
        }

        for definition in &activation.agent_preset_captures {
            match facade.bridge().late_registrations() {
                Some(late) => late.add_preset(&self.spec.id, definition).await?,
                None => preset_mirror(ctx)?.0.mirror_preset(ctx, definition).await?,
            }
        }

        // 8. Publish JS-provided services onto the native Rust Context (rolls back on collision).
        facade
            .bridge()
            .record_lazy(
                &self.spec.id,
                &self.spec.specifier,
                self.spec.base_url.as_deref(),
                &self.spec.config,
                &activation,
            )
            .await;

        for (service_key, value) in activation.provided_services {
            ctx.provide_dynamic(
                scope.service_key(&service_key).into_owned(),
                Arc::new(JsServiceValue(value)),
            )?;
        }

        Ok(())
    }
}

static NEXT_LAZY_TARGET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn preset_mirror(ctx: &Context) -> anyhow::Result<Arc<JsAgentPresetMirrorService>> {
    ctx.get_str::<JsAgentPresetMirrorService>(JS_AGENT_PRESET_MIRROR_SERVICE_KEY)
        .ok_or_else(|| anyhow::anyhow!("agentPresets.register needs the native agentPresets registry"))
}

/// Mirror a registration and end it with its row, or before when the plugin does.
fn own_registration(
    ctx: &crate::Context,
    bridge: &Arc<dyn JsBridge>,
    callback_id: &str,
    mirror: impl FnOnce() -> Result<Box<dyn FnOnce() + Send>, String>,
) -> anyhow::Result<()> {
    let Some(late) = bridge.late_registrations() else {
        let removal = mirror().map_err(anyhow::Error::msg)?;
        ctx.effect(move || async move { removal() })?;
        return Ok(());
    };
    late.mirror(callback_id, mirror).map_err(anyhow::Error::msg)?;
    let (bridge, callback_id) = (bridge.clone(), callback_id.to_owned());
    ctx.effect(move || async move {
        if let Some(late) = bridge.late_registrations() {
            late.release(&callback_id);
        }
    })?;
    Ok(())
}

/// Mirror a snapshot's registrations as stand-ins routed to a [`LazyRow`].
fn mount_lazy_row(
    ctx: &Context,
    facade: &Arc<JsCompatFacade>,
    scope: &EvalScope,
    spec: &JsPluginSpec,
    lazy: &JsLazyModule,
) -> anyhow::Result<()> {
    let target = format!(
        "{}#{}",
        spec.id,
        NEXT_LAZY_TARGET.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let row = Arc::new(LazyRow {
        facade: facade.clone(),
        scope: scope.clone(),
        spec: spec.clone(),
        lazy: lazy.clone(),
        live: tokio::sync::Mutex::new(None),
        last_use_unix_ms: std::sync::atomic::AtomicU64::new(0),
    });
    let bridge = facade.bridge().clone();
    bridge.register_lazy_target(&target, row.clone());
    {
        let bridge = bridge.clone();
        let target = target.clone();
        ctx.effect(move || async move {
            bridge.unregister_lazy_target(&target);
            let live = row.live.lock().await.take();
            if let Some(live) = live
                && let Err(err) = bridge.dispose_plugin(&live.activation_id).await
            {
                tracing::error!(%err, "failed to dispose deferred JS plugin activation");
            }
        })?;
    }
    if let Some(mirror) = ctx.get_str::<JsToolMirrorService>(JS_TOOL_MIRROR_SERVICE_KEY) {
        for tool in &lazy.snapshot.tools {
            let stand_in = JsToolCapture {
                callback_id: lazy_callback_id(&target, "tool", &tool.name),
                ..tool.clone()
            };
            let dispose = mirror
                .0
                .mirror_tool(&stand_in, bridge.clone())
                .map_err(anyhow::Error::msg)?;
            ctx.effect(move || async move { dispose() })?;
        }
    }
    if let Some(mirror) = ctx.get_str::<JsCommandMirrorService>(JS_COMMAND_MIRROR_SERVICE_KEY) {
        for command in &lazy.snapshot.commands {
            let stand_in = JsCommandCapture {
                callback_id: lazy_callback_id(&target, "command", &command.name),
                ..command.clone()
            };
            let dispose = mirror
                .0
                .mirror_command(&stand_in, bridge.clone())
                .map_err(anyhow::Error::msg)?;
            ctx.effect(move || async move { dispose() })?;
        }
    }
    tracing::info!(row = %spec.id, specifier = %spec.specifier, tools = lazy.snapshot.tools.len(), commands = lazy.snapshot.commands.len(), "row deferred: stand-ins mounted from its snapshot");
    Ok(())
}

struct LiveRow {
    activation_id: String,
    callbacks: std::collections::HashMap<String, String>,
}

/// A deferred row: activated once, on the first stand-in call.
struct LazyRow {
    facade: Arc<JsCompatFacade>,
    scope: EvalScope,
    spec: JsPluginSpec,
    lazy: JsLazyModule,
    live: tokio::sync::Mutex<Option<LiveRow>>,
    last_use_unix_ms: std::sync::atomic::AtomicU64,
}

#[async_trait]
impl JsLazyTarget for LazyRow {
    async fn live_callback(&self, placeholder: &str) -> Result<String, JsBridgeError> {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);
        self.last_use_unix_ms.store(now_ms, std::sync::atomic::Ordering::Relaxed);
        let mut live = self.live.lock().await;
        if live.is_none() {
            let bridge = self.facade.bridge().clone();
            let mut spec = self.spec.clone();
            let activated = match self.facade.interpolate_value(&self.spec.config, &self.scope).await {
                Ok(config) => {
                    spec.config = config;
                    bridge.activate_plugin(&spec, &self.scope).await
                }
                Err(err) => Err(err),
            };
            let activation = match activated {
                Ok(activation) => activation,
                Err(err) => {
                    bridge.promote_lazy(&self.lazy.key);
                    return Err(err);
                }
            };
            let matches = lazy_snapshot_of(&activation)
                .is_some_and(|live| same_registrations(&live, &self.lazy.snapshot));
            if !matches {
                tracing::warn!(row = %self.spec.id, "deferred row registered differently when loaded late; promoted to eager");
                bridge.promote_lazy(&self.lazy.key);
            }
            tracing::info!(row = %self.spec.id, "deferred row activated on first use");
            let callbacks = activation
                .tool_captures
                .iter()
                .map(|tool| (format!("tool\u{1f}{}", tool.name), tool.callback_id.clone()))
                .chain(activation.command_captures.iter().map(|command| {
                    (format!("command\u{1f}{}", command.name), command.callback_id.clone())
                }))
                .collect();
            *live = Some(LiveRow {
                activation_id: activation.activation_id,
                callbacks,
            });
        }
        live.as_ref()
            .and_then(|live| live.callbacks.get(placeholder).cloned())
            .ok_or_else(|| JsBridgeError::RuntimeTransport {
                message: format!(
                    "deferred row {} no longer registers {}",
                    self.spec.id,
                    placeholder.replace('\u{1f}', " ")
                ),
            })
    }

    async fn reset_for_worker_exit(&self) {
        // Every live activation died with the worker; the stand-ins are the
        // correct surface again. A wake in flight at the moment of the exit
        // errors out through the dead transport and retries into the fresh
        // worker on the next invoke.
        *self.live.lock().await = None;
    }

    fn activity(&self) -> JsLazyTargetActivity {
        let last_use = self.last_use_unix_ms.load(std::sync::atomic::Ordering::Relaxed);
        JsLazyTargetActivity {
            live_activation_id: self
                .live
                .try_lock()
                .ok()
                .and_then(|live| live.as_ref().map(|live| live.activation_id.clone())),
            last_use_unix_ms: (last_use > 0).then_some(last_use),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Runtime;
    use base64::Engine as _;
    use serde_json::json;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dsh-cordis-js-bridge-{label}-{ts}-{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn merge_context_replaces_static_service_facts_with_registered_values() {
        struct ContextValue {
            captured: Arc<std::sync::Mutex<Option<Context>>>,
        }
        #[async_trait]
        impl Plugin for ContextValue {
            fn name(&self) -> &'static str {
                "context-value"
            }
            async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
                ctx.provide(
                    "profileContext",
                    Arc::new(JsServiceValue(json!({ "full": true }))),
                )?;
                *self.captured.lock().unwrap() = Some(ctx.clone());
                Ok(())
            }
        }

        let mut runtime = Runtime::new();
        let captured = Arc::new(std::sync::Mutex::new(None));
        runtime
            .mount(&ContextValue {
                captured: captured.clone(),
            })
            .await
            .unwrap();
        let context = captured.lock().unwrap().clone().unwrap();
        let mut scope = EvalScope::new().with_service("profileContext", json!({ "full": false }));
        scope.merge_context(&context);
        assert_eq!(scope.services["profileContext"], json!({ "full": true }));
        runtime.shutdown().await;
    }

    #[test]
    fn yaml_dialect_parses_double_bang_js_and_rejects_single_bang_js() {
        let doc = r#"
- id: capture
  name: ./capture.mjs
  disabled: !!js "!ctx.get('profileContext')"
  config:
    path: !!js dshHomePath('sessions')
    compression: !!js "process.env.DSH_SNAPSHOT === undefined ? 'zstd' : 'none'"
    literal: "hello"
    count: 42
"#;
        let parsed = parse_entry_yaml(doc).unwrap().expect("non-empty doc");
        let entries = parsed.as_array().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0]["disabled"],
            js_expr_node("!ctx.get('profileContext')")
        );
        assert_eq!(
            entries[0]["config"]["path"],
            js_expr_node("dshHomePath('sessions')")
        );
        assert!(validate_entry_options(&entries[0], true).is_empty());

        // Round-trip stringify keeps `!!js` verbatim without anchors.
        let dumped = stringify_entry_yaml(&parsed);
        assert!(dumped.contains("!!js"));
        let reparsed = parse_entry_yaml(&dumped).unwrap().unwrap();
        assert_eq!(reparsed, parsed);

        // `!js` (single exclamation) MUST be rejected.
        let single_bang = "- id: bad\n  name: ./a.mjs\n  config:\n    x: !js process.cwd()\n";
        let err = parse_entry_yaml(single_bang).unwrap_err();
        assert!(
            matches!(err, JsBridgeError::YamlParse { ref message, .. } if message.contains("!js")),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn entry_validation_allows_js_only_in_config_and_disabled() {
        let bad_name = json!({
            "id": "a",
            "name": js_expr_node("'./plugin.mjs'"),
        });
        let issues = validate_entry_options(&bad_name, true);
        assert!(issues.iter().any(|i| i.path == vec!["name"]));

        let bad_id = json!({
            "id": js_expr_node("'a'"),
            "name": "./plugin.mjs",
        });
        let issues = validate_entry_options(&bad_id, true);
        assert!(issues.iter().any(|i| i.path == vec!["id"]));

        let bad_isolate = json!({
            "id": "a",
            "name": "./plugin.mjs",
            "isolate": js_expr_node("{}"),
        });
        let issues = validate_entry_options(&bad_isolate, true);
        assert!(issues.iter().any(|i| i.path == vec!["isolate"]));
    }

    #[tokio::test]
    async fn disabled_bridge_passes_native_values_and_fails_loud_on_js() {
        let facade = JsCompatFacade::new(Arc::new(DisabledJsBridge::new()));
        let scope = EvalScope::new();

        // Native config without `!!js` succeeds without invoking the bridge.
        let plain = json!({ "host": "127.0.0.1", "port": 3080 });
        assert_eq!(
            facade.interpolate_value(&plain, &scope).await.unwrap(),
            plain
        );
        assert!(
            !facade
                .resolve_disabled(Some(&json!(false)), &scope)
                .await
                .unwrap()
        );
        assert!(
            facade
                .resolve_disabled(Some(&json!(true)), &scope)
                .await
                .unwrap()
        );

        // `!!js` expression fails loud with BridgeUnavailable.
        let with_js = json!({ "root": js_expr_node("dshHomePath('sessions')") });
        let err = facade
            .interpolate_value(&with_js, &scope)
            .await
            .unwrap_err();
        assert!(matches!(err, JsBridgeError::BridgeUnavailable { .. }));
    }

    #[tokio::test]
    async fn node_bridge_evaluates_cordis_js_expressions_and_disabled() {
        let bridge = Arc::new(NodeJsBridge::default());
        let facade = JsCompatFacade::new(bridge.clone());

        let scope = EvalScope::new()
            .with_dsh_home("/tmp/dsh-test-home")
            .with_cwd("/tmp/dsh-test-cwd")
            .with_env("DSH_PERMISSION_MODE", "danger-full-access")
            .with_service("webServer", json!({ "origin": "http://127.0.0.1:3080" }));

        let config = json!({
            "sessions": js_expr_node("dshHomePath('sessions')"),
            "state": js_expr_node("dshPath('state', 'capture')"),
            "cwd": js_expr_node("process.cwd()"),
            "mode": js_expr_node("process.env.DSH_PERMISSION_MODE ?? 'workspace-write'"),
            "unset": js_expr_node("process.env.DSH_DEFINITELY_UNSET_VAR_XYZ"),
            "origin": js_expr_node("ctx.webServer.origin"),
        });

        let resolved = facade.interpolate_value(&config, &scope).await.unwrap();
        assert_eq!(resolved["sessions"], "/tmp/dsh-test-home/sessions");
        assert_eq!(resolved["state"], "/tmp/dsh-test-home/state/capture");
        assert_eq!(resolved["cwd"], "/tmp/dsh-test-cwd");
        assert_eq!(resolved["mode"], "danger-full-access");
        assert!(resolved.get("unset").is_none());
        assert_eq!(resolved["origin"], "http://127.0.0.1:3080");

        // `disabled: !!js "!ctx.get('profileContext')"` is true when absent, false when present.
        let disabled_expr = js_expr_node("!ctx.get('profileContext')");
        assert!(
            facade
                .resolve_disabled(Some(&disabled_expr), &scope)
                .await
                .unwrap()
        );
        let scope_with_profile = scope.with_service("profileContext", json!({ "name": "web" }));
        assert!(
            !facade
                .resolve_disabled(Some(&disabled_expr), &scope_with_profile)
                .await
                .unwrap()
        );

        bridge.shutdown().await.unwrap();
    }

    struct RecordingPolicy(std::sync::Mutex<Vec<PathBuf>>);

    impl JsActivationPolicy for RecordingPolicy {
        fn inert(&self, entry_file: &std::path::Path) -> Option<Option<String>> {
            self.0.lock().unwrap().push(entry_file.to_owned());
            Some(Some("proven".into()))
        }
    }

    #[tokio::test]
    async fn inert_module_resolves_the_imported_file_without_importing_it() {
        let dir = temp_dir("inert-resolve");
        let marker = dir.join("imported");
        let marker_text = serde_json::to_string(&marker.to_string_lossy()).unwrap();
        fs::write(
            dir.join("row.mjs"),
            format!("import {{ writeFileSync }} from 'node:fs';\nwriteFileSync({marker_text}, 'x');\nexport function apply() {{}}\n"),
        )
        .unwrap();
        let base_url = dir.to_string_lossy().into_owned();
        let bridge = NodeJsBridge::default();
        assert!(bridge.inert_module("./row.mjs", Some(&base_url)).await.is_none());
        let policy = Arc::new(RecordingPolicy(std::sync::Mutex::new(Vec::new())));
        bridge.set_activation_policy(policy.clone());
        let metadata = bridge.inert_module("./row.mjs", Some(&base_url)).await.unwrap();
        assert_eq!(metadata.resolved_name, "proven");
        assert!(metadata.declared_inject.is_empty());
        assert_eq!(
            fs::canonicalize(&policy.0.lock().unwrap()[0]).unwrap(),
            fs::canonicalize(dir.join("row.mjs")).unwrap()
        );
        assert!(!marker.exists(), "resolving must not import the module");
        bridge.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn only_pure_registrations_qualify_for_a_snapshot() {
        let dir = temp_dir("lazy-qualify");
        let tool = "ctx.tools.register({ name: 'echo_x', description: 'd', parameters: { type: 'object' }, output: { schema: {}, render: () => [] }, execute: async () => 'x' });";
        for (file, body, qualifies) in [
            ("pure.mjs", format!("export const inject = ['tools'];\nexport function apply(ctx) {{ {tool} }}"), true),
            ("hook.mjs", format!("export const inject = ['tools'];\nexport function apply(ctx) {{ {tool} ctx.on('agent/pre-step', () => {{}}); }}"), false),
            ("effect.mjs", format!("export const inject = ['tools'];\nexport function apply(ctx) {{ {tool} ctx.effect(() => () => {{}}); }}"), false),
            ("when.mjs", "export const inject = ['tools'];\nexport function apply(ctx) { ctx.tools.register({ name: 'echo_w', description: 'd', parameters: {}, output: { schema: {}, render: () => [] }, execute: async () => 'x' }, { when: () => true }); }".to_owned(), true),
            ("nothing.mjs", "export const inject = ['tools'];\nexport function apply(ctx) {}".to_owned(), false),
        ] {
            fs::write(dir.join(file), body).unwrap();
            let bridge = NodeJsBridge::default();
            let spec = JsPluginSpec::new(file, format!("./{file}")).with_base_url(dir.to_string_lossy().into_owned());
            let mut scope = EvalScope::new();
            scope.service_names.push("tools".into());
            let activation = bridge.activate_plugin(&spec, &scope).await.unwrap();
            assert_eq!(lazy_snapshot_of(&activation).is_some(), qualifies, "{file}: {:?}", activation.other_effects);
            bridge.shutdown().await.unwrap();
        }
    }

    #[tokio::test]
    async fn an_inert_row_mounts_without_importing_its_module() {
        let dir = temp_dir("inert-row");
        fs::write(dir.join("throws.mjs"), "throw new Error('imported');\n").unwrap();
        let mut runtime = Runtime::new();
        runtime
            .mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        let base_url = dir.to_string_lossy().into_owned();
        let metadata = JsPluginMetadata {
            specifier: "./throws.mjs".into(),
            resolved_name: "throws".into(),
            declared_inject: Vec::new(),
            has_default_export: false,
        };
        let row = || JsPluginSpec::new("throws", "./throws.mjs").with_base_url(base_url.clone());
        runtime
            .mount(&JsBridgePlugin::new(row()).with_metadata(metadata.clone()).with_inert(true))
            .await
            .unwrap();
        assert!(runtime.mount(&JsBridgePlugin::new(row()).with_metadata(metadata)).await.is_err());
    }

    #[tokio::test]
    async fn js_inject_waits_for_worker_service_instead_of_native_name_placeholder() {
        let dir = temp_dir("late-inject");
        let marker = dir.join("late-service-ran");
        let marker_text = serde_json::to_string(&marker.to_string_lossy()).unwrap();
        fs::write(
            dir.join("consumer.mjs"),
            r#"
export const name = 'late-inject-consumer';
export function apply(ctx) {
  ctx.inject(['lateService'], (injected) => {
    const service = injected.get('lateService');
    if (typeof service?.mark !== 'function') {
      throw new Error('lateService placeholder fired before publication');
    }
    service.mark();
  });
}
"#,
        )
        .unwrap();
        fs::write(
            dir.join("provider.mjs"),
            format!(
                r#"
import {{ writeFileSync }} from 'node:fs';
export const name = 'late-inject-provider';
export function apply(ctx) {{
  ctx.provide('lateService', {{
    mark() {{ writeFileSync({marker_text}, 'late'); }},
  }});
}}
"#
            ),
        )
        .unwrap();

        let bridge = NodeJsBridge::default();
        let mut scope = EvalScope::new();
        // Native non-serializable services are visible to `!!js` topology
        // probes through this name list, but no live object exists in the
        // worker. Injection must remain pending until a legacy worker plugin
        // or explicit projection publishes the real service object.
        scope.service_names.push("lateService".into());
        let base_url = dir.to_string_lossy().into_owned();
        bridge
            .activate_plugin(
                &JsPluginSpec::new("consumer", "./consumer.mjs").with_base_url(base_url.clone()),
                &scope,
            )
            .await
            .unwrap();
        assert!(!marker.exists());
        bridge
            .activate_plugin(
                &JsPluginSpec::new("provider", "./provider.mjs").with_base_url(base_url),
                &scope,
            )
            .await
            .unwrap();
        for _ in 0..100 {
            if marker.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(fs::read_to_string(&marker).unwrap(), "late");
        bridge.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn js_plugin_logger_surface_exporters_levels_metadata_and_class_warn() {
        let dir = temp_dir("logger-depth");
        let out = dir.join("logger-report.json");
        let deep_plugin = r#"
import { writeFileSync } from 'node:fs';
export const name = 'deepLoggerProbe';
export function apply(ctx, config) {
  const leveled = [];
  const unlevelled = [];
  const removeLeveled = ctx.logger.exporter({
    levels: { 'deep-manual': 3, default: 2 },
    export(message) {
      leveled.push({
        sn: message.sn,
        tsType: typeof message.ts,
        name: message.name,
        type: message.type,
        level: message.level,
        args: message.args.map(String),
        fiber: Boolean(message.fiber),
        trace: message.trace,
      });
    },
  });
  ctx.logger.exporter({
    export(message) {
      unlevelled.push({ name: message.name, type: message.type, level: message.level });
    },
  });
  const named = ctx.logger('deep-manual');
  named.meta.trace = 'trace-1';
  const facts = {
    serviceType: typeof ctx.logger,
    exporterType: typeof ctx.logger.exporter,
    disposerType: typeof removeLeveled,
    bufferIsArray: Array.isArray(ctx.logger.buffer),
    namedName: named.name,
    metaType: typeof named.meta,
    metaHasFiber: Boolean(named.meta?.fiber),
    hasLevel: Object.prototype.hasOwnProperty.call(named, 'level'),
  };
  // A plugin that wraps its Context binds every function it reads.
  const bound = ctx.logger.bind(ctx);
  facts.bound = ['error', 'info', 'warn', 'debug', 'exporter'].map((name) => typeof bound[name]);
  const heard = [];
  const stopHearing = bound.exporter({ export: (message) => { heard.push([message.name, message.type, message.args.map(String)]); } });
  bound.info('through a bound logger');
  stopHearing();
  facts.heard = heard;

  named.debug('manual-debug');
  ctx.logger('other').debug('hidden-debug');
  ctx.logger.warn('direct %s', 'warning');
  ctx.logger.warn(new AggregateError([new Error('aggregate-one'), new Error('aggregate-two')], 'aggregate-outer'));
  ctx.logger.warn(new Error('caused-outer', { cause: new Error('cause-inner') }));

  const gated = ctx.logger('gated');
  gated.debug('gate-hidden');
  gated.level = 3;
  gated.debug('gate-visible');

  removeLeveled();
  ctx.logger.warn('after-remove');
  ctx.logger.bufferSize = 1;
  ctx.logger.warn('buffer-one');
  ctx.logger.warn('buffer-two');
  const bufferArgs = ctx.logger.buffer.map((message) => message.args[0]);
  writeFileSync(config.out, JSON.stringify({ facts, bufferArgs, leveled, unlevelled }));
}
"#;
        fs::write(dir.join("logger-deep.mjs"), deep_plugin).unwrap();

        let class_plugin = r#"
export default class LoggerClassProbe {
  static name = 'loggerClassProbe';
  constructor(ctx) {
    ctx.logger.warn('class constructor warning');
    ctx.provide('classLoggerSurface', [typeof ctx.logger, typeof ctx.logger.warn, typeof ctx.logger.exporter]);
  }
}
"#;
        fs::write(dir.join("logger-class.mjs"), class_plugin).unwrap();

        let bridge = NodeJsBridge::default();
        let base_url = dir.to_string_lossy().into_owned();
        let activation = bridge
            .activate_plugin(
                &JsPluginSpec::new("logger-deep", "./logger-deep.mjs")
                    .with_base_url(base_url.clone())
                    .with_config(json!({ "out": out.to_string_lossy().into_owned() })),
                &EvalScope::new(),
            )
            .await
            .unwrap();

        let report: Value = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
        assert_eq!(
            report["facts"],
            json!({
              "serviceType": "function",
              "exporterType": "function",
              "disposerType": "function",
              "bufferIsArray": true,
              "namedName": "deep-manual",
              "metaType": "object",
              "metaHasFiber": true,
              "hasLevel": true,
              "bound": ["function", "function", "function", "function", "function"],
              "heard": [["deep-logger-probe", "info", ["through a bound logger"]]],
            })
        );
        let leveled = report["leveled"].as_array().unwrap();
        assert!(leveled.iter().any(|entry| entry["name"] == "deep-manual"
            && entry["type"] == "debug"
            && entry["level"] == 3
            && entry["fiber"] == true
            && entry["trace"] == "trace-1"
            && entry["tsType"] == "number"
            && entry["sn"].is_number()));
        assert!(
            !leveled
                .iter()
                .any(|entry| entry["name"] == "other" && entry["type"] == "debug")
        );
        assert!(
            leveled
                .iter()
                .any(|entry| entry["name"] == "deep-logger-probe"
                    && entry["type"] == "warn"
                    && entry["args"] == json!(["direct %s", "warning"]))
        );
        assert!(
            !leveled
                .iter()
                .any(|entry| entry["args"] == json!(["after-remove"]))
        );
        assert!(
            leveled
                .iter()
                .any(|entry| entry["args"] == json!(["Error: aggregate-one"]))
        );
        assert!(
            leveled
                .iter()
                .any(|entry| entry["args"] == json!(["Error: aggregate-two"]))
        );
        assert!(
            !leveled
                .iter()
                .any(|entry| entry["args"].as_array().is_some_and(|args| args
                    .iter()
                    .any(|arg| arg
                        .as_str()
                        .is_some_and(|text| text.contains("aggregate-outer")))))
        );
        let cause_inner = leveled
            .iter()
            .position(|entry| entry["args"] == json!(["Error: cause-inner"]))
            .expect("cause inner log");
        let caused_outer = leveled
            .iter()
            .position(|entry| entry["args"] == json!(["Error: caused-outer"]))
            .expect("caused outer log");
        assert!(cause_inner < caused_outer);

        assert_eq!(report["bufferArgs"], json!(["buffer-two"]));
        let unlevelled = report["unlevelled"].as_array().unwrap();
        assert!(
            unlevelled
                .iter()
                .filter(|entry| entry["name"] == "gated" && entry["type"] == "debug")
                .count()
                == 1
        );

        assert!(
            activation
                .logs
                .iter()
                .any(|entry| entry.level == JsLogLevel::Warn
                    && entry.message == "deep-logger-probe: direct warning")
        );
        assert!(
            activation
                .logs
                .iter()
                .any(|entry| entry.level == JsLogLevel::Warn
                    && entry.message == "deep-logger-probe: after-remove")
        );

        let class_activation = bridge
            .activate_plugin(
                &JsPluginSpec::new("logger-class", "./logger-class.mjs").with_base_url(base_url),
                &EvalScope::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            class_activation.provided_services["classLoggerSurface"],
            json!(["function", "function", "function"])
        );
        assert!(
            class_activation
                .logs
                .iter()
                .any(|entry| entry.level == JsLogLevel::Warn
                    && entry.message == "logger-class-probe: class constructor warning")
        );

        bridge.shutdown().await.unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn js_plugin_mounts_on_native_runtime_and_rolls_back_lifo_on_failure_and_shutdown() {
        let dir = temp_dir("lifecycle");
        let log_file = dir.join("events.log");

        // 1. A valid JS plugin that reads interpolated `!!js` config, provides a service,
        //    and registers two async `ctx.effect` disposers.
        fs::write(
            dir.join("capture.mjs"),
            format!(
                r#"
import {{ appendFileSync }} from 'node:fs';
const logPath = {log_path};
export const name = 'capture';
export function apply(ctx, config) {{
  ctx.provide('capturedPath', config.path);
  ctx.effect(() => async () => {{
    await Promise.resolve();
    appendFileSync(logPath, 'first\n');
  }});
  ctx.effect(() => async () => {{
    await Promise.resolve();
    appendFileSync(logPath, 'second\n');
  }});
}}
"#,
                log_path = serde_json::to_string(&log_file.to_string_lossy()).unwrap(),
            ),
        )
        .unwrap();

        // 2. A JS plugin that registers an effect then throws during async apply —
        //    its effect must roll back before `Runtime::mount` returns Err.
        fs::write(
            dir.join("failing.mjs"),
            format!(
                r#"
import {{ appendFileSync }} from 'node:fs';
const logPath = {log_path};
export async function apply(ctx) {{
  ctx.effect(() => () => appendFileSync(logPath, 'rollback-failing\n'));
  await Promise.resolve();
  throw new Error('async apply boom');
}}
"#,
                log_path = serde_json::to_string(&log_file.to_string_lossy()).unwrap(),
            ),
        )
        .unwrap();

        // 3. A JS plugin that tries to provide a service already owned by a native Rust plugin —
        //    its JS effect must roll back when `ctx.provide_dynamic` rejects with ServiceOccupied.
        fs::write(
            dir.join("collision.mjs"),
            format!(
                r#"
import {{ appendFileSync }} from 'node:fs';
const logPath = {log_path};
export function apply(ctx) {{
  ctx.effect(() => () => appendFileSync(logPath, 'rollback-collision\n'));
  ctx.provide('nativeOwned', 'hijack');
}}
"#,
                log_path = serde_json::to_string(&log_file.to_string_lossy()).unwrap(),
            ),
        )
        .unwrap();

        struct NativeOwner;
        #[async_trait]
        impl Plugin for NativeOwner {
            fn name(&self) -> &'static str {
                "native-owner"
            }
            async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
                ctx.provide("nativeOwned", Arc::new(99_u32))?;
                Ok(())
            }
        }

        let mut runtime = Runtime::new();
        runtime
            .mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        runtime.mount(&NativeOwner).await.unwrap();

        let base_url = dir.to_string_lossy().into_owned();
        let capture = JsBridgePlugin::new(
            JsPluginSpec::new("capture", "./capture.mjs")
                .with_base_url(base_url.clone())
                .with_config(json!({ "path": js_expr_node("dshHomePath('sessions')") })),
        )
        .with_scope(EvalScope::new().with_dsh_home("/tmp/dsh-home-lifecycle"));

        runtime.mount(&capture).await.unwrap();
        let captured = runtime
            .get_str::<JsServiceValue>("capturedPath")
            .expect("JS service published onto native runtime");
        assert_eq!(captured.0, json!("/tmp/dsh-home-lifecycle/sessions"));

        // Failing JS plugin rolls back its JS effect and leaves runtime intact.
        let failing = JsBridgePlugin::new(
            JsPluginSpec::new("failing", "./failing.mjs").with_base_url(base_url.clone()),
        );
        assert!(runtime.mount(&failing).await.is_err());

        // Colliding JS plugin rolls back its JS effect and preserves native service.
        let collision = JsBridgePlugin::new(
            JsPluginSpec::new("collision", "./collision.mjs").with_base_url(base_url.clone()),
        );
        assert!(runtime.mount(&collision).await.is_err());
        assert_eq!(*runtime.get::<u32>("nativeOwned").unwrap(), 99);

        // Missing module fails with ModuleNotFound.
        let missing = JsBridgePlugin::new(
            JsPluginSpec::new("missing", "./does-not-exist.mjs").with_base_url(base_url),
        );
        let missing_err = runtime.mount(&missing).await.unwrap_err();
        let bridge_err = missing_err
            .downcast_ref::<JsBridgeError>()
            .expect("typed JsBridgeError");
        assert!(matches!(bridge_err, JsBridgeError::ModuleNotFound { .. }));

        // Runtime shutdown unwinds capture's effects LIFO before shutting down the Node worker.
        runtime.shutdown().await;

        let events = fs::read_to_string(&log_file).unwrap();
        let lines: Vec<&str> = events.lines().collect();
        assert_eq!(
            lines,
            vec!["rollback-failing", "rollback-collision", "second", "first"]
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn js_web_route_raw_handler_accepts_node_streams_events_and_pipe() {
        let dir = temp_dir("web-node-streams");
        fs::write(
            dir.join("stream-probe.mjs"),
            r#"
import { Readable } from 'node:stream';
export const name = 'stream-probe';
export function apply(ctx) {
  ctx.webServer.register({
    kind: 'exact',
    path: '/stream-probe',
    auth: 'none',
    handler(req, res) {
      res.statusCode = 206;
      res.setHeader('content-type', 'application/octet-stream');
      const input = Readable.from([Buffer.from('stream-'), Buffer.from('bytes')]);
      res.once('finish', () => input.destroy());
      input.pipe(res);
    },
  });
  ctx.webServer.register({
    kind: 'exact',
    path: '/echo',
    auth: 'none',
    handler: async (req, res) => {
      const raw = await new Promise((resolve, reject) => {
        const chunks = [];
        req.on('data', (chunk) => chunks.push(Buffer.from(chunk)));
        req.once('end', () => resolve(Buffer.concat(chunks).toString('utf8')));
        req.once('error', reject);
      });
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ raw }));
    },
  });
}
"#,
        )
        .unwrap();

        let bridge = Arc::new(NodeJsBridge::default());
        let activation = bridge
            .activate_plugin(
                &JsPluginSpec::new("stream-probe", "./stream-probe.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
                &EvalScope::new().with_service("webServer", json!({})),
            )
            .await
            .unwrap();
        assert_eq!(activation.web_route_captures.len(), 2);
        let stream_capture = activation
            .web_route_captures
            .iter()
            .find(|capture| capture.path == "/stream-probe")
            .expect("stream route capture");
        assert!(!stream_capture.resource_style);
        let stream_response = bridge
            .invoke_web_route(
                &stream_capture.callback_id,
                JsWebRouteRequest {
                    method: "GET".to_owned(),
                    url: "http://127.0.0.1/stream-probe".to_owned(),
                    headers: Vec::new(),
                    body_base64: None,
                    peer: None,
                    remote_addr: None,
                    local_addr: None,
                    stream_id: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(stream_response.status, 206);
        assert_eq!(
            stream_response.body_base64.as_deref(),
            Some("c3RyZWFtLWJ5dGVz")
        );
        assert!(
            stream_response
                .headers
                .iter()
                .any(|(name, value)| name == "content-type" && value == "application/octet-stream")
        );

        let echo_capture = activation
            .web_route_captures
            .iter()
            .find(|capture| capture.path == "/echo")
            .expect("echo route capture");
        let echo_response = bridge
            .invoke_web_route(
                &echo_capture.callback_id,
                JsWebRouteRequest {
                    method: "POST".to_owned(),
                    url: "http://127.0.0.1/echo".to_owned(),
                    headers: vec![("content-type".to_owned(), "application/json".to_owned())],
                    body_base64: Some("eyJvayI6dHJ1ZX0=".to_owned()),
                    peer: None,
                    remote_addr: None,
                    local_addr: None,
                    stream_id: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(echo_response.status, 200);
        let echo_body = base64::engine::general_purpose::STANDARD
            .decode(echo_response.body_base64.expect("echo body"))
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&echo_body).unwrap(),
            json!({ "raw": "{\"ok\":true}" })
        );

        bridge.shutdown().await.unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    /// One login keeps one Peer object: plugins compare it between requests
    /// and wait for its signal.
    #[tokio::test]
    async fn a_login_keeps_its_peer_from_request_to_request() {
        let dir = temp_dir("web-peer");
        fs::write(
            dir.join("peer.mjs"),
            r#"
export const inject = ['webServer'];
export function apply(ctx) {
  const seen = []; let gone = 0;
  ctx.webServer.register({
    kind: 'exact', path: '/peer', auth: 'required',
    handler(req, res, peer) {
      if (!seen.includes(peer)) { seen.push(peer); peer.signal.addEventListener('abort', () => { gone += 1; }); }
      res.end(JSON.stringify([seen.indexOf(peer), peer.principal?.kind, peer.interactions, peer.signal.aborted, gone]));
    },
  });
}
"#,
        )
        .unwrap();
        let bridge = NodeJsBridge::default();
        let spec = JsPluginSpec::new("peer", "./peer.mjs").with_base_url(dir.to_string_lossy().into_owned());
        let activation = bridge.activate_plugin(&spec, &EvalScope::new().with_service("webServer", json!({}))).await.unwrap();
        for (id, signal_aborted, answer) in [
            ("one", false, json!([0, "owner", "answer", false, 0])),
            ("two", false, json!([1, "owner", "answer", false, 0])),
            ("one", false, json!([0, "owner", "answer", false, 0])),
            ("one", true, json!([0, "owner", "answer", true, 1])),
            ("one", false, json!([2, "owner", "answer", false, 1])),
        ] {
            let request = JsWebRouteRequest {
                method: "GET".into(),
                url: "/peer".into(),
                peer: Some(JsWebPeer { id: id.into(), signal_aborted, principal_kind: Some("owner".into()) }),
                ..Default::default()
            };
            let response = bridge.invoke_web_route(&activation.web_route_captures[0].callback_id, request).await.unwrap();
            let body = base64::engine::general_purpose::STANDARD.decode(response.body_base64.unwrap()).unwrap();
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), answer, "{id} aborted {signal_aborted}");
        }
        bridge.shutdown().await.unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn yaml_dialect_rejects_non_scalar_js_unknown_tags_and_handles_empty_doc() {
        assert_eq!(parse_entry_yaml("").unwrap(), None);
        assert_eq!(parse_entry_yaml("   \n# comment\n").unwrap(), None);

        let non_scalar = "- id: bad\n  name: ./a.mjs\n  config: !!js\n    a: 1\n";
        let err = parse_entry_yaml(non_scalar).unwrap_err();
        assert!(matches!(err, JsBridgeError::YamlParse { .. }), "{err:?}");

        let unknown_tag = "- id: bad\n  name: ./a.mjs\n  config:\n    x: !custom 123\n";
        let err = parse_entry_yaml(unknown_tag).unwrap_err();
        assert!(matches!(err, JsBridgeError::YamlParse { .. }), "{err:?}");
    }

    #[tokio::test]
    async fn js_plugin_honors_disabled_inject_default_class_and_stdout_isolation() {
        let dir = temp_dir("semantics");

        // Plugin with declared `inject` and `console.log` noise.
        fs::write(
            dir.join("needs-profile.mjs"),
            r#"
export const name = 'needs-profile';
export const inject = ['profileContext'];
export function apply(ctx, config) {
  console.log('noisy plugin stdout that must not corrupt bridge framing');
  const namedLogger = typeof ctx.logger === 'function' ? ctx.logger('needs-profile') : undefined;
  ctx.provide('profileSeen', Boolean(ctx.get('profileContext')));
  ctx.provide('loggerShape', [typeof ctx.logger, typeof namedLogger?.info, typeof ctx.logger.info]);
  ctx.provide('greeting', config.greeting);
}
"#,
        )
        .unwrap();

        // Default-exported class plugin (service style).
        fs::write(
            dir.join("class-service.mjs"),
            r#"
export default class DemoService {
  static name = 'demo-service';
  constructor(ctx, config) {
    ctx.provide('demoService', { label: config.label });
  }
}
"#,
        )
        .unwrap();

        let base_url = dir.to_string_lossy().into_owned();
        let mut runtime = Runtime::new();
        runtime
            .mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();

        // 1. `disabled: !!js "!ctx.get('profileContext')"` skips mounting when native service is absent.
        let skipped = JsBridgePlugin::new(
            JsPluginSpec::new("gated", "./does-not-even-exist.mjs")
                .with_base_url(base_url.clone())
                .with_disabled(js_expr_node("!ctx.get('profileContext')")),
        );
        runtime.mount(&skipped).await.unwrap();

        // 2. Missing declared `inject` fails loud with MissingDependency.
        let missing_dep = JsBridgePlugin::new(
            JsPluginSpec::new("needs-profile", "./needs-profile.mjs")
                .with_base_url(base_url.clone()),
        );
        let err = runtime.mount(&missing_dep).await.unwrap_err();
        assert!(matches!(
            err.downcast_ref::<JsBridgeError>(),
            Some(JsBridgeError::MissingDependency { dependency, .. }) if dependency == "profileContext"
        ));

        // 3. Invalid `!!js` expression in config fails with ExpressionEval.
        let bad_expr = JsBridgePlugin::new(
            JsPluginSpec::new("class-service", "./class-service.mjs")
                .with_base_url(base_url.clone())
                .with_config(json!({ "label": js_expr_node("JSON.parse('invalid')") })),
        );
        let err = runtime.mount(&bad_expr).await.unwrap_err();
        assert!(matches!(
            err.downcast_ref::<JsBridgeError>(),
            Some(JsBridgeError::ExpressionEval { .. })
        ));

        // 4. Mount a native Rust `profileContext` service; now `needs-profile` succeeds.
        struct NativeProfileContext;
        #[async_trait]
        impl Plugin for NativeProfileContext {
            fn name(&self) -> &'static str {
                "profile-context"
            }
            async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
                ctx.provide("profileContext", Arc::new(42_u32))?;
                Ok(())
            }
        }
        runtime.mount(&NativeProfileContext).await.unwrap();

        let ok_plugin = JsBridgePlugin::new(
            JsPluginSpec::new("needs-profile", "./needs-profile.mjs")
                .with_base_url(base_url.clone())
                .with_disabled(js_expr_node("!ctx.get('profileContext')"))
                .with_config(json!({ "greeting": "hi" })),
        );
        runtime.mount(&ok_plugin).await.unwrap();
        assert_eq!(
            runtime.get_str::<JsServiceValue>("profileSeen").unwrap().0,
            json!(true)
        );
        assert_eq!(
            runtime.get_str::<JsServiceValue>("loggerShape").unwrap().0,
            json!(["function", "function", "function"])
        );
        assert_eq!(
            runtime.get_str::<JsServiceValue>("greeting").unwrap().0,
            json!("hi")
        );

        // 5. Default-exported class plugin activates cleanly.
        let class_plugin = JsBridgePlugin::new(
            JsPluginSpec::new("class-service", "./class-service.mjs")
                .with_base_url(base_url)
                .with_config(json!({ "label": "native-compat" })),
        );
        runtime.mount(&class_plugin).await.unwrap();
        assert_eq!(
            runtime.get_str::<JsServiceValue>("demoService").unwrap().0,
            json!({ "label": "native-compat" })
        );

        runtime.shutdown().await;
        let _ = fs::remove_dir_all(&dir);
    }

    /// A plugin may wait for the app's plain values while it runs, as for a service.
    #[tokio::test]
    async fn a_running_plugin_can_wait_for_the_startup_values() {
        let dir = temp_dir("startup-values");
        fs::write(
            dir.join("waits.mjs"),
            r#"
export const name = 'waits';
export async function apply(ctx) {
  const seen = [];
  const soon = (scope, names) => Promise.race([
    scope.inject(names, (inner) => { seen.push(names.map((name) => inner[name])); }),
    new Promise((resolve) => setTimeout(resolve, 2000)),
  ]);
  void ctx.inject(['notThere'], () => { seen.push('notThere'); });
  await soon(ctx, ['webStartup', 'profileContext']);
  let own;
  await ctx.plugin({ name: 'child', apply(child) { own = soon(child, ['webStartup']); } });
  await own;
  ctx.provide('seen', seen);
}
"#,
        )
        .unwrap();
        struct Values;
        #[async_trait]
        impl Plugin for Values {
            fn name(&self) -> &'static str {
                "values"
            }
            async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
                ctx.provide("webStartup", Arc::new(JsServiceValue(json!({ "trustedHosts": ["app.test"] }))))?;
                ctx.provide("profileContext", Arc::new(JsServiceValue(json!({ "name": "desktop" }))))?;
                Ok(())
            }
        }
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default()))).await.unwrap();
        runtime.mount(&Values).await.unwrap();
        let spec = JsPluginSpec::new("waits", "./waits.mjs").with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        assert_eq!(
            runtime.get_str::<JsServiceValue>("seen").unwrap().0,
            json!([[{ "trustedHosts": ["app.test"] }, { "name": "desktop" }], [{ "trustedHosts": ["app.test"] }]])
        );
        runtime.shutdown().await;
        let _ = fs::remove_dir_all(&dir);
    }

    /// A plugin that connects other plugins makes, changes and removes their
    /// entries while it runs.
    #[tokio::test]
    async fn a_plugin_starts_changes_and_removes_another_plugin() {
        let dir = temp_dir("created-entries");
        fs::write(
            dir.join("made.mjs"),
            r#"
export const name = 'made';
export function apply(ctx, config) {
  if (config.port === 0) throw new Error('no port');
  globalThis.told.push(['on', config.port]);
  ctx.on('dispose', () => { globalThis.told.push(['off', config.port]); });
}
"#,
        )
        .unwrap();
        fs::write(
            dir.join("maker.mjs"),
            r#"
export const name = 'maker';
export const inject = ['loader'];
export async function apply(ctx) {
  const told = globalThis.told = [];
  const known = (id) => { try { return ctx.loader.resolve(id).id; } catch (error) { return error.message; } };
  told.push(known('one'));
  told.push(await ctx.loader.create({ id: 'one', name: './made.mjs', config: { port: 1 } }));
  await ctx.loader.resolve('one').fiber.await();
  told.push(ctx.loader.locate(ctx.loader.resolve('one').fiber), [...ctx.loader.entries()].some((entry) => entry.id === 'one'));
  await ctx.loader.update('one', { config: { port: 2 } });
  await ctx.loader.update('one', { config: { port: 2 } });
  told.push(await ctx.loader.update('one', { config: { port: 0 } }).catch((error) => error.message));
  await ctx.loader.update('one', { config: { port: 3 } });
  await ctx.loader.update('one', { disabled: true });
  told.push(ctx.loader.resolve('one').disabled);
  await ctx.loader.update('one', { disabled: false });
  await ctx.loader.resolve('one').fiber.await();
  await ctx.loader.remove('one');
  told.push(known('one'));
  const lost = await ctx.loader.create({ name: './missing.mjs' });
  told.push(typeof lost, ctx.loader.resolve(lost).fiber === undefined);
  ctx.provide('told', told);
}
"#,
        )
        .unwrap();
        struct Rows;
        #[async_trait]
        impl Plugin for Rows {
            fn name(&self) -> &'static str {
                "rows"
            }
            async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
                ctx.provide("loader", Arc::new(JsServiceValue(json!({ "entries": [] }))))?;
                Ok(())
            }
        }
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default()))).await.unwrap();
        runtime.mount(&Rows).await.unwrap();
        let spec = JsPluginSpec::new("maker", "./maker.mjs").with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        assert_eq!(
            runtime.get_str::<JsServiceValue>("told").unwrap().0,
            json!([
                "cannot resolve entry one", ["on", 1], "one", "one", true, ["off", 1], ["on", 2], ["off", 2], "no port",
                ["on", 3], ["off", 3], true, ["on", 3], ["off", 3], "cannot resolve entry one", "string", true
            ])
        );
        runtime.shutdown().await;
        let _ = fs::remove_dir_all(&dir);
    }

    /// dsh-acp-resume restarts the part with its tools when its settings change.
    #[tokio::test]
    async fn a_plugin_restarts_a_plugin_of_its_own() {
        let dir = temp_dir("restarted-child");
        fs::write(
            dir.join("owner.mjs"),
            r#"
export const name = 'owner';
export async function apply(ctx) {
  const told = [];
  const part = ctx.plugin((inner, config) => {
    if (config.port === 0) throw new Error('no port');
    told.push(['on', config.port]);
    inner.effect(() => () => told.push(['off', config.port]));
  }, { port: 1 });
  await part;
  const first = part.uid;
  await part.restart();
  told.push(part.uid !== first, part.state);
  await part.update({ port: 2 });
  await part.restart();
  told.push(part.config.port);
  told.push(await part.update({ port: 0 }).catch((error) => error.message));
  told.push(await part.restart().catch((error) => error.code));
  const last = ctx.plugin((inner) => { inner.effect(() => () => told.push('ended')); });
  await last;
  await last.restart();
  await last.dispose();
  told.push(last.uid, await last.restart().catch((error) => error.code));
  ctx.provide('told', told);
}
"#,
        )
        .unwrap();
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default()))).await.unwrap();
        let spec = JsPluginSpec::new("owner", "./owner.mjs").with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        assert_eq!(
            runtime.get_str::<JsServiceValue>("told").unwrap().0,
            json!([
                ["on", 1], ["off", 1], ["on", 1], true, 2, ["off", 1], ["on", 2], ["off", 2], ["on", 2], 2,
                ["off", 2], "no port", "INACTIVE_EFFECT", "ended", "ended", null, "INACTIVE_EFFECT"
            ])
        );
        runtime.shutdown().await;
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn js_plugin_context_exposes_scoping_reflection_registry_and_internal_hooks() {
        let dir = temp_dir("ctx-api-surface");
        fs::write(
            dir.join("ctx-audit.mjs"),
            r#"
async function auditPlugin(ctx) {
  const out = {};
  out.surface = ['extend', 'isolate', 'intercept', 'set', 'accessor', 'mixin'].map((key) => typeof ctx[key]).join(',');
  out.eventsSurface = ['parallel', 'emit', 'serial', 'bail', 'waterfall', 'on', 'once'].map((key) => typeof ctx.events[key]).join(',');
  const extended = ctx.extend({ marker: 'owned' });
  out.extendOwn = extended.marker;
  out.extendInherited = typeof extended.provide;
  out.parentMarker = ctx.get('marker') ?? null;

  ctx.provide('isolatedService', 'parent');
  const isolateMap = ctx[Symbol.for('cordis.isolate')];
  const isolated = ctx.isolate('isolatedService');
  const label = isolated[Symbol.for('cordis.isolate')].isolatedService;
  const sibling = ctx.isolate('isolatedService', label);
  isolated.provide('isolatedService', 'child');
  out.isolatedChild = isolated.get('isolatedService');
  out.isolatedSibling = sibling.get('isolatedService');
  out.isolatedParent = ctx.get('isolatedService');
  out.isolateMapStable = isolateMap === ctx[Symbol.for('cordis.isolate')];

  const intercepted = ctx.intercept('isolatedService', { role: 'nested' });
  out.interceptValue = intercepted[Symbol.for('cordis.intercept')].isolatedService.role;
  out.parentIntercept = ctx[Symbol.for('cordis.intercept')].isolatedService ?? null;

  let accessorValue = 'initial';
  ctx.reflect.accessor('auditedAccessor', {
    get() { return accessorValue; },
    set(value) { accessorValue = value; return true; },
  });
  ctx.auditedAccessor = 'changed';
  out.accessor = ctx.auditedAccessor;
  ctx.reflect.mixin({ echo() { return 'mixed'; }, field: 'value' }, ['echo', 'field']);
  out.mixin = `${ctx.echo()}:${ctx.field}`;
  out.reflectSurface = ['get', 'set', 'provide', 'accessor', 'mixin', 'notify', 'trace', 'bind']
    .map((key) => typeof ctx.reflect[key]).join(',');

  const impl = ctx.reflect._getImpl('isolatedService');
  const inherited = extended.reflect._getImpl('isolatedService');
  const child = isolated.reflect._getImpl('isolatedService');
  out.impl = [impl.value, impl === inherited, impl.ctx.fiber === ctx.fiber, child.value, child === impl,
    ctx.reflect._getImpl('nobodyProvidesThis') === undefined].join(',');

  out.registrySurface = ['resolve', 'get', 'has', 'delete', 'keys', 'values', 'entries', 'forEach', 'inject', 'plugin']
    .map((key) => typeof ctx.registry[key]).join(',');
  out.registryHasSelf = ctx.registry.has(auditPlugin);
  out.registrySize = ctx.registry.size;

  let internalGets = 0;
  ctx.on('internal/get', (eventCtx, name, error, next) => {
    if (name === 'isolatedService') internalGets += 1;
    return next();
  }, { global: true });
  void ctx.isolatedService;
  out.internalGets = internalGets;
  out.runtimeVisible = ctx.runtime === ctx.fiber.runtime;
  let effectCleanups = 0;
  const disposeEffect = ctx.effect(() => () => { effectCleanups += 1; }, 'audit-effect');
  out.effectMeta = disposeEffect[Symbol.for('cordis.effect')].label;
  await disposeEffect();
  await disposeEffect();
  out.effectCleanups = effectCleanups;
  ctx.provide('ctxAudit', out);
}
export default auditPlugin;
"#,
        )
        .unwrap();

        let bridge = NodeJsBridge::default();
        let activation = bridge
            .activate_plugin(
                &JsPluginSpec::new("ctx-audit", "./ctx-audit.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
                &EvalScope::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            activation.provided_services.get("ctxAudit"),
            Some(&json!({
                "surface": "function,function,function,function,function,function",
                "eventsSurface": "function,function,function,function,function,function,function",
                "extendOwn": "owned",
                "extendInherited": "function",
                "parentMarker": null,
                "isolatedChild": "child",
                "isolatedSibling": "child",
                "isolatedParent": "parent",
                "isolateMapStable": true,
                "interceptValue": "nested",
                "parentIntercept": null,
                "accessor": "changed",
                "mixin": "mixed:value",
                "reflectSurface": "function,function,function,function,function,function,function,function",
                "impl": "parent,true,true,child,false,true",
                "registrySurface": "function,function,function,function,function,function,function,function,function,function",
                "registryHasSelf": true,
                "registrySize": 1,
                "internalGets": 1,
                "runtimeVisible": true,
                "effectMeta": "audit-effect",
                "effectCleanups": 1,
            }))
        );
        bridge.shutdown().await.unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn js_plugin_loader_import_resolves_profile_packages_and_builtins() {
        let dir = temp_dir("loader-import");
        let package = dir.join("node_modules/imported-pkg");
        fs::create_dir_all(&package).unwrap();
        fs::write(
            package.join("package.json"),
            r#"{"name":"imported-pkg","type":"module","exports":{".":"./index.js"}}"#,
        )
        .unwrap();
        fs::write(
            package.join("index.js"),
            "export default { value: 'imported-profile-package' };\n",
        )
        .unwrap();
        fs::write(
            dir.join("uses-loader.mjs"),
            r#"
export const name = 'uses-loader';
export async function apply(ctx) {
  const loader = ctx.get('loader', false);
  const imported = await loader.import('imported-pkg');
  loader.builtins.probeBuiltin = { value: 'builtin-value' };
  const builtin = await loader.import('cordis:probeBuiltin');
  ctx.provide('loaderImportResult', {
    importType: typeof loader.import,
    entriesType: typeof loader.entries,
    entriesValue: [...loader.entries()].map((entry) => entry.id),
    packageValue: loader.unwrapExports(imported)?.value,
    builtinValue: builtin?.value,
    located: loader.locate(ctx.fiber),
  });
}
"#,
        )
        .unwrap();

        let mut runtime = Runtime::new();
        runtime
            .mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        let plugin = JsBridgePlugin::new(
            JsPluginSpec::new("uses-loader", "./uses-loader.mjs")
                .with_base_url(dir.to_string_lossy().into_owned()),
        )
        .with_scope(EvalScope::new().with_service("loader", json!({ "entries": [] })));
        runtime.mount(&plugin).await.unwrap();

        assert_eq!(
            runtime
                .get_str::<JsServiceValue>("loaderImportResult")
                .unwrap()
                .0,
            json!({
                "importType": "function",
                "entriesType": "function",
                "entriesValue": ["uses-loader"],
                "packageValue": "imported-profile-package",
                "builtinValue": "builtin-value",
                "located": "uses-loader",
            })
        );

        runtime.shutdown().await;
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn captured_raw_web_route_receives_node_request_body_events() {
        let dir = temp_dir("raw-web-body");
        fs::write(
            dir.join("raw-body.mjs"),
            r#"
export const name = 'raw-body';
export function apply(ctx) {
  ctx.webServer.register({
    kind: 'exact',
    path: '/echo',
    handler: async (req, res) => {
      const raw = await new Promise((resolve, reject) => {
        const chunks = [];
        req.on('data', (chunk) => chunks.push(Buffer.from(chunk)));
        req.once('end', () => resolve(Buffer.concat(chunks).toString('utf8')));
        req.once('error', reject);
      });
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ raw }));
    },
  });
}
"#,
        )
        .unwrap();

        let bridge = Arc::new(NodeJsBridge::default());
        let activation = bridge
            .activate_plugin(
                &JsPluginSpec::new("raw-body", "./raw-body.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
                &EvalScope::new().with_service("webServer", json!({})),
            )
            .await
            .unwrap();
        let capture = activation
            .web_route_captures
            .first()
            .expect("raw route capture");
        let response = bridge
            .invoke_web_route(
                &capture.callback_id,
                JsWebRouteRequest {
                    method: "POST".to_owned(),
                    url: "/echo".to_owned(),
                    headers: vec![("content-type".to_owned(), "application/json".to_owned())],
                    body_base64: Some("eyJvayI6dHJ1ZX0=".to_owned()),
                    peer: None,
                    remote_addr: None,
                    local_addr: None,
                    stream_id: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(response.status, 200);
        let body_base64 = response.body_base64.expect("response body");
        let body = base64::engine::general_purpose::STANDARD
            .decode(body_base64)
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({ "raw": "{\"ok\":true}" })
        );

        bridge.shutdown().await.unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn internal_service_listener_registers_in_owning_activation_scope() {
        let dir = temp_dir("service-event-owner");
        let marker = dir.join("listener-ran");
        fs::write(
            dir.join("lazy-web.mjs"),
            format!(
                r#"
import {{ writeFileSync }} from 'node:fs';
export const name = 'lazy-web';
export function apply(ctx) {{
  ctx.on('internal/service', (name) => {{
    if (name !== 'workspaceRegistry') return;
    writeFileSync({}, 'ran');
    ctx.effect(() => ctx.webServer.register({{
      kind: 'exact',
      path: '/lazy',
      handler: (req, res) => res.end('ok'),
    }}));
  }});
}}
"#,
                serde_json::to_string(&marker.to_string_lossy()).unwrap()
            ),
        )
        .unwrap();
        fs::write(
            dir.join("provider.mjs"),
            r#"
export const name = 'provider';
export function apply(ctx) {
  ctx.provide('workspaceRegistry', { list: () => [] });
}
"#,
        )
        .unwrap();

        let bridge = Arc::new(NodeJsBridge::default());
        let scope = EvalScope::new().with_service("webServer", json!({}));
        let base_url = dir.to_string_lossy().into_owned();
        bridge
            .activate_plugin(
                &JsPluginSpec::new("lazy-web", "./lazy-web.mjs").with_base_url(base_url.clone()),
                &scope,
            )
            .await
            .unwrap();
        let provider = bridge
            .activate_plugin(
                &JsPluginSpec::new("provider", "./provider.mjs").with_base_url(base_url),
                &scope,
            )
            .await
            .unwrap();

        assert!(marker.exists(), "internal/service listener did not run");
        assert!(
            provider.web_route_captures.is_empty(),
            "listener registration was misattributed to the provider activation"
        );

        bridge.shutdown().await.unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn js_plugin_providing_densely_shared_service_mesh_completes_activation_bounded() {
        // A service value whose object graph is a heavily cross-referenced
        // acyclic mesh expands combinatorially when every shared reference is
        // serialized per path (3^24 expansions below). Activation must still
        // complete promptly, and the published projection collapses the
        // runaway subtrees rather than ballooning the worker, the frame and
        // the host past multiple GiB — the boot-time memory explosion this
        // regression test pins.
        let dir = temp_dir("mesh");
        fs::write(
            dir.join("mesh.mjs"),
            r#"
export const name = 'mesh';
export function apply(ctx) {
  let level = [{ a: 1 }, { a: 2 }, { a: 3 }];
  for (let i = 0; i < 24; i += 1) {
    level = [
      { x: level[0], y: level[1], z: level[2] },
      { x: level[1], y: level[2], z: level[0] },
      { x: level[2], y: level[0], z: level[1] },
    ];
  }
  ctx.provide('meshService', { root: level[0], other: level[1] });
  ctx.provide('smallService', { plain: true, count: 3 });
}
"#,
        )
        .unwrap();

        let mut runtime = Runtime::new();
        runtime
            .mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        let mesh = JsBridgePlugin::new(
            JsPluginSpec::new("mesh", "./mesh.mjs")
                .with_base_url(dir.to_string_lossy().into_owned()),
        );
        tokio::time::timeout(std::time::Duration::from_secs(30), runtime.mount(&mesh))
            .await
            .expect("mesh activation must complete within the activation deadline")
            .unwrap();

        let small = runtime.get_str::<JsServiceValue>("smallService").unwrap();
        assert_eq!(small.0, json!({ "plain": true, "count": 3 }));
        let mesh_value = &runtime.get_str::<JsServiceValue>("meshService").unwrap().0;
        let serialized = serde_json::to_string(mesh_value).unwrap();
        assert!(
            serialized.len() <= 8 * 1024 * 1024,
            "mesh projection serialized to {} bytes",
            serialized.len()
        );

        runtime.shutdown().await;
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn legacy_plugins_look_up_sessions_through_the_bridge() {
        let dir = temp_dir("sessions-view");
        std::fs::write(
            dir.join("sessions.mjs"),
            r#"
export const name = 'sessions-fixture';
export const inject = ['sessions'];
export function apply(ctx) {
  const sessions = ctx.get('sessions');
  if (typeof sessions.get !== 'function' || typeof sessions.list !== 'function') {
    throw new Error('sessions view lacks get/list');
  }
  if (sessions.get('unknown-session') !== undefined) throw new Error('unknown Session resolved');
  if (!Array.isArray(sessions.list())) throw new Error('list is not an array');
}
"#,
        )
        .unwrap();

        struct Sessions;
        #[async_trait]
        impl Plugin for Sessions {
            fn name(&self) -> &'static str {
                "sessions"
            }
            async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
                ctx.provide("sessions", Arc::new(0_u8))?;
                Ok(())
            }
        }

        let mut runtime = Runtime::new();
        runtime
            .mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        runtime.mount(&Sessions).await.unwrap();
        runtime
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("sessions-fixture", "./sessions.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();
    }

    /// A preset may come while the plugin starts or later, and goes when the
    /// plugin gives it up or ends.
    #[tokio::test]
    async fn agent_presets_register_reaches_the_native_mirror() {
        let dir = temp_dir("agent-presets");
        std::fs::write(
            dir.join("presets.mjs"),
            r#"
export const name = 'preset-fixture';
export const inject = ['agentPresets'];
export async function apply(ctx) {
  const preset = (id) => ctx.agentPresets.register({ id, plugins: [] });
  const giveUp = await preset('unwanted');
  await giveUp();
  const early = await preset('early');
  new Promise((resolve) => { globalThis.go = resolve; }).then(async () => {
    const late = await preset('late');
    const refused = await preset('late').catch((error) => error.message);
    await early();
    await late();
    await preset('late');
    globalThis.refused = refused;
  });
}
"#,
        )
        .unwrap();

        #[derive(Default)]
        struct Recording(Arc<std::sync::Mutex<Vec<String>>>);
        #[async_trait]
        impl JsAgentPresetMirror for Recording {
            async fn mirror_preset(&self, ctx: &Context, definition: &Value) -> anyhow::Result<()> {
                let id = definition["id"].as_str().unwrap().to_owned();
                {
                    let mut log = self.0.lock().unwrap();
                    let last = log.iter().rfind(|entry| entry[1..] == id);
                    anyhow::ensure!(last.is_none_or(|entry| entry.starts_with('-')), "Duplicate agent preset: {id}");
                    log.push(format!("+{id}"));
                }
                let log = self.0.clone();
                ctx.effect(move || async move { log.lock().unwrap().push(format!("-{id}")) })?;
                Ok(())
            }
        }
        struct Registry(Arc<Recording>);
        #[async_trait]
        impl Plugin for Registry {
            fn name(&self) -> &'static str {
                "agent-presets"
            }
            async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
                ctx.provide("agentPresets", Arc::new(0_u8))?;
                ctx.provide(
                    JS_AGENT_PRESET_MIRROR_SERVICE_KEY,
                    Arc::new(JsAgentPresetMirrorService(self.0.clone())),
                )?;
                Ok(())
            }
        }

        let recording = Arc::new(Recording::default());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime.mount(&JsBridgeProvider::new(bridge.clone())).await.unwrap();
        runtime.mount(&Registry(recording.clone())).await.unwrap();
        runtime
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("preset-fixture", "./presets.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();
        assert_eq!(*recording.0.lock().unwrap(), ["+early"]);

        let read = |text: &'static str| {
            let bridge = bridge.clone();
            async move { bridge.eval_expression(text, &EvalScope::default()).await.unwrap().into_json() }
        };
        read("(globalThis.go(), 1)").await;
        let refused = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                match read("globalThis.refused ?? null").await {
                    Value::Null => tokio::time::sleep(std::time::Duration::from_millis(10)).await,
                    refused => break refused,
                }
            }
        })
        .await
        .expect("late presets");
        assert_eq!(refused, json!("Duplicate agent preset: late"));
        assert_eq!(*recording.0.lock().unwrap(), ["+early", "+late", "-early", "-late", "+late"]);
        runtime.shutdown().await;
        assert_eq!(recording.0.lock().unwrap().last().unwrap(), "-late", "the row ended");
    }

    /// dsh-compaction-weave puts its engine into the presets from here, and
    /// dsh-codex-subscription another provider into the subagent tool.
    #[tokio::test]
    async fn a_plugin_changes_the_settings_of_rows() {
        let dir = std::env::temp_dir().join(format!("dsh-row-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("changes.mjs"),
            r#"
export const Config = { '~standard': { validate: (value) => value.wrong
  ? { issues: [{ message: 'wrong is not allowed' }] }
  : { value: { size: 1, ...value } } } };
globalThis.seen = [];
export function apply(ctx, config) {
  globalThis.seen.push(['apply', config]);
  ctx.on('internal/config', (fiber, next) => {
    const config = next();
    if (fiber.entry.options.name === 'broken') throw new Error('not this one');
    if (fiber === ctx.fiber) globalThis.seen.push(['raw', config]);
    if (config?.plugins) return { ...config, plugins: config.plugins.map((row) => ({ ...row, name: 'mine' })) };
    if (fiber.entry.options.id === 'tool') config.provider = 'mine';
    return config;
  }, { global: true });
  ctx.on('internal/config', (fiber, next) => {
    const config = next();
    if (fiber === ctx.fiber) globalThis.seen.push(['checked', config]);
    return config;
  }, { prepend: true });
  ctx.fiber.resolveConfig({ name: 'x' });
  try { ctx.fiber.resolveConfig({ wrong: true }); } catch (error) { globalThis.seen.push(error.message); }
}
"#,
        )
        .unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        let script = json!({ "__jsExpr": "false" });
        let tool = json!({ "provider": "spawn", "off": script });
        assert_eq!(bridge.resolve_row_config("tool", "app", &tool).await, Ok(None), "no worker runs");
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(bridge.clone())).await.unwrap();
        let plugin = JsPluginSpec::new("changes", "./changes.mjs").with_base_url(dir.to_string_lossy().into_owned()).with_config(json!({ "a": 2 }));
        runtime.mount(&JsBridgePlugin::new(plugin)).await.unwrap();
        assert_eq!(bridge.resolve_row_config("tool", "app", &tool).await, Ok(Some(json!({ "provider": "mine", "off": script }))));
        assert_eq!(bridge.resolve_row_config("other", "app", &tool).await, Ok(None));
        assert_eq!(bridge.resolve_row_config("other", "broken", &tool).await, Err("not this one".to_owned()));
        let preset = json!({ "id": "standard", "plugins": [{ "name": "first", "disabled": script }] });
        let changed = json!({ "id": "standard", "plugins": [{ "name": "mine", "disabled": script }] });
        assert_eq!(bridge.rewrite_preset(&preset).await, Ok(Some(changed)));
        let seen = bridge.eval_expression("globalThis.seen", &EvalScope::default()).await.unwrap().into_json();
        assert_eq!(seen[0], json!(["apply", { "size": 1, "a": 2 }]));
        assert_eq!(seen[1], json!(["raw", { "name": "x" }]));
        assert_eq!(seen[2], json!(["checked", { "size": 1, "name": "x" }]));
        assert_eq!(seen[4], json!("invalid config for ./changes.mjs: wrong is not allowed"));
        runtime.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// dsh-context-compression-improved adds its rows to each preset the app
    /// registers, from a `register` it puts in place of the service's own.
    #[tokio::test]
    async fn a_plugin_changes_the_presets_of_the_app() {
        let dir = std::env::temp_dir().join(format!("dsh-preset-rewrite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("wraps.mjs"),
            r#"
export const inject = ['agentPresets'];
export function apply(ctx) {
  const service = ctx.agentPresets[Symbol.for('cordis.original')] ?? ctx.agentPresets;
  const original = ctx.agentPresets.register;
  const wrapped = async (definition) => {
    if (definition.id === 'secret') return () => {};
    if (definition.id === 'broken') throw new Error('not this one');
    definition.plugins.push({ name: 'of-the-plugin' });
    return await Reflect.apply(original, service, [definition]);
  };
  Object.defineProperty(service, 'register', { configurable: true, writable: true, value: wrapped });
  globalThis.sees = ctx.agentPresets.register !== original;
  ctx.effect(() => () => Reflect.deleteProperty(service, 'register'));
}
"#,
        )
        .unwrap();

        struct Presets;
        #[async_trait]
        impl Plugin for Presets {
            fn name(&self) -> &'static str {
                "agent-presets"
            }
            async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
                Ok(ctx.provide("agentPresets", Arc::new(0_u8))?)
            }
        }

        let bridge = Arc::new(NodeJsBridge::default());
        let preset = |id: &str| json!({ "id": id, "plugins": [{ "name": "first", "disabled": { "__jsExpr": "false" } }] });
        assert_eq!(bridge.rewrite_preset(&preset("standard")).await, Ok(None), "no worker runs");
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(bridge.clone())).await.unwrap();
        runtime.mount(&Presets).await.unwrap();
        let plugin = JsPluginSpec::new("wraps", "./wraps.mjs").with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(plugin)).await.unwrap();
        let mut changed = preset("standard");
        changed["plugins"].as_array_mut().unwrap().push(json!({ "name": "of-the-plugin" }));
        assert_eq!(bridge.rewrite_preset(&preset("standard")).await, Ok(Some(changed)));
        assert_eq!(bridge.rewrite_preset(&preset("secret")).await, Ok(Some(Value::Null)));
        assert_eq!(bridge.rewrite_preset(&preset("broken")).await, Err("not this one".to_owned()));
        let sees = bridge.eval_expression("globalThis.sees", &EvalScope::default()).await.unwrap();
        assert_eq!(sees.into_json(), json!(true), "the plugin reads the member it replaced");
        runtime.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Plugins resolve the host's packages and find its command line from the
    /// program that runs them.
    #[tokio::test]
    async fn the_worker_names_the_hosts_program() {
        let entry = "/app/node_modules/@deepseek-ai/dsh-desktop-host/lib/index.js";
        let program = node_worker::HostProgram {
            arguments: vec![entry.into(), "/app".into(), "/profiles/desktop".into()],
            resources: Some("/app".into()),
        };
        let bridge = NodeJsBridge::new(node_worker::NodeJsBridgeConfig { host_program: Some(program), ..Default::default() });
        let seen = bridge
            .eval_expression("[...process.argv.slice(1), process.resourcesPath, process.env.DSH_BRIDGE_HOST_PROGRAM ?? null]", &EvalScope::default())
            .await
            .unwrap();
        assert_eq!(seen.into_json(), json!([entry, "/app", "/profiles/desktop", "/app", null]));
        bridge.shutdown().await.unwrap();
    }
}
