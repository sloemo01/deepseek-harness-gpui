//! DeepSeek Platform account service plane for the native Host composition.
//!
//! Port of `packages/account/deepseek-account`: the PKCE sign-in attempt, the
//! stored grant, profile and balance reads, background revocation, and the
//! request credential released to the configured inference origin. Token
//! material never crosses Remote.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use dsh_account_deepseek_account::units::u010a::{
    ACCOUNT_TOKEN_HEADER, AccountClientMetadata, platform_client_headers, platform_wire_locale,
    project_balance, project_profile,
};
use dsh_account_deepseek_auth::units::u004a::{
    AccountCredentialProvider, AccountRequestCredential, facades::BoxedResultFuture,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest;
use tokio::sync::{oneshot, watch};
use tokio_util::sync::CancellationToken;

const DEFAULT_PLATFORM_ORIGIN: &str = "https://platform.deepseek.com";
const DEFAULT_INFERENCE_ORIGIN: &str = "https://api.deepseek.com";
/// Upper bound for one whole attempt; a shorter server TTL wins.
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(600);
/// Deadline of one Platform request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Logout attempts after the first one fails; each delay doubles.
const LOGOUT_RETRIES: u32 = 5;
const LOGOUT_RETRY_DELAY: Duration = Duration::from_secs(1);
const MAX_PLATFORM_BODY: usize = 65_536;
const MAX_AVATAR_BYTES: usize = 2 * 1024 * 1024;

type Headers = HashMap<String, String>;

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
struct StoredAccount {
    token: String,
    device_id: String,
    /// Platform origin that issued the token; another environment's grant is dropped.
    issuer: String,
    /// Name, contact and picture URL of the token's account. The Platform may refuse
    /// to repeat them after sign-in, so they outlive a restart.
    #[serde(skip_serializing_if = "Option::is_none")]
    profile: Option<Value>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptView {
    id: String,
    phase: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    authorize_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<&'static str>,
}

impl AttemptView {
    fn active(&self) -> bool {
        matches!(
            self.phase,
            "initializing" | "waiting-browser" | "exchanging" | "committing"
        )
    }
}

/// How the Host answers the browser's `/oauth/callback` request.
#[derive(Debug, PartialEq, Eq)]
pub enum CallbackReply {
    /// Reject without touching the attempt.
    Status(u16),
    /// Sign-in finished; continue on Platform's completion page.
    Completed(String),
    /// Sign-in failed in a browser tab.
    Failed { chinese: bool },
    /// The attempt ended without anything to show.
    Empty,
}

struct Callback {
    code: String,
    reply: oneshot::Sender<CallbackReply>,
}

struct Attempt {
    view: AttemptView,
    /// Browser-visible origin that receives the callback.
    origin: String,
    state: String,
    callback: Option<oneshot::Sender<Callback>>,
    cancel: CancellationToken,
    done: CancellationToken,
}

/// Identity a sign-in attempt captures from the UI that started it.
struct Requester {
    origin: String,
    source: &'static str,
    locale: &'static str,
    headers: Headers,
}

struct AccountInner {
    stored: StoredAccount,
    attempt: Option<Attempt>,
    /// Cancelled when the current sign-in ends.
    signed_out: CancellationToken,
    /// Profile returned with the token exchange, used for the first read.
    initial_profile: Option<Value>,
    /// Last ready profile of the stored token, shown when a refresh fails.
    last_profile: Option<Value>,
}

/// Work a sign-out would interrupt, owned by the backend that runs agents.
pub trait AccountTasks: Send + Sync {
    /// Whether a running agent's latest request used the account route.
    fn running(&self) -> bool;
    /// The account is signed out: cancel those agents, keep their queued
    /// messages, and tell the plugins.
    fn cancel(&self);
    /// Tell connected clients that the Platform rejected the stored token.
    fn session_expired(&self);
}

/// Revisions of the published state; the second counts credential changes.
type Revision = (u64, u64);

#[derive(Clone)]
pub struct AccountBackend {
    file: Arc<PathBuf>,
    origin: Arc<String>,
    inference_origin: Arc<String>,
    inner: Arc<Mutex<AccountInner>>,
    changes: Arc<watch::Sender<Revision>>,
    tasks: Arc<Mutex<Option<Arc<dyn AccountTasks>>>>,
    client: reqwest::Client,
}

fn millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn random_urlsafe(bytes: usize) -> String {
    let mut data = vec![0_u8; bytes];
    rand::thread_rng().fill_bytes(&mut data);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

/// A Platform failure as the safe code a sign-in attempt shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlatformError {
    NoResponse,
    Network,
    Protocol,
    Storage,
    Expired,
    Unauthorized,
    Cancelled,
}

impl PlatformError {
    fn code(self) -> &'static str {
        match self {
            Self::NoResponse => "no-response",
            Self::Network => "network",
            Self::Protocol | Self::Cancelled => "protocol",
            Self::Storage => "storage",
            Self::Expired | Self::Unauthorized => "expired",
        }
    }
}

/// Unwrap `{code: 0, data: {biz_code: 0, biz_data}}`.
fn envelope_data(value: &Value, authenticated: bool) -> Result<Value, PlatformError> {
    let code = value.get("code").and_then(Value::as_i64);
    if authenticated && code == Some(40003) {
        return Err(PlatformError::Unauthorized);
    }
    let biz = value.pointer("/data/biz_code").and_then(Value::as_i64);
    if code != Some(0) || biz != Some(0) {
        return Err(PlatformError::Protocol);
    }
    Ok(value
        .pointer("/data/biz_data")
        .cloned()
        .unwrap_or(Value::Null))
}

fn loopback(host: Option<&str>) -> bool {
    matches!(host, Some("localhost" | "127.0.0.1" | "::1" | "[::1]"))
}

/// An HTTP(S) origin without credentials, path, query or fragment.
fn origin_of(value: &str, name: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(value).map_err(|_| format!("invalid {name}"))?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.scheme(), "http" | "https")
    {
        return Err(format!("{name} must be an HTTP(S) origin"));
    }
    Ok(url)
}

/// Browser-visible loopback origin with an explicit port, so the callback
/// returns to this Host even through an SSH-forwarded local port.
fn login_origin(value: &str) -> Result<String, PlatformError> {
    let url = origin_of(value, "callback origin").map_err(|_| PlatformError::Protocol)?;
    // `Url` drops a scheme's default port, so port 80 is read from the text.
    let port = value
        .trim_end_matches('/')
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse::<u16>().ok())
        .filter(|port| *port != 0);
    match (url.scheme(), url.host_str(), port) {
        ("http", host, Some(port)) if loopback(host) => {
            Ok(format!("http://{}:{port}", host.unwrap_or_default()))
        }
        _ => Err(PlatformError::Protocol),
    }
}

/// Accept only the given page of the configured Platform origin.
fn browser_url(value: &Value, origin: &str, path: &str) -> Result<url::Url, PlatformError> {
    let url = value
        .as_str()
        .and_then(|value| url::Url::parse(value).ok())
        .ok_or(PlatformError::Protocol)?;
    if url.origin().ascii_serialization() != origin
        || url.path() != path
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(PlatformError::Protocol);
    }
    Ok(url)
}

fn client_headers(client: &AccountClientMetadata) -> Headers {
    platform_client_headers(None, client)
}

fn client_of(args: &Value) -> Result<AccountClientMetadata, String> {
    serde_json::from_value(args.clone()).map_err(|error| format!("invalid client: {error}"))
}

/// Node's `os.platform()`, `os.arch()` and `os.release()` spellings.
fn device() -> (String, String) {
    let platform = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    };
    let release = std::process::Command::new("uname")
        .arg("-r")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default();
    (
        format!("{platform}-{arch}"),
        format!("{platform} {release}").trim_end().to_owned(),
    )
}

impl AccountBackend {
    pub async fn open(state_root: &Path) -> Result<Self, String> {
        let variable = |name: &str, fallback: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| fallback.to_owned())
        };
        Self::open_with(
            state_root,
            &variable("DSH_ACCOUNT_PLATFORM_ORIGIN", DEFAULT_PLATFORM_ORIGIN),
            &variable("DSH_ACCOUNT_INFERENCE_ORIGIN", DEFAULT_INFERENCE_ORIGIN),
        )
        .await
    }

    async fn open_with(state_root: &Path, platform: &str, inference: &str) -> Result<Self, String> {
        let platform = origin_of(platform, "account platform origin")?;
        if platform.scheme() != "https" && !loopback(platform.host_str()) {
            return Err("account platform origin must use HTTPS".into());
        }
        let origin = platform.origin().ascii_serialization();
        let inference = origin_of(inference, "account inference origin")?;
        let file = state_root.join("account-credentials.json");
        let mut stored = match tokio::fs::read_to_string(&file).await {
            Ok(text) => serde_json::from_str::<StoredAccount>(&text)
                .map_err(|error| format!("invalid account credential store: {error}"))?,
            Err(error) if error.kind() == ErrorKind::NotFound => StoredAccount::default(),
            Err(error) => return Err(format!("account credential store read failed: {error}")),
        };
        if !stored.token.is_empty() && stored.issuer != origin {
            stored.token.clear();
            stored.issuer.clear();
            stored.profile = None;
            write_store(&file, &stored).await?;
        }
        let last_profile = stored.profile.as_ref().map(ready_profile);
        Ok(Self {
            file: Arc::new(file),
            origin: Arc::new(origin),
            inference_origin: Arc::new(inference.origin().ascii_serialization()),
            inner: Arc::new(Mutex::new(AccountInner {
                stored,
                attempt: None,
                signed_out: CancellationToken::new(),
                initial_profile: None,
                last_profile,
            })),
            changes: Arc::new(watch::channel((0, 0)).0),
            tasks: Arc::default(),
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(REQUEST_TIMEOUT)
                .build()
                .map_err(|error| error.to_string())?,
        })
    }

    /// Install the owner of running agents and client events.
    pub fn install_tasks(&self, tasks: Arc<dyn AccountTasks>) {
        *self.tasks.lock().expect("account tasks poisoned") = Some(tasks);
    }

    fn tasks(&self) -> Option<Arc<dyn AccountTasks>> {
        self.tasks.lock().expect("account tasks poisoned").clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, AccountInner> {
        self.inner.lock().expect("account state poisoned")
    }

    fn changed(&self, credentials: bool) {
        self.changes.send_modify(|(state, grants)| {
            *state += 1;
            *grants += u64::from(credentials);
        });
    }

    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
        token: Option<&str>,
        headers: &Headers,
    ) -> Result<Value, PlatformError> {
        let mut request = self
            .client
            .request(method, format!("{}{path}", self.origin));
        for (name, value) in headers {
            request = request.header(name, value);
        }
        if let Some(token) = token {
            request = request.header(ACCOUNT_TOKEN_HEADER, token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request
            .send()
            .await
            .map_err(|_| PlatformError::NoResponse)?;
        let status = response.status();
        if status.as_u16() == 401 && token.is_some() {
            return Err(PlatformError::Unauthorized);
        }
        if !status.is_success() {
            tracing::warn!(
                path,
                status = status.as_u16(),
                "account platform request failed"
            );
            return Err(PlatformError::Network);
        }
        let mut response = response;
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| PlatformError::Protocol)?
        {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > MAX_PLATFORM_BODY {
                return Err(PlatformError::Protocol);
            }
        }
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| PlatformError::Protocol)?;
        let data = envelope_data(&value, token.is_some());
        if let Err(error) = &data {
            let code = value.get("code").and_then(|code| code.as_i64());
            let biz_code = value
                .pointer("/data/biz_code")
                .and_then(|code| code.as_i64());
            tracing::warn!(
                path,
                code,
                biz_code,
                error = error.code(),
                "account platform response rejected"
            );
        }
        data
    }

    async fn auth(
        &self,
        method: &str,
        body: Value,
        headers: &Headers,
    ) -> Result<Value, PlatformError> {
        self.request(
            reqwest::Method::POST,
            &format!("/auth-api/v0/dsh/{method}"),
            Some(body),
            None,
            headers,
        )
        .await
    }

    fn snapshot(&self) -> Value {
        let inner = self.lock();
        let signed_in = !inner.stored.token.is_empty();
        let attempt = inner
            .attempt
            .as_ref()
            .map(|attempt| &attempt.view)
            .filter(|view| signed_in || view.phase != "succeeded");
        json!({
            "status": if signed_in { "credential-stored" } else { "signed-out" },
            "links": {
                "usageUrl": format!("{}/usage", self.origin),
                "topUpUrl": format!("{}/top_up", self.origin),
            },
            "attempt": attempt,
        })
    }

    pub async fn get_state(&self) -> Result<Value, String> {
        Ok(self.snapshot())
    }

    /// Complete state now and after every change, as `account/watch` sends it.
    pub fn watch(&self) -> impl futures::Stream<Item = Value> + Send + 'static {
        let mut changes = self.changes.subscribe();
        let service = self.clone();
        let mut seen = None;
        async_stream::stream! {
            loop {
                let (_, grants) = *changes.borrow_and_update();
                let kind = if seen.is_some_and(|seen| seen != grants) {
                    "credentials-changed"
                } else {
                    "snapshot"
                };
                seen = Some(grants);
                yield json!({ "type": kind, "state": service.snapshot() });
                if changes.changed().await.is_err() {
                    return;
                }
            }
        }
    }

    async fn persist(&self, stored: StoredAccount) -> Result<(), String> {
        write_store(&self.file, &stored).await?;
        self.lock().stored = stored;
        Ok(())
    }

    fn update_attempt(&self, id: &str, update: impl FnOnce(&mut AttemptView)) {
        {
            let mut inner = self.lock();
            let Some(attempt) = inner.attempt.as_mut().filter(|a| a.view.id == id) else {
                return;
            };
            attempt.view.authorize_url = None;
            update(&mut attempt.view);
        }
        self.changed(false);
    }

    /// `account/startSignIn`: join an active attempt or start a new one.
    pub async fn start_sign_in(
        &self,
        client: Value,
        callback_origin: &str,
        login_source: &str,
    ) -> Result<Value, String> {
        let client = client_of(&client)?;
        let requester = Requester {
            origin: login_origin(callback_origin).map_err(|error| error.code().to_owned())?,
            source: if login_source == "desktop" {
                "desktop"
            } else {
                "web"
            },
            locale: platform_wire_locale(&client.locale),
            headers: client_headers(&client),
        };
        let id = uuid::Uuid::new_v4().to_string();
        let state = random_urlsafe(32);
        let (callback, code) = oneshot::channel();
        let (cancel, done) = (CancellationToken::new(), CancellationToken::new());
        {
            let mut inner = self.lock();
            if inner.attempt.as_ref().is_some_and(|a| a.view.active()) {
                drop(inner);
                return Ok(self.snapshot());
            }
            inner.attempt = Some(Attempt {
                view: AttemptView {
                    id: id.clone(),
                    phase: "initializing",
                    authorize_url: None,
                    expires_at: None,
                    error_code: None,
                },
                origin: requester.origin.clone(),
                state: state.clone(),
                callback: Some(callback),
                cancel: cancel.clone(),
                done: done.clone(),
            });
        }
        let service = self.clone();
        tokio::spawn(async move {
            let _finished = done.drop_guard();
            service.settle(id, state, code, cancel, requester).await;
        });
        self.changed(false);
        Ok(self.snapshot())
    }

    /// Run one attempt, publish its outcome and answer the waiting browser.
    async fn settle(
        &self,
        id: String,
        state: String,
        code: oneshot::Receiver<Callback>,
        cancel: CancellationToken,
        requester: Requester,
    ) {
        let mut reply = None;
        let result = self
            .run(&id, &state, code, &cancel, &requester, &mut reply)
            .await;
        let answer = match result {
            Ok(completion) => {
                self.update_attempt(&id, |view| view.phase = "succeeded");
                self.changed(true);
                CallbackReply::Completed(completion)
            }
            Err(PlatformError::Cancelled) => {
                self.update_attempt(&id, |view| view.phase = "cancelled");
                CallbackReply::Empty
            }
            Err(error) => {
                tracing::warn!(error = error.code(), "account sign-in failed");
                self.update_attempt(&id, |view| {
                    view.phase = if error == PlatformError::Expired {
                        "expired"
                    } else {
                        "failed"
                    };
                    view.error_code = Some(error.code());
                });
                if requester.source == "web" {
                    CallbackReply::Failed {
                        chinese: requester.locale == "zh_CN",
                    }
                } else {
                    CallbackReply::Empty
                }
            }
        };
        if let Some(reply) = reply {
            let _ = reply.send(answer);
        }
    }

    async fn run(
        &self,
        id: &str,
        state: &str,
        code: oneshot::Receiver<Callback>,
        cancel: &CancellationToken,
        requester: &Requester,
        reply: &mut Option<oneshot::Sender<CallbackReply>>,
    ) -> Result<String, PlatformError> {
        let verifier = random_urlsafe(32);
        let redirect_uri = format!("{}/oauth/callback", requester.origin);
        let mut authorize_id = None;
        let mut deadline = tokio::time::Instant::now() + ATTEMPT_TIMEOUT;
        let work = async {
            let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(sha2::Sha256::digest(verifier.as_bytes()));
            let init = self
                .auth(
                    "auth_init",
                    json!({
                        "code_challenge": challenge,
                        "code_challenge_method": "S256",
                        "state": state,
                        "redirect_uri": redirect_uri,
                        "locale": requester.locale,
                        "login_source": requester.source,
                    }),
                    &requester.headers,
                )
                .await?;
            let authorize = browser_url(&init["authorize_url"], &self.origin, "/dsh/authorize")?;
            let ttl = init["expires_in"]
                .as_f64()
                .filter(|seconds| *seconds > 0.0)
                .ok_or(PlatformError::Protocol)?;
            authorize_id = Some(
                init["authorize_id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or(PlatformError::Protocol)?
                    .to_owned(),
            );
            Ok((
                authorize,
                Duration::from_secs_f64(ttl.min(ATTEMPT_TIMEOUT.as_secs_f64())),
            ))
        };
        let (authorize, ttl) = tokio::select! {
            result = work => result?,
            () = cancel.cancelled() => return Err(PlatformError::Cancelled),
        };
        deadline = deadline.min(tokio::time::Instant::now() + ttl);
        self.update_attempt(id, |view| {
            view.phase = "waiting-browser";
            view.authorize_url = Some(authorize.into());
            view.expires_at = Some(millis() + ttl.as_millis() as u64);
        });
        let exchange = async {
            let callback = code.await.map_err(|_| PlatformError::Protocol)?;
            *reply = Some(callback.reply);
            self.update_attempt(id, |view| view.phase = "exchanging");
            let device_id = self.device_id().await?;
            let (model, os) = device();
            self.auth(
                "auth_exchange",
                json!({
                    "code": callback.code,
                    "code_verifier": verifier,
                    "redirect_uri": redirect_uri,
                    "device_id": device_id,
                    "device_model": model,
                    "os_version": os,
                }),
                &requester.headers,
            )
            .await
            .map(|value| (value, device_id))
        };
        let exchanged = tokio::select! {
            result = exchange => result,
            () = cancel.cancelled() => Err(PlatformError::Cancelled),
            () = tokio::time::sleep_until(deadline) => Err(PlatformError::Expired),
        };
        let (exchanged, device_id) = match exchanged {
            Ok(exchanged) => exchanged,
            Err(error) => {
                if matches!(error, PlatformError::Cancelled | PlatformError::Expired)
                    && let Some(authorize_id) = authorize_id
                {
                    self.cancel_request(authorize_id, verifier, requester.headers.clone());
                }
                return Err(error);
            }
        };
        let token = exchanged["token"]
            .as_str()
            .filter(|token| !token.is_empty() && token.bytes().all(|b| (0x21..=0x7e).contains(&b)))
            .ok_or(PlatformError::Protocol)?
            .to_owned();
        let mut completion = browser_url(
            &exchanged["authorized_url"],
            &self.origin,
            "/dsh/authorized",
        )?;
        let kept: Vec<(String, String)> = completion
            .query_pairs()
            .filter(|(key, _)| key != "login_source")
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        completion
            .query_pairs_mut()
            .clear()
            .extend_pairs(kept)
            .append_pair("login_source", requester.source);
        self.update_attempt(id, |view| view.phase = "committing");
        // Invalid optional user data falls back to the profile request.
        let profile = exchanged
            .get("user")
            .filter(|user| !user.is_null())
            .and_then(|user| project_profile(user).ok())
            .and_then(|profile| serde_json::to_value(profile).ok());
        self.persist(StoredAccount {
            token,
            device_id,
            issuer: self.origin.as_str().to_owned(),
            profile: profile.clone(),
        })
        .await
        .map_err(|_| PlatformError::Storage)?;
        let mut inner = self.lock();
        inner.last_profile = None;
        inner.initial_profile = profile;
        Ok(completion.into())
    }

    /// The stable device identity, created on the first exchange.
    async fn device_id(&self) -> Result<String, PlatformError> {
        let mut stored = self.lock().stored.clone();
        if stored.device_id.is_empty() {
            stored.device_id = uuid::Uuid::new_v4().to_string();
            self.persist(stored.clone())
                .await
                .map_err(|_| PlatformError::Storage)?;
        }
        Ok(stored.device_id)
    }

    fn cancel_request(&self, authorize_id: String, verifier: String, headers: Headers) {
        let service = self.clone();
        tokio::spawn(async move {
            let body = json!({ "authorize_id": authorize_id, "code_verifier": verifier });
            let _ = service.auth("auth_cancel", body, &headers).await;
        });
    }

    /// Hand `/oauth/callback` to the waiting attempt and wait for its outcome.
    ///
    /// @param host - the request's `Host` header; another origin is not this attempt's.
    /// @param get - whether the request method is GET.
    /// @param query - raw query string.
    /// @returns the response, or `None` when no attempt expects a callback on this origin.
    pub async fn callback(&self, host: &str, get: bool, query: &str) -> Option<CallbackReply> {
        let received = url::Url::parse(&format!("http://{host}")).ok()?;
        let outcome = {
            let mut inner = self.lock();
            let attempt = inner.attempt.as_mut()?;
            if attempt.done.is_cancelled() || url::Url::parse(&attempt.origin).ok()? != received {
                return None;
            }
            let values = |name: &str| -> Vec<String> {
                url::form_urlencoded::parse(query.as_bytes())
                    .filter(|(key, _)| key == name)
                    .map(|(_, value)| value.into_owned())
                    .collect()
            };
            let (codes, states) = (values("code"), values("state"));
            let ([code], [state]) = (codes.as_slice(), states.as_slice()) else {
                return Some(CallbackReply::Status(400));
            };
            // Comparing digests keeps the comparison independent of the matching prefix.
            let matches = sha2::Sha256::digest(state.as_bytes())
                == sha2::Sha256::digest(attempt.state.as_bytes());
            if !get || code.is_empty() || !matches {
                return Some(CallbackReply::Status(400));
            }
            if attempt.view.phase != "waiting-browser" || attempt.cancel.is_cancelled() {
                return Some(CallbackReply::Status(410));
            }
            let Some(sender) = attempt.callback.take() else {
                return Some(CallbackReply::Status(410));
            };
            let (reply, outcome) = oneshot::channel();
            let code = code.clone();
            if sender.send(Callback { code, reply }).is_err() {
                return Some(CallbackReply::Status(410));
            }
            outcome
        };
        Some(outcome.await.unwrap_or(CallbackReply::Empty))
    }

    /// Leave an attempt waiting for the browser on `origin`.
    #[cfg(test)]
    pub(crate) fn wait_for_browser(&self, origin: &str) {
        self.lock().attempt = Some(Attempt {
            view: AttemptView {
                id: "attempt".into(),
                phase: "waiting-browser",
                authorize_url: None,
                expires_at: None,
                error_code: None,
            },
            origin: origin.into(),
            state: "expected".into(),
            callback: Some(oneshot::channel().0),
            cancel: CancellationToken::new(),
            done: CancellationToken::new(),
        });
    }

    /// `account/cancelSignIn`: an attempt that is already committing settles first.
    pub async fn cancel_sign_in(&self, attempt_id: &str) -> Result<Value, String> {
        let done = {
            let inner = self.lock();
            inner
                .attempt
                .as_ref()
                .filter(|attempt| attempt.view.id == attempt_id)
                .map(|attempt| {
                    if attempt.view.phase != "committing" {
                        attempt.cancel.cancel();
                    }
                    attempt.done.clone()
                })
        };
        if let Some(done) = done {
            done.cancelled().await;
        }
        Ok(self.snapshot())
    }

    async fn cancel_active(&self) {
        let id = self.lock().attempt.as_ref().map(|a| a.view.id.clone());
        if let Some(id) = id {
            let _ = self.cancel_sign_in(&id).await;
        }
    }

    /// Remove the stored grant while `token`, when given, is still the stored one.
    async fn remove_grant(&self, token: Option<&str>) -> Result<Option<String>, String> {
        let mut stored = self.lock().stored.clone();
        if token.is_some_and(|token| token != stored.token) {
            return Ok(None);
        }
        let removed = std::mem::take(&mut stored.token);
        stored.issuer.clear();
        stored.profile = None;
        if !removed.is_empty() {
            write_store(&self.file, &stored).await?;
        }
        let signed_out = {
            let mut inner = self.lock();
            inner.stored = stored;
            inner.attempt = None;
            inner.initial_profile = None;
            inner.last_profile = None;
            std::mem::take(&mut inner.signed_out)
        };
        // Tasks record the sign-out as their cause before their requests end.
        if let Some(tasks) = self.tasks() {
            tasks.cancel();
        }
        signed_out.cancel();
        self.changed(true);
        Ok(Some(removed))
    }

    /// `account/signOut`: remove the grant now and revoke it in the background.
    pub async fn sign_out(&self, client: Value) -> Result<Value, String> {
        let headers = client_headers(&client_of(&client)?);
        self.cancel_active().await;
        if let Some(token) = self
            .remove_grant(None)
            .await?
            .filter(|token| !token.is_empty())
        {
            let service = self.clone();
            tokio::spawn(async move {
                for attempt in 0..=LOGOUT_RETRIES {
                    if attempt > 0 {
                        tokio::time::sleep(LOGOUT_RETRY_DELAY * 2_u32.pow(attempt - 1)).await;
                    }
                    let request = service.request(
                        reqwest::Method::POST,
                        "/auth-api/v0/users/logout",
                        None,
                        Some(&token),
                        &headers,
                    );
                    if request.await.is_ok() {
                        return;
                    }
                }
            });
        }
        Ok(self.snapshot())
    }

    /// The Platform rejected `token`: sign out and tell the clients.
    async fn expire(&self, token: &str) {
        if self.lock().stored.token != token {
            return;
        }
        self.cancel_active().await;
        if let Ok(Some(_)) = self.remove_grant(Some(token)).await
            && let Some(tasks) = self.tasks()
        {
            tasks.session_expired();
        }
    }

    fn token(&self) -> Option<String> {
        let token = self.lock().stored.token.clone();
        (!token.is_empty()).then_some(token)
    }

    /// Read one account field; `None` when the grant ended during the read.
    async fn detail(
        &self,
        path: &str,
        headers: &Headers,
        project: impl Fn(&Value) -> Option<Value>,
    ) -> Option<Value> {
        let token = self.token()?;
        let result = self
            .request(reqwest::Method::GET, path, None, Some(&token), headers)
            .await;
        if self.lock().stored.token != token {
            return None;
        }
        match result {
            Err(PlatformError::Unauthorized) => {
                self.expire(&token).await;
                None
            }
            Err(_) => Some(json!({ "status": "failed" })),
            Ok(value) => Some(project(&value).unwrap_or_else(|| json!({ "status": "failed" }))),
        }
    }

    /// `account/getProfile`.
    pub async fn get_profile(&self, client: Value) -> Result<Value, String> {
        let headers = client_headers(&client_of(&client)?);
        let token = self.token();
        let initial = self.lock().initial_profile.take();
        let result = match initial {
            Some(profile) => Some(ready_profile(&profile)),
            None => {
                self.detail("/auth-api/v0/users/current", &headers, |value| {
                    let profile = serde_json::to_value(project_profile(value).ok()?).ok()?;
                    Some(ready_profile(&profile))
                })
                .await
            }
        };
        let Some(result) = result else {
            return Ok(Value::Null);
        };
        let changed = {
            let mut inner = self.lock();
            if token.as_deref() != Some(inner.stored.token.as_str()) {
                return Ok(Value::Null);
            }
            if result["status"] != "ready" {
                return Ok(inner.last_profile.clone().unwrap_or(result));
            }
            inner.last_profile = Some(result.clone());
            let profile = Some(result["value"].clone());
            (inner.stored.profile != profile).then(|| StoredAccount { profile, ..inner.stored.clone() })
        };
        if let Some(stored) = changed
            && let Err(error) = self.persist(stored).await
        {
            tracing::warn!(error, "account profile was not saved");
        }
        Ok(result)
    }

    /// `account/getBalance`.
    pub async fn get_balance(&self, client: Value) -> Result<Value, String> {
        let headers = client_headers(&client_of(&client)?);
        Ok(self
            .detail("/api/v0/users/get_user_summary", &headers, |value| {
                let (normal, bonus) = project_balance(value).ok()?;
                Some(json!({ "status": "ready", "value": normal, "bonusWallets": bonus }))
            })
            .await
            .unwrap_or(Value::Null))
    }

    /// `account/getNotifications`: unconsumed notifications in server order.
    ///
    /// @returns `{nextPollAfterSeconds, notifications}`, or null when signed
    /// out or the grant changed during the read. Malformed entries are skipped.
    pub async fn get_notifications(&self, client: Value) -> Result<Value, String> {
        let headers = client_headers(&client_of(&client)?);
        let Some(token) = self.token() else {
            return Ok(Value::Null);
        };
        let result = self
            .request(
                reqwest::Method::GET,
                "/api/v0/users/notifications/list",
                None,
                Some(&token),
                &headers,
            )
            .await;
        if self.lock().stored.token != token {
            return Ok(Value::Null);
        }
        let value = match result {
            Err(PlatformError::Unauthorized) => {
                self.expire(&token).await;
                return Ok(Value::Null);
            }
            Err(error) => return Err(format!("notification read failed: {}", error.code())),
            Ok(value) => value,
        };
        project_notification_batch(&value).ok_or_else(|| "notification list malformed".to_owned())
    }

    /// `account/reportNotificationEvent`: report one interaction.
    ///
    /// @returns true once the Platform accepts it; false when signed out or the
    /// grant changed during the call.
    pub async fn report_notification_event(
        &self,
        id: String,
        event: String,
        client: Value,
    ) -> Result<Value, String> {
        if !matches!(event.as_str(), "displayed" | "cta_clicked" | "dismissed") {
            return Err(format!("unknown notification event {event}"));
        }
        let headers = client_headers(&client_of(&client)?);
        let Some(token) = self.token() else {
            return Ok(Value::Bool(false));
        };
        let result = self
            .request(
                reqwest::Method::POST,
                "/api/v0/users/notifications/events",
                Some(json!({ "notification_id": id, "type": event })),
                Some(&token),
                &headers,
            )
            .await;
        if self.lock().stored.token != token {
            return Ok(Value::Bool(false));
        }
        match result {
            Err(PlatformError::Unauthorized) => {
                self.expire(&token).await;
                Ok(Value::Bool(false))
            }
            Err(error) => Err(format!("notification event failed: {}", error.code())),
            Ok(value) if value.get("acked").is_some_and(Value::is_boolean) => Ok(Value::Bool(true)),
            Ok(_) => Err("notification event reply malformed".to_owned()),
        }
    }

    /// The signed-in profile picture, read from the URL the Platform returned
    /// with the profile; the browser never names the URL.
    ///
    /// @returns the image's content type and bytes, or `None` without a ready
    /// profile picture or when the read fails.
    pub async fn avatar(&self) -> Option<(String, Vec<u8>)> {
        let url = self
            .lock()
            .last_profile
            .as_ref()?
            .pointer("/value/avatarUrl")?
            .as_str()?
            .to_owned();
        let parsed = url::Url::parse(&url).ok()?;
        if !matches!(parsed.scheme(), "https" | "http")
            || parsed.scheme() == "http" && !loopback(parsed.host_str())
        {
            return None;
        }
        let mut response = self.client.get(parsed).send().await.ok()?;
        let kind = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)?
            .to_str()
            .ok()?
            .to_owned();
        // Like the markdown image proxy: raster images only, never SVG,
        // which could carry script on this origin.
        if !response.status().is_success() || !kind.starts_with("image/") || kind.contains("svg") {
            return None;
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > MAX_AVATAR_BYTES {
                return None;
            }
        }
        Some((kind, bytes))
    }

    /// `account/hasRunningAccountTasks`.
    pub fn has_running_account_tasks(&self) -> Value {
        json!(self.tasks().is_some_and(|tasks| tasks.running()))
    }

    /// The stored token, released only to the configured inference origin.
    fn request_token(&self, endpoint: &str) -> Option<(String, CancellationToken)> {
        let url = url::Url::parse(endpoint).ok()?;
        if url.origin().ascii_serialization() != *self.inference_origin
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let inner = self.lock();
        let StoredAccount { token, issuer, .. } = &inner.stored;
        // Development grants cannot authenticate production requests.
        let development = token.starts_with("dsh_mock_")
            || *self.inference_origin == DEFAULT_INFERENCE_ORIGIN
                && url::Url::parse(issuer).is_ok_and(|issuer| loopback(issuer.host_str()));
        (!token.is_empty() && !development).then(|| (token.clone(), inner.signed_out.clone()))
    }
}

impl AccountCredentialProvider for AccountBackend {
    fn resolve_request_credential<'a>(
        &'a self,
        endpoint: &'a str,
    ) -> BoxedResultFuture<Option<AccountRequestCredential>> {
        let credential = self.request_token(endpoint).map(|(token, revoked)| {
            let service = self.clone();
            let rejected = token.clone();
            AccountRequestCredential {
                headers: vec![(ACCOUNT_TOKEN_HEADER.to_owned(), token)],
                revoked,
                reject: Arc::new(move || {
                    let (service, token) = (service.clone(), rejected.clone());
                    Box::pin(async move { service.expire(&token).await })
                }),
            }
        });
        Box::pin(async move { Ok(credential) })
    }
}

/// The `account/getProfile` answer for a known profile.
fn ready_profile(profile: &Value) -> Value {
    json!({ "status": "ready", "value": profile })
}

async fn write_store(file: &Path, stored: &StoredAccount) -> Result<(), String> {
    let text = serde_json::to_string(stored).map_err(|error| error.to_string())?;
    dsh_util_atomic_write::write_file_atomic(
        file,
        text,
        dsh_util_atomic_write::WriteFileAtomicOptions {
            mode: 0o600,
            dir_mode: Some(0o700),
        },
    )
    .await
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_list_skips_unsupported_entries_and_bounds_the_delay() {
        let notice = json!({
            "id": "n1", "created_at": "2026-12-05T00:00:00Z", "display_until": null,
            "title": "Bonus", "body": "Body",
            "actions": [{"label": "Got it", "style": "secondary", "target": {"type": "dismiss"}}],
        });
        let future = json!({
            "id": "n2", "created_at": "2026-12-05T00:00:00Z", "display_until": null,
            "title": "Later", "body": "Body",
            "actions": [{"label": "Open", "style": "primary", "target": {"type": "future"}}],
        });
        let batch = project_notification_batch(&json!({
            "next_poll_after": 60, "notifications": [notice, future],
        }))
        .expect("valid list");
        assert_eq!(batch["nextPollAfterSeconds"], 60.0);
        assert_eq!(batch["notifications"].as_array().map(Vec::len), Some(1));
        assert_eq!(batch["notifications"][0]["createdAt"], "2026-12-05T00:00:00Z");
        for delay in [json!(0), json!(-1), json!(2_147_484)] {
            assert!(
                project_notification_batch(&json!({ "next_poll_after": delay, "notifications": [] }))
                    .is_none()
            );
        }
    }

    #[test]
    fn envelope_unwraps_business_data() {
        let ok = json!({"code": 0, "data": {"biz_code": 0, "biz_data": {"a": 1}}});
        assert_eq!(envelope_data(&ok, false), Ok(json!({"a": 1})));
        let denied = json!({"code": 40003});
        assert_eq!(
            envelope_data(&denied, true),
            Err(PlatformError::Unauthorized)
        );
        assert_eq!(envelope_data(&denied, false), Err(PlatformError::Protocol));
        let business = json!({"code": 0, "data": {"biz_code": 7}});
        assert_eq!(
            envelope_data(&business, false),
            Err(PlatformError::Protocol)
        );
    }

    #[test]
    fn callback_origin_is_loopback_http_with_a_port() {
        assert_eq!(
            login_origin("http://127.0.0.1:3092"),
            Ok("http://127.0.0.1:3092".into())
        );
        assert_eq!(
            login_origin("http://localhost:80/"),
            Ok("http://localhost:80".into())
        );
        for rejected in [
            "http://127.0.0.1",
            "https://127.0.0.1:3092",
            "http://example.com:3092",
            "http://127.0.0.1:3092/path",
            "http://user@127.0.0.1:3092",
        ] {
            assert!(login_origin(rejected).is_err(), "{rejected}");
        }
    }

    #[test]
    fn browser_pages_stay_on_the_platform_origin() {
        let origin = "https://platform.deepseek.com";
        let page = json!("https://platform.deepseek.com/dsh/authorize?id=1");
        assert!(browser_url(&page, origin, "/dsh/authorize").is_ok());
        for rejected in [
            json!("https://evil.example/dsh/authorize"),
            json!("https://platform.deepseek.com/other"),
            json!("https://platform.deepseek.com/dsh/authorize#x"),
            json!("https://u:p@platform.deepseek.com/dsh/authorize"),
            json!(1),
        ] {
            assert!(browser_url(&rejected, origin, "/dsh/authorize").is_err());
        }
    }

    #[tokio::test]
    async fn token_is_released_only_to_the_inference_origin() {
        let root = tempfile::tempdir().unwrap();
        let service = AccountBackend::open_for_test(root.path()).await;
        service.lock().stored = StoredAccount {
            token: "platform-token".into(),
            device_id: String::new(),
            issuer: "https://platform.deepseek.com".into(),
            profile: None,
        };
        assert!(
            service
                .request_token("https://api.deepseek.com/chat/completions")
                .is_some()
        );
        assert!(
            service
                .request_token("https://evil.example/chat/completions")
                .is_none()
        );
        assert!(
            service
                .request_token("https://u@api.deepseek.com/x")
                .is_none()
        );
        service.lock().stored.issuer = "http://127.0.0.1:3098".into();
        assert!(
            service
                .request_token("https://api.deepseek.com/x")
                .is_none()
        );
        service.lock().stored.issuer = "https://platform.deepseek.com".into();
        service.lock().stored.token = "dsh_mock_1".into();
        assert!(
            service
                .request_token("https://api.deepseek.com/x")
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_grant_from_another_platform_is_discarded() {
        let root = tempfile::tempdir().unwrap();
        let stored = StoredAccount {
            token: "t".into(),
            device_id: "d".into(),
            issuer: "http://127.0.0.1:1".into(),
            profile: Some(json!({ "name": "Sam" })),
        };
        write_store(&root.path().join("account-credentials.json"), &stored)
            .await
            .unwrap();
        let service = AccountBackend::open_for_test(root.path()).await;
        let kept = service.lock().stored.clone();
        assert_eq!((kept.token.as_str(), kept.device_id.as_str()), ("", "d"));
        assert_eq!(kept.profile, None);
    }

    #[tokio::test]
    async fn the_profile_survives_a_restart_when_the_platform_refuses_to_repeat_it() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        // The first read answers, every later one is refused.
        tokio::spawn(async move {
            let user = json!({"code": 0, "data": {"biz_code": 0, "biz_data": {
                "id": "u1", "email": "sam@example.com", "id_profile": {"name": "Sam", "picture": "https://example.com/sam.png"},
            }}})
            .to_string();
            let mut replies = vec![("200 OK", user)];
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = [0_u8; 4096];
                let _ = socket.read(&mut request).await;
                let (status, body) = replies.pop().unwrap_or(("403 Forbidden", String::new()));
                let reply = format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("account-credentials.json");
        let stored = StoredAccount { token: "t".into(), device_id: "d".into(), issuer: origin.clone(), profile: None };
        write_store(&file, &stored).await.unwrap();
        let client = json!({ "version": "1", "locale": "en", "timezoneOffsetSeconds": 0 });
        let open = || AccountBackend::open_with(root.path(), &origin, DEFAULT_INFERENCE_ORIGIN);

        let first = open().await.unwrap().get_profile(client.clone()).await.unwrap();
        assert_eq!(first["value"]["name"], "Sam");
        let restarted = open().await.unwrap();
        assert_eq!(restarted.get_profile(client).await.unwrap(), first);

        restarted.remove_grant(None).await.unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("Sam"));
    }

    impl AccountBackend {
        async fn open_for_test(root: &Path) -> Self {
            Self::open_with(root, DEFAULT_PLATFORM_ORIGIN, DEFAULT_INFERENCE_ORIGIN)
                .await
                .unwrap()
        }
    }
}

/// The `notifications/list` business payload projected like `readNotifications`:
/// `next_poll_after` must be a positive number of seconds that fits a 32-bit
/// millisecond timer, and unsupported entries are skipped.
fn project_notification_batch(value: &Value) -> Option<Value> {
    let next = value.get("next_poll_after")?.as_f64()?;
    if !(next > 0.0 && next <= 2_147_483_647.0 / 1_000.0) {
        return None;
    }
    let notifications = value
        .get("notifications")?
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let projected = project_notification(entry);
            if projected.is_none() {
                tracing::warn!(index, "skipping unsupported account notification");
            }
            projected
        })
        .collect::<Vec<_>>();
    Some(json!({ "nextPollAfterSeconds": next, "notifications": notifications }))
}

fn project_notification(entry: &Value) -> Option<Value> {
    let text = |key: &str| entry.get(key)?.as_str().map(str::to_owned);
    let instant = |value: &str| chrono::DateTime::parse_from_rfc3339(value).is_ok();
    let id = text("id")?;
    let created_at = text("created_at").filter(|value| instant(value))?;
    let display_until = match entry.get("display_until")? {
        Value::Null => Value::Null,
        Value::String(value) if instant(value) => Value::String(value.clone()),
        _ => return None,
    };
    let actions = entry
        .get("actions")?
        .as_array()?
        .iter()
        .map(|action| {
            let label = action.get("label")?.as_str()?;
            let style = action.get("style")?.as_str()?;
            if !matches!(style, "primary" | "secondary") {
                return None;
            }
            let target = action.get("target")?;
            let target = match target.get("type")?.as_str()? {
                "app_route" if target.get("name")?.as_str()? == "account" => {
                    json!({ "type": "app_route", "name": "account" })
                }
                "dismiss" => json!({ "type": "dismiss" }),
                _ => return None,
            };
            Some(json!({ "label": label, "style": style, "target": target }))
        })
        .collect::<Option<Vec<_>>>()?;
    let mut projected = json!({
        "id": id,
        "createdAt": created_at,
        "displayUntil": display_until,
        "title": text("title")?,
        "body": text("body")?,
        "actions": actions,
    });
    if let Some(data) = entry.get("data") {
        projected["data"] = data.clone();
    }
    Some(projected)
}
