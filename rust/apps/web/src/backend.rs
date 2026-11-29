//! Browser product backend composition.
//!
//! This module is the composition root between the canonical Typert gateway and
//! the migrated Workspace/Session domain implementations. It registers real
//! Remote methods; it does not implement a parallel browser protocol.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as SyncMutex};
use std::time::Duration;

use async_stream::stream;
use async_trait::async_trait;
use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_gateway::units::u001::gateway::{
    GatewayInvocation, LookupProvider, RegisteredRemoteMethod, RemoteMethodHandler,
    TypertGatewayDispatcher,
};
use dsh_api_gateway::units::u001::host_events::RemoteEventBroker;
use dsh_api_gateway::units::u001::types::{
    InvocationDescriptor, InvocationParameterDescriptor, InvocationParameterSource,
    InvocationReceiver, RemoteMethodMode, StrictCodec, TypertCodec, UplinkDescriptor,
};
use dsh_api_job_controller::units::u008a as api_jobs;
use dsh_api_session_controller::units::u002::agent::ApiSessionAgentController;
use dsh_api_session_controller::units::u002::catalog::{
    LlmModelListEntry, LlmRegistryFacade, LlmResolvedModel, LlmResolvedReasoning,
    build_model_catalog,
};
use dsh_api_session_controller::units::u002::commands::CommandAgentResolver;
use dsh_api_session_controller::units::u002::composer::{
    ModelApiKeyResolver, TurnCompositionServices,
};
use dsh_api_session_controller::units::u002::live::{
    LiveAgentHost, StaticDefaultModel, observe_agent_running_status,
};
use dsh_api_session_controller::units::u002::wire::ModelSelection as AgentModelSelection;
use dsh_api_session_controller::units::u002::wire::{ModelReasoningEffort, ModelSelection};
use dsh_api_session_controller::units::u003::host::SessionCommandServing;
use dsh_api_session_controller::units::u003::wire::{
    AssistantStreamOutcome, LlmAttemptId, SESSION_SEARCH_RESULT_LIMIT,
    SESSION_SEARCH_SNIPPET_MAX_CODE_POINTS, SessionAddress, SessionAssistantStreamFrame,
    SessionControlBaseline, SessionControlFrame, SessionCreateRequest, SessionCreateValue,
    SessionFollowFrame, SessionFollowRequest, SessionId as WireSessionId, SessionListValue,
    SessionProjectionBaseline, SessionProjectionChangeValue, SessionProjectionHints,
    SessionProjectionHintsKind, SessionProjectionsRequest, SessionProjectionsValue,
    SessionPromptRequest, SessionRenameRequest, SessionRenameValue, SessionSearchItem,
    SessionSearchRequest, SessionSearchValue, SessionSummary, SessionWireEvent, SessionWireHeader,
};
use dsh_api_session_controller::units::u003::wire::{
    SessionAttachmentRequest, SessionForkRequest, SessionUpdateQueueRequest,
};
use dsh_api_settings_controller::units::u006b::{
    self as settings_controller, SettingsController, StaticServiceLocator,
};
use dsh_api_terminal_controller::units::u004b::controller::{
    TerminalController, TerminalControllerConfig, TerminalControllerError,
};
use dsh_api_terminal_controller::units::u004b::signal::CancelToken as TerminalCancelToken;
use dsh_api_terminal_controller::units::u004b::types::{
    TerminalCreateRequest, TerminalInput, TerminalRetentionFrame,
};
use dsh_api_workspace_controller::units::u005a::{
    WorkspaceArchiveSessionRequest, WorkspaceArchiveValue, WorkspaceBaseline,
    WorkspaceCreateRequest, WorkspaceCreateValue, WorkspaceDeleteRequest, WorkspaceDeleteValue,
    WorkspaceFollowFrame, WorkspaceInsertBeforeRequest, WorkspaceInsertSessionBeforeRequest,
    WorkspaceOrderValue, WorkspacePinSessionRequest, WorkspacePinValue, WorkspaceRenameRequest,
    WorkspaceUnarchiveSessionRequest, WorkspaceUnpinSessionRequest, WorkspaceValue, WorkspaceView,
    default_workspace_directory,
};
use dsh_api_workspace_files::units::u008b::WorkspaceFileScope;
use dsh_boot_app_boot::units::u093a::jobs_factories::{JobsService, register_tool_jobs_tools};
use dsh_boot_plugin_manager::units::u094b::manager::{
    OfficialCatalogFacade, PluginManager, PluginManagerConfig, PluginManagerRemoteNamespace,
    RustOfficialCatalog,
};
use dsh_boot_plugin_manager::units::u094c::types::PluginFiberPhase as ManagerFiberPhase;
use dsh_client_file_upload::units::u167a::host::{AgentRegistryFacade, HostUploadError};
use dsh_client_file_upload::units::u167a::live_agent::LiveAgentRegistryFacade as UploadLiveAgents;
use dsh_client_file_upload::units::u167a::types::{
    EncodedFileUploadRequest, SessionId as UploadSessionId,
};
use dsh_client_shortcuts::units::u144a::{
    ShortcutPlatform, parse_shortcut_definitions, parse_shortcut_edit,
};
use dsh_core::events::EventEnvelope;
use dsh_core::ids::{SessionId as CoreSessionId, SessionSeq};
use dsh_core::session_header::{SessionHeader as CoreSessionHeader, find_inherited_event_count};
use dsh_core_agent_loop::{AssistantEventType, AssistantFrame, AssistantSettlement, AttemptId};
use dsh_core_session::units::u023a::SessionEventInput;
use dsh_core_tools::units::u022a::{ToolRegistration, ToolRegistry};
use dsh_core_tools::units::u022b::{
    ContentBlock, DefineToolOptions, HarnessError, ToolRunContext, define_tool,
};
use dsh_credentials_credentials::units::u007a::{CredentialProvider as _, CredentialRef};
use dsh_fs_fs::units::u113a::tool_facade::{Tool as FsToolContract, ToolContext as FsToolContext};
use dsh_fs_fs_local::LocalFileSystem;
use dsh_fs_fs_observation_policy::units::u112a::Observations;
use dsh_fs_tool_fs::units::u107a::{
    FileReadOutcome, FileTextLine, FsTool, ObservationPolicy, Operation, ReadCaps as FsReadCaps,
    format_edit_output, format_read_output, format_write_output,
};
use dsh_fs_tool_fs_search::units::u110a::{
    SearchCaps, execute_glob, execute_grep, format_retained_grep, parse_glob_args, parse_grep_args,
    render_glob_paths, retain_grep_matches,
};
use dsh_host_directory_picker_auto::units::u005b::{
    DirectoryPickerBackendKind, resolve_directory_picker_backend, sample_host_facts,
};
use dsh_host_directory_picker_browse::units::u005c::{
    AbortSignal as BrowseAbortSignal, BrowseDirectoryPicker, BrowseFailure,
    DirectoryPickerBrowseCapability, DirectoryPickerErrorCode,
};
use dsh_host_directory_picker_native::units::u008c::{
    DirectoryPickerNativeCapability, NativeDirectoryPicker,
};
use dsh_interaction_commands::units::u007c::ScopeKey;
use dsh_interaction_commands::units::u007c::{
    AbortController as CommandAbortController, CommandAgent, CommandDefinition,
    CommandDefinitionId, CommandHandler, CommandInputDescriptor, CommandLogError,
    CommandRegistration as InteractionCommandRegistration, CommandResult, CommandRuntime,
    CommandSessionLog, CommandSubmitAttachment, ScopeKey as CommandScopeKey,
};
use dsh_jobs_jobs_local::units::u039c::{
    ControllerRegistration as JobControllerRegistration, JobHooks, JobOutcome, JobOutcomeStatus,
    JobSpec as LocalJobSpec, JobToolCall, SessionId as JobSessionId,
};
use dsh_llm_llm::units::u085b::types::LlmModelDiscoveryRequest;
use dsh_llm_llm::units::u085c::runtime::LlmRuntime;
use dsh_session_session_persistence::{
    SessionPersistence, SessionPersistenceRuntime, SessionPersistenceRuntimeError,
};
use dsh_session_session_persistence_jsonl::JsonlCompression;
use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;
use dsh_session_session_projection::integration::{SessionProjectionRuntime, projection_event};
use dsh_session_session_projection::units::u038a::{ProjectionEvent, ProjectionSession};
use dsh_util_native_command::units::u082c::NativeCommandSignal;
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
use tokio::io::AsyncReadExt;
use tokio::sync::{Mutex as AsyncMutex, Mutex, broadcast};
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken as TokioCancellationToken;

use crate::account_backend::AccountBackend;
use crate::shortcuts::{
    BrowserShortcutsBackend, MAX_SHORTCUT_DEFINITIONS, MAX_SHORTCUT_DEFINITIONS_BYTES,
    MAX_SHORTCUT_EDIT_BYTES,
};
use crate::terminal::{LocalTerminalRuntime, TerminalSessionCwdMap};

fn failure(code: &str, message: impl Into<String>) -> RemoteFailure {
    RemoteFailure::with_details(code, message.into(), serde_json::Map::new())
}

fn failure_with_details(code: &str, message: impl Into<String>, details: Value) -> RemoteFailure {
    let details = match details {
        Value::Object(details) => details,
        _ => serde_json::Map::new(),
    };
    RemoteFailure::with_details(code, message.into(), details)
}

fn bad_request(message: impl Into<String>) -> RemoteFailure {
    failure("gateway/bad-request", message)
}

fn internal(message: impl Into<String>) -> RemoteFailure {
    failure("gateway/internal", message)
}

fn plugin_manager_remote_failure(
    error: dsh_boot_plugin_manager::units::u094b::manager::PluginManagerRemoteFailure,
) -> RemoteFailure {
    RemoteFailure::with_details(&error.code, error.message, error.details)
}

/// Rebuild the oracle service's named argument object from the Typert gateway's
/// positional invocation vector. Missing trailing optional arguments stay absent;
/// explicit null remains visible so required-argument validation stays owned by
/// the plugin-manager namespace rather than this transport adapter.
fn named_arguments(parameters: &[&str], args: Vec<Value>) -> Value {
    let mut object = serde_json::Map::new();
    for (index, value) in args.into_iter().enumerate() {
        if let Some(name) = parameters.get(index) {
            object.insert((*name).to_owned(), value);
        }
    }
    Value::Object(object)
}

fn inventory_fiber_phase(
    phase: Option<ManagerFiberPhase>,
) -> Option<dsh_host_plugin_inventory::units::u008c::PluginFiberPhase> {
    use dsh_host_plugin_inventory::units::u008c::PluginFiberPhase as InventoryPhase;
    match phase {
        Some(ManagerFiberPhase::Pending) => Some(InventoryPhase::Pending),
        Some(ManagerFiberPhase::Loading) => Some(InventoryPhase::Loading),
        Some(ManagerFiberPhase::Active) => Some(InventoryPhase::Active),
        Some(ManagerFiberPhase::Failed) => Some(InventoryPhase::Failed),
        Some(ManagerFiberPhase::Unloading) => Some(InventoryPhase::Unloading),
        None => None,
    }
}

/// Create the browser backend's persistent management profile. This is the web
/// Host's real plugin-management root, not a fixture: when no profile exists the
/// backend mints an empty manifest and every inventory/update decision derives
/// from subsequent writes through the manager itself.
fn open_web_plugin_manager(state_root: &Path) -> Result<Arc<PluginManager>, String> {
    let profile_dir = state_root.join("plugin-profile");
    let install_root = state_root.join("plugin-install");
    let install_anchor = install_root.join("package.json");
    std::fs::create_dir_all(&profile_dir).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&install_root).map_err(|error| error.to_string())?;
    let manifest = profile_dir.join("package.json");
    if !manifest.exists() {
        std::fs::write(&manifest, "{}\n").map_err(|error| error.to_string())?;
    }
    if !install_anchor.exists() {
        std::fs::write(&install_anchor, "{}\n").map_err(|error| error.to_string())?;
    }
    let catalog = RustOfficialCatalog;
    let mut config = PluginManagerConfig::new("web", profile_dir, install_anchor);
    config.optional_bundles = catalog.optional_bundles();
    config.protected_plugins = catalog.protected_plugins();
    config.official_catalog = catalog.entries();
    Ok(Arc::new(PluginManager::new(config)))
}

/// Convert one `u003` command-plane wire failure into the gateway failure
/// shape. Both are field-for-field ports of the same oracle RemoteError
/// contract; a non-object details value normalizes to the empty object exactly
/// as the gateway's own input normalization does.
fn serving_failure(
    error: dsh_api_session_controller::units::u003::wire::RemoteFailure,
) -> RemoteFailure {
    let details = match error.details {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    RemoteFailure::with_details(&error.code, error.message, details)
}

fn settings_controller_failure(error: settings_controller::RemoteFailure) -> RemoteFailure {
    let details = match error.details {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    RemoteFailure::with_details(&error.code, error.message, details)
}

fn settings_controller_result<T: Serialize>(
    result: Result<T, settings_controller::RemoteFailure>,
) -> Result<Value, RemoteFailure> {
    result
        .map_err(settings_controller_failure)
        .and_then(|value| encode(value))
}

/// Oracle `principalOf`: the caller principal only when it is not the owner.
fn principal_of(
    invocation: &dsh_api_gateway::units::u001::gateway::GatewayInvocation,
) -> Option<String> {
    match invocation.peer.principal.kind {
        dsh_api_gateway::units::u001::types::PrincipalKind::Owner => None,
        _ => invocation.peer.principal.id.clone(),
    }
}

fn workspace_failure(error: WorkspaceError) -> RemoteFailure {
    failure("workspace/rejected", error.to_string())
}

/// Stable Remote failure mapping for typed workspace command rejections,
/// mirroring the oracle `WorkspaceCommands` error translation.
fn workspace_command_failure(error: WorkspaceError) -> RemoteFailure {
    match error {
        WorkspaceError::OrderInvalid(order) => workspace_not_found(order.workspace_id.as_str()),
        WorkspaceError::MoveInvalid(move_invalid) => {
            failure("workspace/move-invalid", move_invalid.message)
        }
        WorkspaceError::UnknownSession(unknown) => {
            let mut details = serde_json::Map::new();
            details.insert("sessionId".into(), json!(unknown.session_id.as_str()));
            RemoteFailure::with_details("session/not-found", unknown.to_string(), details)
        }
        WorkspaceError::ActiveSession(active) => {
            let mut details = serde_json::Map::new();
            details.insert("sessionId".into(), json!(active.session_id.as_str()));
            details.insert(
                "activity".into(),
                serde_json::to_value(&active.activity).unwrap_or(Value::Null),
            );
            RemoteFailure::with_details("workspace/session-active", active.to_string(), details)
        }
        WorkspaceError::ArchivedSessionPin(archived) => bad_request(archived.to_string()),
        other => workspace_failure(other),
    }
}

fn workspace_not_found(workspace_id: &str) -> RemoteFailure {
    let mut details = serde_json::Map::new();
    details.insert("workspaceId".into(), json!(workspace_id));
    RemoteFailure::with_details(
        "workspace/not-found",
        format!("Workspace \"{workspace_id}\" not found"),
        details,
    )
}

fn session_workspace_not_found(workspace_id: &str) -> RemoteFailure {
    let mut details = serde_json::Map::new();
    details.insert("workspaceId".into(), json!(workspace_id));
    RemoteFailure::with_details(
        "workspace/not-found",
        format!("unknown workspace '{workspace_id}'"),
        details,
    )
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn minted_session_id() -> CoreSessionId {
    CoreSessionId::from(format!("session-{}", uuid::Uuid::new_v4()))
}

fn recorded_agent_preset(header: &CoreSessionHeader, events: &[EventEnvelope]) -> Option<String> {
    let mut selected = header.agent_preset.clone();
    for event in events {
        if event.kind == "agent-preset/selected"
            && let Some(preset) = event.data.get("agentPreset").and_then(Value::as_str)
        {
            selected = Some(preset.to_owned());
        }
    }
    selected
}

enum SessionCreateResolution {
    Create(CoreSessionId),
    Reuse {
        id: CoreSessionId,
        current_agent_preset: Option<String>,
    },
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
        delegation_depth: header.delegation_depth.map(|depth| depth as u64),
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

fn event(kind: &str, seq: u64, data: Value) -> Result<EventEnvelope, RemoteFailure> {
    Ok(EventEnvelope {
        kind: kind.to_owned(),
        seq: SessionSeq::try_from(seq).map_err(|error| internal(error))?,
        time: now_ms(),
        data,
        ignorable: None,
        surface_op: if matches!(
            kind,
            "user/message"
                | "assistant/message"
                | "system/message"
                | "developer/message"
                | "tool/result"
        ) {
            Some(Value::String("append".into()))
        } else {
            None
        },
        source_event_seqs: None,
    })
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

fn descriptor_with_uplink(
    namespace: &str,
    method: &str,
    parameters: Vec<&str>,
    stream_mode: bool,
    uplink: bool,
) -> InvocationDescriptor {
    let mut descriptor = descriptor(namespace, method, parameters, stream_mode);
    descriptor.uplink = uplink.then_some(UplinkDescriptor {
        codec: TypertCodec::SrcJson,
    });
    descriptor
}

fn register_stream_with_uplink(
    dispatcher: &mut TypertGatewayDispatcher,
    namespace: &str,
    method: &str,
    parameters: Vec<&str>,
    uplink: bool,
    function: StreamHandlerFn,
) {
    dispatcher.register(RegisteredRemoteMethod {
        descriptor: descriptor_with_uplink(namespace, method, parameters, true, uplink),
        resources: Vec::new(),
        handler: Arc::new(StreamHandler { function }),
    });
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

fn register_commands_execute(
    dispatcher: &mut TypertGatewayDispatcher,
    backend: Arc<BrowserBackend>,
) {
    dispatcher
        .providers
        .register_lookup(Arc::new(CommandsAgentLookupProvider {
            backend: backend.clone(),
        }));
    let mut descriptor = descriptor("commands", "execute", vec![], false);
    descriptor.cancellation = true;
    descriptor.parameters = vec![
        InvocationParameterDescriptor {
            name: "agent".to_owned(),
            wire: "agentId".to_owned(),
            source: InvocationParameterSource::Lookup,
            lookup: Some("agent".to_owned()),
            codec: TypertCodec::SrcJson,
            accepts_undefined: false,
        },
        parameter("line"),
        parameter("submittedAttachments"),
    ];
    dispatcher.register(RegisteredRemoteMethod {
        descriptor,
        resources: Vec::new(),
        handler: Arc::new(UnaryHandler {
            function: Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let agent_id = decode(&args, 0, "commands/execute agentId")?;
                    let line = decode(&args, 1, "commands/execute line")?;
                    let submitted_attachments =
                        decode(&args, 2, "commands/execute submittedAttachments")?;
                    backend
                        .commands_execute(
                            agent_id,
                            line,
                            submitted_attachments,
                            invocation.signal.clone(),
                        )
                        .await
                })
            }),
        }),
    });
}

fn register_unary_cancellable(
    dispatcher: &mut TypertGatewayDispatcher,
    namespace: &str,
    method: &str,
    parameters: Vec<&str>,
    function: UnitHandlerFn,
) {
    let mut descriptor = descriptor(namespace, method, parameters, false);
    descriptor.cancellation = true;
    dispatcher.register(RegisteredRemoteMethod {
        descriptor,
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

fn decode_optional<T: DeserializeOwned>(
    args: &[Value],
    index: usize,
    what: &str,
) -> Result<Option<T>, RemoteFailure> {
    match args.get(index) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => serde_json::from_value(value.clone())
            .map(Some)
            .map_err(|error| bad_request(format!("invalid {what}: {error}"))),
    }
}

fn encode(value: impl Serialize) -> Result<Value, RemoteFailure> {
    serde_json::to_value(value)
        .map_err(|error| internal(format!("result serialization failed: {error}")))
}

/// Measure one already-decoded JSON payload without retaining a serialized
/// copy; ingress budgets reject the value before domain structures grow.
fn json_wire_len(value: &Value) -> usize {
    struct Len(usize);
    impl std::io::Write for Len {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 = self.0.saturating_add(bytes.len());
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut len = Len(0);
    serde_json::to_writer(&mut len, value)
        .map(|()| len.0)
        .unwrap_or(usize::MAX)
}

const SETTINGS_DOCUMENT_MAX_BYTES: usize = 1024 * 1024;
const SETTINGS_RETIRED_REVISION_LIMIT: usize = 1024;
const SETTINGS_WATCH_INTERVAL: Duration = Duration::from_millis(100);

/// RAII owner for the settings document observer. The task is aborted when the
/// last backend clone releases this owner; it never keeps the backend alive.
struct SettingsFileWatch {
    task: tokio::task::JoinHandle<()>,
}

impl SettingsFileWatch {
    fn spawn(
        file: Arc<PathBuf>,
        state: Arc<SyncMutex<Value>>,
        events: Arc<SyncMutex<Option<RemoteEventBroker>>>,
        io: Arc<AsyncMutex<()>>,
    ) -> Self {
        let task = tokio::spawn(async move {
            watch_settings_file(file, state, events, io).await;
        });
        Self { task }
    }
}

impl Drop for SettingsFileWatch {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Clone)]
pub(crate) struct SettingsBackend {
    file: Arc<PathBuf>,
    pub(crate) state: Arc<SyncMutex<Value>>,
    events: Arc<SyncMutex<Option<RemoteEventBroker>>>,
    io: Arc<AsyncMutex<()>>,
    _watch: Arc<SettingsFileWatch>,
}

fn settings_defaults() -> Value {
    json!({
        "ui-settings-general": {"welcomeNoticeVersion": null},
        "ui-settings-models": {"credentialOnboarding": null},
        "ui-settings-account": {"version": 1, "step": "welcome", "purpose": null, "process": null, "completion": null, "usage": "compact", "developerTools": false},
        "ui-chat": {"transcriptView": null, "collapseTiming": "completion", "foldedReplies": "all", "performanceUsage": "detailed", "linkOpening": "sidebar"},
        "ui-conversation": {"busyEnter": "queue"},
        "ui-settings": {"enabled": false},
        "locale": {"preference": null},
        "ui-theme": {"preference": "system"},
        "permission": {"defaultPreset": null},
        "action-cards": {"enabled": true},
        "session-log-deepseek": {"enabled": false},
        "llm": {"providers": {}},
    })
}

fn merge_json(target: &mut Value, patch: Value) {
    match (target, patch) {
        (Value::Object(target), Value::Object(patch)) => {
            for (key, value) in patch {
                merge_json(target.entry(key).or_insert(Value::Null), value);
            }
        }
        (target, patch) => *target = patch,
    }
}

async fn read_settings_document_bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = match tokio::fs::File::open(path).await {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let mut bytes = Vec::new();
    file.take((SETTINGS_DOCUMENT_MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .await
        .map_err(|error| error.to_string())?;
    if bytes.len() > SETTINGS_DOCUMENT_MAX_BYTES {
        return Err(format!(
            "settings document exceeds the {} byte budget",
            SETTINGS_DOCUMENT_MAX_BYTES
        ));
    }
    Ok(Some(bytes))
}

/// Project the durable document into the complete namespace value set it
/// represents. Revision metadata stays service-owned: a hand edit cannot move
/// the conflict clock backwards or forwards without changing a value.
fn parse_external_settings_document(
    bytes: Option<&[u8]>,
) -> Result<BTreeMap<String, Value>, String> {
    let document = match bytes {
        None => json!({}),
        Some(bytes) => serde_json::from_slice::<Value>(bytes)
            .map_err(|error| format!("invalid settings store: {error}"))?,
    };
    let document = document
        .as_object()
        .ok_or_else(|| "invalid settings store: root must be an object".to_owned())?;
    let mut rows = BTreeMap::new();
    for (ns, value) in settings_defaults().as_object().expect("defaults object") {
        rows.insert(ns.clone(), value.clone());
    }
    for (ns, row) in document {
        let row = row.as_object().ok_or_else(|| {
            format!("invalid settings store: namespace \"{ns}\" must be an object")
        })?;
        if !row.contains_key("value") {
            return Err(format!(
                "invalid settings store: namespace \"{ns}\" has no value"
            ));
        }
        rows.insert(ns.clone(), row.get("value").cloned().unwrap_or(Value::Null));
    }
    Ok(rows)
}

fn advanced_revision(revision: u64) -> u64 {
    revision.saturating_add(1)
}

/// Atomically adopt one complete external document and return revisioned
/// namespace change notifications. `retired` carries revisions across removal
/// and re-addition, matching the oracle Settings service's memory of inactive
/// namespaces without persisting that clock into the user-editable document.
fn apply_external_settings_rows(
    state: &Arc<SyncMutex<Value>>,
    incoming: BTreeMap<String, Value>,
    retired: &mut BTreeMap<String, u64>,
) -> Vec<(String, u64)> {
    let mut rows = state.lock().expect("settings state poisoned");
    let object = rows.as_object_mut().expect("settings object");
    let current = object
        .iter()
        .map(|(ns, row)| {
            (
                ns.clone(),
                (
                    row.get("value").cloned(),
                    row.get("revision").and_then(Value::as_u64).unwrap_or(0),
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let names = current
        .keys()
        .cloned()
        .chain(incoming.keys().cloned())
        .collect::<BTreeSet<_>>();
    let mut next = serde_json::Map::new();
    let mut changes = Vec::new();
    for ns in names {
        match (current.get(&ns), incoming.get(&ns)) {
            (Some((previous_value, previous_revision)), Some(value)) => {
                let unchanged = previous_value.as_ref() == Some(value);
                let revision = if unchanged {
                    *previous_revision
                } else {
                    advanced_revision(*previous_revision)
                };
                if !unchanged {
                    changes.push((ns.clone(), revision));
                }
                next.insert(ns, json!({"value": value, "revision": revision}));
            }
            (None, Some(value)) => {
                let revision = retired.remove(&ns).map(advanced_revision).unwrap_or(0);
                changes.push((ns.clone(), revision));
                next.insert(ns, json!({"value": value, "revision": revision}));
            }
            (Some((_, previous_revision)), None) => {
                let revision = advanced_revision(*previous_revision);
                // Arbitrary file keys can churn forever; cap the oracle's inactive-namespace
                // memory rather than letting an adversarial document sequence grow the task.
                if retired.len() >= SETTINGS_RETIRED_REVISION_LIMIT {
                    retired.clear();
                }
                retired.insert(ns.clone(), revision);
                changes.push((ns, revision));
            }
            (None, None) => {}
        }
    }
    *object = next;
    changes
}

fn publish_settings_changes(
    events: &Arc<SyncMutex<Option<RemoteEventBroker>>>,
    changes: Vec<(String, u64)>,
) {
    let Some(broker) = events
        .lock()
        .expect("settings events poisoned")
        .as_ref()
        .cloned()
    else {
        return;
    };
    for (ns, revision) in changes {
        broker.publish_notification(
            "settings/document-updated",
            vec![json!(ns), json!(revision)],
        );
    }
}

fn warn_settings_reload_once(last_error: &mut Option<String>, error: String) {
    if last_error.as_ref() != Some(&error) {
        tracing::warn!(%error, "settings document reload failed");
        *last_error = Some(error);
    }
}

/// Poll the exact document path, including deletion and recreation. Polling
/// mirrors the native HMR watcher and keeps this observer platform-neutral;
/// reads are byte-capped, serialized against service writes, and owned by the
/// backend's RAII watch handle.
async fn watch_settings_file(
    file: Arc<PathBuf>,
    state: Arc<SyncMutex<Value>>,
    events: Arc<SyncMutex<Option<RemoteEventBroker>>>,
    io: Arc<AsyncMutex<()>>,
) {
    let mut interval = tokio::time::interval(SETTINGS_WATCH_INTERVAL);
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut observed = None::<Option<Vec<u8>>>;
    let mut retired = BTreeMap::new();
    let mut last_error = None;
    loop {
        interval.tick().await;
        let _serialized = io.lock().await;
        let bytes = match read_settings_document_bytes(&file).await {
            Ok(bytes) => bytes,
            Err(error) => {
                warn_settings_reload_once(&mut last_error, error);
                continue;
            }
        };
        if observed.as_ref() == Some(&bytes) {
            continue;
        }
        observed = Some(bytes.clone());
        let incoming = match parse_external_settings_document(bytes.as_deref()) {
            Ok(incoming) => incoming,
            Err(error) => {
                warn_settings_reload_once(&mut last_error, error);
                continue;
            }
        };
        let changes = apply_external_settings_rows(&state, incoming, &mut retired);
        publish_settings_changes(&events, changes);
        last_error = None;
    }
}

impl SettingsBackend {
    pub(crate) async fn open(state_root: &Path) -> Result<Self, String> {
        let file = state_root.join("settings.json");
        let mut rows = match read_settings_document_bytes(&file).await? {
            Some(bytes) => serde_json::from_slice::<Value>(&bytes)
                .map_err(|error| format!("invalid settings store: {error}"))?,
            None => json!({}),
        };
        if !rows.is_object() {
            return Err("invalid settings store: root must be an object".into());
        }
        for (ns, value) in settings_defaults().as_object().expect("defaults object") {
            rows.as_object_mut()
                .expect("settings object")
                .entry(ns.clone())
                .or_insert_with(|| json!({"value": value, "revision": 0}));
        }
        let file = Arc::new(file);
        let state = Arc::new(SyncMutex::new(rows));
        let events = Arc::new(SyncMutex::new(None));
        let io = Arc::new(AsyncMutex::new(()));
        let watch = Arc::new(SettingsFileWatch::spawn(
            file.clone(),
            state.clone(),
            events.clone(),
            io.clone(),
        ));
        let backend = Self {
            file,
            state,
            events,
            io,
            _watch: watch,
        };
        backend.persist().await.map_err(|error| error.message)?;
        Ok(backend)
    }

    fn namespace_row(ns: &str, value: &Value, revision: u64) -> Value {
        json!({
            "ns": ns,
            "autoGenerate": false,
            "schema": {"type": "object"},
            "value": value,
            "base": value,
            "user": value,
            "revision": revision,
            "applies": "live",
            "secrets": []
        })
    }

    async fn persist_unlocked(&self) -> Result<(), RemoteFailure> {
        let text =
            serde_json::to_string_pretty(&*self.state.lock().expect("settings state poisoned"))
                .map_err(|error| internal(error.to_string()))?;
        let tmp = self.file.with_extension("json.tmp");
        tokio::fs::write(&tmp, text)
            .await
            .map_err(|error| internal(error.to_string()))?;
        tokio::fs::rename(&tmp, &*self.file)
            .await
            .map_err(|error| internal(error.to_string()))
    }

    async fn persist(&self) -> Result<(), RemoteFailure> {
        let _serialized = self.io.lock().await;
        self.persist_unlocked().await
    }

    fn set_event_broker(&self, broker: RemoteEventBroker) {
        *self.events.lock().expect("settings events poisoned") = Some(broker);
    }

    async fn write(
        &self,
        ns: String,
        expected: Option<u64>,
        change: impl FnOnce(&mut Value) -> Result<(), RemoteFailure>,
    ) -> Result<Value, RemoteFailure> {
        let _serialized = self.io.lock().await;
        let namespace = ns.clone();
        {
            let mut rows = self.state.lock().expect("settings state poisoned");
            let row = rows
                .as_object_mut()
                .ok_or_else(|| internal("invalid settings store"))?
                .entry(ns.clone())
                .or_insert_with(|| json!({"value": {}, "revision": 0}));
            let revision = row.get("revision").and_then(Value::as_u64).unwrap_or(0);
            if let Some(expected) = expected {
                if expected != revision {
                    return Err(RemoteFailure::with_details(
                        "settings/conflict",
                        format!(
                            "settings revision conflict: expected {expected}, actual {revision}"
                        ),
                        json!({"ns": ns, "expected": expected, "actual": revision})
                            .as_object()
                            .expect("details object")
                            .clone(),
                    ));
                }
            }
            let value = row
                .get_mut("value")
                .ok_or_else(|| internal("invalid settings namespace"))?;
            change(value).map_err(|error| {
                RemoteFailure::with_details(
                    if error.code == "settings/conflict" {
                        "settings/conflict"
                    } else {
                        "settings/rejected"
                    },
                    error.message,
                    error.details,
                )
            })?;
            row["revision"] = json!(advanced_revision(revision));
        }
        self.persist_unlocked().await?;
        let (value, revision) = {
            let rows = self.state.lock().expect("settings state poisoned");
            let row = rows
                .get(&namespace)
                .ok_or_else(|| internal("invalid settings namespace"))?;
            (
                row.get("value").cloned().unwrap_or_else(|| json!({})),
                row.get("revision").and_then(Value::as_u64).unwrap_or(0),
            )
        };
        publish_settings_changes(&self.events, vec![(namespace.clone(), revision)]);
        Ok(Self::namespace_row(&namespace, &value, revision))
    }

    pub(crate) async fn update(
        &self,
        ns: String,
        patch: Value,
        expected: Option<u64>,
    ) -> Result<Value, RemoteFailure> {
        self.write(ns, expected, move |value| {
            if !patch.is_object() {
                return Err(bad_request("settings patch must be an object"));
            }
            merge_json(value, patch);
            Ok(())
        })
        .await
    }

    async fn replace(
        &self,
        ns: String,
        replacement: Value,
        expected: Option<u64>,
    ) -> Result<Value, RemoteFailure> {
        self.write(ns, expected, move |value| {
            if !replacement.is_object() {
                return Err(bad_request("settings section must be an object"));
            }
            *value = replacement;
            Ok(())
        })
        .await
    }

    async fn mutate(
        &self,
        ns: String,
        ops: Value,
        expected: Option<u64>,
    ) -> Result<Value, RemoteFailure> {
        self.write(ns, expected, move |value| {
            let Some(ops) = ops.as_array() else {
                return Err(bad_request("settings ops must be an array"));
            };
            for op in ops {
                let path = op
                    .get("path")
                    .and_then(Value::as_array)
                    .and_then(|path| path.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
                    .ok_or_else(|| bad_request("invalid settings path"))?;
                if path.is_empty() || path.len() > 32 {
                    return Err(bad_request("invalid settings path"));
                }
                let mut node = &mut *value;
                for key in &path[..path.len() - 1] {
                    if !node.is_object() {
                        *node = json!({});
                    }
                    node = node
                        .as_object_mut()
                        .and_then(|object| object.get_mut(*key))
                        .ok_or_else(|| bad_request("invalid settings path"))?;
                }
                let object = node
                    .as_object_mut()
                    .ok_or_else(|| bad_request("invalid settings target"))?;
                let last = *path.last().expect("nonempty path");
                match op.get("op").and_then(Value::as_str) {
                    Some("set") => {
                        object.insert(
                            last.to_owned(),
                            op.get("value").cloned().unwrap_or(Value::Null),
                        );
                    }
                    Some("unset") => {
                        object.remove(last);
                    }
                    _ => return Err(bad_request("invalid settings operation")),
                }
            }
            Ok(())
        })
        .await
    }
}

fn settings_write_error(error: RemoteFailure, ns: &str) -> settings_controller::SettingsWriteError {
    if error.code == "settings/conflict" {
        let expected = error
            .details
            .get("expected")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let actual = error
            .details
            .get("actual")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        return settings_controller::SettingsWriteError::Conflict(
            settings_controller::SettingsConflictFacts {
                message: format!(
                    "settings namespace \"{ns}\" changed since it was read (expected revision {expected}, now {actual})"
                ),
                expected,
                actual,
            },
        );
    }
    settings_controller::SettingsWriteError::Rejected(error.message)
}

#[async_trait]
impl settings_controller::SettingsFormsPort for SettingsBackend {
    fn writable(&self) -> bool {
        true
    }

    fn describe_redacted(&self) -> Result<Vec<settings_controller::SettingsDescriptor>, String> {
        let rows = self.state.lock().expect("settings state poisoned");
        let mut namespaces = rows
            .as_object()
            .map(|rows| {
                rows.iter()
                    .map(|(ns, row)| settings_controller::SettingsDescriptor {
                        ns: ns.clone(),
                        auto_generate: false,
                        schema: json!({"type": "object"}),
                        value: row.get("value").cloned().unwrap_or(Value::Null),
                        base: row.get("value").cloned(),
                        user: row.get("value").cloned(),
                        revision: row.get("revision").and_then(Value::as_u64).unwrap_or(0),
                        applies: settings_controller::SettingsApplies::Live,
                        secrets: Some(Vec::new()),
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        namespaces.sort_by(|left, right| left.ns.cmp(&right.ns));
        Ok(namespaces)
    }

    async fn update(
        &self,
        ns: &str,
        patch: serde_json::Map<String, Value>,
        expected_revision: Option<u64>,
    ) -> Result<(), settings_controller::SettingsWriteError> {
        SettingsBackend::update(self, ns.to_owned(), Value::Object(patch), expected_revision)
            .await
            .map(|_| ())
            .map_err(|error| settings_write_error(error, ns))
    }

    async fn replace(
        &self,
        ns: &str,
        section: serde_json::Map<String, Value>,
        expected_revision: Option<u64>,
    ) -> Result<(), settings_controller::SettingsWriteError> {
        SettingsBackend::replace(
            self,
            ns.to_owned(),
            Value::Object(section),
            expected_revision,
        )
        .await
        .map(|_| ())
        .map_err(|error| settings_write_error(error, ns))
    }

    async fn mutate(
        &self,
        ns: &str,
        ops: Vec<settings_controller::SettingsPathOpView>,
        expected_revision: Option<u64>,
    ) -> Result<(), settings_controller::SettingsWriteError> {
        let ops = serde_json::to_value(ops).map_err(|error| {
            settings_controller::SettingsWriteError::Rejected(error.to_string())
        })?;
        SettingsBackend::mutate(self, ns.to_owned(), ops, expected_revision)
            .await
            .map(|_| ())
            .map_err(|error| settings_write_error(error, ns))
    }

    async fn prepare_document(&self) -> Result<String, String> {
        Ok(self.file.to_string_lossy().into_owned())
    }
}

#[derive(Clone)]
struct CredentialsBackend {
    provider: Arc<dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider>,
}

pub(crate) struct BackendModelApiKeyResolver {
    provider: Arc<dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider>,
}

impl BackendModelApiKeyResolver {
    pub(crate) fn new(
        provider: Arc<dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider>,
    ) -> Self {
        Self { provider }
    }
}

#[async_trait]
impl ModelApiKeyResolver for BackendModelApiKeyResolver {
    async fn resolve_api_key(&self, reference: &str) -> Result<Option<String>, String> {
        let reference = CredentialRef::new(reference).map_err(|error| error.to_string())?;
        self.provider
            .resolve(&reference)
            .await
            .map_err(|error| error.to_string())
            .map(|resolved| resolved.map(|resolved| resolved.value))
    }
}

impl CredentialsBackend {
    async fn open(state_root: &Path) -> Result<Self, String> {
        let path = state_root.join(".credentials.yaml");
        let provider =
            dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider::open(
                dsh_credentials_credentials_local::units::u005b::Config {
                    path: Some(path.to_string_lossy().into_owned()),
                    dsh_home: None,
                    watch: Some(false),
                    debounce_ms: None,
                },
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(Self {
            provider: Arc::new(provider),
        })
    }
}

#[async_trait]
impl settings_controller::CredentialProviderPort for CredentialsBackend {
    async fn describe(
        &self,
        reference: &str,
    ) -> Result<settings_controller::CredentialInfo, String> {
        let reference = CredentialRef::new(reference).map_err(|error| error.to_string())?;
        let info = self
            .provider
            .describe(&reference)
            .await
            .map_err(|error| error.to_string())?;
        Ok(settings_controller::CredentialInfo {
            configured: info.configured,
            source: info.source,
            writable: info.writable,
            masked: info.masked,
        })
    }

    async fn set(&self, reference: &str, value: &str) -> Result<(), String> {
        let reference = CredentialRef::new(reference).map_err(|error| error.to_string())?;
        self.provider
            .set(&reference, value)
            .await
            .map_err(|error| error.to_string())
    }

    async fn unset(&self, reference: &str) -> Result<(), String> {
        let reference = CredentialRef::new(reference).map_err(|error| error.to_string())?;
        self.provider
            .unset(&reference)
            .await
            .map_err(|error| error.to_string())
    }
}

struct ScopedSettingsCancellation {
    token: settings_controller::CancelToken,
    forward_task: tokio::task::JoinHandle<()>,
}

impl Drop for ScopedSettingsCancellation {
    fn drop(&mut self) {
        self.forward_task.abort();
        self.token.cancel();
    }
}

fn settings_cancellation(
    signal: &dsh_api_gateway::units::u001::types::CancelToken,
) -> ScopedSettingsCancellation {
    let token = settings_controller::CancelToken::new();
    let gateway = signal.clone();
    let forwarded = token.clone();
    let forward_task = tokio::spawn(async move {
        gateway.wait().await;
        forwarded.cancel();
    });
    ScopedSettingsCancellation {
        token,
        forward_task,
    }
}

struct ScopedLlmCancellation {
    token: TokioCancellationToken,
    forward_task: tokio::task::JoinHandle<()>,
}

impl Drop for ScopedLlmCancellation {
    fn drop(&mut self) {
        self.forward_task.abort();
        self.token.cancel();
    }
}

fn llm_cancellation(
    signal: &dsh_api_gateway::units::u001::types::CancelToken,
) -> ScopedLlmCancellation {
    let token = TokioCancellationToken::new();
    if signal.is_cancelled() {
        token.cancel();
    }
    let gateway = signal.clone();
    let forwarded = token.clone();
    let forward_task = tokio::spawn(async move {
        gateway.wait().await;
        forwarded.cancel();
    });
    ScopedLlmCancellation {
        token,
        forward_task,
    }
}

struct ScopedTerminalCancellation {
    token: TerminalCancelToken,
    forward_task: tokio::task::JoinHandle<()>,
}

impl Drop for ScopedTerminalCancellation {
    fn drop(&mut self) {
        self.forward_task.abort();
        self.token.abort("terminal invocation scope ended");
    }
}

fn terminal_cancellation(
    signal: &dsh_api_gateway::units::u001::types::CancelToken,
) -> ScopedTerminalCancellation {
    let token = TerminalCancelToken::new();
    let gateway = signal.clone();
    let forwarded = token.clone();
    let forward_task = tokio::spawn(async move {
        gateway.wait().await;
        forwarded.abort(gateway.reason().unwrap_or_else(|| "cancelled".into()));
    });
    ScopedTerminalCancellation {
        token,
        forward_task,
    }
}

fn terminal_failure(error: TerminalControllerError) -> RemoteFailure {
    match error {
        TerminalControllerError::Remote(remote) => {
            let details = remote.details.as_object().cloned().unwrap_or_default();
            RemoteFailure::with_details(remote.code, remote.message, details)
        }
        TerminalControllerError::Validation(message) => bad_request(message),
        TerminalControllerError::Cancelled(message) => failure("gateway/cancelled", message),
        TerminalControllerError::Execution(message) => internal(message),
    }
}

fn follower_failure(
    error: dsh_api_terminal_controller::units::u004b::stream::TerminalFollowerError,
) -> RemoteFailure {
    failure("gateway/internal", error.0)
}

/// Cold-session projection facade: the registry's lazy catch-up folds the
/// persisted log in commit order, so a passive read serves exact values
/// without activating anything. The token is stable per session id for the
/// host process lifetime, so repeated reads advance the same watermark cells
/// incrementally instead of refolding — and the cells of one session never
/// duplicate. Events are shared by reference-counted slice rather than copied
/// into the facade.
struct BackendProjectionSession {
    token: u64,
    header_json: Value,
    inherited: u64,
    events: Arc<Vec<EventEnvelope>>,
}

impl ProjectionSession for BackendProjectionSession {
    fn token(&self) -> u64 {
        self.token
    }

    fn header(&self) -> Value {
        self.header_json.clone()
    }

    fn inherited_event_count(&self) -> u64 {
        self.inherited
    }

    fn seq(&self) -> u64 {
        self.events.len() as u64
    }

    fn events_since(&self, from: u64) -> Vec<ProjectionEvent> {
        self.events
            .iter()
            .skip(from as usize)
            .map(projection_event)
            .collect()
    }
}

enum ComposedDirectoryPicker {
    Native(Arc<DirectoryPickerNativeCapability>),
    Browse(DirectoryPickerBrowseCapability),
}

impl ComposedDirectoryPicker {
    fn kind(&self) -> &'static str {
        match self {
            Self::Native(_) => "native",
            Self::Browse(_) => "browse",
        }
    }
}

/// Explicit backend-composition choices that the oracle exposes as Workspace
/// controller and directory-picker configuration.
pub struct BrowserBackendOptions {
    pub documents_directory: Option<String>,
    pub documents_lookup_timeout: Duration,
    pub directory_picker: DirectoryPickerBackendKind,
    pub legacy_tools: Option<LegacyToolingConfig>,
    /// Compose the standalone Web profile's persistent manager. Desktop Hosts
    /// set this false and inject the booted profile's manager instead.
    pub compose_plugin_manager: bool,
    /// Deployment cap matching the oracle workspace-files `maxEntries` config.
    pub workspace_file_max_entries: usize,
}

impl Default for BrowserBackendOptions {
    fn default() -> Self {
        Self {
            documents_directory: None,
            documents_lookup_timeout: Duration::from_secs(10),
            directory_picker: DirectoryPickerBackendKind::Browse,
            legacy_tools: None,
            compose_plugin_manager: true,
            workspace_file_max_entries: crate::workspace_files::DEFAULT_MAX_ENTRIES,
        }
    }
}

/// Oracle legacy-tooling composition for the command plane.
///
/// In the TypeScript oracle the builtin tools activate as Cordis plugins
/// against the live runtime. In the hybrid composition they execute inside
/// the isolated Node compatibility worker; `entries` activate in order
/// (service providers before consumers, exactly like the oracle tree) and
/// their `ctx.tools.register` calls mirror into the command plane's native
/// registry. `payload_root` is a materialized legacy payload directory
/// containing `node_modules` (see `apps/dsh/src/assets/
/// legacy-payload-materializer.mjs`).
#[derive(Debug, Clone)]
pub struct LegacyToolingConfig {
    pub payload_root: PathBuf,
    pub entries: Vec<LegacyToolingEntry>,
}

#[derive(Debug, Clone)]
pub struct LegacyToolingEntry {
    pub id: String,
    pub specifier: String,
    pub config: Value,
}

fn bridged_tokio_cancellation(
    signal: &dsh_api_gateway::units::u001::types::CancelToken,
) -> (TokioCancellationToken, tokio::task::JoinHandle<()>) {
    let local = TokioCancellationToken::new();
    if signal.is_cancelled() {
        local.cancel();
    }
    let forwarded = local.clone();
    let signal = signal.clone();
    let bridge = tokio::spawn(async move {
        signal.wait().await;
        forwarded.cancel();
    });
    (local, bridge)
}

fn bridged_browse_cancellation(
    signal: &dsh_api_gateway::units::u001::types::CancelToken,
) -> (BrowseAbortSignal, tokio::task::JoinHandle<()>) {
    let local = BrowseAbortSignal::new();
    if signal.is_cancelled() {
        local.abort(
            signal
                .reason()
                .unwrap_or_else(|| "This operation was aborted".into()),
        );
    }
    let forwarded = local.clone();
    let signal = signal.clone();
    let bridge = tokio::spawn(async move {
        signal.wait().await;
        forwarded.abort(
            signal
                .reason()
                .unwrap_or_else(|| "This operation was aborted".into()),
        );
    });
    (local, bridge)
}

/// Oracle-faithful foreground `bash` tool surface used by the native browser
/// command plane while the legacy JavaScript compatibility lane is migrated.
/// It executes through the real shell and preserves the oracle's model-visible
/// output markers for foreground completion and timeout.
fn bash_result_text(value: &Value) -> String {
    let stream = |key: &str| {
        value
            .get(key)
            .and_then(|stream| stream.get("text"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let mut body = stream("stdout");
    let stderr = stream("stderr");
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
    if value.get("timedOut").and_then(Value::as_bool) == Some(true) {
        markers.push(format!(
            "[timed out after {}ms]",
            value
                .get("timeoutMs")
                .and_then(Value::as_f64)
                .unwrap_or_default()
        ));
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

struct BashTempFiles {
    stdout: PathBuf,
    stderr: PathBuf,
}

impl BashTempFiles {
    fn create() -> Result<(Self, std::fs::File, std::fs::File), HarnessError> {
        let id = uuid::Uuid::new_v4();
        let root = std::env::temp_dir();
        let files = Self {
            stdout: root.join(format!("dsh-bash-{id}.stdout")),
            stderr: root.join(format!("dsh-bash-{id}.stderr")),
        };
        let stdout = std::fs::File::create(&files.stdout).map_err(|error| {
            HarnessError::type_error(format!("bash output file failed: {error}"))
        })?;
        let stderr = std::fs::File::create(&files.stderr).map_err(|error| {
            HarnessError::type_error(format!("bash error file failed: {error}"))
        })?;
        Ok((files, stdout, stderr))
    }

    fn read_capped(path: &std::path::Path) -> (String, bool) {
        const CAP: usize = 32 * 1024;
        let bytes = std::fs::read(path).unwrap_or_default();
        let truncated = bytes.len() > CAP;
        let start = bytes.len().saturating_sub(CAP);
        (
            String::from_utf8_lossy(&bytes[start..]).into_owned(),
            truncated,
        )
    }

    fn stdout(&self) -> (String, bool) {
        Self::read_capped(&self.stdout)
    }
    fn stderr(&self) -> (String, bool) {
        Self::read_capped(&self.stderr)
    }
}

impl Drop for BashTempFiles {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.stdout);
        let _ = std::fs::remove_file(&self.stderr);
    }
}

type NativeObservations = Arc<SyncMutex<HashMap<String, Arc<Observations>>>>;

fn native_tool_cwd(exec: &ToolRunContext, fallback: &str) -> PathBuf {
    exec.agent
        .as_ref()
        .and_then(|agent| agent.header().cwd)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(fallback))
}

fn native_fs_error(error: dsh_fs_fs::FsError) -> HarnessError {
    HarnessError::named("FsError", error.to_string(), error.code.as_str())
}

fn native_fs_tool_error(error: dsh_fs_fs::units::u113a::tool_facade::ToolError) -> HarnessError {
    HarnessError::named(error.name, error.message, error.code)
}

fn native_search_error(error: dsh_fs_tool_fs_search::units::u110a::SearchError) -> HarnessError {
    HarnessError::named("SearchError", error.message, error.code)
}

fn native_args_error(error: dsh_fs_tool_fs_search::units::u110a::ToolArgsError) -> HarnessError {
    HarnessError::named("ToolArgsError", error.to_string(), "INVALID_ARGS")
}

fn native_observations(
    observations: &NativeObservations,
    exec: &ToolRunContext,
) -> Option<Arc<Observations>> {
    let agent = exec.agent.as_ref()?;
    let key = agent.id().as_str().to_owned();
    Some(
        observations
            .lock()
            .expect("native filesystem observations poisoned")
            .entry(key)
            .or_insert_with(|| Arc::new(Observations::default()))
            .clone(),
    )
}

fn fs_context(exec: &ToolRunContext, fallback: &str) -> FsToolContext {
    let cancellation = tokio_util::sync::CancellationToken::new();
    if exec.signal().aborted() {
        cancellation.cancel();
    } else {
        let signal = exec.signal();
        let forwarded = cancellation.clone();
        tokio::spawn(async move {
            signal.wait().await;
            forwarded.cancel();
        });
    }
    FsToolContext {
        cwd: native_tool_cwd(exec, fallback),
        cancellation,
    }
}

fn native_fs_tool(
    operation: Operation,
    context: &FsToolContext,
    observations: Option<Arc<Observations>>,
) -> Result<FsTool, HarnessError> {
    let provider =
        Arc::new(LocalFileSystem::new(&context.cwd, 10 * 1024 * 1024).map_err(native_fs_error)?);
    Ok(FsTool::new(
        operation,
        provider,
        observations.map_or(ObservationPolicy::Agentless, ObservationPolicy::Session),
    ))
}

fn register_fs_operation(
    registry: &ToolRegistry,
    operation: Operation,
    fallback_cwd: &str,
    observations: NativeObservations,
) -> Result<ToolRegistration, String> {
    let (name, description, parameters, output_schema, render): (
        &'static str,
        &'static str,
        Value,
        Value,
        Arc<dsh_core_tools::units::u022b::RenderFn>,
    ) = match operation {
        Operation::Read(caps) => (
            "read",
            "Read a UTF-8 text file and return line-numbered content.",
            json!({
                "file_path": {"type":"string","required":true,"description":"Path to read, resolved by the filesystem backend."},
                "offset": {"type":"number","description":"1-based first line to return. Defaults to 1."},
                "limit": {"type":"number","description":format!("Maximum number of lines to return. Defaults to {}.", caps.limit)}
            }),
            json!({"type":"object","additionalProperties":false,"properties":{
                "path":{"type":"string","required":true},
                "offset":{"type":"integer","required":true},
                "lines":{"type":"array","required":true,"items":{"type":"object","additionalProperties":false,"properties":{"number":{"type":"integer","required":true},"text":{"type":"string","required":true}}}},
                "totalLines":{"type":"integer","required":true},
                "truncatedByBytes":{"type":"boolean"}
            }}),
            Arc::new(|_args, value| {
                let lines = serde_json::from_value::<Vec<FileTextLine>>(
                    value.get("lines").cloned().unwrap_or_else(|| json!([])),
                )
                .map_err(|error| HarnessError::type_error(error.to_string()))?;
                let outcome = FileReadOutcome {
                    offset: value.get("offset").and_then(Value::as_u64).unwrap_or(1) as usize,
                    lines,
                    total_lines: value.get("totalLines").and_then(Value::as_u64).unwrap_or(0)
                        as usize,
                    truncated_by_bytes: value
                        .get("truncatedByBytes")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                };
                Ok(vec![ContentBlock::Text {
                    text: format_read_output(
                        value
                            .get("path")
                            .and_then(Value::as_str)
                            .unwrap_or_default(),
                        &outcome,
                    ),
                    extra: Default::default(),
                }])
            }),
        ),
        Operation::Write => (
            "write",
            "Create or fully replace a UTF-8 text file.",
            json!({
                "file_path": {"type":"string","required":true,"description":"Path to write, resolved by the filesystem backend. Provide `file_path` before `content` in the arguments."},
                "content": {"type":"string","required":true,"description":"Full UTF-8 text content to write."}
            }),
            json!({"type":"object","additionalProperties":false,"properties":{
                "path":{"type":"string","required":true},
                "operation":{"type":"string","required":true,"enum":["create","update"]},
                "before":{"required":true,"oneOf":[{"type":"string"},{"type":"null"}]},
                "after":{"type":"string","required":true}
            }}),
            Arc::new(|_args, value| {
                Ok(vec![ContentBlock::Text {
                    text: format_write_output(
                        value
                            .get("path")
                            .and_then(Value::as_str)
                            .unwrap_or_default(),
                        value.get("operation").and_then(Value::as_str) == Some("create"),
                    ),
                    extra: Default::default(),
                }])
            }),
        ),
        Operation::Edit => (
            "edit",
            "Edit an existing UTF-8 text file by replacing literal text.",
            json!({
                "file_path": {"type":"string","required":true,"description":"Path to edit, resolved by the filesystem backend. Provide `file_path` before `old_string` and `new_string` in the arguments."},
                "old_string": {"type":"string","required":true,"description":"Literal text to replace."},
                "new_string": {"type":"string","required":true,"description":"Literal replacement text. Use an empty string to delete the match."},
                "replace_all": {"type":"boolean","description":"Replace all matches. Defaults to false; when false, old_string must appear exactly once."}
            }),
            json!({"type":"object","additionalProperties":false,"properties":{
                "path":{"type":"string","required":true},
                "before":{"type":"string","required":true},
                "after":{"type":"string","required":true}
            }}),
            Arc::new(|args, value| {
                Ok(vec![ContentBlock::Text {
                    text: format_edit_output(
                        value
                            .get("path")
                            .and_then(Value::as_str)
                            .unwrap_or_default(),
                        args.get("replace_all")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    ),
                    extra: Default::default(),
                }])
            }),
        ),
    };
    let fallback = fallback_cwd.to_owned();
    let definition = define_tool(DefineToolOptions {
        name: name.into(),
        description: description.into(),
        parameters,
        output_schema,
        render,
        presentation_meta: Some(Arc::new(|_args, value| {
            let mut meta = serde_json::Map::new();
            if let Some(path) = value.get("path").cloned() {
                meta.insert("path".into(), path);
            }
            if let Some(operation) = value.get("operation").cloned() {
                meta.insert("operation".into(), operation);
            }
            if let Some(offset) = value.get("offset").cloned() {
                meta.insert("offset".into(), offset);
            }
            if let Some(lines) = value.get("lines").cloned() {
                meta.insert("lines".into(), lines);
            }
            if let Some(total) = value.get("totalLines").cloned() {
                meta.insert("totalLines".into(), total);
            }
            Ok(Value::Object(meta))
        })),
        defer_loading: None,
        timeout_ms: Some(120_000.0),
        is_concurrency_safe: Some(Arc::new(move |_| matches!(operation, Operation::Read(_)))),
        execute: Arc::new(move |args, exec| {
            let fallback = fallback.clone();
            let observations = observations.clone();
            Box::pin(async move {
                let context = fs_context(&exec, &fallback);
                let tool = native_fs_tool(
                    operation,
                    &context,
                    native_observations(&observations, &exec),
                )?;
                let result = FsToolContract::execute(&tool, args, &context)
                    .await
                    .map_err(native_fs_tool_error);
                context.cancellation.cancel();
                result
            })
        }),
        project_content: None,
        finalize_content: None,
        present_call: None,
        present_result: None,
    })
    .map_err(|error| format!("native {name} tool definition failed: {error}"))?;
    registry
        .register(Arc::new(definition))
        .map_err(|error| format!("native {name} tool registration failed: {error}"))
}

fn register_native_search_tools(
    registry: &ToolRegistry,
    fallback_cwd: &str,
) -> Result<Vec<ToolRegistration>, String> {
    let fallback_glob = fallback_cwd.to_owned();
    let glob = define_tool(DefineToolOptions {
        name: "glob".into(),
        description: "Find files matching a glob pattern, sorted by modification time.".into(),
        parameters: json!({
            "pattern":{"type":"string","required":true,"description":"Glob pattern to match files."},
            "path":{"type":"string","description":"Directory to search. Defaults to the session workspace."}
        }),
        output_schema: json!({"type":"object","additionalProperties":false,"properties":{
            "root":{"type":"string","required":true},
            "paths":{"type":"array","required":true,"items":{"type":"string"}}
        }}),
        render: Arc::new(|_args, value| {
            let paths = value.get("paths").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>();
            let root = value.get("root").and_then(Value::as_str).unwrap_or(".");
            Ok(vec![ContentBlock::Text { text: render_glob_paths(&paths, SearchCaps::default(), root, None), extra: Default::default() }])
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: Some(30_000.0),
        is_concurrency_safe: Some(Arc::new(|_| true)),
        execute: Arc::new(move |args, exec| {
            let fallback = fallback_glob.clone();
            Box::pin(async move {
                let input = parse_glob_args(
                    args.get("pattern").and_then(Value::as_str).unwrap_or_default(),
                    args.get("path").and_then(Value::as_str),
                ).map_err(native_args_error)?;
                if exec.signal().aborted() {
                    return Err(HarnessError::abort("tool call aborted", "ABORTED"));
                }
                let cwd = native_tool_cwd(&exec, &fallback);
                let value = tokio::task::spawn_blocking(move || execute_glob(&input, &cwd, SearchCaps::default()))
                    .await
                    .map_err(|error| HarnessError::named("SearchError", error.to_string(), "SEARCH_FAILED"))?
                    .map_err(native_search_error)?;
                Ok(json!({"root":value.root,"paths":value.paths}))
            })
        }),
        project_content: None,
        finalize_content: None,
        present_call: None,
        present_result: None,
    }).map_err(|error| format!("native glob tool definition failed: {error}"))?;
    let grep_fallback = fallback_cwd.to_owned();
    let grep = define_tool(DefineToolOptions {
        name: "grep".into(),
        description: "Search file contents with a ripgrep regular expression.".into(),
        parameters: json!({
            "pattern":{"type":"string","required":true,"description":"Ripgrep regular expression to search for."},
            "path":{"type":"string","description":"File or directory to search. Defaults to the session workspace."},
            "include":{"type":"string","description":"One positive glob filter such as `*.rs` or `*.{ts,tsx}`."}
        }),
        output_schema: json!({"type":"object","additionalProperties":false,"properties":{
            "matches":{"type":"array","required":true,"items":{"type":"object","additionalProperties":false,"properties":{
                "path":{"type":"string","required":true},"lineNumber":{"type":"integer","required":true},"line":{"type":"string","required":true}}}}
        }}),
        render: Arc::new(|_args, value| {
            let matches = serde_json::from_value::<Vec<dsh_fs_tool_fs_search::units::u110a::GrepMatch>>(value.get("matches").cloned().unwrap_or_else(|| json!([])))
                .map_err(|error| HarnessError::type_error(error.to_string()))?;
            let retained = retain_grep_matches(&matches, SearchCaps::default().grep_max_matches, SearchCaps::default().grep_max_line_bytes);
            Ok(vec![ContentBlock::Text { text: format_retained_grep(&retained, None), extra: Default::default() }])
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: Some(30_000.0),
        is_concurrency_safe: Some(Arc::new(|_| true)),
        execute: Arc::new(move |args, exec| {
            let fallback = grep_fallback.clone();
            Box::pin(async move {
                let input = parse_grep_args(
                    args.get("pattern").and_then(Value::as_str).unwrap_or_default(),
                    args.get("path").and_then(Value::as_str),
                    args.get("include").and_then(Value::as_str),
                ).map_err(native_args_error)?;
                if exec.signal().aborted() {
                    return Err(HarnessError::abort("tool call aborted", "ABORTED"));
                }
                let cwd = native_tool_cwd(&exec, &fallback);
                let value = tokio::task::spawn_blocking(move || execute_grep(&input, &cwd, SearchCaps::default()))
                    .await
                    .map_err(|error| HarnessError::named("SearchError", error.to_string(), "SEARCH_FAILED"))?
                    .map_err(native_search_error)?;
                Ok(json!({"matches":value.matches}))
            })
        }),
        project_content: None,
        finalize_content: None,
        present_call: None,
        present_result: None,
    }).map_err(|error| format!("native grep tool definition failed: {error}"))?;
    Ok(vec![
        registry
            .register(Arc::new(glob))
            .map_err(|error| format!("native glob tool registration failed: {error}"))?,
        registry
            .register(Arc::new(grep))
            .map_err(|error| format!("native grep tool registration failed: {error}"))?,
    ])
}

fn register_native_file_tools(
    registry: &ToolRegistry,
    fallback_cwd: &str,
) -> Result<Vec<ToolRegistration>, String> {
    let observations: NativeObservations = Arc::new(SyncMutex::new(HashMap::new()));
    let caps = FsReadCaps {
        limit: 2_000,
        max_line_length: 2_000,
        max_bytes: 50 * 1024,
        max_file_bytes: 10 * 1024 * 1024,
    };
    let mut registrations = Vec::new();
    for operation in [Operation::Read(caps), Operation::Write, Operation::Edit] {
        registrations.push(register_fs_operation(
            registry,
            operation,
            fallback_cwd,
            observations.clone(),
        )?);
    }
    registrations.extend(register_native_search_tools(registry, fallback_cwd)?);
    Ok(registrations)
}

struct NativeBashJobShared {
    child: tokio::sync::Mutex<tokio::process::Child>,
    files: BashTempFiles,
    killed: AtomicU64,
}

fn spawn_native_bash_job_process(
    command: &str,
    cwd: &Path,
    files: &BashTempFiles,
    agent_id: Option<String>,
) -> Result<tokio::process::Child, HarnessError> {
    let stdout = std::fs::File::create(&files.stdout)
        .map_err(|error| HarnessError::type_error(format!("bash output file failed: {error}")))?;
    let stderr = std::fs::File::create(&files.stderr)
        .map_err(|error| HarnessError::type_error(format!("bash error file failed: {error}")))?;
    let mut process = tokio::process::Command::new("/bin/bash");
    process
        .arg("-c")
        .arg(command)
        .current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(stdout))
        .stderr(std::process::Stdio::from(stderr))
        .kill_on_drop(true);
    let ambient_dsh = std::env::vars()
        .map(|(key, _)| key)
        .filter(|key| key.starts_with("DSH_"))
        .collect::<Vec<_>>();
    for key in ambient_dsh {
        process.env_remove(key);
    }
    process
        .env("NO_COLOR", "1")
        .env("TERM", "dumb")
        .env("PAGER", "cat")
        .env("GIT_PAGER", "cat")
        .env("DSH_SHELL", "1");
    if let Some(agent) = agent_id {
        process.env("DSH_SESSION_ID", agent);
    }
    if let Some(home) = std::env::var_os("HOME") {
        process.env("DSH_HOME", home);
    }
    process.spawn().map_err(|error| {
        HarnessError::named(
            "ShellExecutionError",
            format!("failed to spawn bash: {error}"),
            "SPAWN_FAILED",
        )
    })
}

fn native_bash_job_output_source(
    path: PathBuf,
    channel: dsh_jobs_jobs_local::units::u039c::JobChannel,
) -> dsh_jobs_jobs_local::units::u039c::JobOutputSource {
    dsh_jobs_jobs_local::units::u039c::JobOutputSource::new(Some(channel), move |offset| {
        let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
        let start = (offset as usize).min(bytes.len());
        let text = String::from_utf8_lossy(&bytes[start..]).into_owned();
        Ok(dsh_jobs_jobs_local::units::u039c::JobSourceRead {
            text,
            next_offset: bytes.len() as u64,
            lossy: false,
            spill_path: None,
        })
    })
}

fn start_native_bash_job(
    jobs: Arc<JobsService>,
    command: String,
    cwd: PathBuf,
    exec: &ToolRunContext,
) -> Result<String, HarnessError> {
    if exec.signal().aborted() {
        return Err(HarnessError::abort(
            "tool call aborted before dispatch",
            "ABORTED_BEFORE_DISPATCH",
        ));
    }
    let (files, _, _) = BashTempFiles::create()?;
    let agent_id = exec
        .agent
        .as_ref()
        .map(|agent| agent.id().as_str().to_owned());
    let child = spawn_native_bash_job_process(&command, &cwd, &files, agent_id)?;
    let shared = Arc::new(NativeBashJobShared {
        child: tokio::sync::Mutex::new(child),
        files,
        killed: AtomicU64::new(0),
    });
    let owner = exec
        .agent
        .as_ref()
        .map(|agent| JobSessionId::from(agent.session().id().as_str()));
    let call_id = exec.call_id.clone();
    let root_call_id = exec.root_call_id.clone();
    let run_shared = shared.clone();
    let mut spec = LocalJobSpec::new("bash", command, move |_handle| {
        let done_shared = run_shared.clone();
        let cancel_shared = run_shared.clone();
        let done = async move {
            let status = {
                let mut child = done_shared.child.lock().await;
                child.wait().await
            };
            match status {
                Ok(status) => {
                    let killed = done_shared.killed.load(Ordering::SeqCst) != 0;
                    let code = status.code();
                    Ok(JobOutcome {
                        status: if killed {
                            JobOutcomeStatus::Killed
                        } else {
                            JobOutcomeStatus::Completed
                        },
                        detail: if killed {
                            Some("killed".to_owned())
                        } else {
                            code.filter(|code| *code != 0)
                                .map(|code| format!("exit code: {code}"))
                        },
                        exit_code: if killed {
                            None
                        } else {
                            code.map(|code| code as f64)
                        },
                        result: None,
                    })
                }
                Err(error) => Ok(JobOutcome {
                    status: if done_shared.killed.load(Ordering::SeqCst) != 0 {
                        JobOutcomeStatus::Killed
                    } else {
                        JobOutcomeStatus::Failed
                    },
                    detail: Some(format!("bash execution failed: {error}")),
                    exit_code: None,
                    result: None,
                }),
            }
        };
        Ok(JobHooks::new(
            move |_reason| {
                cancel_shared.killed.store(1, Ordering::SeqCst);
                if let Ok(mut child) = cancel_shared.child.try_lock() {
                    let _ = child.start_kill();
                }
                Ok(())
            },
            done,
        ))
    });
    spec.output = vec![
        native_bash_job_output_source(
            shared.files.stdout.clone(),
            dsh_jobs_jobs_local::units::u039c::JobChannel::Stdout,
        ),
        native_bash_job_output_source(
            shared.files.stderr.clone(),
            dsh_jobs_jobs_local::units::u039c::JobChannel::Stderr,
        ),
    ];
    spec.owner = owner;
    spec.tool_call = Some(JobToolCall {
        call_id,
        root_call_id,
    });
    jobs.start(spec)
        .map(|id| id.as_str().to_owned())
        .map_err(|error| HarnessError {
            message: error.message,
            code: error.code.map(|code| code.as_str().to_owned()),
            name: Some(error.name.to_owned()),
            reason: None,
        })
}

fn register_native_bash_tool(
    registry: &ToolRegistry,
    fallback_cwd: &str,
    jobs: Option<Arc<JobsService>>,
) -> Result<ToolRegistration, String> {
    let definition = define_tool(DefineToolOptions {
        name: "bash".into(),
        description: "Execute a bash command (`bash -c`) and return its stdout/stderr. Each call runs in a fresh shell; pass `workdir` instead of using `cd`. Managed `$DSH_*` variables expose current harness environment facts. Long output is truncated to its tail; the full output is saved to a file whose path is reported when available. Provide `description` before `command` in the arguments. Commands may run under a file sandbox; a blocked file operation is reported as `[sandbox: file access denied under <mode> mode]`, a policy denial: do not retry another way.".into(),
        parameters: json!({
            "description": {"type":"string","required":true,"description":"Clear, concise description of what this command does in active voice, 5-10 words."},
            "command": {"type":"string","required":true,"description":"The bash command to execute."},
            "timeoutMs": {"type":"number","description":"Timeout in milliseconds. Defaults to 120000 and is capped at 600000."},
            "workdir": {"type":"string","description":"Working directory for the command. Relative paths resolve against the session workspace."},
            "run_in_background": {"type":"boolean","description":"Run this command as a background job and return its job id."}
        }),
        output_schema: json!({"type":"object","additionalProperties":true}),
        render: Arc::new(|_args, value| {
            Ok(vec![ContentBlock::Text {
                text: bash_result_text(value),
                extra: Default::default(),
            }])
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: Some(120_000.0),
        is_concurrency_safe: Some(Arc::new(|_| true)),
        execute: Arc::new({
            let fallback_cwd = fallback_cwd.to_owned();
            move |args, exec| {
            let fallback_cwd = fallback_cwd.clone();
            let jobs = jobs.clone();
            Box::pin(async move {
                let command = args
                    .get("command")
                    .and_then(Value::as_str)
                    .ok_or_else(|| HarnessError::type_error("bash command must be a string"))?
                    .to_owned();
                if args.get("description").and_then(Value::as_str).is_some_and(str::is_empty) {
                    return Err(HarnessError::type_error("bash description must not be empty"));
                }
                let timeout_ms = args
                    .get("timeoutMs")
                    .and_then(Value::as_f64)
                    .unwrap_or(120_000.0)
                    .max(1.0)
                    .min(600_000.0);
                let run_in_background = args.get("run_in_background").and_then(Value::as_bool) == Some(true);
                if run_in_background && jobs.is_none() {
                    return Err(HarnessError::named(
                        "ToolContextUnavailableError",
                        "background jobs unavailable: load @deepseek-ai/dsh-jobs and @deepseek-ai/dsh-tool-jobs",
                        "TOOL_CONTEXT_UNAVAILABLE",
                    ));
                }
                if exec.signal().aborted() {
                    return Err(HarnessError::abort(
                        "tool call aborted before dispatch",
                        "ABORTED_BEFORE_DISPATCH",
                    ));
                }
                let session_cwd = native_tool_cwd(&exec, &fallback_cwd);
                let cwd = match args.get("workdir").and_then(Value::as_str) {
                    Some(workdir) if Path::new(workdir).is_absolute() => PathBuf::from(workdir),
                    Some(workdir) => session_cwd.join(workdir),
                    None => session_cwd,
                };
                if !cwd.is_dir() {
                    return Err(HarnessError::named(
                        "ShellExecutionError",
                        format!("bash workdir does not exist or is not a directory: {}", cwd.display()),
                        "WORKDIR_INVALID",
                    ));
                }
                if run_in_background {
                    let job_id = start_native_bash_job(
                        jobs.expect("background jobs checked before dispatch"),
                        command,
                        cwd.clone(),
                        &exec,
                    )?;
                    return Ok(json!({
                        "kind":"background",
                        "jobId":job_id,
                        "cwd":cwd,
                    }));
                }
                let (files, stdout_file, stderr_file) = BashTempFiles::create()?;
                let mut process = tokio::process::Command::new("/bin/bash");
                process
                    .arg("-c")
                    .arg(&command)
                    .current_dir(&cwd)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::from(stdout_file))
                    .stderr(std::process::Stdio::from(stderr_file))
                    .kill_on_drop(true);
                let ambient_dsh = std::env::vars()
                    .map(|(key, _)| key)
                    .filter(|key| key.starts_with("DSH_"))
                    .collect::<Vec<_>>();
                for key in ambient_dsh {
                    process.env_remove(key);
                }
                process
                    .env("NO_COLOR", "1")
                    .env("TERM", "dumb")
                    .env("PAGER", "cat")
                    .env("GIT_PAGER", "cat")
                    .env("DSH_SHELL", "1");
                if let Some(agent) = &exec.agent {
                    process.env("DSH_SESSION_ID", agent.id().as_str());
                }
                if let Some(home) = std::env::var_os("HOME") {
                    process.env("DSH_HOME", home);
                }
                let mut child = process.spawn().map_err(|error| {
                    HarnessError::named(
                        "ShellExecutionError",
                        format!("failed to spawn bash: {error}"),
                        "SPAWN_FAILED",
                    )
                })?;
                enum BashWait {
                    Status(std::io::Result<std::process::ExitStatus>),
                    Aborted,
                    TimedOut,
                }
                let signal = exec.signal();
                let status = match tokio::select! {
                    status = child.wait() => BashWait::Status(status),
                    _ = signal.wait() => BashWait::Aborted,
                    _ = tokio::time::sleep(Duration::from_millis(timeout_ms as u64)) => BashWait::TimedOut,
                } {
                    BashWait::Status(Ok(status)) => status,
                    BashWait::Status(Err(error)) => {
                        return Err(HarnessError::named(
                            "ShellExecutionError",
                            format!("bash execution failed: {error}"),
                            "EXECUTION_FAILED",
                        ));
                    }
                    BashWait::Aborted => {
                        let _ = child.kill().await;
                        let _ = child.wait().await;
                        return Err(HarnessError::abort(
                            signal.reason().map(|reason| reason.message).unwrap_or_else(|| "tool call aborted".into()),
                            "ABORTED",
                        ));
                    }
                    BashWait::TimedOut => {
                        let _ = child.kill().await;
                        let _ = child.wait().await;
                        return Ok(json!({
                            "kind":"foreground",
                            "cwd":cwd,
                            "exitCode":null,
                            "signal":null,
                            "timedOut":true,
                            "aborted":false,
                            "timeoutMs":timeout_ms,
                            "stdout":{"text":files.stdout().0,"truncated":files.stdout().1},
                            "stderr":{"text":files.stderr().0,"truncated":files.stderr().1}
                        }));
                    }
                };
                let code = status.code();
                #[cfg(unix)]
                let signal = {
                    use std::os::unix::process::ExitStatusExt;
                    status.signal().map(|signal| signal.to_string())
                };
                #[cfg(not(unix))]
                let signal: Option<String> = None;
                Ok(json!({
                    "kind":"foreground",
                    "cwd":cwd,
                    "exitCode":code,
                    "signal":signal,
                    "timedOut":false,
                    "aborted":false,
                    "timeoutMs":timeout_ms,
                    "stdout":{"text":files.stdout().0,"truncated":files.stdout().1},
                    "stderr":{"text":files.stderr().0,"truncated":files.stderr().1}
                }))
            })
        }}),
        project_content: None,
        finalize_content: None,
        present_call: None,
        present_result: None,
    })
    .map_err(|error| format!("native bash tool definition failed: {error}"))?;
    registry
        .register(Arc::new(definition))
        .map_err(|error| format!("native bash tool registration failed: {error}"))
}

/// Live ownership of the legacy-tooling composition. Dropping the backend
/// shuts the Cordis runtime down, which unwinds every JS plugin activation
/// LIFO and terminates the worker through the bridge provider effect.
pub struct LegacyToolingRuntime {
    runtime: Option<dsh_cordis::Runtime>,
}

impl Drop for LegacyToolingRuntime {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take()
            && let Ok(handle) = tokio::runtime::Handle::try_current()
        {
            handle.spawn(async move {
                runtime.shutdown().await;
            });
        }
    }
}

struct LegacyToolsPresence;

#[dsh_prelude::async_trait]
impl dsh_cordis::Plugin for LegacyToolsPresence {
    fn name(&self) -> &'static str {
        "legacy-tools-presence"
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
        // Native presence facts consumed by the worker's inject gate and
        // capture-projection installation: `tools`/`systemPrompt` are backed
        // by the real native services through the mirror. `workingDirectory`
        // is a composition presence fact only; agent-less tool executions
        // never consult it, and agent-ful working-directory resolution is a
        // documented interop gap (see crate docs).
        ctx.provide("tools", Arc::new(0_u8))?;
        ctx.provide("systemPrompt", Arc::new(0_u8))?;
        ctx.provide("workingDirectory", Arc::new(0_u8))?;
        Ok(())
    }
}

struct LegacyMirrorProvider {
    mirror: Arc<dsh_core_tools::units::u022a::js_mirror::ToolRegistryMirror>,
}

#[dsh_prelude::async_trait]
impl dsh_cordis::Plugin for LegacyMirrorProvider {
    fn name(&self) -> &'static str {
        "legacy-mirror-provider"
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
        let mirror: Arc<dyn dsh_cordis::js_bridge::JsToolMirror> = self.mirror.clone();
        ctx.provide(
            dsh_cordis::js_bridge::JS_TOOL_MIRROR_SERVICE_KEY,
            Arc::new(dsh_cordis::js_bridge::JsToolMirrorService(mirror)),
        )?;
        Ok(())
    }
}

/// Activate the oracle legacy-tooling composition against one native tool
/// registry. Entries mount in order through the production
/// `JsBridgePlugin` path, so every oracle activation semantic (config
/// validation, inject gating, LIFO disposal, capture mirroring) is the one
/// the profile loader applies.
async fn activate_legacy_tooling(
    tooling: &LegacyToolingConfig,
    registry: Arc<ToolRegistry>,
    cwd: &str,
) -> Result<LegacyToolingRuntime, String> {
    use dsh_cordis::js_bridge::{JsBridgePlugin, JsBridgeProvider, JsPluginSpec, NodeJsBridge};
    let mirror =
        dsh_core_tools::units::u022a::js_mirror::ToolRegistryMirror::new((*registry).clone());
    let mut runtime = dsh_cordis::Runtime::new();
    let bridge = Arc::new(NodeJsBridge::default());
    runtime
        .mount(&JsBridgeProvider::new(bridge))
        .await
        .map_err(|error| format!("legacy tooling bridge mount failed: {error}"))?;
    runtime
        .mount(&LegacyToolsPresence)
        .await
        .map_err(|error| format!("legacy tooling presence mount failed: {error}"))?;
    runtime
        .mount(&LegacyMirrorProvider { mirror })
        .await
        .map_err(|error| format!("legacy tooling mirror mount failed: {error}"))?;
    let base_url = tooling.payload_root.display().to_string();
    for entry in &tooling.entries {
        let mut config = entry.config.clone();
        if let Value::Object(map) = &mut config {
            map.entry("cwd".to_owned())
                .or_insert_with(|| Value::String(cwd.to_owned()));
        }
        let spec = JsPluginSpec::new(&entry.id, &entry.specifier)
            .with_base_url(base_url.clone())
            .with_config(config);
        runtime
            .mount(&JsBridgePlugin::new(spec))
            .await
            .map_err(|error| {
                format!("legacy tool entry {} failed to activate: {error}", entry.id)
            })?;
    }
    Ok(LegacyToolingRuntime {
        runtime: Some(runtime),
    })
}

struct BackendCommandSessionLog {
    agent: Arc<dsh_core_agent::Agent>,
}

impl BackendCommandSessionLog {
    fn append(&self, kind: &str, data: serde_json::Value) -> Result<u64, CommandLogError> {
        self.agent
            .append_event(kind, data)
            .map(|event| event.seq.get())
            .map_err(|error| CommandLogError(format!("command session append failed: {error}")))
    }
}

impl CommandSessionLog for BackendCommandSessionLog {
    fn append_command_run(
        &self,
        event: dsh_interaction_commands::units::u007c::CommandRunEvent,
    ) -> Result<(), CommandLogError> {
        self.append(
            "command/run",
            serde_json::to_value(event).unwrap_or(Value::Null),
        )
        .map(|_| ())
    }

    fn append_command_done(
        &self,
        event: dsh_interaction_commands::units::u007c::CommandDoneEvent,
    ) -> Result<(), CommandLogError> {
        self.append(
            "command/done",
            serde_json::to_value(event).unwrap_or(Value::Null),
        )
        .map(|_| ())
    }
}

struct BackendCommandAgent {
    agent: Arc<dsh_core_agent::Agent>,
    log: Arc<BackendCommandSessionLog>,
}

impl BackendCommandAgent {
    fn new(agent: Arc<dsh_core_agent::Agent>) -> Self {
        let log = Arc::new(BackendCommandSessionLog {
            agent: agent.clone(),
        });
        Self { agent, log }
    }
}

impl CommandAgent for BackendCommandAgent {
    fn scope_key(&self) -> CommandScopeKey {
        CommandScopeKey::new(self.agent.scope_key().id().to_string())
    }

    fn session_log(&self) -> Arc<dyn CommandSessionLog> {
        self.log.clone()
    }

    fn append_session_event(
        &self,
        kind: &str,
        data: serde_json::Value,
    ) -> Result<u64, CommandLogError> {
        self.log.append(kind, data)
    }

    fn session_id(&self) -> Option<String> {
        Some(self.agent.id().as_str().to_owned())
    }
}

struct CommandsAgentLookupProvider {
    backend: Arc<BrowserBackend>,
}

impl std::fmt::Debug for CommandsAgentLookupProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CommandsAgentLookupProvider")
    }
}

#[async_trait]
impl LookupProvider for CommandsAgentLookupProvider {
    fn key(&self) -> &str {
        "agent"
    }

    fn wire(&self) -> &str {
        "agentId"
    }

    fn wire_type_symbol(&self) -> Option<&str> {
        None
    }

    async fn resolve(&self, identity: Value) -> Result<Option<Value>, RemoteFailure> {
        let Some(agent_id) = identity.as_str() else {
            return Ok(None);
        };
        self.backend.resolve_command_agent(agent_id).await?;
        Ok(Some(identity))
    }
}

pub struct BrowserBackend {
    workspace: WorkspaceRegistry,
    persistence: JsonlSessionPersistence,
    runtime: SessionPersistenceRuntime,
    catalog: Arc<MemorySessionCatalog>,
    session_cwds: TerminalSessionCwdMap,
    terminals: Arc<TerminalController<LocalTerminalRuntime>>,
    workspace_events: broadcast::Sender<WorkspaceFollowFrame>,
    session_events: broadcast::Sender<(String, SessionWireEvent)>,
    control_events: broadcast::Sender<SessionControlFrame>,
    workspace_mutations: Mutex<()>,
    directory_picker: ComposedDirectoryPicker,
    documents_directory: Option<String>,
    documents_lookup_timeout: Duration,
    workspace_file_max_entries: usize,
    projections: Arc<SessionProjectionRuntime>,
    projection_tokens: SyncMutex<HashMap<String, u64>>,
    projection_session_ids: Arc<SyncMutex<HashMap<u64, String>>>,
    next_projection_token: AtomicU64,
    session_create_lock: AsyncMutex<()>,
    command_serving: SyncMutex<Option<Arc<SessionCommandServing>>>,
    /// Canonical slash-command registry owning the `commands/list` Remote
    /// surface. Command plugins register into this one runtime as their
    /// migration units land; the endpoint reads the live registry, so the
    /// catalog is never a second handwritten copy.
    command_runtime: Arc<CommandRuntime>,
    /// Late-bound profile manager. One Arc cell only; inventory is read live on
    /// every Remote call, never cached into a second growing authority.
    plugin_manager: SyncMutex<Option<Arc<PluginManager>>>,
    agent_host: LiveAgentHost,
    _command_registrations: Vec<InteractionCommandRegistration>,
    host_event_broker: Arc<SyncMutex<Option<RemoteEventBroker>>>,
    default_model: AgentModelSelection,
    session_event_objects: SyncMutex<HashMap<String, u64>>,
    account: AccountBackend,
    settings: SettingsBackend,
    shortcuts: BrowserShortcutsBackend,
    credentials: CredentialsBackend,
    home: String,
    cwd: String,
    _builtin_tool_registrations: Vec<ToolRegistration>,
    _jobs_service: Arc<JobsService>,
    _jobs_controller: JobControllerRegistration,
    file_uploads: Arc<dsh_client_file_upload::units::u167a::host::FileUploads>,
    upload_agents: Arc<UploadLiveAgents>,
    session_agents: Arc<ApiSessionAgentController>,
    _legacy_runtime: Option<LegacyToolingRuntime>,
    _title_plane: crate::title_plane::TitlePlane,
}

fn truncate_code_points(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn event_content_text(data: &Value) -> String {
    data.get("content")
        .or_else(|| {
            data.get("message")
                .and_then(|message| message.get("content"))
        })
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|part| {
            (part.get("type").and_then(Value::as_str) == Some("text"))
                .then(|| part.get("text").and_then(Value::as_str).unwrap_or_default())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn search_snippet(text: &str, needle: &str) -> Option<String> {
    let folded = text.to_lowercase();
    let index = folded.find(needle)?;
    let byte_index = folded[..index].chars().count();
    let before = byte_index.saturating_sub(80);
    let snippet = text
        .chars()
        .skip(before)
        .take(SESSION_SEARCH_SNIPPET_MAX_CODE_POINTS)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Some(if before == 0 {
        snippet
    } else {
        format!("…{snippet}")
    })
}

fn session_event_search_text(event: &EventEnvelope) -> Option<String> {
    match event.kind.as_str() {
        "session/title" => event
            .data
            .get("title")
            .and_then(Value::as_str)
            .map(str::to_owned),
        "user/message" | "assistant/message" => {
            let text = event_content_text(&event.data);
            (!text.trim().is_empty()).then_some(text)
        }
        _ => None,
    }
}

impl Drop for BrowserBackend {
    fn drop(&mut self) {
        let runtime = self.runtime.clone();
        let terminals = Arc::clone(&self.terminals);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                // Terminal processes are owned provider children, not session
                // projections. Join their cleanup before closing sessions so a
                // backend drop cannot orphan a shell merely because session
                // teardown won the shutdown race.
                let _ = terminals.dispose().await;
                let _ = runtime.close_all().await;
            });
        }
    }
}

fn api_job_channel(channel: dsh_jobs_jobs_local::units::u039c::JobChannel) -> api_jobs::JobChannel {
    match channel {
        dsh_jobs_jobs_local::units::u039c::JobChannel::Stdout => api_jobs::JobChannel::Stdout,
        dsh_jobs_jobs_local::units::u039c::JobChannel::Stderr => api_jobs::JobChannel::Stderr,
        dsh_jobs_jobs_local::units::u039c::JobChannel::Log => api_jobs::JobChannel::Log,
    }
}

fn api_job_chunk(chunk: dsh_jobs_jobs_local::units::u039c::JobChunk) -> api_jobs::JobChunk {
    api_jobs::JobChunk {
        at: chunk.at,
        text: chunk.text,
        channel: chunk.channel.map(api_job_channel),
        gap_before: chunk.gap_before.then_some(true),
    }
}

fn api_job_view(job: dsh_jobs_jobs_local::units::u039c::JobView) -> api_jobs::JobView {
    api_jobs::JobView {
        id: job.id.as_str().to_owned(),
        kind: job.kind,
        label: job.label,
        owner: job.owner.map(|owner| owner.as_str().to_owned()),
        output_limit_bytes: job.output_limit_bytes,
        status: match job.status {
            dsh_jobs_jobs_local::units::u039c::JobStatus::Running => api_jobs::JobStatus::Running,
            dsh_jobs_jobs_local::units::u039c::JobStatus::Stopping => api_jobs::JobStatus::Stopping,
            dsh_jobs_jobs_local::units::u039c::JobStatus::Completed => {
                api_jobs::JobStatus::Completed
            }
            dsh_jobs_jobs_local::units::u039c::JobStatus::Killed => api_jobs::JobStatus::Killed,
            dsh_jobs_jobs_local::units::u039c::JobStatus::Failed => api_jobs::JobStatus::Failed,
        },
        progress: job.progress,
        detail: job.detail,
        exit_code: job.exit_code.map(|code| code as i32),
        started_at: job.started_at,
        finished_at: job.finished_at,
        output: api_jobs::JobOutputCoordinates {
            total: job.output.total,
            earliest: job.output.earliest,
            spill_paths: job.output.spill_paths,
        },
    }
}

struct BrowserJobsRegistryFacadeInner {
    jobs: Arc<JobsService>,
    events: broadcast::Sender<api_jobs::JobRegistryEvent>,
    subscription: dsh_jobs_jobs_local::units::u039c::EventSubscription,
}

impl Drop for BrowserJobsRegistryFacadeInner {
    fn drop(&mut self) {
        self.subscription.dispose();
    }
}

struct BrowserJobsRegistryFacade {
    inner: Arc<BrowserJobsRegistryFacadeInner>,
}

impl BrowserJobsRegistryFacade {
    fn new(jobs: Arc<JobsService>) -> Self {
        let (events, _) = broadcast::channel(256);
        let sender = events.clone();
        let subscription = jobs.registry().subscribe(
            None,
            dsh_jobs_jobs_local::units::u039c::JobEventFilter::OwnersAll,
            Arc::new(move |event| {
                let event = match event {
                    dsh_jobs_jobs_local::units::u039c::JobEvent::Output { id, .. } => {
                        api_jobs::JobRegistryEvent::Output {
                            id: id.as_str().to_owned(),
                        }
                    }
                    dsh_jobs_jobs_local::units::u039c::JobEvent::Removed { job } => {
                        api_jobs::JobRegistryEvent::Removed {
                            job: api_job_view(job),
                        }
                    }
                    dsh_jobs_jobs_local::units::u039c::JobEvent::Registered { job }
                    | dsh_jobs_jobs_local::units::u039c::JobEvent::Progress { job }
                    | dsh_jobs_jobs_local::units::u039c::JobEvent::Stopping { job }
                    | dsh_jobs_jobs_local::units::u039c::JobEvent::Settled { job, .. } => {
                        api_jobs::JobRegistryEvent::Changed {
                            job: api_job_view(job),
                        }
                    }
                };
                let _ = sender.send(event);
            }),
        );
        Self {
            inner: Arc::new(BrowserJobsRegistryFacadeInner {
                jobs,
                events,
                subscription,
            }),
        }
    }
}

impl api_jobs::JobRegistryFacade for BrowserJobsRegistryFacade {
    fn list(&self, session_id: &str) -> Vec<api_jobs::JobView> {
        self.inner
            .jobs
            .registry()
            .list(Some(&JobSessionId::from(session_id)))
            .into_iter()
            .map(api_job_view)
            .collect()
    }

    fn get(&self, id: &str, session_id: Option<&str>) -> Result<api_jobs::JobView, String> {
        self.inner
            .jobs
            .registry()
            .get(
                &dsh_jobs_jobs_local::units::u039c::JobId::from(id),
                session_id.map(JobSessionId::from).as_ref(),
            )
            .map(api_job_view)
            .map_err(|error| error.message)
    }

    fn read_at(
        &self,
        id: &str,
        offset: u64,
        session_id: Option<&str>,
    ) -> Result<api_jobs::JobRingRead, String> {
        self.inner
            .jobs
            .registry()
            .read_at(
                &dsh_jobs_jobs_local::units::u039c::JobId::from(id),
                offset,
                session_id.map(JobSessionId::from).as_ref(),
            )
            .map(|read| api_jobs::JobRingRead {
                chunks: read.chunks.into_iter().map(api_job_chunk).collect(),
                next: read.next,
                lossy: read.lossy,
            })
            .map_err(|error| error.message)
    }

    fn subscribe(&self) -> broadcast::Receiver<api_jobs::JobRegistryEvent> {
        self.inner.events.subscribe()
    }

    fn kill(&self, session_id: &str, id: &str) -> Result<api_jobs::JobKillValue, String> {
        self.inner
            .jobs
            .registry()
            .kill(
                &dsh_jobs_jobs_local::units::u039c::JobId::from(id),
                Some(&JobSessionId::from(session_id)),
                Some("killed through the jobs API".to_owned()),
            )
            .map(|result| match result {
                dsh_jobs_jobs_local::units::u039c::KillResult::Requested => {
                    api_jobs::JobKillValue::Requested
                }
                dsh_jobs_jobs_local::units::u039c::KillResult::AlreadyFinished => {
                    api_jobs::JobKillValue::AlreadyFinished
                }
            })
            .map_err(|error| error.message)
    }
}

fn job_stream_signal(
    signal: dsh_api_gateway::units::u001::types::CancelToken,
) -> TokioCancellationToken {
    let token = TokioCancellationToken::new();
    let downstream = token.clone();
    tokio::spawn(async move {
        signal.wait().await;
        downstream.cancel();
    });
    token
}

impl BrowserBackend {
    /// Live `permission.defaultPreset` settings value backing the permission catalog's volatile read.
    pub fn permission_default_preset(&self) -> Option<String> {
        self.settings
            .state
            .lock()
            .expect("settings state poisoned")
            .pointer("/permission/value/defaultPreset")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    }

    pub async fn open(state_root: &Path) -> Result<Arc<Self>, String> {
        Self::open_with_options(state_root, BrowserBackendOptions::default()).await
    }

    pub async fn open_with_options(
        state_root: &Path,
        options: BrowserBackendOptions,
    ) -> Result<Arc<Self>, String> {
        if let Some(directory) = &options.documents_directory {
            dsh_api_workspace_controller::units::u005a::validate_documents_directory(directory)?;
        }
        if options.documents_lookup_timeout.is_zero() {
            return Err("documentsLookupTimeoutMs must be at least 1".into());
        }
        if options.workspace_file_max_entries == 0 {
            return Err("workspaceFileMaxEntries must be at least 1".into());
        }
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
        let session_cwds: TerminalSessionCwdMap = Arc::new(SyncMutex::new(HashMap::new()));
        {
            let mut cwds = session_cwds
                .lock()
                .expect("terminal session cwd map poisoned");
            for header in &stored {
                if let Some(cwd) = &header.cwd {
                    cwds.insert(header.id.as_str().to_owned(), cwd.clone());
                }
            }
        }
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
        let (control_events, _) = broadcast::channel(256);
        let account = AccountBackend::open(state_root).await?;
        let projections = SessionProjectionRuntime::new();
        projections
            .register_ready_units()
            .map_err(|error| format!("projection unit registration failed: {error}"))?;
        projections
            .register_projection(Arc::new(crate::command_plane::ContinuationProjectionUnit))
            .map_err(|error| format!("continuation projection registration failed: {error}"))?;
        projections
            .register_projection(Arc::new(crate::command_plane::ModelSelectionProjectionUnit))
            .map_err(|error| format!("modelSelection projection registration failed: {error}"))?;
        let projection_session_ids: Arc<SyncMutex<HashMap<u64, String>>> =
            Arc::new(SyncMutex::new(HashMap::new()));
        {
            let control_sender = control_events.clone();
            let ids = Arc::clone(&projection_session_ids);
            projections
                .registry()
                .on_event_change(Box::new(move |token, changes, seq| {
                    let session_id = ids.lock().expect("poisoned").get(&token).cloned();
                    let Some(session_id) = session_id else {
                        return;
                    };
                    // A lagging or absent receiver drops the frame here; the
                    // control stream's next baseline realigns it, matching the
                    // follow streams' lagged-frame policy.
                    let _ = control_sender.send(SessionControlFrame::Projection {
                        session_id: session_id.into(),
                        seq,
                        changes: changes
                            .iter()
                            .map(|(key, value)| SessionProjectionChangeValue {
                                key: key.clone(),
                                val: value.clone(),
                            })
                            .collect(),
                    });
                }));
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .display()
            .to_string();
        let cwd = std::env::current_dir()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| "/".to_owned());
        let settings = SettingsBackend::open(state_root).await?;
        let shortcuts = BrowserShortcutsBackend::new(settings.clone());
        let credentials = CredentialsBackend::open(state_root).await?;
        let runtime = SessionPersistenceRuntime::new(Arc::new(persistence.clone()));
        let terminals = TerminalController::new(
            LocalTerminalRuntime::new(cwd.clone(), Arc::clone(&session_cwds)),
            TerminalControllerConfig::default(),
        );
        let directory_picker = match options.directory_picker {
            DirectoryPickerBackendKind::Native => {
                ComposedDirectoryPicker::Native(NativeDirectoryPicker::new().capability())
            }
            DirectoryPickerBackendKind::Browse => ComposedDirectoryPicker::Browse(
                BrowseDirectoryPicker::default().browse_capability(),
            ),
        };
        let default_model = AgentModelSelection {
            provider: std::env::var("DSH_BROWSER_MODEL_PROVIDER")
                .unwrap_or_else(|_| "nvidia-nim".to_owned()),
            model: std::env::var("DSH_BROWSER_MODEL")
                .unwrap_or_else(|_| "nvidia/nemotron-3.5-bolt-e4b".to_owned()),
            reasoning_effort: std::env::var("DSH_BROWSER_REASONING_EFFORT").ok(),
        };
        let api_key_resolver = Arc::new(BackendModelApiKeyResolver::new(
            credentials.provider.clone(),
        ));
        let attachments = crate::command_plane::open_attachment_store(state_root);
        let tool_registry = Arc::new(ToolRegistry::new());
        let jobs_service = Arc::new(
            JobsService::new(Default::default(), Some(Arc::new(runtime.agents())), None)
                .map_err(|error| error.message)?,
        );
        jobs_service.bind_agents();
        let jobs_controller = jobs_service.registry().attach_controller(None, "tool-jobs");
        let bash_registration =
            register_native_bash_tool(&tool_registry, &cwd, Some(jobs_service.clone()))?;
        let (job_tool_registrations, _jobs_tool_controller) = register_tool_jobs_tools(
            &tool_registry,
            jobs_service.clone(),
            dsh_jobs_tool_jobs::units::u037b::Config::default().resolve(),
        )?;
        let file_registrations = register_native_file_tools(&tool_registry, &cwd)?;
        let legacy_runtime = match &options.legacy_tools {
            Some(tooling) => {
                Some(activate_legacy_tooling(tooling, tool_registry.clone(), &cwd).await?)
            }
            None => None,
        };
        // The session-title plane composes over the same live-agent registry
        // the persistence runtime hands to the session host, so titles
        // generate and stream for every agent the composition activates.
        let title_plane = crate::title_plane::install_title_plane(
            projections.as_ref(),
            runtime.agents(),
            api_key_resolver.clone(),
        )?;
        let titles = Arc::new(crate::title_plane::ServiceTitleFacade::new(
            title_plane.service(),
            runtime.agents(),
        ));
        let (services, shared) = crate::command_plane::command_plane_services(
            workspace.clone(),
            projections.clone(),
            settings.clone(),
            api_key_resolver.clone(),
            attachments,
            runtime.clone(),
            TurnCompositionServices::nvidia_nim_with_api_key_resolver(
                tool_registry,
                api_key_resolver,
            ),
            crate::command_plane::ComposedModelRoute {
                provider: default_model.provider.clone(),
                model: default_model.model.clone(),
            },
            cwd.clone(),
            Some(titles),
        );
        runtime.install_projection_runtime(projections.clone());
        let composition =
            dsh_api_session_controller::units::u002::composition::NativeSessionComposition::compose(
                services,
            );
        // The fork-query and upload facades late-bind exactly this one host;
        // composition is fully assembled before any command can execute.
        let _ = shared.host.set(composition.host.clone());
        let agent_host = composition.host.clone();
        let command_port = composition.command_port.clone();
        let command_runtime = Arc::new(CommandRuntime::new());
        let command_context = Arc::new(crate::command_handlers::NativeCommandHandlerContext::new(
            agent_host.clone(),
        )?);
        let command_registrations = crate::command_handlers::register_oracle_command_catalog(
            &command_runtime,
            command_context,
        )?;
        let plugin_manager = if options.compose_plugin_manager {
            Some(open_web_plugin_manager(state_root)?)
        } else {
            None
        };
        let backend = Arc::new(Self {
            workspace,
            persistence,
            runtime,
            catalog,
            session_cwds,
            terminals,
            workspace_events,
            session_events,
            control_events,
            workspace_mutations: Mutex::new(()),
            directory_picker,
            documents_directory: options.documents_directory,
            documents_lookup_timeout: options.documents_lookup_timeout,
            workspace_file_max_entries: options.workspace_file_max_entries,
            projections,
            projection_tokens: SyncMutex::new(HashMap::new()),
            projection_session_ids,
            next_projection_token: AtomicU64::new(1),
            session_create_lock: AsyncMutex::new(()),
            command_serving: SyncMutex::new(None),
            plugin_manager: SyncMutex::new(plugin_manager),
            agent_host,
            command_runtime,
            _command_registrations: command_registrations,
            host_event_broker: Arc::new(SyncMutex::new(None)),
            default_model,
            session_event_objects: SyncMutex::new(HashMap::new()),
            account,
            settings,
            shortcuts,
            credentials,
            home,
            cwd,
            _builtin_tool_registrations: {
                let mut registrations = vec![bash_registration];
                registrations.extend(job_tool_registrations);
                registrations.extend(file_registrations);
                registrations
            },
            _jobs_service: jobs_service,
            _jobs_controller: jobs_controller,
            file_uploads: shared.uploads.clone(),
            upload_agents: shared.upload_agents.clone(),
            session_agents: composition.agents.clone(),
            _legacy_runtime: legacy_runtime,
            _title_plane: title_plane,
        });
        backend.install_command_serving(Arc::new(SessionCommandServing::new(command_port)));
        backend.install_session_status_events();
        Ok(backend)
    }

    /// Install the production Session command-plane serving adapter. When a
    /// full command plane is present it owns the oracle command semantics;
    /// otherwise this backend still executes prompt and cancel through the
    /// directly composed live agent host while fork, attachment, and queued
    /// update operations fail loudly rather than fabricating those writes.
    pub fn install_command_serving(&self, serving: Arc<SessionCommandServing>) {
        *self.command_serving.lock().expect("poisoned") = Some(serving);
    }

    /// Bind the authoritative profile plugin manager before dispatcher
    /// composition. Replacing the cell is bounded to one Arc and is intended for
    /// the desktop Host, whose booted Cordis profile owns the real manager.
    pub fn install_plugin_manager(&self, manager: Arc<PluginManager>) {
        *self.plugin_manager.lock().expect("poisoned") = Some(manager);
    }

    fn plugin_manager(&self) -> Option<Arc<PluginManager>> {
        self.plugin_manager.lock().expect("poisoned").clone()
    }

    /// Oracle `pluginInventory/list`: project the manager's live Loader-derived
    /// rows on every call. No inventory cache is retained by this backend.
    async fn plugin_inventory_list(&self) -> Result<Value, RemoteFailure> {
        let manager = self.plugin_manager().ok_or_else(|| {
            failure(
                "plugin-inventory/unavailable",
                "plugin inventory is unavailable",
            )
        })?;
        let entries = manager
            .inventory_entries()
            .into_iter()
            .map(
                |row| dsh_host_plugin_inventory::units::u008c::PluginInventoryEntry {
                    entry_id: dsh_host_plugin_inventory::units::u008c::plugin_entry_id(
                        row.entry_id,
                    ),
                    module_name: row.module_name,
                    meta: row.meta,
                    enabled: row.enabled,
                    fiber_phase: inventory_fiber_phase(row.fiber_phase),
                    diagnostic: row.diagnostic,
                },
            )
            .collect();
        encode(
            dsh_host_plugin_inventory::units::u008c::PluginInventorySnapshot {
                management_available: Some(true),
                entries,
                agent_presets: None,
            },
        )
    }

    /// Forward committed settings revisions through the Host's Remote event owner.
    pub fn install_settings_event_broker(&self, broker: RemoteEventBroker) {
        self.settings.set_event_broker(broker);
    }

    /// Forward live Session status edges through the Host's Remote event owner.
    pub fn install_session_event_broker(&self, broker: RemoteEventBroker) {
        *self
            .host_event_broker
            .lock()
            .expect("host event broker lock poisoned") = Some(broker);
    }

    /// Mirror the oracle Host's `agent/status` edge into the public
    /// `api-session/status` notification. Agent status is authoritative; this
    /// adapter deliberately does not infer running state from journal events.
    fn install_session_status_events(&self) {
        let brokers = self.host_event_broker.clone();
        observe_agent_running_status(
            &self.agent_host.live_registry(),
            move |session_id, running| {
                let broker = brokers
                    .lock()
                    .expect("host event broker lock poisoned")
                    .clone();
                if let Some(broker) = broker {
                    broker.publish_notification(
                        "api-session/status",
                        vec![json!(session_id.as_str()), json!(running)],
                    );
                }
            },
        );
    }

    fn command_serving(&self) -> Option<Arc<SessionCommandServing>> {
        self.command_serving.lock().expect("poisoned").clone()
    }

    async fn resolve_command_agent(&self, agent_id: &str) -> Result<(), RemoteFailure> {
        CommandAgentResolver::resolve_agent(&self.agent_host, agent_id)
            .await
            .map(|_| ())
            .map_err(|error| failure_with_details(&error.code, error.message, error.details))
    }

    /// Execute one oracle slash command against the resolved live/cold-resumed
    /// Agent. The interaction-command runtime owns parsing, durable run/done
    /// pairing, attachment admission, and settlement; this host layer only
    /// bridges identity, cancellation, and wire errors.
    async fn commands_execute(
        &self,
        agent_id: String,
        line: String,
        submitted_attachments: Vec<CommandSubmitAttachment>,
        cancellation: dsh_api_gateway::units::u001::types::CancelToken,
    ) -> Result<Value, RemoteFailure> {
        CommandAgentResolver::resolve_agent(&self.agent_host, &agent_id)
            .await
            .map_err(|error| failure_with_details(&error.code, error.message, error.details))?;
        let id = CoreSessionId::from(agent_id.as_str());
        let live_agent = self.agent_host.live_registry().get(&id).ok_or_else(|| {
            failure(
                "commands/agent-unavailable",
                "activated agent missing from live registry",
            )
        })?;
        let agent = Arc::new(BackendCommandAgent::new(live_agent));
        let (controller, signal) = CommandAbortController::new();
        tokio::spawn(async move {
            cancellation.wait().await;
            controller.abort(cancellation.reason());
        });
        let execution = self
            .command_runtime
            .execute(agent, &line, &submitted_attachments, &signal)
            .await
            .map_err(|error| {
                if error.is_abort() {
                    failure("commands/aborted", error.message)
                } else {
                    failure("commands/execute-failed", error.message)
                }
            })?;
        encode(execution)
    }

    /// The backend-owned slash-command registry. Mirrors the oracle
    /// `commands` service: one runtime every command plugin registers into.
    pub fn command_runtime(&self) -> Arc<CommandRuntime> {
        self.command_runtime.clone()
    }

    /// Stable runtime token for one session id. Tokens are never reused across
    /// distinct sessions, so watermark cells of different sessions cannot
    /// alias; the maps grow only with the number of distinct sessions served,
    /// which the durable session set already bounds.
    fn projection_token(&self, session_id: &str) -> u64 {
        let mut tokens = self.projection_tokens.lock().expect("poisoned");
        if let Some(token) = tokens.get(session_id) {
            return *token;
        }
        let token = self.next_projection_token.fetch_add(1, Ordering::Relaxed);
        tokens.insert(session_id.to_owned(), token);
        self.projection_session_ids
            .lock()
            .expect("poisoned")
            .insert(token, session_id.to_owned());
        token
    }

    /// One cold projection facade over a session's already-read events.
    fn projection_facade(
        &self,
        session_id: &str,
        header: &CoreSessionHeader,
        events: Arc<Vec<EventEnvelope>>,
    ) -> BackendProjectionSession {
        BackendProjectionSession {
            token: self.projection_token(session_id),
            header_json: serde_json::to_value(header).unwrap_or(Value::Null),
            inherited: find_inherited_event_count(&events).get(),
            events,
        }
    }

    /// Exact projection baseline at the session's current cursor. The
    /// registry's watermark cells advance incrementally across calls, so a
    /// repeated read folds only events committed since the previous read.
    fn projection_baseline(&self, facade: &BackendProjectionSession) -> SessionProjectionBaseline {
        let snapshot = self.projections.registry().snapshot(facade, None);
        SessionProjectionBaseline {
            as_of_seq: snapshot.as_of_seq,
            values: snapshot.values.into_iter().collect(),
        }
    }

    /// Summary-scoped projection hints for one list row, or `None` when no
    /// summary key carries a value — the oracle's `hintsOf` empty-block rule.
    /// The fold is exact rather than cache-served, so the watermark is in the
    /// session's own sequence space and the kind is `sequenced`.
    fn projection_hints(
        &self,
        facade: &BackendProjectionSession,
    ) -> Option<SessionProjectionHints> {
        let keys = self.projections.registry().summary_keys();
        let snapshot = self.projections.registry().snapshot(facade, Some(&keys));
        if snapshot.values.is_empty() {
            return None;
        }
        Some(SessionProjectionHints {
            kind: SessionProjectionHintsKind::Sequenced,
            as_of_seq: snapshot.as_of_seq,
            values: snapshot.values.into_iter().collect(),
        })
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

    fn emit_workspace_order(&self) {
        self.emit_workspace(WorkspaceFollowFrame::Order {
            workspace_ids: self
                .workspace
                .list()
                .iter()
                .map(|workspace| workspace.id.as_str().to_owned())
                .collect(),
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

    /// Forward committed events of the exact materialized Session object into
    /// the Host follow stream. The object id guard survives cold close/resume:
    /// a replacement object receives one fresh observer while the live object
    /// never duplicates its forwarding.
    fn forward_live_session_events(&self, session_id: &str) {
        let id = CoreSessionId::from(session_id);
        let Some(session) = self.runtime.materialized_session(&id) else {
            return;
        };
        let object_id = session.object_id();
        let mut forwarded = self.session_event_objects.lock().expect("poisoned");
        if forwarded.get(session_id) == Some(&object_id) {
            return;
        }
        let sender = self.session_events.clone();
        let key = session_id.to_owned();
        let _observer = session.observe(Arc::new(move |event| {
            let _ = sender.send((key.clone(), wire_event(event)));
        }));
        forwarded.insert(session_id.to_owned(), object_id);
    }

    fn remember_stored_header(&self, header: &CoreSessionHeader) {
        // The startup stored list comes from durable persistence. Newly created
        // handles are live for the rest of this host process, and the next boot
        // rediscovers their flushed headers through persistence.
        self.catalog.add_live(workspace_header(header));
    }

    async fn read_session(
        &self,
        session_id: &str,
    ) -> Result<(CoreSessionHeader, Vec<EventEnvelope>), RemoteFailure> {
        let id = CoreSessionId::from(session_id);
        if let Some(session) = self.runtime.materialized_session(&id) {
            return Ok((session.header(), session.events()));
        }
        let inspection = self
            .runtime
            .inspect_session(&id)
            .await
            .map_err(|error| failure("session/not-found", error.to_string()))?;
        Ok((inspection.meta, inspection.events))
    }

    /// Resolve the oracle `workspaceFileScope` lookup for one Session identity.
    /// Live Sessions use the newest `workspace-root/change`, then their header
    /// directory; stored Sessions use the oracle header/fallback chain without
    /// loading their event body. No root cache is retained. With no recorded
    /// directory, the Host process working directory is the oracle
    /// `sandboxPolicy.workspaceRoot` fallback.
    async fn workspace_file_scope(
        &self,
        session_id: &str,
    ) -> Result<Option<WorkspaceFileScope>, RemoteFailure> {
        const EVENT_SCAN_WINDOW: usize = 256;
        fn valid_root(path: &str) -> bool {
            !path.contains('\0') && Path::new(path).is_absolute()
        }
        fn finish(root: Option<String>, fallback: &str) -> String {
            root.filter(|path| valid_root(path))
                .unwrap_or_else(|| fallback.to_owned())
        }
        let id = CoreSessionId::from(session_id);
        if let Some(session) = self.runtime.materialized_session(&id) {
            let mut root = session.header().cwd.clone();
            let mut end = session.len();
            'scan: while end > 0 {
                let start = end.saturating_sub(EVENT_SCAN_WINDOW);
                for event in session.events_from(start, end - start).iter().rev() {
                    if event.kind == "workspace-root/change" {
                        if let Some(cwd) = event.data.get("cwd").and_then(Value::as_str) {
                            root = Some(cwd.to_owned());
                        }
                        break 'scan;
                    }
                }
                end = start;
            }
            return Ok(Some(WorkspaceFileScope {
                session_id: session_id.to_owned(),
                workspace_root: finish(root, &self.cwd),
            }));
        }

        let snapshot = self
            .persistence
            .stat(&id)
            .await
            .map_err(|error| failure("workspace-file/scope-failed", error.to_string()))?;
        let Some(snapshot) = snapshot else {
            return Ok(None);
        };
        // The oracle lookup deliberately does not load a stored event body:
        // with no session-projection cache service composed in this backend,
        // its exact fallback chain is cached value (absent), header cwd, then
        // the deployment workspace root. JSONL reads currently materialize a
        // complete log internally, so scanning one here would violate that
        // memory contract even if the scan window itself were bounded.
        let root = snapshot.header.cwd.clone();
        Ok(Some(WorkspaceFileScope {
            session_id: session_id.to_owned(),
            workspace_root: finish(root, &self.cwd),
        }))
    }

    async fn append_events(
        &self,
        session_id: &str,
        events: Vec<EventEnvelope>,
    ) -> Result<(), RemoteFailure> {
        if events.is_empty() {
            return Ok(());
        }
        let id = CoreSessionId::from(session_id);
        let session = match self.runtime.materialized_session(&id) {
            Some(session) => session,
            None => self
                .runtime
                .resume_session(&id)
                .await
                .map_err(|error| failure("session/unavailable", error.to_string()))?,
        };
        self.forward_live_session_events(session_id);
        let inputs = events
            .iter()
            .map(|event| SessionEventInput {
                kind: event.kind.clone(),
                data: event.data.clone(),
                surface_op: event.surface_op.clone(),
                source_event_seqs: event.source_event_seqs.clone(),
                ignorable: event.ignorable,
                time: Some(event.time),
            })
            .collect::<Vec<_>>();
        let committed = session
            .append_many(&inputs)
            .map_err(|error| failure("session/write-failed", error.to_string()))?;
        self.runtime
            .flush_session(&session)
            .await
            .map_err(|error| failure("session/write-failed", error.to_string()))?;
        // Drive the projection registry synchronously at the commit point so
        // per-event control frames reflect every committed event. The facade
        // re-reads the durable log because a cold cell must fold the full
        // prefix before the new event; a warm cell advances incrementally and
        // the prefix read serves only its watermark catch-up. Appends are
        // rare host operations (rename today), so the re-read is bounded by
        // the session's own size.
        if let Ok((header, full)) = self.read_session(session_id).await {
            let facade = self.projection_facade(session_id, &header, Arc::new(full));
            for item in &committed {
                self.projections
                    .registry()
                    .drive(&facade, &projection_event(item));
            }
        }
        for item in &events {
            let _ = self
                .session_events
                .send((session_id.to_owned(), wire_event(item)));
        }
        Ok(())
    }

    async fn session_events(&self, request: Value) -> Result<Value, RemoteFailure> {
        let session_id = request
            .get("address")
            .and_then(|address| address.get("sessionId"))
            .and_then(Value::as_str)
            .ok_or_else(|| bad_request("session/events requires address.sessionId"))?;
        let max_messages = request
            .get("maxMessages")
            .and_then(Value::as_u64)
            .unwrap_or(128) as usize;
        let (_header, events) = self.read_session(session_id).await?;
        let start = events.len().saturating_sub(max_messages);
        encode(json!({
            "records": events[start..]
                .iter()
                .map(|event| json!({ "event": wire_event(event) }))
                .collect::<Vec<_>>(),
        }))
    }

    /// One non-activating projection read: the exact sequenced baseline at
    /// the session's current cursor. The oracle's migration-required arm has
    /// no analogue here because this host folds exactly rather than serving
    /// persisted-cache hints.
    async fn session_projections(
        &self,
        request: SessionProjectionsRequest,
    ) -> Result<Value, RemoteFailure> {
        let session_id = request.session_id.as_str().to_owned();
        let (header, events) = self.read_session(&session_id).await?;
        let facade = self.projection_facade(&session_id, &header, Arc::new(events));
        let baseline = self.projection_baseline(&facade);
        encode(Some(SessionProjectionsValue::Sequenced {
            as_of_seq: baseline.as_of_seq,
            values: baseline.values,
        }))
    }

    /// Host-wide live control stream: one baseline of every live agent-attached
    /// session's projections followed by per-event projection frames. The
    /// browser backend's live set is the persistence runtime's materialized
    /// Session set, matching the oracle's attached-session list.
    async fn session_control_stream(
        &self,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        let mut receiver = self.control_events.subscribe();
        let mut blocks = std::collections::BTreeMap::new();
        for session in self.runtime.sessions().list() {
            let session_id = session.id().as_str().to_owned();
            let facade =
                self.projection_facade(&session_id, &session.header(), Arc::new(session.events()));
            let baseline = self.projection_baseline(&facade);
            blocks.insert(session_id.into(), baseline);
        }
        Ok(stream! {
            yield Ok(Some(serde_json::to_value(SessionControlFrame::Baseline {
                value: SessionControlBaseline { projections: blocks },
            }).unwrap_or(Value::Null)));
            loop {
                match receiver.recv().await {
                    Ok(frame) => yield Ok(Some(serde_json::to_value(frame).unwrap_or(Value::Null))),
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        yield Err(failure("gateway/internal", "session control stream lagged"));
                        break;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
        .boxed())
    }

    /// Project the Session's committed working directory into the terminal
    /// runtime's synchronous handoff map immediately before environment or
    /// spawn resolution. Null projection state means the deployment fallback,
    /// exactly as `workingDirectory.get` applies `defaultDirectory`.
    async fn refresh_terminal_working_directory(&self, session: &str) -> Result<(), RemoteFailure> {
        let (header, events) = self.read_session(session).await?;
        let facade = self.projection_facade(session, &header, Arc::new(events));
        let cwd = self
            .projections
            .registry()
            .state_of("workingDirectory", &facade)
            .as_ref()
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| self.cwd.clone());
        self.session_cwds
            .lock()
            .expect("terminal session cwd map poisoned")
            .insert(session.to_owned(), cwd);
        Ok(())
    }

    async fn terminal_environment(
        &self,
        session: String,
        cancellation: ScopedTerminalCancellation,
    ) -> Result<Value, RemoteFailure> {
        self.refresh_terminal_working_directory(&session).await?;
        self.terminals
            .environment(&session, &cancellation.token)
            .map_err(terminal_failure)
            .and_then(encode)
    }

    async fn terminal_shells(
        &self,
        cancellation: ScopedTerminalCancellation,
    ) -> Result<Value, RemoteFailure> {
        self.terminals
            .shells(&cancellation.token)
            .await
            .map_err(terminal_failure)
            .and_then(encode)
    }

    async fn terminal_list(&self, session: String) -> Result<Value, RemoteFailure> {
        encode(self.terminals.list(&session))
    }

    async fn terminal_create(
        &self,
        session: String,
        request: TerminalCreateRequest,
        cancellation: ScopedTerminalCancellation,
    ) -> Result<Value, RemoteFailure> {
        self.refresh_terminal_working_directory(&session).await?;
        self.terminals
            .create(&session, request, &cancellation.token)
            .await
            .map_err(terminal_failure)
            .and_then(encode)
    }

    async fn terminal_rename(
        &self,
        session: String,
        id: String,
        title: String,
    ) -> Result<Value, RemoteFailure> {
        self.terminals
            .rename(&session, &id, &title)
            .map_err(terminal_failure)?;
        encode(Value::Null)
    }

    async fn terminal_close(&self, session: String, id: String) -> Result<Value, RemoteFailure> {
        self.terminals
            .close(&session, &id)
            .await
            .map_err(terminal_failure)?;
        encode(Value::Null)
    }

    fn terminal_watch_stream(
        &self,
        session: String,
        cancellation: ScopedTerminalCancellation,
    ) -> BoxStream<'static, Result<Option<Value>, RemoteFailure>> {
        let mut receiver = self.terminals.watch(&session, cancellation.token.clone());
        stream! {
            let _cancellation = cancellation;
            while let Some(terminals) = receiver.recv().await {
                yield encode(terminals).map(Some);
            }
        }
        .boxed()
    }

    fn terminal_retain_stream(
        &self,
        session: String,
        id: String,
        cancellation: ScopedTerminalCancellation,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        let hold = self
            .terminals
            .retain(&session, &id, cancellation.token.clone())
            .map_err(terminal_failure)?;
        Ok(stream! {
            let _cancellation = cancellation;
            let _hold = hold;
            yield encode(TerminalRetentionFrame::Retained).map(Some);
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        }
        .boxed())
    }

    async fn terminal_attach_stream(
        &self,
        session: String,
        id: String,
        invocation: Arc<GatewayInvocation>,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        let mut uplink = invocation.take_uplink()?;
        let (input_sender, input_receiver) = tokio::sync::mpsc::channel::<TerminalInput>(16);
        tokio::spawn(async move {
            loop {
                match uplink.next().await {
                    Ok(Some(Some(value))) => {
                        let Ok(command) = serde_json::from_value::<TerminalInput>(value) else {
                            break;
                        };
                        if input_sender.send(command).await.is_err() {
                            break;
                        }
                    }
                    Ok(Some(None)) => {}
                    Ok(None) | Err(_) => break,
                }
            }
        });
        let cancellation = terminal_cancellation(&invocation.signal);
        let input_window = invocation.uplink_window.map(|window| {
            dsh_api_terminal_controller::units::u004b::types::RemoteUplinkWindow {
                max_bytes: window.max_bytes,
                frame_overhead_bytes: window.frame_overhead_bytes,
            }
        });
        let attachment = self
            .terminals
            .attach(
                &session,
                &id,
                input_receiver,
                cancellation.token.clone(),
                input_window,
            )
            .await
            .map_err(terminal_failure)?;
        Ok(stream! {
            let _cancellation = cancellation;
            loop {
                match attachment.next().await {
                    Ok(Some(frame)) => yield encode(frame).map(Some),
                    Ok(None) => break,
                    Err(error) => {
                        yield Err(follower_failure(error));
                        break;
                    }
                }
            }
            attachment.detach().await;
        }
        .boxed())
    }

    async fn workspace_initialize_default(
        &self,
        signal: dsh_api_gateway::units::u001::types::CancelToken,
    ) -> Result<Value, RemoteFailure> {
        let lookup_signal = NativeCommandSignal::new();
        if signal.is_cancelled() {
            if let Some(reason) = signal.reason() {
                lookup_signal.abort_with_reason(reason);
            } else {
                lookup_signal.abort();
            }
        }
        let forwarded_lookup = lookup_signal.clone();
        let forwarded_gateway = signal.clone();
        let bridge = tokio::spawn(async move {
            forwarded_gateway.wait().await;
            if let Some(reason) = forwarded_gateway.reason() {
                forwarded_lookup.abort_with_reason(reason);
            } else {
                forwarded_lookup.abort();
            }
        });
        let default_id = self.workspace.snapshot().state.default_workspace_id;
        let had_default = default_id
            .as_ref()
            .is_some_and(|id| self.workspace.get(id).is_some());
        let documents_directory = self.documents_directory.clone();
        let lookup_timeout = self.documents_lookup_timeout;
        let resolver_signal = lookup_signal.clone();
        let workspace = self
            .workspace
            .initialize_default(move || {
                let documents_directory = documents_directory.clone();
                let resolver_signal = resolver_signal.clone();
                async move {
                    default_workspace_directory(
                        documents_directory.as_deref(),
                        &resolver_signal,
                        lookup_timeout,
                    )
                    .await
                    .map_err(WorkspaceError::internal)
                }
            })
            .await
            .map_err(workspace_failure);
        bridge.abort();
        let workspace = workspace?;
        if let Some(workspace) = &workspace {
            if !had_default {
                self.emit_workspace_upsert(workspace);
                self.emit_workspace_order();
            }
            encode(Some(WorkspaceValue {
                workspace: workspace_view(workspace),
            }))
        } else {
            Ok(Value::Null)
        }
    }

    async fn workspace_create(
        &self,
        request: WorkspaceCreateRequest,
    ) -> Result<Value, RemoteFailure> {
        let _mutation = self.workspace_mutations.lock().await;
        let invalid_path = |error: WorkspaceError| {
            let mut details = serde_json::Map::new();
            details.insert("path".into(), json!(request.path));
            RemoteFailure::with_details(
                "workspace/invalid-path",
                format!("cannot create a Workspace at \"{}\": {error}", request.path),
                details,
            )
        };
        let before = self
            .workspace
            .resolve_by_path(&request.path)
            .await
            .map_err(invalid_path)?
            .map(|workspace| workspace.id.as_str().to_owned());
        let workspace = self
            .workspace
            .create(&request.path, None)
            .await
            .map_err(invalid_path)?;
        let created = before != Some(workspace.id.as_str().to_owned());
        let view = workspace_view(&workspace);
        if created {
            self.emit_workspace_upsert(&workspace);
            self.emit_workspace_order();
        }
        encode(WorkspaceCreateValue {
            workspace: view,
            created,
        })
    }

    async fn workspace_rename(
        &self,
        request: WorkspaceRenameRequest,
    ) -> Result<Value, RemoteFailure> {
        let _mutation = self.workspace_mutations.lock().await;
        let title = request.title.trim().to_owned();
        if title.is_empty() {
            return Err(bad_request("Workspace rename requires a non-blank title"));
        }
        let id =
            dsh_workspace_workspace::units::u036b::WorkspaceId::from(request.workspace_id.as_str());
        let workspace = self
            .workspace
            .get(&id)
            .ok_or_else(|| workspace_not_found(&request.workspace_id))?;
        if title != workspace.title()
            && self.workspace.list().iter().any(|candidate| {
                candidate.id.as_str() != workspace.id.as_str() && candidate.title() == title
            })
        {
            let mut details = serde_json::Map::new();
            details.insert("name".into(), json!(title));
            return Err(RemoteFailure::with_details(
                "workspace/name-conflict",
                format!("Workspace name '{title}' is already in use"),
                details,
            ));
        }
        if title != workspace.title() {
            workspace
                .set_title(title)
                .await
                .map_err(workspace_failure)?;
            self.emit_workspace_upsert(&workspace);
        }
        encode(WorkspaceValue {
            workspace: workspace_view(&workspace),
        })
    }

    async fn workspace_delete(
        &self,
        request: WorkspaceDeleteRequest,
    ) -> Result<Value, RemoteFailure> {
        let _mutation = self.workspace_mutations.lock().await;
        let id =
            dsh_workspace_workspace::units::u036b::WorkspaceId::from(request.workspace_id.as_str());
        let deleted = self
            .workspace
            .delete(&id)
            .await
            .map_err(workspace_failure)?;
        if !deleted {
            return Err(workspace_not_found(&request.workspace_id));
        }
        self.emit_workspace_order();
        self.emit_workspace(WorkspaceFollowFrame::Remove {
            workspace_id: request.workspace_id,
        });
        encode(WorkspaceDeleteValue { deleted: true })
    }

    async fn workspace_insert_before(
        &self,
        request: WorkspaceInsertBeforeRequest,
    ) -> Result<Value, RemoteFailure> {
        let _mutation = self.workspace_mutations.lock().await;
        let id =
            dsh_workspace_workspace::units::u036b::WorkspaceId::from(request.workspace_id.as_str());
        let anchor = request
            .before_workspace_id
            .as_deref()
            .map(dsh_workspace_workspace::units::u036b::WorkspaceId::from);
        let workspace_ids = self
            .workspace
            .insert_before(&id, anchor.as_ref())
            .await
            .map_err(workspace_command_failure)?
            .into_iter()
            .map(|workspace_id| workspace_id.as_str().to_owned())
            .collect::<Vec<_>>();
        self.emit_workspace_order();
        encode(WorkspaceOrderValue { workspace_ids })
    }

    async fn workspace_insert_session_before(
        &self,
        request: WorkspaceInsertSessionBeforeRequest,
    ) -> Result<Value, RemoteFailure> {
        let _mutation = self.workspace_mutations.lock().await;
        let id =
            dsh_workspace_workspace::units::u036b::WorkspaceId::from(request.workspace_id.as_str());
        let workspace = self
            .workspace
            .get(&id)
            .ok_or_else(|| workspace_not_found(&request.workspace_id))?;
        workspace
            .insert_session_before(
                WorkspaceSessionId::from(request.session_id.as_str()),
                request
                    .before_session_id
                    .as_deref()
                    .map(WorkspaceSessionId::from),
            )
            .await
            .map_err(|error| match error {
                WorkspaceError::MoveInvalid(move_invalid) => {
                    let mut details = serde_json::Map::new();
                    details.insert("workspaceId".into(), json!(request.workspace_id));
                    details.insert("sessionId".into(), json!(request.session_id));
                    if let Some(before) = &request.before_session_id {
                        details.insert("beforeSessionId".into(), json!(before));
                    }
                    RemoteFailure::with_details(
                        "workspace/move-invalid",
                        move_invalid.message,
                        details,
                    )
                }
                other => workspace_command_failure(other),
            })?;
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
        .map_err(workspace_command_failure)?;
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
        .map_err(workspace_command_failure)?;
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

    fn directory_picker_unavailable(&self, method: &str) -> RemoteFailure {
        let capability = self.directory_picker.kind();
        let needed = if capability == "browse" {
            "native"
        } else {
            "browse"
        };
        let mut details = serde_json::Map::new();
        details.insert("capability".into(), json!(capability));
        RemoteFailure::with_details(
            "directory-picker/unavailable",
            format!(
                "directoryPicker.{method} needs the {needed} capability; the composed picker serves \"{capability}\""
            ),
            details,
        )
    }

    fn directory_picker_failure(error: BrowseFailure) -> RemoteFailure {
        match error {
            BrowseFailure::DirectoryPicker(error) => {
                let code = match error.code() {
                    DirectoryPickerErrorCode::DirectoryUnreadable => "directory-picker/unreadable",
                    DirectoryPickerErrorCode::DirectoryExists => "directory-picker/exists",
                    DirectoryPickerErrorCode::DirectoryCreateFailed => {
                        "directory-picker/create-failed"
                    }
                };
                let mut details = serde_json::Map::new();
                details.insert("path".into(), json!(error.path()));
                RemoteFailure::with_details(code, error.message().to_owned(), details)
            }
            BrowseFailure::Aborted(reason) => failure("gateway/cancelled", reason.to_string()),
        }
    }

    async fn directory_picker_pick(
        &self,
        signal: dsh_api_gateway::units::u001::types::CancelToken,
    ) -> Result<Value, RemoteFailure> {
        match &self.directory_picker {
            ComposedDirectoryPicker::Native(picker) => {
                let (token, bridge) = bridged_tokio_cancellation(&signal);
                let picked = picker.pick(token).await;
                bridge.abort();
                encode(
                    picked
                        .map_err(|error| internal(format!("directory picker failed: {error}")))?,
                )
            }
            ComposedDirectoryPicker::Browse(_) => Err(self.directory_picker_unavailable("pick")),
        }
    }

    async fn directory_picker_list(
        &self,
        path: Option<String>,
        signal: dsh_api_gateway::units::u001::types::CancelToken,
    ) -> Result<Value, RemoteFailure> {
        match &self.directory_picker {
            ComposedDirectoryPicker::Browse(picker) => {
                let (abort, bridge) = bridged_browse_cancellation(&signal);
                let listing = picker.list(path.as_deref(), Some(&abort)).await;
                bridge.abort();
                let listing = listing.map_err(Self::directory_picker_failure)?;
                encode(
                    dsh_api_workspace_controller::units::u005a::DirectoryListing {
                        path: listing.path,
                        home: listing.home,
                        crumbs: listing
                            .crumbs
                            .into_iter()
                            .map(|entry| {
                                dsh_api_workspace_controller::units::u005a::DirectoryEntry {
                                    name: entry.name,
                                    path: entry.path,
                                    hidden: entry.hidden,
                                }
                            })
                            .collect(),
                        entries: listing
                            .entries
                            .into_iter()
                            .map(|entry| {
                                dsh_api_workspace_controller::units::u005a::DirectoryEntry {
                                    name: entry.name,
                                    path: entry.path,
                                    hidden: entry.hidden,
                                }
                            })
                            .collect(),
                        truncated: listing.truncated,
                    },
                )
            }
            ComposedDirectoryPicker::Native(_) => Err(self.directory_picker_unavailable("list")),
        }
    }

    async fn directory_picker_create(
        &self,
        path: String,
        name: String,
    ) -> Result<Value, RemoteFailure> {
        if name.trim().is_empty()
            || name == "."
            || name == ".."
            || name.contains('/')
            || name.contains('\\')
        {
            let mut details = serde_json::Map::new();
            details.insert(
                "issues".into(),
                json!([{"message": "host.createDirectory requires a single non-blank path segment name"}]),
            );
            return Err(RemoteFailure::with_details(
                "gateway/bad-request",
                "invalid payload for host.createDirectory",
                details,
            ));
        }
        match &self.directory_picker {
            ComposedDirectoryPicker::Browse(picker) => encode(
                picker
                    .create_directory(&path, &name)
                    .await
                    .map_err(Self::directory_picker_failure)?,
            ),
            ComposedDirectoryPicker::Native(_) => {
                Err(self.directory_picker_unavailable("createDirectory"))
            }
        }
    }

    fn workspace_follow_stream(&self) -> BoxStream<'static, Result<Option<Value>, RemoteFailure>> {
        // Subscribe before reading the baseline, matching the oracle WorkspaceFeed. A
        // mutation in the inverse order can otherwise be absent from both frames.
        let mut receiver = self.workspace_events.subscribe();
        let baseline = self.baseline();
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
        let mut items = Vec::new();
        for snapshot in snapshots {
            let mut updated_at = snapshot.header.created_at as i64;
            let mut blank = snapshot.event_count.unwrap_or(0) == 0;
            let mut projections = None;
            if let Ok((header, events)) = self.read_session(snapshot.header.id.as_str()).await {
                if let Some(last) = events.last() {
                    updated_at = last.time;
                }
                blank = !events.iter().any(|event| event.kind == "turn/start");
                let facade =
                    self.projection_facade(snapshot.header.id.as_str(), &header, Arc::new(events));
                projections = self.projection_hints(&facade);
            }
            items.push(SessionSummary {
                agent_available: self
                    .runtime
                    .materialized_session(&snapshot.header.id)
                    .is_some(),
                format_status: None,
                session_id: snapshot.header.id.as_str().into(),
                updated_at,
                running: CommandAgentResolver::live_agent(
                    &self.agent_host,
                    snapshot.header.id.as_str(),
                )
                .is_some_and(|agent| agent.status() == "running"),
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
                projections,
            });
        }
        items.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
        encode(SessionListValue { items })
    }

    async fn session_search(&self, request: SessionSearchRequest) -> Result<Value, RemoteFailure> {
        let normalized = request.query.trim();
        if normalized.is_empty() {
            return Err(bad_request("session search query must not be empty"));
        }
        if normalized.encode_utf16().count() > 500 {
            return Err(bad_request(
                "session search query must contain at most 500 UTF-16 code units",
            ));
        }
        if normalized.contains('\0') {
            return Err(bad_request("session search query must not contain NUL"));
        }
        let needle = normalized.to_lowercase();
        let snapshots = self
            .persistence
            .list()
            .await
            .map_err(|error| failure("session/list-failed", error.to_string()))?;
        let mut items = Vec::new();
        let mut has_more = false;
        for snapshot in snapshots {
            if snapshot.header.cwd.is_none() {
                continue;
            }
            let Ok((_header, events)) = self.read_session(snapshot.header.id.as_str()).await else {
                continue;
            };
            let mut found = None;
            for event in &events {
                let Some(text) = session_event_search_text(event) else {
                    continue;
                };
                if let Some(snippet) = search_snippet(&text, &needle) {
                    found = Some(truncate_code_points(
                        &snippet,
                        SESSION_SEARCH_SNIPPET_MAX_CODE_POINTS,
                    ));
                    break;
                }
            }
            if let Some(snippet) = found {
                if items.len() == SESSION_SEARCH_RESULT_LIMIT {
                    has_more = true;
                    break;
                }
                items.push(SessionSearchItem {
                    session_id: snapshot.header.id.as_str().into(),
                    snippet,
                });
            }
        }
        encode(SessionSearchValue { items, has_more })
    }

    async fn resolve_session_create(
        &self,
        requested: Option<&str>,
        cwd: &str,
        reusable: impl Fn(&str) -> bool,
    ) -> Result<SessionCreateResolution, RemoteFailure> {
        let Some(named) = requested else {
            return Ok(SessionCreateResolution::Create(minted_session_id()));
        };
        let id = CoreSessionId::from(named);
        let (header, events, materialized) =
            if let Some(session) = self.runtime.materialized_session(&id) {
                (session.header(), session.events(), true)
            } else {
                match self.runtime.inspect_session(&id).await {
                    Ok(inspection) => (inspection.meta, inspection.events, false),
                    Err(SessionPersistenceRuntimeError::NotFound(_)) => {
                        return Ok(SessionCreateResolution::Create(id));
                    }
                    Err(error) => {
                        return Err(failure("session/create-failed", error.to_string()));
                    }
                }
            };
        if header.origin.is_some() {
            let mut details = serde_json::Map::new();
            details.insert(
                "reason".into(),
                json!("use subagent delivery for this child session"),
            );
            return Err(RemoteFailure::with_details(
                "session/agent-busy",
                format!("session \"{named}\" is owned by subagent routing"),
                details,
            ));
        }
        if header.cwd.as_deref() != Some(cwd) {
            let message = match &header.cwd {
                Some(existing) => {
                    format!("session \"{named}\" belongs to \"{existing}\", not \"{cwd}\"")
                }
                None => format!(
                    "session \"{named}\" records no cwd and cannot be adopted for \"{cwd}\""
                ),
            };
            let mut details = serde_json::Map::new();
            details.insert("sessionId".into(), json!(named));
            details.insert("requestedCwd".into(), json!(cwd));
            if let Some(existing) = &header.cwd {
                details.insert("existingCwd".into(), json!(existing));
            }
            return Err(RemoteFailure::with_details(
                "session/conflict",
                message,
                details,
            ));
        }
        if !reusable(named) || events.iter().any(|event| event.kind == "turn/start") {
            return Ok(SessionCreateResolution::Create(minted_session_id()));
        }
        if !materialized {
            match self.runtime.resume_session(&id).await {
                Ok(session) => {
                    if session
                        .events()
                        .iter()
                        .any(|event| event.kind == "turn/start")
                    {
                        return Ok(SessionCreateResolution::Create(minted_session_id()));
                    }
                }
                Err(SessionPersistenceRuntimeError::AlreadyOwned(_)) => {
                    let Some(session) = self.runtime.materialized_session(&id) else {
                        return Ok(SessionCreateResolution::Create(minted_session_id()));
                    };
                    if session
                        .events()
                        .iter()
                        .any(|event| event.kind == "turn/start")
                    {
                        return Ok(SessionCreateResolution::Create(minted_session_id()));
                    }
                }
                Err(error) => {
                    return Err(failure("session/create-failed", error.to_string()));
                }
            }
        }
        Ok(SessionCreateResolution::Reuse {
            id,
            current_agent_preset: recorded_agent_preset(&header, &events),
        })
    }

    async fn session_create(&self, request: SessionCreateRequest) -> Result<Value, RemoteFailure> {
        if request.workspace_id.is_some() && request.cwd.is_some() {
            return Err(bad_request(
                "session.create accepts workspaceId or cwd, not both",
            ));
        }
        let workspace = if let Some(workspace_id) = &request.workspace_id {
            let id =
                dsh_workspace_workspace::units::u036b::WorkspaceId::from(workspace_id.as_str());
            Some(
                self.workspace
                    .get(&id)
                    .ok_or_else(|| session_workspace_not_found(workspace_id.as_str()))?,
            )
        } else {
            None
        };
        let cwd = workspace
            .as_ref()
            .map(|workspace| workspace.path())
            .or_else(|| request.cwd.clone())
            .unwrap_or_else(|| self.cwd.clone());
        tokio::fs::create_dir_all(&cwd).await.map_err(|error| {
            internal(format!(
                "failed to ensure project directory \"{cwd}\": {error}"
            ))
        })?;
        let cwd = tokio::fs::canonicalize(&cwd)
            .await
            .map_err(|error| {
                internal(format!(
                    "failed to ensure project directory \"{cwd}\": {error}"
                ))
            })?
            .display()
            .to_string();
        if !tokio::fs::metadata(&cwd)
            .await
            .map_err(|error| internal(format!("session cwd '{cwd}' is unavailable: {error}")))?
            .is_dir()
        {
            return Err(internal(format!(
                "failed to ensure project directory \"{cwd}\": path is not a directory"
            )));
        }
        let _create_guard = self.session_create_lock.lock().await;
        let reusable = |session_id: &str| {
            !self
                .workspace
                .archived_session_ids()
                .iter()
                .any(|id| id.as_str() == session_id)
                && workspace.as_ref().is_none_or(|workspace| {
                    workspace
                        .session_ids()
                        .iter()
                        .any(|id| id.as_str() == session_id)
                })
        };
        let resolution = self
            .resolve_session_create(
                request.session_id.as_ref().map(|id| id.as_str()),
                &cwd,
                reusable,
            )
            .await?;
        let (id, reused, current_agent_preset) = match resolution {
            SessionCreateResolution::Create(id) => (id, false, None),
            SessionCreateResolution::Reuse {
                id,
                current_agent_preset,
            } => (id, true, current_agent_preset),
        };
        let mut response_agent_preset = request.agent_preset.clone();
        if reused {
            if response_agent_preset.is_none() {
                response_agent_preset = current_agent_preset.clone();
            }
            if let Some(target) = request.agent_preset.as_deref()
                && current_agent_preset.as_deref() != Some(target)
            {
                let (_, events) = self.read_session(id.as_str()).await?;
                let item = event(
                    "agent-preset/selected",
                    events.len() as u64,
                    json!({"agentPreset": target}),
                )?;
                self.append_events(id.as_str(), vec![item]).await?;
                response_agent_preset = Some(target.to_owned());
            }
        }
        if !reused {
            let mut header = CoreSessionHeader::new(id.clone(), now_ms() as u64);
            header.cwd = Some(cwd);
            header.agent_preset = request.agent_preset.clone();
            if let Some(cwd) = &header.cwd {
                self.session_cwds
                    .lock()
                    .expect("terminal session cwd map poisoned")
                    .insert(id.as_str().to_owned(), cwd.clone());
            }
            header
                .validate(Some(&id))
                .map_err(|error| bad_request(error.to_string()))?;
            let session = self
                .runtime
                .create_session(header.clone())
                .await
                .map_err(|error| failure("session/create-failed", error.to_string()))?;
            self.runtime
                .flush_session(&session)
                .await
                .map_err(|error| failure("session/create-failed", error.to_string()))?;
            self.forward_live_session_events(id.as_str());
            self.remember_stored_header(&header);
        }

        if let Some(workspace) = &workspace {
            workspace
                .attach_session(WorkspaceSessionId::from(id.as_str()))
                .await
                .map_err(|error| {
                    let mut details = serde_json::Map::new();
                    details.insert("sessionId".into(), json!(id.as_str()));
                    details.insert("workspaceId".into(), json!(workspace.id.as_str()));
                    RemoteFailure::with_details(
                        "session/workspace-attach-failed",
                        format!(
                            "session \"{}\" was created but could not attach to workspace \"{}\": {error}",
                            id.as_str(),
                            workspace.id.as_str()
                        ),
                        details,
                    )
                })?;
            self.emit_workspace_upsert(workspace);
        }
        encode(SessionCreateValue {
            session_id: id.as_str().into(),
            agent_preset: response_agent_preset,
        })
    }

    async fn session_rename(&self, request: SessionRenameRequest) -> Result<Value, RemoteFailure> {
        if request.title.trim().is_empty() {
            return Err(bad_request("session/rename requires a non-empty title"));
        }
        let (_header, events) = self.read_session(request.session_id.as_str()).await?;
        let seq = events.len() as u64;
        let item = event(
            "session/title",
            seq,
            json!({"title":request.title,"messageSeqs":[],"source":{"kind":"user"}}),
        )?;
        self.append_events(request.session_id.as_str(), vec![item])
            .await?;
        encode(SessionRenameValue {
            title: request.title,
            seq: seq as i64,
        })
    }

    async fn session_prompt(
        &self,
        request: SessionPromptRequest,
        invocation: Option<&dsh_api_gateway::units::u001::gateway::GatewayInvocation>,
    ) -> Result<Value, RemoteFailure> {
        if let Some(serving) = self.command_serving() {
            // The command plane carries no cancellation token of its own, so
            // the carrier signal propagates as the admission-time cancellation
            // bit exactly where the oracle performs its `throwIfAborted` gate.
            let signal = dsh_api_session_controller::units::u003::remote::CancelToken::new();
            let principal = match invocation {
                Some(invocation) => {
                    if invocation.signal.is_cancelled() {
                        signal.cancel();
                    }
                    principal_of(invocation)
                }
                None => None,
            };
            let session_id = request.session_id.as_str().to_owned();
            let value = serving
                .prompt(request, &signal, principal)
                .await
                .map_err(serving_failure)?;
            self.forward_live_session_events(&session_id);
            return encode(value);
        }
        let text = request
            .content
            .iter()
            .filter_map(|part| match part {
                dsh_api_session_controller::units::u003::wire::PromptContentPart::Text { text } => {
                    Some(text.clone())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        if text.trim().is_empty() {
            return Err(failure(
                "session/prompt-rejected",
                "only text prompt content is supported by the Rust browser backend composition so far",
            ));
        }
        self.read_session(request.session_id.as_str()).await?;
        let agent = self
            .agent_host
            .resolve_agent(request.session_id.as_str())
            .await
            .map_err(|error| failure("session/agent-unavailable", error.to_string()))?;
        self.forward_live_session_events(request.session_id.as_str());
        let content = request
            .content
            .iter()
            .filter_map(|part| match part {
                dsh_api_session_controller::units::u003::wire::PromptContentPart::Text { text } => {
                    Some(json!({ "type": "text", "text": text }))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let raw = json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "role": "user",
            "content": content,
            "source": {
                "kind": "user",
                "rpcId": request.request_id.as_str(),
                "clientTimeZone": request.client_time_zone,
            },
        });
        let delivery =
            if request.mode == dsh_api_session_controller::units::u003::wire::PromptMode::Steer {
                agent.steer(raw)
            } else {
                agent.followup(raw)
            };
        delivery.map_err(|reason| {
            failure("session/agent-busy", format!("prompt rejected: {reason}"))
        })?;
        encode(json!({ "accepted": true }))
    }

    async fn session_cancel(&self, session_id: String) -> Result<Value, RemoteFailure> {
        if let Some(serving) = self.command_serving() {
            let value = serving
                .cancel(
                    dsh_api_session_controller::units::u003::wire::SessionCancelRequest {
                        session_id: session_id.into(),
                    },
                )
                .map_err(serving_failure)?;
            return encode(value);
        }
        self.read_session(&session_id).await?;
        let Some(agent) = CommandAgentResolver::live_agent(&self.agent_host, &session_id) else {
            return Err(failure(
                "session/not-found",
                format!("session \"{session_id}\" not found (not attached)"),
            ));
        };
        agent.cancel_user_keep_inbox().map_err(|reason| {
            failure("session/agent-busy", format!("prompt rejected: {reason}"))
        })?;

        encode(json!({"accepted": true}))
    }

    /// `session/fork` through the serving adapter. Without an installed command
    /// plane the endpoint fails loudly rather than fabricating a forked log.
    fn jobs_list_stream(
        &self,
        request: api_jobs::JobListRequest,
        signal: dsh_api_gateway::units::u001::types::CancelToken,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        let registry: Arc<dyn api_jobs::JobRegistryFacade> =
            Arc::new(BrowserJobsRegistryFacade::new(self._jobs_service.clone()));
        let mut frames = api_jobs::stream_job_rows(
            registry,
            request,
            api_jobs::RowsOptions { flush_ms: 100 },
            job_stream_signal(signal),
        )
        .boxed();
        Ok(stream! {
            while let Some(frame) = frames.next().await {
                yield Ok(Some(serde_json::to_value(frame).unwrap_or(Value::Null)));
            }
        }
        .boxed())
    }

    fn jobs_follow_stream(
        &self,
        request: api_jobs::JobFollowRequest,
        signal: dsh_api_gateway::units::u001::types::CancelToken,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        let registry: Arc<dyn api_jobs::JobRegistryFacade> =
            Arc::new(BrowserJobsRegistryFacade::new(self._jobs_service.clone()));
        let mut frames = api_jobs::observe_job_output(
            registry,
            request,
            api_jobs::ObserveJobOptions {
                flush_ms: 100,
                max_frame_bytes: 64 * 1024,
            },
            job_stream_signal(signal),
        )
        .boxed();
        Ok(stream! {
            while let Some(frame) = frames.next().await {
                match frame {
                    Ok(frame) => yield Ok(Some(serde_json::to_value(frame).unwrap_or(Value::Null))),
                    Err(message) => {
                        yield Err(failure("jobs/not-found", message));
                        break;
                    }
                }
            }
        }
        .boxed())
    }

    async fn jobs_kill(&self, request: api_jobs::JobKillRequest) -> Result<Value, RemoteFailure> {
        let registry = BrowserJobsRegistryFacade::new(self._jobs_service.clone());
        api_jobs::JobRegistryFacade::kill(&registry, &request.session_id, &request.job_id)
            .map_err(|message| failure("jobs/not-found", message))
            .and_then(encode)
    }

    async fn file_uploads_upload(
        &self,
        agent_id: String,
        request: EncodedFileUploadRequest,
    ) -> Result<Value, RemoteFailure> {
        let upload_registry = self.upload_agents.clone();
        let upload_session = UploadSessionId::new(agent_id.as_str());
        let agent = match upload_registry.get(&upload_session) {
            Some(agent) => agent,
            None => {
                let resolved = self
                    .session_agents
                    .resolve_agent(agent_id.as_str())
                    .await
                    .map_err(|error| {
                        let details = match error.details {
                            Value::Object(details) => details,
                            _ => serde_json::Map::new(),
                        };
                        RemoteFailure::with_details(&error.code, error.message, details)
                    })?;
                let _ = resolved;
                upload_registry.get(&upload_session).ok_or_else(|| {
                    internal(format!(
                        "session \"{agent_id}\" disappeared during file-upload activation"
                    ))
                })?
            }
        };
        let uploaded = self
            .file_uploads
            .upload(agent, request, None)
            .await
            .map_err(|error| match error {
                HostUploadError::Remote(error) => {
                    RemoteFailure::with_details(&error.code, error.message, error.details)
                }
                HostUploadError::Exception(message) => internal(message),
            })?;
        serde_json::to_value(uploaded).map_err(|error| internal(error.to_string()))
    }

    async fn session_fork(&self, request: SessionForkRequest) -> Result<Value, RemoteFailure> {
        let Some(serving) = self.command_serving() else {
            return Err(failure(
                "session/agent-unavailable",
                "no production agent-loop/model adapter is composed for browser fork execution yet",
            ));
        };
        let value = serving.fork(request).await.map_err(serving_failure)?;
        encode(value)
    }

    /// `session/attachment` through the serving adapter.
    async fn session_attachment(
        &self,
        request: SessionAttachmentRequest,
    ) -> Result<Value, RemoteFailure> {
        let Some(serving) = self.command_serving() else {
            return Err(failure(
                "session/agent-unavailable",
                "no production attachment store is composed for browser attachment reads yet",
            ));
        };
        let value = serving.attachment(request).await.map_err(serving_failure)?;
        encode(value)
    }

    /// `session/updateQueue` through the serving adapter.
    async fn session_update_queue(
        &self,
        request: SessionUpdateQueueRequest,
    ) -> Result<Value, RemoteFailure> {
        let Some(serving) = self.command_serving() else {
            return Err(failure(
                "session/agent-unavailable",
                "no production agent runtime is composed for browser queue mutation yet",
            ));
        };
        let value = serving
            .update_queue(request)
            .await
            .map_err(serving_failure)?;
        encode(value)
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
        // Oracle opening order (`WebController.follow`): the committed-event
        // subscription and the assistant-stream binding both exist before the
        // opening read, so nothing committed or streamed in between is lost.
        let mut receiver = self.session_events.subscribe();
        if request.activate == Some(true) {
            self.agent_host
                .resolve_agent(session_id.as_str())
                .await
                .map_err(|error| failure("session/agent-unavailable", error.to_string()))?;
        }
        self.forward_live_session_events(session_id.as_str());
        let assistant_binding = if request.assistant_stream == Some(true) {
            let signal = dsh_api_session_controller::units::u003::remote::CancelToken::new();
            self.agent_host
                .assistant_streams()
                .bind(session_id.clone(), signal.clone())
                .ok()
                .map(|listener| (listener, signal))
        } else {
            None
        };
        let core_id = CoreSessionId::from(session_id.as_str());
        let (header, events) = if let Some(agent) = self.agent_host.live_registry().get(&core_id) {
            (agent.header(), agent.events())
        } else {
            self.read_session(session_id.as_str()).await?
        };
        let cursor = events
            .last()
            .map(|event| event.seq.get() as i64)
            .unwrap_or(-1);
        let events = Arc::new(events);
        let facade = self.projection_facade(session_id.as_str(), &header, Arc::clone(&events));
        let projections = self.projection_baseline(&facade);
        let records = events
            .iter()
            .map(
                |event| dsh_api_session_controller::units::u003::wire::SessionEventEntry {
                    event: wire_event(event),
                },
            )
            .collect::<Vec<_>>();
        let mut assistant_stream = None;
        if let Some((listener, _)) = &assistant_binding {
            let (baseline, ordinal) = listener.snapshot();
            assistant_stream = Some(baseline);
            listener.set_ordinal_cut(ordinal);
        }
        let snapshot = SessionFollowFrame::Snapshot {
            header: wire_header(&header),
            cursor,
            records,
            has_more: false,
            projections,
            assistant_stream,
        };
        let session_key = session_id.as_str().to_owned();
        Ok(stream! {
            yield Ok(Some(serde_json::to_value(snapshot).unwrap_or(Value::Null)));
            // Dropping the stream cancels the binding signal, completing the
            // hub's cancellation watcher instead of leaking it per connection.
            let _assistant = assistant_binding.map(|(listener, signal)| {
                struct CancelOnDrop(dsh_api_session_controller::units::u003::remote::CancelToken);
                impl Drop for CancelOnDrop {
                    fn drop(&mut self) {
                        self.0.cancel();
                    }
                }
                (listener, CancelOnDrop(signal))
            });
            let listener = _assistant.as_ref().map(|(listener, _)| listener);
            let mut assistant_open = listener.is_some();
            enum Follow {
                Event(String, dsh_api_session_controller::units::u003::wire::SessionWireEvent),
                Assistant(dsh_api_session_controller::units::u010b::assistant_streams::AssistantEntry),
                Lagged,
                AssistantClosed,
                Closed,
            }
            // Events drained past a settlement point wait here; being older
            // than anything that can still arrive, they always flush first.
            let mut pending_events: std::collections::VecDeque<dsh_api_session_controller::units::u003::wire::SessionWireEvent> = std::collections::VecDeque::new();
            loop {
                while let Some(pending) = pending_events.pop_front() {
                    yield Ok(Some(serde_json::to_value(SessionFollowFrame::Event { event: pending }).unwrap_or(Value::Null)));
                }
                let selected = tokio::select! {
                    received = receiver.recv() => {
                        match received {
                            Ok((id, event)) => Follow::Event(id, event),
                            Err(broadcast::error::RecvError::Lagged(_)) => Follow::Lagged,
                            Err(broadcast::error::RecvError::Closed) => Follow::Closed,
                        }
                    }
                    frame = async {
                        match listener {
                            Some(listener) if assistant_open => listener.next().await,
                            _ => std::future::pending().await,
                        }
                    } => {
                        match frame {
                            Some(entry) => Follow::Assistant(entry),
                            None => Follow::AssistantClosed,
                        }
                    }
                };
                match selected {
                    Follow::Event(id, event) => {
                        if id != session_key || event.seq <= cursor {
                            continue;
                        }
                        yield Ok(Some(serde_json::to_value(SessionFollowFrame::Event { event }).unwrap_or(Value::Null)));
                    }
                    Follow::Assistant(entry) => {
                        // A terminal frame is published only after its durable
                        // settlement commit returns, and both sends are
                        // synchronous in the one producer task, so the committed
                        // event is already buffered in the broadcast channel
                        // whenever the end frame exists. Draining up to that
                        // settlement seq first preserves the oracle's
                        // single-queue commit-before-end invariant across the
                        // two transport channels; anything newer stays pending.
                        let settlement_seq = match &entry.frame {
                            dsh_api_session_controller::units::u003::wire::SessionAssistantStreamFrame::End {
                                outcome: dsh_api_session_controller::units::u003::wire::AssistantStreamOutcome::Committed { seq, .. },
                                ..
                            } => Some(*seq),
                            _ => None,
                        };
                        if let Some(settlement_seq) = settlement_seq {
                            let mut lagged = false;
                            let mut settled = false;
                            while !settled {
                                match receiver.try_recv() {
                                    Ok((id, event)) => {
                                        if id == session_key && event.seq <= cursor {
                                            settled = event.seq == settlement_seq;
                                            continue;
                                        }
                                        if id != session_key {
                                            continue;
                                        }
                                        settled = event.seq == settlement_seq;
                                        pending_events.push_back(event);
                                    }
                                    Err(broadcast::error::TryRecvError::Empty) => break,
                                    Err(broadcast::error::TryRecvError::Lagged(_)) => {
                                        lagged = true;
                                        break;
                                    }
                                    Err(broadcast::error::TryRecvError::Closed) => break,
                                }
                            }
                            if lagged {
                                yield Err(failure("gateway/internal", "session follow stream lagged"));
                                break;
                            }
                            while let Some(front) = pending_events.front() {
                                if front.seq > settlement_seq {
                                    break;
                                }
                                let event = pending_events.pop_front().expect("front exists");
                                yield Ok(Some(serde_json::to_value(SessionFollowFrame::Event { event }).unwrap_or(Value::Null)));
                            }
                        }
                        yield Ok(Some(serde_json::to_value(SessionFollowFrame::AssistantStream { frame: entry.frame }).unwrap_or(Value::Null)));
                    }
                    Follow::AssistantClosed => {
                        assistant_open = false;
                    }
                    Follow::Lagged => {
                        yield Err(failure("gateway/internal", "session follow stream lagged"));
                        break;
                    }
                    Follow::Closed => break,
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

/// Strict wire codec for the branded oracle SessionId lookup identity.
#[derive(Debug)]
struct SessionIdWireCodec;

impl StrictCodec for SessionIdWireCodec {
    fn parse(&self, value: Value) -> Result<Value, String> {
        if value.is_string() {
            Ok(value)
        } else {
            Err("SessionId must be a string".to_owned())
        }
    }

    fn encode(&self, value: Value) -> Result<Value, String> {
        self.parse(value)
    }

    fn type_symbol(&self) -> &str {
        "@deepseek-ai/dsh-session/types#SessionId"
    }
}

/// Typert lookup provider wired exactly like the oracle `workspaceFileScope`
/// registration (`workspaceFileScopeId`, resource `session`).
struct WorkspaceFileScopeLookup {
    backend: Arc<BrowserBackend>,
}

impl std::fmt::Debug for WorkspaceFileScopeLookup {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("WorkspaceFileScopeLookup")
    }
}

#[async_trait]
impl LookupProvider for WorkspaceFileScopeLookup {
    fn key(&self) -> &str {
        "workspaceFileScope"
    }

    fn wire(&self) -> &str {
        "workspaceFileScopeId"
    }

    fn wire_type_symbol(&self) -> Option<&str> {
        Some("@deepseek-ai/dsh-session/types#SessionId")
    }

    async fn resolve(&self, identity: Value) -> Result<Option<Value>, RemoteFailure> {
        let Some(session_id) = identity.as_str() else {
            return Ok(None);
        };
        Ok(self
            .backend
            .workspace_file_scope(session_id)
            .await?
            .map(|scope| serde_json::to_value(scope).unwrap_or(Value::Null)))
    }
}

fn register_workspace_files_list(
    dispatcher: &mut TypertGatewayDispatcher,
    backend: Arc<BrowserBackend>,
) {
    let mut descriptor = descriptor("workspaceFiles", "list", vec!["path"], false);
    descriptor.parameters.insert(
        0,
        InvocationParameterDescriptor {
            name: "workspaceFileScope".to_owned(),
            wire: "workspaceFileScopeId".to_owned(),
            source: InvocationParameterSource::Lookup,
            lookup: Some("workspaceFileScope".to_owned()),
            codec: TypertCodec::Strict(Arc::new(SessionIdWireCodec)),
            accepts_undefined: false,
        },
    );
    descriptor.cancellation = true;
    dispatcher.register(RegisteredRemoteMethod {
        descriptor,
        resources: Vec::new(),
        handler: Arc::new(UnaryHandler {
            function: Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    if invocation.signal.is_cancelled() {
                        return Err(failure(
                            "gateway/cancelled",
                            "workspaceFiles/list cancelled",
                        ));
                    }
                    let scope: WorkspaceFileScope =
                        decode(&args, 0, "workspaceFiles/list workspaceFileScope")?;
                    let path: String = decode(&args, 1, "workspaceFiles/list path")?;
                    let listing = crate::workspace_files::list_workspace_directory(
                        &scope,
                        &path,
                        backend.workspace_file_max_entries,
                    )
                    .await?;
                    if invocation.signal.is_cancelled() {
                        return Err(failure(
                            "gateway/cancelled",
                            "workspaceFiles/list cancelled",
                        ));
                    }
                    encode(listing)
                })
            }),
        }),
    });
}

struct RuntimeLlmRegistryFacade {
    runtime: Arc<LlmRuntime>,
}

#[async_trait]
impl LlmRegistryFacade for RuntimeLlmRegistryFacade {
    fn list_providers(
        &self,
    ) -> Vec<dsh_api_session_controller::units::u002::catalog::LlmProviderInfo> {
        self.runtime
            .list_providers()
            .into_iter()
            .map(
                |provider| dsh_api_session_controller::units::u002::catalog::LlmProviderInfo {
                    id: provider.id,
                    name: provider.name,
                },
            )
            .collect()
    }

    async fn list_models(&self, provider: &str) -> Result<Vec<LlmModelListEntry>, String> {
        self.runtime
            .list_models(provider)
            .await
            .map_err(|error| error.failure.message)?
            .into_iter()
            .map(|model| {
                Ok(LlmModelListEntry {
                    id: model.id,
                    name: model.name,
                    description: model.description,
                    badge: model
                        .badge
                        .map(|badge| serde_json::to_value(badge).map_err(|error| error.to_string()))
                        .transpose()?,
                })
            })
            .collect()
    }

    async fn resolve_model_info(
        &self,
        provider: &str,
        model: &str,
    ) -> Result<LlmResolvedModel, String> {
        let resolved = self
            .runtime
            .resolve_model_info(provider, model, None)
            .await
            .map_err(|error| error.failure.message)?;
        let reasoning = resolved
            .reasoning
            .map(|reasoning| {
                let efforts = reasoning
                    .efforts
                    .into_iter()
                    .map(|effort| {
                        serde_json::to_value(effort)
                            .ok()
                            .and_then(|value| {
                                serde_json::from_value::<ModelReasoningEffort>(value).ok()
                            })
                            .ok_or_else(|| {
                                "model reasoning metadata is not serializable".to_owned()
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok::<LlmResolvedReasoning, String>(LlmResolvedReasoning {
                    efforts,
                    default_effort: reasoning
                        .default_effort
                        .and_then(|effort| serde_json::to_value(effort).ok())
                        .and_then(|value| value.as_str().map(str::to_owned)),
                })
            })
            .transpose()?;
        Ok(LlmResolvedModel {
            reasoning,
            input_modalities: resolved.input_modalities.map(|modalities| {
                modalities
                    .into_iter()
                    .map(|modality| modality.as_str().to_owned())
                    .collect()
            }),
        })
    }
}

pub async fn compose_dispatcher() -> Result<(TypertGatewayDispatcher, Arc<BrowserBackend>), String>
{
    compose_dispatcher_for_host("127.0.0.1", false).await
}

/// Compose the product backend with the same boot-stable directory-picker
/// decision the oracle's adaptive plugin makes.
pub async fn compose_dispatcher_for_host(
    bind_host: &str,
    allows_remote_authorities: bool,
) -> Result<(TypertGatewayDispatcher, Arc<BrowserBackend>), String> {
    let environment = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let facts = sample_host_facts(
        bind_host,
        allows_remote_authorities,
        environment,
        environment,
    );
    let state_root = state_root();
    let backend = BrowserBackend::open_with_options(
        &state_root,
        BrowserBackendOptions {
            directory_picker: resolve_directory_picker_backend(&facts),
            ..BrowserBackendOptions::default()
        },
    )
    .await?;
    Ok((compose_dispatcher_with_backend(backend.clone()), backend))
}

pub fn compose_dispatcher_with_backend(backend: Arc<BrowserBackend>) -> TypertGatewayDispatcher {
    compose_dispatcher_with_backend_and_llm(backend, None, None)
}

pub fn compose_dispatcher_with_backend_and_llm(
    backend: Arc<BrowserBackend>,
    llm: Option<Arc<LlmRuntime>>,
    default_model: Option<Arc<dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig>>,
) -> TypertGatewayDispatcher {
    let mut dispatcher = TypertGatewayDispatcher::new();
    let settings_provider: Arc<dyn settings_controller::SettingsFormsPort> =
        Arc::new(backend.settings.clone());
    let credential_provider: Arc<dyn settings_controller::CredentialProviderPort> =
        Arc::new(backend.credentials.clone());
    let controller = Arc::new(SettingsController::new(Arc::new(StaticServiceLocator {
        settings: Some(settings_provider),
        credentials: Some(credential_provider),
    })));
    dispatcher
        .providers
        .register_lookup(Arc::new(WorkspaceFileScopeLookup {
            backend: backend.clone(),
        }));
    register_workspace_files_list(&mut dispatcher, backend.clone());

    // Oracle plugin management surface. Registration is conditional because an
    // oracle profile without pluginManager has no Remote surface at all; when
    // composed, every method is backed by the same live manager rather than a
    // browser-specific fixture. The dispatcher inventory itself is bounded by
    // this fixed 15-method oracle namespace.
    if backend.plugin_manager().is_some() {
        const PLUGIN_MANAGER_SIGNATURES: [(&str, &[&str]); 15] = [
            ("readBundleDetail", &["name", "language", "options"]),
            ("listVersionExemptions", &[]),
            (
                "setVersionExemption",
                &["packageVersion", "runtimeVersion", "enabled", "acceptRisk"],
            ),
            ("listPlugins", &[]),
            ("listBundles", &[]),
            ("registries", &[]),
            ("inspect", &["spec", "options"]),
            ("listVersions", &["name", "options"]),
            ("updateBundle", &["name", "version", "options"]),
            ("setPluginEnabled", &["id", "enabled"]),
            ("setBundleEnabled", &["name", "enabled"]),
            ("installBundle", &["spec", "options"]),
            ("waitForInstall", &["requestId"]),
            ("cancelInstall", &["requestId"]),
            ("removeBundle", &["name"]),
        ];
        for (method, parameters) in PLUGIN_MANAGER_SIGNATURES {
            let backend = backend.clone();
            register_unary(
                &mut dispatcher,
                "pluginManager",
                method,
                parameters.to_vec(),
                Arc::new(move |args, _invocation| {
                    let backend = backend.clone();
                    Box::pin(async move {
                        let manager = backend.plugin_manager().ok_or_else(|| {
                            failure(
                                "plugin-manager/unavailable",
                                "plugin management is unavailable",
                            )
                        })?;
                        let args = named_arguments(parameters, args);
                        PluginManagerRemoteNamespace::new(manager)
                            .invoke(method, args)
                            .await
                            .map_err(plugin_manager_remote_failure)
                    })
                }),
            );
        }
        register_unary(&mut dispatcher, "pluginInventory", "list", vec![], {
            let backend = backend.clone();
            Arc::new(move |_args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move { backend.plugin_inventory_list().await })
            })
        });
    }

    register_unary_cancellable(&mut dispatcher, "workspace", "initializeDefault", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                backend
                    .workspace_initialize_default(invocation.signal.clone())
                    .await
            })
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
    register_unary(&mut dispatcher, "workspace", "delete", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "workspace/delete request")?;
                backend.workspace_delete(request).await
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "workspace",
        "insertBefore",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "workspace/insertBefore request")?;
                    backend.workspace_insert_before(request).await
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "workspace",
        "insertSessionBefore",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "workspace/insertSessionBefore request")?;
                    backend.workspace_insert_session_before(request).await
                })
            })
        },
    );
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
    register_unary_cancellable(&mut dispatcher, "directoryPicker", "pick", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                backend
                    .directory_picker_pick(invocation.signal.clone())
                    .await
            })
        })
    });
    register_unary_cancellable(&mut dispatcher, "directoryPicker", "list", vec!["path"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let path = decode(&args, 0, "directoryPicker/list path")?;
                backend
                    .directory_picker_list(path, invocation.signal.clone())
                    .await
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "directoryPicker",
        "createDirectory",
        vec!["path", "name"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let path = decode(&args, 0, "directoryPicker/createDirectory path")?;
                    let name = decode(&args, 1, "directoryPicker/createDirectory name")?;
                    backend.directory_picker_create(path, name).await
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

    register_commands_execute(&mut dispatcher, backend.clone());

    register_unary(
        &mut dispatcher,
        "fileUploads",
        "upload",
        vec!["agentId", "request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let agent_id = decode(&args, 0, "fileUploads/upload agentId")?;
                    let request = decode(&args, 1, "fileUploads/upload request")?;
                    backend.file_uploads_upload(agent_id, request).await
                })
            })
        },
    );
    register_unary(&mut dispatcher, "session", "list", vec!["_request"], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.session_list().await })
        })
    });
    register_unary(&mut dispatcher, "session", "search", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/search request")?;
                backend.session_search(request).await
            })
        })
    });
    // Oracle anchor: `packages/interaction/commands/src/index.ts` `list` —
    // name-sorted effective descriptors of the receiving agent's scope after
    // scoped shadowing, read live from the one backend-owned registry.
    register_unary(&mut dispatcher, "commands", "list", vec!["agentId"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let agent_id: String = decode(&args, 0, "commands/list agentId")?;
                let scope = ScopeKey::new(agent_id);
                encode(backend.command_runtime().list(Some(&scope)))
            })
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
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/prompt request")?;
                backend.session_prompt(request, Some(&invocation)).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "events", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/events request")?;
                backend.session_events(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "fork", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/fork request")?;
                backend.session_fork(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "attachment", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/attachment request")?;
                backend.session_attachment(request).await
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "session",
        "updateQueue",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "session/updateQueue request")?;
                    backend.session_update_queue(request).await
                })
            })
        },
    );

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
    register_unary(
        &mut dispatcher,
        "session",
        "projections",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "session/projections request")?;
                    backend.session_projections(request).await
                })
            })
        },
    );
    register_stream(&mut dispatcher, "session", "control", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.session_control_stream().await })
        })
    });

    register_stream(&mut dispatcher, "jobs", "list", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "jobs/list request")?;
                backend.jobs_list_stream(request, invocation.signal.clone())
            })
        })
    });
    register_stream(&mut dispatcher, "jobs", "follow", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "jobs/follow request")?;
                backend.jobs_follow_stream(request, invocation.signal.clone())
            })
        })
    });
    register_unary(&mut dispatcher, "jobs", "kill", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "jobs/kill request")?;
                backend.jobs_kill(request).await
            })
        })
    });

    register_unary(&mut dispatcher, "settings", "describe", vec![], {
        let controller = controller.clone();
        Arc::new(move |_args, _invocation| {
            let controller = controller.clone();
            Box::pin(async move { settings_controller_result(controller.describe()) })
        })
    });
    register_unary(
        &mut dispatcher,
        "settings",
        "update",
        vec!["ns", "patch", "expectedRevision"],
        {
            let controller = controller.clone();
            Arc::new(move |args, _invocation| {
                let controller = controller.clone();
                Box::pin(async move {
                    let ns = decode(&args, 0, "settings namespace")?;
                    let patch = decode(&args, 1, "settings patch")?;
                    let expected_revision =
                        decode_optional(&args, 2, "settings expected revision")?;
                    settings_controller_result(
                        controller.update(ns, patch, expected_revision).await,
                    )
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "settings",
        "replace",
        vec!["ns", "section", "expectedRevision"],
        {
            let controller = controller.clone();
            Arc::new(move |args, _invocation| {
                let controller = controller.clone();
                Box::pin(async move {
                    let ns = decode(&args, 0, "settings namespace")?;
                    let section = decode(&args, 1, "settings section")?;
                    let expected_revision =
                        decode_optional(&args, 2, "settings expected revision")?;
                    settings_controller_result(
                        controller.replace(ns, section, expected_revision).await,
                    )
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "settings",
        "mutate",
        vec!["ns", "ops", "expectedRevision"],
        {
            let controller = controller.clone();
            Arc::new(move |args, _invocation| {
                let controller = controller.clone();
                Box::pin(async move {
                    let ns = decode(&args, 0, "settings namespace")?;
                    let ops = decode(&args, 1, "settings operations")?;
                    let expected_revision =
                        decode_optional(&args, 2, "settings expected revision")?;
                    settings_controller_result(controller.mutate(ns, ops, expected_revision).await)
                })
            })
        },
    );
    register_unary_cancellable(
        &mut dispatcher,
        "settings",
        "openSettingsDocument",
        vec![],
        {
            let controller = controller.clone();
            Arc::new(move |_args, invocation| {
                let controller = controller.clone();
                Box::pin(async move {
                    let cancellation = settings_cancellation(&invocation.signal);
                    settings_controller_result(
                        controller
                            .open_settings_document(cancellation.token.clone())
                            .await,
                    )
                })
            })
        },
    );

    register_unary(
        &mut dispatcher,
        "shortcuts",
        "get",
        vec!["definitions", "platform"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let definitions_value: Value = decode(&args, 0, "shortcut catalog")?;
                    if json_wire_len(&definitions_value) > MAX_SHORTCUT_DEFINITIONS_BYTES
                        || definitions_value
                            .as_array()
                            .is_some_and(|definitions| definitions.len() > MAX_SHORTCUT_DEFINITIONS)
                    {
                        return Err(bad_request("shortcut catalog exceeds the browser budget"));
                    }
                    let definitions =
                        parse_shortcut_definitions(&definitions_value).map_err(bad_request)?;
                    let platform: ShortcutPlatform = decode(&args, 1, "shortcut platform")?;
                    encode(backend.shortcuts.get(definitions, platform).await)
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "shortcuts",
        "edit",
        vec!["edit", "revision", "platform"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let edit_value: Value = decode(&args, 0, "shortcut edit")?;
                    if json_wire_len(&edit_value) > MAX_SHORTCUT_EDIT_BYTES {
                        return Err(bad_request("shortcut edit exceeds the browser budget"));
                    }
                    let edit = parse_shortcut_edit(&edit_value).map_err(bad_request)?;
                    let revision: String = decode(&args, 1, "shortcut revision")?;
                    let platform: ShortcutPlatform = decode(&args, 2, "shortcut platform")?;
                    encode(backend.shortcuts.edit(edit, revision, platform).await)
                })
            })
        },
    );

    register_unary(&mut dispatcher, "credentials", "describe", vec!["refs"], {
        let controller = controller.clone();
        Arc::new(move |args, _invocation| {
            let controller = controller.clone();
            Box::pin(async move {
                let refs = decode(&args, 0, "credential references")?;
                settings_controller_result(controller.credentials_controller().describe(refs).await)
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "credentials",
        "set",
        vec!["ref", "value"],
        {
            let controller = controller.clone();
            Arc::new(move |args, _invocation| {
                let controller = controller.clone();
                Box::pin(async move {
                    let reference = decode(&args, 0, "credential reference")?;
                    let value = decode(&args, 1, "credential value")?;
                    controller
                        .credentials_controller()
                        .set(reference, value)
                        .await
                        .map(|()| json!({}))
                        .map_err(settings_controller_failure)
                })
            })
        },
    );
    register_unary(&mut dispatcher, "credentials", "unset", vec!["ref"], {
        let controller = controller.clone();
        Arc::new(move |args, _invocation| {
            let controller = controller.clone();
            Box::pin(async move {
                let reference = decode(&args, 0, "credential reference")?;
                controller
                    .credentials_controller()
                    .unset(reference)
                    .await
                    .map(|()| json!({}))
                    .map_err(settings_controller_failure)
            })
        })
    });

    register_unary(
        &mut dispatcher,
        "terminal",
        "environment",
        vec!["agentId"],
        {
            let backend = backend.clone();
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let session = decode(&args, 0, "terminal/environment agentId")?;
                    backend
                        .terminal_environment(session, terminal_cancellation(&invocation.signal))
                        .await
                })
            })
        },
    );
    register_unary(&mut dispatcher, "terminal", "shells", vec!["agentId"], {
        let backend = backend.clone();
        Arc::new(move |_args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                backend
                    .terminal_shells(terminal_cancellation(&invocation.signal))
                    .await
            })
        })
    });
    register_unary(&mut dispatcher, "terminal", "list", vec!["sessionId"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let session = decode(&args, 0, "terminal/list sessionId")?;
                backend.terminal_list(session).await
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "terminal",
        "create",
        vec!["agentId", "request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let session = decode(&args, 0, "terminal/create agentId")?;
                    let request = decode(&args, 1, "terminal/create request")?;
                    backend
                        .terminal_create(
                            session,
                            request,
                            terminal_cancellation(&invocation.signal),
                        )
                        .await
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "terminal",
        "rename",
        vec!["agentId", "id", "title"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let session = decode(&args, 0, "terminal/rename agentId")?;
                    let id = decode(&args, 1, "terminal/rename id")?;
                    let title = decode(&args, 2, "terminal/rename title")?;
                    backend.terminal_rename(session, id, title).await
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "terminal",
        "close",
        vec!["agentId", "id"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let session = decode(&args, 0, "terminal/close agentId")?;
                    let id = decode(&args, 1, "terminal/close id")?;
                    backend.terminal_close(session, id).await
                })
            })
        },
    );
    register_stream(&mut dispatcher, "terminal", "watch", vec!["sessionId"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let session = decode(&args, 0, "terminal/watch sessionId")?;
                Ok(backend
                    .terminal_watch_stream(session, terminal_cancellation(&invocation.signal)))
            })
        })
    });
    register_stream(
        &mut dispatcher,
        "terminal",
        "retain",
        vec!["sessionId", "id"],
        {
            let backend = backend.clone();
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let session = decode(&args, 0, "terminal/retain sessionId")?;
                    let id = decode(&args, 1, "terminal/retain id")?;
                    backend.terminal_retain_stream(
                        session,
                        id,
                        terminal_cancellation(&invocation.signal),
                    )
                })
            })
        },
    );
    register_stream_with_uplink(
        &mut dispatcher,
        "terminal",
        "attach",
        vec!["agentId", "id"],
        true,
        {
            let backend = backend.clone();
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let session = decode(&args, 0, "terminal/attach agentId")?;
                    let id = decode(&args, 1, "terminal/attach id")?;
                    backend
                        .terminal_attach_stream(session, id, invocation)
                        .await
                })
            })
        },
    );

    register_unary(&mut dispatcher, "llm", "listProviders", vec![], {
        let llm = llm.clone();
        Arc::new(move |_args, _invocation| {
            let llm = llm.clone();
            Box::pin(async move {
                let llm = llm.ok_or_else(|| internal("llm runtime is unavailable"))?;
                encode(llm.list_providers())
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "llm",
        "listConfigurableProviders",
        vec![],
        {
            let llm = llm.clone();
            Arc::new(move |_args, _invocation| {
                let llm = llm.clone();
                Box::pin(async move {
                    let llm = llm.ok_or_else(|| internal("llm runtime is unavailable"))?;
                    encode(llm.list_configurable_providers())
                })
            })
        },
    );
    register_unary_cancellable(
        &mut dispatcher,
        "llm",
        "discoverModels",
        vec!["settingsNs", "request"],
        {
            let llm = llm.clone();
            Arc::new(move |args, invocation| {
                let llm = llm.clone();
                Box::pin(async move {
                    let llm = llm.ok_or_else(|| internal("llm runtime is unavailable"))?;
                    let settings_ns = args
                        .first()
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            bad_request("llm/discoverModels requires a settings namespace")
                        })?
                        .to_owned();
                    let request: LlmModelDiscoveryRequest = serde_json::from_value(
                        args.get(1)
                            .cloned()
                            .ok_or_else(|| bad_request("llm/discoverModels requires a request"))?,
                    )
                    .map_err(|error| bad_request(error.to_string()))?;
                    let base_url = request.base_url.clone();
                    let cancellation = llm_cancellation(&invocation.signal);
                    llm.discover_models(&settings_ns, request, Some(cancellation.token.clone()))
                        .await
                        .map_err(|error| {
                            let mut details = serde_json::Map::new();
                            details.insert("settingsNs".into(), Value::String(settings_ns));
                            if let Some(base_url) = base_url {
                                details.insert("baseURL".into(), Value::String(base_url));
                            }
                            RemoteFailure::with_details(
                                "llm/model-discovery-rejected",
                                error.failure.message,
                                details,
                            )
                        })
                        .and_then(|models| encode(models))
                })
            })
        },
    );
    register_unary(&mut dispatcher, "session", "modelCatalog", vec![], {
        let llm = llm.clone();
        let default_model = default_model.clone();
        Arc::new(move |_args, _invocation| {
            let llm = llm.clone();
            let default_model = default_model.clone();
            Box::pin(async move {
                let llm = llm.ok_or_else(|| internal("llm runtime is unavailable"))?;
                let default_model = default_model
                    .ok_or_else(|| internal("agent default model service is unavailable"))?
                    .current_selection();
                let default = ModelSelection {
                    provider: default_model.provider,
                    model: default_model.model,
                    reasoning_effort: default_model.reasoning_effort,
                };
                let facade = RuntimeLlmRegistryFacade { runtime: llm };
                encode(build_model_catalog(&facade, &default).await)
            })
        })
    });

    register_unary(&mut dispatcher, "account", "getState", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.account.get_state().await.map_err(|e| internal(e)) })
        })
    });
    register_unary(
        &mut dispatcher,
        "account",
        "startSignIn",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = args.first().cloned().unwrap_or_else(|| json!({}));
                    backend
                        .account
                        .start_sign_in(request)
                        .await
                        .map_err(|e| internal(e))
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "account",
        "cancelSignIn",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = args.first().cloned().unwrap_or_else(|| json!({}));
                    backend
                        .account
                        .cancel_sign_in(request)
                        .await
                        .map_err(|e| internal(e))
                })
            })
        },
    );
    register_unary(&mut dispatcher, "account", "signOut", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = args.first().cloned().unwrap_or_else(|| json!({}));
                backend
                    .account
                    .sign_out(request)
                    .await
                    .map_err(|e| internal(e))
            })
        })
    });
    register_unary(&mut dispatcher, "account", "getProfile", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = args.first().cloned().unwrap_or_else(|| json!({}));
                backend
                    .account
                    .get_profile(request)
                    .await
                    .map_err(|e| failure("account/unauthorized", e))
            })
        })
    });
    register_unary(&mut dispatcher, "account", "getBalance", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = args.first().cloned().unwrap_or_else(|| json!({}));
                backend
                    .account
                    .get_balance(request)
                    .await
                    .map_err(|e| failure("account/unauthorized", e))
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "account",
        "hasRunningAccountTasks",
        vec![],
        {
            let backend = backend.clone();
            Arc::new(move |_args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    backend
                        .account
                        .has_running_account_tasks()
                        .await
                        .map_err(|e| internal(e))
                })
            })
        },
    );

    dispatcher
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    use dsh_api_gateway::units::u001::types::{InvokeRemoteRequest, PeerScope};
    use dsh_api_session_controller::units::u002::agent::{
        AgentCompositionRequest, AgentHostFacade,
    };

    fn test_root() -> PathBuf {
        std::env::temp_dir().join(format!("dsh-web-projection-test-{}", uuid::Uuid::new_v4()))
    }

    async fn backend_with_session() -> (Arc<BrowserBackend>, String, PathBuf) {
        let root = test_root();
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: Some(std::env::temp_dir().display().to_string()),
                session_id: None,
                agent_preset: None,
            })
            .await
            .expect("create session");
        let session_id = created["sessionId"]
            .as_str()
            .expect("session id")
            .to_owned();
        (backend, session_id, root)
    }

    async fn edit_settings_document(path: &Path, edit: impl FnOnce(&mut Value)) {
        let text = tokio::fs::read_to_string(path)
            .await
            .expect("read settings document");
        let mut document = serde_json::from_str::<Value>(&text).expect("settings json");
        edit(&mut document);
        tokio::fs::write(
            path,
            serde_json::to_string_pretty(&document).expect("serialize settings"),
        )
        .await
        .expect("write settings document");
    }

    async fn await_settings_event(
        events: &mut dsh_api_gateway::units::u001::host_events::RemoteEventClientStream,
        ns: &str,
    ) -> Value {
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let frame = events.next().await.expect("event stream remains open");
                if frame.get("event").and_then(Value::as_str) == Some("settings/document-updated")
                    && frame
                        .get("args")
                        .and_then(Value::as_array)
                        .and_then(|args| args.first())
                        .and_then(Value::as_str)
                        == Some(ns)
                {
                    return frame;
                }
            }
        })
        .await
        .expect("settings file watch publishes document-updated")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn settings_file_watch_reloads_external_edits_into_live_consumers() {
        use futures::StreamExt;

        let root = test_root();
        std::fs::create_dir_all(&root).expect("create settings root");
        let settings = SettingsBackend::open(&root).await.expect("open settings");
        let default_model = crate::command_plane::SettingsDefaultModel::new(
            settings.clone(),
            AgentModelSelection {
                provider: "fallback-provider".into(),
                model: "fallback-model".into(),
                reasoning_effort: None,
            },
        );
        let broker = RemoteEventBroker::new(None);
        settings.set_event_broker(broker.clone());
        let _source = broker
            .register_remote_events(
                Arc::new(|_| {
                    futures::stream::pending::<
                        Result<_, dsh_api_gateway::units::u001::error::RemoteFailure>,
                    >()
                    .boxed()
                }),
                dsh_api_gateway::units::u001::protocol::RemoteEventHostInfo {
                    home: root.display().to_string(),
                },
            )
            .expect("test event source registers");
        let mut events = broker
            .open_remote_events(
                &json!({"args":{}}),
                PeerScope::owner(),
                dsh_api_gateway::units::u001::types::CancelToken::new(),
            )
            .expect("owner event stream opens");
        assert_eq!(events.next().await.expect("ready frame")["type"], "ready");

        let path = root.join("settings.json");
        edit_settings_document(&path, |document| {
            document["ui-chat"]["value"]["performanceUsage"] = json!("compact");
            document["llm"]["value"]["defaultModel"] = json!({
                "provider": "file-provider",
                "model": "file-model",
                "reasoningEffort": "high",
            });
        })
        .await;
        let llm_event = await_settings_event(&mut events, "llm").await;
        assert_eq!(llm_event["args"], json!(["llm", 1]));
        let chat_event = await_settings_event(&mut events, "ui-chat").await;
        assert_eq!(chat_event["args"], json!(["ui-chat", 1]));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while default_model.current_model().model != "file-model" {
            assert!(
                std::time::Instant::now() < deadline,
                "live default model did not observe the external edit"
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let selection = default_model.current_model();
        assert_eq!(selection.provider, "file-provider");
        assert_eq!(selection.reasoning_effort.as_deref(), Some("high"));
        let conflict = settings
            .update("llm".into(), json!({"defaultModel": null}), Some(0))
            .await
            .expect_err("external reload advances the conflict revision");
        assert_eq!(conflict.code, "settings/conflict");

        let valid_text = tokio::fs::read_to_string(&path)
            .await
            .expect("read accepted settings document");
        tokio::fs::write(&path, "{broken")
            .await
            .expect("write invalid settings");
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(300), events.next())
                .await
                .is_err(),
            "invalid external edit must not publish a settings revision"
        );
        assert_eq!(default_model.current_model().model, "file-model");

        let mut repaired_document =
            serde_json::from_str::<Value>(&valid_text).expect("accepted settings json");
        repaired_document["llm"]["value"]["defaultModel"] = json!({
            "provider": "repaired-provider",
            "model": "repaired-model",
        });
        tokio::fs::write(
            &path,
            serde_json::to_string_pretty(&repaired_document).expect("serialize repair"),
        )
        .await
        .expect("write repaired settings");
        let repaired = await_settings_event(&mut events, "llm").await;
        assert_eq!(repaired["args"], json!(["llm", 2]));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while default_model.current_model().model != "repaired-model" {
            assert!(
                std::time::Instant::now() < deadline,
                "repaired settings edit did not reach the live default model"
            );
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }

        tokio::fs::remove_file(&path)
            .await
            .expect("remove settings document");
        let removed = await_settings_event(&mut events, "llm").await;
        assert_eq!(removed["args"], json!(["llm", 3]));
        assert_eq!(default_model.current_model().model, "fallback-model");
        tokio::fs::write(
            &path,
            serde_json::to_string_pretty(&repaired_document).expect("serialize recreation"),
        )
        .await
        .expect("recreate settings document");
        let recreated = await_settings_event(&mut events, "llm").await;
        assert_eq!(recreated["args"], json!(["llm", 4]));
        assert_eq!(default_model.current_model().model, "repaired-model");

        drop(default_model);
        drop(settings);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires a real NVIDIA_NIM_API_KEY and network access"]
    async fn nvidia_nim_bash_tool_turn_writes_durable_tool_events() {
        assert!(
            std::env::var("NVIDIA_NIM_API_KEY").is_ok(),
            "NVIDIA_NIM_API_KEY is required"
        );
        let (backend, session_id, root) = backend_with_session().await;
        backend.session_prompt(SessionPromptRequest {
            request_id: "request-nim-bash-tool".into(), session_id: session_id.as_str().into(),
            mode: dsh_api_session_controller::units::u003::wire::PromptMode::Queue,
            content: vec![dsh_api_session_controller::units::u003::wire::PromptContentPart::Text {
                text: "Use the bash tool exactly once to run the command `printf vm4-tool-ok`. After the tool result returns, reply with only the exact output.".into(),
            }], client_time_zone: None,
        }, None).await.expect("prompt accepted");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        loop {
            let (_header, events) = backend
                .read_session(&session_id)
                .await
                .expect("read session");
            let kinds = events
                .iter()
                .map(|event| event.kind.as_str())
                .collect::<Vec<_>>();
            if kinds.contains(&"turn/end") {
                assert!(
                    kinds.contains(&"tool/call"),
                    "missing tool/call in {kinds:?}"
                );
                assert!(
                    kinds.contains(&"tool/result"),
                    "missing tool/result in {kinds:?}"
                );
                let result = events
                    .iter()
                    .find(|event| event.kind == "tool/result")
                    .expect("tool result");
                let rendered = serde_json::to_string(&result.data).expect("result json");
                assert!(
                    rendered.contains("vm4-tool-ok"),
                    "tool output missing marker: {rendered}"
                );
                println!(
                    "durable-tool-events-ok session={session_id} root={} kinds={kinds:?}",
                    root.display()
                );
                break;
            }
            if std::time::Instant::now() >= deadline {
                panic!("turn did not settle; kinds={kinds:?}");
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// Real-turn projection wiring proof: one NVIDIA NIM turn must commit a
    /// fallback then a provider-generated `session/title`, publish the exact
    /// `modelSelection` wire face of the composed route, and accumulate real
    /// usage in the `tokenUsage` projection.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires a real NVIDIA_NIM_API_KEY and network access"]
    async fn nvidia_nim_turn_generates_titles_model_selection_and_usage() {
        assert!(
            std::env::var("NVIDIA_NIM_API_KEY").is_ok(),
            "NVIDIA_NIM_API_KEY is required"
        );
        let (backend, session_id, root) = backend_with_session().await;
        backend
            .session_prompt(
                SessionPromptRequest {
                    request_id: "request-nim-titles".into(),
                    session_id: session_id.as_str().into(),
                    mode: dsh_api_session_controller::units::u003::wire::PromptMode::Queue,
                    content: vec![
                        dsh_api_session_controller::units::u003::wire::PromptContentPart::Text {
                            text: "Reply with exactly the word pineapple and nothing else.".into(),
                        },
                    ],
                    client_time_zone: None,
                },
                None,
            )
            .await
            .expect("prompt accepted");

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        let projection_value = |backend: &BrowserBackend, key: &str| {
            let facade = backend
                .projections
                .facade_of(&CoreSessionId::from(session_id.clone()))?;
            let mut keys = std::collections::HashSet::new();
            keys.insert(key.to_owned());
            let snapshot = backend
                .projections
                .registry()
                .snapshot(facade.as_ref(), Some(&keys));
            snapshot.values.get(key).cloned()
        };
        let mut provider_title = None;
        let mut fallback_title = None;
        loop {
            let (_header, events) = backend
                .read_session(&session_id)
                .await
                .expect("read session");
            let kinds = events
                .iter()
                .map(|event| event.kind.as_str())
                .collect::<Vec<_>>();
            for event in &events {
                if event.kind == "session/title" {
                    match event
                        .data
                        .get("source")
                        .and_then(|s| s.get("kind"))
                        .and_then(Value::as_str)
                    {
                        Some("fallback") => {
                            fallback_title = event
                                .data
                                .get("title")
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                        }
                        Some("provider") => {
                            provider_title = event
                                .data
                                .get("title")
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                        }
                        _ => {}
                    }
                }
            }
            if kinds.contains(&"turn/end") && provider_title.is_some() {
                break;
            }
            if std::time::Instant::now() >= deadline {
                panic!(
                    "turn or provider title did not settle; kinds={kinds:?} fallback={fallback_title:?} provider={provider_title:?}"
                );
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }

        // Fallback landed first with the oracle word cap, then the provider
        // revision superseded it.
        let fallback = fallback_title.expect("fallback title committed");
        assert!(!fallback.is_empty());
        assert!(
            fallback.split_whitespace().count() <= 5,
            "fallback cap: {fallback}"
        );
        let provider = provider_title.expect("provider title committed");
        assert!(!provider.is_empty());

        // The `title` projection publishes the latest generated title.
        let projected = projection_value(&backend, "title").expect("title projection value");
        assert_eq!(projected, json!(provider));

        // The `modelSelection` projection publishes the exact wire face of the
        // composed route: `lastUsed` retires into the request header and
        // `next` carries the effective selection.
        let selection =
            projection_value(&backend, "modelSelection").expect("modelSelection projection value");
        assert_eq!(selection["next"]["provider"], json!("nvidia-nim"));
        assert!(
            selection["next"]["model"]
                .as_str()
                .is_some_and(|model| !model.is_empty()),
            "modelSelection next model: {selection}"
        );
        assert_eq!(selection["lastUsed"]["model"], selection["next"]["model"]);

        // Real usage accumulates in the oracle's cumulative buckets.
        let usage = projection_value(&backend, "tokenUsage").expect("tokenUsage projection value");
        let total = [
            "uncachedInputTokens",
            "outputTokens",
            "cacheReadTokens",
            "cacheWriteTokens",
        ]
        .iter()
        .map(|bucket| usage[bucket].as_u64().unwrap_or(0))
        .sum::<u64>();
        assert!(total > 0, "tokenUsage buckets must be positive: {usage}");
        assert!(
            usage["outputTokens"].as_u64().unwrap_or(0) > 0,
            "a settled reply must produce output tokens at oracle scale: {usage}"
        );
        println!(
            "projection-wiring-ok fallback={fallback:?} provider={provider:?} selection={selection} usage={usage}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Last bytes of the durable tool-chain trace, for failure evidence. The
    /// trace captures every link of the live chain (request tools payload, raw
    /// model stream events, dispatch decisions, mirror invocation outcomes) so
    /// a failed live run names the broken link instead of a bare assert.
    fn tool_chain_trace_tail() -> String {
        let Ok(path) = std::env::var("DSH_TOOL_TRACE_LOG") else {
            return "DSH_TOOL_TRACE_LOG unset".to_owned();
        };
        let Ok(content) = std::fs::read_to_string(&path) else {
            return format!("trace log {path} unreadable");
        };
        let tail = content
            .char_indices()
            .rev()
            .nth(8192)
            .map(|(index, _)| &content[index..])
            .unwrap_or(&content);
        format!("trace {path} tail:\n{tail}")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires a real NVIDIA_NIM_API_KEY, network access, and a materialized legacy payload"]
    async fn nvidia_nim_legacy_write_tool_turn_writes_durable_tool_events() {
        assert!(
            std::env::var("NVIDIA_NIM_API_KEY").is_ok(),
            "NVIDIA_NIM_API_KEY is required"
        );
        let payload = std::env::var("DSH_TEST_LEGACY_PAYLOAD")
            .expect("DSH_TEST_LEGACY_PAYLOAD payload root required");
        let root = test_root();
        if std::env::var("DSH_TOOL_TRACE_LOG").is_err() {
            // The trace sink is process-global by design; this ignored proof
            // never runs beside another live tool-chain consumer in one process.
            unsafe {
                std::env::set_var(
                    "DSH_TOOL_TRACE_LOG",
                    root.join("tool-chain-trace.jsonl").display().to_string(),
                )
            };
        }
        let backend = BrowserBackend::open_with_options(
            &root,
            BrowserBackendOptions {
                legacy_tools: Some(LegacyToolingConfig {
                    payload_root: PathBuf::from(payload),
                    entries: vec![
                        LegacyToolingEntry {
                            id: "fs-local".into(),
                            specifier: "@deepseek-ai/dsh-fs-local".into(),
                            config: json!({}),
                        },
                        LegacyToolingEntry {
                            id: "tool-fs".into(),
                            specifier: "@deepseek-ai/dsh-tool-fs".into(),
                            config: json!({ "readImage": false }),
                        },
                    ],
                }),
                ..Default::default()
            },
        )
        .await
        .expect("open backend with legacy tooling");
        let work =
            std::env::temp_dir().join(format!("dsh-nim-legacy-write-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&work).expect("work dir");
        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: Some(work.display().to_string()),
                session_id: None,
                agent_preset: None,
            })
            .await
            .expect("create session");
        let session_id = created["sessionId"]
            .as_str()
            .expect("session id")
            .to_owned();
        // The prompt carries the absolute target path because per-session
        // working-directory resolution is a documented JS-interop gap: mirrored
        // executions cross the bridge without an agent projection, so the
        // oracle fs-local backend can only fall back to its activation cwd
        // (the process cwd) for relative paths. The mirror unit test
        // (`oracle_tool_fs_activates_and_executes_through_mirror`) pins the
        // same absolute-path contract for exactly this reason.
        let target = work.join("nim-legacy-proof.txt");
        backend.session_prompt(SessionPromptRequest {
            request_id: "request-nim-legacy-write".into(), session_id: session_id.as_str().into(),
            mode: dsh_api_session_controller::units::u003::wire::PromptMode::Queue,
            content: vec![dsh_api_session_controller::units::u003::wire::PromptContentPart::Text {
                text: format!(
                    "Use the write tool exactly once to create a file at the absolute path {} containing exactly the text vm4-legacy-tool-ok. After the tool result returns, reply with only the word done.",
                    target.display()
                ),
            }], client_time_zone: None,
        }, None).await.expect("prompt accepted");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        loop {
            let (_header, events) = backend
                .read_session(&session_id)
                .await
                .expect("read session");
            let kinds = events
                .iter()
                .map(|event| event.kind.as_str())
                .collect::<Vec<_>>();
            if kinds.contains(&"turn/end") {
                assert!(
                    kinds.contains(&"tool/call"),
                    "missing tool/call in {kinds:?}\n{}",
                    tool_chain_trace_tail()
                );
                assert!(
                    kinds.contains(&"tool/result"),
                    "missing tool/result in {kinds:?}\n{}",
                    tool_chain_trace_tail()
                );
                let calls = events
                    .iter()
                    .filter(|event| event.kind == "tool/call")
                    .map(|event| serde_json::to_string(&event.data).expect("call json"))
                    .collect::<Vec<_>>()
                    .join(" ");
                assert!(
                    calls.contains("\"write\"") || calls.contains("write"),
                    "expected oracle write tool call: {calls}\n{}",
                    tool_chain_trace_tail()
                );
                let written = work.join("nim-legacy-proof.txt");
                let content = std::fs::read_to_string(&written).unwrap_or_else(|error| {
                    panic!(
                        "oracle write tool must have created {}: {error}\n{}",
                        written.display(),
                        tool_chain_trace_tail()
                    )
                });
                assert!(
                    content.contains("vm4-legacy-tool-ok"),
                    "written file missing marker: {content}"
                );
                println!(
                    "durable-legacy-tool-events-ok session={session_id} root={} file={} kinds={kinds:?}",
                    root.display(),
                    written.display()
                );
                break;
            }
            if std::time::Instant::now() >= deadline {
                panic!(
                    "turn did not settle; kinds={kinds:?}\n{}",
                    tool_chain_trace_tail()
                );
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(work);
    }

    fn remote_namespace_request(
        namespace: &str,
        method: &str,
        args: Value,
    ) -> dsh_api_gateway::units::u001::types::InvokeRemoteRequest {
        dsh_api_gateway::units::u001::types::InvokeRemoteRequest {
            namespace: namespace.into(),
            method: method.into(),
            args: args.as_object().expect("object args").clone(),
            uplink_window: None,
            peer: dsh_api_gateway::units::u001::types::PeerScope::owner(),
            signal: None,
        }
    }

    fn commands_request(method: &str, args: Value) -> InvokeRemoteRequest {
        InvokeRemoteRequest {
            namespace: "commands".into(),
            method: method.into(),
            args: args.as_object().expect("object args").clone(),
            uplink_window: None,
            peer: PeerScope::owner(),
            signal: None,
        }
    }

    #[tokio::test]
    async fn commands_dispatcher_lists_oracle_catalog_for_resolved_session() {
        let (backend, session_id, root) = backend_with_session().await;
        let dispatcher = compose_dispatcher_with_backend(backend);

        let listed = dispatcher
            .invoke(commands_request("list", json!({ "agentId": session_id })))
            .await
            .expect("commands/list dispatches");
        assert_eq!(
            listed,
            json!([
                {
                    "definitionId": "@deepseek-ai/dsh-command-compact",
                    "name": "compact",
                    "description": "Compact older conversation history"
                },
                {
                    "definitionId": "@deepseek-ai/dsh-session-log-export",
                    "name": "export",
                    "description": "Download this Session log as a ZIP archive"
                },
                {
                    "definitionId": "@deepseek-ai/dsh-command-feedback",
                    "name": "feedback",
                    "description": "Record feedback about this session",
                    "input": { "hint": "<text>" }
                },
                {
                    "definitionId": "@deepseek-ai/dsh-command-goal",
                    "name": "goal",
                    "description": "Set or view the goal for a long-running task",
                    "input": {
                        "hint": "[<objective>|clear|edit <objective>|pause|resume]",
                        "attachments": true
                    }
                },
                {
                    "definitionId": "@deepseek-ai/dsh-permission-presets",
                    "name": "permission",
                    "description": "Switch the permission preset (sandbox mode + approval policy)",
                    "input": { "hint": "<preset>" }
                },
                {
                    "definitionId": "@deepseek-ai/dsh-plan-mode",
                    "name": "plan",
                    "description": "Enter or leave plan mode",
                    "input": { "hint": "[off|message]", "attachments": true }
                }
            ])
        );

        let missing = dispatcher
            .invoke(commands_request("list", json!({})))
            .await
            .expect_err("missing lookup identity is invalid at the gateway boundary");
        assert_eq!(missing.code, "gateway/arguments-invalid");
        let unknown = dispatcher
            .invoke(commands_request(
                "list",
                json!({ "agentId": "commands-list-missing-session" }),
            ))
            .await
            .expect_err("unknown Agent lookup propagates the oracle Session failure");
        assert_eq!(unknown.code, "session/not-found");

        let _ = std::fs::remove_dir_all(root);
    }

    fn remote_request(
        method: &str,
        args: Value,
    ) -> dsh_api_gateway::units::u001::types::InvokeRemoteRequest {
        remote_namespace_request("terminal", method, args)
    }

    fn shortcut_request(
        method: &str,
        args: Value,
    ) -> dsh_api_gateway::units::u001::types::InvokeRemoteRequest {
        remote_namespace_request("shortcuts", method, args)
    }

    fn shortcut_test_definitions() -> Value {
        json!([{
            "id": "shortcuts.open",
            "defaults": {
                "web:macos": {"code": "Slash", "modifiers": ["primary"]}
            }
        }])
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn shortcuts_dispatcher_round_trips_update_reset_and_reset_all_through_settings() {
        let root = test_root();
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let dispatcher = compose_dispatcher_with_backend(backend);
        let definitions = shortcut_test_definitions();

        let initial = dispatcher
            .invoke(shortcut_request(
                "get",
                json!({"definitions": definitions, "platform": "macos"}),
            ))
            .await
            .expect("shortcuts/get dispatches");
        assert_eq!(initial["status"], "ready");
        assert_eq!(initial["usingDefaults"], true);
        assert_eq!(initial["document"]["profiles"], json!({}));

        let saved = dispatcher
            .invoke(shortcut_request(
                "edit",
                json!({
                    "edit": {
                        "type": "set",
                        "id": "shortcuts.open",
                        "binding": {"code": "KeyK", "modifiers": ["primary", "shift"]}
                    },
                    "revision": initial["revision"],
                    "platform": "macos"
                }),
            ))
            .await
            .expect("shortcuts/edit set dispatches");
        assert_eq!(saved["status"], "saved");
        assert!(
            saved.get("issue").is_none() && saved.get("conflicts").is_none(),
            "successful saves keep the oracle's optional fields absent: {saved}"
        );
        assert_eq!(
            saved["snapshot"]["document"]["profiles"]["web:macos"]["shortcuts.open"]["code"],
            "KeyK"
        );

        let settings_text = tokio::fs::read_to_string(root.join("settings.json"))
            .await
            .expect("settings document persisted");
        let settings: Value = serde_json::from_str(&settings_text).expect("settings json");
        assert_eq!(
            settings["shortcuts"]["value"]["profiles"]["web:macos"]["shortcuts.open"]["code"],
            "KeyK",
            "shortcut write must be backed by settings storage: {settings_text}"
        );

        let reread = dispatcher
            .invoke(shortcut_request(
                "get",
                json!({"definitions": shortcut_test_definitions(), "platform": "macos"}),
            ))
            .await
            .expect("shortcut round-trip read dispatches");
        assert_eq!(reread["usingDefaults"], false);
        assert_eq!(
            reread["document"]["profiles"]["web:macos"]["shortcuts.open"]["code"],
            "KeyK"
        );

        let reset = dispatcher
            .invoke(shortcut_request(
                "edit",
                json!({
                    "edit": {"type": "reset", "id": "shortcuts.open"},
                    "revision": reread["revision"],
                    "platform": "macos"
                }),
            ))
            .await
            .expect("shortcut reset dispatches");
        assert_eq!(reset["status"], "saved");
        assert_eq!(
            reset["snapshot"]["document"]["profiles"]["web:macos"],
            json!({})
        );

        let stale = dispatcher
            .invoke(shortcut_request(
                "edit",
                json!({
                    "edit": {"type": "reset", "id": "shortcuts.open"},
                    "revision": reread["revision"],
                    "platform": "macos"
                }),
            ))
            .await
            .expect("stale shortcut edit still returns a business result");
        assert_eq!(stale["status"], "stale");

        let saved_again = dispatcher
            .invoke(shortcut_request(
                "edit",
                json!({
                    "edit": {
                        "type": "set",
                        "id": "shortcuts.open",
                        "binding": {"code": "KeyK", "modifiers": ["primary", "shift"]}
                    },
                    "revision": reset["snapshot"]["revision"],
                    "platform": "macos"
                }),
            ))
            .await
            .expect("shortcut second set dispatches");
        assert_eq!(
            saved_again["status"], "saved",
            "a save revision must remain usable after the settings-backed reread"
        );
        let reset_all = dispatcher
            .invoke(shortcut_request(
                "edit",
                json!({
                    "edit": {"type": "reset-all"},
                    "revision": saved_again["snapshot"]["revision"],
                    "platform": "macos"
                }),
            ))
            .await
            .expect("shortcut reset-all dispatches");
        assert_eq!(reset_all["status"], "saved");
        assert_eq!(
            reset_all["snapshot"]["document"]["profiles"]["web:macos"],
            json!({})
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn terminal_dispatcher_supports_shells_create_attach_input_and_close() {
        let (backend, session_id, root) = backend_with_session().await;
        let dispatcher = compose_dispatcher_with_backend(backend);

        let shells = dispatcher
            .invoke(remote_request("shells", json!({ "agentId": session_id })))
            .await
            .expect("terminal/shells dispatches");
        let shells = shells.as_array().expect("shell list");
        assert!(!shells.is_empty());
        let first = shells[0].as_object().expect("shell object");
        assert_eq!(first.len(), 3, "TerminalShell wire shape must stay exact");
        assert!(first["path"].is_string());
        assert!(first["args"].is_array());
        assert!(first["name"].is_string());

        let shell_path = first["path"].as_str().expect("shell path").to_owned();
        let terminal_id = "terminal-test";
        let created = dispatcher
            .invoke(remote_request(
                "create",
                json!({
                    "agentId": session_id,
                    "request": {
                        "id": terminal_id,
                        "shellPath": shell_path,
                        "cols": 80,
                        "rows": 24
                    }
                }),
            ))
            .await
            .expect("terminal/create dispatches");
        assert_eq!(created["id"], terminal_id);

        let listed = dispatcher
            .invoke(remote_request("list", json!({ "sessionId": session_id })))
            .await
            .expect("terminal/list dispatches");
        assert!(
            listed
                .as_array()
                .expect("list")
                .iter()
                .any(|row| row["id"] == terminal_id)
        );

        let cancellation = dsh_api_gateway::units::u001::types::CancelToken::new();
        let uplink = dsh_api_gateway::units::u001::uplink::UplinkInbox::new(
            16 * 1024,
            "terminal/attach",
            cancellation,
            |_| {},
        );
        let mut stream = dispatcher
            .stream(
                remote_request(
                    "attach",
                    json!({ "agentId": session_id, "id": terminal_id }),
                ),
                Some(uplink.clone()),
            )
            .await
            .expect("terminal/attach opens");
        let first = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
            .await
            .expect("snapshot timeout")
            .expect("snapshot frame")
            .expect("snapshot result")
            .expect("snapshot value");
        assert_eq!(first["type"], "snapshot");

        let input = json!({
            "type": "write",
            "sequence": 1,
            "data": "printf 'terminal-%s' lifecycle-ok\\n\r"
        });
        uplink.push(Some(input.clone()), input.to_string().len());
        let mut saw_output = false;
        for _ in 0..30 {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
                .await
                .expect("frame timeout")
                .expect("frame")
                .expect("frame result");
            if let Some(frame) = frame {
                if frame["type"] == "output"
                    && frame["data"]
                        .as_str()
                        .is_some_and(|data| data.contains("terminal-lifecycle-ok"))
                {
                    saw_output = true;
                    break;
                }
                if frame["type"] == "ack" && frame["sequence"] == 1 {
                    continue;
                }
            }
        }
        assert!(saw_output, "terminal output did not echo lifecycle command");
        drop(stream);

        dispatcher
            .invoke(remote_request(
                "close",
                json!({ "agentId": session_id, "id": terminal_id }),
            ))
            .await
            .expect("terminal/close dispatches");
        let listed = dispatcher
            .invoke(remote_request("list", json!({ "sessionId": session_id })))
            .await
            .expect("terminal/list after close");
        assert!(
            !listed
                .as_array()
                .expect("list")
                .iter()
                .any(|row| row["id"] == terminal_id)
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn session_create_reuses_named_blank_workspace_member() {
        let root = test_root();
        let project = root.join("project");
        std::fs::create_dir_all(&project).expect("project directory");
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let workspace = backend
            .workspace_create(WorkspaceCreateRequest {
                path: project.display().to_string(),
            })
            .await
            .expect("create workspace");
        let workspace_id = workspace["workspace"]["workspaceId"]
            .as_str()
            .expect("workspace id")
            .to_owned();
        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id: Some(workspace_id.as_str().into()),
                cwd: None,
                session_id: None,
                agent_preset: None,
            })
            .await
            .expect("create blank session");
        let blank_id = created["sessionId"].as_str().expect("blank id").to_owned();

        let reused = backend
            .session_create(SessionCreateRequest {
                workspace_id: Some(workspace_id.as_str().into()),
                cwd: None,
                session_id: Some(blank_id.as_str().into()),
                agent_preset: None,
            })
            .await
            .expect("explicit blank id is reused, not treated as a persistence collision");

        assert_eq!(reused["sessionId"], json!(blank_id));

        backend
            .workspace_archive(
                WorkspaceArchiveSessionRequest {
                    session_id: blank_id.as_str().into(),
                    stop_activity: None,
                },
                true,
            )
            .await
            .expect("archive reused blank");
        let replacement = backend
            .session_create(SessionCreateRequest {
                workspace_id: Some(workspace_id.as_str().into()),
                cwd: None,
                session_id: Some(blank_id.as_str().into()),
                agent_preset: None,
            })
            .await
            .expect("archived blank is not reusable but also is not a persistence collision");
        assert_ne!(replacement["sessionId"], json!(blank_id));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn session_create_mints_when_named_session_has_started_work() {
        let (backend, session_id, root) = backend_with_session().await;
        let started = event("turn/start", 0, json!({"turn": 1})).expect("turn start event");
        backend
            .append_events(&session_id, vec![started])
            .await
            .expect("append turn start");

        let replacement = backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: Some(std::env::temp_dir().display().to_string()),
                session_id: Some(session_id.as_str().into()),
                agent_preset: None,
            })
            .await
            .expect("started named session mints a replacement instead of colliding");

        assert_ne!(replacement["sessionId"], json!(session_id));
        let (_header, events) = backend.read_session(&session_id).await.expect("original");
        assert_eq!(events.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn projections_read_serves_exact_registered_units() {
        let (backend, session_id, root) = backend_with_session().await;
        backend
            .session_rename(SessionRenameRequest {
                session_id: session_id.as_str().into(),
                title: "titled".into(),
            })
            .await
            .expect("rename");
        let value = backend
            .session_projections(SessionProjectionsRequest {
                session_id: session_id.as_str().into(),
            })
            .await
            .expect("projections read");
        assert_eq!(value["kind"], json!("sequenced"));
        assert_eq!(value["asOfSeq"], json!(0));
        let values = value["values"].as_object().expect("values object");
        for key in [
            "workingDirectory",
            "todos",
            "turnOutline",
            "sessionStats",
            "timeline",
            "modelSelection",
        ] {
            assert!(values.contains_key(key), "missing projection key {key}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn follow_snapshot_carries_real_projection_baseline() {
        let (backend, session_id, root) = backend_with_session().await;
        let mut stream = backend
            .session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Session {
                    session_id: session_id.as_str().into(),
                },
                max_messages: None,
                turn_window: None,
                activate: None,
                assistant_stream: None,
            })
            .await
            .expect("follow stream");
        let first = stream
            .next()
            .await
            .expect("snapshot frame")
            .expect("frame ok");
        let frame = first.expect("frame value");
        assert_eq!(frame["type"], json!("snapshot"));
        let projections = &frame["projections"];
        let values = projections["values"].as_object().expect("values object");
        for key in [
            "workingDirectory",
            "todos",
            "turnOutline",
            "sessionStats",
            "timeline",
            "modelSelection",
        ] {
            assert!(values.contains_key(key), "missing baseline key {key}");
        }
        assert_eq!(projections["asOfSeq"], json!(-1));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn assistant_stream_wire_uses_oracle_field_names() {
        let outcome = serde_json::to_value(AssistantStreamOutcome::Committed {
            event_type:
                dsh_api_session_controller::units::u003::wire::AssistantCommitEventType::Message,
            seq: 7,
        })
        .expect("serialize outcome");
        assert_eq!(outcome["kind"], json!("committed"));
        assert_eq!(outcome["eventType"], json!("assistant/message"));
        assert!(outcome.get("type").is_none());
        assert!(outcome.get("event_type").is_none());
    }

    #[tokio::test]
    async fn follow_stream_publishes_live_agent_events_without_polling() {
        let (backend, session_id, root) = backend_with_session().await;
        let composition = AgentCompositionRequest {
            session_id: session_id.clone(),
            cwd: None,
            seed_events: None,
            parent_source: None,
            inherited_event_count: None,
            agent_preset: None,
            model: backend.default_model.clone(),
            is_seeded: false,
        };
        AgentHostFacade::resume_agent(&backend.agent_host, composition)
            .await
            .expect("resume agent");
        let mut stream = backend
            .session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Session {
                    session_id: session_id.as_str().into(),
                },
                max_messages: None,
                turn_window: None,
                activate: None,
                assistant_stream: None,
            })
            .await
            .expect("follow stream");
        let first = stream
            .next()
            .await
            .expect("snapshot frame")
            .expect("frame ok");
        assert_eq!(first.expect("snapshot value")["type"], json!("snapshot"));
        let agent = AgentHostFacade::live_agent(&backend.agent_host, &session_id)
            .expect("live agent facade");
        agent
            .append_event("turn/start", json!({ "turn": 1 }))
            .await
            .expect("append live turn start");
        let live = tokio::time::timeout(std::time::Duration::from_secs(1), stream.next())
            .await
            .expect("live event arrives before any polling interval")
            .expect("event frame")
            .expect("frame ok")
            .expect("event value");
        assert_eq!(live["type"], json!("event"));
        assert_eq!(live["event"]["type"], json!("turn/start"));
        assert_eq!(live["event"]["data"]["turn"], json!(1));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn follow_stream_publishes_live_assistant_frames_before_settlement() {
        let (backend, session_id, root) = backend_with_session().await;
        let composition = AgentCompositionRequest {
            session_id: session_id.clone(),
            cwd: None,
            seed_events: None,
            parent_source: None,
            inherited_event_count: None,
            agent_preset: None,
            model: backend.default_model.clone(),
            is_seeded: false,
        };
        AgentHostFacade::resume_agent(&backend.agent_host, composition)
            .await
            .expect("resume agent");
        let mut stream = backend
            .session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Session {
                    session_id: session_id.as_str().into(),
                },
                max_messages: None,
                turn_window: None,
                activate: None,
                assistant_stream: Some(true),
            })
            .await
            .expect("follow stream");
        let first = stream
            .next()
            .await
            .expect("snapshot frame")
            .expect("frame ok")
            .expect("snapshot value");
        assert_eq!(first["type"], json!("snapshot"));
        assert_eq!(first["assistantStream"]["revision"], json!(0));
        let core_id = CoreSessionId::from(session_id.as_str());
        let agent = backend
            .agent_host
            .live_registry()
            .get(&core_id)
            .expect("live agent");
        let composer = backend
            .agent_host
            .facade_for(agent.clone())
            .turn_composer()
            .expect("turn composer");
        let turn_session =
            dsh_api_session_controller::units::u002::composer::LiveAgentTurnSession::new(
                agent,
                composer.frames(),
            );
        use dsh_core_agent_loop::TurnSession as _;
        let start: AssistantFrame = serde_json::from_value(json!({
            "type": "start",
            "attemptId": "attempt-live",
            "revision": 1,
            "turn": 1,
            "step": 1
        }))
        .expect("start frame");
        turn_session.publish_assistant_frame(start);
        let live_start = tokio::time::timeout(std::time::Duration::from_secs(1), stream.next())
            .await
            .expect("assistant start arrives live")
            .expect("start frame")
            .expect("frame ok")
            .expect("start value");
        assert_eq!(live_start["type"], json!("assistant-stream"));
        assert_eq!(live_start["frame"]["type"], json!("start"));
        assert_eq!(live_start["frame"]["startedAfterSeq"], json!(-1));
        let chunk: AssistantFrame = serde_json::from_value(json!({
            "type": "chunk",
            "attemptId": "attempt-live",
            "revision": 2,
            "index": 0,
            "time": 123,
            "chunk": {"type":"text-delta","index":0,"text":"partial"}
        }))
        .expect("chunk frame");
        turn_session.publish_assistant_frame(chunk);
        let live_chunk = tokio::time::timeout(std::time::Duration::from_secs(1), stream.next())
            .await
            .expect("assistant chunk arrives live")
            .expect("chunk frame")
            .expect("frame ok")
            .expect("chunk value");
        assert_eq!(live_chunk["type"], json!("assistant-stream"));
        assert_eq!(live_chunk["frame"]["type"], json!("chunk"));
        assert_eq!(live_chunk["frame"]["chunk"]["text"], json!("partial"));
        let mut reopened = backend
            .session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Session {
                    session_id: session_id.as_str().into(),
                },
                max_messages: None,
                turn_window: None,
                activate: None,
                assistant_stream: Some(true),
            })
            .await
            .expect("reopened follow stream");
        let reopened_snapshot = reopened
            .next()
            .await
            .expect("reopened snapshot frame")
            .expect("frame ok")
            .expect("reopened snapshot value");
        assert_eq!(reopened_snapshot["assistantStream"]["revision"], json!(2));
        assert_eq!(
            reopened_snapshot["assistantStream"]["activeAttempt"]["stream"][0]["texts"][0],
            json!("partial")
        );
        let reset_start: AssistantFrame = serde_json::from_value(json!({
            "type": "start",
            "attemptId": "attempt-after-reattach",
            "revision": 1,
            "turn": 2,
            "step": 1
        }))
        .expect("reset start frame");
        turn_session.publish_assistant_frame(reset_start);
        let live_reset = tokio::time::timeout(std::time::Duration::from_secs(1), stream.next())
            .await
            .expect("lifecycle-reset assistant start is not suppressed by revision")
            .expect("reset start frame")
            .expect("frame ok")
            .expect("reset start value");
        assert_eq!(live_reset["type"], json!("assistant-stream"));
        assert_eq!(live_reset["frame"]["type"], json!("start"));
        assert_eq!(live_reset["frame"]["revision"], json!(1));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn follow_stream_delivers_interrupted_turn_events_immediately() {
        let (backend, session_id, root) = backend_with_session().await;
        let composition = AgentCompositionRequest {
            session_id: session_id.clone(),
            cwd: None,
            seed_events: None,
            parent_source: None,
            inherited_event_count: None,
            agent_preset: None,
            model: backend.default_model.clone(),
            is_seeded: false,
        };
        AgentHostFacade::resume_agent(&backend.agent_host, composition)
            .await
            .expect("resume agent");
        let mut stream = backend
            .session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Session {
                    session_id: session_id.as_str().into(),
                },
                max_messages: None,
                turn_window: None,
                activate: None,
                assistant_stream: Some(true),
            })
            .await
            .expect("follow stream");
        let snapshot = stream
            .next()
            .await
            .expect("snapshot frame")
            .expect("frame ok")
            .expect("snapshot value");
        assert_eq!(snapshot["type"], json!("snapshot"));
        let core_id = CoreSessionId::from(session_id.as_str());
        let core_agent = backend
            .agent_host
            .live_registry()
            .get(&core_id)
            .expect("live core agent");
        core_agent
            .append_surface_event(
                "user/message",
                json!({
                    "id": "user-cancel",
                    "role": "user",
                    "content": [{"type":"text","text":"cancel me"}],
                    "source": {"kind":"user"}
                }),
                json!("append"),
                None,
            )
            .expect("append user message");
        core_agent
            .append_surface_event(
                "assistant/message",
                json!({
                    "turn": 1,
                    "step": 1,
                    "message": {
                        "id": "assistant-interrupted",
                        "role": "assistant",
                        "content": [{"type":"text","text":"partial"}],
                        "source": {"kind":"model","provider":"fixture","model":"fixture"}
                    },
                    "stream": [],
                    "interrupted": true
                }),
                json!("append"),
                None,
            )
            .expect("append interrupted assistant message");
        let agent = AgentHostFacade::live_agent(&backend.agent_host, &session_id)
            .expect("live agent facade");
        agent
            .append_event(
                "turn/end",
                json!({"turn":1,"reason":{"kind":"aborted","reason":{"kind":"user"}}}),
            )
            .await
            .expect("append user-aborted turn end");
        let mut kinds = Vec::new();
        for _ in 0..3 {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(1), stream.next())
                .await
                .expect("interrupted turn event arrives live")
                .expect("event frame")
                .expect("frame ok")
                .expect("event value");
            assert_eq!(frame["type"], json!("event"));
            kinds.push(
                frame["event"]["type"]
                    .as_str()
                    .expect("event kind")
                    .to_owned(),
            );
        }
        assert_eq!(kinds, vec!["user/message", "assistant/message", "turn/end"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn follow_stream_sees_events_when_prompt_activates_a_cold_session() {
        let (backend, session_id, root) = backend_with_session().await;
        let mut stream = backend
            .session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Session {
                    session_id: session_id.as_str().into(),
                },
                max_messages: None,
                turn_window: None,
                activate: None,
                assistant_stream: None,
            })
            .await
            .expect("follow stream");
        let first = stream
            .next()
            .await
            .expect("snapshot frame")
            .expect("frame ok");
        assert_eq!(first.expect("snapshot value")["type"], json!("snapshot"));
        backend
            .session_prompt(
                SessionPromptRequest {
                    request_id: "request-cold-follow".into(),
                    session_id: session_id.as_str().into(),
                    mode: dsh_api_session_controller::units::u003::wire::PromptMode::Queue,
                    content: vec![
                        dsh_api_session_controller::units::u003::wire::PromptContentPart::Text {
                            text: "hello".to_owned(),
                        },
                    ],
                    client_time_zone: None,
                },
                None,
            )
            .await
            .expect("prompt accepted");
        let live = tokio::time::timeout(std::time::Duration::from_secs(1), async {
            loop {
                let frame = stream
                    .next()
                    .await
                    .expect("event frame")
                    .expect("frame ok")
                    .expect("event value");
                if frame["type"] == json!("event")
                    && frame["event"]["type"] == json!("user/message")
                {
                    break frame;
                }
            }
        })
        .await
        .expect("prompt event arrives before any polling interval");
        assert_eq!(live["event"]["type"], json!("user/message"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn follow_snapshot_with_assistant_stream_opt_in_carries_baseline() {
        let (backend, session_id, root) = backend_with_session().await;
        let mut stream = backend
            .session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Session {
                    session_id: session_id.as_str().into(),
                },
                max_messages: None,
                turn_window: None,
                activate: None,
                assistant_stream: Some(true),
            })
            .await
            .expect("follow stream");
        let first = stream
            .next()
            .await
            .expect("snapshot frame")
            .expect("frame ok");
        let frame = first.expect("frame value");
        assert_eq!(frame["type"], json!("snapshot"));
        assert_eq!(
            frame["assistantStream"],
            json!({ "revision": 0 }),
            "opted-in openings carry the oracle assistant stream baseline"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn control_stream_opens_with_baseline_and_follows_driven_changes() {
        let (backend, session_id, root) = backend_with_session().await;
        let mut stream = backend
            .session_control_stream()
            .await
            .expect("control stream");
        let first = stream
            .next()
            .await
            .expect("baseline frame")
            .expect("frame ok");
        let frame = first.expect("frame value");
        assert_eq!(frame["type"], json!("baseline"));
        assert!(
            frame["value"]["projections"][&session_id].is_object(),
            "live session carries a projection baseline block"
        );
        // A rename commits a session/title event; driving it through the
        // registry emits a per-event control frame when any view changes.
        backend
            .session_rename(SessionRenameRequest {
                session_id: session_id.as_str().into(),
                title: "renamed".into(),
            })
            .await
            .expect("rename");
        // session/title may not change any client-visible view; a projection
        // frame is emitted only when a view changed, so absence is legal too.
        // If one arrives it must carry the committed event's seq.
        if let Ok(Some(Ok(Some(frame)))) =
            tokio::time::timeout(std::time::Duration::from_millis(500), stream.next()).await
            && frame["type"] == json!("projection")
        {
            assert_eq!(frame["sessionId"], json!(session_id.as_str()));
            assert_eq!(frame["seq"], json!(0));
            assert!(frame["changes"].is_array());
        }
        // What must hold regardless: the committed event drove the registry,
        // so the exact read covers seq 0.
        let value = backend
            .session_projections(SessionProjectionsRequest {
                session_id: session_id.as_str().into(),
            })
            .await
            .expect("projections read");
        assert_eq!(value["asOfSeq"], json!(0));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn session_list_rows_carry_summary_projection_hints() {
        let (backend, session_id, root) = backend_with_session().await;
        let list = backend.session_list().await.expect("list");
        let items = list["items"].as_array().expect("items");
        let row = items
            .iter()
            .find(|item| item["sessionId"] == json!(session_id.as_str()))
            .expect("row present");
        // Every summary-included key with a value must appear; todos declares
        // summary=false and must never appear even when present in the log.
        if let Some(hints) = row["projections"].as_object() {
            assert_eq!(hints["kind"], json!("sequenced"));
            assert!(
                !hints["values"]
                    .as_object()
                    .expect("hint values")
                    .contains_key("todos")
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }
    #[tokio::test]
    async fn session_create_reuses_blank_after_restart_and_mints_after_turn_start() {
        let root = test_root();
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let workspace = backend
            .workspace_create(WorkspaceCreateRequest {
                path: root.display().to_string(),
            })
            .await
            .expect("create workspace");
        let workspace_id = workspace["workspace"]["workspaceId"]
            .as_str()
            .expect("workspace id")
            .to_owned();
        let first = backend
            .session_create(SessionCreateRequest {
                workspace_id: Some(workspace_id.as_str().into()),
                cwd: None,
                session_id: None,
                agent_preset: None,
            })
            .await
            .expect("create first session");
        let first_id = first["sessionId"].as_str().expect("first id").to_owned();
        assert!(first_id.starts_with("session-"));
        backend
            .runtime
            .close_all()
            .await
            .expect("close first backend sessions");
        drop(backend);

        let backend = BrowserBackend::open(&root).await.expect("reopen backend");
        let named_request = |session_id: &str| SessionCreateRequest {
            workspace_id: Some(workspace_id.as_str().into()),
            cwd: None,
            session_id: Some(session_id.into()),
            agent_preset: None,
        };
        let reused = backend
            .session_create(named_request(&first_id))
            .await
            .expect("reuse cold blank session");
        assert_eq!(reused["sessionId"], json!(first_id.as_str()));

        let adopted = backend
            .session_create(named_request("adopted-exact"))
            .await
            .expect("adopt an absent exact session id");
        assert_eq!(adopted["sessionId"], json!("adopted-exact"));

        let (_, events) = backend.read_session(&first_id).await.expect("read blank");
        let started =
            event("turn/start", events.len() as u64, json!({"turn": 1})).expect("turn/start event");
        backend
            .append_events(&first_id, vec![started])
            .await
            .expect("append turn start");
        let minted = backend
            .session_create(named_request(&first_id))
            .await
            .expect("started named session mints a fresh id");
        let minted_id = minted["sessionId"].as_str().expect("minted id");
        assert_ne!(minted_id, first_id);
        assert!(minted_id.starts_with("session-"));
        backend
            .runtime
            .close_all()
            .await
            .expect("close reopened backend sessions");
        drop(backend);
        let _ = std::fs::remove_dir_all(root);
    }

    struct RecordingPort {
        prompts: SyncMutex<Vec<(String, String, Option<String>)>>,
        forked: SyncMutex<Vec<String>>,
        cancelled: SyncMutex<Vec<String>>,
    }

    impl RecordingPort {
        fn new() -> Self {
            Self {
                prompts: SyncMutex::new(Vec::new()),
                forked: SyncMutex::new(Vec::new()),
                cancelled: SyncMutex::new(Vec::new()),
            }
        }
    }

    fn unavailable(name: &str) -> dsh_api_session_controller::units::u003::wire::RemoteFailure {
        dsh_api_session_controller::units::u003::wire::RemoteFailure::new(
            "test/unimplemented",
            format!("{name} is not part of the recording fixture"),
            Value::Null,
        )
    }

    #[async_trait]
    impl dsh_api_session_controller::units::u003::host::SessionCommandPort for RecordingPort {
        async fn create(
            &self,
            _request: SessionCreateRequest,
        ) -> Result<SessionCreateValue, dsh_api_session_controller::units::u003::wire::RemoteFailure>
        {
            Err(unavailable("create"))
        }

        async fn select_model(
            &self,
            _request: dsh_api_session_controller::units::u003::wire::SessionSelectModelRequest,
        ) -> Result<
            dsh_api_session_controller::units::u003::wire::SessionSelectModelValue,
            dsh_api_session_controller::units::u003::wire::RemoteFailure,
        > {
            Err(unavailable("select_model"))
        }

        async fn rename(
            &self,
            _request: SessionRenameRequest,
        ) -> Result<SessionRenameValue, dsh_api_session_controller::units::u003::wire::RemoteFailure>
        {
            Err(unavailable("rename"))
        }

        async fn fork(
            &self,
            request: SessionForkRequest,
        ) -> Result<
            dsh_api_session_controller::units::u003::wire::SessionForkValue,
            dsh_api_session_controller::units::u003::wire::RemoteFailure,
        > {
            self.forked
                .lock()
                .expect("poisoned")
                .push(request.session_id.as_str().to_owned());
            Ok(
                dsh_api_session_controller::units::u003::wire::SessionForkValue {
                    session_id: request.session_id,
                },
            )
        }

        async fn prompt(
            &self,
            request: SessionPromptRequest,
            source: dsh_api_session_controller::units::u003::host::PromptSource,
        ) -> Result<
            dsh_api_session_controller::units::u003::wire::SessionPromptValue,
            dsh_api_session_controller::units::u003::wire::RemoteFailure,
        > {
            let kind = match source.kind {
                dsh_api_session_controller::units::u003::host::PromptSourceKind::Retry => "retry",
                dsh_api_session_controller::units::u003::host::PromptSourceKind::User => "user",
            };
            self.prompts.lock().expect("poisoned").push((
                request.session_id.as_str().to_owned(),
                kind.to_owned(),
                source.client_time_zone.clone(),
            ));
            Ok(
                dsh_api_session_controller::units::u003::wire::SessionPromptValue {
                    accepted: true,
                },
            )
        }

        async fn attachment(
            &self,
            _request: SessionAttachmentRequest,
        ) -> Result<
            dsh_api_session_controller::units::u003::wire::SessionAttachmentValue,
            dsh_api_session_controller::units::u003::wire::RemoteFailure,
        > {
            Err(unavailable("attachment"))
        }

        async fn update_queue(
            &self,
            _request: SessionUpdateQueueRequest,
        ) -> Result<
            dsh_api_session_controller::units::u003::wire::SessionUpdateQueueValue,
            dsh_api_session_controller::units::u003::wire::RemoteFailure,
        > {
            Err(unavailable("update_queue"))
        }

        fn cancel(
            &self,
            request: dsh_api_session_controller::units::u003::wire::SessionCancelRequest,
        ) -> Result<
            dsh_api_session_controller::units::u003::wire::SessionCancelValue,
            dsh_api_session_controller::units::u003::wire::RemoteFailure,
        > {
            self.cancelled
                .lock()
                .expect("poisoned")
                .push(request.session_id.as_str().to_owned());
            Ok(
                dsh_api_session_controller::units::u003::wire::SessionCancelValue {
                    accepted: true,
                },
            )
        }
    }

    async fn carrier_call(
        dispatcher: TypertGatewayDispatcher,
        endpoint: &str,
        args: Value,
    ) -> Result<Value, RemoteFailure> {
        let gateway = dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime::new(
            dispatcher,
            dsh_api_gateway::units::u001::host_events::RemoteEventBroker::new(None),
        );
        let result = gateway
            .invoke_carrier(
                endpoint,
                &json!({ "args": args }),
                dsh_api_gateway::units::u001::types::PeerScope::owner(),
                dsh_api_gateway::units::u001::types::CancelToken::new(),
            )
            .await?;
        match result {
            dsh_api_gateway::units::u001::host_api::CarrierUnaryResult::Value { value, .. } => {
                Ok(value)
            }
            dsh_api_gateway::units::u001::host_api::CarrierUnaryResult::Absent => Ok(Value::Null),
        }
    }

    /// The serving plane routes `session/prompt` through the installed command
    /// port with the oracle's exact service-layer contract: user/retry source
    /// kinds, client-minted receipt identity, canonical time zones, and loud
    /// validation failures, all over the real unary carrier.
    #[tokio::test]
    async fn serving_plane_routes_prompt_through_command_port_with_oracle_contract() {
        let (backend, session_id, root) = backend_with_session().await;
        let port = Arc::new(RecordingPort::new());
        backend.install_command_serving(Arc::new(
            dsh_api_session_controller::units::u003::host::SessionCommandServing::new(port.clone()),
        ));
        let dispatcher = compose_dispatcher_with_backend(backend.clone());

        let prompt = |content: Value, extra: Value| {
            let mut object = serde_json::Map::new();
            object.insert("requestId".into(), json!("receipt-1"));
            object.insert("sessionId".into(), json!(session_id.as_str()));
            object.insert("mode".into(), json!("queue"));
            object.insert("content".into(), content);
            if let Value::Object(extra) = extra {
                object.extend(extra);
            }
            Value::Object(object)
        };
        let value = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/prompt",
            json!({ "request": prompt(json!([{ "type": "text", "text": "hello" }]), json!({})) }),
        )
        .await
        .expect("text prompt is admitted");
        assert_eq!(value["accepted"], json!(true));
        {
            let recorded = port.prompts.lock().expect("poisoned");
            assert_eq!(recorded.len(), 1);
            assert_eq!(recorded[0].1, "user");
        }

        let retry = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/prompt",
            json!({ "request": prompt(json!([]), json!({})) }),
        )
        .await
        .expect("empty content is a retry continuation");
        assert_eq!(retry["accepted"], json!(true));
        assert_eq!(port.prompts.lock().expect("poisoned")[1].1, "retry");

        let whitespace = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/prompt",
            json!({ "request": prompt(json!([{ "type": "text", "text": "   " }]), json!({})) }),
        )
        .await
        .expect_err("whitespace-only content is rejected");
        assert_eq!(whitespace.code, "gateway/bad-request");

        let bad_zone = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/prompt",
            json!({
                "request": prompt(
                    json!([{ "type": "text", "text": "hello" }]),
                    json!({ "clientTimeZone": "not a zone" }),
                )
            }),
        )
        .await
        .expect_err("invalid time zone is rejected");
        assert_eq!(bad_zone.code, "session/invalid-time-zone");

        let zoned = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/prompt",
            json!({
                "request": prompt(
                    json!([{ "type": "text", "text": "hello" }]),
                    json!({ "clientTimeZone": "Europe/Berlin" }),
                )
            }),
        )
        .await
        .expect("canonical zone is admitted");
        assert_eq!(zoned["accepted"], json!(true));
        assert_eq!(
            port.prompts.lock().expect("poisoned")[2].2.as_deref(),
            Some("Europe/Berlin")
        );

        let cancel = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/cancel",
            json!({ "request": { "sessionId": session_id.as_str() } }),
        )
        .await
        .expect("cancel routes through the port");
        assert_eq!(cancel["accepted"], json!(true));
        assert_eq!(port.cancelled.lock().expect("poisoned").len(), 1);

        let fork = carrier_call(
            dispatcher,
            "session/fork",
            json!({ "request": { "sessionId": session_id.as_str() } }),
        )
        .await
        .expect("fork endpoint is mounted and routes through the port");
        assert_eq!(fork["sessionId"], json!(session_id.as_str()));
        assert_eq!(port.forked.lock().expect("poisoned").len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    /// End-to-end production composition proof driven through the real unary
    /// carrier: prompt admission executes a real (failing, offline) turn whose
    /// durable boundary then forks a real child session; image admission
    /// normalizes and stores real bytes that `session/attachment` reads back;
    /// queue mutation executes against the real live-agent inbox.
    #[tokio::test]
    async fn production_command_plane_executes_fork_attachment_and_queue_through_real_carrier() {
        use base64::Engine as _;
        let (backend, session_id, root) = backend_with_session().await;

        // 1. A text prompt is admitted through the real command plane.
        let prompt = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/prompt",
            json!({ "request": {
                "requestId": "receipt-live-1",
                "sessionId": session_id.as_str(),
                "mode": "queue",
                "content": [{ "type": "text", "text": "hello composition" }],
            } }),
        )
        .await
        .expect("text prompt is admitted");
        assert_eq!(prompt["accepted"], json!(true));

        // The offline deployment's turn settles quickly; wait for its durable end.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut boundary = None;
        while std::time::Instant::now() < deadline {
            let (_header, events) = backend
                .read_session(&session_id)
                .await
                .expect("read session");
            if let Some(event) = events.iter().find(|event| event.kind == "turn/end") {
                boundary = Some(event.seq.get());
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        let boundary = boundary.expect("turn settles even without network");

        // 2. Fork at the completed boundary executes a real seeded child.
        let fork = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/fork",
            json!({ "request": { "sessionId": session_id.as_str(), "atSeq": boundary } }),
        )
        .await
        .expect("fork executes through the production command plane");
        let child_id = fork["sessionId"].as_str().expect("child id").to_owned();
        assert_ne!(child_id, session_id);
        let (child_header, child_events) = backend
            .read_session(&child_id)
            .await
            .expect("forked child is durable");
        assert!(child_header.is_seeded);
        let kinds = child_events
            .iter()
            .map(|event| event.kind.as_str())
            .collect::<Vec<_>>();
        assert!(
            kinds.contains(&"session/end-seed"),
            "fork seed marker missing from {kinds:?}"
        );
        assert!(
            kinds.contains(&"user/message"),
            "inherited prompt missing from {kinds:?}"
        );

        // 3. Image admission stores real normalized bytes; the attachment
        // endpoint reads them back through the canonical reference.
        let png = {
            let mut buffer = std::io::Cursor::new(Vec::new());
            let image = image::RgbImage::from_pixel(4, 4, image::Rgb([10, 200, 30]));
            image
                .write_to(&mut buffer, image::ImageFormat::Png)
                .expect("encode png");
            base64::engine::general_purpose::STANDARD.encode(buffer.into_inner())
        };
        let image_prompt = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/prompt",
            json!({ "request": {
                "requestId": "receipt-live-2",
                "sessionId": session_id.as_str(),
                "mode": "queue",
                "content": [{ "type": "image", "mediaType": "image/png", "data": png }],
            } }),
        )
        .await
        .expect("image prompt is admitted");
        assert_eq!(image_prompt["accepted"], json!(true));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut reference = None;
        while std::time::Instant::now() < deadline {
            let (_header, events) = backend
                .read_session(&session_id)
                .await
                .expect("read session");
            reference = events
                .iter()
                .filter(|event| event.kind == "user/message")
                .find_map(|event| {
                    event
                        .data
                        .get("content")?
                        .as_array()?
                        .iter()
                        .find_map(|part| {
                            (part.get("type")?.as_str()? == "image")
                                .then(|| part.get("attachment").cloned())
                                .flatten()
                        })
                });
            if reference.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        let reference = reference.expect("admitted image reference reaches the durable log");
        assert!(
            reference["attachmentId"]
                .as_str()
                .is_some_and(|id| id.starts_with("sha256:")),
            "reference carries content-addressed identity: {reference}"
        );
        let read = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/attachment",
            json!({ "request": { "sessionId": session_id.as_str(), "attachment": reference } }),
        )
        .await
        .expect("attachment read executes through the production store");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(read["data"].as_str().expect("base64 data"))
            .expect("attachment data is base64");
        assert_eq!(
            bytes.len() as u64,
            read["attachment"]["bytes"].as_u64().expect("byte length"),
            "read bytes match the verified reference length"
        );
        image::load_from_memory(&bytes).expect("stored bytes are a decodable image");

        // 4. Queue mutation executes against the real live inbox: nothing is
        // pending after the turn settled, so the oracle's exact not-found
        // vocabulary surfaces rather than a plane failure.
        let missing = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/updateQueue",
            json!({ "request": {
                "sessionId": session_id.as_str(),
                "itemId": "message-does-not-exist",
                "action": { "kind": "remove" },
            } }),
        )
        .await
        .expect_err("no queue item is pending");
        assert_eq!(missing.code, "session/queue-item-not-found");
        let _ = std::fs::remove_dir_all(root);
    }

    /// The production composition always installs the command plane, so fork
    /// executes for real: a session without a completed turn rejects with the
    /// oracle's exact `session/fork-unavailable` rather than an availability
    /// failure of the plane itself.
    #[tokio::test]
    async fn fork_without_completed_turn_fails_with_oracle_contract() {
        let (backend, session_id, root) = backend_with_session().await;
        let fork = carrier_call(
            compose_dispatcher_with_backend(backend),
            "session/fork",
            json!({ "request": { "sessionId": session_id.as_str() } }),
        )
        .await
        .expect_err("a turnless session has no fork boundary");
        assert_eq!(fork.code, "session/fork-unavailable");
        let _ = std::fs::remove_dir_all(root);
    }

    fn labeled_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "dsh-nxp-workspace-{label}-{}",
            uuid::Uuid::new_v4().as_simple()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn object(value: Value) -> serde_json::Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    async fn invoke(
        dispatcher: &TypertGatewayDispatcher,
        namespace: &str,
        method: &str,
        args: Value,
    ) -> Result<Value, RemoteFailure> {
        dispatcher
            .invoke(InvokeRemoteRequest {
                namespace: namespace.into(),
                method: method.into(),
                args: object(args),
                uplink_window: None,
                peer: PeerScope::owner(),
                signal: None,
            })
            .await
    }

    async fn browse_backend(root: &Path, documents: Option<String>) -> Arc<BrowserBackend> {
        BrowserBackend::open_with_options(
            root,
            BrowserBackendOptions {
                documents_directory: documents,
                directory_picker: DirectoryPickerBackendKind::Browse,
                ..BrowserBackendOptions::default()
            },
        )
        .await
        .unwrap()
    }

    struct FixtureInventory;

    impl dsh_boot_plugin_manager::units::u094b::manager::PluginInventoryFacade for FixtureInventory {
        fn plugin_inventory(
            &self,
        ) -> Vec<dsh_boot_plugin_manager::units::u094c::types::PluginInfo> {
            vec![dsh_boot_plugin_manager::units::u094c::types::PluginInfo {
                entry_id: "fixture-entry".into(),
                module_name: "@fixture/inventory-plugin".into(),
                meta: Some(json!({"title":"Fixture inventory"})),
                enabled: true,
                fiber_phase: Some(
                    dsh_boot_plugin_manager::units::u094c::types::PluginFiberPhase::Active,
                ),
                diagnostic: None,
                patch_id: None,
                read_only_reason: None,
            }]
        }
    }

    #[tokio::test]
    async fn plugin_inventory_and_manager_endpoints_return_live_manager_inventory() {
        let root = labeled_root("plugin-inventory");
        let state = root.join("state");
        let profile = root.join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::create_dir_all(root.join("install")).unwrap();
        std::fs::write(profile.join("package.json"), "{}\n").unwrap();
        std::fs::write(root.join("install/package.json"), "{}\n").unwrap();
        let manager = Arc::new(
            PluginManager::new(PluginManagerConfig::new(
                "web",
                profile,
                root.join("install/package.json"),
            ))
            .with_inventory_facade(Arc::new(FixtureInventory)),
        );
        let backend = browse_backend(&state, None).await;
        backend.install_plugin_manager(manager);
        let dispatcher = compose_dispatcher_with_backend(backend);
        let endpoints = dispatcher.unary_endpoints();
        for endpoint in [
            "pluginInventory/list",
            "pluginManager/readBundleDetail",
            "pluginManager/listVersionExemptions",
            "pluginManager/setVersionExemption",
            "pluginManager/listPlugins",
            "pluginManager/listBundles",
            "pluginManager/registries",
            "pluginManager/inspect",
            "pluginManager/listVersions",
            "pluginManager/updateBundle",
            "pluginManager/setPluginEnabled",
            "pluginManager/setBundleEnabled",
            "pluginManager/installBundle",
            "pluginManager/waitForInstall",
            "pluginManager/cancelInstall",
            "pluginManager/removeBundle",
        ] {
            assert!(
                endpoints.iter().any(|row| row.as_str() == endpoint),
                "missing composed endpoint {endpoint}"
            );
        }

        let inventory = invoke(&dispatcher, "pluginInventory", "list", json!({}))
            .await
            .expect("pluginInventory/list dispatches");
        assert_eq!(inventory["managementAvailable"], json!(true));
        assert_eq!(inventory["entries"].as_array().unwrap().len(), 1);
        assert_eq!(inventory["entries"][0]["entryId"], json!("fixture-entry"));
        assert_eq!(
            inventory["entries"][0]["moduleName"],
            json!("@fixture/inventory-plugin")
        );
        assert_eq!(inventory["entries"][0]["fiberPhase"], json!("active"));
        assert!(inventory["entries"][0].get("patchId").is_none());

        let plugins = invoke(&dispatcher, "pluginManager", "listPlugins", json!({}))
            .await
            .expect("pluginManager/listPlugins dispatches");
        assert_eq!(plugins[0]["entryId"], json!("fixture-entry"));
        assert_eq!(plugins[0]["fiberPhase"], json!("active"));
        let bundles = invoke(&dispatcher, "pluginManager", "listBundles", json!({}))
            .await
            .expect("pluginManager/listBundles dispatches");
        assert_eq!(bundles, json!([]));
        let missing = invoke(&dispatcher, "pluginManager", "setBundleEnabled", json!({}))
            .await
            .expect_err("missing arguments fail through the oracle namespace");
        assert_eq!(missing.code, "plugin-manager/arguments-invalid");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn workspace_files_list_uses_session_workspace_root_for_real_files() {
        let root = labeled_root("files-list");
        let workspace_path = root.join("workspace");
        std::fs::create_dir_all(workspace_path.join("src")).unwrap();
        std::fs::write(workspace_path.join("src").join("child.txt"), "child").unwrap();
        std::fs::write(workspace_path.join("notes.txt"), "hello").unwrap();
        std::fs::write(workspace_path.join(".hidden"), "").unwrap();
        let backend = browse_backend(&root.join("state"), None).await;
        let workspace = backend
            .workspace_create(WorkspaceCreateRequest {
                path: workspace_path.display().to_string(),
            })
            .await
            .unwrap();
        let workspace_id = workspace["workspace"]["workspaceId"]
            .as_str()
            .unwrap()
            .to_owned();
        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id: Some(workspace_id.into()),
                cwd: None,
                session_id: Some("workspace-files-session".into()),
                agent_preset: None,
            })
            .await
            .unwrap();
        let session_id = created["sessionId"].as_str().unwrap().to_owned();
        let dispatcher = compose_dispatcher_with_backend(backend);

        let listing = invoke(
            &dispatcher,
            "workspaceFiles",
            "list",
            json!({"workspaceFileScopeId": session_id, "path": "."}),
        )
        .await
        .expect("workspace root listing");
        assert_eq!(listing["path"], json!(""));
        assert_eq!(listing["truncated"], json!(false));
        let names = listing["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(names, [".hidden", "notes.txt", "src"]);
        assert_eq!(listing["entries"][1]["size"], json!(5));

        let nested = invoke(
            &dispatcher,
            "workspaceFiles",
            "list",
            json!({"workspaceFileScopeId": session_id, "path": "src"}),
        )
        .await
        .expect("nested workspace listing");
        assert_eq!(nested["path"], json!("src"));
        assert_eq!(nested["entries"][0]["name"], json!("child.txt"));
        let absolute = invoke(
            &dispatcher,
            "workspaceFiles",
            "list",
            json!({"workspaceFileScopeId": session_id, "path": workspace_path.display().to_string()}),
        )
        .await
        .expect("absolute in-workspace listing");
        assert_eq!(absolute["path"], json!(""));

        let outside = invoke(
            &dispatcher,
            "workspaceFiles",
            "list",
            json!({"workspaceFileScopeId": session_id, "path": ".."}),
        )
        .await
        .expect_err("workspace escape rejected");
        assert_eq!(outside.code, "workspace-file/outside-workspace");
        let unknown = invoke(
            &dispatcher,
            "workspaceFiles",
            "list",
            json!({"workspaceFileScopeId": "missing-session", "path": "."}),
        )
        .await
        .expect_err("unknown Session lookup rejected");
        assert_eq!(unknown.code, "gateway/lookup-not-found");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn initialize_default_uses_documents_workspace_and_oracle_shape() {
        let root = labeled_root("default");
        let state = root.join("state");
        let documents = root.join("Documents");
        std::fs::create_dir_all(&documents).unwrap();
        let backend = browse_backend(&state, Some(documents.display().to_string())).await;
        let dispatcher = compose_dispatcher_with_backend(backend);

        let value = invoke(&dispatcher, "workspace", "initializeDefault", json!({}))
            .await
            .unwrap();
        assert!(value.get("created").is_none());
        let workspace = value.get("workspace").unwrap();
        assert_eq!(workspace["title"], json!("default-workspace"));
        let expected = format!(
            "{}/deepseek-harness/default-workspace",
            std::fs::canonicalize(&documents).unwrap().display()
        );
        assert_eq!(workspace["path"], json!(expected));
        assert!(Path::new(workspace["path"].as_str().unwrap()).is_dir());

        let again = invoke(&dispatcher, "workspace", "initializeDefault", json!({}))
            .await
            .unwrap();
        assert_eq!(again, value);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn workspace_unary_surface_matches_oracle_exactly() {
        let root = labeled_root("workspace-oracle-surface");
        let backend = browse_backend(&root.join("state"), None).await;
        let dispatcher = compose_dispatcher_with_backend(backend);
        let endpoints = dispatcher
            .unary_endpoints()
            .into_iter()
            .filter(|endpoint| endpoint.starts_with("workspace/"))
            .collect::<Vec<_>>();
        assert_eq!(
            endpoints,
            vec![
                "workspace/archiveSession",
                "workspace/create",
                "workspace/delete",
                "workspace/initializeDefault",
                "workspace/insertBefore",
                "workspace/insertSessionBefore",
                "workspace/pinSession",
                "workspace/rename",
                "workspace/unarchiveSession",
                "workspace/unpinSession",
            ]
        );
        assert!(
            !dispatcher.claims_endpoint("workspace/state"),
            "workspace/state is not an oracle Remote endpoint; workspace/follow owns state transport"
        );

        for path in ["", "   "] {
            let invalid = invoke(
                &dispatcher,
                "workspace",
                "create",
                json!({"request": {"path": path}}),
            )
            .await
            .unwrap_err();
            assert_eq!(invalid.code, "workspace/invalid-path");
            assert_eq!(invalid.details["path"], json!(path));
        }
        let missing_path = root.join("missing");
        let missing = invoke(
            &dispatcher,
            "workspace",
            "create",
            json!({"request": {"path": missing_path.display().to_string()}}),
        )
        .await
        .unwrap_err();
        assert_eq!(missing.code, "workspace/invalid-path");
        assert_eq!(
            missing.details["path"],
            json!(missing_path.display().to_string())
        );
        assert!(!missing_path.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn workspace_archive_pin_and_session_reorder_routes_match_oracle() {
        let root = labeled_root("workspace-archive-pin-routes");
        let backend = browse_backend(&root.join("state"), None).await;
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        let workspace_path = root.join("workspace");
        std::fs::create_dir_all(&workspace_path).unwrap();
        let created = invoke(
            &dispatcher,
            "workspace",
            "create",
            json!({"request": {"path": workspace_path.display().to_string()}}),
        )
        .await
        .unwrap();
        let workspace_id = created["workspace"]["workspaceId"]
            .as_str()
            .unwrap()
            .to_owned();
        for session_id in ["session-one", "session-two"] {
            backend
                .session_create(SessionCreateRequest {
                    workspace_id: Some(workspace_id.clone().into()),
                    cwd: None,
                    session_id: Some(session_id.into()),
                    agent_preset: None,
                })
                .await
                .unwrap();
        }

        let reordered = invoke(
            &dispatcher,
            "workspace",
            "insertSessionBefore",
            json!({"request": {"workspaceId": workspace_id, "sessionId": "session-two", "beforeSessionId": "session-one"}}),
        )
        .await
        .unwrap();
        assert_eq!(
            reordered["workspace"]["sessionIds"],
            json!(["session-two", "session-one"])
        );
        let invalid_move = invoke(
            &dispatcher,
            "workspace",
            "insertSessionBefore",
            json!({"request": {"workspaceId": workspace_id, "sessionId": "session-one", "beforeSessionId": "missing-anchor"}}),
        )
        .await
        .unwrap_err();
        assert_eq!(invalid_move.code, "workspace/move-invalid");
        assert_eq!(
            invalid_move.details["beforeSessionId"],
            json!("missing-anchor")
        );

        let unknown_archive = invoke(
            &dispatcher,
            "workspace",
            "archiveSession",
            json!({"request": {"sessionId": "unknown-session"}}),
        )
        .await
        .unwrap_err();
        assert_eq!(unknown_archive.code, "session/not-found");
        assert_eq!(
            unknown_archive.details["sessionId"],
            json!("unknown-session")
        );

        let archived = invoke(
            &dispatcher,
            "workspace",
            "archiveSession",
            json!({"request": {"sessionId": "session-one"}}),
        )
        .await
        .unwrap();
        assert_eq!(archived, json!({"archivedSessionIds": ["session-one"]}));
        let archived_pin = invoke(
            &dispatcher,
            "workspace",
            "pinSession",
            json!({"request": {"sessionId": "session-one"}}),
        )
        .await
        .unwrap_err();
        assert_eq!(archived_pin.code, "gateway/bad-request");
        let unarchived = invoke(
            &dispatcher,
            "workspace",
            "unarchiveSession",
            json!({"request": {"sessionId": "session-one"}}),
        )
        .await
        .unwrap();
        assert_eq!(unarchived, json!({"archivedSessionIds": []}));

        let pinned = invoke(
            &dispatcher,
            "workspace",
            "pinSession",
            json!({"request": {"sessionId": "session-one"}}),
        )
        .await
        .unwrap();
        assert_eq!(pinned, json!({"pinnedSessionIds": ["session-one"]}));
        let rearchive = invoke(
            &dispatcher,
            "workspace",
            "archiveSession",
            json!({"request": {"sessionId": "session-one"}}),
        )
        .await
        .unwrap();
        assert_eq!(rearchive, json!({"archivedSessionIds": ["session-one"]}));
        let pinned_after_archive = invoke(
            &dispatcher,
            "workspace",
            "unpinSession",
            json!({"request": {"sessionId": "session-one"}}),
        )
        .await
        .unwrap();
        assert_eq!(pinned_after_archive, json!({"pinnedSessionIds": []}));
        let unpinned_unknown_idempotent = invoke(
            &dispatcher,
            "workspace",
            "unpinSession",
            json!({"request": {"sessionId": "unknown-session"}}),
        )
        .await
        .unwrap();
        assert_eq!(unpinned_unknown_idempotent, json!({"pinnedSessionIds": []}));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn workspace_mutation_surface_covers_order_delete_rename_and_picker() {
        let root = labeled_root("surface");
        let backend = browse_backend(&root.join("state"), None).await;
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        for endpoint in [
            "workspace/delete",
            "workspace/insertBefore",
            "workspace/insertSessionBefore",
            "directoryPicker/pick",
            "directoryPicker/list",
            "directoryPicker/createDirectory",
        ] {
            assert!(dispatcher.claims_endpoint(endpoint), "missing {endpoint}");
        }

        let first_path = root.join("first");
        let second_path = root.join("second");
        std::fs::create_dir_all(&first_path).unwrap();
        std::fs::create_dir_all(&second_path).unwrap();
        let first = invoke(
            &dispatcher,
            "workspace",
            "create",
            json!({"request": {"path": first_path.display().to_string()}}),
        )
        .await
        .unwrap();
        let second = invoke(
            &dispatcher,
            "workspace",
            "create",
            json!({"request": {"path": second_path.display().to_string()}}),
        )
        .await
        .unwrap();
        let first_id = first["workspace"]["workspaceId"]
            .as_str()
            .unwrap()
            .to_owned();
        let second_id = second["workspace"]["workspaceId"]
            .as_str()
            .unwrap()
            .to_owned();
        let order = invoke(
            &dispatcher,
            "workspace",
            "insertBefore",
            json!({"request": {"workspaceId": first_id, "beforeWorkspaceId": second_id}}),
        )
        .await
        .unwrap();
        assert_eq!(
            order["workspaceIds"],
            json!([first_id.clone(), second_id.clone()])
        );

        let conflict = invoke(
            &dispatcher,
            "workspace",
            "rename",
            json!({"request": {"workspaceId": second_id, "title": "first"}}),
        )
        .await
        .unwrap_err();
        assert_eq!(conflict.code, "workspace/name-conflict");

        for session_id in ["session-one", "session-two"] {
            backend
                .session_create(SessionCreateRequest {
                    workspace_id: Some(first_id.clone().into()),
                    cwd: None,
                    session_id: Some(session_id.into()),
                    agent_preset: None,
                })
                .await
                .unwrap();
        }
        let workspace = invoke(
            &dispatcher,
            "workspace",
            "insertSessionBefore",
            json!({"request": {"workspaceId": first_id, "sessionId": "session-one", "beforeSessionId": "session-two"}}),
        )
        .await
        .unwrap();
        assert_eq!(
            workspace["workspace"]["sessionIds"],
            json!(["session-one", "session-two"])
        );

        let deleted = invoke(
            &dispatcher,
            "workspace",
            "delete",
            json!({"request": {"workspaceId": second_id}}),
        )
        .await
        .unwrap();
        assert_eq!(deleted, json!({"deleted": true}));
        let missing = invoke(
            &dispatcher,
            "workspace",
            "delete",
            json!({"request": {"workspaceId": second_id}}),
        )
        .await
        .unwrap_err();
        assert_eq!(missing.code, "workspace/not-found");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn concurrent_create_reports_exactly_one_creator() {
        let root = labeled_root("create-race");
        let backend = browse_backend(&root.join("state"), None).await;
        let shared = root.join("shared");
        std::fs::create_dir(&shared).unwrap();
        let path = std::fs::canonicalize(shared).unwrap().display().to_string();
        let mut tasks = Vec::new();
        for _ in 0..12 {
            let backend = backend.clone();
            let path = path.clone();
            tasks.push(tokio::spawn(async move {
                backend
                    .workspace_create(WorkspaceCreateRequest { path })
                    .await
                    .unwrap()
            }));
        }
        let mut created = 0;
        let mut workspace_ids = HashSet::new();
        for task in tasks {
            let value = task.await.unwrap();
            if value["created"].as_bool().unwrap() {
                created += 1;
            }
            workspace_ids.insert(
                value["workspace"]["workspaceId"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
            );
        }
        assert_eq!(created, 1);
        assert_eq!(workspace_ids.len(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn browse_directory_picker_endpoints_are_composed_and_typed() {
        let root = labeled_root("picker");
        let backend = browse_backend(&root.join("state"), None).await;
        let dispatcher = compose_dispatcher_with_backend(backend);
        std::fs::create_dir(root.join("alpha")).unwrap();
        std::fs::create_dir(root.join(".hidden")).unwrap();
        std::fs::write(root.join("note.txt"), "not a directory").unwrap();

        let listing = invoke(
            &dispatcher,
            "directoryPicker",
            "list",
            json!({"path": root.display().to_string()}),
        )
        .await
        .unwrap();
        assert_eq!(listing["path"], json!(root.display().to_string()));
        let names = listing["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert!(names.contains(&"alpha"));
        assert!(names.contains(&".hidden"));
        assert!(!names.contains(&"note.txt"));

        let created = invoke(
            &dispatcher,
            "directoryPicker",
            "createDirectory",
            json!({"path": root.display().to_string(), "name": "fresh"}),
        )
        .await
        .unwrap();
        assert_eq!(created, json!(format!("{}/fresh", root.display())));
        assert!(root.join("fresh").is_dir());
        let duplicate = invoke(
            &dispatcher,
            "directoryPicker",
            "createDirectory",
            json!({"path": root.display().to_string(), "name": "fresh"}),
        )
        .await
        .unwrap_err();
        assert_eq!(duplicate.code, "directory-picker/exists");
        let unavailable = invoke(&dispatcher, "directoryPicker", "pick", json!({}))
            .await
            .unwrap_err();
        assert_eq!(unavailable.code, "directory-picker/unavailable");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn terminal_environment_and_session_list_use_projected_workspace_root() {
        let root = labeled_root("projected-terminal-root");
        let backend = browse_backend(&root.join("state"), None).await;
        let workspace_path = root.join("workspace");
        let moved_path = root.join("moved");
        std::fs::create_dir_all(&workspace_path).unwrap();
        std::fs::create_dir_all(&moved_path).unwrap();
        let workspace = backend
            .workspace_create(WorkspaceCreateRequest {
                path: workspace_path.display().to_string(),
            })
            .await
            .unwrap();
        let workspace_id = workspace["workspace"]["workspaceId"]
            .as_str()
            .unwrap()
            .to_owned();
        backend
            .session_create(SessionCreateRequest {
                workspace_id: Some(workspace_id.into()),
                cwd: None,
                session_id: Some("session-projected-root".into()),
                agent_preset: None,
            })
            .await
            .unwrap();
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        let initial = invoke(
            &dispatcher,
            "terminal",
            "environment",
            json!({"agentId": "session-projected-root"}),
        )
        .await
        .unwrap();
        let initial_expected = std::fs::canonicalize(&workspace_path)
            .unwrap()
            .display()
            .to_string();
        assert_eq!(initial["cwd"], json!(initial_expected));

        let moved = std::fs::canonicalize(&moved_path)
            .unwrap()
            .display()
            .to_string();
        backend
            .append_events(
                "session-projected-root",
                vec![event("workspace-root/change", 0, json!({ "cwd": moved })).unwrap()],
            )
            .await
            .unwrap();
        let environment = invoke(
            &dispatcher,
            "terminal",
            "environment",
            json!({"agentId": "session-projected-root"}),
        )
        .await
        .unwrap();
        let expected = std::fs::canonicalize(&moved_path)
            .unwrap()
            .display()
            .to_string();
        assert_eq!(environment["cwd"], json!(expected));

        let list = backend.session_list().await.unwrap();
        let row = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["sessionId"] == json!("session-projected-root"))
            .expect("session row");
        assert_eq!(
            row["projections"]["values"]["workingDirectory"],
            json!(expected)
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn session_create_validates_input_defaults_cwd_and_reuses_blank_named_session() {
        let root = labeled_root("session-create");
        let backend = browse_backend(&root.join("state"), None).await;
        let workspace_path = root.join("workspace");
        std::fs::create_dir_all(&workspace_path).unwrap();
        let workspace = backend
            .workspace_create(WorkspaceCreateRequest {
                path: workspace_path.display().to_string(),
            })
            .await
            .unwrap();
        let workspace_id = workspace["workspace"]["workspaceId"]
            .as_str()
            .unwrap()
            .to_owned();
        let error = backend
            .session_create(SessionCreateRequest {
                workspace_id: Some(workspace_id.clone().into()),
                cwd: Some(workspace_path.display().to_string()),
                session_id: None,
                agent_preset: None,
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, "gateway/bad-request");
        assert_eq!(
            error.message,
            "session.create accepts workspaceId or cwd, not both"
        );

        let defaulted = backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: None,
                session_id: Some("session-default-cwd".into()),
                agent_preset: None,
            })
            .await
            .unwrap();
        assert_eq!(defaulted["sessionId"], json!("session-default-cwd"));

        let request = SessionCreateRequest {
            workspace_id: Some(workspace_id.into()),
            cwd: None,
            session_id: Some("session-blank".into()),
            agent_preset: None,
        };
        let first = backend.session_create(request.clone()).await.unwrap();
        let second = backend.session_create(request).await.unwrap();
        assert_eq!(first["sessionId"], json!("session-blank"));
        assert_eq!(second, first);
        let sessions = backend.session_list().await.unwrap();
        assert_eq!(
            sessions["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|row| row["sessionId"] == json!("session-blank"))
                .count(),
            1
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn commands_execute_feedback_logs_oracle_lifecycle_and_feedback_event() {
        let (backend, session_id, root) = backend_with_session().await;
        let dispatcher = compose_dispatcher_with_backend(backend.clone());

        let executed = dispatcher
            .invoke(commands_request(
                "execute",
                json!({
                    "agentId": session_id,
                    "line": "/feedback focused lane proof",
                    "submittedAttachments": [],
                }),
            ))
            .await
            .expect("commands/execute dispatches");
        assert_eq!(executed["result"]["kind"], json!("success"));
        assert_eq!(
            executed["result"]["text"],
            json!(format!(
                "Feedback recorded for session {session_id}\nAnonymous user: anonymous."
            ))
        );
        assert!(executed["result"]["sourceEventSeq"].is_number());

        let (_header, events) = backend
            .read_session(&session_id)
            .await
            .expect("read session");
        let kinds = events
            .iter()
            .map(|event| event.kind.as_str())
            .collect::<Vec<_>>();
        assert!(
            kinds.contains(&"command/run"),
            "missing command/run: {kinds:?}"
        );
        assert!(
            kinds.contains(&"command/done"),
            "missing command/done: {kinds:?}"
        );
        assert!(
            kinds.contains(&"feedback"),
            "missing feedback event: {kinds:?}"
        );
        let feedback = events
            .iter()
            .find(|event| event.kind == "feedback")
            .expect("feedback event");
        assert_eq!(feedback.data["text"], json!("focused lane proof"));
        let done = events
            .iter()
            .find(|event| event.kind == "command/done")
            .expect("command done");
        assert_eq!(done.data["kind"], json!("success"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn commands_execute_export_permission_plan_and_goal_write_durable_state() {
        let (backend, session_id, root) = backend_with_session().await;
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        async fn execute(
            dispatcher: &TypertGatewayDispatcher,
            session_id: &str,
            line: &str,
        ) -> Value {
            dispatcher
                .invoke(commands_request(
                    "execute",
                    json!({
                        "agentId": session_id,
                        "line": line,
                        "submittedAttachments": [],
                    }),
                ))
                .await
                .expect("commands/execute dispatches")
        }

        let exported = execute(&dispatcher, &session_id, "/export").await;
        assert_eq!(exported["result"]["kind"], json!("success"));
        assert_eq!(
            exported["result"]["text"],
            json!("Session log download requested.")
        );
        let export_path = execute(&dispatcher, &session_id, "/export elsewhere.zip").await;
        assert_eq!(export_path["result"]["kind"], json!("error"));
        assert_eq!(
            export_path["result"]["text"],
            json!("The Web /export command does not accept a path.")
        );

        let permission = execute(&dispatcher, &session_id, "/permission danger-full-access").await;
        assert_eq!(permission["result"]["kind"], json!("success"));
        assert_eq!(
            permission["result"]["text"],
            json!("preset danger-full-access")
        );
        let unknown_permission = execute(&dispatcher, &session_id, "/permission impossible").await;
        assert_eq!(unknown_permission["result"]["kind"], json!("error"));

        let plan = execute(&dispatcher, &session_id, "/plan").await;
        assert_eq!(plan["result"]["kind"], json!("success"));
        assert_eq!(
            plan["result"]["text"],
            json!("Plan mode on. Use /plan off to leave.")
        );
        let plan_off = execute(&dispatcher, &session_id, "/plan off").await;
        assert_eq!(plan_off["result"]["kind"], json!("success"));
        assert_eq!(plan_off["result"]["text"], json!("Plan mode off."));

        let goal = execute(&dispatcher, &session_id, "/goal finish the migration lane").await;
        assert_eq!(goal["result"]["kind"], json!("success"));
        assert!(
            goal["result"]["text"]
                .as_str()
                .expect("goal text")
                .contains("Objective: finish the migration lane")
        );
        let paused = execute(&dispatcher, &session_id, "/goal pause").await;
        assert_eq!(paused["result"]["kind"], json!("success"));
        let resumed = execute(&dispatcher, &session_id, "/goal resume").await;
        assert_eq!(resumed["result"]["kind"], json!("success"));
        let cleared = execute(&dispatcher, &session_id, "/goal clear").await;
        assert_eq!(cleared["result"]["kind"], json!("success"));
        assert_eq!(cleared["result"]["text"], json!("Goal cleared."));

        let (_header, events) = backend
            .read_session(&session_id)
            .await
            .expect("read session");
        assert!(events.iter().any(|event| event.kind == "permission/preset"
            && event.data["preset"] == json!("danger-full-access")));
        assert!(events.iter().any(|event| event.kind == "sandbox/mode"
            && event.data["mode"] == json!("danger-full-access")));
        assert!(
            events
                .iter()
                .any(|event| event.kind == "approval/policy"
                    && event.data["policy"] == json!("never"))
        );
        let plan_events = events
            .iter()
            .filter(|event| event.kind == "plan/mode")
            .map(|event| event.data["active"].as_bool())
            .collect::<Vec<_>>();
        assert_eq!(plan_events, vec![Some(true), Some(false)]);
        let goal_changes = events
            .iter()
            .filter(|event| event.kind == "goal/change")
            .map(|event| event.data["operation"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            goal_changes,
            vec![Some("create"), Some("pause"), Some("resume"), Some("clear")]
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn native_file_tools_execute_read_write_edit_glob_and_grep() {
        let root =
            std::env::temp_dir().join(format!("dsh-native-file-tools-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test root");
        let registry = ToolRegistry::new();
        let cwd = root.to_string_lossy().to_string();
        let registrations =
            register_native_file_tools(&registry, &cwd).expect("register file tools");

        fn test_agent(cwd: &str) -> Arc<dsh_core_agent::Agent> {
            let header = dsh_core::session_header::SessionHeader {
                version: dsh_core::events::SESSION_FORMAT_VERSION,
                id: CoreSessionId::from("native-file-tool-agent"),
                created_at: 1_700_000_000_000,
                is_seeded: false,
                cwd: Some(cwd.to_owned()),
                parent_session: None,
                origin: None,
                delegation_depth: Some(0),
                agent_preset: None,
            };
            let session = dsh_core_session::units::u023a::LiveSession::new(header, vec![])
                .expect("live session");
            dsh_core_agent::Agent::compose(
                session,
                dsh_core_agent::units::u031b::AgentOptions::default(),
            )
            .expect("agent")
        }
        let agent = test_agent(&cwd);

        async fn execute_tool(
            registry: &ToolRegistry,
            agent: &Arc<dsh_core_agent::Agent>,
            name: &str,
            arguments: Value,
        ) -> dsh_core_tools::units::u022b::ToolExecutionResult {
            let mut input = dsh_core_tools::units::u022b::ToolExecutionInput::root(
                format!("call-{name}"),
                name,
                arguments,
                dsh_core_tools::units::u022b::ToolSignal::new(),
            );
            input.agent = Some(agent.clone());
            input.tool_set = Some(registry.resolve_for_agent(agent));
            registry.execute_input(input).await
        }

        let file = root.join("sample.txt");
        let file_wire = file.to_string_lossy().to_string();
        let write = execute_tool(
            &registry,
            &agent,
            "write",
            json!({"file_path":file_wire,"content":"alpha
beta
alpha tail
"}),
        )
        .await;
        assert!(!write.is_error, "write failed: {:?}", write.error);
        assert_eq!(
            write.value.as_ref().expect("write value")["operation"],
            json!("create")
        );

        let read = execute_tool(&registry, &agent, "read", json!({"file_path":file_wire})).await;
        assert!(!read.is_error, "read failed: {:?}", read.error);
        assert_eq!(
            read.value.as_ref().expect("read value")["totalLines"],
            json!(3)
        );

        let edit = execute_tool(
            &registry,
            &agent,
            "edit",
            json!({"file_path":file_wire,"old_string":"beta","new_string":"gamma"}),
        )
        .await;
        assert!(!edit.is_error, "edit failed: {:?}", edit.error);
        assert_eq!(
            std::fs::read_to_string(&file).expect("edited file"),
            "alpha
gamma
alpha tail
"
        );

        let glob = execute_tool(
            &registry,
            &agent,
            "glob",
            json!({"pattern":"*.txt","path":cwd}),
        )
        .await;
        assert!(!glob.is_error, "glob failed: {:?}", glob.error);
        assert!(
            glob.value.as_ref().expect("glob value")["paths"]
                .as_array()
                .expect("paths")
                .iter()
                .any(|path| path
                    .as_str()
                    .is_some_and(|path| path.ends_with("sample.txt")))
        );

        let grep = execute_tool(
            &registry,
            &agent,
            "grep",
            json!({"pattern":"gamma","path":file_wire}),
        )
        .await;
        assert!(!grep.is_error, "grep failed: {:?}", grep.error);
        let matches = grep.value.as_ref().expect("grep value")["matches"]
            .as_array()
            .expect("matches");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0]["lineNumber"], json!(2));

        drop(registrations);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn production_composition_exposes_file_upload_remote_endpoint() {
        let (backend, session_id, root) = backend_with_session().await;
        let dispatcher = compose_dispatcher_with_backend(backend);
        let uploaded = invoke(
            &dispatcher,
            "fileUploads",
            "upload",
            json!({
                "agentId": session_id,
                "request": {"data":"aGVsbG8=","name":"note.txt"},
            }),
        )
        .await
        .expect("file upload endpoint composes");
        assert!(
            uploaded["receiptId"]
                .as_str()
                .is_some_and(|id| !id.is_empty())
        );
        assert_eq!(uploaded["file"]["name"], json!("note.txt"));
        assert_eq!(uploaded["file"]["bytes"], json!(5));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn production_composition_exposes_jobs_rows_stream_and_kill_surface() {
        let (backend, session_id, root) = backend_with_session().await;
        let mut rows = backend
            .jobs_list_stream(
                api_jobs::JobListRequest {
                    session_id: session_id.clone(),
                },
                dsh_api_gateway::units::u001::types::CancelToken::new(),
            )
            .expect("jobs rows stream composes");
        let first = rows
            .next()
            .await
            .expect("initial rows frame")
            .expect("rows frame succeeds")
            .expect("rows frame value");
        assert_eq!(first["type"], json!("rows"));
        assert_eq!(first["jobs"], json!([]));

        let missing = backend
            .jobs_kill(api_jobs::JobKillRequest {
                session_id,
                job_id: "bash-missing".to_owned(),
            })
            .await
            .expect_err("unknown job remains a typed failure");
        assert_eq!(missing.code, "jobs/not-found");
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn composed_background_bash_job_starts_and_settles_through_local_registry() {
        let root = std::env::temp_dir().join(format!("dsh-native-bg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test root");
        let registry = ToolRegistry::new();
        let cwd = root.to_string_lossy().to_string();
        let agents = Arc::new(dsh_core_agent::LiveAgentRegistry::new());
        let jobs = Arc::new(
            JobsService::new(Default::default(), Some(agents), None).expect("jobs service"),
        );
        jobs.bind_agents();
        let controller = jobs.registry().attach_controller(None, "tool-jobs");
        let registration =
            register_native_bash_tool(&registry, &cwd, Some(jobs.clone())).expect("register bash");
        let result = registry
            .execute_input(dsh_core_tools::units::u022b::ToolExecutionInput::root(
                format!("call-{}", uuid::Uuid::new_v4()),
                "bash",
                json!({
                    "description":"run composed background job",
                    "command":"printf done",
                    "run_in_background":true,
                    "workdir":cwd,
                }),
                dsh_core_tools::units::u022b::ToolSignal::new(),
            ))
            .await;
        assert!(
            !result.is_error,
            "background bash failed: {:?}",
            result.error
        );
        let value = result.value.as_ref().expect("background value");
        assert_eq!(value["kind"], json!("background"));
        let job_id = value["jobId"].as_str().expect("job id").to_owned();
        let local_id = dsh_jobs_jobs_local::units::u039c::JobId::from(job_id.clone());
        let settled = jobs
            .registry()
            .wait(&local_id, 3_000.0, None)
            .await
            .expect("background job settles");
        assert!(matches!(
            settled.status,
            dsh_jobs_jobs_local::units::u039c::JobStatus::Completed
        ));
        let read = jobs
            .registry()
            .read_at(&local_id, 0, None)
            .expect("read job output");
        assert!(read.chunks.iter().any(|chunk| chunk.text.contains("done")));

        drop(registration);
        controller.dispose();
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn native_bash_executes_foreground_and_reports_uncomposed_background_loudly() {
        let root = std::env::temp_dir().join(format!("dsh-native-bash-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test root");
        let registry = ToolRegistry::new();
        let cwd = root.to_string_lossy().to_string();
        let registration = register_native_bash_tool(&registry, &cwd, None).expect("register bash");

        async fn bash(
            registry: &ToolRegistry,
            arguments: Value,
        ) -> dsh_core_tools::units::u022b::ToolExecutionResult {
            registry
                .execute_input(dsh_core_tools::units::u022b::ToolExecutionInput::root(
                    format!("call-{}", uuid::Uuid::new_v4()),
                    "bash",
                    arguments,
                    dsh_core_tools::units::u022b::ToolSignal::new(),
                ))
                .await
        }

        let foreground = bash(
            &registry,
            json!({
                "description":"write stdout and stderr",
                "command":"printf 'out'; printf 'err' >&2",
                "workdir":cwd,
            }),
        )
        .await;
        assert!(!foreground.is_error, "bash failed: {:?}", foreground.error);
        let value = foreground.value.as_ref().expect("bash value");
        assert_eq!(value["kind"], json!("foreground"));
        assert_eq!(value["exitCode"], json!(0));
        assert_eq!(value["timedOut"], json!(false));
        assert_eq!(value["stdout"]["text"], json!("out"));
        assert_eq!(value["stderr"]["text"], json!("err"));

        let timed_out = bash(
            &registry,
            json!({
                "description":"exercise foreground timeout",
                "command":"exec sleep 2",
                "timeoutMs":25,
                "workdir":cwd,
            }),
        )
        .await;
        assert!(
            !timed_out.is_error,
            "timeout result failed: {:?}",
            timed_out.error
        );
        let value = timed_out.value.as_ref().expect("timeout value");
        assert_eq!(value["timedOut"], json!(true));
        assert_eq!(value["exitCode"], Value::Null);

        let background = bash(
            &registry,
            json!({
                "description":"request unavailable background job",
                "command":"printf unavailable",
                "run_in_background":true,
                "workdir":cwd,
            }),
        )
        .await;
        assert!(background.is_error);
        let info = background
            .error
            .as_ref()
            .and_then(|error| error.info.as_ref())
            .expect("typed background failure");
        assert_eq!(info.name, "ToolContextUnavailableError");
        assert_eq!(info.code, "TOOL_CONTEXT_UNAVAILABLE");
        assert!(
            background
                .error
                .as_ref()
                .expect("background failure")
                .message
                .contains("background jobs unavailable")
        );

        drop(registration);
        let _ = std::fs::remove_dir_all(root);
    }

    struct CatalogAdapter;

    #[async_trait]
    impl dsh_llm_llm::units::u085c::runtime::LlmAdapter for CatalogAdapter {
        fn provider_info(
            &self,
            provider: &str,
        ) -> dsh_llm_llm::units::u085b::types::LlmProviderInfo {
            dsh_llm_llm::units::u085b::types::LlmProviderInfo {
                id: provider.to_owned(),
                name: "Fixture provider".into(),
            }
        }

        async fn list_models(
            &self,
            provider: &str,
        ) -> Result<
            Vec<dsh_llm_llm::units::u085b::types::LlmModelInfo>,
            dsh_llm_llm::units::u085c::error::LlmError,
        > {
            Ok(vec![dsh_llm_llm::units::u085b::types::LlmModelInfo {
                provider: provider.to_owned(),
                id: "fixture-model".into(),
                name: "Fixture model".into(),
                description: Some("Catalog fixture".into()),
                input_modalities: None,
                badge: Some(dsh_llm_llm::units::u085b::types::LlmModelBadge {
                    text: dsh_llm_llm::units::u085b::types::LocalizedText::Literal(
                        "fixture".into(),
                    ),
                    tone: dsh_llm_llm::units::u085b::types::LlmModelBadgeTone::Info,
                }),
            }])
        }

        fn stream(
            &self,
            _options: dsh_llm_llm::units::u085b::types::GenerateOptions,
        ) -> dsh_llm_llm::units::u085c::runtime::LlmStream {
            panic!("catalog test never streams")
        }
    }

    #[tokio::test]
    async fn model_catalog_reads_live_default_and_projects_real_provider_data() {
        let root = labeled_root("model-catalog-live-default");
        let backend = browse_backend(&root.join("state"), None).await;
        let llm = Arc::new(LlmRuntime::new());
        let adapter_handle = llm
            .register_adapter(&["fixture".into()], Arc::new(CatalogAdapter))
            .expect("fixture adapter registers");
        let default_model = Arc::new(
            dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig::new(
                "fixture", "alpha", None, None,
            )
            .expect("default model is valid"),
        );
        let dispatcher = compose_dispatcher_with_backend_and_llm(
            backend,
            Some(llm),
            Some(default_model.clone()),
        );

        let first = invoke(&dispatcher, "session", "modelCatalog", json!({}))
            .await
            .expect("first catalog succeeds");
        assert_eq!(first["default"]["model"], json!("alpha"));
        assert_eq!(first["routableProviders"], json!(["fixture"]));
        assert_eq!(first["groups"][0]["name"], json!("Fixture provider"));
        assert_eq!(
            first["groups"][0]["models"][0]["id"],
            json!("fixture-model")
        );
        assert_eq!(
            first["groups"][0]["models"][0]["badge"]["tone"],
            json!("info")
        );

        default_model
            .apply_volatile(dsh_core_agent_default_model::units::u041a::ModelSelection {
                provider: "fixture".into(),
                model: "beta".into(),
                reasoning_effort: Some("high".into()),
            })
            .expect("volatile default updates");
        let second = invoke(&dispatcher, "session", "modelCatalog", json!({}))
            .await
            .expect("second catalog succeeds");
        assert_eq!(second["default"]["model"], json!("beta"));
        assert_eq!(second["default"]["reasoningEffort"], json!("high"));

        drop(adapter_handle);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn discover_models_bridges_cancellation_and_uses_oracle_error_details() {
        let root = labeled_root("model-catalog-discovery");
        let backend = browse_backend(&root.join("state"), None).await;
        let llm = Arc::new(LlmRuntime::new());
        let saw_cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let discover: dsh_llm_llm::units::u085c::runtime::ModelDiscoveryFn = {
            let saw_cancelled = saw_cancelled.clone();
            Arc::new(move |_request, signal| {
                let saw_cancelled = saw_cancelled.clone();
                Box::pin(async move {
                    let cancelled = signal
                        .as_ref()
                        .map(|signal| signal.is_cancelled())
                        .unwrap_or(false);
                    saw_cancelled.store(cancelled, Ordering::SeqCst);
                    if cancelled {
                        return Ok(
                            Vec::<dsh_llm_llm::units::u085b::types::LlmDiscoveredModel>::new(),
                        );
                    }
                    Err(dsh_llm_llm::units::u085c::error::LlmError::new(
                        "discovery exploded",
                        "DISCOVERY",
                    ))
                })
            })
        };
        let discovery_handle = llm
            .register_model_discovery("fixture-settings", discover)
            .expect("discovery registers");
        let dispatcher = compose_dispatcher_with_backend_and_llm(backend, Some(llm), None);

        let cancelled = dispatcher
            .invoke(InvokeRemoteRequest {
                namespace: "llm".into(),
                method: "discoverModels".into(),
                args: object(json!({
                    "settingsNs": "fixture-settings",
                    "request": {"provider": "fixture"}
                })),
                uplink_window: None,
                peer: PeerScope::owner(),
                signal: Some(dsh_api_gateway::units::u001::types::CancelToken::cancelled(
                    "test cancellation",
                )),
            })
            .await
            .expect("cancelled discovery still reaches the registered discoverer");
        assert_eq!(cancelled, json!([]));
        assert!(saw_cancelled.load(Ordering::SeqCst));

        let without_base_url = dispatcher
            .invoke(InvokeRemoteRequest {
                namespace: "llm".into(),
                method: "discoverModels".into(),
                args: object(json!({
                    "settingsNs": "fixture-settings",
                    "request": {"provider": "fixture"}
                })),
                uplink_window: None,
                peer: PeerScope::owner(),
                signal: None,
            })
            .await
            .expect_err("discovery failure is projected");
        assert_eq!(without_base_url.code, "llm/model-discovery-rejected");
        assert_eq!(
            without_base_url.details,
            object(json!({"settingsNs": "fixture-settings"}))
        );

        let with_base_url = dispatcher
            .invoke(InvokeRemoteRequest {
                namespace: "llm".into(),
                method: "discoverModels".into(),
                args: object(json!({
                    "settingsNs": "fixture-settings",
                    "request": {"baseURL": "https://fixture.example/v1"}
                })),
                uplink_window: None,
                peer: PeerScope::owner(),
                signal: None,
            })
            .await
            .expect_err("discovery failure is projected");
        assert_eq!(
            with_base_url.details,
            object(json!({
                "settingsNs": "fixture-settings",
                "baseURL": "https://fixture.example/v1"
            }))
        );

        drop(discovery_handle);
        std::fs::remove_dir_all(root).unwrap();
    }
}
