//! Browser product backend composition.
//!
//! This module is the composition root between the canonical Typert gateway and
//! the migrated Workspace/Session domain implementations. It registers real
//! Remote methods; it does not implement a parallel browser protocol.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::pin::Pin;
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
use dsh_api_remotes::units::u010b::events::{
    EmitEventError, EmitListener, EventListenerDisposer, HostEventRegistry, WaterfallListener,
};
use dsh_api_session_controller::units::u002::catalog::{
    ConfigurableProviderSettings, CredentialsFacade, LlmModelListEntry, LlmRegistryFacade,
    LlmResolvedModel, LlmResolvedReasoning, SettingsFacade, build_model_catalog,
    has_provider_api_key,
};
use dsh_api_session_controller::units::u002::suggestions::{
    PromptSuggestion, PromptSuggestionBackend, PromptSuggestionConfig, PromptSuggestionRequest,
};
use dsh_api_session_controller::units::u002::commands::CommandAgentResolver;
use dsh_api_session_controller::units::u002::commands::LlmCommandFacade;
use dsh_api_session_controller::units::u002::composer::{
    ModelApiKeyResolver, TurnCompositionServices,
};
use dsh_api_session_controller::units::u002::live::{LiveAgentHost, StaticDefaultModel};
use dsh_api_session_controller::units::u002::wire::ModelSelection as AgentModelSelection;
use dsh_api_session_controller::units::u002::wire::{ModelReasoningEffort, ModelSelection};
use dsh_api_session_controller::units::u003::host::{
    SessionCommandServing, canonical_client_time_zone,
};
use dsh_api_session_controller::units::u003::wire::{
    AssistantStreamOutcome, LlmAttemptId, OpenWorkspacePathAction, SESSION_SEARCH_RESULT_LIMIT,
    SESSION_SEARCH_SNIPPET_MAX_CODE_POINTS, SessionAddress, SessionAssistantStreamFrame,
    SessionCancelRequest, SessionControlBaseline, SessionControlFrame, SessionCreateRequest,
    SessionCreateValue, SessionEventEntry, SessionEventsPage, SessionFollowFrame, SessionFollowRequest,
    SessionId as WireSessionId, SessionListValue, SessionOpenWorkspacePathRequest,
    SessionPageRequest, SessionProjectionBaseline,
    SessionProjectionChangeValue, SessionProjectionHints, SessionProjectionHintsKind,
    SessionProjectionsRequest, SessionProjectionsValue, SessionPromptRequest, SessionRenameRequest,
    SessionRenameValue, SessionSearchItem, SessionSearchRequest, SessionSearchValue,
    SessionSelectModelRequest, SessionStateRequest, SessionSummary, SessionTurnWindow,
    SessionWaitRequest, SessionWireEvent,
    SessionWireHeader, SubagentMode,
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
use dsh_api_session_controller::units::u010b::remotes::SubagentPromptRequest;
use dsh_boot_app_boot::units::u093a::session_controller_bridge::SessionControllerBackend;
use dsh_boot_app_boot::units::u093a::subagent_service::{
    NativeSubagentService, SubagentPromptError,
};
use dsh_boot_app_boot::units::u093a::{SESSION_LOG_UPLOAD_SERVICE, SessionLogUpload};
use dsh_boot_plugin_manager::units::u094b::manager::{
    OfficialCatalogFacade, PluginManager, PluginManagerConfig, PluginManagerRemoteNamespace,
    RustOfficialCatalog,
};
use dsh_boot_plugin_manager::units::u094c::types::PluginFiberPhase as ManagerFiberPhase;
use dsh_client_shortcuts::units::u144a::{
    ShortcutPlatform, parse_shortcut_definitions, parse_shortcut_edit,
};
use dsh_client_ui_session_status::units::u145c::{
    CoreSessionStatusConnector, SessionReadAction, SessionReadFollower, SessionReadFrame,
    SessionStatusError, SessionStatusService,
};
use dsh_core::events::EventEnvelope;
use dsh_core::ids::{SessionId as CoreSessionId, SessionSeq};
use dsh_core::session_header::{SessionHeader as CoreSessionHeader, find_inherited_event_count};
use dsh_core_agent::AgentLifecycleEdge;
use dsh_core_agent_loop::{AssistantEventType, AssistantFrame, AssistantSettlement, AttemptId};
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput, SessionStore};
use dsh_core_system_prompt::units::u042a::SystemPrompt;
use dsh_core_tools::units::u022a::{ToolRegistration, ToolRegistry};
use dsh_core_tools::units::u022b::{ContentBlock, DefineToolOptions, HarnessError, define_tool};
use dsh_credentials_credentials::units::u007a::{CredentialProvider as _, CredentialRef};
use dsh_feedback_message_feedback::units::u011a::{
    DeleteOutcome, FeedbackCategory, FeedbackLogEvent, MessageFeedbackRating, PutOutcome,
    current_items, plan_delete, plan_put, resolve_note,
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
use dsh_interaction_commands::units::u007c::{
    AbortController, CommandAgent, CommandDoneEvent, CommandLogError, CommandRunEvent,
    CommandRuntime, CommandSessionLog, CommandSubmitAttachment, ScopeKey,
};
use dsh_llm_llm::units::u085b::types::{LlmCallConfig, LlmModelDiscoveryRequest};
use dsh_attachment_attachment::units::u009a::{AttachmentStore, FileAttachmentRef};
use dsh_llm_llm::units::u085c::runtime::{FileReadPathResolver, LlmRuntime};
use dsh_session_session_persistence::{
    SessionPersistence, SessionPersistenceRuntime, SessionPersistenceRuntimeError,
};
use dsh_session_session_persistence_jsonl::JsonlCompression;
use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;
use dsh_session_session_projection::integration::{SessionProjectionRuntime, projection_event};
use dsh_session_session_projection::units::u038a::{ProjectionEvent, ProjectionSession};
use dsh_session_session_title::units::u037c::normalize::normalize_session_title;
use dsh_util_native_command::units::u082c::NativeCommandSignal;
use dsh_workspace_workspace::units::u036b::{
    ArchiveSessionOptions, MemorySessionCatalog, SessionCatalog,
    SessionHeader as WorkspaceSessionHeader, SessionId as WorkspaceSessionId, WorkspaceDomainState,
    WorkspaceError, WorkspacePersistence, WorkspaceRecord, WorkspaceRegistry,
    WorkspaceRegistrySnapshot,
};
use futures::stream::{BoxStream, StreamExt};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio::sync::{Mutex as AsyncMutex, Mutex, broadcast};
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken as TokioCancellationToken;

use crate::account_backend::AccountBackend;
use crate::shortcuts::{
    BrowserShortcutsBackend, MAX_SHORTCUT_DEFINITIONS, MAX_SHORTCUT_DEFINITIONS_BYTES,
    MAX_SHORTCUT_EDIT_BYTES, SHORTCUTS_SETTINGS_NAMESPACE,
};
use crate::terminal::{LocalTerminalRuntime, TerminalSessionCwdMap};
use crate::workspace_files::{
    ByteReadOptions, PageRange, WorkspaceFileScopeWire, WorkspaceFilesConfig, WorkspaceFilesHost,
};

struct LocalFileReadPathResolver {
    attachments: Arc<dyn AttachmentStore>,
}

impl FileReadPathResolver for LocalFileReadPathResolver {
    fn file_read_path(&self, reference: &FileAttachmentRef) -> Option<String> {
        let host_path = self.attachments.file_host_path(reference)?;
        Path::new(&host_path).is_absolute().then_some(host_path)
    }
}

fn failure(code: &str, message: impl Into<String>) -> RemoteFailure {
    RemoteFailure::with_details(code, message.into(), serde_json::Map::new())
}

pub(crate) fn failure_with_details(
    code: &str,
    message: impl Into<String>,
    details: Value,
) -> RemoteFailure {
    let details = match details {
        Value::Object(details) => details,
        _ => serde_json::Map::new(),
    };
    RemoteFailure::with_details(code, message.into(), details)
}

pub(crate) fn bad_request(message: impl Into<String>) -> RemoteFailure {
    failure("gateway/bad-request", message)
}

pub(crate) fn internal(message: impl Into<String>) -> RemoteFailure {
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

/// `remoteAccess/follow` for JavaScript Clients (the plugin runtime page): the
/// owner's baseline grants everything; another Peer's baseline grants nothing,
/// since this host registers no access policies. Grants never change while the
/// stream is open, so it stays open without further frames.
fn remote_access_stream(
    invocation: &GatewayInvocation,
) -> BoxStream<'static, Result<Option<Value>, RemoteFailure>> {
    let owner =
        invocation.peer.principal.kind == dsh_api_gateway::units::u001::types::PrincipalKind::Owner;
    let baseline = if owner {
        json!({ "type": "baseline", "owner": true })
    } else {
        json!({ "type": "baseline", "owner": false, "grants": [] })
    };
    Box::pin(stream! {
        yield Ok(Some(baseline));
        futures::future::pending::<()>().await;
    })
}

fn require_reading_owner(invocation: &GatewayInvocation) -> Result<(), RemoteFailure> {
    if invocation.peer.principal.kind == dsh_api_gateway::units::u001::types::PrincipalKind::Owner {
        Ok(())
    } else {
        Err(failure(
            "remote-access/denied",
            "Session reading state requires owner access",
        ))
    }
}

fn session_status_failure(error: SessionStatusError) -> RemoteFailure {
    match error {
        SessionStatusError::NotFound { ref session_id } => RemoteFailure::with_details(
            "session-status/not-found",
            error.to_string(),
            serde_json::Map::from_iter([("sessionId".into(), json!(session_id))]),
        ),
        SessionStatusError::Unavailable(_) => {
            failure("session-status/unavailable", error.to_string())
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PutFeedbackRequest {
    session_id: String,
    message_id: String,
    rating: MessageFeedbackRating,
    note: Option<String>,
    category: Option<FeedbackCategory>,
    if_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteFeedbackRequest {
    session_id: String,
    message_id: String,
    if_version: String,
}

enum FeedbackMutation {
    Put(PutFeedbackRequest),
    Delete(DeleteFeedbackRequest),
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

pub(crate) fn workspace_header(header: &CoreSessionHeader) -> WorkspaceSessionHeader {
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

const DEFAULT_HISTORY_MAX_MESSAGES: usize = 50;
const JSON_SAFE_INTEGER_MAX: i64 = 9_007_199_254_740_991;

fn validate_history_page_request(request: &SessionPageRequest) -> Result<(), RemoteFailure> {
    if let Some(through_seq) = request.through_seq {
        if !(-1..=JSON_SAFE_INTEGER_MAX).contains(&through_seq) {
            return Err(bad_request(
                "throughSeq must be an integer greater than or equal to -1",
            ));
        }
    }
    if let Some(before_seq) = request.before_seq {
        if !(0..=JSON_SAFE_INTEGER_MAX).contains(&before_seq) {
            return Err(bad_request("beforeSeq must be a non-negative safe integer"));
        }
    }
    if let Some(max_messages) = request.max_messages {
        if max_messages == 0 || max_messages as u128 > JSON_SAFE_INTEGER_MAX as u128 {
            return Err(bad_request("maxMessages must be a positive safe integer"));
        }
    }
    if let Some(window) = &request.turn_window {
        let maximum = request.max_messages.unwrap_or(DEFAULT_HISTORY_MAX_MESSAGES);
        if window.min_messages == 0
            || window.min_messages > maximum
            || window.min_messages as u128 > JSON_SAFE_INTEGER_MAX as u128
        {
            return Err(bad_request(
                "turnWindow.minMessages must be a positive safe integer no greater than maxMessages",
            ));
        }
        if window.min_turns == 0 || window.min_turns as u128 > JSON_SAFE_INTEGER_MAX as u128 {
            return Err(bad_request(
                "turnWindow.minTurns must be a positive safe integer",
            ));
        }
    }
    Ok(())
}

fn is_append_surface_event(event: &EventEnvelope) -> bool {
    event.surface_op.as_ref().and_then(Value::as_str) == Some("append")
}

/// Logical source seqs. Persistence decoding expands physical `[start,end]`
/// pairs before events reach this host; accepting the pair form here as well
/// keeps this pure projection correct for directly supplied physical rows.
fn event_source_seqs(event: &EventEnvelope) -> Vec<i64> {
    let mut output = Vec::new();
    let Some(items) = event.source_event_seqs.as_ref().and_then(Value::as_array) else {
        return output;
    };
    for item in items {
        if let Some(seq) = item.as_i64() {
            output.push(seq);
        } else if let Some(range) = item.as_array()
            && range.len() == 2
            && let Some(start) = range[0].as_i64()
            && let Some(end) = range[1].as_i64()
        {
            output.extend(start..=end);
        }
    }
    output
}

/// Oracle `paginate`: one contiguous backwards, message-aligned page. The cut
/// includes replacement-source events with the message that cites them, while
/// `turnWindow` can extend the cut to a Turn boundary after both minima.
fn paginate_session_history<'a>(
    events: &'a [EventEnvelope],
    before_seq: Option<usize>,
    max_messages: usize,
    through_seq: i64,
    turn_window: Option<&SessionTurnWindow>,
) -> (Vec<&'a EventEnvelope>, bool) {
    let through_end = if through_seq < 0 {
        0usize
    } else {
        through_seq as usize + 1
    };
    let end = through_end
        .min(before_seq.unwrap_or(through_end))
        .min(events.len());
    let mut count = 0usize;
    let mut turns = 0usize;
    let mut cut = 0usize;
    for index in (0..end).rev() {
        let event = &events[index];
        if let Some(window) = turn_window
            && event.kind == "turn/start"
        {
            turns += 1;
            if count >= window.min_messages && turns >= window.min_turns {
                cut = index;
                break;
            }
        }
        if !matches!(event.kind.as_str(), "user/message" | "assistant/message")
            || !is_append_surface_event(event)
        {
            continue;
        }
        count += 1;
        let mut group_start = event.seq.get() as i64;
        for source in event_source_seqs(event) {
            if source >= 0 && source < group_start {
                group_start = source;
            }
        }
        if count >= max_messages {
            cut = group_start as usize;
            break;
        }
    }
    (events[cut..end].iter().collect(), cut > 0)
}

fn session_page_not_found(address: &SessionAddress) -> RemoteFailure {
    match address {
        SessionAddress::Session { session_id } => failure_with_details(
            "session/not-found",
            format!("session \"{}\" not found", session_id.as_str()),
            json!({ "sessionId": session_id.as_str() }),
        ),
        SessionAddress::Subagent {
            parent_session_id,
            child_session_id,
            ..
        } => failure_with_details(
            "subagent/not-found",
            "subagent is unavailable",
            json!({
                "parentSessionId": parent_session_id.as_str(),
                "childSessionId": child_session_id.as_str(),
            }),
        ),
    }
}

/// The `session/events` page `request` selects from a Session's `events`:
/// the newest message-aligned page before `beforeSeq` at the inclusive cut
/// `throughSeq`, or at the log end when the request names none.
fn history_page(
    request: &SessionPageRequest,
    events: &[EventEnvelope],
) -> Result<SessionEventsPage, RemoteFailure> {
    let observed_cursor = events
        .last()
        .map(|event| event.seq.get() as i64)
        .unwrap_or(-1);
    let cursor = match request.through_seq {
        None => observed_cursor,
        Some(-1) => -1,
        Some(value) => value,
    };
    if cursor > observed_cursor {
        return Err(bad_request(format!(
            "session history cut {cursor} exceeds {observed_cursor}"
        )));
    }
    let max_messages = request.max_messages.unwrap_or(DEFAULT_HISTORY_MAX_MESSAGES);
    let before_seq = request.before_seq.map(|value| value as usize);
    let (page_events, has_more) = paginate_session_history(
        events,
        before_seq,
        max_messages,
        cursor,
        request.turn_window.as_ref(),
    );
    Ok(SessionEventsPage {
        records: page_events
            .into_iter()
            .map(|event| SessionEventEntry {
                event: wire_event(event),
            })
            .collect(),
        has_more,
        cursor,
    })
}

fn validate_history_address(
    address: &SessionAddress,
    header: &CoreSessionHeader,
    inherited_event_count: usize,
    projections: Option<&BTreeMap<String, Value>>,
) -> Result<(), RemoteFailure> {
    match address {
        SessionAddress::Session { .. } => {
            if header.origin.is_some() {
                return Err(failure_with_details(
                    "session/agent-busy",
                    "subagent Sessions require their durable parent address",
                    json!({ "reason": "use subagent delivery for this child session" }),
                ));
            }
            Ok(())
        }
        SessionAddress::Subagent {
            parent_session_id,
            child_session_id,
            mode,
        } => {
            if header.origin.is_none()
                || header.parent_session.as_ref().map(|id| id.as_str())
                    != Some(parent_session_id.as_str())
            {
                return Err(failure_with_details(
                    "subagent/unauthorized",
                    "subagent does not belong to the supplied parent",
                    json!({ "childSessionId": child_session_id.as_str() }),
                ));
            }
            let identity = projections.and_then(|values| values.get("subagent"));
            if identity == Some(&Value::Null) {
                return Err(failure_with_details(
                    "subagent/catalog-diagnostic",
                    "subagent descriptor is corrupt",
                    json!({
                        "parentSessionId": parent_session_id.as_str(),
                        "childSessionId": child_session_id.as_str(),
                        "reason": "corrupt",
                    }),
                ));
            }
            let Some(identity) = identity.and_then(Value::as_object) else {
                return Err(failure_with_details(
                    "subagent/catalog-diagnostic",
                    "subagent descriptor is unavailable",
                    json!({
                        "parentSessionId": parent_session_id.as_str(),
                        "childSessionId": child_session_id.as_str(),
                        "reason": "unsupported",
                    }),
                ));
            };
            let seq = identity.get("seq").and_then(Value::as_i64).unwrap_or(-1);
            if seq < inherited_event_count as i64 {
                return Err(failure_with_details(
                    "subagent/catalog-diagnostic",
                    "subagent descriptor is unavailable",
                    json!({
                        "parentSessionId": parent_session_id.as_str(),
                        "childSessionId": child_session_id.as_str(),
                        "reason": "unsupported",
                    }),
                ));
            }
            let identity_mode = identity
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let requested_mode = match mode {
                SubagentMode::OneShot => "one-shot",
                SubagentMode::Continuable => "continuable",
                SubagentMode::Unknown => "unknown",
                SubagentMode::External => "external",
            };
            if requested_mode != "unknown" && identity_mode != requested_mode {
                return Err(failure_with_details(
                    "subagent/unauthorized",
                    "subagent mode does not match the supplied address",
                    json!({ "childSessionId": child_session_id.as_str() }),
                ));
            }
            Ok(())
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

/// Wire view of `workspace` without its trashed sessions.
fn untrashed_workspace_view(
    trash: &crate::session_trash::TrashStore,
    workspace: &dsh_workspace_workspace::units::u036b::Workspace,
) -> WorkspaceView {
    let mut view = workspace_view(workspace);
    let trashed = trash.ids();
    if !trashed.is_empty() {
        view.session_ids.retain(|id| !trashed.contains(id));
    }
    view
}

/// The Workspace browser baseline without trashed sessions.
fn workspace_baseline(
    workspace: &WorkspaceRegistry,
    trash: &crate::session_trash::TrashStore,
) -> WorkspaceBaseline {
    WorkspaceBaseline {
        items: workspace
            .list()
            .iter()
            .map(|workspace| untrashed_workspace_view(trash, workspace))
            .collect(),
        archived_session_ids: workspace
            .archived_session_ids()
            .into_iter()
            .map(|id| id.as_str().to_owned())
            .filter(|id| !trash.contains(id))
            .collect(),
        pinned_session_ids: workspace
            .pinned_session_ids()
            .into_iter()
            .map(|id| id.as_str().to_owned())
            .filter(|id| !trash.contains(id))
            .collect(),
    }
}

/// Ids hidden from lists: trashed sessions and their subagents.
fn trash_hidden(
    trash: &crate::session_trash::TrashStore,
    headers: &[&CoreSessionHeader],
) -> HashSet<String> {
    let trashed = trash.ids();
    if trashed.is_empty() {
        return trashed;
    }
    let parents = headers
        .iter()
        .map(|header| {
            (
                header.id.as_str(),
                header
                    .origin
                    .as_ref()
                    .and_then(|_| header.parent_session.as_ref().map(|id| id.as_str())),
            )
        })
        .collect::<HashMap<_, _>>();
    let mut hidden = trashed.clone();
    for header in headers {
        let mut current = Some(header.id.as_str());
        while let Some(id) = current {
            if trashed.contains(id) {
                hidden.insert(header.id.as_str().to_owned());
                break;
            }
            current = parents.get(id).copied().flatten();
        }
    }
    hidden
}

/// The stores a Session list reads.
struct ListStores<'a> {
    persistence: &'a JsonlSessionPersistence,
    trash: &'a crate::session_trash::TrashStore,
    index: &'a crate::session_list_index::SessionListIndex,
    sessions_root: PathBuf,
}

/// The log-derived fields of one list row.
struct DecodedListRow {
    updated_at: i64,
    blank: bool,
    projections: Option<SessionProjectionHints>,
}

/// What a Session list reads besides its stores: live Sessions, and rows a
/// live Session can fold when the verified index misses it.
#[async_trait]
trait ListRowSource: Send + Sync {
    /// Whether the Session folds from a live attachment; the index never
    /// serves such a row.
    fn live(&self, header: &CoreSessionHeader) -> bool;
    /// Whether the Session has a materialized agent.
    fn agent_available(&self, header: &CoreSessionHeader) -> bool;
    /// Whether the Session's agent is running.
    fn running(&self, header: &CoreSessionHeader) -> bool;
    /// Decode a live row the index missed. `None` refuses the whole list;
    /// `Some(None)` is a cold or unreadable row, listed from its header.
    async fn decode(&self, id: &str) -> Option<Option<DecodedListRow>>;
}

#[async_trait]
impl ListRowSource for BrowserBackend {
    fn live(&self, header: &CoreSessionHeader) -> bool {
        self.runtime.materialized_session(&header.id).is_some()
            || self.projections.facade_of(&header.id).is_some()
    }

    fn agent_available(&self, header: &CoreSessionHeader) -> bool {
        self.runtime.materialized_session(&header.id).is_some()
    }

    fn running(&self, header: &CoreSessionHeader) -> bool {
        CommandAgentResolver::live_agent(&self.agent_host, header.id.as_str())
            .is_some_and(|agent| agent.status() == "running")
    }

    async fn decode(&self, id: &str) -> Option<Option<DecodedListRow>> {
        let Some(session) = self.runtime.materialized_session(&CoreSessionId::from(id)) else {
            return Some(None);
        };
        let header = session.header();
        let events = session.events();
        Some(Some(DecodedListRow {
            updated_at: list_updated_at(header.created_at as i64, &events),
            blank: !events.iter().any(|event| event.kind == "turn/start"),
            projections: self.projection_hints_for_session(id, &header, Arc::new(events)),
        }))
    }
}

/// Session-list rows, newest first: the listed Sessions, or only the trashed
/// roots when `trashed_only`. Cold rows come from the verified index while
/// every file they were computed from is unchanged; `None` when `source`
/// refuses to decode a row the index missed.
async fn list_rows(
    stores: &ListStores<'_>,
    summary_keys: &[String],
    view_inputs: &Value,
    source: &dyn ListRowSource,
    trashed_only: bool,
) -> Result<Option<Vec<SessionSummary>>, RemoteFailure> {
    let snapshots = stores
        .persistence
        .list()
        .await
        .map_err(|error| failure("session/list-failed", error.to_string()))?;
    let headers = snapshots.iter().map(|snapshot| &snapshot.header).collect::<Vec<_>>();
    let hidden = trash_hidden(stores.trash, &headers);
    let trashed = stores.trash.ids();
    let session_dir = |header: &CoreSessionHeader| {
        dsh_session_session_persistence_jsonl::session_dir(
            &stores.sessions_root,
            header.cwd.as_deref(),
            &header.id,
        )
        .ok()
    };
    let dirs_by_id = snapshots
        .iter()
        .filter_map(|snapshot| {
            Some((snapshot.header.id.as_str().to_owned(), session_dir(&snapshot.header)?))
        })
        .collect::<HashMap<_, _>>();
    let mut children = HashMap::<&str, Vec<&str>>::new();
    for snapshot in &snapshots {
        if let Some(parent) = &snapshot.header.parent_session {
            children
                .entry(parent.as_str())
                .or_default()
                .push(snapshot.header.id.as_str());
        }
    }
    // The files a row's log-derived fields depend on: the Session's own
    // directory, its parent's and its children's. `None` when one of them
    // cannot be named, which disables the index for that row.
    let related_dirs = |header: &CoreSessionHeader| -> Option<Vec<PathBuf>> {
        let id = header.id.as_str();
        let mut dirs = vec![dirs_by_id.get(id)?.clone()];
        if let Some(parent) = &header.parent_session {
            dirs.push(dirs_by_id.get(parent.as_str())?.clone());
        }
        for child in children.get(id).into_iter().flatten() {
            dirs.push(dirs_by_id.get(*child)?.clone());
        }
        Some(dirs)
    };
    let mut items = Vec::new();
    for snapshot in &snapshots {
        let header = &snapshot.header;
        let id = header.id.as_str();
        let wanted = if trashed_only {
            trashed.contains(id)
        } else {
            !hidden.contains(id)
        };
        if !wanted {
            continue;
        }
        let mut updated_at = header.created_at as i64;
        let mut blank = false;
        let mut projections = None;
        // Live Sessions fold from their attachment; only cold rows use the index.
        let index_key = (!source.live(header))
            .then(|| related_dirs(header))
            .flatten()
            .and_then(|dirs| {
                stores
                    .index
                    .key(summary_keys, view_inputs, &dirs)
                    .map(|key| (key, dirs))
            });
        let indexed = index_key
            .as_ref()
            .and_then(|(key, _)| stores.index.read(id, key))
            .and_then(|row| serde_json::from_value::<IndexedListRow>(row).ok());
        if let Some(row) = indexed {
            updated_at = row.updated_at;
            blank = row.blank;
            projections = row.projections;
        } else {
            let Some(decoded) = source.decode(id).await else {
                return Ok(None);
            };
            if let Some(row) = decoded {
                updated_at = row.updated_at;
                blank = row.blank;
                projections = row.projections;
                // Store the row only when no file changed while it was computed.
                if let Some((key, dirs)) = &index_key
                    && stores.index.key(summary_keys, view_inputs, dirs).as_ref() == Some(key)
                    && let Ok(row) = serde_json::to_value(IndexedListRow {
                        updated_at,
                        blank,
                        projections: projections.clone(),
                    })
                {
                    stores.index.write(id, key, row);
                }
            }
        }
        // The oracle reports `current` for live Sessions and for cold rows
        // whose stored format matches; a row that reaches this point decoded
        // successfully, which is the native proof of a current format.
        items.push(SessionSummary {
            agent_available: source.agent_available(header),
            format_status: snapshot.format_status.map(|status| match status {
                dsh_session_session_persistence::SessionFormatStatus::Current => {
                    dsh_api_session_controller::units::u003::wire::SessionFormatStatus::Current
                }
                dsh_session_session_persistence::SessionFormatStatus::MigrationRequired => {
                    dsh_api_session_controller::units::u003::wire::SessionFormatStatus::MigrationRequired
                }
            }),
            session_id: id.into(),
            updated_at,
            running: source.running(header),
            blank,
            parent_session_id: header.parent_session.as_ref().map(|id| id.as_str().into()),
            origin: header.origin.as_ref().map(|_| {
                dsh_api_session_controller::units::u003::wire::SessionOrigin::Subagent
            }),
            cwd: header.cwd.clone(),
            projections,
        });
    }
    items.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
    Ok(Some(items))
}

/// `workspace/follow`: the baseline, then every Workspace change frame.
fn workspace_follow_stream(
    workspace: &WorkspaceRegistry,
    trash: &crate::session_trash::TrashStore,
    events: &broadcast::Sender<WorkspaceFollowFrame>,
) -> BoxStream<'static, Result<Option<Value>, RemoteFailure>> {
    // Subscribe before reading the baseline, matching the oracle WorkspaceFeed. A
    // mutation in the inverse order can otherwise be absent from both frames.
    let mut receiver = events.subscribe();
    let baseline = workspace_baseline(workspace, trash);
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
    if name == "workspaceFileScope" {
        return InvocationParameterDescriptor {
            name: name.to_owned(),
            wire: "workspaceFileScopeId".to_owned(),
            source: InvocationParameterSource::Lookup,
            lookup: Some("workspaceFileScope".to_owned()),
            codec: TypertCodec::Strict(Arc::new(SessionIdWireCodec)),
            accepts_undefined: false,
        };
    }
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

/// The dynamic Cordis runner (`@deepseek-ai/dsh-cordis-host-runner`) has no
/// Host half in this runtime: it holds no dynamic Plugins, and the Client
/// inspect manifest it mirrors has no Host consumer.
fn register_dynamic_cordis_runner(dispatcher: &mut TypertGatewayDispatcher) {
    register_unary_required(dispatcher, "dynamicCordisRunner", "inventory", vec![], {
        Arc::new(move |_args, _invocation| Box::pin(async move { dynamic_cordis_inventory() }))
    });
    register_unary_required(
        dispatcher,
        "dynamicCordisRunner",
        "syncInspectManifest",
        vec!["providers"],
        Arc::new(move |_args, _invocation| Box::pin(async move { encode(Value::Null) })),
    );
}

/// `dynamicCordisRunner/inventory`: no dynamic Plugins exist.
fn dynamic_cordis_inventory() -> Result<Value, RemoteFailure> {
    encode(Vec::<Value>::new())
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

#[derive(Debug)]
struct RequiredJsonCodec;

impl StrictCodec for RequiredJsonCodec {
    fn parse(&self, value: Value) -> Result<Value, String> {
        Ok(value)
    }

    fn encode(&self, value: Value) -> Result<Value, String> {
        Ok(value)
    }

    fn type_symbol(&self) -> &str {
        "json"
    }
}

fn required_descriptor(
    namespace: &str,
    method: &str,
    parameters: Vec<&str>,
    cancellation: bool,
) -> InvocationDescriptor {
    let mut descriptor = descriptor(namespace, method, parameters, false);
    for parameter in &mut descriptor.parameters {
        parameter.accepts_undefined = false;
        parameter.codec = TypertCodec::Strict(Arc::new(RequiredJsonCodec));
    }
    descriptor.cancellation = cancellation;
    descriptor
}

fn register_unary_required(
    dispatcher: &mut TypertGatewayDispatcher,
    namespace: &str,
    method: &str,
    parameters: Vec<&str>,
    function: UnitHandlerFn,
) {
    dispatcher.register(RegisteredRemoteMethod {
        descriptor: required_descriptor(namespace, method, parameters, false),
        resources: Vec::new(),
        handler: Arc::new(UnaryHandler { function }),
    });
}

fn register_unary_required_cancellable(
    dispatcher: &mut TypertGatewayDispatcher,
    namespace: &str,
    method: &str,
    parameters: Vec<&str>,
    function: UnitHandlerFn,
) {
    dispatcher.register(RegisteredRemoteMethod {
        descriptor: required_descriptor(namespace, method, parameters, true),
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

fn job_frames<T: Serialize + Send + 'static>(
    frames: impl futures::Stream<Item = Result<T, String>> + Send + 'static,
    signal: dsh_api_gateway::units::u001::types::CancelToken,
) -> BoxStream<'static, Result<Option<Value>, RemoteFailure>> {
    frames
        .take_until(async move { signal.wait().await })
        .map(|frame| encode(frame.map_err(bad_request)?).map(Some))
        .boxed()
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
    subagents: Arc<SyncMutex<Option<Arc<NativeSubagentService>>>>,
    session_log: Arc<std::sync::OnceLock<Arc<SessionLogUpload>>>,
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
        "ui-settings": {"enabled": true},
        "locale": {},
        "ui-theme": {"preference": "system"},
        "permission": {"defaultPreset": null},
        "action-cards": {"enabled": true},
        "session-log-deepseek": {"enabled": true},
        (crate::session_trash::SETTINGS_NAMESPACE): {},
        "llm": {"providers": {}},
        "agent-loop": {},
        "bash-sandbox": {},
        "subagent": {},
        "subagent-model-selection-settings": {},
        "web": {},
        "web-deepseek-api": {},
        "web-search-deepseek": {},
        (SHORTCUTS_SETTINGS_NAMESPACE): null,
    })
}

/// Configuration of the plugin row a settings namespace edits, before any saved
/// value: the plugin's own schema defaults and the base bundle's row config.
fn plugin_row_defaults(ns: &str) -> Option<Value> {
    Some(match ns {
        "agent-loop" => json!({"maxParallelToolCalls": 10}),
        // `@deepseek-ai/dsh-client-ui-theme` schema defaults.
        "ui-theme" => json!({
            "preference": "system", "fontSize": 14, "codeFontSize": 11, "terminalFontSize": 13,
            "textFontFamily": "", "codeFontFamily": "", "terminalFontFamily": ""
        }),
        "bash-sandbox" => json!({
            "timeoutMs": 60_000, "maxTimeoutMs": 600_000, "maxOutputBytes": 64_000,
            "maxSpillBytes": 67_108_864, "graceMs": 3_000
        }),
        "subagent" => json!({"maxDepth": 1, "maxActiveSubagents": 8}),
        "subagent-model-selection-settings" => json!({"enabled": false, "allowedModels": []}),
        "web" => json!({"fetchProvider": "http"}),
        "web-deepseek-api" => json!({
            "count": 10, "searchRequestsPerSecond": 5, "sendOriginalQuestion": true,
            "searchBilling": "auto", "fetchBilling": "auto"
        }),
        "web-search-deepseek" => json!({
            "apiKeyEnv": "DEEPSEEK_API_KEY", "model": "deepseek-v4-flash",
            "apiVersion": "2023-06-01", "maxTokens": 4096, "maxUses": 5
        }),
        _ => return None,
    })
}

/// A namespace's effective value and the base it overrides. Namespaces that
/// edit no plugin row have no separate base.
fn settings_layers(ns: &str, stored: &Value) -> (Value, Value) {
    // The locale preference is optional: absent, never null.
    if ns == "locale" && stored.get("preference").is_some_and(Value::is_null) {
        let mut stored = stored.clone();
        stored.as_object_mut().map(|object| object.remove("preference"));
        return (stored.clone(), stored);
    }
    let Some(base) = plugin_row_defaults(ns) else {
        return (stored.clone(), stored.clone());
    };
    let mut value = base.clone();
    if stored.is_object() {
        merge_json(&mut value, stored.clone());
    }
    (value, base)
}

/// Merge saved plugin settings into the profile rows they edit, before the
/// profile boots. A later save reaches only the subagent limits without a
/// restart.
pub async fn apply_saved_plugin_settings(
    state_root: &Path,
    entries: &mut [Value],
) -> Result<(), String> {
    let Some(bytes) = read_settings_document_bytes(&state_root.join("settings.json")).await? else {
        return Ok(());
    };
    let document: Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("invalid settings store: {error}"))?;
    merge_saved_plugin_settings(&document, entries);
    Ok(())
}

fn merge_saved_plugin_settings(document: &Value, entries: &mut [Value]) {
    for entry in entries {
        let Some(id) = entry.get("id").and_then(Value::as_str) else {
            continue;
        };
        let saved = plugin_row_defaults(id)
            .and_then(|_| document.get(id)?.get("value"))
            .filter(|saved| saved.as_object().is_some_and(|saved| !saved.is_empty()))
            .cloned();
        let Some(row) = entry.as_object_mut() else {
            continue;
        };
        if let Some(saved) = saved {
            let config = row.entry("config").or_insert_with(|| json!({}));
            if config.is_null() {
                *config = json!({});
            }
            merge_json(config, saved);
        } else if let Some(Value::Array(children)) = row.get_mut("config") {
            merge_saved_plugin_settings(document, children);
        }
    }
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

/// Seed a missing settings document from the profile patch, so choices another
/// client of the same profile already made carry over instead of resetting to
/// the built-in defaults. Each patch row whose id is a durable settings
/// namespace deep-merges into that namespace's defaults; later rows win, as
/// the Loader's overlay order does. Writes nothing when the document already
/// exists or the patch is absent.
pub async fn seed_settings_from_profile_patch(state_root: &Path, patch: &Path) -> Result<(), String> {
    let file = state_root.join("settings.json");
    if read_settings_document_bytes(&file).await?.is_some() {
        return Ok(());
    }
    if !patch.try_exists().map_err(|error| error.to_string())? {
        return Ok(());
    }
    let rows = dsh_boot_app_boot::units::u093a::load_overlay_patches("dsh", patch)?;
    let mut overrides: BTreeMap<String, Value> = BTreeMap::new();
    for row in &rows {
        let Some(id) = row.get("id").and_then(Value::as_str) else {
            continue;
        };
        if row.get("insert").is_some() {
            continue;
        }
        let Some(config) = row.get("config").filter(|config| config.is_object()) else {
            continue;
        };
        let accumulated = overrides.entry(id.to_owned()).or_insert_with(|| json!({}));
        merge_json(accumulated, config.clone());
    }
    let defaults = settings_defaults();
    let defaults = defaults.as_object().expect("defaults object");
    let mut document = serde_json::Map::new();
    for (id, config) in overrides {
        let Some(default) = defaults.get(&id) else {
            continue;
        };
        let mut value = default.clone();
        if value.is_object() {
            merge_json(&mut value, config);
        } else {
            value = config;
        }
        document.insert(id, json!({"value": value, "revision": 0}));
    }
    if document.is_empty() {
        return Ok(());
    }
    let text = serde_json::to_string_pretty(&Value::Object(document))
        .map_err(|error| error.to_string())?;
    // Settings can hold secret fields, so the file is owner-only like the oracle's.
    dsh_util_atomic_write::write_file_atomic(
        &file,
        text,
        dsh_util_atomic_write::WriteFileAtomicOptions { mode: 0o600, dir_mode: Some(0o700) },
    )
    .await
    .map_err(|error| error.to_string())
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

/// Settings fields the original declares `role('secret')`, by namespace. A
/// remote settings read never carries their values; it reports only whether
/// each one is set (oracle `settings-controller` `redactSecrets: true`).
const SECRET_SETTINGS: &[(&str, &str, SecretShape)] = &[
    ("web-search-deepseek", "apiKey", SecretShape::Field),
    ("account", "requestHeaders", SecretShape::Dict),
    ("account", "accountRequestHeaders", SecretShape::Dict),
    ("deepseek-account", "requestHeaders", SecretShape::Dict),
    ("deepseek-account", "accountRequestHeaders", SecretShape::Dict),
    ("browser-use-stagehand-native", "apiKey", SecretShape::Field),
];

/// Where a secret sits under its field.
#[derive(Clone, Copy)]
enum SecretShape {
    /// The field's own value is secret.
    Field,
    /// Every entry of the field's dictionary is secret; the empty dictionary stays.
    Dict,
}

/// Remove the secret values of `ns` from `value`, returning each removed or
/// declared position and whether it held a value (oracle `redactSecrets`:
/// object properties always, dictionary entries only where present).
fn redact_settings(ns: &str, value: &mut Value) -> Vec<(Vec<String>, bool)> {
    let mut secrets = Vec::new();
    for (_, field, shape) in SECRET_SETTINGS.iter().filter(|(owner, ..)| *owner == ns) {
        let object = value.as_object_mut();
        match shape {
            SecretShape::Field => {
                let set = object
                    .and_then(|object| object.remove(*field))
                    .is_some_and(|removed| !removed.is_null());
                secrets.push((vec![(*field).to_owned()], set));
            }
            SecretShape::Dict => {
                if let Some(entries) = object
                    .and_then(|object| object.get_mut(*field))
                    .and_then(Value::as_object_mut)
                {
                    for (key, _) in std::mem::take(entries) {
                        secrets.push((vec![(*field).to_owned(), key], true));
                    }
                }
            }
        }
    }
    secrets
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
        if let Some(saved) = rows
            .get(crate::session_trash::SETTINGS_NAMESPACE)
            .and_then(|row| row.get("value"))
        {
            crate::session_trash::validate_settings(saved)
                .map_err(|message| format!("invalid settings store: {message}"))?;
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
            subagents: Arc::default(),
            session_log: Arc::default(),
            io,
            _watch: watch,
        };
        backend.persist().await.map_err(|error| error.message)?;
        Ok(backend)
    }

    /// Saved value of the `session-trash` namespace, or an empty object.
    fn trash_settings(&self) -> Value {
        self.state
            .lock()
            .expect("settings state poisoned")
            .get(crate::session_trash::SETTINGS_NAMESPACE)
            .and_then(|row| row.get("value"))
            .cloned()
            .unwrap_or_else(|| json!({}))
    }

    /// Days a trashed session is kept: the saved setting, else `fallback`.
    pub(crate) fn trash_retention_days(&self, fallback: u32) -> u32 {
        crate::session_trash::saved_retention_days(&self.trash_settings()).unwrap_or(fallback)
    }

    /// Age below which an unreferenced attachment is kept: the saved setting, else `fallback`.
    pub(crate) fn attachment_sweep_grace(&self, fallback: Duration) -> Duration {
        crate::session_trash::saved_sweep_grace(&self.trash_settings()).unwrap_or(fallback)
    }

    /// Apply saved subagent limits to the running service, now and on each write.
    pub(crate) fn bind_subagents(&self, service: Arc<NativeSubagentService>) {
        *self.subagents.lock().expect("subagent service poisoned") = Some(service);
        self.apply_subagent_limits();
    }

    /// Make the saved Session log switch control the uploader, now and on each write.
    pub(crate) fn bind_session_log(&self, upload: Arc<SessionLogUpload>) {
        let _ = self.session_log.set(upload);
        self.apply_session_log();
    }

    fn apply_session_log(&self) {
        if let Some(upload) = self.session_log.get() {
            let rows = self.state.lock().expect("settings state poisoned");
            upload.set(rows.pointer("/session-log-deepseek/value/enabled") == Some(&json!(true)));
        }
    }

    fn subagents(&self) -> Option<Arc<NativeSubagentService>> {
        self.subagents
            .lock()
            .expect("subagent service poisoned")
            .clone()
    }

    fn apply_subagent_limits(&self) {
        let service = self.subagents.lock().expect("subagent service poisoned");
        let Some(service) = service.as_ref() else {
            return;
        };
        let stored = {
            let rows = self.state.lock().expect("settings state poisoned");
            rows.pointer("/subagent/value").cloned().unwrap_or_default()
        };
        let (value, _) = settings_layers("subagent", &stored);
        let limit = |key| {
            value
                .get(key)
                .and_then(Value::as_u64)
                .and_then(|limit| usize::try_from(limit).ok())
        };
        if let (Some(depth), Some(active)) = (limit("maxDepth"), limit("maxActiveSubagents")) {
            service.set_limits(depth, active);
        }
    }

    fn namespace_row(ns: &str, stored: &Value, revision: u64) -> Value {
        let (mut value, mut base) = settings_layers(ns, stored);
        let mut user = stored.clone();
        let secrets = redact_settings(ns, &mut value);
        redact_settings(ns, &mut base);
        redact_settings(ns, &mut user);
        let secrets: Vec<Value> = secrets
            .into_iter()
            .map(|(path, set)| json!({"path": path, "set": set}))
            .collect();
        json!({
            "ns": ns,
            "autoGenerate": false,
            "schema": {"type": "object"},
            "value": value,
            "base": base,
            "user": user,
            "revision": revision,
            "applies": "live",
            "secrets": secrets
        })
    }

    async fn persist_unlocked(&self) -> Result<(), RemoteFailure> {
        let text =
            serde_json::to_string_pretty(&*self.state.lock().expect("settings state poisoned"))
                .map_err(|error| internal(error.to_string()))?;
        // Settings can hold secret fields, so the file is owner-only like the oracle's.
        dsh_util_atomic_write::write_file_atomic(
            &*self.file,
            text,
            dsh_util_atomic_write::WriteFileAtomicOptions { mode: 0o600, dir_mode: Some(0o700) },
        )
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
            if namespace == crate::session_trash::SETTINGS_NAMESPACE {
                crate::session_trash::validate_settings(&next).map_err(|message| {
                    RemoteFailure::with_details(
                        "settings/rejected",
                        message,
                        json!({"ns": namespace}).as_object().expect("details object").clone(),
                    )
                })?;
            }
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
        if namespace == "subagent" {
            self.apply_subagent_limits();
        }
        if namespace == "session-log-deepseek" {
            self.apply_session_log();
        }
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

    async fn mutate(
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
                    .map(|(ns, row)| {
                        let mut stored = row.get("value").cloned().unwrap_or(Value::Null);
                        let (mut value, mut base) = settings_layers(ns, &stored);
                        let secrets = redact_settings(ns, &mut value);
                        redact_settings(ns, &mut base);
                        redact_settings(ns, &mut stored);
                        settings_controller::SettingsDescriptor {
                            ns: ns.clone(),
                            auto_generate: false,
                            schema: json!({"type": "object"}),
                            value,
                            base: Some(base),
                            user: Some(stored),
                            revision: row.get("revision").and_then(Value::as_u64).unwrap_or(0),
                            applies: settings_controller::SettingsApplies::Live,
                            secrets: Some(secrets),
                        }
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
                    watch: None,
                    debounce_ms: None,
                },
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(Self::with_provider(Arc::new(provider)))
    }

    /// Serve an already open store, such as the mounted profile's.
    fn with_provider(
        provider: Arc<dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider>,
    ) -> Self {
        Self {
            provider,
            events: Arc::new(SyncMutex::new(None)),
            write_serialization: Arc::new(AsyncMutex::new(())),
        }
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
/// The log-derived fields of one list row, as the verified index stores them.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexedListRow {
    updated_at: i64,
    blank: bool,
    projections: Option<SessionProjectionHints>,
}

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
/// Native host event plane backing the production api-remotes forwarded-event
/// source. This is the browser backend's Cordis-plane analog: listeners attach
/// synchronously at registration, disposers remove exactly their own
/// registration, and emitters invoke listeners in registration order with the
/// first listener failure propagating to the emitter.
#[derive(Default)]
pub struct WebHostEventBus {
    state: Arc<SyncMutex<WebHostEventBusState>>,
    plane: Option<Arc<dsh_cordis::EventPlane>>,
}

impl std::fmt::Debug for WebHostEventBus {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        output
            .debug_struct("WebHostEventBus")
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct WebHostEventBusState {
    next_id: u64,
    emit: Vec<(u64, &'static str, EmitListener)>,
    waterfall: Vec<(u64, &'static str, Arc<dyn WaterfallListener>)>,
}

impl WebHostEventBus {
    /// Construct a bus whose ordinary events also enter the profile's native
    /// Cordis event plane, where the composed api-remotes plugin owns the
    /// oracle forwarded-event listeners.
    pub fn forwarding_to_event_plane(plane: Arc<dsh_cordis::EventPlane>) -> Self {
        Self {
            state: Arc::new(SyncMutex::new(WebHostEventBusState::default())),
            plane: Some(plane),
        }
    }

    /// Invoke every emit listener for `event` in registration order. A listener
    /// failure propagates to the caller exactly as a Cordis listener throw
    /// propagates through `ctx.emit`; later listeners still run in the oracle
    /// only when the emitter catches, so the failure is the caller's to handle.
    pub fn emit(&self, event: &'static str, args: Vec<Value>) -> Result<(), EmitEventError> {
        let listeners = {
            let state = self.state.lock().expect("host event bus poisoned");
            state
                .emit
                .iter()
                .filter(|(_, candidate, _)| *candidate == event)
                .map(|(_, _, listener)| listener.clone())
                .collect::<Vec<_>>()
        };
        for listener in listeners {
            listener(args.clone())?;
        }
        if let Some(plane) = &self.plane {
            plane
                .event::<Vec<Value>>(event)
                .emit(&args)
                .map_err(|error| EmitEventError::error(error.to_string()))?;
        }
        Ok(())
    }
}

impl HostEventRegistry for WebHostEventBus {
    fn on_emit(&self, event: &'static str, listener: EmitListener) -> EventListenerDisposer {
        let id = {
            let mut state = self.state.lock().expect("host event bus poisoned");
            state.next_id += 1;
            let id = state.next_id;
            state.emit.push((id, event, listener));
            id
        };
        let bus_state = self.state.clone();
        EventListenerDisposer::new(move || {
            if let Ok(mut state) = bus_state.lock() {
                state.emit.retain(|(candidate, _, _)| *candidate != id);
            }
        })
    }

    fn on_waterfall(
        &self,
        event: &'static str,
        listener: Arc<dyn WaterfallListener>,
    ) -> EventListenerDisposer {
        let id = {
            let mut state = self.state.lock().expect("host event bus poisoned");
            state.next_id += 1;
            let id = state.next_id;
            state.waterfall.push((id, event, listener));
            id
        };
        let bus_state = self.state.clone();
        EventListenerDisposer::new(move || {
            if let Ok(mut state) = bus_state.lock() {
                state.waterfall.retain(|(candidate, _, _)| *candidate != id);
            }
        })
    }
}

/// The file-backed stores a backend serves Session lists and Workspace state
/// from. A Host opens them before its profile boots so it can answer those
/// reads early, then hands the same instances to [`BrowserBackend`], whose
/// mutations every earlier reader therefore observes.
#[derive(Clone)]
pub struct BackendStores {
    trash: Arc<crate::session_trash::TrashStore>,
    persistence: JsonlSessionPersistence,
    stored: Vec<WorkspaceSessionHeader>,
    catalog: Arc<MemorySessionCatalog>,
    workspace: WorkspaceRegistry,
    workspace_events: broadcast::Sender<WorkspaceFollowFrame>,
}

impl BackendStores {
    /// Open (creating when absent) the stores below `state_root` and start
    /// the Workspace registry.
    pub async fn open(state_root: &Path) -> Result<Arc<Self>, String> {
        let trash = crate::session_trash::TrashStore::open(&state_root.join("session-trash.json"))?;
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
        let catalog = Arc::new(MemorySessionCatalog::new(stored.clone()));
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
        Ok(Arc::new(Self {
            trash: Arc::new(trash),
            persistence,
            stored,
            catalog,
            workspace,
            workspace_events,
        }))
    }
}

/// The Session list and Workspace state a desktop Host serves before its
/// profile has booted, read from the [`BackendStores`] the backend later owns.
/// Every row comes from the verified list index under the summary keys and
/// view inputs recorded for the exact composition being booted; a list with
/// any other row is refused, and the request waits for the backend.
pub struct EarlySurface {
    stores: Arc<BackendStores>,
    index: crate::session_list_index::SessionListIndex,
    sessions_root: PathBuf,
}

/// Every row decoded from its stored log, as a cold launch decodes it, after
/// the backend's writers are flushed; used to refresh the index at shutdown.
struct StoredRows<'a>(&'a BrowserBackend);

#[async_trait]
impl ListRowSource for StoredRows<'_> {
    fn live(&self, _: &CoreSessionHeader) -> bool {
        false
    }

    fn agent_available(&self, _: &CoreSessionHeader) -> bool {
        false
    }

    fn running(&self, _: &CoreSessionHeader) -> bool {
        false
    }

    async fn decode(&self, id: &str) -> Option<Option<DecodedListRow>> {
        let Ok(inspection) = self.0.runtime.inspect_session(&CoreSessionId::from(id)).await else {
            return Some(None);
        };
        let (header, events) = (inspection.meta, inspection.events);
        let facade = self.0.projection_facade(id, &header, Arc::new(events.clone()));
        Some(Some(DecodedListRow {
            updated_at: list_updated_at(header.created_at as i64, &events),
            blank: !events.iter().any(|event| event.kind == "turn/start"),
            projections: self.0.projection_hints(&facade),
        }))
    }
}

/// No Session is live before the backend opens, and no log is decoded.
struct EarlyRows;

#[async_trait]
impl ListRowSource for EarlyRows {
    fn live(&self, _: &CoreSessionHeader) -> bool {
        false
    }

    fn agent_available(&self, _: &CoreSessionHeader) -> bool {
        false
    }

    fn running(&self, _: &CoreSessionHeader) -> bool {
        false
    }

    async fn decode(&self, _: &str) -> Option<Option<DecodedListRow>> {
        None
    }
}

impl EarlySurface {
    pub fn new(state_root: &Path, stores: Arc<BackendStores>) -> Self {
        Self {
            stores,
            index: crate::session_list_index::SessionListIndex::new(state_root),
            sessions_root: state_root.join("sessions"),
        }
    }

    /// The `session/list` value for the composition with `fingerprint`, or
    /// `None` when that composition has no record or any row misses the index.
    pub async fn session_list(&self, fingerprint: &str) -> Option<Value> {
        let (summary_keys, view_inputs) = self.index.profile(fingerprint)?;
        let items = list_rows(
            &ListStores {
                persistence: &self.stores.persistence,
                trash: &self.stores.trash,
                index: &self.index,
                sessions_root: self.sessions_root.clone(),
            },
            &summary_keys,
            &view_inputs,
            &EarlyRows,
            false,
        )
        .await
        .ok()??;
        encode(SessionListValue { items }).ok()
    }

    /// The `session/events` value for the newest history page of a top-level
    /// Session (`request` names no `throughSeq` or `beforeSeq`), read from its
    /// stored log as the backend reads a Session that is not live. `None` for
    /// any other request, a trashed Session, or a failed read; the backend
    /// then answers it.
    pub async fn session_events(&self, request: &Value) -> Option<Value> {
        let request = serde_json::from_value::<SessionPageRequest>(request.clone()).ok()?;
        let SessionAddress::Session { session_id } = &request.address else {
            return None;
        };
        if request.through_seq.is_some() || request.before_seq.is_some() {
            return None;
        }
        validate_history_page_request(&request).ok()?;
        if self.stores.trash.contains(session_id.as_str()) {
            return None;
        }
        let inspection = SessionPersistenceRuntime::new(Arc::new(self.stores.persistence.clone()))
            .inspect_session(&CoreSessionId::from(session_id.as_str()))
            .await
            .ok()?;
        let (header, events) = (inspection.meta, inspection.events);
        header.cwd.as_ref()?;
        validate_history_address(
            &request.address,
            &header,
            find_inherited_event_count(&events).get() as usize,
            None,
        )
        .ok()?;
        encode(history_page(&request, &events).ok()?).ok()
    }

    /// A gateway serving `workspace/follow` from these stores, through the
    /// same descriptor the backend's dispatcher registers.
    pub fn workspace_gateway(
        &self,
    ) -> Arc<dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime> {
        let mut dispatcher = TypertGatewayDispatcher::new();
        let stores = self.stores.clone();
        register_stream(&mut dispatcher, "workspace", "follow", vec![], {
            Arc::new(move |_args, _invocation| {
                let stores = stores.clone();
                Box::pin(async move {
                    Ok(workspace_follow_stream(
                        &stores.workspace,
                        &stores.trash,
                        &stores.workspace_events,
                    ))
                })
            })
        });
        Arc::new(dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime::new(
            dispatcher,
            RemoteEventBroker::default(),
        ))
    }
}

pub struct BrowserBackendOptions {
    /// Stores opened ahead of the backend below the same state root; opened
    /// here when absent.
    pub stores: Option<Arc<BackendStores>>,
    /// Harness home whose attachment store receives uploads; the state root
    /// without one. Profile plugins read attachments below `DSH_HOME`.
    pub attachment_home: Option<PathBuf>,
    pub documents_directory: Option<String>,
    pub documents_lookup_timeout: Duration,
    pub directory_picker: DirectoryPickerBackendKind,
    pub legacy_tools: Option<LegacyToolingConfig>,
    pub profile_tooling: Option<ProfileTooling>,
    pub profile_llm: Option<Arc<LlmRuntime>>,
    pub profile_default_model:
        Option<Arc<dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig>>,
    pub command_runtime: Option<Arc<CommandRuntime>>,
    pub profile_settings: Option<(
        &'static [&'static str],
        Arc<dyn settings_controller::SettingsFormsPort>,
    )>,
    /// Compose the standalone Web profile's persistent manager. Desktop Hosts
    /// set this false and inject the booted profile's manager instead.
    pub compose_plugin_manager: bool,
    /// Directory of the booted profile, whose packages the Loader composes.
    /// `pluginManager` installs and lists there; without one, a managed
    /// profile below the state root.
    pub plugin_profile_dir: Option<PathBuf>,
    /// Credential store of a profile booted outside this backend. Desktop
    /// Hosts pass theirs so Settings writes the keys its model routes read.
    pub profile_credentials:
        Option<Arc<dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider>>,
    /// Deployment cap matching the oracle workspace-files `maxEntries` config.
    pub workspace_file_max_entries: usize,
    /// Days a trashed session is kept before it is purged; validated by
    /// [`crate::session_trash::validate_retention_days`] when the backend opens.
    pub trash_retention_days: u32,
    /// Age below which an unreferenced attachment object is kept, so an upload
    /// that no session log mentions yet survives the cleanup.
    pub attachment_sweep_grace: Duration,
    /// Next-prompt suggestions requested after each completed top-level turn.
    pub prompt_suggestions: PromptSuggestionConfig,
}

impl Default for BrowserBackendOptions {
    fn default() -> Self {
        Self {
            stores: None,
            attachment_home: None,
            documents_directory: None,
            documents_lookup_timeout: Duration::from_secs(10),
            directory_picker: DirectoryPickerBackendKind::Browse,
            legacy_tools: None,
            profile_tooling: None,
            profile_llm: None,
            profile_default_model: None,
            command_runtime: None,
            profile_settings: None,
            compose_plugin_manager: true,
            plugin_profile_dir: None,
            profile_credentials: None,
            workspace_file_max_entries: crate::workspace_files::DEFAULT_MAX_ENTRIES,
            trash_retention_days: crate::session_trash::DEFAULT_RETENTION_DAYS,
            prompt_suggestions: PromptSuggestionConfig::resolve(
                PromptSuggestionRequest::default(),
            )
            .expect("default prompt suggestion policy is valid"),
            attachment_sweep_grace: Duration::from_secs(24 * 60 * 60),
        }
    }
}

pub struct ProfileTooling {
    pub tools: Arc<ToolRegistry>,
    pub presets: Arc<dsh_preset_agent_preset_registry::units::u103b::AgentPresetRegistry>,
    pub agents: dsh_core_agent::LiveAgentRegistry,
}

struct LiveSlashCommandAgent {
    agent: Arc<dsh_core_agent::Agent>,
    preset: Option<ScopeKey>,
}

impl CommandAgent for LiveSlashCommandAgent {
    fn scope_key(&self) -> ScopeKey {
        ScopeKey::new(self.agent.id().as_str())
    }

    fn preset_scope_key(&self) -> Option<ScopeKey> {
        self.preset.clone()
    }

    fn session_log(&self) -> Arc<dyn CommandSessionLog> {
        Arc::new(LiveSlashCommandLog(self.agent.session()))
    }
}

struct LiveSlashCommandLog(LiveSession);

impl LiveSlashCommandLog {
    fn append(&self, kind: &str, event: impl serde::Serialize) -> Result<(), CommandLogError> {
        self.0
            .append(SessionEventInput {
                kind: kind.to_owned(),
                data: serde_json::to_value(event)
                    .map_err(|error| CommandLogError(error.to_string()))?,
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .map(|_| ())
            .map_err(|error| CommandLogError(error.to_string()))
    }
}

impl CommandSessionLog for LiveSlashCommandLog {
    fn append_command_run(&self, event: CommandRunEvent) -> Result<(), CommandLogError> {
        self.append("command/run", event)
    }

    fn append_command_done(&self, event: CommandDoneEvent) -> Result<(), CommandLogError> {
        self.append("command/done", event)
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
/// command plane. It executes through the real shell and preserves the oracle's
/// model-visible output markers for foreground completion and timeout.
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

/// Canonical model-facing output schema of the oracle `skill` tool, compiled
/// from the TypeScript value-schema declaration.
fn skill_tool_output_schema() -> Value {
    // Author-facing value-schema DSL: requiredness is declared per property.
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "name": { "type": "string", "required": true },
            "provider": { "type": "string", "required": true },
            "resourceBase": {
                "oneOf": [
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "kind": { "type": "string", "const": "directory", "required": true },
                            "path": { "type": "string", "required": true },
                        },
                    },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "kind": { "type": "string", "const": "url", "required": true },
                            "url": { "type": "string", "required": true },
                        },
                    },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "kind": { "type": "string", "const": "opaque", "required": true },
                            "description": { "type": "string", "required": true },
                        },
                    },
                ],
            },
            "content": { "type": "string", "required": true },
        },
    })
}

fn skill_resource_base_json(
    base: Option<&dsh_skill_skill::units::u031c::SkillResourceBase>,
) -> Option<Value> {
    match base {
        Some(dsh_skill_skill::units::u031c::SkillResourceBase::Directory { path }) => Some(json!({
            "kind": "directory",
            "path": path,
        })),
        Some(dsh_skill_skill::units::u031c::SkillResourceBase::Url { url }) => Some(json!({
            "kind": "url",
            "url": url,
        })),
        Some(dsh_skill_skill::units::u031c::SkillResourceBase::Opaque { description }) => {
            Some(json!({
                "kind": "opaque",
                "description": description,
            }))
        }
        None => None,
    }
}

fn skill_resource_base_from_json(
    value: Option<&Value>,
) -> Option<dsh_skill_skill::units::u031c::SkillResourceBase> {
    let base = value?;
    match base.get("kind").and_then(Value::as_str) {
        Some("directory") => Some(
            dsh_skill_skill::units::u031c::SkillResourceBase::Directory {
                path: base
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            },
        ),
        Some("url") => Some(dsh_skill_skill::units::u031c::SkillResourceBase::Url {
            url: base
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        }),
        Some("opaque") => Some(dsh_skill_skill::units::u031c::SkillResourceBase::Opaque {
            description: base
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        }),
        _ => None,
    }
}

/// Oracle `tool-skill` model-facing `skill` loader tool: policy-checked
/// registry load with the canonical `<skill_content>` render frame.
fn register_native_skill_tool(
    registry: &ToolRegistry,
    skills: Arc<dsh_skill_skill::units::u031c::SkillRegistry>,
    cwd_by_scope: crate::session_content::SessionCwdByScope,
    fallback_cwd: String,
) -> Result<ToolRegistration, String> {
    use dsh_skill_skill::units::u031c as skill_registry;
    let execute_skills = skills.clone();
    let definition = define_tool(DefineToolOptions {
        name: "skill".into(),
        description: "Load the full instructions for a skill. Call it before acting on a task that names or clearly matches a skill in the session skill catalog.".into(),
        parameters: json!({
            "name": {"type":"string","required":true,"description":"The exact skill name from the available skills list."}
        }),
        output_schema: skill_tool_output_schema(),
        render: Arc::new(|_args, value| {
            let name = value.get("name").and_then(Value::as_str).unwrap_or_default();
            let provider = value
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let content = value
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let resource_base = skill_resource_base_from_json(value.get("resourceBase"));
            Ok(vec![ContentBlock::Text {
                text: skill_registry::render_skill_content(
                    name,
                    provider,
                    resource_base.as_ref(),
                    content,
                ),
                extra: Default::default(),
            }])
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: Some(30_000.0),
        is_concurrency_safe: Some(Arc::new(|_| true)),
        execute: Arc::new(move |args, exec| {
            let skills = execute_skills.clone();
            let cwd_by_scope = cwd_by_scope.clone();
            let fallback_cwd = fallback_cwd.clone();
            Box::pin(async move {
                if exec.signal().aborted() {
                    return Err(HarnessError::abort(
                        "tool call aborted before dispatch",
                        "ABORTED_BEFORE_DISPATCH",
                    ));
                }
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| HarnessError::type_error("skill name must be a string"))?
                    .to_owned();
                if !skill_registry::is_skill_name(&name) {
                    return Err(HarnessError::named(
                        "ToolArgsError",
                        format!("invalid arguments: invalid skill name \"{name}\""),
                        "INVALID_ARGS",
                    ));
                }
                let cwd = exec
                    .agent
                    .as_ref()
                    .and_then(|agent| {
                        cwd_by_scope
                            .lock()
                            .expect("session cwd map poisoned")
                            .get(&agent.scope_key())
                            .cloned()
                    })
                    .unwrap_or(fallback_cwd);
                let options = skill_registry::SkillViewOptions {
                    cwd: Some(cwd),
                    ..Default::default()
                };
                let not_found = || {
                    HarnessError::named(
                        "SkillError",
                        format!("skill \"{name}\" is unknown or no longer available"),
                        "SKILL_NOT_FOUND",
                    )
                };
                let not_model_invocable = || {
                    HarnessError::named(
                        "SkillError",
                        format!("skill \"{name}\" is not available for model invocation"),
                        "SKILL_NOT_MODEL_INVOCABLE",
                    )
                };
                let summaries = skills.list(&options).await.map_err(|error| {
                    HarnessError::named("SkillError", error.to_string(), "SKILL_REGISTRY_ERROR")
                })?;
                let summary = summaries.iter().find(|skill| skill.name == name);
                let Some(summary) = summary else {
                    return Err(not_found());
                };
                if !summary.invocation.model_invocable {
                    return Err(not_model_invocable());
                }
                let skill = skills
                    .get(&name, &options)
                    .await
                    .map_err(|error| {
                        HarnessError::named("SkillError", error.to_string(), "SKILL_REGISTRY_ERROR")
                    })?
                    .ok_or_else(not_found)?;
                if !skill.summary.invocation.model_invocable {
                    return Err(not_model_invocable());
                }
                let mut output = json!({
                    "name": skill.summary.name,
                    "provider": skill.summary.provider,
                });
                if let Some(base) = skill_resource_base_json(skill.summary.resource_base.as_ref())
                {
                    output["resourceBase"] = base;
                }
                output["content"] = json!(skill.content);
                Ok(output)
            })
        }),
        project_content: None,
        finalize_content: None,
        present_call: Some(Arc::new(|args| {
            let name = args.get("name")?.as_str()?;
            let mut view = dsh_core_tools::units::u022b::presentation::ToolCallView::generic(
                format!("Load skill {name}"),
            );
            if let dsh_core_tools::units::u022b::presentation::ToolCallView::Generic(
                ref mut generic,
            ) = view
            {
                generic.kind = Some(
                    dsh_core_tools::units::u022b::presentation::ToolCallKind::Read,
                );
                generic.raw_input = Some(json!(name));
            }
            Some(view)
        })),
        present_result: None,
    })
    .map_err(|error| format!("native skill tool definition failed: {error}"))?;
    registry
        .register(Arc::new(definition))
        .map_err(|error| format!("native skill tool registration failed: {error}"))
}

/// Oracle `bundleCatalogEntry` rows of the recommendation skills' dynamic
/// catalog suffix. `eligible_only` selects the `official-plugins` filter
/// (official, optional, usable bundles); the `personalized-pages` splice
/// passes every official bundle.
fn recommendation_plugin_catalog_json(
    profile: &Path,
    picker_kind: DirectoryPickerBackendKind,
    eligible_only: bool,
) -> String {
    let picker = match picker_kind {
        DirectoryPickerBackendKind::Native => {
            crate::plugin_inventory::DirectoryPickerInventoryKind::Native
        }
        DirectoryPickerBackendKind::Browse => {
            crate::plugin_inventory::DirectoryPickerInventoryKind::Browse
        }
    };
    let bundles = crate::plugin_inventory::list_bundles(profile, picker).unwrap_or(Value::Null);
    let Some(items) = bundles.as_array() else {
        return "[]".to_owned();
    };
    let rows: Vec<Value> = items
        .iter()
        .filter(|bundle| {
            bundle.get("official").and_then(Value::as_bool) == Some(true)
                && (!eligible_only
                    || (bundle.get("optional").and_then(Value::as_bool) == Some(true)
                        && bundle.get("availability").and_then(Value::as_str) != Some("missing")
                        && bundle.get("readOnlyReason").is_none()
                        && bundle.get("error").is_none()))
        })
        .map(|bundle| {
            let meta = bundle.get("meta").cloned().unwrap_or(Value::Null);
            let title = meta
                .get("title")
                .map(|value| {
                    value
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| value.get("en").and_then(Value::as_str).map(str::to_owned))
                        .unwrap_or_else(|| {
                            bundle
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned()
                        })
                })
                .unwrap_or_else(|| {
                    bundle
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                });
            let description = meta
                .get("description")
                .map(|value| {
                    value
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| value.get("en").and_then(Value::as_str).map(str::to_owned))
                        .unwrap_or_default()
                })
                .or_else(|| {
                    bundle
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_default();
            json!({
                "name": bundle.get("name").and_then(Value::as_str).unwrap_or_default(),
                "title": title,
                "description": description,
                "enabled": bundle.get("enabled").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .collect();
    serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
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

/// `session/delete` arguments.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionDeleteRequest {
    session_id: String,
}

/// `session/deleteMany` arguments.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionDeleteManyRequest {
    session_ids: Vec<String>,
}

pub struct BrowserBackend {
    workspace: WorkspaceRegistry,
    persistence: JsonlSessionPersistence,
    runtime: SessionPersistenceRuntime,
    catalog: Arc<MemorySessionCatalog>,
    session_cwds: TerminalSessionCwdMap,
    terminals: Arc<TerminalController<LocalTerminalRuntime>>,
    background_jobs: Option<Arc<crate::background_jobs::Registry>>,
    workspace_events: broadcast::Sender<WorkspaceFollowFrame>,
    session_events: broadcast::Sender<(String, SessionWireEvent)>,
    control_events: broadcast::Sender<SessionControlFrame>,
    workspace_mutations: Mutex<()>,
    directory_picker: ComposedDirectoryPicker,
    documents_directory: Option<String>,
    documents_lookup_timeout: Duration,
    workspace_file_max_entries: usize,
    projections: Arc<SessionProjectionRuntime>,
    workspace_changes:
        Option<Arc<dsh_deliverables_workspace_changes::units::u040a::WorkspaceChangesRegistry>>,
    workspace_changes_observers: SyncMutex<HashMap<CoreSessionId, u64>>,
    permissions: SyncMutex<Option<crate::permission_plane::PermissionPlane>>,
    projection_tokens: SyncMutex<HashMap<String, u64>>,
    projection_session_ids: Arc<SyncMutex<HashMap<u64, String>>>,
    session_create_lock: AsyncMutex<()>,
    /// Trashed sessions: hidden from every list, restorable until purged.
    trash: Arc<crate::session_trash::TrashStore>,
    /// Days a trashed session is kept before the automatic purge.
    trash_retention_days: u32,
    /// Versioned attachment store root swept for unreferenced objects.
    attachment_root: PathBuf,
    /// Unreferenced attachment objects younger than this are kept.
    attachment_sweep_grace: Duration,
    /// Spill store of the booted profile, when it has one.
    spill: SyncMutex<Option<Arc<dyn dsh_spill_spill::units::u029b::SpillStore>>>,
    command_serving: SyncMutex<Option<Arc<SessionCommandServing>>>,
    /// Canonical slash-command registry owning the `commands/list` Remote
    /// surface. Command plugins register into this one runtime as their
    /// migration units land; the endpoint reads the live registry, so the
    /// catalog is never a second handwritten copy.
    command_runtime: Arc<CommandRuntime>,
    skills: crate::skills::BrowserSkills,
    /// Late-bound profile manager. One Arc cell only; inventory is read live on
    /// every Remote call, never cached into a second growing authority.
    plugin_manager: SyncMutex<Option<Arc<PluginManager>>>,
    agent_host: LiveAgentHost,
    session_agents: Arc<dsh_api_session_controller::units::u002::agent::ApiSessionAgentController>,
    state_invalidation_hub: crate::session_state::SessionStateInvalidationHub,
    state_broker: SyncMutex<Option<RemoteEventBroker>>,
    agent_presets: Option<Arc<dsh_preset_agent_preset_registry::units::u103b::AgentPresetRegistry>>,
    profile_llm: Option<Arc<LlmRuntime>>,
    default_model: AgentModelSelection,
    default_model_service: Arc<crate::command_plane::SettingsDefaultModel>,
    file_uploads: Arc<dyn dsh_client_file_upload::units::u167a::FileUploadIntake>,
    attachments: Arc<crate::command_plane::StoreAttachments>,
    model_registry: Arc<dyn LlmRegistryFacade>,
    session_event_objects: SyncMutex<HashMap<String, (u64, CoreSessionStatusConnector)>>,
    reading: SessionStatusService,
    feedback_mutations: AsyncMutex<()>,
    pub(crate) account: AccountBackend,
    settings: SettingsBackend,
    profile_settings: Option<(Vec<String>, Arc<dyn settings_controller::SettingsFormsPort>)>,
    shortcuts: BrowserShortcutsBackend,
    credentials: CredentialsBackend,
    home: String,
    cwd: String,
    state_root: PathBuf,
    /// Verified list rows; see [`crate::session_list_index`].
    list_index: crate::session_list_index::SessionListIndex,
    /// Inputs besides fold state that summary views read, by projection key;
    /// part of every list-index key.
    summary_view_inputs: SyncMutex<serde_json::Map<String, Value>>,
    /// Profile directory whose packages `pluginManager` installs and lists.
    plugin_profile_dir: PathBuf,
    remote_connection: crate::remote_connection::RemoteConnectionState,
    session_content_hooks: Arc<crate::session_content::SessionContentHooks>,
    session_content_runtime: SyncMutex<Option<dsh_cordis::Runtime>>,
    plugin_management: Option<crate::plugin_management::PluginManagement>,
    pub(crate) plugin_market: crate::plugin_market::WebPluginMarket,
    speech: Arc<crate::speech::SpeechHost>,
    host_event_bus: Arc<SyncMutex<Option<Arc<WebHostEventBus>>>>,
    /// Kept alive for the backend's lifetime; generation stops when dropped.
    prompt_suggestions: Arc<PromptSuggestionBackend>,
    schedule: Arc<dsh_schedule_schedule::units::u024b::ScheduleService>,
    schedule_host: Arc<crate::schedule::WebScheduleHostFacade>,
    _schedule_storage_registration: dsh_storage_storage::units::u034c::BackendRegistration,
    _builtin_tool_registrations: Vec<ToolRegistration>,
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
        self.reading.close();
        let runtime = self.runtime.clone();
        let schedule = self.schedule.clone();
        let prompt_runtime = self
            .session_content_runtime
            .lock()
            .expect("session content runtime poisoned")
            .take();
        let terminals = Arc::clone(&self.terminals);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let _ = schedule.close().await;
                if let Some(prompt_runtime) = prompt_runtime {
                    prompt_runtime.shutdown().await;
                }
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

    /// cwd one session's skill catalog resolves against: the live/recorded
    /// session workspace, then the host process cwd as the oracle falls back
    /// to `workingDirectory.defaultDirectory`.
    pub fn skill_listing_cwd(&self, session_id: &str) -> String {
        self.session_cwds
            .lock()
            .expect("terminal session cwd map poisoned")
            .get(session_id)
            .cloned()
            .unwrap_or_else(|| self.cwd.clone())
    }

    pub async fn open(state_root: &Path) -> Result<Arc<Self>, String> {
        Self::open_with_options(state_root, BrowserBackendOptions::default()).await
    }

    pub async fn open_with_options(
        state_root: &Path,
        options: BrowserBackendOptions,
    ) -> Result<Arc<Self>, String> {
        Self::open_with_profile(state_root, options, None).await
    }

    async fn open_with_profile(
        state_root: &Path,
        mut options: BrowserBackendOptions,
        profile: Option<(&dsh_cordis::Runtime, &mut TypertGatewayDispatcher)>,
    ) -> Result<Arc<Self>, String> {
        let profile_settings = options
            .profile_settings
            .map(|(namespaces, owner)| {
                (
                    namespaces.iter().map(|ns| (*ns).to_owned()).collect(),
                    owner,
                )
            })
            .or_else(|| {
                profile
                    .as_ref()
                    .and_then(|(runtime, _)| native_models_settings(runtime))
            });
        if let Some(directory) = &options.documents_directory {
            dsh_api_workspace_controller::units::u005a::validate_documents_directory(directory)?;
        }
        if options.documents_lookup_timeout.is_zero() {
            return Err("documentsLookupTimeoutMs must be at least 1".into());
        }
        if options.workspace_file_max_entries == 0 {
            return Err("workspaceFileMaxEntries must be at least 1".into());
        }
        crate::session_trash::validate_retention_days(options.trash_retention_days)?;
        let stores = match options.stores.take() {
            Some(stores) => stores,
            None => BackendStores::open(state_root).await?,
        };
        let BackendStores {
            trash,
            persistence,
            stored,
            catalog,
            workspace,
            workspace_events,
        } = (*stores).clone();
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
        let stored_schedule_headers = stored.clone();
        let (session_events, _) = broadcast::channel(1024);
        let (control_events, _) = broadcast::channel(256);
        let account = AccountBackend::open(state_root).await?;
        let projections = if let Some((profile, _)) = &profile {
            profile.get::<SessionProjectionRuntime>("sessionProjectionRuntime")
                .ok_or("web profile has no sessionProjectionRuntime service")?
        } else {
            let projections = SessionProjectionRuntime::new();
            projections
                .register_ready_units()
                .map_err(|error| format!("projection unit registration failed: {error}"))?;
            projections
        };
        projections
            .register_projection(Arc::new(crate::command_plane::ContinuationProjectionUnit))
            .map_err(|error| format!("continuation projection registration failed: {error}"))?;
        projections
            .register_projection(Arc::new(crate::command_plane::ModelSelectionProjectionUnit))
            .map_err(|error| format!("modelSelection projection registration failed: {error}"))?;
        projections
            .register_projection(Arc::new(dsh_boot_app_boot::units::u093a::team::TeamProjectionUnit))
            .map_err(|error| format!("agentTeam projection registration failed: {error}"))?;
        let projection_session_ids: Arc<SyncMutex<HashMap<u64, String>>> =
            Arc::new(SyncMutex::new(HashMap::new()));
        {
            let control_sender = control_events.clone();
            let ids = Arc::clone(&projection_session_ids);
            let projections_for_control = projections.clone();
            projections
                .registry()
                .on_event_change(Box::new(move |token, changes, seq| {
                    let session_id =
                        projections_for_control
                            .session_id_for_token(token)
                            .or_else(|| {
                                ids.lock()
                                    .expect("poisoned")
                                    .get(&token)
                                    .cloned()
                                    .map(CoreSessionId::from)
                            });
                    let Some(session_id) = session_id else {
                        return;
                    };
                    // A lagging or absent receiver drops the frame here; the
                    // control stream's next baseline realigns it, matching the
                    // follow streams' lagged-frame policy.
                    let _ = control_sender.send(SessionControlFrame::Projection {
                        session_id: session_id.as_str().into(),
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
        // A mounted profile owns `$DSH_HOME/.credentials.yaml`, which its model
        // routes read; Settings must write that same store.
        let credentials = match profile.as_ref().and_then(|(profile, _)| {
            profile.get::<dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider>(
                "credentials.local",
            )
        }).or_else(|| options.profile_credentials.clone()) {
            Some(provider) => CredentialsBackend::with_provider(provider),
            None => CredentialsBackend::open(state_root).await?,
        };
        let runtime = if let Some((profile, _)) = &profile {
            let sessions = profile
                .get::<SessionStore>("sessions")
                .ok_or("web profile has no sessions service")?;
            let agents = profile
                .get::<dsh_core_agent::LiveAgentRegistry>("agents")
                .ok_or("web profile has no agents service")?;
            SessionPersistenceRuntime::with_stores(
                Arc::new(persistence.clone()),
                (*sessions).clone(),
                (*agents).clone(),
            )
        } else if let Some(tooling) = &options.profile_tooling {
            SessionPersistenceRuntime::with_stores(
                Arc::new(persistence.clone()),
                SessionStore::new(),
                tooling.agents.clone(),
            )
        } else {
            SessionPersistenceRuntime::new(Arc::new(persistence.clone()))
        };
        let background_jobs = profile
            .as_ref()
            .and_then(|(runtime, _)| {
                runtime.get::<dsh_boot_app_boot::units::u093a::jobs_factories::JobsService>("jobs")
            })
            .map(|service| crate::background_jobs::Registry::new(service.registry().clone()));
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
        let advertised_url = std::env::var("DSH_WEB_ADVERTISED_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:3080".to_owned());
        let session_cwd_by_scope: crate::session_content::SessionCwdByScope =
            Arc::new(SyncMutex::new(HashMap::new()));
        let session_web_url: crate::session_content::SessionWebUrl =
            Arc::new(SyncMutex::new(String::new()));
        let system_prompt_composition = crate::session_content::compose_system_prompt(
            &cwd,
            &advertised_url,
            session_cwd_by_scope.clone(),
            session_web_url.clone(),
        )
        .await?;
        let attachments = crate::command_plane::open_attachment_store(
            options.attachment_home.as_deref().unwrap_or(state_root),
        );
        projections
            .register_projection(Arc::new(
                crate::command_plane::ImageLimitsProjectionUnit(attachments.clone()),
            ))
            .map_err(|error| format!("imageLimits projection registration failed: {error}"))?;
        let standalone_tooling = profile
            .as_ref()
            .map(|(profile, _)| {
                Ok::<_, String>(ProfileTooling {
                    tools: profile
                        .get::<ToolRegistry>("tools")
                        .ok_or("web profile has no tools service")?,
                    presets: profile
                        .get("agentPresets")
                        .ok_or("web profile has no agentPresets service")?,
                    agents: runtime.agents(),
                })
            })
            .transpose()?;
        let skill_assets = crate::skill_assets::materialize_skill_assets(state_root)?;
        // A booted profile's plugins are managed in its own directory, the one
        // its Loader composes; the standalone backend keeps a managed profile
        // below the state root.
        let plugin_profile_dir = options
            .plugin_profile_dir
            .clone()
            .unwrap_or_else(|| state_root.join("profile"));
        let recommendation_catalogs = {
            let official_root = plugin_profile_dir.clone();
            let pages_root = plugin_profile_dir.clone();
            let picker = options.directory_picker;
            crate::skills::RecommendationCatalogs {
                official_plugins: Arc::new(move || {
                    recommendation_plugin_catalog_json(&official_root, picker, true)
                }),
                personalized_pages: Arc::new(move || {
                    recommendation_plugin_catalog_json(&pages_root, picker, false)
                }),
            }
        };
        let browser_skills = crate::skills::BrowserSkills::new(
            &skill_assets.bundled,
            &skill_assets.office,
            recommendation_catalogs,
        )?;
        let (tool_registry, live_presets, builtin_tool_registrations) =
            match standalone_tooling.or(options.profile_tooling) {
                Some(profile) => {
                    if options.legacy_tools.is_some() {
                        return Err(
                            "profile tooling and standalone legacy tooling are mutually exclusive"
                                .into(),
                        );
                    }
                    (profile.tools, Some(profile.presets), Vec::new())
                }
                None => {
                    let registry = Arc::new(ToolRegistry::new());
                    let bash = register_native_bash_tool(&registry)?;
                    let skill = register_native_skill_tool(
                        &registry,
                        browser_skills.registry(),
                        session_cwd_by_scope.clone(),
                        cwd.clone(),
                    )?;
                    (registry, None, vec![bash, skill])
                }
            };
        if live_presets.is_some() {
            projections
                .register_projection(Arc::new(
                    dsh_preset_agent_preset_registry::units::u103b::types::AgentPresetProjection,
                ))
                .map_err(|error| format!("agentPreset projection registration failed: {error}"))?;
        }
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
        let profile_llm = options.profile_llm.or_else(|| {
            profile
                .as_ref()
                .and_then(|(profile, _)| profile.get::<LlmRuntime>("llm"))
        });
        if let Some(runtime) = &profile_llm {
            runtime.set_file_read_path_resolver(Arc::new(LocalFileReadPathResolver {
                attachments: attachments.clone(),
            }));
        }
        let profile_default_model = options.profile_default_model.or_else(|| {
            profile
                .as_ref()
                .and_then(|(profile, _)| profile.get("agentDefaultModel"))
        });
        let profile_editor = profile.as_ref().and_then(|(profile, _)| {
            profile.get(crate::profile_settings::PROFILE_DEFAULT_MODEL_EDITOR)
        });
        let profile_models = profile_llm.as_ref().map(|runtime| {
            let models = Arc::new(RuntimeLlmRegistryFacade {
                runtime: runtime.clone(),
            });
            (
                models.clone() as Arc<dyn LlmRegistryFacade>,
                models as Arc<dyn LlmCommandFacade>,
            )
        });
        let workspace_changes = profile
            .as_ref()
            .and_then(|(profile, _)| profile.get("workspaceChanges"));
        if let Some(changes) = &workspace_changes {
            crate::workspace_changes::install_worker_intents(&tool_registry, Arc::clone(changes));
        }
        let mut turn_composition = match &profile_llm {
            Some(runtime) => TurnCompositionServices::with_llm_runtime(
                runtime.clone(),
                tool_registry,
                api_key_resolver.clone(),
            ),
            None => TurnCompositionServices::nvidia_nim_with_api_key_resolver(
                tool_registry,
                api_key_resolver.clone(),
                None,
            ),
        };
        title_plane.set_model(turn_composition.model.clone());
        if let Some(runtime) = &profile_llm {
            title_plane.set_llm(runtime.clone());
        }
        turn_composition =
            turn_composition.with_system_prompt(system_prompt_composition.system_prompt.clone());
        if let Some(changes) = &workspace_changes {
            turn_composition = turn_composition.with_workspace_changes(Arc::clone(changes));
        }
        if let Some(rounds) = profile.as_ref().and_then(|(profile, _)| {
            profile.get::<dsh_goal_goal::units::u039b::rounds::GoalRounds>(
                dsh_goal_goal::units::u039b::rounds::SERVICE,
            )
        }) {
            rounds.bind_host_persistence(runtime.clone()).map_err(|error| error.to_string())?;
            turn_composition = turn_composition.with_goal_rounds(rounds);
        }
        if let Some(compaction) = profile.as_ref().and_then(|(profile, _)| {
            profile.get::<dsh_api_session_controller::units::u002::compaction::CompactionSettings>(
                "compaction",
            )
        }) {
            turn_composition = turn_composition.with_compaction(compaction);
        }
        if let Some(recovery) = profile.as_ref().and_then(|(profile, _)| {
            profile.get::<dsh_api_session_controller::units::u002::image_offload::ImageOffloadRecovery>(
                dsh_api_session_controller::units::u002::image_offload::IMAGE_OFFLOAD_SERVICE,
            )
        }) {
            turn_composition = turn_composition.with_image_offload(recovery);
        }
        let profile_commands = profile
            .as_ref()
            .and_then(|(profile, _)| profile.get("commands"));
        let profile_plugin_manager = profile
            .as_ref()
            .and_then(|(profile, _)| profile.get::<PluginManager>("pluginManager"));
        // The booted profile's manager reads its directory's installed bundles,
        // third-party ones included; the embedded inventory serves only a
        // backend without one.
        let booted_plugin_manager = profile_plugin_manager.is_some();
        let mut legacy_pre_step_bridge = false;
        let preset_dispatcher = if let Some((profile, dispatcher)) = profile {
            let system_prompt = profile
                .get::<SystemPrompt>("systemPrompt")
                .ok_or("web profile has no systemPrompt service")?;
            turn_composition = turn_composition.with_system_prompt(system_prompt);
            let bridge = profile
                .get::<dsh_cordis::js_bridge::JsCompatFacade>(
                    dsh_cordis::js_bridge::JS_BRIDGE_SERVICE_KEY,
                )
                .ok_or("web profile has no JS compatibility bridge")?;
            turn_composition = turn_composition.with_js_bridge(bridge.bridge().clone());
            legacy_pre_step_bridge = true;
            let registry = live_presets
                .as_ref()
                .ok_or("web profile has no agentPresets service")?;
            turn_composition = turn_composition.with_preset_registry(registry.clone());
            let default = registry
                .resolve(None)
                .await
                .map_err(|error| error.to_string())?;
            if let Some(error) = default.broken {
                return Err(format!(
                    "Agent preset {} is unavailable: {error}",
                    default.id
                ));
            }
            Some(dispatcher)
        } else {
            None
        };
        let (services, shared) = crate::command_plane::command_plane_services(
            workspace.clone(),
            catalog.clone(),
            projections.clone(),
            settings.clone(),
            api_key_resolver.clone(),
            attachments,
            runtime.clone(),
            turn_composition,
            default_model.clone(),
            profile_default_model,
            profile_editor,
            profile_models,
            cwd.clone(),
            Some(titles),
        );
        runtime.install_projection_runtime(projections.clone());
        let model_registry = services.llm.clone();
        let suggestion_model = services.turn_composition.model.clone();
        let composition =
            dsh_api_session_controller::units::u002::composition::NativeSessionComposition::compose_with_preset_binding(
                services,
                |agents| live_presets.clone().map(|registry| match preset_dispatcher {
                    Some(dispatcher) => dsh_api_session_controller::units::u002::presets::register_live_agent_preset_remote(dispatcher, registry, agents),
                    None => dsh_api_session_controller::units::u002::presets::LiveAgentPresetRegistryFacade::new(registry, agents),
                }),
            );
        // The fork-query and upload facades late-bind exactly this one host;
        // composition is fully assembled before any command can execute.
        let _ = shared.host.set(composition.host.clone());
        let default_model_service = shared.default_model.clone();
        let agent_host = composition.host.clone();
        let state_invalidation_hub = crate::session_state::SessionStateInvalidationHub::install(
            agent_host.live_registry(),
        );
        let session_agents = composition.agents.clone();
        let command_port = composition.command_port.clone();
        let schedule_host = Arc::new(crate::schedule::WebScheduleHostFacade::new(
            agent_host.clone(),
            command_port.clone(),
            workspace.clone(),
            runtime.clone(),
            catalog.clone(),
            &stored_schedule_headers,
            title_plane.service(),
        ));
        let (schedule, schedule_storage_registration) =
            crate::schedule::open_schedule_service(state_root, schedule_host.clone()).await?;
        let session_content_hooks = Arc::new(crate::session_content::SessionContentHooks::new(
            session_cwd_by_scope,
            session_web_url,
            !legacy_pre_step_bridge,
            Some(browser_skills.registry()),
        ));
        {
            let hook_host = agent_host.clone();
            let hook_registrations = session_content_hooks.clone();
            agent_host
                .live_registry()
                .observe_lifecycle(move |agent, edge| {
                    if edge == AgentLifecycleEdge::Disposed {
                        hook_registrations.drop_agent(agent);
                        return;
                    }
                    if edge != AgentLifecycleEdge::Created {
                        return;
                    }
                    let facade = hook_host.facade_for(agent.clone());
                    if let Some(composer) = facade.turn_composer() {
                        hook_registrations.install(agent.clone(), composer.hooks().as_ref());
                    }
                });
        }
        let session_content_runtime = SyncMutex::new(Some(system_prompt_composition.runtime));
        let plugin_manager = if options.compose_plugin_manager {
            match profile_plugin_manager {
                Some(manager) => Some(manager),
                None => Some(open_web_plugin_manager(state_root)?),
            }
        } else {
            None
        };
        let host_event_bus: Arc<SyncMutex<Option<Arc<WebHostEventBus>>>> =
            Arc::new(SyncMutex::new(None));
        let prompt_suggestions = {
            let bus = host_event_bus.clone();
            PromptSuggestionBackend::install(
                &agent_host.live_registry(),
                suggestion_model,
                options.prompt_suggestions.clone(),
                Arc::new(move |suggestion: PromptSuggestion| {
                    let Some(bus) = bus.lock().expect("poisoned").clone() else {
                        return;
                    };
                    let payload = json!({
                        "sessionId": suggestion.session_id,
                        "turn": suggestion.turn,
                        "text": suggestion.text,
                    });
                    if let Err(error) = bus.emit("prompt-suggestion/ready", vec![payload]) {
                        tracing::debug!(error = %error.message, "could not publish prompt suggestion");
                    }
                }),
            )
        };
        let backend = Arc::new(Self {
            prompt_suggestions,
            workspace,
            persistence,
            runtime,
            catalog,
            session_cwds,
            terminals,
            background_jobs,
            workspace_events,
            session_events,
            control_events,
            workspace_mutations: Mutex::new(()),
            directory_picker,
            documents_directory: options.documents_directory,
            documents_lookup_timeout: options.documents_lookup_timeout,
            workspace_file_max_entries: options.workspace_file_max_entries,
            projections,
            workspace_changes,
            workspace_changes_observers: SyncMutex::new(HashMap::new()),
            permissions: SyncMutex::new(None),
            projection_tokens: SyncMutex::new(HashMap::new()),
            projection_session_ids,
            session_create_lock: AsyncMutex::new(()),
            trash,
            trash_retention_days: options.trash_retention_days,
            attachment_root: options
                .attachment_home
                .clone()
                .unwrap_or_else(|| state_root.to_path_buf())
                .join("attachments")
                .join("v1"),
            attachment_sweep_grace: options.attachment_sweep_grace,
            spill: SyncMutex::new(None),
            command_serving: SyncMutex::new(None),
            skills: browser_skills,
            command_runtime: options
                .command_runtime
                .or(profile_commands)
                .unwrap_or_default(),
            plugin_manager: SyncMutex::new(plugin_manager),
            agent_host,
            session_agents,
            state_invalidation_hub,
            state_broker: SyncMutex::new(None),
            agent_presets: live_presets,
            profile_llm,
            default_model,
            default_model_service,
            file_uploads: shared.uploads,
            attachments: shared.attachments,
            model_registry,
            session_event_objects: SyncMutex::new(HashMap::new()),
            reading: SessionStatusService::new(),
            feedback_mutations: AsyncMutex::new(()),
            account,
            settings,
            profile_settings,
            shortcuts,
            credentials,
            home,
            cwd,
            state_root: state_root.to_path_buf(),
            list_index: crate::session_list_index::SessionListIndex::new(state_root),
            summary_view_inputs: SyncMutex::new(serde_json::Map::new()),
            plugin_profile_dir: plugin_profile_dir.clone(),
            plugin_market: crate::plugin_market::WebPluginMarket::new(plugin_profile_dir.clone()),
            remote_connection: crate::remote_connection::RemoteConnectionState::default(),
            session_content_hooks,
            session_content_runtime,
            plugin_management: if booted_plugin_manager || !options.compose_plugin_manager {
                None
            } else {
                match crate::plugin_management::compose_plugin_management_in(
                    state_root,
                    &plugin_profile_dir,
                ) {
                    Ok(management) => Some(management),
                    Err(error) => {
                        tracing::warn!("plugin management composition failed: {error}");
                        None
                    }
                }
            },
            speech: Arc::new(crate::speech::SpeechHost::new(crate::speech::sensevoice_config(
                state_root,
                &plugin_profile_dir,
            )?)),
            host_event_bus,
            schedule,
            schedule_host,
            _schedule_storage_registration: schedule_storage_registration,
            _builtin_tool_registrations: builtin_tool_registrations,
            _legacy_runtime: legacy_runtime,
            _title_plane: title_plane,
        });
        backend.install_command_serving(Arc::new(SessionCommandServing::new(command_port)));
        let weak = Arc::downgrade(&backend);
        {
            // Purge expired trash at startup and once a day while the backend lives.
            let weak = weak.clone();
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(24 * 60 * 60));
                loop {
                    tick.tick().await;
                    let Some(backend) = weak.upgrade() else {
                        return;
                    };
                    backend.purge_expired_trash(now_ms()).await;
                }
            });
        }
        let session_weak = weak.clone();
        backend
            .runtime
            .sessions()
            .observe_lifecycle(move |session| {
                if let Some(backend) = session_weak.upgrade() {
                    backend.observe_live_session(session.clone());
                }
            });
        backend
            .agent_host
            .live_registry()
            .observe_lifecycle(move |agent, edge| {
                if let Some(backend) = weak.upgrade() {
                    match edge {
                        dsh_core_agent::AgentLifecycleEdge::Created => {
                            backend.observe_live_session(agent.session());
                            backend.emit_session_added(&agent.session());
                            if let Some(changes) = &backend.workspace_changes {
                                let session = agent.session();
                                let current_cwd = backend.projected_working_directory(
                                    agent.id().as_str(),
                                    &session.header(),
                                    session.events(),
                                );
                                let observer = crate::workspace_changes::observe_session(
                                    changes.clone(),
                                    agent,
                                    &session,
                                    current_cwd,
                                );
                                backend
                                    .workspace_changes_observers
                                    .lock()
                                    .expect("workspace observers poisoned")
                                    .insert(agent.id(), observer);
                            }
                        }
                        dsh_core_agent::AgentLifecycleEdge::Disposed => {
                            if let Some(changes) = &backend.workspace_changes {
                                if let Some(observer) = backend
                                    .workspace_changes_observers
                                    .lock()
                                    .expect("workspace observers poisoned")
                                    .remove(&agent.id())
                                {
                                    agent.session().unobserve(observer);
                                }
                                tokio::spawn(changes.dispose_session(agent.id().as_str()));
                            }
                        }
                    }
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

    pub(crate) fn plugin_manager(&self) -> Option<Arc<PluginManager>> {
        self.plugin_manager.lock().expect("poisoned").clone()
    }

    /// The manager that answers `pluginManager` calls and owns the package
    /// files their details come from.
    pub(crate) fn plugin_detail_manager(&self) -> Option<Arc<PluginManager>> {
        match &self.plugin_management {
            Some(management) => Some(management.shared_manager()),
            None => self.plugin_manager(),
        }
    }

    fn inventory_picker(&self) -> crate::plugin_inventory::DirectoryPickerInventoryKind {
        match &self.directory_picker {
            ComposedDirectoryPicker::Native(_) => {
                crate::plugin_inventory::DirectoryPickerInventoryKind::Native
            }
            ComposedDirectoryPicker::Browse(_) => {
                crate::plugin_inventory::DirectoryPickerInventoryKind::Browse
            }
        }
    }

    fn inventory_profile_dir(&self) -> std::path::PathBuf {
        self.plugin_profile_dir.clone()
    }

    /// Oracle `pluginInventory/list`: project the same composed catalog the
    /// manager read surface uses. Composition data is embedded, while profile
    /// patch enablement is reread at this request boundary.
    async fn plugin_inventory_list(&self) -> Result<Value, RemoteFailure> {
        crate::plugin_inventory::inventory_snapshot(
            &self.inventory_profile_dir(),
            self.inventory_picker(),
        )
        .map_err(internal)
    }

    /// Forward committed settings and credential revisions through the Host's
    /// Remote event owner. Both projections keep no subscriber task or cache:
    /// settings publishes at its commit point, while credential writes forward
    /// the store events observed by their serialized write generation.
    pub fn install_settings_event_broker(&self, broker: RemoteEventBroker) {
        self.settings.set_event_broker(broker.clone());
        self.credentials.set_event_broker(broker.clone());
        *self.state_broker.lock().expect("poisoned") = Some(broker);
    }

    /// The gateway broker carrying pending Remote input, when the host has
    /// installed it. Before installation there is no pending input to report.
    pub fn state_event_broker(&self) -> Option<RemoteEventBroker> {
        self.state_broker.lock().expect("poisoned").clone()
    }

    /// The invalidation hub feeding passive-state waits.
    pub fn state_invalidation_hub(&self) -> &crate::session_state::SessionStateInvalidationHub {
        &self.state_invalidation_hub
    }

    /// The live-agent host, exposed crate-internally for passive state reads.
    pub(crate) fn live_agent_host(&self) -> &LiveAgentHost {
        &self.agent_host
    }

    /// Install the production host event bus carrying this application's
    /// forwarded-event allowlist. Backend producers raise host events here;
    /// the registered api-remotes source forwards them onto `$events`.
    pub fn install_host_event_bus(&self, bus: Arc<WebHostEventBus>) {
        self.schedule_host.install_event_bus(bus.clone());
        *self.host_event_bus.lock().expect("poisoned") = Some(bus);
    }

    fn schedule_endpoints(&self) -> crate::schedule::ScheduleEndpoints {
        crate::schedule::ScheduleEndpoints::new(self.schedule.clone())
    }

    /// Deployment home directory advertised in the `$events` ready frame.
    pub fn home(&self) -> &str {
        &self.home
    }

    /// Raise one ordinary host event on the installed bus, exactly as a Cordis
    /// `ctx.emit` reaches the api-remotes forwarding listener. Absent a bus —
    /// non-production compositions — the emit is a no-op just as an
    /// unlistened Cordis event is.
    pub fn emit_host_event(&self, event: &'static str, args: Vec<Value>) -> Result<(), String> {
        let bus = self.host_event_bus.lock().expect("poisoned").clone();
        let Some(bus) = bus else {
            return Ok(());
        };
        bus.emit(event, args).map_err(|error| error.message)
    }

    fn command_serving(&self) -> Option<Arc<SessionCommandServing>> {
        self.command_serving.lock().expect("poisoned").clone()
    }

    /// Publish the bound Web GUI URL into future runtime-context assemblies.
    pub fn publish_web_surface_url(&self, url: String) {
        self.session_content_hooks.publish_web_url(url);
    }

    /// The backend-owned slash-command registry. Mirrors the oracle
    /// `commands` service: one runtime every command plugin registers into.
    pub fn command_runtime(&self) -> Arc<CommandRuntime> {
        self.command_runtime.clone()
    }

    pub fn install_session_permissions(
        self: &Arc<Self>,
        service: Arc<dsh_interaction_permission_presets::units::u006b::PermissionPresetService>,
        approval: Arc<dsh_interaction_user_approval::units::u009c::ApprovalService>,
    ) -> Result<(), String> {
        let mut slot = self.permissions.lock().expect("permission plane poisoned");
        if slot.is_some() {
            return Err("session permissions already installed".into());
        }
        // The `permissions` view derives from the preset table, sandbox mode and
        // approval default as well as its state.
        self.summary_view_inputs
            .lock()
            .expect("summary view inputs poisoned")
            .insert("permissions".into(), Value::String(service.derivation_inputs()));
        *slot = Some(crate::permission_plane::PermissionPlane::install(
            service,
            approval,
            &self.projections,
            &self.command_runtime,
            self.agent_host.live_registry(),
        )?);
        Ok(())
    }

    pub fn live_permission_session(
        &self,
        id: &CoreSessionId,
    ) -> Option<Arc<dyn dsh_interaction_permission_presets::units::u006b::PermissionSession>> {
        Some(Arc::new(
            crate::permission_plane::LivePermissionSession::new(
                self.runtime.materialized_session(id)?,
                self.projections.clone(),
            ),
        ))
    }

    fn command_preset_scope(&self, agent: &dsh_core_agent::Agent) -> Option<ScopeKey> {
        self.agent_presets
            .as_ref()?
            .generation_key_for_scope(agent.scope_key().id())
            .map(ScopeKey::preset)
    }

    async fn execute_slash_command(
        &self,
        agent_id: &str,
        line: &str,
        attachments: &[CommandSubmitAttachment],
        invocation: &GatewayInvocation,
    ) -> Result<Value, RemoteFailure> {
        self.agent_host
            .resolve_agent(agent_id)
            .await
            .map_err(|error| failure_with_details(&error.code, error.message, error.details))?;
        let agent = self
            .agent_host
            .live_registry()
            .get(&CoreSessionId::from(agent_id))
            .ok_or_else(|| failure("session/not-found", "command target is no longer live"))?;
        self.forward_live_session_events(agent_id);
        let preset = self.command_preset_scope(&agent);
        let (controller, signal) = AbortController::new();
        let cancellation = invocation.signal.clone();
        if cancellation.is_cancelled() {
            controller.abort(cancellation.reason());
        }
        let forward = async {
            cancellation.wait().await;
            controller.abort(cancellation.reason());
        };
        let execution = self.command_runtime.execute(
            Arc::new(LiveSlashCommandAgent { agent, preset }),
            line,
            attachments,
            &signal,
        );
        tokio::pin!(execution);
        let result = tokio::select! {
            result = &mut execution => result,
            _ = forward => execution.await,
        };
        encode(result.map_err(|error| {
            failure(
                if error.is_abort() {
                    "gateway/cancelled"
                } else {
                    "commands/execute-failed"
                },
                error.message,
            )
        })?)
    }

    /// Save a root Session's Agent teamwork selection.
    async fn set_team_enabled(&self, agent_id: &str, enabled: bool) -> Result<Value, RemoteFailure> {
        self.agent_host
            .resolve_agent(agent_id)
            .await
            .map_err(|error| failure_with_details(&error.code, error.message, error.details))?;
        let id = CoreSessionId::from(agent_id);
        let agent = self
            .agent_host
            .live_registry()
            .get(&id)
            .ok_or_else(|| failure("session/not-found", "team target is no longer live"))?;
        self.forward_live_session_events(agent_id);
        dsh_boot_app_boot::units::u093a::team::select_mode(&agent, &self.projections, enabled)
            .map_err(|(code, message)| failure(code, message))?;
        if let Some(session) = self.runtime.materialized_session(&id) {
            self.runtime
                .flush_session(&session)
                .await
                .map_err(|error| failure("agentTeams/set-enabled-failed", error.to_string()))?;
        }
        Ok(Value::Null)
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
        let token = self.projections.allocate_facade_token();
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

    /// Wire view of `workspace` without its trashed sessions.
    fn workspace_view(&self, workspace: &dsh_workspace_workspace::units::u036b::Workspace) -> WorkspaceView {
        untrashed_workspace_view(&self.trash, workspace)
    }

    fn baseline(&self) -> WorkspaceBaseline {
        workspace_baseline(&self.workspace, &self.trash)
    }

    fn emit_workspace(&self, frame: WorkspaceFollowFrame) {
        let _ = self.workspace_events.send(frame);
    }

    fn emit_workspace_upsert(&self, workspace: &dsh_workspace_workspace::units::u036b::Workspace) {
        self.emit_workspace(WorkspaceFollowFrame::Upsert {
            workspace: Box::new(self.workspace_view(workspace)),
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
        self.observe_live_session(session);
    }

    fn observe_live_session(&self, session: LiveSession) {
        let session_id = session.id().to_string();
        let object_id = session.object_id();
        let mut forwarded = self.session_event_objects.lock().expect("poisoned");
        if forwarded
            .get(&session_id)
            .is_some_and(|(id, _)| *id == object_id)
        {
            return;
        }
        let sender = self.session_events.clone();
        let key = session_id.to_owned();
        let bus = Arc::clone(&self.host_event_bus);
        let _observer = session.observe(Arc::new(move |event| {
            let _ = sender.send((key.clone(), wire_event(event)));
            let (name, value) = match event.kind.as_str() {
                "turn/start" => ("api-session/status", json!(true)),
                "turn/end" => ("api-session/status", json!(false)),
                "user/message"
                    if event.data.pointer("/source/kind").and_then(Value::as_str)
                        == Some("user") =>
                {
                    ("api-session/activity", json!(event.time))
                }
                _ => return,
            };
            let bus = bus.lock().expect("poisoned").clone();
            if let Some(bus) = bus
                && let Err(error) = bus.emit(name, vec![json!(key), value])
            {
                tracing::warn!("{name} listener failed: {}", error.message);
            }
        }));
        let reading = CoreSessionStatusConnector::attach(self.reading.clone(), session);
        forwarded.insert(session_id, (object_id, reading));
    }

    async fn mark_session_reading(
        &self,
        session_id: String,
        action: SessionReadAction,
    ) -> Result<Value, RemoteFailure> {
        let id = CoreSessionId::from(session_id.as_str());
        let exists = self.runtime.materialized_session(&id).is_some()
            || self
                .runtime
                .backend()
                .stat(&id)
                .await
                .map_err(|error| {
                    session_status_failure(SessionStatusError::Unavailable(error.to_string()))
                })?
                .is_some();
        self.reading
            .mark(session_id, action, |_| exists)
            .map_err(session_status_failure)?;
        Ok(Value::Null)
    }

    fn session_reading_stream(
        &self,
    ) -> Result<BoxStream<'static, Result<Option<Value>, RemoteFailure>>, RemoteFailure> {
        struct CloseFollower(SessionReadFollower);
        impl Drop for CloseFollower {
            fn drop(&mut self) {
                self.0.close();
            }
        }
        impl CloseFollower {
            async fn read(&self) -> Result<Option<SessionReadFrame>, String> {
                self.0.read().await
            }
        }
        let follow = self
            .reading
            .follow(|_| true)
            .map_err(session_status_failure)?;
        let follower = CloseFollower(follow.follower);
        Ok(stream! {
            yield encode(SessionReadFrame::Baseline { items: follow.baseline }).map(Some);
            loop {
                match follower.read().await {
                    Ok(Some(frame)) => yield encode(frame).map(Some),
                    Ok(None) => break,
                    Err(error) => {
                        yield Err(session_status_failure(SessionStatusError::Unavailable(error)));
                        break;
                    }
                }
            }
        }
        .boxed())
    }

    fn remember_stored_header(&self, header: &CoreSessionHeader) {
        // The startup stored list comes from durable persistence. Newly created
        // handles are live for the rest of this host process, and the next boot
        // rediscovers their flushed headers through persistence.
        self.catalog.add_live(workspace_header(header));
    }

    /// Absolute path of one file a `deliverables/presented` event declared,
    /// verified as a regular file under the Session workspace.
    pub async fn presented_file_path(
        &self,
        session_id: &str,
        seq: i64,
        index: usize,
    ) -> Result<PathBuf, RemoteFailure> {
        let (header, events) = self.read_session(session_id).await?;
        let not_found = |message: &str| failure("session/not-found", message.to_owned());
        let event = events
            .iter()
            .find(|event| event.seq.get() as i64 == seq)
            .ok_or_else(|| not_found("event not found"))?;
        if event.kind != "deliverables/presented" {
            return Err(not_found("event is not a presented-file declaration"));
        }
        let declared = event
            .data
            .get("files")
            .and_then(Value::as_array)
            .and_then(|files| files.get(index))
            .and_then(|file| file.get("path"))
            .and_then(Value::as_str)
            .filter(|path| !path.trim().is_empty())
            .ok_or_else(|| not_found("presented file not found"))?
            .to_owned();
        let root = header
            .cwd
            .ok_or_else(|| not_found("session has no workspace"))?;
        let (path, _) = crate::workspace_files::WorkspaceFilesHost::locate_file(
            std::path::Path::new(&root),
            &declared,
        )?;
        Ok(path)
    }

    pub fn file_uploads(&self) -> Arc<dyn dsh_client_file_upload::units::u167a::FileUploadIntake> {
        self.file_uploads.clone()
    }

    pub fn remote_connection_state(&self) -> crate::remote_connection::RemoteConnectionState {
        self.remote_connection.clone()
    }

    async fn mutate_message_feedback(
        &self,
        mutation: FeedbackMutation,
    ) -> Result<Value, RemoteFailure> {
        let (session_id, message_id) = match &mutation {
            FeedbackMutation::Put(request) => (&request.session_id, &request.message_id),
            FeedbackMutation::Delete(request) => (&request.session_id, &request.message_id),
        };
        let _guard = self.feedback_mutations.lock().await;
        let id = CoreSessionId::from(session_id.as_str());
        let session = match self.runtime.materialized_session(&id) {
            Some(session) => session,
            None => self
                .runtime
                .resume_session(&id)
                .await
                .map_err(|error| failure("message-feedback/unavailable", error.to_string()))?,
        };
        let events = session.events();
        let feedback = events
            .iter()
            .filter_map(|event| {
                let session_id = event.data.get("sessionId")?.as_str()?.to_owned();
                match event.kind.as_str() {
                    "feedback/message-put" => Some(FeedbackLogEvent::Put {
                        session_id,
                        item: serde_json::from_value(event.data.get("item")?.clone()).ok()?,
                    }),
                    "feedback/message-delete" => Some(FeedbackLogEvent::Delete {
                        session_id,
                        message_id: event.data.get("messageId")?.as_str()?.to_owned(),
                    }),
                    _ => None,
                }
            })
            .collect::<Vec<_>>();
        let current = current_items(session_id, &feedback);
        let existing = current
            .iter()
            .find(|item| item.message_id == message_id.as_str());
        let (value, change) = match &mutation {
            FeedbackMutation::Put(request) => {
                let note = match resolve_note(request.note.as_deref(), 8192) {
                    Ok(note) => note,
                    Err(error) => return Ok(json!({"ok": false, "error": error})),
                };
                let target_exists = events.iter().any(|event| {
                    event.kind == "assistant/message"
                        && event.data.pointer("/message/id").and_then(Value::as_str)
                            == Some(message_id.as_str())
                });
                match plan_put(
                    session_id,
                    target_exists,
                    existing,
                    message_id,
                    request.rating,
                    note,
                    request.category,
                    request.if_version.as_deref(),
                    now_ms(),
                ) {
                    PutOutcome::Failure(error) => return Ok(json!({"ok": false, "error": error})),
                    PutOutcome::Unchanged(item) => (json!(item), None),
                    PutOutcome::Changed { item, event } => (json!(item), Some(event)),
                }
            }
            FeedbackMutation::Delete(request) => {
                match plan_delete(session_id, existing, message_id, &request.if_version) {
                    DeleteOutcome::Failure(error) => {
                        return Ok(json!({"ok": false, "error": error}));
                    }
                    DeleteOutcome::AbsentNoop => (json!({"absent": true}), None),
                    DeleteOutcome::Deleted(event) => (json!({"absent": true}), Some(event)),
                }
            }
        };
        if let Some(change) = change {
            let (kind, data) = match change {
                FeedbackLogEvent::Put { session_id, item } => (
                    "feedback/message-put",
                    json!({"sessionId": session_id, "item": item}),
                ),
                FeedbackLogEvent::Delete {
                    session_id,
                    message_id,
                } => (
                    "feedback/message-delete",
                    json!({"sessionId": session_id, "messageId": message_id}),
                ),
                FeedbackLogEvent::Other(_) => unreachable!(),
            };
            self.observe_live_session(session.clone());
            session
                .append(SessionEventInput {
                    kind: kind.into(),
                    data,
                    surface_op: None,
                    source_event_seqs: None,
                    ignorable: None,
                    time: None,
                })
                .map_err(|error| failure("message-feedback/unavailable", error.to_string()))?;
        }
        let flushed = self
            .runtime
            .flush_session(&session)
            .await
            .map_err(|error| failure("message-feedback/unavailable", error.to_string()))?;
        if !flushed {
            return Err(failure(
                "message-feedback/unavailable",
                "No session persistence writer",
            ));
        }
        Ok(json!({"ok": true, "value": value}))
    }

    pub(crate) async fn read_session(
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

    /// Stored header and events for the client-side Session-log export
    /// (`session.v2.jsonl` ZIP and Markdown copy).
    async fn session_export_log(&self, session_id: &str) -> Result<Value, RemoteFailure> {
        let (header, events) = self.read_session(session_id).await?;
        Ok(json!({ "header": header, "events": events }))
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
        if let Some(path) = self.workspace_scope_path(session_id) {
            return Ok(Some(WorkspaceFileScope {
                session_id: session_id.to_owned(),
                workspace_root: path?,
            }));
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
        self.agent_host
            .resolve_agent(session_id)
            .await
            .map_err(|error| failure("session/unavailable", error.to_string()))?;
        let session = self
            .runtime
            .materialized_session(&id)
            .ok_or_else(|| internal("activated agent has no materialized session"))?;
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
        // Observers registered by forward_live_session_events publish the same
        // committed envelopes. Do not echo the caller's provisional inputs here:
        // that both duplicates every live append and can expose a stale seq when
        // another writer wins the intervening append lock.
        Ok(committed)
    }

    /// Oracle `session.events`/`session.page`: one passive, exact-cut,
    /// message-aligned history page. The inclusive cursor is the supplied
    /// `throughSeq` or the observed log end selected atomically by this read.
    async fn session_events(&self, request: SessionPageRequest) -> Result<Value, RemoteFailure> {
        validate_history_page_request(&request)?;
        let session_id = match &request.address {
            SessionAddress::Session { session_id } => session_id.as_str().to_owned(),
            SessionAddress::Subagent {
                child_session_id, ..
            } => child_session_id.as_str().to_owned(),
        };
        let (header, events) = self.read_session(&session_id).await.map_err(|error| {
            if error.code == "session/not-found" {
                session_page_not_found(&request.address)
            } else {
                error
            }
        })?;
        if header.cwd.is_none() {
            return Err(session_page_not_found(&request.address));
        }
        let inherited_event_count = find_inherited_event_count(&events).get() as usize;
        let projections = if matches!(request.address, SessionAddress::Subagent { .. }) {
            Some(
                self.projection_baseline_for_session(
                    &session_id,
                    &header,
                    Arc::new(events.clone()),
                )
                .values,
            )
        } else {
            None
        };
        validate_history_address(
            &request.address,
            &header,
            inherited_event_count,
            projections.as_ref(),
        )?;
        encode(history_page(&request, &events)?)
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
        let (header, events) = match self.read_session(&session_id).await {
            Ok(session) => session,
            Err(error) if error.code == "session/not-found" => {
                return encode(None::<SessionProjectionsValue>);
            }
            Err(error) => return Err(error),
        };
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
    /// The file a Session's workspace path names.
    pub async fn workspace_document_path(
        &self,
        session_id: &str,
        path: &str,
    ) -> Result<PathBuf, RemoteFailure> {
        let scope = WorkspaceFileScopeWire {
            session_id: session_id.to_owned(),
            workspace_root: None,
        };
        let root = self.workspace_file_root(&scope).await?;
        crate::workspace_files::WorkspaceFilesHost::locate_file(&root, path).map(|(path, _)| path)
    }

    /// Folder of a `workspace:<workspaceId>` scope, which a new session uses for
    /// files and terminals until it exists. `None` for a session id.
    fn workspace_scope_path(&self, scope: &str) -> Option<Result<String, RemoteFailure>> {
        let id = scope.strip_prefix("workspace:")?;
        let workspace = self
            .workspace
            .list()
            .iter()
            .map(workspace_view)
            .find(|workspace| workspace.workspace_id.as_str() == id);
        Some(workspace.map(|workspace| workspace.path).ok_or_else(|| {
            failure(
                "workspace/not-found",
                format!("no registered workspace \"{id}\""),
            )
        }))
    }

    async fn workspace_file_root(
        &self,
        scope: &WorkspaceFileScopeWire,
    ) -> Result<PathBuf, RemoteFailure> {
        let session = scope.session_id.as_str();
        if let Some(path) = self.workspace_scope_path(session) {
            return path.map(PathBuf::from);
        }
        let (header, events) = self.read_session(session).await.map_err(|_| {
            failure(
                "workspace-file/not-found",
                format!("no live or stored Session \"{session}\" for workspaceFileScope"),
            )
        })?;
        Ok(PathBuf::from(
            self.projected_working_directory(session, &header, events),
        ))
    }

    fn projected_working_directory(
        &self,
        session: &str,
        header: &CoreSessionHeader,
        events: Vec<EventEnvelope>,
    ) -> String {
        let facade = self.projection_facade(session, header, Arc::new(events));
        self.projections
            .registry()
            .state_of("workingDirectory", &facade)
            .as_ref()
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| header.cwd.clone())
            .unwrap_or_else(|| self.cwd.clone())
    }

    async fn list_skills(&self, session: &str) -> Result<Value, RemoteFailure> {
        let (header, events) = self.read_session(session).await?;
        let cwd = self.projected_working_directory(session, &header, events);
        let catalog = self.skills.list(cwd).await.map_err(|error| {
            failure("session/internal", format!("skill listing failed: {error}"))
        })?;
        encode(catalog)
    }

    /// Project the Session's committed working directory into the terminal
    /// runtime's synchronous handoff map immediately before environment or
    /// spawn resolution. Null projection state means the deployment fallback,
    /// exactly as `workingDirectory.get` applies `defaultDirectory`.
    async fn refresh_terminal_working_directory(&self, session: &str) -> Result<(), RemoteFailure> {
        if let Some(path) = self.workspace_scope_path(session) {
            self.session_cwds
                .lock()
                .expect("terminal session cwd map poisoned")
                .insert(session.to_owned(), path?);
            return Ok(());
        }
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
                workspace: self.workspace_view(workspace),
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
        let view = self.workspace_view(&workspace);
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
            workspace: self.workspace_view(&workspace),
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
            workspace: self.workspace_view(&workspace),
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
        workspace_follow_stream(&self.workspace, &self.trash, &self.workspace_events)
    }

    /// Announce a live Session's list row as `api-session/added`.
    fn emit_session_added(&self, session: &LiveSession) {
        let id = session.id();
        let header = session.header();
        let events = session.events();
        let summary = SessionSummary {
            agent_available: true,
            format_status: Some(
                dsh_api_session_controller::units::u003::wire::SessionFormatStatus::Current,
            ),
            session_id: id.as_str().into(),
            updated_at: list_updated_at(header.created_at as i64, &events),
            running: CommandAgentResolver::live_agent(&self.agent_host, id.as_str())
                .is_some_and(|agent| agent.status() == "running"),
            blank: !events.iter().any(|event| event.kind == "turn/start"),
            parent_session_id: header.parent_session.as_ref().map(|id| id.as_str().into()),
            origin: header.origin.map(|_| {
                dsh_api_session_controller::units::u003::wire::SessionOrigin::Subagent
            }),
            cwd: header.cwd.clone(),
            projections: self.projection_hints_for_session(id.as_str(), &header, Arc::new(events)),
        };
        match serde_json::to_value(summary) {
            Ok(summary) => {
                if let Err(error) = self.emit_host_event("api-session/added", vec![summary]) {
                    tracing::warn!("api-session/added listener failed: {error}");
                }
            }
            Err(error) => tracing::warn!("session summary: {error}"),
        }
    }

    async fn session_list(&self) -> Result<Value, RemoteFailure> {
        encode(SessionListValue {
            items: self.summary_rows(false).await?,
        })
    }

    /// Ids hidden from lists: trashed sessions and their subagents.
    fn trash_hidden(&self, headers: &[&CoreSessionHeader]) -> HashSet<String> {
        trash_hidden(&self.trash, headers)
    }

    /// The summary keys and the non-state inputs their views read, which key
    /// every verified list-index row.
    fn list_key_inputs(&self) -> (Vec<String>, Value) {
        let mut summary_keys = self
            .projections
            .registry()
            .summary_keys()
            .into_iter()
            .collect::<Vec<_>>();
        summary_keys.sort();
        let view_inputs = Value::Object(
            self.summary_view_inputs
                .lock()
                .expect("summary view inputs poisoned")
                .clone(),
        );
        (summary_keys, view_inputs)
    }

    /// Record this backend's summary keys and view inputs for the booted
    /// composition with `fingerprint`, which an [`EarlySurface`] keys rows on
    /// at the next launch of the same composition. A different record under
    /// the same fingerprint means the fingerprint misses an input; it is
    /// replaced and reported.
    pub fn record_list_profile(&self, fingerprint: &str) {
        let (summary_keys, view_inputs) = self.list_key_inputs();
        if !self
            .list_index
            .record_profile(fingerprint, &summary_keys, &view_inputs)
        {
            tracing::error!(
                "session list index: composition {fingerprint} produced different summary keys or view inputs than recorded; replaced the record"
            );
        }
    }

    /// Flush every live writer, then store the list row of every listed
    /// Session as decoded from its stored log, so the next launch's
    /// [`EarlySurface`] finds rows for Sessions changed during this one. Rows
    /// of Sessions appended to after the pass miss and are decoded then.
    pub async fn refresh_list_index(&self) {
        if let Err(error) = self.runtime.flush_all().await {
            tracing::warn!("session list index: flush before refresh failed: {error}");
            return;
        }
        let (summary_keys, view_inputs) = self.list_key_inputs();
        let stores = ListStores {
            persistence: &self.persistence,
            trash: &self.trash,
            index: &self.list_index,
            sessions_root: self.state_root.join("sessions"),
        };
        if let Err(error) =
            list_rows(&stores, &summary_keys, &view_inputs, &StoredRows(self), false).await
        {
            tracing::warn!("session list index: refresh failed: {error:?}");
        }
    }

    /// Summary rows, newest first: the listed sessions, or only the trashed
    /// roots when `trashed_only`.
    async fn summary_rows(&self, trashed_only: bool) -> Result<Vec<SessionSummary>, RemoteFailure> {
        let (summary_keys, view_inputs) = self.list_key_inputs();
        let rows = list_rows(
            &ListStores {
                persistence: &self.persistence,
                trash: &self.trash,
                index: &self.list_index,
                sessions_root: self.state_root.join("sessions"),
            },
            &summary_keys,
            &view_inputs,
            self,
            trashed_only,
        )
        .await?;
        Ok(rows.expect("a backend decodes every row the index misses"))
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
        let hidden = self.trash_hidden(&snapshots.iter().map(|snapshot| &snapshot.header).collect::<Vec<_>>());
        let mut items = Vec::new();
        let mut has_more = false;
        for snapshot in snapshots {
            if snapshot.header.cwd.is_none() || hidden.contains(snapshot.header.id.as_str()) {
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
            !self.trash.contains(session_id)
                && !self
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
        let target_preset = if let Some(registry) = &self.agent_presets {
            let resolved = registry
                .resolve(request.agent_preset.as_deref())
                .await
                .map_err(|error| failure("session/create-failed", error.to_string()))?;
            if let Some(error) = resolved.broken {
                return Err(failure(
                    "session/create-failed",
                    format!("Agent preset {} is unavailable: {error}", resolved.id),
                ));
            }
            Some(resolved.id)
        } else {
            request.agent_preset.clone()
        };
        let response_agent_preset = target_preset.clone().or(current_agent_preset.clone());
        if reused {
            if let Some(target) = target_preset.as_deref()
                && current_agent_preset.as_deref() != Some(target)
            {
                let (_, events) = self.read_session(id.as_str()).await?;
                let item = event(
                    "agent-preset/selected",
                    events.len() as u64,
                    json!({"agentPreset": target}),
                )?;
                self.append_events(id.as_str(), vec![item]).await?;
            }
        }
        if !reused {
            let mut header = CoreSessionHeader::new(id.clone(), now_ms() as u64);
            header.cwd = Some(cwd);
            header.agent_preset = target_preset;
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
                .create_session_with_seed(header.clone(), Vec::new(), None, None)
                .await
                .map_err(|error| failure("session/create-failed", error.to_string()))?;
            self.agent_host
                .resolve_agent(id.as_str())
                .await
                .map_err(|error| failure("session/create-failed", error.to_string()))?;
            self.runtime
                .flush_session(&session)
                .await
                .map_err(|error| failure("session/create-failed", error.to_string()))?;
            self.forward_live_session_events(id.as_str());
            self.remember_stored_header(&header);
        }

        // The oracle's create ends with the Agent live in memory — both the
        // minted and the reused-blank paths — so a state read right after
        // create observes active: true. Resolve through the same controller
        // resolveAgent uses; it is a no-op when the Session is already live.
        self.session_agents
            .resolve_agent(id.as_str())
            .await
            .map_err(|error| {
                let details = error.details.as_object().cloned().unwrap_or_default();
                RemoteFailure::with_details(error.code, error.message, details)
            })?;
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
        if let Some(session) = self.runtime.materialized_session(&id) {
            self.emit_session_added(&session);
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

    /// The session `root` and its subagents, parents before children. A fork
    /// also names its parent, but it is a conversation of its own.
    async fn session_tree(&self, root: &str) -> Result<Vec<CoreSessionId>, RemoteFailure> {
        let root = CoreSessionId::from(root);
        let headers = self
            .persistence
            .list()
            .await
            .map_err(|error| failure("session/list-failed", error.to_string()))?
            .into_iter()
            .map(|snapshot| snapshot.header)
            .collect::<Vec<_>>();
        if !headers.iter().any(|header| header.id == root) {
            return Err(failure_with_details(
                "session/not-found",
                format!("session \"{root}\" not found"),
                json!({ "sessionId": root.as_str() }),
            ));
        }
        let mut doomed = vec![root];
        let mut next = 0;
        while let Some(parent) = doomed.get(next).cloned() {
            next += 1;
            doomed.extend(
                headers
                    .iter()
                    .filter(|header| {
                        header.origin.is_some() && header.parent_session.as_ref() == Some(&parent)
                    })
                    .map(|header| header.id.clone()),
            );
        }
        Ok(doomed)
    }

    /// Stop the running work of `ids` the way archiving does: cancel the
    /// agent, close the log, dispose the live agent and kill background jobs.
    /// Parents stop first so none of them reacts to a child ending.
    async fn stop_session_work(&self, ids: &[CoreSessionId]) {
        const STOP_GRACE: Duration = Duration::from_secs(5);
        let agents = self.agent_host.live_registry();
        for id in ids {
            if let Some(agent) = agents.get(id) {
                let _ = agent.cancel(dsh_core_agent::CancelCause::User, false);
                if tokio::time::timeout(STOP_GRACE, agent.when_idle())
                    .await
                    .is_err()
                {
                    tracing::warn!("session \"{id}\" did not stop before leaving the sidebar");
                }
            }
            // Disposal closes the log in the background; closing it first means
            // the write lock is free when the directory is removed.
            if let Err(error) = self.runtime.close_session(id).await {
                tracing::warn!("closing session \"{id}\" failed: {error}");
            }
            agents.dispose(id);
            if let Err(error) = self.schedule.stop_session_tasks(id.as_str()).await {
                tracing::warn!("stopping follow-ups of session \"{id}\" failed: {error}");
            }
            if let Some(jobs) = &self.background_jobs {
                use dsh_api_job_controller::units::u008a::JobRegistryFacade as _;
                for job in jobs.list(id.as_str()) {
                    // A finished job answers `AlreadyFinished`.
                    let _ = jobs.kill(id.as_str(), job.id.as_str());
                }
            }
        }
    }

    /// Tell open clients that the workspaces listing `ids` changed.
    fn emit_workspaces_containing(&self, ids: &[String]) {
        for workspace in self.workspace.list() {
            if workspace
                .session_ids()
                .iter()
                .any(|member| ids.iter().any(|id| id == member.as_str()))
            {
                self.emit_workspace_upsert(&workspace);
            }
        }
        self.emit_archive_pin();
    }

    /// Refuse a write to `session_id` while it, or the session it is a
    /// subagent of, is in the trash. A client that still shows a trashed
    /// session would otherwise restart its agent and write to a log that
    /// `session/purge` is about to remove.
    async fn refuse_trashed(&self, session_id: &str) -> Result<(), RemoteFailure> {
        if self.trash.ids().is_empty() {
            return Ok(());
        }
        let parents = self
            .persistence
            .list()
            .await
            .map_err(|error| failure("session/list-failed", error.to_string()))?
            .into_iter()
            .filter(|snapshot| snapshot.header.origin.is_some())
            .filter_map(|snapshot| {
                let parent = snapshot.header.parent_session?;
                Some((snapshot.header.id.as_str().to_owned(), parent.as_str().to_owned()))
            })
            .collect::<HashMap<_, _>>();
        let mut current = session_id.to_owned();
        for _ in 0..=parents.len() {
            if self.trash.contains(&current) {
                return Err(failure_with_details(
                    "session/trashed",
                    format!("session \"{session_id}\" is in the trash; restore it first"),
                    json!({ "sessionId": session_id, "trashedSessionId": current }),
                ));
            }
            match parents.get(&current) {
                Some(parent) => current = parent.clone(),
                None => break,
            }
        }
        Ok(())
    }

    /// `session/delete`: move one session to the trash. Its running work stops
    /// as for archiving; its log, workspace membership and order stay, so
    /// `session/restore` brings it back unchanged until `session/purge` or the
    /// retention period removes it. The oracle has no counterpart.
    async fn session_delete(&self, request: SessionDeleteRequest) -> Result<Value, RemoteFailure> {
        let _create_guard = self.session_create_lock.lock().await;
        let _mutation = self.workspace_mutations.lock().await;
        let tree = self.session_tree(&request.session_id).await?;
        self.stop_session_work(&tree).await;
        self.trash
            .insert(&[request.session_id.clone()], now_ms())
            .map_err(|error| failure("session/trash-failed", error))?;
        self.emit_workspaces_containing(&[request.session_id.clone()]);
        if let Err(error) = self.emit_host_event("api-session/removed", vec![json!(request.session_id)])
        {
            tracing::warn!("api-session/removed listener failed: {error}");
        }
        encode(json!({ "trashedSessionIds": [request.session_id] }))
    }

    /// `session/deleteMany`: [`Self::session_delete`] for each id in order.
    /// One failure does not stop the rest. `deleted` lists the trashed
    /// requested ids and `failed` each refused id with its code and message.
    async fn session_delete_many(
        &self,
        request: SessionDeleteManyRequest,
    ) -> Result<Value, RemoteFailure> {
        let (deleted, failed) = self
            .each_session(request.session_ids, |id| {
                self.session_delete(SessionDeleteRequest { session_id: id })
            })
            .await;
        encode(json!({ "deleted": deleted, "trashedSessionIds": deleted, "failed": failed }))
    }

    /// Run `action` for each id, collecting the ids that succeeded and a
    /// `{sessionId, code, message}` row for each that failed.
    async fn each_session<F, Fut>(&self, ids: Vec<String>, action: F) -> (Vec<String>, Vec<Value>)
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = Result<Value, RemoteFailure>>,
    {
        let mut done = Vec::new();
        let mut failed = Vec::new();
        for session_id in ids {
            match action(session_id.clone()).await {
                Ok(_) => done.push(session_id),
                Err(error) => failed.push(json!({
                    "sessionId": session_id,
                    "code": error.code,
                    "message": error.message,
                })),
            }
        }
        (done, failed)
    }

    /// `session/restore`: take one session out of the trash. Workspace
    /// membership, order, pin and archive state were never touched.
    async fn session_restore(&self, request: SessionDeleteRequest) -> Result<Value, RemoteFailure> {
        let _mutation = self.workspace_mutations.lock().await;
        let removed = self
            .trash
            .remove(&[request.session_id.clone()])
            .map_err(|error| failure("session/restore-failed", error))?;
        if removed.is_empty() {
            return Err(failure_with_details(
                "session/not-trashed",
                format!("session \"{}\" is not in the trash", request.session_id),
                json!({ "sessionId": request.session_id }),
            ));
        }
        self.emit_workspaces_containing(&removed);
        if let Ok(rows) = self.summary_rows(false).await {
            for row in rows.into_iter().filter(|row| row.session_id.as_str() == request.session_id) {
                match serde_json::to_value(row) {
                    Ok(summary) => {
                        if let Err(error) = self.emit_host_event("api-session/added", vec![summary]) {
                            tracing::warn!("api-session/added listener failed: {error}");
                        }
                    }
                    Err(error) => tracing::warn!("session summary: {error}"),
                }
            }
        }
        encode(json!({ "restoredSessionIds": [request.session_id] }))
    }

    /// `session/restoreMany`: [`Self::session_restore`] for each id in order.
    async fn session_restore_many(
        &self,
        request: SessionDeleteManyRequest,
    ) -> Result<Value, RemoteFailure> {
        let (restored, failed) = self
            .each_session(request.session_ids, |id| {
                self.session_restore(SessionDeleteRequest { session_id: id })
            })
            .await;
        encode(json!({ "restored": restored, "failed": failed }))
    }

    /// `session/purge`: permanently remove one trashed session, its subagents'
    /// logs, its workspace entries and the per-session data other stores keep.
    ///
    /// Logs go before workspace entries: startup drops an entry without a log,
    /// so an interrupted purge never leaves a session that cannot open.
    /// Children go before their parent, so a failure keeps the parent purgeable.
    async fn session_purge(&self, request: SessionDeleteRequest) -> Result<Value, RemoteFailure> {
        let outcome = self.purge_one(&request.session_id).await;
        self.sweep_attachments().await;
        outcome
    }

    /// Purge one session without the attachment sweep, which batch callers
    /// run once at the end.
    async fn purge_one(&self, session_id: &str) -> Result<Value, RemoteFailure> {
        let _create_guard = self.session_create_lock.lock().await;
        let _mutation = self.workspace_mutations.lock().await;
        self.purge_locked(session_id).await
    }

    /// Delete attachment objects that no session log references, trashed
    /// sessions included. Does nothing when any log cannot be read, because the
    /// referenced set would be incomplete. Objects younger than the grace
    /// period stay.
    pub async fn sweep_attachments(&self) {
        let snapshots = match self.persistence.list().await {
            Ok(snapshots) => snapshots,
            Err(error) => {
                tracing::warn!("attachment cleanup skipped, listing sessions failed: {error}");
                return;
            }
        };
        let mut referenced = HashSet::new();
        for snapshot in snapshots {
            let id = snapshot.header.id.as_str();
            match self.read_session(id).await {
                Ok((_header, events)) => match serde_json::to_string(&events) {
                    Ok(text) => dsh_attachment_attachment_local::units::u009b::sweep::collect_referenced(
                        &text,
                        &mut referenced,
                    ),
                    Err(error) => {
                        tracing::warn!("attachment cleanup skipped, encoding session \"{id}\" failed: {error}");
                        return;
                    }
                },
                Err(error) => {
                    tracing::warn!("attachment cleanup skipped, reading session \"{id}\" failed: {}", error.message);
                    return;
                }
            }
        }
        let root = self.attachment_root.clone();
        let grace = self.settings.attachment_sweep_grace(self.attachment_sweep_grace);
        let swept = tokio::task::spawn_blocking(move || {
            dsh_attachment_attachment_local::units::u009b::sweep::sweep_unreferenced(
                &root,
                &referenced,
                grace,
                std::time::SystemTime::now(),
            )
        })
        .await;
        match swept {
            Ok(Ok(report)) if report.removed > 0 => {
                tracing::info!("attachment cleanup removed {} objects", report.removed);
            }
            Ok(Ok(_)) => {}
            Ok(Err(error)) => tracing::warn!("attachment cleanup failed: {error}"),
            Err(error) => tracing::warn!("attachment cleanup task failed: {error}"),
        }
    }

    /// [`Self::session_purge`] with both session locks held by the caller.
    ///
    /// Safe against work that is still running when the purge starts:
    /// - the subagent tree is read again after each round of stopping and
    ///   deleting, so a child created while its parent was stopping is purged
    ///   too instead of being left as an orphan log;
    /// - a log whose write handle is still closing (`AlreadyOwned`) is retried
    ///   with backoff before the purge fails;
    /// - a log that reappears after deletion, from a write that landed late,
    ///   is deleted again;
    /// - the trash entry is removed only after every other store is cleaned,
    ///   so an interrupted purge is resumed by the next purge of the same id.
    async fn purge_locked(&self, session_id: &str) -> Result<Value, RemoteFailure> {
        const MAX_ROUNDS: usize = 8;
        if !self.trash.contains(session_id) {
            return Err(failure_with_details(
                "session/not-trashed",
                format!("session \"{session_id}\" is not in the trash"),
                json!({ "sessionId": session_id }),
            ));
        }
        let mut deleted: Vec<WorkspaceSessionId> = Vec::new();
        let mut root_log_missing = false;
        let mut outcome = Ok(());
        for round in 0.. {
            let doomed = match self.session_tree(session_id).await {
                Ok(doomed) => doomed,
                // The root log is gone: deleted earlier, here or by an
                // interrupted purge. Its children were deleted before it.
                Err(error) if error.code == "session/not-found" => {
                    root_log_missing = true;
                    break;
                }
                Err(error) => {
                    outcome = Err(error);
                    break;
                }
            };
            if round >= MAX_ROUNDS {
                outcome = Err(failure_with_details(
                    "session/purge-unstable",
                    format!("session \"{session_id}\" kept gaining subagents while it was purged"),
                    json!({ "sessionId": session_id }),
                ));
                break;
            }
            self.stop_session_work(&doomed).await;
            // The root goes only in a round whose fresh read found no
            // subagents, so a child created during this round is still seen.
            let targets = if doomed.len() == 1 { &doomed[..] } else { &doomed[1..] };
            for id in targets.iter().rev() {
                if let Err(error) = self.delete_log_settled(id).await {
                    outcome = Err(failure_with_details(
                        "session/delete-failed",
                        error,
                        json!({ "sessionId": id.as_str() }),
                    ));
                    break;
                }
                let workspace_id = WorkspaceSessionId::from(id.as_str());
                self.catalog.remove(&workspace_id);
                self.session_cwds
                    .lock()
                    .expect("terminal session cwd map poisoned")
                    .remove(id.as_str());
                self.session_event_objects
                    .lock()
                    .expect("poisoned")
                    .remove(id.as_str());
                if !deleted.contains(&workspace_id) {
                    deleted.push(workspace_id);
                }
            }
            if outcome.is_err() {
                break;
            }
        }
        if deleted.is_empty() && root_log_missing {
            deleted.push(WorkspaceSessionId::from(session_id));
        }
        let changed = self
            .workspace
            .forget_sessions(&deleted)
            .await
            .map_err(workspace_command_failure)?;
        let deleted_ids = deleted
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect::<Vec<_>>();
        self.purge_session_data(&deleted_ids).await;
        if outcome.is_ok() {
            if let Err(error) = self.trash.remove(&[session_id.to_owned()]) {
                tracing::warn!("removing purged session \"{session_id}\" from the trash failed: {error}");
            }
        }
        for workspace in &changed {
            self.emit_workspace_upsert(workspace);
        }
        self.emit_archive_pin();
        for id in &deleted_ids {
            if let Err(error) = self.emit_host_event("api-session/removed", vec![json!(id)]) {
                tracing::warn!("api-session/removed listener failed: {error}");
            }
        }
        outcome?;
        encode(json!({ "deletedSessionIds": deleted_ids }))
    }

    /// Delete one session log, waiting out a write handle that is still
    /// closing, and delete it again if a late write recreated it.
    async fn delete_log_settled(&self, id: &CoreSessionId) -> Result<(), String> {
        const ATTEMPTS: u32 = 6;
        let mut delay = Duration::from_millis(50);
        for attempt in 1..=ATTEMPTS {
            match self.persistence.delete_session(id).await {
                Ok(_) => {
                    // A write admitted before the stop can land after the
                    // directory is removed; settle once, then check.
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    match self.persistence.has_stored_jsonl(id).await {
                        Ok(false) => return Ok(()),
                        Ok(true) if attempt < ATTEMPTS => {}
                        Ok(true) => return Err(format!("session \"{id}\" was written again after deletion")),
                        Err(error) => return Err(error.to_string()),
                    }
                }
                Err(dsh_session_session_persistence::SessionPersistenceError::AlreadyOwned { .. })
                    if attempt < ATTEMPTS => {}
                Err(error) => return Err(error.to_string()),
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(Duration::from_secs(1));
        }
        Err(format!("session \"{id}\" is still being written"))
    }

    /// `session/purgeMany`: [`Self::session_purge`] for each id in order. An id
    /// already removed as an earlier session's subagent counts as deleted.
    /// `deleted` lists the requested ids that are gone, `deletedSessionIds`
    /// every removed session, subagents included, and `failed` each refused id.
    async fn session_purge_many(
        &self,
        request: SessionDeleteManyRequest,
    ) -> Result<Value, RemoteFailure> {
        let mut deleted = Vec::new();
        let mut removed: Vec<String> = Vec::new();
        let mut failed = Vec::new();
        for session_id in request.session_ids {
            if removed.contains(&session_id) {
                deleted.push(session_id);
                continue;
            }
            match self.purge_one(&session_id).await {
                Ok(value) => {
                    if let Some(ids) = value["deletedSessionIds"].as_array() {
                        removed.extend(ids.iter().filter_map(Value::as_str).map(str::to_owned));
                    }
                    deleted.push(session_id);
                }
                Err(error) => failed.push(json!({
                    "sessionId": session_id,
                    "code": error.code,
                    "message": error.message,
                })),
            }
        }
        self.sweep_attachments().await;
        encode(json!({
            "deleted": deleted,
            "deletedSessionIds": removed,
            "failed": failed,
        }))
    }

    /// Purge every trashed session trashed `trash_retention_days` or more
    /// before `now_ms`; returns the purged ids. Failures are logged and the
    /// session stays trashed for the next run.
    pub async fn purge_expired_trash(&self, now_ms: i64) -> Vec<String> {
        let mut purged = Vec::new();
        for id in self.trash.expired(now_ms, self.settings.trash_retention_days(self.trash_retention_days)) {
            match self.purge_one(&id).await {
                Ok(_) => purged.push(id),
                Err(error) => tracing::warn!("auto-purging trashed session \"{id}\" failed: {}", error.message),
            }
        }
        self.sweep_attachments().await;
        purged
    }

    /// Remove the data other stores keep for the purged `ids`.
    ///
    /// Plan, todo and goal state are folded from the session log, jobs are
    /// owned by the disposed live agent and the sidebar sets are updated by
    /// the caller, so this covers the stores that outlive the log: schedule
    /// rows, spilled tool output and live terminals. Failures are logged; the
    /// log is already gone and a leftover is swept by its own store's cleanup.
    async fn purge_session_data(&self, ids: &[String]) {
        let spill = self.spill.lock().expect("spill cell poisoned").clone();
        for id in ids {
            if let Err(error) = self.schedule.purge_session_tasks(id).await {
                tracing::warn!("removing the schedule rows of purged session \"{id}\" failed: {error}");
            }
            if let Some(spill) = &spill {
                if let Err(error) = spill.purge_session(id).await {
                    tracing::warn!("removing the spill files of purged session \"{id}\" failed: {error}");
                }
            }
            for terminal in self.terminals.list(id) {
                if let Err(error) = self.terminals.close(id, &terminal.id).await {
                    tracing::warn!("closing terminal of purged session \"{id}\" failed: {error}");
                }
            }
        }
    }

    /// `session/trashList`: trashed sessions, newest first, with the summary
    /// row the sidebar uses for titles, the owning workspace and the days kept.
    async fn session_trash_list(&self) -> Result<Value, RemoteFailure> {
        let rows = self.summary_rows(true).await?;
        let mut items = Vec::new();
        for entry in self.trash.list() {
            let Some(row) = rows
                .iter()
                .find(|row| row.session_id.as_str() == entry.session_id)
            else {
                continue;
            };
            let owner = self.workspace.list().into_iter().find(|workspace| {
                workspace
                    .session_ids()
                    .iter()
                    .any(|id| id.as_str() == entry.session_id)
            });
            items.push(json!({
                "sessionId": entry.session_id,
                "trashedAtMs": entry.trashed_at_ms,
                "workspaceId": owner.as_ref().map(|workspace| workspace.id.as_str().to_owned()),
                "workspaceTitle": owner.as_ref().map(|workspace| workspace.title()),
                "workspacePath": owner.as_ref().map(|workspace| workspace.path()),
                "summary": row,
            }));
        }
        encode(json!({
            "items": items,
            "retentionDays": self.settings.trash_retention_days(self.trash_retention_days),
            "nowMs": now_ms(),
        }))
    }

    /// `session/selectModel` through the oracle command plane. Validation,
    /// durable `model/selection` admission, and background default persistence
    /// all remain in the Session command controller; this adapter only carries
    /// the committed result or typed refusal across the wire.
    async fn session_select_model(
        &self,
        request: SessionSelectModelRequest,
    ) -> Result<Value, RemoteFailure> {
        self.refuse_trashed(request.session_id.as_str()).await?;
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
        self.forward_live_session_events(&session_id);
        encode(value)
    }

    async fn session_prompt(
        &self,
        request: SessionPromptRequest,
        invocation: Option<&dsh_api_gateway::units::u001::gateway::GatewayInvocation>,
    ) -> Result<Value, RemoteFailure> {
        self.refuse_trashed(request.session_id.as_str()).await?;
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
        let client_time_zone = match &request.client_time_zone {
            None => None,
            Some(value) => match canonical_client_time_zone(value) {
                Some(canonical) => Some(canonical),
                None => {
                    let mut details = serde_json::Map::new();
                    details.insert("value".into(), json!(value));
                    return Err(RemoteFailure::with_details(
                        "session/invalid-time-zone",
                        "clientTimeZone must be UTC or a valid IANA Area/Location name",
                        details,
                    ));
                }
            },
        };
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
        let mut source = json!({
            "kind": "user",
            "rpcId": request.request_id.as_str(),
        });
        if let (Some(object), Some(time_zone)) = (source.as_object_mut(), client_time_zone) {
            object.insert("clientTimeZone".into(), json!(time_zone));
        }
        let raw = json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "role": "user",
            "content": content,
            "source": source,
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

    /// `subagents/prompt`: a person's message to one child, delivered through
    /// its live tree. The root conversation is activated when it is not live.
    async fn subagent_prompt(
        &self,
        request: SubagentPromptRequest,
    ) -> Result<Value, RemoteFailure> {
        self.refuse_trashed(request.child_session_id.as_str()).await?;
        use dsh_api_session_controller::units::u002::commands::AttachmentFacade as _;
        use dsh_api_session_controller::units::u003::wire::{PromptContentPart, PromptMode};
        let child_id = request.child_session_id.as_str();
        let child_failure = |code: &str, message: String| {
            failure_with_details(code, message, json!({ "childSessionId": child_id }))
        };
        let mut content = Vec::with_capacity(request.content.len());
        for part in &request.content {
            if matches!(part, PromptContentPart::File { .. }) {
                return Err(failure_with_details(
                    "subagent/attachment-invalid",
                    "a message to a subagent takes images, not other files",
                    json!({ "reason": "FILE_NOT_STAGED" }),
                ));
            }
            content.push(encode(part)?);
        }
        if request.content.iter().all(|part| {
            matches!(part, PromptContentPart::Text { text } if text.trim().is_empty())
        }) {
            return Err(bad_request("a subagent prompt needs content"));
        }
        let mut source = json!({ "kind": "user", "rpcId": request.request_id.as_str() });
        if let Some(value) = &request.client_time_zone {
            let Some(zone) = canonical_client_time_zone(value) else {
                return Err(failure_with_details(
                    "subagent/invalid-time-zone",
                    "clientTimeZone must be UTC or a valid IANA Area/Location name",
                    json!({ "value": value }),
                ));
            };
            source["clientTimeZone"] = json!(zone);
        }
        let Some(service) = self.settings.subagents() else {
            return Err(child_failure(
                "subagent/delivery-unavailable",
                "this host runs no subagents".to_owned(),
            ));
        };
        let mut root = child_id.to_owned();
        loop {
            let (header, _) = self
                .read_session(&root)
                .await
                .map_err(|error| child_failure("subagent/unauthorized", error.message))?;
            match header.parent_session.filter(|_| header.origin.is_some()) {
                Some(parent) => root = parent.to_string(),
                None => break,
            }
        }
        if root == child_id {
            return Err(child_failure(
                "subagent/unauthorized",
                "the session is not a subagent".to_owned(),
            ));
        }
        self.agent_host
            .resolve_agent(&root)
            .await
            .map_err(|error| child_failure("subagent/delivery-unavailable", error.to_string()))?;
        self.forward_live_session_events(&root);
        let content = self
            .attachments
            .admit_prompt_content(content)
            .await
            .map_err(|error| {
                failure_with_details(
                    "subagent/attachment-invalid",
                    error.message,
                    json!({ "reason": error.code }),
                )
            })?;
        let message_id = service
            .prompt_child(
                child_id,
                Value::Array(content),
                source,
                request.delivery == PromptMode::Steer,
            )
            .await
            .map_err(|error| match error {
                SubagentPromptError::NotResumable => child_failure(
                    "subagent/not-resumable",
                    "the subagent cannot be continued".to_owned(),
                ),
                SubagentPromptError::Unauthorized => child_failure(
                    "subagent/unauthorized",
                    "the subagent does not belong to a live conversation".to_owned(),
                ),
                SubagentPromptError::Unavailable(reason) => {
                    child_failure("subagent/delivery-unavailable", reason)
                }
            })?;
        self.forward_live_session_events(child_id);
        encode(json!({ "messageId": message_id }))
    }

    /// `subagents/interruptByUser`: stop a child's current turn. A child that
    /// is absent or idle needs no work.
    fn subagent_interrupt(&self, child_id: &str) -> Result<Value, RemoteFailure> {
        if let Some(service) = self.settings.subagents() {
            service
                .interrupt_child(child_id)
                .map_err(|error| failure("gateway/internal", error))?;
        }
        encode(json!({ "accepted": true }))
    }

    /// `session/fork` through the serving adapter. Without an installed command
    /// plane the endpoint fails loudly rather than fabricating a forked log.
    async fn session_fork(&self, request: SessionForkRequest) -> Result<Value, RemoteFailure> {
        self.refuse_trashed(request.session_id.as_str()).await?;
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
        self.refuse_trashed(request.session_id.as_str()).await?;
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
        let session_id = match &request.address {
            SessionAddress::Session { session_id } => session_id.clone(),
            SessionAddress::Subagent {
                child_session_id, ..
            } => child_session_id.clone(),
        };
        let is_child = matches!(request.address, SessionAddress::Subagent { .. });
        // Oracle opening order (`WebController.follow`): the committed-event
        // subscription and the assistant-stream binding both exist before the
        // opening read, so nothing committed or streamed in between is lost.
        let mut receiver = self.session_events.subscribe();
        // A child comes back through a prompt to its parent's tree, never here.
        if request.activate == Some(true) && !is_child {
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
            self.read_session(session_id.as_str())
                .await
                .map_err(|error| {
                    if is_child && error.code == "session/not-found" {
                        session_page_not_found(&request.address)
                    } else {
                        error
                    }
                })?
        };
        let cursor = events
            .last()
            .map(|event| event.seq.get() as i64)
            .unwrap_or(-1);
        let events = Arc::new(events);
        let projections =
            self.projection_baseline_for_session(session_id.as_str(), &header, Arc::clone(&events));
        if is_child {
            validate_history_address(
                &request.address,
                &header,
                find_inherited_event_count(&events).get() as usize,
                Some(&projections.values),
            )?;
        }
        // Oracle `resolveHistoryRequest`: the opening snapshot is the newest
        // history page under the request's message budget and turn window.
        let (page_events, has_more) = paginate_session_history(
            &events,
            None,
            request.max_messages.unwrap_or(DEFAULT_HISTORY_MAX_MESSAGES),
            cursor,
            request.turn_window.as_ref(),
        );
        let compact_durable_streams = request.compact_durable_streams == Some(true);
        let records = page_events
            .into_iter()
            .map(
                |event| dsh_api_session_controller::units::u003::wire::SessionEventEntry {
                    event: {
                        let event = wire_event(event);
                        if compact_durable_streams {
                            event.compact_durable_stream()
                        } else {
                            event
                        }
                    },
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
            has_more,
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
            let mut stashed_assistant: Option<dsh_api_session_controller::units::u010b::assistant_streams::AssistantEntry> = None;
            let mut pending_events: std::collections::VecDeque<dsh_api_session_controller::units::u003::wire::SessionWireEvent> = std::collections::VecDeque::new();
            loop {
                while let Some(pending) = pending_events.pop_front() {
                    yield Ok(Some(serde_json::to_value(SessionFollowFrame::Event { event: pending }).unwrap_or(Value::Null)));
                }
                let selected = if let Some(entry) = stashed_assistant.take() {
                    Follow::Assistant(entry)
                } else { tokio::select! {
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
                } };
                match selected {
                    Follow::Event(id, event) => {
                        if id != session_key || event.seq <= cursor {
                            continue;
                        }
                        // Chunks already queued on the assistant channel were
                        // produced before this event; the oracle's single queue
                        // delivers them first. The drain stops at the first
                        // non-chunk frame, which waits for the next iteration.
                        if let Some(listener) = listener.filter(|_| assistant_open) {
                            while stashed_assistant.is_none() {
                                let Some(entry) = listener.try_next() else { break };
                                if matches!(entry.frame, dsh_api_session_controller::units::u003::wire::SessionAssistantStreamFrame::Chunk { .. }) {
                                    yield Ok(Some(serde_json::to_value(SessionFollowFrame::AssistantStream { frame: entry.frame }).unwrap_or(Value::Null)));
                                } else {
                                    stashed_assistant = Some(entry);
                                }
                            }
                        }
                        let event = if compact_durable_streams {
                            event.compact_durable_stream()
                        } else {
                            event
                        };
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
                                let event = if compact_durable_streams {
                                    event.compact_durable_stream()
                                } else {
                                    event
                                };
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

    /// Expose the cold Session list/projections/rename surface as the
    /// late-bound backend consumed by the `sessionController` worker bridge.
    ///
    /// The adapter is intentionally a trait object: `dsh-boot-app-boot` owns
    /// the bridge abstraction and cannot depend back on this concrete backend.
    /// Call this on a cloned `Arc`; the underlying backend remains shared by
    /// the gateway and every other host surface.
    pub fn session_controller_backend(self: Arc<Self>) -> Arc<dyn SessionControllerBackend> {
        Arc::new(BrowserSessionControllerBackend { backend: self })
    }
}

/// [`BrowserBackend`] adapter behind the boot crate's narrow
/// `sessionController` bridge trait. Keeping this glue in `dsh-app-web` is
/// what avoids a circular dependency back into the boot crate.
struct BrowserSessionControllerBackend {
    backend: Arc<BrowserBackend>,
}

#[async_trait]
impl SessionControllerBackend for BrowserSessionControllerBackend {
    async fn list(&self) -> Result<Value, String> {
        self.backend
            .session_list()
            .await
            .map_err(remote_failure_text)
    }

    async fn projections(&self, request: SessionProjectionsRequest) -> Result<Value, String> {
        self.backend
            .session_projections(request)
            .await
            .map_err(remote_failure_text)
    }

    async fn rename(&self, request: SessionRenameRequest) -> Result<Value, String> {
        self.backend
            .session_rename(request)
            .await
            .map_err(remote_failure_text)
    }

    async fn prompt(&self, request: SessionPromptRequest) -> Result<Value, String> {
        // Worker calls carry no gateway invocation; the oracle records the
        // caller principal only when it differs from the owner, and no worker
        // identity crosses this transport, so `None` is the faithful value.
        self.backend
            .session_prompt(request, None)
            .await
            .map_err(remote_failure_text)
    }

    async fn cancel(&self, request: SessionCancelRequest) -> Result<Value, String> {
        self.backend
            .session_cancel(request.session_id.as_str().to_owned())
            .await
            .map_err(remote_failure_text)
    }

    async fn fork(&self, request: SessionForkRequest) -> Result<Value, String> {
        self.backend
            .session_fork(request)
            .await
            .map_err(remote_failure_text)
    }

    async fn create(&self, request: SessionCreateRequest) -> Result<Value, String> {
        self.backend
            .session_create(request)
            .await
            .map_err(remote_failure_text)
    }

    async fn select_model(&self, request: SessionSelectModelRequest) -> Result<Value, String> {
        self.backend
            .session_select_model(request)
            .await
            .map_err(remote_failure_text)
    }

    async fn search(&self, request: SessionSearchRequest) -> Result<Value, String> {
        self.backend
            .session_search(request)
            .await
            .map_err(remote_failure_text)
    }

    async fn attachment(&self, request: SessionAttachmentRequest) -> Result<Value, String> {
        self.backend
            .session_attachment(request)
            .await
            .map_err(remote_failure_text)
    }

    async fn update_queue(&self, request: SessionUpdateQueueRequest) -> Result<Value, String> {
        self.backend
            .session_update_queue(request)
            .await
            .map_err(remote_failure_text)
    }

    async fn page(&self, request: SessionPageRequest) -> Result<Value, String> {
        self.backend
            .session_events(request)
            .await
            .map_err(remote_failure_text)
    }

    async fn events(&self, request: SessionPageRequest) -> Result<Value, String> {
        self.backend
            .session_events(request)
            .await
            .map_err(remote_failure_text)
    }

    async fn model_catalog(&self) -> Result<Value, String> {
        let default = self.backend.default_model_service.current_model();
        encode(build_model_catalog(self.backend.model_registry.as_ref(), &default).await)
            .map_err(remote_failure_text)
    }

    async fn initialize_default_model(&self) -> Result<Value, String> {
        // The oracle keeps the existing default when any non-account provider
        // has a configured API key, otherwise it saves the first available
        // deepseek-account catalog model as the selection.
        let settings_facade = BridgeSettingsFacade {
            state: self.backend.settings.state.clone(),
        };
        let credentials_facade = BridgeCredentialsFacade {
            provider: self.backend.credentials.provider.clone(),
        };
        let configurable: Vec<ConfigurableProviderSettings> = self
            .backend
            .profile_llm
            .as_ref()
            .map(|llm| {
                llm.list_configurable_providers()
                    .iter()
                    .map(|row| ConfigurableProviderSettings {
                        provider: row.provider.clone(),
                        settings_ns: row.settings_ns.clone(),
                        settings_path: row.settings_path.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let keyed = has_provider_api_key(
            Some(&settings_facade),
            Some(&credentials_facade),
            &configurable,
        )
        .await
        .map_err(|error| remote_error_text(&error))?;
        if keyed {
            return Ok(Value::Null);
        }
        let default = self.backend.default_model_service.current_model();
        let catalog = build_model_catalog(self.backend.model_registry.as_ref(), &default).await;
        let provider = "deepseek-account";
        let model = catalog
            .groups
            .iter()
            .find(|group| group.id == provider)
            .and_then(|group| group.models.first())
            .ok_or_else(|| {
                remote_error_text(&dsh_api_session_controller::units::u002::error::RemoteError::new(
                    "session/provider-models-unavailable",
                    format!("provider \"{provider}\" has no available models"),
                    serde_json::json!({ "provider": provider }),
                ))
            })?;
        let selection = dsh_api_session_controller::units::u002::wire::ModelSelection {
            provider: provider.to_owned(),
            model: model.id.clone(),
            reasoning_effort: model
                .reasoning
                .as_ref()
                .and_then(|reasoning| reasoning.default_effort.clone()),
        };
        dsh_api_session_controller::units::u002::commands::AgentDefaultModelFacade::save_selection(
            self.backend.default_model_service.as_ref(),
            selection,
        )
        .await
            .map_err(|message| {
                remote_error_text(&dsh_api_session_controller::units::u002::error::RemoteError::new(
                    "gateway/internal",
                    message,
                    serde_json::json!({}),
                ))
            })?;
        Ok(Value::Null)
    }

    async fn resolve_agent(&self, session_id: String) -> Result<Value, String> {
        match self.backend.session_agents.resolve_agent(&session_id).await {
            Ok(_facade) => {
                self.backend.forward_live_session_events(&session_id);
                let core_id = CoreSessionId::from(session_id.as_str());
                match self.backend.agent_host.live_registry().get(&core_id) {
                    Some(agent) => {
                        // The oracle hands the caller the live Agent with its
                        // complete in-memory log; the worker mirror is bare
                        // unless the events travel with the resolution. They
                        // serialize exactly as the pre-step invocation suffix,
                        // which the mirror already reconciles by sequence.
                        let events: Vec<Value> = agent
                            .events()
                            .iter()
                            .filter_map(|event| serde_json::to_value(event).ok())
                            .collect();
                        Ok(serde_json::json!({
                            "agent": dsh_boot_app_boot::units::u093a::agent_plane_bridge::agent_facts(&agent),
                            "events": events,
                        }))
                    }
                    None => Err(serde_json::json!({
                        "code": "gateway/internal",
                        "message": "resolved agent is absent from the live registry",
                        "data": {},
                    })
                    .to_string()),
                }
            }
            Err(error) => Ok(serde_json::json!({ "error": error })),
        }
    }

    async fn state(&self, request: SessionStateRequest) -> Result<Value, String> {
        let invalidations = self.backend.state_invalidation_hub().subscribe();
        let runtime = crate::session_state::BackendStateRuntime::new(&self.backend, invalidations);
        let controller =
            dsh_api_session_controller::units::u002::state::StateController::new(runtime);
        let cancel = dsh_api_session_controller::units::u002::lifecycle::CancellationToken::new();
        controller
            .state(request.session_id.as_str(), &cancel)
            .await
            .map_err(|error| {
                serde_json::json!({
                    "code": error.code,
                    "message": error.message,
                    "data": error.details,
                })
                .to_string()
            })
            .and_then(|state| {
                serde_json::to_value(state).map_err(|error| error.to_string())
            })
    }

    async fn wait(&self, request: SessionWaitRequest) -> Result<Value, String> {
        let invalidations = self.backend.state_invalidation_hub().subscribe();
        let runtime = crate::session_state::BackendStateRuntime::new(&self.backend, invalidations);
        let controller =
            dsh_api_session_controller::units::u002::state::StateController::new(runtime);
        let cancel = dsh_api_session_controller::units::u002::lifecycle::CancellationToken::new();
        controller
            .wait(
                request.session_id.as_str(),
                request.timeout_ms,
                request.after_seq,
                request.max_messages,
                &cancel,
            )
            .await
            .map_err(|error| {
                serde_json::json!({
                    "code": error.code,
                    "message": error.message,
                    "data": error.details,
                })
                .to_string()
            })
            .and_then(|value| {
                serde_json::to_value(value).map_err(|error| error.to_string())
            })
    }

    async fn open_stream(
        &self,
        operation: &str,
        request: Value,
        sink: dsh_boot_app_boot::units::u093a::session_controller_bridge::StreamSink,
    ) -> Result<(), String> {
        let stream = match operation {
            "follow" => {
                let request: SessionFollowRequest = serde_json::from_value(request)
                    .map_err(|error| format!("invalid follow request: {error}"))?;
                self.backend
                    .session_follow_stream(request)
                    .await
                    .map_err(remote_failure_text)?
            }
            "control" => self
                .backend
                .session_control_stream()
                .await
                .map_err(remote_failure_text)?,
            "observeEvent" => {
                let request: dsh_api_session_controller::units::u003::wire::SessionObserveEventRequest =
                    serde_json::from_value(request)
                        .map_err(|error| format!("invalid observeEvent request: {error}"))?;
                let session_id = match &request.address {
                    SessionAddress::Session { session_id } => session_id.as_str().to_owned(),
                    SessionAddress::Subagent { child_session_id, .. } => {
                        child_session_id.as_str().to_owned()
                    }
                };
                self.backend.forward_live_session_events(&session_id);
                let mut receiver = self.backend.session_events.subscribe();
                stream! {
                    yield Ok(Some(serde_json::to_value(
                        dsh_api_session_controller::units::u003::wire::SessionEventFrame::Ready,
                    ).unwrap_or(Value::Null)));
                    loop {
                        match receiver.recv().await {
                            Ok((id, event)) => {
                                if id == session_id {
                                    yield Ok(Some(serde_json::to_value(
                                        dsh_api_session_controller::units::u003::wire::SessionEventFrame::Event { event },
                                    ).unwrap_or(Value::Null)));
                                }
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => {
                                yield Err(failure("gateway/internal", "session event stream lagged"));
                                break;
                            }
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
                .boxed()
            }
            "observeState" => {
                let request: SessionStateRequest = serde_json::from_value(request)
                    .map_err(|error| format!("invalid observeState request: {error}"))?;
                let backend = self.backend.clone();
                stream! {
                    let session_id = request.session_id.as_str().to_owned();
                    let mut receiver = backend.state_invalidation_hub().subscribe();
                    // The oracle yields the current state first, then one complete
                    // replacement per invalidation of this Session.
                    loop {
                        let runtime = crate::session_state::BackendStateRuntime::new(
                            &backend,
                            backend.state_invalidation_hub().subscribe(),
                        );
                        let cancel = dsh_api_session_controller::units::u002::lifecycle::CancellationToken::new();
                        match dsh_api_session_controller::units::u002::state::SessionStateRuntime::read_state(&runtime, session_id.as_str(), &cancel).await {
                            Ok(state) => yield Ok(Some(serde_json::to_value(state).unwrap_or(Value::Null))),
                            Err(error) => {
                                yield Err(RemoteFailure {
                                    code: error.code.clone(),
                                    message: error.message.clone(),
                                    details: match &error.details {
                                        Value::Object(entries) => entries.clone(),
                                        _ => Default::default(),
                                    },
                                });
                                break;
                            }
                        }
                        loop {
                            match receiver.recv().await {
                                Ok(id) => {
                                    if id == session_id { break; }
                                }
                                Err(broadcast::error::RecvError::Lagged(_)) => {
                                    // A lagged observer lost invalidations; re-read
                                    // immediately so no replacement is skipped.
                                    break;
                                }
                                Err(broadcast::error::RecvError::Closed) => return,
                            }
                        }
                    }
                }
                .boxed()
            }
            other => {
                return Err(format!(
                    "sessionController stream operation {other} is not yet composed"
                ))
            }
        };
        let close = sink.close_token();
        tokio::spawn(async move {
            tokio::pin!(stream);
            loop {
                tokio::select! {
                    _ = close.cancelled() => break,
                    item = stream.next() => {
                        match item {
                            Some(Ok(Some(frame))) => sink.push(frame),
                            Some(Ok(None)) => {}
                            Some(Err(failure)) => {
                                sink.error(remote_failure_text(failure));
                                return;
                            }
                            None => {
                                sink.end();
                                return;
                            }
                        }
                    }
                }
            }
        });
        Ok(())
    }
}

/// Coded failures cross the worker bridge as a JSON envelope so the worker
/// can rebuild an `Error` carrying the oracle's `code` and `data`, exactly as
/// a `RemoteError` behaves in the oracle's in-process service calls.
/// `SettingsFacade` over the backend's JSON settings state; secrets are never
/// read because the provider scan only inspects `apiKeyEnv` references, exactly
/// like the oracle's redacted read.
struct BridgeSettingsFacade {
    state: Arc<SyncMutex<Value>>,
}

impl SettingsFacade for BridgeSettingsFacade {
    fn describe_redacted(&self) -> Vec<(String, Value)> {
        self.state
            .lock()
            .expect("settings state poisoned")
            .as_object()
            .map(|entries| {
                entries
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// `CredentialsFacade` over the local credential provider store.
struct BridgeCredentialsFacade {
    provider: Arc<dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider>,
}

#[async_trait]
impl CredentialsFacade for BridgeCredentialsFacade {
    async fn configured(&self, credential_ref: &str) -> bool {
        let Ok(reference) = CredentialRef::new(credential_ref) else {
            return false;
        };
        dsh_credentials_credentials::units::u007a::CredentialProvider::describe(
            self.provider.as_ref(),
            &reference,
        )
        .await
        .map(|info| info.configured)
        .unwrap_or(false)
    }
}

/// Encode a u002 `RemoteError` in the same worker-codable envelope the
/// `RemoteFailure` path uses.
fn remote_error_text(error: &dsh_api_session_controller::units::u002::error::RemoteError) -> String {
    serde_json::json!({
        "code": error.code,
        "message": error.message,
        "data": error.details,
    })
    .to_string()
}

fn remote_failure_text(error: RemoteFailure) -> String {
    serde_json::json!({
        "code": error.code,
        "message": error.message,
        "data": Value::Object(error.details),
    })
    .to_string()
}

/// Running work and client events the account service reaches through the backend.
struct WebAccountTasks(std::sync::Weak<BrowserBackend>);

impl WebAccountTasks {
    /// Running agents whose latest request used the account route.
    fn account_agents(&self) -> Vec<Arc<dsh_core_agent::Agent>> {
        let Some(backend) = self.0.upgrade() else {
            return Vec::new();
        };
        backend
            .runtime
            .agents()
            .list()
            .into_iter()
            .filter(|agent| {
                agent.status() == dsh_core_agent::units::u031b::AgentRuntimeStatus::Running
                    && agent.session().request_context().ok().flatten().is_some_and(
                        // The account model route's provider id.
                        |context| context.provider == "deepseek-account",
                    )
            })
            .collect()
    }
}

impl crate::account_backend::AccountTasks for WebAccountTasks {
    fn running(&self) -> bool {
        !self.account_agents().is_empty()
    }

    fn cancel(&self) {
        for agent in self.account_agents() {
            let cause = dsh_core_agent::CancelCause::Hook {
                reason: "deepseek-account/signed-out".into(),
            };
            let _ = agent.cancel(cause, true);
        }
    }

    fn session_expired(&self) {
        if let Some(backend) = self.0.upgrade() {
            let _ = backend.emit_host_event("deepseek-account/session-expired", Vec::new());
        }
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
impl LlmCommandFacade for RuntimeLlmRegistryFacade {
    async fn resolve_call_config(&self, selection: &ModelSelection) -> Result<(), String> {
        self.runtime
            .resolve_call_config(
                LlmCallConfig {
                    provider: selection.provider.clone(),
                    model: selection.model.clone(),
                    reasoning_effort: selection.reasoning_effort.clone(),
                    ..Default::default()
                },
                None,
            )
            .await
            .map(|_| ())
            .map_err(|error| error.failure.message)
    }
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
    compose_dispatcher_for_profile_host(bind_host, allows_remote_authorities, None, None, None).await
}

pub async fn compose_dispatcher_for_profile_host(
    bind_host: &str,
    allows_remote_authorities: bool,
    profile: Option<&dsh_cordis::Runtime>,
    permissions: Option<
        dsh_interaction_permission_presets::units::u006b::service::PermissionPresetsConfigFile,
    >,
    profile_dir: Option<&Path>,
) -> Result<(TypertGatewayDispatcher, Arc<BrowserBackend>), String> {
    let environment = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let facts = sample_host_facts(
        bind_host,
        allows_remote_authorities,
        environment,
        environment,
    );
    let state_root = state_root();
    let mut dispatcher = TypertGatewayDispatcher::new();
    let user_home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(std::env::temp_dir, PathBuf::from);
    let attachment_home = profile
        .map(|_| {
            dsh_boot_app_boot::units::u093a::resolve_home(
                None,
                std::env::var("DSH_HOME").ok().as_deref(),
                &user_home,
            )
        })
        .transpose()
        .map_err(|error| error.to_string())?;
    let backend = BrowserBackend::open_with_profile(
        &state_root,
        BrowserBackendOptions {
            attachment_home,
            directory_picker: resolve_directory_picker_backend(&facts),
            plugin_profile_dir: profile_dir.map(Path::to_path_buf),
            trash_retention_days: crate::session_trash::retention_days_from_env()?,
            attachment_sweep_grace: crate::session_trash::sweep_grace_from_env()?,
            ..BrowserBackendOptions::default()
        },
        profile.map(|profile| (profile, &mut dispatcher)),
    )
    .await?;
    backend
        .account
        .install_tasks(Arc::new(WebAccountTasks(Arc::downgrade(&backend))));
    if let Some(profile) = profile {
        if let Some(seat) = profile.get::<dsh_boot_app_boot::units::u093a::AccountCredentialSeat>(
            dsh_boot_app_boot::units::u093a::ACCOUNT_CREDENTIALS_SERVICE,
        ) {
            seat.bind(Arc::new(backend.account.clone()));
        }
        if let Some(subagents) = profile.get::<NativeSubagentService>("subagents.runtime") {
            let host = backend.agent_host.clone();
            subagents.bind_host(
                backend.runtime.clone(),
                Arc::new(move |agent| host.facade_for(agent).turn_composer()),
            )?;
            backend.settings.bind_subagents(subagents);
        }
        if let Some(upload) = profile.get::<SessionLogUpload>(SESSION_LOG_UPLOAD_SERVICE) {
            backend.settings.bind_session_log(upload);
        }
        if let Some(provider) = profile.get::<dsh_spill_spill::units::u029b::SpillStoreProvider>(
            dsh_spill_spill::units::u029b::SERVICE_KEY,
        ) {
            *backend.spill.lock().expect("spill cell poisoned") = Some(provider.0.clone());
        }
        register_web_providers(&mut dispatcher, profile);
    }
    if let Some(file) = permissions {
        use dsh_cordis::js_bridge::JsServiceValue;
        use dsh_interaction_permission_presets::units::u006b::{
            PermissionPresetService, PermissionPresetsConfig, SandboxMode,
        };
        use dsh_interaction_user_approval::units::u009c::ApprovalService;

        let profile = profile.ok_or("permission presets need a mounted profile")?;
        let approval = profile
            .get::<ApprovalService>("approval")
            .ok_or("permission presets need native approval")?;
        let sandbox = profile
            .get::<JsServiceValue>("sandboxPolicyDefaults")
            .ok_or("permission presets need native sandbox policy")?;
        let mode: SandboxMode =
            serde_json::from_value(sandbox.0["mode"].clone()).map_err(|error| error.to_string())?;
        let policy = approval
            .config()
            .policy
            .map(serde_json::to_value)
            .transpose()
            .map_err(|error| error.to_string())?
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| error.to_string())?;
        let configured_default = file.default_preset.clone();
        let live = Arc::downgrade(&backend);
        let default_source = live.clone();
        let config =
            PermissionPresetsConfig::from_file(file).with_volatile_default(Arc::new(move || {
                default_source
                    .upgrade()
                    .and_then(|backend| backend.permission_default_preset())
                    .or_else(|| configured_default.clone())
            }));
        let service = Arc::new(
            PermissionPresetService::new(
                config,
                Some(mode),
                policy,
                Arc::new(crate::permission_plane::BackendLiveSessions(live)),
            )
            .map_err(|error| error.to_string())?,
        );
        backend.install_session_permissions(service.clone(), approval)?;
        register_unary(
            &mut dispatcher,
            "permissionPresets",
            "catalog",
            vec![],
            Arc::new(move |_, _| {
                let service = service.clone();
                Box::pin(async move {
                    let catalog = service
                        .catalog()
                        .map_err(|error| bad_request(error.to_string()))?;
                    serde_json::to_value(catalog)
                        .map_err(|error| failure("gateway/internal", error.to_string()))
                })
            }),
        );
    }
    if let Some(changes) = &backend.workspace_changes {
        let summary_changes = changes.clone();
        register_unary(
            &mut dispatcher,
            "workspaceChanges",
            "summary",
            vec!["sessionId", "seq"],
            Arc::new(move |args, _| {
                let changes = summary_changes.clone();
                Box::pin(async move {
                    let session = args
                        .first()
                        .and_then(Value::as_str)
                        .ok_or_else(|| bad_request("expected session id"))?;
                    let seq = args
                        .get(1)
                        .and_then(Value::as_u64)
                        .ok_or_else(|| bad_request("expected workspace changes sequence"))?;
                    changes.settle_session(session).await;
                    let mut summary = changes.summary(session, seq);
                    if let Some(summary) = &mut summary {
                        summary.snapshot = None;
                    }
                    encode(summary)
                })
            }),
        );
        let diff_changes = changes.clone();
        register_unary(
            &mut dispatcher,
            "workspaceChanges",
            "diff",
            vec!["sessionId", "seq", "index"],
            Arc::new(move |args, _| {
                let changes = diff_changes.clone();
                Box::pin(async move {
                    let session = args
                        .first()
                        .and_then(Value::as_str)
                        .ok_or_else(|| bad_request("expected session id"))?;
                    let seq = args
                        .get(1)
                        .and_then(Value::as_u64)
                        .ok_or_else(|| bad_request("expected workspace changes sequence"))?;
                    let index = args
                        .get(2)
                        .and_then(Value::as_u64)
                        .and_then(|index| usize::try_from(index).ok())
                        .ok_or_else(|| bad_request("expected changed file index"))?;
                    let signal =
                        dsh_deliverables_workspace_changes::units::u040a::Cancellation::default();
                    let diff = changes
                        .diff(session, seq, index, &signal)
                        .await
                        .map_err(|error| internal(error.to_string()))?;
                    encode(diff)
                })
            }),
        );
    }
    use dsh_goal_goal::units::u039b::runtime::{GoalRuntime, SERVICE as GOAL_SERVICE};
    if let Some(goals) = profile.and_then(|profile| profile.get::<GoalRuntime>(GOAL_SERVICE)) {
        register_goals(&mut dispatcher, &backend, goals);
    }
    let dispatcher = finish_dispatcher(dispatcher, backend.clone());
    Ok((dispatcher, backend))
}

/// `web/listProviders`, answered by the `web` plugin in the JavaScript worker.
fn register_web_providers(dispatcher: &mut TypertGatewayDispatcher, profile: &dsh_cordis::Runtime) {
    use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade};
    let Some(bridge) = profile.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) else {
        return;
    };
    register_web_providers_with_bridge(dispatcher, bridge);
}

fn register_web_providers_with_bridge(
    dispatcher: &mut TypertGatewayDispatcher,
    bridge: std::sync::Arc<dsh_cordis::js_bridge::JsCompatFacade>,
) {
    use dsh_cordis::js_bridge::EvalScope;
    register_unary(
        dispatcher,
        "web",
        "listProviders",
        vec![],
        Arc::new(move |_, _| {
            let bridge = bridge.clone();
            Box::pin(async move {
                let scope = EvalScope {
                    service_names: vec!["web".to_owned()],
                    ..EvalScope::default()
                };
                bridge
                    .bridge()
                    .eval_expression("ctx.web.listProviders()", &scope)
                    .await
                    .map(|providers| providers.into_json())
                    .map_err(|error| internal(error.to_string()))
            })
        }),
    );
}

fn register_goals(
    dispatcher: &mut TypertGatewayDispatcher,
    backend: &Arc<BrowserBackend>,
    runtime: Arc<dsh_goal_goal::units::u039b::runtime::GoalRuntime>,
) {
    use dsh_goal_goal::units::u039b::{GoalRef, runtime::now};
    for (method, parameters) in [
        ("get", vec!["agentId"]),
        ("create", vec!["agentId", "request"]),
        ("edit", vec!["agentId", "ref", "request"]),
        ("pause", vec!["agentId", "ref"]),
        ("resume", vec!["agentId", "ref"]),
        ("complete", vec!["agentId", "ref"]),
        ("clear", vec!["agentId", "ref"]),
    ] {
        let backend = backend.clone();
        let runtime = runtime.clone();
        register_unary(dispatcher, "goals", method, parameters, Arc::new(move |args, _| {
            let backend = backend.clone();
            let runtime = runtime.clone();
            Box::pin(async move {
                let id = args.first().and_then(Value::as_str)
                    .ok_or_else(|| bad_request("expected agent id"))?;
                backend.agent_host.resolve_agent(id).await
                    .map_err(|error| failure_with_details(&error.code, error.message, error.details))?;
                let agent = backend.agent_host.live_registry().get(&CoreSessionId::from(id))
                    .ok_or_else(|| bad_request("goal agent is not live"))?;
                let argument = |index: usize| args.get(index).cloned().unwrap_or(Value::Null);
                let parse_error = |error: serde_json::Error| bad_request(error.to_string());
                let result = match method {
                    "get" => runtime.with_agent(agent, |service, facade| service.get(facade).map(|view| json!(view))),
                    "create" => {
                        let request = serde_json::from_value(argument(1)).map_err(parse_error)?;
                        runtime.with_agent(agent, |service, facade| {
                            service.create(facade, &request, now(), uuid::Uuid::new_v4().to_string())
                                .map(|view| json!({ "ref": view.snapshot.goal_ref() }))
                        })
                    }
                    _ => {
                        let reference: GoalRef = serde_json::from_value(argument(1)).map_err(parse_error)?;
                        let request = if method == "edit" {
                            Some(serde_json::from_value(argument(2)).map_err(parse_error)?)
                        } else {
                            None
                        };
                        runtime.with_agent(agent, |service, facade| {
                            let now = now();
                            match method {
                                "edit" => service.edit(facade, &reference, &request.expect("edit request"), now).map(|view| json!(view)),
                                "pause" => service.pause(facade, &reference, now).map(|view| json!(view)),
                                "resume" => service.resume(facade, &reference, now).map(|view| json!(view)),
                                "complete" => service.complete(facade, &reference, now).map(|view| json!(view)),
                                "clear" => service.clear(facade, &reference, now).map(|reference| json!(reference)),
                                _ => unreachable!("registered goal method"),
                            }
                        })
                    }
                };
                result.map_err(|error| failure(error.code, error.message))
            })
        }));
    }
}

pub fn compose_dispatcher_with_backend(backend: Arc<BrowserBackend>) -> TypertGatewayDispatcher {
    finish_dispatcher(TypertGatewayDispatcher::new(), backend)
}

/// Compose the desktop backend and its profile-owned web-provider endpoint.
pub fn compose_desktop_dispatcher_with_backend(
    backend: Arc<BrowserBackend>,
    web_bridge: Option<std::sync::Arc<dsh_cordis::js_bridge::JsCompatFacade>>,
) -> TypertGatewayDispatcher {
    let mut dispatcher = TypertGatewayDispatcher::new();
    if let Some(bridge) = web_bridge {
        register_web_providers_with_bridge(&mut dispatcher, bridge);
    }
    finish_dispatcher(dispatcher, backend)
}

fn native_models_settings(
    runtime: &dsh_cordis::Runtime,
) -> Option<(Vec<String>, Arc<dyn settings_controller::SettingsFormsPort>)> {
    let settings = runtime.get::<crate::profile_settings::ProfileModelsSettings>(
        crate::profile_settings::PROFILE_MODELS_SETTINGS,
    )?;
    let owner = settings_controller::SettingsFormsAdapter::new(settings.forms.clone())
        .with_namespace_alias(
            crate::profile_settings::DEEPSEEK_API_KEY_NAMESPACE,
            crate::profile_settings::DEEPSEEK_API_KEY_ENTRY,
        );
    Some((settings.namespaces.clone(), Arc::new(owner)))
}

struct ProfileSettingsRouter {
    namespaces: Vec<String>,
    live: Arc<dyn settings_controller::SettingsFormsPort>,
    local: SettingsBackend,
}

impl ProfileSettingsRouter {
    fn owner(&self, ns: &str) -> &dyn settings_controller::SettingsFormsPort {
        if self.namespaces.iter().any(|namespace| namespace == ns) {
            self.live.as_ref()
        } else {
            &self.local
        }
    }
}

#[async_trait]
impl settings_controller::SettingsFormsPort for ProfileSettingsRouter {
    fn writable(&self) -> bool {
        self.live.writable()
    }

    fn describe_redacted(&self) -> Result<Vec<settings_controller::SettingsDescriptor>, String> {
        let mut rows = self.local.describe_redacted()?;
        rows.retain(|row| !self.namespaces.contains(&row.ns));
        rows.extend(self.live.describe_redacted()?);
        rows.sort_by(|left, right| left.ns.cmp(&right.ns));
        Ok(rows)
    }

    async fn update(
        &self,
        ns: &str,
        patch: serde_json::Map<String, Value>,
        expected_revision: Option<u64>,
    ) -> Result<(), settings_controller::SettingsWriteError> {
        self.owner(ns).update(ns, patch, expected_revision).await
    }

    async fn replace(
        &self,
        ns: &str,
        section: serde_json::Map<String, Value>,
        expected_revision: Option<u64>,
    ) -> Result<(), settings_controller::SettingsWriteError> {
        self.owner(ns).replace(ns, section, expected_revision).await
    }

    async fn mutate(
        &self,
        ns: &str,
        ops: Vec<settings_controller::SettingsPathOpView>,
        expected_revision: Option<u64>,
    ) -> Result<(), settings_controller::SettingsWriteError> {
        self.owner(ns).mutate(ns, ops, expected_revision).await
    }

    async fn prepare_document(&self) -> Result<String, String> {
        self.live.prepare_document().await
    }
}

fn finish_dispatcher(
    mut dispatcher: TypertGatewayDispatcher,
    backend: Arc<BrowserBackend>,
) -> TypertGatewayDispatcher {
    let settings_provider: Arc<dyn settings_controller::SettingsFormsPort> =
        match &backend.profile_settings {
            Some((namespaces, live)) => Arc::new(ProfileSettingsRouter {
                namespaces: namespaces.clone(),
                live: live.clone(),
                local: backend.settings.clone(),
            }),
            None => Arc::new(backend.settings.clone()),
        };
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
                        if let Some(management) = &backend.plugin_management {
                            return match method {
                                "listPlugins" => crate::plugin_inventory::list_plugins(
                                    &backend.inventory_profile_dir(),
                                    backend.inventory_picker(),
                                )
                                .map_err(internal),
                                "listBundles" => crate::plugin_inventory::list_bundles(
                                    &backend.inventory_profile_dir(),
                                    backend.inventory_picker(),
                                )
                                .map_err(internal),
                                _ => {
                                    management
                                        .invoke(backend.inventory_picker(), method, args)
                                        .await
                                }
                            };
                        }
                        PluginManagerRemoteNamespace::new(manager)
                            .invoke(method, args)
                            .await
                            .map_err(plugin_manager_remote_failure)
                    })
                }),
            );
        }
    }

    // Inventory is deployment composition data even before a profile manager
    // exists. A live manager wins when composed; otherwise derive the oracle
    // browser bundle inventory from the selected profile directory and the
    // boot-stable directory-picker capability.
    register_unary(&mut dispatcher, "pluginInventory", "list", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                if backend.plugin_manager().is_some() {
                    return backend.plugin_inventory_list().await;
                }
                crate::plugin_inventory::inventory_snapshot(
                    &backend.inventory_profile_dir(),
                    backend.inventory_picker(),
                )
                .map_err(internal)
            })
        })
    });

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

    register_unary(&mut dispatcher, "remoteConnection", "status", vec!["id"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                crate::remote_connection::remote_connection_status(
                    &backend.remote_connection,
                    args.first().cloned().unwrap_or(Value::Null),
                )
            })
        })
    });
    register_unary(&mut dispatcher, "remoteConnection", "loginUrl", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                crate::remote_connection::remote_connection_login_url(&backend.remote_connection)
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "remoteConnection",
        "pairingRequests",
        vec![],
        {
            let backend = backend.clone();
            Arc::new(move |_args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    crate::remote_connection::remote_connection_pairing_requests(
                        &backend.remote_connection,
                    )
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "remoteConnection",
        "decidePairing",
        vec!["id", "decision"],
        {
            let backend = backend.clone();
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    if invocation.peer.principal.kind
                        != dsh_api_gateway::units::u001::types::PrincipalKind::Owner
                    {
                        return Err(failure(
                            "remote-connection/owner-required",
                            "Only an authenticated owner can authorize browser access.",
                        ));
                    }
                    crate::remote_connection::remote_connection_decide_pairing(
                        &backend.remote_connection,
                        args.first().unwrap_or(&Value::Null),
                        args.get(1).unwrap_or(&Value::Null),
                    )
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

    register_plugin_market(&mut dispatcher, &backend);
    register_speech(&mut dispatcher, &backend);

    for method in ["put", "delete"] {
        let backend = backend.clone();
        register_unary(
            &mut dispatcher,
            "messageFeedback",
            method,
            vec!["request"],
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    if invocation.peer.principal.kind
                        != dsh_api_gateway::units::u001::types::PrincipalKind::Owner
                    {
                        return Err(failure(
                            "remote-access/denied",
                            "Message feedback requires owner access",
                        ));
                    }
                    let mutation = if method == "put" {
                        FeedbackMutation::Put(decode(&args, 0, "feedback request")?)
                    } else {
                        FeedbackMutation::Delete(decode(&args, 0, "feedback request")?)
                    };
                    backend.mutate_message_feedback(mutation).await
                })
            }),
        );
    }
    register_stream(&mut dispatcher, "remoteAccess", "follow", vec![], {
        Arc::new(move |_, invocation| {
            Box::pin(async move { Ok(remote_access_stream(&invocation)) })
        })
    });
    register_stream(&mut dispatcher, "sessionStatus", "follow", vec![], {
        let backend = backend.clone();
        Arc::new(move |_, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                require_reading_owner(&invocation)?;
                backend.session_reading_stream()
            })
        })
    });
    register_unary_void(
        &mut dispatcher,
        "sessionStatus",
        "mark",
        vec!["sessionId", "action"],
        {
            let backend = backend.clone();
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    require_reading_owner(&invocation)?;
                    backend
                        .mark_session_reading(
                            decode(&args, 0, "session id")?,
                            decode(&args, 1, "reading action")?,
                        )
                        .await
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
    register_unary(&mut dispatcher, "session", "exportLog", vec!["sessionId"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let session_id: String = decode(&args, 0, "session/exportLog sessionId")?;
                backend.session_export_log(&session_id).await
            })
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
                // Oracle Remote argument resolution supplies the composed Agent:
                // a cold Session is resumed and bound to its preset before the
                // registry is read. Reading only the live registry here would
                // expose the host-plane global subset as if it were the complete
                // catalog whenever the Client asked before first activation.
                backend
                    .agent_host
                    .resolve_agent(&agent_id)
                    .await
                    .map_err(|error| {
                        failure_with_details(&error.code, error.message, error.details)
                    })?;
                let scope = ScopeKey::new(agent_id.as_str());
                let preset = backend
                    .agent_host
                    .live_registry()
                    .get(&CoreSessionId::from(agent_id.as_str()))
                    .and_then(|agent| backend.command_preset_scope(&agent));
                encode(
                    backend
                        .command_runtime()
                        .list_with_preset(Some(&scope), preset.as_ref()),
                )
            })
        })
    });
    register_unary_cancellable(
        &mut dispatcher,
        "commands",
        "execute",
        vec!["agentId", "line", "submittedAttachments"],
        {
            let backend = backend.clone();
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    if invocation.peer.principal.kind
                        != dsh_api_gateway::units::u001::types::PrincipalKind::Owner
                    {
                        return Err(failure(
                            "remote-access/denied",
                            "Command execution requires owner access",
                        ));
                    }
                    let id: String = decode(&args, 0, "commands/execute agentId")?;
                    let line: String = decode(&args, 1, "commands/execute line")?;
                    let attachments: Vec<CommandSubmitAttachment> =
                        decode(&args, 2, "commands/execute submittedAttachments")?;
                    backend
                        .execute_slash_command(&id, &line, &attachments, &invocation)
                        .await
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "agentTeams",
        "setEnabled",
        vec!["agentId", "enabled"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let agent_id: String = decode(&args, 0, "agentTeams/setEnabled agentId")?;
                    let enabled: bool = decode(&args, 1, "agentTeams/setEnabled enabled")?;
                    backend.set_team_enabled(&agent_id, enabled).await
                })
            })
        },
    );
    register_unary(
        &mut dispatcher,
        "session",
        "canOpenWorkspacePath",
        vec![],
        Arc::new(|_args, _invocation| {
            Box::pin(async { Ok(json!(crate::present_host::available())) })
        }),
    );
    register_unary(
        &mut dispatcher,
        "session",
        "workspacePathApplications",
        vec!["request"],
        Arc::new(|args, _invocation| {
            Box::pin(async move {
                let request: SessionOpenWorkspacePathRequest =
                    decode(&args, 0, "session/workspacePathApplications request")?;
                if !crate::present_host::available() {
                    return Ok(json!([]));
                }
                let path = crate::present_host::verified_path(&request.path)?;
                crate::present_host::applications(&path)
                    .await
                    .map_err(|_| internal("file application query failed"))
            })
        }),
    );
    register_unary(
        &mut dispatcher,
        "session",
        "openWorkspacePath",
        vec!["request"],
        Arc::new(|args, _invocation| {
            Box::pin(async move {
                let request: SessionOpenWorkspacePathRequest =
                    decode(&args, 0, "session/openWorkspacePath request")?;
                let path = crate::present_host::verified_path(&request.path)?;
                let action = match request.action {
                    Some(OpenWorkspacePathAction::Reveal) => crate::present_host::FileAction::Reveal,
                    None => crate::present_host::FileAction::Open,
                };
                crate::present_host::open(&path, action, request.application.as_deref())
                    .await
                    .map_err(|_| internal("path open failed"))?;
                Ok(json!({"opened": true}))
            })
        }),
    );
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
    register_unary(&mut dispatcher, "session", "delete", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/delete request")?;
                backend.session_delete(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "deleteMany", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/deleteMany request")?;
                backend.session_delete_many(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "restore", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/restore request")?;
                backend.session_restore(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "restoreMany", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/restoreMany request")?;
                backend.session_restore_many(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "purge", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/purge request")?;
                backend.session_purge(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "purgeMany", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/purgeMany request")?;
                backend.session_purge_many(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "session", "trashList", vec!["_request"], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.session_trash_list().await })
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
    register_unary(&mut dispatcher, "session", "page", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "session/page request")?;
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
    register_unary(&mut dispatcher, "subagents", "prompt", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request = decode(&args, 0, "subagents/prompt request")?;
                backend.subagent_prompt(request).await
            })
        })
    });
    register_unary(
        &mut dispatcher,
        "subagents",
        "interruptByUser",
        vec!["childSessionId"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let child: String = decode(&args, 0, "subagents/interruptByUser child id")?;
                    backend.subagent_interrupt(&child)
                })
            })
        },
    );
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

    register_unary(&mut dispatcher, "schedule", "deliveryLimits", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.schedule_endpoints().delivery_limits() })
        })
    });
    register_unary_required_cancellable(&mut dispatcher, "schedule", "create", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request: dsh_schedule_schedule::units::u024c::types::ScheduleCreateRequest =
                    decode(&args, 0, "schedule/create request")?;
                backend
                    .schedule_endpoints()
                    .create(
                        request,
                        crate::schedule::schedule_cancellation(&invocation.signal),
                    )
                    .await
            })
        })
    });
    register_unary_required(&mut dispatcher, "schedule", "list", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request: dsh_schedule_schedule::units::u024c::types::ScheduleListRequest =
                    decode(&args, 0, "schedule/list request")?;
                backend.schedule_endpoints().list(request).await
            })
        })
    });
    register_unary(&mut dispatcher, "schedule", "catalog", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.schedule_endpoints().catalog() })
        })
    });
    register_unary_required(&mut dispatcher, "schedule", "view", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request: dsh_schedule_schedule::units::u024c::types::ScheduleViewRequest =
                    decode(&args, 0, "schedule/view request")?;
                backend.schedule_endpoints().view(request)
            })
        })
    });
    register_unary_required(&mut dispatcher, "schedule", "history", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request: dsh_schedule_schedule::units::u024c::types::ScheduleDeliveryHistoryRequest =
                    decode(&args, 0, "schedule/history request")?;
                backend.schedule_endpoints().history(request)
            })
        })
    });
    register_unary_required_cancellable(&mut dispatcher, "schedule", "run", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request: dsh_schedule_schedule::units::u024c::types::ScheduleRunRequest =
                    decode(&args, 0, "schedule/run request")?;
                backend
                    .schedule_endpoints()
                    .run(
                        request,
                        crate::schedule::schedule_cancellation(&invocation.signal),
                    )
                    .await
            })
        })
    });
    register_unary(&mut dispatcher, "schedule", "deleteInactive", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.schedule_endpoints().delete_inactive().await })
        })
    });
    register_unary_required_cancellable(&mut dispatcher, "schedule", "edit", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let request: dsh_schedule_schedule::units::u024c::types::ScheduleEditRequest =
                    decode(&args, 0, "schedule/edit request")?;
                backend
                    .schedule_endpoints()
                    .edit(
                        request,
                        crate::schedule::schedule_cancellation(&invocation.signal),
                    )
                    .await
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

    if let Some(jobs) = backend.background_jobs.clone() {
        use dsh_api_gateway::units::u001::access::{
            ResourceArgument, ResourceReaders, ResourceValue,
        };
        use dsh_api_job_controller::units::u008a as job;
        let resources = || -> ResourceReaders {
            vec![(
                "session".into(),
                Arc::new(|args| {
                    let Some(ResourceArgument::Value(request)) = args.first() else {
                        return Err("missing job request".into());
                    };
                    Ok(request
                        .get("sessionId")
                        .cloned()
                        .map_or(ResourceValue::Absent, ResourceValue::Value))
                }),
            )]
        };
        let list: StreamHandlerFn = {
            let jobs = jobs.clone();
            Arc::new(move |args, invocation| {
                let jobs = jobs.clone();
                Box::pin(async move {
                    let request: job::JobListRequest = decode(&args, 0, "job/list request")?;
                    let frames = job::stream_job_rows(
                        jobs,
                        request,
                        job::RowsOptions { flush_ms: 100 },
                        tokio_util::sync::CancellationToken::new(),
                    );
                    Ok(job_frames(frames.map(Ok), invocation.signal.clone()))
                })
            })
        };
        let follow: StreamHandlerFn = {
            let jobs = jobs.clone();
            Arc::new(move |args, invocation| {
                let jobs = jobs.clone();
                Box::pin(async move {
                    let request: job::JobFollowRequest = decode(&args, 0, "job/follow request")?;
                    let frames = job::observe_job_output(
                        jobs,
                        request,
                        job::ObserveJobOptions {
                            flush_ms: 100,
                            max_frame_bytes: 64 * 1024,
                        },
                        tokio_util::sync::CancellationToken::new(),
                    );
                    Ok(job_frames(frames, invocation.signal.clone()))
                })
            })
        };
        let kill: UnitHandlerFn = {
            Arc::new(move |args, _| {
                let jobs = jobs.clone();
                Box::pin(async move {
                    let request = decode(&args, 0, "job/kill request")?;
                    encode(job::kill_job(jobs, request).await.map_err(bad_request)?)
                })
            })
        };
        for (method, function) in [("list", list), ("follow", follow)] {
            dispatcher.register(RegisteredRemoteMethod {
                descriptor: descriptor("job", method, vec!["request"], true),
                resources: resources(),
                handler: Arc::new(StreamHandler { function }),
            });
        }
        dispatcher.register(RegisteredRemoteMethod {
            descriptor: descriptor("job", "kill", vec!["request"], false),
            resources: resources(),
            handler: Arc::new(UnaryHandler { function: kill }),
        });
    }

    register_dynamic_cordis_runner(&mut dispatcher);

    let settings_llm = backend.profile_llm.clone();
    register_unary(&mut dispatcher, "llm", "listProviders", vec![], {
        let llm = settings_llm.clone();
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
            let llm = settings_llm.clone();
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
        "listConfiguredModels",
        vec!["provider"],
        {
            let llm = settings_llm.clone();
            Arc::new(move |args, _invocation| {
                let llm = llm.clone();
                Box::pin(async move {
                    let provider: String = decode(&args, 0, "llm/listConfiguredModels provider")?;
                    let llm = llm.ok_or_else(|| internal("llm runtime is unavailable"))?;
                    encode(llm.configured_models(&provider).map_err(|error| {
                        failure("llm/catalog-unavailable", error.failure.message)
                    })?)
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
            let llm = settings_llm;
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
    register_unary_cancellable(&mut dispatcher, "skills", "list", vec!["sessionId"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let session: String = decode(&args, 0, "skills/list sessionId")?;
                tokio::select! {
                    biased;
                    _ = invocation.signal.wait() => Err(failure("gateway/cancelled", "skill listing cancelled")),
                    result = backend.list_skills(&session) => result,
                }
            })
        })
    });
    register_unary(&mut dispatcher, "session", "modelCatalog", vec![], {
        let model_registry = backend.model_registry.clone();
        let browser_default_model = backend.default_model_service.clone();
        Arc::new(move |_args, _invocation| {
            let model_registry = model_registry.clone();
            let browser_default_model = browser_default_model.clone();
            Box::pin(async move {
                let default = browser_default_model.current_model();
                encode(build_model_catalog(model_registry.as_ref(), &default).await)
            })
        })
    });

    register_unary(&mut dispatcher, "account", "getState", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { backend.account.get_state().await.map_err(internal) })
        })
    });
    register_stream(&mut dispatcher, "account", "watch", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { Ok(backend.account.watch().map(|frame| Ok(Some(frame))).boxed()) })
        })
    });
    register_unary(
        &mut dispatcher,
        "account",
        "startSignIn",
        vec!["client", "callbackOrigin", "loginSource"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let client = decode::<Value>(&args, 0, "client")?;
                    let origin = decode::<String>(&args, 1, "callbackOrigin")?;
                    let source = decode::<String>(&args, 2, "loginSource")?;
                    backend
                        .account
                        .start_sign_in(client, &origin, &source)
                        .await
                        .map_err(bad_request)
                })
            })
        },
    );
    register_unary(&mut dispatcher, "account", "cancelSignIn", vec!["attemptId"], {
        let backend = backend.clone();
        Arc::new(move |args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                let attempt = decode::<String>(&args, 0, "attemptId")?;
                backend.account.cancel_sign_in(&attempt).await.map_err(internal)
            })
        })
    });
    for method in ["signOut", "getProfile", "getBalance"] {
        let backend = backend.clone();
        register_unary(
            &mut dispatcher,
            "account",
            method,
            vec!["client"],
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let client = decode::<Value>(&args, 0, "client")?;
                    let account = &backend.account;
                    match method {
                        "signOut" => account.sign_out(client).await,
                        "getProfile" => account.get_profile(client).await,
                        _ => account.get_balance(client).await,
                    }
                    .map_err(bad_request)
                })
            }),
        );
    }
    for method in ["getNotifications", "getNotificationContent"] {
        let backend = backend.clone();
        let names = if method == "getNotifications" {
            vec!["client"]
        } else {
            vec!["id", "client"]
        };
        register_unary(
            &mut dispatcher,
            "account",
            method,
            names,
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    match method {
                        "getNotifications" => {
                            let client = decode::<Value>(&args, 0, "client")?;
                            backend.account.get_notifications(client).await
                        }
                        // Content reads re-localize a visible card; the
                        // browser lab renders one locale, so none arrive.
                        _ => Ok(Value::Null),
                    }
                    .map_err(internal)
                })
            }),
        );
    }
    register_unary(
        &mut dispatcher,
        "account",
        "reportNotificationEvent",
        vec!["id", "event", "client"],
        {
            let backend = backend.clone();
            Arc::new(move |args, _invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    let id = decode::<String>(&args, 0, "id")?;
                    let event = decode::<String>(&args, 1, "event")?;
                    let client = decode::<Value>(&args, 2, "client")?;
                    backend
                        .account
                        .report_notification_event(id, event, client)
                        .await
                        .map_err(internal)
                })
            })
        },
    );
    register_unary(&mut dispatcher, "account", "hasRunningAccountTasks", vec![], {
        let backend = backend.clone();
        Arc::new(move |_args, _invocation| {
            let backend = backend.clone();
            Box::pin(async move { Ok(backend.account.has_running_account_tasks()) })
        })
    });

    dispatcher
}

#[cfg(test)]
mod tests {

    #[tokio::test]
    async fn seed_settings_from_profile_patch_merges_patch_rows_into_defaults() {
        let root = test_root();
        let profile = root.join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(
            profile.join("cordis.patch.yml"),
            "- id: ui-chat\n  name: '@deepseek-ai/dsh-client-ui-chat'\n  config:\n    transcriptView: verbose\n    performanceUsage: compact\n- id: llm-pi-ai\n  name: '@deepseek-ai/dsh-llm-pi-ai'\n  config:\n    providers:\n      p:\n        api: openai-completions\n",
        )
        .unwrap();
        let state = root.join("state");
        std::fs::create_dir_all(&state).unwrap();
        seed_settings_from_profile_patch(&state, &profile.join("cordis.patch.yml"))
            .await
            .expect("seed");
        let document: Value = serde_json::from_slice(
            &std::fs::read(state.join("settings.json")).expect("settings document"),
        )
        .unwrap();
        assert_eq!(
            document["ui-chat"]["value"]["transcriptView"],
            json!("verbose")
        );
        assert_eq!(
            document["ui-chat"]["value"]["performanceUsage"],
            json!("compact")
        );
        // Untouched keys of the namespace keep their defaults.
        assert_eq!(
            document["ui-chat"]["value"]["collapseTiming"],
            json!("completion")
        );
        // Non-settings patch rows are not seeded.
        assert!(document.get("llm-pi-ai").is_none());

        // An existing document is never rewritten.
        std::fs::write(
            profile.join("cordis.patch.yml"),
            "- id: ui-chat\n  name: '@deepseek-ai/dsh-client-ui-chat'\n  config:\n    transcriptView: standard\n",
        )
        .unwrap();
        seed_settings_from_profile_patch(&state, &profile.join("cordis.patch.yml"))
            .await
            .expect("reseed");
        let again: Value = serde_json::from_slice(
            &std::fs::read(state.join("settings.json")).expect("settings document"),
        )
        .unwrap();
        assert_eq!(again["ui-chat"]["value"]["transcriptView"], json!("verbose"));

        // A missing patch seeds nothing.
        let bare = test_root();
        std::fs::create_dir_all(&bare).unwrap();
        seed_settings_from_profile_patch(&bare, &bare.join("absent.yml"))
            .await
            .expect("absent patch");
        assert!(!bare.join("settings.json").exists());
    }

    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::sync::atomic::Ordering;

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

    #[test]
    fn settings_reads_strip_secret_values() {
        let mut value = serde_json::json!({
            "apiKey": "sk-secret-value",
            "other": 1
        });
        let secrets = super::redact_settings("web-search-deepseek", &mut value);
        assert_eq!(secrets, vec![(vec!["apiKey".to_owned()], true)]);
        assert!(!value.to_string().contains("sk-secret-value"));
        let mut headers = serde_json::json!({ "requestHeaders": { "Authorization": "Bearer x" } });
        let secrets = super::redact_settings("account", &mut headers);
        assert_eq!(secrets, vec![(vec!["requestHeaders".to_owned(), "Authorization".to_owned()], true)]);
        assert_eq!(headers, serde_json::json!({ "requestHeaders": {} }));
    }

    #[tokio::test]
    async fn deleting_a_created_session_releases_its_write_handle() {
        let (backend, session_id, root) = backend_with_session().await;
        backend
            .session_delete(SessionDeleteRequest {
                session_id: session_id.clone(),
            })
            .await
            .expect("a created session is deletable");
        // Purging needs the write handle the live session held.
        let deleted = backend
            .session_purge(SessionDeleteRequest {
                session_id: session_id.clone(),
            })
            .await
            .expect("a created session is deletable for good");
        assert_eq!(deleted["deletedSessionIds"], json!([session_id]));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn deleting_a_listed_session_after_restart_releases_its_write_handle() {
        let (backend, session_id, root) = backend_with_session().await;
        let (_, events) = backend.read_session(&session_id).await.expect("read");
        let started =
            event("turn/start", events.len() as u64, json!({"turn": 1})).expect("turn/start event");
        backend
            .append_events(&session_id, vec![started])
            .await
            .expect("append turn start");
        backend.runtime.close_all().await.expect("close writers");
        drop(backend);

        let backend = BrowserBackend::open(&root).await.expect("reopen backend");
        backend
            .session_delete(SessionDeleteRequest {
                session_id: session_id.clone(),
            })
            .await
            .expect("a stored session is deletable after a restart");
        // Purging needs the write handle the live session held.
        let deleted = backend
            .session_purge(SessionDeleteRequest {
                session_id: session_id.clone(),
            })
            .await
            .expect("a stored session is deletable after a restart for good");
        assert_eq!(deleted["deletedSessionIds"], json!([session_id]));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn deleting_a_resumed_live_session_releases_its_write_handle() {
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
        let agent = AgentHostFacade::live_agent(&backend.agent_host, &session_id)
            .expect("live agent facade");
        agent
            .append_event("turn/start", json!({ "turn": 1 }))
            .await
            .expect("append live turn start");
        backend
            .session_delete(SessionDeleteRequest {
                session_id: session_id.clone(),
            })
            .await
            .expect("a live session is deletable");
        // Purging needs the write handle the live session held.
        let deleted = backend
            .session_purge(SessionDeleteRequest {
                session_id: session_id.clone(),
            })
            .await
            .expect("a live session is deletable for good");
        assert_eq!(deleted["deletedSessionIds"], json!([session_id]));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn profile_default_preset_reaches_the_new_session_projection() {
        use dsh_preset_agent_preset_registry::units::u103b::{
            AgentPresetRegistry, Definition, MountedPreset, PresetMounter,
        };

        struct TestMount;

        #[async_trait]
        impl MountedPreset for TestMount {
            async fn diagnostic(&self) -> Option<String> {
                None
            }

            fn bind(&self, _: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
                Ok(())
            }

            async fn dispose(&self) {}
        }

        #[async_trait]
        impl PresetMounter for TestMount {
            async fn mount(
                &self,
                _: &dsh_cordis::Context,
                _: &Definition,
            ) -> dsh_prelude::anyhow::Result<Arc<dyn MountedPreset>> {
                Ok(Arc::new(Self))
            }
        }

        struct DeclaredPreset(Arc<AgentPresetRegistry>);

        #[async_trait]
        impl dsh_cordis::Plugin for DeclaredPreset {
            fn name(&self) -> &'static str {
                "test-profile-preset"
            }

            async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
                self.0
                    .register(
                        ctx,
                        Definition {
                            id: "standard".into(),
                            name: None,
                            description: None,
                            order: None,
                            plugins: json!([{"name":"test-tool"}]),
                        },
                    )
                    .await
            }
        }

        let root = test_root();
        let presets = Arc::new(AgentPresetRegistry::new(
            Arc::new(TestMount),
            "standard".into(),
            None,
        ));
        let mut profile = dsh_cordis::Runtime::new();
        profile
            .mount(&DeclaredPreset(presets.clone()))
            .await
            .unwrap();
        let backend = BrowserBackend::open_with_options(
            &root,
            BrowserBackendOptions {
                profile_tooling: Some(ProfileTooling {
                    tools: Arc::new(ToolRegistry::new()),
                    presets,
                    agents: dsh_core_agent::LiveAgentRegistry::new(),
                }),
                ..BrowserBackendOptions::default()
            },
        )
        .await
        .expect("open profile backend");
        let created = backend
            .session_create(SessionCreateRequest::default())
            .await
            .unwrap();
        assert_eq!(created["agentPreset"], "standard");
        let session_id = created["sessionId"].as_str().unwrap();
        let (header, _) = backend.read_session(session_id).await.unwrap();
        assert_eq!(header.agent_preset.as_deref(), Some("standard"));
        let projection = backend
            .session_projections(SessionProjectionsRequest {
                session_id: session_id.into(),
            })
            .await
            .unwrap();
        assert_eq!(projection["values"]["agentPreset"], "standard");

        let blank = minted_session_id();
        let mut header = CoreSessionHeader::new(blank.clone(), now_ms() as u64);
        header.cwd = Some(backend.cwd.clone());
        let session = backend.runtime.create_session(header).await.unwrap();
        backend.runtime.flush_session(&session).await.unwrap();
        let reused = backend
            .session_create(SessionCreateRequest {
                session_id: Some(blank.as_str().into()),
                ..SessionCreateRequest::default()
            })
            .await
            .unwrap();
        assert_eq!(reused["sessionId"], blank.as_str());
        assert_eq!(reused["agentPreset"], "standard");
        let projection = backend
            .session_projections(SessionProjectionsRequest {
                session_id: blank.as_str().into(),
            })
            .await
            .unwrap();
        assert_eq!(projection["values"]["agentPreset"], "standard");
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn commands_list_resumes_cold_session_before_reading_preset_catalog() {
        use dsh_interaction_commands::units::u007c::{
            CommandDefinition, CommandHandler, CommandInvocation, CommandResult,
        };
        use dsh_preset_agent_preset_registry::units::u103b::{
            AgentPresetRegistry, Definition, MountedPreset, PresetMounter,
        };

        const ROUTING_KEY: u64 = 42;
        struct RoutedMount;
        struct NoopCommand;

        #[async_trait]
        impl MountedPreset for RoutedMount {
            async fn diagnostic(&self) -> Option<String> {
                None
            }

            fn bind(&self, _: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
                Ok(())
            }

            async fn dispose(&self) {}

            fn routing_key(&self) -> Option<u64> {
                Some(ROUTING_KEY)
            }
        }

        #[async_trait]
        impl PresetMounter for RoutedMount {
            async fn mount(
                &self,
                _: &dsh_cordis::Context,
                _: &Definition,
            ) -> dsh_prelude::anyhow::Result<Arc<dyn MountedPreset>> {
                Ok(Arc::new(Self))
            }
        }

        #[async_trait]
        impl CommandHandler for NoopCommand {
            async fn invoke(
                &self,
                _: CommandInvocation,
            ) -> Result<CommandResult, Box<dyn std::error::Error + Send + Sync>> {
                Ok(CommandResult::Success {
                    text: None,
                    source_event_seq: None,
                })
            }
        }

        struct DeclaredPreset(Arc<AgentPresetRegistry>);

        #[async_trait]
        impl dsh_cordis::Plugin for DeclaredPreset {
            fn name(&self) -> &'static str {
                "test-command-catalog-preset"
            }

            async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
                self.0
                    .register(
                        ctx,
                        Definition {
                            id: "standard".into(),
                            name: None,
                            description: None,
                            order: None,
                            plugins: json!([{"name":"test-tool"}]),
                        },
                    )
                    .await
            }
        }

        let root = test_root();
        let commands = Arc::new(CommandRuntime::new());
        let _registration = commands
            .register(
                CommandDefinition {
                    definition_id: None,
                    name: "goal".into(),
                    description: "Set or view the goal for a long-running task".into(),
                    input: None,
                    record_input: None,
                    handler: Arc::new(NoopCommand),
                },
                Some(ScopeKey::preset(ROUTING_KEY)),
            )
            .expect("scoped command registers");
        let presets = Arc::new(AgentPresetRegistry::new(
            Arc::new(RoutedMount),
            "standard".into(),
            None,
        ));
        let mut profile = dsh_cordis::Runtime::new();
        profile
            .mount(&DeclaredPreset(presets.clone()))
            .await
            .unwrap();
        let backend = BrowserBackend::open_with_options(
            &root,
            BrowserBackendOptions {
                profile_tooling: Some(ProfileTooling {
                    tools: Arc::new(ToolRegistry::new()),
                    presets,
                    agents: dsh_core_agent::LiveAgentRegistry::new(),
                }),
                command_runtime: Some(commands),
                ..BrowserBackendOptions::default()
            },
        )
        .await
        .expect("open profile backend");
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        let created = invoke(
            &dispatcher,
            "session",
            "create",
            json!({"request": {"cwd": root.display().to_string()}}),
        )
        .await
        .expect("session creates cold");
        let session_id = created["sessionId"].as_str().unwrap();
        assert!(
            backend
                .agent_host
                .live_registry()
                .get(&CoreSessionId::from(session_id))
                .is_none(),
            "session creation itself remains cold in this backend composition"
        );

        let listed = invoke(
            &dispatcher,
            "commands",
            "list",
            json!({"agentId": session_id}),
        )
        .await
        .expect("commands/list resolves the catalog");
        assert!(
            listed
                .as_array()
                .expect("descriptor rows")
                .iter()
                .any(|row| row["name"] == "goal"),
            "preset-scoped command must be present on the first cold catalog read: {listed}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn concurrent_session_renames_are_last_write_wins_with_committed_seqs() {
        let (backend, session_id, root) = backend_with_session().await;
        let mut broadcasts = backend.session_events.subscribe();
        while broadcasts.try_recv().is_ok() {}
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
            let (id, item) = broadcasts.recv().await.expect("title broadcast");
            assert_eq!(id, session_id);
            assert_eq!(item.event_type, "session/title");
            broadcast_seqs.push(item.seq);
        }
        broadcast_seqs.sort_unstable();
        assert_eq!(broadcast_seqs, vec![base_len as i64, base_len as i64 + 1]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn message_feedback_mutations_append_to_the_session_log() {
        let (backend, id, root) = backend_with_session().await;
        let session = backend
            .runtime
            .materialized_session(&CoreSessionId::from(id.as_str()))
            .unwrap();
        session.append(SessionEventInput {
            kind: "assistant/message".into(),
            data: json!({
                "turn": 1, "step": 1, "stream": [],
                "message": {"id":"target","role":"assistant","content":[{"type":"text","text":"result"}],
                    "source":{"kind":"model","provider":"fixture","model":"fixture"}}
            }),
            surface_op: Some(json!("append")), source_event_seqs: None, ignorable: None, time: None,
        }).unwrap();
        let dispatcher = compose_dispatcher_with_backend(backend);
        let request = json!({
            "request": {"sessionId": id, "messageId": "target", "rating": "positive",
                "category": "task-result", "note": "useful", "ifVersion": null}
        });
        let put = invoke(&dispatcher, "messageFeedback", "put", request.clone())
            .await
            .unwrap();
        assert_eq!(put["ok"], true);
        assert_eq!(put["value"]["note"], "useful");
        assert_eq!(
            session.events().last().unwrap().kind,
            "feedback/message-put"
        );
        let conflict = invoke(&dispatcher, "messageFeedback", "put", request)
            .await
            .unwrap();
        assert_eq!(conflict["error"]["code"], "version-conflict");
        let deleted = invoke(&dispatcher, "messageFeedback", "delete", json!({
            "request": {"sessionId": id, "messageId": "target", "ifVersion": put["value"]["version"]}
        })).await.unwrap();
        assert_eq!(deleted["value"]["absent"], true);
        assert_eq!(
            session.events().last().unwrap().kind,
            "feedback/message-delete"
        );
        drop(dispatcher);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn session_status_follow_publishes_unread_and_read_marks() {
        let root = test_root();
        let backend = BrowserBackend::open(&root).await.unwrap();
        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: None,
                session_id: None,
                agent_preset: None,
            })
            .await
            .unwrap();
        let id = created["sessionId"].as_str().unwrap();
        let dispatcher = compose_dispatcher_with_backend(backend);
        let mut follow = dispatcher
            .stream(
                InvokeRemoteRequest {
                    namespace: "sessionStatus".into(),
                    method: "follow".into(),
                    args: object(json!({})),
                    uplink_window: None,
                    peer: PeerScope::owner(),
                    signal: None,
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(
            follow.next().await.unwrap().unwrap(),
            Some(json!({"type": "baseline", "items": []}))
        );
        for (action, manual_unread) in [
            (json!({"type": "unread"}), true),
            (json!({"type": "read", "throughTurn": 0}), false),
        ] {
            invoke(
                &dispatcher,
                "sessionStatus",
                "mark",
                json!({"sessionId": id, "action": action}),
            )
            .await
            .unwrap();
            let frame = tokio::time::timeout(Duration::from_secs(2), follow.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert_eq!(
                frame,
                Some(json!({
                    "type": "changed",
                    "state": {
                        "sessionId": id, "completedTurn": 0, "failed": false,
                        "readTurn": 0, "manualUnread": manual_unread,
                    },
                }))
            );
        }
        drop(follow);
        drop(dispatcher);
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
        assert!(
            !events.iter().any(|event| event.kind == "session/title"),
            "invalid rename must not append a title event"
        );
        let _ = std::fs::remove_dir_all(root);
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
    async fn session_trash_settings_validate_on_write_and_override_the_fallback() {
        let root = test_root();
        std::fs::create_dir_all(&root).expect("create settings root");
        let settings = SettingsBackend::open(&root).await.expect("open settings");
        let fallback = Duration::from_secs(86_400);
        assert_eq!(settings.trash_retention_days(30), 30);
        assert_eq!(settings.attachment_sweep_grace(fallback), fallback);
        for invalid in [
            json!({"retentionDays": 0}),
            json!({"retentionDays": "soon"}),
            json!({"attachmentSweepGraceSeconds": -5}),
            json!({"unknown": true}),
        ] {
            let rejected = settings
                .update("session-trash".into(), invalid, None)
                .await
                .expect_err("invalid trash settings are rejected");
            assert_eq!(rejected.code, "settings/rejected");
        }
        assert_eq!(settings.trash_retention_days(30), 30, "a rejected write saves nothing");
        settings
            .update(
                "session-trash".into(),
                json!({"retentionDays": 7, "attachmentSweepGraceSeconds": 90}),
                None,
            )
            .await
            .expect("valid trash settings are saved");
        assert_eq!(settings.trash_retention_days(30), 7);
        assert_eq!(settings.attachment_sweep_grace(fallback), Duration::from_secs(90));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_settings_writes_serialize_and_reject_the_stale_revision() {
        let root = test_root();
        std::fs::create_dir_all(&root).expect("create settings root");
        let settings = SettingsBackend::open(&root).await.expect("open settings");
        let first = settings.update("ui-theme".into(), json!({"preference": "light"}), Some(0));
        let second = settings.update("ui-theme".into(), json!({"preference": "dark"}), Some(0));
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
            "settings namespace \"ui-theme\" changed since it was read (expected revision 0, now 1)"
        );
        assert_eq!(
            conflict.details.get("ns").and_then(Value::as_str),
            Some("ui-theme")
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
            .update("ui-theme".into(), json!({"preference": "system"}), None)
            .await
            .expect("unrevisioned write wins after serialization");
        let rows = settings.state.lock().expect("settings state poisoned");
        let row = rows.get("ui-theme").expect("theme namespace");
        assert_eq!(row["revision"], json!(2));
        assert_eq!(row["value"]["preference"], json!("system"));
        drop(rows);

        // The product route exposes the same failure through SettingsController:
        // code, message, and details are the oracle wire shape.
        let controller = SettingsController::new(Arc::new(StaticServiceLocator {
            settings: Some(Arc::new(settings.clone())),
            credentials: None,
        }));
        let patch = json!({"preference": "light"})
            .as_object()
            .expect("patch object")
            .clone();
        let wire = controller
            .update("ui-theme".into(), patch, Some(1))
            .await
            .expect_err("controller maps the stale revision");
        assert_eq!(wire.code, "settings/conflict");
        assert_eq!(
            wire.message,
            "settings namespace \"ui-theme\" changed since it was read (expected revision 1, now 2)"
        );
        assert_eq!(
            wire.details,
            serde_json::json!({"ns":"ui-theme","expected":1,"actual":2})
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn theme_and_locale_settings_serve_the_client_schema_defaults() {
        let (value, base) = settings_layers("ui-theme", &json!({"preference": "dark"}));
        assert_eq!(
            value,
            json!({
                "preference": "dark", "fontSize": 14, "codeFontSize": 11, "terminalFontSize": 13,
                "textFontFamily": "", "codeFontFamily": "", "terminalFontFamily": ""
            })
        );
        assert_eq!(base["preference"], json!("system"));
        let (value, base) = settings_layers("locale", &json!({"preference": null}));
        assert_eq!(value, json!({}));
        assert_eq!(base, json!({}));
        let (value, _) = settings_layers("locale", &json!({"preference": "zh"}));
        assert_eq!(value, json!({"preference": "zh"}));
        assert_eq!(settings_defaults()["locale"], json!({}));
    }

    #[test]
    fn dynamic_cordis_runner_answers_without_dynamic_plugins() {
        let mut dispatcher = TypertGatewayDispatcher::new();
        register_dynamic_cordis_runner(&mut dispatcher);
        let endpoints = dispatcher.unary_endpoints();
        assert!(endpoints.iter().any(|endpoint| endpoint == "dynamicCordisRunner/inventory"));
        assert!(endpoints.iter().any(|endpoint| endpoint == "dynamicCordisRunner/syncInspectManifest"));
        assert_eq!(dynamic_cordis_inventory().unwrap(), json!([]));
    }

    #[test]
    fn saved_plugin_settings_override_the_rows_they_edit() {
        let (value, base) = settings_layers("subagent", &json!({"maxDepth": 3}));
        assert_eq!(value, json!({"maxDepth": 3, "maxActiveSubagents": 8}));
        assert_eq!(base, json!({"maxDepth": 1, "maxActiveSubagents": 8}));

        let mut entries = vec![
            json!({"id": "web", "name": "web", "config": {"fetchProvider": "http"}}),
            json!({"id": "subagent", "name": "subagent"}),
            json!({"id": "group", "name": "group", "config": [{"id": "bash-sandbox"}]}),
            json!({"id": "locale", "name": "locale"}),
        ];
        let document = json!({
            "web": {"value": {"searchProvider": "deepseek-official"}, "revision": 1},
            "subagent": {"value": {}, "revision": 0},
            "bash-sandbox": {"value": {"timeoutMs": 5}, "revision": 1},
            "locale": {"value": {"preference": "en"}, "revision": 1},
        });
        merge_saved_plugin_settings(&document, &mut entries);
        assert_eq!(
            entries,
            [
                json!({"id": "web", "name": "web", "config": {
                    "fetchProvider": "http", "searchProvider": "deepseek-official"
                }}),
                json!({"id": "subagent", "name": "subagent"}),
                json!({"id": "group", "name": "group", "config": [
                    {"id": "bash-sandbox", "config": {"timeoutMs": 5}}
                ]}),
                json!({"id": "locale", "name": "locale"}),
            ]
        );
    }

    #[tokio::test]
    async fn the_saved_session_log_switch_controls_the_uploader() {
        let root = test_root();
        std::fs::create_dir_all(&root).expect("create state root");
        let settings = SettingsBackend::open(&root).await.expect("open settings");
        let upload = Arc::new(SessionLogUpload::new(false));
        settings.bind_session_log(upload.clone());
        // The plugin schema defaults `enabled` to true.
        assert!(upload.enabled());
        for enabled in [false, true] {
            settings
                .update(
                    "session-log-deepseek".to_owned(),
                    json!({ "enabled": enabled }),
                    None,
                )
                .await
                .expect("save the switch");
            assert_eq!(upload.enabled(), enabled);
        }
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
        assert_eq!(
            writer_events.next().await.expect("ready frame")["type"],
            "ready"
        );
        assert_eq!(
            observer_events.next().await.expect("ready frame")["type"],
            "ready"
        );

        // The writing client's commit publishes exactly one frame in oracle
        // shape — positional [ns, revision] args — to BOTH connected streams.
        let written = settings
            .update(
                "ui-chat".into(),
                json!({"performanceUsage": "compact"}),
                Some(0),
            )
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
            .update(
                "ui-chat".into(),
                json!({"performanceUsage": "compact"}),
                Some(1),
            )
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
        let frame = tokio::time::timeout(std::time::Duration::from_secs(2), observer_events.next())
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
        backend.session_prompt(SessionPromptRequest {
            request_id: "request-nim-bash-tool".into(), session_id: session_id.as_str().into(),
            mode: dsh_api_session_controller::units::u003::wire::PromptMode::Queue,
            content: vec![dsh_api_session_controller::units::u003::wire::PromptContentPart::Text {
                text: "Use the bash tool exactly once to run the command `printf vm4-tool-ok`. After the tool result returns, reply with only the exact output.".into(),
            }], client_time_zone: Some("America/Los_Angeles".into()),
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
                let system_pos = kinds
                    .iter()
                    .position(|kind| *kind == "system/message")
                    .expect("system/message row");
                let request_pos = kinds
                    .iter()
                    .position(|kind| *kind == "request/header")
                    .expect("request/header row");
                let source_kinds = events[system_pos + 1..request_pos]
                    .iter()
                    .filter(|event| event.kind == "user/message")
                    .map(|event| {
                        event
                            .data
                            .get("source")
                            .and_then(|source| source.get("kind"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    source_kinds,
                    vec!["user", "runtime-context", "skill-catalog", "time-context"],
                    "first-step context rows/order {source_kinds:?} in {kinds:?}"
                );
                let prompt_source = events[system_pos + 1..request_pos]
                    .iter()
                    .filter(|event| event.kind == "user/message")
                    .find_map(|event| event.data.get("source"))
                    .expect("durable prompt source");
                assert_eq!(prompt_source["kind"], json!("user"));
                assert_eq!(
                    prompt_source["clientTimeZone"],
                    json!("America/Los_Angeles")
                );
                let time_text = events[system_pos + 1..request_pos]
                    .iter()
                    .filter(|event| event.kind == "user/message")
                    .find(|event| {
                        event
                            .data
                            .get("source")
                            .and_then(|source| source.get("kind"))
                            .and_then(Value::as_str)
                            == Some("time-context")
                    })
                    .and_then(|event| {
                        event
                            .data
                            .get("content")
                            .and_then(Value::as_array)
                            .and_then(|content| content.first())
                            .and_then(|part| part.get("text"))
                            .and_then(Value::as_str)
                    })
                    .expect("time context text");
                assert!(
                    time_text.contains("[America/Los_Angeles]")
                        && time_text
                            .contains("Browser time zone for this request: America/Los_Angeles."),
                    "time context must use the durable browser zone: {time_text}"
                );
                let system = &events[system_pos].data["message"]["source"];
                assert_eq!(system["kind"], json!("system-prompt"));
                assert_eq!(
                    system["sections"]
                        .as_array()
                        .expect("system sections")
                        .len(),
                    19,
                    "oracle system sections"
                );
                let count_source = |wanted: &str| {
                    events
                        .iter()
                        .filter(|event| {
                            event.kind == "user/message"
                                && event
                                    .data
                                    .get("source")
                                    .and_then(|source| source.get("kind"))
                                    .and_then(Value::as_str)
                                    == Some(wanted)
                        })
                        .count()
                };
                assert_eq!(
                    count_source("runtime-context"),
                    1,
                    "unchanged runtime context must not repeat"
                );
                assert_eq!(
                    count_source("skill-catalog"),
                    1,
                    "unchanged skill catalog must not repeat"
                );
                assert_eq!(
                    count_source("time-context"),
                    1,
                    "fresh time context must not repeat inside ten minutes"
                );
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

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn skills_list_value_serves_user_invocable_live_catalog() {
        let (backend, session_id, root) = backend_with_session().await;
        let cwd = backend.skill_listing_cwd(&session_id);
        let catalog = backend.skills.list(cwd).await.expect("live skill catalog");
        let value = serde_json::to_value(catalog).expect("skill catalog json");
        let rows = value["skills"].as_array().expect("skills rows");
        let names = rows
            .iter()
            .filter_map(|row| row.get("name").and_then(Value::as_str))
            .collect::<Vec<_>>();
        assert!(
            names.contains(&"dsh-doc"),
            "user-invocable dsh-doc missing: {names:?}"
        );
        assert!(
            names.contains(&"office"),
            "user-invocable office missing: {names:?}"
        );
        assert!(
            !names.contains(&"official-plugins") && !names.contains(&"personalized-pages"),
            "model-only skills must not reach the human catalog: {names:?}"
        );
        let dsh_doc = rows
            .iter()
            .find(|row| row.get("name").and_then(Value::as_str) == Some("dsh-doc"))
            .expect("dsh-doc row");
        assert_eq!(dsh_doc["modelInvocable"], json!(true));
        assert!(
            dsh_doc["path"]
                .as_str()
                .expect("dsh-doc path")
                .ends_with("dsh-doc/SKILL.md"),
            "dsh-doc path must be the materialized SKILL.md: {}",
            dsh_doc["path"]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Real-turn skill proof: the live catalog publishes the bundled oracle
    /// skills, the model-facing `skill` tool executes against the live
    /// registry, and the rendered `<skill_content>` reaches the durable log.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires a real NVIDIA_NIM_API_KEY and network access"]
    async fn nvidia_nim_skill_tool_turn_loads_bundled_skill() {
        assert!(
            std::env::var("NVIDIA_NIM_API_KEY").is_ok(),
            "NVIDIA_NIM_API_KEY is required"
        );
        let (backend, session_id, root) = backend_with_session().await;
        backend.session_prompt(SessionPromptRequest {
            request_id: "request-nim-skill-tool".into(), session_id: session_id.as_str().into(),
            mode: dsh_api_session_controller::units::u003::wire::PromptMode::Queue,
            content: vec![dsh_api_session_controller::units::u003::wire::PromptContentPart::Text {
                text: "Call the skill tool exactly once with name \"dsh-doc\", then reply with only the word loaded.".into(),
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
                let catalog = events
                    .iter()
                    .filter(|event| event.kind == "user/message")
                    .find(|event| {
                        event
                            .data
                            .get("source")
                            .and_then(|source| source.get("kind"))
                            .and_then(Value::as_str)
                            == Some("skill-catalog")
                    })
                    .expect("skill catalog row");
                let entries = catalog.data["source"]["entries"]
                    .as_array()
                    .expect("catalog entries");
                let names = entries
                    .iter()
                    .filter_map(|entry| entry.get("name").and_then(Value::as_str))
                    .collect::<Vec<_>>();
                for expected in [
                    "dsh-doc",
                    "office",
                    "official-plugins",
                    "personalized-pages",
                ] {
                    assert!(
                        names.contains(&expected),
                        "live catalog missing {expected}: {names:?}"
                    );
                }
                let skill_call = events.iter().find(|event| {
                    event.kind == "tool/call"
                        && event.data.get("name").and_then(Value::as_str) == Some("skill")
                });
                assert!(
                    skill_call.is_some(),
                    "model never called the skill tool: {kinds:?}"
                );
                let result = events
                    .iter()
                    .find(|event| event.kind == "tool/result")
                    .expect("tool result");
                let rendered = serde_json::to_string(&result.data).expect("result json");
                assert!(
                    rendered.contains("<skill_content name=") && rendered.contains("dsh-doc"),
                    "skill content missing canonical frame: {rendered}"
                );
                assert!(
                    rendered.contains("<skill_instructions>"),
                    "skill content missing instructions: {rendered}"
                );
                println!("nim-skill-turn-ok session={session_id}");
                break;
            }
            if std::time::Instant::now() >= deadline {
                panic!("turn did not settle; kinds={kinds:?}");
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// Real-turn gesture proof: a user-typed `/name` line naming a
    /// user-invocable skill injects the canonical `<skill_content>` block as a
    /// durable `skill-invocation` message, exactly as a slash-menu pick does.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires a real NVIDIA_NIM_API_KEY and network access"]
    async fn nvidia_nim_slash_gesture_injects_skill_invocation() {
        assert!(
            std::env::var("NVIDIA_NIM_API_KEY").is_ok(),
            "NVIDIA_NIM_API_KEY is required"
        );
        let (backend, session_id, root) = backend_with_session().await;
        backend
            .session_prompt(
                SessionPromptRequest {
                    request_id: "request-nim-skill-gesture".into(),
                    session_id: session_id.as_str().into(),
                    mode: dsh_api_session_controller::units::u003::wire::PromptMode::Queue,
                    content: vec![
                        dsh_api_session_controller::units::u003::wire::PromptContentPart::Text {
                            text: "/dsh-doc In one word: what kind of documentation is this?"
                                .into(),
                        },
                    ],
                    client_time_zone: None,
                },
                None,
            )
            .await
            .expect("prompt accepted");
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
                let invocation = events
                    .iter()
                    .filter(|event| event.kind == "user/message")
                    .find(|event| {
                        event
                            .data
                            .get("source")
                            .and_then(|source| source.get("kind"))
                            .and_then(Value::as_str)
                            == Some("skill-invocation")
                    })
                    .expect("skill-invocation injection missing");
                assert_eq!(invocation.data["source"]["name"], json!("dsh-doc"));
                assert_eq!(invocation.data["source"]["form"], json!("instructions"));
                let text = serde_json::to_string(&invocation.data).expect("json");
                assert!(
                    text.contains("<skill_content name=") && text.contains("<skill_instructions>"),
                    "invocation must carry the canonical frame: {text}"
                );
                println!("nim-skill-gesture-ok session={session_id}");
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

    #[tokio::test]
    async fn profile_settings_add_and_rename_model_in_live_registry_and_after_restart() {
        use dsh_boot_app_boot::units::u093a::{
            Composition, LoaderPresetMounter, ProfileLayer, register_core_factories,
            register_presets,
        };
        use dsh_boot_plugin_manager::units::u094b::manager::PluginManagerProfileContext;
        use dsh_cordis::js_bridge::{DisabledJsBridge, EvalScope};
        use dsh_preset_agent_preset_registry::units::u103b::AgentPresetRegistry;
        use dsh_vendor_include::units::u102a::{compose, read_patch};
        use dsh_vendor_loader::units::u101b::{Registry, activate};

        let root = test_root();
        let directory = root.join("profiles/web");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("package.json"), "{}").unwrap();
        let patch_path = directory.join("cordis.patch.yml");
        let bundle = vec![json!({"insert":[
            json!({"id":"llm","name":"@deepseek-ai/dsh-llm"}),
            json!({"id":"llm-pi-ai","name":"@deepseek-ai/dsh-llm-pi-ai"}),
            json!({"id":"agent-preset-registry","name":"@deepseek-ai/dsh-agent-preset-registry","config":{"default":"standard"}}),
            json!({"id":"standard","name":"@deepseek-ai/dsh-agent-preset","config":{"id":"standard","plugins":[]}}),
            json!({"id":"minimal","name":"@deepseek-ai/dsh-agent-preset","config":{"id":"minimal","plugins":[]}}),
        ]})];
        let boot = || async {
            let composition = Composition {
                name: "web".into(),
                directory: directory.clone(),
                tree: compose(
                    Vec::new(),
                    bundle.clone().into_iter().chain(if patch_path.exists() {
                        read_patch(&patch_path, false).unwrap()
                    } else {
                        Vec::new()
                    }),
                    |_, _| {},
                )
                .unwrap(),
                layers: vec![ProfileLayer {
                    label: "base".into(),
                    paths: vec![],
                    patches: bundle.clone(),
                }],
                warnings: vec![],
                skipped_bundles: vec![],
            };
            let source = crate::profile_settings::ProfileModelsSource::new(
                PluginManagerProfileContext {
                    name: "web".into(),
                    dir: directory.clone(),
                    patch_path: patch_path.clone(),
                    install_anchor: root.clone(),
                    started_bundles: vec!["base".into()],
                    cwd: root.clone(),
                    home: root.clone(),
                    overlay_paths: vec![],
                    telemetry_disabled_env: None,
                },
                &composition,
            );
            let mut registry = Registry::default();
            register_core_factories(&mut registry);
            let bridge = Arc::new(DisabledJsBridge::default());
            let scope = EvalScope::default();
            register_presets(
                &mut registry,
                Arc::new(LoaderPresetMounter::new(
                    Registry::default(),
                    bridge.clone(),
                    scope.clone(),
                )),
            )
            .unwrap();
            let mut booted = activate(
                composition.tree.entries,
                &registry,
                bridge,
                scope,
                &[
                    "llm".into(),
                    "llm-pi-ai".into(),
                    "standard".into(),
                    "minimal".into(),
                ],
            )
            .await
            .unwrap();
            source.mount(&mut booted).await.unwrap();
            booted
        };
        let booted = boot().await;
        let llm = booted.runtime.get::<LlmRuntime>("llm").unwrap();
        let open_backend = |presets, directory: PathBuf| async move {
            BrowserBackend::open_with_options(
                &directory,
                BrowserBackendOptions {
                    profile_tooling: Some(ProfileTooling {
                        tools: Arc::new(ToolRegistry::new()),
                        presets,
                        agents: dsh_core_agent::LiveAgentRegistry::new(),
                    }),
                    ..BrowserBackendOptions::default()
                },
            )
            .await
            .unwrap()
        };
        let presets = booted
            .runtime
            .get::<AgentPresetRegistry>("agentPresets")
            .unwrap();
        let backend = open_backend(presets.clone(), root.join("browser")).await;
        let (namespaces, live) = native_models_settings(&booted.runtime).unwrap();
        let controller = SettingsController::new(Arc::new(StaticServiceLocator {
            settings: Some(Arc::new(ProfileSettingsRouter {
                namespaces,
                live,
                local: backend.settings.clone(),
            })),
            credentials: None,
        }));
        let original = controller
            .describe()
            .unwrap()
            .namespaces
            .into_iter()
            .find(|row| row.ns == "llm-pi-ai")
            .unwrap();
        let added = controller
            .mutate(
                "llm-pi-ai".into(),
                serde_json::from_value(
                    json!([{"op":"set","path":["providers","local-custom"],"value":{
                        "displayName":"Local provider", "api":"openai-completions",
                        "baseURL":"http://127.0.0.1:9999/v1",
                        "headers":{"x-test-header":"fixture-value"},
                        "models":[{"id":"fixture-model","name":"Before","input":["text"]}]
                    }}]),
                )
                .unwrap(),
                Some(original.revision),
            )
            .await
            .unwrap();
        // The Models page builds its custom-endpoint form from this schema.
        let schema = dsh_settings_settings::units::u041a::SchemaNode::from_json_value(
            original.schema.clone(),
        )
        .unwrap();
        let profile = schema.dict["providers"].inner.as_ref().unwrap();
        assert_eq!(profile.dict["api"].list.len(), 4);
        assert!(profile.dict.get("models").is_some());
        assert!(profile.dict.get("retryPolicy").is_some());
        assert!(added.revision > original.revision);
        assert!(
            added.value["providers"]["local-custom"]
                .get("headers")
                .is_none()
        );
        assert!(
            llm.list_configurable_providers()
                .iter()
                .any(|row| row.provider == "local-custom" && row.declared == Some(true))
        );
        assert_eq!(
            llm.configured_models("local-custom").unwrap()[0].name,
            "Before"
        );
        let rename: Vec<settings_controller::SettingsPathOpView> = serde_json::from_value(json!([
            {"op":"set","path":["providers","local-custom","models","0","name"],"value":"After"}
        ]))
        .unwrap();
        assert!(
            controller
                .mutate("llm-pi-ai".into(), rename.clone(), Some(original.revision))
                .await
                .is_err()
        );
        let renamed = controller
            .mutate("llm-pi-ai".into(), rename, Some(added.revision))
            .await
            .unwrap();
        assert!(renamed.revision > added.revision);
        assert_eq!(
            llm.resolve_model_info("local-custom", "fixture-model", None)
                .await
                .unwrap()
                .name,
            "After"
        );
        let expanded = controller.mutate("llm-pi-ai".into(), serde_json::from_value(json!([
            {"op":"set","path":["providers","local-custom","models"],"value":[
                {"id":"second-model","name":"Second","contextWindow":32000,"maxTokens":4096},
                {"id":"fixture-model","name":"After","input":["text","image"]},
                {"id":"temporary-model","name":"Temporary"}
            ]},
            {"op":"set","path":["providers","local-custom","retryPolicy"],"value":{"mode":"normal","maxRetries":4}}
        ])).unwrap(), Some(renamed.revision)).await.unwrap();
        assert_eq!(
            llm.configured_models("local-custom")
                .unwrap()
                .iter()
                .map(|model| model.id.as_str())
                .collect::<Vec<_>>(),
            ["second-model", "fixture-model", "temporary-model"]
        );
        let reduced = controller
            .mutate(
                "llm-pi-ai".into(),
                serde_json::from_value(json!([
                    {"op":"unset","path":["providers","local-custom","models","2"]}
                ]))
                .unwrap(),
                Some(expanded.revision),
            )
            .await
            .unwrap();
        assert!(reduced.revision > expanded.revision);
        assert_eq!(llm.configured_models("local-custom").unwrap().len(), 2);
        let original = controller
            .describe()
            .unwrap()
            .namespaces
            .into_iter()
            .find(|row| row.ns == "agent-preset-registry")
            .unwrap();
        assert_eq!(presets.default_id(), "standard");
        let select = |id| serde_json::from_value(json!({"selectedDefault":id})).unwrap();
        assert!(
            controller
                .update(
                    "agent-preset-registry".into(),
                    select("unknown"),
                    Some(original.revision)
                )
                .await
                .is_err()
        );
        let selected = controller
            .update(
                "agent-preset-registry".into(),
                select("minimal"),
                Some(original.revision),
            )
            .await
            .unwrap();
        assert!(selected.revision > original.revision);
        assert!(
            presets
                .remote_export_list()
                .await
                .presets
                .iter()
                .any(|row| row.id == "minimal" && row.is_default)
        );
        assert_eq!(
            backend
                .session_create(SessionCreateRequest::default())
                .await
                .unwrap()["agentPreset"],
            "minimal"
        );
        drop(controller);
        drop(backend);
        booted.runtime.shutdown().await;
        let restarted = boot().await;
        let llm = restarted.runtime.get::<LlmRuntime>("llm").unwrap();
        assert!(
            llm.list_configurable_providers()
                .iter()
                .any(|row| row.provider == "local-custom" && row.declared == Some(true))
        );
        let models = llm.configured_models("local-custom").unwrap();
        assert_eq!(models[0].name, "Second");
        assert_eq!(models[1].name, "After");
        assert_eq!(models.len(), 2);
        let presets = restarted
            .runtime
            .get::<AgentPresetRegistry>("agentPresets")
            .unwrap();
        assert_eq!(presets.default_id(), "minimal");
        let backend = open_backend(presets, root.join("restarted-browser")).await;
        assert_eq!(
            backend
                .session_create(SessionCreateRequest::default())
                .await
                .unwrap()["agentPreset"],
            "minimal"
        );
        drop(backend);
        restarted.runtime.shutdown().await;
        std::fs::remove_dir_all(root).unwrap();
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
    async fn projections_read_returns_null_for_missing_session() {
        let root = test_root();
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let value = backend
            .session_projections(SessionProjectionsRequest {
                session_id: "session-does-not-exist".into(),
            })
            .await
            .expect("missing sessions produce the oracle null result");
        assert_eq!(value, Value::Null);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn session_projections_carrier_returns_null_for_missing_session() {
        let root = test_root();
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let value = carrier_call(
            compose_dispatcher_with_backend(backend),
            "session/projections",
            json!({ "request": { "sessionId": "session-does-not-exist" } }),
        )
        .await
        .expect("missing sessions produce the oracle null result");
        assert_eq!(value, Value::Null);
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
                compact_durable_streams: None,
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
            "modelSelection",
        ] {
            assert!(values.contains_key(key), "missing baseline key {key}");
        }
        assert_eq!(projections["asOfSeq"], json!(-1));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn follow_opens_a_child_through_its_parent_only() {
        let (backend, parent_id, root) = backend_with_session().await;
        let child_id = minted_session_id();
        let mut header = CoreSessionHeader::new(child_id.clone(), now_ms() as u64);
        header.cwd = Some(backend.cwd.clone());
        header.parent_session = Some(CoreSessionId::from(parent_id.as_str()));
        header.origin = Some(dsh_core::session_header::SessionOrigin::Subagent);
        let child = backend.runtime.create_session(header).await.unwrap();
        child
            .append(SessionEventInput {
                kind: "subagent/descriptor".into(),
                data: json!({
                    "version": 3, "mode": "continuable", "provider": "spawn",
                    "label": "Probe", "agentProvider": "test", "agentModel": "test",
                }),
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .unwrap();
        let follow = |parent: &str| {
            backend.session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Subagent {
                    parent_session_id: parent.into(),
                    child_session_id: child_id.as_str().into(),
                    mode: SubagentMode::Continuable,
                },
                max_messages: None,
                turn_window: None,
                activate: None,
                assistant_stream: None,
                compact_durable_streams: None,
            })
        };
        let mut stream = follow(parent_id.as_str()).await.expect("child follow");
        let frame = stream.next().await.unwrap().unwrap().unwrap();
        assert_eq!(frame["type"], json!("snapshot"));
        assert_eq!(
            frame["projections"]["values"]["subagent"]["label"],
            json!("Probe")
        );
        let error = follow("another-parent").await.err().expect("wrong parent");
        assert_eq!(error.code, "subagent/unauthorized");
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
                compact_durable_streams: None,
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
                compact_durable_streams: None,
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
                compact_durable_streams: None,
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
                compact_durable_streams: None,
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
                compact_durable_streams: None,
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
                compact_durable_streams: None,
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
    async fn cold_catalog_projection_does_not_shadow_live_title_updates() {
        let root = test_root();
        let backend = BrowserBackend::open(&root).await.expect("open backend");
        let cold = minted_session_id();
        let cold_header = CoreSessionHeader::new(cold.clone(), 0);
        let cold_event = event("session/title", 0, json!({"title": "Previous session"}))
            .expect("cold title event");
        let cold_hints = backend
            .projection_hints_for_session(cold.as_str(), &cold_header, Arc::new(vec![cold_event]))
            .expect("cold session summary");
        assert_eq!(cold_hints.values["title"], json!("Previous session"));

        let mut control = backend
            .session_control_stream()
            .await
            .expect("control stream");
        let baseline = control.next().await.unwrap().unwrap().unwrap();
        assert_eq!(baseline["type"], "baseline");
        let created = backend
            .session_create(SessionCreateRequest::default())
            .await
            .expect("create live session");
        let live = created["sessionId"].as_str().expect("live session id");
        backend
            .session_rename(SessionRenameRequest {
                session_id: live.into(),
                title: "Current session".into(),
            })
            .await
            .expect("commit live title");

        let changes = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let frame = control.next().await.unwrap().unwrap().unwrap();
                if frame["sessionId"] == live
                    && let Some(title) = frame["changes"]
                        .as_array()
                        .and_then(|changes| changes.iter().find(|change| change["key"] == "title"))
                {
                    break title["val"].clone();
                }
            }
        })
        .await
        .expect("live title reaches session/control after cold list read");
        assert_eq!(changes, json!("Current session"));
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
    async fn cold_list_rows_come_from_the_verified_index_until_a_file_changes() {
        let (backend, session_id, root) = backend_with_session().await;
        backend.runtime.close_all().await.expect("close sessions");
        drop(backend);
        let backend = BrowserBackend::open(&root).await.expect("reopen backend");
        let row_of = |list: &Value| {
            list["items"]
                .as_array()
                .expect("items")
                .iter()
                .find(|item| item["sessionId"] == json!(session_id.as_str()))
                .expect("row present")
                .clone()
        };
        let decoded = row_of(&backend.session_list().await.expect("first list"));
        let entry = root.join("session-list-index").join(format!(
            "{}.json",
            dsh_session_session_persistence_jsonl::encode_segment(&session_id).unwrap()
        ));
        let mut stored: Value =
            serde_json::from_slice(&std::fs::read(&entry).expect("index entry written")).unwrap();
        assert_eq!(row_of(&backend.session_list().await.expect("indexed list")), decoded);

        // A row whose key still matches is served as stored.
        stored["row"]["updatedAt"] = json!(42);
        std::fs::write(&entry, serde_json::to_vec(&stored).unwrap()).unwrap();
        assert_eq!(row_of(&backend.session_list().await.expect("list"))["updatedAt"], json!(42));

        // Any change in the Session's directory invalidates it.
        let header = backend
            .persistence
            .list()
            .await
            .unwrap()
            .into_iter()
            .find(|snapshot| snapshot.header.id.as_str() == session_id)
            .unwrap()
            .header;
        let dir = dsh_session_session_persistence_jsonl::session_dir(
            &root.join("sessions"),
            header.cwd.as_deref(),
            &header.id,
        )
        .unwrap();
        // Taking the write lease refreshes its times but never its bytes.
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("session.lock"))
            .unwrap()
            .set_modified(std::time::SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        assert_eq!(row_of(&backend.session_list().await.expect("list"))["updatedAt"], json!(42));
        std::fs::write(dir.join("touched"), b"x").unwrap();
        assert_eq!(row_of(&backend.session_list().await.expect("relist")), decoded);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn early_surface_lists_exactly_what_the_backend_lists_for_the_recorded_composition() {
        let (backend, session_id, root) = backend_with_session().await;
        backend.runtime.close_all().await.expect("close sessions");
        drop(backend);
        let stores = BackendStores::open(&root).await.expect("open stores");
        let early = EarlySurface::new(&root, stores.clone());
        // Nothing is recorded before a backend has booted this composition.
        assert_eq!(early.session_list("composition-a").await, None);

        let backend = BrowserBackend::open_with_options(
            &root,
            BrowserBackendOptions {
                stores: Some(stores.clone()),
                ..BrowserBackendOptions::default()
            },
        )
        .await
        .expect("open backend over the early stores");
        backend.record_list_profile("composition-a");
        let listed = backend.session_list().await.expect("backend list");
        assert!(
            listed["items"]
                .as_array()
                .expect("items")
                .iter()
                .any(|item| item["sessionId"] == json!(session_id.as_str()))
        );
        assert_eq!(early.session_list("composition-a").await, Some(listed.clone()));
        // Another composition, or a row whose files changed, is refused.
        assert_eq!(early.session_list("composition-b").await, None);
        let header = backend
            .persistence
            .list()
            .await
            .unwrap()
            .into_iter()
            .find(|snapshot| snapshot.header.id.as_str() == session_id)
            .unwrap()
            .header;
        let dir = dsh_session_session_persistence_jsonl::session_dir(
            &root.join("sessions"),
            header.cwd.as_deref(),
            &header.id,
        )
        .unwrap();
        std::fs::write(dir.join("touched"), b"x").unwrap();
        assert_eq!(early.session_list("composition-a").await, None);
        // The backend relists (and re-indexes) the changed row; the early
        // surface then serves the same list again.
        let relisted = backend.session_list().await.expect("relist");
        assert_eq!(early.session_list("composition-a").await, Some(relisted));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_shutdown_refresh_lets_the_next_launch_list_sessions_changed_while_live() {
        let root = test_root();
        let stores = BackendStores::open(&root).await.expect("open stores");
        let options = |stores: &Arc<BackendStores>| BrowserBackendOptions {
            stores: Some(stores.clone()),
            ..BrowserBackendOptions::default()
        };
        let backend = BrowserBackend::open_with_options(&root, options(&stores))
            .await
            .expect("open backend");
        backend.record_list_profile("composition-a");
        let created = backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: Some(std::env::temp_dir().display().to_string()),
                session_id: None,
                agent_preset: None,
            })
            .await
            .expect("create session");
        let session_id = created["sessionId"].as_str().expect("session id").to_owned();
        // The live Session is listed (its row is not indexed), then changes.
        backend.session_list().await.expect("list while live");
        let (_, events) = backend.read_session(&session_id).await.expect("read");
        let started =
            event("turn/start", events.len() as u64, json!({"turn": 1})).expect("turn/start event");
        backend
            .append_events(&session_id, vec![started])
            .await
            .expect("append turn start");
        assert!(backend.live(&backend.persistence.list().await.unwrap()[0].header));

        backend.refresh_list_index().await;
        backend.runtime.close_all().await.expect("close writers");
        drop(backend);

        let early = EarlySurface::new(&root, stores.clone());
        let served = early
            .session_list("composition-a")
            .await
            .expect("every row hits after the refresh");
        let backend = BrowserBackend::open_with_options(&root, options(&stores))
            .await
            .expect("reopen backend");
        assert_eq!(served, backend.session_list().await.expect("cold list"));
        assert_eq!(served["items"][0]["blank"], json!(false));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn early_workspace_follow_shares_the_backend_workspace_state() {
        use futures::StreamExt as _;
        let root = test_root();
        let stores = BackendStores::open(&root).await.expect("open stores");
        let early = EarlySurface::new(&root, stores.clone());
        let backend = BrowserBackend::open_with_options(
            &root,
            BrowserBackendOptions {
                stores: Some(stores.clone()),
                ..BrowserBackendOptions::default()
            },
        )
        .await
        .expect("open backend over the early stores");
        let mut early_stream =
            workspace_follow_stream(&stores.workspace, &stores.trash, &stores.workspace_events);
        let mut backend_stream = backend.workspace_follow_stream();
        assert_eq!(
            early_stream.next().await.unwrap().unwrap(),
            backend_stream.next().await.unwrap().unwrap()
        );
        backend
            .workspace_create(WorkspaceCreateRequest {
                path: root.display().to_string(),
            })
            .await
            .expect("create workspace");
        // A backend mutation reaches a stream the early surface opened.
        assert_eq!(
            early_stream.next().await.unwrap().unwrap(),
            backend_stream.next().await.unwrap().unwrap()
        );
        drop(early);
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
    async fn session_page_carrier_returns_oracle_message_aligned_page() {
        let (backend, session_id, root) = backend_with_session().await;
        let user_message = |id: &str, text: &str| {
            event(
                "user/message",
                0,
                json!({
                    "id": id,
                    "role": "user",
                    "content": [{"type":"text","text":text}],
                    "source": {"kind":"user"}
                }),
            )
            .expect("user event")
        };
        backend
            .append_events(
                &session_id,
                vec![
                    user_message("user-page-1", "first"),
                    user_message("user-page-2", "second"),
                ],
            )
            .await
            .expect("append page messages");
        let (_header, events) = backend.read_session(&session_id).await.expect("read");
        let cursor = events.last().expect("last event").seq.get() as i64;
        let page = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/page",
            json!({ "request": {
                "address": {"kind":"session","sessionId":session_id.as_str()},
                "maxMessages": 1,
            } }),
        )
        .await
        .expect("session/page is mounted");
        assert_eq!(page["cursor"], json!(cursor));
        assert_eq!(page["hasMore"], json!(true));
        let records = page["records"].as_array().expect("records");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["type"], json!("event"));
        assert_eq!(records[0]["event"]["type"], json!("user/message"));
        assert_eq!(
            records[0]["event"]["data"]["content"][0]["text"],
            json!("second")
        );

        let empty = carrier_call(
            compose_dispatcher_with_backend(backend.clone()),
            "session/events",
            json!({ "request": {
                "address": {"kind":"session","sessionId":session_id.as_str()},
                "throughSeq": -1,
            } }),
        )
        .await
        .expect("session/events alias is mounted");
        assert_eq!(empty["cursor"], json!(-1));
        assert_eq!(empty["records"], json!([]));
        assert_eq!(empty["hasMore"], json!(false));
        let _ = std::fs::remove_dir_all(root);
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
        let (header, _) = backend
            .read_session(&session_id)
            .await
            .expect("source session");
        let workspace = backend
            .workspace_create(WorkspaceCreateRequest {
                path: header.cwd.expect("source cwd"),
            })
            .await
            .expect("workspace for source");
        let workspace_id = workspace["workspace"]["workspaceId"]
            .as_str()
            .expect("workspace id");
        let workspace = backend
            .workspace
            .get(&dsh_workspace_workspace::units::u036b::WorkspaceId::from(
                workspace_id,
            ))
            .expect("workspace");
        workspace
            .attach_session(session_id.as_str())
            .await
            .expect("attach source session");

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
        assert!(
            workspace
                .session_ids()
                .iter()
                .any(|id| id.as_str() == child_id)
        );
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
    async fn plugin_market_source_edits_require_opt_in_and_survive_reopen() {
        let root = labeled_root("plugin-market");
        let backend = browse_backend(&root, None).await;
        let profile = backend.inventory_profile_dir();
        let dispatcher = compose_dispatcher_with_backend(backend);
        let disabled = invoke(&dispatcher, "pluginMarket", "listIndexes", json!({}))
            .await
            .expect_err("market is opt-in");
        assert_eq!(disabled.code, "gateway/endpoint-unavailable");
        let manifest_path = profile.join("package.json");
        let mut manifest: Value =
            serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
        manifest["dsh"]["profile"]["bundles"]
            .as_array_mut()
            .unwrap()
            .push(json!("@deepseek-ai/dsh-experimental-plugin-market-bundle"));
        std::fs::write(manifest_path, manifest.to_string()).unwrap();
        assert_eq!(
            invoke(&dispatcher, "pluginMarket", "listIndexes", json!({}))
                .await
                .unwrap(),
            json!([])
        );
        let url = "https://market.example/index.json";
        invoke(
            &dispatcher,
            "pluginMarket",
            "setIndexes",
            json!({ "urls": [url] }),
        )
        .await
        .unwrap();
        let duplicate = invoke(
            &dispatcher,
            "pluginMarket",
            "setIndexes",
            json!({ "urls": [url, url] }),
        )
        .await
        .expect_err("duplicate is rejected");
        assert_eq!(duplicate.code, "plugin-market/invalid-index-url");
        let expected = json!([{ "url": url }]);
        assert_eq!(
            invoke(&dispatcher, "pluginMarket", "listIndexes", json!({}))
                .await
                .unwrap(),
            expected
        );
        drop(dispatcher);
        let dispatcher = compose_dispatcher_with_backend(browse_backend(&root, None).await);
        assert_eq!(
            invoke(&dispatcher, "pluginMarket", "listIndexes", json!({}))
                .await
                .unwrap(),
            expected
        );
        drop(dispatcher);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn plugin_inventory_and_manager_endpoints_return_composed_catalog() {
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
        assert_eq!(inventory["entries"].as_array().unwrap().len(), 218);
        assert_eq!(inventory["entries"][0]["entryId"], json!("include"));
        assert_eq!(
            inventory["entries"][0]["moduleName"],
            json!("cordis:include")
        );
        assert!(
            !inventory["entries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["moduleName"] == json!("@deepseek-ai/dsh-plugin-market"))
        );
        assert!(inventory["entries"].as_array().unwrap().iter().any(|row| {
            row["moduleName"]
                .as_str()
                .is_some_and(|name| name.contains("directory-picker"))
        }));
        assert_eq!(
            inventory["agentPresets"].as_array().unwrap().len(),
            4,
            "composed preset inventory"
        );

        let plugins = invoke(&dispatcher, "pluginManager", "listPlugins", json!({}))
            .await
            .expect("pluginManager/listPlugins dispatches");
        assert_eq!(plugins.as_array().unwrap().len(), 218);
        assert_eq!(plugins[0]["entryId"], json!("include"));
        assert_eq!(plugins[0]["fiberPhase"], json!("active"));
        let bundles = invoke(&dispatcher, "pluginManager", "listBundles", json!({}))
            .await
            .expect("pluginManager/listBundles dispatches");
        assert_eq!(bundles.as_array().unwrap().len(), 25);
        let missing = invoke(&dispatcher, "pluginManager", "setBundleEnabled", json!({}))
            .await
            .expect_err("missing arguments fail through the oracle namespace");
        assert_eq!(missing.code, "plugin-manager/arguments-invalid");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn desktop_dispatcher_lists_bundles_from_the_installed_profile_manager() {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("profile");
        let package = profile.join("node_modules/dsh-test-bundle");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(
            profile.join("package.json"),
            r#"{"dependencies":{"dsh-test-bundle":"1.0.0"},"dsh":{"profile":{"bundles":["dsh-test-bundle"]}}}"#,
        )
        .unwrap();
        std::fs::write(
            package.join("package.json"),
            r#"{"name":"dsh-test-bundle","version":"1.0.0","dsh":{"bundle":{"patch":"cordis.patch.yml"}}}"#,
        )
        .unwrap();
        std::fs::write(package.join("cordis.patch.yml"), "[]\n").unwrap();
        let anchor = root.path().join("package.json");
        std::fs::write(&anchor, "{}").unwrap();

        let backend = BrowserBackend::open_with_options(
            &root.path().join("state"),
            BrowserBackendOptions {
                compose_plugin_manager: false,
                ..BrowserBackendOptions::default()
            },
        )
        .await
        .unwrap();
        backend.install_plugin_manager(Arc::new(PluginManager::new(PluginManagerConfig::new(
            "desktop", profile, anchor,
        ))));
        let dispatcher = compose_desktop_dispatcher_with_backend(backend, None);
        let bundles = invoke(&dispatcher, "pluginManager", "listBundles", json!({}))
            .await
            .unwrap();
        let bundle = bundles
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == "dsh-test-bundle")
            .unwrap();
        assert_eq!(bundle["installed"], json!(true));
        assert_eq!(bundle["enabled"], json!(true));
    }

    #[tokio::test]
    async fn skills_list_discovers_session_files_and_honors_invocation_policy() {
        let root = labeled_root("skills-list");
        let workspace = root.join("workspace");
        let skills = workspace.join(".agents/skills");
        for (name, policy) in [
            ("project-guide", "disable-model-invocation: true"),
            ("private-guide", "user-invocable: false"),
        ] {
            let dir = skills.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                format!(
                    "---\nname: {name}\ndescription: Workspace guidance\n{policy}\n---\nBody\n"
                ),
            )
            .unwrap();
        }
        let backend = browse_backend(&root.join("state"), None).await;
        let session = backend
            .session_create(SessionCreateRequest {
                workspace_id: None,
                cwd: Some(workspace.display().to_string()),
                session_id: None,
                agent_preset: None,
            })
            .await
            .unwrap();
        let dispatcher = compose_dispatcher_with_backend(backend);
        let value = invoke(
            &dispatcher,
            "skills",
            "list",
            json!({"sessionId": session["sessionId"]}),
        )
        .await
        .unwrap();
        let rows = value["skills"].as_array().unwrap();
        let guide = rows
            .iter()
            .find(|row| row["name"] == "project-guide")
            .unwrap();
        assert_eq!(guide["description"], "Workspace guidance");
        assert_eq!(guide["modelInvocable"], false);
        assert!(!rows.iter().any(|row| row["name"] == "private-guide"));
        let missing = invoke(
            &dispatcher,
            "skills",
            "list",
            json!({"sessionId": "missing-session"}),
        )
        .await
        .unwrap_err();
        assert_eq!(missing.code, "session/not-found");
        drop(dispatcher);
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
        let workspace_scope = workspace_id.clone();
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
        let before_the_session = invoke(
            &dispatcher,
            "workspaceFiles",
            "list",
            json!({"workspaceFileScopeId": format!("workspace:{workspace_scope}"), "path": "."}),
        )
        .await
        .expect("listing of a registered workspace");
        assert_eq!(before_the_session["entries"], listing["entries"]);
        invoke(
            &dispatcher,
            "workspaceFiles",
            "list",
            json!({"workspaceFileScopeId": "workspace:unknown", "path": "."}),
        )
        .await
        .expect_err("only registered workspaces are readable");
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
    async fn deleting_a_session_removes_its_log_subagents_and_workspace_entries() {
        let root = labeled_root("session-delete");
        let state = root.join("state");
        let workspace_path = root.join("workspace");
        std::fs::create_dir_all(&workspace_path).unwrap();
        let logs = |id: &str| {
            std::fs::read_dir(state.join("sessions"))
                .unwrap()
                .any(|project| project.unwrap().path().join(id).exists())
        };
        let backend = browse_backend(&state, None).await;
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        let created = invoke(
            &dispatcher,
            "workspace",
            "create",
            json!({"request": {"path": workspace_path.display().to_string()}}),
        )
        .await
        .unwrap();
        let workspace_id = created["workspace"]["workspaceId"].as_str().unwrap();
        for session_id in ["doomed", "kept"] {
            backend
                .session_create(SessionCreateRequest {
                    workspace_id: Some(workspace_id.into()),
                    cwd: None,
                    session_id: Some(session_id.into()),
                    agent_preset: None,
                })
                .await
                .unwrap();
            invoke(
                &dispatcher,
                "session",
                "rename",
                json!({"request": {"sessionId": session_id, "title": session_id}}),
            )
            .await
            .unwrap();
        }
        // One subagent and one fork: both name the deleted session as parent.
        let (parent, _) = backend.read_session("doomed").await.unwrap();
        for (id, origin) in [
            ("child", Some(dsh_core::session_header::SessionOrigin::Subagent)),
            ("fork", None),
        ] {
            let mut header = parent.clone();
            header.id = id.into();
            header.parent_session = Some("doomed".into());
            header.origin = origin;
            let handle = backend
                .persistence
                .create(header, Default::default())
                .await
                .unwrap();
            handle.flush().await.unwrap();
            handle.close().await.unwrap();
        }
        invoke(
            &dispatcher,
            "workspace",
            "pinSession",
            json!({"request": {"sessionId": "doomed"}}),
        )
        .await
        .unwrap();
        for id in ["doomed", "kept", "child", "fork"] {
            assert!(logs(id), "{id} should be stored");
        }

        let request = json!({"request": {"sessionId": "doomed"}});
        // Delete only trashes: the logs stay and the session leaves every list.
        let trashed = invoke(&dispatcher, "session", "delete", request.clone())
            .await
            .unwrap();
        assert_eq!(trashed, json!({"trashedSessionIds": ["doomed"]}));
        assert!(logs("doomed") && logs("child") && logs("fork"));
        let listed = backend.session_list().await.unwrap();
        let ids = listed["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["sessionId"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert!(!ids.contains(&"doomed") && !ids.contains(&"child"));
        assert!(ids.contains(&"kept") && ids.contains(&"fork"));
        let baseline = backend.baseline();
        assert_eq!(baseline.items[0].session_ids, ["kept"]);
        assert!(baseline.pinned_session_ids.is_empty());

        let unlisted = invoke(&dispatcher, "session", "purge", json!({"request": {"sessionId": "kept"}}))
            .await
            .unwrap_err();
        assert_eq!(unlisted.code, "session/not-trashed");

        let deleted = invoke(&dispatcher, "session", "purge", request.clone())
            .await
            .unwrap();
        assert_eq!(deleted, json!({"deletedSessionIds": ["child", "doomed"]}));
        assert!(!logs("doomed") && !logs("child"));
        assert!(logs("kept") && logs("fork"));
        assert!(backend.read_session("doomed").await.is_err());

        let again = invoke(&dispatcher, "session", "purge", request)
            .await
            .unwrap_err();
        assert_eq!(again.code, "session/not-trashed");

        // Many at once: a session outside the trash fails alone and the rest still go.
        invoke(
            &dispatcher,
            "session",
            "deleteMany",
            json!({"request": {"sessionIds": ["fork", "kept"]}}),
        )
        .await
        .unwrap();
        let many = invoke(
            &dispatcher,
            "session",
            "purgeMany",
            json!({"request": {"sessionIds": ["fork", "doomed", "kept"]}}),
        )
        .await
        .unwrap();
        assert_eq!(many["deleted"], json!(["fork", "kept"]));
        assert_eq!(many["deletedSessionIds"], json!(["fork", "kept"]));
        assert_eq!(many["failed"][0]["sessionId"], json!("doomed"));
        assert_eq!(many["failed"][0]["code"], json!("session/not-trashed"));
        assert!(!logs("kept") && !logs("fork"));

        backend.runtime.close_all().await.unwrap();
        drop((dispatcher, backend));
        let reopened = browse_backend(&state, None).await;
        assert!(reopened.baseline().items[0].session_ids.is_empty());
    }

    /// Two sessions in one workspace, created in order `first`, `second`.
    async fn trash_fixture(
        label: &str,
        retention_days: u32,
    ) -> (PathBuf, Arc<BrowserBackend>, TypertGatewayDispatcher) {
        let root = labeled_root(label);
        let workspace_path = root.join("workspace");
        std::fs::create_dir_all(&workspace_path).unwrap();
        let backend = BrowserBackend::open_with_options(
            &root.join("state"),
            BrowserBackendOptions {
                trash_retention_days: retention_days,
                attachment_sweep_grace: Duration::ZERO,
                ..BrowserBackendOptions::default()
            },
        )
        .await
        .unwrap();
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        let created = invoke(
            &dispatcher,
            "workspace",
            "create",
            json!({"request": {"path": workspace_path.display().to_string()}}),
        )
        .await
        .unwrap();
        let workspace_id = created["workspace"]["workspaceId"].as_str().unwrap();
        for session_id in ["first", "second", "third"] {
            backend
                .session_create(SessionCreateRequest {
                    workspace_id: Some(workspace_id.into()),
                    cwd: None,
                    session_id: Some(session_id.into()),
                    agent_preset: None,
                })
                .await
                .unwrap();
        }
        (root, backend, dispatcher)
    }

    #[tokio::test]
    async fn trash_hides_sessions_and_restore_keeps_workspace_order() {
        let (root, backend, dispatcher) = trash_fixture("session-trash-restore", 30).await;
        let order_before = backend.baseline().items[0].session_ids.clone();
        assert_eq!(order_before.len(), 3);
        let second = order_before[1].clone();
        invoke(&dispatcher, "session", "delete", json!({"request": {"sessionId": second}}))
            .await
            .unwrap();
        let hidden = backend.baseline().items[0].session_ids.clone();
        assert_eq!(hidden.len(), 2);
        assert!(!hidden.contains(&second));
        let list = invoke(&dispatcher, "session", "trashList", json!({}))
            .await
            .unwrap();
        assert_eq!(list["items"][0]["sessionId"], json!(second));
        assert_eq!(list["items"][0]["workspaceId"], json!(backend.baseline().items[0].workspace_id));
        assert_eq!(list["retentionDays"], json!(30));

        let restored = invoke(&dispatcher, "session", "restoreMany", json!({"request": {"sessionIds": [second, "missing"]}}))
            .await
            .unwrap();
        assert_eq!(restored["restored"], json!([second]));
        assert_eq!(restored["failed"][0]["code"], json!("session/not-trashed"));
        assert_eq!(backend.baseline().items[0].session_ids, order_before);
        let list = invoke(&dispatcher, "session", "trashList", json!({}))
            .await
            .unwrap();
        assert!(list["items"].as_array().unwrap().is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn expired_trash_is_purged_with_an_injected_clock() {
        let (root, backend, dispatcher) = trash_fixture("session-trash-expiry", 30).await;
        for id in ["first", "second"] {
            invoke(&dispatcher, "session", "delete", json!({"request": {"sessionId": id}}))
                .await
                .unwrap();
        }
        let now = now_ms();
        let day = 86_400_000;
        assert!(backend.purge_expired_trash(now + 29 * day).await.is_empty());
        let mut purged = backend.purge_expired_trash(now + 31 * day).await;
        purged.sort();
        assert_eq!(purged, ["first", "second"]);
        assert!(backend.read_session("first").await.is_err());
        assert!(backend.read_session("third").await.is_ok());
        assert!(backend.trash.list().is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Store a subagent log of `parent` the way the subagent runtime does.
    async fn store_child(backend: &BrowserBackend, parent: &str, id: &str) {
        let (header, _) = backend.read_session(parent).await.unwrap();
        let mut header = header.clone();
        header.id = id.into();
        header.parent_session = Some(parent.into());
        header.origin = Some(dsh_core::session_header::SessionOrigin::Subagent);
        let handle = backend.persistence.create(header, Default::default()).await.unwrap();
        handle.flush().await.unwrap();
        handle.close().await.unwrap();
    }

    #[tokio::test]
    async fn purge_removes_nested_subagents_with_their_parent() {
        let (root, backend, dispatcher) = trash_fixture("session-purge-tree", 30).await;
        store_child(&backend, "first", "child").await;
        store_child(&backend, "child", "grandchild").await;
        invoke(&dispatcher, "session", "delete", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        let purged = invoke(&dispatcher, "session", "purge", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        let mut ids = purged["deletedSessionIds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        ids.sort();
        assert_eq!(ids, ["child", "first", "grandchild"]);
        for id in ["first", "child", "grandchild"] {
            assert!(!backend.persistence.has_stored_jsonl(&id.into()).await.unwrap(), "{id} log");
        }
        assert!(!backend.trash.contains("first"));
        assert!(backend.read_session("second").await.is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn purge_waits_for_a_write_handle_that_is_still_closing() {
        use dsh_session_session_persistence::SessionAccess;
        let (root, backend, dispatcher) = trash_fixture("session-purge-busy", 30).await;
        invoke(&dispatcher, "session", "delete", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        // A writer that is still finishing when the purge starts.
        let writer = backend
            .persistence
            .open(&"first".into(), SessionAccess::Write)
            .await
            .unwrap();
        let closing = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            writer.close().await.unwrap();
        });
        invoke(&dispatcher, "session", "purge", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        closing.await.unwrap();
        assert!(!backend.persistence.has_stored_jsonl(&"first".into()).await.unwrap());
        assert!(!backend.trash.contains("first"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn purge_fails_and_keeps_the_trash_entry_while_a_writer_never_lets_go() {
        use dsh_session_session_persistence::SessionAccess;
        let (root, backend, dispatcher) = trash_fixture("session-purge-held", 30).await;
        invoke(&dispatcher, "workspace", "pinSession", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        invoke(&dispatcher, "session", "delete", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        let writer = backend
            .persistence
            .open(&"first".into(), SessionAccess::Write)
            .await
            .unwrap();
        let error = invoke(&dispatcher, "session", "purge", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap_err();
        assert_eq!(error.code, "session/delete-failed");
        assert!(backend.trash.contains("first"), "a failed purge stays retryable");
        assert!(backend.persistence.has_stored_jsonl(&"first".into()).await.unwrap());
        assert!(backend.workspace.pinned_session_ids().iter().any(|id| id.as_str() == "first"));
        assert!(backend.workspace.list().iter().any(|w| w.session_ids().iter().any(|m| m.as_str() == "first")));
        writer.close().await.unwrap();
        invoke(&dispatcher, "session", "purge", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        assert!(!backend.trash.contains("first"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn purge_finishes_a_purge_interrupted_after_the_log_was_removed() {
        let (root, backend, dispatcher) = trash_fixture("session-purge-resume", 30).await;
        invoke(&dispatcher, "workspace", "pinSession", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        invoke(&dispatcher, "session", "delete", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        // The previous attempt removed the log and stopped there.
        backend.persistence.delete_session(&"first".into()).await.unwrap();
        invoke(&dispatcher, "session", "purge", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        assert!(!backend.trash.contains("first"));
        assert!(!backend.workspace.pinned_session_ids().iter().any(|id| id.as_str() == "first"));
        assert!(!backend.workspace.list().iter().any(|w| w.session_ids().iter().any(|m| m.as_str() == "first")));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn trashed_sessions_and_their_subagents_refuse_writes() {
        let (root, backend, dispatcher) = trash_fixture("session-trash-refuse", 30).await;
        store_child(&backend, "first", "child").await;
        invoke(&dispatcher, "session", "delete", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        for id in ["first", "child"] {
            let error = backend.refuse_trashed(id).await.unwrap_err();
            assert_eq!(error.code, "session/trashed", "{id}");
        }
        assert!(backend.refuse_trashed("second").await.is_ok());
        let error = invoke(
            &dispatcher,
            "session",
            "fork",
            json!({"request": {"sessionId": "first"}}),
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, "session/trashed");
        invoke(&dispatcher, "session", "restore", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        assert!(backend.refuse_trashed("child").await.is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn purging_a_session_removes_it_from_every_session_keyed_store() {
        struct RecordingSpill(SyncMutex<Vec<String>>);
        #[async_trait::async_trait]
        impl dsh_spill_spill::units::u029b::SpillStore for RecordingSpill {
            async fn save_text(
                &self,
                _input: dsh_spill_spill::units::u029b::SaveTextSpill,
            ) -> std::io::Result<dsh_spill_spill::units::u029b::SpillRef> {
                Err(std::io::Error::other("unused"))
            }
            async fn purge_session(&self, session_id: &str) -> std::io::Result<()> {
                self.0.lock().unwrap().push(session_id.to_owned());
                Ok(())
            }
        }
        let (root, backend, dispatcher) = trash_fixture("session-trash-stores", 30).await;
        let spill = Arc::new(RecordingSpill(SyncMutex::new(Vec::new())));
        *backend.spill.lock().unwrap() = Some(spill.clone());
        invoke(&dispatcher, "workspace", "pinSession", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        invoke(
            &dispatcher,
            "workspace",
            "archiveSession",
            json!({"request": {"sessionId": "second"}}),
        )
        .await
        .unwrap();
        for id in ["first", "second"] {
            invoke(&dispatcher, "session", "delete", json!({"request": {"sessionId": id}}))
                .await
                .unwrap();
        }
        invoke(
            &dispatcher,
            "session",
            "purgeMany",
            json!({"request": {"sessionIds": ["first", "second"]}}),
        )
        .await
        .unwrap();
        for id in ["first", "second"] {
            assert!(backend.read_session(id).await.is_err(), "{id} log");
            assert!(!backend.trash.contains(id), "{id} trash");
            assert!(
                !backend.workspace.pinned_session_ids().iter().any(|p| p.as_str() == id),
                "{id} pinned"
            );
            assert!(
                !backend.workspace.archived_session_ids().iter().any(|p| p.as_str() == id),
                "{id} archived"
            );
            assert!(
                !backend.workspace.list().iter().any(|w| w.session_ids().iter().any(|m| m.as_str() == id)),
                "{id} workspace order"
            );
            assert!(!backend.session_cwds.lock().unwrap().contains_key(id), "{id} cwd");
            assert!(backend.terminals.list(&id.to_owned()).is_empty(), "{id} terminals");
        }
        assert_eq!(*spill.0.lock().unwrap(), ["first", "second"]);
        assert_eq!(backend.baseline().items[0].session_ids, ["third"]);
        assert!(backend.read_session("third").await.is_ok(), "other sessions stay");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn purge_removes_orphaned_attachments_but_keeps_ones_a_fork_still_references() {
        let (root, backend, dispatcher) = trash_fixture("session-trash-attachments", 30).await;
        let objects = root.join("state/attachments/v1/objects");
        let digest = |seed: char| std::iter::repeat_n(seed, 64).collect::<String>();
        let object = |seed: char| {
            let digest = digest(seed);
            let path = objects.join(&digest[..2]).join(&digest);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"image").unwrap();
            path
        };
        let (shared, only_first, orphan) = (object('a'), object('b'), object('c'));
        let reference = |seed: char| {
            event(
                "session/title",
                0,
                json!({"title": "with image", "attachmentId": format!("sha256:{}", digest(seed))}),
            )
            .unwrap()
        };
        // `second` is a fork of `first`: both reference the shared object.
        backend
            .append_events("first", vec![reference('a'), reference('b')])
            .await
            .unwrap();
        backend.append_events("second", vec![reference('a')]).await.unwrap();

        // Nothing is purged yet, but the sweep already removes the orphan.
        backend.sweep_attachments().await;
        assert!(shared.exists() && only_first.exists() && !orphan.exists());

        // Trashed sessions still count as references.
        invoke(&dispatcher, "session", "delete", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        backend.sweep_attachments().await;
        assert!(shared.exists() && only_first.exists());

        invoke(&dispatcher, "session", "purge", json!({"request": {"sessionId": "first"}}))
            .await
            .unwrap();
        assert!(shared.exists(), "the fork still references the shared image");
        assert!(!only_first.exists(), "no log references it any more");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn trash_retention_is_validated_when_opening() {
        let root = labeled_root("session-trash-config");
        let error = BrowserBackend::open_with_options(
            &root.join("state"),
            BrowserBackendOptions {
                trash_retention_days: 0,
                ..BrowserBackendOptions::default()
            },
        )
        .await
        .err()
        .expect("zero days is refused");
        assert!(error.contains("trashRetentionDays"), "{error}");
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

        fn configured_models(
            &self,
            provider: &str,
        ) -> Result<
            Vec<dsh_llm_llm::units::u085b::types::LlmModelInfo>,
            dsh_llm_llm::units::u085c::error::LlmError,
        > {
            Ok(vec![dsh_llm_llm::units::u085b::types::LlmModelInfo {
                provider: provider.to_owned(),
                id: "unlisted-model".into(),
                name: "Unlisted model".into(),
                description: None,
                input_modalities: None,
                badge: None,
            }])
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
            options: dsh_llm_llm::units::u085b::types::GenerateOptions,
        ) -> dsh_llm_llm::units::u085c::runtime::LlmStream {
            use dsh_llm_llm::units::u085b::types::{ContentBlock, FinishReason, StreamChunk};

            assert_eq!(options.provider, "fixture");
            assert_eq!(options.model, "fixture-model");
            Box::pin(dsh_prelude::futures::stream::iter([
                Ok(StreamChunk::BlockStart {
                    index: 0.0,
                    block_type: "reasoning".into(),
                }),
                Ok(StreamChunk::ReasoningDelta {
                    index: 0.0,
                    text: "reasoning fixture".into(),
                }),
                Ok(StreamChunk::BlockEnd {
                    index: 0.0,
                    block: ContentBlock::Reasoning {
                        text: "reasoning fixture".into(),
                        extra: Default::default(),
                    },
                }),
                Ok(StreamChunk::Finish {
                    reason: FinishReason::Stop,
                    replay_state: None,
                }),
            ]))
        }
    }

    #[tokio::test]
    async fn model_catalog_exposes_the_browser_hosts_executable_route() {
        let root = labeled_root("model-catalog-browser-route");
        let backend = browse_backend(&root.join("state"), None).await;
        let route = backend.default_model.clone();
        let dispatcher = compose_dispatcher_with_backend(backend);
        let catalog = invoke(&dispatcher, "session", "modelCatalog", json!({}))
            .await
            .expect("the production browser catalog succeeds");

        assert_eq!(catalog["default"]["provider"], json!(route.provider));
        assert_eq!(catalog["default"]["model"], json!(route.model));
        assert_eq!(catalog["routableProviders"], json!([route.provider]));
        assert_eq!(catalog["groups"][0]["models"][0]["id"], json!(route.model));
        assert_eq!(catalog["failures"], json!([]));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn model_catalog_admits_executable_fallback_when_profile_catalog_is_empty() {
        let root = labeled_root("model-catalog-profile-fallback");
        let state = root.join("state");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(
            state.join(".credentials.yaml"),
            "version: 1\nrefs:\n  NVIDIA_NIM_API_KEY: test-key\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                state.join(".credentials.yaml"),
                std::fs::Permissions::from_mode(0o600),
            )
            .unwrap();
        }
        let backend = BrowserBackend::open_with_options(
            &state,
            BrowserBackendOptions {
                profile_llm: Some(Arc::new(LlmRuntime::new())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let route = backend.default_model.clone();
        let dispatcher = compose_dispatcher_with_backend(backend);
        let catalog = invoke(&dispatcher, "session", "modelCatalog", json!({}))
            .await
            .expect("profile-backed browser catalog succeeds");
        assert_eq!(
            catalog["routableProviders"],
            json!([route.provider.clone()])
        );
        assert_eq!(
            catalog["groups"][0]["models"][0]["id"],
            json!(route.model.clone())
        );

        let session = invoke(
            &dispatcher,
            "session",
            "create",
            json!({"request": {"cwd": root.display().to_string()}}),
        )
        .await
        .expect("session creates");
        let session_id = session["sessionId"].as_str().expect("session id");
        let selected = invoke(
            &dispatcher,
            "session",
            "selectModel",
            json!({"request": {
                "sessionId": session_id,
                "provider": route.provider,
                "model": route.model,
            }}),
        )
        .await
        .expect("the executable fallback selection is admitted");
        assert_eq!(selected["selected"]["provider"], json!("nvidia-nim"));
        assert_eq!(
            selected["selected"]["model"],
            json!("nvidia/nemotron-3.5-bolt-e4b")
        );

        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn model_catalog_reads_live_default_and_projects_real_provider_data() {
        let root = labeled_root("model-catalog-live-default");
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
        let backend = BrowserBackend::open_with_options(
            &root.join("state"),
            BrowserBackendOptions {
                profile_llm: Some(llm),
                profile_default_model: Some(default_model.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let dispatcher = compose_dispatcher_with_backend(backend);

        let first = invoke(&dispatcher, "session", "modelCatalog", json!({}))
            .await
            .expect("first catalog succeeds");
        assert_eq!(first["default"]["model"], json!("alpha"));
        // A profile that declares its default model owns the catalog, so the
        // executable fallback route stays out of it.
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
        let configured = invoke(
            &dispatcher,
            "llm",
            "listConfiguredModels",
            json!({"provider": "fixture"}),
        )
        .await
        .expect("the editor can read configured models independently of discovery");
        assert_eq!(configured[0]["id"], json!("unlisted-model"));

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
    async fn catalog_selection_routes_the_live_agent_and_persisted_request() {
        let root = labeled_root("model-catalog-turn");
        let llm = Arc::new(LlmRuntime::new());
        let _adapter = llm
            .register_adapter(&["fixture".into()], Arc::new(CatalogAdapter))
            .unwrap();
        let default = dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig::new(
            "fixture", "alpha", None, None,
        )
        .unwrap();
        let backend = BrowserBackend::open_with_options(
            &root.join("state"),
            BrowserBackendOptions {
                profile_llm: Some(llm),
                profile_default_model: Some(Arc::new(default)),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let dispatcher = compose_dispatcher_with_backend(backend.clone());
        let session = invoke(
            &dispatcher,
            "session",
            "create",
            json!({
                "request": {"cwd": root.display().to_string()},
            }),
        )
        .await
        .unwrap();
        let session_id = session["sessionId"].as_str().unwrap();
        let agent = CommandAgentResolver::resolve_agent(&backend.agent_host, session_id)
            .await
            .unwrap();
        let projection = || async {
            backend
                .session_projections(SessionProjectionsRequest {
                    session_id: session_id.into(),
                })
                .await
                .unwrap()["values"]["modelSelection"]
                .clone()
        };
        let catalog = invoke(&dispatcher, "session", "modelCatalog", json!({}))
            .await
            .unwrap();
        assert_eq!(
            agent.current_model().unwrap().model,
            catalog["default"]["model"]
        );
        let selection = invoke(
            &dispatcher,
            "session",
            "selectModel",
            json!({
                "request": {
                    "sessionId": session_id,
                    "provider": "fixture",
                    "model": "fixture-model",
                }
            }),
        )
        .await
        .unwrap();
        assert_eq!(projection().await["next"], selection["selected"]);

        backend
            .session_prompt(
                SessionPromptRequest {
                    request_id: "request-model-selection".into(),
                    session_id: session_id.into(),
                    mode: dsh_api_session_controller::units::u003::wire::PromptMode::Queue,
                    content: vec![
                        dsh_api_session_controller::units::u003::wire::PromptContentPart::Text {
                            text: "Use the selected model.".into(),
                        },
                    ],
                    client_time_zone: None,
                },
                None,
            )
            .await
            .unwrap();
        let events = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let (_, events) = backend.read_session(session_id).await.unwrap();
                if events.iter().any(|event| event.kind == "turn/end") {
                    break events;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("turn settled");
        let context = events
            .iter()
            .find(|event| event.kind == "request/context")
            .unwrap();
        assert_eq!(context.data["provider"], selection["selected"]["provider"]);
        assert_eq!(context.data["model"], selection["selected"]["model"]);
        assert!(events.iter().any(|event| event.kind == "assistant/message"
            && event.data["message"]["content"][0]["text"] == "reasoning fixture"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn discover_models_bridges_cancellation_and_uses_oracle_error_details() {
        let root = labeled_root("model-catalog-discovery");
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
        let backend = BrowserBackend::open_with_options(
            &root.join("state"),
            BrowserBackendOptions {
                profile_llm: Some(llm),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let dispatcher = compose_dispatcher_with_backend(backend);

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
        let session_id = created["sessionId"]
            .as_str()
            .expect("session id")
            .to_owned();
        let dispatcher = compose_dispatcher_with_backend(backend);
        let call =
            |method: &str, args: Value| remote_namespace_request("workspaceFiles", method, args);

        // The defect: every workspaceFiles endpoint used to fail resolution
        // with `no active Remote method exports this endpoint`.
        let listing = dispatcher
            .invoke(call(
                "list",
                json!({"workspaceFileScopeId": session_id, "path": ""}),
            ))
            .await
            .expect("workspaceFiles/list dispatches");
        let names: Vec<&str> = listing["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .filter_map(|entry| entry["name"].as_str())
            .collect();
        assert!(
            names.contains(&"alpha.txt"),
            "root listing contains alpha.txt: {names:?}"
        );
        assert!(
            names.contains(&"sub"),
            "root listing contains sub: {names:?}"
        );
        assert_eq!(listing["truncated"], json!(false));

        let nested = dispatcher
            .invoke(call(
                "list",
                json!({"workspaceFileScopeId": session_id, "path": "sub"}),
            ))
            .await
            .expect("workspaceFiles/list sub dispatches");
        assert_eq!(nested["path"], json!("sub"));
        assert_eq!(nested["entries"][0]["name"], json!("beta.txt"));

        // Directory observations stay workspace-scoped.
        let escape = dispatcher
            .invoke(call(
                "list",
                json!({"workspaceFileScopeId": session_id, "path": ".."}),
            ))
            .await
            .expect_err("workspaceFiles/list refuses workspace escape");
        assert_eq!(escape.code, "workspace-file/outside-workspace");

        let page = dispatcher
            .invoke(call(
                "read",
                json!({"workspaceFileScopeId": session_id, "path": "alpha.txt", "range": {"offset": 2, "limit": 1}}),
            ))
            .await
            .expect("workspaceFiles/read dispatches");
        assert_eq!(page["text"], json!("second"));
        assert_eq!(page["lines"], json!(1));
        assert_eq!(page["eof"], json!(false));
        assert!(page["version"].is_string());

        let complete = dispatcher
            .invoke(call(
                "read",
                json!({"workspaceFileScopeId": session_id, "path": "alpha.txt"}),
            ))
            .await
            .expect("workspaceFiles/read whole file");
        assert_eq!(complete["text"], json!("first\nsecond\nthird"));
        assert_eq!(complete["eof"], json!(true));

        let stat = dispatcher
            .invoke(call(
                "stat",
                json!({"workspaceFileScopeId": session_id, "path": "alpha.txt"}),
            ))
            .await
            .expect("workspaceFiles/stat dispatches");
        assert_eq!(stat["bytes"], json!(19));
        assert!(stat["version"].is_string());

        let window = dispatcher
            .invoke(call(
                "readBytes",
                json!({"workspaceFileScopeId": session_id, "path": "alpha.txt", "options": {"range": {"offset": 0, "length": 3}}}),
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
                json!({"workspaceFileScopeId": session_id, "request": {"query": "alpha"}}),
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
                    panic!(
                        "packaged ripgrep search must succeed when the sidecar is installed: {error:?}"
                    );
                }
                assert_eq!(error.code, "workspace-file/search-failed");
            }
        }

        // The changes stream reports ready, then a versioned change frame for a
        // live invalidation of the watched file.
        let mut stream = dispatcher
            .stream(
                call(
                    "changes",
                    json!({"workspaceFileScopeId": session_id, "path": "alpha.txt"}),
                ),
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
        std::fs::write(
            workspace.join("alpha.txt"),
            "first\nsecond\nthird\nchanged\n",
        )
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
        let session_id = created["sessionId"]
            .as_str()
            .expect("session id")
            .to_owned();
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
        let launch = runtime
            .entry_url("http://127.0.0.1:3080")
            .expect("entry url")
            .url;
        let launch = url::Url::parse(&launch).expect("launch url");
        let token = launch
            .query_pairs()
            .find(|(name, _)| name == "token")
            .map(|(_, value)| value.into_owned())
            .expect("launch token");
        let admission =
            crate::webhost::admission::AdmissionController::from_runtime(&config, runtime);
        let state =
            crate::webhost::WebHostState::with_admission(config, Some(gateway), Some(admission))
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
                "workspaceFileScopeId": session_id,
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
        let body = to_bytes(response.into_body(), 16 * 1024)
            .await
            .expect("rpc body");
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
            entries
                .iter()
                .any(|entry| entry["name"] == json!("alpha.txt")),
            "listing must contain the fixture file: {entries:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

fn register_plugin_market(dispatcher: &mut TypertGatewayDispatcher, backend: &Arc<BrowserBackend>) {
    const METHODS: [(&str, &[&str]); 4] = [
        ("listIndexes", &[]),
        ("setIndexes", &["urls"]),
        ("search", &["url", "query"]),
        (
            "readEntryDetail",
            &["url", "name", "version", "language", "options"],
        ),
    ];
    for (method, params) in METHODS {
        let backend = backend.clone();
        register_unary(
            dispatcher,
            "pluginMarket",
            method,
            params.to_vec(),
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    require_plugin_market_owner(&invocation)?;
                    let manager = backend.plugin_manager().ok_or_else(|| {
                        failure(
                            "gateway/endpoint-unavailable",
                            "plugin management is unavailable",
                        )
                    })?;
                    let manager = backend
                        .plugin_management
                        .as_ref()
                        .map_or(manager.as_ref(), |management| management.manager());
                    let value = backend
                        .plugin_market
                        .invoke(method, named_arguments(params, args), manager)
                        .await?;
                    if method == "setIndexes"
                        && let Err(error) = backend.emit_host_event("plugin-market/changed", vec![])
                    {
                        tracing::warn!(%error, "could not publish plugin market change");
                    }
                    Ok(value)
                })
            }),
        );
    }
    let probe_backend = backend.clone();
    register_unary(
        dispatcher,
        "pluginRegistryProbe",
        "fastest",
        vec![],
        Arc::new(move |_, invocation| {
            let backend = probe_backend.clone();
            Box::pin(async move {
                require_plugin_market_owner(&invocation)?;
                backend.plugin_market.fastest_registry().await
            })
        }),
    );
    let backend = backend.clone();
    register_unary(
        dispatcher,
        "promptSuggestion",
        "latest",
        vec!["sessionId"],
        Arc::new(move |args, _| {
            let backend = backend.clone();
            Box::pin(async move {
                let id = args
                    .first()
                    .and_then(Value::as_str)
                    .ok_or_else(|| bad_request("expected session id"))?;
                Ok(match backend.prompt_suggestions.latest(id) {
                    Some(suggestion) => json!({
                        "sessionId": suggestion.session_id,
                        "turn": suggestion.turn,
                        "text": suggestion.text,
                    }),
                    None => Value::Null,
                })
            })
        }),
    );
}

fn require_plugin_market_owner(invocation: &GatewayInvocation) -> Result<(), RemoteFailure> {
    if invocation.peer.principal.kind == dsh_api_gateway::units::u001::types::PrincipalKind::Owner {
        Ok(())
    } else {
        Err(failure(
            "plugin-market/owner-required",
            "Only the host owner can access plugin sources.",
        ))
    }
}

/// Register the experimental `speech/*` Remote methods. Every method refuses
/// while the profile does not select the voice-input bundle, so clients treat
/// the namespace as absent.
fn register_speech(dispatcher: &mut TypertGatewayDispatcher, backend: &Arc<BrowserBackend>) {
    use dsh_experimental_client_ui_voice_input::units::u077a::types::{
        SpeechSelectionPatch, TranscriptionRequest,
    };
    let host = backend.speech.clone();
    let gate = {
        let backend = backend.clone();
        Arc::new(move || {
            if crate::plugin_inventory::bundle_enabled(
                &backend.inventory_profile_dir(),
                crate::speech::VOICE_INPUT_BUNDLE,
            ) {
                Ok(())
            } else {
                Err(failure(
                    "gateway/endpoint-unavailable",
                    "the voice-input bundle is not enabled",
                ))
            }
        })
    };
    let speech_failure = |error: crate::speech::SpeechFailure| {
        failure(error.code, error.message)
    };
    register_stream(dispatcher, "speech", "follow", vec![], {
        let (host, gate) = (host.clone(), gate.clone());
        Arc::new(move |_args, _invocation| {
            let (host, gate) = (host.clone(), gate.clone());
            Box::pin(async move {
                gate()?;
                let mut receiver = host.follow();
                Ok(stream! {
                    loop {
                        let catalog = receiver.borrow_and_update().clone();
                        yield Ok(Some(serde_json::to_value(catalog).unwrap_or(Value::Null)));
                        if receiver.changed().await.is_err() {
                            break;
                        }
                    }
                }
                .boxed())
            })
        })
    });
    register_unary_required(dispatcher, "speech", "transcribe", vec!["request"], {
        let (host, gate) = (host.clone(), gate.clone());
        Arc::new(move |args, _invocation| {
            let (host, gate) = (host.clone(), gate.clone());
            Box::pin(async move {
                gate()?;
                let request: TranscriptionRequest = decode(&args, 0, "speech/transcribe request")?;
                let transcript = host.transcribe(&request).await.map_err(speech_failure)?;
                Ok(serde_json::json!({
                    "text": transcript.text,
                    "audioSeconds": transcript.audio_seconds,
                    "inferenceSeconds": transcript.inference_seconds,
                }))
            })
        })
    });
    register_unary_required(dispatcher, "speech", "configure", vec!["patch"], {
        let (host, gate) = (host.clone(), gate.clone());
        Arc::new(move |args, _invocation| {
            let (host, gate) = (host.clone(), gate.clone());
            Box::pin(async move {
                gate()?;
                let patch: SpeechSelectionPatch = decode(&args, 0, "speech/configure patch")?;
                host.configure(patch)
                    .map(|()| Value::Null)
                    .map_err(speech_failure)
            })
        })
    });
    register_unary_required(dispatcher, "speech", "prepare", vec!["providerId", "options"], {
        let (host, gate) = (host.clone(), gate.clone());
        Arc::new(move |_args, _invocation| {
            let (host, gate) = (host.clone(), gate.clone());
            Box::pin(async move {
                gate()?;
                host.prepare();
                Ok(Value::Null)
            })
        })
    });
    register_unary_required(dispatcher, "speech", "cancelPreparation", vec!["providerId"], {
        let (host, gate) = (host.clone(), gate.clone());
        Arc::new(move |_args, _invocation| {
            let (host, gate) = (host.clone(), gate.clone());
            Box::pin(async move {
                gate()?;
                host.cancel_preparation();
                Ok(Value::Null)
            })
        })
    });
}

/// A list row's recency: its creation or its latest human prompt, whichever
/// is later, as the oracle `sessionListMetadata` folds `lastPromptAt`.
fn list_updated_at(created_at: i64, events: &[EventEnvelope]) -> i64 {
    events
        .iter()
        .rev()
        .find(|event| {
            event.kind == "user/message"
                && event
                    .data
                    .get("source")
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str)
                    == Some("user")
        })
        .map_or(created_at, |event| created_at.max(event.time))

}
