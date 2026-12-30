//! Browser Host Schedule composition and Remote endpoint adapters.
//!
//! The management semantics, validation, timing arithmetic, delivery runtime,
//! and durable row schema live in `dsh-schedule-schedule`. This module owns
//! only the browser-host seams: Session activation/creation, Workspace and
//! title integration, JSON-domain persistence, host-event publication, and
//! exact Remote failure translation.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as SyncMutex};

use async_trait::async_trait;
use serde_json::{Value, json};

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_gateway::units::u001::types::CancelToken;
use dsh_api_session_controller::units::u002::commands::CommandAgentResolver;
use dsh_api_session_controller::units::u002::live::LiveAgentHost;
use dsh_api_session_controller::units::u003::host::SessionCommandPort;
use dsh_api_session_controller::units::u003::wire::SessionCreateRequest;
use dsh_core::ids::SessionId as CoreSessionId;
use dsh_core_agent::units::u031b::AgentRuntimeStatus;
use dsh_core_agent::{Agent, UserMessage};
use dsh_schedule_schedule::units::u024b::{
    DomainScheduleStore, MemoryScheduleStore, ScheduleAgent, ScheduleCancellation,
    ScheduleHostFacade, ScheduleMessage, ScheduleRuntimeError, ScheduleService, ScheduleServiceError, ScheduleStore,
    ScheduleTask, schedule_domain_spec,
};
use dsh_schedule_schedule::units::u024c::types::{
    ScheduleConfig, ScheduleCreateRequest as ScheduleCreateInput, ScheduleDeliveryHistoryRequest,
    ScheduleEditRequest, ScheduleListRequest, ScheduleRunRequest, ScheduleSessionCreateSpec,
    ScheduleViewRequest,
};
use dsh_session_session_persistence::SessionPersistenceRuntime;
use dsh_session_session_title::units::u037c::{
    LiveTitleSession, SessionTitleService, TitleSession,
};
use dsh_storage_storage::units::u034c::{BackendRegistration, Storage};
use dsh_storage_storage_domain::units::u032c::{Config as StorageDomainConfig, DomainFacility};
use dsh_storage_storage_json::units::u029b::{Config as JsonStorageConfig, JsonStorageBackend};
use dsh_workspace_workspace::units::u036b::{
    MemorySessionCatalog, SessionCatalog, WorkspaceRegistry,
};

use crate::backend::WebHostEventBus;

mod plugin_host;

pub use plugin_host::ScheduleRow;
pub(crate) use plugin_host::TaskAlarm;

fn failure(code: &str, message: impl Into<String>) -> RemoteFailure {
    RemoteFailure::new(code, message.into())
}

fn input_failure(
    error: &dsh_schedule_schedule::units::u024c::types::ScheduleInputError,
) -> RemoteFailure {
    let mut details = serde_json::Map::new();
    details.insert("code".into(), json!(error.code.as_str()));
    RemoteFailure::with_details("schedule/input-invalid", error.message.clone(), details)
}

fn runtime_failure(error: &ScheduleRuntimeError) -> RemoteFailure {
    match error {
        ScheduleRuntimeError::Input(input) => input_failure(input),
        ScheduleRuntimeError::TargetArchived { session_id } => {
            let mut details = serde_json::Map::new();
            details.insert("sessionId".into(), json!(session_id));
            RemoteFailure::with_details(
                "schedule/target-archived",
                format!("Session {session_id} is archived"),
                details,
            )
        }
        ScheduleRuntimeError::SessionNotFound { session_id } => {
            let mut details = serde_json::Map::new();
            details.insert("sessionId".into(), json!(session_id));
            RemoteFailure::with_details(
                "session/not-found",
                format!("session \"{session_id}\" not found"),
                details,
            )
        }
        ScheduleRuntimeError::Cancelled => {
            failure("gateway/cancelled", "schedule operation was cancelled")
        }
        other => failure("gateway/internal", other.to_string()),
    }
}

pub(crate) fn service_failure(error: ScheduleServiceError) -> RemoteFailure {
    match error {
        ScheduleServiceError::Input(input) => input_failure(&input),
        ScheduleServiceError::Runtime(runtime) => runtime_failure(&runtime),
        ScheduleServiceError::Stopping => {
            failure("gateway/internal", "Schedule service is stopping")
        }
        other => failure("gateway/internal", other.to_string()),
    }
}

pub(crate) fn schedule_cancellation(token: &CancelToken) -> ScheduleCancellation {
    let flag = Arc::new(AtomicBool::new(token.is_cancelled()));
    if !token.is_cancelled() {
        let waiting = token.clone();
        let forwarded = flag.clone();
        tokio::spawn(async move {
            waiting.wait().await;
            forwarded.store(true, Ordering::SeqCst);
        });
    }
    ScheduleCancellation::new(flag)
}

fn message_text(value: &Value) -> String {
    value
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

fn schedule_user_message(message: &ScheduleMessage) -> UserMessage {
    UserMessage::from_value(json!({
        "id": message.id,
        "role": "user",
        "content": [{ "type": "text", "text": message.text }],
        "source": { "kind": "schedule" },
    }))
    .expect("schedule messages always carry string identities")
}

/// Exact live-Agent adapter consumed by the schedule runtime. Inbox mutation
/// methods on the core Agent already publish their durable splice before they
/// return; the trait is synchronous because the oracle operations are
/// synchronous apart from the subsequent persistence barrier.
struct WebScheduleAgent {
    agent: Arc<Agent>,
}

impl WebScheduleAgent {
    fn locate(&self, message_id: &str) -> Option<UserMessage> {
        let inbox = self.agent.inbox_state();
        inbox
            .next_turn
            .iter()
            .chain(inbox.next_step.iter())
            .find(|message| message.id() == message_id)
            .cloned()
    }
}

impl ScheduleAgent for WebScheduleAgent {
    fn session_id(&self) -> String {
        self.agent.id().as_str().to_owned()
    }

    fn is_idle(&self) -> bool {
        self.agent.status() == AgentRuntimeStatus::Idle
    }

    fn inbox_contains(&self, message_id: &str) -> bool {
        self.locate(message_id).is_some()
    }

    fn inbox_message(&self, message_id: &str) -> Option<ScheduleMessage> {
        self.locate(message_id).map(|message| {
            let value = message.into_value();
            ScheduleMessage {
                id: message_id.to_owned(),
                text: message_text(&value),
            }
        })
    }

    fn inbox_remove(&self, message_id: &str) {
        let _ = self.agent.remove_inbox_message(message_id);
    }

    fn followup(&self, message: ScheduleMessage) {
        let _ = self.agent.followup(schedule_user_message(&message));
    }

    fn inject(&self, message: ScheduleMessage) {
        let _ = self.agent.inject(schedule_user_message(&message));
    }

    fn when_idle(&self) -> dsh_schedule_schedule::units::u024b::BoxVoidFuture {
        let agent = self.agent.clone();
        Box::pin(async move {
            agent.when_idle().await;
        })
    }
}

/// Browser composition of the oracle's Host facade: Web Session activation,
/// explicit-id creation through the real Session command port, Workspace
/// attachment, title service integration, archive inspection, and forwarded
/// `schedule/changed` host events.
pub(crate) struct WebScheduleHostFacade {
    agent_host: LiveAgentHost,
    commands: Arc<dyn SessionCommandPort>,
    workspace: WorkspaceRegistry,
    persistence: SessionPersistenceRuntime,
    catalog: Arc<MemorySessionCatalog>,
    stored_delegation_depths: HashMap<String, u32>,
    titles: Arc<SessionTitleService>,
    event_bus: SyncMutex<Option<Arc<WebHostEventBus>>>,
    /// The plugin host's scheduler over the same tasks, if there is one.
    row: Option<ScheduleRow>,
}

impl WebScheduleHostFacade {
    pub(crate) fn new(
        agent_host: LiveAgentHost,
        commands: Arc<dyn SessionCommandPort>,
        workspace: WorkspaceRegistry,
        persistence: SessionPersistenceRuntime,
        catalog: Arc<MemorySessionCatalog>,
        stored_headers: &[dsh_workspace_workspace::units::u036b::SessionHeader],
        titles: Arc<SessionTitleService>,
        row: Option<ScheduleRow>,
    ) -> Self {
        Self {
            agent_host,
            commands,
            workspace,
            persistence,
            catalog,
            stored_delegation_depths: stored_headers
                .iter()
                .map(|header| {
                    (
                        header.id.as_str().to_owned(),
                        u32::try_from(header.delegation_depth.unwrap_or(0)).unwrap_or(u32::MAX),
                    )
                })
                .collect(),
            titles,
            event_bus: SyncMutex::new(None),
            row,
        }
    }

    pub(crate) fn install_event_bus(&self, bus: Arc<WebHostEventBus>) {
        *self.event_bus.lock().expect("schedule event bus poisoned") = Some(bus);
    }

    fn concrete_agent(&self, session_id: &str) -> Option<Arc<Agent>> {
        self.agent_host
            .live_registry()
            .get(&CoreSessionId::from(session_id))
    }

    fn title_session(agent: &Arc<Agent>) -> Arc<dyn TitleSession> {
        LiveTitleSession::new(agent.clone()).into_facade()
    }
}

#[async_trait]
impl ScheduleHostFacade for WebScheduleHostFacade {
    async fn activate(
        &self,
        session_id: &str,
    ) -> Result<Arc<dyn ScheduleAgent>, ScheduleRuntimeError> {
        self.agent_host
            .resolve_agent(session_id)
            .await
            .map_err(|error| {
                if error.code == "session/not-found" {
                    ScheduleRuntimeError::SessionNotFound {
                        session_id: session_id.to_owned(),
                    }
                } else {
                    ScheduleRuntimeError::Host(error.message)
                }
            })?;
        let Some(agent) = self.concrete_agent(session_id) else {
            return Err(ScheduleRuntimeError::Host(format!(
                "activated agent \"{session_id}\" is missing from the live registry"
            )));
        };
        Ok(Arc::new(WebScheduleAgent { agent }))
    }

    async fn create_session(
        &self,
        session_id: &str,
        create: &ScheduleSessionCreateSpec,
    ) -> Result<(), ScheduleRuntimeError> {
        self.commands
            .create(SessionCreateRequest {
                workspace_id: None,
                cwd: create.cwd.clone(),
                session_id: Some(session_id.into()),
                agent_preset: create.agent_preset.clone(),
            })
            .await
            .map(|_| ())
            .map_err(|error| {
                if error.code == "session/not-found" {
                    ScheduleRuntimeError::SessionNotFound {
                        session_id: session_id.to_owned(),
                    }
                } else {
                    ScheduleRuntimeError::Host(error.message)
                }
            })
    }

    fn live_agent(&self, session_id: &str) -> Option<Arc<dyn ScheduleAgent>> {
        self.concrete_agent(session_id)
            .map(|agent| Arc::new(WebScheduleAgent { agent }) as Arc<dyn ScheduleAgent>)
    }

    fn live_delegation_depth(&self, session_id: &str) -> u32 {
        self.concrete_agent(session_id)
            .and_then(|agent| agent.header().delegation_depth)
            .map(|depth| u32::try_from(depth).unwrap_or(u32::MAX))
            .unwrap_or(0)
    }

    fn stored_delegation_depth(&self, session_id: &str) -> Result<Option<u32>, String> {
        if let Some(header) =
            self.catalog
                .live_header(&dsh_workspace_workspace::units::u036b::SessionId::new(
                    session_id.to_owned(),
                ))
        {
            return Ok(Some(
                u32::try_from(header.delegation_depth.unwrap_or(0)).unwrap_or(u32::MAX),
            ));
        }
        Ok(self.stored_delegation_depths.get(session_id).copied())
    }

    fn can_create_sessions(&self) -> bool {
        true
    }

    fn archived(&self, session_id: &str) -> bool {
        self.workspace
            .archived_session_ids()
            .iter()
            .any(|id| id.as_str() == session_id)
    }

    async fn flush(&self, agent: &Arc<dyn ScheduleAgent>) -> bool {
        let session_id = agent.session_id();
        let Some(concrete) = self.concrete_agent(&session_id) else {
            return false;
        };
        self.persistence
            .flush_session(&concrete.session())
            .await
            .unwrap_or(false)
    }

    async fn attach_workspace(&self, session_id: &str, cwd: &str) -> Result<(), String> {
        let Some(workspace) = self
            .workspace
            .resolve_by_path(cwd)
            .await
            .map_err(|error| error.to_string())?
        else {
            return Ok(());
        };
        workspace
            .attach_session(session_id.to_owned())
            .await
            .map_err(|error| error.to_string())
    }

    fn session_title(&self, agent: &Arc<dyn ScheduleAgent>) -> Option<String> {
        let concrete = self.concrete_agent(&agent.session_id())?;
        let session = Self::title_session(&concrete);
        self.titles.get(&session).map(|snapshot| snapshot.title)
    }

    fn rename_session(&self, agent: &Arc<dyn ScheduleAgent>, title: &str) -> Result<(), String> {
        let Some(concrete) = self.concrete_agent(&agent.session_id()) else {
            return Err(format!("session \"{}\" is not live", agent.session_id()));
        };
        let session = Self::title_session(&concrete);
        self.titles
            .rename(&session, title)
            .map(|_| ())
            .map_err(|error| error.0)
    }

    fn emit_changed(&self) {
        let bus = self
            .event_bus
            .lock()
            .expect("schedule event bus poisoned")
            .clone();
        if let Some(bus) = bus
            && let Err(error) = bus.emit("schedule/changed", Vec::new())
        {
            tracing::warn!(
                "schedule: schedule/changed listener failed: {}",
                error.message
            );
        }
    }

    fn owns_tasks(&self) -> bool {
        self.row.as_ref().is_none_or(|row| !row.owns_tasks())
    }

    fn warn(&self, message: &str) {
        tracing::warn!("{message}");
    }
}

/// The file both schedulers store the tasks in.
pub(crate) fn tasks_file(state_root: &Path) -> std::path::PathBuf {
    state_root.join("storages/schedule.json")
}

const NEWER_TASKS: &str =
    "schedules are off: the stored tasks have a newer form, which only the schedule plugin can change";

/// Stands in for tasks stored as version 3. Writing them in the older form would lose where their
/// chats start, so none are listed, delivered or changed, and the file stays as it is.
struct NewerTasks;

#[async_trait]
impl ScheduleStore for NewerTasks {
    async fn list(&self) -> Result<Vec<ScheduleTask>, String> {
        Ok(Vec::new())
    }

    async fn get(&self, _id: &str) -> Result<Option<ScheduleTask>, String> {
        Ok(None)
    }

    async fn put(&self, _task: &ScheduleTask) -> Result<(), String> {
        Err(NEWER_TASKS.to_owned())
    }

    async fn delete(&self, _id: &str) -> Result<bool, String> {
        Err(NEWER_TASKS.to_owned())
    }

    async fn delete_many(&self, _ids: &[String]) -> Result<usize, String> {
        Err(NEWER_TASKS.to_owned())
    }
}

async fn stored_version(file: &Path) -> Option<u64> {
    let stored = tokio::fs::read(file).await.ok()?;
    serde_json::from_slice::<Value>(&stored).ok()?.pointer("/unit/version")?.as_u64()
}

/// Open the oracle-compatible whole-unit JSON schedule domain under the web
/// backend state root and compose the management service over it. The tasks of
/// another scheduler are not read: the service then stays empty.
pub(crate) async fn open_schedule_service(
    state_root: &Path,
    host: Arc<dyn ScheduleHostFacade>,
) -> Result<(Arc<ScheduleService>, BackendRegistration), String> {
    let storage = Storage::default();
    let backend_registration = storage
        .backend
        .register(
            "json",
            Arc::new(JsonStorageBackend::new(JsonStorageConfig {
                root: state_root.join("storages"),
            })),
        )
        .map_err(|error| error.to_string())?;
    let facility = DomainFacility::new(
        storage,
        StorageDomainConfig {
            backend: "json".to_owned(),
            routes: HashMap::new(),
        },
    );
    let store: Arc<dyn ScheduleStore> = if host.owns_tasks() {
        let opened = facility.open(schedule_domain_spec()).await.map_err(|error| error.to_string());
        match opened {
            Ok(domain) => Arc::new(DomainScheduleStore::open(domain).map_err(|error| error.to_string())?),
            Err(_) if stored_version(&tasks_file(state_root)).await == Some(3) => {
                tracing::warn!("{NEWER_TASKS}");
                Arc::new(NewerTasks)
            }
            Err(error) => return Err(error),
        }
    } else {
        Arc::new(MemoryScheduleStore::default())
    };
    let service = ScheduleService::open(
        store,
        host,
        ScheduleConfig {
            delivery_history_days: None,
            delivery_history_records: None,
            new_session_interval_seconds: None,
        },
    )
    .await;
    let service = service.map_err(|error| error.to_string())?;
    Ok((service, backend_registration))
}

/// Typed endpoint behavior shared by dispatcher registration and focused tests.
pub(crate) struct ScheduleEndpoints {
    service: Arc<ScheduleService>,
}

impl ScheduleEndpoints {
    pub(crate) fn new(service: Arc<ScheduleService>) -> Self {
        Self { service }
    }

    pub(crate) fn delivery_limits(&self) -> Result<Value, RemoteFailure> {
        encode(&self.service.delivery_limits())
    }

    pub(crate) async fn create(
        &self,
        request: ScheduleCreateInput,
        cancellation: ScheduleCancellation,
    ) -> Result<Value, RemoteFailure> {
        self.service
            .create(request, None, cancellation)
            .await
            .map_err(service_failure)
            .and_then(|entry| encode(&entry))
    }

    pub(crate) async fn list(&self, request: ScheduleListRequest) -> Result<Value, RemoteFailure> {
        self.service
            .list(request)
            .await
            .map_err(service_failure)
            .and_then(|result| encode(&result))
    }

    pub(crate) fn catalog(&self) -> Result<Value, RemoteFailure> {
        encode(&self.service.catalog())
    }

    pub(crate) fn view(&self, request: ScheduleViewRequest) -> Result<Value, RemoteFailure> {
        encode(&self.service.view(request))
    }

    pub(crate) fn history(
        &self,
        request: ScheduleDeliveryHistoryRequest,
    ) -> Result<Value, RemoteFailure> {
        self.service
            .history(request)
            .map_err(service_failure)
            .and_then(|result| encode(&result))
    }

    pub(crate) async fn run(
        &self,
        request: ScheduleRunRequest,
        cancellation: ScheduleCancellation,
    ) -> Result<Value, RemoteFailure> {
        self.service
            .run(request, cancellation)
            .await
            .map_err(service_failure)
            .and_then(|result| encode(&result))
    }

    pub(crate) async fn delete_inactive(&self) -> Result<Value, RemoteFailure> {
        self.service
            .delete_inactive()
            .await
            .map_err(service_failure)
            .and_then(|result| encode(&result))
    }

    pub(crate) async fn edit(
        &self,
        request: ScheduleEditRequest,
        cancellation: ScheduleCancellation,
    ) -> Result<Value, RemoteFailure> {
        self.service
            .edit(request, None, cancellation)
            .await
            .map_err(service_failure)
            .and_then(|result| encode(&result))
    }
}

fn encode(value: impl serde::Serialize) -> Result<Value, RemoteFailure> {
    serde_json::to_value(value).map_err(|error| {
        failure(
            "gateway/internal",
            format!("result serialization failed: {error}"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_schedule_schedule::units::u024c::types::{
        AtInput, ScheduleTargetRequest, ScheduleTiming,
    };

    struct StubScheduleHost;

    #[async_trait]
    impl ScheduleHostFacade for StubScheduleHost {
        async fn activate(
            &self,
            session_id: &str,
        ) -> Result<Arc<dyn ScheduleAgent>, ScheduleRuntimeError> {
            Err(ScheduleRuntimeError::SessionNotFound {
                session_id: session_id.to_owned(),
            })
        }

        async fn create_session(
            &self,
            _session_id: &str,
            _create: &ScheduleSessionCreateSpec,
        ) -> Result<(), ScheduleRuntimeError> {
            Ok(())
        }

        fn live_delegation_depth(&self, _session_id: &str) -> u32 {
            0
        }

        fn stored_delegation_depth(&self, session_id: &str) -> Result<Option<u32>, String> {
            Ok(matches!(session_id, "gone" | "kept").then_some(0))
        }

        fn can_create_sessions(&self) -> bool {
            true
        }

        fn archived(&self, _session_id: &str) -> bool {
            false
        }

        async fn flush(&self, _agent: &Arc<dyn ScheduleAgent>) -> bool {
            true
        }

        async fn attach_workspace(&self, _session_id: &str, _cwd: &str) -> Result<(), String> {
            Ok(())
        }

        fn rename_session(
            &self,
            _agent: &Arc<dyn ScheduleAgent>,
            _title: &str,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    async fn endpoints() -> (ScheduleEndpoints, Arc<ScheduleService>) {
        let service = ScheduleService::open(
            Arc::new(MemoryScheduleStore::default()),
            Arc::new(StubScheduleHost),
            ScheduleConfig {
                delivery_history_days: None,
                delivery_history_records: None,
                new_session_interval_seconds: None,
            },
        )
        .await
        .expect("open schedule service");
        (ScheduleEndpoints::new(service.clone()), service)
    }

    fn uncancelled() -> ScheduleCancellation {
        ScheduleCancellation::new(Arc::new(AtomicBool::new(false)))
    }

    fn create_request() -> ScheduleCreateInput {
        ScheduleCreateInput {
            title: "Probe automation task".to_owned(),
            prompt: "Probe prompt".to_owned(),
            timing: ScheduleTiming::At {
                at: AtInput::Instant("2099-01-01T00:00:00.000Z".to_owned()),
            },
            target: Some(ScheduleTargetRequest::NewOnce { create: None }),
        }
    }

    #[tokio::test]
    async fn tasks_stored_as_version_3_do_not_stop_the_start_and_stay_as_they_are() {
        let folder = tempfile::tempdir().unwrap();
        let file = tasks_file(folder.path());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let stored = json!({
            "unit": { "name": "schedule", "version": 3 },
            "global": null,
            "tables": { "tasks": { "schedule-a": {
                "record": {
                    "id": "schedule-a", "kind": "at", "title": "Title", "prompt": "Prompt",
                    "scheduledAt": "2099-01-01T00:00:00.000Z"
                },
                "target": { "kind": "new", "create": { "destination": { "kind": "workspace", "workspaceId": "w" } } }
            } } }
        })
        .to_string();
        std::fs::write(&file, &stored).unwrap();

        let (service, _backend) = open_schedule_service(folder.path(), Arc::new(StubScheduleHost))
            .await
            .expect("a newer file must not stop the start");
        let endpoints = ScheduleEndpoints::new(service);
        assert_eq!(endpoints.catalog().unwrap(), json!([]));
        assert!(endpoints.create(create_request(), uncancelled()).await.is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), stored);
    }

    #[tokio::test]
    async fn endpoints_match_oracle_empty_and_crud_contracts() {
        let (endpoints, service) = endpoints().await;
        assert_eq!(endpoints.catalog().unwrap(), json!([]));
        assert_eq!(
            endpoints.delivery_limits().unwrap(),
            json!({ "newSessionIntervalSeconds": 60 })
        );
        assert_eq!(
            endpoints
                .list(ScheduleListRequest::default())
                .await
                .unwrap(),
            json!({ "items": [], "shown": 0, "total": 0, "limit": 100, "offset": 0 })
        );
        assert_eq!(
            endpoints
                .view(ScheduleViewRequest {
                    id: "missing".to_owned(),
                })
                .unwrap(),
            json!({ "id": "missing", "code": "schedule_not_found" })
        );
        assert_eq!(
            endpoints.delete_inactive().await.unwrap(),
            json!({ "deleted": 0 })
        );

        let created = endpoints
            .create(create_request(), uncancelled())
            .await
            .expect("create schedule");
        let id = created["id"].as_str().expect("created id").to_owned();
        assert_eq!(created["kind"], json!("at"));
        assert_eq!(created["status"], json!("active"));
        assert_eq!(created["scheduledAt"], json!("2099-01-01T00:00:00.000Z"));
        assert_eq!(created["target"]["kind"], json!("new_once"));
        assert_eq!(created["target"]["create"], json!({}));
        assert!(
            created["target"]["sessionId"]
                .as_str()
                .unwrap()
                .starts_with("session-")
        );

        let updated_at = created["updatedAt"].as_str().expect("updatedAt").to_owned();
        let edit: ScheduleEditRequest = serde_json::from_value(json!({
            "action": "update",
            "id": id,
            "patch": { "active": false },
            "expectedUpdatedAt": updated_at,
        }))
        .expect("decode edit");
        let paused = endpoints.edit(edit, uncancelled()).await.expect("pause");
        assert_eq!(paused["status"], json!("paused"));

        let delete: ScheduleEditRequest = serde_json::from_value(json!({
            "action": "delete",
            "id": id,
            "expectedUpdatedAt": paused["updatedAt"],
        }))
        .expect("decode delete");
        let deleted = endpoints.edit(delete, uncancelled()).await.expect("delete");
        assert_eq!(deleted["deleted"], json!(true));
        assert!(endpoints.catalog().unwrap().as_array().unwrap().is_empty());
        service.close().await.expect("close schedule service");
    }

    #[tokio::test]
    async fn purging_a_session_removes_only_the_tasks_that_deliver_to_it() {
        let (endpoints, service) = endpoints().await;
        for session in ["gone", "kept"] {
            let mut request = create_request();
            request.target = Some(ScheduleTargetRequest::Session {
                session_id: session.into(),
            });
            endpoints.create(request, uncancelled()).await.unwrap();
        }
        endpoints.create(create_request(), uncancelled()).await.unwrap();
        assert_eq!(service.purge_session_tasks("gone").await.unwrap(), 1);
        assert_eq!(service.purge_session_tasks("gone").await.unwrap(), 0);
        let listed = endpoints.list(ScheduleListRequest::default()).await.unwrap();
        assert_eq!(listed["total"], json!(2));
    }

    #[tokio::test]
    async fn input_failures_use_oracle_remote_code_and_detail() {
        let (endpoints, service) = endpoints().await;
        let mut request = create_request();
        request.title = " ".to_owned();
        let error = endpoints
            .create(request, uncancelled())
            .await
            .expect_err("blank title must be rejected");
        assert_eq!(error.code, "schedule/input-invalid");
        assert_eq!(error.details["code"], json!("invalid_prompt"));
        assert_eq!(
            error.message,
            "title is required and must be non-empty after trimming."
        );
        service.close().await.expect("close schedule service");
    }
}
