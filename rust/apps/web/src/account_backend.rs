//! DeepSeek Platform account service plane for the native Host composition.
//!
//! This module owns the account state machine, PKCE sign-in exchange, durable
//! token persistence, bounded revocation retries, and independently projected
//! profile/balance reads. It intentionally stores only the grant/device records
//! needed by the service and never returns token material through Remote.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

const DEFAULT_ORIGIN: &str = "https://platform.deepseek.com";
const AUTHORIZE_TIMEOUT: Duration = Duration::from_secs(300);
const CALLBACK_BODY: &str = "<!doctype html><meta charset=\"utf-8\"><title>DeepSeek Harness sign-in</title><p>Sign-in complete. You can close this window.</p><script>window.close()</script>";
const MAX_PLATFORM_BODY: usize = 128 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StoredAccount {
    token: String,
    device_id: String,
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

#[derive(Clone, Debug)]
struct ActiveAttempt {
    view: AttemptView,
    state: String,
    verifier: String,
    cancel: watch::Sender<bool>,
}

#[derive(Debug)]
struct AccountInner {
    stored: StoredAccount,
    attempt: Option<Arc<Mutex<ActiveAttempt>>>,
}

#[derive(Clone)]
pub struct AccountBackend {
    file: Arc<PathBuf>,
    origin: Arc<String>,
    inner: Arc<Mutex<AccountInner>>,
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

pub(crate) fn merge_json_public(base: &mut Value, patch: Value) {
    merge_json(base, patch)
}

fn merge_json(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base), Value::Object(patch)) => {
            for (key, value) in patch {
                merge_json(base.entry(key).or_insert(Value::Null), value);
            }
        }
        (base, patch) => *base = patch,
    }
}

fn envelope_data(value: Value) -> Result<Value, String> {
    let code = value
        .get("biz_status")
        .or_else(|| value.get("code"))
        .and_then(Value::as_i64)
        .unwrap_or(-1);
    if code == 0 {
        return Ok(value.get("data").cloned().unwrap_or(Value::Null));
    }
    if code == 40003 {
        return Err("unauthorized".into());
    }
    Err(value
        .get("biz_msg")
        .or_else(|| value.get("msg"))
        .and_then(Value::as_str)
        .unwrap_or("platform request rejected")
        .to_owned())
}

fn decimal_string(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|value| {
            !value.is_empty()
                && value
                    .chars()
                    .all(|ch| ch.is_ascii_digit() || matches!(ch, '+' | '-' | '.' | 'e' | 'E'))
        })
        .map(str::to_owned)
}

impl AccountBackend {
    pub async fn open(state_root: &Path) -> Result<Self, String> {
        let file = state_root.join("account-credentials.json");
        let stored = match tokio::fs::read_to_string(&file).await {
            Ok(text) => serde_json::from_str::<StoredAccount>(&text)
                .map_err(|error| format!("invalid account credential store: {error}"))?,
            Err(error) if error.kind() == ErrorKind::NotFound => StoredAccount::default(),
            Err(error) => return Err(format!("account credential store read failed: {error}")),
        };
        let origin = std::env::var("DSH_ACCOUNT_PLATFORM_ORIGIN")
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_ORIGIN.to_owned());
        let parsed = url::Url::parse(&origin).map_err(|_| "invalid account platform origin")?;
        let loopback = matches!(
            parsed.host_str(),
            Some("localhost" | "127.0.0.1" | "::1" | "[::1]")
        );
        if parsed.scheme() != "https" && !(loopback && parsed.scheme() == "http") {
            return Err("account platform origin must use HTTPS".into());
        }
        Ok(Self {
            file: Arc::new(file),
            origin: Arc::new(origin),
            inner: Arc::new(Mutex::new(AccountInner {
                stored,
                attempt: None,
            })),
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(30))
                .build()
                .map_err(|error| error.to_string())?,
        })
    }

    fn platform_url(&self, path: &str) -> String {
        format!("{}{}", self.origin.trim_end_matches('/'), path)
    }

    async fn platform_post(
        &self,
        path: &str,
        body: Value,
        token: Option<&str>,
    ) -> Result<Value, String> {
        let mut request = self
            .client
            .post(self.platform_url(path))
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .json(&body);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        let response = request.send().await.map_err(|_| "network")?;
        if response.status().as_u16() == 401 {
            return Err("unauthorized".into());
        }
        if !response.status().is_success() {
            return Err("network".into());
        }
        if response.content_length().unwrap_or(0) > MAX_PLATFORM_BODY as u64 {
            return Err("protocol".into());
        }
        let bytes = response.bytes().await.map_err(|_| "network")?;
        if bytes.len() > MAX_PLATFORM_BODY {
            return Err("protocol".into());
        }
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| "protocol")?;
        envelope_data(value)
    }

    async fn platform_get(&self, path: &str, token: &str) -> Result<Value, String> {
        let response = self
            .client
            .get(self.platform_url(path))
            .header("accept", "application/json")
            .bearer_auth(token)
            .send()
            .await
            .map_err(|_| "network")?;
        if response.status().as_u16() == 401 {
            return Err("unauthorized".into());
        }
        if !response.status().is_success() {
            return Err("network".into());
        }
        let bytes = response.bytes().await.map_err(|_| "network")?;
        if bytes.len() > MAX_PLATFORM_BODY {
            return Err("protocol".into());
        }
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| "protocol")?;
        envelope_data(value)
    }

    fn links(&self) -> Value {
        let base = self.origin.trim_end_matches('/');
        json!({
            "usageUrl": format!("{base}/usage"),
            "topUpUrl": format!("{base}/top_up"),
        })
    }

    fn snapshot(&self) -> Value {
        let inner = self.inner.lock().expect("account state poisoned");
        let attempt = inner.attempt.as_ref().map(|attempt| {
            serde_json::to_value(
                attempt
                    .lock()
                    .expect("account attempt poisoned")
                    .view
                    .clone(),
            )
            .unwrap_or(Value::Null)
        });
        json!({
            "status": if inner.stored.token.is_empty() { "signed-out" } else { "credential-stored" },
            "links": self.links(),
            "attempt": attempt.unwrap_or(Value::Null),
        })
    }

    pub async fn get_state(&self) -> Result<Value, String> {
        Ok(self.snapshot())
    }

    async fn persist(&self, stored: StoredAccount) -> Result<(), String> {
        if let Some(parent) = self.file.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|error| error.to_string())?;
        }
        let text = serde_json::to_string(&stored).map_err(|error| error.to_string())?;
        let temporary = self.file.with_extension("json.tmp");
        tokio::fs::write(&temporary, text)
            .await
            .map_err(|error| error.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = tokio::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600))
                .await;
        }
        tokio::fs::rename(&temporary, &*self.file)
            .await
            .map_err(|error| error.to_string())?;
        self.inner.lock().expect("account state poisoned").stored = stored;
        Ok(())
    }

    fn update_attempt(&self, id: &str, update: impl FnOnce(&mut AttemptView)) {
        let inner = self.inner.lock().expect("account state poisoned");
        if let Some(active) = &inner.attempt {
            let mut active = active.lock().expect("account attempt poisoned");
            if active.view.id == id {
                update(&mut active.view);
            }
        }
    }

    fn clear_attempt(&self, id: &str) {
        let mut inner = self.inner.lock().expect("account state poisoned");
        let matches = inner
            .attempt
            .as_ref()
            .is_some_and(|attempt| attempt.lock().expect("account attempt poisoned").view.id == id);
        if matches {
            inner.attempt = None;
        }
    }

    pub async fn start_sign_in(&self, _args: Value) -> Result<Value, String> {
        if let Some(existing) = self
            .inner
            .lock()
            .expect("account state poisoned")
            .attempt
            .clone()
        {
            let view = existing
                .lock()
                .expect("account attempt poisoned")
                .view
                .clone();
            if matches!(
                view.phase,
                "initializing" | "waiting-browser" | "exchanging" | "committing"
            ) {
                return Ok(self.snapshot());
            }
        }

        let id = format!("signin-{}", random_urlsafe(12));
        let state = random_urlsafe(24);
        let verifier = random_urlsafe(48);
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(sha2::Sha256::digest(verifier.as_bytes()));
        let (cancel, _) = watch::channel(false);
        let attempt = Arc::new(Mutex::new(ActiveAttempt {
            view: AttemptView {
                id: id.clone(),
                phase: "initializing",
                authorize_url: None,
                expires_at: None,
                error_code: None,
            },
            state: state.clone(),
            verifier: verifier.clone(),
            cancel: cancel.clone(),
        }));
        self.inner.lock().expect("account state poisoned").attempt = Some(attempt.clone());

        let service = self.clone();
        tokio::spawn(async move {
            service.run_sign_in(id, state, verifier, cancel).await;
        });
        Ok(self.snapshot())
    }

    async fn run_sign_in(
        self,
        id: String,
        state: String,
        verifier: String,
        cancel: watch::Sender<bool>,
    ) {
        let fail = |service: &Self, code: &'static str| {
            service.update_attempt(&id, |view| {
                view.phase = "failed";
                view.error_code = Some(code);
            });
        };
        let listener = match TcpListener::bind(("127.0.0.1", 0)).await {
            Ok(listener) => listener,
            Err(_) => return fail(&self, "network"),
        };
        let port = match listener.local_addr() {
            Ok(address) => address.port(),
            Err(_) => return fail(&self, "network"),
        };
        let redirect_uri = format!("http://127.0.0.1:{port}/oauth/callback");
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(sha2::Sha256::digest(verifier.as_bytes()));
        let init = self
            .platform_post(
                "/auth-api/v0/dsh/auth_init",
                json!({
                    "redirect_uri": redirect_uri,
                    "state": state,
                    "code_challenge": challenge,
                    "code_challenge_method": "S256",
                }),
                None,
            )
            .await;
        let init = match init {
            Ok(value) => value,
            Err(code) if code == "network" || code == "protocol" => {
                return fail(
                    &self,
                    if code == "network" {
                        "network"
                    } else {
                        "protocol"
                    },
                );
            }
            Err(_) => return fail(&self, "protocol"),
        };
        let authorize = init
            .get("authorize_url")
            .or_else(|| init.get("authorizeUrl"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let Some(authorize) = authorize else {
            return fail(&self, "protocol");
        };
        self.update_attempt(&id, |view| {
            view.phase = "waiting-browser";
            view.authorize_url = Some(authorize);
            view.expires_at = Some(millis() + AUTHORIZE_TIMEOUT.as_millis() as u64);
        });

        let mut cancelled = cancel.subscribe();
        let callback = async {
            loop {
                let (mut socket, _) = listener.accept().await.ok()?;
                let mut bytes = Vec::with_capacity(4096);
                let mut buffer = [0_u8; 1024];
                while bytes.len() < 64 * 1024 {
                    let read = socket.read(&mut buffer).await.ok()?;
                    if read == 0 {
                        break;
                    }
                    bytes.extend_from_slice(&buffer[..read]);
                    if bytes.windows(4).any(|tail| tail == b"\r\n\r\n") {
                        break;
                    }
                }
                let request = String::from_utf8_lossy(&bytes);
                let target = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/");
                let response = "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\nconnection: close\r\n\r\n";
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.write_all(CALLBACK_BODY.as_bytes()).await;
                let _ = socket.shutdown().await;
                if target.starts_with("/oauth/callback") {
                    return Some(target.to_owned());
                }
            }
        };
        let target = tokio::select! {
            result = tokio::time::timeout(AUTHORIZE_TIMEOUT, callback) => {
                match result {
                    Ok(Some(target)) => Some(target),
                    _ => {
                        self.update_attempt(&id, |view| {
                            view.phase = "expired";
                            view.error_code = Some("no-response");
                        });
                        None
                    }
                }
            }
            changed = cancelled.changed() => {
                if changed.is_ok() && *cancelled.borrow() {
                    self.update_attempt(&id, |view| view.phase = "cancelled");
                    None
                } else { None }
            }
        };
        let Some(target) = target else {
            self.clear_attempt_if_terminal(&id);
            return;
        };
        self.update_attempt(&id, |view| view.phase = "exchanging");
        let parsed = url::Url::parse(&format!("http://127.0.0.1{target}")).ok();
        let params = parsed
            .map(|url| {
                url.query_pairs()
                    .map(|(key, value)| (key.into_owned(), value.into_owned()))
                    .collect::<std::collections::HashMap<_, _>>()
            })
            .unwrap_or_default();
        if params.get("state") != Some(&state) {
            return fail(&self, "protocol");
        }
        let Some(code) = params.get("code").cloned() else {
            return fail(&self, "protocol");
        };
        let exchanged = self
            .platform_post(
                "/auth-api/v0/dsh/auth_exchange",
                json!({
                    "code": code,
                    "state": state,
                    "code_verifier": verifier,
                    "redirect_uri": redirect_uri,
                }),
                None,
            )
            .await;
        let exchanged = match exchanged {
            Ok(value) => value,
            Err(error) if error == "network" => return fail(&self, "network"),
            Err(_) => return fail(&self, "protocol"),
        };
        let token = exchanged
            .get("access_token")
            .or_else(|| exchanged.get("token"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if token.is_empty() {
            return fail(&self, "protocol");
        }
        self.update_attempt(&id, |view| view.phase = "committing");
        let device_id = self
            .inner
            .lock()
            .expect("account state poisoned")
            .stored
            .device_id
            .clone();
        let device_id = if device_id.is_empty() {
            format!("dsh-{}", random_urlsafe(18))
        } else {
            device_id
        };
        if self
            .persist(StoredAccount { token, device_id })
            .await
            .is_err()
        {
            return fail(&self, "storage");
        }
        self.update_attempt(&id, |view| view.phase = "succeeded");
        self.clear_attempt(&id);
    }

    fn clear_attempt_if_terminal(&self, id: &str) {
        let terminal = self
            .inner
            .lock()
            .expect("account state poisoned")
            .attempt
            .as_ref()
            .and_then(|attempt| {
                let view = attempt
                    .lock()
                    .expect("account attempt poisoned")
                    .view
                    .clone();
                (view.id == id).then_some(view.phase)
            })
            .is_some_and(|phase| {
                !matches!(
                    phase,
                    "initializing" | "waiting-browser" | "exchanging" | "committing"
                )
            });
        if terminal {
            self.clear_attempt(id);
        }
    }

    pub async fn cancel_sign_in(&self, args: Value) -> Result<Value, String> {
        let attempt_id = args
            .get("attemptId")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let active = self
            .inner
            .lock()
            .expect("account state poisoned")
            .attempt
            .clone();
        if let Some(active) = active {
            let mut active = active.lock().expect("account attempt poisoned");
            if active.view.id == attempt_id
                && !matches!(active.view.phase, "committing" | "succeeded")
            {
                active.view.phase = "cancelled";
                let _ = active.cancel.send(true);
            }
        }
        Ok(self.snapshot())
    }

    pub async fn sign_out(&self, _args: Value) -> Result<Value, String> {
        let removed = {
            let mut inner = self.inner.lock().expect("account state poisoned");
            std::mem::take(&mut inner.stored)
        };
        if let Err(error) = tokio::fs::remove_file(&*self.file).await {
            if error.kind() != ErrorKind::NotFound {
                return Err(format!("account credential removal failed: {error}"));
            }
        }
        if !removed.token.is_empty() {
            let service = self.clone();
            tokio::spawn(async move {
                let mut delay = Duration::from_millis(500);
                for _ in 0..5 {
                    if service
                        .platform_post(
                            "/auth-api/v0/dsh/auth_logout",
                            json!({}),
                            Some(&removed.token),
                        )
                        .await
                        .is_ok()
                    {
                        return;
                    }
                    tokio::time::sleep(delay).await;
                    delay = (delay * 2).min(Duration::from_secs(8));
                }
            });
        }
        Ok(self.snapshot())
    }

    fn token(&self) -> Option<String> {
        let token = self
            .inner
            .lock()
            .expect("account state poisoned")
            .stored
            .token
            .clone();
        (!token.is_empty()).then_some(token)
    }

    pub async fn get_profile(&self, _args: Value) -> Result<Value, String> {
        let Some(token) = self.token() else {
            return Ok(Value::Null);
        };
        let data = match self
            .platform_get("/auth-api/v0/users/current", &token)
            .await
        {
            Ok(data) => data,
            Err(error) if error == "unauthorized" => return Err("account unauthorized".into()),
            Err(_) => return Ok(json!({"status":"failed"})),
        };
        let identity = data.get("id_profile").cloned().unwrap_or(Value::Null);
        let contact = data
            .get("mobile")
            .or_else(|| data.get("mobile_number"))
            .or_else(|| data.get("email"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        Ok(json!({
            "status": "ready",
            "value": {
                "id": data.get("id").and_then(Value::as_str),
                "avatarUrl": identity.get("picture").and_then(Value::as_str),
                "name": identity.get("name").and_then(Value::as_str),
                "contact": contact,
            }
        }))
    }

    pub async fn get_balance(&self, _args: Value) -> Result<Value, String> {
        let Some(token) = self.token() else {
            return Ok(Value::Null);
        };
        let data = match self
            .platform_get("/api/v0/users/get_user_summary", &token)
            .await
        {
            Ok(data) => data,
            Err(error) if error == "unauthorized" => return Err("account unauthorized".into()),
            Err(_) => return Ok(json!({"status":"failed"})),
        };
        let wallets = |key: &str| {
            data.get(key)
                .and_then(Value::as_array)
                .map(|rows| {
                    rows.iter()
                        .filter_map(|row| {
                            let currency = row.get("currency").and_then(Value::as_str)?;
                            (currency == "CNY" || currency == "USD").then(|| json!({
                                "currency": currency,
                                "balance": decimal_string(row.get("balance").unwrap_or(&Value::Null)).unwrap_or_else(|| "0".into()),
                            }))
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        };
        Ok(json!({
            "status": "ready",
            "value": wallets("normal_wallets"),
            "bonusWallets": wallets("bonus_wallets"),
        }))
    }

    pub async fn has_running_account_tasks(&self) -> Result<Value, String> {
        Ok(json!({"running": false, "tasks": []}))
    }

    pub async fn update_setting_namespace(
        document: &mut Value,
        ns: &str,
        patch: Value,
    ) -> Result<(), String> {
        let namespaces = document
            .as_object_mut()
            .ok_or_else(|| "invalid settings document".to_owned())?;
        let row = namespaces
            .entry(ns.to_owned())
            .or_insert_with(|| json!({"value": {}, "revision": 0}));
        let value = row.get_mut("value").ok_or("invalid settings namespace")?;
        merge_json(value, patch);
        let revision = row.get("revision").and_then(Value::as_u64).unwrap_or(0) + 1;
        row["revision"] = json!(revision);
        Ok(())
    }
}
