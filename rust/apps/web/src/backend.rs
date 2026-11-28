//! Browser product backend composition.
//!
//! This module is the composition root between the canonical Typert gateway and
//! the migrated Workspace/Session domain implementations. It registers real
//! Remote methods; it does not implement a parallel browser protocol.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use async_stream::stream;
use async_trait::async_trait;
use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_gateway::units::u001::gateway::{
    GatewayInvocation, RegisteredRemoteMethod, RemoteMethodHandler, TypertGatewayDispatcher,
};
use dsh_api_gateway::units::u001::types::{
    InvocationDescriptor, InvocationParameterDescriptor, InvocationParameterSource,
    InvocationReceiver, RemoteMethodMode, TypertCodec,
};
use dsh_api_session_controller::units::u002::composer::{
    AgentTurnComposer, OpenAiCompletionsModelAdapter, TurnCompositionServices,
};
use dsh_api_session_controller::units::u003::wire::{
    PromptContentPart, PromptMode, SessionAddress, SessionCreateRequest, SessionCreateValue,
    SessionFollowFrame, SessionFollowRequest, SessionListValue, SessionProjectionBaseline,
    SessionPromptRequest, SessionRenameRequest, SessionRenameValue, SessionSummary,
    SessionWireEvent, SessionWireHeader,
};
use dsh_api_workspace_controller::units::u005a::{
    WorkspaceArchiveSessionRequest, WorkspaceArchiveValue, WorkspaceBaseline,
    WorkspaceCreateRequest, WorkspaceCreateValue, WorkspaceFollowFrame, WorkspacePinSessionRequest,
    WorkspacePinValue, WorkspaceRenameRequest, WorkspaceUnarchiveSessionRequest,
    WorkspaceUnpinSessionRequest, WorkspaceValue, WorkspaceView,
};
use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId as CoreSessionId;
use dsh_core::session_header::SessionHeader as CoreSessionHeader;
use dsh_core_agent::CancelCause;
use dsh_core_agent::units::u031b::{AgentOptions, AgentRuntimeStatus};
use dsh_core_agent::{Agent, UserMessage};
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_session_session_persistence::{
    SessionAccess, SessionPersistence, SessionPersistenceRuntime, SessionPersistenceRuntimeError,
};
use dsh_session_session_persistence_jsonl::JsonlCompression;
use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;
use dsh_workspace_workspace::units::u036b::{
    ArchiveSessionOptions, MemorySessionCatalog, SessionCatalog,
    SessionHeader as WorkspaceSessionHeader, SessionId as WorkspaceSessionId, WorkspaceDomainState,
    WorkspaceError, WorkspacePersistence, WorkspaceRecord, WorkspaceRegistry,
    WorkspaceRegistrySnapshot,
};
use futures::stream::{BoxStream, StreamExt};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::{Mutex, broadcast};

fn failure(code: &str, message: impl Into<String>) -> RemoteFailure {
    RemoteFailure::with_details(code, message.into(), serde_json::Map::new())
}

fn bad_request(message: impl Into<String>) -> RemoteFailure {
    failure("gateway/bad-request", message)
}

fn internal(message: impl Into<String>) -> RemoteFailure {
    failure("gateway/internal", message)
}

fn workspace_failure(error: WorkspaceError) -> RemoteFailure {
    failure("workspace/rejected", error.to_string())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn workspace_header(header: &CoreSessionHeader) -> WorkspaceSessionHeader {
    WorkspaceSessionHeader {
        version: header.version,
        id: WorkspaceSessionId::from(header.id.as_str()),
        created_at: header.created_at as i64,
        cwd: header.cwd.clone(),
        parent_session: header
            .parent_session
            .as_ref()
            .map(|id| WorkspaceSessionId::from(id.as_str())),
        is_seeded: header.is_seeded,
        origin: header.origin.map(|_| "subagent".to_owned()),
        delegation_depth: header.delegation_depth.map(|depth| depth as u32),
        agent_preset: header.agent_preset.clone(),
    }
}

fn wire_header(header: &CoreSessionHeader) -> SessionWireHeader {
    SessionWireHeader {
        version: header.version,
        id: header.id.as_str().into(),
        created_at: header.created_at as i64,
        cwd: header.cwd.clone(),
        parent_session: header.parent_session.as_ref().map(|id| id.as_str().into()),
        is_seeded: header.is_seeded,
        origin: header
            .origin
            .map(|_| dsh_api_session_controller::units::u003::wire::SessionOrigin::Subagent),
        delegation_depth: header.delegation_depth.map(|depth| depth as u32),
        agent_preset: header.agent_preset.clone(),
    }
}

fn wire_event(event: &EventEnvelope) -> SessionWireEvent {
    SessionWireEvent {
        event_type: event.kind.clone(),
        seq: event.seq.get() as i64,
        time: event.time,
        data: event.data.clone(),
        ignorable: event.ignorable,
        source_event_seqs: event.source_event_seqs.clone(),
        surface_op: event.surface_op.clone(),
    }
}

fn workspace_view(workspace: &dsh_workspace_workspace::units::u036b::Workspace) -> WorkspaceView {
    WorkspaceView {
        workspace_id: workspace.id.as_str().to_owned(),
        path: workspace.path(),
        title: workspace.title(),
        session_ids: workspace
            .session_ids()
            .into_iter()
            .map(|id| id.as_str().to_owned())
            .collect(),
        created_at: workspace.created_at(),
        updated_at: workspace.updated_at(),
    }
}

fn write_json_atomic(path: &Path, value: &impl Serialize) -> Result<(), WorkspaceError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(WorkspaceError::from)?;
    }
    let temporary = path.with_extension(format!("tmp-{}", uuid::Uuid::new_v4().simple()));
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| WorkspaceError::storage(error.to_string()))?;
    let mut file = std::fs::File::create(&temporary).map_err(WorkspaceError::from)?;
    file.write_all(&bytes).map_err(WorkspaceError::from)?;
    file.sync_all().map_err(WorkspaceError::from)?;
    drop(file);
    std::fs::rename(&temporary, path).map_err(WorkspaceError::from)?;
    if let Some(parent) = path.parent()
        && let Ok(directory) = std::fs::File::open(parent)
    {
        let _ = directory.sync_all();
    }
    Ok(())
}

/// Durable file adapter for the workspace domain's explicit persistence seam.
/// The registry owns ordering and recovery; this adapter only stores the exact
/// barrier values it is handed.
struct FileWorkspacePersistence {
    root: PathBuf,
}

impl FileWorkspacePersistence {
    fn global_path(&self) -> PathBuf {
        self.root.join("global.json")
    }

    fn record_path(&self, id: &dsh_workspace_workspace::units::u036b::WorkspaceId) -> PathBuf {
        self.root
            .join("records")
            .join(format!("{}.json", id.as_str()))
    }

    fn load_snapshot(root: &Path) -> Result<WorkspaceRegistrySnapshot, WorkspaceError> {
        let global_path = root.join("global.json");
        let state = if global_path.is_file() {
            serde_json::from_slice::<WorkspaceDomainState>(
                &std::fs::read(&global_path).map_err(WorkspaceError::from)?,
            )
            .map_err(|error| {
                WorkspaceError::storage(format!("invalid workspace global state: {error}"))
            })?
        } else {
            WorkspaceDomainState::default()
        };
        let mut records = std::collections::BTreeMap::new();
        let directory = root.join("records");
        if directory.is_dir() {
            for entry in std::fs::read_dir(&directory).map_err(WorkspaceError::from)? {
                let entry = entry.map_err(WorkspaceError::from)?;
                let path = entry.path();
                if path.extension().and_then(|value| value.to_str()) != Some("json") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|value| value.to_str()) else {
                    continue;
                };
                let record: WorkspaceRecord =
                    serde_json::from_slice(&std::fs::read(&path).map_err(WorkspaceError::from)?)
                        .map_err(|error| {
                            WorkspaceError::storage(format!(
                                "invalid workspace record {}: {error}",
                                path.display()
                            ))
                        })?;
                records.insert(
                    dsh_workspace_workspace::units::u036b::WorkspaceId::from(stem),
                    record,
                );
            }
        }
        Ok(WorkspaceRegistrySnapshot { state, records })
    }
}

#[async_trait]
impl WorkspacePersistence for FileWorkspacePersistence {
    async fn write_global(&self, state: &WorkspaceDomainState) -> Result<(), WorkspaceError> {
        write_json_atomic(&self.global_path(), state)
    }

    async fn put_record(
        &self,
        id: &dsh_workspace_workspace::units::u036b::WorkspaceId,
        record: &WorkspaceRecord,
    ) -> Result<(), WorkspaceError> {
        write_json_atomic(&self.record_path(id), record)
    }

    async fn delete_record(
        &self,
        id: &dsh_workspace_workspace::units::u036b::WorkspaceId,
    ) -> Result<(), WorkspaceError> {
        match std::fs::remove_file(self.record_path(id)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}

type BoxedUnitResult = Result<Value, RemoteFailure>;
type UnitFuture = Pin<Box<dyn Future<Output = BoxedUnitResult> + Send + 'static>>;
type UnitHandlerFn = Arc<dyn Fn(Vec<Value>, Arc<GatewayInvocation>) -> UnitFuture + Send + Sync>;

struct UnaryHandler {
    function: UnitHandlerFn,
}

#[async_trait]
impl RemoteMethodHandler for UnaryHandler {
    async fn invoke(
        &self,
        args: Vec<Value>,
        invocation: Arc<GatewayInvocation>,
    ) -> Result<Value, RemoteFailure> {
        (self.function)(args, invocation).await
    }
}

type StreamFuture = Pin<
    Box<
        dyn Future<
                Output = Result<
                    BoxStream<'static, Result<Option<Value>, RemoteFailure>>,
                    RemoteFailure,
                >,
            > + Send
            + 'static,
    >,
>;
type StreamHandlerFn =
    Arc<dyn Fn(Vec<Value>, Arc<GatewayInvocation>) -> StreamFuture + Send + Sync>;

struct StreamHandler {
    function: StreamHandlerFn,
}

#[async_trait]
impl RemoteMethodHandler for StreamHandler {
    async fn invoke(
        &self,
        _args: Vec<Value>,
        _invocation: Arc<GatewayInvocation>,
    ) -> Result<Value, RemoteFailure> {
        Err(failure(
            "gateway/signature-invalid",
            "stream Remote methods must be opened through the stream carrier",
        ))
    }

    async fn open_stream(
        &self,
        args: Vec<Value>,
        invocation: Arc<GatewayInvocation>,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        (self.function)(args, invocation).await
    }
}

fn parameter(name: &str) -> InvocationParameterDescriptor {
    InvocationParameterDescriptor {
        name: name.to_owned(),
        wire: name.to_owned(),
        source: InvocationParameterSource::Json,
        lookup: None,
        codec: TypertCodec::SrcJson,
        accepts_undefined: true,
    }
}

fn descriptor(
    namespace: &str,
    method: &str,
    parameters: Vec<&str>,
    stream_mode: bool,
) -> InvocationDescriptor {
    InvocationDescriptor {
        id: format!("{namespace}/{method}"),
        service: "browserBackend".to_owned(),
        namespace: namespace.to_owned(),
        method: method.to_owned(),
        implementation: None,
        mode: stream_mode.then_some(RemoteMethodMode::Stream),
        invocation: InvocationReceiver::Direct,
        parameters: parameters.into_iter().map(parameter).collect(),
        uplink: None,
        cancellation: false,
        result: TypertCodec::SrcJson,
        scope: None,
    }
}

fn register_unary(
    dispatcher: &mut TypertGatewayDispatcher,
    namespace: &str,
    method: &str,
    parameters: Vec<&str>,
    function: UnitHandlerFn,
) {
    dispatcher.register(RegisteredRemoteMethod {
        descriptor: descriptor(namespace, method, parameters, false),
        resources: Vec::new(),
        handler: Arc::new(UnaryHandler { function }),
    });
}

fn register_stream(
    dispatcher: &mut TypertGatewayDispatcher,
    namespace: &str,
    method: &str,
    parameters: Vec<&str>,
    function: StreamHandlerFn,
) {
    dispatcher.register(RegisteredRemoteMethod {
        descriptor: descriptor(namespace, method, parameters, true),
        resources: Vec::new(),
        handler: Arc::new(StreamHandler { function }),
    });
}

fn decode<T: DeserializeOwned>(
    args: &[Value],
    index: usize,
    what: &str,
) -> Result<T, RemoteFailure> {
    let value = args
        .get(index)
        .cloned()
        .ok_or_else(|| bad_request(format!("missing {what}")))?;
    serde_json::from_value(value).map_err(|error| bad_request(format!("invalid {what}: {error}")))
}

fn encode(value: impl Serialize) -> Result<Value, RemoteFailure> {
    serde_json::to_value(value)
        .map_err(|error| internal(format!("result serialization failed: {error}")))
}

/// OpenAI-compatible model deployment selected by the web host composition.
///
/// The default route is DeepSeek's public OpenAI-compatible endpoint. Tests and
/// validated non-DeepSeek deployments select the route explicitly through
/// `DSH_WEB_MODEL_*` variables rather than through a hidden provider fallback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserComposerConfig {
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub api_key_env: String,
    pub reasoning_effort: Option<String>,
}

impl BrowserComposerConfig {
    pub fn from_env() -> Result<Self, String> {
        let provider = std::env::var("DSH_WEB_MODEL_PROVIDER")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "deepseek".to_owned());
        let default_model = match provider.as_str() {
            "deepseek" => Some("deepseek-chat"),
            "nvidia-nim" => Some("nvidia/nemotron-3.5-bolt-e4b"),
            _ => None,
        };
        let model = std::env::var("DSH_WEB_MODEL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| default_model.map(str::to_owned))
            .ok_or_else(|| {
                format!("DSH_WEB_MODEL is required for custom model provider \"{provider}\"")
            })?;
        let default_base_url = match provider.as_str() {
            "deepseek" => Some("https://api.deepseek.com/v1"),
            "nvidia-nim" => Some("https://integrate.api.nvidia.com/v1"),
            _ => None,
        };
        let default_key_env = match provider.as_str() {
            "deepseek" => Some("DEEPSEEK_API_KEY"),
            "nvidia-nim" => Some("NVIDIA_NIM_API_KEY"),
            _ => None,
        };
        let base_url = std::env::var("DSH_WEB_MODEL_BASE_URL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| default_base_url.map(str::to_owned))
            .ok_or_else(|| {
                format!(
                    "DSH_WEB_MODEL_BASE_URL is required for custom model provider \"{provider}\""
                )
            })?;
        let api_key_env = std::env::var("DSH_WEB_MODEL_API_KEY_ENV")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| default_key_env.map(str::to_owned))
            .ok_or_else(|| {
                format!(
                    "DSH_WEB_MODEL_API_KEY_ENV is required for custom model provider \"{provider}\""
                )
            })?;
        let reasoning_effort = std::env::var("DSH_WEB_MODEL_REASONING_EFFORT")
            .ok()
            .filter(|value| !value.trim().is_empty());
        if model.trim().is_empty() || api_key_env.contains(['=', '\0']) {
            return Err("DSH_WEB_MODEL and DSH_WEB_MODEL_API_KEY_ENV must be non-empty".into());
        }
        Ok(Self {
            provider,
            model,
            base_url,
            api_key_env,
            reasoning_effort,
        })
    }

    fn turn_services(&self) -> TurnCompositionServices {
        TurnCompositionServices::new(
            Arc::new(OpenAiCompletionsModelAdapter::new(
                self.provider.clone(),
                self.base_url.clone(),
                self.api_key_env.clone(),
            )),
            Arc::new(ToolRegistry::new()),
        )
    }

    fn agent_options(&self) -> AgentOptions {
        AgentOptions {
            provider: Some(self.provider.clone()),
            model: Some(self.model.clone()),
            reasoning_effort: self.reasoning_effort.clone(),
            max_tokens: None,
        }
    }
}

struct ActiveAgent {
    agent: Arc<Agent>,
    composer: Arc<AgentTurnComposer>,
}

fn message_has_prompt_request(message: &Value, request_id: &str) -> bool {
    let Some(source) = message.get("source") else {
        return false;
    };
    matches!(
        source.get("kind").and_then(Value::as_str),
        Some("user" | "retry")
    ) && source.get("rpcId").and_then(Value::as_str) == Some(request_id)
}

/// Recover first-input acceptance from the live durable history, including
/// input that is still in the inbox and input already committed as a message.
fn agent_has_prompt_request(agent: &Agent, request_id: &str) -> bool {
    let inherited = u64::from(agent.inherited_event_count());
    agent.events().iter().any(|event| {
        if event.seq.get() < inherited {
            return false;
        }
        match event.kind.as_str() {
            "user/message" => message_has_prompt_request(&event.data, request_id),
            "agent/inbox/spliced" => event
                .data
                .get("inserted")
                .and_then(Value::as_array)
                .is_some_and(|inserted| {
                    inserted
                        .iter()
                        .any(|message| message_has_prompt_request(message, request_id))
                }),
            _ => false,
        }
    })
}

pub struct BrowserBackend {
    workspace: WorkspaceRegistry,
    persistence: JsonlSessionPersistence,
    persistence_runtime: SessionPersistenceRuntime,
    catalog: Arc<MemorySessionCatalog>,
    active_agents: Mutex<HashMap<String, Arc<ActiveAgent>>>,
    broadcast_sessions: Mutex<HashSet<String>>,
    turn_composition: TurnCompositionServices,
    composer_model: BrowserComposerConfig,
    workspace_events: broadcast::Sender<WorkspaceFollowFrame>,
    session_events: broadcast::Sender<(String, SessionWireEvent)>,
    home: String,
    cwd: String,
}

impl BrowserBackend {
    pub async fn open(state_root: &Path) -> Result<Arc<Self>, String> {
        Self::open_with_composer_config(state_root, BrowserComposerConfig::from_env()?).await
    }

    pub async fn open_with_composer_config(
        state_root: &Path,
        composer_model: BrowserComposerConfig,
    ) -> Result<Arc<Self>, String> {
        let workspace_root = state_root.join("workspace");
        let session_root = state_root.join("sessions");
        std::fs::create_dir_all(&workspace_root).map_err(|error| error.to_string())?;
        std::fs::create_dir_all(&session_root).map_err(|error| error.to_string())?;
        let persistence = JsonlSessionPersistence::open_root(&session_root, JsonlCompression::Zstd)
            .map_err(|error| error.to_string())?;
        let stored = persistence
            .list()
            .await
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|snapshot| workspace_header(&snapshot.header))
            .collect::<Vec<_>>();
        let catalog = Arc::new(MemorySessionCatalog::new(stored));
        let snapshot = FileWorkspacePersistence::load_snapshot(&workspace_root)
            .map_err(|error| error.to_string())?;
        let workspace_persistence = Arc::new(FileWorkspacePersistence {
            root: workspace_root,
        });
        let workspace = WorkspaceRegistry::from_snapshot_with_persistence(
            catalog.clone() as Arc<dyn SessionCatalog>,
            snapshot,
            workspace_persistence,
        );
        workspace.start().await.map_err(|error| error.to_string())?;
        let (workspace_events, _) = broadcast::channel(256);
        let (session_events, _) = broadcast::channel(1024);
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .display()
            .to_string();
        let cwd = std::env::current_dir()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| "/".to_owned());
        let turn_composition = composer_model.turn_services();
        let persistence_backend: Arc<dyn SessionPersistence> = Arc::new(persistence.clone());
        let persistence_runtime = SessionPersistenceRuntime::new(persistence_backend);
        Ok(Arc::new(Self {
            workspace,
            persistence,
            persistence_runtime,
            catalog,
            active_agents: Mutex::new(HashMap::new()),
            broadcast_sessions: Mutex::new(HashSet::new()),
            turn_composition,
            composer_model,
            workspace_events,
            session_events,
            home,
            cwd,
        }))
    }

    fn baseline(&self) -> WorkspaceBaseline {
        WorkspaceBaseline {
            items: self.workspace.list().iter().map(workspace_view).collect(),
            archived_session_ids: self
                .workspace
                .archived_session_ids()
                .into_iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
            pinned_session_ids: self
                .workspace
                .pinned_session_ids()
                .into_iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
        }
    }

    fn emit_workspace(&self, frame: WorkspaceFollowFrame) {
        let _ = self.workspace_events.send(frame);
    }

    fn emit_workspace_upsert(&self, workspace: &dsh_workspace_workspace::units::u036b::Workspace) {
        self.emit_workspace(WorkspaceFollowFrame::Upsert {
            workspace: Box::new(workspace_view(workspace)),
        });
    }

    fn emit_archive_pin(&self) {
        let baseline = self.baseline();
        self.emit_workspace(WorkspaceFollowFrame::Archived {
            archived_session_ids: baseline.archived_session_ids.clone(),
        });
        self.emit_workspace(WorkspaceFollowFrame::Pinned {
            pinned_session_ids: baseline.pinned_session_ids,
        });
    }

    fn remember_stored_header(&self, header: &CoreSessionHeader) {
        // The startup stored list comes from durable persistence. Newly created
        // sessions are live for the rest of this host process, and the next boot
        // rediscovers their flushed headers through persistence.
        self.catalog.add_live(workspace_header(header));
    }

    async fn observe_live_session_broadcasts(&self, session: &LiveSession) {
        let session_id = session.id().as_str().to_owned();
        let mut installed = self.broadcast_sessions.lock().await;
        if !installed.insert(session_id.clone()) {
            return;
        }
        let events = self.session_events.clone();
        session.observe(Arc::new(move |event: &EventEnvelope| {
            let _ = events.send((session_id.clone(), wire_event(event)));
        }));
    }

    /// Materialize or resume the durable log into exactly one live Agent and
    /// attach the production turn composer. The canonical persistence runtime
    /// owns the writer lease and write-behind queue; this backend retains the
    /// composer because its wake observer deliberately holds only a weak reference.
    async fn activate_agent(&self, session_id: &str) -> Result<Arc<ActiveAgent>, RemoteFailure> {
        let mut active = self.active_agents.lock().await;
        if let Some(existing) = active.get(session_id) {
            return Ok(existing.clone());
        }
        let id = CoreSessionId::from(session_id);
        let session = if let Some(session) = self.persistence_runtime.materialized_session(&id) {
            session
        } else {
            self.persistence_runtime
                .resume_session(&id)
                .await
                .map_err(|error| {
                    let code = if matches!(error, SessionPersistenceRuntimeError::NotFound(_)) {
                        "session/not-found"
                    } else {
                        "session/unavailable"
                    };
                    failure(
                        code,
                        format!("session \"{session_id}\" could not be materialized: {error}"),
                    )
                })?
        };
        self.observe_live_session_broadcasts(&session).await;
        let agent = if let Some(agent) = self.persistence_runtime.agents().get(&id) {
            agent
        } else {
            self.persistence_runtime
                .activate_agent(session, self.composer_model.agent_options())
                .map_err(|error| {
                    failure(
                        "session/agent-unavailable",
                        format!("session \"{session_id}\" could not activate: {error}"),
                    )
                })?
        };
        let composer = AgentTurnComposer::install(agent.clone(), self.turn_composition.clone());
        let active_agent = Arc::new(ActiveAgent { agent, composer });
        active.insert(session_id.to_owned(), active_agent.clone());
        Ok(active_agent)
    }

    async fn flush_live_session(&self, session: &LiveSession) -> Result<(), RemoteFailure> {
        let session_id = session.id().as_str().to_owned();
        let participated = self
            .persistence_runtime
            .flush_session(session)
            .await
            .map_err(|error| failure("session/write-failed", error.to_string()))?;
        if participated {
            Ok(())
        } else {
            Err(failure(
                "session/write-failed",
                format!("session \"{session_id}\" has no durable persistence writer"),
            ))
        }
    }

    /// Dispose browser-owned agents and close every durable writer owned by
    /// the canonical persistence runtime.
    pub async fn close(&self) -> Result<(), String> {
        let agents = {
            let mut active = self.active_agents.lock().await;
            active
                .drain()
                .map(|(_, active)| active.agent.clone())
                .collect::<Vec<_>>()
        };
        for agent in agents {
            self.persistence_runtime.agents().dispose(&agent.id());
        }
        self.persistence_runtime
            .close_all()
            .await
            .map_err(|error| error.to_string())
    }

    async fn read_session(
        &self,
        session_id: &str,
    ) -> Result<(CoreSessionHeader, Vec<EventEnvelope>), RemoteFailure> {
        let id = CoreSessionId::from(session_id);
        let handle = self
            .persistence
            .open(&id, SessionAccess::Read)
            .await
            .map_err(|error| failure("session/not-found", error.to_string()))?;
        let header = handle.header().clone();
        let mut events = Vec::new();
        let mut offset = 0u64;
        loop {
            let page = handle
                .read(offset, Some(512))
                .await
                .map_err(|error| failure("session/read-failed", error.to_string()))?;
            let count = page.events.len();
            events.extend(page.events);
            if count < 512 {
                break;
            }
            offset += count as u64;
        }
        Ok((header, events))
    }

    async fn workspace_initialize_default(&self) -> Result<Value, RemoteFailure> {
        let home = self.home.clone();
        let cwd = self.cwd.clone();
        let workspace = self
            .workspace
            .initialize_default(move || async move {
                Ok(
                    if tokio::fs::metadata(&home)
                        .await
                        .is_ok_and(|meta| meta.is_dir())
                    {
                        home
                    } else {
                        cwd
                    },
                )
            })
            .await
            .map_err(workspace_failure)?;
        if let Some(workspace) = &workspace {
            self.emit_workspace_upsert(workspace);
        }
        encode(json!({
            "workspace": workspace.as_ref().map(workspace_view),
            "created": workspace.is_some(),
        }))
    }

    async fn workspace_create(
        &self,
        request: WorkspaceCreateRequest,
    ) -> Result<Value, RemoteFailure> {
        if request.path.trim().is_empty() {
            return Err(bad_request("workspace/create requires a non-empty path"));
        }
        let before = self
            .workspace
            .resolve_by_path(&request.path)
            .await
            .map_err(workspace_failure)?
            .map(|workspace| workspace.id.as_str().to_owned());
        let workspace = self
            .workspace
            .create(&request.path, None)
            .await
            .map_err(workspace_failure)?;
        let view = workspace_view(&workspace);
        self.emit_workspace_upsert(&workspace);
        encode(WorkspaceCreateValue {
            workspace: view,
            created: before != Some(workspace.id.as_str().to_owned()),
        })
    }

    async fn workspace_rename(
        &self,
        request: WorkspaceRenameRequest,
    ) -> Result<Value, RemoteFailure> {
        if request.title.trim().is_empty() {
            return Err(bad_request("workspace/rename requires a non-empty title"));
        }
        let id =
            dsh_workspace_workspace::units::u036b::WorkspaceId::from(request.workspace_id.as_str());
        let workspace = self.workspace.get(&id).ok_or_else(|| {
            failure(
                "workspace/not-found",
                format!("unknown workspace '{}'", request.workspace_id),
            )
        })?;
        workspace
            .set_title(request.title)
            .await
            .map_err(workspace_failure)?;
        self.emit_workspace_upsert(&workspace);
        encode(WorkspaceValue {
            workspace: workspace_view(&workspace),
        })
    }

    async fn workspace_archive(
        &self,
        request: WorkspaceArchiveSessionRequest,
        archive: bool,
    ) -> Result<Value, RemoteFailure> {
        let session = WorkspaceSessionId::from(request.session_id.as_str());
        if archive {
            self.workspace
                .archive_session(
                    session,
                    ArchiveSessionOptions {
                        stop_activity: request.stop_activity.unwrap_or(false),
                    },
                )
                .await
        } else {
            self.workspace.unarchive_session(session).await
        }
        .map_err(workspace_failure)?;
        self.emit_archive_pin();
        encode(WorkspaceArchiveValue {
            archived_session_ids: self
                .workspace
                .archived_session_ids()
                .into_iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
        })
    }

    async fn workspace_unarchive(
        &self,
        request: WorkspaceUnarchiveSessionRequest,
    ) -> Result<Value, RemoteFailure> {
        self.workspace_archive(
            WorkspaceArchiveSessionRequest {
                session_id: request.session_id,
                stop_activity: None,
            },
            false,
        )
        .await
    }

    async fn workspace_pin(
        &self,
        request: WorkspacePinSessionRequest,
        pin: bool,
    ) -> Result<Value, RemoteFailure> {
        let session = WorkspaceSessionId::from(request.session_id.as_str());
        if pin {
            self.workspace.pin_session(session).await
        } else {
            self.workspace.unpin_session(session).await
        }
        .map_err(workspace_failure)?;
        self.emit_archive_pin();
        encode(WorkspacePinValue {
            pinned_session_ids: self
                .workspace
                .pinned_session_ids()
                .into_iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
        })
    }

    async fn workspace_unpin(
        &self,
        request: WorkspaceUnpinSessionRequest,
    ) -> Result<Value, RemoteFailure> {
        self.workspace_pin(
            WorkspacePinSessionRequest {
                session_id: request.session_id,
            },
            false,
        )
        .await
    }

    fn workspace_follow_stream(&self) -> BoxStream<'static, Result<Option<Value>, RemoteFailure>> {
        let baseline = self.baseline();
        let mut receiver = self.workspace_events.subscribe();
        stream! {
            yield Ok(Some(serde_json::to_value(WorkspaceFollowFrame::Baseline { value: Box::new(baseline) }).unwrap_or(Value::Null)));
            loop {
                match receiver.recv().await {
                    Ok(frame) => yield Ok(Some(serde_json::to_value(frame).unwrap_or(Value::Null))),
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        yield Err(failure("gateway/internal", "workspace follow stream lagged"));
                        break;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
        .boxed()
    }

    async fn session_list(&self) -> Result<Value, RemoteFailure> {
        let snapshots = self
            .persistence
            .list()
            .await
            .map_err(|error| failure("session/list-failed", error.to_string()))?;
        let active_states = self
            .active_agents
            .lock()
            .await
            .iter()
            .map(|(session_id, active)| {
                (
                    session_id.clone(),
                    active.agent.status() == AgentRuntimeStatus::Running,
                )
            })
            .collect::<HashMap<_, _>>();
        let mut items = Vec::new();
        for snapshot in snapshots {
            let mut updated_at = snapshot.header.created_at as i64;
            let mut blank = snapshot.event_count.unwrap_or(0) == 0;
            if let Ok((_header, events)) = self.read_session(snapshot.header.id.as_str()).await {
                if let Some(last) = events.last() {
                    updated_at = last.time;
                }
                blank = !events.iter().any(|event| event.kind == "user/message");
            }
            items.push(SessionSummary {
                agent_available: active_states.contains_key(snapshot.header.id.as_str()),
                format_status: None,
                session_id: snapshot.header.id.as_str().into(),
                updated_at,
                running: active_states
                    .get(snapshot.header.id.as_str())
                    .copied()
                    .unwrap_or(false),
                blank,
                parent_session_id: snapshot
                    .header
                    .parent_session
                    .as_ref()
                    .map(|id| id.as_str().into()),
                origin: snapshot.header.origin.map(|_| {
                    dsh_api_session_controller::units::u003::wire::SessionOrigin::Subagent
                }),
                cwd: snapshot.header.cwd.clone(),
                projections: None,
            });
        }
        items.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
        encode(SessionListValue { items })
    }

    async fn session_create(&self, request: SessionCreateRequest) -> Result<Value, RemoteFailure> {
        let workspace = if let Some(workspace_id) = &request.workspace_id {
            let id =
                dsh_workspace_workspace::units::u036b::WorkspaceId::from(workspace_id.as_str());
            Some(self.workspace.get(&id).ok_or_else(|| {
                failure(
                    "workspace/not-found",
                    format!("unknown workspace '{workspace_id}'"),
                )
            })?)
        } else {
            None
        };
        let cwd = if let Some(workspace) = &workspace {
            workspace.path()
        } else if let Some(cwd) = &request.cwd {
            tokio::fs::canonicalize(cwd)
                .await
                .map_err(|error| {
                    bad_request(format!("session cwd '{cwd}' does not resolve: {error}"))
                })?
                .display()
                .to_string()
        } else {
            return Err(bad_request("session/create requires workspaceId or cwd"));
        };
        if !tokio::fs::metadata(&cwd)
            .await
            .map_err(|error| bad_request(format!("session cwd '{cwd}' is unavailable: {error}")))?
            .is_dir()
        {
            return Err(bad_request(format!(
                "session cwd '{cwd}' is not a directory"
            )));
        }
        let id = request
            .session_id
            .as_ref()
            .map(|id| CoreSessionId::from(id.as_str()))
            .unwrap_or_default();
        let mut header = CoreSessionHeader::new(id.clone(), now_ms() as u64);
        header.cwd = Some(cwd);
        header.agent_preset = request.agent_preset.clone();
        header
            .validate(Some(&id))
            .map_err(|error| bad_request(error.to_string()))?;
        let session = self
            .persistence_runtime
            .create_session(header.clone())
            .await
            .map_err(|error| failure("session/create-failed", error.to_string()))?;
        self.flush_live_session(&session).await?;
        self.remember_stored_header(&header);
        if let Some(workspace) = &workspace {
            workspace
                .attach_session(WorkspaceSessionId::from(id.as_str()))
                .await
                .map_err(workspace_failure)?;
            self.emit_workspace_upsert(workspace);
        }
        self.activate_agent(id.as_str()).await?;
        encode(SessionCreateValue {
            session_id: id.as_str().into(),
            agent_preset: request.agent_preset,
        })
    }

    async fn session_rename(&self, request: SessionRenameRequest) -> Result<Value, RemoteFailure> {
        if request.title.trim().is_empty() {
            return Err(bad_request("session/rename requires a non-empty title"));
        }
        let data = json!({"title":request.title,"messageSeqs":[],"source":{"kind":"user"}});
        let active = self.activate_agent(request.session_id.as_str()).await?;
        let seq = active
            .agent
            .append_event("session/title", data)
            .map_err(|error| failure("session/write-failed", error.to_string()))?
            .seq
            .get() as i64;
        self.flush_live_session(&active.agent.session()).await?;
        encode(SessionRenameValue {
            title: request.title,
            seq,
        })
    }

    async fn session_prompt(&self, request: SessionPromptRequest) -> Result<Value, RemoteFailure> {
        if request.content.is_empty() {
            return Err(failure(
                "session/prompt-rejected",
                "empty generation continuation is not composed by the Rust browser backend yet",
            ));
        }
        let mut content = Vec::with_capacity(request.content.len());
        for part in &request.content {
            match part {
                PromptContentPart::Text { text } => {
                    content.push(json!({ "type": "text", "text": text }));
                }
                PromptContentPart::Image { .. } | PromptContentPart::File { .. } => {
                    return Err(failure(
                        "session/attachment-invalid",
                        "prompt attachments are not composed by the Rust browser backend yet",
                    ));
                }
            }
        }
        if content.iter().all(|part| {
            part.get("text")
                .and_then(Value::as_str)
                .is_none_or(|text| text.trim().is_empty())
        }) {
            return Err(bad_request(
                "prompt content must include non-whitespace text or an attachment",
            ));
        }
        let active = self.activate_agent(request.session_id.as_str()).await?;
        if agent_has_prompt_request(&active.agent, request.request_id.as_str()) {
            return encode(json!({ "accepted": true }));
        }
        self.flush_live_session(&active.agent.session()).await?;
        if let Some(error) = active.composer.last_error() {
            return Err(failure("session/agent-unavailable", error));
        }
        let mut source = json!({
            "kind": "user",
            "rpcId": request.request_id.as_str(),
        });
        if let Some(time_zone) = &request.client_time_zone
            && let Some(object) = source.as_object_mut()
        {
            object.insert("clientTimeZone".into(), time_zone.clone().into());
        }
        let message = UserMessage::from_value(json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "role": "user",
            "content": content,
            "source": source,
        }))
        .map_err(|error| internal(format!("prompt message construction failed: {error}")))?;
        let delivery = if request.mode == PromptMode::Steer {
            active.agent.steer(message)
        } else {
            active.agent.followup(message)
        };
        delivery.map_err(|error| {
            failure(
                "session/agent-busy",
                format!("prompt rejected by the live agent: {error}"),
            )
        })?;
        self.flush_live_session(&active.agent.session()).await?;
        encode(json!({ "accepted": true }))
    }

    async fn session_cancel(&self, session_id: String) -> Result<Value, RemoteFailure> {
        self.read_session(&session_id).await?;
        let active = {
            let active = self.active_agents.lock().await;
            active.get(session_id.as_str()).cloned()
        };
        let Some(active) = active else {
            return Err(failure(
                "session/not-found",
                format!("session \"{session_id}\" not found (not attached)"),
            ));
        };
        active
            .agent
            .cancel(CancelCause::User, true)
            .map_err(|error| {
                failure(
                    "session/agent-busy",
                    format!("cancel rejected by the live agent: {error}"),
                )
            })?;
        self.flush_live_session(&active.agent.session()).await?;
        encode(json!({"accepted": true}))
    }

    async fn session_follow_stream(
        &self,
        request: SessionFollowRequest,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        let session_id = match request.address {
            SessionAddress::Session { session_id } => session_id,
            SessionAddress::Subagent { .. } => {
                return Err(failure(
                    "session/unavailable",
                    "subagent follow is not composed by the Rust browser backend yet",
                ));
            }
        };
        let (header, events) = self.read_session(session_id.as_str()).await?;
        let cursor = events
            .last()
            .map(|event| event.seq.get() as i64)
            .unwrap_or(-1);
        let records = events
            .iter()
            .map(
                |event| dsh_api_session_controller::units::u003::wire::SessionEventEntry {
                    event: wire_event(event),
                },
            )
            .collect::<Vec<_>>();
        let snapshot = SessionFollowFrame::Snapshot {
            header: wire_header(&header),
            cursor,
            records,
            has_more: false,
            projections: SessionProjectionBaseline {
                as_of_seq: cursor,
                values: Default::default(),
            },
            assistant_stream: None,
        };
        let session_key = session_id.as_str().to_owned();
        let mut receiver = self.session_events.subscribe();
        Ok(stream! {
            yield Ok(Some(serde_json::to_value(snapshot).unwrap_or(Value::Null)));
            loop {
                match receiver.recv().await {
                    Ok((id, event)) if id == session_key => {
                        yield Ok(Some(serde_json::to_value(SessionFollowFrame::Event { event }).unwrap_or(Value::Null)));
                    }
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        yield Err(failure("gateway/internal", "session follow stream lagged"));
                        break;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }.boxed())
    }
}

pub fn state_root() -> PathBuf {
    if let Some(path) = std::env::var_os("DSH_WEB_STATE_DIR").filter(|value| !value.is_empty()) {
        return PathBuf::from(path);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    home.join(".dsh").join("web-backend")
}

pub async fn compose_dispatcher() -> Result<(TypertGatewayDispatcher, Arc<BrowserBackend>), String>
{
    let backend = BrowserBackend::open(&state_root()).await?;
    Ok((compose_dispatcher_with_backend(backend.clone()), backend))
}

pub fn compose_dispatcher_with_backend(backend: Arc<BrowserBackend>) -> TypertGatewayDispatcher {
    let mut dispatcher = TypertGatewayDispatcher::new();

    register_unary(&mut dispatcher, "workspace", "initializeDefault", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.workspace_initialize_default().await })
        })
    });
    register_unary(&mut dispatcher, "workspace", "create", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "workspace/create request")?;
                backend.workspace_create(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "workspace", "rename", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "workspace/rename request")?;
                backend.workspace_rename(request).await
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "workspace",
        "archiveSession",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "workspace/archiveSession request")?;
                    backend.workspace_archive(request, true).await
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "workspace",
        "unarchiveSession",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "workspace/unarchiveSession request")?;
                    backend.workspace_unarchive(request).await
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "workspace",
        "pinSession",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "workspace/pinSession request")?;
                    backend.workspace_pin(request, true).await
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "workspace",
        "unpinSession",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "workspace/unpinSession request")?;
                    backend.workspace_unpin(request).await
                })
            })
        },
    );
    register_stream(&mut dispatcher, "workspace", "follow", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { Ok(backend.workspace_follow_stream()) })
        })
    });

    register_unary(&mut dispatcher, "session", "list", vec!["_request"], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.session_list().await })
        })
    });
    register_unary(&mut dispatcher, "session", "create", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/create request")?;
                backend.session_create(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "rename", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/rename request")?;
                backend.session_rename(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "prompt", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/prompt request")?;
                backend.session_prompt(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "cancel", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request: dsh_api_session_controller::units::u003::wire::SessionCancelRequest =
                    decode(&args, 0, "session/cancel request")?;
                backend
                    .session_cancel(request.session_id.as_str().to_owned())
                    .await
            })
        })
    });
    register_stream(&mut dispatcher, "session", "follow", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/follow request")?;
                backend.session_follow_stream(request).await
            })
        })
    });

    dispatcher
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, routing::post};

    fn sse_chunk(delta: Value, finish_reason: Option<&str>, usage: Option<Value>) -> String {
        let mut choice = json!({ "index": 0, "delta": delta, "finish_reason": finish_reason });
        if let Some(usage) = usage {
            choice
                .as_object_mut()
                .expect("choice object")
                .insert("usage".into(), usage);
        }
        format!(
            "data: {}\n\n",
            json!({ "choices": [choice], "usage": Value::Null })
        )
    }

    async fn openai_mock() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock provider address");
        let app = Router::new().route(
            "/v1/chat/completions",
            post(|| async {
                let usage = json!({
                    "prompt_tokens": 3,
                    "completion_tokens": 2,
                    "total_tokens": 5,
                });
                let body = format!(
                    "{}{}{}data: [DONE]\n\n",
                    sse_chunk(json!({ "content": "real" }), None, None),
                    sse_chunk(json!({ "content": " turn" }), None, None),
                    sse_chunk(json!({}), Some("stop"), Some(usage)),
                );
                (
                    [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                    body,
                )
            }),
        );
        tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("mock provider serve");
        });
        format!("http://{address}/v1")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn session_prompt_commits_durable_streamed_assistant_turn() {
        let root =
            std::env::temp_dir().join(format!("dsh-web-composer-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test state root");
        let base_url = openai_mock().await;
        let composer_config = BrowserComposerConfig {
            provider: "fixture-openai".into(),
            model: "fixture-model".into(),
            base_url,
            api_key_env: "PATH".into(),
            reasoning_effort: None,
        };
        let backend = BrowserBackend::open_with_composer_config(&root, composer_config.clone())
            .await
            .expect("open backend");
        let session_id = "composer-happy-path";
        backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: Some(root.display().to_string()),
                session_id: Some(session_id.into()),
                agent_preset: None,
            })
            .await
            .expect("create session");
        assert!(
            backend
                .session_cancel("missing-session".to_owned())
                .await
                .is_err(),
            "cancel for an unknown session must fail honestly"
        );
        backend
            .session_prompt(SessionPromptRequest {
                request_id: "request-happy-path".into(),
                session_id: session_id.into(),
                mode: PromptMode::Queue,
                content: vec![PromptContentPart::Text {
                    text: "produce the fixture turn".into(),
                }],
                client_time_zone: None,
            })
            .await
            .expect("admit prompt");

        let mut events = Vec::new();
        for _ in 0..300 {
            let (_, read) = backend
                .read_session(session_id)
                .await
                .expect("read durable session");
            events = read;
            if events.iter().any(|event| event.kind == "assistant/message")
                && events.iter().any(|event| event.kind == "turn/end")
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let kinds = events
            .iter()
            .map(|event| event.kind.as_str())
            .collect::<Vec<_>>();
        assert!(
            kinds.contains(&"user/message"),
            "committed events missing user/message: {kinds:?}"
        );
        assert!(
            kinds.contains(&"assistant/message"),
            "committed events missing assistant/message: {kinds:?}"
        );
        assert!(
            kinds.contains(&"turn/end"),
            "committed events missing turn/end: {kinds:?}"
        );
        let user_position = kinds
            .iter()
            .position(|kind| *kind == "user/message")
            .unwrap();
        let assistant_position = kinds
            .iter()
            .position(|kind| *kind == "assistant/message")
            .unwrap();
        assert!(user_position < assistant_position, "event order: {kinds:?}");

        let assistant = events
            .iter()
            .find(|event| event.kind == "assistant/message")
            .expect("assistant message");
        assert_eq!(assistant.surface_op, Some(json!("append")));
        let content = assistant
            .data
            .get("message")
            .and_then(|message| message.get("content"))
            .and_then(Value::as_array)
            .expect("assistant content blocks");
        assert_eq!(
            content,
            &vec![json!({ "type": "text", "text": "real turn" })],
            "assistant content did not join streamed deltas"
        );
        let stream = assistant
            .data
            .get("stream")
            .and_then(Value::as_array)
            .expect("compacted assistant stream");
        assert!(
            stream.iter().any(|record| {
                record.get("type").and_then(Value::as_str) == Some("text-chunks")
                    && record.get("texts").and_then(Value::as_array)
                        == Some(&vec![json!("real"), json!(" turn")])
            }),
            "stream does not retain ordered deltas: {stream:?}"
        );
        assert_eq!(
            assistant
                .data
                .get("usage")
                .and_then(|usage| usage.get("inputTokens")),
            Some(&json!(3)),
            "usage was not committed: {}",
            assistant.data
        );
        let count_input_events = |events: &[EventEnvelope]| {
            events
                .iter()
                .filter(|event| {
                    matches!(event.kind.as_str(), "user/message" | "agent/inbox/spliced")
                })
                .count()
        };
        let input_events_before_retry = count_input_events(&events);
        backend
            .session_prompt(SessionPromptRequest {
                request_id: "request-happy-path".into(),
                session_id: session_id.into(),
                mode: PromptMode::Queue,
                content: vec![PromptContentPart::Text {
                    text: "produce the fixture turn".into(),
                }],
                client_time_zone: None,
            })
            .await
            .expect("duplicate request id is idempotently accepted");
        let (_, after_retry) = backend
            .read_session(session_id)
            .await
            .expect("read durable session after retry");
        assert_eq!(
            count_input_events(&after_retry),
            input_events_before_retry,
            "duplicate request id committed new input"
        );

        let active = backend
            .active_agents
            .lock()
            .await
            .get(session_id)
            .cloned()
            .expect("active composed agent");
        assert_eq!(active.composer.last_error(), None);
        let cancel = backend
            .session_cancel(session_id.to_owned())
            .await
            .expect("attached live agent accepts cancellation");
        assert_eq!(cancel.get("accepted"), Some(&json!(true)));
        backend.close().await.expect("close backend writers");

        let reopened = BrowserBackend::open_with_composer_config(&root, composer_config)
            .await
            .expect("reopen backend after writer close");
        let (_, replayed) = reopened
            .read_session(session_id)
            .await
            .expect("read durable session after writer close");
        assert!(
            replayed
                .iter()
                .any(|event| event.kind == "assistant/message"),
            "assistant message was not durable across writer close"
        );
        reopened.close().await.expect("close reopened backend");
        let _ = std::fs::remove_dir_all(&root);
    }
}
