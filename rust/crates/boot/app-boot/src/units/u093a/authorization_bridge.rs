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
    AuthorizationError, AuthorizationFlow, AuthorizationFlowRegistration, AuthorizationInteraction,
    AuthorizationMethod, AuthorizationNotice, AuthorizationPrompt, AuthorizationService,
    AuthorizationSession,
};
use tokio_util::sync::CancellationToken;
use dsh_credentials_credentials::units::u007a::{CredentialKey, CredentialRecord};
use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio::sync::{mpsc, oneshot};
use dsh_prelude::tokio::task::JoinHandle;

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
    begins: Mutex<HashMap<String, CancellationToken>>,
}

/// The error with its code, as the worker reads a coded service error. What a
/// plugin's own flow threw has no code of the service.
fn coded(error: AuthorizationError) -> String {
    if error.code == FLOW_FAILED {
        return error.message;
    }
    json!({ "code": error.code, "message": error.message }).to_string()
}

const FLOW_FAILED: &str = "FLOW_FAILED";

impl AuthorizationBridgeHandler {
    pub fn new(services: WeakServices, bridge: Weak<NodeJsBridge>) -> Self {
        Self {
            services,
            bridge,
            registrations: Mutex::new(HashMap::new()),
            sessions: Arc::new(Mutex::new(HashMap::new())),
            begins: Mutex::new(HashMap::new()),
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
                let registration = service.register_flow(Arc::new(flow)).map_err(coded)?;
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
            "begin" => {
                let begin_id = str_param(&params, "beginId")?.to_owned();
                let key: CredentialKey = from_json(params.get("key"), "credential key")?;
                let method = params.get("method").and_then(Value::as_str).map(str::to_owned);
                let service = self
                    .services
                    .get::<AuthorizationService>("authorization")
                    .ok_or("authorization service is not available")?;
                let token = CancellationToken::new();
                if params.get("aborted").and_then(Value::as_bool) == Some(true) {
                    token.cancel();
                }
                self.begins
                    .lock()
                    .expect("authorization begins poisoned")
                    .insert(begin_id.clone(), token.clone());
                let interaction = Arc::new(JsInteraction {
                    bridge: self.bridge.clone(),
                    notify_id: str_param(&params, "notifyId")?.to_owned(),
                    prompt_id: str_param(&params, "promptId")?.to_owned(),
                    told: Mutex::new(None),
                });
                let outcome = service.begin(key, method, interaction, Some(token)).await;
                self.begins
                    .lock()
                    .expect("authorization begins poisoned")
                    .remove(&begin_id);
                serde_json::to_value(outcome.map_err(coded)?)
                    .map_err(|error| error.to_string())
            }
            "abortBegin" => {
                if let Some(token) = self
                    .begins
                    .lock()
                    .expect("authorization begins poisoned")
                    .get(str_param(&params, "beginId")?)
                {
                    token.cancel();
                }
                Ok(Value::Null)
            }
            "list" => {
                let entries = self
                    .services
                    .get::<AuthorizationService>("authorization")
                    .map(|service| service.list())
                    .unwrap_or_default();
                serde_json::to_value(entries).map_err(|error| error.to_string())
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
    /// The flows' runners lived in the dead worker: withdraw them (dropping a
    /// registration cancels its running attempt), end the attempts' session
    /// channels, and cancel worker-started `begin` calls.
    fn worker_exited(&self) {
        let registrations: Vec<_> = self
            .registrations
            .lock()
            .expect("authorization registrations poisoned")
            .drain()
            .collect();
        if !registrations.is_empty() {
            dsh_prelude::tracing::info!(
                flows = registrations.len(),
                "plugin worker exited: withdrawing its authorization flows"
            );
        }
        drop(registrations);
        self.sessions
            .lock()
            .expect("authorization sessions poisoned")
            .clear();
        for (_, token) in self
            .begins
            .lock()
            .expect("authorization begins poisoned")
            .drain()
        {
            token.cancel();
        }
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        self.dispatch(method, params).await.map(Some)
    }
}

/// Worker-side `AuthorizationInteraction` passed to `authorization.begin`.
struct JsInteraction {
    bridge: Weak<NodeJsBridge>,
    notify_id: String,
    prompt_id: String,
    /// The last notice on its way to the plugin. What follows waits for it, so
    /// a question never arrives before the notice that explains it.
    told: Mutex<Option<JoinHandle<()>>>,
}

#[dsh_prelude::async_trait]
impl AuthorizationInteraction for JsInteraction {
    fn notify(&self, notice: AuthorizationNotice) -> Result<(), String> {
        let Some(bridge) = self.bridge.upgrade() else {
            return Err("the plugin worker has stopped".into());
        };
        let fn_id = self.notify_id.clone();
        let notice = serde_json::to_value(notice).map_err(|error| error.to_string())?;
        let mut told = self.told.lock().expect("sign-in notice poisoned");
        let earlier = told.take();
        *told = Some(dsh_prelude::tokio::spawn(async move {
            if let Some(earlier) = earlier {
                let _ = earlier.await;
            }
            let _ = bridge
                .call_worker_function(&fn_id, vec![notice], Some(std::time::Duration::from_secs(10)))
                .await;
        }));
        Ok(())
    }

    async fn prompt(&self, prompt: AuthorizationPrompt) -> Result<String, AuthorizationError> {
        let bridge = self.bridge.upgrade().ok_or_else(|| {
            AuthorizationError::new("the plugin worker has stopped", "PROMPT_FAILED")
        })?;
        let prompt = serde_json::to_value(prompt)
            .map_err(|error| AuthorizationError::new(error.to_string(), "PROMPT_FAILED"))?;
        let told = self.told.lock().expect("sign-in notice poisoned").take();
        if let Some(told) = told {
            let _ = told.await;
        }
        match bridge.call_worker_function(&self.prompt_id, vec![prompt], None).await {
            Ok(Value::String(answer)) => Ok(answer),
            Ok(other) => Err(AuthorizationError::new(
                format!("authorization prompt answered with a non-string value: {other}"),
                "PROMPT_FAILED",
            )),
            // An oracle AuthorizationDeclinedError keeps its code so the
            // native attempt records the decline.
            Err((message, Some(code))) if code == "DECLINED" => {
                Err(AuthorizationError::new(message, "DECLINED"))
            }
            Err((message, _)) => Err(AuthorizationError::new(message, "PROMPT_FAILED")),
        }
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
            AuthorizationError::new("the plugin worker has stopped", FLOW_FAILED)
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
                            .unwrap_or_else(|| AuthorizationError::new(message, FLOW_FAILED))),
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

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::{EvalScope, EvalValue, JsPluginSpec};
    use dsh_cordis::{Context, Plugin};
    use dsh_credentials_credentials_local::units::u005b::{Config, LocalCredentialProvider};

    struct ProvideAuthorization(Arc<AuthorizationService>, Mutex<Option<WeakServices>>);

    #[dsh_prelude::async_trait]
    impl Plugin for ProvideAuthorization {
        fn name(&self) -> &'static str {
            "provide-authorization"
        }

        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            ctx.provide("authorization", self.0.clone())?;
            *self.1.lock().unwrap() = Some(ctx.weak_services());
            Ok(())
        }
    }

    /// A plugin's sign-in shows its notices before the question that follows
    /// them, each time.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_question_never_overtakes_the_notices_before_it() {
        let temp = tempfile::tempdir().unwrap();
        let credentials = LocalCredentialProvider::open(Config {
            path: Some(temp.path().join("credentials.yaml").display().to_string()),
            dsh_home: Some(temp.path().display().to_string()),
            watch: Some(false),
            debounce_ms: None,
        })
        .await
        .expect("local credentials open");
        let service = Arc::new(AuthorizationService::new(Arc::new(credentials)));
        let mut runtime = dsh_cordis::Runtime::new();
        let provider = ProvideAuthorization(service, Mutex::new(None));
        runtime.mount(&provider).await.unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        bridge.add_host_service_handler(Arc::new(AuthorizationBridgeHandler::new(
            provider.1.lock().unwrap().clone().unwrap(),
            Arc::downgrade(&bridge),
        )));
        std::fs::write(
            temp.path().join("steps.mjs"),
            r#"
export const inject = ['authorization'];
export function apply(ctx) {
  const key = 'probe/steps';
  ctx.authorization.registerFlow({
    key, label: 'Steps', methods: [{ id: 'token', label: 'Token' }],
    async run(session) {
      session.notify({ message: 'first' });
      session.notify({ message: 'second' });
      const code = await session.prompt({ kind: 'text', message: 'code' });
      await session.commit({ kind: 'grant', payload: { code } });
    },
  });
  globalThis.seen = [];
  (async () => {
    for (let round = 0; round < 60; round++) {
      const shown = [];
      await ctx.authorization.begin({ key, interaction: {
        notify: (notice) => { shown.push(notice.message); },
        prompt: async (prompt) => { shown.push(prompt.message); return 'x'; },
      } });
      globalThis.seen.push(shown.join(' '));
    }
  })().catch((error) => { globalThis.seen = [String(error)]; }).finally(() => { globalThis.finished = true; });
}
"#,
        )
        .unwrap();
        let mut scope = EvalScope::new();
        scope.service_names.push("authorization".into());
        let spec = JsPluginSpec::new("steps", "./steps.mjs")
            .with_base_url(temp.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        let read = async |expression: &str| bridge.eval_expression(expression, &EvalScope::new()).await.unwrap();
        let finished = async {
            while read("globalThis.finished === true").await != EvalValue::Value(json!(true)) {
                dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        };
        dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(30), finished)
            .await
            .expect("every sign-in ends");
        assert_eq!(read("globalThis.seen.length").await, EvalValue::Value(json!(60)));
        assert_eq!(
            read("[...new Set(globalThis.seen)]").await,
            EvalValue::Value(json!(["first second code"])),
        );
    }

    /// A flow whose runner lived in a worker that exited is withdrawn from
    /// the canonical service; the oracle disposer would have done the same.
    #[tokio::test]
    async fn worker_exit_withdraws_worker_flows() {
        let temp = tempfile::tempdir().unwrap();
        let credentials = LocalCredentialProvider::open(Config {
            path: Some(temp.path().join("credentials.yaml").display().to_string()),
            dsh_home: Some(temp.path().display().to_string()),
            watch: Some(false),
            debounce_ms: None,
        })
        .await
        .expect("local credentials open");
        let service = Arc::new(AuthorizationService::new(Arc::new(credentials)));
        let mut runtime = dsh_cordis::Runtime::new();
        let provider = ProvideAuthorization(service.clone(), Mutex::new(None));
        runtime.mount(&provider).await.unwrap();
        let handler = AuthorizationBridgeHandler::new(
            provider.1.lock().unwrap().clone().unwrap(),
            Weak::new(),
        );
        let key = CredentialKey::new("probe", "flow").unwrap();
        handler
            .call(
                "authorization/registerFlow",
                json!({
                    "callbackId": "auth-flow-1",
                    "key": serde_json::to_value(&key).unwrap(),
                    "label": "Probe",
                    "methods": [{"id": "token", "label": "Token"}],
                }),
            )
            .await
            .expect("registerFlow succeeds");
        assert!(service.describe(&key).is_some(), "the worker flow is registered");
        let unknown = json!({ "beginId": "b1", "key": "probe/none", "notifyId": "n1", "promptId": "p1" });
        let refused = handler.call("authorization/begin", unknown).await.unwrap_err();
        let refused: Value = serde_json::from_str(&refused.to_string()).expect("the code reaches the worker");
        assert_eq!(refused["code"], "NO_FLOW");
        // What the flow itself failed with stays as it is.
        let failing = json!({ "beginId": "b2", "key": "probe/flow", "notifyId": "n2", "promptId": "p2" });
        let failed = handler.call("authorization/begin", failing).await.unwrap_err();
        assert_eq!(failed, "the plugin worker has stopped");

        handler.worker_exited();
        assert!(service.describe(&key).is_none(), "the dead worker's flow is withdrawn");
        assert!(handler.registrations.lock().unwrap().is_empty());
    }

    /// Ends as its method says: with a record, with an error, or not at all.
    struct Flow(CredentialKey, Vec<AuthorizationMethod>);

    #[dsh_prelude::async_trait]
    impl AuthorizationFlow for Flow {
        fn key(&self) -> &CredentialKey {
            &self.0
        }
        fn label(&self) -> &str {
            "Probe"
        }
        fn methods(&self) -> &[AuthorizationMethod] {
            &self.1
        }
        async fn run(&self, session: &dyn AuthorizationSession) -> Result<(), AuthorizationError> {
            match session.method() {
                "commit" => session.commit(CredentialRecord::Grant { payload: json!({}) }).await,
                "fail" => Err(AuthorizationError::new("no", "NO")),
                _ => std::future::pending().await,
            }
        }
    }

    struct Silent;

    #[dsh_prelude::async_trait]
    impl AuthorizationInteraction for Silent {
        fn notify(&self, _notice: AuthorizationNotice) -> Result<(), String> {
            Ok(())
        }
        async fn prompt(&self, _prompt: AuthorizationPrompt) -> Result<String, AuthorizationError> {
            Ok(String::new())
        }
    }

    /// Every way an attempt ends is told once, with its key free again. A
    /// withdrawn one is an outcome, although it leaves no record.
    #[tokio::test]
    async fn an_ended_sign_in_is_told_once_its_key_is_free() {
        use dsh_credentials_authorization::units::u005b::{AuthorizationSettlement, AuthorizationStatus};
        let temp = tempfile::tempdir().unwrap();
        let credentials = LocalCredentialProvider::open(Config {
            path: Some(temp.path().join("credentials.yaml").display().to_string()),
            dsh_home: Some(temp.path().display().to_string()),
            watch: Some(false),
            debounce_ms: None,
        })
        .await
        .expect("local credentials open");
        let service = Arc::new(AuthorizationService::new(Arc::new(credentials)));
        let key = CredentialKey::new("probe", "flow").unwrap();
        let methods = ["wait", "fail", "commit"]
            .map(|id| AuthorizationMethod { id: id.into(), label: id.into() })
            .to_vec();
        let _registration = service.register_flow(Arc::new(Flow(key.clone(), methods))).unwrap();
        let told = Arc::new(Mutex::new(Vec::new()));
        let (seen, watched) = (told.clone(), Arc::downgrade(&service));
        service.on_settled(Arc::new(move |key, settlement| {
            let busy = watched.upgrade().unwrap().describe(key).unwrap().in_flight;
            seen.lock().unwrap().push((key.to_string(), settlement, busy));
        }));
        let begin = |method: &str| service.begin(key.clone(), Some(method.into()), Arc::new(Silent), None);

        let (withdrawn, ()) = dsh_prelude::tokio::join!(begin("wait"), async {
            dsh_prelude::tokio::task::yield_now().await;
            service.cancel(&key);
        });
        assert_eq!(withdrawn.unwrap().status, AuthorizationStatus::Cancelled);
        assert!(begin("fail").await.is_err());
        assert_eq!(begin("commit").await.unwrap().status, AuthorizationStatus::Authorized);
        // Refused before it began, so nothing ended.
        assert!(begin("unknown").await.is_err());
        let end = |settlement| ("probe/flow".to_owned(), settlement, false);
        assert_eq!(
            *told.lock().unwrap(),
            [
                end(AuthorizationSettlement::Cancelled),
                end(AuthorizationSettlement::Failed),
                end(AuthorizationSettlement::Authorized),
            ]
        );
    }
}
