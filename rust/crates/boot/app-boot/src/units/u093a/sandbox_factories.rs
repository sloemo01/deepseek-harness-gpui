//! Native composition of the shell sandbox policy chain.
//!
//! The plugins in this module mirror the base-bundle rows `subprocess`,
//! `sandbox`, `sandboxPolicy`, `shellEnv`, `bash-sandbox`, and `pwsh-sandbox`.
//! Service lifetime is activation-owned: every registration is installed with a
//! Cordis effect and no singleton or global executor state is retained.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::jobs_factories::JobsService;
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_core_agent::Agent;
use dsh_core_agent::live::UserMessage;
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_session::units::u023a::SessionEventInput;
use dsh_core_system_prompt::units::u042a::render::{
    SANDBOX_POLICY_CONTEXT_ORDER, TOOL_BASH_ORDER, TOOL_PWSH_ORDER,
};
use dsh_core_system_prompt::units::u042a::{
    ContributionText, PromptContext, PromptSection, SystemPrompt,
};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022a::json_schema::validate_json_schema_value;
use dsh_core_tools::units::u022b::{
    BoxFuture, ContentBlock, HarnessError, ToolDefinition, ToolOutputDefinition, ToolRunContext,
    tool_args_error,
};
use dsh_interaction_user_approval::units::u009c::{
    ApprovalAgent, ApprovalRequest as UserApprovalRequest, ApprovalService as UserApprovalService,
    ApprovalSession, ApprovalSessionEvent, DisplayReason,
};
use dsh_jobs_jobs_local::units::u039c::{
    JobChannel, JobHooks, JobId as LocalJobId, JobOutcome, JobOutcomeStatus, JobOutputSource,
    JobSourceRead, JobSpec as LocalJobSpec, JobStatus as LocalJobStatus, JobToolCall,
    JobView as LocalJobView, SessionId as JobSessionId,
};
use dsh_prelude::serde::Deserialize;
use dsh_prelude::serde_json::{self, Map, Value, json};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
};
use dsh_sandbox_sandbox::units::u110b::{
    AbortController, AbortReason, EscalationApproval, EscalationApprovalRequest,
    EscalationApprover, EscalationOutcome, EscalationRequest, Policy, SandboxMode,
    approve_escalation, sandbox_denial_marker, validate_escalation_args,
};
use dsh_sandbox_sandbox_local::units::u110b::{
    Config as LocalSandboxConfig, LocalSandboxError, LocalSandboxPolicy, LocalSandboxProvider,
};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::ProjectionDefinition;
use dsh_shell_bash_sandbox::units::u112b::{
    AsyncBashSandboxProvider, BashExecRequest, BashExecSpec, BashRunResult, BashSandboxError,
    ConfinedCommand as BashConfinedCommand, RunnerFailureRule as BashRunnerFailureRule,
    SandboxBashExecutor, SandboxExecutionPolicy as BashExecutionPolicy, SandboxedBashExecution,
};
use dsh_shell_pwsh_sandbox::units::u109b::{
    AsyncSandboxProvider as AsyncPwshSandboxProvider, PwshConfinedArgv,
    RunnerFailureRule as PwshRunnerFailureRule, SandboxExecutionPolicy as PwshExecutionPolicy,
    SandboxPwshExecutor,
};
use dsh_shell_shell::{ExpiryPolicy, ShellConfig, ShellRequest};
use dsh_shell_shell_env::units::u114a::{self as shell_env, ShellEnvironment};
use dsh_subprocess_subprocess::{CancellationToken, OutputStream};
use dsh_subprocess_subprocess_local::LocalExecutionProvider;
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};

const SANDBOX_MODE_PROJECTION_KEY: &str = "sandboxMode";

fn is_execution_world_path(path: &Path) -> bool {
    path.is_absolute() && !path.as_os_str().as_encoded_bytes().contains(&0)
}

fn positive_duration(milliseconds: f64, name: &str) -> Result<Duration> {
    if !milliseconds.is_finite() || milliseconds <= 0.0 {
        return Err(anyhow!(
            "bash-local: {name} must be a positive finite number"
        ));
    }
    Ok(Duration::from_secs_f64(milliseconds / 1000.0))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShellRowConfig {
    cwd: Option<String>,
    timeout_ms: Option<f64>,
    max_timeout_ms: Option<f64>,
    max_output_bytes: Option<usize>,
    grace_ms: Option<f64>,
}

fn shell_config(program: &str, value: Value) -> Result<ShellConfig> {
    let row: ShellRowConfig = if value.is_null() {
        ShellRowConfig::default()
    } else {
        serde_json::from_value(value)?
    };
    let timeout = positive_duration(row.timeout_ms.unwrap_or(120_000.0), "timeoutMs")?;
    let max_timeout = positive_duration(row.max_timeout_ms.unwrap_or(600_000.0), "maxTimeoutMs")?;
    let output_limit = row.max_output_bytes.unwrap_or(64_000);
    if output_limit == 0 {
        return Err(anyhow!(
            "bash-local: maxOutputBytes must be a positive finite number"
        ));
    }
    let grace = positive_duration(row.grace_ms.unwrap_or(3_000.0), "graceMs")?;
    let cwd = row
        .cwd
        .map(PathBuf::from)
        .unwrap_or(std::env::current_dir()?);
    let mut env = dsh_subprocess_subprocess::units::u111c::scrubbed_parent_env()
        .into_iter()
        .collect::<BTreeMap<_, _>>();
    env.insert(OsString::from("NO_COLOR"), OsString::from("1"));
    if program == "bash" {
        env.insert(OsString::from("TERM"), OsString::from("dumb"));
    }
    env.insert(OsString::from("PAGER"), OsString::from("cat"));
    env.insert(OsString::from("GIT_PAGER"), OsString::from("cat"));
    Ok(ShellConfig {
        program: OsString::from(program),
        cwd,
        timeout,
        max_timeout,
        output_limit,
        drain_grace: grace,
        env,
    })
}

fn mode_from_value(value: Option<&Value>) -> Result<SandboxMode> {
    match value.and_then(Value::as_str) {
        None | Some("read-only") => Ok(SandboxMode::ReadOnly),
        Some("workspace-write") => Ok(SandboxMode::WorkspaceWrite),
        Some("danger-full-access") => Ok(SandboxMode::DangerFullAccess),
        Some(other) => Err(anyhow!("sandbox-policy: unknown mode {other:?}")),
    }
}

/// Fully resolved per-call policy shared by the enforcing shell backends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedSandboxPolicy {
    pub mode: SandboxMode,
    pub workspace_root: PathBuf,
    pub additional_writable_roots: Vec<PathBuf>,
    pub session_id: Option<String>,
}

impl ComposedSandboxPolicy {
    fn bash(&self) -> BashExecutionPolicy {
        BashExecutionPolicy {
            mode: self.mode,
            workspace_root: self.workspace_root.clone(),
            additional_writable_roots: self.additional_writable_roots.clone(),
            session_id: self.session_id.clone(),
        }
    }

    fn pwsh(&self) -> PwshExecutionPolicy {
        PwshExecutionPolicy {
            mode: self.mode,
            workspace_root: self.workspace_root.clone(),
            additional_writable_roots: self.additional_writable_roots.clone(),
            session_id: self.session_id.clone(),
        }
    }

    fn legacy(&self) -> Policy {
        Policy {
            mode: self.mode,
            workspace_root: self.workspace_root.clone(),
            additional_writable_roots: self.additional_writable_roots.clone(),
        }
    }
}

#[derive(Default)]
struct WritableRootState {
    next: AtomicU64,
    by_session: Mutex<HashMap<String, BTreeMap<u64, PathBuf>>>,
}

/// RAII registration of one session-scoped additional writable root.
///
/// Dropping the registration removes exactly this grant. Existing operations
/// keep the policy snapshot they were launched with, matching the oracle.
pub struct WritableRootRegistration {
    state: Arc<WritableRootState>,
    session_id: String,
    id: u64,
    active: bool,
}

impl Drop for WritableRootRegistration {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        let mut sessions = self
            .state
            .by_session
            .lock()
            .expect("sandbox writable roots poisoned");
        if let Some(entries) = sessions.get_mut(&self.session_id) {
            entries.remove(&self.id);
            if entries.is_empty() {
                sessions.remove(&self.session_id);
            }
        }
    }
}

/// The `sandboxPolicy` service: deployment defaults plus per-session resolution.
pub struct SandboxPolicyService {
    default_mode: SandboxMode,
    workspace_root: PathBuf,
    additional_writable_roots: Vec<PathBuf>,
    projections: Arc<SessionProjectionRuntime>,
    writable_roots: Arc<WritableRootState>,
}

impl SandboxPolicyService {
    fn new(
        default_mode: SandboxMode,
        workspace_root: PathBuf,
        additional_writable_roots: Vec<PathBuf>,
        projections: Arc<SessionProjectionRuntime>,
    ) -> Result<Self> {
        if !is_execution_world_path(&workspace_root) {
            return Err(anyhow!(
                "sandbox-policy: workspace root must be an absolute execution-world path without NUL bytes"
            ));
        }
        for root in &additional_writable_roots {
            if !is_execution_world_path(root) {
                return Err(anyhow!(
                    "sandbox-policy: writable directories must be absolute execution-world paths without NUL bytes"
                ));
            }
        }
        Ok(Self {
            default_mode,
            workspace_root,
            additional_writable_roots,
            projections,
            writable_roots: Arc::default(),
        })
    }

    pub fn default_mode(&self) -> SandboxMode {
        self.default_mode
    }

    /// Register one runtime-only writable root grant for future calls of one session.
    pub fn register_writable_root(
        &self,
        session: &LiveSession,
        directory: PathBuf,
    ) -> Result<WritableRootRegistration, String> {
        if !is_execution_world_path(&directory) {
            return Err(
                "sandbox-policy: writable directories must be absolute execution-world paths without NUL bytes"
                    .into(),
            );
        }
        let session_id = session.id().to_string();
        let id = self.writable_roots.next.fetch_add(1, Ordering::SeqCst) + 1;
        self.writable_roots
            .by_session
            .lock()
            .expect("sandbox writable roots poisoned")
            .entry(session_id.clone())
            .or_default()
            .insert(id, directory);
        Ok(WritableRootRegistration {
            state: self.writable_roots.clone(),
            session_id,
            id,
            active: true,
        })
    }

    fn projected_mode(&self, session: &LiveSession) -> Option<SandboxMode> {
        if self.projections.facade_of(&session.id()).is_none() {
            self.projections.attach_retained(session);
        }
        let facade = self.projections.facade_of(&session.id())?;
        let state = self
            .projections
            .registry()
            .state_of(SANDBOX_MODE_PROJECTION_KEY, facade.as_ref())?;
        SandboxMode::from_str(state.as_str()?).ok()
    }

    /// Resolve the complete policy for one operation boundary.
    ///
    /// An approved explicit mode outranks the session projection, which outranks
    /// the deployment default. Additional roots are snapshotted into the result.
    pub fn resolve(
        &self,
        agent: Option<&Arc<Agent>>,
        approved_mode: Option<SandboxMode>,
    ) -> Result<ComposedSandboxPolicy, String> {
        let session = agent.map(|agent| agent.session());
        let mut roots = self.additional_writable_roots.clone();
        if let Some(session) = &session {
            if let Some(entries) = self
                .writable_roots
                .by_session
                .lock()
                .expect("sandbox writable roots poisoned")
                .get(&session.id().to_string())
            {
                roots.extend(entries.values().cloned());
            }
        }
        let mut unique_roots = Vec::with_capacity(roots.len());
        for root in roots {
            if !unique_roots.contains(&root) {
                unique_roots.push(root);
            }
        }
        let roots = unique_roots;
        let workspace_root = if let Some(session) = &session {
            match session.header().cwd.as_deref() {
                Some(cwd) => {
                    let path = PathBuf::from(cwd);
                    if !is_execution_world_path(&path) {
                        return Err(format!(
                            "sandbox workspace root: the Session working directory must be an absolute execution-world path without NUL bytes: {cwd}"
                        ));
                    }
                    path
                }
                None => self.workspace_root.clone(),
            }
        } else {
            self.workspace_root.clone()
        };
        let session_mode = session
            .as_ref()
            .and_then(|session| self.projected_mode(session));
        Ok(ComposedSandboxPolicy {
            mode: approved_mode.or(session_mode).unwrap_or(self.default_mode),
            workspace_root,
            additional_writable_roots: roots,
            session_id: session.map(|session| session.id().to_string()),
        })
    }
}

fn sandbox_mode_projection_definition() -> ProjectionDefinition {
    ProjectionDefinition {
        key: SANDBOX_MODE_PROJECTION_KEY.into(),
        init: Box::new(|_, _| Value::Null),
        apply: Box::new(|state, event| {
            if event.kind != "sandbox/mode" {
                return state.clone();
            }
            match event.data.get("mode").and_then(Value::as_str) {
                Some("read-only" | "workspace-write" | "danger-full-access") => {
                    event.data.get("mode").cloned().unwrap_or(Value::Null)
                }
                _ => state.clone(),
            }
        }),
        wire: None,
        state_version: 1,
    }
}

fn render_policy_context(policy: &ComposedSandboxPolicy) -> String {
    match policy.mode {
        SandboxMode::ReadOnly => "Current DSH file policy: read-only. Any available operation enforced by the DSH file sandbox cannot modify files in the standing mode. Do not refuse a required modification from this policy alone: try an available tool normally and follow any denial and escalation guidance it returns.".into(),
        SandboxMode::WorkspaceWrite => {
            let extra = if policy.additional_writable_roots.is_empty() {
                String::new()
            } else {
                let rendered = policy
                    .additional_writable_roots
                    .iter()
                    .map(|root| root.to_string_lossy())
                    .collect::<Vec<_>>();
                format!(
                    " Additional writable directories: {}. On Windows, these additional grants apply to file tools only, not sandboxed processes.",
                    serde_json::to_string(&rendered).unwrap_or_else(|_| "[]".into())
                )
            };
            format!(
                "Current DSH file policy: workspace-write. Any available operation enforced by the DSH file sandbox may modify files under the session workspace: {}.{extra} Some platform temporary areas may also be writable.",
                serde_json::to_string(&policy.workspace_root.to_string_lossy()).unwrap_or_else(|_| "\"\"".into())
            )
        }
        SandboxMode::DangerFullAccess => "Current DSH file policy: danger-full-access. The DSH file sandbox does not restrict file modifications by available operations.".into(),
    }
}

struct SubprocessLocalPlugin;

#[async_trait]
impl Plugin for SubprocessLocalPlugin {
    fn name(&self) -> &'static str {
        "subprocess-local"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("subprocess", Arc::new(LocalExecutionProvider))?;
        Ok(())
    }
}

struct SubprocessLocalFactory;

impl NativeFactory for SubprocessLocalFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(SubprocessLocalPlugin))
    }
}

struct SandboxLocalPlugin {
    provider: Arc<LocalSandboxProvider>,
}

#[async_trait]
impl Plugin for SandboxLocalPlugin {
    fn name(&self) -> &'static str {
        "sandbox-local"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("sandbox", self.provider.clone())?;
        let provider = self.provider.clone();
        ctx.effect(move || async move {
            provider.revoke_acl_grants();
        })?;
        Ok(())
    }
}

struct SandboxLocalFactory;

impl NativeFactory for SandboxLocalFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let runner_command = config
            .get("runnerCommand")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(OsString::from)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let runner_failure_signatures = config
            .get("runnerFailureSignatures")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let probe_timeout_ms = config
            .get("probeTimeoutMs")
            .and_then(Value::as_f64)
            .unwrap_or(5_000.0);
        let provider = LocalSandboxProvider::new(LocalSandboxConfig {
            runner_command,
            runner_failure_signatures,
            probe_timeout_ms,
        })
        .map_err(dsh_prelude::anyhow::Error::msg)?;
        Ok(Arc::new(SandboxLocalPlugin {
            provider: Arc::new(provider),
        }))
    }
}

struct SandboxPolicyPlugin {
    default_mode: SandboxMode,
    workspace_root: PathBuf,
    additional_writable_roots: Vec<PathBuf>,
}

#[async_trait]
impl Plugin for SandboxPolicyPlugin {
    fn name(&self) -> &'static str {
        "sandbox-policy"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let projections = ctx
            .get::<SessionProjectionRuntime>("sessionProjectionRuntime")
            .ok_or_else(|| {
                anyhow!("sandbox-policy: missing required service sessionProjections")
            })?;
        projections
            .register(sandbox_mode_projection_definition())
            .map_err(dsh_prelude::anyhow::Error::msg)?;
        let projection_registry = projections.registry().clone();
        ctx.effect(move || async move {
            projection_registry.release(SANDBOX_MODE_PROJECTION_KEY);
        })?;
        let service = Arc::new(SandboxPolicyService::new(
            self.default_mode,
            self.workspace_root.clone(),
            self.additional_writable_roots.clone(),
            projections,
        )?);
        ctx.provide("sandboxPolicy", service.clone())?;
        let system_prompt = ctx
            .get::<SystemPrompt>("systemPrompt")
            .ok_or_else(|| anyhow!("sandbox-policy: missing required service systemPrompt"))?;
        system_prompt
            .context(
                ctx,
                None,
                PromptContext {
                    name: "sandbox:policy".into(),
                    order: SANDBOX_POLICY_CONTEXT_ORDER,
                    text: ContributionText::Dynamic(Arc::new(move |_context| {
                        // Oracle behavior for an agentless assembly is empty text. The Rust
                        // assembly context does not yet expose the agent object, so this
                        // contribution deliberately does not invent a deployment fallback;
                        // wiring that object is owned by the system-prompt integration seam.
                        Ok(String::new())
                    })),
                    interpolate: Some(false),
                    required: None,
                },
            )
            .map_err(|error| anyhow!(error.to_string()))?;
        Ok(())
    }
}

struct SandboxPolicyFactory([String; 2]);

impl NativeFactory for SandboxPolicyFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let mode = mode_from_value(config.get("mode"))?;
        let workspace_root = config
            .get("workspaceRoot")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .unwrap_or(std::env::current_dir()?);
        let mut additional = Vec::new();
        if let Some(values) = config
            .get("additionalWritableRoots")
            .and_then(Value::as_array)
        {
            for value in values {
                let Some(root) = value.as_str() else {
                    return Err(anyhow!(
                        "sandbox-policy: additionalWritableRoots entries must be strings"
                    ));
                };
                additional.push(PathBuf::from(root));
            }
        }
        Ok(Arc::new(SandboxPolicyPlugin {
            default_mode: mode,
            workspace_root,
            additional_writable_roots: additional,
        }))
    }
}

struct ShellEnvPlugin {
    service: Arc<ShellEnvironment>,
}

#[async_trait]
impl Plugin for ShellEnvPlugin {
    fn name(&self) -> &'static str {
        "shell-env"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("shellEnv", self.service.clone())?;
        Ok(())
    }
}

struct ShellEnvFactory;

impl NativeFactory for ShellEnvFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let row: shell_env::Config = if config.is_null() {
            shell_env::Config::default()
        } else {
            serde_json::from_value(config)?
        };
        Ok(Arc::new(ShellEnvPlugin {
            service: Arc::new(shell_env::apply(row)),
        }))
    }
}

fn local_policy(policy: &ComposedSandboxPolicy) -> LocalSandboxPolicy {
    LocalSandboxPolicy {
        mode: policy.mode,
        workspace_root: policy.workspace_root.clone(),
        additional_writable_roots: policy.additional_writable_roots.clone(),
        session_id: policy.session_id.clone(),
    }
}

fn local_error_to_core(
    error: LocalSandboxError,
) -> dsh_sandbox_sandbox::units::u110b::SandboxError {
    use dsh_sandbox_sandbox::units::u110b::SandboxError;
    match error {
        LocalSandboxError::Unavailable { mode } => SandboxError::Unavailable {
            mode: mode.as_str(),
        },
        LocalSandboxError::Sandbox(error) => error,
        other => SandboxError::Preparation(other.to_string()),
    }
}

struct BashLocalSandboxAdapter {
    provider: Arc<LocalSandboxProvider>,
}

#[async_trait]
impl AsyncBashSandboxProvider for BashLocalSandboxAdapter {
    async fn confine(
        &self,
        argv: Vec<OsString>,
        policy: &BashExecutionPolicy,
        cancellation: &CancellationToken,
    ) -> std::result::Result<BashConfinedCommand, BashSandboxError> {
        if cancellation.cancelled_at().is_some() {
            return Err(BashSandboxError::Cancelled);
        }
        let composed = ComposedSandboxPolicy {
            mode: policy.mode,
            workspace_root: policy.workspace_root.clone(),
            additional_writable_roots: policy.additional_writable_roots.clone(),
            session_id: policy.session_id.clone(),
        };
        let cancellation = cancellation.clone();
        let aborted = move || {
            cancellation
                .cancelled_at()
                .map(|_| "operation cancelled".to_owned())
        };
        let confined = self
            .provider
            .confine_detailed(&argv, &local_policy(&composed), Some(&aborted))
            .map_err(|error| BashSandboxError::Confine(local_error_to_core(error)))?;
        Ok(BashConfinedCommand {
            argv: confined.argv,
            enforcement: confined.enforcement,
            denial_signatures: confined.denial_signatures,
            runner_failure_rules: confined
                .runner_failure_rules
                .into_iter()
                .map(|rule| BashRunnerFailureRule {
                    allowed_exit_codes: rule.allowed_exit_codes,
                    fatal_signatures: rule.fatal_signatures,
                    informational_lines: rule.informational_lines,
                })
                .collect(),
        })
    }
}

struct PwshLocalSandboxAdapter {
    provider: Arc<LocalSandboxProvider>,
}

#[async_trait]
impl AsyncPwshSandboxProvider for PwshLocalSandboxAdapter {
    async fn confine(
        &self,
        argv: Vec<OsString>,
        policy: &PwshExecutionPolicy,
        cancellation: CancellationToken,
    ) -> std::result::Result<PwshConfinedArgv, dsh_sandbox_sandbox::units::u110b::SandboxError>
    {
        if cancellation.cancelled_at().is_some() {
            return Err(
                dsh_sandbox_sandbox::units::u110b::SandboxError::Preparation(
                    "operation cancelled".into(),
                ),
            );
        }
        let composed = ComposedSandboxPolicy {
            mode: policy.mode,
            workspace_root: policy.workspace_root.clone(),
            additional_writable_roots: policy.additional_writable_roots.clone(),
            session_id: policy.session_id.clone(),
        };
        let aborted = move || {
            cancellation
                .cancelled_at()
                .map(|_| "operation cancelled".to_owned())
        };
        let confined = self
            .provider
            .confine_detailed(&argv, &local_policy(&composed), Some(&aborted))
            .map_err(local_error_to_core)?;
        Ok(PwshConfinedArgv {
            argv: confined.argv,
            enforcement: confined.enforcement,
            denial_signatures: confined.denial_signatures,
            runner_failure_rules: confined
                .runner_failure_rules
                .into_iter()
                .map(|rule| PwshRunnerFailureRule {
                    allowed_exit_codes: rule.allowed_exit_codes,
                    fatal_signatures: rule.fatal_signatures,
                    informational_lines: rule.informational_lines,
                })
                .collect(),
        })
    }
}

/// Platform-selected shell capability service behind the oracle `shell` key.
pub enum ComposedShell {
    Bash(Arc<SandboxBashExecutor>),
    Pwsh(Arc<SandboxPwshExecutor>),
}

impl ComposedShell {
    pub fn default_mode(&self) -> SandboxMode {
        match self {
            Self::Bash(executor) => executor.sandbox_mode(),
            Self::Pwsh(executor) => executor.sandbox_mode(),
        }
    }
}

struct BashSandboxFactory([String; 3]);

impl NativeFactory for BashSandboxFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config = shell_config("bash", config)?;
        Ok(Arc::new(BashSandboxFactoryPlugin { config }))
    }
}

// Factories are synchronous while service dependencies are only available in
// `apply`; the plugin therefore assembles its executor exactly once at mount.
struct BashSandboxFactoryPlugin {
    config: ShellConfig,
}

#[async_trait]
impl Plugin for BashSandboxFactoryPlugin {
    fn name(&self) -> &'static str {
        "bash-sandbox"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let config = &self.config;
        let subprocess = ctx
            .get::<LocalExecutionProvider>("subprocess")
            .ok_or_else(|| anyhow!("bash-sandbox: missing required service subprocess"))?;
        let sandbox = ctx
            .get::<LocalSandboxProvider>("sandbox")
            .ok_or_else(|| anyhow!("bash-sandbox: missing required service sandbox"))?;
        let policy_service = ctx
            .get::<SandboxPolicyService>("sandboxPolicy")
            .ok_or_else(|| anyhow!("bash-sandbox: missing required service sandboxPolicy"))?;
        let default_policy = policy_service
            .resolve(None, None)
            .map_err(dsh_prelude::anyhow::Error::msg)?
            .bash();
        let executor = SandboxBashExecutor::with_async_provider(
            config.clone(),
            default_policy,
            Arc::new(BashLocalSandboxAdapter { provider: sandbox }),
            subprocess,
        );
        ctx.provide("shell", Arc::new(ComposedShell::Bash(Arc::new(executor))))?;
        Ok(())
    }
}

struct PwshSandboxFactory([String; 3]);

impl NativeFactory for PwshSandboxFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config = shell_config("pwsh", config)?;
        Ok(Arc::new(PwshSandboxFactoryPlugin { config }))
    }
}

struct PwshSandboxFactoryPlugin {
    config: ShellConfig,
}

#[async_trait]
impl Plugin for PwshSandboxFactoryPlugin {
    fn name(&self) -> &'static str {
        "pwsh-sandbox"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let subprocess = ctx
            .get::<LocalExecutionProvider>("subprocess")
            .ok_or_else(|| anyhow!("pwsh-sandbox: missing required service subprocess"))?;
        let sandbox = ctx
            .get::<LocalSandboxProvider>("sandbox")
            .ok_or_else(|| anyhow!("pwsh-sandbox: missing required service sandbox"))?;
        let policy_service = ctx
            .get::<SandboxPolicyService>("sandboxPolicy")
            .ok_or_else(|| anyhow!("pwsh-sandbox: missing required service sandboxPolicy"))?;
        let default_policy = policy_service
            .resolve(None, None)
            .map_err(dsh_prelude::anyhow::Error::msg)?
            .legacy();
        let executor = SandboxPwshExecutor::with_async_sandbox(
            self.config.clone(),
            default_policy,
            Arc::new(PwshLocalSandboxAdapter { provider: sandbox }),
            subprocess,
        );
        ctx.provide("shell", Arc::new(ComposedShell::Pwsh(Arc::new(executor))))?;
        Ok(())
    }
}

pub fn register_sandbox_factories(registry: &mut Registry) {
    registry.register_default(
        "@deepseek-ai/dsh-subprocess-local",
        Arc::new(SubprocessLocalFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-sandbox-local",
        Arc::new(SandboxLocalFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-sandbox-policy",
        Arc::new(SandboxPolicyFactory([
            "sessionProjections".into(),
            "systemPrompt".into(),
        ])),
    );
    registry.register_default("@deepseek-ai/dsh-shell-env", Arc::new(ShellEnvFactory));
    registry.register_default(
        "@deepseek-ai/dsh-bash-sandbox",
        Arc::new(BashSandboxFactory([
            "subprocess".into(),
            "sandbox".into(),
            "sandboxPolicy".into(),
        ])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-pwsh-sandbox",
        Arc::new(PwshSandboxFactory([
            "subprocess".into(),
            "sandbox".into(),
            "sandboxPolicy".into(),
        ])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-tool-bash",
        Arc::new(ShellToolFactory {
            kind: ShellToolKind::Bash,
            required: [
                "tools".into(),
                "shell".into(),
                "systemPrompt".into(),
                "shellEnv".into(),
                "sandboxPolicy".into(),
            ],
        }),
    );
    registry.register_default(
        "@deepseek-ai/dsh-tool-pwsh",
        Arc::new(ShellToolFactory {
            kind: ShellToolKind::Pwsh,
            required: [
                "tools".into(),
                "shell".into(),
                "systemPrompt".into(),
                "shellEnv".into(),
                "sandboxPolicy".into(),
            ],
        }),
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShellToolKind {
    Bash,
    Pwsh,
}

impl ShellToolKind {
    fn tool_name(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Pwsh => "pwsh",
        }
    }

    fn subject(self) -> &'static str {
        match self {
            Self::Bash => "command",
            Self::Pwsh => "command",
        }
    }
}

fn shell_tool_description(kind: ShellToolKind) -> String {
    let shell = match kind {
        ShellToolKind::Bash => "bash",
        ShellToolKind::Pwsh => "pwsh",
    };
    format!(
        "Execute a {shell} command (`{shell} -c`) and return its stdout/stderr. Each call runs in a fresh shell; pass `workdir` instead of using `cd`. Managed `$DSH_*` variables expose current harness environment facts. Long output is truncated to its tail; the full output is saved to a file whose path is reported when available. Provide `description` before `command` in the arguments. Before any delete or move, verify that the resolved absolute target path is the intended one; never run it against a computed path you have not checked. An unset variable expands to an empty string, so guard variables in such paths with `${{VAR:?}}`. Commands may run under a file sandbox; a blocked file operation is reported as `[sandbox: file access denied under <mode> mode]`, a policy denial: do not retry another way."
    )
}

fn shell_parameters(kind: ShellToolKind) -> Map<String, Value> {
    let command_name = kind.tool_name();
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["description", "command"],
        "properties": {
            "description": {
                "type": "string",
                "description": "Clear, concise description of what this command does in active voice, 5-10 words (shown in the UI). Examples: \"ls\" → \"List files in current directory\"; \"git status\" → \"Show working tree status\"; \"npm install\" → \"Install package dependencies\"."
            },
            "command": {
                "type": "string",
                "description": format!("The {command_name} command to execute.")
            },
            "timeoutMs": {
                "type": "number",
                "description": "Timeout in milliseconds. The executor applies its configured default and cap, and kills the command on expiry."
            },
            "workdir": {
                "type": "string",
                "description": "Working directory for this command. Defaults to the session workspace; a relative path is resolved against it."
            },
            "run_in_background": {
                "type": "boolean",
                "description": "Run this command as a background job and return immediately. Use the job tools to read output, wait, or kill it."
            },
            "sandbox_permissions": {
                "type": "string",
                "enum": ["workspace-write", "danger-full-access"],
                "description": dsh_sandbox_sandbox::units::u110b::sandbox_permissions_description(kind.subject())
            },
            "justification": {
                "type": "string",
                "description": "Required with sandbox_permissions: one sentence for the user explaining why this exact command needs the wider access. Use the language of the user’s current request."
            }
        }
    })
    .as_object()
    .expect("shell parameters object")
    .clone()
}

fn stream_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["text", "truncated"],
        "properties": {
            "text": { "type": "string" },
            "truncated": { "type": "boolean" },
            "spillPath": { "type": "string" }
        }
    })
}

fn shell_output_schema() -> Value {
    let foreground = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["kind", "cwd", "exitCode", "signal", "timedOut", "aborted", "timeoutMs", "stdout", "stderr"],
        "properties": {
            "kind": { "type": "string", "const": "foreground" },
            "cwd": { "type": "string" },
            "exitCode": { "oneOf": [{ "type": "number" }, { "type": "null" }] },
            "signal": { "oneOf": [{ "type": "string" }, { "type": "null" }] },
            "timedOut": { "type": "boolean" },
            "aborted": { "type": "boolean" },
            "stopped": { "type": "string" },
            "timeoutMs": { "type": "number" },
            "stdout": stream_schema(),
            "stderr": stream_schema(),
            "sandbox": {
                "type": "object",
                "additionalProperties": false,
                "required": ["mode", "denied"],
                "properties": {
                    "mode": { "type": "string" },
                    "denied": { "type": "boolean" },
                    "enforcement": { "type": "string" },
                    "runnerFailed": { "type": "boolean" }
                }
            }
        }
    });
    json!({
        "oneOf": [
            foreground,
            {
                "type": "object",
                "additionalProperties": false,
                "required": ["kind", "jobId", "cwd"],
                "properties": {
                    "kind": { "type": "string", "const": "background" },
                    "jobId": { "type": "string" },
                    "cwd": { "type": "string" }
                }
            },
            {
                "type": "object",
                "additionalProperties": false,
                "required": ["kind", "cwd", "jobId", "timeoutMs", "output"],
                "properties": {
                    "kind": { "type": "string", "const": "promoted" },
                    "cwd": { "type": "string" },
                    "jobId": { "type": "string" },
                    "timeoutMs": { "type": "number" },
                    "output": { "type": "string" }
                }
            }
        ]
    })
}

fn schema_violation_error(schema: &Value, args: &Value) -> Result<(), HarnessError> {
    let violations = validate_json_schema_value(schema, args, "");
    if violations.is_empty() {
        Ok(())
    } else {
        Err(tool_args_error(&violations))
    }
}

fn shell_arg_error(message: impl Into<String>) -> HarnessError {
    tool_args_error(&[message.into()])
}

fn signal_name(signal: i32) -> String {
    match signal {
        1 => "SIGHUP".into(),
        2 => "SIGINT".into(),
        3 => "SIGQUIT".into(),
        6 => "SIGABRT".into(),
        9 => "SIGKILL".into(),
        13 => "SIGPIPE".into(),
        15 => "SIGTERM".into(),
        other => other.to_string(),
    }
}

#[derive(Debug)]
struct NormalizedShellResult {
    cwd: PathBuf,
    exit_code: Option<i32>,
    signal: Option<String>,
    timed_out: bool,
    aborted: bool,
    timeout_ms: u64,
    stdout_text: String,
    stdout_truncated: bool,
    stdout_spill: Option<PathBuf>,
    stderr_text: String,
    stderr_truncated: bool,
    stderr_spill: Option<PathBuf>,
    sandbox_mode: Option<SandboxMode>,
    sandbox_denied: bool,
    sandbox_enforcement: Option<dsh_sandbox_sandbox::units::u110b::Enforcement>,
    sandbox_runner_failed: bool,
}

impl NormalizedShellResult {
    fn from_bash(cwd: PathBuf, result: BashRunResult) -> Self {
        Self {
            cwd,
            exit_code: result.exit_code,
            signal: result.signal.map(signal_name),
            timed_out: result.timed_out,
            aborted: result.aborted,
            timeout_ms: u64::try_from(result.timeout_ms()).unwrap_or(u64::MAX),
            stdout_text: result.stdout.text,
            stdout_truncated: result.stdout.truncated,
            stdout_spill: None,
            stderr_text: result.stderr.text,
            stderr_truncated: result.stderr.truncated,
            stderr_spill: None,
            sandbox_mode: result.sandbox.as_ref().map(|sandbox| sandbox.mode),
            sandbox_denied: result
                .sandbox
                .as_ref()
                .is_some_and(|sandbox| sandbox.denied),
            sandbox_enforcement: result
                .sandbox
                .as_ref()
                .and_then(|sandbox| sandbox.enforcement),
            sandbox_runner_failed: result
                .sandbox
                .as_ref()
                .is_some_and(|sandbox| sandbox.runner_failed),
        }
    }

    fn from_pwsh(
        cwd: PathBuf,
        result: dsh_shell_pwsh_sandbox::units::u109b::ShellRunResult,
    ) -> Self {
        Self {
            cwd,
            exit_code: result.exit_code,
            signal: result.signal.map(signal_name),
            timed_out: result.timed_out,
            aborted: result.aborted,
            timeout_ms: result.timeout_ms,
            stdout_text: result.stdout.text,
            stdout_truncated: result.stdout.truncated,
            stdout_spill: result.stdout.spill_path,
            stderr_text: result.stderr.text,
            stderr_truncated: result.stderr.truncated,
            stderr_spill: result.stderr.spill_path,
            sandbox_mode: result.sandbox.as_ref().map(|sandbox| sandbox.mode),
            sandbox_denied: result
                .sandbox
                .as_ref()
                .is_some_and(|sandbox| sandbox.denied),
            sandbox_enforcement: result
                .sandbox
                .as_ref()
                .and_then(|sandbox| sandbox.enforcement),
            sandbox_runner_failed: result
                .sandbox
                .as_ref()
                .is_some_and(|sandbox| sandbox.runner_failed),
        }
    }

    fn stream(text: &str, truncated: bool, spill: Option<&PathBuf>) -> Value {
        let mut stream = json!({ "text": text, "truncated": truncated });
        if truncated {
            stream["spillPath"] = spill
                .map(|path| json!(path.to_string_lossy()))
                .unwrap_or(Value::Null);
            if stream["spillPath"].is_null() {
                stream
                    .as_object_mut()
                    .expect("stream object")
                    .remove("spillPath");
            }
        } else if let Some(path) = spill {
            stream["spillPath"] = json!(path.to_string_lossy());
        }
        stream
    }

    fn to_value(&self) -> Value {
        let mut value = json!({
            "kind": "foreground",
            "cwd": self.cwd.to_string_lossy(),
            "exitCode": self.exit_code,
            "signal": self.signal,
            "timedOut": self.timed_out,
            "aborted": self.aborted,
            "timeoutMs": self.timeout_ms,
            "stdout": Self::stream(&self.stdout_text, self.stdout_truncated, self.stdout_spill.as_ref()),
            "stderr": Self::stream(&self.stderr_text, self.stderr_truncated, self.stderr_spill.as_ref()),
        });
        if let Some(mode) = self.sandbox_mode {
            let mut sandbox = json!({ "mode": mode.as_str(), "denied": self.sandbox_denied });
            if let Some(enforcement) = self.sandbox_enforcement {
                sandbox["enforcement"] = json!(match enforcement {
                    dsh_sandbox_sandbox::units::u110b::Enforcement::Full => "full",
                    dsh_sandbox_sandbox::units::u110b::Enforcement::Partial => "partial",
                });
            }
            if self.sandbox_runner_failed {
                sandbox["runnerFailed"] = json!(true);
            }
            value["sandbox"] = sandbox;
        }
        value
    }
}

fn rendered_stream(stream: Option<&Value>) -> String {
    let Some(stream) = stream else {
        return String::new();
    };
    let text = stream
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if stream.get("truncated").and_then(Value::as_bool) != Some(true) {
        return text.to_owned();
    }
    let spill = stream
        .get("spillPath")
        .and_then(Value::as_str)
        .unwrap_or("(unavailable)");
    format!("{text}\n[output truncated; full output: {spill}]")
}

fn render_shell_result(value: &Value) -> String {
    match value.get("kind").and_then(Value::as_str) {
        Some("background") => {
            return format!(
                "[running in background job {}]",
                value
                    .get("jobId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            );
        }
        Some("promoted") => {
            let output = value
                .get("output")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let body = if output.is_empty() {
                String::new()
            } else if output.ends_with('\n') {
                output.to_owned()
            } else {
                format!("{output}\n")
            };
            return format!(
                "{}[still running after {}ms; moved to background job {}]",
                body,
                value
                    .get("timeoutMs")
                    .and_then(Value::as_f64)
                    .unwrap_or_default(),
                value
                    .get("jobId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            );
        }
        _ => {}
    }
    let stdout = rendered_stream(value.get("stdout"));
    let stderr = rendered_stream(value.get("stderr"));
    let mut body = stdout;
    if !stderr.is_empty() {
        if !body.is_empty() && !body.ends_with('\n') {
            body.push('\n');
        }
        body.push_str("[stderr]\n");
        body.push_str(&stderr);
    }
    if body.is_empty() {
        body.push_str("(no output)");
    }
    let mut markers = Vec::new();
    let sandbox = value.get("sandbox");
    let runner_failed = sandbox
        .and_then(|sandbox| sandbox.get("runnerFailed"))
        .and_then(Value::as_bool)
        == Some(true);
    if runner_failed {
        let mode = sandbox
            .and_then(|sandbox| sandbox.get("mode"))
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        markers.push(format!(
            "[sandbox: the sandbox runner itself failed under {mode} mode — the command did not run; this is a sandbox problem, not a command failure]"
        ));
    } else if sandbox
        .and_then(|sandbox| sandbox.get("denied"))
        .and_then(Value::as_bool)
        == Some(true)
    {
        let mode = sandbox
            .and_then(|sandbox| sandbox.get("mode"))
            .and_then(Value::as_str)
            .and_then(|mode| SandboxMode::from_str(mode).ok())
            .unwrap_or(SandboxMode::ReadOnly);
        markers.push(sandbox_denial_marker(mode));
        markers.push(dsh_sandbox_sandbox::units::u110b::escalation_hint_marker(
            "command",
        ));
    }
    if value.get("timedOut").and_then(Value::as_bool) == Some(true) {
        markers.push(format!(
            "[timed out after {}ms]",
            value
                .get("timeoutMs")
                .and_then(Value::as_f64)
                .unwrap_or_default()
        ));
    }
    if let Some(stopped) = value.get("stopped").and_then(Value::as_str) {
        markers.push(format!("[stopped: {stopped}]"));
    }
    if let Some(signal) = value.get("signal").and_then(Value::as_str) {
        markers.push(format!("[killed by signal: {signal}]"));
    } else if value.get("exitCode").and_then(Value::as_i64) != Some(0) {
        markers.push(format!(
            "[exit code: {}]",
            value
                .get("exitCode")
                .and_then(Value::as_i64)
                .unwrap_or_default()
        ));
    }
    if markers.is_empty() {
        return body;
    }
    if !body.ends_with('\n') {
        body.push('\n');
    }
    body + &markers.join("\n")
}

fn harness_from_sandbox_error(
    error: dsh_sandbox_sandbox::units::u110b::SandboxEscalationError,
) -> HarnessError {
    let error = error.into_harness_error();
    HarnessError {
        message: error.message().into(),
        code: Some(error.code),
        name: Some(error.name),
        reason: None,
    }
}

fn execution_error(error: impl std::fmt::Display, code: Option<&str>) -> HarnessError {
    HarnessError::harness(error.to_string(), code.unwrap_or("SHELL_EXECUTION_FAILED"))
}

fn bash_execution_error(error: &BashSandboxError) -> HarnessError {
    if matches!(error, BashSandboxError::SandboxUnavailable(_)) {
        HarnessError::named(
            "SandboxUnavailableError",
            error.to_string(),
            error.code().unwrap_or("SANDBOX_UNAVAILABLE"),
        )
    } else {
        execution_error(error, error.code())
    }
}

struct LiveApprovalSession {
    session: LiveSession,
}

impl ApprovalSession for LiveApprovalSession {
    fn append(&self, kind: &str, data: Value) -> Result<(), dsh_prelude::anyhow::Error> {
        self.session
            .append(SessionEventInput {
                kind: kind.to_owned(),
                data,
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .map(|_| ())
            .map_err(|error| anyhow!(error.to_string()))
    }

    fn snapshot_events(&self) -> Vec<ApprovalSessionEvent> {
        self.session
            .events()
            .into_iter()
            .map(|event| ApprovalSessionEvent::new(event.kind, event.data))
            .collect()
    }
}

struct LiveApprovalAgent {
    agent: Arc<Agent>,
}

impl ApprovalAgent for LiveApprovalAgent {
    fn session(&self) -> Arc<dyn ApprovalSession> {
        Arc::new(LiveApprovalSession {
            session: self.agent.session(),
        })
    }

    fn inject_policy_notice(
        &self,
        message: dsh_interaction_user_approval::units::u009c::UserApprovalMessage,
    ) -> Result<(), dsh_prelude::anyhow::Error> {
        let value = serde_json::to_value(message)?;
        let message = UserMessage::from_value(value).map_err(|error| anyhow!(error.to_string()))?;
        self.agent
            .inject(message)
            .map_err(|error| anyhow!(error.to_string()))
    }
}

struct ComposedEscalationApprover {
    service: Arc<UserApprovalService>,
}

fn approval_display_reason(
    reason: dsh_sandbox_sandbox::units::u110b::LocalizedText,
) -> DisplayReason {
    let mut localized = BTreeMap::new();
    localized.insert("zh".into(), reason.zh);
    localized.insert("ja".into(), reason.ja);
    localized.insert("es".into(), reason.es);
    localized.insert("fr".into(), reason.fr);
    localized.insert("de".into(), reason.de);
    localized.insert("ru".into(), reason.ru);
    localized.insert("pt".into(), reason.pt);
    DisplayReason {
        en: reason.en,
        localized,
    }
}

#[async_trait]
impl EscalationApprover<Arc<Agent>, String> for ComposedEscalationApprover {
    async fn request(
        &self,
        request: EscalationApprovalRequest<Arc<Agent>, String>,
    ) -> EscalationOutcome {
        let approval_agent = Arc::new(LiveApprovalAgent {
            agent: request.agent,
        });
        let mut approval_request = UserApprovalRequest::new(approval_agent, request.tool_name)
            .with_call_id(dsh_core::ToolCallId::from(request.call_id))
            .with_reason(request.reason)
            .with_display_reason(approval_display_reason(request.display_reason));
        let cancellation_forward = if let Some(signal) = request.signal {
            let token = tokio_util::sync::CancellationToken::new();
            let forwarded = token.clone();
            let forward = dsh_prelude::tokio::spawn(async move {
                signal.cancelled().await;
                forwarded.cancel();
            });
            approval_request = approval_request.with_signal(token);
            Some(forward)
        } else {
            None
        };
        let outcome = self.service.request(approval_request).await;
        if let Some(forward) = cancellation_forward {
            forward.abort();
        }
        match outcome {
            Ok(dsh_interaction_user_approval::units::u009c::ApprovalOutcome::AllowedOnce) => {
                EscalationOutcome::AllowedOnce
            }
            Ok(dsh_interaction_user_approval::units::u009c::ApprovalOutcome::Rejected) => {
                EscalationOutcome::Rejected
            }
            Ok(dsh_interaction_user_approval::units::u009c::ApprovalOutcome::Cancelled) => {
                EscalationOutcome::Cancelled
            }
            Ok(dsh_interaction_user_approval::units::u009c::ApprovalOutcome::Unavailable)
            | Err(_) => EscalationOutcome::Unavailable,
        }
    }
}

fn escalation_failure_to_harness(
    failure: dsh_sandbox_sandbox::units::u110b::EscalationFailure,
) -> HarnessError {
    match failure {
        dsh_sandbox_sandbox::units::u110b::EscalationFailure::Escalation(error) => {
            harness_from_sandbox_error(error)
        }
        dsh_sandbox_sandbox::units::u110b::EscalationFailure::Aborted(reason) => reason
            .error()
            .downcast_ref::<HarnessError>()
            .cloned()
            .unwrap_or_else(|| {
                HarnessError::abort(
                    reason.to_string(),
                    dsh_core_tools::units::u022b::TOOL_ABORTED,
                )
            }),
    }
}

fn resolve_tool_workdir(args: &Value, fallback: &Path) -> Result<PathBuf, HarnessError> {
    let workdir = args.get("workdir").and_then(Value::as_str);
    match workdir {
        None => Ok(fallback.to_path_buf()),
        Some(path) => {
            let path = PathBuf::from(path);
            if path.is_absolute() {
                Ok(path)
            } else {
                Ok(fallback.join(path))
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ShellToolConfig {
    enable_run_in_background: bool,
    promote_on_timeout: bool,
}

impl Default for ShellToolConfig {
    fn default() -> Self {
        Self {
            enable_run_in_background: true,
            promote_on_timeout: true,
        }
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShellToolConfigRow {
    enable_run_in_background: Option<bool>,
    promote_on_timeout: Option<bool>,
}

fn parse_shell_tool_config(value: Value) -> Result<ShellToolConfig> {
    if value.is_null() {
        return Ok(ShellToolConfig::default());
    }
    let row: ShellToolConfigRow = serde_json::from_value(value)?;
    let enable = row.enable_run_in_background.unwrap_or(true);
    Ok(ShellToolConfig {
        enable_run_in_background: enable,
        promote_on_timeout: row.promote_on_timeout.unwrap_or(true) && enable,
    })
}

struct BashJobShared {
    process: Mutex<Option<SandboxedBashExecution>>,
    stopped: Mutex<Option<String>>,
    failure: Mutex<Option<HarnessError>>,
    result: Mutex<Option<Result<BashRunResult, HarnessError>>>,
}

struct StartedBashJob {
    id: LocalJobId,
    shared: Arc<BashJobShared>,
}

fn bash_job_owner(exec: &ToolRunContext) -> Option<JobSessionId> {
    exec.agent
        .as_ref()
        .map(|agent| JobSessionId::from(agent.session().id().as_str()))
}

fn job_error_harness(error: dsh_jobs_jobs_local::units::u039c::JobError) -> HarnessError {
    HarnessError {
        message: error.message,
        code: error.code.map(|code| code.as_str().to_owned()),
        name: Some(error.name.to_owned()),
        reason: None,
    }
}

fn bash_job_source(
    shared: Arc<BashJobShared>,
    stream: OutputStream,
    channel: JobChannel,
) -> JobOutputSource {
    JobOutputSource::new(Some(channel), move |from_byte| {
        let read = shared
            .process
            .lock()
            .expect("bash job process poisoned")
            .as_ref()
            .map(|process| process.observed_output(stream, from_byte))
            .unwrap_or_default();
        Ok(JobSourceRead {
            text: String::from_utf8_lossy(&read.bytes).into_owned(),
            next_offset: read.next_offset,
            lossy: read.lossy,
            spill_path: None,
        })
    })
}

fn bash_job_outcome(result: &BashRunResult) -> JobOutcome {
    let killed = result.signal.is_some() || result.aborted || result.timed_out;
    let mut detail = if killed {
        result.signal.map_or_else(
            || "killed before exit".to_owned(),
            |signal| format!("signal: {}", signal_name(signal)),
        )
    } else {
        format!("exit code: {}", result.exit_code.unwrap_or(0))
    };
    let mut notes = Vec::new();
    if let Some(sandbox) = &result.sandbox {
        if sandbox.runner_failed {
            notes.push(format!(
                "[sandbox: the sandbox runner itself failed under {} mode — the command did not run; this is a sandbox problem, not a command failure]",
                sandbox.mode.as_str()
            ));
        } else if sandbox.denied {
            notes.push(sandbox_denial_marker(sandbox.mode));
            notes.push(dsh_sandbox_sandbox::units::u110b::escalation_hint_marker(
                "command",
            ));
        }
    }
    if !notes.is_empty() {
        detail.push_str("; ");
        detail.push_str(&notes.join(" "));
    }
    JobOutcome {
        status: if killed {
            JobOutcomeStatus::Killed
        } else {
            JobOutcomeStatus::Completed
        },
        detail: Some(detail),
        exit_code: if killed {
            None
        } else {
            Some(result.exit_code.unwrap_or(0) as f64)
        },
        result: None,
    }
}

fn start_bash_job(
    jobs: Arc<JobsService>,
    executor: Arc<SandboxBashExecutor>,
    mut spec: BashExecSpec,
    exec: &ToolRunContext,
) -> std::result::Result<StartedBashJob, dsh_jobs_jobs_local::units::u039c::JobError> {
    let cancellation = CancellationToken::default();
    spec.cancellation = cancellation.clone();
    let shared = Arc::new(BashJobShared {
        process: Mutex::new(None),
        stopped: Mutex::new(None),
        failure: Mutex::new(None),
        result: Mutex::new(None),
    });
    let starter_shared = shared.clone();
    let mut job_spec = LocalJobSpec::new("bash", spec.command.clone(), move |_handle| {
        let done_shared = starter_shared.clone();
        let cancel_shared = starter_shared.clone();
        let done_executor = executor.clone();
        let done_cancellation = cancellation.clone();
        let cancel_token = done_cancellation.clone();
        let done = async move {
            match done_executor.execute(spec).await {
                Ok(execution) => {
                    *done_shared
                        .process
                        .lock()
                        .expect("bash job process poisoned") = Some(execution.clone());
                    if done_cancellation.cancelled_at().is_some() {
                        execution.kill();
                    }
                    match execution.result().await {
                        Ok(result) => {
                            *done_shared.result.lock().expect("bash job result poisoned") =
                                Some(Ok(result.clone()));
                            Ok(bash_job_outcome(&result))
                        }
                        Err(error) => {
                            let harness = bash_execution_error(&error);
                            let killed = done_cancellation.cancelled_at().is_some();
                            if !killed {
                                *done_shared
                                    .failure
                                    .lock()
                                    .expect("bash job failure poisoned") = Some(harness.clone());
                            }
                            *done_shared.result.lock().expect("bash job result poisoned") =
                                Some(Err(harness));
                            Ok(JobOutcome {
                                status: if killed {
                                    JobOutcomeStatus::Killed
                                } else {
                                    JobOutcomeStatus::Failed
                                },
                                detail: Some(error.to_string()),
                                exit_code: None,
                                result: None,
                            })
                        }
                    }
                }
                Err(error) => {
                    let harness = bash_execution_error(&error);
                    let killed = done_cancellation.cancelled_at().is_some();
                    if !killed {
                        *done_shared
                            .failure
                            .lock()
                            .expect("bash job failure poisoned") = Some(harness.clone());
                    }
                    *done_shared.result.lock().expect("bash job result poisoned") =
                        Some(Err(harness));
                    Ok(JobOutcome {
                        status: if killed {
                            JobOutcomeStatus::Killed
                        } else {
                            JobOutcomeStatus::Failed
                        },
                        detail: Some(error.to_string()),
                        exit_code: None,
                        result: None,
                    })
                }
            }
        };
        Ok(JobHooks::new(
            move |reason| {
                *cancel_shared
                    .stopped
                    .lock()
                    .expect("bash job stopped poisoned") = reason;
                cancel_token.cancel();
                if let Some(process) = cancel_shared
                    .process
                    .lock()
                    .expect("bash job process poisoned")
                    .as_ref()
                {
                    process.kill();
                }
                Ok(())
            },
            done,
        ))
    });
    job_spec.owner = bash_job_owner(exec);
    job_spec.tool_call = Some(JobToolCall {
        call_id: exec.call_id.clone(),
        root_call_id: exec.root_call_id.clone(),
    });
    job_spec.output = vec![
        bash_job_source(shared.clone(), OutputStream::Stdout, JobChannel::Stdout),
        bash_job_source(shared.clone(), OutputStream::Stderr, JobChannel::Stderr),
    ];
    let id = jobs.start(job_spec)?;
    Ok(StartedBashJob { id, shared })
}

fn ring_delta(chunks: &[dsh_jobs_jobs_local::units::u039c::JobChunk]) -> String {
    let out = chunks
        .iter()
        .filter(|chunk| chunk.channel != Some(JobChannel::Stderr))
        .map(|chunk| chunk.text.as_str())
        .collect::<String>();
    let err = chunks
        .iter()
        .filter(|chunk| chunk.channel == Some(JobChannel::Stderr))
        .map(|chunk| chunk.text.as_str())
        .collect::<String>();
    let separator = if !out.is_empty() && !out.ends_with('\n') {
        "\n"
    } else {
        ""
    };
    if err.is_empty() {
        out
    } else {
        format!("{out}{separator}[stderr]\n{err}")
    }
}

fn render_bash_job_read(
    delta: String,
    lossy: bool,
    spill_paths: &[String],
    sandbox: Option<&dsh_shell_bash_sandbox::units::u112b::ShellSandboxInfo>,
) -> String {
    let mut notices = Vec::new();
    if lossy {
        notices.push(format!(
            "[some output was dropped from memory; full output: {}]",
            if spill_paths.is_empty() {
                "(unavailable)".to_owned()
            } else {
                spill_paths.join(", ")
            }
        ));
    }
    if let Some(sandbox) = sandbox {
        if sandbox.runner_failed {
            notices.push(format!(
                "[sandbox: the sandbox runner itself failed under {} mode — the command did not run; this is a sandbox problem, not a command failure]",
                sandbox.mode.as_str()
            ));
        } else if sandbox.denied {
            notices.push(sandbox_denial_marker(sandbox.mode));
            notices.push(dsh_sandbox_sandbox::units::u110b::escalation_hint_marker(
                "command",
            ));
        }
    }
    if notices.is_empty() {
        return delta;
    }
    format!(
        "{}{}{}",
        delta,
        if !delta.is_empty() && !delta.ends_with('\n') {
            "\n"
        } else {
            ""
        },
        notices.join("\n")
    )
}

async fn stop_bash_job(
    jobs: &JobsService,
    id: &LocalJobId,
    owner: Option<&JobSessionId>,
    timeout_ms: f64,
    reason: &str,
) -> Result<LocalJobView, HarnessError> {
    jobs.registry()
        .kill(id, owner, Some(reason.to_owned()))
        .map_err(job_error_harness)?;
    let settled = jobs
        .registry()
        .wait(id, timeout_ms, owner)
        .await
        .map_err(job_error_harness)?;
    if settled.status.is_terminal() {
        let _ = jobs.registry().remove(id, owner);
    }
    Ok(settled)
}

fn timeout_milliseconds(timeout: Duration) -> f64 {
    timeout.as_secs_f64() * 1000.0
}

async fn wait_on_bash_job(
    jobs: Arc<JobsService>,
    attached: StartedBashJob,
    exec: &ToolRunContext,
    cwd: PathBuf,
    timeout: Duration,
    sandbox_mode: SandboxMode,
) -> Result<Value, HarnessError> {
    let owner = bash_job_owner(exec);
    let timeout_ms = timeout_milliseconds(timeout);
    let signal = exec.signal();
    let wait_cancellation = async move {
        signal.wait().await;
    };
    let view = match jobs
        .registry()
        .wait_with_cancellation(&attached.id, timeout_ms, owner.as_ref(), wait_cancellation)
        .await
    {
        Ok(view) => view,
        Err(error) => {
            if error.name == "AbortError" {
                let _ = stop_bash_job(
                    &jobs,
                    &attached.id,
                    owner.as_ref(),
                    timeout_ms,
                    "tool call aborted",
                )
                .await;
                return Err(HarnessError::abort(
                    "tool call aborted",
                    dsh_core_tools::units::u022b::TOOL_ABORTED,
                ));
            }
            return Err(job_error_harness(error));
        }
    };
    let process = attached
        .shared
        .process
        .lock()
        .expect("bash job process poisoned")
        .clone();
    if matches!(
        view.status,
        LocalJobStatus::Running | LocalJobStatus::Stopping
    ) {
        if process.is_none() {
            let _ = stop_bash_job(
                &jobs,
                &attached.id,
                owner.as_ref(),
                timeout_ms,
                "timed out during preparation",
            )
            .await;
            return Ok(json!({
                "kind":"foreground",
                "cwd":cwd.to_string_lossy(),
                "exitCode":Value::Null,
                "signal":Value::Null,
                "timedOut":true,
                "aborted":false,
                "timeoutMs":timeout_ms,
                "stdout":{"text":"","truncated":false},
                "stderr":{"text":"","truncated":false},
                "sandbox":{"mode":sandbox_mode.as_str(),"denied":false}
            }));
        }
        let read = jobs
            .registry()
            .read(&attached.id, owner.as_ref())
            .map_err(job_error_harness)?;
        let output = render_bash_job_read(
            ring_delta(&read.chunks),
            read.lossy,
            read.job.output.spill_paths.as_deref().unwrap_or(&[]),
            process
                .as_ref()
                .and_then(|process| process.sandbox())
                .as_ref(),
        );
        return Ok(json!({
            "kind":"promoted",
            "cwd":cwd.to_string_lossy(),
            "jobId":attached.id.as_str(),
            "timeoutMs":timeout_ms,
            "output":output,
        }));
    }
    let _ = jobs.registry().remove(&attached.id, owner.as_ref());
    let result = attached
        .shared
        .result
        .lock()
        .expect("bash job result poisoned")
        .clone();
    let result = match result {
        Some(result) => result?,
        None => {
            if let Some(error) = attached
                .shared
                .failure
                .lock()
                .expect("bash job failure poisoned")
                .clone()
            {
                return Err(error);
            }
            return Err(HarnessError::harness(
                view.detail
                    .unwrap_or_else(|| "bash job ended before producing a result".into()),
                "SHELL_EXECUTION_FAILED",
            ));
        }
    };
    let normalized = NormalizedShellResult::from_bash(cwd, result);
    let mut value = normalized.to_value();
    if let Some(stopped) = attached
        .shared
        .stopped
        .lock()
        .expect("bash job stopped poisoned")
        .clone()
    {
        value["stopped"] = json!(stopped);
    }
    Ok(value)
}

async fn execute_composed_shell(
    kind: ShellToolKind,
    shell: Arc<ComposedShell>,
    sandbox_policy: Arc<SandboxPolicyService>,
    shell_env: Arc<ShellEnvironment>,
    services: WeakServices,
    jobs: Option<Arc<JobsService>>,
    tool_config: ShellToolConfig,
    args: Value,
    exec: ToolRunContext,
) -> Result<Value, HarnessError> {
    let command = args
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if command.trim().is_empty() {
        return Err(shell_arg_error(
            "invalid command: expected a non-empty string",
        ));
    }
    if args
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        return Err(shell_arg_error(
            "invalid description: expected a non-empty string",
        ));
    }
    if let Some(timeout) = args.get("timeoutMs").and_then(Value::as_f64)
        && (!timeout.is_finite() || timeout <= 0.0)
    {
        return Err(shell_arg_error(format!(
            "invalid timeoutMs: expected a positive number, got {}",
            args.get("timeoutMs").unwrap_or(&Value::Null)
        )));
    }

    let run_in_background = args
        .get("run_in_background")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if run_in_background && !tool_config.enable_run_in_background {
        return Err(shell_arg_error(
            "invalid run_in_background: background execution is disabled by tool configuration",
        ));
    }
    if kind == ShellToolKind::Bash && run_in_background && jobs.is_none() {
        return Err(HarnessError {
            message: "background jobs unavailable: load @deepseek-ai/dsh-jobs and @deepseek-ai/dsh-tool-jobs".into(),
            code: Some(dsh_core_tools::units::u022b::TOOL_CONTEXT_UNAVAILABLE.into()),
            name: Some("ToolContextUnavailableError".into()),
            reason: None,
        });
    }

    let standing = sandbox_policy
        .resolve(exec.agent.as_ref(), None)
        .map_err(|message| HarnessError::harness(message, "SANDBOX_INVALID_ROOT"))?;
    let requested_mode = args.get("sandbox_permissions").and_then(Value::as_str);
    let justification = args.get("justification").and_then(Value::as_str);
    let mut policy = standing;
    let bash_effective_mode_noop =
        kind == ShellToolKind::Bash && requested_mode == Some(policy.mode.as_str());
    if !bash_effective_mode_noop {
        validate_escalation_args(requested_mode, justification)
            .map_err(harness_from_sandbox_error)?;
    }
    if let Some(requested) = requested_mode {
        let requested_mode = SandboxMode::from_str(requested).map_err(|_| {
            harness_from_sandbox_error(dsh_sandbox_sandbox::units::u110b::SandboxEscalationError::new(
                format!(
                    "sandbox escalation to \"{requested}\" is not strictly wider than this call's current \"{}\" mode",
                    policy.mode.as_str()
                ),
                dsh_sandbox_sandbox::units::u110b::SandboxEscalationErrorCode::InvalidArgument,
            ))
        })?;
        if requested_mode != policy.mode {
            let controller = AbortController::new();
            let approval_signal = controller.signal();
            let tool_signal = exec.signal();
            let forward_tool_signal = tool_signal.clone();
            let forward = dsh_prelude::tokio::spawn(async move {
                forward_tool_signal.wait().await;
                let reason = forward_tool_signal.reason().unwrap_or_else(|| {
                    HarnessError::abort(
                        "tool call aborted",
                        dsh_core_tools::units::u022b::TOOL_ABORTED,
                    )
                });
                controller.abort(AbortReason::new(reason));
            });
            let approved = approve_escalation(
                EscalationRequest {
                    requested_mode: requested.to_owned(),
                    justification: justification.unwrap_or_default().to_owned(),
                    effective_mode: policy.mode,
                    subject: kind.subject().into(),
                },
                EscalationApproval {
                    approver: services
                        .get::<UserApprovalService>("approval")
                        .map(|service| {
                            Arc::new(ComposedEscalationApprover { service })
                                as Arc<dyn EscalationApprover<Arc<Agent>, String>>
                        }),
                    agent: exec.agent.clone(),
                    call_id: exec.call_id.clone(),
                    tool_name: kind.tool_name().into(),
                    signal: Some(approval_signal),
                },
            )
            .await;
            forward.abort();
            let approved = approved.map_err(escalation_failure_to_harness)?;
            debug_assert_eq!(approved, requested_mode);
            let mut escalated = policy;
            escalated.mode = approved;
            policy = escalated;
        }
    }

    let session_cwd = exec
        .agent
        .as_ref()
        .and_then(|agent| agent.header().cwd.clone())
        .map(PathBuf::from)
        .unwrap_or_else(|| policy.workspace_root.clone());
    let cwd = resolve_tool_workdir(&args, &session_cwd)?;
    let facts = shell_env::ExecutionFacts {
        session_id: policy.session_id.as_deref(),
        profile: None,
        node_executable: None,
    };
    let managed_env = shell_env
        .collect(&facts)
        .map_err(|error| HarnessError::harness(error.to_string(), error.code.as_str()))?;
    let timeout = args
        .get("timeoutMs")
        .and_then(Value::as_f64)
        .map(|milliseconds| Duration::from_secs_f64(milliseconds / 1000.0));
    let cancellation = CancellationToken::default();
    let forward_cancellation = cancellation.clone();
    let signal = exec.signal();
    let forward = dsh_prelude::tokio::spawn(async move {
        signal.wait().await;
        forward_cancellation.cancel();
    });

    let result = match (kind, shell.as_ref()) {
        (ShellToolKind::Bash, ComposedShell::Bash(executor)) => {
            if run_in_background {
                if exec.signal().aborted() {
                    forward.abort();
                    return Err(exec.signal().reason().unwrap_or_else(|| {
                        HarnessError::abort(
                            "tool call aborted",
                            dsh_core_tools::units::u022b::TOOL_ABORTED,
                        )
                    }));
                }
                let request = BashExecRequest {
                    command,
                    workdir: Some(cwd.clone()),
                    timeout,
                    on_expiry: ExpiryPolicy::None,
                    cancellation,
                    dsh_env: managed_env,
                    sandbox_policy: Some(policy.bash()),
                    ..Default::default()
                };
                let spec = executor
                    .resolve(request)
                    .map_err(|error| bash_execution_error(&error))?;
                let attached = start_bash_job(
                    jobs.clone()
                        .expect("background jobs checked before dispatch"),
                    executor.clone(),
                    spec,
                    &exec,
                )
                .map_err(job_error_harness)?;
                forward.abort();
                return Ok(json!({
                    "kind":"background",
                    "jobId":attached.id.as_str(),
                    "cwd":cwd.to_string_lossy(),
                }));
            }
            let promote = tool_config.promote_on_timeout && jobs.is_some();
            if promote {
                let request = BashExecRequest {
                    command: command.clone(),
                    workdir: Some(cwd.clone()),
                    timeout,
                    on_expiry: ExpiryPolicy::None,
                    cancellation: cancellation.clone(),
                    dsh_env: managed_env.clone(),
                    sandbox_policy: Some(policy.bash()),
                    ..Default::default()
                };
                let spec = executor
                    .resolve(request)
                    .map_err(|error| bash_execution_error(&error))?;
                let timeout = spec.timeout;
                let sandbox_mode = spec.sandbox_policy.mode;
                if let Ok(attached) = start_bash_job(
                    jobs.clone()
                        .expect("promotion jobs checked before dispatch"),
                    executor.clone(),
                    spec,
                    &exec,
                ) {
                    forward.abort();
                    return wait_on_bash_job(
                        jobs.clone()
                            .expect("promotion jobs checked before dispatch"),
                        attached,
                        &exec,
                        cwd,
                        timeout,
                        sandbox_mode,
                    )
                    .await;
                }
            }
            let request = BashExecRequest {
                command,
                workdir: Some(cwd.clone()),
                timeout,
                cancellation,
                dsh_env: managed_env,
                sandbox_policy: Some(policy.bash()),
                ..Default::default()
            };
            let spec = executor
                .resolve(request)
                .map_err(|error| bash_execution_error(&error))?;
            let execution = executor
                .execute(spec)
                .await
                .map_err(|error| bash_execution_error(&error))?;
            let result = execution
                .result()
                .await
                .map_err(|error| bash_execution_error(&error))?;
            Ok(NormalizedShellResult::from_bash(cwd, result).to_value())
        }
        (ShellToolKind::Pwsh, ComposedShell::Pwsh(executor)) => {
            let request = dsh_shell_pwsh_sandbox::units::u109b::ShellExecRequest {
                shell: ShellRequest {
                    command,
                    cwd: Some(cwd.clone()),
                    timeout,
                    cancellation,
                    env: managed_env
                        .into_iter()
                        .map(|(key, value)| (key, Some(value)))
                        .collect(),
                    ..Default::default()
                },
                sandbox_policy: Some(policy.pwsh()),
            };
            let spec = executor
                .resolve(request)
                .map_err(|error| execution_error(&error, None))?;
            let execution = executor
                .execute(spec)
                .await
                .map_err(|error| execution_error(&error, None))?;
            let result = execution
                .settle()
                .await
                .map_err(|error| execution_error(&error, None))?;
            Ok(NormalizedShellResult::from_pwsh(cwd, result).to_value())
        }
        (ShellToolKind::Bash, ComposedShell::Pwsh(_))
        | (ShellToolKind::Pwsh, ComposedShell::Bash(_)) => Err(HarnessError::harness(
            format!(
                "{} tool executed against the wrong shell executor",
                kind.tool_name()
            ),
            "TOOL_CONTEXT_UNAVAILABLE",
        )),
    };
    forward.abort();
    let result = result?;
    if exec.signal().aborted() {
        return Err(exec.signal().reason().unwrap_or_else(|| {
            HarnessError::abort(
                "tool call aborted",
                dsh_core_tools::units::u022b::TOOL_ABORTED,
            )
        }));
    }
    Ok(result)
}

fn shell_tool_definition(
    kind: ShellToolKind,
    shell: Arc<ComposedShell>,
    sandbox_policy: Arc<SandboxPolicyService>,
    shell_env: Arc<ShellEnvironment>,
    services: WeakServices,
    jobs: Option<Arc<JobsService>>,
    tool_config: ShellToolConfig,
) -> Result<ToolDefinition, HarnessError> {
    let parameters = shell_parameters(kind);
    let parameter_validation = Value::Object(parameters.clone());
    let execute = Arc::new(
        move |args: Value,
              exec: ToolRunContext|
              -> BoxFuture<'static, Result<Value, HarnessError>> {
            let parameter_validation = parameter_validation.clone();
            let shell = shell.clone();
            let sandbox_policy = sandbox_policy.clone();
            let shell_env = shell_env.clone();
            let services = services.clone();
            let jobs = jobs.clone();
            Box::pin(async move {
                schema_violation_error(&parameter_validation, &args)?;
                execute_composed_shell(
                    kind,
                    shell,
                    sandbox_policy,
                    shell_env,
                    services,
                    jobs,
                    tool_config,
                    args,
                    exec,
                )
                .await
            })
        },
    );
    Ok(ToolDefinition {
        name: kind.tool_name().into(),
        description: shell_tool_description(kind),
        parameters,
        defer_loading: None,
        timeout_ms: None,
        output: ToolOutputDefinition {
            schema: shell_output_schema(),
            render: Arc::new(|_args, value| {
                Ok(vec![ContentBlock::text_block(render_shell_result(value))])
            }),
            presentation_meta: Some(Arc::new(|_args, value| {
                Ok(json!({ "cwd": value.get("cwd").cloned().unwrap_or(Value::Null) }))
            })),
        },
        execute,
        project_content: None,
        finalize_content: None,
        is_concurrency_safe: None,
        present_call: None,
        present_result: None,
    })
}

struct ShellToolPlugin {
    kind: ShellToolKind,
    config: ShellToolConfig,
}

#[async_trait]
impl Plugin for ShellToolPlugin {
    fn name(&self) -> &'static str {
        match self.kind {
            ShellToolKind::Bash => "tool-bash",
            ShellToolKind::Pwsh => "tool-pwsh",
        }
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let tools = ctx
            .get::<ToolRegistry>("tools")
            .ok_or_else(|| anyhow!("{}: missing required service tools", self.name()))?;
        let shell = ctx
            .get::<ComposedShell>("shell")
            .ok_or_else(|| anyhow!("{}: missing required service shell", self.name()))?;
        let sandbox_policy = ctx
            .get::<SandboxPolicyService>("sandboxPolicy")
            .ok_or_else(|| anyhow!("{}: missing required service sandboxPolicy", self.name()))?;
        let shell_env = ctx
            .get::<ShellEnvironment>("shellEnv")
            .ok_or_else(|| anyhow!("{}: missing required service shellEnv", self.name()))?;
        let services = ctx.weak_services();
        let jobs = ctx.get::<JobsService>("jobs");
        if let Some(system_prompt) = ctx.get::<SystemPrompt>("systemPrompt") {
            let (order, text) = match self.kind {
                ShellToolKind::Bash => (
                    TOOL_BASH_ORDER,
                    "Check the [exit code: N] marker on every bash result; investigate failures before moving on.",
                ),
                ShellToolKind::Pwsh => (
                    TOOL_PWSH_ORDER,
                    "Check the [exit code: N] marker on every pwsh result; investigate failures before moving on.",
                ),
            };
            let mut section =
                PromptSection::static_text(format!("tool:{}", self.kind.tool_name()), order, text);
            section.retirement = Some(format!(
                "The {} tool is no longer available. Its guidance no longer applies.",
                self.kind.tool_name()
            ));
            system_prompt
                .section(ctx, None, section)
                .map_err(|error| anyhow!(error.to_string()))?;
        }
        let definition = shell_tool_definition(
            self.kind,
            shell,
            sandbox_policy,
            shell_env,
            services,
            jobs,
            self.config,
        )
        .map_err(|error| anyhow!(error.to_string()))?;
        let registration = tools
            .register(Arc::new(definition))
            .map_err(|error| anyhow!(error.to_string()))?;
        ctx.effect(move || async move {
            drop(registration);
        })?;
        Ok(())
    }
}

struct ShellToolFactory {
    kind: ShellToolKind,
    required: [String; 5],
}

impl NativeFactory for ShellToolFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ShellToolPlugin {
            kind: self.kind,
            config: parse_shell_tool_config(config)?,
        }))
    }
}
