//! Worker projection owner for the oracle `ctx.sessionPersistence` service.
//!
//! Legacy rows (workspace, schedule, message-feedback, timeline, translator,
//! session-query, …) call `ctx.sessionPersistence.{create,open,flush,stat,list}`
//! and drive the returned `SessionHandle`. Inside the isolated worker the
//! service is a projection whose operations cross the transport here.
//!
//! The owner is installed by [`SessionPersistenceBridgeProvider`], an
//! activation provider applied on the root context before any profile row,
//! and resolves the native service from a weak service view at call time.
//! Rows that list or stat sessions while the profile is still booting are
//! therefore answered as soon as the persistence backend row has provided the
//! service, without waiting for boot to settle (the agent-plane handler is
//! installed only after boot).

use super::persistence::session_data;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use dsh_cordis::js_bridge::{JsHostServiceHandler, NodeJsBridge};
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_core::ids::SessionLogOffset;
use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_prelude::serde_json::{self, Value, json};
use dsh_session_session_persistence::{
    ParentForkSource, SessionAccess, SessionHandle, SessionPersistence,
    SessionPersistenceCreateOptions, SessionPersistenceRuntime, SessionPersistenceService,
};

const PREFIX: &str = "sessionPersistence/";

#[derive(Clone)]
struct WorkerHandle {
    channel: Arc<dyn SessionHandle>,
    // Plain sessionPersistence users own their own lifetime. Data channels
    // additionally belong to the provider generation that acquired them.
    generation: Option<String>,
}

/// Host-side owner of worker `sessionPersistence` projection operations.
pub struct SessionPersistenceBridgeHandler {
    services: WeakServices,
    handles: Mutex<HashMap<String, WorkerHandle>>,
    next_handle: AtomicU64,
    // A provider can outlive multiple worker processes. Epoch changes and
    // handle admission are serialized by `handles`, even for an empty drain.
    worker_epoch: AtomicU64,
}

impl SessionPersistenceBridgeHandler {
    pub fn new(services: WeakServices) -> Self {
        Self {
            services,
            handles: Mutex::new(HashMap::new()),
            next_handle: AtomicU64::new(1),
            worker_epoch: AtomicU64::new(0),
        }
    }

    fn backend(&self) -> Result<Arc<dyn SessionPersistence>, String> {
        self.services
            .get::<SessionPersistenceService>(SessionPersistenceRuntime::PERSISTENCE_SERVICE_KEY)
            .map(|service| service.backend())
            .ok_or_else(|| "sessionPersistence service is not available".to_owned())
    }

    /// The store that holds Session `id`: the profile's, else the store of
    /// the Host bound to the profile's runtime (the desktop app saves its
    /// chats in its own store). A Session in neither resolves to the
    /// profile's store, which reports it as missing.
    async fn backend_of(&self, id: &SessionId) -> Result<Arc<dyn SessionPersistence>, String> {
        let profile = self.backend()?;
        if profile.stat(id).await.map_err(text)?.is_some() {
            return Ok(profile);
        }
        let host = self
            .services
            .get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY)
            .and_then(|runtime| runtime.host_backend());
        if let Some(host) = host
            && host.stat(id).await.map_err(text)?.is_some()
        {
            return Ok(host);
        }
        Ok(profile)
    }

    /// Where a Session's file is, or would be: the store that already holds
    /// the file, else the profile's.
    fn locate(&self, params: &Value) -> Result<Value, String> {
        let header: SessionHeader = from_json(params.get("header"), "session header")?;
        let profile = self.backend()?.locate(&header);
        let host = self
            .services
            .get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY)
            .and_then(|runtime| runtime.host_backend())
            .and_then(|host| host.locate(&header))
            .filter(|found| found.path.exists());
        let held = profile.as_ref().is_some_and(|found| found.path.exists());
        let found = if held { profile } else { host.or(profile) };
        found
            .map(|found| json!({ "kind": found.kind, "path": found.path }))
            .ok_or_else(|| "this session store keeps no file per session".to_owned())
    }

    fn generation<'a>(&self, params: &'a Value) -> Result<Option<&'a str>, String> {
        let Some(value) = params.get("sessionDataGeneration") else { return Ok(None) };
        let generation = value.as_str().unwrap_or_default();
        session_data::assert_live(&self.services, generation)?;
        Ok(Some(generation))
    }

    fn check_access(&self, generation: Option<&str>, id: &SessionId, access: SessionAccess) -> Result<(), String> {
        let Some(generation) = generation else { return Ok(()) };
        session_data::assert_live(&self.services, generation)?;
        if access == SessionAccess::Write && (
            self.services.get::<dsh_core_session::units::u023a::SessionStore>("sessions")
                .is_some_and(|store| store.get(id).is_some())
            || self.services.get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY)
                .is_some_and(|runtime| runtime.holds(id) || runtime.materialized_session(id).is_some() || runtime.agents().get(id).is_some())
        ) {
            return Err(json!({"code":"SESSION_ALREADY_OWNED", "message":"session already has a live owner"}).to_string());
        }
        Ok(())
    }

    fn handle(&self, params: &Value) -> Result<Arc<dyn SessionHandle>, String> {
        let id = params.get("handleId").and_then(Value::as_str).ok_or("missing session handle id")?;
        let held = self.handles.lock().expect("session handle table poisoned")
            .get(id).cloned().ok_or_else(|| "session handle is closed".to_owned())?;
        self.check_access(held.generation.as_deref(), held.channel.id(), held.channel.access())?;
        Ok(held.channel)
    }

    pub(super) fn worker_epoch(&self) -> u64 {
        self.worker_epoch.load(Ordering::Acquire)
    }

    fn check_worker(&self, epoch: u64) -> Result<(), String> {
        if epoch != self.worker_epoch() {
            return Err("session handle belongs to a retired worker".to_owned());
        }
        Ok(())
    }

    pub(super) async fn adopt(
        &self,
        handle: Box<dyn SessionHandle>,
        generation: Option<&str>,
        epoch: u64,
    ) -> Result<Value, String> {
        let channel: Arc<dyn SessionHandle> = Arc::from(handle);
        let result = (|| {
            let mut handles = self.handles.lock().expect("session handle table poisoned");
            // Serialize admission with generation teardown. Never keep a
            // handle acquired during an await across a reload or live takeover.
            self.check_worker(epoch)?;
            self.check_access(generation, channel.id(), channel.access())?;
            let handle_id = format!("sp-{}", self.next_handle.fetch_add(1, Ordering::Relaxed));
            let facts = json!({
                "handleId": handle_id, "id": channel.id(), "header": to_json(channel.header())?,
                "inheritedEventCount": channel.inherited_event_count(), "access": access_name(channel.access()),
            });
            handles.insert(handle_id, WorkerHandle { channel: channel.clone(), generation: generation.map(str::to_owned) });
            Ok(facts)
        })();
        if result.is_err() {
            let _ = channel.close().await;
        }
        result
    }

    pub(super) async fn close_generation(&self, generation: &str) {
        let mut expired = Vec::new();
        self.handles.lock().expect("session handle table poisoned").retain(|_, held| {
            if held.generation.as_deref() == Some(generation) {
                expired.push(held.channel.clone());
                false
            } else {
                true
            }
        });
        for handle in expired {
            let _ = handle.close().await;
        }
    }

    async fn dispatch(&self, method: &str, params: Value) -> Result<Value, String> {
        match method {
            "list" => to_json(&self.backend()?.list().await.map_err(text)?),
            "stat" => {
                let id = session_id(&params)?;
                match self.backend_of(&id).await?.stat(&id).await.map_err(text)? {
                    Some(snapshot) => to_json(&snapshot),
                    None => Ok(Value::Null),
                }
            }
            "resolveCurrentLog" => {
                let id = session_id(&params)?;
                to_json(&self.backend_of(&id).await?.resolve_current_log(&id).await.map_err(text)?)
            }
            "flush" => {
                self.backend()?.flush().await.map_err(text)?;
                Ok(Value::Null)
            }
            "open" => {
                let epoch = self.worker_epoch();
                let id = session_id(&params)?;
                let access = match params.get("access").and_then(Value::as_str) {
                    Some("read") => SessionAccess::Read,
                    Some("write") => SessionAccess::Write,
                    other => return Err(format!("invalid session access {other:?}")),
                };
                let generation = self.generation(&params)?;
                self.check_access(generation, &id, access)?;
                let backend = self.backend_of(&id).await?;
                self.check_worker(epoch)?;
                self.check_access(generation, &id, access)?;
                let handle = backend.open(&id, access).await.map_err(text)?;
                self.adopt(handle, generation, epoch).await
            }
            "create" => {
                let epoch = self.worker_epoch();
                let generation = self.generation(&params)?;
                let header: SessionHeader = from_json(params.get("header"), "session header")?;
                let mut options = SessionPersistenceCreateOptions::default();
                if let Some(count) = params.get("inheritedEventCount").filter(|v| !v.is_null()) {
                    options.inherited_event_count =
                        Some(from_json::<SessionLogOffset>(Some(count), "inheritedEventCount")?);
                }
                if let Some(parent) = params.get("parentSource").filter(|v| !v.is_null()) {
                    if generation.is_some() {
                        session_data::validate_parent(&header.id, parent, options.inherited_event_count.unwrap_or_default())?;
                    }
                    options.parent_source = Some(ParentForkSource {
                        session_id: SessionId::from(
                            parent
                                .get("sessionId")
                                .and_then(Value::as_str)
                                .ok_or("parentSource.sessionId is required")?
                                .to_owned(),
                        ),
                        end_seq: from_json(parent.get("endSeq"), "parentSource.endSeq")?,
                        events: from_json(parent.get("events"), "parentSource.events")?,
                    });
                }
                self.check_access(generation, &header.id, SessionAccess::Write)?;
                // The desktop and the profile can have different roots. Never
                // create a duplicate that would shadow the Host's existing log.
                if generation.is_some()
                    && let Some(host) = self.services
                        .get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY)
                        .and_then(|runtime| runtime.host_backend())
                {
                    if host.stat(&header.id).await.map_err(text)?.is_some() {
                        return Err(format!("session \"{}\" already exists", header.id));
                    }
                    self.check_worker(epoch)?;
                    self.check_access(generation, &header.id, SessionAccess::Write)?;
                }
                let handle = self
                    .backend()?
                    .create(header, options)
                    .await
                    .map_err(text)?;
                self.adopt(handle, generation, epoch).await
            }
            "handle/read" => {
                let handle = self.handle(&params)?;
                let offset = params.get("offset").and_then(Value::as_u64).unwrap_or(0);
                let length = params
                    .get("length")
                    .and_then(Value::as_u64)
                    .map(|length| length as usize);
                let result = handle.read(offset, length).await.map_err(text)?;
                Ok(json!({
                    "eventState": to_json(&result.event_state)?,
                    "events": to_json(&result.events)?,
                }))
            }
            "handle/append" => {
                let handle = self.handle(&params)?;
                let events: Vec<EventEnvelope> = from_json(params.get("events"), "events")?;
                handle.append(&events).await.map_err(text)?;
                Ok(Value::Null)
            }
            "handle/flush" => {
                self.handle(&params)?.flush().await.map_err(text)?;
                Ok(Value::Null)
            }
            "handle/close" => {
                let id = params
                    .get("handleId")
                    .and_then(Value::as_str)
                    .ok_or("missing session handle id")?;
                let handle = self
                    .handles
                    .lock()
                    .expect("session handle table poisoned")
                    .remove(id);
                // Closing an already-closed handle is a no-op, as in the oracle.
                if let Some(handle) = handle {
                    handle.channel.close().await.map_err(text)?;
                }
                Ok(Value::Null)
            }
            other => Err(format!("unknown sessionPersistence operation {other}")),
        }
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for SessionPersistenceBridgeHandler {
    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if service == "sessions/events" {
            return Some(self.live_events(params));
        }
        if service == "sessionPersistence/locate" {
            return Some(self.locate(params));
        }
        if service == "sessions/requestHeader" {
            return Some(self.request_header(params));
        }
        if service == "sessions/toolHistory" {
            return Some(self.tool_history(params));
        }
        if service == "clientModules/config" {
            return Some(self.page_config(params));
        }
        (service == "clientModules/graph").then(|| {
            // Host plugin only. Peer-facing graphs must use the admitted principal,
            // never a principal supplied over this channel or a loader config snapshot.
            if !params.as_object().is_some_and(|fields| fields.is_empty()) {
                return Err("clientModules.graph takes no parameters".into());
            }
            let registry = self.services
                .get::<dsh_client_modules::units::u137b::ClientModuleRegistry>("clientModules")
                .ok_or_else(|| "clientModules is not active".to_owned())?;
            // The first plugin may call during activation, before boot installs
            // the deferred provider. An unconditional scan would seal it empty.
            if registry.has_deferred_entries() {
                registry.scan_deferred_entries().map_err(text)?;
            }
            to_json(&registry.graph())
        })
    }

    /// An idle stop ends the worker's handles like an exit; a replayed
    /// plugin reopens what it needs.
    fn worker_suspended(&self) {
        self.worker_exited();
    }

    /// Close every handle the dead worker left open; a write handle holds the
    /// session's writer lock until closed.
    fn worker_exited(&self) {
        let handles: Vec<Arc<dyn SessionHandle>> = {
            let mut table = self.handles.lock().expect("session handle table poisoned");
            self.worker_epoch.fetch_add(1, Ordering::Release);
            table.drain().map(|(_, handle)| handle.channel).collect()
        };
        if handles.is_empty() {
            return;
        }
        dsh_prelude::tracing::info!(
            handles = handles.len(),
            "plugin worker exited: closing its session handles"
        );
        if let Ok(runtime) = dsh_prelude::tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                for handle in handles {
                    let _ = handle.close().await;
                }
            });
        }
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if let Some(method) = service.strip_prefix("sessionData/") {
            return session_data::dispatch(&self.services, method, &params).map(Some);
        }
        if service == "sessions/flush" {
            return self.flush_live(&params).await.map(|flushed| Some(Value::Bool(flushed)));
        }
        if service == "sessions/appendPluginRecord" {
            return self.append_plugin_record(&params).map(Some);
        }
        if service == "sessions/events" {
            return self.live_events(&params).map(Some);
        }
        let Some(method) = service.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        self.dispatch(method, params).await.map(Some)
    }
}

impl SessionPersistenceBridgeHandler {
    /// Oracle `sessions.flush(live)`: true when a durability listener
    /// participated. The native store only notifies, so the persistence
    /// runtime's awaited flush is what makes the prefix durable.
    async fn flush_live(&self, params: &Value) -> Result<bool, String> {
        let id = session_id(params)?;
        let Some(store) = self
            .services
            .get::<dsh_core_session::units::u023a::SessionStore>("sessions")
        else {
            return Ok(false);
        };
        let Some(live) = store.get(&id) else {
            return Ok(false);
        };
        let notified = store.flush(&live).map_err(text)?;
        let persisted = match self
            .services
            .get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY)
        {
            Some(runtime) => runtime.flush_session(&live).await.map_err(text)?,
            None => false,
        };
        Ok(notified || persisted)
    }
}

impl SessionPersistenceBridgeHandler {
    /// Oracle `appendPluginRecord(live, type, data)` for a worker plugin.
    ///
    /// The worker's Session is a mirror, so the record is committed to the
    /// Host's live Session at the end of its log, with the Host's time.
    /// The answer carries the record's `seq` and every committed event from
    /// `from` (the first index the worker has not confirmed) through the
    /// record, so the worker can replace its provisional copy with the log the
    /// Host actually holds.
    fn append_plugin_record(&self, params: &Value) -> Result<Value, String> {
        let id = session_id(params)?;
        let kind = params
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing plugin record type".to_owned())?;
        let data = params.get("data").cloned().unwrap_or(Value::Null);
        let from = params.get("from").and_then(Value::as_u64).unwrap_or(0) as usize;
        let store = self
            .services
            .get::<dsh_core_session::units::u023a::SessionStore>("sessions")
            .ok_or_else(|| "the sessions service is not available".to_owned())?;
        let live = store
            .get(&id)
            .ok_or_else(|| format!("session {id} is not live"))?;
        let seq = dsh_core_session::units::u023a::append_plugin_record(&live, kind, data)
            .map_err(text)?;
        let through = seq.get() as usize;
        let events = (from.min(through)..=through)
            .filter_map(|index| live.event_at(index))
            .map(serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()
            .map_err(text)?;
        Ok(json!({ "seq": through, "events": events }))
    }

    /// The committed events of a live Session from index `from` on, so the
    /// worker can bring its mirror up to the log a plugin just read. A Session
    /// that is not live answers no events.
    /// A plugin's settings for its page part, from the worker that runs it
    /// (`cordis/src/js_bridge/page_config.js`).
    fn page_config(&self, params: &Value) -> Result<Value, String> {
        let registry = self
            .services
            .get::<dsh_client_modules::units::u137b::ClientModuleRegistry>("clientModules")
            .ok_or_else(|| "clientModules is not active".to_owned())?;
        let name: String = from_json(params.get("name"), "name")?;
        registry.synced_config_publisher().publish(
            &name,
            from_json(params.get("config"), "config")?,
            from_json(params.get("defaults"), "defaults")?,
        );
        Ok(Value::Null)
    }

    /// Oracle `Session.requestHeader()`; null for a Session that is not live.
    fn request_header(&self, params: &Value) -> Result<Value, String> {
        let id = session_id(params)?;
        let live = self
            .services
            .get::<dsh_core_session::units::u023a::SessionStore>("sessions")
            .and_then(|store| store.get(&id));
        match live {
            Some(live) => to_json(&live.request_header().map_err(text)?),
            None => Ok(Value::Null),
        }
    }

    /// Oracle `Session.toolHistory()`; empty for a Session that is not live.
    fn tool_history(&self, params: &Value) -> Result<Value, String> {
        let id = session_id(params)?;
        let live = self
            .services
            .get::<dsh_core_session::units::u023a::SessionStore>("sessions")
            .and_then(|store| store.get(&id));
        match live {
            Some(live) => to_json(&live.tool_history().map_err(text)?),
            None => Ok(json!({ "tools": [], "updates": [] })),
        }
    }

    fn live_events(&self, params: &Value) -> Result<Value, String> {
        let id = session_id(params)?;
        let from = params.get("from").and_then(Value::as_u64).unwrap_or(0) as usize;
        let live = self
            .services
            .get::<dsh_core_session::units::u023a::SessionStore>("sessions")
            .and_then(|store| store.get(&id));
        let Some(live) = live else {
            return Ok(json!({ "events": [] }));
        };
        let (mut events, mut bytes, end) = (Vec::new(), 0, live.len());
        for index in from..end {
            let Some(event) = live.event_at(index) else { continue };
            let event = serde_json::to_value(event).map_err(text)?;
            bytes += rough_size(&event);
            events.push(event);
            if bytes >= EVENTS_PART && index + 1 < end {
                return Ok(json!({ "events": events, "more": true }));
            }
        }
        Ok(json!({ "events": events }))
    }
}

/// About how much of a log one answer to `sessions/events` holds. The worker
/// asks for the rest; a whole long log would be held several times over.
const EVENTS_PART: usize = 2 * 1024 * 1024;

/// About how many bytes `value` takes as JSON.
fn rough_size(value: &Value) -> usize {
    match value {
        Value::String(text) => text.len() + 2,
        Value::Array(items) => items.iter().map(|item| rough_size(item) + 1).sum::<usize>() + 2,
        Value::Object(fields) => {
            fields.iter().map(|(name, field)| name.len() + 4 + rough_size(field)).sum::<usize>() + 2
        }
        _ => 5,
    }
}

/// Activation provider installing [`SessionPersistenceBridgeHandler`] on the
/// worker bridge with a weak view of the root service table.
pub struct SessionPersistenceBridgeProvider {
    pub bridge: Arc<NodeJsBridge>,
    /// Retained for provider compatibility. The boot recording store owns deferral.
    pub profile_dir: Option<std::path::PathBuf>,
}

#[dsh_prelude::async_trait]
impl Plugin for SessionPersistenceBridgeProvider {
    fn name(&self) -> &'static str {
        "session-persistence-bridge"
    }

    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        let handler = Arc::new(SessionPersistenceBridgeHandler::new(ctx.weak_services()));
        ctx.provide("sessionPersistence.workerBridge", handler.clone())?;
        self.bridge.add_host_service_handler(handler);
        // Capture only the realm, not the service: it may be activated or removed later.
        self.bridge.add_host_service_handler(Arc::new(
            super::factories::AgentLoopBridge(ctx.weak_services()),
        ));
        self.bridge.add_host_service_handler(Arc::new(
            super::agent_plane_bridge::CredentialsBridgeHandler {
                services: ctx.weak_services(),
                bridge: Arc::downgrade(&self.bridge),
            },
        ));
        self.bridge.add_host_service_handler(Arc::new(
            super::agent_plane_bridge::ApprovalPolicyBridgeHandler(ctx.weak_services()),
        ));
        self.bridge.add_host_service_handler(Arc::new(
            super::deepseek_auth_bridge::DeepSeekAuthBridgeHandler(ctx.weak_services()),
        ));
        self.bridge.add_host_service_handler(Arc::new(
            super::member_bridge::MemberBridgeHandler::new(ctx.weak_services()),
        ));
        self.bridge.add_host_service_handler(Arc::new(
            super::sandbox_bridge::SandboxBridgeHandler::new(ctx.weak_services()),
        ));
        self.bridge.add_host_service_handler(Arc::new(
            super::image_codec_bridge::ImageCodecBridgeHandler::default(),
        ));
        self.bridge
            .add_host_service_handler(Arc::new(super::llm_bridge::LlmBridgeHandler::new(
                ctx.weak_services(),
                Arc::downgrade(&self.bridge),
            )));
        self.bridge.add_host_service_handler(Arc::new(
            super::commands_bridge::CommandsBridgeHandler::new(ctx.weak_services()),
        ));
        self.bridge.add_host_service_handler(Arc::new(
            super::unscoped_tools::UnscopedToolsHandler(ctx.weak_services()),
        ));
        self.bridge.add_host_service_handler(Arc::new(super::llm_request_extensions::RequestBodies));
        self.bridge
            .add_host_service_handler(Arc::new(super::plugin_services::PluginServicesHandler(ctx.weak_services())));
        self.bridge.add_host_service_handler(Arc::new(
            super::plugin_packages_bridge::PluginPackagesBridgeHandler(ctx.weak_services()),
        ));
        self.bridge
            .add_host_service_handler(Arc::new(super::pi_ai_bridge::PiAiProvidersBridgeHandler::new(ctx)?));
        self.bridge.add_host_service_handler(Arc::new(
            super::host_factories::RemoteAccessBridgeHandler::new(ctx.weak_services()),
        ));
        self.bridge.add_host_service_handler(Arc::new(
            super::authorization_bridge::AuthorizationBridgeHandler::new(
                ctx.weak_services(),
                Arc::downgrade(&self.bridge),
            ),
        ));
        self.bridge.add_host_service_handler(Arc::new(
            dsh_session_working_directory::plugin::WorkingDirectoryWorkerHandler(ctx.weak_services()),
        ));
        // The boot recording path alone may defer official modules. Never install
        // a classifier that skips or replays third-party module initialization.
        Ok(())
    }
}

fn access_name(access: SessionAccess) -> &'static str {
    match access {
        SessionAccess::Read => "read",
        SessionAccess::Write => "write",
    }
}

fn session_id(params: &Value) -> Result<SessionId, String> {
    params
        .get("id")
        .and_then(Value::as_str)
        .map(|id| SessionId::from(id.to_owned()))
        .ok_or_else(|| "missing session id".to_owned())
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn to_json<T: serde::Serialize + ?Sized>(value: &T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(text)
}

fn from_json<T: serde::de::DeserializeOwned>(value: Option<&Value>, what: &str) -> Result<T, String> {
    serde_json::from_value(value.cloned().unwrap_or(Value::Null))
        .map_err(|error| format!("invalid {what}: {error}"))
}

#[cfg(test)]
#[path = "../../../../../cordis/src/js_bridge/node_worker/tests/service_probes/client_graph_host.rs"]
mod client_graph_host;

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core_session::units::u023a::SessionStore;
    use dsh_session_session_persistence_jsonl::JsonlCompression;
    use dsh_session_session_persistence_jsonl::units::u020b::{
        Config, JsonlSessionPersistence, JsonlSessionPersistencePlugin,
    };

    struct Capture(Mutex<Option<WeakServices>>);

    #[dsh_prelude::async_trait]
    impl Plugin for Capture {
        fn name(&self) -> &'static str {
            "capture"
        }

        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            *self.0.lock().unwrap() = Some(ctx.weak_services());
            Ok(())
        }
    }

    async fn call(handler: &SessionPersistenceBridgeHandler, op: &str, params: Value) -> Value {
        handler
            .call(&format!("{PREFIX}{op}"), params)
            .await
            .unwrap_or_else(|error| panic!("{op} failed: {error}"))
            .unwrap_or_else(|| panic!("{op} was not claimed"))
    }

    struct LiveStores(SessionStore, dsh_core_agent::LiveAgentRegistry);

    #[dsh_prelude::async_trait]
    impl Plugin for LiveStores {
        fn name(&self) -> &'static str {
            "live-stores"
        }

        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            ctx.provide("sessions", Arc::new(self.0.clone()))?;
            ctx.provide("agents", Arc::new(self.1.clone()))?;
            Ok(())
        }
    }

    /// A Host that builds its own persistence runtime over the profile's
    /// Session store holds the writers of the Sessions it creates. A worker
    /// plugin's `sessions.flush` for such a Session (Timeline checks it before
    /// every write) must report the Host writer's durable flush, not `false`.
    #[tokio::test]
    async fn worker_flush_reaches_the_host_writer_of_a_shared_session() {
        let temp = tempfile::tempdir().unwrap();
        let sessions = SessionStore::new();
        let agents = dsh_core_agent::LiveAgentRegistry::new();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&LiveStores(sessions.clone(), agents.clone()))
            .await
            .unwrap();
        runtime
            .mount(&JsonlSessionPersistencePlugin::new(Config {
                root: temp.path().display().to_string(),
                compression: None,
                list_concurrency: None,
            }))
            .await
            .expect("jsonl backend mounts");
        let capture = Capture(Mutex::new(None));
        runtime.mount(&capture).await.unwrap();
        let services = capture.0.lock().unwrap().clone().unwrap();
        let profile = services
            .get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY)
            .expect("profile persistence runtime");
        let host =
            SessionPersistenceRuntime::with_stores(profile.backend(), sessions.clone(), agents);
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from("s-host"),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        host.create_session(header)
            .await
            .expect("host creates the session");
        assert!(host.holds(&SessionId::from("s-host")));
        assert!(!profile.holds(&SessionId::from("s-host")));
        profile.bind_host(&host);
        let handler = SessionPersistenceBridgeHandler::new(services);
        let flushed = handler
            .call("sessions/flush", json!({"id": "s-host"}))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(flushed, json!(true));
        let unknown = handler
            .call("sessions/flush", json!({"id": "s-missing"}))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(unknown, json!(false));
        host.close_all().await.unwrap();
    }

    /// A Host with its own store (the desktop app's chats) is where a worker
    /// plugin finds a chat the profile's store does not hold: the translator
    /// stats and reads the chat it records a translation in.
    #[tokio::test]
    async fn worker_finds_a_chat_saved_in_the_host_store() {
        let profile_root = tempfile::tempdir().unwrap();
        let host_root = tempfile::tempdir().unwrap();
        let sessions = SessionStore::new();
        let agents = dsh_core_agent::LiveAgentRegistry::new();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&LiveStores(sessions.clone(), agents.clone()))
            .await
            .unwrap();
        runtime
            .mount(&JsonlSessionPersistencePlugin::new(Config {
                root: profile_root.path().display().to_string(),
                compression: None,
                list_concurrency: None,
            }))
            .await
            .expect("jsonl backend mounts");
        let capture = Capture(Mutex::new(None));
        runtime.mount(&capture).await.unwrap();
        let services = capture.0.lock().unwrap().clone().unwrap();
        let profile = services
            .get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY)
            .expect("profile persistence runtime");
        let host_store =
            JsonlSessionPersistence::open_root(host_root.path(), JsonlCompression::None)
                .expect("host store opens");
        let host = SessionPersistenceRuntime::with_stores(Arc::new(host_store), sessions, agents);
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from("s-desktop"),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        host.create_session(header)
            .await
            .expect("host creates the chat");
        host.flush_all().await.expect("host saves the chat");
        let handler = SessionPersistenceBridgeHandler::new(services);

        // Before the Host is bound, the profile's store alone answers.
        let unbound = call(&handler, "stat", json!({"id": "s-desktop"})).await;
        assert_eq!(unbound, Value::Null);

        profile.bind_host(&host);
        let stat = call(&handler, "stat", json!({"id": "s-desktop"})).await;
        assert_eq!(stat["header"]["id"], json!("s-desktop"));
        let opened = call(
            &handler,
            "open",
            json!({"id": "s-desktop", "access": "read"}),
        )
        .await;
        let read = call(
            &handler,
            "handle/read",
            json!({"handleId": opened["handleId"], "offset": 0}),
        )
        .await;
        assert!(read["events"].is_array());
        call(
            &handler,
            "handle/close",
            json!({"handleId": opened["handleId"]}),
        )
        .await;
        let missing = call(&handler, "stat", json!({"id": "s-nowhere"})).await;
        assert_eq!(missing, Value::Null);
        host.close_all().await.unwrap();
    }

    /// A worker plugin's `appendPluginRecord` (Timeline, translator) commits
    /// the record to the Host's live Session and answers with every event the worker has not confirmed, through the
    /// record; an invalid record type is refused without touching the log.
    #[tokio::test]
    async fn worker_plugin_records_commit_to_the_host_session() {
        let temp = tempfile::tempdir().unwrap();
        let sessions = SessionStore::new();
        let agents = dsh_core_agent::LiveAgentRegistry::new();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&LiveStores(sessions.clone(), agents.clone()))
            .await
            .unwrap();
        runtime
            .mount(&JsonlSessionPersistencePlugin::new(Config {
                root: temp.path().display().to_string(),
                compression: None,
                list_concurrency: None,
            }))
            .await
            .expect("jsonl backend mounts");
        let capture = Capture(Mutex::new(None));
        runtime.mount(&capture).await.unwrap();
        let services = capture.0.lock().unwrap().clone().unwrap();
        let profile = services
            .get::<SessionPersistenceRuntime>(SessionPersistenceRuntime::SERVICE_KEY)
            .expect("profile persistence runtime");
        let host =
            SessionPersistenceRuntime::with_stores(profile.backend(), sessions.clone(), agents);
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from("s-records"),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        host.create_session(header)
            .await
            .expect("host creates the session");
        profile.bind_host(&host);
        let live = sessions
            .get(&SessionId::from("s-records"))
            .expect("live session");
        let before = live.len();
        let handler = SessionPersistenceBridgeHandler::new(services);

        let answer = handler
            .call(
                "sessions/appendPluginRecord",
                json!({
                    "id": "s-records",
                    "type": "plugin:timeline/tree",
                    "data": {"version": 1, "title": "Plan"},
                    "from": 0,
                }),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(answer["seq"], json!(before));
        let events = answer["events"].as_array().expect("events");
        assert_eq!(
            events.len(),
            before + 1,
            "every unconfirmed event, through the record"
        );
        let record = events.last().unwrap();
        assert_eq!(record["type"], json!("plugin:timeline/tree"));
        assert_eq!(record["seq"], json!(before));
        assert_eq!(record["ignorable"], json!(true));
        assert_eq!(record["data"], json!({"version": 1, "title": "Plan"}));
        assert_eq!(live.len(), before + 1);

        // A worker that already confirmed the log receives only the record.
        let second = handler
            .call(
                "sessions/appendPluginRecord",
                json!({
                    "id": "s-records",
                    "type": "plugin:translator/request",
                    "data": {"text": "hi"},
                    "from": before + 1,
                }),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(second["seq"], json!(before + 1));
        assert_eq!(second["events"].as_array().unwrap().len(), 1);
        let caught_up = handler
            .call(
                "sessions/events",
                json!({"id": "s-records", "from": before}),
            )
            .await
            .unwrap()
            .unwrap();
        let types = caught_up["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["type"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(types, ["plugin:timeline/tree", "plugin:translator/request"]);
        assert!(caught_up.get("more").is_none());

        // A long log comes in parts that join without a gap.
        let start = live.len();
        for _ in 0..3 {
            let data = json!({"text": "x".repeat(EVENTS_PART / 2 + 1)});
            dsh_core_session::units::u023a::append_plugin_record(&live, "plugin:long/record", data).unwrap();
        }
        let mut seqs = Vec::new();
        let mut parts = 0;
        loop {
            let part = handler
                .call("sessions/events", json!({"id": "s-records", "from": start + seqs.len()}))
                .await
                .unwrap()
                .unwrap();
            parts += 1;
            seqs.extend(part["events"].as_array().unwrap().iter().map(|event| event["seq"].as_u64().unwrap() as usize));
            if part["more"] != json!(true) {
                break;
            }
        }
        assert_eq!((parts, seqs), (2, vec![start, start + 1, start + 2]));
        let not_live = handler
            .call("sessions/events", json!({"id": "s-gone", "from": 0}))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(not_live, json!({"events": []}));

        let refused = handler
            .call(
                "sessions/appendPluginRecord",
                json!({"id": "s-records", "type": "timeline/tree", "data": {}, "from": 0}),
            )
            .await
            .expect_err("a type outside the plugin namespace is refused");
        assert!(refused.contains("must be \"plugin:\""), "{refused}");
        assert_eq!(live.len(), start + 3);
        let missing = handler
            .call(
                "sessions/appendPluginRecord",
                json!({"id": "s-gone", "type": "plugin:timeline/tree", "data": {}}),
            )
            .await
            .expect_err("a Session that is not live is refused");
        assert!(missing.contains("not live"), "{missing}");
        host.close_all().await.unwrap();
    }

    /// A worker that dies holding a write handle must not keep the session's
    /// writer: `worker_exited` closes every adopted handle, its id is refused
    /// afterwards, and a new writer can open the session.
    #[tokio::test]
    async fn worker_exit_closes_handles_the_worker_left_open() {
        let temp = tempfile::tempdir().unwrap();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&JsonlSessionPersistencePlugin::new(Config {
                root: temp.path().display().to_string(),
                compression: None,
                list_concurrency: None,
            }))
            .await
            .expect("jsonl backend mounts");
        let capture = Capture(Mutex::new(None));
        runtime.mount(&capture).await.unwrap();
        let handler =
            SessionPersistenceBridgeHandler::new(capture.0.lock().unwrap().clone().unwrap());
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from("s-exit"),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        let created = call(
            &handler,
            "create",
            json!({ "header": serde_json::to_value(&header).unwrap() }),
        )
        .await;
        let leaked = created["handleId"].clone();
        let event = json!({"type": "turn/start", "seq": 0, "time": 100, "data": {"turn": 0}});
        call(&handler, "handle/append", json!({"handleId": leaked, "events": [event]})).await;
        call(&handler, "handle/flush", json!({"handleId": leaked})).await;
        let second_writer_while_leaked = handler
            .call(
                "sessionPersistence/open",
                json!({"id": "s-exit", "access": "write"}),
            )
            .await;
        assert!(
            second_writer_while_leaked.is_err(),
            "the leaked handle holds the writer: {second_writer_while_leaked:?}"
        );

        handler.worker_exited();
        assert!(handler.handles.lock().unwrap().is_empty());
        assert!(
            handler
                .call("sessionPersistence/handle/flush", json!({"handleId": leaked}))
                .await
                .is_err(),
            "a released handle id is refused"
        );
        let mut reopened = None;
        for _ in 0..100 {
            if let Ok(Some(value)) = handler
                .call(
                    "sessionPersistence/open",
                    json!({"id": "s-exit", "access": "write"}),
                )
                .await
            {
                reopened = Some(value);
                break;
            }
            dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let reopened = reopened.expect("a new writer opens once the leaked handle closed");
        assert_eq!(reopened["access"], json!("write"));
        call(&handler, "handle/close", json!({"handleId": reopened["handleId"]})).await;
    }

    /// An idle stop ends the worker's handles like an exit, so the replayed
    /// plugin reopens them instead of holding a dead writer lock.
    #[tokio::test]
    async fn idle_stop_closes_handles_the_worker_held() {
        let temp = tempfile::tempdir().unwrap();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&JsonlSessionPersistencePlugin::new(Config {
                root: temp.path().display().to_string(),
                compression: None,
                list_concurrency: None,
            }))
            .await
            .expect("jsonl backend mounts");
        let capture = Capture(Mutex::new(None));
        runtime.mount(&capture).await.unwrap();
        let handler =
            SessionPersistenceBridgeHandler::new(capture.0.lock().unwrap().clone().unwrap());
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from("s-idle"),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        let created = call(
            &handler,
            "create",
            json!({ "header": serde_json::to_value(&header).unwrap() }),
        )
        .await;
        let handle = created["handleId"].clone();
        handler.worker_suspended();
        assert!(handler.handles.lock().unwrap().is_empty());
        assert!(
            handler
                .call(
                    "sessionPersistence/handle/flush",
                    json!({ "handleId": handle }),
                )
                .await
                .is_err(),
            "a handle of the stopped worker is refused"
        );
    }

    /// The worker projection drives the real JSONL backend end to end:
    /// list/stat on an empty store, create + append + flush + close, then
    /// list/stat/open/read observe the durable events, as oracle consumers
    /// (workspace, schedule, message-feedback) expect.
    #[tokio::test]
    async fn projection_round_trips_through_the_jsonl_backend() {
        let temp = tempfile::tempdir().unwrap();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&JsonlSessionPersistencePlugin::new(Config {
                root: temp.path().display().to_string(),
                compression: None,
                list_concurrency: None,
            }))
            .await
            .expect("jsonl backend mounts");
        let capture = Capture(Mutex::new(None));
        runtime.mount(&capture).await.unwrap();
        let handler =
            SessionPersistenceBridgeHandler::new(capture.0.lock().unwrap().clone().unwrap());

        assert_eq!(handler.call("agents/list", json!({})).await.unwrap(), None);
        // No live session is registered: the oracle flush reports no participation.
        assert_eq!(
            handler.call("sessions/flush", json!({"id": "s-1"})).await.unwrap(),
            Some(Value::Bool(false))
        );
        assert_eq!(call(&handler, "list", json!({})).await, json!([]));
        assert_eq!(call(&handler, "stat", json!({"id": "s-1"})).await, Value::Null);

        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from("s-1"),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        let created = call(
            &handler,
            "create",
            json!({ "header": serde_json::to_value(&header).unwrap() }),
        )
        .await;
        assert_eq!(created["id"], json!("s-1"));
        assert_eq!(created["access"], json!("write"));
        assert_eq!(created["inheritedEventCount"], json!(0));
        let write_id = created["handleId"].clone();
        let event = json!({"type": "turn/start", "seq": 0, "time": 100, "data": {"turn": 0}});
        call(
            &handler,
            "handle/append",
            json!({"handleId": write_id, "events": [event.clone()]}),
        )
        .await;
        call(&handler, "handle/flush", json!({"handleId": write_id})).await;
        call(&handler, "handle/close", json!({"handleId": write_id})).await;
        // Closing twice is a no-op; operations on a closed handle are refused.
        call(&handler, "handle/close", json!({"handleId": write_id})).await;
        assert!(
            handler
                .call(
                    "sessionPersistence/handle/flush",
                    json!({"handleId": write_id})
                )
                .await
                .is_err()
        );

        let listed = call(&handler, "list", json!({})).await;
        assert_eq!(listed.as_array().map(Vec::len), Some(1));
        assert_eq!(listed[0]["header"]["id"], json!("s-1"));
        let stat = call(&handler, "stat", json!({"id": "s-1"})).await;
        assert_eq!(stat["header"]["createdAt"], json!(1_700_000_000_000_i64));
        assert!(stat["revision"].is_string());

        // The file a plugin is told about is the one that holds the events.
        let located = handler
            .call_sync("sessionPersistence/locate", &json!({ "header": listed[0]["header"] }))
            .unwrap()
            .unwrap();
        assert_eq!(located["kind"], "jsonl");
        assert_eq!(call(&handler, "resolveCurrentLog", json!({"id": "s-1"})).await, located["path"]);
        assert!(std::path::Path::new(located["path"].as_str().unwrap()).is_file());
        assert_eq!(call(&handler, "resolveCurrentLog", json!({"id": "missing"})).await, Value::Null);

        let opened = call(&handler, "open", json!({"id": "s-1", "access": "read"})).await;
        assert_eq!(opened["access"], json!("read"));
        assert_eq!(opened["header"]["cwd"], json!("/tmp"));
        let read = call(
            &handler,
            "handle/read",
            json!({"handleId": opened["handleId"], "offset": 0, "length": 1}),
        )
        .await;
        assert_eq!(read["events"], json!([event]));
        assert!(read["eventState"].is_string());
        call(&handler, "handle/close", json!({"handleId": opened["handleId"]})).await;
        assert!(
            handler
                .call("sessionPersistence/open", json!({"id": "missing", "access": "read"}))
                .await
                .is_err()
        );
    }
}
