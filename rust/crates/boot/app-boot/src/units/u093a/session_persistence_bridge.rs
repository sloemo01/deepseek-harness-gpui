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

/// Host-side owner of worker `sessionPersistence` projection operations.
pub struct SessionPersistenceBridgeHandler {
    services: WeakServices,
    handles: Mutex<HashMap<String, Arc<dyn SessionHandle>>>,
    next_handle: AtomicU64,
}

impl SessionPersistenceBridgeHandler {
    pub fn new(services: WeakServices) -> Self {
        Self {
            services,
            handles: Mutex::new(HashMap::new()),
            next_handle: AtomicU64::new(1),
        }
    }

    fn backend(&self) -> Result<Arc<dyn SessionPersistence>, String> {
        self.services
            .get::<SessionPersistenceService>(SessionPersistenceRuntime::PERSISTENCE_SERVICE_KEY)
            .map(|service| service.backend())
            .ok_or_else(|| "sessionPersistence service is not available".to_owned())
    }

    fn handle(&self, params: &Value) -> Result<Arc<dyn SessionHandle>, String> {
        let id = params
            .get("handleId")
            .and_then(Value::as_str)
            .ok_or("missing session handle id")?;
        self.handles
            .lock()
            .expect("session handle table poisoned")
            .get(id)
            .cloned()
            .ok_or_else(|| "session handle is closed".to_owned())
    }

    fn adopt(&self, handle: Box<dyn SessionHandle>) -> Result<Value, String> {
        let handle: Arc<dyn SessionHandle> = Arc::from(handle);
        let handle_id = format!(
            "sp-{}",
            self.next_handle.fetch_add(1, Ordering::Relaxed)
        );
        let facts = json!({
            "handleId": handle_id,
            "id": handle.id(),
            "header": to_json(handle.header())?,
            "inheritedEventCount": handle.inherited_event_count(),
            "access": access_name(handle.access()),
        });
        self.handles
            .lock()
            .expect("session handle table poisoned")
            .insert(handle_id, handle);
        Ok(facts)
    }

    async fn dispatch(&self, method: &str, params: Value) -> Result<Value, String> {
        match method {
            "list" => to_json(&self.backend()?.list().await.map_err(text)?),
            "stat" => {
                let id = session_id(&params)?;
                match self.backend()?.stat(&id).await.map_err(text)? {
                    Some(snapshot) => to_json(&snapshot),
                    None => Ok(Value::Null),
                }
            }
            "flush" => {
                self.backend()?.flush().await.map_err(text)?;
                Ok(Value::Null)
            }
            "open" => {
                let id = session_id(&params)?;
                let access = match params.get("access").and_then(Value::as_str) {
                    Some("read") => SessionAccess::Read,
                    Some("write") => SessionAccess::Write,
                    other => return Err(format!("invalid session access {other:?}")),
                };
                let handle = self.backend()?.open(&id, access).await.map_err(text)?;
                self.adopt(handle)
            }
            "create" => {
                let header: SessionHeader = from_json(params.get("header"), "session header")?;
                let mut options = SessionPersistenceCreateOptions::default();
                if let Some(count) = params.get("inheritedEventCount").filter(|v| !v.is_null()) {
                    options.inherited_event_count =
                        Some(from_json::<SessionLogOffset>(Some(count), "inheritedEventCount")?);
                }
                if let Some(parent) = params.get("parentSource").filter(|v| !v.is_null()) {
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
                let handle = self
                    .backend()?
                    .create(header, options)
                    .await
                    .map_err(text)?;
                self.adopt(handle)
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
                    handle.close().await.map_err(text)?;
                }
                Ok(Value::Null)
            }
            other => Err(format!("unknown sessionPersistence operation {other}")),
        }
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for SessionPersistenceBridgeHandler {
    /// Close every handle the dead worker left open; a write handle holds the
    /// session's writer lock until closed.
    fn worker_exited(&self) {
        let handles: Vec<Arc<dyn SessionHandle>> = self
            .handles
            .lock()
            .expect("session handle table poisoned")
            .drain()
            .map(|(_, handle)| handle)
            .collect();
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
        if service == "sessions/flush" {
            return self.flush_live(&params).await.map(|flushed| Some(Value::Bool(flushed)));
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

/// Activation provider installing [`SessionPersistenceBridgeHandler`] on the
/// worker bridge with a weak view of the root service table.
pub struct SessionPersistenceBridgeProvider {
    pub bridge: Arc<NodeJsBridge>,
    /// Where deferred-row snapshots persist; `None` disables deferral.
    pub profile_dir: Option<std::path::PathBuf>,
}

#[dsh_prelude::async_trait]
impl Plugin for SessionPersistenceBridgeProvider {
    fn name(&self) -> &'static str {
        "session-persistence-bridge"
    }

    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        self.bridge
            .add_host_service_handler(Arc::new(SessionPersistenceBridgeHandler::new(
                ctx.weak_services(),
            )));
        self.bridge.add_host_service_handler(Arc::new(
            super::agent_plane_bridge::CredentialsBridgeHandler {
                services: ctx.weak_services(),
                bridge: Arc::downgrade(&self.bridge),
            },
        ));
        self.bridge.add_host_service_handler(Arc::new(
            super::authorization_bridge::AuthorizationBridgeHandler::new(
                ctx.weak_services(),
                Arc::downgrade(&self.bridge),
            ),
        ));
        // Compatibility mode, the default, imports every market row eagerly as
        // the oracle does. Classifier mode installs the tier-index policy that
        // skips proven-inert market rows and defers lazy candidates; product
        // rows are never deferred in either mode.
        if classifier_load_mode(
            std::env::var("DSH_PLUGIN_LOAD_MODE").ok().as_deref(),
            std::env::var("DSH_NATIVE_LAZY_LOAD").ok().as_deref(),
        ) {
            self.bridge
                .set_activation_policy(Arc::new(InertHostPolicy::new(self.profile_dir.clone())));
        }
        Ok(())
    }
}

/// Whether market plugins load in classifier mode (inert rows skipped, lazy
/// candidates deferred) rather than the default compatibility mode.
/// `DSH_PLUGIN_LOAD_MODE=classifier` selects it, `compat` forces the default;
/// otherwise the older `DSH_NATIVE_LAZY_LOAD=on` (or `1`) still selects it.
fn classifier_load_mode(load_mode: Option<&str>, legacy_lazy: Option<&str>) -> bool {
    match load_mode {
        Some("classifier") => true,
        Some("compat" | "compatibility") => false,
        _ => matches!(legacy_lazy, Some("on" | "1")),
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
mod tests {
    #[test]
    fn market_plugins_load_in_compatibility_mode_unless_classifier_mode_is_chosen() {
        use super::classifier_load_mode as mode;
        assert!(!mode(None, None));
        assert!(!mode(None, Some("off")));
        assert!(!mode(Some("compat"), Some("on")));
        assert!(mode(Some("classifier"), None));
        assert!(mode(None, Some("on")));
        assert!(mode(None, Some("1")));
        assert!(!mode(Some("other"), None));
    }

    #[test]
    fn a_new_key_retires_the_rows_older_snapshot_and_promotion() {
        let snapshot = dsh_cordis::js_bridge::JsLazySnapshot {
            resolved_name: "p".into(),
            declared_inject: vec![],
            tools: vec![],
            commands: vec![],
        };
        let dir = std::env::temp_dir().join(format!("dsh-lazy-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::remove_file(dir.join(super::SNAPSHOT_FILE));
        let policy = super::InertHostPolicy::new(Some(dir.clone()));
        use dsh_cordis::js_bridge::JsActivationPolicy as _;
        policy.store_snapshot("row-a#1", &snapshot);
        policy.store_snapshot("row-b#1", &snapshot);
        policy.promote("row-a#1");
        assert!(policy.load_snapshot("row-a#1").is_none(), "promoted");
        policy.store_snapshot("row-a#1", &snapshot);
        assert!(policy.load_snapshot("row-a#1").is_none(), "a promoted key is never recorded again");
        policy.store_snapshot("row-a#2", &snapshot);
        assert!(policy.load_snapshot("row-a#2").is_some(), "a changed package records afresh");
        let reread = super::InertHostPolicy::new(Some(dir.clone()));
        let stored: super::SnapshotStore =
            serde_json::from_slice(&std::fs::read(dir.join(super::SNAPSHOT_FILE)).unwrap()).unwrap();
        assert_eq!(stored.snapshots.keys().collect::<Vec<_>>(), ["row-a#2", "row-b#1"]);
        assert!(stored.promoted.is_empty(), "the old promotion retired with its key");
        assert!(reread.load_snapshot("row-b#1").is_some(), "persisted across policies");
        std::fs::remove_dir_all(dir).unwrap();
    }

    use super::*;
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_session_session_persistence_jsonl::units::u020b::{
        Config, JsonlSessionPersistencePlugin,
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

/// Leaves a Loader row's module unimported when the exact file the worker
/// would import is proven inert by the plugin classifier, and defers a proven
/// lazy candidate behind its recorded registration snapshot.
struct InertHostPolicy {
    profile_dir: Option<std::path::PathBuf>,
    /// Package name to load mode from the profile's tier index, read once.
    index: std::sync::OnceLock<Option<std::collections::BTreeMap<String, dsh_host_plugin_inventory::tier_index::LoadMode>>>,
    snapshots: std::sync::Mutex<Option<SnapshotStore>>,
}

const SNAPSHOT_FILE: &str = "plugin-lazy-snapshots.json";
const SNAPSHOT_VERSION: u32 = 2;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct SnapshotStore {
    version: u32,
    snapshots: std::collections::BTreeMap<String, dsh_cordis::js_bridge::JsLazySnapshot>,
    promoted: std::collections::BTreeSet<String>,
}

impl SnapshotStore {
    /// Drop every entry of `key`'s row: a row has one live key at a time.
    fn retire_row_of(&mut self, key: &str) {
        let row = |k: &str| k.rsplit_once('#').map(|(row, _)| row.to_owned());
        let Some(this) = row(key) else { return };
        self.snapshots.retain(|k, _| row(k).as_ref() != Some(&this));
        self.promoted.retain(|k| row(k).as_ref() != Some(&this));
    }
}

impl InertHostPolicy {
    fn new(profile_dir: Option<std::path::PathBuf>) -> Self {
        Self {
            profile_dir,
            index: std::sync::OnceLock::new(),
            snapshots: std::sync::Mutex::new(None),
        }
    }

    fn with_store<R>(&self, f: impl FnOnce(&mut SnapshotStore, &std::path::Path) -> R) -> Option<R> {
        let dir = self.profile_dir.as_deref()?;
        let mut guard = self.snapshots.lock().ok()?;
        let store = guard.get_or_insert_with(|| {
            std::fs::read(dir.join(SNAPSHOT_FILE))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<SnapshotStore>(&bytes).ok())
                .filter(|store| store.version == SNAPSHOT_VERSION)
                .unwrap_or(SnapshotStore { version: SNAPSHOT_VERSION, ..SnapshotStore::default() })
        });
        Some(f(store, dir))
    }

    fn save(store: &SnapshotStore, dir: &std::path::Path) {
        let Ok(bytes) = serde_json::to_vec_pretty(store) else { return };
        let temp = dir.join(format!("{SNAPSHOT_FILE}.tmp"));
        if std::fs::write(&temp, bytes).is_ok() {
            let _ = std::fs::rename(&temp, dir.join(SNAPSHOT_FILE));
        }
    }
}

/// The npm package a bare specifier names; `None` for paths.
fn package_name(specifier: &str) -> Option<&str> {
    if specifier.starts_with('.') || specifier.starts_with('/') || specifier.contains(':') {
        return None;
    }
    let mut parts = specifier.splitn(3, '/');
    let first = parts.next()?;
    if first.starts_with('@') {
        let second = parts.next()?;
        Some(&specifier[..first.len() + 1 + second.len()])
    } else {
        Some(first)
    }
}

impl dsh_cordis::js_bridge::JsActivationPolicy for InertHostPolicy {
    fn inert(&self, entry_file: &std::path::Path) -> Option<Option<String>> {
        dsh_host_plugin_inventory::tier_index::inert_host_module(entry_file)
    }

    fn may_defer(&self, specifier: &str) -> bool {
        use dsh_host_plugin_inventory::tier_index::{self, LoadMode};
        // Bundled first-party rows gain nothing (the desktop binds its UI-only
        // ones natively) and would each pay a worker round trip.
        if specifier.starts_with("@deepseek-ai/") || specifier.contains("/node_modules/@deepseek-ai/") {
            return false;
        }
        let index = self.index.get_or_init(|| {
            let dir = self.profile_dir.as_deref()?;
            let index = tier_index::read(dir).ok()??;
            Some(index.plugins.into_iter().map(|(name, plugin)| (name, plugin.load_mode)).collect())
        });
        // Unknown means check: only a recorded eager verdict skips the probe.
        let Some(index) = index else { return true };
        let Some(package) = package_name(specifier) else { return true };
        match index.get(package) {
            Some(LoadMode::Eager | LoadMode::ClientOnly) => false,
            _ => true,
        }
    }

    fn lazy_key(
        &self,
        entry_file: &std::path::Path,
        row: &str,
        specifier: &str,
        config: &serde_json::Value,
    ) -> Option<String> {
        use sha2::Digest as _;
        self.profile_dir.as_ref()?;
        let digest = dsh_host_plugin_inventory::tier_index::lazy_candidate_digest(entry_file)?;
        let mut hasher = sha2::Sha256::new();
        for part in [
            &SNAPSHOT_VERSION.to_string(),
            env!("CARGO_PKG_VERSION"),
            &digest,
            row,
            specifier,
            &serde_json::to_string(config).ok()?,
        ] {
            hasher.update(part.as_bytes());
            hasher.update([0]);
        }
        let digest: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        // The row prefix lets a new key retire the row's older entries.
        Some(format!("{row}#{digest}"))
    }

    fn has_snapshot(&self, row: &str) -> bool {
        let prefix = format!("{row}#");
        self.with_store(|store, _| store.snapshots.keys().any(|key| key.starts_with(&prefix)))
            .unwrap_or(false)
    }

    fn load_snapshot(&self, key: &str) -> Option<dsh_cordis::js_bridge::JsLazySnapshot> {
        self.with_store(|store, _| {
            (!store.promoted.contains(key)).then(|| store.snapshots.get(key).cloned()).flatten()
        })?
    }

    fn store_snapshot(&self, key: &str, snapshot: &dsh_cordis::js_bridge::JsLazySnapshot) {
        self.with_store(|store, dir| {
            if store.promoted.contains(key) || store.snapshots.get(key) == Some(snapshot) {
                return;
            }
            store.retire_row_of(key);
            store.snapshots.insert(key.to_owned(), snapshot.clone());
            Self::save(store, dir);
        });
    }

    fn promote(&self, key: &str) {
        self.with_store(|store, dir| {
            if store.promoted.contains(key) {
                return;
            }
            store.retire_row_of(key);
            store.promoted.insert(key.to_owned());
            Self::save(store, dir);
        });
    }
}
