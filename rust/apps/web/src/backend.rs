//! Browser product backend composition.
//!
//! This module is the composition root between the canonical Typert gateway and
//! the migrated Workspace/Session domain implementations. It registers real
//! Remote methods; it does not implement a parallel browser protocol.

use std::collections::HashMap;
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
    GatewayInvocation, RegisteredRemoteMethod, RemoteMethodHandler, TypertGatewayDispatcher,
};
use dsh_api_gateway::units::u001::host_events::RemoteEventBroker;
use dsh_api_gateway::units::u001::types::{
    InvocationDescriptor, InvocationParameterDescriptor, InvocationParameterSource,
    InvocationReceiver, RemoteMethodMode, TypertCodec, UplinkDescriptor,
};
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
use dsh_core::events::EventEnvelope;
use dsh_core::ids::{SessionId as CoreSessionId, SessionSeq};
use dsh_core::session_header::{SessionHeader as CoreSessionHeader, find_inherited_event_count};
use dsh_core_agent_loop::{AssistantEventType, AssistantFrame, AssistantSettlement, AttemptId};
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput};
use dsh_core_tools::units::u022a::ToolRegistry;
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
use dsh_interaction_permission_presets::units::u006b::{
    ApprovalPolicy, LiveSessions, PERMISSIONS_PROJECTION_KEY, PERMISSIONS_STATE_VERSION,
    PermissionPresetService, PermissionPresetSetRequest, PermissionPresetsConfig,
    PermissionProjectionState, PermissionSession, PresetSpec, PresetTable, SandboxMode,
    SessionEventView, apply_permission_event,
};
use dsh_llm_llm::units::u085b::types::LlmModelDiscoveryRequest;
use dsh_llm_llm::units::u085c::runtime::LlmRuntime;
use dsh_session_session_persistence::{
    SessionPersistence, SessionPersistenceRuntime, SessionPersistenceRuntimeError,
};
use dsh_session_session_persistence_jsonl::JsonlCompression;
use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;
use dsh_session_session_projection::integration::{SessionProjectionRuntime, projection_event};
use dsh_session_session_projection::units::u038a::{
    ProjectionDefinition, ProjectionEvent, ProjectionSession, ProjectionWire,
};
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
use tokio::sync::{Mutex as AsyncMutex, Mutex, broadcast};
use tokio_util::sync::CancellationToken as TokioCancellationToken;

use crate::account_backend::AccountBackend;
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

fn encode(value: impl Serialize) -> Result<Value, RemoteFailure> {
    serde_json::to_value(value)
        .map_err(|error| internal(format!("result serialization failed: {error}")))
}

const SETTINGS_CATALOG_JSON: &str = include_str!("settings_catalog.json");

fn settings_catalog() -> &'static Value {
    static CATALOG: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(SETTINGS_CATALOG_JSON)
            .expect("embedded oracle settings catalog parses")
    })
}

fn settings_catalog_entry(ns: &str) -> Option<&'static Value> {
    settings_catalog().get(ns)
}

/// Serialized schemastery form exactly as the TypeScript oracle's
/// `volatileForm(Config).toJSON()` exposes it for this namespace.
fn settings_namespace_schema(ns: &str) -> Value {
    settings_catalog_entry(ns)
        .and_then(|entry| entry.get("schema"))
        .cloned()
        .unwrap_or_else(|| json!({"type":"object","meta":{"default":{}},"dict":{}}))
}

fn settings_schema_node(
    ns: &str,
) -> Result<dsh_settings_settings::units::u041a::SchemaNode, RemoteFailure> {
    dsh_settings_settings::units::u041a::SchemaNode::from_json_value(settings_namespace_schema(ns))
        .map_err(|error| {
            internal(format!(
                "invalid embedded settings schema for {ns}: {error}"
            ))
        })
}

/// Resolved composition base of the volatile form. The catalog JSON is
/// generated from the oracle by validating each shipped Config and projecting
/// its volatile form, so schema defaults live here rather than being repeated
/// in the user layer.
fn settings_base_value(ns: &str) -> Value {
    settings_catalog_entry(ns)
        .and_then(|entry| entry.get("defaultValue"))
        .cloned()
        .unwrap_or_else(|| json!({}))
}

/// Raw inherited volatile form used by writes. This is deliberately not the
/// schema-resolved `base`: oracle replacement and unset semantics pin only
/// values explicitly present in composition layers, never schema defaults.
fn settings_write_base(ns: &str) -> Value {
    settings_catalog_entry(ns)
        .and_then(|entry| entry.get("writeBase"))
        .cloned()
        .unwrap_or_else(|| json!({}))
}

fn settings_access_tree(ns: &str) -> Option<&'static Value> {
    settings_catalog_entry(ns).and_then(|entry| entry.get("volatileAccess"))
}

fn access_path_allowed(access: &Value, path: &[&str]) -> bool {
    if access.as_bool().unwrap_or(false) {
        return true;
    }
    let Some(first) = path.first() else {
        return false;
    };
    access
        .get("dict")
        .and_then(|dict| dict.get(*first))
        .is_some_and(|child| access_path_allowed(child, &path[1..]))
}

/// Port of the oracle's recursive `validatePaths`: a key beneath a wholly
/// volatile node is free-form, while a partially volatile object admits only
/// paths that continue toward a volatile descendant.
fn validate_access_paths(
    value: &Value,
    access: &Value,
    path: &mut Vec<String>,
) -> Result<(), RemoteFailure> {
    if access.as_bool().unwrap_or(false) {
        return Ok(());
    }
    let Some(object) = value.as_object() else {
        return Ok(());
    };
    for (key, child) in object {
        path.push(key.clone());
        let child_access = access.get("dict").and_then(|dict| dict.get(key));
        let allowed = match child_access {
            Some(child_access) if child_access.as_bool().unwrap_or(false) => true,
            Some(child_access) if child.is_object() => {
                validate_access_paths(child, child_access, path)?;
                true
            }
            _ => false,
        };
        if !allowed {
            return Err(bad_request(format!(
                "Config field \"{}\" is not volatile",
                path.join(".")
            )));
        }
        path.pop();
    }
    Ok(())
}

fn settings_auto_generate(ns: &str) -> bool {
    !matches!(
        ns,
        "agent-default-model"
            | "llm-deepseek"
            | "product-analytics"
            | "ui-settings-general"
            | "ui-settings-account"
            | "ui-chat"
            | "ui-conversation"
            | "ui-settings"
            | "locale"
            | "ui-theme"
            | "permission"
            | "agent-preset-registry"
            | "llm-pi-ai"
    )
}

fn project_settings_form(ns: &str, value: &Value) -> Result<Value, RemoteFailure> {
    let schema = settings_schema_node(ns)?;
    Ok(dsh_settings_settings::units::u041a::project_form(
        &schema, value,
    ))
}

/// Validate one sparse volatile user section against the oracle schema.
/// Ordinary configuration keys are rejected through the oracle-equivalent
/// recursive volatile-path walk before the non-strict schemastery walk;
/// content beneath a volatile root is then type-checked by the ported schema
/// walker.
fn validate_settings_access(ns: &str, value: &Value) -> Result<(), RemoteFailure> {
    if !value.is_object() {
        return Err(bad_request("Config root must be a plain object"));
    }
    let access = settings_access_tree(ns)
        .ok_or_else(|| internal(format!("missing volatile access metadata for {ns}")))?;
    validate_access_paths(value, access, &mut Vec::new())
}

fn validate_settings_type(ns: &str, value: &Value) -> Result<(), RemoteFailure> {
    let service = dsh_client_ui_settings::units::u155a::SettingsSchemaService::default();
    let schema = service
        .rehydrate(&settings_namespace_schema(ns))
        .map_err(|error| {
            internal(format!(
                "invalid embedded settings schema for {ns}: {error}"
            ))
        })?;
    service
        .validate(&schema, value)
        .map_err(|error| bad_request(error))
}

#[cfg(test)]
fn validate_settings_user_section(ns: &str, value: &Value) -> Result<(), RemoteFailure> {
    validate_settings_access(ns, value)?;
    validate_settings_type(ns, value)
}

fn json_member<'a>(node: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    match node? {
        Value::Object(object) => object.get(key),
        Value::Array(array) => key.parse::<usize>().ok().and_then(|index| array.get(index)),
        _ => None,
    }
}

fn json_path<'a>(root: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter()
        .fold(Some(root), |node, key| json_member(node, key))
}

#[cfg(test)]
mod settings_catalog_tests {
    use super::*;

    fn schema_node(ns: &str, key: &str) -> Value {
        let schema = settings_namespace_schema(ns);
        let refs = schema
            .get("refs")
            .expect("schema refs")
            .as_object()
            .expect("refs object");
        let root = refs[schema["uid"]
            .as_u64()
            .expect("numeric uid")
            .to_string()
            .as_str()]
        .clone();
        let reference = root["dict"][key]
            .as_u64()
            .expect("field reference")
            .to_string();
        refs[reference.as_str()].clone()
    }

    #[test]
    fn catalog_is_the_oracle_schemastery_envelope_not_json_schema() {
        let schema = settings_namespace_schema("ui-theme");
        assert!(schema.get("uid").is_some());
        assert!(schema.get("refs").is_some());
        assert!(schema.get("properties").is_none());
        let preference = schema_node("ui-theme", "preference");
        assert_eq!(preference["type"], "union");
        assert_eq!(preference["meta"]["default"], "system");
        assert!(preference["meta"].get("writable").is_none());
    }

    #[test]
    fn oracle_defaults_include_chat_upload_and_account_scalar_usage() {
        assert_eq!(settings_base_value("ui-conversation")["busyEnter"], "queue");
        assert_eq!(
            settings_base_value("ui-conversation")["maxConcurrentFileUploads"],
            2
        );
        assert_eq!(
            settings_base_value("ui-settings-account")["usage"],
            "compact"
        );
        assert_eq!(
            settings_base_value("ui-settings-account")["developerTools"],
            false
        );
        assert_eq!(settings_base_value("ui-theme")["fontSize"], 14);
        assert_eq!(settings_base_value("permission"), json!({}));
    }

    #[test]
    fn validation_rejects_wrong_type_enum_and_nonvolatile_key() {
        for (ns, value) in [
            ("ui-theme", json!({"fontSize": 9})),
            ("ui-chat", json!({"performanceUsage": "verbose"})),
            ("ui-settings", json!({"enabled": "yes"})),
            ("permission", json!({"presets": {}})),
        ] {
            assert!(
                validate_settings_user_section(ns, &value).is_err(),
                "{ns} accepted invalid write {value}"
            );
        }
        assert!(validate_settings_user_section("ui-theme", &json!({"fontSize": 15})).is_ok());
        assert!(
            validate_settings_user_section("ui-chat", &json!({"performanceUsage": "compact"}))
                .is_ok()
        );
    }

    #[test]
    fn catalog_covers_chat_and_model_settings_namespaces() {
        for ns in [
            "agent-default-model",
            "ui-chat",
            "ui-conversation",
            "ui-theme",
            "locale",
            "shortcuts",
            "connection",
            "ui-settings-models",
            "llm-deepseek",
            "llm-deepseek-account",
            "llm-pi-ai",
        ] {
            let entry = settings_catalog_entry(ns).unwrap_or_else(|| panic!("missing {ns}"));
            assert!(entry["schema"].is_object(), "{ns} schema");
            assert!(entry["defaultValue"].is_object(), "{ns} defaults");
            assert!(
                entry.get("volatileAccess").is_some(),
                "{ns} access metadata"
            );
        }
        assert_eq!(
            settings_base_value("agent-default-model"),
            json!({"provider":"deepseek-official","model":"deepseek-flash"})
        );
        assert_eq!(settings_base_value("shortcuts")["stopSequenceMs"], 500);
        assert!(!settings_auto_generate("agent-default-model"));
        assert!(!settings_auto_generate("llm-deepseek"));
        assert!(settings_auto_generate("llm-deepseek-account"));
        assert!(settings_auto_generate("ui-settings-models"));
    }

    #[test]
    fn legacy_effective_values_diff_back_to_sparse_user_layers() {
        let base = json!({"a":1,"nested":{"keep":true,"change":"base"},"same":[1]});
        let effective = json!({"a":1,"nested":{"keep":true,"change":"user"},"same":[1],"added":2});
        assert_eq!(
            sparse_user_diff(&effective, &base),
            json!({"nested":{"change":"user"},"added":2})
        );
    }

    #[tokio::test]
    async fn writes_layer_persist_conflict_and_mutate_object_forms() {
        let root = std::env::temp_dir().join(format!(
            "dsh-settings-backend-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).expect("temp root");
        let backend = SettingsBackend::open(&root).await.expect("open settings");
        let described = backend.describe().expect("describe");
        let chat = described["namespaces"]
            .as_array()
            .expect("namespaces")
            .iter()
            .find(|row| row["ns"] == "ui-chat")
            .expect("ui-chat namespace");
        assert_eq!(chat["value"]["performanceUsage"], "detailed");
        assert_eq!(chat["base"]["linkOpening"], "sidebar");
        assert_eq!(chat["user"], json!({}));

        let updated = backend
            .update(
                "ui-chat".into(),
                json!({"performanceUsage":"compact"}),
                Some(0),
            )
            .await
            .expect("update");
        assert_eq!(updated["revision"], 1);
        assert_eq!(updated["user"], json!({"performanceUsage":"compact"}));
        assert_eq!(updated["value"]["performanceUsage"], "compact");
        assert_eq!(updated["value"]["linkOpening"], "sidebar");

        let unchanged = backend
            .update(
                "ui-chat".into(),
                json!({"performanceUsage":"compact"}),
                Some(1),
            )
            .await
            .expect("unchanged write");
        assert_eq!(unchanged["revision"], 1);

        let conflict = backend
            .update(
                "ui-chat".into(),
                json!({"performanceUsage":"detailed"}),
                Some(0),
            )
            .await
            .expect_err("stale revision");
        assert_eq!(conflict.code, "settings/conflict");

        let mutated = backend
            .mutate(
                "llm-pi-ai".into(),
                json!([
                    {"op":"set","path":["providers","custom"],"value":{"api":"openai-completions","baseURL":"https://example.test/v1","models":[{"id":"x"}]}},
                    {"op":"set","path":["providers","custom","models",0,"id"],"value":"y"}
                ]),
                Some(0),
            )
            .await
            .expect("object-form mutate");
        assert_eq!(
            mutated["user"]["providers"]["custom"]["models"][0]["id"],
            "y"
        );
        assert_eq!(
            mutated["value"]["providers"]["custom"]["api"],
            "openai-completions"
        );

        let replaced = backend
            .replace(
                "ui-conversation".into(),
                json!({"busyEnter":"steer"}),
                Some(0),
            )
            .await
            .expect("replace writes only the replacement over raw inherited config");
        assert_eq!(replaced["revision"], 1);
        assert_eq!(replaced["user"], json!({"busyEnter":"steer"}));
        assert_eq!(replaced["value"]["busyEnter"], "steer");
        assert_eq!(replaced["value"]["maxConcurrentFileUploads"], 2);

        let unset = backend
            .mutate(
                "ui-conversation".into(),
                json!([{"op":"unset","path":["busyEnter"]}]),
                Some(1),
            )
            .await
            .expect("object unset restores inherited resolution");
        assert_eq!(unset["revision"], 2);
        assert_eq!(unset["user"], json!({}));
        assert_eq!(unset["value"]["busyEnter"], "queue");

        let model = backend
            .replace(
                "agent-default-model".into(),
                json!({"model":"deepseek-v4-pro"}),
                Some(0),
            )
            .await
            .expect("replace pins explicitly inherited composition values");
        assert_eq!(
            model["user"],
            json!({"provider":"deepseek-official","model":"deepseek-v4-pro"})
        );
        let model_reset = backend
            .replace("agent-default-model".into(), json!({}), Some(1))
            .await
            .expect("empty replace canonicalizes back to the inherited entry");
        assert_eq!(model_reset["user"], json!({}));
        assert_eq!(model_reset["value"]["model"], "deepseek-flash");

        let invalid = backend
            .update("ui-theme".into(), json!({"fontSize":9}), None)
            .await
            .expect_err("schema type/range rejection");
        assert_eq!(invalid.code, "settings/rejected");
        assert_eq!(invalid.details["ns"], "ui-theme");

        drop(backend);
        let reopened = SettingsBackend::open(&root).await.expect("reopen settings");
        let described = reopened.describe().expect("describe reopened");
        let chat = described["namespaces"]
            .as_array()
            .expect("namespaces")
            .iter()
            .find(|row| row["ns"] == "ui-chat")
            .expect("ui-chat namespace");
        assert_eq!(chat["user"]["performanceUsage"], "compact");
        let pi = described["namespaces"]
            .as_array()
            .expect("namespaces")
            .iter()
            .find(|row| row["ns"] == "llm-pi-ai")
            .expect("llm-pi-ai namespace");
        assert_eq!(pi["user"]["providers"]["custom"]["models"][0]["id"], "y");
        let conversation = described["namespaces"]
            .as_array()
            .expect("namespaces")
            .iter()
            .find(|row| row["ns"] == "ui-conversation")
            .expect("ui-conversation namespace");
        assert_eq!(conversation["user"], json!({}));
        assert_eq!(conversation["value"]["busyEnter"], "queue");
        assert_eq!(conversation["value"]["maxConcurrentFileUploads"], 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn nested_object_form_sections_validate_and_unknown_top_level_is_rejected() {
        assert!(
            validate_settings_user_section(
                "llm-pi-ai",
                &json!({"providers":{"custom":{"api":"openai-completions","baseURL":"https://example.test/v1","models":[{"id":"x"}]}}})
            )
            .is_ok()
        );
        assert!(
            validate_settings_user_section("llm-pi-ai", &json!({"providers":{"custom":{"api":7}}}))
                .is_err()
        );
        assert!(validate_settings_user_section("llm-pi-ai", &json!({"unknown":{}})).is_err());
    }
}

#[derive(Clone)]
pub(crate) struct SettingsBackend {
    file: Arc<PathBuf>,
    pub(crate) state: Arc<SyncMutex<Value>>,
    events: Arc<SyncMutex<Option<RemoteEventBroker>>>,
}

/// Recover the sparse override whose merge over `base` reproduces a legacy
/// effective value. Objects recurse because `mergeLayers` merges objects;
/// scalars and arrays compare wholesale.
fn sparse_user_diff(effective: &Value, base: &Value) -> Value {
    let (Some(effective), Some(base)) = (effective.as_object(), base.as_object()) else {
        return if effective == base {
            json!({})
        } else {
            effective.clone()
        };
    };
    let mut out = serde_json::Map::new();
    for (key, value) in effective {
        match base.get(key) {
            Some(base_value) if base_value == value => {}
            Some(base_value) if value.is_object() && base_value.is_object() => {
                let child = sparse_user_diff(value, base_value);
                if child.as_object().is_some_and(|child| !child.is_empty()) {
                    out.insert(key.clone(), child);
                }
            }
            _ => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    Value::Object(out)
}

fn settings_rejected(ns: &str, message: impl Into<String>) -> RemoteFailure {
    RemoteFailure::with_details(
        "settings/rejected",
        message.into(),
        json!({"ns": ns})
            .as_object()
            .expect("details object")
            .clone(),
    )
}

impl SettingsBackend {
    async fn open(state_root: &Path) -> Result<Self, String> {
        let file = state_root.join("settings.json");
        let mut rows = match tokio::fs::read_to_string(&file).await {
            Ok(text) => serde_json::from_str::<Value>(&text)
                .map_err(|error| format!("invalid settings store: {error}"))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => json!({}),
            Err(error) => return Err(error.to_string()),
        };
        if !rows.is_object() {
            return Err("invalid settings store: root must be an object".into());
        }
        let catalog_names = settings_catalog()
            .as_object()
            .expect("catalog object")
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        rows.as_object_mut()
            .expect("settings object")
            .retain(|ns, _| catalog_names.iter().any(|known| known == ns));
        for ns in &catalog_names {
            rows.as_object_mut()
                .expect("settings object")
                .entry(ns.clone())
                .or_insert_with(|| {
                    json!({
                        "base": settings_base_value(ns),
                        "revision": 0,
                    })
                });
        }
        // Wave-17 stores held one effective `value`. Interpret it once as the
        // sparse user layer whose overlay reproduces that effective value, while
        // the catalog-owned base is refreshed on every launch.
        for (ns, row) in rows.as_object_mut().expect("settings object").iter_mut() {
            let Some(object) = row.as_object_mut() else {
                return Err("invalid settings store: namespace rows must be objects".into());
            };
            let base = settings_base_value(ns);
            if !object.contains_key("user")
                && let Some(value) = object.remove("value")
                && value.is_object()
            {
                object.insert("user".into(), sparse_user_diff(&value, &base));
            }
            object.insert("base".into(), base);
            if object.get("user") == Some(&settings_write_base(ns)) {
                object.remove("user");
            }
        }
        let backend = Self {
            file: Arc::new(file),
            state: Arc::new(SyncMutex::new(rows)),
            events: Arc::new(SyncMutex::new(None)),
        };
        backend.persist().await.map_err(|error| error.message)?;
        Ok(backend)
    }

    fn layer(row: &Value, name: &str, ns: &str) -> Value {
        row.get(name).cloned().unwrap_or_else(|| {
            if name == "base" {
                settings_base_value(ns)
            } else {
                json!({})
            }
        })
    }

    fn effective_value(ns: &str, row: &Value) -> Value {
        let base = Self::layer(row, "base", ns);
        if let Some(user) = row.get("user") {
            dsh_settings_settings::units::u041a::merge_layers(&base, user)
        } else {
            base
        }
    }

    fn namespace_row(ns: &str, row: &Value) -> Value {
        let revision = row.get("revision").and_then(Value::as_u64).unwrap_or(0);
        let mut value = Self::effective_value(ns, row);
        let mut base = Self::layer(row, "base", ns);
        let mut user = row
            .get("user")
            .filter(|user| user.is_object())
            .cloned()
            .unwrap_or_else(|| json!({}));
        let mut secrets = Vec::new();
        if let Ok(schema) = settings_schema_node(ns) {
            let redacted =
                dsh_settings_settings::units::u041a::redact_secrets(&schema, Some(&value));
            if let Some(redacted_value) = redacted.value {
                value = redacted_value;
            }
            secrets = redacted
                .secrets
                .into_iter()
                .map(|secret| json!({"path": secret.path, "set": secret.set}))
                .collect();
            if let Some(redacted_base) =
                dsh_settings_settings::units::u041a::redact_secrets(&schema, Some(&base)).value
            {
                base = redacted_base;
            }
            if let Some(redacted_user) =
                dsh_settings_settings::units::u041a::redact_secrets(&schema, Some(&user)).value
            {
                user = redacted_user;
            }
        }
        json!({
            "ns": ns,
            "autoGenerate": settings_auto_generate(ns),
            "schema": settings_namespace_schema(ns),
            "value": value,
            "base": base,
            "user": user,
            "applies": "live",
            "secrets": secrets,
            "revision": revision,
        })
    }

    fn describe(&self) -> Result<Value, RemoteFailure> {
        let rows = self.state.lock().expect("settings state poisoned");
        let mut namespaces = rows
            .as_object()
            .map(|rows| {
                rows.iter()
                    .map(|(ns, row)| {
                        let projected = {
                            let mut projected = row.clone();
                            if let Some(object) = projected.as_object_mut() {
                                for layer in ["base", "user"] {
                                    if let Some(value) = object.get(layer).cloned()
                                        && let Ok(form) = project_settings_form(ns, &value)
                                    {
                                        object.insert(layer.into(), form);
                                    }
                                }
                            }
                            projected
                        };
                        Self::namespace_row(ns, &projected)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        namespaces.sort_by(|left, right| {
            left.get("ns")
                .and_then(Value::as_str)
                .cmp(&right.get("ns").and_then(Value::as_str))
        });
        Ok(json!({"writable": true, "hasDocument": true, "namespaces": namespaces}))
    }

    /// Current volatile `permission.defaultPreset` user setting. `null` and
    /// absence both mean the schema/config fallback, matching the oracle's
    /// nullish volatile read.
    fn permission_default_preset(&self) -> Option<String> {
        self.state
            .lock()
            .expect("settings state poisoned")
            .get("permission")
            .and_then(|row| row.get("value"))
            .and_then(|value| value.get("defaultPreset"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    async fn persist(&self) -> Result<(), RemoteFailure> {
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

    fn set_event_broker(&self, broker: RemoteEventBroker) {
        *self.events.lock().expect("settings events poisoned") = Some(broker);
    }

    async fn write(
        &self,
        ns: String,
        expected: Option<u64>,
        change: impl FnOnce(Value, Value) -> Result<Value, RemoteFailure>,
    ) -> Result<Value, RemoteFailure> {
        if settings_catalog_entry(&ns).is_none() {
            return Err(RemoteFailure::with_details(
                "settings/rejected",
                format!("No configurable plugin entry \"{ns}\""),
                json!({"ns": ns})
                    .as_object()
                    .expect("details object")
                    .clone(),
            ));
        }
        let namespace = ns.clone();
        let mut write_changed = false;
        {
            let mut rows = self.state.lock().expect("settings state poisoned");
            let row = rows
                .as_object_mut()
                .ok_or_else(|| internal("invalid settings store"))?
                .get_mut(&ns)
                .ok_or_else(|| internal("invalid settings namespace"))?;
            let revision = row.get("revision").and_then(Value::as_u64).unwrap_or(0);
            if let Some(expected) = expected
                && expected != revision
            {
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
            let previous_user = row.get("user").cloned();
            let current_raw = previous_user.clone().unwrap_or_else(|| json!({}));
            let current = project_settings_form(&ns, &current_raw)?;
            let resolved_base = project_settings_form(&ns, &Self::layer(row, "base", &ns))?;
            let write_base = project_settings_form(&ns, &settings_write_base(&ns))?;
            let change_base = write_base.clone();
            let next = change(current, change_base)
                .map_err(|error| settings_rejected(&ns, error.message))?;
            validate_settings_access(&ns, &next)
                .map_err(|error| settings_rejected(&ns, error.message))?;
            let effective =
                dsh_settings_settings::units::u041a::merge_layers(&resolved_base, &next);
            validate_settings_type(&ns, &effective)
                .map_err(|error| settings_rejected(&ns, error.message))?;
            let next_user = (next != write_base).then_some(next);
            write_changed = previous_user != next_user;
            let row_object = row.as_object_mut().expect("namespace object");
            if let Some(next_user) = next_user {
                row_object.insert("user".into(), next_user);
            } else {
                row_object.remove("user");
            }
            if write_changed {
                row["revision"] = json!(revision + 1);
            }
        }
        self.persist().await?;
        let row = {
            let rows = self.state.lock().expect("settings state poisoned");
            rows.get(&namespace)
                .cloned()
                .ok_or_else(|| internal("invalid settings namespace"))?
        };
        let revision = row.get("revision").and_then(Value::as_u64).unwrap_or(0);
        if write_changed
            && let Some(broker) = self
                .events
                .lock()
                .expect("settings events poisoned")
                .as_ref()
        {
            broker.publish_notification(
                "settings/document-updated",
                vec![json!(namespace), json!(revision)],
            );
        }
        Ok(Self::namespace_row(&namespace, &row))
    }

    pub(crate) async fn update(
        &self,
        ns: String,
        patch: Value,
        expected: Option<u64>,
    ) -> Result<Value, RemoteFailure> {
        self.write(ns, expected, move |current, _base| {
            if !patch.is_object() {
                return Err(bad_request("Config $ contains a non-plain root"));
            }
            Ok(dsh_settings_settings::units::u041a::merge_layers(
                &current, &patch,
            ))
        })
        .await
    }

    async fn replace(
        &self,
        ns: String,
        replacement: Value,
        expected: Option<u64>,
    ) -> Result<Value, RemoteFailure> {
        self.write(ns, expected, move |_current, base| {
            if !replacement.is_object() {
                return Err(bad_request("Config $ contains a non-plain root"));
            }
            Ok(dsh_settings_settings::units::u041a::merge_layers(
                &base,
                &replacement,
            ))
        })
        .await
    }

    async fn mutate(
        &self,
        ns: String,
        ops: Value,
        expected: Option<u64>,
    ) -> Result<Value, RemoteFailure> {
        let schema = settings_schema_node(&ns)?;
        let access = settings_access_tree(&ns)
            .cloned()
            .ok_or_else(|| internal(format!("missing volatile access metadata for {ns}")))?;
        self.write(ns, expected, move |current, base| {
            let Some(ops) = ops.as_array() else {
                return Err(bad_request("settings ops must be an array"));
            };
            let mut value = current;
            for op in ops {
                let path = op
                    .get("path")
                    .and_then(Value::as_array)
                    .and_then(|path| {
                        path.iter()
                            .map(|part| {
                                part.as_str()
                                    .map(str::to_owned)
                                    .or_else(|| part.as_u64().map(|index| index.to_string()))
                            })
                            .collect::<Option<Vec<_>>>()
                    })
                    .ok_or_else(|| bad_request("invalid settings path"))?;
                if path.len() > 32 {
                    return Err(bad_request("invalid settings path"));
                }
                let path_refs = path.iter().map(String::as_str).collect::<Vec<_>>();
                if !path.is_empty() && !access_path_allowed(&access, &path_refs) {
                    return Err(bad_request(format!(
                        "Config field \"{}\" is not volatile",
                        path.join(".")
                    )));
                }
                let operation = match op.get("op").and_then(Value::as_str) {
                    Some("set") => {
                        let Some(value) = op.get("value").cloned() else {
                            return Err(bad_request("invalid settings value"));
                        };
                        dsh_settings_settings::units::u041a::SettingsPathOp::Set {
                            path: path.clone(),
                            value,
                        }
                    }
                    Some("unset") => {
                        let parent = path[..path.len().saturating_sub(1)]
                            .iter()
                            .fold(Some(&value), |node, key| json_member(node, key));
                        let inherited = json_path(&base, &path_refs).cloned();
                        if inherited.is_some() && !matches!(parent, Some(Value::Array(_))) {
                            dsh_settings_settings::units::u041a::SettingsPathOp::Set {
                                path: path.clone(),
                                value: inherited.expect("checked inherited"),
                            }
                        } else {
                            dsh_settings_settings::units::u041a::SettingsPathOp::Unset {
                                path: path.clone(),
                            }
                        }
                    }
                    _ => return Err(bad_request("invalid settings operation")),
                };
                value = Value::Object(
                    dsh_settings_settings::units::u041a::apply_path_op(&value, &operation, &schema)
                        .map_err(bad_request)?,
                );
            }
            Ok(value)
        })
        .await
    }
}

/// Shipped permission table from `packages/bundle/base/cordis.patch.yml`.
/// Declaration order and the absence of configured labels/descriptions are
/// both wire-visible in the process catalog.
fn shipped_permission_preset_table() -> PresetTable {
    PresetTable::new(vec![
        (
            "read-only".to_owned(),
            PresetSpec {
                sandbox: SandboxMode::ReadOnly,
                approval: ApprovalPolicy::Ask,
                name: None,
                description: None,
            },
        ),
        (
            "workspace-write".to_owned(),
            PresetSpec {
                sandbox: SandboxMode::WorkspaceWrite,
                approval: ApprovalPolicy::Ask,
                name: None,
                description: None,
            },
        ),
        (
            "danger-full-access".to_owned(),
            PresetSpec {
                sandbox: SandboxMode::DangerFullAccess,
                approval: ApprovalPolicy::Never,
                name: None,
                description: None,
            },
        ),
    ])
}

/// Deployment permission mode exactly as the shipped base composition reads
/// it: `DSH_PERMISSION_MODE`, falling back to `workspace-write`.
fn composed_permission_mode() -> Result<(SandboxMode, ApprovalPolicy), String> {
    let mode = std::env::var("DSH_PERMISSION_MODE")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "workspace-write".to_owned());
    match mode.as_str() {
        "read-only" => Ok((SandboxMode::ReadOnly, ApprovalPolicy::Ask)),
        "workspace-write" => Ok((SandboxMode::WorkspaceWrite, ApprovalPolicy::Ask)),
        "danger-full-access" => Ok((SandboxMode::DangerFullAccess, ApprovalPolicy::Never)),
        _ => Err(format!(
            "DSH_PERMISSION_MODE must be read-only, workspace-write, or danger-full-access; got \"{mode}\""
        )),
    }
}

/// Real live-Session adapter of the permission crate's narrow seam. Cloning
/// the `LiveSession` keeps the exact materialized object alive for one Remote
/// call, as the TypeScript object reference does.
struct BackendPermissionSession {
    session: LiveSession,
}

impl PermissionSession for BackendPermissionSession {
    fn id(&self) -> CoreSessionId {
        self.session.id()
    }

    fn append(&self, kind: &str, data: Value) {
        self.session
            .append(SessionEventInput {
                kind: kind.to_owned(),
                data,
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .expect("permission knob event validated by its typed writer");
    }

    fn events(&self) -> Vec<SessionEventView> {
        self.session
            .events()
            .iter()
            .map(|event| SessionEventView {
                kind: event.kind.clone(),
                data: event.data.clone(),
            })
            .collect()
    }
}

struct BackendLiveSessions {
    runtime: SessionPersistenceRuntime,
}

impl LiveSessions for BackendLiveSessions {
    fn get(&self, id: &CoreSessionId) -> Option<Arc<dyn PermissionSession>> {
        self.runtime.materialized_session(id).map(|session| {
            Arc::new(BackendPermissionSession { session }) as Arc<dyn PermissionSession>
        })
    }
}

fn compose_permission_presets(
    settings: &SettingsBackend,
    runtime: SessionPersistenceRuntime,
) -> Result<Arc<PermissionPresetService>, String> {
    let (sandbox, approval) = composed_permission_mode()?;
    let permission_settings = settings.clone();
    let config = PermissionPresetsConfig {
        presets: Some(shipped_permission_preset_table()),
        default_preset: Arc::new(move || permission_settings.permission_default_preset()),
    };
    let service = PermissionPresetService::new(
        config,
        Some(sandbox),
        Some(approval),
        Arc::new(BackendLiveSessions { runtime }),
    )
    .map_err(|error| error.0)?;
    // Startup owns no materialized sessions; later materialization invokes the
    // same pinning path explicitly at the commit point.
    service.activate(&[]).map_err(|error| error.0)?;
    Ok(Arc::new(service))
}

/// Register the oracle's `permissions` projection closure. The wire derivation
/// must close over this composition's defaults, so it cannot be a static member
/// of the shared ready-unit table.
fn register_permission_projection(
    projections: &SessionProjectionRuntime,
    service: Arc<PermissionPresetService>,
) -> Result<(), String> {
    projections
        .register(ProjectionDefinition {
            key: PERMISSIONS_PROJECTION_KEY.to_owned(),
            init: Box::new(|_header, _inherited| {
                serde_json::to_value(PermissionProjectionState::init()).unwrap_or(Value::Null)
            }),
            apply: Box::new(|state, event| {
                let state = serde_json::from_value::<PermissionProjectionState>(state.clone())
                    .unwrap_or_else(|_| PermissionProjectionState::init());
                serde_json::to_value(apply_permission_event(&state, &event.kind, &event.data))
                    .unwrap_or(Value::Null)
            }),
            wire: Some(ProjectionWire {
                view: Box::new(move |state| {
                    let state = serde_json::from_value::<PermissionProjectionState>(state.clone())
                        .unwrap_or_else(|_| PermissionProjectionState::init());
                    json!({"currentValue": service.derive(&state.knobs())})
                }),
                summary: true,
            }),
            state_version: u64::from(PERMISSIONS_STATE_VERSION),
        })
        .map(|_registration| ())
}

fn permission_remote_failure(
    error: dsh_interaction_permission_presets::units::u006b::RemoteError,
) -> RemoteFailure {
    RemoteFailure::with_details(error.code, error.message, error.details)
}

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

    fn reference(
        reference: &str,
    ) -> Result<dsh_credentials_credentials::units::u007a::CredentialRef, RemoteFailure> {
        dsh_credentials_credentials::units::u007a::CredentialRef::new(reference)
            .map_err(|error| bad_request(error.to_string()))
    }

    async fn describe(&self, refs: Vec<String>) -> Result<Value, RemoteFailure> {
        if refs.len() > 64 {
            return Err(bad_request(
                "credentials describe accepts at most 64 references",
            ));
        }
        let mut result = serde_json::Map::new();
        for reference in refs {
            let parsed = Self::reference(&reference)?;
            let info = self
                .provider
                .describe(&parsed)
                .await
                .map_err(|error| internal(error.to_string()))?;
            result.insert(reference, encode(info)?);
        }
        Ok(Value::Object(result))
    }

    async fn set(&self, reference: String, value: String) -> Result<(), RemoteFailure> {
        let parsed = Self::reference(&reference)?;
        self.provider.set(&parsed, &value).await.map_err(|error| {
            RemoteFailure::with_details(
                "credential/rejected",
                error.to_string(),
                json!({"ref": reference})
                    .as_object()
                    .expect("details object")
                    .clone(),
            )
        })
    }

    async fn unset(&self, reference: String) -> Result<(), RemoteFailure> {
        let parsed = Self::reference(&reference)?;
        self.provider.unset(&parsed).await.map_err(|error| {
            RemoteFailure::with_details(
                "credential/rejected",
                error.to_string(),
                json!({"ref": reference})
                    .as_object()
                    .expect("details object")
                    .clone(),
            )
        })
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
}

impl Default for BrowserBackendOptions {
    fn default() -> Self {
        Self {
            documents_directory: None,
            documents_lookup_timeout: Duration::from_secs(10),
            directory_picker: DirectoryPickerBackendKind::Browse,
        }
    }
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
    projections: Arc<SessionProjectionRuntime>,
    projection_tokens: SyncMutex<HashMap<String, u64>>,
    projection_session_ids: Arc<SyncMutex<HashMap<u64, String>>>,
    next_projection_token: AtomicU64,
    session_create_lock: AsyncMutex<()>,
    command_serving: SyncMutex<Option<Arc<SessionCommandServing>>>,
    agent_host: LiveAgentHost,
    host_event_broker: Arc<SyncMutex<Option<RemoteEventBroker>>>,
    default_model: AgentModelSelection,
    session_event_objects: SyncMutex<HashMap<String, u64>>,
    account: AccountBackend,
    settings: SettingsBackend,
    credentials: CredentialsBackend,
    permission_presets: Arc<PermissionPresetService>,
    home: String,
    cwd: String,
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
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let _ = runtime.close_all().await;
            });
        }
    }
}

impl BrowserBackend {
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
        let credentials = CredentialsBackend::open(state_root).await?;
        let runtime = SessionPersistenceRuntime::new(Arc::new(persistence.clone()));
        let permission_presets = compose_permission_presets(&settings, runtime.clone())?;
        register_permission_projection(&projections, permission_presets.clone())
            .map_err(|error| format!("permission projection registration failed: {error}"))?;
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
        let (services, shared) = crate::command_plane::command_plane_services(
            workspace.clone(),
            projections.clone(),
            settings.clone(),
            api_key_resolver.clone(),
            attachments,
            runtime.clone(),
            TurnCompositionServices::nvidia_nim_with_api_key_resolver(
                Arc::new(ToolRegistry::new()),
                api_key_resolver,
            ),
            crate::command_plane::ComposedModelRoute {
                provider: default_model.provider.clone(),
                model: default_model.model.clone(),
            },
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
        let agent_host = composition.host.clone();
        let command_port = composition.command_port.clone();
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
            projections,
            projection_tokens: SyncMutex::new(HashMap::new()),
            projection_session_ids,
            next_projection_token: AtomicU64::new(1),
            session_create_lock: AsyncMutex::new(()),
            command_serving: SyncMutex::new(None),
            agent_host,
            host_event_broker: Arc::new(SyncMutex::new(None)),
            default_model,
            session_event_objects: SyncMutex::new(HashMap::new()),
            account,
            settings,
            credentials,
            permission_presets,
            home,
            cwd,
        });
        backend.install_session_status_events();
        backend.install_command_serving(Arc::new(SessionCommandServing::new(command_port)));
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

    /// Oracle `agent/created` permission pinning for one materialized Session.
    /// The service's fold makes repeat calls exact no-ops when all three knob
    /// facts are already present.
    fn pin_initial_permission(&self, session: &LiveSession) -> Result<(), RemoteFailure> {
        let adapter = BackendPermissionSession {
            session: session.clone(),
        };
        self.permission_presets
            .pin_initial_permission(&adapter)
            .map_err(|error| failure("session/create-failed", error.0))
    }

    async fn permission_preset_set(
        &self,
        request: PermissionPresetSetRequest,
    ) -> Result<Value, RemoteFailure> {
        let session_id = request.session_id.clone();
        let selection = self
            .permission_presets
            .set_preset(&request)
            .map_err(permission_remote_failure)?;
        if let Some(session) = self.runtime.materialized_session(&session_id) {
            self.runtime
                .flush_session(&session)
                .await
                .map_err(|error| failure("session/write-failed", error.to_string()))?;
        }
        encode(selection)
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
        self.pin_initial_permission(&session)?;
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

    async fn terminal_environment(
        &self,
        session: String,
        cancellation: ScopedTerminalCancellation,
    ) -> Result<Value, RemoteFailure> {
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
        if request.path.trim().is_empty() {
            return Err(bad_request("workspace/create requires a non-empty path"));
        }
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

    async fn workspace_state(&self) -> Result<Value, RemoteFailure> {
        encode(self.baseline())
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
                self.pin_initial_permission(&session)?;
                self.runtime
                    .flush_session(&session)
                    .await
                    .map_err(|error| failure("session/create-failed", error.to_string()))?;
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
                    self.pin_initial_permission(&session)?;
                    self.runtime
                        .flush_session(&session)
                        .await
                        .map_err(|error| failure("session/create-failed", error.to_string()))?;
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
                    self.pin_initial_permission(&session)?;
                    self.runtime
                        .flush_session(&session)
                        .await
                        .map_err(|error| failure("session/create-failed", error.to_string()))?;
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
            self.pin_initial_permission(&session)?;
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
    let backend = BrowserBackend::open_with_options(
        &state_root(),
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
    default_model: Option<dsh_core_agent_default_model::units::u041a::ModelSelection>,
) -> TypertGatewayDispatcher {
    let mut dispatcher = TypertGatewayDispatcher::new();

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
    register_unary(&mut dispatcher, "workspace", "state", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.workspace_state().await })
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

    register_unary(&mut dispatcher, "settings", "describe", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.settings.describe() })
        })
    });
    register_unary(
        &mut dispatcher,
        "settings",
        "update",
        vec!["ns", "patch", "expectedRevision"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    backend
                        .settings
                        .update(
                            decode(&args, 0, "settings namespace")?,
                            args.get(1).cloned().unwrap_or_else(|| json!({})),
                            args.get(2).and_then(Value::as_u64),
                        )
                        .await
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
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    backend
                        .settings
                        .replace(
                            decode(&args, 0, "settings namespace")?,
                            args.get(1).cloned().unwrap_or_else(|| json!({})),
                            args.get(2).and_then(Value::as_u64),
                        )
                        .await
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
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    backend
                        .settings
                        .mutate(
                            decode(&args, 0, "settings namespace")?,
                            args.get(1).cloned().unwrap_or_else(|| json!([])),
                            args.get(2).and_then(Value::as_u64),
                        )
                        .await
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "settings",
        "openSettingsDocument",
        vec![],
        {
            let backend = backend.clone();
            Arc::new(move |_args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let path = backend.settings.file.to_string_lossy().into_owned();
                    #[cfg(target_os = "macos")]
                    let command = "open";
                    #[cfg(not(target_os = "macos"))]
                    let command = "xdg-open";
                    std::process::Command::new(command)
                        .arg(&path)
                        .spawn()
                        .map_err(|error| internal(format!("path open failed: {error}")))?;
                    Ok(json!({"opened": true}))
                })
            })
        },
    );

    register_unary(&mut dispatcher, "permissionPresets", "catalog", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                backend
                    .permission_presets
                    .catalog()
                    .map_err(|error| bad_request(error.0))
                    .and_then(encode)
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "permissionPresets",
        "set",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "permissionPresets/set request")?;
                    backend.permission_preset_set(request).await
                })
            })
        },
    );

    register_unary(&mut dispatcher, "credentials", "describe", vec!["refs"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                backend
                    .credentials
                    .describe(decode(&args, 0, "credential references")?)
                    .await
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "credentials",
        "set",
        vec!["ref", "value"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    backend
                        .credentials
                        .set(
                            decode(&args, 0, "credential reference")?,
                            decode(&args, 1, "credential value")?,
                        )
                        .await
                        .map(|()| json!({}))
                })
            })
        },
    );
    register_unary(&mut dispatcher, "credentials", "unset", vec!["ref"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                backend
                    .credentials
                    .unset(decode(&args, 0, "credential reference")?)
                    .await
                    .map(|()| json!({}))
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
    register_unary(
        &mut dispatcher,
        "llm",
        "discoverModels",
        vec!["settingsNs", "request"],
        {
            let llm = llm.clone();
            Arc::new(move |args, _invocation| {
                let llm = llm.clone();
                Box::pin(async move {
                    let llm = llm.ok_or_else(|| internal("llm runtime is unavailable"))?;
                    let settings_ns = args
                        .first()
                        .and_then(Value::as_str)
                        .filter(|value| !value.is_empty())
                        .ok_or_else(|| {
                            bad_request("llm/discoverModels requires a settings namespace")
                        })?
                        .to_owned();
                    let request: LlmModelDiscoveryRequest = args
                        .get(1)
                        .cloned()
                        .map(serde_json::from_value)
                        .transpose()
                        .map_err(|error| bad_request(error.to_string()))?
                        .unwrap_or_default();
                    let base_url = request.base_url.clone();
                    llm.discover_models(&settings_ns, request, None)
                        .await
                        .map_err(|error| {
                            RemoteFailure::with_details(
                                "llm/model-discovery-rejected",
                                error.failure.message,
                                json!({"settingsNs": settings_ns, "baseURL": base_url})
                                    .as_object()
                                    .expect("details object")
                                    .clone(),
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
                    .ok_or_else(|| internal("agent default model service is unavailable"))?;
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

    fn namespaced_remote_request(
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
        namespaced_remote_request("terminal", method, args)
    }

    #[tokio::test]
    async fn permission_catalog_matches_shipped_oracle_and_tracks_settings_writes() {
        let root = test_root();
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        let invoke = |method: &str, args: Value| {
            namespaced_remote_request("permissionPresets", method, args)
        };

        let catalog = dispatcher
            .invoke(invoke("catalog", json!({})))
            .await
            .expect("permissionPresets/catalog dispatches");
        let expected_options = json!([
            {"value": "read-only", "name": "read-only"},
            {"value": "workspace-write", "name": "workspace-write"},
            {"value": "danger-full-access", "name": "danger-full-access"},
        ]);
        assert_eq!(catalog["options"], expected_options);
        assert_eq!(catalog["defaultOptions"], expected_options);
        assert_eq!(catalog["defaultPreset"], json!("workspace-write"));

        let settings =
            |method: &str, args: Value| namespaced_remote_request("settings", method, args);
        let described = dispatcher
            .invoke(settings("describe", json!({})))
            .await
            .expect("settings/describe still dispatches");
        let permission = described["namespaces"]
            .as_array()
            .expect("namespaces")
            .iter()
            .find(|row| row["ns"] == json!("permission"))
            .expect("permission namespace");
        assert_eq!(permission["revision"], json!(0));

        let updated = dispatcher
            .invoke(settings(
                "update",
                json!({"ns": "permission", "patch": {"defaultPreset": "read-only"}, "expectedRevision": 0}),
            ))
            .await
            .expect("settings/update still dispatches");
        assert_eq!(updated["value"]["defaultPreset"], json!("read-only"));
        assert_eq!(updated["revision"], json!(1));
        let replaced = dispatcher
            .invoke(settings(
                "replace",
                json!({"ns": "permission", "section": {"defaultPreset": "workspace-write"}, "expectedRevision": 1}),
            ))
            .await
            .expect("settings/replace still dispatches");
        assert_eq!(replaced["value"]["defaultPreset"], json!("workspace-write"));
        assert_eq!(replaced["revision"], json!(2));
        let mutated = dispatcher
            .invoke(settings(
                "mutate",
                json!({"ns": "permission", "ops": [{"op": "set", "path": ["defaultPreset"], "value": "danger-full-access"}], "expectedRevision": 2}),
            ))
            .await
            .expect("settings/mutate still dispatches");
        assert_eq!(
            mutated["value"]["defaultPreset"],
            json!("danger-full-access")
        );
        assert_eq!(mutated["revision"], json!(3));

        let catalog = dispatcher
            .invoke(invoke("catalog", json!({})))
            .await
            .expect("catalog re-read after settings mutation");
        assert_eq!(catalog["defaultPreset"], json!("danger-full-access"));

        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: Some(std::env::temp_dir().display().to_string()),
                session_id: None,
                agent_preset: None,
            })
            .await
            .expect("create after changing the default preset");
        let created_id = created["sessionId"].as_str().expect("created id");
        let (_header, events) = backend.read_session(created_id).await.expect("created log");
        assert_eq!(
            events
                .iter()
                .map(|event| (event.kind.as_str(), event.data.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("permission/preset", json!({"preset": "danger-full-access"})),
                ("sandbox/mode", json!({"mode": "danger-full-access"})),
                ("approval/policy", json!({"policy": "never"})),
            ]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn permission_set_writes_oracle_knob_events_and_updates_projection() {
        let (backend, session_id, root) = backend_with_session().await;
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        let invoke = |method: &str, args: Value| {
            namespaced_remote_request("permissionPresets", method, args)
        };

        let (_header, initial) = backend
            .read_session(&session_id)
            .await
            .expect("initial log");
        assert_eq!(
            initial
                .iter()
                .map(|event| (event.kind.as_str(), event.data.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("permission/preset", json!({"preset": "workspace-write"})),
                ("sandbox/mode", json!({"mode": "workspace-write"})),
                ("approval/policy", json!({"policy": "ask"})),
            ]
        );

        let selection = dispatcher
            .invoke(invoke(
                "set",
                json!({"request": {"sessionId": session_id, "preset": "read-only"}}),
            ))
            .await
            .expect("permissionPresets/set dispatches");
        assert_eq!(selection, json!({"currentValue": "read-only"}));

        let (_header, events) = backend
            .read_session(&session_id)
            .await
            .expect("switched log");
        assert_eq!(
            events
                .iter()
                .skip(3)
                .map(|event| (event.kind.as_str(), event.data.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("permission/preset", json!({"preset": "read-only"})),
                ("sandbox/mode", json!({"mode": "read-only"})),
            ],
            "the unchanged ask approval knob must not append a redundant event"
        );
        let projections = backend
            .session_projections(SessionProjectionsRequest {
                session_id: session_id.as_str().into(),
            })
            .await
            .expect("projections after permission switch");
        assert_eq!(
            projections["values"]["permissions"],
            json!({"currentValue": "read-only"})
        );

        let before = events.len();
        let unknown = dispatcher
            .invoke(invoke(
                "set",
                json!({"request": {"sessionId": session_id, "preset": "plan"}}),
            ))
            .await
            .expect_err("unknown preset is rejected");
        assert_eq!(unknown.code, "gateway/bad-request");
        let (_header, after_unknown) = backend
            .read_session(&session_id)
            .await
            .expect("log after refusal");
        assert_eq!(
            after_unknown.len(),
            before,
            "a refused preset writes nothing"
        );

        let missing = dispatcher
            .invoke(invoke(
                "set",
                json!({"request": {"sessionId": "session-not-live", "preset": "read-only"}}),
            ))
            .await
            .expect_err("persisted-only or absent sessions are rejected");
        assert_eq!(missing.code, "gateway/bad-request");
        assert!(
            missing
                .message
                .contains("permission: no live session \"session-not-live\"")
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
        let started = event("turn/start", 3, json!({"turn": 1})).expect("turn start event");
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
        assert_eq!(events.len(), 4);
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
        assert_eq!(value["asOfSeq"], json!(3));
        let values = value["values"].as_object().expect("values object");
        for key in ["todos", "turnOutline", "sessionStats", "timeline"] {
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
        for key in ["todos", "turnOutline", "sessionStats", "timeline"] {
            assert!(values.contains_key(key), "missing baseline key {key}");
        }
        assert_eq!(projections["asOfSeq"], json!(2));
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
        assert_eq!(live_start["frame"]["startedAfterSeq"], json!(2));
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
            assert_eq!(frame["seq"], json!(3));
            assert!(frame["changes"].is_array());
        }
        // What must hold regardless: the committed event drove the registry,
        // so the exact read covers the rename seq.
        let value = backend
            .session_projections(SessionProjectionsRequest {
                session_id: session_id.as_str().into(),
            })
            .await
            .expect("projections read");
        assert_eq!(value["asOfSeq"], json!(3));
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
}
