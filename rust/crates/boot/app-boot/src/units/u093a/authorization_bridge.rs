//! Worker projection owner for oracle `ctx.authorization.registerFlow`.
//!
//! Legacy rows (deepseek-account, mcp oauth, …) register credential flows
//! whose runner lives in the plugin worker. Each registration becomes a native
//! [`AuthorizationFlow`] on the canonical [`AuthorizationService`]; running it
//! invokes the worker runner, and the runner's session calls (`commit`,
//! `notify`, `prompt`) cross back here and are served against the borrowed
//! native session inside `run`, so the session never outlives its attempt.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::{JsBridge, JsHostServiceHandler, NodeJsBridge};
use dsh_credentials_authorization::units::u005b::{
    AuthorizationError, AuthorizationFlow, AuthorizationFlowRegistration, AuthorizationMethod,
    AuthorizationNotice, AuthorizationPrompt, AuthorizationService, AuthorizationSession,
};
use dsh_credentials_credentials::units::u007a::{CredentialKey, CredentialRecord};
use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio::sync::{mpsc, oneshot};

const PREFIX: &str = "authorization/";

enum SessionRequest {
    Commit(CredentialRecord, oneshot::Sender<Result<(), String>>),
    Notify(AuthorizationNotice),
    Prompt(AuthorizationPrompt, oneshot::Sender<Result<String, String>>),
}

type SessionTable = Arc<Mutex<HashMap<String, mpsc::UnboundedSender<SessionRequest>>>>;

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

/// Host-side owner of worker `authorization` projection operations.
pub struct AuthorizationBridgeHandler {
    services: WeakServices,
    bridge: Weak<NodeJsBridge>,
    registrations: Mutex<HashMap<String, AuthorizationFlowRegistration>>,
    sessions: SessionTable,
}

impl AuthorizationBridgeHandler {
    pub fn new(services: WeakServices, bridge: Weak<NodeJsBridge>) -> Self {
        Self {
            services,
            bridge,
            registrations: Mutex::new(HashMap::new()),
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn session(&self, params: &Value) -> Result<mpsc::UnboundedSender<SessionRequest>, String> {
        let id = params
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or("missing authorization session id")?;
        self.sessions
            .lock()
            .expect("authorization sessions poisoned")
            .get(id)
            .cloned()
            .ok_or_else(|| "the authorization attempt has ended".to_owned())
    }

    async fn dispatch(&self, method: &str, params: Value) -> Result<Value, String> {
        match method {
            "registerFlow" => {
                let callback_id = str_param(&params, "callbackId")?.to_owned();
                let service = self
                    .services
                    .get::<AuthorizationService>("authorization")
                    .ok_or("authorization service is not available")?;
                let flow = JsAuthorizationFlow {
                    key: from_json(params.get("key"), "flow key")?,
                    label: str_param(&params, "label")?.to_owned(),
                    methods: from_json(params.get("methods"), "flow methods")?,
                    callback_id: callback_id.clone(),
                    bridge: self.bridge.clone(),
                    sessions: self.sessions.clone(),
                };
                let registration = service
                    .register_flow(Arc::new(flow))
                    .map_err(|error| error.message)?;
                self.registrations
                    .lock()
                    .expect("authorization registrations poisoned")
                    .insert(callback_id, registration);
                Ok(Value::Null)
            }
            "unregisterFlow" => {
                let callback_id = str_param(&params, "callbackId")?;
                // Dropping the registration withdraws the flow and cancels
                // any attempt it is running, as the oracle disposer does.
                let removed = self
                    .registrations
                    .lock()
                    .expect("authorization registrations poisoned")
                    .remove(callback_id);
                drop(removed);
                Ok(Value::Null)
            }
            "cancel" => {
                let key: CredentialKey = from_json(params.get("key"), "credential key")?;
                if let Some(service) = self.services.get::<AuthorizationService>("authorization") {
                    service.cancel(&key);
                }
                Ok(Value::Null)
            }
            "session/commit" => {
                let record: CredentialRecord = from_json(params.get("record"), "credential record")?;
                let (reply, answer) = oneshot::channel();
                self.session(&params)?
                    .send(SessionRequest::Commit(record, reply))
                    .map_err(|_| "the authorization attempt has ended".to_owned())?;
                answer
                    .await
                    .map_err(|_| "the authorization attempt has ended".to_owned())??;
                Ok(Value::Null)
            }
            "session/notify" => {
                let notice: AuthorizationNotice = from_json(params.get("notice"), "notice")?;
                let _ = self.session(&params)?.send(SessionRequest::Notify(notice));
                Ok(Value::Null)
            }
            "session/prompt" => {
                let prompt: AuthorizationPrompt = from_json(params.get("prompt"), "prompt")?;
                let (reply, answer) = oneshot::channel();
                self.session(&params)?
                    .send(SessionRequest::Prompt(prompt, reply))
                    .map_err(|_| "the authorization attempt has ended".to_owned())?;
                let text = answer
                    .await
                    .map_err(|_| "the authorization attempt has ended".to_owned())??;
                Ok(Value::String(text))
            }
            other => Err(format!("unknown authorization operation {other}")),
        }
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for AuthorizationBridgeHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        self.dispatch(method, params).await.map(Some)
    }
}

/// Native face of one worker-registered flow.
struct JsAuthorizationFlow {
    key: CredentialKey,
    label: String,
    methods: Vec<AuthorizationMethod>,
    callback_id: String,
    bridge: Weak<NodeJsBridge>,
    sessions: SessionTable,
}

struct SessionSlot {
    id: String,
    sessions: SessionTable,
}

impl Drop for SessionSlot {
    fn drop(&mut self) {
        self.sessions
            .lock()
            .expect("authorization sessions poisoned")
            .remove(&self.id);
    }
}

#[dsh_prelude::async_trait]
impl AuthorizationFlow for JsAuthorizationFlow {
    fn key(&self) -> &CredentialKey {
        &self.key
    }

    fn label(&self) -> &str {
        &self.label
    }

    fn methods(&self) -> &[AuthorizationMethod] {
        &self.methods
    }

    async fn run(&self, session: &dyn AuthorizationSession) -> Result<(), AuthorizationError> {
        let bridge = self.bridge.upgrade().ok_or_else(|| {
            AuthorizationError::new("the plugin worker has stopped", "FLOW_FAILED")
        })?;
        let session_id = format!(
            "auth-session-{}",
            NEXT_SESSION.fetch_add(1, Ordering::Relaxed)
        );
        let (sender, mut requests) = mpsc::unbounded_channel();
        self.sessions
            .lock()
            .expect("authorization sessions poisoned")
            .insert(session_id.clone(), sender);
        let _slot = SessionSlot {
            id: session_id.clone(),
            sessions: self.sessions.clone(),
        };
        let invoke = bridge.invoke_worker_callback(
            "invokeAuthorizationFlow",
            json!({
                "callbackId": self.callback_id,
                "sessionId": session_id,
                "invocationId": session_id,
                "method": session.method(),
            }),
            None,
        );
        dsh_prelude::tokio::pin!(invoke);
        let cancellation = session.cancellation();
        let mut aborted = false;
        // A session error keeps its oracle code (DECLINED, …) when the runner
        // rethrows it, instead of collapsing to a transport message.
        let mut session_error: Option<AuthorizationError> = None;
        loop {
            dsh_prelude::tokio::select! {
                outcome = &mut invoke => {
                    return match outcome {
                        Ok(_) => Ok(()),
                        Err(message) => Err(session_error
                            .take()
                            .filter(|error| message.contains(&error.message))
                            .unwrap_or_else(|| AuthorizationError::new(message, "FLOW_FAILED"))),
                    };
                }
                Some(request) = requests.recv() => match request {
                    SessionRequest::Commit(record, reply) => {
                        let result = session.commit(record).await;
                        let _ = reply.send(result.as_ref().map(|_| ()).map_err(|e| e.message.clone()));
                        if let Err(error) = result {
                            session_error = Some(error);
                        }
                    }
                    SessionRequest::Notify(notice) => session.notify(notice),
                    SessionRequest::Prompt(prompt, reply) => {
                        let result = session.prompt(prompt).await;
                        let _ = reply.send(result.as_ref().map(Clone::clone).map_err(|e| e.message.clone()));
                        if let Err(error) = result {
                            session_error = Some(error);
                        }
                    }
                },
                _ = cancellation.cancelled(), if !aborted => {
                    aborted = true;
                    let _ = bridge
                        .abort_invocation(&session_id, Some("authorization cancelled".into()))
                        .await;
                }
            }
        }
    }
}

fn str_param<'a>(params: &'a Value, key: &str) -> Result<&'a str, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing {key}"))
}

fn from_json<T: serde::de::DeserializeOwned>(value: Option<&Value>, what: &str) -> Result<T, String> {
    serde_json::from_value(value.cloned().unwrap_or(Value::Null))
        .map_err(|error| format!("invalid {what}: {error}"))
}
