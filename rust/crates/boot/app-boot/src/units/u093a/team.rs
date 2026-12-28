//! Native Agent Teams: the shared task board of a subagent tree, its tools and
//! guidance, and the `agentTeam` client view.
//!
//! Everything reads the `team/mode` and `team/task` events of the root Session.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_agent::{Agent, AgentLifecycleEdge, LiveAgentRegistry};
use dsh_core_scope::units::u041a::{PRESET_REGISTRATION_SCOPE_SERVICE, ScopeKey};
use dsh_core_system_prompt::units::u042a::{
    AssembleContext, ContributionText, PromptSection, SystemPrompt, section_order,
};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::{
    ContentBlock, HarnessError, ToolDefinition, ToolOutputDefinition,
};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{self, Value, json};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::{
    ProjectionEvent, SessionLogOffset, SessionProjection,
};
use dsh_team_agent_team::units::u041c::{
    self as domain, TeamAgent, TeamError, TeamEvent, TeamJournal, TeamJournalBackend,
    TeamProjection, TeamProjectionState, TeamService, TeamState, TeamSubagents, TeamTaskEventData,
    TeamTaskSnapshot, empty_team_state, team_projection_apply, team_projection_view,
};
use dsh_team_tool_agent_team::units::u041c as tool;

use super::subagent_service::NativeSubagentService;
use super::{NativeFactory, Registry};

#[path = "team_tasks.rs"]
mod team_tasks;

const SERVICE_PLUGIN: &str = "@deepseek-ai/dsh-agent-team";
const TOOL_PLUGIN: &str = "@deepseek-ai/dsh-tool-agent-team";
const SERVICE: &str = "agentTeams";

pub const TEAM_PROJECTION_KEY: &str = "agentTeam";
/// Must follow `stateVersion` of the TypeScript definition.
const TEAM_STATE_VERSION: u32 = 7;

/// Registry adapter of the Agent Teams projection.
pub struct TeamProjectionUnit;

fn state_of(value: &Value) -> TeamProjectionState {
    serde_json::from_value(value.clone()).expect("validated team state")
}

fn failed(state: &TeamProjectionState, message: String) -> TeamProjectionState {
    let mut next = state.clone();
    next.failure.get_or_insert(message);
    next
}

fn apply(state: &TeamProjectionState, event: &ProjectionEvent) -> TeamProjectionState {
    let invalid = || format!("persisted Agent Teams {} payload is invalid", event.kind);
    match event.kind.as_str() {
        "team/mode" => match event.data["enabled"].as_bool() {
            Some(enabled) => team_projection_apply(
                state,
                &TeamEvent::Mode {
                    seq: event.seq,
                    enabled,
                },
            ),
            None => failed(state, invalid()),
        },
        "team/task" if state.failure.is_none() => {
            let (Some(version), Some(team_id)) = (
                event.data["version"].as_u64(),
                event.data["teamId"].as_str(),
            ) else {
                return failed(state, invalid());
            };
            // Another Team's tasks, or a version this build cannot read, are
            // settled by the fold before the task itself is decoded.
            if team_id != state.id {
                return state.clone();
            }
            if version != 2 {
                return failed(
                    state,
                    format!("unsupported Agent Teams event version {version}"),
                );
            }
            match serde_json::from_value::<TeamTaskSnapshot>(event.data["task"].clone()) {
                Ok(task) => team_projection_apply(
                    state,
                    &TeamEvent::Task {
                        data: TeamTaskEventData {
                            version,
                            team_id,
                            task: &task,
                        },
                    },
                ),
                Err(_) => failed(state, invalid()),
            }
        }
        _ => state.clone(),
    }
}

impl SessionProjection for TeamProjectionUnit {
    fn id(&self) -> &str {
        TEAM_PROJECTION_KEY
    }

    fn version(&self) -> u32 {
        TEAM_STATE_VERSION
    }

    fn initial_state(&self) -> Value {
        json!(empty_team_state("", 0))
    }

    fn init(&self, header: &Value, inherited_event_count: SessionLogOffset) -> Value {
        json!(empty_team_state(
            header["id"].as_str().unwrap_or_default(),
            inherited_event_count,
        ))
    }

    fn apply(&self, state: &Value, event: &ProjectionEvent) -> Value {
        if !matches!(event.kind.as_str(), "team/mode" | "team/task") {
            return state.clone();
        }
        json!(apply(&state_of(state), event))
    }

    fn validate_state(&self, state: &Value) -> bool {
        serde_json::from_value::<TeamProjectionState>(state.clone()).is_ok()
    }

    fn validate_view(&self, view: &Value) -> bool {
        serde_json::from_value::<TeamProjection>(view.clone()).is_ok()
    }

    fn has_wire_view(&self) -> bool {
        true
    }

    fn wire_view(&self, state: &Value) -> Option<Value> {
        Some(json!(team_projection_view(&state_of(state))))
    }
}

/// The saved state of one live root Session.
fn root_state(agent: &Agent, projections: &SessionProjectionRuntime) -> TeamProjectionState {
    projections
        .facade_of(&agent.id())
        .and_then(|session| {
            projections
                .registry()
                .state_of(TEAM_PROJECTION_KEY, session.as_ref())
        })
        .map_or_else(
            || empty_team_state(agent.id().as_str(), 0),
            |state| state_of(&state),
        )
}

/// Record a root Session's selection. A repeated selection appends nothing.
///
/// Returns the `(code, message)` of a refused write. The caller flushes.
pub fn select_mode(
    agent: &Arc<Agent>,
    projections: &SessionProjectionRuntime,
    enabled: bool,
) -> Result<(), (&'static str, String)> {
    if agent.is_subagent() {
        return Err((
            "TEAM_LEAD_REQUIRED",
            "change Team mode from the root Session".to_owned(),
        ));
    }
    let current = root_state(agent, projections).enabled == Some(true);
    if current != enabled {
        agent
            .append_event("team/mode", json!({ "enabled": enabled }))
            .map_err(|error| ("agentTeams/set-enabled-failed", error.to_string()))?;
    }
    Ok(())
}

/// Team mode is on in a new root Session that has not chosen yet.
fn select_default(agent: &Arc<Agent>, projections: &SessionProjectionRuntime) {
    let own = agent.events_from(agent.inherited_event_count().get() as usize);
    // Opening a stored Session marks its log, also an empty one, which `is_new` calls new.
    let reopened = !agent.header().is_seeded
        && own.first().is_some_and(|event| event.kind == "session/end-seed");
    if !agent.is_new()
        || reopened
        || agent.is_subagent()
        || own.iter().any(|event| event.kind == "team/mode")
    {
        return;
    }
    if let Err((code, message)) = select_mode(agent, projections, true) {
        dsh_prelude::tracing::warn!(%code, %message, "Agent Teams was not switched on in a new session");
    }
}

/// Agent identity handed to the Team domain.
struct Member(String);

impl TeamAgent for Member {
    fn id(&self) -> String {
        self.0.clone()
    }
}

struct Host {
    agents: Arc<LiveAgentRegistry>,
    subagents: Arc<NativeSubagentService>,
    projections: Arc<SessionProjectionRuntime>,
}

impl Host {
    fn live(&self, id: &str) -> Option<Arc<Agent>> {
        self.agents.get(&id.to_owned().into())
    }

    /// Root of a live tree member.
    fn root(&self, id: &str) -> Result<Arc<Agent>, String> {
        self.live(id)
            .ok_or_else(|| "subagent tree access requires the exact live caller".to_owned())
            .and_then(|agent| self.subagents.root_of(agent))
    }
}

#[async_trait]
impl TeamSubagents for Host {
    /// Callers pass [`TeamRuntime::member`] first, so a missing root can only
    /// mean that the tree closed meanwhile; the journal then refuses the write.
    fn root_of(&self, caller: &dyn TeamAgent) -> Arc<dyn TeamAgent> {
        let id = caller.id();
        Arc::new(Member(
            self.root(&id).map_or(id, |root| root.id().to_string()),
        ))
    }

    fn self_name(&self, agent: &dyn TeamAgent) -> String {
        let id = agent.id();
        match self
            .subagents
            .children_snapshot()
            .into_iter()
            .find(|link| link.child_id == id)
        {
            Some(link) => link.path.unwrap_or(id),
            None => "lead".to_owned(),
        }
    }

    async fn continuable_descendants(
        &self,
        root_id: &str,
    ) -> Result<Vec<(String, Option<String>)>, TeamError> {
        let rows = self
            .subagents
            .list_descendants(root_id)
            .await
            .map_err(|message| TeamError::new(message, "TEAM_MEMBER_NOT_FOUND"))?;
        Ok(rows
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| row["mode"] == "continuable")
            .filter_map(|row| {
                Some((
                    row["id"].as_str()?.to_owned(),
                    row["path"].as_str().map(str::to_owned),
                ))
            })
            .collect())
    }
}

#[async_trait]
impl TeamJournalBackend for Host {
    fn state(&self, root: &dyn TeamAgent) -> Result<TeamState, TeamError> {
        let agent = self.live(&root.id()).ok_or_else(closed)?;
        let state = root_state(&agent, &self.projections);
        match state.failure.clone() {
            Some(failure) => Err(TeamError::new(failure, "TEAM_STATE_CORRUPT")),
            None => Ok(state.team_state()),
        }
    }

    async fn append_and_flush(
        &self,
        root: &dyn TeamAgent,
        task: &TeamTaskSnapshot,
    ) -> Result<(), TeamError> {
        let agent = self.live(&root.id()).ok_or_else(closed)?;
        agent
            .append_event(
                "team/task",
                json!({ "version": 2, "teamId": root.id(), "task": task }),
            )
            .map_err(|error| TeamError::new(error.to_string(), "TEAM_TASK_APPEND_FAILED"))?;
        match self.subagents.flush(&agent).await {
            Ok(true) => Ok(()),
            Ok(false) | Err(_) => Err(TeamError::new(
                format!(
                    "task \"{}\" revision {} is visible, but persistence was not confirmed; read the task before retrying",
                    task.id, task.revision
                ),
                "TEAM_TASK_PERSISTENCE_UNCONFIRMED",
            )),
        }
    }
}

fn closed() -> TeamError {
    TeamError::new("the Team root is no longer live", "TEAM_ROOT_UNAVAILABLE")
}

/// The `agentTeams` service.
pub struct TeamRuntime {
    host: Arc<Host>,
    service: TeamService,
}

impl TeamRuntime {
    /// Whether the agent's tree uses Agent Teams. An agent without a live root
    /// has none.
    fn enabled(&self, agent: &Agent) -> bool {
        self.host
            .root(agent.id().as_str())
            .is_ok_and(|root| root_state(&root, &self.host.projections).enabled == Some(true))
    }

    fn member(&self, caller: &tool::TeamCaller) -> Result<Arc<dyn TeamAgent>, tool::FacadeError> {
        self.host
            .root(caller.id.as_str())
            .map_err(|message| tool::FacadeError::subagent("UNAUTHORIZED", message))?;
        Ok(Arc::new(Member(caller.id.to_string())))
    }
}

fn refused(error: TeamError) -> tool::FacadeError {
    tool::FacadeError::team(error.code, error.message)
}

/// Both crates declare the service's public task view.
fn task_view(view: domain::TeamTaskView) -> tool::TeamTaskView {
    serde_json::to_value(view)
        .and_then(serde_json::from_value)
        .expect("task views share their wire form")
}

fn task_ids(ids: Option<Vec<tool::TeamTaskId>>) -> Option<Vec<String>> {
    ids.map(|ids| ids.into_iter().map(|id| id.0).collect())
}

#[async_trait]
impl tool::AgentTeamsFacade for TeamRuntime {
    fn is_enabled(&self, caller: &tool::TeamCaller) -> Result<bool, tool::FacadeError> {
        let member = self.member(caller)?;
        self.service.is_enabled(&member).map_err(refused)
    }

    async fn create_task(
        &self,
        caller: &tool::TeamCaller,
        request: tool::CreateTeamTaskRequest,
        signal: Option<&dyn tool::CancellationSignal>,
    ) -> Result<tool::TeamTaskView, tool::FacadeError> {
        let cancelled = || signal.is_some_and(|signal| signal.is_cancelled());
        let member = self.member(caller)?;
        let request = domain::CreateTeamTaskRequest {
            subject: request.subject,
            description: request.description,
            blocked_by: task_ids(request.blocked_by).unwrap_or_default(),
            write_scopes: request.write_scopes.unwrap_or_default(),
        };
        self.service
            .create_task(&member, &request, &cancelled)
            .await
            .map(task_view)
            .map_err(refused)
    }

    fn list_tasks(
        &self,
        caller: &tool::TeamCaller,
    ) -> Result<Vec<tool::TeamTaskView>, tool::FacadeError> {
        let member = self.member(caller)?;
        self.service
            .list_tasks(&member)
            .map(|tasks| tasks.into_iter().map(task_view).collect())
            .map_err(refused)
    }

    fn get_task(
        &self,
        caller: &tool::TeamCaller,
        id: &tool::TeamTaskId,
    ) -> Result<tool::TeamTaskView, tool::FacadeError> {
        let member = self.member(caller)?;
        self.service
            .get_task(&member, id.as_str())
            .map(task_view)
            .map_err(refused)
    }

    async fn update_task(
        &self,
        caller: &tool::TeamCaller,
        request: tool::UpdateTeamTaskRequest,
        signal: Option<&dyn tool::CancellationSignal>,
    ) -> Result<tool::TeamTaskView, tool::FacadeError> {
        let cancelled = || signal.is_some_and(|signal| signal.is_cancelled());
        use domain::TeamTaskAction as Next;
        let member = self.member(caller)?;
        let request = domain::UpdateTeamTaskRequest {
            task_id: request.task_id.0,
            expected_revision: request.expected_revision,
            action: Some(match request.action {
                tool::TeamTaskAction::Claim => Next::Claim,
                tool::TeamTaskAction::Release => Next::Release,
                tool::TeamTaskAction::Edit => Next::Edit,
                tool::TeamTaskAction::SetDependencies => Next::SetDependencies,
                tool::TeamTaskAction::Complete => Next::Complete,
                tool::TeamTaskAction::Reopen => Next::Reopen,
                tool::TeamTaskAction::Reassign => Next::Reassign,
                tool::TeamTaskAction::Delete => Next::Delete,
            }),
            subject: request.subject,
            description: request.description,
            blocked_by: task_ids(request.blocked_by),
            write_scopes: request.write_scopes,
            owner: request.owner.map(|id| id.0),
        };
        self.service
            .update_task(&member, &request, &cancelled)
            .await
            .map(task_view)
            .map_err(refused)
    }
}

#[async_trait]
impl tool::SubagentsFacade for TeamRuntime {
    async fn resolve_name(
        &self,
        caller: &tool::TeamCaller,
        name: &str,
        _signal: Option<&dyn tool::CancellationSignal>,
    ) -> Result<tool::SessionId, tool::FacadeError> {
        let agent = self.host.live(caller.id.as_str()).ok_or_else(|| {
            tool::FacadeError::subagent("UNAUTHORIZED", "the calling agent is no longer live")
        })?;
        self.host
            .subagents
            .resolve_name(agent, name)
            .await
            .map(tool::SessionId)
            .map_err(|message| tool::FacadeError::subagent("AGENT_NAME_NOT_FOUND", message))
    }
}

pub(super) fn register(registry: &mut Registry) {
    registry.register_default(
        SERVICE_PLUGIN,
        Arc::new(ServiceFactory(
            ["agents", "subagents.runtime", "sessionProjectionRuntime"].map(str::to_owned),
        )),
    );
    registry.register_default(
        TOOL_PLUGIN,
        Arc::new(ToolFactory(
            ["agents", "tools", "systemPrompt", SERVICE].map(str::to_owned),
        )),
    );
}

fn required<T: Send + Sync + 'static>(ctx: &Context, key: &'static str) -> Result<Arc<T>> {
    ctx.get(key)
        .ok_or_else(|| anyhow!("Agent Teams requires {key}"))
}

struct ServiceFactory([String; 3]);

impl NativeFactory for ServiceFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let max_tasks = match config.get("maxTasks") {
            None | Some(Value::Null) => domain::DEFAULT_MAX_TASKS,
            Some(value) => value
                .as_u64()
                .filter(|limit| *limit > 0)
                .and_then(|limit| usize::try_from(limit).ok())
                .ok_or_else(|| anyhow!("agent-team: maxTasks must be a positive safe integer"))?,
        };
        let default_enabled = match &config["defaultEnabled"] {
            Value::Null => false,
            Value::Bool(enabled) => *enabled,
            _ => return Err(anyhow!("agent-team: defaultEnabled must be a boolean")),
        };
        Ok(Arc::new(ServicePlugin { max_tasks, default_enabled }))
    }
}

struct ServicePlugin {
    max_tasks: usize,
    default_enabled: bool,
}

#[async_trait]
impl Plugin for ServicePlugin {
    fn name(&self) -> &'static str {
        SERVICE_PLUGIN
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let projections = required::<SessionProjectionRuntime>(ctx, "sessionProjectionRuntime")?;
        projections
            .register_projection(Arc::new(TeamProjectionUnit))
            .map_err(|error| anyhow!(error))?;
        let host = Arc::new(Host {
            agents: required(ctx, "agents")?,
            subagents: required(ctx, "subagents.runtime")?,
            projections,
        });
        let service = TeamService::new(
            Arc::new(TeamJournal::new(host.clone())),
            host.clone(),
            self.max_tasks,
            self.default_enabled,
        )?;
        let runtime = Arc::new(TeamRuntime { host, service });
        let (team, lifetime) = (Arc::downgrade(&runtime), ctx.cancellation());
        runtime.host.agents.observe_lifecycle(move |agent, edge| {
            if edge == AgentLifecycleEdge::Created
                && !lifetime.is_cancelled()
                && let Some(team) = team.upgrade()
                && team.service.default_enabled()
            {
                select_default(agent, &team.host.projections);
            }
        });
        ctx.provide(SERVICE, runtime.clone())?;
        use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade};
        if let Some(facade) = ctx.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) {
            facade.bridge().add_host_service_handler(Arc::new(TeamModeHandler {
                runtime: Arc::downgrade(&runtime),
                lifetime: ctx.cancellation(),
                aborted: Default::default(),
            }));
        }
        Ok(())
    }
}

// A retired provider must not retain the tree or intercept its replacement's calls.
struct TeamModeHandler {
    runtime: std::sync::Weak<TeamRuntime>,
    lifetime: dsh_cordis::Cancellation,
    aborted: team_tasks::Aborted,
}

#[async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for TeamModeHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        match self.runtime.upgrade() {
            Some(runtime) if !self.lifetime.is_cancelled() => {
                runtime.write_task(service, params, &self.aborted).await
            }
            _ => Ok(None),
        }
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if !service.starts_with("agentTeams/") || self.lifetime.is_cancelled() {
            return None;
        }
        let runtime = self.runtime.upgrade()?;
        if service == "agentTeams/setEnabled" {
            return Some(runtime.set_worker_mode(params));
        }
        runtime.read_tasks(service, params, &self.aborted)
    }
}

impl TeamRuntime {
    /// Whether the root Sessions created from now on start in Team mode.
    pub fn set_default_enabled(&self, enabled: bool) {
        self.service.set_default_enabled(enabled);
    }

    // Commit before returning to the plugin. Persistence belongs to the subsequent
    // async sessions.flush, never to the blocking channel.
    fn set_worker_mode(&self, params: &Value) -> Result<Value, String> {
        let stale = || json!({
            "code": "UNAUTHORIZED", "message": "subagent tree access requires the exact live caller"
        }).to_string();
        let id = params["agentId"].as_str().ok_or_else(stale)?;
        let scope = params["scopeKey"].as_str().ok_or_else(stale)?;
        let agent = self.host.live(id)
            .filter(|agent| !agent.is_disposed() && agent.scope_key().id().to_string() == scope)
            .ok_or_else(stale)?;
        let root = self.host.subagents.root_of(agent.clone()).map_err(|_| stale())?;
        if !Arc::ptr_eq(&root, &agent) || agent.is_subagent() {
            return Err(json!({
                "code": "TEAM_LEAD_REQUIRED", "message": "change Team mode from the root Session"
            }).to_string());
        }
        let enabled = params["enabled"].as_bool().ok_or("expected a boolean Team selection")?;
        let from = params["from"].as_u64().and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n <= agent.event_count()).ok_or_else(stale)?;
        let _attached = self.host.projections.facade_of(&agent.id())
            .filter(|facade| facade.session().object_id() == agent.session().object_id())
            .ok_or_else(stale)?;
        select_mode(&agent, &self.host.projections, enabled)
            .map_err(|(code, message)| json!({"code": code, "message": message}).to_string())?;
        Ok(json!({
            "events": agent.events_from(from),
            "inheritedEventCount": agent.inherited_event_count().get(),
        }))
    }
}

struct ToolFactory([String; 4]);

impl NativeFactory for ToolFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        tool::apply_config_value(Some(&config).filter(|config| !config.is_null()))
            .map_err(|error| anyhow!(error.message()))?;
        Ok(Arc::new(ToolPlugin))
    }
}

struct ToolPlugin;

#[async_trait]
impl Plugin for ToolPlugin {
    fn name(&self) -> &'static str {
        TOOL_PLUGIN
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let agents = required::<LiveAgentRegistry>(ctx, "agents")?;
        let tools = required::<ToolRegistry>(ctx, "tools")?;
        let prompt = required::<SystemPrompt>(ctx, "systemPrompt")?;
        let runtime = required::<TeamRuntime>(ctx, SERVICE)?;
        let scope = ctx
            .get::<ScopeKey>(PRESET_REGISTRATION_SCOPE_SERVICE)
            .as_deref()
            .copied();
        let policy = runtime.clone();
        let mut section = PromptSection::static_text(
            tool::TEAM_POLICY_SECTION,
            section_order(tool::TEAM_POLICY_ORDER_KEY).expect("team policy has an order"),
            "",
        );
        section.text = ContributionText::Dynamic(Arc::new(move |context: &AssembleContext| {
            let enabled = context
                .scope
                .and_then(|scope| agents.get_by_scope(scope))
                .is_some_and(|agent| policy.enabled(&agent));
            Ok(if enabled { tool::TEAM_POLICY } else { "" }.to_owned())
        }));
        section.retirement = Some(tool::TEAM_POLICY_RETIREMENT.to_owned());
        prompt.section(ctx, scope, section)?;
        let dispatcher = tool::TeamToolDispatcher::new(runtime.clone(), runtime.clone());
        for team_tool in tool::conditional_tools(dispatcher) {
            let spec = team_tool.spec();
            let available = runtime.clone();
            let condition =
                tools.register_condition(spec.name, move |agent| available.enabled(agent));
            let registration =
                tools.register_in_context(ctx, Arc::new(definition(spec, team_tool)))?;
            ctx.effect(move || async move {
                drop((registration, condition));
            })?;
        }
        Ok(())
    }
}

/// Turn the per-property `required: true` of `defineTool` value schemas into
/// the `required` list of their object.
fn json_schema(mut schema: Value) -> Value {
    if let Some(items) = schema.get_mut("items") {
        *items = json_schema(items.take());
    }
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        let mut required = Vec::new();
        for (name, property) in properties {
            if property
                .as_object_mut()
                .and_then(|property| property.remove("required"))
                == Some(Value::Bool(true))
            {
                required.push(name.clone());
            }
            *property = json_schema(property.take());
        }
        if !required.is_empty() {
            schema["required"] = json!(required);
        }
    }
    schema
}

fn definition(spec: tool::TeamToolSpec, team_tool: tool::ConditionalTeamTool) -> ToolDefinition {
    let concurrency_safe = spec.concurrency_safe;
    ToolDefinition {
        name: spec.name.to_owned(),
        description: spec.description.to_owned(),
        parameters: spec
            .parameters
            .as_object()
            .expect("team parameters object")
            .clone(),
        defer_loading: None,
        timeout_ms: None,
        output: ToolOutputDefinition {
            schema: json_schema(spec.output_schema),
            render: Arc::new(|_, value| {
                Ok(vec![ContentBlock::Text {
                    text: tool::render_json_value(value),
                    extra: Default::default(),
                }])
            }),
            presentation_meta: None,
        },
        execute: Arc::new(move |args, exec| {
            let team_tool = team_tool.clone();
            Box::pin(async move {
                let caller = exec
                    .agent
                    .as_ref()
                    .map(|agent| tool::TeamCaller::new(agent.id().to_string()));
                team_tool
                    .execute_value(caller.as_ref(), args, None)
                    .await
                    .map_err(|error| {
                        let code = error.code().unwrap_or("TOOL_ARGS_INVALID").to_owned();
                        HarnessError::harness(error.message(), code)
                    })
            })
        }),
        project_content: None,
        finalize_content: None,
        is_concurrency_safe: concurrency_safe
            .then(|| Arc::new(|_: &Value| true) as Arc<dyn Fn(&Value) -> bool + Send + Sync>),
        present_call: None,
        present_result: None,
    }
}

#[cfg(test)]
#[path = "../../../../../cordis/src/js_bridge/node_worker/tests/service_probes/team_mode_host.rs"]
mod team_mode_host;

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, seq: u64, data: Value) -> ProjectionEvent {
        serde_json::from_value(
            json!({ "kind": kind, "type": kind, "seq": seq, "time": 0, "data": data }),
        )
        .expect("projection event")
    }

    fn task(revision: u64) -> Value {
        json!({
            "version": 2, "teamId": "root",
            "task": {
                "id": "task-1", "revision": revision, "subject": "Read the code",
                "description": "All of it", "status": "pending", "blockedBy": [], "writeScopes": [],
            },
        })
    }

    #[test]
    fn mode_and_tasks_reach_the_client_view() {
        let unit = TeamProjectionUnit;
        let mut state = unit.init(&json!({ "id": "root" }), 0);
        assert_eq!(
            unit.wire_view(&state),
            Some(json!({ "enabled": false, "tasks": [] }))
        );
        state = unit.apply(&state, &event("team/mode", 0, json!({ "enabled": true })));
        state = unit.apply(&state, &event("team/task", 1, task(1)));
        assert!(unit.validate_state(&state));
        let view = unit.wire_view(&state).expect("view");
        assert_eq!(view["enabled"], true);
        assert_eq!(view["tasks"][0]["ready"], true);
        assert!(unit.validate_view(&view));
    }

    #[test]
    fn inherited_modes_and_other_teams_are_ignored() {
        let unit = TeamProjectionUnit;
        let state = unit.init(&json!({ "id": "fork" }), 5);
        let state = unit.apply(&state, &event("team/mode", 2, json!({ "enabled": true })));
        let state = unit.apply(&state, &event("team/task", 3, task(1)));
        assert_eq!(
            unit.wire_view(&state),
            Some(json!({ "enabled": false, "tasks": [] }))
        );
    }

    #[test]
    fn an_unreadable_task_keeps_the_board_and_names_the_failure() {
        let unit = TeamProjectionUnit;
        let state = unit.init(&json!({ "id": "root" }), 0);
        let state = unit.apply(&state, &event("team/task", 0, task(1)));
        let state = unit.apply(
            &state,
            &event("team/task", 1, json!({ "version": 2, "teamId": "root" })),
        );
        let view = unit.wire_view(&state).expect("view");
        assert_eq!(view["tasks"].as_array().map(Vec::len), Some(1));
        assert!(
            view["failure"]
                .as_str()
                .is_some_and(|text| text.contains("team/task"))
        );
    }

    /// The default can change while the app runs. It is for new main chats that
    /// have not chosen themselves.
    #[tokio::test]
    async fn the_default_of_the_moment_is_for_new_main_chats() {
        use dsh_api_session_controller::units::u002::composer::TurnCompositionServices;
        use dsh_core::session_header::{SessionHeader, SessionOrigin};
        use dsh_core_agent::units::u031b::AgentOptions;
        use dsh_core_agent_loop::{Cancellation, Failure, ModelAdapter, ModelRoute, PreparedModel};
        use dsh_session_session_persistence::SessionPersistenceRuntime;
        use dsh_session_session_persistence_jsonl::JsonlCompression;
        use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;

        struct NoModel;

        #[async_trait]
        impl ModelAdapter for NoModel {
            async fn prepare(
                &self,
                _: &ModelRoute,
                _: &Cancellation,
            ) -> Result<Box<dyn PreparedModel>, Failure> {
                unreachable!("no turn runs")
            }
        }

        struct Provide(SessionPersistenceRuntime, Arc<SessionProjectionRuntime>);

        #[async_trait]
        impl Plugin for Provide {
            fn name(&self) -> &'static str {
                "test-services"
            }

            async fn apply(&self, ctx: &Context) -> Result<()> {
                let agents = self.0.agents();
                let turns =
                    TurnCompositionServices::new(Arc::new(NoModel), Arc::new(ToolRegistry::new()));
                let subagents =
                    NativeSubagentService::new(agents.clone(), self.0.clone(), turns, 3, 4);
                ctx.provide("agents", Arc::new(agents))?;
                ctx.provide("subagents.runtime", subagents)?;
                ctx.provide("sessionProjectionRuntime", self.1.clone())?;
                Ok(())
            }
        }

        let root = tempfile::tempdir().unwrap();
        let storage = SessionPersistenceRuntime::new(Arc::new(
            JsonlSessionPersistence::open_root(root.path(), JsonlCompression::None).unwrap(),
        ));
        let projections = SessionProjectionRuntime::new();
        storage.install_projection_runtime(projections.clone());
        let mut profile = dsh_cordis::Runtime::new();
        profile.mount(&Provide(storage.clone(), projections)).await.unwrap();
        let plugin = ServiceFactory(Default::default()).create(json!({ "maxTasks": 2 })).unwrap();
        profile.mount(plugin.as_ref()).await.unwrap();
        let team = profile.get::<TeamRuntime>(SERVICE).unwrap();
        let agents = storage.agents();
        let start = async |id: &str, origin: Option<SessionOrigin>, own: Option<bool>| {
            let mut header = SessionHeader::new(id.into(), 0);
            header.origin = origin;
            let session = storage.create_session(header).await.unwrap();
            let agent = agents.activate(session, AgentOptions::default());
            if let Some(enabled) = own {
                agent.as_ref().unwrap().append_event("team/mode", json!({ "enabled": enabled })).unwrap();
            }
            agent.unwrap()
        };
        let modes = |agent: &Arc<Agent>| {
            let events = agent.events().into_iter().filter(|event| event.kind == "team/mode");
            events.map(|event| event.data["enabled"].clone()).collect::<Vec<_>>()
        };

        let off = start("off", None, None).await;
        assert!(modes(&off).is_empty());
        let chosen = start("chosen", None, Some(false)).await;
        team.set_default_enabled(true);
        assert_eq!(modes(&start("on", None, None).await), [json!(true)]);
        assert!(modes(&start("child", Some(SessionOrigin::Subagent), None).await).is_empty());
        // Chats from before the change keep what they had when they open again.
        off.append_event("permission/preset", json!({ "preset": "auto" })).unwrap();
        for (agent, kept) in [(off, vec![]), (chosen, vec![json!(false)])] {
            let id = agent.id();
            agents.dispose_if_same(&agent);
            storage.close_session(&id).await.unwrap();
            let session = storage.resume_session(&id).await.unwrap();
            assert_eq!(modes(&agents.activate(session, AgentOptions::default()).unwrap()), kept);
        }
        team.set_default_enabled(false);
        assert!(modes(&start("later", None, None).await).is_empty());
    }

    #[test]
    fn task_schemas_are_plain_json_schema() {
        for spec in tool::tool_specs() {
            let schema = json_schema(spec.output_schema);
            dsh_core_tools::units::u022a::assert_supported_json_schema(&schema)
                .expect("supported output schema");
            let row = schema["properties"]["tasks"]["items"].clone();
            let task = if row.is_null() { schema } else { row };
            assert!(
                task["required"]
                    .as_array()
                    .is_some_and(|names| names.contains(&json!("id")))
            );
        }
    }
}
