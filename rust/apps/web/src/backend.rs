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
use dsh_api_session_controller::units::u002::catalog::{
    ConfigurableProviderSettings, CredentialsFacade, LlmModelListEntry, LlmRegistryFacade,
    LlmResolvedModel, LlmResolvedReasoning, SettingsFacade, build_model_catalog,
    has_provider_api_key,
};
use dsh_api_session_controller::units::u002::commands::{
    AgentDefaultModelFacade, CommandAgentResolver,
};
use dsh_api_session_controller::units::u002::composer::{
    ModelApiKeyResolver, TurnCompositionServices,
};
use dsh_api_session_controller::units::u002::live::{LiveAgentHost, StaticDefaultModel};
use dsh_api_session_controller::units::u002::wire::ModelSelection as AgentModelSelection;
use dsh_api_session_controller::units::u002::wire::{ModelReasoningEffort, ModelSelection};
use dsh_api_session_controller::units::u003::host::SessionCommandServing;
use dsh_api_session_controller::units::u003::wire::{
    AssistantStreamOutcome, LlmAttemptId, SESSION_SEARCH_RESULT_LIMIT,
    SESSION_SEARCH_SNIPPET_MAX_CODE_POINTS, SessionAddress, SessionAssistantStreamFrame,
    SessionControlBaseline, SessionControlFrame, SessionCreateRequest, SessionCreateValue,
    SessionFollowFrame, SessionFollowRequest, SessionId as WireSessionId, SessionListValue,
    SessionOpenWorkspacePathRequest, SessionOpenWorkspacePathValue, SessionProjectionBaseline,
    SessionProjectionChangeValue, SessionProjectionHints, SessionProjectionHintsKind,
    SessionProjectionsRequest, SessionProjectionsValue, SessionPromptRequest, SessionRenameRequest,
    SessionRenameValue, SessionSearchItem, SessionSearchRequest, SessionSearchValue,
    SessionSelectModelRequest, SessionSummary, SessionWireEvent, SessionWireHeader,
};
use dsh_api_session_controller::units::u003::wire::{
    OpenWorkspacePathAction, SessionAttachmentRequest, SessionForkRequest,
    SessionUpdateQueueRequest,
};
use dsh_api_session_controller::units::u010b::web_controller::{
    WebController, WebEventNotification, WebEventReceiver, WebHistoryController,
    WebObservationSource, WebSessionObservation,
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
use dsh_boot_plugin_manager::units::u094b::manager::{
    OfficialCatalogFacade, PluginManager, PluginManagerConfig, PluginManagerRemoteNamespace,
    RustOfficialCatalog,
};
use dsh_boot_plugin_manager::units::u094c::types::PluginFiberPhase as ManagerFiberPhase;
use dsh_client_shortcuts::units::u144a::{
    ShortcutPlatform, parse_shortcut_definitions, parse_shortcut_edit,
};
use dsh_core::events::EventEnvelope;
use dsh_core::ids::{SessionId as CoreSessionId, SessionSeq};
use dsh_core::session_header::{SessionHeader as CoreSessionHeader, find_inherited_event_count};
use dsh_core_agent_loop::{AssistantEventType, AssistantFrame, AssistantSettlement, AttemptId};
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput, SessionEventPublication};
use dsh_core_tools::units::u022a::{ToolRegistration, ToolRegistry};
use dsh_core_tools::units::u022b::{ContentBlock, DefineToolOptions, HarnessError, define_tool};
use dsh_credentials_credentials::units::u007a::{CredentialProvider as _, CredentialRef};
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
use dsh_interaction_commands::units::u007c::{CommandRuntime, ScopeKey};
use dsh_llm_llm::units::u085b::types::LlmModelDiscoveryRequest;
use dsh_llm_llm::units::u085c::runtime::{LlmRuntime, VolatileSettingsSink};
use dsh_session_session_persistence::{
    SessionPersistence, SessionPersistenceRuntime, SessionPersistenceRuntimeError,
};
use dsh_session_session_persistence_jsonl::JsonlCompression;
use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;
use dsh_session_session_projection::integration::{SessionProjectionRuntime, projection_event};
use dsh_session_session_projection::units::u038a::{ProjectionEvent, ProjectionSession};
use dsh_session_session_title::units::u037c::normalize::normalize_session_title;
use dsh_util_native_command::units::u082c::{
    NativeCommandSignal, PathOpenerInternals, open_native_associated_path,
    open_native_file_application, reveal_native_path,
};
use dsh_web_web::units::u109b::{ProviderRegistration, WebRuntime, WebRuntimeConfig};
use dsh_web_web_fetch_http::units::u112c::{HttpFetch, Limits as HttpFetchLimits};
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
use crate::workspace_files::{
    ByteReadOptions, PageRange, WorkspaceFileScopeWire, WorkspaceFilesConfig, WorkspaceFilesHost,
};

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

fn session_wire_failure(
    error: RemoteFailure,
) -> dsh_api_session_controller::units::u003::wire::RemoteFailure {
    dsh_api_session_controller::units::u003::wire::RemoteFailure::new(
        error.code,
        error.message,
        Value::Object(error.details),
    )
}

/// Convert one `u002` catalog/controller failure into the gateway failure
/// shape. The details contract is the same object-only Remote wire shape as
/// `serving_failure`.
fn session_controller_failure(
    error: dsh_api_session_controller::units::u002::error::RemoteError,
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

/// Admit one broadcast event to a follower at its contiguous durable cursor.
/// This is the oracle `eventItem` rule: already-covered events are dropped,
/// the exact next sequence is emitted once, and a gap is a loud protocol
/// failure rather than silent history loss.
fn admit_follow_event(
    event: SessionWireEvent,
    next_required: &mut i64,
) -> Result<Option<SessionWireEvent>, RemoteFailure> {
    if event.seq < *next_required {
        return Ok(None);
    }
    if event.seq != *next_required {
        return Err(failure(
            "gateway/internal",
            format!("session event stream skipped seq {}", *next_required),
        ));
    }
    *next_required = event.seq + 1;
    Ok(Some(event))
}

/// Admit one ordered fanout notification. A materialization notification
/// expands only the constructor-era events not covered by this follower's
/// opening cursor; ordinary live events use the same contiguous rule directly.
fn admit_follow_item(
    item: SessionFanoutItem,
    next_required: &mut i64,
) -> Result<Vec<SessionWireEvent>, RemoteFailure> {
    match item {
        SessionFanoutItem::Event(event) => Ok(admit_follow_event(event, next_required)?
            .into_iter()
            .collect()),
        SessionFanoutItem::Created { session, end } => {
            let start = usize::try_from(*next_required).map_err(|_| {
                failure(
                    "gateway/internal",
                    format!("session event stream skipped seq {}", *next_required),
                )
            })?;
            if end <= start {
                return Ok(Vec::new());
            }
            let mut emitted = Vec::new();
            for envelope in session.events_from(start, end - start) {
                if let Some(event) = admit_follow_event(wire_event(&envelope), next_required)? {
                    emitted.push(event);
                }
            }
            Ok(emitted)
        }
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

pub(crate) fn workspace_view(
    workspace: &dsh_workspace_workspace::units::u036b::Workspace,
) -> WorkspaceView {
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

fn register_unary_void(
    dispatcher: &mut TypertGatewayDispatcher,
    namespace: &str,
    method: &str,
    parameters: Vec<&str>,
    function: UnitHandlerFn,
) {
    let mut descriptor = descriptor(namespace, method, parameters, false);
    descriptor.result = TypertCodec::Void;
    dispatcher.register(RegisteredRemoteMethod {
        descriptor,
        resources: Vec::new(),
        handler: Arc::new(UnaryHandler { function }),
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
        sink: broadcast::Sender<(String, u64)>,
        io: Arc<AsyncMutex<()>>,
    ) -> Self {
        let task = tokio::spawn(async move {
            watch_settings_file(file, state, events, sink, io).await;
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
    changes: broadcast::Sender<(String, u64)>,
    io: Arc<AsyncMutex<()>>,
    _watch: Arc<SettingsFileWatch>,
}

fn settings_defaults() -> Value {
    let mut defaults = json!({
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
        "agent-loop": {"maxParallelToolCalls": 10},
        "subagent": {"maxDepth": 1, "maxActiveSubagents": 8},
        "subagent-model-selection-settings": {"enabled": false, "allowedModels": []},
        "web": {},
        "web-deepseek-api": {"count": 10, "searchRequestsPerSecond": 5, "sendOriginalQuestion": true, "searchBilling": "auto", "fetchBilling": "auto"},
        "web-search-deepseek": {"apiKeyEnv": "DEEPSEEK_API_KEY", "model": "deepseek-v4-flash", "apiVersion": "2023-06-01", "maxTokens": 4096, "maxUses": 5},
    });
    let shell = if cfg!(windows) {
        "pwsh-sandbox"
    } else {
        "bash-sandbox"
    };
    defaults.as_object_mut().expect("defaults object").insert(
        shell.to_owned(),
        json!({"timeoutMs": 120000, "maxTimeoutMs": 600000, "maxOutputBytes": 64000, "maxSpillBytes": 67108864, "graceMs": 3000}),
    );
    defaults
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
    sink: &broadcast::Sender<(String, u64)>,
    changes: Vec<(String, u64)>,
) {
    // Volatile-composition subscribers are level-triggered: they re-read the
    // current section on any wake, so a lagged or absent receiver loses
    // nothing and the bounded channel never backpressures a write.
    for (ns, revision) in &changes {
        let _ = sink.send((ns.clone(), *revision));
    }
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
    sink: broadcast::Sender<(String, u64)>,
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
        publish_settings_changes(&events, &sink, changes);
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
        // Bounded committed-change fan-out: 64 namespace revisions covers a
        // whole-document generation several times over, and level-triggered
        // subscribers re-read current state after a lag rather than losing it.
        let (changes, _) = broadcast::channel(64);
        let io = Arc::new(AsyncMutex::new(()));
        let watch = Arc::new(SettingsFileWatch::spawn(
            file.clone(),
            state.clone(),
            events.clone(),
            changes.clone(),
            io.clone(),
        ));
        let backend = Self {
            file,
            state,
            events,
            changes,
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
        // Oracle write semantics: the change is produced against a detached
        // section and committed only when every edit succeeds — a rejected
        // write never leaves partial values in the visible document — and the
        // revision clock advances only when the stored value actually changes,
        // so a no-op write emits no `settings/document-updated` and a reader
        // holding the current revision may still write after one.
        let changed = {
            let mut rows = self.state.lock().expect("settings state poisoned");
            let row = rows
                .as_object_mut()
                .ok_or_else(|| internal("invalid settings store"))?
                .get_mut(&ns)
                .ok_or_else(|| {
                    RemoteFailure::with_details(
                        "settings/rejected",
                        format!("No configurable plugin entry \"{ns}\""),
                        json!({"ns": ns})
                            .as_object()
                            .expect("details object")
                            .clone(),
                    )
                })?;
            let revision = row.get("revision").and_then(Value::as_u64).unwrap_or(0);
            if let Some(expected) = expected {
                if expected != revision {
                    return Err(RemoteFailure::with_details(
                        "settings/conflict",
                        format!(
                            "settings namespace \"{ns}\" changed since it was read (expected revision {expected}, now {revision})"
                        ),
                        json!({"ns": ns, "expected": expected, "actual": revision})
                            .as_object()
                            .expect("details object")
                            .clone(),
                    ));
                }
            }
            let before = row
                .get("value")
                .cloned()
                .ok_or_else(|| internal("invalid settings namespace"))?;
            let mut next = before.clone();
            change(&mut next).map_err(|error| {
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
            if next == before {
                false
            } else {
                row["value"] = next;
                row["revision"] = json!(advanced_revision(revision));
                true
            }
        };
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
        if !changed {
            return Ok(Self::namespace_row(&namespace, &value, revision));
        }
        self.persist_unlocked().await?;
        publish_settings_changes(
            &self.events,
            &self.changes,
            vec![(namespace.clone(), revision)],
        );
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
        let base_ns = ns.clone();
        self.write(ns, expected, move |value| {
            if !replacement.is_object() {
                return Err(bad_request("settings section must be an object"));
            }
            // Oracle `replace` resets live form fields onto the inherited
            // entry config rather than erasing that ordinary configuration.
            // This backend's inherited layer is the composed namespace default;
            // profile/plugin schema layering beyond that is a documented gap.
            let mut merged = settings_namespace_base(&base_ns);
            merge_json(&mut merged, replacement);
            *value = merged;
            Ok(())
        })
        .await
    }

    pub(crate) async fn mutate(
        &self,
        ns: String,
        ops: Value,
        expected: Option<u64>,
    ) -> Result<Value, RemoteFailure> {
        let base_ns = ns.clone();
        self.write(ns, expected, move |value| {
            let Some(ops) = ops.as_array() else {
                return Err(bad_request("settings ops must be an array"));
            };
            // Apply the batch to one detached section and commit it only after
            // every operation succeeds, matching the oracle's in-memory reduce
            // before the provider write. The input document is already bounded
            // by the unary body and settings-document byte limits; no cache or
            // intermediate outlives this call.
            let base = settings_namespace_base(&base_ns);
            let mut next = value.clone();
            for op in ops {
                let effective_op = oracle_effective_settings_op(&next, &base, op);
                next = apply_settings_path_op(&next, &effective_op)?;
            }
            *value = next;
            Ok(())
        })
        .await
    }
}

fn settings_namespace_base(ns: &str) -> Value {
    settings_defaults()
        .as_object()
        .and_then(|defaults| defaults.get(ns))
        .cloned()
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn settings_member<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    match node {
        Value::Object(object) => object.get(key),
        Value::Array(array) => {
            if key.bytes().all(|byte| byte.is_ascii_digit())
                && !key.is_empty()
                && (key == "0" || !key.starts_with('0'))
            {
                key.parse::<usize>().ok().and_then(|index| array.get(index))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn settings_path_value<'a>(mut node: &'a Value, path: &[&str]) -> Option<&'a Value> {
    for key in path {
        node = settings_member(node, key)?;
    }
    Some(node)
}

fn oracle_effective_settings_op(current: &Value, base: &Value, op: &Value) -> Value {
    if op.get("op").and_then(Value::as_str) != Some("unset") {
        return op.clone();
    }
    let Ok(path) = settings_path_segments(op) else {
        return op.clone();
    };
    let parent_path = &path[..path.len().saturating_sub(1)];
    if settings_path_value(current, parent_path).is_some_and(Value::is_array) {
        return op.clone();
    }
    let Some(inherited) = settings_path_value(base, &path).cloned() else {
        return op.clone();
    };
    json!({"op":"set","path":path,"value":inherited})
}

fn settings_path_segments<'a>(op: &'a Value) -> Result<Vec<&'a str>, RemoteFailure> {
    op.get("path")
        .and_then(Value::as_array)
        .and_then(|path| path.iter().map(Value::as_str).collect::<Option<Vec<_>>>())
        .ok_or_else(|| bad_request("invalid settings path"))
}

fn edit_settings_path(
    input: Option<&Value>,
    path: &[&str],
    op: &Value,
) -> Result<Option<Value>, RemoteFailure> {
    let Some((head, rest)) = path.split_first() else {
        return match op.get("op").and_then(Value::as_str) {
            Some("set") => Ok(Some(op.get("value").cloned().unwrap_or(Value::Null))),
            Some("unset") => Ok(None),
            _ => Err(bad_request("invalid settings operation")),
        };
    };
    if let Some(Value::Array(array)) = input {
        let index = (!head.is_empty()
            && head.bytes().all(|byte| byte.is_ascii_digit())
            && (*head == "0" || !head.starts_with('0')))
        .then(|| head.parse::<usize>().ok())
        .flatten()
        .ok_or_else(|| bad_request(format!("Config array index \"{head}\" is out of range")))?;
        if index > array.len()
            || (index == array.len()
                && (!rest.is_empty() || op.get("op").and_then(Value::as_str) == Some("unset")))
        {
            return Err(bad_request(format!(
                "Config array index \"{head}\" is out of range"
            )));
        }
        let mut result = array.clone();
        if rest.is_empty() && op.get("op").and_then(Value::as_str) == Some("unset") {
            result.remove(index);
        } else {
            let child = edit_settings_path(result.get(index), rest, op)?
                .ok_or_else(|| bad_request("Config array entries cannot be undefined"))?;
            if index == result.len() {
                result.push(child);
            } else {
                result[index] = child;
            }
        }
        return Ok(Some(Value::Array(result)));
    }

    let mut result = match input {
        Some(Value::Object(object)) => object.clone(),
        _ => serde_json::Map::new(),
    };
    let child = edit_settings_path(result.get(*head), rest, op)?;
    match child {
        Some(child) => result.insert((*head).to_owned(), child),
        None => result.remove(*head),
    };
    Ok(Some(Value::Object(result)))
}

fn apply_settings_path_op(section: &Value, op: &Value) -> Result<Value, RemoteFailure> {
    let path = settings_path_segments(op)?;
    let result = edit_settings_path(Some(section), &path, op)?;
    match result {
        Some(value @ Value::Object(_)) => Ok(value),
        _ => Err(bad_request("Config root must be a plain object")),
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
    events: Arc<SyncMutex<Option<RemoteEventBroker>>>,
    /// Serializes provider writes with their event projection. The store's
    /// broadcast is process-wide; without this edge two concurrent Remote
    /// writers could each forward the other's commit and duplicate exactly-once
    /// invalidations. No task, cache, or unbounded queue is retained here.
    write_serialization: Arc<AsyncMutex<()>>,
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
            events: Arc::new(SyncMutex::new(None)),
            write_serialization: Arc::new(AsyncMutex::new(())),
        })
    }

    fn set_event_broker(&self, broker: RemoteEventBroker) {
        *self.events.lock().expect("credential events poisoned") = Some(broker);
    }

    /// Forward every committed credential-store change observed by this write
    /// generation. The broadcast receiver is created before the write so the
    /// commit cannot be missed; it is dropped with the call, and lagging marks
    /// the write generation lossy rather than fabricating a replay.
    fn publish_store_events(
        &self,
        receiver: &mut tokio::sync::broadcast::Receiver<
            dsh_credentials_credentials_local::units::u005b::CredentialStoreEvent,
        >,
    ) {
        use dsh_credentials_credentials_local::units::u005b::CredentialStoreEvent;
        let broker = self
            .events
            .lock()
            .expect("credential events poisoned")
            .clone();
        let Some(broker) = broker else {
            return;
        };
        loop {
            match receiver.try_recv() {
                Ok(CredentialStoreEvent::ReferenceUpdated(reference)) => broker
                    .publish_notification(
                        "credentials/reference-updated",
                        vec![json!(reference.to_string())],
                    ),
                Ok(CredentialStoreEvent::RecordUpdated(key)) => broker.publish_notification(
                    "credentials/record-updated",
                    vec![json!(key.to_string())],
                ),
                Err(tokio::sync::broadcast::error::TryRecvError::Empty) => break,
                Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {
                    tracing::warn!(
                        "credential event projection lagged; clients refresh on the next committed change"
                    );
                    break;
                }
                Err(tokio::sync::broadcast::error::TryRecvError::Closed) => break,
            }
        }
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
        let _write = self.write_serialization.lock().await;
        let mut store_events = self.provider.subscribe();
        self.provider
            .set(&reference, value)
            .await
            .map_err(|error| error.to_string())?;
        self.publish_store_events(&mut store_events);
        Ok(())
    }

    async fn unset(&self, reference: &str) -> Result<(), String> {
        let reference = CredentialRef::new(reference).map_err(|error| error.to_string())?;
        let _write = self.write_serialization.lock().await;
        let mut store_events = self.provider.subscribe();
        self.provider
            .unset(&reference)
            .await
            .map_err(|error| error.to_string())?;
        self.publish_store_events(&mut store_events);
        Ok(())
    }
}

/// Redacted settings projection used by the oracle catalog credential probe.
/// Values are read from the canonical settings rows; no namespace snapshots or
/// probe results are cached.
struct CatalogSettingsFacade {
    settings: SettingsBackend,
}

impl SettingsFacade for CatalogSettingsFacade {
    fn describe_redacted(&self) -> Vec<(String, Value)> {
        self.settings
            .state
            .lock()
            .expect("settings state poisoned")
            .as_object()
            .into_iter()
            .flatten()
            .map(|(ns, row)| (ns.clone(), row.get("value").cloned().unwrap_or(Value::Null)))
            .collect()
    }
}

/// Credential-existence projection used by the oracle catalog credential probe.
struct CatalogCredentialsFacade {
    credentials: CredentialsBackend,
}

#[async_trait]
impl CredentialsFacade for CatalogCredentialsFacade {
    async fn configured(&self, credential_ref: &str) -> Result<bool, String> {
        let reference = CredentialRef::new(credential_ref).map_err(|error| error.to_string())?;
        self.credentials
            .provider
            .describe(&reference)
            .await
            .map(|info| info.configured)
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
            workspace_file_max_entries: 2_000,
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

struct ScopedNativeCancellation {
    token: NativeCommandSignal,
    forward_task: tokio::task::JoinHandle<()>,
}

impl Drop for ScopedNativeCancellation {
    fn drop(&mut self) {
        self.forward_task.abort();
        self.token.abort();
    }
}

fn native_cancellation(
    signal: &dsh_api_gateway::units::u001::types::CancelToken,
) -> ScopedNativeCancellation {
    let token = NativeCommandSignal::new();
    if signal.is_cancelled() {
        token.abort_with_reason(
            signal
                .reason()
                .unwrap_or_else(|| "This operation was aborted".into()),
        );
    }
    let forwarded = token.clone();
    let gateway = signal.clone();
    let forward_task = tokio::spawn(async move {
        gateway.wait().await;
        forwarded.abort_with_reason(
            gateway
                .reason()
                .unwrap_or_else(|| "This operation was aborted".into()),
        );
    });
    ScopedNativeCancellation {
        token,
        forward_task,
    }
}

/// Lexically normalize one absolute Host path with `node:path.resolve`-style
/// dot-segment behavior. Canonical identity is proved separately; this step
/// deliberately does not resolve symlinks.
fn lexical_absolute_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            std::path::Component::RootDir => normalized.push(component.as_os_str()),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                let _ = normalized.pop();
            }
            std::path::Component::Normal(part) => normalized.push(part),
        }
    }
    normalized
}

/// Canonicalize the deepest existing ancestor and append missing trailing
/// components, matching the local filesystem target-resolution contract for
/// paths that may not exist yet.
fn canonicalize_preserving_missing(path: &Path) -> std::io::Result<PathBuf> {
    let mut missing = Vec::new();
    let mut ancestor = path;
    loop {
        match std::fs::canonicalize(ancestor) {
            Ok(mut canonical) => {
                if !missing.is_empty() && !canonical.is_dir() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::NotADirectory,
                        "missing path traverses a non-directory",
                    ));
                }
                for part in missing.iter().rev() {
                    canonical.push(part);
                }
                return Ok(canonical);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if ancestor.ends_with("..") {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "parent traversal crosses a missing directory",
                    ));
                }
                let Some((name, parent)) = ancestor.file_name().zip(ancestor.parent()) else {
                    return Err(error);
                };
                missing.push(name.to_os_string());
                ancestor = parent;
            }
            Err(error) => return Err(error),
        }
    }
}

/// Resolve and prove that one input denotes an unchanged Host path. The oracle
/// compares the lexical `node:path.resolve` result against the canonical process
/// path; symlinked or otherwise mapped paths are rejected.
fn verify_workspace_host_path(cwd: &str, input: &str) -> Result<String, RemoteFailure> {
    let input = Path::new(input);
    let absolute = if input.is_absolute() {
        input.to_path_buf()
    } else {
        Path::new(cwd).join(input)
    };
    let host_path = lexical_absolute_path(&absolute);
    let process_path = canonicalize_preserving_missing(&host_path)
        .map_err(|_error| internal("path open failed"))?;
    if process_path != host_path {
        return Err(bad_request("Path has no verified Host path"));
    }
    Ok(host_path.to_string_lossy().into_owned())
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
    script: PathBuf,
    stdout: PathBuf,
    stderr: PathBuf,
}

impl BashTempFiles {
    fn create() -> Result<(Self, std::fs::File, std::fs::File), HarnessError> {
        let id = uuid::Uuid::new_v4();
        let root = std::env::temp_dir();
        let files = Self {
            script: root.join(format!("dsh-bash-{id}.sh")),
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
        const CAP: usize = 64 * 1024;
        let bytes = std::fs::read(path).unwrap_or_default();
        let truncated = bytes.len() > CAP;
        (
            String::from_utf8_lossy(&bytes[..bytes.len().min(CAP)]).into_owned(),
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
        let _ = std::fs::remove_file(&self.script);
        let _ = std::fs::remove_file(&self.stdout);
        let _ = std::fs::remove_file(&self.stderr);
    }
}

fn register_native_bash_tool(registry: &ToolRegistry) -> Result<ToolRegistration, String> {
    let definition = define_tool(DefineToolOptions {
        name: "bash".into(),
        description: "Run a bash command in the shell and return its output.".into(),
        parameters: json!({
            "description": {"type":"string","required":true,"description":"Clear, concise description of what this command does in active voice, 5-10 words."},
            "command": {"type":"string","required":true,"description":"The bash command to execute."},
            "timeoutMs": {"type":"number","description":"Timeout in milliseconds."}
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
        execute: Arc::new(|args, exec| {
            Box::pin(async move {
                let command = args
                    .get("command")
                    .and_then(Value::as_str)
                    .ok_or_else(|| HarnessError::type_error("bash command must be a string"))?
                    .to_owned();
                let timeout_ms = args
                    .get("timeoutMs")
                    .and_then(Value::as_f64)
                    .unwrap_or(120_000.0)
                    .max(1.0);
                if exec.signal().aborted() {
                    return Err(HarnessError::abort(
                        "tool call aborted before dispatch",
                        "ABORTED_BEFORE_DISPATCH",
                    ));
                }
                let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
                let (files, stdout_file, stderr_file) = BashTempFiles::create()?;
                std::fs::write(&files.script, &command).map_err(|error| {
                    HarnessError::type_error(format!("bash script file failed: {error}"))
                })?;
                let mut process = tokio::process::Command::new("/bin/bash");
                process
                    .arg(&files.script)
                    .current_dir(&cwd)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::from(stdout_file))
                    .stderr(std::process::Stdio::from(stderr_file))
                    .kill_on_drop(true);
                let child = process.spawn().map_err(|error| {
                    HarnessError::named(
                        "ShellExecutionError",
                        format!("failed to spawn bash: {error}"),
                        "SPAWN_FAILED",
                    )
                })?;
                let wait = child.wait_with_output();
                let output = match tokio::time::timeout(
                    Duration::from_millis(timeout_ms as u64),
                    wait,
                )
                .await
                {
                    Ok(Ok(output)) => output,
                    Ok(Err(error)) => {
                        return Err(HarnessError::named(
                            "ShellExecutionError",
                            format!("bash execution failed: {error}"),
                            "EXECUTION_FAILED",
                        ));
                    }
                    Err(_) => {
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
                let code = output.status.code();
                #[cfg(unix)]
                let signal = {
                    use std::os::unix::process::ExitStatusExt;
                    output.status.signal().map(|signal| signal.to_string())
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
        }),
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

/// Ordered per-Session history notification. `Created` carries the exact
/// materialization cut so a follower can fill constructor/seed events that
/// never publish individually, mirroring the oracle EventListener adaptation.
#[derive(Clone)]
enum SessionFanoutItem {
    Event(SessionWireEvent),
    Created {
        session: dsh_core_session::units::u023a::LiveSession,
        end: usize,
    },
}

/// Per-session bounded fanout hub. Channels exist only while requested by a
/// follower or while that follower's receivers are alive; an empty channel is
/// removed instead of accumulating events for a Session no client follows.
/// Each ring is bounded, so a stalled client terminates loudly with `Lagged`
/// rather than turning durable event fanout into unbounded host memory.
struct SessionEventFanoutHub {
    capacity: usize,
    channels: SyncMutex<HashMap<String, broadcast::Sender<SessionFanoutItem>>>,
}

impl SessionEventFanoutHub {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            channels: SyncMutex::new(HashMap::new()),
        }
    }

    fn subscribe(self: &Arc<Self>, session_id: &str) -> SessionFanoutSubscription {
        let receiver = self
            .channels
            .lock()
            .expect("session fanout channels poisoned")
            .entry(session_id.to_owned())
            .or_insert_with(|| broadcast::channel(self.capacity).0)
            .subscribe();
        SessionFanoutSubscription {
            receiver: Some(receiver),
            hub: self.clone(),
            session_id: session_id.to_owned(),
        }
    }

    fn remove_empty_channel(&self, session_id: &str) {
        let mut channels = self
            .channels
            .lock()
            .expect("session fanout channels poisoned");
        if channels
            .get(session_id)
            .is_some_and(|sender| sender.receiver_count() == 0)
        {
            channels.remove(session_id);
        }
    }

    fn publish(&self, session_id: &str, item: SessionFanoutItem) {
        let mut channels = self
            .channels
            .lock()
            .expect("session fanout channels poisoned");
        let Some(sender) = channels.get(session_id) else {
            return;
        };
        if sender.receiver_count() == 0 {
            channels.remove(session_id);
            return;
        }
        let _ = sender.send(item);
    }
}

/// RAII follower subscription. Dropping it first drops the receiver cursor and
/// then removes the per-Session ring when that was the last follower, so a
/// closed client cannot retain construction snapshots or committed events.
struct SessionFanoutSubscription {
    receiver: Option<broadcast::Receiver<SessionFanoutItem>>,
    hub: Arc<SessionEventFanoutHub>,
    session_id: String,
}

impl SessionFanoutSubscription {
    fn receiver_mut(&mut self) -> &mut broadcast::Receiver<SessionFanoutItem> {
        self.receiver
            .as_mut()
            .expect("fanout subscription receiver exists while subscribed")
    }
}

impl Drop for SessionFanoutSubscription {
    fn drop(&mut self) {
        drop(self.receiver.take());
        self.hub.remove_empty_channel(&self.session_id);
    }
}

/// Bridge the oracle `session/event` store publication into the browser
/// host's per-session fanout hub. One host-level listener is registered before
/// any Session can materialize, so followers no longer depend on endpoint code
/// remembering to attach a per-object observer before a commit.
struct SessionEventFanoutPlugin {
    plane: Arc<dsh_cordis::EventPlane>,
    hub: Arc<SessionEventFanoutHub>,
}

#[dsh_prelude::async_trait]
impl dsh_cordis::Plugin for SessionEventFanoutPlugin {
    fn name(&self) -> &'static str {
        "browser-session-event-fanout"
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
        let hub = self.hub.clone();
        self.plane
            .event::<SessionEventPublication>("session/event")
            .on(ctx, false, move |publication: &SessionEventPublication| {
                // Sends are synchronous at the Session commit point and each
                // follower owns an independent receiver cursor, preserving the
                // oracle's registration-order fanout without cross-client
                // starvation. The hub bounds and drops inactive rings as
                // documented at its definition.
                hub.publish(
                    publication.session.id().as_str(),
                    SessionFanoutItem::Event(wire_event(&publication.event)),
                );
                Ok(())
            })?;
        let hub = self.hub.clone();
        self.plane
            .event::<dsh_core_session::units::u023a::LiveSession>("session/created")
            .on(
                ctx,
                false,
                move |session: &dsh_core_session::units::u023a::LiveSession| {
                    // Capture the materialization cut synchronously. Seed and
                    // constructor-era events preceding this cut never publish
                    // individually; each follower slices only the part after its
                    // opening cursor when it drains this ordered notification.
                    hub.publish(
                        session.id().as_str(),
                        SessionFanoutItem::Created {
                            session: session.clone(),
                            end: session.len(),
                        },
                    );
                    Ok(())
                },
            )?;
        Ok(())
    }
}

/// Owns the fanout listener activation for the backend lifetime.
struct SessionEventFanoutRuntime {
    runtime: Option<dsh_cordis::Runtime>,
}

impl Drop for SessionEventFanoutRuntime {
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

struct ProviderChangeSubscription {
    unsubscribe: Option<Box<dyn FnOnce() + Send>>,
}

impl Drop for ProviderChangeSubscription {
    fn drop(&mut self) {
        if let Some(unsubscribe) = self.unsubscribe.take() {
            unsubscribe();
        }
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
    session_events: Arc<SessionEventFanoutHub>,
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
    default_model: AgentModelSelection,
    default_model_service: Arc<crate::command_plane::SettingsDefaultModel>,
    /// Exact executable model route composed at open time. The
    /// `session/modelCatalog` projection reports exactly this route's
    /// provider group when no fuller LLM runtime is wired, so the picker
    /// never advertises a model the turn pipeline cannot serve.
    model_route: crate::command_plane::ComposedModelRoute,
    _session_event_fanout: SessionEventFanoutRuntime,
    remote_events: Arc<SyncMutex<Option<RemoteEventBroker>>>,
    account: AccountBackend,
    settings: SettingsBackend,
    shortcuts: BrowserShortcutsBackend,
    credentials: CredentialsBackend,
    web_runtime: Arc<WebRuntime>,
    web_provider_subscription: SyncMutex<Option<ProviderChangeSubscription>>,
    home: String,
    cwd: String,
    volatile_bridges: SyncMutex<Vec<VolatileSettingsBridgeGuard>>,
    _builtin_tool_registrations: Vec<ToolRegistration>,
    _web_fetch_registration: ProviderRegistration,
    _legacy_runtime: Option<LegacyToolingRuntime>,
}

/// RAII owner of one volatile settings bridge task. Aborts the task on drop,
/// so a disposed backend never leaves a subscriber running.
pub struct VolatileSettingsBridgeGuard {
    task: tokio::task::JoinHandle<()>,
}

impl Drop for VolatileSettingsBridgeGuard {
    fn drop(&mut self) {
        self.task.abort();
    }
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

/// Per-follower committed-event queue. The broadcast hub is already bounded at
/// 1024 entries; this per-connection bound caps follower memory and converts
/// overflow into a loud stream failure rather than a silent durable-seq gap.
const SESSION_FOLLOW_EVENT_QUEUE: usize = 1024;

#[async_trait]
impl WebHistoryController for BrowserBackend {
    async fn using_observation(
        &self,
        session_id: &WireSessionId,
        projection: bool,
        signal: &dsh_api_session_controller::units::u003::remote::CancelToken,
    ) -> Result<WebSessionObservation, dsh_api_session_controller::units::u003::wire::RemoteFailure>
    {
        signal.throw_if_cancelled()?;
        let core_id = CoreSessionId::from(session_id.as_str());
        let (source, header, events) = if let Some(session) = self.runtime.sessions().get(&core_id)
        {
            // A materialized Session is the commit authority even when no Agent
            // is active; cold persistence can lag commits already visible to
            // the follow subscription.
            (WebObservationSource::Live, session.header(), session.events())
        } else if let Some(agent) = self.agent_host.live_registry().get(&core_id) {
            (WebObservationSource::Live, agent.header(), agent.events())
        } else {
            let (header, events) = self
                .read_session(session_id.as_str())
                .await
                .map_err(session_wire_failure)?;
            (WebObservationSource::Prepared, header, events)
        };
        signal.throw_if_cancelled()?;
        let cursor = events
            .last()
            .map(|event| event.seq.get() as i64)
            .unwrap_or(-1);
        let inherited_event_count = find_inherited_event_count(&events).get() as i64;
        let persisted_event_count = match source {
            WebObservationSource::Live => None,
            WebObservationSource::Prepared => Some(events.len() as i64),
        };
        let wire_events = events.iter().map(wire_event).collect::<Vec<_>>();
        let projections = if projection {
            let facade = self.projection_facade(session_id.as_str(), &header, Arc::new(events));
            Some(self.projection_baseline(&facade))
        } else {
            None
        };
        Ok(WebSessionObservation::new(
            source,
            wire_header(&header),
            inherited_event_count,
            persisted_event_count,
            wire_events,
            cursor,
            projections,
        ))
    }

    fn subscribe_events(
        &self,
        session_id: &WireSessionId,
        signal: &dsh_api_session_controller::units::u003::remote::CancelToken,
    ) -> WebEventReceiver {
        // Subscribe before the opening observation. The store-level fanout hub
        // is already the commit authority; this bounded per-connection bridge
        // only adapts its ordered items into the central WebController shape.
        let mut subscription = self.session_events.subscribe(session_id.as_str());
        let (sender, receiver) = tokio::sync::mpsc::channel(SESSION_FOLLOW_EVENT_QUEUE);
        let signal = signal.clone();
        tokio::spawn(async move {
            loop {
                let received = tokio::select! {
                    _ = signal.cancelled() => break,
                    received = subscription.receiver_mut().recv() => received,
                };
                let notification = match received {
                    Ok(SessionFanoutItem::Event(event)) => WebEventNotification::Event { event },
                    Ok(SessionFanoutItem::Created { session, end }) => {
                        let first_live_seq = session.first_live_seq().get() as i64;
                        let start = first_live_seq.max(0) as usize;
                        let end = end.max(start);
                        let events = Arc::new(
                            session
                                .events_from(start, end.saturating_sub(start))
                                .iter()
                                .map(wire_event)
                                .collect::<Vec<_>>(),
                        );
                        WebEventNotification::Created {
                            first_live_seq,
                            end: end as i64,
                            events,
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        WebEventNotification::Failed {
                            error: dsh_api_session_controller::units::u003::wire::RemoteFailure::internal(
                                "session follow stream lagged",
                            ),
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                };
                let terminal = matches!(notification, WebEventNotification::Failed { .. });
                if sender.send(notification).await.is_err() || terminal {
                    break;
                }
            }
        });
        receiver
    }

    fn streams_listener(
        &self,
    ) -> Arc<dsh_api_session_controller::units::u010b::assistant_streams::SessionAssistantStreamsListener>
{
        self.agent_host.assistant_streams()
    }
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

    /// Exact executable model route composed at open time.
    pub fn composed_model_route(&self) -> crate::command_plane::ComposedModelRoute {
        self.model_route.clone()
    }

    /// Current default model selection exactly as the oracle's
    /// `agentDefaultModel.currentSelection()`: the settings-document
    /// selection when one is stored, otherwise the deployment fallback.
    pub fn current_model_selection(&self) -> AgentModelSelection {
        crate::command_plane::SettingsDefaultModel::new(
            self.settings.clone(),
            self.default_model.clone(),
        )
        .current_model()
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
        let session_events = Arc::new(SessionEventFanoutHub::new(1024));
        let (control_events, _) = broadcast::channel(256);
        let account = AccountBackend::open(state_root).await?;
        let projections = SessionProjectionRuntime::new();
        projections
            .register_ready_units()
            .map_err(|error| format!("projection unit registration failed: {error}"))?;
        projections
            .register_projection(Arc::new(crate::command_plane::ContinuationProjectionUnit))
            .map_err(|error| format!("continuation projection registration failed: {error}"))?;
        let projection_session_ids: Arc<SyncMutex<HashMap<u64, String>>> =
            Arc::new(SyncMutex::new(HashMap::new()));
        {
            let control_sender = control_events.clone();
            let ids = Arc::clone(&projection_session_ids);
            let projections_for_control = projections.clone();
            projections
                .registry()
                .on_event_change(Box::new(move |token, changes, seq| {
                    let session_id = projections_for_control
                        .session_id_for_token(token)
                        .map(|id| id.as_str().to_owned())
                        .or_else(|| ids.lock().expect("poisoned").get(&token).cloned());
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
        // Install the oracle's store-level session/event publication before the
        // first Session can be created or resumed. This is the fanout authority:
        // endpoint-specific observers cannot race cold activation because the
        // store publishes every committed event from every materialization path.
        let session_event_plane = Arc::new(dsh_cordis::EventPlane::new());
        runtime
            .sessions()
            .set_event_plane(session_event_plane.clone());
        let mut session_event_fanout_runtime = dsh_cordis::Runtime::new();
        session_event_fanout_runtime
            .mount(&SessionEventFanoutPlugin {
                plane: session_event_plane,
                hub: session_events.clone(),
            })
            .await
            .map_err(|error| format!("session event fanout activation failed: {error}"))?;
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
        let bash_registration = register_native_bash_tool(&tool_registry)?;
        let legacy_runtime = match &options.legacy_tools {
            Some(tooling) => {
                Some(activate_legacy_tooling(tooling, tool_registry.clone(), &cwd).await?)
            }
            None => None,
        };
        let model_route = crate::command_plane::ComposedModelRoute {
            provider: default_model.provider.clone(),
            model: default_model.model.clone(),
        };
        let workspace_attachment_events = workspace_events.clone();
        let workspace_attachment_observer = Arc::new(
            move |workspace: &dsh_workspace_workspace::units::u036b::Workspace| {
                // Command-plane attachments commit inside canonical fork/create
                // operations. Emit at that commit point so every follow client
                // receives membership invalidation independently of the caller.
                let _ = workspace_attachment_events.send(WorkspaceFollowFrame::Upsert {
                    workspace: Box::new(workspace_view(workspace)),
                });
            },
        );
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
            model_route.clone(),
            workspace_attachment_observer,
            cwd.clone(),
        );
        runtime.install_projection_runtime(projections.clone());
        let composition =
            dsh_api_session_controller::units::u002::composition::NativeSessionComposition::compose(
                services,
            );
        // The fork-query and upload facades late-bind exactly this one host;
        // composition is fully assembled before any command can execute.
        let _ = shared.host.set(composition.host.clone());
        let default_model_service = shared.default_model.clone();
        let agent_host = composition.host.clone();
        let command_port = composition.command_port.clone();
        let plugin_manager = if options.compose_plugin_manager {
            Some(open_web_plugin_manager(state_root)?)
        } else {
            None
        };
        let web_runtime = Arc::new(WebRuntime::new(WebRuntimeConfig::default()));
        let http_fetch = HttpFetch::new(HttpFetchLimits::default())
            .map_err(|error| format!("{}: {}", error.code, error.message))?;
        let web_fetch_registration = web_runtime
            .register_fetch_provider(Arc::new(http_fetch))
            .map_err(|error| format!("{}: {}", error.code, error.message))?;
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
            command_runtime: Arc::new(CommandRuntime::new()),
            plugin_manager: SyncMutex::new(plugin_manager),
            agent_host,
            default_model,
            default_model_service,
            model_route,
            _session_event_fanout: SessionEventFanoutRuntime {
                runtime: Some(session_event_fanout_runtime),
            },
            remote_events: Arc::new(SyncMutex::new(None)),
            account,
            settings,
            shortcuts,
            credentials,
            web_runtime,
            web_provider_subscription: SyncMutex::new(None),
            home,
            cwd,
            volatile_bridges: SyncMutex::new(Vec::new()),
            _builtin_tool_registrations: vec![bash_registration],
            _web_fetch_registration: web_fetch_registration,
            _legacy_runtime: legacy_runtime,
        });
        backend.install_command_serving(Arc::new(SessionCommandServing::new(command_port)));
        let status_backend = Arc::downgrade(&backend);
        backend
            .agent_host
            .observe_agent_status(move |session_id, running| {
                if let Some(backend) = status_backend.upgrade() {
                    backend.publish_remote_event(
                        "api-session/status",
                        vec![json!(session_id), json!(running)],
                    );
                }
            });
        let created_backend = Arc::downgrade(&backend);
        backend
            .agent_host
            .observe_agent_session_created(move |session| {
                if let Some(backend) = created_backend.upgrade() {
                    backend.remember_stored_header(&session.header());
                    backend.publish_session_added(session);
                }
            });
        let activity_events = backend.remote_events.clone();
        backend
            .agent_host
            .observe_session_events(move |session, event| {
                if event.kind == "user/message"
                    && event
                        .data
                        .get("source")
                        .and_then(|source| source.get("kind"))
                        .and_then(Value::as_str)
                        == Some("user")
                {
                    Self::publish_remote_event_through(
                        &activity_events,
                        "api-session/activity",
                        vec![json!(session.id().as_str()), json!(event.time)],
                    );
                }
            });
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

    /// Forward committed settings, credential, and Session-list revisions
    /// through the Host's Remote event owner. The broker fan-out is bounded by
    /// connected peers; this backend retains only the optional owner handle.
    pub fn install_settings_event_broker(&self, broker: RemoteEventBroker) {
        *self.remote_events.lock().expect("remote events poisoned") = Some(broker.clone());
        self.settings.set_event_broker(broker.clone());
        self.credentials.set_event_broker(broker.clone());
        let unsubscribe = self.web_runtime.on_providers_changed(Arc::new(move || {
            broker.publish_notification("web/providers-changed", Vec::new());
        }));
        *self
            .web_provider_subscription
            .lock()
            .expect("web provider events poisoned") = Some(ProviderChangeSubscription {
            unsubscribe: Some(Box::new(unsubscribe)),
        });
    }

    fn publish_remote_event(&self, event: &str, args: Vec<Value>) {
        if let Some(broker) = self
            .remote_events
            .lock()
            .expect("remote events poisoned")
            .as_ref()
        {
            broker.publish_notification(event, args);
        }
    }

    fn publish_remote_event_through(
        events: &Arc<SyncMutex<Option<RemoteEventBroker>>>,
        event: &str,
        args: Vec<Value>,
    ) {
        if let Some(broker) = events.lock().expect("remote events poisoned").as_ref() {
            broker.publish_notification(event, args);
        }
    }

    /// Bridge one settings namespace's committed generations into a
    /// configurable provider plugin's volatile control sink. The oracle drives
    /// these updates through the loader's volatile-config plane; the native
    /// composition forwards them here, level-triggered so a lagging subscriber
    /// re-reads the current section rather than losing a generation. The
    /// initial generation applies immediately, matching the oracle whose
    /// settings values are resolved before the plugin first serves.
    pub fn install_volatile_settings_bridge(
        &self,
        namespace: &str,
        sink: Arc<VolatileSettingsSink>,
    ) {
        let ns = namespace.to_owned();
        let ns_match = ns.clone();
        let state = self.settings.state.clone();
        let mut receiver = self.settings.changes.subscribe();
        let read_section = move || {
            let rows = state.lock().expect("settings state poisoned");
            rows.get(ns.as_str())
                .and_then(|row| row.get("value"))
                .cloned()
        };
        let task = tokio::spawn(async move {
            let mut pushed: Option<Option<Value>> = None;
            let mut apply = |pushed: &mut Option<Option<Value>>| {
                let section = read_section();
                if pushed.as_ref() == Some(&section) {
                    return;
                }
                *pushed = Some(section.clone());
                sink.apply_section(section.as_ref());
            };
            apply(&mut pushed);
            loop {
                match receiver.recv().await {
                    Ok((changed, _)) if changed == ns_match => apply(&mut pushed),
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Lagged(_)) => apply(&mut pushed),
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        self.volatile_bridges
            .lock()
            .expect("volatile bridges poisoned")
            .push(VolatileSettingsBridgeGuard { task });
    }

    fn command_serving(&self) -> Option<Arc<SessionCommandServing>> {
        self.command_serving.lock().expect("poisoned").clone()
    }

    /// The backend-owned slash-command registry. Mirrors the oracle
    /// `commands` service: one runtime every command plugin registers into.
    pub fn command_runtime(&self) -> Arc<CommandRuntime> {
        self.command_runtime.clone()
    }

    /// Live Web provider seam. Plugins register providers here; Remote reads the
    /// registry on every call rather than caching provider rows in the gateway.
    pub fn web_runtime(&self) -> Arc<WebRuntime> {
        self.web_runtime.clone()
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

    /// Exact projection baseline for one Session, preferring the live
    /// attachment facade so baseline reads and event-driven updates share one
    /// watermark cell. Cold Sessions keep the backend-owned stable facade;
    /// live Sessions never duplicate projection state under a second token.
    fn projection_baseline_for_session(
        &self,
        session_id: &str,
        header: &CoreSessionHeader,
        events: Arc<Vec<EventEnvelope>>,
    ) -> SessionProjectionBaseline {
        let id = CoreSessionId::from(session_id);
        if let Some(facade) = self.projections.facade_of(&id) {
            return self.projection_baseline(facade.as_ref());
        }
        let facade = self.projection_facade(session_id, header, events);
        self.projection_baseline(&facade)
    }

    /// Exact projection baseline at the session's current cursor. The
    /// registry's watermark cells advance incrementally across calls, so a
    /// repeated read folds only events committed since the previous read.
    fn projection_baseline(&self, facade: &dyn ProjectionSession) -> SessionProjectionBaseline {
        let snapshot = self.projections.registry().snapshot(facade, None);
        SessionProjectionBaseline {
            as_of_seq: snapshot.as_of_seq,
            values: snapshot.values.into_iter().collect(),
        }
    }

    /// Summary hints prefer the live facade for the same single-watermark
    /// reason as exact baselines; cold Sessions retain the backend-owned
    /// stable facade.
    fn projection_hints_for_session(
        &self,
        session_id: &str,
        header: &CoreSessionHeader,
        events: Arc<Vec<EventEnvelope>>,
    ) -> Option<SessionProjectionHints> {
        let id = CoreSessionId::from(session_id);
        if let Some(facade) = self.projections.facade_of(&id) {
            return self.projection_hints(facade.as_ref());
        }
        let facade = self.projection_facade(session_id, header, events);
        self.projection_hints(&facade)
    }

    /// Summary-scoped projection hints for one list row, or `None` when no
    /// summary key carries a value — the oracle's `hintsOf` empty-block rule.
    /// The fold is exact rather than cache-served, so the watermark is in the
    /// session's own sequence space and the kind is `sequenced`.
    fn projection_hints(&self, facade: &dyn ProjectionSession) -> Option<SessionProjectionHints> {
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

    // Session-event forwarding is installed once at the store/event-plane seam
    // during backend construction. Endpoint code deliberately has no second
    // forwarding path that could duplicate or miss commits.

    fn summary_for_live_session(&self, session: &LiveSession) -> SessionSummary {
        let header = session.header();
        let events = session.events();
        let updated_at = events
            .last()
            .map(|event| event.time)
            .unwrap_or(header.created_at as i64);
        let events = Arc::new(events);
        let facade = self.projection_facade(header.id.as_str(), &header, events.clone());
        SessionSummary {
            agent_available: true,
            format_status: None,
            session_id: header.id.as_str().into(),
            updated_at,
            running: CommandAgentResolver::live_agent(&self.agent_host, header.id.as_str())
                .is_some_and(|agent| agent.status() == "running"),
            blank: !events.iter().any(|event| event.kind == "turn/start"),
            parent_session_id: header.parent_session.as_ref().map(|id| id.as_str().into()),
            origin: header
                .origin
                .map(|_| dsh_api_session_controller::units::u003::wire::SessionOrigin::Subagent),
            cwd: header.cwd.clone(),
            projections: self.projection_hints(&facade),
        }
    }

    fn publish_session_added(&self, session: &LiveSession) {
        let summary = self.summary_for_live_session(session);
        self.publish_remote_event(
            "api-session/added",
            vec![serde_json::to_value(summary).unwrap_or(Value::Null)],
        );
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
    ) -> Result<Vec<EventEnvelope>, RemoteFailure> {
        if events.is_empty() {
            return Ok(Vec::new());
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
            // A retained live attachment already observes `append_many` and
            // drives its own facade synchronously. This manual drive is only
            // for the un-attached stable facade; driving the live facade here
            // would duplicate the observer's work.
            if self
                .projections
                .facade_of(&CoreSessionId::from(session_id))
                .is_none()
            {
                let facade = self.projection_facade(session_id, &header, Arc::new(full));
                for item in &committed {
                    self.projections
                        .registry()
                        .drive(&facade, &projection_event(item));
                }
            }
        }
        // The store-level fanout observer has already synchronously published
        // every committed item. Sending here as well would duplicate the event
        // for every follower, and echoing provisional inputs could expose a
        // stale seq when another writer wins the intervening append lock.
        Ok(committed)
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
        let baseline = self.projection_baseline_for_session(&session_id, &header, Arc::new(events));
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
            let baseline = self.projection_baseline_for_session(
                &session_id,
                &session.header(),
                Arc::new(session.events()),
            );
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

    /// Oracle `workspaceFileScopeOf`: resolve the workspace root a Session's
    /// file views use without activating an Agent — the committed
    /// `workingDirectory` projection state, then the header directory, then
    /// the deployment fallback. The client-sent root inside the wire scope is
    /// never trusted for read authority.
    async fn workspace_file_root(
        &self,
        scope: &WorkspaceFileScopeWire,
    ) -> Result<PathBuf, RemoteFailure> {
        let session = scope.session_id.as_str();
        let (header, events) = self.read_session(session).await.map_err(|_| {
            failure(
                "workspace-file/not-found",
                format!("no live or stored Session \"{session}\" for workspaceFileScope"),
            )
        })?;
        let facade = self.projection_facade(session, &header, Arc::new(events));
        let root = self
            .projections
            .registry()
            .state_of("workingDirectory", &facade)
            .as_ref()
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| header.cwd.clone())
            .unwrap_or_else(|| self.cwd.clone());
        Ok(PathBuf::from(root))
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
                projections = self.projection_hints_for_session(
                    snapshot.header.id.as_str(),
                    &header,
                    Arc::new(events),
                );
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
            self.remember_stored_header(&header);
            // Oracle order: the Session summary becomes remotely visible before
            // workspace membership is upserted, so every client's invalidation
            // observes creation before attachment.
            self.publish_session_added(&session);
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
        // The web bundle composes session-title with maxTitleBytes: 80. Naming
        // that deployment value here keeps the host append on the same wire
        // contract while append_many remains the single ordering authority.
        const WEB_SESSION_TITLE_MAX_BYTES: usize = 80;
        let title = normalize_session_title(&request.title, WEB_SESSION_TITLE_MAX_BYTES);
        if title.is_empty() {
            return Err(failure_with_details(
                "session/title-invalid",
                "session title must contain visible characters",
                json!({ "sessionId": request.session_id.as_str() }),
            ));
        }
        let item = event(
            "session/title",
            0,
            json!({"title":title.clone(),"messageSeqs":[],"source":{"kind":"user"}}),
        )?;
        // Never derive the response seq by reading the log first: a concurrent
        // rename or other writer can append in that gap. `append_many` assigns
        // authoritative sequence numbers under the session write lock and
        // returns the exact committed envelope.
        let committed = self
            .append_events(request.session_id.as_str(), vec![item])
            .await?;
        let item = committed
            .first()
            .ok_or_else(|| internal("session rename committed no title event"))?;
        encode(SessionRenameValue {
            title,
            seq: item.seq.get() as i64,
        })
    }

    /// `session/selectModel` through the oracle command plane. Validation,
    /// durable `model/selection` admission, and background default persistence
    /// all remain in the Session command controller; this adapter only carries
    /// the committed result or typed refusal across the wire.
    async fn session_select_model(
        &self,
        request: SessionSelectModelRequest,
    ) -> Result<Value, RemoteFailure> {
        let Some(serving) = self.command_serving() else {
            return Err(failure(
                "session/agent-unavailable",
                "no production agent runtime is composed for browser model selection yet",
            ));
        };
        let session_id = request.session_id.as_str().to_owned();
        let value = serving
            .select_model(request)
            .await
            .map_err(serving_failure)?;
        encode(value)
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

    /// Oracle `session/initializeDefaultModel`: when no API-key provider is
    /// configured, persist the first advertised DeepSeek-account model as the
    /// default. The probe reads live settings and credentials on every call and
    /// retains nothing.
    async fn session_initialize_default_model(
        &self,
        llm: Option<Arc<LlmRuntime>>,
    ) -> Result<Value, RemoteFailure> {
        let llm = llm.ok_or_else(|| internal("llm runtime is unavailable"))?;
        let settings = CatalogSettingsFacade {
            settings: self.settings.clone(),
        };
        let credentials = CatalogCredentialsFacade {
            credentials: self.credentials.clone(),
        };
        let configurable = llm
            .list_configurable_providers()
            .into_iter()
            .map(|provider| ConfigurableProviderSettings {
                provider: provider.provider,
                settings_ns: provider.settings_ns,
                settings_path: provider.settings_path,
            })
            .collect::<Vec<_>>();
        if has_provider_api_key(Some(&settings), Some(&credentials), &configurable)
            .await
            .map_err(session_controller_failure)?
        {
            return encode(());
        }
        let facade = RuntimeLlmRegistryFacade { runtime: llm };
        let catalog = build_model_catalog(&facade, &self.default_model).await;
        let provider = "deepseek-account";
        let model = catalog
            .groups
            .iter()
            .find(|group| group.id == provider)
            .and_then(|group| group.models.first())
            .ok_or_else(|| {
                RemoteFailure::with_details(
                    "session/provider-models-unavailable",
                    format!("provider \"{provider}\" has no available models"),
                    json!({ "provider": provider })
                        .as_object()
                        .expect("details object")
                        .clone(),
                )
            })?;
        let selection = ModelSelection {
            provider: provider.to_owned(),
            model: model.id.clone(),
            reasoning_effort: model
                .reasoning
                .as_ref()
                .and_then(|reasoning| reasoning.default_effort.clone()),
        };
        self.default_model_service
            .save_selection(selection)
            .await
            .map_err(internal)?;
        encode(())
    }

    fn verify_workspace_host_path(&self, input: &str) -> Result<String, RemoteFailure> {
        verify_workspace_host_path(&self.cwd, input)
    }

    /// Verify one Host-local path with the oracle's exact lexical-vs-canonical
    /// identity check, then hand it to the native desktop. No paths or child
    /// processes are cached; cancellation is RAII-scoped to this invocation.
    async fn session_open_workspace_path(
        &self,
        request: SessionOpenWorkspacePathRequest,
        signal: &dsh_api_gateway::units::u001::types::CancelToken,
    ) -> Result<Value, RemoteFailure> {
        if request.path.is_empty() {
            return Err(bad_request("A non-empty file path is required"));
        }
        let cancellation = native_cancellation(signal);
        if signal.is_cancelled() || cancellation.token.is_aborted() {
            return Err(failure("gateway/cancelled", "path open was aborted"));
        }
        let path = self.verify_workspace_host_path(&request.path)?;
        let internals = PathOpenerInternals::default();
        let operation = match (request.action, request.application) {
            (Some(OpenWorkspacePathAction::Reveal), _) => {
                reveal_native_path(&path, &cancellation.token, &internals).await
            }
            (None, Some(application)) => {
                open_native_file_application(&path, &application, &cancellation.token, &internals)
                    .await
            }
            (None, None) => {
                open_native_associated_path(&path, &cancellation.token, &internals).await
            }
        };
        if signal.is_cancelled() || cancellation.token.is_aborted() {
            return Err(failure("gateway/cancelled", "path open was aborted"));
        }
        operation.map_err(|_error| internal("path open failed"))?;
        encode(SessionOpenWorkspacePathValue { opened: true })
    }

    async fn session_follow_stream(
        self: &Arc<Self>,
        request: SessionFollowRequest,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        // The oracle has one WebController owning opening pagination, passive
        // event subscriptions, assistant-stream rebasing, activation, and gap
        // checks. The browser backend supplies only host observations through
        // WebHistoryController; it must not fork that wire behavior locally.
        let signal = dsh_api_session_controller::units::u003::remote::CancelToken::new();
        let backend = Arc::clone(self);
        let promote = Arc::new(move |observation: WebSessionObservation| {
            let backend = Arc::clone(&backend);
            tokio::spawn(async move {
                let session_id = observation.header.id.clone();
                // The retained observation is the activation lease: it stays
                // alive until resume settles, exactly like the oracle promote
                // task, while follow itself opens without awaiting activation.
                let _lease = observation;
                if let Err(error) = backend.agent_host.resolve_agent(session_id.as_str()).await {
                    tracing::warn!(
                        session_id = session_id.as_str(),
                        %error,
                        "background session activation failed"
                    );
                }
            });
            Ok(())
        });
        let controller = Arc::new(WebController::new(Arc::clone(self), promote));
        let mut inner = controller.follow(request, signal.clone());
        struct CancelOnDrop(dsh_api_session_controller::units::u003::remote::CancelToken);
        impl Drop for CancelOnDrop {
            fn drop(&mut self) {
                self.0.cancel();
            }
        }
        Ok(stream! {
            let _cancel = CancelOnDrop(signal);
            while let Some(frame) = inner.next().await {
                yield frame
                    .map(|frame| Some(serde_json::to_value(frame).unwrap_or(Value::Null)))
                    .map_err(serving_failure);
            }
        }
        .boxed())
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
    _default_model: Option<Arc<dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig>>,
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
    // Oracle `packages/api/workspace-files`: the `workspaceFiles` namespace is
    // exported by the one Host composition for every client face. The browser
    // backend is that Host for web sessions, so the export set must match the
    // desktop surface endpoint-for-endpoint: read, readBytes, stat, list,
    // search, and the changes stream.
    let workspace_files = Arc::new(WorkspaceFilesHost::new(WorkspaceFilesConfig {
        max_entries: backend.workspace_file_max_entries,
        ..WorkspaceFilesConfig::default()
    }));
    register_unary(
        &mut dispatcher,
        "workspaceFiles",
        "read",
        vec!["workspaceFileScope", "path", "range"],
        {
            let backend = backend.clone();
            let host = workspace_files.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                let host = host.clone();
                Box::pin(async move {
                    let scope: WorkspaceFileScopeWire =
                        decode(&args, 0, "workspaceFiles/read scope")?;
                    let path: String = decode(&args, 1, "workspaceFiles/read path")?;
                    let range: Option<PageRange> =
                        decode_optional(&args, 2, "workspaceFiles/read range")?;
                    let root = backend.workspace_file_root(&scope).await?;
                    encode(host.read(root, path, range).await?)
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "workspaceFiles",
        "readBytes",
        vec!["workspaceFileScope", "path", "options"],
        {
            let backend = backend.clone();
            let host = workspace_files.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                let host = host.clone();
                Box::pin(async move {
                    let scope: WorkspaceFileScopeWire =
                        decode(&args, 0, "workspaceFiles/readBytes scope")?;
                    let path: String = decode(&args, 1, "workspaceFiles/readBytes path")?;
                    let options: Option<ByteReadOptions> =
                        decode_optional(&args, 2, "workspaceFiles/readBytes options")?;
                    let root = backend.workspace_file_root(&scope).await?;
                    encode(host.read_bytes(root, path, options).await?)
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "workspaceFiles",
        "stat",
        vec!["workspaceFileScope", "path"],
        {
            let backend = backend.clone();
            let host = workspace_files.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                let host = host.clone();
                Box::pin(async move {
                    let scope: WorkspaceFileScopeWire =
                        decode(&args, 0, "workspaceFiles/stat scope")?;
                    let path: String = decode(&args, 1, "workspaceFiles/stat path")?;
                    let root = backend.workspace_file_root(&scope).await?;
                    encode(host.stat(root, path).await?)
                })
            })
        },
    );
    register_unary_cancellable(
        &mut dispatcher,
        "workspaceFiles",
        "list",
        vec!["workspaceFileScope", "path"],
        {
            let backend = backend.clone();
            let host = workspace_files.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                let host = host.clone();
                Box::pin(async move {
                    let scope: WorkspaceFileScopeWire =
                        decode(&args, 0, "workspaceFiles/list scope")?;
                    let path: String = decode(&args, 1, "workspaceFiles/list path")?;
                    let root = backend.workspace_file_root(&scope).await?;
                    encode(host.list(root, path).await?)
                })
            })
        },
    );
    register_unary_cancellable(
        &mut dispatcher,
        "workspaceFiles",
        "search",
        vec!["workspaceFileScope", "request"],
        {
            let backend = backend.clone();
            let host = workspace_files.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                let host = host.clone();
                Box::pin(async move {
                    let scope: WorkspaceFileScopeWire =
                        decode(&args, 0, "workspaceFiles/search scope")?;
                    let request = decode(&args, 1, "workspaceFiles/search request")?;
                    let root = backend.workspace_file_root(&scope).await?;
                    encode(host.search(root, request).await?)
                })
            })
        },
    );
    register_stream(
        &mut dispatcher,
        "workspaceFiles",
        "changes",
        vec!["workspaceFileScope", "path"],
        {
            let backend = backend.clone();
            let host = workspace_files.clone();
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                let host = host.clone();
                Box::pin(async move {
                    let scope: WorkspaceFileScopeWire =
                        decode(&args, 0, "workspaceFiles/changes scope")?;
                    let path: String = decode(&args, 1, "workspaceFiles/changes path")?;
                    let root = backend.workspace_file_root(&scope).await?;
                    host.changes(root, path, invocation.signal.clone())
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
    register_unary(
        &mut dispatcher,
        "session",
        "selectModel",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "session/selectModel request")?;
                    backend.session_select_model(request).await
                })
            })
        },
    );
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
    register_unary(
        &mut dispatcher,
        "session",
        "selectModel",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "session/selectModel request")?;
                    backend.session_select_model(request).await
                })
            })
        },
    );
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
    register_unary_void(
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
                        .map(|()| Value::Null)
                        .map_err(settings_controller_failure)
                })
            })
        },
    );
    register_unary_void(&mut dispatcher, "credentials", "unset", vec!["ref"], {
        let controller = controller.clone();
        Arc::new(move |args, _invocation| {
            let controller = controller.clone();
            Box::pin(async move {
                let reference = decode(&args, 0, "credential reference")?;
                controller
                    .credentials_controller()
                    .unset(reference)
                    .await
                    .map(|()| Value::Null)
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

    register_unary(&mut dispatcher, "web", "listProviders", vec![], {
        let web = backend.web_runtime();
        Arc::new(move |_args, _invocation| {
            let web = web.clone();
            Box::pin(async move { encode(web.list_providers()) })
        })
    });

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
    register_unary(
        &mut dispatcher,
        "session",
        "initializeDefaultModel",
        vec![],
        {
            let backend = backend.clone();
            let llm = llm.clone();
            Arc::new(move |_args, _invocation| {
                let backend = backend.clone();
                let llm = llm.clone();
                Box::pin(async move { backend.session_initialize_default_model(llm).await })
            })
        },
    );
    register_unary_cancellable(
        &mut dispatcher,
        "session",
        "openWorkspacePath",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "session/openWorkspacePath request")?;
                    backend
                        .session_open_workspace_path(request, &invocation.signal)
                        .await
                })
            })
        },
    );
    // Oracle anchor: `packages/api/session-controller/src/catalog.ts`
    // `buildModelCatalog` projects the live LLM registry without requiring a
    // Session. A host with a full LLM runtime (the desktop composition)
    // projects that runtime; this web deployment composes exactly one
    // executable provider route, so the catalog projects that route through
    // the same facade the command plane uses — the picker then advertises
    // exactly what the turn pipeline can serve instead of failing with
    // "llm runtime is unavailable". The facade is rebuilt per request and
    // the catalog is bounded by the single composed route, so nothing
    // unbounded is retained.
    register_unary(&mut dispatcher, "session", "modelCatalog", vec![], {
        let backend = backend.clone();
        let llm = llm.clone();
        let default_model = backend.default_model_service.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            let llm = llm.clone();
            let default_model = default_model.clone();
            Box::pin(async move {
                let default = backend.current_model_selection();
                if let Some(runtime) = llm {
                    let facade = RuntimeLlmRegistryFacade { runtime };
                    return encode(build_model_catalog(&facade, &default).await);
                }
                let facade = crate::command_plane::ComposedLlmRegistry::new(
                    backend.composed_model_route(),
                );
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
    use std::collections::{HashMap, HashSet};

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

    #[tokio::test]
    async fn concurrent_session_renames_are_last_write_wins_with_committed_seqs() {
        let (backend, session_id, root) = backend_with_session().await;
        let mut broadcasts = backend.session_events.subscribe(&session_id);
        while broadcasts.receiver_mut().try_recv().is_ok() {}
        let (_header, before) = backend
            .read_session(&session_id)
            .await
            .expect("read empty log");
        let base_len = before.len();
        let first = backend.session_rename(SessionRenameRequest {
            session_id: session_id.as_str().into(),
            title: "  first   writer  ".into(),
        });
        let second = backend.session_rename(SessionRenameRequest {
            session_id: session_id.as_str().into(),
            title: "second writer".into(),
        });
        let (first, second) = tokio::join!(first, second);
        let first = first.expect("first rename is last-write-wins, not a conflict");
        let second = second.expect("second rename is last-write-wins, not a conflict");
        assert_eq!(first["title"], json!("first writer"));
        assert_eq!(second["title"], json!("second writer"));
        let mut response_seqs = vec![
            first["seq"].as_i64().expect("first seq"),
            second["seq"].as_i64().expect("second seq"),
        ];
        response_seqs.sort_unstable();
        assert_eq!(response_seqs, vec![base_len as i64, base_len as i64 + 1]);

        let (_header, events) = backend.read_session(&session_id).await.expect("read log");
        assert_eq!(events.len(), base_len + 2);
        let title_events = &events[base_len..];
        assert_eq!(title_events[0].kind, "session/title");
        assert_eq!(title_events[1].kind, "session/title");
        for (index, item) in title_events.iter().enumerate() {
            assert_eq!(item.seq.get() as usize, base_len + index);
        }
        let seq_to_title = title_events
            .iter()
            .map(|item| {
                (
                    item.seq.get() as i64,
                    item.data["title"].as_str().expect("event title").to_owned(),
                )
            })
            .collect::<HashMap<_, _>>();
        assert_eq!(
            seq_to_title.get(&first["seq"].as_i64().expect("first seq")),
            Some(&"first writer".to_owned())
        );
        assert_eq!(
            seq_to_title.get(&second["seq"].as_i64().expect("second seq")),
            Some(&"second writer".to_owned())
        );

        // The live observer is the single publication path and broadcasts the
        // authoritative committed seqs, never the caller's provisional values.
        let mut broadcast_seqs = Vec::new();
        for _ in 0..2 {
            let item = broadcasts.receiver_mut().recv().await.expect("title broadcast");
            let SessionFanoutItem::Event(item) = item else {
                panic!("expected title event broadcast");
            };
            assert_eq!(item.event_type, "session/title");
            broadcast_seqs.push(item.seq);
        }
        broadcast_seqs.sort_unstable();
        assert_eq!(broadcast_seqs, vec![base_len as i64, base_len as i64 + 1]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn session_rename_uses_oracle_invalid_title_failure_shape() {
        let (backend, session_id, root) = backend_with_session().await;
        let error = backend
            .session_rename(SessionRenameRequest {
                session_id: session_id.as_str().into(),
                title: " \u{200b} ".into(),
            })
            .await
            .expect_err("invisible-only title is invalid");
        assert_eq!(error.code, "session/title-invalid");
        assert_eq!(
            error.message,
            "session title must contain visible characters"
        );
        assert_eq!(
            error.details.get("sessionId").and_then(Value::as_str),
            Some(session_id.as_str())
        );
        let (_header, events) = backend.read_session(&session_id).await.expect("read log");
        assert!(events.is_empty(), "invalid rename must not append");
        let _ = std::fs::remove_dir_all(root);
    }

    type TestFollowStream = BoxStream<'static, Result<Option<Value>, RemoteFailure>>;

    async fn open_follow(backend: &Arc<BrowserBackend>, session_id: &str) -> TestFollowStream {
        backend
            .session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Session {
                    session_id: session_id.into(),
                },
                max_messages: None,
                turn_window: None,
                activate: None,
                assistant_stream: None,
            })
            .await
            .expect("follow stream")
    }

    async fn next_follow_frame(stream: &mut TestFollowStream) -> Value {
        tokio::time::timeout(std::time::Duration::from_secs(1), stream.next())
            .await
            .expect("follow frame arrives without polling")
            .expect("follow stream remains open")
            .expect("follow frame succeeds")
            .expect("follow frame carries a value")
    }

    async fn next_event_seqs(stream: &mut TestFollowStream, count: usize) -> Vec<i64> {
        let mut seqs = Vec::new();
        while seqs.len() < count {
            let frame = next_follow_frame(stream).await;
            assert_eq!(frame["type"], json!("event"));
            seqs.push(frame["event"]["seq"].as_i64().expect("event seq"));
        }
        seqs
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

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_settings_writes_serialize_and_reject_the_stale_revision() {
        let root = test_root();
        std::fs::create_dir_all(&root).expect("create settings root");
        let settings = SettingsBackend::open(&root).await.expect("open settings");
        let first = settings.update("first".into(), json!({"count": 7}), Some(0));
        let second = settings.update("first".into(), json!({"count": 8}), Some(0));
        let (first, second) = tokio::join!(first, second);
        let outcomes = vec![first, second];
        assert_eq!(
            outcomes.iter().filter(|outcome| outcome.is_ok()).count(),
            1,
            "exactly one same-revision writer commits"
        );
        let conflict = outcomes
            .into_iter()
            .find_map(Result::err)
            .expect("the loser observes a revision conflict");
        assert_eq!(conflict.code, "settings/conflict");
        assert_eq!(
            conflict.message,
            "settings namespace \"first\" changed since it was read (expected revision 0, now 1)"
        );
        assert_eq!(
            conflict.details.get("ns").and_then(Value::as_str),
            Some("first")
        );
        assert_eq!(
            conflict.details.get("expected").and_then(Value::as_u64),
            Some(0)
        );
        assert_eq!(
            conflict.details.get("actual").and_then(Value::as_u64),
            Some(1)
        );

        // Omitting expectedRevision is the oracle's unordered last-write-wins
        // path: the write still serializes, but no revision rejection occurs.
        settings
            .update("first".into(), json!({"count": 9}), None)
            .await
            .expect("unrevisioned write wins after serialization");
        let rows = settings.state.lock().expect("settings state poisoned");
        let row = rows.get("first").expect("first namespace");
        assert_eq!(row["revision"], json!(2));
        assert_eq!(row["value"]["count"], json!(9));

        // The product route exposes the same failure through SettingsController:
        // code, message, and details are the oracle wire shape.
        let controller = SettingsController::new(Arc::new(StaticServiceLocator {
            settings: Some(Arc::new(settings.clone())),
            credentials: None,
        }));
        let patch = json!({"count": 10})
            .as_object()
            .expect("patch object")
            .clone();
        let wire = controller
            .update("first".into(), patch, Some(1))
            .await
            .expect_err("controller maps the stale revision");
        assert_eq!(wire.code, "settings/conflict");
        assert_eq!(
            wire.message,
            "settings namespace \"first\" changed since it was read (expected revision 1, now 2)"
        );
        assert_eq!(
            wire.details,
            serde_json::json!({"ns":"first","expected":1,"actual":2})
        );
        let _ = std::fs::remove_dir_all(root);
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

    /// Cross-client propagation contract: one client's write must reach every
    /// other connected event stream in the oracle's wire shape and ordering,
    /// a no-op write must not move the conflict clock or emit, and a rejected
    /// multi-op write must not leak partial values into later reads.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn settings_write_propagates_revision_and_values_to_every_connected_client() {
        use futures::StreamExt;

        let root = test_root();
        std::fs::create_dir_all(&root).expect("create settings root");
        let settings = SettingsBackend::open(&root).await.expect("open settings");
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
        let open_stream = || {
            broker.open_remote_events(
                &json!({"args":{}}),
                PeerScope::owner(),
                dsh_api_gateway::units::u001::types::CancelToken::new(),
            )
        };
        let mut writer_events = open_stream().expect("writer event stream opens");
        let mut observer_events = open_stream().expect("observer event stream opens");
        assert_eq!(writer_events.next().await.expect("ready frame")["type"], "ready");
        assert_eq!(
            observer_events.next().await.expect("ready frame")["type"],
            "ready"
        );

        // The writing client's commit publishes exactly one frame in oracle
        // shape — positional [ns, revision] args — to BOTH connected streams.
        let written = settings
            .update("ui-chat".into(), json!({"performanceUsage": "compact"}), Some(0))
            .await
            .expect("first write commits");
        assert_eq!(written["revision"], json!(1));
        assert_eq!(written["value"]["performanceUsage"], json!("compact"));
        for stream in [&mut writer_events, &mut observer_events] {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
                .await
                .expect("write propagates to every connected client")
                .expect("event stream remains open");
            assert_eq!(frame["type"], json!("emit"));
            assert_eq!(frame["event"], json!("settings/document-updated"));
            assert_eq!(frame["args"], json!(["ui-chat", 1]));
        }

        // Changed values propagate through the redacted re-read every client
        // mirror performs after the invalidation.
        let redescribed = settings_controller::SettingsFormsPort::describe_redacted(&settings)
            .expect("describe after write")
            .into_iter()
            .find(|row| row.ns == "ui-chat")
            .expect("ui-chat descriptor");
        assert_eq!(redescribed.revision, 1);
        assert_eq!(redescribed.value["performanceUsage"], json!("compact"));

        // Oracle revision semantics: a write restating the stored values does
        // not advance the clock, emits nothing, and does not conflict away the
        // revision other clients are holding.
        let rewritten = settings
            .update("ui-chat".into(), json!({"performanceUsage": "compact"}), Some(1))
            .await
            .expect("no-op write still succeeds");
        assert_eq!(rewritten["revision"], json!(1));
        for stream in [&mut writer_events, &mut observer_events] {
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(300), stream.next())
                    .await
                    .is_err(),
                "no-op write must not publish settings/document-updated"
            );
        }

        // A rejected multi-op write commits nothing: no partial values, no
        // revision movement, no event.
        let rejected = settings
            .mutate(
                "ui-chat".into(),
                json!([
                    {"op": "set", "path": ["transcriptView"], "value": "uncommitted"},
                    {"op": "definitely-not-an-op", "path": ["x"]}
                ]),
                Some(1),
            )
            .await
            .expect_err("invalid op rejects the whole write");
        assert_eq!(rejected.code, "settings/rejected");
        let after_rejection = settings_controller::SettingsFormsPort::describe_redacted(&settings)
            .expect("describe after rejection")
            .into_iter()
            .find(|row| row.ns == "ui-chat")
            .expect("ui-chat descriptor");
        assert_eq!(after_rejection.revision, 1);
        assert_ne!(
            after_rejection.value.get("transcriptView"),
            Some(&json!("uncommitted")),
            "rejected write leaked a partial value: {}",
            after_rejection.value
        );

        // A second client holding the current revision can still write after
        // the no-op write; a client holding a stale revision receives the
        // oracle conflict surface through the controller port.
        let conflict = settings_controller::SettingsFormsPort::update(
            &settings,
            "ui-chat",
            json!({"performanceUsage": "detailed"})
                .as_object()
                .expect("patch object")
                .clone(),
            Some(0),
        )
        .await
        .expect_err("stale revision conflicts");
        let settings_controller::SettingsWriteError::Conflict(facts) = &conflict else {
            panic!("stale write must surface as a conflict: {conflict:?}")
        };
        assert_eq!(
            facts.message,
            "settings namespace \"ui-chat\" changed since it was read (expected revision 0, now 1)"
        );
        assert_eq!(facts.expected, 0);
        assert_eq!(facts.actual, 1);

        settings_controller::SettingsFormsPort::update(
            &settings,
            "ui-chat",
            json!({"performanceUsage": "detailed"})
                .as_object()
                .expect("patch object")
                .clone(),
            Some(1),
        )
        .await
        .expect("current revision writes after the no-op write");
        let frame = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            observer_events.next(),
        )
        .await
        .expect("observer receives the concurrent client's write")
        .expect("event stream remains open");
        assert_eq!(frame["args"], json!(["ui-chat", 2]));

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
        let broker = RemoteEventBroker::new(None);
        backend.install_settings_event_broker(broker.clone());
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
        let mut remote_events = broker
            .open_remote_events(
                &json!({"args":{}}),
                PeerScope::owner(),
                dsh_api_gateway::units::u001::types::CancelToken::new(),
            )
            .expect("owner event stream opens");
        assert_eq!(
            remote_events.next().await.expect("ready frame")["type"],
            "ready"
        );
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
        let (saw_running, saw_completed, saw_activity) =
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                let mut saw_running = false;
                let mut saw_completed = false;
                let mut saw_activity = false;
                while !(saw_running && saw_completed && saw_activity) {
                    let frame = remote_events.next().await.expect("remote event frame");
                    match frame.get("event").and_then(Value::as_str) {
                        Some("api-session/status")
                            if frame["args"][0] == json!(session_id.as_str())
                                && frame["args"][1] == json!(true) =>
                        {
                            saw_running = true;
                        }
                        Some("api-session/status")
                            if frame["args"][0] == json!(session_id.as_str())
                                && frame["args"][1] == json!(false) =>
                        {
                            saw_completed = true;
                        }
                        Some("api-session/activity")
                            if frame["args"][0] == json!(session_id.as_str()) =>
                        {
                            saw_activity = true;
                        }
                        _ => {}
                    }
                }
                (saw_running, saw_completed, saw_activity)
            })
            .await
            .expect("live turn publishes status and activity invalidations");
        assert_eq!(
            (saw_running, saw_completed, saw_activity),
            (true, true, true)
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

    /// Live end-to-end proof for an externally installed GoECS plugin. The
    /// parent-owned run supplies a materialized payload root and the installed
    /// `agent/dsh-plugin.mjs` path; the sandbox lane has no NVIDIA key.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires NVIDIA_NIM_API_KEY, network access, a materialized legacy payload, and dsh-plugin-goecs"]
    async fn nvidia_nim_goecs_info_tool_turn_writes_durable_tool_events() {
        assert!(std::env::var("NVIDIA_NIM_API_KEY").is_ok(), "NVIDIA_NIM_API_KEY is required");
        let payload = std::env::var("DSH_TEST_LEGACY_PAYLOAD")
            .expect("DSH_TEST_LEGACY_PAYLOAD payload root required");
        let plugin = std::env::var("DSH_TEST_GOECS_PLUGIN")
            .expect("DSH_TEST_GOECS_PLUGIN must name agent/dsh-plugin.mjs");
        let root = test_root();
        if std::env::var("DSH_TOOL_TRACE_LOG").is_err() {
            unsafe {
                std::env::set_var(
                    "DSH_TOOL_TRACE_LOG",
                    root.join("goecs-tool-chain-trace.jsonl").display().to_string(),
                )
            };
        }
        let backend = BrowserBackend::open_with_options(
            &root,
            BrowserBackendOptions {
                legacy_tools: Some(LegacyToolingConfig {
                    payload_root: PathBuf::from(payload),
                    entries: vec![LegacyToolingEntry {
                        id: "goecs".into(),
                        specifier: plugin,
                        config: json!({ "stateDir": root.join("goecs-state").display().to_string() }),
                    }],
                }),
                ..Default::default()
            },
        )
        .await
        .expect("open backend with GoECS legacy tooling");
        let created = backend.session_create(SessionCreateRequest {
            workspace_id: None, cwd: Some(root.display().to_string()), session_id: None,
            agent_preset: None,
        }).await.expect("create session");
        let session_id = created["sessionId"].as_str().expect("session id").to_owned();
        backend.session_prompt(SessionPromptRequest {
            request_id: "request-nim-goecs-info".into(), session_id: session_id.as_str().into(),
            mode: dsh_api_session_controller::units::u003::wire::PromptMode::Queue,
            content: vec![dsh_api_session_controller::units::u003::wire::PromptContentPart::Text {
                text: "Use the goecs_info tool exactly once with action status. After the tool result returns, reply with only the word done.".into(),
            }], client_time_zone: None,
        }, None).await.expect("prompt accepted");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        loop {
            let (_header, events) = backend.read_session(&session_id).await.expect("read session");
            let kinds = events.iter().map(|event| event.kind.as_str()).collect::<Vec<_>>();
            if kinds.contains(&"turn/end") {
                assert!(kinds.contains(&"tool/call"), "missing tool/call in {kinds:?}\n{}", tool_chain_trace_tail());
                assert!(kinds.contains(&"tool/result"), "missing tool/result in {kinds:?}\n{}", tool_chain_trace_tail());
                let tool_events = events.iter()
                    .filter(|event| event.kind == "tool/call" || event.kind == "tool/result")
                    .map(|event| serde_json::to_string(&event.data).expect("tool json"))
                    .collect::<Vec<_>>().join(" ");
                assert!(tool_events.contains("goecs_info"), "expected goecs_info: {tool_events}\n{}", tool_chain_trace_tail());
                assert!(tool_events.contains("menus") || tool_events.contains("version"), "expected GoECS status payload: {tool_events}\n{}", tool_chain_trace_tail());
                println!("durable-goecs-tool-events-ok session={session_id} root={} kinds={kinds:?}", root.display());
                break;
            }
            if std::time::Instant::now() >= deadline {
                panic!("turn did not settle; kinds={kinds:?}\n{}", tool_chain_trace_tail());
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        let _ = std::fs::remove_dir_all(root);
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
    async fn session_create_publishes_added_before_workspace_attachment() {
        use futures::StreamExt;

        let root = test_root();
        let project = root.join("project");
        std::fs::create_dir_all(&project).expect("project directory");
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let broker = RemoteEventBroker::new(None);
        backend.install_settings_event_broker(broker.clone());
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
        let mut workspace_frames = backend.workspace_events.subscribe();
        while workspace_frames.try_recv().is_ok() {}

        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id: Some(workspace_id.as_str().into()),
                cwd: None,
                session_id: None,
                agent_preset: None,
            })
            .await
            .expect("create workspace session");
        let session_id = created["sessionId"]
            .as_str()
            .expect("created session id")
            .to_owned();

        let added = tokio::time::timeout(std::time::Duration::from_secs(1), async {
            loop {
                let frame = events.next().await.expect("remote event frame");
                if frame.get("event").and_then(Value::as_str) == Some("api-session/added") {
                    return frame;
                }
            }
        })
        .await
        .expect("session creation publishes api-session/added to every remote client");
        assert_eq!(added["args"][0]["sessionId"], json!(session_id.as_str()));
        let workspace_frame = workspace_frames
            .try_recv()
            .expect("workspace attachment publishes an upsert");
        let encoded = serde_json::to_value(workspace_frame).expect("workspace frame json");
        let upsert = encoded
            .get("workspace")
            .or_else(|| encoded.get("value"))
            .expect("upsert frame payload");
        assert_eq!(upsert["workspaceId"], json!(workspace_id));
        assert!(
            upsert["sessionIds"]
                .as_array()
                .expect("session ids")
                .iter()
                .any(|id| id.as_str() == Some(session_id.as_str())),
            "workspace upsert must carry the newly attached session"
        );

        backend
            .append_events(
                &session_id,
                vec![
                    event("turn/start", 0, json!({"turn": 1})).expect("turn start"),
                    event(
                        "turn/end",
                        1,
                        json!({"turn":1,"reason":{"kind":"completed"}}),
                    )
                    .expect("turn end"),
                ],
            )
            .await
            .expect("complete one turn before fork");
        let forked = backend
            .session_fork(SessionForkRequest {
                session_id: session_id.as_str().into(),
                at_seq: None,
                allow_migration: None,
            })
            .await
            .expect("fork workspace session");
        let child_id = forked["sessionId"].as_str().expect("fork id").to_owned();
        let fork_added = tokio::time::timeout(std::time::Duration::from_secs(1), async {
            loop {
                let frame = events.next().await.expect("remote event frame");
                if frame.get("event").and_then(Value::as_str) == Some("api-session/added")
                    && frame["args"][0]["sessionId"] == json!(child_id.clone())
                {
                    return frame;
                }
            }
        })
        .await
        .expect("fork publishes api-session/added to every remote client");
        assert_eq!(fork_added["args"][0]["sessionId"], json!(child_id));
        let fork_workspace_frame = tokio::time::timeout(std::time::Duration::from_secs(1), async {
            loop {
                match workspace_frames.recv().await {
                    Ok(frame) => {
                        let encoded = serde_json::to_value(frame).expect("workspace frame json");
                        let upsert = encoded
                            .get("workspace")
                            .or_else(|| encoded.get("value"))
                            .expect("upsert frame payload");
                        if upsert["sessionIds"].as_array().is_some_and(|ids| {
                            ids.iter().any(|id| id.as_str() == Some(child_id.as_str()))
                        }) {
                            return upsert.clone();
                        }
                    }
                    Err(error) => panic!("workspace follow channel failed: {error}"),
                }
            }
        })
        .await
        .expect("fork attachment publishes a workspace upsert");
        assert_eq!(fork_workspace_frame["workspaceId"], json!(workspace_id));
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
        ] {
            assert!(values.contains_key(key), "missing baseline key {key}");
        }
        assert_eq!(projections["asOfSeq"], json!(-1));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn follow_history_record_wire_carries_explicit_event_type() {
        let record = dsh_api_session_controller::units::u003::wire::SessionHistoryRecord::event(
            SessionWireEvent {
                event_type: "user/message".to_owned(),
                seq: 0,
                time: 1,
                data: json!({}),
                ignorable: None,
                source_event_seqs: None,
                surface_op: Some(json!("append")),
            },
        );
        let value = serde_json::to_value(&record).expect("serialize history record");
        assert_eq!(value["type"], json!("event"));
        assert_eq!(value["event"]["type"], json!("user/message"));
        let round_trip: dsh_api_session_controller::units::u003::wire::SessionHistoryRecord =
            serde_json::from_value(value).expect("deserialize oracle-shaped history record");
        assert_eq!(round_trip, record);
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
    async fn follow_stream_fans_out_events_to_two_clients_in_order_without_duplicates() {
        let (backend, session_id, root) = backend_with_session().await;
        let mut first = open_follow(&backend, &session_id).await;
        let mut second = open_follow(&backend, &session_id).await;
        assert_eq!(
            next_follow_frame(&mut first).await["type"],
            json!("snapshot")
        );
        assert_eq!(
            next_follow_frame(&mut second).await["type"],
            json!("snapshot")
        );

        for turn in 1..=3_u64 {
            let item =
                event("turn/start", turn - 1, json!({ "turn": turn })).expect("turn start event");
            backend
                .append_events(&session_id, vec![item])
                .await
                .expect("append turn start");
        }

        assert_eq!(next_event_seqs(&mut first, 3).await, vec![0, 1, 2]);
        assert_eq!(next_event_seqs(&mut second, 3).await, vec![0, 1, 2]);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(100), first.next())
                .await
                .is_err(),
            "first client receives no duplicated tail event"
        );
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(100), second.next())
                .await
                .is_err(),
            "second client receives no duplicated tail event"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn follow_stream_receives_events_when_session_materializes_after_opening() {
        let (backend, session_id, root) = backend_with_session().await;
        let core_id = CoreSessionId::from(session_id.as_str());
        let open_turn = event("turn/start", 0, json!({ "turn": 1 })).expect("open turn event");
        backend
            .append_events(&session_id, vec![open_turn])
            .await
            .expect("append open turn before close");
        backend
            .runtime
            .close_session(&core_id)
            .await
            .expect("close live session");
        let mut first = open_follow(&backend, &session_id).await;
        let mut second = open_follow(&backend, &session_id).await;
        assert_eq!(
            next_follow_frame(&mut first).await["type"],
            json!("snapshot")
        );
        assert_eq!(
            next_follow_frame(&mut second).await["type"],
            json!("snapshot")
        );

        let session = backend
            .runtime
            .resume_session(&core_id)
            .await
            .expect("resume session after followers opened");
        for turn in 1..=2_u64 {
            session
                .append(SessionEventInput {
                    kind: "turn/start".to_owned(),
                    data: json!({ "turn": turn }),
                    surface_op: None,
                    source_event_seqs: None,
                    ignorable: None,
                    time: None,
                })
                .expect("append through newly materialized session");
        }

        assert_eq!(next_event_seqs(&mut first, 3).await, vec![1, 2, 3]);
        assert_eq!(next_event_seqs(&mut second, 3).await, vec![1, 2, 3]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn follow_snapshot_applies_oracle_message_window() {
        let (backend, session_id, root) = backend_with_session().await;
        let events = (0..3)
            .map(|index| {
                event(
                    "user/message",
                    index,
                    json!({
                        "id": format!("user-{index}"),
                        "role": "user",
                        "content": [{"type":"text","text":format!("message {index}")}],
                        "source": {"kind":"user"}
                    }),
                )
                .expect("message event")
            })
            .collect::<Vec<_>>();
        backend
            .append_events(&session_id, events)
            .await
            .expect("append message history");
        let mut stream = backend
            .session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Session {
                    session_id: session_id.as_str().into(),
                },
                max_messages: Some(2),
                turn_window: None,
                activate: None,
                assistant_stream: None,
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
        assert_eq!(snapshot["cursor"], json!(2));
        assert_eq!(snapshot["hasMore"], json!(true));
        let records = snapshot["records"].as_array().expect("records array");
        assert_eq!(records.len(), 2, "maxMessages bounds the opening records");
        assert_eq!(records[0]["event"]["seq"], json!(1));
        assert_eq!(records[1]["event"]["seq"], json!(2));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn follow_stream_commits_assistant_event_before_terminal_frame() {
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
                agent.clone(),
                composer.frames(),
            );
        use dsh_core_agent_loop::TurnSession as _;
        let start: AssistantFrame = serde_json::from_value(json!({
            "type": "start",
            "attemptId": "attempt-ordered",
            "revision": 1,
            "turn": 1,
            "step": 1
        }))
        .expect("start frame");
        turn_session.publish_assistant_frame(start);
        let started = tokio::time::timeout(std::time::Duration::from_secs(1), stream.next())
            .await
            .expect("assistant start arrives live")
            .expect("start frame")
            .expect("frame ok")
            .expect("start value");
        assert_eq!(started["type"], json!("assistant-stream"));
        assert_eq!(started["frame"]["type"], json!("start"));
        let committed = agent
            .append_surface_event(
                "assistant/message",
                json!({
                    "turn": 1,
                    "step": 1,
                    "message": {
                        "id": "assistant-ordered",
                        "role": "assistant",
                        "content": [{"type":"text","text":"settled"}],
                        "source": {"kind":"model","provider":"fixture","model":"fixture"}
                    },
                    "stream": []
                }),
                json!("append"),
                None,
            )
            .expect("commit assistant message");
        let seq = committed.seq.get() as i64;
        let end: AssistantFrame = serde_json::from_value(json!({
            "type": "end",
            "attemptId": "attempt-ordered",
            "revision": 2,
            "index": 0,
            "outcome": {"kind":"committed","eventType":"assistant/message","seq":seq}
        }))
        .expect("end frame");
        turn_session.publish_assistant_frame(end);
        let durable = tokio::time::timeout(std::time::Duration::from_secs(1), stream.next())
            .await
            .expect("durable commit arrives before end")
            .expect("event frame")
            .expect("frame ok")
            .expect("event value");
        assert_eq!(durable["type"], json!("event"));
        assert_eq!(durable["event"]["type"], json!("assistant/message"));
        assert_eq!(durable["event"]["seq"], json!(seq));
        let terminal = tokio::time::timeout(std::time::Duration::from_secs(1), stream.next())
            .await
            .expect("terminal assistant frame follows its commit")
            .expect("end frame")
            .expect("frame ok")
            .expect("end value");
        assert_eq!(terminal["type"], json!("assistant-stream"));
        assert_eq!(terminal["frame"]["type"], json!("end"));
        assert_eq!(terminal["frame"]["outcome"]["seq"], json!(seq));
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
    async fn live_model_selection_reaches_control_stream_and_exact_projection_read() {
        let (backend, session_id, root) = backend_with_session().await;
        assert!(
            backend
                .projections
                .facade_of(&CoreSessionId::from(session_id.as_str()))
                .is_some(),
            "session creation retains the production live projection attachment"
        );
        let mut stream = backend
            .session_control_stream()
            .await
            .expect("control stream");
        let first = stream
            .next()
            .await
            .expect("baseline frame")
            .expect("frame ok")
            .expect("frame value");
        assert_eq!(first["type"], json!("baseline"));
        assert_eq!(
            first["value"]["projections"][&session_id]["values"]["modelSelection"],
            json!({ "lastUsed": null, "next": null }),
            "opening baseline uses the live facade's modelSelection wire view"
        );

        let selection = event(
            "model/selection",
            0,
            json!({ "provider": "nvidia-nim", "model": "nemotron", "reasoningEffort": "high" }),
        )
        .expect("model selection event");
        backend
            .append_events(&session_id, vec![selection])
            .await
            .expect("append model selection");
        let frame = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                let frame = stream
                    .next()
                    .await
                    .expect("control stream remains open")
                    .expect("frame ok")
                    .expect("frame value");
                if frame["type"] == json!("projection") {
                    break frame;
                }
            }
        })
        .await
        .expect("live projection frame arrives");
        assert_eq!(frame["sessionId"], json!(session_id.as_str()));
        assert_eq!(frame["seq"], json!(0));
        let change = frame["changes"]
            .as_array()
            .expect("changes")
            .iter()
            .find(|change| change["key"] == json!("modelSelection"))
            .expect("modelSelection change");
        assert_eq!(
            change["val"]["next"],
            json!({ "provider": "nvidia-nim", "model": "nemotron", "reasoningEffort": "high" })
        );

        let exact = backend
            .session_projections(SessionProjectionsRequest {
                session_id: session_id.as_str().into(),
            })
            .await
            .expect("exact projection read");
        assert_eq!(
            exact["values"]["modelSelection"]["next"]["model"],
            json!("nemotron")
        );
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
        selections: SyncMutex<Vec<(String, String, String)>>,
        forked: SyncMutex<Vec<String>>,
        cancelled: SyncMutex<Vec<String>>,
    }

    impl RecordingPort {
        fn new() -> Self {
            Self {
                prompts: SyncMutex::new(Vec::new()),
                selections: SyncMutex::new(Vec::new()),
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
            request: dsh_api_session_controller::units::u003::wire::SessionSelectModelRequest,
        ) -> Result<
            dsh_api_session_controller::units::u003::wire::SessionSelectModelValue,
            dsh_api_session_controller::units::u003::wire::RemoteFailure,
        > {
            self.selections.lock().expect("poisoned").push((
                request.session_id.as_str().to_owned(),
                request.provider.clone(),
                request.model.clone(),
            ));
            Ok(
                dsh_api_session_controller::units::u003::wire::SessionSelectModelValue {
                    selected: dsh_api_session_controller::units::u003::wire::ModelSelection {
                        provider: request.provider,
                        model: request.model,
                        reasoning_effort: request.reasoning_effort,
                    },
                },
            )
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

    #[tokio::test]
    async fn carrier_routes_select_model_through_command_port() {
        let (backend, session_id, root) = backend_with_session().await;
        let port = Arc::new(RecordingPort::new());
        backend.install_command_serving(Arc::new(
            dsh_api_session_controller::units::u003::host::SessionCommandServing::new(port.clone()),
        ));
        let value = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/selectModel",
            json!({
                "request": {
                    "sessionId": session_id,
                    "provider": "nvidia-nim",
                    "model": "nemotron",
                    "reasoningEffort": "high",
                }
            }),
        )
        .await
        .expect("selectModel unary is registered");
        assert_eq!(value["selected"]["model"], json!("nemotron"));
        assert_eq!(value["selected"]["reasoningEffort"], json!("high"));
        assert_eq!(
            port.selections.lock().expect("poisoned").as_slice(),
            &[(
                session_id.clone(),
                "nvidia-nim".to_owned(),
                "nemotron".to_owned()
            )]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// `session/modelCatalog` must project the deployment's composed
    /// executable route when no fuller LLM runtime is wired — the exact
    /// defect behind the picker rendering "No models available" despite
    /// working NIM turns. Oracle anchor: `buildModelCatalog` shape
    /// (`default`, `routableProviders`, non-empty `groups`, `failures`).
    #[tokio::test]
    async fn model_catalog_projects_composed_route_without_llm_runtime() {
        let root = test_root();
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let expected_provider = std::env::var("DSH_BROWSER_MODEL_PROVIDER")
            .unwrap_or_else(|_| "nvidia-nim".to_owned());
        let expected_model = std::env::var("DSH_BROWSER_MODEL")
            .unwrap_or_else(|_| "nvidia/nemotron-3.5-bolt-e4b".to_owned());
        let value = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/modelCatalog",
            json!({}),
        )
        .await
        .expect("model catalog resolves through the composed route");
        let groups = value["groups"].as_array().expect("groups is an array");
        assert_eq!(groups.len(), 1, "exactly the composed provider group");
        assert_eq!(groups[0]["id"], json!(expected_provider));
        let models = groups[0]["models"].as_array().expect("models is an array");
        assert_eq!(models.len(), 1, "exactly the composed executable model");
        assert_eq!(models[0]["id"], json!(expected_model));
        assert_eq!(value["routableProviders"], json!([expected_provider]));
        assert_eq!(value["default"]["provider"], json!(expected_provider));
        assert_eq!(value["default"]["model"], json!(expected_model));
        assert_eq!(value["failures"], json!([]));
    }

    /// The catalog's default selection follows the settings-document
    /// `llm.defaultModel` value exactly as the oracle's
    /// `agentDefaultModel.currentSelection()`, so a stored picker choice is
    /// the catalog default rather than the deployment fallback.
    #[tokio::test]
    async fn model_catalog_default_follows_settings_document_selection() {
        let root = test_root();
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        backend
            .settings
            .update(
                "llm".into(),
                json!({"defaultModel": {"provider": "stored-provider", "model": "stored-model"}}),
                None,
            )
            .await
            .expect("store default model selection");
        let value = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/modelCatalog",
            json!({}),
        )
        .await
        .expect("model catalog resolves through the composed route");
        assert_eq!(value["default"]["provider"], json!("stored-provider"));
        assert_eq!(value["default"]["model"], json!("stored-model"));
        // The provider group still reports exactly the composed executable
        // route: a stored selection outside it is availability-checked at
        // prompt admission, never advertised as servable.
        let groups = value["groups"].as_array().expect("groups is an array");
        assert_eq!(groups.len(), 1);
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

    #[tokio::test]
    async fn web_list_providers_reads_the_live_provider_registry() {
        let root = labeled_root("web-providers");
        let backend = browse_backend(&root, None).await;
        assert_eq!(backend.web_runtime().list_providers().fetch[0].id, "http");
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        let listed = invoke(&dispatcher, "web", "listProviders", json!({}))
            .await
            .expect("web/listProviders dispatches");
        assert_eq!(listed["search"], json!([]));
        assert_eq!(listed["fetch"][0]["id"], json!("http"));

        let namespaces =
            settings_controller::SettingsFormsPort::describe_redacted(&backend.settings)
                .expect("settings describe")
                .into_iter()
                .map(|row| row.ns)
                .collect::<BTreeSet<_>>();
        let shell_ns = if cfg!(windows) {
            "pwsh-sandbox"
        } else {
            "bash-sandbox"
        };
        for ns in [
            "agent-loop",
            shell_ns,
            "subagent",
            "subagent-model-selection-settings",
            "web",
            "web-deepseek-api",
            "web-search-deepseek",
        ] {
            assert!(namespaces.contains(ns), "missing settings namespace {ns}");
        }
        let _ = std::fs::remove_dir_all(root);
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
    /// End-to-end through the same Typert dispatcher the browser unary/stream
    /// carriers forward into: `workspaceFiles` endpoints must resolve, confine
    /// directory observations to the workspace, and stream change frames.
    #[tokio::test]
    async fn workspace_files_dispatcher_exports_full_endpoint_set() {
        let root = test_root();
        let workspace = root.join("workspace");
        std::fs::create_dir_all(workspace.join("sub")).expect("fixture dirs");
        std::fs::write(workspace.join("alpha.txt"), "first\nsecond\nthird\n").expect("alpha");
        std::fs::write(workspace.join("sub").join("beta.txt"), "nested\n").expect("beta");
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: Some(workspace.display().to_string()),
                session_id: None,
                agent_preset: None,
            })
            .await
            .expect("create session");
        let session_id = created["sessionId"].as_str().expect("session id").to_owned();
        let dispatcher = compose_dispatcher_with_backend(backend);
        let scope = json!({
            "sessionId": session_id,
            "workspaceRoot": workspace.display().to_string(),
        });
        let call = |method: &str, args: Value| {
            remote_namespace_request("workspaceFiles", method, args)
        };

        // The defect: every workspaceFiles endpoint used to fail resolution
        // with `no active Remote method exports this endpoint`.
        let listing = dispatcher
            .invoke(call("list", json!({"workspaceFileScope": scope, "path": ""})))
            .await
            .expect("workspaceFiles/list dispatches");
        let names: Vec<&str> = listing["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .filter_map(|entry| entry["name"].as_str())
            .collect();
        assert!(names.contains(&"alpha.txt"), "root listing contains alpha.txt: {names:?}");
        assert!(names.contains(&"sub"), "root listing contains sub: {names:?}");
        assert_eq!(listing["truncated"], json!(false));

        let nested = dispatcher
            .invoke(call("list", json!({"workspaceFileScope": scope, "path": "sub"})))
            .await
            .expect("workspaceFiles/list sub dispatches");
        assert_eq!(nested["path"], json!("sub"));
        assert_eq!(nested["entries"][0]["name"], json!("beta.txt"));

        // Directory observations stay workspace-scoped.
        let escape = dispatcher
            .invoke(call("list", json!({"workspaceFileScope": scope, "path": ".."})))
            .await
            .expect_err("workspaceFiles/list refuses workspace escape");
        assert_eq!(escape.code, "workspace-file/outside-workspace");

        let page = dispatcher
            .invoke(call(
                "read",
                json!({"workspaceFileScope": scope, "path": "alpha.txt", "range": {"offset": 2, "limit": 1}}),
            ))
            .await
            .expect("workspaceFiles/read dispatches");
        assert_eq!(page["text"], json!("second"));
        assert_eq!(page["lines"], json!(1));
        assert_eq!(page["eof"], json!(false));
        assert!(page["version"].is_string());

        let complete = dispatcher
            .invoke(call("read", json!({"workspaceFileScope": scope, "path": "alpha.txt"})))
            .await
            .expect("workspaceFiles/read whole file");
        assert_eq!(complete["text"], json!("first\nsecond\nthird"));
        assert_eq!(complete["eof"], json!(true));

        let stat = dispatcher
            .invoke(call("stat", json!({"workspaceFileScope": scope, "path": "alpha.txt"})))
            .await
            .expect("workspaceFiles/stat dispatches");
        assert_eq!(stat["bytes"], json!(19));
        assert!(stat["version"].is_string());

        let window = dispatcher
            .invoke(call(
                "readBytes",
                json!({"workspaceFileScope": scope, "path": "alpha.txt", "options": {"range": {"offset": 0, "length": 3}}}),
            ))
            .await
            .expect("workspaceFiles/readBytes dispatches");
        let data: Vec<u8> = window["data"]
            .as_array()
            .expect("byte array")
            .iter()
            .filter_map(|byte| byte.as_u64().map(|value| value as u8))
            .collect();
        assert_eq!(data, b"fir");
        assert_eq!(window["eof"], json!(false));

        // Search either runs through the packaged ripgrep sidecar or rejects
        // with the oracle's search-failed code; both prove endpoint resolution.
        match dispatcher
            .invoke(call(
                "search",
                json!({"workspaceFileScope": scope, "request": {"query": "alpha"}}),
            ))
            .await
        {
            Ok(result) => {
                assert!(
                    result["matches"]
                        .as_array()
                        .expect("matches")
                        .iter()
                        .any(|entry| entry["path"] == json!("alpha.txt"))
                );
            }
            Err(error) => {
                if std::env::var_os("DSH_TEST_REQUIRE_RG").is_some() {
                    panic!("packaged ripgrep search must succeed when the sidecar is installed: {error:?}");
                }
                assert_eq!(error.code, "workspace-file/search-failed");
            }
        }

        // The changes stream reports ready, then a versioned change frame for a
        // live invalidation of the watched file.
        let mut stream = dispatcher
            .stream(
                call("changes", json!({"workspaceFileScope": scope, "path": "alpha.txt"})),
                None,
            )
            .await
            .expect("workspaceFiles/changes opens");
        let ready = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
            .await
            .expect("ready timeout")
            .expect("ready frame")
            .expect("ready result")
            .expect("ready value");
        assert_eq!(ready["kind"], json!("ready"));
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        std::fs::write(workspace.join("alpha.txt"), "first\nsecond\nthird\nchanged\n")
            .expect("rewrite alpha");
        let mut saw_change = false;
        for _ in 0..20 {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
                .await
                .expect("change timeout")
                .expect("change frame")
                .expect("change result");
            if let Some(frame) = frame {
                if frame["kind"] == json!("change") {
                    assert!(frame["change"]["absolutePath"].is_string());
                    saw_change = true;
                    break;
                }
            }
        }
        assert!(saw_change, "watched file edit produced a change frame");
        drop(stream);
        let _ = std::fs::remove_dir_all(root);
    }
    /// End-to-end through the actual browser remote path: the same Axum router,
    /// admission cookie, unary envelope framing, and Gateway dispatch the
    /// browser's `unary_call` uses, asserting `workspaceFiles/list` resolves
    /// instead of failing with `no active Remote method exports this endpoint`.
    #[tokio::test]
    async fn workspace_files_list_resolves_through_browser_unary_http_path() {
        use axum::body::{Body, to_bytes};
        use axum::http::{Request, StatusCode, header};
        use tower::Service;

        let root = test_root();
        let workspace = root.join("workspace");
        std::fs::create_dir_all(&workspace).expect("fixture dir");
        std::fs::write(workspace.join("alpha.txt"), "first\n").expect("alpha");
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: Some(workspace.display().to_string()),
                session_id: None,
                agent_preset: None,
            })
            .await
            .expect("create session");
        let session_id = created["sessionId"].as_str().expect("session id").to_owned();
        let dispatcher = compose_dispatcher_with_backend(backend);
        let gateway = Arc::new(
            dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime::new(
                dispatcher,
                dsh_api_gateway::units::u001::host_events::RemoteEventBroker::new(None),
            ),
        );

        use dsh_host_authentication_token::units::u010c::{
            AuthenticationTokenRuntime, Config as AuthConfig, CredentialProviderFacade,
            InMemoryCredentialProvider, ProcessOwner,
        };
        let config = crate::webhost::WebHostConfig::ephemeral();
        let credentials = InMemoryCredentialProvider::default();
        let runtime = AuthenticationTokenRuntime::create(
            &ProcessOwner::new(),
            &credentials as &dyn CredentialProviderFacade,
            AuthConfig::default(),
        )
        .await
        .expect("auth runtime");
        let launch = runtime.entry_url("http://127.0.0.1:3080").expect("entry url").url;
        let launch = url::Url::parse(&launch).expect("launch url");
        let token = launch
            .query_pairs()
            .find(|(name, _)| name == "token")
            .map(|(_, value)| value.into_owned())
            .expect("launch token");
        let admission = crate::webhost::admission::AdmissionController::from_runtime(&config, runtime);
        let state = crate::webhost::WebHostState::with_admission(
            config,
            Some(gateway),
            Some(admission),
        )
        .expect("web host state");
        let mut router = crate::webhost::router(state);
        let connect = Request::builder()
            .uri(format!("/connect?token={token}"))
            .header(header::HOST, "127.0.0.1:3080")
            .body(Body::empty())
            .expect("connect request");
        let connect = router.call(connect).await.expect("connect response");
        assert_eq!(connect.status(), StatusCode::FOUND);
        let cookie = connect
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .next()
            .expect("session cookie")
            .to_str()
            .expect("cookie text")
            .split(';')
            .next()
            .expect("cookie pair")
            .to_owned();

        // Identical envelope shape to browser_app.rs `unary_call`.
        let body = json!({
            "type": "client-request",
            "rpcId": "browser-wsf-1",
            "method": "workspaceFiles/list",
            "payload": { "args": {
                "workspaceFileScope": {
                    "sessionId": session_id,
                    "workspaceRoot": workspace.display().to_string(),
                },
                "path": "",
            } },
        });
        let request = Request::builder()
            .method("POST")
            .uri("/api/workspaceFiles/list")
            .header(header::HOST, "127.0.0.1:3080")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&body).expect("body bytes")))
            .expect("rpc request");
        let response = router.call(request).await.expect("rpc response");
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 16 * 1024).await.expect("rpc body");
        let envelope: Value = serde_json::from_slice(&body).expect("envelope json");
        assert_eq!(envelope["rpcId"], json!("browser-wsf-1"));
        assert!(
            envelope["result"]["ok"] == json!(true),
            "workspaceFiles/list must succeed through the browser path: {envelope}"
        );
        let entries = envelope["result"]["value"]["entries"]
            .as_array()
            .expect("listing entries");
        assert!(
            entries.iter().any(|entry| entry["name"] == json!("alpha.txt")),
            "listing must contain the fixture file: {entries:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

