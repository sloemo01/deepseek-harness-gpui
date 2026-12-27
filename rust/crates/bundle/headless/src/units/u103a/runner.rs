//! Session adoption, reasoning rendering, and terminal outcome policy for the
//! one-shot direct Agent driver.

use dsh_prelude::serde_json::{Map, Value};

use crate::units::u103a::json_stream::summarize_events;

/// Stable plugin name of the runner row.
pub const RUNNER_PLUGIN_NAME: &str = "headless-runner";
/// Injected core services in declaration order.
pub const RUNNER_INJECT: [&str; 3] = ["agentDefaultModel", "agents", "sessions"];
/// Documents that adoption reads preset fields structurally rather than
/// depending on the preset registry crate (which this bundle does not compose).
pub const ADOPTABLE_HEADER_FIELDS_ARE_STRUCTURAL: bool = true;

/// Runner configuration after Cordis overlays and startup values are merged.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HeadlessConfig {
    pub task: Option<String>,
    pub session_id: Option<String>,
    pub json: Option<bool>,
    pub permission_mode: Option<String>,
    pub approval_policy: Option<String>,
}

/// Session header fields the runner is allowed to inspect structurally.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdoptableHeader {
    pub cwd: Option<String>,
    pub origin: Option<String>,
    pub agent_preset: Option<String>,
}

/// Compute the current preset projection: creation header advanced by every
/// durable `agent-preset/selected` record.
pub fn current_preset(
    header: &AdoptableHeader,
    events: &[Value],
    session_id: &str,
) -> Result<Option<String>, String> {
    let mut preset = header.agent_preset.clone();
    for event in events {
        if event.get("type").and_then(Value::as_str) != Some("agent-preset/selected") {
            continue;
        }
        let selected = event
            .get("data")
            .and_then(|data| data.get("agentPreset"))
            .and_then(Value::as_str);
        match selected {
            Some(value) if !value.is_empty() => preset = Some(value.to_owned()),
            _ => {
                return Err(format!(
                    "session \"{session_id}\" records a malformed agent-preset/selected event and cannot be adopted"
                ));
            }
        }
    }
    Ok(preset)
}

/// Enforce the one-shot runner's adoption fence. These checks intentionally
/// run both on the pre-resume snapshot and on the leased live log so a racing
/// append cannot silently change the composition being continued.
pub fn assert_adoptable(
    header: &AdoptableHeader,
    events: &[Value],
    session_id: &str,
    cwd: &str,
) -> Result<(), String> {
    if let Some(preset) = current_preset(header, events, session_id)? {
        return Err(format!(
            "session \"{session_id}\" runs under agent preset \"{preset}\", which the one-shot runner does not compose"
        ));
    }
    if header.origin.as_deref() == Some("subagent") {
        return Err(format!(
            "session \"{session_id}\" is a subagent session and cannot be driven directly"
        ));
    }
    let Some(recorded_cwd) = &header.cwd else {
        return Err(format!(
            "session \"{session_id}\" recorded no working directory, so it cannot be adopted"
        ));
    };
    if recorded_cwd != cwd {
        return Err(format!(
            "session \"{session_id}\" was recorded in \"{recorded_cwd}\", not \"{cwd}\""
        ));
    }
    Ok(())
}

/// Validate a configured session id after overlay resolution. CLI parsing
/// performs the same validation earlier, but overlays can bypass the CLI.
pub fn validate_config(config: &HeadlessConfig) -> Result<(), String> {
    if config
        .session_id
        .as_deref()
        .is_some_and(|session_id| session_id.trim().is_empty())
    {
        return Err("headless-runner: sessionId must not be blank".to_owned());
    }
    // The oracle's schemastery Config union rejects any other value at plugin
    // config validation, before the tree mounts.
    if let Some(policy) = &config.approval_policy
        && !crate::units::u103a::APPROVAL_POLICIES.contains(&policy.as_str())
    {
        return Err(format!(
            "headless-runner: approvalPolicy must be one of {}",
            crate::units::u103a::APPROVAL_POLICIES.join(", ")
        ));
    }
    Ok(())
}

/// Resolve the effective task text. `-` and omission both mean stdin in the
/// original grammar; `None` here represents the already-read stdin contents.
pub fn resolve_task(configured: Option<&str>, stdin: &str) -> Result<String, String> {
    let task = match configured {
        None | Some("-") => stdin.to_owned(),
        Some(task) => task.to_owned(),
    };
    if task.trim().is_empty() {
        Err("a task is required, for example: dsh --profile headless \"run the tests\"".to_owned())
    } else {
        Ok(task)
    }
}

/// Incremental stderr renderer for provider reasoning frames. It closes each
/// open reasoning block exactly once and ensures process output ends at a line
/// boundary even when the final chunk did not.
#[derive(Clone, Debug, Default)]
pub struct ReasoningRenderer {
    open: bool,
    ends_with_newline: bool,
    output: String,
}

impl ReasoningRenderer {
    pub fn new() -> Self {
        Self {
            open: false,
            ends_with_newline: true,
            output: String::new(),
        }
    }

    fn close(&mut self) {
        if !self.open {
            return;
        }
        if !self.ends_with_newline {
            self.output.push('\n');
        }
        self.open = false;
        self.ends_with_newline = true;
    }

    /// Apply one assistant-stream frame shape. Non-reasoning chunks do not
    /// reach stderr, matching the TypeScript runner.
    pub fn apply_frame(&mut self, frame: &Value) {
        match frame.get("type").and_then(Value::as_str) {
            Some("start") | Some("end") => self.close(),
            _ => {
                let Some(chunk) = frame.get("chunk") else {
                    return;
                };
                if chunk.get("type").and_then(Value::as_str) != Some("reasoning") {
                    return;
                }
                if let Some(text) = chunk.get("text").and_then(Value::as_str) {
                    self.open = true;
                    self.ends_with_newline =
                        text.ends_with('\n') || (text.is_empty() && self.ends_with_newline);
                    self.output.push_str(text);
                }
            }
        }
    }

    /// Terminate an unterminated reasoning line. The returned output is the
    /// complete stderr reasoning stream observed so far.
    pub fn finish(mut self) -> String {
        self.close();
        self.output
    }

    pub fn output(&self) -> &str {
        &self.output
    }
}

/// Terminal process decision for one run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunExit {
    pub stdout_text: Option<String>,
    pub stderr_diagnostic: Option<String>,
    pub exit_code: i32,
}

/// Derive process-facing output from the durable suffix since run start.
pub fn terminal_exit(events: &[Value], json_mode: bool) -> RunExit {
    let (text, reason) = summarize_events(events);
    let mut diagnostic = None;
    let mut code = 1;
    if let Some(reason) = &reason {
        if reason.get("kind").and_then(Value::as_str) == Some("completed") {
            code = 0;
        }
        if reason.get("kind").and_then(Value::as_str) == Some("error") {
            let error = reason.get("error");
            let error_code = error
                .and_then(|error| error.get("code"))
                .and_then(Value::as_str)
                .unwrap_or("error");
            let message = error
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("unknown error");
            diagnostic = Some(format!("dsh: {error_code}: {message}\n"));
        }
    }
    RunExit {
        stdout_text: (!json_mode).then_some(format!("{text}\n")),
        stderr_diagnostic: diagnostic,
        exit_code: code,
    }
}

/// Error rendering shared by runtime failures. JSON mode also writes an error
/// event to stdout; this function returns both process streams' content.
pub fn failure_output(error: &str, json_mode: bool) -> (Option<String>, String) {
    let stdout = json_mode.then(|| {
        crate::units::u103a::json_stream::bound_json_line(&dsh_prelude::serde_json::json!({
            "type": "error",
            "message": error,
        })) + "\n"
    });
    (stdout, format!("dsh: {error}\n"))
}

#[cfg(test)]
mod tests {

    use super::*;
    use dsh_prelude::serde_json::json;

    #[test]
    fn adoption_rejects_preset_sessions() {
        let header = AdoptableHeader {
            cwd: Some("/repo".into()),
            origin: None,
            agent_preset: Some("standard".into()),
        };
        let error = assert_adoptable(&header, &[], "s", "/repo").unwrap_err();
        assert!(error.contains("agent preset \"standard\""));
    }

    #[test]
    fn selection_events_advance_preset() {
        let header = AdoptableHeader::default();
        let events = vec![json!({"type":"agent-preset/selected","data":{"agentPreset":"minimal"}})];
        assert_eq!(
            current_preset(&header, &events, "s").unwrap(),
            Some("minimal".into())
        );
    }

    #[test]
    fn malformed_selection_is_not_no_preset() {
        let header = AdoptableHeader::default();
        let events = vec![json!({"type":"agent-preset/selected","data":{"agentPreset":null}})];
        assert!(
            current_preset(&header, &events, "s")
                .unwrap_err()
                .contains("malformed")
        );
    }

    #[test]
    fn reasoning_closes_line_once() {
        let mut renderer = ReasoningRenderer::new();
        renderer
            .apply_frame(&json!({"type":"content","chunk":{"type":"reasoning","text":"think"}}));
        renderer.apply_frame(&json!({"type":"end"}));
        assert_eq!(renderer.finish(), "think\n");
    }
}

// Production Cordis integration.
use dsh_api_session_controller::units::u002::composer::{
    AgentTurnComposer, OpenAiCompletionsModelAdapter, TurnCompositionServices, llm_runtime_model,
};
use dsh_boot_cmdline::units::u100a::{AppExit, AppReady};
use dsh_cordis::{Context, Plugin};
use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId;
use dsh_core::session_header::{SessionHeader, SessionOrigin};
use dsh_core_agent::units::u031b::{AgentOptions, ModelSelectionProjectionState};
use dsh_core_agent::{LiveAgentRegistry, UserMessage};
use dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig;
use dsh_core_agent_loop::ModelAdapter;
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput, SessionStore};
use dsh_core_system_prompt::units::u042a::SystemPrompt;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_interaction_permission_presets::units::u006b::service::PermissionPresetService;
use dsh_interaction_permission_presets::units::u006b::session::{
    PermissionSession, SessionEventView,
};
use dsh_interaction_user_approval::units::u009c::{
    ApprovalService, LiveApprovalSession, parse_approval_policy, set_approval_policy,
};
use dsh_llm_llm::units::u085c::runtime::{LLM_RUNTIME_SERVICE_KEY, LlmRuntime};
use dsh_api_session_controller::units::u002::{
    compaction::CompactionSettings,
    image_offload::{IMAGE_OFFLOAD_SERVICE, ImageOffloadRecovery},
};
use dsh_plan_plan_mode::units::u032b::runtime::{PlanModeService, SERVICE as PLAN_MODE_SERVICE};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_sandbox_sandbox_policy::units::u106c::service::SandboxPolicyService;

use dsh_session_session_persistence::runtime::{
    SessionPersistenceRuntime, SessionPersistenceRuntimeError,
};
use std::io::Write as _;
use std::sync::{Arc, Mutex};

fn write_stdout(chunk: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(chunk.as_bytes());
    let _ = out.flush();
}
fn write_stderr(chunk: &str) {
    let mut err = std::io::stderr().lock();
    let _ = err.write_all(chunk.as_bytes());
    let _ = err.flush();
}

/// Incremental stderr reasoning stream over the typed assistant frames,
/// mirroring the oracle `streamReasoning` block semantics: the
/// `dsh: reasoning:` header is written once when a reasoning block opens,
/// empty deltas are ignored, non-reasoning boundaries close the block, and
/// an unterminated line is closed exactly once.
struct ReasoningStream {
    open: bool,
    ends_with_newline: bool,
}
impl ReasoningStream {
    fn new() -> Self {
        Self {
            open: false,
            ends_with_newline: true,
        }
    }
    fn close(&mut self) {
        if !self.open {
            return;
        }
        if !self.ends_with_newline {
            write_stderr("\n");
        }
        self.open = false;
        self.ends_with_newline = true;
    }
    fn apply(&mut self, frame: &dsh_core_agent_loop::AssistantFrame) {
        use dsh_core_agent_loop::{AssistantFrame, BlockType, ContentBlock, StreamChunk};
        match frame {
            AssistantFrame::Start { .. } | AssistantFrame::End { .. } => self.close(),
            AssistantFrame::Chunk { chunk, .. } => match chunk {
                StreamChunk::ReasoningDelta { text, .. } => {
                    if text.is_empty() {
                        return;
                    }
                    if !self.open {
                        write_stderr("dsh: reasoning:\n");
                        self.open = true;
                    }
                    write_stderr(text);
                    self.ends_with_newline = text.ends_with('\n');
                }
                StreamChunk::BlockStart { block_type, .. } => {
                    if *block_type != BlockType::Reasoning {
                        self.close();
                    }
                }
                StreamChunk::BlockEnd { block, .. } => {
                    if !matches!(block, ContentBlock::Reasoning { .. }) {
                        self.close();
                    }
                }
                StreamChunk::Usage { .. } => {}
                StreamChunk::TextDelta { .. }
                | StreamChunk::ToolCallDelta { .. }
                | StreamChunk::Finish { .. } => self.close(),
            },
        }
    }
}

fn core_event_json(event: &EventEnvelope) -> Value {
    let mut object = Map::new();
    object.insert("type".into(), event.kind.clone().into());
    object.insert("seq".into(), event.seq.get().into());
    object.insert("time".into(), event.time.into());
    object.insert("data".into(), event.data.clone().into());
    if let Some(surface_op) = &event.surface_op {
        object.insert("surfaceOp".into(), surface_op.clone());
    }
    if let Some(source_event_seqs) = &event.source_event_seqs {
        object.insert("sourceEventSeqs".into(), source_event_seqs.clone());
    }
    if let Some(ignorable) = event.ignorable {
        object.insert("ignorable".into(), ignorable.into());
    }
    Value::Object(object)
}
fn adoptable_header(header: &SessionHeader) -> AdoptableHeader {
    AdoptableHeader {
        cwd: header.cwd.clone(),
        origin: matches!(header.origin, Some(SessionOrigin::Subagent)).then(|| "subagent".into()),
        agent_preset: header.agent_preset.clone(),
    }
}
fn assert_core_adoptable(
    header: &SessionHeader,
    events: &[EventEnvelope],
    session_id: &str,
    cwd: &str,
) -> Result<()> {
    assert_adoptable(
        &adoptable_header(header),
        &events.iter().map(core_event_json).collect::<Vec<_>>(),
        session_id,
        cwd,
    )
    .map_err(|error| anyhow!(error))
}

/// Cancels what the agent still does when the run ends or is dropped. A running
/// turn keeps its driver alive, so dropping the composer does not stop it.
struct CancelOnDrop(Arc<dsh_core_agent::Agent>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        let _ = self.0.cancel(dsh_core_agent::CancelCause::Disposed, true);
    }
}

struct RunServices {
    agents: Arc<LiveAgentRegistry>,
    sessions: Arc<SessionStore>,
    default_model: Arc<AgentDefaultModelConfig>,
    llm: Arc<LlmRuntime>,
    persistence: Option<Arc<SessionPersistenceRuntime>>,
    tools: Arc<ToolRegistry>,
    system_prompt: Arc<SystemPrompt>,
    exit: Arc<AppExit>,
    approval: Option<Arc<ApprovalService>>,
    permission_presets: Option<Arc<PermissionPresetService>>,
    sandbox_policy: Option<Arc<SandboxPolicyService>>,
    tree_work: Option<Arc<HeadlessTreeWorkService>>,
    js_bridge: Option<Arc<dyn dsh_cordis::js_bridge::JsBridge>>,
    plan_mode: Option<Arc<PlanModeService>>,
    compaction: Option<Arc<CompactionSettings>>,
    image_offload: Option<Arc<ImageOffloadRecovery>>,
}

/// Consumer seam of the optional `subagents` service for exactly one oracle
/// operation: `subagents.waitForTreeWork(agent)` joins progressing subagent
/// tree work below this exact root agent and reports whether any work was
/// observed, in which case the caller must recheck root quiescence instead of
/// settling. The oracle reads the service with `ctx.get('subagents')` and
/// tolerates its absence, so this seam is optional in the composition. The
/// migration's subagent manager keys tree membership on exact live object
/// identity inside its own boundary types, so the integration adapter that
/// implements this seam for real agents belongs to the subagent lane; the
/// runner only requires the oracle's operation shape.
#[async_trait]
pub trait HeadlessTreeWork: Send + Sync {
    async fn wait_for_tree_work(&self, agent: &Arc<dsh_core_agent::Agent>) -> Result<bool>;
}

/// Service type published under the `subagents` key for the runner's
/// descendant-work barrier. The wrapper exists because Cordis service lookups
/// are type-erased through sized `Any` types, so a bare trait object cannot be
/// looked up directly; the subagent integration lane publishes its adapter in
/// this exact shape.
pub struct HeadlessTreeWorkService(pub Arc<dyn HeadlessTreeWork>);

/// Live-session adapter for the permission preset seam: one-line delegations
/// exactly as the oracle's live Session, whose `append` is infallible for a
/// live log. An append failure therefore cannot be represented through the
/// trait and is a panic, matching the lane-crossing contract documented on
/// `PermissionSession`.
struct LivePermissionSession {
    inner: LiveSession,
}

impl PermissionSession for LivePermissionSession {
    fn id(&self) -> SessionId {
        self.inner.id()
    }

    fn append(&self, kind: &str, data: Value) {
        self.inner
            .append(SessionEventInput {
                kind: kind.to_owned(),
                data,
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .expect("live Session append is infallible while the session is open");
    }

    fn events(&self) -> Vec<SessionEventView> {
        self.inner
            .events()
            .into_iter()
            .map(|event| SessionEventView {
                kind: event.kind,
                data: event.data,
            })
            .collect()
    }
}
fn json_mode(
    config: &HeadlessConfig,
    startup: Option<&crate::units::u103a::HeadlessStartupValues>,
) -> bool {
    startup
        .map(|startup| startup.json)
        .or(config.json)
        .unwrap_or(false)
}
fn configured_task(
    config: &HeadlessConfig,
    startup: Option<&crate::units::u103a::HeadlessStartupValues>,
) -> Option<String> {
    startup
        .and_then(|startup| startup.task.clone())
        .or_else(|| config.task.clone())
}
fn configured_session_id(
    config: &HeadlessConfig,
    startup: Option<&crate::units::u103a::HeadlessStartupValues>,
) -> Option<String> {
    startup
        .and_then(|startup| startup.session_id.clone())
        .or_else(|| config.session_id.clone())
}
fn configured_permission_mode(
    config: &HeadlessConfig,
    startup: Option<&crate::units::u103a::HeadlessStartupValues>,
) -> Option<String> {
    startup
        .and_then(|startup| startup.permission_mode.clone())
        .or_else(|| config.permission_mode.clone())
}
fn configured_approval_policy(
    config: &HeadlessConfig,
    startup: Option<&crate::units::u103a::HeadlessStartupValues>,
) -> Option<String> {
    startup
        .and_then(|startup| startup.approval_policy.clone())
        .or_else(|| config.approval_policy.clone())
}

/// Oracle gate ordering: every composition validation of the permission,
/// approval, and writable-root flags runs before the task is resolved (and
/// therefore before stdin is consumed), so a miscomposed or unsupported
/// invocation fails loud instead of silently running under the wrong policy.
fn assert_permission_composition(
    config: &HeadlessConfig,
    startup: Option<&crate::units::u103a::HeadlessStartupValues>,
    services: &RunServices,
) -> Result<()> {
    if let Some(mode) = configured_permission_mode(config, startup) {
        let Some(presets) = &services.permission_presets else {
            return Err(anyhow!(
                "headless --permission-mode requires the permissionPresets service"
            ));
        };
        // The oracle resolves the preset once up front so an unknown name is a
        // usage failure before any Session or turn exists.
        presets.resolve(&mode).map_err(|error| anyhow!(error.0))?;
    }
    if configured_approval_policy(config, startup).is_some() && services.approval.is_none() {
        return Err(anyhow!(
            "headless --approval-policy requires the approval service"
        ));
    }
    let requested_roots = startup.and_then(|startup| startup.additional_writable_roots.as_ref());
    if let Some(roots) = requested_roots
        && !roots.is_empty()
    {
        let included = services.sandbox_policy.as_ref().is_some_and(|policy| {
            roots.iter().all(|root| {
                policy
                    .additional_writable_roots()
                    .iter()
                    .any(|granted| granted.as_os_str() == std::ffi::OsStr::new(root))
            })
        });
        if !included {
            return Err(anyhow!(
                "headless --add-dir requires the sandbox-policy row to include headlessStartup.additionalWritableRoots; check the profile overlays"
            ));
        }
    }
    Ok(())
}
fn read_stdin() -> Result<String> {
    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin().lock(), &mut input)?;
    Ok(input)
}

fn record_resume_model_selection(
    agent: &Arc<dsh_core_agent::Agent>,
    selection: &dsh_core_agent_default_model::units::u041a::ModelSelection,
) -> Result<()> {
    let previous = agent.model_current();
    let mut effort = selection.reasoning_effort.clone();
    if effort.is_none()
        && let Some(previous) = previous
        && previous.provider == selection.provider
        && previous.model == selection.model
    {
        effort = previous.reasoning_effort;
    }
    let configured = dsh_core_agent::units::u031b::ModelSelection {
        provider: selection.provider.clone(),
        model: selection.model.clone(),
        reasoning_effort: effort,
    };
    // `AgentModel.select` is a no-op when the RECORDED choice already matches;
    // an options-only fallback never suppresses the durable record. Use the
    // same projection rather than `model_current`, whose fallback would make
    // every first resume look already selected.
    let mut projection = ModelSelectionProjectionState::default();
    for event in agent.events() {
        projection.apply(&event);
    }
    if !projection.selection_record_needed(&configured) {
        return Ok(());
    }
    let mut data = Map::new();
    data.insert("provider".into(), configured.provider.into());
    data.insert("model".into(), configured.model.into());
    if let Some(effort) = configured.reasoning_effort {
        data.insert("reasoningEffort".into(), effort.into());
    }
    agent
        .append_event("model/selection", Value::Object(data))
        .map(|_| ())
        .map_err(|error| anyhow!(error.to_string()))
}

async fn create_fresh_agent(
    services: &RunServices,
    session_id: &SessionId,
    options: AgentOptions,
    cwd: &str,
) -> Result<Arc<dsh_core_agent::Agent>> {
    let mut header = SessionHeader::new(
        session_id.clone(),
        dsh_prelude::chrono::Utc::now().timestamp_millis().max(0) as u64,
    );
    header.cwd = Some(cwd.to_owned());
    header.delegation_depth = Some(0);
    let session = if let Some(persistence) = &services.persistence {
        persistence.create_session(header).await?
    } else {
        services.sessions.create(header, Vec::new())?
    };
    Ok(services.agents.activate(session, options)?)
}
async fn resolve_resume_agent(
    services: &RunServices,
    session_id: &SessionId,
    options: AgentOptions,
    cwd: &str,
) -> Result<Arc<dsh_core_agent::Agent>> {
    let id_text = session_id.as_str().to_owned();
    let Some(persistence) = &services.persistence else {
        return Err(anyhow!(
            "headless --session-id requires the sessionPersistence service; the Session would not survive this process"
        ));
    };
    if let Some(live) = services.agents.get(session_id) {
        let events = live.events();
        assert_core_adoptable(&live.header(), &events, &id_text, cwd)?;
        return Err(anyhow!(
            "session \"{id_text}\" is live in this process, so the one-shot runner cannot own an exclusive run interval"
        ));
    }
    let inspection = match persistence.inspect_session(session_id).await {
        Ok(inspection) => inspection,
        Err(SessionPersistenceRuntimeError::NotFound(_)) => {
            return Err(anyhow!(
                "session \"{id_text}\" does not exist; omit --session-id to start a new Session"
            ));
        }
        Err(error) => return Err(anyhow!(error.to_string())),
    };
    assert_core_adoptable(&inspection.meta, &inspection.events, &id_text, cwd)?;
    let agent = persistence
        .resume_agent(session_id, options)
        .await
        .map_err(|error| anyhow!(error.to_string()))?;
    let events = agent.events();
    assert_core_adoptable(&agent.header(), &events, &id_text, cwd)?;
    Ok(agent)
}

async fn run_headless(
    config: HeadlessConfig,
    startup: Option<crate::units::u103a::HeadlessStartupValues>,
    services: RunServices,
) {
    let json_mode = json_mode(&config, startup.as_ref());
    match run_headless_inner(config, startup, &services).await {
        Ok(code) => services.exit.0(code),
        Err(error) => {
            let (stdout, stderr) = failure_output(&error.to_string(), json_mode);
            if let Some(stdout) = stdout {
                write_stdout(&stdout);
            }
            write_stderr(&stderr);
            services.exit.0(1);
        }
    }
}

async fn run_headless_inner(
    config: HeadlessConfig,
    startup: Option<crate::units::u103a::HeadlessStartupValues>,
    services: &RunServices,
) -> Result<u8> {
    run_headless_with_model(
        config,
        startup,
        services,
        llm_runtime_model(
            services.llm.clone(),
            OpenAiCompletionsModelAdapter::nvidia_nim(),
        ),
    )
    .await
}

/// The runner body with the model adapter explicit, so tests can drive the
/// complete production path against a scripted provider or the live one.
async fn run_headless_with_model(
    config: HeadlessConfig,
    startup: Option<crate::units::u103a::HeadlessStartupValues>,
    services: &RunServices,
    model: Arc<dyn ModelAdapter>,
) -> Result<u8> {
    validate_config(&config).map_err(|error| anyhow!(error))?;
    assert_permission_composition(&config, startup.as_ref(), services)?;
    let configured_task = configured_task(&config, startup.as_ref());
    let stdin = if matches!(configured_task.as_deref(), None | Some("-")) {
        read_stdin()?
    } else {
        String::new()
    };
    let task = resolve_task(configured_task.as_deref(), &stdin).map_err(|error| anyhow!(error))?;
    let selection = services.default_model.current_selection();
    let options = AgentOptions {
        provider: Some(selection.provider.clone()),
        model: Some(selection.model.clone()),
        reasoning_effort: selection.reasoning_effort.clone(),
        max_tokens: None,
    };
    let cwd = std::env::current_dir()?.display().to_string();
    let requested_session = configured_session_id(&config, startup.as_ref());
    let session_id = SessionId::from(
        requested_session
            .clone()
            .unwrap_or_else(|| format!("session-{}", dsh_prelude::uuid::Uuid::new_v4())),
    );
    let agent = if requested_session.is_some() {
        resolve_resume_agent(services, &session_id, options, &cwd).await?
    } else {
        create_fresh_agent(services, &session_id, options, &cwd).await?
    };
    if requested_session.is_some() {
        record_resume_model_selection(&agent, &selection)?;
    }
    // The oracle awaits quiescence once after create/resume so creation-time
    // maintenance settles before the adoption re-check and policy overrides.
    agent.when_idle().await;
    if requested_session.is_some() {
        let events = agent.events();
        assert_core_adoptable(&agent.header(), &events, session_id.as_str(), &cwd)?;
    }
    if let Some(mode) = configured_permission_mode(&config, startup.as_ref())
        && let Some(presets) = &services.permission_presets
    {
        let session = LivePermissionSession {
            inner: agent.session(),
        };
        presets
            .set(&session, &mode)
            .map_err(|error| anyhow!(error.0))?;
    }
    if let Some(policy_value) = configured_approval_policy(&config, startup.as_ref())
        && let Some(approval) = &services.approval
    {
        let policy = parse_approval_policy(&policy_value).map_err(|error| anyhow!(error))?;
        let session = LiveApprovalSession::new(agent.session());
        // Re-selecting the already-effective override appends nothing, exactly
        // like the oracle's overrideOf comparison.
        if approval.override_of(&session) != Some(policy) {
            set_approval_policy(&session, policy).map_err(|error| anyhow!(error))?;
        }
    }
    let composer = AgentTurnComposer::install(agent.clone(), {
        let mut composition = TurnCompositionServices::new(model, services.tools.clone())
            .with_system_prompt(services.system_prompt.clone());
        if let Some(plan) = &services.plan_mode {
            composition = composition.with_plan_mode(plan.clone());
        }
        if let Some(compaction) = &services.compaction {
            composition = composition.with_compaction(compaction.clone());
        }
        if let Some(recovery) = &services.image_offload {
            composition = composition.with_image_offload(recovery.clone());
        }
        match &services.js_bridge {
            Some(bridge) => composition.with_js_bridge(bridge.clone()),
            None => composition,
        }
    });
    let _cancel = CancelOnDrop(agent.clone());
    let json_mode = json_mode(&config, startup.as_ref());
    let first_seq = agent.session().len();
    let projection = json_mode.then(|| {
        Arc::new(Mutex::new(crate::units::u103a::JsonRunProjection::new(
            session_id.as_str().to_owned(),
            cwd.clone(),
        )))
    });
    if let Some(projection) = &projection {
        write_stdout(
            &projection
                .lock()
                .expect("json projection poisoned")
                .drain_output(),
        );
    }
    let observer_id = projection.as_ref().map(|projection| {
        let projection = projection.clone();
        agent.session().observe(Arc::new(move |event| {
            let value = core_event_json(event);
            let output = {
                let mut projection = projection.lock().expect("json projection poisoned");
                projection.apply_event(&value);
                projection.drain_output()
            };
            write_stdout(&output);
        }))
    });
    let reasoning_stream = (!json_mode).then(|| {
        let stream = Arc::new(Mutex::new(ReasoningStream::new()));
        let observed = stream.clone();
        composer.frames().observe(move |frame| {
            observed
                .lock()
                .expect("reasoning stream poisoned")
                .apply(&frame);
        });
        stream
    });
    let before = agent.session().len();
    agent
        .followup(UserMessage::new_text(&task, "user"))
        .map_err(|error| anyhow!(error.to_string()))?;
    // Native wake delivery is asynchronous; wait for the driver to claim the
    // turn before observing quiescence, otherwise initial idle is a false positive.
    let claimed = dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !turn_begun(&agent, before) && composer.last_error().is_none() {
            dsh_prelude::tokio::task::yield_now().await;
        }
    })
    .await;
    if claimed.is_err() {
        return Err(anyhow!(
            "headless-runner: turn driver did not claim the agent within 10 seconds"
        ));
    }
    // Oracle settlement loop: child settlement can wake the parent before the
    // child wait observes it, so quiescence is only final when no subagent tree
    // work was joined, the agent is still idle, and the log did not advance
    // across the check.
    loop {
        agent.when_idle().await;
        let idle_seq = agent.session().len();
        let tree_work = match &services.tree_work {
            Some(service) => service.0.wait_for_tree_work(&agent).await?,
            None => false,
        };
        if tree_work {
            // A settled child's notice wakes the parent asynchronously too.
            let _ = dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(10), async {
                while agent.active_turn().is_none()
                    && agent.inbox_state().has_pending()
                    && composer.last_error().is_none()
                {
                    dsh_prelude::tokio::task::yield_now().await;
                }
            })
            .await;
        }
        if !tree_work
            && matches!(
                agent.status(),
                dsh_core_agent::units::u031b::AgentRuntimeStatus::Idle
            )
            && agent.session().len() == idle_seq
        {
            break;
        }
    }
    if let Some(stream) = &reasoning_stream {
        stream.lock().expect("reasoning stream poisoned").close();
    }
    if let Some(error) = composer.last_error() {
        return Err(anyhow!(error));
    }
    if let Some(persistence) = &services.persistence {
        persistence
            .flush_session(&agent.session())
            .await
            .map_err(|error| anyhow!(error.to_string()))?;
    } else {
        services
            .sessions
            .flush(&agent.session())
            .map_err(|error| anyhow!(error.to_string()))?;
    }
    if let Some(observer_id) = observer_id {
        agent.session().unobserve(observer_id);
    }
    let events = agent
        .session()
        .events_from(first_seq, usize::MAX)
        .iter()
        .map(core_event_json)
        .collect::<Vec<_>>();
    if json_mode {
        let (text, reason) = crate::units::u103a::summarize_events(&events);
        let output = {
            let projection = projection.expect("json mode has projection");
            let mut projection = projection.lock().expect("json projection poisoned");
            projection.finish(&text, reason.as_ref());
            projection.drain_output()
        };
        write_stdout(&output);
        if let Some(reason) = &reason
            && reason.get("kind").and_then(Value::as_str) == Some("error")
        {
            let error = reason.get("error");
            let code = error
                .and_then(|error| error.get("code"))
                .and_then(Value::as_str)
                .unwrap_or("error");
            let message = error
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("unknown error");
            write_stderr(&format!("dsh: {code}: {message}\n"));
        }
        Ok(
            if reason.as_ref().is_some_and(|reason| {
                reason.get("kind").and_then(Value::as_str) == Some("completed")
            }) {
                0
            } else {
                1
            },
        )
    } else {
        let outcome = terminal_exit(&events, false);
        if let Some(stdout) = outcome.stdout_text {
            write_stdout(&stdout);
        }
        if let Some(diagnostic) = outcome.stderr_diagnostic {
            write_stderr(&diagnostic);
        }
        Ok(outcome.exit_code as u8)
    }
}

impl RunServices {
    /// Read the services of a fully loaded application.
    fn read(
        ctx: &Context,
        exit: Arc<AppExit>,
    ) -> Result<(Self, Option<crate::units::u103a::HeadlessStartupValues>)> {
        let services = Self {
            agents: ctx
                .get::<LiveAgentRegistry>("agents")
                .ok_or_else(|| anyhow!("headless-runner requires injected service agents"))?,
            sessions: ctx
                .get::<SessionStore>("sessions")
                .ok_or_else(|| anyhow!("headless-runner requires injected service sessions"))?,
            default_model: ctx
                .get::<AgentDefaultModelConfig>("agentDefaultModel")
                .ok_or_else(|| {
                    anyhow!("headless-runner requires injected service agentDefaultModel")
                })?,
            llm: ctx
                .get::<LlmRuntime>(LLM_RUNTIME_SERVICE_KEY)
                .ok_or_else(|| anyhow!("headless-runner requires the llm service"))?,
            persistence: ctx
                .get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY),
            tools: ctx
                .get::<ToolRegistry>("tools")
                .ok_or_else(|| anyhow!("headless-runner requires the tools service"))?,
            system_prompt: ctx
                .get::<SystemPrompt>("systemPrompt")
                .ok_or_else(|| anyhow!("headless-runner requires the systemPrompt service"))?,
            exit,
            approval: ctx.get::<ApprovalService>("approval"),
            permission_presets: ctx.get::<PermissionPresetService>("permissionPresets"),
            sandbox_policy: ctx.get::<SandboxPolicyService>("sandboxPolicy"),
            tree_work: ctx.get::<HeadlessTreeWorkService>("subagents"),
            js_bridge: ctx
                .get::<dsh_cordis::js_bridge::JsCompatFacade>(
                    dsh_cordis::js_bridge::JS_BRIDGE_SERVICE_KEY,
                )
                .map(|facade| facade.bridge().clone()),
            plan_mode: ctx.get::<PlanModeService>(PLAN_MODE_SERVICE),
            compaction: ctx.get::<CompactionSettings>("compaction"),
            image_offload: ctx.get::<ImageOffloadRecovery>(IMAGE_OFFLOAD_SERVICE),
        };
        let startup = ctx
            .get::<dsh_cordis::js_bridge::JsServiceValue>(
                crate::units::u103a::HEADLESS_STARTUP_SERVICE,
            )
            .map(|values| {
                dsh_prelude::serde_json::from_value::<crate::units::u103a::HeadlessStartupValues>(
                    values.0.clone(),
                )
            })
            .transpose()?;
        Ok((services, startup))
    }
}

struct HeadlessRunnerPlugin {
    config: HeadlessConfig,
}
#[async_trait]
impl Plugin for HeadlessRunnerPlugin {
    fn name(&self) -> &'static str {
        RUNNER_PLUGIN_NAME
    }
    async fn apply(&self, ctx: &Context) -> Result<()> {
        let exit = ctx.get::<AppExit>("appExit").ok_or_else(|| {
            anyhow!("headless-runner: the launcher must provide ctx.appExit before the tree mounts")
        })?;
        let (config, run_ctx) = (self.config.clone(), ctx.clone());
        let task = tokio::spawn(async move {
            // Plugins load side by side. A run that starts earlier misses the
            // tools, prompt sections and model providers still loading.
            if let Some(ready) = run_ctx.get::<AppReady>("appReady")
                && !ready.ready().await
            {
                return;
            }
            match RunServices::read(&run_ctx, exit.clone()) {
                Ok((services, startup)) => run_headless(config, startup, services).await,
                Err(error) => {
                    let json = config.json.unwrap_or_default();
                    let (stdout, stderr) = failure_output(&error.to_string(), json);
                    if let Some(stdout) = stdout {
                        write_stdout(&stdout);
                    }
                    write_stderr(&stderr);
                    exit.0(1);
                }
            }
        });
        let abort = task.abort_handle();
        ctx.effect(move || async move {
            abort.abort();
        })?;
        Ok(())
    }
}
struct HeadlessRunnerFactory([String; 7]);
impl dsh_vendor_loader::units::u101b::NativeFactory for HeadlessRunnerFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }
    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: HeadlessConfig = if config.is_null() {
            HeadlessConfig::default()
        } else {
            dsh_prelude::serde_json::from_value(config)?
        };
        validate_config(&config).map_err(|error| anyhow!(error))?;
        Ok(Arc::new(HeadlessRunnerPlugin { config }))
    }
}
/// Install the production one-shot runner binding.
pub fn register_headless_runner(registry: &mut dsh_vendor_loader::units::u101b::Registry) {
    registry.register_default(
        crate::units::u103a::NAME,
        Arc::new(HeadlessRunnerFactory([
            "headlessStartup".into(),
            "agentDefaultModel".into(),
            "agents".into(),
            "sessions".into(),
            "tools".into(),
            "systemPrompt".into(),
            LLM_RUNTIME_SERVICE_KEY.into(),
        ])),
    );
}

/// Whether a turn runs, or has run since the log held `before` events. A quick
/// one can begin and end between two looks.
fn turn_begun(agent: &dsh_core_agent::Agent, before: usize) -> bool {
    agent.active_turn().is_some()
        || agent.events_from(before).iter().any(|event| event.kind.as_str() == "turn/start")
}

#[cfg(test)]
mod production_path_tests {
    use super::*;
    use dsh_core_agent_loop::{
        Cancellation, Failure, FinishReason, ModelRequest, ModelRoute, ModelStream, PreparedModel,
        StreamChunk, TokenUsage,
    };
    use dsh_prelude::{futures::stream, serde_json::json};

    fn test_services() -> RunServices {
        RunServices {
            agents: Arc::new(LiveAgentRegistry::new()),
            sessions: Arc::new(SessionStore::new()),
            default_model: Arc::new(
                AgentDefaultModelConfig::new(
                    "nvidia-nim",
                    "nvidia/nemotron-3.5-bolt-e4b",
                    None,
                    None,
                )
                .expect("static default model config"),
            ),
            llm: Arc::new(LlmRuntime::new()),
            persistence: None,
            tools: Arc::new(ToolRegistry::new()),
            system_prompt: Arc::new(SystemPrompt::new()),
            exit: Arc::new(AppExit(Arc::new(|_| {}))),
            approval: None,
            permission_presets: None,
            sandbox_policy: None,
            tree_work: None,
            js_bridge: None,
            plan_mode: None,
            compaction: None,
            image_offload: None,
        }
    }

    struct ScriptedModel;
    #[async_trait]
    impl ModelAdapter for ScriptedModel {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(ScriptedPrepared {
                route: route.clone(),
            }))
        }
    }
    struct ScriptedPrepared {
        route: ModelRoute,
    }
    impl PreparedModel for ScriptedPrepared {
        fn route(&self) -> &ModelRoute {
            &self.route
        }
        fn stream(
            self: Box<Self>,
            _request: ModelRequest,
            _signal: Cancellation,
        ) -> Result<ModelStream, Failure> {
            Ok(Box::pin(stream::iter(vec![
                Ok(StreamChunk::TextDelta {
                    index: 0,
                    text: "scripted answer".into(),
                }),
                Ok(StreamChunk::Usage {
                    usage: TokenUsage {
                        input_tokens: 3,
                        output_tokens: 2,
                        total_tokens: Some(5),
                        cache_read_tokens: None,
                        cache_write_tokens: None,
                        reasoning_tokens: None,
                    },
                }),
                Ok(StreamChunk::Finish {
                    reason: FinishReason::Stop,
                    replay_state: None,
                }),
            ])))
        }
    }

    fn inline_task_config() -> HeadlessConfig {
        HeadlessConfig {
            task: Some("Reply with one short sentence.".into()),
            ..HeadlessConfig::default()
        }
    }

    /// Keyless validation of the complete production runner path: session
    /// creation, turn claim, composer streaming, quiescence, flush, and
    /// terminal exit policy, driven by a scripted provider stream.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn scripted_provider_completes_run() {
        let services = test_services();
        let code = run_headless_with_model(
            inline_task_config(),
            None,
            &services,
            Arc::new(ScriptedModel),
        )
        .await
        .expect("headless run completes without runtime failure");
        assert_eq!(code, 0, "completed turn must exit 0");
        let agents = services.agents.list();
        assert_eq!(agents.len(), 1, "exactly one agent owns the run interval");
        let events = agents[0].events();
        let kinds = events
            .iter()
            .map(|event| event.kind.as_str())
            .collect::<Vec<_>>();
        assert!(
            kinds.contains(&"turn/start"),
            "durable turn/start missing: {kinds:?}"
        );
        assert!(
            kinds.contains(&"assistant/message"),
            "durable assistant/message missing: {kinds:?}"
        );
        let terminal = events
            .iter()
            .rev()
            .find(|event| event.kind.as_str() == "turn/end")
            .expect("durable turn/end");
        assert_eq!(
            terminal
                .data
                .get("reason")
                .and_then(|reason| reason.get("kind"))
                .and_then(Value::as_str),
            Some("completed"),
            "terminal reason must be completed: {}",
            terminal.data
        );
        let assistant_text = events
            .iter()
            .filter(|event| event.kind.as_str() == "assistant/message")
            .filter_map(|event| {
                event
                    .data
                    .get("message")
                    .and_then(|message| message.get("content"))
                    .and_then(Value::as_array)
                    .map(|blocks| {
                        blocks
                            .iter()
                            .filter(|block| {
                                block.get("type").and_then(Value::as_str) == Some("text")
                            })
                            .filter_map(|block| block.get("text").and_then(Value::as_str))
                            .collect::<String>()
                    })
            })
            .collect::<String>();
        assert!(
            assistant_text.contains("scripted answer"),
            "final assistant text must carry the provider stream: {assistant_text:?}"
        );
    }

    use dsh_interaction_permission_presets::units::u006b::service::{
        PermissionPresetService, PermissionPresetsConfig,
    };
    use dsh_interaction_permission_presets::units::u006b::session::LiveSessions;
    use dsh_interaction_permission_presets::units::u006b::types::{
        ApprovalPolicy as PresetApprovalPolicy, SandboxMode as PresetSandboxMode,
    };
    use dsh_interaction_user_approval::units::u009c::{ApprovalConfig, ApprovalService};
    use dsh_sandbox_sandbox::units::u110b::SandboxMode;
    use dsh_sandbox_sandbox_policy::units::u106c::service::SandboxPolicyService;
    use dsh_session_session_projection::integration::SessionProjectionRuntime;

    struct NoLiveSessions;
    impl LiveSessions for NoLiveSessions {
        fn get(
            &self,
            _id: &SessionId,
        ) -> Option<
            Arc<dyn dsh_interaction_permission_presets::units::u006b::session::PermissionSession>,
        > {
            None
        }
    }

    fn permission_presets_service() -> Arc<PermissionPresetService> {
        let service = PermissionPresetService::new(
            PermissionPresetsConfig::empty(),
            Some(PresetSandboxMode::WorkspaceWrite),
            Some(PresetApprovalPolicy::Ask),
            Arc::new(NoLiveSessions),
        )
        .expect("schema-default preset composition");
        service
            .activate(&[])
            .expect("activation with no live sessions");
        Arc::new(service)
    }

    fn sandbox_policy_service(roots: &[&str]) -> Arc<SandboxPolicyService> {
        Arc::new(
            SandboxPolicyService::new(
                SandboxMode::WorkspaceWrite,
                "/".into(),
                roots.iter().map(std::path::PathBuf::from).collect(),
                SessionProjectionRuntime::new(),
            )
            .expect("valid sandbox policy service"),
        )
    }

    fn startup_with_roots(roots: &[&str]) -> crate::units::u103a::HeadlessStartupValues {
        crate::units::u103a::HeadlessStartupValues {
            task: Some("Reply with one short sentence.".into()),
            additional_writable_roots: Some(roots.iter().map(|root| (*root).to_owned()).collect()),
            ..crate::units::u103a::HeadlessStartupValues::default()
        }
    }

    /// `--approval-policy` without the approval service fails loud with the
    /// exact oracle message instead of silently running under the wrong policy.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn approval_policy_without_service_fails_loud() {
        let services = test_services();
        let config = HeadlessConfig {
            approval_policy: Some("never".into()),
            ..inline_task_config()
        };
        let error = run_headless_with_model(config, None, &services, Arc::new(ScriptedModel))
            .await
            .expect_err("missing approval service must fail the run");
        assert_eq!(
            error.to_string(),
            "headless --approval-policy requires the approval service"
        );
        assert!(
            services.agents.list().is_empty(),
            "no agent may be created when composition validation fails"
        );
    }

    /// `--approval-policy never` writes the durable session override through
    /// the canonical setter, before the run interval starts.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn approval_policy_writes_durable_override() {
        let mut services = test_services();
        services.approval = Some(Arc::new(ApprovalService::new(ApprovalConfig::default())));
        let config = HeadlessConfig {
            approval_policy: Some("never".into()),
            ..inline_task_config()
        };
        let code = run_headless_with_model(config, None, &services, Arc::new(ScriptedModel))
            .await
            .expect("run completes");
        assert_eq!(code, 0);
        let agents = services.agents.list();
        let events = agents[0].events();
        let policy_event = events
            .iter()
            .find(|event| event.kind.as_str() == "approval/policy")
            .expect("durable approval/policy override");
        assert_eq!(
            policy_event.data.get("policy").and_then(Value::as_str),
            Some("never")
        );
        let turn_start = events
            .iter()
            .position(|event| event.kind.as_str() == "turn/start")
            .expect("turn started");
        let policy_index = events
            .iter()
            .position(|event| event.kind.as_str() == "approval/policy")
            .expect("override event position");
        assert!(
            policy_index < turn_start,
            "the override is applied before the owned run interval"
        );
    }

    /// `--permission-mode` without the permissionPresets service fails loud
    /// with the exact oracle message.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn permission_mode_without_service_fails_loud() {
        let services = test_services();
        let config = HeadlessConfig {
            permission_mode: Some("workspace-write".into()),
            ..inline_task_config()
        };
        let error = run_headless_with_model(config, None, &services, Arc::new(ScriptedModel))
            .await
            .expect_err("missing permissionPresets service must fail the run");
        assert_eq!(
            error.to_string(),
            "headless --permission-mode requires the permissionPresets service"
        );
    }

    /// An unknown preset name is a usage failure before any Session exists —
    /// the oracle resolves the name up front.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn unknown_permission_mode_fails_before_agent_creation() {
        let mut services = test_services();
        services.permission_presets = Some(permission_presets_service());
        let config = HeadlessConfig {
            permission_mode: Some("nonexistent".into()),
            ..inline_task_config()
        };
        let error = run_headless_with_model(config, None, &services, Arc::new(ScriptedModel))
            .await
            .expect_err("unknown preset must fail the run");
        assert!(
            error
                .to_string()
                .contains("permission: unknown preset \"nonexistent\""),
            "unexpected error: {error}"
        );
        assert!(services.agents.list().is_empty());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_turn_that_is_over_already_has_begun() {
        let services = test_services();
        run_headless_with_model(inline_task_config(), None, &services, Arc::new(ScriptedModel))
            .await
            .expect("run completes");
        let agent = services.agents.list()[0].clone();
        assert_eq!(agent.active_turn(), None);
        assert!(turn_begun(&agent, 0));
        assert!(!turn_begun(&agent, agent.session().len()));
    }

    /// `--permission-mode danger-full-access` records the preset selection and
    /// writes each changed knob through its canonical setter.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn permission_mode_applies_preset_knobs() {
        let mut services = test_services();
        services.permission_presets = Some(permission_presets_service());
        let config = HeadlessConfig {
            permission_mode: Some("danger-full-access".into()),
            ..inline_task_config()
        };
        let code = run_headless_with_model(config, None, &services, Arc::new(ScriptedModel))
            .await
            .expect("run completes");
        assert_eq!(code, 0);
        let agents = services.agents.list();
        let kinds = agents[0]
            .events()
            .iter()
            .map(|event| event.kind.as_str().to_owned())
            .collect::<Vec<_>>();
        assert!(kinds.contains(&"permission/preset".to_owned()), "{kinds:?}");
        assert!(kinds.contains(&"sandbox/mode".to_owned()), "{kinds:?}");
        assert!(kinds.contains(&"approval/policy".to_owned()), "{kinds:?}");
    }

    /// `--add-dir` against a composition whose sandbox-policy row does not
    /// include the startup roots fails loud with the exact oracle message —
    /// covering both the missing-service and the missing-root cases.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn add_dir_without_matching_sandbox_policy_fails_loud() {
        for sandbox_policy in [None, Some(sandbox_policy_service(&[]))] {
            let mut services = test_services();
            services.sandbox_policy = sandbox_policy;
            let error = run_headless_with_model(
                inline_task_config(),
                Some(startup_with_roots(&["/extra"])),
                &services,
                Arc::new(ScriptedModel),
            )
            .await
            .expect_err("ungranted --add-dir must fail the run");
            assert_eq!(
                error.to_string(),
                "headless --add-dir requires the sandbox-policy row to include headlessStartup.additionalWritableRoots; check the profile overlays"
            );
        }
    }

    /// `--add-dir` whose roots the composed sandbox policy includes passes the
    /// guard and the run completes.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn add_dir_with_granted_roots_completes() {
        let mut services = test_services();
        services.sandbox_policy = Some(sandbox_policy_service(&["/extra"]));
        let code = run_headless_with_model(
            inline_task_config(),
            Some(startup_with_roots(&["/extra"])),
            &services,
            Arc::new(ScriptedModel),
        )
        .await
        .expect("run completes");
        assert_eq!(code, 0);
    }

    /// The oracle settlement loop: joined subagent tree work forces a fresh
    /// quiescence check instead of settling on the first idle observation.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn tree_work_join_rechecks_quiescence() {
        struct OneShotTreeWork {
            remaining: std::sync::atomic::AtomicUsize,
            calls: std::sync::atomic::AtomicUsize,
        }
        #[async_trait]
        impl HeadlessTreeWork for OneShotTreeWork {
            async fn wait_for_tree_work(
                &self,
                _agent: &Arc<dsh_core_agent::Agent>,
            ) -> Result<bool> {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(self
                    .remaining
                    .try_update(
                        std::sync::atomic::Ordering::SeqCst,
                        std::sync::atomic::Ordering::SeqCst,
                        |left| (left > 0).then(|| left - 1),
                    )
                    .is_ok())
            }
        }
        let mut services = test_services();
        let tree_work = Arc::new(OneShotTreeWork {
            remaining: std::sync::atomic::AtomicUsize::new(1),
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let probe = tree_work.clone();
        services.tree_work = Some(Arc::new(HeadlessTreeWorkService(tree_work)));
        let code = run_headless_with_model(
            inline_task_config(),
            None,
            &services,
            Arc::new(ScriptedModel),
        )
        .await
        .expect("run completes after tree work settles");
        assert_eq!(code, 0);
        assert_eq!(
            probe.calls.load(std::sync::atomic::Ordering::SeqCst),
            2,
            "observed tree work must re-enter the settlement loop exactly once"
        );
    }

    struct ProviderErrorModel;
    #[async_trait]
    impl ModelAdapter for ProviderErrorModel {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(ProviderErrorPrepared {
                route: route.clone(),
            }))
        }
    }
    struct ProviderErrorPrepared {
        route: ModelRoute,
    }
    impl PreparedModel for ProviderErrorPrepared {
        fn route(&self) -> &ModelRoute {
            &self.route
        }
        fn stream(
            self: Box<Self>,
            _request: ModelRequest,
            _signal: Cancellation,
        ) -> Result<ModelStream, Failure> {
            Ok(Box::pin(stream::iter(vec![Err::<StreamChunk, Failure>(
                Failure::new("SERVER", "provider unavailable"),
            )])))
        }
    }

    /// Oracle error-path rule: a provider failure reported at the live boundary
    /// is superseded when the driver commits the terminal `turn/end`. The
    /// runner must surface that durable reason and exit 1, not reject the whole
    /// run as an infrastructure failure before summarizing it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn provider_error_uses_durable_terminal_reason() {
        let services = test_services();
        let code = run_headless_with_model(
            inline_task_config(),
            None,
            &services,
            Arc::new(ProviderErrorModel),
        )
        .await
        .expect("a committed terminal error is still a completed runner operation");
        assert_eq!(code, 1);
        let agent = services.agents.list()[0].clone();
        let terminal = agent
            .events()
            .into_iter()
            .rev()
            .find(|event| event.kind.as_str() == "turn/end")
            .expect("durable terminal");
        assert_eq!(
            terminal
                .data
                .pointer("/reason/kind")
                .and_then(Value::as_str),
            Some("error")
        );
        assert_eq!(
            terminal
                .data
                .pointer("/reason/error/code")
                .and_then(Value::as_str),
            Some("SERVER")
        );
    }

    fn model_selection() -> dsh_core_agent_default_model::units::u041a::ModelSelection {
        dsh_core_agent_default_model::units::u041a::ModelSelection {
            provider: "nvidia-nim".into(),
            model: "nvidia/nemotron-3.5-bolt-e4b".into(),
            reasoning_effort: None,
        }
    }

    fn bare_agent(id: &str) -> Arc<dsh_core_agent::Agent> {
        let mut header = SessionHeader::new(SessionId::from(id), 1);
        header.cwd = Some("/repo".into());
        let session = LiveSession::new(header, Vec::new()).expect("empty live session");
        dsh_core_agent::Agent::compose(session, AgentOptions::default()).expect("agent")
    }

    /// Multi-turn resume fidelity: an unchanged recorded route is not appended
    /// again, while an options-only fallback is not mistaken for a recorded
    /// selection. This is the exact `AgentModel.select` distinction.
    #[test]
    fn resume_model_selection_follows_recorded_selection_noop_rule() {
        let selection = model_selection();
        let fresh = bare_agent("resume-fresh");
        record_resume_model_selection(&fresh, &selection).expect("record first selection");
        assert_eq!(
            fresh
                .events()
                .iter()
                .filter(|event| event.kind.as_str() == "model/selection")
                .count(),
            1,
            "an options-only fallback must not suppress the first durable selection"
        );

        let continuing = bare_agent("resume-continuing");
        continuing
            .append_event(
                "request/header",
                json!({"header":{"config":{"provider":selection.provider.clone(),"model":selection.model.clone()}},"reason":"initial"}),
            )
            .expect("seed request header");
        record_resume_model_selection(&continuing, &selection)
            .expect("unchanged recorded selection");
        assert!(
            continuing
                .events()
                .iter()
                .all(|event| event.kind.as_str() != "model/selection"),
            "an equal recorded selection is a no-op on every later resume"
        );
    }

    struct HangingModel;
    #[async_trait]
    impl ModelAdapter for HangingModel {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(HangingPrepared {
                route: route.clone(),
            }))
        }
    }
    struct HangingPrepared {
        route: ModelRoute,
    }
    impl PreparedModel for HangingPrepared {
        fn route(&self) -> &ModelRoute {
            &self.route
        }
        fn stream(
            self: Box<Self>,
            _request: ModelRequest,
            _signal: Cancellation,
        ) -> Result<ModelStream, Failure> {
            Ok(Box::pin(stream::pending::<
                std::result::Result<StreamChunk, Failure>,
            >()))
        }
    }

    /// Cancelling the runner future drops the composer, whose drop cancels the
    /// active driver. The turn must settle as a durable abort rather than leak
    /// a running driver after the owner disappears.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancelling_runner_aborts_owned_turn() {
        let services = test_services();
        let agents = services.agents.clone();
        let run = tokio::spawn(async move {
            run_headless_with_model(
                inline_task_config(),
                None,
                &services,
                Arc::new(HangingModel),
            )
            .await
        });
        dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                if agents.list().first().is_some_and(|agent| {
                    agent
                        .events()
                        .iter()
                        .any(|event| event.kind.as_str() == "turn/start")
                }) {
                    break;
                }
                dsh_prelude::tokio::task::yield_now().await;
            }
        })
        .await
        .expect("hanging turn starts");
        run.abort();
        let joined = dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(2), run)
            .await
            .expect("aborted runner joins promptly");
        assert!(joined.expect_err("aborted task").is_cancelled());
        dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                if agents.list().first().is_some_and(|agent| {
                    agent
                        .events()
                        .iter()
                        .any(|event| event.kind.as_str() == "turn/end")
                }) {
                    break;
                }
                dsh_prelude::tokio::task::yield_now().await;
            }
        })
        .await
        .expect("cancelled turn settles durably");
        let terminal = agents.list()[0]
            .events()
            .into_iter()
            .rev()
            .find(|event| event.kind.as_str() == "turn/end")
            .expect("terminal abort");
        assert_eq!(
            terminal
                .data
                .pointer("/reason/kind")
                .and_then(Value::as_str),
            Some("aborted"),
            "terminal payload: {}",
            terminal.data
        );
    }

    /// Live NVIDIA NIM validation of the complete production runner path with
    /// the real model adapter. Run explicitly with:
    /// `NVIDIA_NIM_API_KEY=... cargo test -p dsh-bundle-headless live_nim -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "live NVIDIA NIM validation; requires NVIDIA_NIM_API_KEY and network access"]
    async fn live_nim_headless_runner_completes_run() {
        assert!(
            std::env::var("NVIDIA_NIM_API_KEY").is_ok(),
            "NVIDIA_NIM_API_KEY is required for this live validation"
        );
        let services = test_services();
        let code = run_headless_inner(inline_task_config(), None, &services)
            .await
            .expect("headless run completes without runtime failure");
        assert_eq!(code, 0, "completed NIM turn must exit 0");
        let agents = services.agents.list();
        assert_eq!(agents.len(), 1, "exactly one agent owns the run interval");
        let events = agents[0].events();
        let kinds = events
            .iter()
            .map(|event| event.kind.as_str())
            .collect::<Vec<_>>();
        println!("durable event kinds: {kinds:?}");
        assert!(
            kinds.contains(&"assistant/message"),
            "NIM turn committed no assistant message: {kinds:?}"
        );
        let terminal = events
            .iter()
            .rev()
            .find(|event| event.kind.as_str() == "turn/end")
            .expect("durable turn/end");
        assert_eq!(
            terminal
                .data
                .get("reason")
                .and_then(|reason| reason.get("kind"))
                .and_then(Value::as_str),
            Some("completed"),
            "terminal reason must be completed: {}",
            terminal.data
        );
    }

    /// Parent-run live validation for the oracle context-injection lane. This
    /// uses the real NIM adapter and production runner turn composition while a
    /// worker-resident listener supplies catalog/time rows through the same
    /// oracle `agent/pre-step` bridge plane used by the legacy plugins. Run:
    /// `NVIDIA_NIM_API_KEY=... cargo test -p dsh-bundle-headless live_nim_context_injection_rows -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "live NVIDIA NIM validation; requires NVIDIA_NIM_API_KEY, Node.js, and network access"]
    async fn live_nim_context_injection_rows_commit_in_oracle_order() {
        assert!(
            std::env::var("NVIDIA_NIM_API_KEY").is_ok(),
            "NVIDIA_NIM_API_KEY is required for this live validation"
        );
        let dir = std::env::temp_dir().join(format!(
            "dsh-live-context-injection-{}",
            dsh_prelude::uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("fixture directory");
        let plugin_path = dir.join("context-fixture.mjs");
        std::fs::write(
            &plugin_path,
            r#"
export const name = 'live-context-injection-fixture';
export function apply(ctx) {
  ctx.systemPrompt.context({ name: 'fixture-runtime', order: 0, text: 'fixture runtime context' });
  ctx.on('agent/pre-step', async ({ turn, step }, next) => {
    const decision = await next();
    if (decision.kind !== 'enter') return decision;
    const row = (kind, form, extra = {}) => ({
      id: `${kind}-${turn}-${step}`, role: 'user',
      content: [{ type: 'text', text: `${kind} fixture` }],
      source: { kind, form, ...extra },
    });
    decision.messages.push(row('skill-catalog', 'catalog', { entries: [{ name: 'fixture-skill', description: 'fixture' }] }));
    decision.messages.push(row('time-context', 'snapshot', { sections: [{ name: 'time-context', text: 'time fixture' }] }));
    return decision;
  });
}
"#,
        )
        .expect("write fixture plugin");
        let bridge: Arc<dyn dsh_cordis::js_bridge::JsBridge> =
            Arc::new(dsh_cordis::js_bridge::NodeJsBridge::default());
        bridge
            .activate_plugin(
                &dsh_cordis::js_bridge::JsPluginSpec::new(
                    "live-context-fixture",
                    plugin_path.to_string_lossy().to_string(),
                ),
                &dsh_cordis::js_bridge::EvalScope {
                    service_names: vec!["systemPrompt".into()],
                    ..Default::default()
                },
            )
            .await
            .expect("activate fixture");
        let mut services = test_services();
        services.js_bridge = Some(bridge.clone());
        let code = run_headless_inner(inline_task_config(), None, &services)
            .await
            .expect("headless run completes without runtime failure");
        assert_eq!(code, 0, "completed NIM turn must exit 0");
        let rows = services.agents.list()[0]
            .events()
            .iter()
            .filter(|event| event.kind == "user/message")
            .filter_map(|event| {
                event
                    .data
                    .pointer("/source/kind")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>();
        assert!(
            rows.windows(4).any(|window| {
                window.iter().map(String::as_str).eq([
                    "user",
                    "runtime-context",
                    "skill-catalog",
                    "time-context",
                ])
            }),
            "oracle rows missing or out of order: {rows:?}"
        );
        bridge.shutdown().await.expect("bridge shutdown");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Parent-run live negative path: NIM rejects an impossible deployment and
    /// the runner must still finish normally with exit 1 and a durable error
    /// terminal. This catches regressions that treat product model failure as
    /// an infrastructure failure. Run with the same environment as the smoke.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "live NVIDIA NIM validation; requires NVIDIA_NIM_API_KEY and network access"]
    async fn live_nim_headless_runner_error_path_exits_one() {
        assert!(
            std::env::var("NVIDIA_NIM_API_KEY").is_ok(),
            "NVIDIA_NIM_API_KEY is required for this live validation"
        );
        let mut services = test_services();
        services.default_model = Arc::new(
            AgentDefaultModelConfig::new(
                "nvidia-nim",
                "definitely/not-a-real-nim-deployment",
                None,
                None,
            )
            .expect("static default model config"),
        );
        let code = run_headless_inner(inline_task_config(), None, &services)
            .await
            .expect("provider failure reaches a durable terminal");
        assert_eq!(code, 1, "model failure is a product-visible failed run");
        let terminal = services.agents.list()[0]
            .events()
            .into_iter()
            .rev()
            .find(|event| event.kind.as_str() == "turn/end")
            .expect("durable turn/end");
        assert_eq!(
            terminal
                .data
                .pointer("/reason/kind")
                .and_then(Value::as_str),
            Some("error")
        );
    }
}
