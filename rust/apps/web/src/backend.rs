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
use std::sync::Arc;
use std::time::Duration;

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
use dsh_api_session_controller::units::u003::wire::{
    SessionAddress, SessionCreateRequest, SessionCreateValue, SessionFollowFrame,
    SessionFollowRequest, SessionListValue, SessionProjectionBaseline, SessionPromptRequest,
    SessionRenameRequest, SessionRenameValue, SessionSummary, SessionWireEvent, SessionWireHeader,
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
use dsh_core::session_header::SessionHeader as CoreSessionHeader;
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
use dsh_session_session_persistence::{
    SessionAccess, SessionHandle, SessionPersistence, SessionPersistenceCreateOptions,
};
use dsh_session_session_persistence_jsonl::JsonlCompression;
use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;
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
use tokio::sync::{Mutex, broadcast};
use tokio_util::sync::CancellationToken as TokioCancellationToken;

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
    internal(error.to_string())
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
    catalog: Arc<MemorySessionCatalog>,
    handles: Mutex<HashMap<String, Arc<dyn SessionHandle>>>,
    workspace_events: broadcast::Sender<WorkspaceFollowFrame>,
    session_events: broadcast::Sender<(String, SessionWireEvent)>,
    workspace_mutations: Mutex<()>,
    directory_picker: ComposedDirectoryPicker,
    documents_directory: Option<String>,
    documents_lookup_timeout: Duration,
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
        let directory_picker = match options.directory_picker {
            DirectoryPickerBackendKind::Native => {
                ComposedDirectoryPicker::Native(NativeDirectoryPicker::new().capability())
            }
            DirectoryPickerBackendKind::Browse => ComposedDirectoryPicker::Browse(
                BrowseDirectoryPicker::default().browse_capability(),
            ),
        };
        Ok(Arc::new(Self {
            workspace,
            persistence,
            catalog,
            handles: Mutex::new(HashMap::new()),
            workspace_events,
            session_events,
            workspace_mutations: Mutex::new(()),
            directory_picker,
            documents_directory: options.documents_directory,
            documents_lookup_timeout: options.documents_lookup_timeout,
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
        // handles are live for the rest of this host process, and the next boot
        // rediscovers their flushed headers through persistence.
        self.catalog.add_live(workspace_header(header));
    }

    async fn open_write_handle(
        &self,
        session_id: &str,
    ) -> Result<Arc<dyn SessionHandle>, RemoteFailure> {
        if let Some(handle) = self.handles.lock().await.get(session_id).cloned() {
            return Ok(handle);
        }
        let id = CoreSessionId::from(session_id);
        let handle = self
            .persistence
            .open(&id, SessionAccess::Write)
            .await
            .map_err(|error| failure("session/unavailable", error.to_string()))?;
        let handle: Arc<dyn SessionHandle> = Arc::from(handle);
        self.handles
            .lock()
            .await
            .insert(session_id.to_owned(), handle.clone());
        Ok(handle)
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

    async fn append_events(
        &self,
        session_id: &str,
        events: Vec<EventEnvelope>,
    ) -> Result<(), RemoteFailure> {
        if events.is_empty() {
            return Ok(());
        }
        let handle = self.open_write_handle(session_id).await?;
        handle
            .append(&events)
            .await
            .map_err(|error| failure("session/write-failed", error.to_string()))?;
        handle
            .flush()
            .await
            .map_err(|error| failure("session/write-failed", error.to_string()))?;
        for item in &events {
            let _ = self
                .session_events
                .send((session_id.to_owned(), wire_event(item)));
        }
        Ok(())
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
            self.emit_workspace_upsert(workspace);
        }
        encode(workspace.as_ref().map(|workspace| WorkspaceValue {
            workspace: workspace_view(workspace),
        }))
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
            .map_err(invalid_path.clone())?
            .map(|workspace| workspace.id.as_str().to_owned());
        let workspace = self
            .workspace
            .create(&request.path, None)
            .await
            .map_err(invalid_path)?;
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
        }
        self.emit_workspace_upsert(&workspace);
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
        self.emit_workspace(WorkspaceFollowFrame::Remove {
            workspace_id: request.workspace_id.clone(),
        });
        encode(WorkspaceDeleteValue { deleted: true })
    }

    async fn workspace_insert_before(
        &self,
        request: WorkspaceInsertBeforeRequest,
    ) -> Result<Value, RemoteFailure> {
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
            .map_err(workspace_command_failure)?;
        let wire_ids = workspace_ids
            .iter()
            .map(|workspace_id| workspace_id.as_str().to_owned())
            .collect::<Vec<_>>();
        self.emit_workspace(WorkspaceFollowFrame::Order {
            workspace_ids: wire_ids.clone(),
        });
        encode(WorkspaceOrderValue {
            workspace_ids: wire_ids,
        })
    }

    async fn workspace_insert_session_before(
        &self,
        request: WorkspaceInsertSessionBeforeRequest,
    ) -> Result<Value, RemoteFailure> {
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
            if let Ok((_header, events)) = self.read_session(snapshot.header.id.as_str()).await {
                if let Some(last) = events.last() {
                    updated_at = last.time;
                }
                blank = !events.iter().any(|event| event.kind == "user/message");
            }
            items.push(SessionSummary {
                agent_available: self
                    .handles
                    .lock()
                    .await
                    .contains_key(snapshot.header.id.as_str()),
                format_status: None,
                session_id: snapshot.header.id.as_str().into(),
                updated_at,
                running: false,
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
        let handle = self
            .persistence
            .create(header.clone(), SessionPersistenceCreateOptions::default())
            .await
            .map_err(|error| failure("session/create-failed", error.to_string()))?;
        handle
            .flush()
            .await
            .map_err(|error| failure("session/create-failed", error.to_string()))?;
        let handle: Arc<dyn SessionHandle> = Arc::from(handle);
        self.handles
            .lock()
            .await
            .insert(id.as_str().to_owned(), handle);
        self.remember_stored_header(&header);
        if let Some(workspace) = &workspace {
            workspace
                .attach_session(WorkspaceSessionId::from(id.as_str()))
                .await
                .map_err(workspace_failure)?;
            self.emit_workspace_upsert(workspace);
        }
        encode(SessionCreateValue {
            session_id: id.as_str().into(),
            agent_preset: request.agent_preset,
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

    async fn session_prompt(&self, request: SessionPromptRequest) -> Result<Value, RemoteFailure> {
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
        Err(failure(
            "session/agent-unavailable",
            "no production agent-loop/model adapter is composed for browser prompt execution yet",
        ))
    }

    async fn session_cancel(&self, session_id: String) -> Result<Value, RemoteFailure> {
        self.read_session(&session_id).await?;
        // No agent runtime is composed yet. Cancellation is therefore a real
        // no-op over an idle durable session rather than a fabricated stop.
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
    use std::collections::HashSet;

    use dsh_api_gateway::units::u001::types::{InvokeRemoteRequest, PeerScope};

    fn temp_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "dsh-nxp026-{label}-{}",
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
        let root = temp_root("default");
        let state = root.join("state");
        let documents = root.join("Documents");
        std::fs::create_dir_all(&documents).unwrap();
        let backend = browse_backend(&state, Some(documents.display().to_string())).await;
        let dispatcher = compose_dispatcher_with_backend(backend);

        let cancelled = dsh_api_gateway::units::u001::types::CancelToken::cancelled("caller gone");
        let cancelled_error = dispatcher
            .invoke(InvokeRemoteRequest {
                namespace: "workspace".into(),
                method: "initializeDefault".into(),
                args: object(json!({})),
                uplink_window: None,
                peer: PeerScope::owner(),
                signal: Some(cancelled),
            })
            .await
            .unwrap_err();
        assert_eq!(cancelled_error.code, "gateway/cancelled");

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

        let deleted = invoke(
            &dispatcher,
            "workspace",
            "delete",
            json!({"request": {"workspaceId": workspace["workspaceId"]}}),
        )
        .await
        .unwrap();
        assert_eq!(deleted, json!({"deleted": true}));
        let absent = invoke(&dispatcher, "workspace", "initializeDefault", json!({}))
            .await
            .unwrap();
        assert_eq!(absent, Value::Null);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn concurrent_create_reports_exactly_one_creator() {
        let root = temp_root("create-race");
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
    async fn create_rejects_invalid_paths_with_oracle_failure() {
        let root = temp_root("invalid");
        let backend = browse_backend(&root.join("state"), None).await;
        let dispatcher = compose_dispatcher_with_backend(backend);
        let error = invoke(
            &dispatcher,
            "workspace",
            "create",
            json!({"request": {"path": "relative/path"}}),
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, "workspace/invalid-path");
        assert_eq!(error.details.get("path"), Some(&json!("relative/path")));
        assert!(
            error
                .message
                .starts_with("cannot create a Workspace at \"relative/path\":")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn rename_conflict_and_unknown_workspace_carry_oracle_details() {
        let root = temp_root("rename");
        let backend = browse_backend(&root.join("state"), None).await;
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        for name in ["one", "two"] {
            let path = root.join(name);
            std::fs::create_dir(&path).unwrap();
            invoke(
                &dispatcher,
                "workspace",
                "create",
                json!({"request": {"path": std::fs::canonicalize(path).unwrap().display().to_string()}}),
            )
            .await
            .unwrap();
        }
        let two = backend
            .workspace
            .list()
            .into_iter()
            .find(|workspace| workspace.title() == "two")
            .unwrap();
        let conflict = invoke(
            &dispatcher,
            "workspace",
            "rename",
            json!({"request": {"workspaceId": two.id.as_str(), "title": "one"}}),
        )
        .await
        .unwrap_err();
        assert_eq!(conflict.code, "workspace/name-conflict");
        assert_eq!(conflict.details.get("name"), Some(&json!("one")));

        let missing = invoke(
            &dispatcher,
            "workspace",
            "rename",
            json!({"request": {"workspaceId": "missing", "title": "renamed"}}),
        )
        .await
        .unwrap_err();
        assert_eq!(missing.code, "workspace/not-found");
        assert_eq!(missing.details.get("workspaceId"), Some(&json!("missing")));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn browse_directory_picker_endpoints_are_composed_and_typed() {
        let root = temp_root("picker");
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
        let nested = invoke(
            &dispatcher,
            "directoryPicker",
            "createDirectory",
            json!({"path": root.display().to_string(), "name": "bad/name"}),
        )
        .await
        .unwrap_err();
        assert_eq!(nested.code, "gateway/bad-request");
        assert!(nested.details.contains_key("issues"));

        let unavailable = invoke(&dispatcher, "directoryPicker", "pick", json!({}))
            .await
            .unwrap_err();
        assert_eq!(unavailable.code, "directory-picker/unavailable");
        assert_eq!(
            unavailable.details.get("capability"),
            Some(&json!("browse"))
        );

        std::fs::remove_dir_all(root).unwrap();
    }
}
