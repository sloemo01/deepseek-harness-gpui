mod worker;

use super::{NativeFactory, Registry};
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_core::ids::SessionId as CoreSessionId;
use dsh_core_agent::live::{
    Agent, AgentLifecycleEdge, InboxNotification, LiveAgentRegistry, UserMessage,
};
use dsh_core_session::units::u023a::SessionEventPublication;
use dsh_core_system_prompt::units::u042a::{PromptSection, SystemPrompt};
use dsh_core_tools::units::u022a::TOOL_REGISTRATION_SCOPE_SERVICE;
use dsh_core_tools::units::u022b::{ContentBlock, HarnessError, ToolDefinition, tool_args_error};
use dsh_jobs_jobs_local::units::u039c::{
    self as jobs_local, Config as JobsConfig, JobEvent as LocalEvent, JobEventFilter, JobHooks,
    JobId, JobOwner, JobSpec, LocalJobRegistry, ScopeGraph, ScopeKey, ScopeParentResolver,
    SessionId,
};
use dsh_jobs_tool_jobs::units::u037b::{
    self as tj, AgentToken, Config as ToolConfig, JobChannel, JobChunk, JobOutputCoords, JobRead,
    JobSettleCause, JobStatus, JobView, JobsFacade, KillOutcome, KillResult as ToolKillResult,
    ResolvedConfig, SettledEvent, ToolJobsController, ToolJobsEvent,
};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::{Value, json},
    tokio,
    uuid::Uuid,
};
use dsh_preset_agent_preset_registry::units::u103b::AgentPresetRegistry;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

type InboxClaimedCallback = Arc<dyn Fn(AgentToken, bool) + Send + Sync>;

struct InboxClaimedObserver {
    scope: Option<ScopeKey>,
    callback: InboxClaimedCallback,
}

static NEXT_INBOX_CLAIMED_OBSERVER: AtomicU64 = AtomicU64::new(1);

/// Exact registration returned for one wake-budget observer.
pub struct InboxClaimedSubscription {
    observers: Arc<Mutex<HashMap<u64, Arc<InboxClaimedObserver>>>>,
    id: u64,
    active: AtomicBool,
}

impl InboxClaimedSubscription {
    pub fn dispose(&self) {
        if self.active.swap(false, Ordering::SeqCst) {
            self.observers
                .lock()
                .expect("inbox claimed observers poisoned")
                .remove(&self.id);
        }
    }
}

/// `ctx.jobs`: the oracle-local registry plus the exact live-agent owner
/// adapter. Jobs state itself is never copied into this adapter.
pub struct JobsService {
    registry: LocalJobRegistry,
    agents: Option<Arc<LiveAgentRegistry>>,
    services: Option<WeakServices>,
    /// Set by `bind_agents`; guards the one-time lifecycle subscription.
    bound: AtomicBool,
    me: std::sync::OnceLock<Weak<Self>>,
    owners: Mutex<HashMap<String, JobOwner>>,
    inbox_claimed_observers: Arc<Mutex<HashMap<u64, Arc<InboxClaimedObserver>>>>,
}

impl std::fmt::Debug for JobsService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobsService").finish_non_exhaustive()
    }
}

impl JobsService {
    fn new(
        config: JobsConfig,
        agents: Option<Arc<LiveAgentRegistry>>,
        services: Option<WeakServices>,
    ) -> std::result::Result<Self, jobs_local::JobError> {
        Ok(Self {
            registry: LocalJobRegistry::with_owner_directory(
                config,
                Some(jobs_local::OwnerDirectory::new()),
                ScopeGraph::new(),
                Arc::new(|message| dsh_prelude::tracing::warn!("{message}")),
            )?,
            agents,
            services,
            bound: AtomicBool::new(false),
            me: std::sync::OnceLock::new(),
            owners: Mutex::new(HashMap::new()),
            inbox_claimed_observers: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    /// Subscribe to exact-agent inbox claims under `scope` (`None` for an
    /// unscoped/global listener). The adapter owns one agent-local fanout per
    /// live agent; each plugin registration remains independently disposable
    /// even though the agent observer itself is agent-lifetime.
    pub fn observe_inbox_claimed(
        &self,
        scope: Option<ScopeKey>,
        observer: impl Fn(AgentToken, bool) + Send + Sync + 'static,
    ) -> InboxClaimedSubscription {
        let id = NEXT_INBOX_CLAIMED_OBSERVER.fetch_add(1, Ordering::Relaxed);
        self.inbox_claimed_observers
            .lock()
            .expect("inbox claimed observers poisoned")
            .insert(
                id,
                Arc::new(InboxClaimedObserver {
                    scope,
                    callback: Arc::new(observer),
                }),
            );
        InboxClaimedSubscription {
            observers: self.inbox_claimed_observers.clone(),
            id,
            active: AtomicBool::new(true),
        }
    }

    /// The live-agent registry, resolved at call time like the oracle's
    /// `ctx.get('agents')` so plugin application order does not matter.
    fn live_agents(&self) -> Option<Arc<LiveAgentRegistry>> {
        self.agents.clone().or_else(|| {
            self.services
                .as_ref()
                .and_then(|services| services.get::<LiveAgentRegistry>("agents"))
        })
    }

    fn bind_agents(self: &Arc<Self>) {
        let _ = self.me.set(Arc::downgrade(self));
        let Some(agents) = self.live_agents() else {
            return;
        };
        if self.bound.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak: Weak<Self> = Arc::downgrade(self);
        agents.observe_lifecycle(move |agent, edge| {
            let Some(service) = weak.upgrade() else {
                return;
            };
            match edge {
                AgentLifecycleEdge::Created => {
                    service.register_agent(agent);
                }
                AgentLifecycleEdge::Disposed => {
                    service
                        .registry
                        .scope_graph()
                        .unbind_scope_parent(ScopeKey::from_raw(agent.scope_key().id()));
                    let owner = service
                        .owners
                        .lock()
                        .expect("jobs owners poisoned")
                        .remove(agent.id().as_str());
                    if let Some(owner) = owner {
                        let registry = service.registry.clone();
                        tokio::spawn(async move { registry.dispose_owner(&owner).await });
                    }
                }
            }
        });
        for agent in agents.list() {
            self.register_agent(&agent);
        }
    }

    fn register_agent(&self, agent: &Arc<Agent>) -> Option<JobOwner> {
        let key = agent.id().as_str().to_owned();
        if let Some(owner) = self.owners.lock().expect("jobs owners poisoned").get(&key) {
            return Some(owner.clone());
        }
        let raw_scope = agent.scope_key().id();
        let owner_scope = ScopeKey::from_raw(raw_scope);
        if let Some(services) = &self.services {
            let services = services.clone();
            let resolve_parent: ScopeParentResolver = Arc::new(move || {
                services
                    .get::<AgentPresetRegistry>("agentPresets")
                    .and_then(|presets| presets.generation_key_for_scope(raw_scope))
                    .map(ScopeKey::from_raw)
            });
            self.registry
                .scope_graph()
                .bind_dynamic_scope_parent(owner_scope, resolve_parent)
                .expect("agent execution scopes are unique and bind exactly once");
        }
        let observers = self.inbox_claimed_observers.clone();
        let graph = self.registry.scope_graph();
        let agent_token = AgentToken(raw_scope);
        agent.observe_inbox(move |notification| {
            let InboxNotification::Claimed { message, .. } = notification else {
                return;
            };
            let source_is_user = message.as_value()["source"]["kind"].as_str() == Some("user");
            let observers: Vec<Arc<InboxClaimedObserver>> = observers
                .lock()
                .expect("inbox claimed observers poisoned")
                .values()
                .cloned()
                .collect();
            let chain = graph.scope_chain_of(Some(owner_scope));
            for observer in observers {
                if observer.scope.is_some_and(|scope| !chain.contains(&scope)) {
                    continue;
                }
                (observer.callback)(agent_token, source_is_user);
            }
        });
        let append_agent = agent.clone();
        let owner = JobOwner::new(
            SessionId::from(agent.session().id().as_str()),
            Some(owner_scope),
            Arc::new(move |kind, data| {
                append_agent
                    .append_event(&kind, data)
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            }),
        );
        if self.registry.register_owner(owner.clone()).is_ok() {
            self.owners
                .lock()
                .expect("jobs owners poisoned")
                .insert(key, owner.clone());
            Some(owner)
        } else {
            self.owners
                .lock()
                .expect("jobs owners poisoned")
                .get(&key)
                .cloned()
        }
    }

    pub fn registry(&self) -> &LocalJobRegistry {
        &self.registry
    }

    /// Connect the registry to the live agents and register `owner`'s.
    fn ready(&self, owner: Option<&str>) {
        if !self.bound.load(Ordering::SeqCst)
            && let Some(me) = self.me.get().and_then(Weak::upgrade)
        {
            me.bind_agents();
        }
        if let (Some(owner), Some(agents)) = (owner, self.live_agents())
            && let Some(agent) = agents.get(&CoreSessionId::from(owner))
        {
            self.register_agent(&agent);
        }
    }

    pub fn start(&self, spec: JobSpec) -> std::result::Result<JobId, jobs_local::JobError> {
        self.ready(spec.owner.as_ref().map(SessionId::as_str));
        self.registry.start(spec)
    }
}

fn caller(exec: &dsh_core_tools::units::u022b::ToolRunContext) -> Option<String> {
    exec.agent
        .as_ref()
        .map(|agent| agent.session().id().as_str().to_owned())
}

fn sid(caller: Option<&str>) -> Option<SessionId> {
    caller.map(SessionId::from)
}

fn jid(id: &str) -> JobId {
    JobId::from(id)
}

fn local_error(error: jobs_local::JobError) -> HarnessError {
    HarnessError {
        message: error.message,
        code: error.code.map(|code| code.as_str().to_owned()),
        name: Some(error.name.to_owned()),
        reason: None,
    }
}

fn convert_status(status: jobs_local::JobStatus) -> JobStatus {
    match status {
        jobs_local::JobStatus::Running => JobStatus::Running,
        jobs_local::JobStatus::Stopping => JobStatus::Stopping,
        jobs_local::JobStatus::Completed => JobStatus::Completed,
        jobs_local::JobStatus::Killed => JobStatus::Killed,
        jobs_local::JobStatus::Failed => JobStatus::Failed,
    }
}

fn convert_view(view: jobs_local::JobView) -> JobView {
    JobView {
        id: view.id.as_str().to_owned(),
        kind: view.kind,
        label: view.label,
        owner: view.owner.map(|owner| owner.as_str().to_owned()),
        output_limit_bytes: view.output_limit_bytes,
        status: convert_status(view.status),
        attached: view.attached,
        progress: view.progress,
        detail: view.detail,
        exit_code: view.exit_code.map(|code| code as i64),
        started_at: view.started_at as f64,
        finished_at: view.finished_at.map(|at| at as f64),
        output: JobOutputCoords {
            total: view.output.total,
            earliest: view.output.earliest,
            spill_paths: view.output.spill_paths,
        },
    }
}

fn convert_read(read: jobs_local::JobRead) -> JobRead {
    JobRead {
        chunks: read
            .chunks
            .into_iter()
            .map(|chunk| JobChunk {
                at: chunk.at,
                text: chunk.text,
                channel: match chunk.channel {
                    None => None,
                    Some(jobs_local::JobChannel::Stdout) => Some(JobChannel::Stdout),
                    Some(jobs_local::JobChannel::Stderr) => Some(JobChannel::Stderr),
                    Some(jobs_local::JobChannel::Log) => Some(JobChannel::Log),
                },
                gap_before: chunk.gap_before,
            })
            .collect(),
        lossy: read.lossy,
        result: read.result,
        job: convert_view(read.job),
    }
}

fn convert_event(event: LocalEvent) -> ToolJobsEvent {
    match event {
        LocalEvent::Removed { job } => ToolJobsEvent::Removed {
            job: convert_view(job),
        },
        LocalEvent::Settled {
            job,
            cause,
            awaited,
        } => ToolJobsEvent::Settled(SettledEvent {
            job: convert_view(job),
            cause: match cause {
                jobs_local::JobSettleCause::Producer => JobSettleCause::Producer,
                jobs_local::JobSettleCause::Kill => JobSettleCause::Kill,
                jobs_local::JobSettleCause::Teardown => JobSettleCause::Teardown,
            },
            awaited,
        }),
        _ => ToolJobsEvent::Other,
    }
}

struct ComposedJobsFacade(Arc<JobsService>);

impl ComposedJobsFacade {
    fn list_sync(&self, caller: Option<&str>) -> Vec<JobView> {
        self.0
            .registry
            .list(sid(caller).as_ref())
            .into_iter()
            .map(convert_view)
            .collect()
    }
}

#[async_trait]
impl JobsFacade for ComposedJobsFacade {
    async fn read(&self, id: &str, caller: Option<&str>) -> std::result::Result<JobRead, String> {
        self.0
            .registry
            .read(&jid(id), sid(caller).as_ref())
            .map(convert_read)
            .map_err(|error| error.message)
    }

    async fn get(&self, id: &str, caller: Option<&str>) -> std::result::Result<JobView, String> {
        self.0
            .registry
            .get(&jid(id), sid(caller).as_ref())
            .map(convert_view)
            .map_err(|error| error.message)
    }

    async fn list(&self, caller: Option<&str>) -> Vec<JobView> {
        self.0
            .registry
            .list(sid(caller).as_ref())
            .into_iter()
            .map(convert_view)
            .collect()
    }

    async fn kill(&self, id: &str, caller: Option<&str>, reason: Option<&str>) -> ToolKillResult {
        match self
            .0
            .registry
            .kill(&jid(id), sid(caller).as_ref(), reason.map(str::to_owned))
        {
            Ok(jobs_local::KillResult::Requested) => ToolKillResult::Requested,
            _ => ToolKillResult::AlreadyFinished,
        }
    }

    async fn wait(
        &self,
        id: &str,
        timeout_ms: f64,
        caller: Option<&str>,
    ) -> std::result::Result<JobView, String> {
        self.0
            .registry
            .wait(&jid(id), timeout_ms, sid(caller).as_ref())
            .await
            .map(convert_view)
            .map_err(|error| error.message)
    }
}

struct JobsLocalFactory;

impl NativeFactory for JobsLocalFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: JobsConfig = dsh_prelude::serde_json::from_value(config)
            .map_err(|error| anyhow!("invalid jobs-local config: {error}"))?;
        // Construction of the registry performs the oracle resolve-time validation.
        Ok(Arc::new(JobsLocalPlugin(config)))
    }
}

struct JobsLocalPlugin(JobsConfig);

#[async_trait]
impl Plugin for JobsLocalPlugin {
    fn name(&self) -> &'static str {
        "@deepseek-ai/dsh-jobs-local"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let agents = ctx.get::<LiveAgentRegistry>("agents");
        let service = Arc::new(
            JobsService::new(self.0, agents, Some(ctx.weak_services()))
                .map_err(|error| anyhow!(error.message))?,
        );
        service.bind_agents();
        ctx.provide("jobs", service.clone())?;
        worker::install(ctx, &service)?;
        ctx.effect(move || async move {
            service.registry.dispose_all().await;
        })?;
        Ok(())
    }
}

struct ToolJobsFactory;

impl NativeFactory for ToolJobsFactory {
    fn required_services(&self) -> &[String] {
        static REQUIRED: std::sync::LazyLock<Vec<String>> =
            std::sync::LazyLock::new(|| vec!["tools".into(), "jobs".into(), "systemPrompt".into()]);
        &REQUIRED
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let raw: ToolConfig = dsh_prelude::serde_json::from_value(config)
            .map_err(|error| anyhow!("invalid tool-jobs config: {error}"))?;
        let config = raw.resolve();
        tj::validate_config(&config).map_err(|error| anyhow!(error))?;
        Ok(Arc::new(ToolJobsPlugin(config)))
    }
}

struct ToolJobsPlugin(ResolvedConfig);

#[async_trait]
impl Plugin for ToolJobsPlugin {
    fn name(&self) -> &'static str {
        "@deepseek-ai/dsh-tool-jobs"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let tools = ctx
            .get::<dsh_core_tools::units::u022a::ToolRegistry>("tools")
            .ok_or_else(|| anyhow!("tools service is unavailable"))?;
        let jobs = ctx
            .get::<JobsService>("jobs")
            .ok_or_else(|| anyhow!("jobs service is unavailable"))?;
        let prompts = ctx
            .get::<SystemPrompt>("systemPrompt")
            .ok_or_else(|| anyhow!("systemPrompt service is unavailable"))?;

        let tool_scope = ctx
            .get::<dsh_core_scope::units::u041a::ScopeKey>(TOOL_REGISTRATION_SCOPE_SERVICE)
            .as_deref()
            .copied();
        let routing_scope = tool_scope.map(|scope| ScopeKey::from_raw(scope.id()));
        let controller_registration = jobs
            .registry
            .attach_controller(routing_scope, tj::CONTROLLER_NAME);
        ctx.effect(move || async move {
            controller_registration.dispose();
        })?;

        let mut section = PromptSection::static_text(
            tj::SYSTEM_PROMPT_SECTION,
            prompts
                .get_section_order(tj::SYSTEM_PROMPT_ORDER_KEY)
                .ok_or_else(|| anyhow!("TOOL_JOBS section order is unavailable"))?,
            tj::SYSTEM_PROMPT_TEXT,
        );
        section.retirement = Some(tj::SYSTEM_PROMPT_RETIREMENT.into());
        prompts
            .section(ctx, tool_scope, section)
            .map_err(|error| anyhow!(error.to_string()))?;

        let shared: tj::SharedController = Arc::new(Mutex::new(ToolJobsController::new(self.0)));
        let inbox_claimed = jobs.observe_inbox_claimed(routing_scope, {
            let shared = shared.clone();
            move |agent, source_is_user| {
                shared
                    .lock()
                    .expect("jobs controller poisoned")
                    .on_inbox_claimed(agent, source_is_user);
            }
        });
        ctx.effect(move || async move {
            inbox_claimed.dispose();
        })?;
        if let Some(plane) = ctx.get::<dsh_cordis::EventPlane>(dsh_cordis::EVENT_PLANE_SERVICE_KEY)
        {
            plane
                .event::<SessionEventPublication>("session/event")
                .on(ctx, false, {
                    let shared = shared.clone();
                    move |publication: &SessionEventPublication| {
                        if publication.event.kind != "user/message"
                            || publication.event.data["source"]["kind"].as_str()
                                != Some("tool-jobs")
                        {
                            return Ok(());
                        }
                        if let Some(message_id) = publication.event.data["id"].as_str() {
                            shared
                                .lock()
                                .expect("jobs controller poisoned")
                                .on_user_message_logged(
                                    publication.session.id().as_str(),
                                    message_id,
                                );
                        }
                        Ok(())
                    }
                })?;
        }
        let subscription = jobs.registry.subscribe(
            routing_scope,
            JobEventFilter::OwnersScope,
            Arc::new({
                let jobs = jobs.clone();
                let shared = shared.clone();
                move |event| {
                    let jobs = jobs.clone();
                    let shared = shared.clone();
                    tokio::spawn(async move {
                        let settled = {
                            shared
                                .lock()
                                .expect("jobs controller poisoned")
                                .handle_event(&convert_event(event))
                        };
                        if let Some(settled) = settled {
                            deliver_settlement(jobs, shared, settled).await;
                        }
                    });
                }
            }),
        );
        ctx.effect(move || async move {
            subscription.dispose();
        })?;

        let facade = ComposedJobsFacade(jobs.clone());
        let registrations = [
            tools
                .register_in_context(
                    ctx,
                    Arc::new(job_output_tool(facade.clone(), shared.clone(), self.0)?),
                )
                .map_err(|error| anyhow!(error.message))?,
            tools
                .register_in_context(ctx, Arc::new(job_list_tool(facade.clone())?))
                .map_err(|error| anyhow!(error.message))?,
            tools
                .register_in_context(ctx, Arc::new(job_kill_tool(facade, shared)?))
                .map_err(|error| anyhow!(error.message))?,
        ];
        ctx.effect(move || async move {
            drop(registrations);
        })?;
        Ok(())
    }
}

fn blocks(rendered: Vec<Value>) -> std::result::Result<Vec<ContentBlock>, HarnessError> {
    Ok(rendered
        .into_iter()
        .filter_map(|value| value["text"].as_str().map(str::to_owned))
        .map(ContentBlock::text_block)
        .collect())
}

fn finalize_with_output_limit(
    tool_name: &'static str,
    jobs: ComposedJobsFacade,
) -> Arc<dsh_core_tools::units::u022b::FinalizeContentFn> {
    Arc::new(move |exec, result| {
        let job_id = exec.arguments["job_id"].as_str();
        let caller = caller(exec);
        let cap = tj::visible_output_limit(tool_name, job_id, || jobs.list_sync(caller.as_deref()));
        let content = result
            .content
            .iter()
            .map(dsh_prelude::serde_json::to_value)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|error| HarnessError::type_error(error.to_string()))?;
        let value = if tool_name == tj::JOB_OUTPUT && !result.is_error {
            result.value.as_ref().and_then(|value| {
                let text = value["text"].as_str()?;
                let job = dsh_prelude::serde_json::from_value(value["job"].clone()).ok()?;
                Some((text.to_owned(), job))
            })
        } else {
            None
        };
        let finalized = tj::finalize_job_content(
            tool_name,
            result.is_error,
            value.as_ref().map(|(text, job)| (text.as_str(), job)),
            &content,
            cap,
        );
        finalized.map(blocks).transpose()
    })
}

fn output_tool_error(error: tj::ToolArgsError) -> HarnessError {
    tool_args_error(&error.0)
}

fn job_output_tool(
    jobs: ComposedJobsFacade,
    controller: tj::SharedController,
    config: ResolvedConfig,
) -> std::result::Result<ToolDefinition, HarnessError> {
    let finalize = finalize_with_output_limit(tj::JOB_OUTPUT, jobs.clone());
    dsh_core_tools::units::u022b::define_tool(dsh_core_tools::units::u022b::DefineToolOptions {
        name: tj::JOB_OUTPUT.into(),
        description: tj::JOB_OUTPUT_DESCRIPTION.into(),
        parameters: tj::job_output_parameters(),
        output_schema: tj::job_output_output_schema(),
        render: Arc::new(|_args, value| {
            let text = value["text"].as_str().unwrap_or_default();
            let job: tj::PublicJobSnapshot =
                dsh_prelude::serde_json::from_value(value["job"].clone())
                    .map_err(|error| HarnessError::type_error(error.to_string()))?;
            blocks(tj::render_job_output_output(text, &job))
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: Some(Arc::new(|_| true)),
        execute: Arc::new(move |args, exec| {
            let jobs = jobs.clone();
            let controller = controller.clone();
            Box::pin(async move {
                let parsed = tj::parse_job_output_args(&args).map_err(output_tool_error)?;
                let caller = caller(&exec);
                let mut release = tj::WaitRelease::Uninterrupted;
                if parsed.wait {
                    let timeout = tj::clamp_timeout(&config, parsed.timeout_ms);
                    let signal = exec.signal();
                    let agent = exec.agent.clone();
                    let wait = tj::run_job_output_wait(
                        &jobs,
                        &controller,
                        &parsed.job_id,
                        timeout,
                        caller.as_deref(),
                        move || {
                            agent.as_ref().is_some_and(|agent| {
                                agent.inbox_state().next_step.iter().any(|message| {
                                    message.as_value()["source"]["kind"].as_str() == Some("user")
                                })
                            })
                        },
                    );
                    tokio::pin!(wait);
                    release = tokio::select! {
                        result = &mut wait => result.map_err(|message| HarnessError::type_error(message))?,
                        () = signal.wait() => return Err(HarnessError::named("AbortError", "aborted", "ABORTED")),
                    };
                }
                let read = jobs
                    .read(&parsed.job_id, caller.as_deref())
                    .await
                    .map_err(HarnessError::type_error)?;
                let (value, withdrawal, suppressed) = {
                    let mut guard = controller.lock().expect("jobs controller poisoned");
                    tj::finish_job_output(&mut guard, &read, release)
                };
                if let Some((owner, message_id)) = withdrawal
                    && let Some(agent) = &exec.agent
                    && agent.session().id().as_str() == owner
                {
                    let _ = agent.remove_inbox_message(&message_id);
                }
                if let Some(settled) = suppressed {
                    tokio::spawn(deliver_settlement(
                        jobs.0.clone(),
                        controller.clone(),
                        settled,
                    ));
                }
                dsh_prelude::serde_json::to_value(json!({"text": value.text, "job": value.job}))
                    .map_err(|error| HarnessError::type_error(error.to_string()))
            })
        }),
        project_content: None,
        finalize_content: Some(finalize),
        present_call: None,
        present_result: None,
    })
}

impl Clone for ComposedJobsFacade {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

fn job_list_tool(jobs: ComposedJobsFacade) -> std::result::Result<ToolDefinition, HarnessError> {
    dsh_core_tools::units::u022b::define_tool(dsh_core_tools::units::u022b::DefineToolOptions {
        name: tj::JOB_LIST.into(),
        description: tj::JOB_LIST_DESCRIPTION.into(),
        parameters: tj::job_list_parameters(),
        output_schema: tj::job_list_output_schema(),
        render: Arc::new(|_args, value| {
            let jobs: Vec<tj::PublicJobSnapshot> =
                dsh_prelude::serde_json::from_value(value.clone())
                    .map_err(|error| HarnessError::type_error(error.to_string()))?;
            blocks(tj::render_job_list_output(&jobs))
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: Some(Arc::new(|_| true)),
        execute: Arc::new(move |_args, exec| {
            let jobs = jobs.clone();
            Box::pin(async move {
                let rows = tj::execute_job_list(&jobs, caller(&exec).as_deref()).await;
                dsh_prelude::serde_json::to_value(rows)
                    .map_err(|error| HarnessError::type_error(error.to_string()))
            })
        }),
        project_content: None,
        finalize_content: None,
        present_call: None,
        present_result: None,
    })
}

fn job_kill_tool(
    jobs: ComposedJobsFacade,
    controller: tj::SharedController,
) -> std::result::Result<ToolDefinition, HarnessError> {
    let finalize = finalize_with_output_limit(tj::JOB_KILL, jobs.clone());
    dsh_core_tools::units::u022b::define_tool(dsh_core_tools::units::u022b::DefineToolOptions {
        name: tj::JOB_KILL.into(),
        description: tj::JOB_KILL_DESCRIPTION.into(),
        parameters: tj::job_kill_parameters(),
        output_schema: tj::job_kill_output_schema(),
        render: Arc::new(|_args, value| {
            let outcome = if value["outcome"].as_str() == Some("already-finished") {
                KillOutcome::AlreadyFinished
            } else {
                KillOutcome::CancellationRequested
            };
            let job: tj::PublicJobSnapshot =
                dsh_prelude::serde_json::from_value(value["job"].clone())
                    .map_err(|error| HarnessError::type_error(error.to_string()))?;
            blocks(tj::render_job_kill_output(outcome, &job))
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: Some(Arc::new(|_| false)),
        execute: Arc::new(move |args, exec| {
            let jobs = jobs.clone();
            let controller = controller.clone();
            Box::pin(async move {
                let (id, reason) = tj::parse_job_kill_args(&args).map_err(output_tool_error)?;
                let caller = caller(&exec);
                let requested = jobs.kill(&id, caller.as_deref(), reason.as_deref()).await;
                if requested == ToolKillResult::Requested {
                    controller
                        .lock()
                        .expect("jobs controller poisoned")
                        .record_model_kill(&id);
                }
                let job = jobs
                    .get(&id, caller.as_deref())
                    .await
                    .map_err(HarnessError::type_error)?;
                let value = tj::JobKillValue {
                    outcome: match requested {
                        ToolKillResult::AlreadyFinished => KillOutcome::AlreadyFinished,
                        ToolKillResult::Requested => KillOutcome::CancellationRequested,
                    },
                    job: tj::public_job(&job),
                };
                dsh_prelude::serde_json::to_value(
                    json!({"outcome": value.outcome.as_str(), "job": value.job}),
                )
                .map_err(|error| HarnessError::type_error(error.to_string()))
            })
        }),
        project_content: None,
        finalize_content: Some(finalize),
        present_call: None,
        present_result: None,
    })
}

async fn deliver_settlement(
    jobs: Arc<JobsService>,
    controller: tj::SharedController,
    event: SettledEvent,
) {
    if event.cause == JobSettleCause::Teardown {
        return;
    }
    let Some(owner) = event.job.owner.clone() else {
        return;
    };
    // Resolved now, not captured at apply: the agent registry may be
    // provided after this plugin, and a settlement is never delivered then.
    let Some(agents) = jobs.live_agents() else {
        return;
    };
    let Some(agent) = agents.get(&CoreSessionId::from(owner.as_str())) else {
        return;
    };
    let held = if controller
        .lock()
        .expect("jobs controller poisoned")
        .should_hold_read(&event)
    {
        let facade = ComposedJobsFacade(jobs.clone());
        facade
            .read(&event.job.id, Some(owner.as_str()))
            .await
            .ok()
            .map(|read| tj::read_body(&read).0)
    } else {
        None
    };
    let idle = agent.inbox_state().next_turn.is_empty() && agent.inbox_state().next_step.is_empty();
    let message_id = Uuid::new_v4().to_string();
    let plan = controller
        .lock()
        .expect("jobs controller poisoned")
        .plan_delivery(
            &event,
            AgentToken(agent.scope_key().id()),
            Some(idle),
            held,
            &message_id,
        );
    let tj::SettlementPlan::Deliver(delivery) = plan else {
        return;
    };
    let Ok(message) = UserMessage::from_value(json!({
        "id": message_id,
        "role": "user",
        "content": [{"type":"text","text":delivery.text}],
        "source": {"kind":"tool-jobs","form":"notice","summary":delivery.summary},
    })) else {
        return;
    };
    let _ = match delivery.kind {
        tj::DeliveryKind::Followup => agent.followup(message),
        tj::DeliveryKind::Inject => agent.inject(message),
    };
}

pub fn register_jobs_factories(registry: &mut Registry) {
    registry.register_default("@deepseek-ai/dsh-jobs-local", Arc::new(JobsLocalFactory));
    registry.register_default("@deepseek-ai/dsh-tool-jobs", Arc::new(ToolJobsFactory));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn inbox_claim_observer_is_scoped_exactly_and_disposable() {
        use dsh_core::session_header::SessionHeader;
        use dsh_core_agent::live::InboxTarget;
        use dsh_core_agent::units::u031b::AgentOptions;

        let agents = Arc::new(LiveAgentRegistry::new());
        let service =
            Arc::new(JobsService::new(Default::default(), Some(agents.clone()), None).unwrap());
        service.bind_agents();
        let execution_scope = dsh_core_scope::units::u041a::ScopeKey::new();
        let session = dsh_core_session::units::u023a::LiveSession::new(
            SessionHeader::new(CoreSessionId::from("agent-a"), 1),
            vec![],
        )
        .unwrap();
        let agent = agents
            .activate_with_scope(session, AgentOptions::default(), execution_scope)
            .unwrap();
        let exact = ScopeKey::from_raw(execution_scope.id());
        let foreign = ScopeKey::new();
        let exact_hits = Arc::new(Mutex::new(Vec::new()));
        let foreign_hits = Arc::new(Mutex::new(0usize));
        let exact_writer = exact_hits.clone();
        let subscription = service.observe_inbox_claimed(Some(exact), move |token, is_user| {
            exact_writer.lock().unwrap().push((token, is_user));
        });
        let foreign_writer = foreign_hits.clone();
        let _foreign_subscription = service.observe_inbox_claimed(Some(foreign), move |_, _| {
            *foreign_writer.lock().unwrap() += 1;
        });

        agent
            .inbox_append(
                InboxTarget::NextStep,
                UserMessage::new_text("hello", "user"),
            )
            .unwrap();
        agent.claim_inbox(InboxTarget::NextTurn, 1).unwrap();
        assert_eq!(
            exact_hits.lock().unwrap().as_slice(),
            &[(AgentToken(execution_scope.id()), true)]
        );
        assert_eq!(*foreign_hits.lock().unwrap(), 0);

        subscription.dispose();
        agent
            .inbox_append(
                InboxTarget::NextStep,
                UserMessage::new_text("again", "user"),
            )
            .unwrap();
        agent.claim_inbox(InboxTarget::NextTurn, 2).unwrap();
        assert_eq!(exact_hits.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn owner_resolves_agents_provided_after_the_jobs_service_applied() {
        use dsh_core::session_header::SessionHeader;
        use dsh_core_agent::units::u031b::AgentOptions;
        use dsh_cordis::Runtime;

        struct Capture(Mutex<Option<Context>>);

        #[async_trait]
        impl Plugin for Capture {
            fn name(&self) -> &'static str {
                "capture"
            }
            async fn apply(&self, ctx: &Context) -> Result<()> {
                *self.0.lock().unwrap() = Some(ctx.clone());
                Ok(())
            }
        }

        let mut runtime = Runtime::new();
        let capture = Capture(Mutex::new(None));
        runtime.mount(&capture).await.unwrap();
        let ctx = capture.0.lock().unwrap().clone().unwrap();
        // The jobs service applies while no `agents` service exists yet.
        let service = Arc::new(
            JobsService::new(Default::default(), None, Some(ctx.weak_services())).unwrap(),
        );
        service.bind_agents();
        let agents = LiveAgentRegistry::new();
        ctx.provide("agents", Arc::new(agents.clone())).unwrap();
        let session = dsh_core_session::units::u023a::LiveSession::new(
            SessionHeader::new(CoreSessionId::from("agent-late"), 1),
            vec![],
        )
        .unwrap();
        agents.activate(session, AgentOptions::default()).unwrap();
        let _controller = service.registry.attach_controller(None, "tool-jobs");
        let mut spec = JobSpec::new("test", "owned job", |_handle| {
            Ok(JobHooks::new(|_reason| Ok(()), async {
                Ok(jobs_local::JobOutcome {
                    status: jobs_local::JobOutcomeStatus::Completed,
                    detail: None,
                    exit_code: Some(0.0),
                    result: None,
                })
            }))
        });
        spec.owner = Some(SessionId::from("agent-late"));
        service.start(spec).expect("late agent registry owns the job");
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn composed_registry_starts_collects_waits_and_removes_a_job() {
        let service = Arc::new(JobsService::new(Default::default(), None, None).unwrap());
        let registration = service.registry.attach_controller(None, "tool-jobs");
        let id = service
            .start(JobSpec::new("test", "observable job", move |handle| {
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    handle.append("finished-output", Default::default());
                });
                Ok(JobHooks::new(|_reason| Ok(()), async {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    Ok(jobs_local::JobOutcome {
                        status: jobs_local::JobOutcomeStatus::Completed,
                        detail: None,
                        exit_code: Some(0.0),
                        result: None,
                    })
                }))
            }))
            .expect("job starts");
        let settled = service
            .registry
            .wait(&id, 1000.0, None)
            .await
            .expect("job settles");
        assert_eq!(settled.status, jobs_local::JobStatus::Completed);
        let read = service.registry.read(&id, None).expect("read commits");
        assert_eq!(
            read.chunks
                .iter()
                .map(|chunk| chunk.text.as_str())
                .collect::<String>(),
            "finished-output"
        );
        service.registry.remove(&id, None).expect("remove");
        registration.dispose();
    }
}
