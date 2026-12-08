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
        // `DSH_NATIVE_LAZY_LOAD=off` imports every row, as the oracle does.
        if !matches!(std::env::var("DSH_NATIVE_LAZY_LOAD").as_deref(), Ok("off" | "0")) {
            self.bridge.set_activation_policy(Arc::new(InertHostPolicy));
        }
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
mod tests {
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
/// would import is proven inert by the plugin classifier.
struct InertHostPolicy;

impl dsh_cordis::js_bridge::JsActivationPolicy for InertHostPolicy {
    fn inert(&self, entry_file: &std::path::Path) -> Option<Option<String>> {
        dsh_host_plugin_inventory::tier_index::inert_host_module(entry_file)
    }
}
