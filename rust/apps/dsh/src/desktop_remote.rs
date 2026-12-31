//! Desktop Host Remote endpoint bridge.
//!
//! The GPUI shell speaks the canonical Connection protocol: unary envelopes at
//! `/api/<endpoint>` and logical streams at `/api/remote.mux`. This module binds
//! both carriers to the native Typert dispatcher instead of leaving the desktop
//! supervisor's `/health` transport without application endpoints.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use dsh_credentials_authorization::units::u005b::{
    AuthorizationError, AuthorizationInteraction, AuthorizationNotice, AuthorizationPrompt,
    AuthorizationService, AuthorizationStatus,
};
use dsh_credentials_credentials::units::u007a::CredentialKey;

use crate::runtime_boot::PermissionPresetComposition;
use dsh_app_web::webhost::desktop_browser::DesktopBrowser;
use dsh_host_webserver::units::u007c::WebServer;
use dsh_api_gateway::units::u001::host_api::{CarrierUnaryResult, TypertGatewayRuntime};
use dsh_api_gateway::units::u001::host_events::RemoteEventBroker;
use dsh_api_gateway::units::u001::protocol::REMOTE_EVENT_RESULT_ENDPOINT;
use dsh_api_gateway::units::u001::types::{
    CancelToken, Interactions, PeerScope, Principal, PrincipalKind,
};
#[cfg(test)]
use dsh_api_remotes::units::u010b::events::{
    AgentHandle, ForwardedWaterfallRequest, HostWaterfallError, WaterfallCall,
};
use dsh_boot_app_boot::units::u093a::RemoteConnectionService;
use dsh_boot_plugin_manager::units::u094b::manager::{PluginManager, PluginManagerRemoteNamespace};
use dsh_core_agent::LiveAgentRegistry;
use dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_host::rpc::{
    Invocation, RemoteBytesResult, RemoteEndpoint, RemoteFailure, RemoteResult, RpcRouter,
};
use dsh_interaction_commands::units::u007c::CommandRuntime;
use dsh_interaction_permission_presets::units::u006b::{
    ApprovalPolicy, LiveSessions, PermissionPresetService, PermissionPresetsConfig,
    PermissionPresetsConfigFile, PermissionSession, SandboxMode,
};
use dsh_interaction_user_approval::units::u009c::ApprovalService;
use dsh_llm_llm::units::u085c::runtime::LlmRuntime;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};
use dsh_preset_agent_preset_registry::units::u103b::Registry as AgentPresetRegistry;

struct GatewayEndpoint {
    endpoint: String,
    gateway: Arc<TypertGatewayRuntime>,
}

fn positional_args(endpoint: &str, args: &[Value]) -> Result<Value, RemoteFailure> {
    let names: &[&str] = match endpoint {
        "settings/update" => &["ns", "patch", "expectedRevision"],
        "settings/replace" => &["ns", "section", "expectedRevision"],
        "settings/mutate" => &["ns", "ops", "expectedRevision"],
        "credentials/describe" => &["refs"],
        "credentials/set" => &["ref", "value"],
        "credentials/unset" => &["ref"],
        "llm/discoverModels" => &["settingsNs", "request"],
        "pluginManager/readBundleDetail" => &["name", "language", "options"],
        "pluginManager/setVersionExemption" => {
            &["packageVersion", "runtimeVersion", "enabled", "acceptRisk"]
        }
        "pluginManager/inspect" | "pluginManager/installBundle" => &["spec", "options"],
        "pluginManager/listVersions" => &["name", "options"],
        "pluginManager/updateBundle" => &["name", "version", "options"],
        "pluginManager/setPluginEnabled" => &["id", "enabled"],
        "pluginManager/setBundleEnabled" => &["name", "enabled"],
        "pluginManager/waitForInstall" | "pluginManager/cancelInstall" => &["requestId"],
        "pluginManager/removeBundle" => &["name"],
        _ => &[],
    };
    if args.len() > names.len() {
        return Err(RemoteFailure {
            code: "gateway/arguments-invalid".into(),
            message: format!(
                "typert gateway: {endpoint}: positional call has {} arguments, expected at most {}",
                args.len(),
                names.len()
            ),
            details: Default::default(),
        });
    }
    let mut object = dsh_prelude::serde_json::Map::new();
    for (index, value) in args.iter().enumerate() {
        if let Some(name) = names.get(index) {
            object.insert((*name).to_owned(), value.clone());
        }
    }
    Ok(Value::Object(object))
}

#[async_trait]
impl RemoteEndpoint for GatewayEndpoint {
    async fn call(&self, invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        match self.call_with_bytes(invocation, payload).await? {
            (value, bytes) if bytes.is_empty() => Ok(value),
            _ => Err(RemoteFailure {
                code: "gateway/internal".into(),
                message: "binary Remote results require a byte-capable carrier".into(),
                details: Default::default(),
            }),
        }
    }

    async fn call_with_bytes(
        &self,
        invocation: Invocation,
        payload: Option<Value>,
    ) -> RemoteBytesResult {
        let payload = payload.ok_or_else(|| RemoteFailure {
            code: "gateway/arguments-invalid".into(),
            message: format!("typert gateway: {}: missing RPC payload", self.endpoint),
            details: Default::default(),
        })?;
        let payload = match payload.get("args") {
            Some(Value::Array(args)) => json!({"args": positional_args(&self.endpoint, args)?}),
            _ => payload,
        };
        let signal = CancelToken::new();
        let peer_id = invocation.peer.as_str().to_owned();
        // One bounded forwarding task per in-flight unary call is the RAII
        // bridge between the Host invocation lifetime and the oracle Remote
        // cancellation signal. It is always aborted when the call returns, so
        // neither the task nor its token retains per-request state.
        let cancellation = signal.clone();
        let cancellation_task = tokio::spawn(async move {
            invocation.cancelled().await;
            cancellation.cancel("Host RPC invocation was cancelled");
        });
        let peer = PeerScope::with_id(
            peer_id,
            Principal {
                kind: PrincipalKind::Owner,
                id: None,
            },
            Interactions::Answer,
            CancelToken::new(),
        );
        let result = self
            .gateway
            .invoke_carrier(&self.endpoint, &payload, peer, signal)
            .await;
        cancellation_task.abort();
        match result {
            Ok(CarrierUnaryResult::Value { value, attachments }) => Ok((Some(value), attachments)),
            Ok(CarrierUnaryResult::Absent) => Ok((None, Vec::new())),
            Err(failure) => Err(RemoteFailure {
                code: failure.code,
                message: failure.message,
                details: failure.details,
            }),
        }
    }
}

/// Unary bridge from one `pluginManager/<method>` endpoint to the booted
/// profile's plugin-manager service. The shell addresses methods with the
/// oracle's named-argument object inside the canonical unary envelope.
struct PluginManagerEndpoint {
    method: &'static str,
    namespace: Arc<PluginManagerRemoteNamespace>,
}

#[async_trait]
impl RemoteEndpoint for PluginManagerEndpoint {
    async fn call(&self, invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        let _ = invocation;
        let args = payload
            .as_ref()
            .and_then(|payload| payload.get("args").cloned())
            .unwrap_or_else(|| json!({}));
        self.namespace
            .invoke(self.method, args)
            .await
            .map(Some)
            .map_err(|failure| RemoteFailure {
                code: failure.code,
                message: failure.message,
                details: failure.details,
            })
    }
}

/// Expose the exact oracle `pluginManager` Remote namespace of the booted
/// profile on the desktop Host router. A profile without the plugin-manager
/// service simply serves no such endpoints, matching the oracle where an
/// absent service has no Remote surface.
pub fn install_plugin_manager_remote(
    router: &mut RpcRouter,
    namespace: Arc<PluginManagerRemoteNamespace>,
) -> anyhow::Result<()> {
    for method in PluginManagerRemoteNamespace::METHODS {
        let endpoint: &'static str = Box::leak(format!("pluginManager/{method}").into_boxed_str());
        register(
            router,
            endpoint,
            Arc::new(PluginManagerEndpoint {
                method,
                namespace: namespace.clone(),
            }),
        )?;
    }
    Ok(())
}

enum RemoteConnectionMethod {
    Status,
    PairingRequests,
}

struct RemoteConnectionEndpoint {
    service: Arc<RemoteConnectionService>,
    method: RemoteConnectionMethod,
}

#[async_trait]
impl RemoteEndpoint for RemoteConnectionEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        match self.method {
            RemoteConnectionMethod::Status => {
                let id = match payload
                    .as_ref()
                    .and_then(|payload| payload.pointer("/args/id"))
                {
                    None | Some(Value::Null) => None,
                    Some(Value::String(id)) => Some(id.as_str()),
                    Some(_) => {
                        return Err(RemoteFailure {
                            code: "gateway/invalid-arguments".into(),
                            message: "remoteConnection/status expects id to be a string or null"
                                .into(),
                            details: Default::default(),
                        });
                    }
                };
                self.service
                    .status(id)
                    .map(Some)
                    .map_err(|error| RemoteFailure {
                        code: "remote-connection/deployment".into(),
                        message: error.to_string(),
                        details: Default::default(),
                    })
            }
            RemoteConnectionMethod::PairingRequests => Ok(Some(self.service.pairing_requests())),
        }
    }
}

pub(crate) fn install_remote_connection(
    router: &mut RpcRouter,
    service: Arc<RemoteConnectionService>,
) -> anyhow::Result<()> {
    for (endpoint, method) in [
        ("remoteConnection/status", RemoteConnectionMethod::Status),
        (
            "remoteConnection/pairingRequests",
            RemoteConnectionMethod::PairingRequests,
        ),
    ] {
        register(
            router,
            endpoint,
            Arc::new(RemoteConnectionEndpoint {
                service: service.clone(),
                method,
            }),
        )?;
    }
    Ok(())
}

fn register(
    router: &mut RpcRouter,
    endpoint: &str,
    target: Arc<dyn RemoteEndpoint>,
) -> anyhow::Result<()> {
    router
        .register(endpoint, target)
        .map_err(|error| anyhow::anyhow!("desktop host Remote registration failed: {error}"))
}

const AUTHORIZATION_MAX_ACTIVE: usize = 8;
const AUTHORIZATION_MAX_ATTEMPTS: usize = 16;
const AUTHORIZATION_MAX_NOTICES: usize = 16;
const AUTHORIZATION_TEXT_LIMIT: usize = 4096;

fn authorization_failure(code: &str, message: impl Into<String>) -> RemoteFailure {
    RemoteFailure {
        code: format!("authorization/{code}"),
        message: message.into(),
        details: Default::default(),
    }
}

fn bounded_authorization_text(value: &str) -> String {
    value.chars().take(AUTHORIZATION_TEXT_LIMIT).collect()
}

fn bounded_notice(notice: AuthorizationNotice) -> AuthorizationNotice {
    AuthorizationNotice {
        message: bounded_authorization_text(&notice.message),
        url: notice.url.as_deref().map(bounded_authorization_text),
        code: notice.code.as_deref().map(bounded_authorization_text),
    }
}

struct PendingAuthorizationPrompt {
    prompt: AuthorizationPrompt,
    answer: tokio::sync::oneshot::Sender<Result<String, AuthorizationError>>,
}

enum AuthorizationTerminal {
    Authorized,
    Cancelled,
    Failed { code: String, message: String },
}

struct HostedAuthorizationAttempt {
    key: CredentialKey,
    method: String,
    notices: VecDeque<AuthorizationNotice>,
    prompt: Option<PendingAuthorizationPrompt>,
    terminal: Option<AuthorizationTerminal>,
}

#[derive(Default)]
struct AuthorizationAttempts {
    attempts: Mutex<HashMap<String, HostedAuthorizationAttempt>>,
}

impl AuthorizationAttempts {
    fn prune(attempts: &mut HashMap<String, HostedAuthorizationAttempt>) {
        while attempts.len() >= AUTHORIZATION_MAX_ATTEMPTS {
            let finished = attempts
                .iter()
                .find_map(|(id, attempt)| attempt.terminal.is_some().then(|| id.clone()));
            let Some(id) = finished else {
                break;
            };
            attempts.remove(&id);
        }
    }

    fn finish(&self, attempt_id: &str, terminal: AuthorizationTerminal) {
        if let Some(attempt) = self
            .attempts
            .lock()
            .expect("authorization attempts poisoned")
            .get_mut(attempt_id)
        {
            attempt.prompt = None;
            attempt.terminal = Some(terminal);
        }
    }
}

struct DesktopAuthorizationInteraction {
    attempt_id: String,
    attempts: Arc<AuthorizationAttempts>,
}

#[async_trait]
impl AuthorizationInteraction for DesktopAuthorizationInteraction {
    fn notify(&self, notice: AuthorizationNotice) -> Result<(), String> {
        let mut attempts = self
            .attempts
            .attempts
            .lock()
            .expect("authorization attempts poisoned");
        let attempt = attempts
            .get_mut(&self.attempt_id)
            .ok_or_else(|| "authorization attempt is no longer available".to_owned())?;
        if attempt.notices.len() == AUTHORIZATION_MAX_NOTICES {
            attempt.notices.pop_front();
        }
        attempt.notices.push_back(bounded_notice(notice));
        Ok(())
    }

    async fn prompt(&self, prompt: AuthorizationPrompt) -> Result<String, AuthorizationError> {
        let (answer, response) = tokio::sync::oneshot::channel();
        {
            let mut attempts = self
                .attempts
                .attempts
                .lock()
                .expect("authorization attempts poisoned");
            let Some(attempt) = attempts.get_mut(&self.attempt_id) else {
                return Err(AuthorizationError::new(
                    "authorization attempt is no longer available",
                    "SURFACE_CLOSED",
                ));
            };
            attempt.prompt = Some(PendingAuthorizationPrompt { prompt, answer });
        }
        response.await.map_err(|_| {
            AuthorizationError::new("authorization surface closed", "SURFACE_CLOSED")
        })?
    }
}

fn authorization_arg<'a>(payload: &'a Option<Value>, name: &str) -> Option<&'a Value> {
    payload.as_ref()?.get("args")?.get(name)
}

fn authorization_string_arg(
    payload: &Option<Value>,
    endpoint: &str,
    name: &str,
) -> Result<String, RemoteFailure> {
    authorization_arg(payload, name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| {
            authorization_failure(
                "arguments-invalid",
                format!("{endpoint} requires a string {name}"),
            )
        })
}

fn authorization_snapshot(attempt_id: &str, attempt: &HostedAuthorizationAttempt) -> Value {
    let (status, error) = match &attempt.terminal {
        None => ("running", Value::Null),
        Some(AuthorizationTerminal::Authorized) => ("authorized", Value::Null),
        Some(AuthorizationTerminal::Cancelled) => ("cancelled", Value::Null),
        Some(AuthorizationTerminal::Failed { code, message }) => {
            ("failed", json!({ "code": code, "message": message }))
        }
    };
    json!({
        "attemptId": attempt_id,
        "key": attempt.key.as_str(),
        "method": attempt.method,
        "status": status,
        "notices": attempt.notices,
        "prompt": attempt.prompt.as_ref().map(|pending| &pending.prompt),
        "error": error,
    })
}

struct AuthorizationListEndpoint {
    service: Arc<AuthorizationService>,
}

#[async_trait]
impl RemoteEndpoint for AuthorizationListEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        empty_arguments("authorization/list", &payload)?;
        let signed_in = self.service.signed_in().await.map_err(sign_out_failure)?;
        let entries = self
            .service
            .list()
            .into_iter()
            .map(|entry| {
                let stored = signed_in.contains(&entry.key);
                let mut value = serde_json::to_value(entry)?;
                value["signedIn"] = json!(stored);
                Ok(value)
            })
            .collect::<Result<Vec<Value>, serde_json::Error>>()
            .map_err(|error| authorization_failure("invalid", error.to_string()))?;
        Ok(Some(json!({ "entries": entries })))
    }
}

fn sign_out_failure(error: AuthorizationError) -> RemoteFailure {
    let code = match error.code {
        "NO_FLOW" => "no-flow",
        "ALREADY_IN_FLIGHT" => "already-in-flight",
        _ => "store-failed",
    };
    authorization_failure(code, error.message)
}

struct AuthorizationSignOutEndpoint {
    service: Arc<AuthorizationService>,
}

#[async_trait]
impl RemoteEndpoint for AuthorizationSignOutEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        let key = authorization_string_arg(&payload, "authorization/signOut", "key")?;
        let key = CredentialKey::parse(key)
            .map_err(|error| authorization_failure("arguments-invalid", error.to_string()))?;
        self.service.sign_out(&key).await.map_err(sign_out_failure)?;
        Ok(Some(json!({ "signedOut": true })))
    }
}

struct AuthorizationBeginEndpoint {
    service: Arc<AuthorizationService>,
    attempts: Arc<AuthorizationAttempts>,
}

#[async_trait]
impl RemoteEndpoint for AuthorizationBeginEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        let key_value = authorization_string_arg(&payload, "authorization/begin", "key")?;
        let key = CredentialKey::parse(key_value)
            .map_err(|error| authorization_failure("arguments-invalid", error.to_string()))?;
        let method = match authorization_arg(&payload, "method") {
            None | Some(Value::Null) => None,
            Some(value) => Some(value.as_str().map(str::to_owned).ok_or_else(|| {
                authorization_failure(
                    "arguments-invalid",
                    "authorization/begin requires method to be a string",
                )
            })?),
        };
        let entry = self.service.describe(&key).ok_or_else(|| {
            authorization_failure(
                "no-flow",
                format!("no authorization flow is registered for \"{key}\""),
            )
        })?;
        if entry.in_flight {
            return Err(authorization_failure(
                "already-in-flight",
                format!("an authorization attempt for \"{key}\" is already running"),
            ));
        }
        if let Some(method) = method.as_deref()
            && !entry.methods.iter().any(|candidate| candidate.id == method)
        {
            return Err(authorization_failure(
                "unknown-method",
                format!("authorization flow for \"{key}\" offers no method \"{method}\""),
            ));
        }
        let method = method.unwrap_or_else(|| entry.methods[0].id.clone());
        let attempt_id = uuid::Uuid::new_v4().to_string();
        {
            let mut attempts = self
                .attempts
                .attempts
                .lock()
                .expect("authorization attempts poisoned");
            if attempts
                .values()
                .filter(|attempt| attempt.terminal.is_none())
                .count()
                >= AUTHORIZATION_MAX_ACTIVE
            {
                return Err(authorization_failure(
                    "busy",
                    "too many authorization attempts are active",
                ));
            }
            AuthorizationAttempts::prune(&mut attempts);
            attempts.insert(
                attempt_id.clone(),
                HostedAuthorizationAttempt {
                    key: key.clone(),
                    method: method.clone(),
                    notices: VecDeque::new(),
                    prompt: None,
                    terminal: None,
                },
            );
        }
        let service = self.service.clone();
        let attempts = self.attempts.clone();
        let interaction_attempt = attempt_id.clone();
        let finish_attempt = attempt_id.clone();
        tokio::spawn(async move {
            let interaction: Arc<dyn AuthorizationInteraction> =
                Arc::new(DesktopAuthorizationInteraction {
                    attempt_id: interaction_attempt,
                    attempts: attempts.clone(),
                });
            let outcome = service.begin(key, Some(method), interaction, None).await;
            let terminal = match outcome {
                Ok(outcome) if outcome.status == AuthorizationStatus::Authorized => {
                    AuthorizationTerminal::Authorized
                }
                Ok(_) => AuthorizationTerminal::Cancelled,
                Err(error) => AuthorizationTerminal::Failed {
                    code: error.code.to_owned(),
                    message: bounded_authorization_text(&error.message),
                },
            };
            attempts.finish(&finish_attempt, terminal);
        });
        Ok(Some(json!({ "attemptId": attempt_id })))
    }
}

struct AuthorizationStatusEndpoint {
    attempts: Arc<AuthorizationAttempts>,
}

#[async_trait]
impl RemoteEndpoint for AuthorizationStatusEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        let attempt_id = authorization_string_arg(&payload, "authorization/status", "attemptId")?;
        let attempts = self
            .attempts
            .attempts
            .lock()
            .expect("authorization attempts poisoned");
        let attempt = attempts.get(&attempt_id).ok_or_else(|| {
            authorization_failure(
                "unknown-attempt",
                format!("authorization attempt \"{attempt_id}\" is unknown"),
            )
        })?;
        Ok(Some(authorization_snapshot(&attempt_id, attempt)))
    }
}

struct AuthorizationAnswerEndpoint {
    attempts: Arc<AuthorizationAttempts>,
}

#[async_trait]
impl RemoteEndpoint for AuthorizationAnswerEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        let attempt_id = authorization_string_arg(&payload, "authorization/answer", "attemptId")?;
        let answer = authorization_string_arg(&payload, "authorization/answer", "answer")?;
        let pending = {
            let mut attempts = self
                .attempts
                .attempts
                .lock()
                .expect("authorization attempts poisoned");
            let attempt = attempts.get_mut(&attempt_id).ok_or_else(|| {
                authorization_failure(
                    "unknown-attempt",
                    format!("authorization attempt \"{attempt_id}\" is unknown"),
                )
            })?;
            attempt.prompt.take().ok_or_else(|| {
                authorization_failure(
                    "no-prompt",
                    format!("authorization attempt \"{attempt_id}\" is not waiting for input"),
                )
            })?
        };
        let _ = pending.answer.send(Ok(answer));
        Ok(Some(json!({ "accepted": true })))
    }
}

struct AuthorizationCancelEndpoint {
    service: Arc<AuthorizationService>,
    attempts: Arc<AuthorizationAttempts>,
}

#[async_trait]
impl RemoteEndpoint for AuthorizationCancelEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        let attempt_id = authorization_string_arg(&payload, "authorization/cancel", "attemptId")?;
        let key = {
            let mut attempts = self
                .attempts
                .attempts
                .lock()
                .expect("authorization attempts poisoned");
            let attempt = attempts.get_mut(&attempt_id).ok_or_else(|| {
                authorization_failure(
                    "unknown-attempt",
                    format!("authorization attempt \"{attempt_id}\" is unknown"),
                )
            })?;
            attempt.prompt = None;
            attempt.key.clone()
        };
        self.service.cancel(&key);
        Ok(Some(json!({ "cancelled": true })))
    }
}

/// Expose interactive credential-authorization flows to the owner desktop shell.
/// The service remains the protocol owner; these endpoints only carry its neutral
/// notices and prompts. Attempt snapshots are capped because they are transport
/// state, not durable authorization data.
pub fn install_authorization_remote(
    router: &mut RpcRouter,
    service: Arc<AuthorizationService>,
) -> anyhow::Result<()> {
    let attempts = Arc::new(AuthorizationAttempts::default());
    register(
        router,
        "authorization/list",
        Arc::new(AuthorizationListEndpoint {
            service: service.clone(),
        }),
    )?;
    register(
        router,
        "authorization/begin",
        Arc::new(AuthorizationBeginEndpoint {
            service: service.clone(),
            attempts: attempts.clone(),
        }),
    )?;
    register(
        router,
        "authorization/status",
        Arc::new(AuthorizationStatusEndpoint {
            attempts: attempts.clone(),
        }),
    )?;
    register(
        router,
        "authorization/answer",
        Arc::new(AuthorizationAnswerEndpoint {
            attempts: attempts.clone(),
        }),
    )?;
    register(
        router,
        "authorization/cancel",
        Arc::new(AuthorizationCancelEndpoint {
            service: service.clone(),
            attempts,
        }),
    )?;
    register(
        router,
        "authorization/signOut",
        Arc::new(AuthorizationSignOutEndpoint { service }),
    )?;
    Ok(())
}

fn empty_arguments(endpoint: &str, payload: &Option<Value>) -> Result<(), RemoteFailure> {
    let empty = payload
        .as_ref()
        .and_then(|payload| payload.get("args"))
        .is_none_or(|args| {
            args.as_object().is_some_and(|args| args.is_empty())
                || args.as_array().is_some_and(|args| args.is_empty())
                || args.is_null()
        });
    if empty {
        return Ok(());
    }
    Err(RemoteFailure {
        code: "gateway/arguments-invalid".into(),
        message: format!("{endpoint} accepts no arguments"),
        details: Default::default(),
    })
}

struct DesktopActivateEndpoint {
    activation: tokio::sync::watch::Sender<bool>,
}

#[async_trait]
impl RemoteEndpoint for DesktopActivateEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        empty_arguments("desktop/activate", &payload)?;
        self.activation.send_replace(true);
        Ok(None)
    }
}

#[async_trait]
impl dsh_host::rpc::EarlyEndpoint for DesktopActivateEndpoint {
    async fn try_call(&self, payload: &Option<Value>) -> Option<RemoteResult> {
        if let Err(error) = empty_arguments("desktop/activate", payload) {
            return Some(Err(error));
        }
        self.activation.send_replace(true);
        Some(Ok(None))
    }
}

/// Register the shell's post-first-content activation signal. This private
/// endpoint exists only on the staged early router: it starts deferred profile
/// composition without making ambient startup subscriptions do so.
pub fn install_desktop_activation_remote(
    router: &mut RpcRouter,
    activation: tokio::sync::watch::Sender<bool>,
) -> anyhow::Result<()> {
    router
        .register_early(
            "desktop/activate",
            Arc::new(DesktopActivateEndpoint { activation }),
        )
        .map_err(|error| anyhow::anyhow!("{error}"))
}

struct BrowserLinkEndpoint {
    browser: Arc<DesktopBrowser>,
    webserver: Arc<WebServer>,
    window: &'static str,
}

#[async_trait]
impl RemoteEndpoint for BrowserLinkEndpoint {
    async fn call(&self, invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        empty_arguments("desktop/browserLink", &payload)?;
        let refused = |code: &str, message: &str| RemoteFailure {
            code: code.into(),
            message: message.into(),
            details: Default::default(),
        };
        if invocation.peer.as_str() != self.window {
            return Err(refused(
                "desktop/window-only",
                "Only the app's own window can open a browser.",
            ));
        }
        if !crate::desktop::serves_browser_page() {
            return Err(refused(
                "desktop/browser-missing",
                "This build does not include the browser version.",
            ));
        }
        let Some(port) = self.webserver.port() else {
            return Err(refused("desktop/starting", "The app is still starting."));
        };
        let url = self.browser.link(&format!("http://127.0.0.1:{port}"));
        Ok(Some(json!({ "url": url })))
    }
}

/// Register the endpoint that answers `window` with a one-time address of the
/// browser version. Every other peer is refused.
pub fn install_browser_link_remote(
    router: &mut RpcRouter,
    browser: Arc<DesktopBrowser>,
    webserver: Arc<WebServer>,
    window: &'static str,
) -> anyhow::Result<()> {
    let endpoint = BrowserLinkEndpoint { browser, webserver, window };
    router
        .register("desktop/browserLink", Arc::new(endpoint))
        .map_err(|error| anyhow::anyhow!("{error}"))
}

struct AgentPresetListEndpoint {
    registry: Arc<AgentPresetRegistry>,
}

#[async_trait]
impl RemoteEndpoint for AgentPresetListEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        empty_arguments("agentPresets/list", &payload)?;
        serde_json::to_value(self.registry.remote_export_list().await)
            .map(Some)
            .map_err(|error| RemoteFailure {
                code: "agent-preset/invalid".into(),
                message: error.to_string(),
                details: Default::default(),
            })
    }
}

struct AgentPresetReadEndpoint {
    registry: Arc<AgentPresetRegistry>,
}

#[async_trait]
impl RemoteEndpoint for AgentPresetReadEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        let args = payload
            .as_ref()
            .and_then(|payload| payload.get("args"))
            .and_then(Value::as_object);
        let id = args
            .and_then(|args| args.get("agentPreset"))
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty());
        let Some(id) = id else {
            return Err(RemoteFailure {
                code: "gateway/input-invalid".into(),
                message: "agentPresets/read requires an agentPreset string".into(),
                details: Default::default(),
            });
        };
        let exact_keys = args.is_some_and(|args| args.len() == 1);
        if !exact_keys {
            return Err(RemoteFailure {
                code: "gateway/arguments-invalid".into(),
                message: "agentPresets/read accepts exactly agentPreset".into(),
                details: Default::default(),
            });
        }
        let document = self
            .registry
            .remote_read_result(id)
            .map_err(|error| RemoteFailure {
                code: error.code.as_str().into(),
                message: error.message,
                details: error.details.as_object().cloned().unwrap_or_default(),
            })?;
        serde_json::to_value(document)
            .map(Some)
            .map_err(|error| RemoteFailure {
                code: "agent-preset/invalid".into(),
                message: error.to_string(),
                details: Default::default(),
            })
    }
}

struct DesktopLiveSessions(std::sync::Weak<dsh_app_web::backend::BrowserBackend>);

impl LiveSessions for DesktopLiveSessions {
    fn get(&self, id: &dsh_core::ids::SessionId) -> Option<Arc<dyn PermissionSession>> {
        self.0.upgrade()?.live_permission_session(id)
    }
}

struct PermissionCatalogEndpoint {
    service: Arc<PermissionPresetService>,
}

#[async_trait]
impl RemoteEndpoint for PermissionCatalogEndpoint {
    async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        empty_arguments("permissionPresets/catalog", &payload)?;
        let catalog = self.service.catalog().map_err(|error| RemoteFailure {
            code: "gateway/bad-request".into(),
            message: error.to_string(),
            details: Default::default(),
        })?;
        serde_json::to_value(catalog)
            .map(Some)
            .map_err(|error| RemoteFailure {
                code: "gateway/internal".into(),
                message: error.to_string(),
                details: Default::default(),
            })
    }
}

fn permission_service(
    composition: PermissionPresetComposition,
    backend: &Arc<dsh_app_web::backend::BrowserBackend>,
) -> anyhow::Result<Arc<PermissionPresetService>> {
    let live = Arc::downgrade(backend);
    let defaults = live.clone();
    permission_service_with(
        composition,
        move || defaults.upgrade()?.permission_default_preset(),
        Arc::new(DesktopLiveSessions(live)),
    )
}

/// The presets while the profile boots, for plugins that read them in `apply`:
/// the backend that knows the live Sessions opens after every plugin.
pub(crate) fn starting_permission_service(
    composition: PermissionPresetComposition,
    saved_settings: Option<&Value>,
) -> anyhow::Result<Arc<PermissionPresetService>> {
    struct NoSessions;
    impl LiveSessions for NoSessions {
        fn get(&self, _id: &dsh_core::ids::SessionId) -> Option<Arc<dyn PermissionSession>> {
            None
        }
    }
    let saved = saved_settings
        .and_then(|saved| saved.pointer("/permission/value/defaultPreset"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    permission_service_with(composition, move || saved.clone(), Arc::new(NoSessions))
}

fn permission_service_with(
    composition: PermissionPresetComposition,
    saved_default: impl Fn() -> Option<String> + Send + Sync + 'static,
    live: Arc<dyn LiveSessions>,
) -> anyhow::Result<Arc<PermissionPresetService>> {
    let file: PermissionPresetsConfigFile = serde_json::from_value(composition.config)?;
    let configured_default = file.default_preset.clone();
    let config = PermissionPresetsConfig::from_file(file)
        .with_volatile_default(Arc::new(move || saved_default().or_else(|| configured_default.clone())));
    let sandbox = match composition.shell_sandbox_mode.as_deref() {
        Some("read-only") => Some(SandboxMode::ReadOnly),
        Some("workspace-write") => Some(SandboxMode::WorkspaceWrite),
        Some("danger-full-access") => Some(SandboxMode::DangerFullAccess),
        Some(value) => anyhow::bail!("unknown composed sandbox mode: {value}"),
        None => None,
    };
    let approval = match composition.approval_default_policy.as_deref() {
        Some("ask") => Some(ApprovalPolicy::Ask),
        Some("never") => Some(ApprovalPolicy::Never),
        Some(value) => anyhow::bail!("unknown composed approval policy: {value}"),
        None => None,
    };
    PermissionPresetService::new(
        config,
        sandbox,
        approval,
        live,
    )
    .map(Arc::new)
    .map_err(|error| anyhow::anyhow!("{error}"))
}

pub(crate) struct DesktopProfileRuntime {
    /// Directory of the booted profile (its `package.json` and patch file).
    /// Backend services that read the composed profile, such as the plugin
    /// market and speech, must read this one, not a backend-local copy.
    pub profile_dir: Option<std::path::PathBuf>,
    pub tools: Arc<ToolRegistry>,
    pub agents: LiveAgentRegistry,
    pub commands: Arc<CommandRuntime>,
    pub approval: Option<Arc<ApprovalService>>,
    pub event_broker: Option<RemoteEventBroker>,
    pub provider_settings: Option<dsh_api_settings_controller::units::u006b::SettingsFormsAdapter>,
    /// The booted profile's `$DSH_HOME/.credentials.yaml` store.
    pub credentials:
        Option<Arc<dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider>>,
    /// JavaScript compatibility bridge of the booted profile, when it has one.
    pub web_bridge: Option<Arc<dsh_cordis::js_bridge::JsCompatFacade>>,
    /// Cordis event plane the profile's api-remotes source forwards onto `$events`.
    pub event_plane: Option<Arc<dsh_cordis::EventPlane>>,
    /// Late lookups into the booted profile's services (background jobs).
    pub services: Option<dsh_cordis::WeakServices>,
}

/// Compose the native browser/desktop command plane and register its unary
/// Remote endpoints on the desktop Host router. The returned gateway is also
/// installed as the `/api/remote.mux` stream owner.
#[allow(clippy::too_many_arguments)]
pub async fn install_desktop_remote(
    router: &mut RpcRouter,
    state_root: &Path,
    llm_runtime: Option<Arc<LlmRuntime>>,
    default_model: Option<Arc<AgentDefaultModelConfig>>,
    agent_presets: Option<Arc<AgentPresetRegistry>>,
    permission_presets: Option<PermissionPresetComposition>,
    plugin_manager: Option<Arc<PluginManager>>,
    profile: Option<DesktopProfileRuntime>,
) -> anyhow::Result<Arc<TypertGatewayRuntime>> {
    install_desktop_remote_with(
        router,
        state_root,
        llm_runtime,
        default_model,
        agent_presets,
        permission_presets,
        plugin_manager,
        profile,
        DesktopEarlyState::default(),
    )
    .await
}

/// The endpoints and streams a staged desktop Host serves before its profile
/// has booted: `session/list` from the verified list index once the booted
/// composition's fingerprint is known, and `workspace/follow` from the stores
/// the backend later owns.
pub fn install_desktop_early_remote(
    router: RpcRouter,
    state_root: &Path,
    stores: Arc<dsh_app_web::backend::BackendStores>,
    composition: tokio::sync::watch::Receiver<Option<Option<String>>>,
    agent_presets: tokio::sync::watch::Receiver<Option<Value>>,
) -> anyhow::Result<RpcRouter> {
    let surface = Arc::new(dsh_app_web::backend::EarlySurface::new(state_root, stores));
    let mut router = router.with_early_streams(
        surface.workspace_gateway(),
        vec!["workspace/follow".to_owned()],
    );
    router
        .register_early(
            "agentPresets/list",
            Arc::new(EarlyAgentPresetList {
                roster: agent_presets,
            }),
        )
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    router
        .register_early(
            "session/events",
            Arc::new(EarlySessionEvents {
                surface: surface.clone(),
            }),
        )
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    router
        .register_early(
            "session/list",
            Arc::new(EarlySessionList {
                surface,
                composition,
            }),
        )
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    Ok(router)
}

/// `agentPresets/list` before the backend opens. The roster is derived from
/// the composed declarations; activation later replaces it with mount health.
struct EarlyAgentPresetList {
    roster: tokio::sync::watch::Receiver<Option<Value>>,
}

#[async_trait]
impl dsh_host::rpc::EarlyEndpoint for EarlyAgentPresetList {
    async fn try_call(&self, payload: &Option<Value>) -> Option<RemoteResult> {
        if payload.as_ref() != Some(&json!({ "args": {} })) {
            return None;
        }
        let mut roster = self.roster.clone();
        let value = roster.wait_for(Option::is_some).await.ok()?.clone()?;
        Some(Ok(Some(value)))
    }
}

/// `session/list` before the backend opens. It answers only the argument-free
/// request (`{"args": {}}`) and only while every row is served by the verified index under the
/// record of the composition being booted; otherwise the backend answers.
struct EarlySessionList {
    surface: Arc<dsh_app_web::backend::EarlySurface>,
    composition: tokio::sync::watch::Receiver<Option<Option<String>>>,
}

#[async_trait]
impl dsh_host::rpc::EarlyEndpoint for EarlySessionList {
    async fn try_call(&self, payload: &Option<Value>) -> Option<RemoteResult> {
        if payload.as_ref() != Some(&json!({ "args": {} })) {
            return None;
        }
        let mut composition = self.composition.clone();
        // A boot that fails before composing drops the sender; the request
        // then defers to the (abandoned) full surface.
        let fingerprint = composition
            .wait_for(Option::is_some)
            .await
            .ok()?
            .clone()
            .flatten()?;
        let value = self.surface.session_list(&fingerprint).await?;
        Some(Ok(Some(value)))
    }
}

/// `session/events` before the backend opens: the newest history page of a
/// top-level Session from its stored log, so a client can show the
/// transcript while its `session/follow` waits for the backend. Other
/// requests defer to the backend.
struct EarlySessionEvents {
    surface: Arc<dsh_app_web::backend::EarlySurface>,
}

#[async_trait]
impl dsh_host::rpc::EarlyEndpoint for EarlySessionEvents {
    async fn try_call(&self, payload: &Option<Value>) -> Option<RemoteResult> {
        let args = payload.as_ref()?.get("args")?.as_object()?;
        if args.len() != 1 {
            return None;
        }
        let value = self.surface.session_events(args.get("request")?).await?;
        Some(Ok(Some(value)))
    }
}

/// State a staged desktop Host shares with its full Remote surface.
#[derive(Default)]
pub struct DesktopEarlyState {
    /// Stores the Host opened before its profile booted.
    pub stores: Option<Arc<dsh_app_web::backend::BackendStores>>,
    /// Fingerprint of the booted composition, under which the backend
    /// records the inputs its list rows are keyed on.
    pub composition_fingerprint: Option<String>,
    /// Receives the opened backend, which the Host keeps to refresh the
    /// Session-list index at shutdown.
    pub backend: Option<Arc<std::sync::OnceLock<Arc<dsh_app_web::backend::BrowserBackend>>>>,
    /// Late-bound facade published before worker activation; the opened
    /// backend is installed into it as soon as it exists.
    pub session_controller: Option<
        Arc<
            dsh_boot_app_boot::units::u093a::session_controller_bridge::SessionControllerBridgeService,
        >,
    >,
}

/// [`install_desktop_remote`] over stores and a composition fingerprint the
/// Host prepared before its profile booted.
#[allow(clippy::too_many_arguments)]
pub async fn install_desktop_remote_with(
    router: &mut RpcRouter,
    state_root: &Path,
    llm_runtime: Option<Arc<LlmRuntime>>,
    default_model: Option<Arc<AgentDefaultModelConfig>>,
    agent_presets: Option<Arc<AgentPresetRegistry>>,
    permission_presets: Option<PermissionPresetComposition>,
    plugin_manager: Option<Arc<PluginManager>>,
    profile: Option<DesktopProfileRuntime>,
    early: DesktopEarlyState,
) -> anyhow::Result<Arc<TypertGatewayRuntime>> {
    let session_controller = early.session_controller.clone();
    let profile_tooling = profile
        .as_ref()
        .map(|profile| dsh_app_web::backend::ProfileTooling {
            tools: profile.tools.clone(),
            presets: agent_presets.clone(),
            agents: profile.agents.clone(),
        });
    let harness_home = crate::runtime_boot::harness_home(None).ok();
    // Uploads go where the profile's model routes read them. The default home
    // belongs to every Harness on this account, and this store is swept, so
    // only a home given to this Host is shared.
    let attachment_home = std::env::var_os("DSH_HOME")
        .filter(|home| profile.is_some() && !home.is_empty())
        .and(harness_home.clone());
    let backend = dsh_app_web::backend::BrowserBackend::open_with_options(
        state_root,
        dsh_app_web::backend::BrowserBackendOptions {
            compose_plugin_manager: false,
            plugin_profile_dir: profile
                .as_ref()
                .and_then(|profile| profile.profile_dir.clone()),
            profile_tooling,
            profile_services: profile.as_ref().and_then(|profile| profile.services.clone()),
            schedule_row: profile
                .as_ref()
                .filter(|profile| profile.web_bridge.is_some())
                .and_then(|profile| profile.services.as_ref())
                .and_then(|services| {
                    dsh_app_web::schedule::ScheduleRow::of_profile(services, harness_home.clone())
                }),
            harness_session_root: harness_home.map(|home| home.join("sessions")),
            attachment_home,
            profile_llm: llm_runtime,
            profile_default_model: default_model,
            command_runtime: profile.as_ref().map(|profile| profile.commands.clone()),
            profile_settings: profile
                .as_ref()
                .and_then(|profile| profile.provider_settings.clone())
                .map(|forms| {
                    (
                        crate::settings_profile::PROVIDER_NAMESPACES,
                        Arc::new(forms)
                            as Arc<
                                dyn dsh_api_settings_controller::units::u006b::SettingsFormsPort,
                            >,
                    )
                }),
            profile_credentials: profile
                .as_ref()
                .and_then(|profile| profile.credentials.clone()),
            stores: early.stores,
            ..dsh_app_web::backend::BrowserBackendOptions::default()
        },
    )
    .await
    .map_err(|error| anyhow::anyhow!("desktop host backend failed to open: {error}"))?;
    if let Some(service) = session_controller {
        if !service.install_backend(backend.clone().session_controller_backend()) {
            tracing::warn!("sessionController backend was already installed");
        }
    }
    if let Some(manager) = plugin_manager {
        backend.install_plugin_manager(manager);
    }
    let events = profile
        .as_ref()
        .and_then(|profile| profile.event_broker.clone())
        .unwrap_or_default();
    backend.install_settings_event_broker(events.clone());
    if let Some(plane) = profile
        .as_ref()
        .and_then(|profile| profile.event_plane.clone())
    {
        backend.install_host_event_bus(Arc::new(
            dsh_app_web::backend::WebHostEventBus::forwarding_to_event_plane(plane),
        ));
    }
    let web_bridge = profile
        .as_ref()
        .and_then(|profile| profile.web_bridge.clone());
    let dispatcher =
        dsh_app_web::backend::compose_desktop_dispatcher_with_backend(backend.clone(), web_bridge);
    let dispatcher_unary_endpoints = dispatcher.unary_endpoints();
    let gateway = Arc::new(TypertGatewayRuntime::new(dispatcher, events));

    if let Some(registry) = agent_presets {
        register(
            router,
            "agentPresets/list",
            Arc::new(AgentPresetListEndpoint {
                registry: registry.clone(),
            }),
        )?;
        register(
            router,
            "agentPresets/read",
            Arc::new(AgentPresetReadEndpoint { registry }),
        )?;
    }
    if let Some(composition) = permission_presets {
        let service = permission_service(composition.clone(), &backend)?;
        crate::runtime_boot::set_desktop_permission_presets(&service);
        let approval = match profile {
            Some(profile) => profile.approval.ok_or_else(|| {
                anyhow::anyhow!("booted desktop permission presets require the approval service")
            })?,
            None => Arc::new(ApprovalService::new(
                dsh_interaction_user_approval::units::u009c::ApprovalConfig {
                    policy: match composition.approval_default_policy.as_deref() {
                        Some("never") => {
                            Some(dsh_interaction_user_approval::units::u009c::ApprovalPolicy::Never)
                        }
                        _ => Some(dsh_interaction_user_approval::units::u009c::ApprovalPolicy::Ask),
                    },
                },
            )),
        };
        backend
            .install_session_permissions(service.clone(), approval)
            .map_err(anyhow::Error::msg)?;
        register(
            router,
            "permissionPresets/catalog",
            Arc::new(PermissionCatalogEndpoint { service }),
        )?;
    }

    // The desktop owner client may name every unary endpoint the composed
    // dispatcher implements, exactly as the oracle desktop Host exposes its
    // full gateway surface to the owner. Deriving the route set from the
    // dispatcher inventory — instead of a second handwritten copy — is the
    // durable fix for the missing-route defect class (`commands/list`,
    // `terminal/create` 404s): an implemented endpoint can never again be
    // left unregistered. The inventory is bounded by the dispatcher's
    // registered method set, and each registration is an Arc-owned endpoint
    // dropped with the router.
    for endpoint in dispatcher_unary_endpoints
        .into_iter()
        .chain(std::iter::once(REMOTE_EVENT_RESULT_ENDPOINT.to_owned()))
    {
        // Explicit specialized registrations (remote connection, agent
        // presets, permission catalog) install before this loop and own their
        // endpoints; the generic gateway proxy only fills the remaining
        // dispatcher inventory. Skipping rather than erroring keeps endpoint
        // ownership singular when the dispatcher inventory grows to cover an
        // endpoint a specialized registration already serves.
        if router.has_endpoint(&endpoint) {
            continue;
        }
        let target: Arc<dyn RemoteEndpoint> = Arc::new(GatewayEndpoint {
            endpoint: endpoint.clone(),
            gateway: gateway.clone(),
        });
        register(router, &endpoint, target)?;
    }
    if let Some(fingerprint) = &early.composition_fingerprint {
        backend.record_list_profile(fingerprint);
    }
    if let Some(slot) = &early.backend {
        // One install per Host: the slot is empty here.
        let _ = slot.set(backend.clone());
    }

    Ok(gateway)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request, StatusCode, header};
    use dsh_core::PeerId;
    use dsh_host::HostState;
    use dsh_host::rpc::{Admission, Rejection};
    use dsh_prelude::serde_json::{from_slice, json};
    use tower::Service;

    mod plugin_remotes;

    struct Admit;

    impl Admission for Admit {
        fn admit(
            &self,
            _: &axum::http::HeaderMap,
            _: &Method,
            _: &axum::http::Uri,
        ) -> std::result::Result<PeerId, Rejection> {
            Ok(PeerId::from("desktop-owner"))
        }
    }

    #[tokio::test]
    async fn plugin_manager_remote_serves_the_oracle_namespace() {
        use dsh_boot_plugin_manager::units::u094b::manager::{PluginManager, PluginManagerConfig};
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        let manager = Arc::new(PluginManager::new(PluginManagerConfig::new(
            "desktop",
            profile,
            root.path().join("install"),
        )));
        let mut router = RpcRouter::new(Arc::new(Admit));
        install_plugin_manager_remote(
            &mut router,
            Arc::new(PluginManagerRemoteNamespace::new(manager)),
        )
        .expect("pluginManager endpoints register");
        let state = Arc::new(HostState::new(router));

        let exemptions = unary(
            state.clone(),
            "pluginManager/listVersionExemptions",
            json!({}),
        )
        .await;
        assert_eq!(exemptions["rpcId"], "test-rpc");
        assert_eq!(
            exemptions["result"]["ok"], true,
            "listVersionExemptions failed: {exemptions}"
        );
        assert!(exemptions["result"]["value"]["exemptions"].is_object());
        assert!(exemptions["result"]["value"]["runtimeVersion"].is_string());

        let invalid = unary(state, "pluginManager/setBundleEnabled", json!({})).await;
        assert_eq!(invalid["result"]["ok"], false);
        assert!(
            invalid["result"]["error"]["code"]
                .as_str()
                .is_some_and(|code| code.contains("arguments-invalid")),
            "missing arguments fail as invalid: {invalid}"
        );
    }

    async fn unary(state: Arc<HostState>, endpoint: &str, args: Value) -> Value {
        let body = json!({
            "type": "client-request",
            "rpcId": "test-rpc",
            "method": endpoint,
            "payload": { "args": args }
        });
        let response = dsh_host::router(state)
            .call(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/{endpoint}"))
                    .header(header::HOST, "127.0.0.1")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        from_slice(&to_bytes(response.into_body(), 64 * 1024).await.unwrap()).unwrap()
    }

    #[tokio::test]
    async fn early_desktop_activate_opens_the_activation_gate_before_install() {
        let (activation, gate) = tokio::sync::watch::channel(false);
        let mut early = RpcRouter::new(Arc::new(Admit));
        install_desktop_activation_remote(&mut early, activation).unwrap();
        let (state, _installer) = HostState::staged(early);
        let state = Arc::new(state);
        let response = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            unary(state, "desktop/activate", json!({})),
        )
        .await
        .expect("the activation signal answers without the full surface");
        assert_eq!(response["result"], json!({"ok": true}));
        assert!(*gate.borrow());
    }

    #[tokio::test]
    async fn early_session_list_answers_the_client_request_before_install() {
        let root = tempfile::tempdir().unwrap();
        let stores = dsh_app_web::backend::BackendStores::open(root.path())
            .await
            .expect("stores open");
        // A full boot of composition "booted" records its list inputs.
        let mut full = RpcRouter::new(Arc::new(Admit));
        install_desktop_remote_with(
            &mut full,
            root.path(),
            None,
            None,
            None,
            None,
            None,
            None,
            DesktopEarlyState {
                stores: Some(stores.clone()),
                composition_fingerprint: Some("booted".into()),
                backend: None,
                session_controller: None,
            },
        )
        .await
        .expect("desktop remote composition installs");
        let (composed, composition) = tokio::sync::watch::channel(None);
        let (preset_roster_writer, preset_roster) = tokio::sync::watch::channel(None);
        let early = install_desktop_early_remote(
            RpcRouter::new(Arc::new(Admit)),
            root.path(),
            stores,
            composition,
            preset_roster,
        )
        .expect("early surface installs");
        let (state, installer) = HostState::staged(early);
        let state = Arc::new(state);
        composed.send_replace(Some(Some("booted".into())));
        preset_roster_writer.send_replace(Some(json!({"presets": []})));
        let presets = unary(state.clone(), "agentPresets/list", json!({})).await;
        assert_eq!(
            presets["result"],
            json!({"ok": true, "value": {"presets": []}})
        );
        let listed = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            unary(state.clone(), "session/list", json!({})),
        )
        .await
        .expect("the early surface answers without the full surface");
        assert_eq!(
            listed["result"],
            json!({"ok": true, "value": {"items": []}})
        );
        // A composition without a record defers to the installed surface.
        composed.send_replace(Some(Some("changed".into())));
        let deferred = tokio::spawn(unary(state.clone(), "session/list", json!({})));
        tokio::task::yield_now().await;
        assert!(!deferred.is_finished());
        installer.install(full, None);
        assert_eq!(
            deferred.await.unwrap()["result"],
            json!({"ok": true, "value": {"items": []}})
        );
    }

    #[tokio::test]
    async fn early_session_events_answer_the_newest_page_as_the_backend_does() {
        let root = tempfile::tempdir().unwrap();
        let stores = dsh_app_web::backend::BackendStores::open(root.path())
            .await
            .expect("stores open");
        let mut full = RpcRouter::new(Arc::new(Admit));
        install_desktop_remote_with(
            &mut full,
            root.path(),
            None,
            None,
            None,
            None,
            None,
            None,
            DesktopEarlyState {
                stores: Some(stores.clone()),
                ..DesktopEarlyState::default()
            },
        )
        .await
        .expect("desktop remote composition installs");
        let full = Arc::new(HostState::new(full));
        let created = unary(
            full.clone(),
            "session/create",
            json!({"request":{"cwd":root.path()}}),
        )
        .await;
        let id = created["result"]["value"]["sessionId"]
            .as_str()
            .unwrap_or_else(|| panic!("session/create failed: {created}"))
            .to_owned();
        for title in ["First", "Second"] {
            let renamed = unary(
                full.clone(),
                "session/rename",
                json!({"request":{"sessionId":id,"title":title}}),
            )
            .await;
            assert_eq!(renamed["result"]["ok"], json!(true), "{renamed}");
        }
        let newest =
            json!({"request":{"address":{"kind":"session","sessionId":id},"maxMessages":8}});
        let expected = unary(full.clone(), "session/events", newest.clone()).await;
        assert!(
            expected["result"]["value"]["records"]
                .as_array()
                .is_some_and(|records| !records.is_empty()),
            "{expected}"
        );

        let (_composed, composition) = tokio::sync::watch::channel(None);
        let (_preset_roster_writer, preset_roster) = tokio::sync::watch::channel(None);
        let early = install_desktop_early_remote(
            RpcRouter::new(Arc::new(Admit)),
            root.path(),
            stores,
            composition,
            preset_roster,
        )
        .expect("early surface installs");
        let (state, _installer) = HostState::staged(early);
        let state = Arc::new(state);
        let answered = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            unary(state.clone(), "session/events", newest),
        )
        .await
        .expect("the early surface answers without the full surface");
        assert_eq!(answered["result"], expected["result"]);
        // An older page and an unknown Session wait for the backend.
        for request in [
            json!({"request":{"address":{"kind":"session","sessionId":id},"beforeSeq":1}}),
            json!({"request":{"address":{"kind":"session","sessionId":"missing"}}}),
        ] {
            let deferred = tokio::spawn(unary(state.clone(), "session/events", request));
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            assert!(!deferred.is_finished());
            deferred.abort();
        }
    }

    #[tokio::test]
    async fn desktop_remote_observes_real_credential_lifecycle_through_controller() {
        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        let gateway =
            install_desktop_remote(&mut router, root.path(), None, None, None, None, None, None)
                .await
                .expect("desktop remote composition installs");
        let state = Arc::new(HostState::new(router.with_gateway(gateway)));
        let reference = "DSH_VM4REM_HOST_CONTROLLER_LANE_KEY";
        let secret = "sk-host-controller-lifecycle-proof";

        let initial = unary(
            state.clone(),
            "credentials/describe",
            json!({"refs":[reference]}),
        )
        .await;
        assert_eq!(
            initial["result"]["ok"], true,
            "initial credentials/describe failed: {initial}"
        );
        assert_eq!(
            initial["result"]["value"][reference],
            json!({"configured":false,"writable":true})
        );

        let surplus = unary(
            state.clone(),
            "credentials/set",
            json!([reference, secret, "surplus-positional-argument"]),
        )
        .await;
        assert_eq!(surplus["result"]["ok"], false);
        assert_eq!(
            surplus["result"]["error"]["code"], "gateway/arguments-invalid",
            "oracle positional projection rejects arguments beyond the signature: {surplus}"
        );

        let stored = unary(state.clone(), "credentials/set", json!([reference, secret])).await;
        assert_eq!(
            stored["result"]["ok"], true,
            "credentials/set failed: {stored}"
        );
        assert!(
            stored["result"].get("value").is_none(),
            "oracle void credentials/set omits the result value field: {stored}"
        );
        let stored_document = std::fs::read_to_string(root.path().join(".credentials.yaml"))
            .expect("credential set persists the local provider document");
        assert!(stored_document.contains(secret));
        let configured = unary(
            state.clone(),
            "credentials/describe",
            json!({"refs":[reference]}),
        )
        .await;
        assert_eq!(
            configured["result"]["ok"], true,
            "configured credentials/describe failed: {configured}"
        );
        assert_eq!(configured["result"]["value"][reference]["configured"], true);
        assert_eq!(configured["result"]["value"][reference]["source"], "file");
        assert_eq!(configured["result"]["value"][reference]["writable"], true);
        assert!(!configured.to_string().contains(secret));

        let removed = unary(state.clone(), "credentials/unset", json!({"ref":reference})).await;
        assert_eq!(
            removed["result"]["ok"], true,
            "credentials/unset failed: {removed}"
        );
        assert!(
            removed["result"].get("value").is_none(),
            "oracle void credentials/unset omits the result value field: {removed}"
        );
        let removed_document = std::fs::read_to_string(root.path().join(".credentials.yaml"))
            .expect("credential unset persists the local provider document");
        assert!(!removed_document.contains(secret));
        let after_unset = unary(
            state.clone(),
            "credentials/describe",
            json!({"refs":[reference]}),
        )
        .await;
        assert_eq!(
            after_unset["result"]["value"][reference],
            json!({"configured":false,"writable":true})
        );

        let invalid = unary(
            state.clone(),
            "credentials/set",
            json!({"ref":"not a var","value":secret}),
        )
        .await;
        assert_eq!(invalid["result"]["ok"], false);
        assert_eq!(invalid["result"]["error"]["code"], "gateway/bad-request");

        let refs = (0..65)
            .map(|index| format!("DSH_BATCH_PROOF_{index}"))
            .collect::<Vec<_>>();
        let over_limit = unary(state, "credentials/describe", json!({"refs":refs})).await;
        assert_eq!(over_limit["result"]["ok"], false);
        assert_eq!(
            over_limit["result"]["error"]["code"], "gateway/bad-request",
            "the composed controller enforces its oracle batch bound: {over_limit}"
        );
    }

    #[tokio::test]
    async fn desktop_provider_settings_edit_replaces_live_model_catalog() {
        use dsh_boot_app_boot::units::u093a::register_builtin_factories;
        use dsh_cordis::{
            EventPlane, EventPlaneProvider,
            js_bridge::{DisabledJsBridge, EvalScope, JsCompatFacade},
        };
        use dsh_vendor_loader::units::u101b::activation::{Registry, activate_with};

        let root = tempfile::tempdir().unwrap();
        let document = root.path().join("profile").join("cordis.patch.yml");
        std::fs::create_dir(document.parent().unwrap()).unwrap();
        let provider_row = json!({
            "id":"llm-pi-ai", "name":"@deepseek-ai/dsh-llm-pi-ai",
            "config":{"providers":{"test-provider":{
                "api":"openai-completions", "baseURL":"https://example.test/v1",
                "models":[{"id":"m","name":"Before","contextWindow":1024,"maxTokens":128}]
            }}}
        });
        let rows = vec![
            json!({"id":"llm","name":"@deepseek-ai/dsh-llm"}),
            json!({"id":"deepseek-auth","name":"@deepseek-ai/dsh-deepseek-auth"}),
            json!({"id":"llm-deepseek","name":"@deepseek-ai/dsh-llm-deepseek-api-key"}),
            json!({"id":"llm-deepseek-account","name":"@deepseek-ai/dsh-llm-deepseek-account"}),
            provider_row,
        ];
        let mut registry = Registry::default();
        register_builtin_factories(&mut registry);
        let bridge = Arc::new(DisabledJsBridge::default());
        let scope = EvalScope::default();
        let plane = Arc::new(EventPlane::new());
        let profile_gateway = Arc::new(dsh_api_gateway::TypertGateway::new(
            dsh_api_gateway::GatewayConfig::resolve(None).unwrap(),
            Arc::new(dsh_api_gateway::admission::OwnerOnlyAccess),
        ));
        let plane_provider = EventPlaneProvider::new(plane);
        let remotes =
            dsh_api_remotes::units::u010b::host::ApiRemotesPlugin::new(profile_gateway.clone());
        let mut boot = activate_with(
            rows.clone(),
            &registry,
            bridge.clone(),
            scope.clone(),
            &["llm-pi-ai".into()],
            &[&plane_provider, &remotes],
        )
        .await
        .unwrap();
        let llm = boot.runtime.get::<LlmRuntime>("llm").unwrap();
        let forms = crate::settings_profile::ProviderProfileSource {
            document: document.clone(),
            bundle_patches: vec![json!({"insert":rows})],
            name: "desktop".into(),
            home: root.path().into(),
            overlays: Vec::new(),
        }
        .forms(&mut boot.runtime, &JsCompatFacade::new(bridge), &scope, &boot.activations)
        .await
        .unwrap();
        let backend = dsh_app_web::backend::BrowserBackend::open_with_options(
            root.path(),
            dsh_app_web::backend::BrowserBackendOptions {
                profile_llm: Some(llm.clone()),
                profile_settings: Some((
                    crate::settings_profile::PROVIDER_NAMESPACES,
                    Arc::new(forms),
                )),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let dispatcher = dsh_app_web::backend::compose_dispatcher_with_backend(backend);
        let endpoints = dispatcher.unary_endpoints();
        let gateway = Arc::new(TypertGatewayRuntime::new(
            dispatcher,
            profile_gateway.remote_event_broker(),
        ));
        let mut router = RpcRouter::new(Arc::new(Admit));
        for endpoint in endpoints {
            register(
                &mut router,
                &endpoint,
                Arc::new(GatewayEndpoint {
                    endpoint: endpoint.clone(),
                    gateway: gateway.clone(),
                }),
            )
            .unwrap();
        }
        let state = Arc::new(HostState::new(router.with_gateway(gateway)));

        let described = unary(state.clone(), "settings/describe", json!({})).await;
        let namespaces = described["result"]["value"]["namespaces"]
            .as_array()
            .unwrap();
        for ns in crate::settings_profile::PROVIDER_NAMESPACES {
            assert!(
                namespaces.iter().any(|row| row["ns"] == *ns),
                "missing {ns}"
            );
        }
        let deepseek_edit = unary(state.clone(), "settings/mutate", json!({
            "ns":"llm-deepseek-api-key", "ops":[{"op":"set","path":["baseURL"],"value":"https://api.example.test"}]
        })).await;
        assert_eq!(deepseek_edit["result"]["ok"], true, "{deepseek_edit}");
        assert_eq!(
            llm.resolve_model_info("test-provider", "m", None)
                .await
                .unwrap()
                .name,
            "Before"
        );
        let changed = unary(state.clone(), "settings/mutate", json!({
            "ns":"llm-pi-ai", "ops":[{"op":"set","path":["providers","test-provider","models","0","name"], "value":"After"}]
        })).await;
        assert_eq!(changed["result"]["ok"], true, "{changed}");
        assert_eq!(
            llm.resolve_model_info("test-provider", "m", None)
                .await
                .unwrap()
                .name,
            "After"
        );
        let saved = std::fs::read_to_string(&document).unwrap();
        assert!(saved.contains("After"));
        let rejected = unary(state, "settings/mutate", json!({
            "ns":"llm-pi-ai", "ops":[{"op":"set","path":["providers","test-provider","api"], "value":"unsupported"}]
        })).await;
        assert_eq!(rejected["result"]["ok"], false, "{rejected}");
        assert_eq!(std::fs::read_to_string(&document).unwrap(), saved);
        boot.runtime.shutdown().await;
        assert!(
            llm.resolve_model_info("test-provider", "m", None)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn desktop_remote_settings_writes_follow_oracle_namespace_and_path_semantics() {
        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        let gateway =
            install_desktop_remote(&mut router, root.path(), None, None, None, None, None, None)
                .await
                .expect("desktop remote composition installs");
        let state = Arc::new(HostState::new(router.with_gateway(gateway)));

        for method in ["settings/update", "settings/replace", "settings/mutate"] {
            let args = match method {
                "settings/update" => json!({"ns":"missing-route-audit","patch":{"value":1}}),
                "settings/replace" => json!({"ns":"missing-route-audit","section":{"value":1}}),
                _ => {
                    json!({"ns":"missing-route-audit","ops":[{"op":"set","path":["value"],"value":1}]})
                }
            };
            let rejected = unary(state.clone(), method, args).await;
            assert_eq!(
                rejected["result"]["ok"], false,
                "{method} must reject an unknown namespace"
            );
            assert_eq!(rejected["result"]["error"]["code"], "settings/rejected");
            assert_eq!(
                rejected["result"]["error"]["message"],
                "No configurable plugin entry \"missing-route-audit\""
            );
        }
        let described = unary(state.clone(), "settings/describe", json!({})).await;
        assert!(
            !described.to_string().contains("missing-route-audit"),
            "rejected writes must not auto-create namespaces: {described}"
        );

        let seed = unary(
            state.clone(),
            "settings/mutate",
            json!({"ns":"ui-chat","ops":[{"op":"set","path":["list"],"value":["first","second"]}]}),
        )
        .await;
        assert_eq!(
            seed["result"]["ok"], true,
            "seed array path write failed: {seed}"
        );
        let unset_index = unary(
            state.clone(),
            "settings/mutate",
            json!({"ns":"ui-chat","ops":[{"op":"unset","path":["list","0"]}]}),
        )
        .await;
        assert_eq!(
            unset_index["result"]["ok"], true,
            "oracle array-index unset must splice the element: {unset_index}"
        );
        assert_eq!(
            unset_index["result"]["value"]["value"]["list"],
            json!(["second"])
        );

        let rejected_batch = unary(
            state.clone(),
            "settings/mutate",
            json!({"ns":"ui-chat","ops":[
                {"op":"set","path":["atomicCommitProbe"],"value":true},
                {"op":"unset","path":["list","1"]}
            ]}),
        )
        .await;
        assert_eq!(rejected_batch["result"]["ok"], false);
        assert_eq!(
            rejected_batch["result"]["error"]["message"],
            "Config array index \"1\" is out of range"
        );
        let after_rejected_batch = unary(state.clone(), "settings/describe", json!({})).await;
        assert!(
            !after_rejected_batch
                .to_string()
                .contains("atomicCommitProbe"),
            "oracle mutate batches commit atomically: {after_rejected_batch}"
        );

        let root_set = unary(
            state.clone(),
            "settings/mutate",
            json!({"ns":"ui-chat","ops":[{"op":"set","path":[],"value":{"performanceUsage":"compact"}}]}),
        )
        .await;
        assert_eq!(
            root_set["result"]["ok"], true,
            "oracle empty path addresses the section root: {root_set}"
        );
        assert_eq!(
            root_set["result"]["value"]["user"],
            json!({"performanceUsage":"compact"})
        );

        let reset_inherited = unary(
            state.clone(),
            "settings/mutate",
            json!({"ns":"ui-chat","ops":[{"op":"unset","path":["performanceUsage"]}]}),
        )
        .await;
        assert_eq!(
            reset_inherited["result"]["value"]["value"]["performanceUsage"], "detailed",
            "oracle object-field unset restores the inherited value: {reset_inherited}"
        );

        let replaced = unary(
            state,
            "settings/replace",
            json!({"ns":"ui-chat","section":{"performanceUsage":"compact"}}),
        )
        .await;
        assert_eq!(
            replaced["result"]["ok"], true,
            "settings/replace failed: {replaced}"
        );
        assert_eq!(
            replaced["result"]["value"]["value"]["collapseTiming"], "completion",
            "oracle replace preserves ordinary inherited config: {replaced}"
        );
        assert_eq!(
            replaced["result"]["value"]["value"]["performanceUsage"],
            "compact"
        );
    }

    async fn create_terminal_test_session(state: Arc<HostState>, cwd: &Path) -> String {
        let created = unary(state, "session/create", json!({"request":{"cwd":cwd}})).await;
        assert_eq!(
            created["result"]["ok"], true,
            "session/create failed: {created}"
        );
        created["result"]["value"]["sessionId"]
            .as_str()
            .expect("created session ID")
            .to_owned()
    }

    #[tokio::test]
    async fn desktop_remote_serves_settings_and_session_unary_endpoints() {
        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        let gateway =
            install_desktop_remote(&mut router, root.path(), None, None, None, None, None, None)
                .await
                .expect("desktop remote composition installs");
        let state = Arc::new(HostState::new(router.with_gateway(gateway.clone())));

        let settings = unary(state.clone(), "settings/describe", json!({})).await;
        assert_eq!(settings["rpcId"], "test-rpc");

        assert_eq!(
            settings["result"]["ok"], true,
            "settings/describe failed: {settings}"
        );
        assert_eq!(settings["result"]["value"]["writable"], true);
        assert!(
            settings["result"]["value"]["namespaces"]
                .as_array()
                .is_some_and(|namespaces| !namespaces.is_empty()),
            "settings describe exposes durable namespaces: {settings}"
        );

        use futures::StreamExt;
        let _source = gateway
            .events
            .register_remote_events(
                Arc::new(|_| {
                    futures::stream::pending::<
                        Result<_, dsh_api_gateway::units::u001::error::RemoteFailure>,
                    >()
                    .boxed()
                }),
                dsh_api_gateway::units::u001::protocol::RemoteEventHostInfo {
                    home: root.path().display().to_string(),
                },
            )
            .expect("test event source registers");
        let mut event_stream = gateway
            .events
            .open_remote_events(
                &json!({"args":{}}),
                dsh_api_gateway::units::u001::types::PeerScope::owner(),
                dsh_api_gateway::units::u001::types::CancelToken::new(),
            )
            .expect("owner event stream opens");
        assert_eq!(
            event_stream.next().await.expect("ready frame")["type"],
            "ready"
        );

        let credential_reference = "DSH_VM4_EVENT_PROJECTION_KEY";
        let credential_write = unary(
            state.clone(),
            "credentials/set",
            json!({"ref":credential_reference,"value":"sk-event-projection"}),
        )
        .await;
        assert_eq!(
            credential_write["result"]["ok"], true,
            "credentials/set failed: {credential_write}"
        );
        let credential_event =
            tokio::time::timeout(std::time::Duration::from_secs(2), event_stream.next())
                .await
                .expect("credential write publishes its reference-updated event")
                .expect("event stream remains open");
        assert_eq!(credential_event["type"], "emit");
        assert_eq!(credential_event["event"], "credentials/reference-updated");
        assert_eq!(credential_event["args"], json!([credential_reference]));

        let mutation = unary(
            state.clone(),
            "settings/mutate",
            json!({
                "ns":"ui-chat",
                "ops":[{"op":"set","path":["performanceUsage"],"value":"compact"}],
                "expectedRevision":0
            }),
        )
        .await;
        assert_eq!(
            mutation["result"]["ok"], true,
            "settings/mutate failed: {mutation}"
        );
        assert_eq!(mutation["result"]["value"]["ns"], "ui-chat");
        assert_eq!(mutation["result"]["value"]["revision"], 1);
        assert_eq!(
            mutation["result"]["value"]["value"]["performanceUsage"],
            "compact"
        );
        let event = tokio::time::timeout(std::time::Duration::from_secs(2), event_stream.next())
            .await
            .expect("settings mutation publishes a document-updated event")
            .expect("event stream remains open");
        assert_eq!(event["type"], "emit");
        assert_eq!(event["event"], "settings/document-updated");
        assert_eq!(event["args"], json!(["ui-chat", 1]));

        let stale = unary(
            state.clone(),
            "settings/mutate",
            json!({
                "ns":"ui-chat",
                "ops":[{"op":"set","path":["performanceUsage"],"value":"detailed"}],
                "expectedRevision":0
            }),
        )
        .await;
        assert_eq!(stale["result"]["ok"], false);
        assert_eq!(stale["result"]["error"]["code"], "settings/conflict");
        assert_eq!(
            stale["result"]["error"]["message"],
            "settings namespace \"ui-chat\" changed since it was read (expected revision 0, now 1)"
        );
        assert_eq!(
            stale["result"]["error"]["details"],
            json!({"ns":"ui-chat","expected":0,"actual":1})
        );

        let observed = unary(state.clone(), "settings/describe", json!({})).await;
        let ui_chat = observed["result"]["value"]["namespaces"]
            .as_array()
            .and_then(|namespaces| {
                namespaces
                    .iter()
                    .find(|namespace| namespace["ns"] == "ui-chat")
            })
            .unwrap_or_else(|| panic!("ui-chat missing from describe after mutation: {observed}"));
        assert_eq!(ui_chat["revision"], 1);
        assert_eq!(ui_chat["value"]["performanceUsage"], "compact");

        let settings_path = root.path().join("settings.json");
        let mut document: Value = serde_json::from_str(
            &std::fs::read_to_string(&settings_path).expect("read durable settings document"),
        )
        .expect("durable settings document is json");
        document["ui-chat"]["value"]["collapseTiming"] = json!("next-input");
        std::fs::write(
            &settings_path,
            serde_json::to_string_pretty(&document).expect("serialize external settings edit"),
        )
        .expect("write external settings edit");
        let external = tokio::time::timeout(std::time::Duration::from_secs(3), event_stream.next())
            .await
            .expect("external settings edit publishes a document-updated event")
            .expect("event stream remains open");
        assert_eq!(external["type"], "emit");
        assert_eq!(external["event"], "settings/document-updated");
        assert_eq!(external["args"], json!(["ui-chat", 2]));
        let reloaded = unary(state.clone(), "settings/describe", json!({})).await;
        let ui_chat = reloaded["result"]["value"]["namespaces"]
            .as_array()
            .and_then(|namespaces| {
                namespaces
                    .iter()
                    .find(|namespace| namespace["ns"] == "ui-chat")
            })
            .unwrap_or_else(|| panic!("ui-chat missing after external edit: {reloaded}"));
        assert_eq!(ui_chat["revision"], 2);
        assert_eq!(ui_chat["value"]["collapseTiming"], "next-input");

        let shells = unary(state.clone(), "terminal/shells", json!({})).await;
        assert_eq!(
            shells["result"]["ok"], true,
            "terminal/shells failed: {shells}"
        );
        assert!(
            shells["result"]["value"]
                .as_array()
                .is_some_and(|shells| !shells.is_empty())
        );
        let shell_path = shells["result"]["value"]
            .as_array()
            .and_then(|shells| shells.first())
            .and_then(|shell| shell["path"].as_str())
            .expect("terminal/shells returns a shell path")
            .to_owned();

        let session_id = create_terminal_test_session(state.clone(), root.path()).await;
        let terminal_id = "desktop-terminal-unary-test";
        let created = unary(
            state.clone(),
            "terminal/create",
            json!({
                "agentId": session_id,
                "request": {
                    "shellPath": shell_path,
                    "id": terminal_id,
                    "cols": 80,
                    "rows": 24
                }
            }),
        )
        .await;
        assert_eq!(
            created["result"]["ok"], true,
            "terminal/create failed: {created}"
        );
        assert_eq!(created["result"]["value"]["id"], terminal_id);

        let listed = unary(
            state.clone(),
            "terminal/list",
            json!({ "sessionId": session_id }),
        )
        .await;
        assert!(
            listed["result"]["value"]
                .as_array()
                .is_some_and(|terminals| terminals
                    .iter()
                    .any(|terminal| terminal["id"] == terminal_id)),
            "terminal/list omitted the created terminal: {listed}"
        );

        let renamed = unary(
            state.clone(),
            "terminal/rename",
            json!({ "agentId": session_id, "id": terminal_id, "title": "Desktop shell" }),
        )
        .await;
        assert_eq!(
            renamed["result"]["ok"], true,
            "terminal/rename failed: {renamed}"
        );

        let closed = unary(
            state.clone(),
            "terminal/close",
            json!({ "agentId": session_id, "id": terminal_id }),
        )
        .await;
        assert_eq!(
            closed["result"]["ok"], true,
            "terminal/close failed: {closed}"
        );
        let after_close = unary(
            state.clone(),
            "terminal/list",
            json!({ "sessionId": session_id }),
        )
        .await;
        assert_eq!(after_close["result"]["value"], json!([]));

        let sessions = unary(
            state,
            "session/list",
            json!({ "_request": { "limit": 20 } }),
        )
        .await;
        assert_eq!(sessions["rpcId"], "test-rpc");
        assert_eq!(
            sessions["result"]["ok"], true,
            "session/list failed: {sessions}"
        );
    }

    struct UnusedPresetMounter;

    #[async_trait]
    impl dsh_preset_agent_preset_registry::units::u103b::PresetMounter for UnusedPresetMounter {
        async fn mount(
            &self,
            _ctx: &dsh_cordis::Context,
            _definition: &dsh_preset_agent_preset_registry::units::u103b::Definition,
        ) -> dsh_prelude::anyhow::Result<
            Arc<dyn dsh_preset_agent_preset_registry::units::u103b::MountedPreset>,
        > {
            Err(dsh_prelude::anyhow::anyhow!(
                "the endpoint smoke test registers no preset definitions"
            ))
        }
    }

    #[test]
    fn a_starting_plugin_reads_the_saved_default_preset() {
        let presets = PermissionPresetComposition {
            config: json!({ "defaultPreset": "workspace-write" }),
            shell_sandbox_mode: Some("workspace-write".into()),
            approval_default_policy: Some("ask".into()),
        };
        let default = |saved: Option<&Value>| {
            let service = starting_permission_service(presets.clone(), saved).unwrap();
            serde_json::to_value(service.catalog().unwrap()).unwrap()["defaultPreset"].clone()
        };
        assert_eq!(default(None), "workspace-write");
        let saved = json!({ "permission": { "revision": 1, "value": { "defaultPreset": "danger-full-access" } } });
        assert_eq!(default(Some(&saved)), "danger-full-access");
    }

    #[tokio::test]
    async fn desktop_remote_serves_agent_and_permission_preset_catalogs() {
        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        let registry = Arc::new(AgentPresetRegistry::new(
            Arc::new(UnusedPresetMounter),
            "standard".into(),
            None,
        ));
        let permission_config = json!({
            "defaultPreset": "read-only",
            "presets": {
                "read-only": {"sandbox":"read-only","approval":"ask"},
                "workspace-write": {"sandbox":"workspace-write","approval":"ask"},
                "danger-full-access": {"sandbox":"danger-full-access","approval":"never"}
            }
        });
        let gateway = install_desktop_remote(
            &mut router,
            root.path(),
            None,
            None,
            Some(registry),
            Some(PermissionPresetComposition {
                config: permission_config,
                shell_sandbox_mode: Some("workspace-write".into()),
                approval_default_policy: Some("ask".into()),
            }),
            None,
            None,
        )
        .await
        .expect("desktop remote composition installs");
        let state = Arc::new(HostState::new(router.with_gateway(gateway)));

        let missing = dsh_host::router(state.clone())
            .call(
                Request::builder()
                    .method("POST")
                    .uri("/api/agentPresets/list-before-this-lane")
                    .header(header::HOST, "127.0.0.1")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({"type":"client-request","rpcId":"missing","method":"agentPresets/list-before-this-lane","payload":{"args":{}}}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let agents = unary(state.clone(), "agentPresets/list", json!({})).await;
        assert_eq!(
            agents["result"]["ok"], true,
            "agentPresets/list failed: {agents}"
        );
        assert_eq!(agents["result"]["value"]["presets"], json!([]));

        let read_missing = unary(
            state.clone(),
            "agentPresets/read",
            json!({"agentPreset":"missing-preset"}),
        )
        .await;
        assert_eq!(read_missing["result"]["ok"], false);
        assert_eq!(
            read_missing["result"]["error"]["code"], "agent-preset/not-found",
            "agentPresets/read routes the registry's structured failure: {read_missing}"
        );

        let catalog = unary(state.clone(), "permissionPresets/catalog", json!({})).await;
        assert_eq!(
            catalog["result"]["ok"], true,
            "permissionPresets/catalog failed: {catalog}"
        );
        assert_eq!(catalog["result"]["value"]["defaultPreset"], "read-only");
        let values = catalog["result"]["value"]["options"]
            .as_array()
            .expect("catalog options")
            .iter()
            .map(|option| option["value"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            values,
            ["read-only", "workspace-write", "danger-full-access"]
        );
        assert_eq!(
            catalog["result"]["value"]["defaultOptions"],
            catalog["result"]["value"]["options"]
        );

        let created = unary(
            state.clone(),
            "session/create",
            json!({"request":{"cwd":root.path()}}),
        )
        .await;
        let id = created["result"]["value"]["sessionId"]
            .as_str()
            .unwrap_or_else(|| panic!("session/create failed: {created}"));
        let request = json!({"request":{"sessionId":id}});
        let initial = unary(state.clone(), "session/projections", request.clone()).await;
        assert_eq!(
            initial["result"]["value"]["values"]["permissions"]["currentValue"], "read-only",
            "{initial}"
        );
        let commands = unary(state.clone(), "commands/list", json!({"agentId":id})).await;
        assert!(
            commands["result"]["value"]
                .as_array()
                .unwrap()
                .iter()
                .any(|command| command["name"] == "permission"),
            "{commands}"
        );
        let switched = unary(
            state.clone(),
            "commands/execute",
            json!({"agentId":id,"line":"/permission workspace-write","submittedAttachments":[]}),
        )
        .await;
        assert_eq!(
            switched["result"]["value"]["result"]["kind"], "success",
            "{switched}"
        );
        let updated = unary(state, "session/projections", request).await;
        assert_eq!(
            updated["result"]["value"]["values"]["permissions"]["currentValue"], "workspace-write",
            "{updated}"
        );
    }

    #[tokio::test]
    async fn desktop_remote_catalog_endpoints_distinguish_configured_and_routable_models() {
        use dsh_boot_app_boot::units::u093a::register_core_factories;
        use dsh_cordis::js_bridge::{DisabledJsBridge, EvalScope};
        use dsh_vendor_loader::units::u101b::activate;

        let mut registry = dsh_vendor_loader::units::u101b::Registry::default();
        register_core_factories(&mut registry);
        let boot = activate(
            vec![
                json!({"id":"llm","name":"@deepseek-ai/dsh-llm"}),
                json!({"id":"deepseek-auth","name":"@deepseek-ai/dsh-deepseek-auth"}),
                json!({"id":"llm-deepseek","name":"@deepseek-ai/dsh-llm-deepseek-api-key","config":{"apiKeyEnv": "DSH_CATALOG_TEST_MISSING_DEEPSEEK_KEY"}}),
                json!({"id":"llm-deepseek-account","name":"@deepseek-ai/dsh-llm-deepseek-account"}),
                json!({"id":"llm-pi-ai","name":"@deepseek-ai/dsh-llm-pi-ai","config":{"providers":{"nvidia":{"displayName":"NVIDIA NIM","apiKeyEnv":"DSH_CATALOG_TEST_MISSING_NVIDIA_KEY","api":"openai-completions","baseURL":"https://integrate.api.nvidia.com/v1","models":[{"id":"nvidia/nemotron-3.5-bolt-e4b","name":"Nemotron 3.5 Bolt E4B","input":["text"]}]}}}}),
                json!({"id":"agent-default-model","name":"@deepseek-ai/dsh-agent-default-model","config":{"provider":"nvidia","model":"nvidia/nemotron-3.5-bolt-e4b"}}),
            ],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[
                "llm".into(),
                "deepseek-auth".into(),
                "llm-deepseek".into(),
                "llm-deepseek-account".into(),
                "llm-pi-ai".into(),
                "agent-default-model".into(),
            ],
        )
        .await
        .expect("production llm provider chain activates");
        let llm = boot
            .runtime
            .get::<LlmRuntime>("llm")
            .expect("llm runtime is mounted");
        let default_model = boot
            .runtime
            .get::<dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig>(
            "agentDefaultModel",
        );

        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        let gateway = install_desktop_remote(
            &mut router,
            root.path(),
            Some(llm),
            default_model,
            None,
            None,
            None,
            None,
        )
        .await
        .expect("desktop remote composition installs with llm runtime");
        let state = Arc::new(HostState::new(router.with_gateway(gateway)));

        let providers = unary(state.clone(), "llm/listProviders", json!({})).await;
        assert_eq!(
            providers["result"]["ok"], true,
            "listProviders failed: {providers}"
        );
        let provider_ids: Vec<&str> = providers["result"]["value"]
            .as_array()
            .expect("providers array")
            .iter()
            .filter_map(|provider| provider["id"].as_str())
            .collect();
        assert!(
            provider_ids.contains(&"deepseek-official"),
            "{provider_ids:?}"
        );
        assert!(
            provider_ids.contains(&"deepseek-account"),
            "{provider_ids:?}"
        );
        assert!(provider_ids.contains(&"nvidia"), "{provider_ids:?}");

        let configurable = unary(state.clone(), "llm/listConfigurableProviders", json!({})).await;
        assert_eq!(
            configurable["result"]["ok"], true,
            "listConfigurableProviders failed: {configurable}"
        );
        assert!(
            configurable["result"]["value"]
                .as_array()
                .is_some_and(|entries| entries.iter().any(|entry| entry["provider"] == "nvidia")),
            "NVIDIA missing from configurable provider directory: {configurable}"
        );

        let discovered = unary(
            state.clone(),
            "llm/discoverModels",
            json!({
                "settingsNs":"llm-pi-ai",
                "request":{"provider":"nvidia"}
            }),
        )
        .await;
        assert_eq!(
            discovered["result"]["ok"], true,
            "discoverModels failed: {discovered}"
        );
        assert!(
            discovered["result"]["value"]
                .as_array()
                .is_some_and(|models| !models.is_empty()),
            "NVIDIA discovery returned no catalog models: {discovered}"
        );

        let discovery_rejected = unary(
            state.clone(),
            "llm/discoverModels",
            json!({
                "settingsNs":"llm-pi-ai",
                "request":{"provider":"hand-declared-without-endpoint"}
            }),
        )
        .await;
        assert_eq!(discovery_rejected["result"]["ok"], false);
        assert_eq!(
            discovery_rejected["result"]["error"]["code"],
            "llm/model-discovery-rejected"
        );
        assert_eq!(
            discovery_rejected["result"]["error"]["details"],
            json!({"settingsNs":"llm-pi-ai"}),
            "oracle RemoteError details omit baseURL when the request omits it: {discovery_rejected}"
        );

        // DeepSeek provider adapters expose their catalogs through listModels;
        // unlike pi-ai they do not offer draft-endpoint interrogation.
        let deepseek_discovery = unary(
            state.clone(),
            "llm/discoverModels",
            json!({
                "settingsNs":"llm-deepseek",
                "request":{"provider":"deepseek-official"}
            }),
        )
        .await;
        assert_eq!(deepseek_discovery["result"]["ok"], false);
        assert!(
            deepseek_discovery["result"]["error"]["message"]
                .as_str()
                .is_some_and(|message| message.contains("no model discovery is registered")),
            "DeepSeek settings namespaces must not become pi-ai-style discovery offers: {deepseek_discovery}"
        );

        for (provider, model) in [
            ("deepseek-official", "deepseek-flash"),
            ("nvidia", "nvidia/nemotron-3.5-bolt-e4b"),
        ] {
            let configured = unary(
                state.clone(),
                "llm/listConfiguredModels",
                json!({"provider": provider}),
            )
            .await;
            assert_eq!(configured["result"]["ok"], true, "{configured}");
            assert!(
                configured["result"]["value"]
                    .as_array()
                    .is_some_and(|models| models.iter().any(|entry| entry["id"] == model)),
                "configured model absent for {provider}: {configured}"
            );
        }

        let catalog = unary(state, "session/modelCatalog", json!({})).await;
        assert_eq!(
            catalog["result"]["ok"], true,
            "modelCatalog failed: {catalog}"
        );
        let catalog = &catalog["result"]["value"];
        assert_eq!(
            catalog["default"],
            json!({"provider":"nvidia","model":"nvidia/nemotron-3.5-bolt-e4b"})
        );
        assert_eq!(catalog["routableProviders"], json!([]));
        assert_eq!(catalog["groups"], json!([]));
        assert_eq!(catalog["failures"], json!([]));
        boot.runtime.shutdown().await;
    }

    struct CaptureContext(Arc<std::sync::Mutex<Option<dsh_cordis::Context>>>);

    #[async_trait]
    impl dsh_cordis::Plugin for CaptureContext {
        fn name(&self) -> &'static str {
            "capture-context"
        }

        async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
            *self.0.lock().unwrap() = Some(ctx.clone());
            Ok(())
        }
    }

    struct EmptyPresetMounter;

    struct EmptyPreset;

    #[async_trait]
    impl dsh_preset_agent_preset_registry::units::u103b::PresetMounter for EmptyPresetMounter {
        async fn mount(
            &self,
            _ctx: &dsh_cordis::Context,
            _definition: &dsh_preset_agent_preset_registry::units::u103b::Definition,
        ) -> dsh_prelude::anyhow::Result<
            Arc<dyn dsh_preset_agent_preset_registry::units::u103b::MountedPreset>,
        > {
            Ok(Arc::new(EmptyPreset))
        }
    }

    #[async_trait]
    impl dsh_preset_agent_preset_registry::units::u103b::MountedPreset for EmptyPreset {
        async fn diagnostic(&self) -> Option<String> {
            None
        }

        fn bind(&self, _agent: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
            Ok(())
        }

        async fn dispose(&self) {}
    }

    #[tokio::test]
    async fn a_profile_without_presets_still_opens_chats() {
        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        // A plugin's patch can disable `agent-preset-registry`.
        let gateway = install_desktop_remote(
            &mut router,
            root.path(),
            None,
            None,
            None,
            None,
            None,
            Some(DesktopProfileRuntime {
                profile_dir: None,
                tools: Arc::new(ToolRegistry::new()),
                agents: LiveAgentRegistry::default(),
                commands: Arc::new(CommandRuntime::new()),
                approval: None,
                event_broker: None,
                provider_settings: None,
                credentials: None,
                web_bridge: None,
                event_plane: None,
                services: None,
            }),
        )
        .await
        .expect("desktop remote composition installs without a preset registry");
        let state = Arc::new(HostState::new(router.with_gateway(gateway)));
        let created = unary(state, "session/create", json!({"request": {}})).await;
        assert_eq!(created["result"]["ok"], true, "{created}");
        assert!(
            created["result"]["value"]["agentPreset"].is_null(),
            "{created}"
        );
    }

    #[tokio::test]
    async fn desktop_mux_delivers_forwarded_user_questions() {
        use std::time::Duration;

        use dsh_api_remotes::units::u010b::host::ApiRemotesPlugin;
        use dsh_cordis::{EventPlaneProvider, Runtime};
        use futures::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::Message;

        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        let plane = Arc::new(dsh_cordis::EventPlane::new());
        let profile_gateway = Arc::new(dsh_api_gateway::TypertGateway::new(
            dsh_api_gateway::GatewayConfig::resolve(None).unwrap(),
            Arc::new(dsh_api_gateway::admission::OwnerOnlyAccess),
        ));
        let mut runtime = Runtime::new();
        runtime
            .mount(&EventPlaneProvider::new(plane.clone()))
            .await
            .unwrap();
        runtime
            .mount(&ApiRemotesPlugin::new(profile_gateway.clone()))
            .await
            .unwrap();
        let host = Arc::new(std::sync::Mutex::new(None));
        runtime.mount(&CaptureContext(host.clone())).await.unwrap();
        let host = host
            .lock()
            .unwrap()
            .clone()
            .expect("plugin context captured");
        let presets = Arc::new(AgentPresetRegistry::new(
            Arc::new(EmptyPresetMounter),
            "standard".into(),
            None,
        ));
        presets
            .register(
                &host,
                dsh_preset_agent_preset_registry::units::u103b::Definition {
                    id: "standard".into(),
                    name: None,
                    description: None,
                    order: None,
                    plugins: json!([]),
                },
            )
            .await
            .unwrap();
        let gateway = install_desktop_remote(
            &mut router,
            root.path(),
            None,
            None,
            Some(presets),
            None,
            None,
            Some(DesktopProfileRuntime {
                profile_dir: None,
                tools: Arc::new(ToolRegistry::new()),
                agents: LiveAgentRegistry::default(),
                commands: Arc::new(CommandRuntime::new()),
                approval: None,
                event_broker: Some(profile_gateway.remote_event_broker()),
                provider_settings: None,
                credentials: None,
                web_bridge: None,
                event_plane: Some(plane.clone()),
                services: None,
            }),
        )
        .await
        .expect("desktop remote composition installs");
        let state = Arc::new(HostState::new(router.with_gateway(gateway.clone())));
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(dsh_host::serve_until(
            dsh_host::HostOptions::desktop(),
            state.clone(),
            async move {
                let _ = stopped.await;
            },
        ));
        let deadline = Duration::from_secs(5);
        let address = tokio::time::timeout(deadline, state.lifecycle().ready())
            .await
            .expect("host becomes ready")
            .expect("host listens");
        let (mut socket, _) = tokio::time::timeout(
            deadline,
            tokio_tungstenite::connect_async(format!("ws://{address}/api/remote.mux")),
        )
        .await
        .expect("desktop mux upgrade completes")
        .expect("desktop mux upgrade succeeds");
        socket
            .send(Message::Text(
                json!({
                    "type": "open",
                    "streamId": "questions",
                    "endpoint": "$events",
                    "payload": {"args": {}},
                })
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
        let read_frame = async |socket: &mut tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >| {
            loop {
                match socket.next().await.expect("mux remains open").unwrap() {
                    Message::Text(text) => break serde_json::from_str::<Value>(&text).unwrap(),
                    Message::Ping(_) | Message::Pong(_) => {}
                    other => panic!("unexpected mux message: {other:?}"),
                }
            }
        };
        let ready = tokio::time::timeout(deadline, read_frame(&mut socket))
            .await
            .expect("event stream readiness");
        assert_eq!(ready["type"], "item", "{ready}");
        assert_eq!(ready["streamId"], "questions");
        assert_eq!(ready["value"]["type"], "ready", "{ready}");
        assert!(
            gateway.has_live_client(),
            "mux client can answer waterfalls"
        );
        assert!(
            profile_gateway.has_live_client(),
            "profile broker sees the desktop client"
        );

        let event = "user-questions/request";
        let request = json!({
            "callId": "question-call-1",
            "questions": [{"question": "Which label?", "options": [{"label": "Alpha"}]}],
        });
        let agent = AgentHandle::new("question-agent-1", CancelToken::new());
        let waterfall = plane
            .shared_waterfall::<WaterfallCall, Result<Option<Value>, HostWaterfallError>>(event);
        let dispatch = waterfall.dispatch(
            WaterfallCall {
                carrier_agent: Some(agent.clone()),
                request: ForwardedWaterfallRequest {
                    fields: request.as_object().unwrap().clone(),
                    agent: Some(agent),
                    signal: None,
                },
            },
            |_| Box::pin(async { Ok(None) }),
        );
        tokio::pin!(dispatch);
        let frame = tokio::time::timeout(deadline, async {
            tokio::select! {
                frame = read_frame(&mut socket) => frame,
                result = &mut dispatch => panic!("waterfall settled before delivery: {result:?}"),
            }
        })
        .await
        .unwrap_or_else(|_| {
            panic!(
                "question did not reach mux: live_client={}, pending={:?}",
                gateway.has_live_client(),
                gateway.pending_remote_events()
            )
        });
        assert_eq!(frame["type"], "item", "{frame}");
        assert_eq!(frame["streamId"], "questions");
        let question = &frame["value"];
        assert_eq!(question["type"], "waterfall", "{frame}");
        assert_eq!(question["event"], event);
        assert_eq!(question["agentId"], "question-agent-1");
        assert_eq!(question["request"], request);
        let event_id = question["eventId"].as_str().expect("broker event id");
        assert!(!event_id.is_empty());
        let answer = json!({"answers": [{"selected": ["Alpha"]}]});
        let result = unary(
            state.clone(),
            "$events/result",
            json!({
                "clientId": ready["value"]["clientId"],
                "eventId": event_id,
                "outcome": {"kind": "result", "value": answer},
            }),
        )
        .await;
        assert_eq!(result["result"]["ok"], true, "{result}");
        assert_eq!(
            tokio::time::timeout(deadline, dispatch)
                .await
                .unwrap()
                .unwrap(),
            Some(answer)
        );

        let created = unary(
            state.clone(),
            "session/create",
            json!({"request":{"cwd":root.path()}}),
        )
        .await;
        let id = created["result"]["value"]["sessionId"]
            .as_str()
            .unwrap_or_else(|| panic!("session/create failed: {created}"))
            .to_owned();
        let added = tokio::time::timeout(deadline, async {
            loop {
                let frame = read_frame(&mut socket).await;
                if frame["value"]["event"] == "api-session/added" {
                    break frame;
                }
            }
        })
        .await
        .expect("backend host events reach the desktop mux");
        assert_eq!(added["value"]["type"], "emit", "{added}");
        assert_eq!(added["value"]["args"][0]["sessionId"], id, "{added}");
        socket.close(None).await.unwrap();
        drop(socket);
        stop.send(()).unwrap();
        tokio::time::timeout(deadline, server)
            .await
            .expect("host stops")
            .unwrap()
            .unwrap();
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn desktop_remote_accepts_remote_mux_websocket_upgrade() {
        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        let gateway =
            install_desktop_remote(&mut router, root.path(), None, None, None, None, None, None)
                .await
                .expect("desktop remote composition installs");
        let state = Arc::new(HostState::new(router.with_gateway(gateway)));
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(dsh_host::serve_until(
            dsh_host::HostOptions::desktop(),
            state.clone(),
            async move {
                let _ = stopped.await;
            },
        ));
        let address = state.lifecycle().ready().await.expect("host listens");
        let url = format!("ws://{address}/api/remote.mux");
        let (mut socket, response) = tokio_tungstenite::connect_async(url)
            .await
            .expect("remote mux upgrade succeeds");
        assert_eq!(response.status(), 101);
        futures::SinkExt::send(
            &mut socket,
            tokio_tungstenite::tungstenite::Message::Text(
                serde_json::json!({
                    "type": "open",
                    "streamId": "workspace-follow",
                    "endpoint": "workspace/follow",
                    "payload": { "args": {} }
                })
                .to_string()
                .into(),
            ),
        )
        .await
        .expect("workspace/follow open frame writes");
        let frame = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            futures::StreamExt::next(&mut socket),
        )
        .await
        .expect("workspace/follow produces an initial frame")
        .expect("workspace/follow socket remains open")
        .expect("workspace/follow frame is valid");
        let text = frame.into_text().expect("workspace/follow frame is text");
        let frame: Value = serde_json::from_str(&text).expect("frame is JSON");
        assert_eq!(frame["type"], "item", "unexpected mux frame: {frame}");
        assert_eq!(frame["streamId"], "workspace-follow");
        assert_eq!(frame["value"]["type"], "baseline");

        let project = root.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        let workspace = unary(
            state.clone(),
            "workspace/create",
            json!({"request":{"path":project.display().to_string()}}),
        )
        .await;
        assert_eq!(
            workspace["result"]["ok"], true,
            "workspace/create failed: {workspace}"
        );
        let workspace_id = workspace["result"]["value"]["workspace"]["workspaceId"]
            .as_str()
            .expect("workspace id")
            .to_owned();
        let read_frame = async |socket: &mut tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >| {
            let frame = tokio::time::timeout(
                std::time::Duration::from_secs(2),
                futures::StreamExt::next(socket),
            )
            .await
            .expect("workspace/follow increment timeout")
            .expect("workspace/follow socket remains open")
            .expect("workspace/follow frame is valid");
            let text = frame.into_text().expect("workspace/follow frame is text");
            serde_json::from_str::<Value>(&text).expect("frame is JSON")
        };
        let created_folders = read_frame(&mut socket).await;
        assert_eq!(created_folders["value"]["type"], "environment");
        let created_upsert = read_frame(&mut socket).await;
        assert_eq!(created_upsert["value"]["type"], "upsert");
        let created_order = read_frame(&mut socket).await;
        assert_eq!(created_order["value"]["type"], "order");

        let create_session = async |state: Arc<HostState>, workspace_id: &str| {
            let created = unary(
                state,
                "session/create",
                json!({"request":{"workspaceId":workspace_id}}),
            )
            .await;
            assert_eq!(
                created["result"]["ok"], true,
                "session/create failed: {created}"
            );
            created["result"]["value"]["sessionId"]
                .as_str()
                .expect("session id")
                .to_owned()
        };
        let first = create_session(state.clone(), &workspace_id).await;
        let first_upsert = read_frame(&mut socket).await;
        assert_eq!(first_upsert["value"]["type"], "upsert");
        assert_eq!(
            first_upsert["value"]["workspace"]["sessionIds"],
            json!([first])
        );
        let second = create_session(state.clone(), &workspace_id).await;
        let second_upsert = read_frame(&mut socket).await;
        assert_eq!(second_upsert["value"]["type"], "upsert");
        assert_eq!(
            second_upsert["value"]["workspace"]["sessionIds"],
            json!([second, first])
        );
        drop(socket);
        let _ = stop.send(());
        server
            .await
            .expect("host server joins")
            .expect("host server stops cleanly");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn desktop_remote_terminal_create_attach_input_and_close() {
        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        let gateway =
            install_desktop_remote(&mut router, root.path(), None, None, None, None, None, None)
                .await
                .expect("desktop remote composition installs");
        let state = Arc::new(HostState::new(router.with_gateway(gateway)));
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(dsh_host::serve_until(
            dsh_host::HostOptions::desktop(),
            state.clone(),
            async move {
                let _ = stopped.await;
            },
        ));
        let address = state.lifecycle().ready().await.expect("host listens");

        let session_id = create_terminal_test_session(state.clone(), root.path()).await;
        let terminal_id = "desktop-terminal-mux-test";
        let shells = unary(
            state.clone(),
            "terminal/shells",
            json!({ "agentId": session_id }),
        )
        .await;
        assert_eq!(
            shells["result"]["ok"], true,
            "terminal/shells failed: {shells}"
        );
        let shell_path = shells["result"]["value"]
            .as_array()
            .and_then(|shells| {
                shells
                    .iter()
                    .find(|shell| {
                        shell["path"]
                            .as_str()
                            .is_some_and(|path| path.ends_with("/bash"))
                    })
                    .or_else(|| shells.first())
            })
            .and_then(|shell| shell["path"].as_str())
            .expect("terminal/shells returns a shell path")
            .to_owned();
        let created = unary(
            state.clone(),
            "terminal/create",
            json!({
                "agentId": session_id,
                "request": {
                    "shellPath": shell_path,
                    "id": terminal_id,
                    "cols": 80,
                    "rows": 24
                }
            }),
        )
        .await;
        assert_eq!(
            created["result"]["ok"], true,
            "terminal/create failed: {created}"
        );

        let url = format!("ws://{address}/api/remote.mux");
        let (mut socket, response) = tokio_tungstenite::connect_async(url)
            .await
            .expect("remote mux upgrade succeeds");
        assert_eq!(response.status(), 101);
        futures::SinkExt::send(
            &mut socket,
            tokio_tungstenite::tungstenite::Message::Text(
                json!({
                    "type": "open",
                    "streamId": "terminal-attach",
                    "endpoint": "terminal/attach",
                    "payload": { "args": { "agentId": session_id, "id": terminal_id } }
                })
                .to_string()
                .into(),
            ),
        )
        .await
        .expect("terminal/attach open frame writes");
        let first = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            futures::StreamExt::next(&mut socket),
        )
        .await
        .expect("terminal/attach snapshot timeout")
        .expect("terminal/attach socket remains open")
        .expect("terminal/attach frame is valid");
        let first: Value =
            serde_json::from_str(&first.into_text().expect("terminal/attach frame is text"))
                .expect("terminal/attach frame is JSON");
        assert_eq!(first["type"], "item", "unexpected mux frame: {first}");
        assert_eq!(first["value"]["type"], "snapshot");

        let input = json!({
            "type": "write",
            "sequence": 1,
            "data": "printf 'desk%s\\n' '-live-ok'\r",
            "typed": true
        });
        futures::SinkExt::send(
            &mut socket,
            tokio_tungstenite::tungstenite::Message::Text(
                json!({
                    "type": "item",
                    "streamId": "terminal-attach",
                    "value": input
                })
                .to_string()
                .into(),
            ),
        )
        .await
        .expect("terminal input frame writes");

        let mut output = String::new();
        for _ in 0..40 {
            if output.contains("desk-live-ok") {
                break;
            }
            let frame = tokio::time::timeout(
                std::time::Duration::from_secs(2),
                futures::StreamExt::next(&mut socket),
            )
            .await
            .expect("terminal output timeout")
            .expect("terminal socket remains open")
            .expect("terminal frame is valid");
            let frame: Value =
                serde_json::from_str(&frame.into_text().expect("terminal output frame is text"))
                    .expect("terminal output frame is JSON");
            if frame["type"] == "error" {
                panic!("terminal/attach failed: {frame}");
            }
            if frame["type"] == "item" && frame["value"]["type"] == "output" {
                output.push_str(frame["value"]["data"].as_str().unwrap_or_default());
            }
        }
        drop(socket);

        let closed = unary(
            state.clone(),
            "terminal/close",
            json!({ "agentId": session_id, "id": terminal_id }),
        )
        .await;
        assert_eq!(
            closed["result"]["ok"], true,
            "terminal/close failed: {closed}"
        );
        let _ = stop.send(());
        server
            .await
            .expect("host server joins")
            .expect("host server stops cleanly");
        assert!(
            output.contains("desk-live-ok"),
            "terminal output did not include executed shell marker; output: {output:?}"
        );
    }
    struct MemoryCredentials {
        records: Mutex<
            HashMap<CredentialKey, dsh_credentials_credentials::units::u007a::CredentialRecord>,
        >,
    }

    #[async_trait]
    impl dsh_credentials_credentials::units::u007a::CredentialProvider for MemoryCredentials {
        async fn resolve(
            &self,
            _: &dsh_credentials_credentials::units::u007a::CredentialRef,
        ) -> Result<
            Option<dsh_credentials_credentials::units::u007a::ResolvedCredential>,
            dsh_credentials_credentials::units::u007a::CredentialStoreError,
        > {
            Ok(None)
        }
        async fn describe(
            &self,
            _: &dsh_credentials_credentials::units::u007a::CredentialRef,
        ) -> Result<
            dsh_credentials_credentials::units::u007a::CredentialInfo,
            dsh_credentials_credentials::units::u007a::CredentialStoreError,
        > {
            Ok(dsh_credentials_credentials::units::u007a::CredentialInfo {
                configured: false,
                source: None,
                writable: true,
                masked: None,
            })
        }
        async fn set(
            &self,
            _: &dsh_credentials_credentials::units::u007a::CredentialRef,
            _: &str,
        ) -> Result<(), dsh_credentials_credentials::units::u007a::CredentialStoreError> {
            Ok(())
        }
        async fn unset(
            &self,
            _: &dsh_credentials_credentials::units::u007a::CredentialRef,
        ) -> Result<(), dsh_credentials_credentials::units::u007a::CredentialStoreError> {
            Ok(())
        }
        async fn read_record(
            &self,
            key: &CredentialKey,
        ) -> Result<
            Option<dsh_credentials_credentials::units::u007a::CredentialRecord>,
            dsh_credentials_credentials::units::u007a::CredentialStoreError,
        > {
            Ok(self
                .records
                .lock()
                .expect("records poisoned")
                .get(key)
                .cloned())
        }
        async fn describe_record(
            &self,
            key: &CredentialKey,
        ) -> Result<
            dsh_credentials_credentials::units::u007a::CredentialRecordInfo,
            dsh_credentials_credentials::units::u007a::CredentialStoreError,
        > {
            let configured = self
                .records
                .lock()
                .expect("records poisoned")
                .contains_key(key);
            Ok(
                dsh_credentials_credentials::units::u007a::CredentialRecordInfo {
                    configured,
                    kind: configured.then(|| "grant".to_owned()),
                    writable: true,
                },
            )
        }
        async fn list_records(
            &self,
        ) -> Result<
            Vec<dsh_credentials_credentials::units::u007a::CredentialRecordEntry>,
            dsh_credentials_credentials::units::u007a::CredentialStoreError,
        > {
            Ok(self
                .records
                .lock()
                .expect("records poisoned")
                .iter()
                .map(
                    |(key, record)| dsh_credentials_credentials::units::u007a::CredentialRecordEntry {
                        key: key.clone(),
                        kind: record.kind().into(),
                    },
                )
                .collect())
        }
        async fn modify_record<'a>(
            &'a self,
            key: &'a CredentialKey,
            mutate: dsh_credentials_credentials::units::u007a::CredentialMutation<'a>,
        ) -> Result<
            Option<dsh_credentials_credentials::units::u007a::CredentialRecord>,
            dsh_credentials_credentials::units::u007a::CredentialStoreError,
        > {
            let current = self
                .records
                .lock()
                .expect("records poisoned")
                .get(key)
                .cloned();
            let next = mutate(current).await;
            if let Some(record) = next.clone() {
                self.records
                    .lock()
                    .expect("records poisoned")
                    .insert(key.clone(), record);
            } else {
                self.records.lock().expect("records poisoned").remove(key);
            }
            Ok(next)
        }
        async fn delete_record(
            &self,
            key: &CredentialKey,
        ) -> Result<(), dsh_credentials_credentials::units::u007a::CredentialStoreError> {
            self.records.lock().expect("records poisoned").remove(key);
            Ok(())
        }
    }

    struct PromptGrantFlow {
        key: CredentialKey,
        methods: Vec<dsh_credentials_authorization::units::u005b::AuthorizationMethod>,
    }

    #[async_trait]
    impl dsh_credentials_authorization::units::u005b::AuthorizationFlow for PromptGrantFlow {
        fn key(&self) -> &CredentialKey {
            &self.key
        }
        fn label(&self) -> &str {
            "Test Provider"
        }
        fn methods(&self) -> &[dsh_credentials_authorization::units::u005b::AuthorizationMethod] {
            &self.methods
        }
        async fn run(
            &self,
            session: &dyn dsh_credentials_authorization::units::u005b::AuthorizationSession,
        ) -> Result<(), AuthorizationError> {
            session.notify(AuthorizationNotice {
                message: "Continue in your browser".into(),
                url: Some("https://provider.example/oauth".into()),
                code: None,
            });
            let answer = session
                .prompt(AuthorizationPrompt::Text {
                    message: "Paste the authorization code".into(),
                    placeholder: Some("code".into()),
                })
                .await?;
            session
                .commit(
                    dsh_credentials_credentials::units::u007a::CredentialRecord::Grant {
                        payload: json!({ "token": answer }),
                    },
                )
                .await
        }
    }

    #[tokio::test]
    async fn authorization_endpoints_carry_notice_prompt_answer_and_commit() {
        let credentials = Arc::new(MemoryCredentials {
            records: Mutex::new(HashMap::new()),
        });
        let service = Arc::new(AuthorizationService::new(credentials.clone()));
        let key = CredentialKey::new("llm-pi-ai", "test-provider").expect("test key");
        let _registration = service
            .register_flow(Arc::new(PromptGrantFlow {
                key: key.clone(),
                methods: vec![
                    dsh_credentials_authorization::units::u005b::AuthorizationMethod {
                        id: "oauth".into(),
                        label: "Sign in with Test Provider".into(),
                    },
                ],
            }))
            .expect("flow registers");
        let mut router = RpcRouter::new(Arc::new(Admit));
        install_authorization_remote(&mut router, service.clone())
            .expect("authorization endpoints register");
        let state = Arc::new(HostState::new(router));
        let listed = unary(state.clone(), "authorization/list", json!({})).await;
        assert_eq!(listed["result"]["ok"], true, "list failed: {listed}");
        assert_eq!(
            listed["result"]["value"]["entries"][0]["methods"][0]["label"],
            "Sign in with Test Provider"
        );
        let response = unary(
            state.clone(),
            "authorization/begin",
            json!({ "key": key.as_str() }),
        )
        .await;
        assert_eq!(response["result"]["ok"], true, "begin failed: {response}");
        let attempt_id = response["result"]["value"]["attemptId"]
            .as_str()
            .expect("attempt id")
            .to_owned();

        let mut prompted = None;
        for _ in 0..30 {
            let response = unary(
                state.clone(),
                "authorization/status",
                json!({ "attemptId": attempt_id }),
            )
            .await;
            assert_eq!(response["result"]["ok"], true, "status failed: {response}");
            let snapshot = response["result"]["value"].clone();
            if !snapshot["prompt"].is_null() {
                prompted = Some(snapshot);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let prompted = prompted.expect("flow reaches its prompt");
        assert_eq!(
            prompted["notices"][0]["url"],
            "https://provider.example/oauth"
        );
        assert_eq!(prompted["prompt"]["kind"], "text");

        let answered = unary(
            state.clone(),
            "authorization/answer",
            json!({ "attemptId": attempt_id, "answer": "test-code" }),
        )
        .await;
        assert_eq!(answered["result"]["ok"], true, "answer failed: {answered}");
        let mut terminal = None;
        for _ in 0..30 {
            let response = unary(
                state.clone(),
                "authorization/status",
                json!({ "attemptId": attempt_id }),
            )
            .await;
            assert_eq!(response["result"]["ok"], true, "status failed: {response}");
            let snapshot = response["result"]["value"].clone();
            if snapshot["status"] != "running" {
                terminal = Some(snapshot);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(terminal.expect("attempt settles")["status"], "authorized");
        assert!(
            credentials
                .records
                .lock()
                .expect("records poisoned")
                .contains_key(&key),
            "flow commit reached the credential store"
        );

        let entry = |listed: &Value| listed["result"]["value"]["entries"][0]["signedIn"].clone();
        let listed = unary(state.clone(), "authorization/list", json!({})).await;
        assert_eq!(entry(&listed), true, "{listed}");
        let unknown = json!({ "key": "llm-pi-ai/unregistered" });
        let refused = unary(state.clone(), "authorization/signOut", unknown).await;
        assert_eq!(refused["result"]["ok"], false, "{refused}");
        assert!(!credentials.records.lock().unwrap().is_empty());
        for _ in 0..2 {
            let payload = json!({ "key": key.as_str() });
            let signed_out = unary(state.clone(), "authorization/signOut", payload).await;
            assert_eq!(signed_out["result"]["ok"], true, "{signed_out}");
            assert!(credentials.records.lock().unwrap().is_empty());
        }
        let listed = unary(state.clone(), "authorization/list", json!({})).await;
        assert_eq!(entry(&listed), false, "{listed}");

        let typed = dsh_credentials_credentials::units::u007a::CredentialRecord::ApiKey {
            key: Some("typed-by-hand".into()),
            env: None,
        };
        credentials.records.lock().unwrap().insert(key.clone(), typed);
        let listed = unary(state.clone(), "authorization/list", json!({})).await;
        assert_eq!(entry(&listed), false, "an API key is no sign-in: {listed}");
        let payload = json!({ "key": key.as_str() });
        unary(state.clone(), "authorization/signOut", payload).await;
        assert!(credentials.records.lock().unwrap().contains_key(&key), "an API key stays");
    }

    /// Durable route-coverage guard for the missing-unary-route defect class
    /// (runtime evidence: `gateway/internal: Host unary commands/list failed
    /// with HTTP 404 Not Found` at central b1d60b2a47). Two invariants:
    ///
    /// 1. Every unary endpoint the composed dispatcher implements is
    ///    registered on the desktop Host router — an implemented endpoint can
    ///    never again be left unexposed.
    /// 2. The oracle desktop unary endpoints the clone has migrated are
    ///    pinned by name, so a dispatcher regression that drops the
    ///    implementation itself is also caught here.
    #[tokio::test]
    async fn desktop_remote_router_covers_every_dispatcher_unary_endpoint() {
        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        let gateway =
            install_desktop_remote(&mut router, root.path(), None, None, None, None, None, None)
                .await
                .expect("desktop remote composition installs");
        let _state = Arc::new(HostState::new(router.with_gateway(gateway)));

        // Recompose the inventory independently so this test detects drift in
        // either direction instead of trivially mirroring the install path.
        let inventory_root = tempfile::tempdir().unwrap();
        let inventory_backend = dsh_app_web::backend::BrowserBackend::open_with_options(
            inventory_root.path(),
            dsh_app_web::backend::BrowserBackendOptions {
                compose_plugin_manager: false,
                ..dsh_app_web::backend::BrowserBackendOptions::default()
            },
        )
        .await
        .expect("inventory backend opens");
        let inventory = dsh_app_web::backend::compose_dispatcher_with_backend(inventory_backend)
            .unary_endpoints();
        assert!(
            !inventory.is_empty(),
            "the dispatcher implements a unary surface"
        );

        // `router` was consumed into HostState; registrations are exercised
        // structurally through a fresh router installed the same way.
        let mut probe = RpcRouter::new(Arc::new(Admit));
        let probe_root = tempfile::tempdir().unwrap();
        let probe_gateway = install_desktop_remote(
            &mut probe,
            probe_root.path(),
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .await
        .expect("probe desktop remote composition installs");
        drop(probe_gateway);
        let missing: Vec<&String> = inventory
            .iter()
            .filter(|endpoint| !probe.has_endpoint(endpoint))
            .collect();
        assert!(
            missing.is_empty(),
            "desktop router is missing dispatcher-implemented unary routes: {missing:?}"
        );
        assert!(
            !probe.has_endpoint("workspace/state"),
            "workspace/state is not in the oracle workspace unary surface"
        );

        // Oracle anchor: the desktop client names these unary endpoints
        // (oracle `packages/experimental/liveshare/src/endpoint-classification.ts`
        // enumerates the client-namable surface; the desktop owner client may
        // call all of them). Each pinned endpoint the clone has migrated must
        // stay implemented AND registered.
        const PINNED_ORACLE_UNARY: &[&str] = &[
            "commands/list",
            "session/list",
            "session/create",
            "session/rename",
            "session/prompt",
            "session/cancel",
            "session/fork",
            "session/attachment",
            "session/events",
            "session/search",
            "session/projections",
            "session/modelCatalog",
            "session/selectModel",
            "session/updateQueue",
            "session/resumeQueue",
            "workspace/initializeDefault",
            "workspace/create",
            "workspace/rename",
            "workspace/delete",
            "workspace/insertBefore",
            "workspace/insertSessionBefore",
            "workspace/archiveSession",
            "workspace/unarchiveSession",
            "workspace/pinSession",
            "workspace/unpinSession",
            "settings/describe",
            "settings/update",
            "settings/replace",
            "settings/mutate",
            "settings/openSettingsDocument",
            "credentials/describe",
            "credentials/set",
            "credentials/unset",
            "terminal/shells",
            "terminal/environment",
            "terminal/list",
            "terminal/create",
            "terminal/rename",
            "terminal/close",
            "llm/listProviders",
            "llm/listConfigurableProviders",
            "llm/discoverModels",
            "account/getState",
            "account/startSignIn",
            "account/cancelSignIn",
            "account/signOut",
            "account/getProfile",
            "account/getBalance",
            "account/hasRunningAccountTasks",
            "directoryPicker/pick",
            "directoryPicker/list",
            "directoryPicker/createDirectory",
        ];
        for endpoint in PINNED_ORACLE_UNARY {
            assert!(
                inventory.iter().any(|implemented| implemented == endpoint),
                "oracle unary endpoint {endpoint} lost its dispatcher implementation"
            );
            assert!(
                probe.has_endpoint(endpoint),
                "oracle unary endpoint {endpoint} is not registered on the desktop router"
            );
        }
    }

    /// Runtime-evidence regression: `commands/list` must serve the real
    /// backend-owned command registry for a live Session, not 404.
    #[tokio::test]
    async fn desktop_remote_commands_list_serves_the_session_command_catalog() {
        let root = tempfile::tempdir().unwrap();
        let mut router = RpcRouter::new(Arc::new(Admit));
        let gateway =
            install_desktop_remote(&mut router, root.path(), None, None, None, None, None, None)
                .await
                .expect("desktop remote composition installs");
        let state = Arc::new(HostState::new(router.with_gateway(gateway)));

        let project = root.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        let workspace = unary(
            state.clone(),
            "workspace/create",
            json!({"request":{"path":project.display().to_string()}}),
        )
        .await;
        assert_eq!(
            workspace["result"]["ok"], true,
            "workspace/create failed: {workspace}"
        );
        let workspace_id = workspace["result"]["value"]["workspace"]["workspaceId"]
            .as_str()
            .expect("workspace id")
            .to_owned();
        let created = unary(
            state.clone(),
            "session/create",
            json!({"request":{"workspaceId":workspace_id}}),
        )
        .await;
        assert_eq!(
            created["result"]["ok"], true,
            "session/create failed: {created}"
        );
        let session_id = created["result"]["value"]["sessionId"]
            .as_str()
            .expect("session id")
            .to_owned();

        let listed = unary(
            state.clone(),
            "commands/list",
            json!({"agentId": session_id}),
        )
        .await;
        assert_eq!(
            listed["result"]["ok"], true,
            "commands/list failed — the b1d60b2a47 404 defect regressed: {listed}"
        );
        assert!(
            listed["result"]["value"].is_array(),
            "commands/list returns the name-sorted descriptor array: {listed}"
        );
    }
}
