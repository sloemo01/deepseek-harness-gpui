//! Host-owned grants (index.js:104–107,154–155; account-vault.js:150–224).
//! Only the public projections below cross RPC. Neither failures nor access
//! handles include a diagnostic rendering of provider responses.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use dsh_credentials_credentials::units::u007a::{
    CredentialKey, CredentialProvider, CredentialRecord, CredentialStoreError, credential_key,
};
use dsh_llm_llm_pi_ai::units::{
    u084a::auth::record_key_for,
    u084b::{
        CodexRefreshError, PiAuthEvent, PiAuthPrompt, PiLoginInteraction, codex_handle,
        pending_codex_login, refresh_codex,
    },
};
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use crate::failure::{Kind, restriction};
use std::{collections::HashSet, sync::Arc};
use tokio::sync::{Mutex, oneshot, watch};
use tokio_util::sync::CancellationToken;

const PROVIDER: &str = "openai-codex";
const SKEW: u64 = 60_000;

/// The opaque slot id and upstream workspace id are not interchangeable.
pub struct Access {
    pub id: String,
    pub account_id: String,
    pub token: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.key())]
pub enum AccountError {
    Unavailable,
    Malformed,
    SignedOut,
    Expired,
    Network,
    Invalid,
    Mismatch,
    Changed,
    Claim,
    Callback,
    Exchange,
    DeviceLimit,
    PurchaseLimit,
}
use AccountError::*;
impl AccountError {
    pub fn key(&self) -> &'static str {
        match self {
            Unavailable => "accountCredentialUnavailable",
            Malformed => "accountCredentialMalformed",
            SignedOut => "needSignIn",
            Expired => "accountRenewSignIn",
            Network => "accountStatusTransport",
            Invalid => "failed",
            Mismatch => "failed_account_mismatch",
            Changed => "accountUnverified",
            Claim => "failed_account_claim",
            Callback => "failed_callback",
            Exchange => "failed_token_exchange",
            DeviceLimit => "deviceLimit",
            PurchaseLimit => "purchaseLimit",
        }
    }
}
impl From<CredentialStoreError> for AccountError {
    fn from(_: CredentialStoreError) -> Self {
        Unavailable
    }
}

type Result<T> = std::result::Result<T, AccountError>;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Credential {
    #[serde(rename = "type")]
    kind: String,
    access: String,
    refresh: String,
    expires: u64,
    #[serde(default)]
    account_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    email: Option<String>,
}

// account-vault.js:9–65. Claim decoding is for display and comparison only.
impl Credential {
    fn parse(value: Value) -> Result<Self> {
        let mut c: Self = serde_json::from_value(value).map_err(|_| Malformed)?;
        c.validate()?;
        Ok(c)
    }
    fn claims(&self) -> Option<Value> {
        let bytes = URL_SAFE_NO_PAD
            .decode(self.access.split('.').nth(1)?)
            .ok()?;
        serde_json::from_slice(&bytes).ok()
    }
    /// The account its token names, else the one saved with it. One old record
    /// must not lock the user out of the others.
    fn adopt(&mut self) {
        let claims = self.claims().unwrap_or_default();
        if let Some(id) = claims[AUTH]["chatgpt_account_id"].as_str().filter(|id| !id.is_empty()) {
            self.account_id = id.into();
        }
    }
    fn validate(&mut self) -> Result<()> {
        if self.kind != "oauth"
            || self.access.is_empty()
            || self.refresh.is_empty()
            || self.account_id.is_empty()
        {
            return Err(Malformed);
        }
        let claims = self.claims().unwrap_or_default();
        if claims[AUTH]["chatgpt_account_id"]
            .as_str()
            .is_some_and(|id| id != self.account_id)
        {
            return Err(Mismatch);
        }
        self.email = claims["https://api.openai.com/profile"]["email"]
            .as_str()
            .or_else(|| claims["email"].as_str())
            .and_then(email)
            .or_else(|| self.email.as_deref().and_then(email));
        Ok(())
    }
    fn same_user(&self, next: &Self) -> bool {
        if self.account_id != next.account_id {
            return false;
        }
        let (Some(a), Some(b)) = (self.claims(), next.claims()) else {
            return false;
        };
        match (user(&a), user(&b)) {
            (Some(x), Some(y)) => x == y,
            _ => a["sub"]
                .as_str()
                .is_some_and(|x| !x.is_empty() && Some(x) == b["sub"].as_str()),
        }
    }
    fn fresh(&self) -> bool {
        self.expires.saturating_sub(SKEW) > chrono::Utc::now().timestamp_millis() as u64
    }
}
const AUTH: &str = "https://api.openai.com/auth";
fn user(v: &Value) -> Option<&str> {
    v[AUTH]["chatgpt_user_id"]
        .as_str()
        .filter(|u| !u.is_empty())
}
fn email(s: &str) -> Option<String> {
    let s = s.trim();
    let (local, domain) = s.split_once('@')?;
    let (host, tld) = domain.rsplit_once('.')?;
    (s.encode_utf16().count() <= 254
        && !s.chars().any(|c| c.is_whitespace() || c.is_control())
        && !domain.contains('@')
        && !local.is_empty()
        && !host.is_empty()
        && !tld.is_empty())
    .then(|| s.to_owned())
}
fn label(s: &str) -> Result<String> {
    let normalized = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() || normalized.encode_utf16().count() > 48 {
        return Err(Invalid);
    }
    Ok(normalized)
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct Slot {
    id: String,
    label: String,
    credential: Credential,
}
impl Slot {
    fn access(&self) -> Access {
        Access {
            id: self.id.clone(),
            account_id: self.credential.account_id.clone(),
            token: self.credential.access.clone(),
        }
    }
}
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Vault {
    version: u8,
    active_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    legacy_account_id: Option<String>,
    accounts: Vec<Slot>,
}
impl Vault {
    fn empty() -> Self {
        Self {
            version: 1,
            active_id: String::new(),
            legacy_account_id: None,
            accounts: vec![],
        }
    }
    fn parse(payload: Value) -> Result<Self> {
        let mut v: Self = serde_json::from_value(payload).map_err(|_| Malformed)?;
        let mut ids = HashSet::new();
        for slot in &mut v.accounts {
            if slot.id.is_empty() || !ids.insert(slot.id.clone()) {
                return Err(Malformed);
            }
            slot.label = label(&slot.label).map_err(|_| Malformed)?;
            slot.credential.adopt();
            slot.credential.validate()?;
        }
        if v.version != 1
            || !ids.contains(&v.active_id)
            || v.legacy_account_id
                .as_ref()
                .is_some_and(|id| !ids.contains(id))
        {
            return Err(Malformed);
        }
        Ok(v)
    }
    fn active(&self) -> Option<&Slot> {
        self.accounts.iter().find(|s| s.id == self.active_id)
    }
    fn slot(&self, id: Option<&str>) -> Option<&Slot> {
        match id {
            Some(id) => self.accounts.iter().find(|s| s.id == id),
            None => self.active(),
        }
    }
    fn legacy(&self) -> Option<&Credential> {
        self.accounts
            .iter()
            .find(|s| Some(&s.id) == self.legacy_account_id.as_ref())
            .map(|s| &s.credential)
    }
    fn status(&self) -> Value {
        // credential-store.js:159–170; account-vault.js:226–238
        let accounts: Vec<_> = self
            .accounts
            .iter()
            .map(|s| {
                let mut view = json!({
                    "id": s.id, "label": s.label, "active": s.id == self.active_id,
                    "expiresAt": s.credential.expires
                });
                if let Some(email) = &s.credential.email {
                    view["email"] = json!(email);
                }
                view
            })
            .collect();
        let mut status = json!({
            "provider": PROVIDER, "authenticated": self.active().is_some(), "accounts": accounts
        });
        if let Some(s) = self.active() {
            status["type"] = json!("oauth");
            status["expiresAt"] = json!(s.credential.expires.saturating_sub(SKEW))
        }
        status
    }
    fn add(&mut self, label: String, credential: Credential, legacy: bool) {
        let id = codex_handle();
        self.active_id = id.clone();
        if legacy {
            self.legacy_account_id = Some(id.clone())
        }
        self.accounts.push(Slot {
            id,
            label,
            credential,
        });
    }
    fn save_login(&mut self, target: &Target, mut credential: Credential) -> Result<()> {
        match target {
            Target::Add(name) => self.add(name.clone(), credential, false),
            Target::Default if self.accounts.is_empty() => {
                self.add("Account 1".into(), credential, true)
            }
            _ => {
                let id = match target {
                    Target::Renew(id) => id,
                    _ => &self.active_id,
                };
                let slot = self
                    .accounts
                    .iter_mut()
                    .find(|s| s.id == *id)
                    .ok_or(Changed)?;
                if !slot.credential.same_user(&credential) {
                    return Err(Mismatch);
                }
                if credential.email.is_none() {
                    credential.email.clone_from(&slot.credential.email)
                }
                slot.credential = credential;
            }
        }
        Ok(())
    }
    // account-vault.js:324–336,377–392
    fn select_or_remove(&mut self, id: &str, remove: bool) -> Result<()> {
        let position = self
            .accounts
            .iter()
            .position(|s| s.id == id)
            .ok_or(Invalid)?;
        if !remove {
            self.active_id = id.into();
            return Ok(());
        }
        if self.accounts.len() == 1 {
            return Err(Invalid);
        }
        self.accounts.remove(position);
        if self.active_id == id {
            self.active_id = self.accounts[0].id.clone()
        }
        if self.legacy_account_id.as_deref() == Some(id) {
            self.legacy_account_id = None
        }
        Ok(())
    }
}

enum Target {
    Default,
    Add(String),
    Renew(String),
}
fn vault_key() -> Result<CredentialKey> {
    credential_key("codex-subscription", "accounts").map_err(|_| Unavailable)
}
fn legacy_key() -> Result<CredentialKey> {
    record_key_for(PROVIDER).map_err(|_| Unavailable)
}

// All writers take the coordinator mutex. Also compare the host grant under
// its own lock, so a second writer cannot silently replace a newer rotation.
struct Snapshot {
    raw: Option<CredentialRecord>,
    vault: Vault,
}
struct Store {
    provider: Arc<dyn CredentialProvider>,
}
impl Store {
    async fn replace(
        &self,
        key: CredentialKey,
        expected: Option<CredentialRecord>,
        payload: Value,
    ) -> Result<CredentialRecord> {
        let next = CredentialRecord::Grant { payload };
        let mut mutate =
            |current: Option<CredentialRecord>| -> BoxFuture<'_, Option<CredentialRecord>> {
                let replacement = (current == expected).then(|| next.clone());
                Box::pin(async move { replacement })
            };
        let stored = self.provider.modify_record(&key, &mut mutate).await?;
        if stored.as_ref() != Some(&next) {
            return Err(Changed);
        }
        Ok(next)
    }
    async fn load(&self) -> Result<Snapshot> {
        let key = vault_key()?;
        let raw = self.provider.read_record(&key).await?;
        match &raw {
            Some(CredentialRecord::Grant { payload }) => Ok(Snapshot {
                vault: Vault::parse(payload.clone())?,
                raw,
            }),
            Some(_) => Err(Malformed),
            None => {
                let mut vault = Vault::empty();
                let Some(record) = self.provider.read_record(&legacy_key()?).await? else {
                    return Ok(Snapshot { vault, raw: None });
                };
                let CredentialRecord::Grant { payload } = record else {
                    return Err(Malformed);
                };
                vault.add("Account 1".into(), Credential::parse(payload)?, true);
                let created = self
                    .replace(
                        key,
                        None,
                        serde_json::to_value(&vault).map_err(|_| Malformed)?,
                    )
                    .await?;
                Ok(Snapshot {
                    vault,
                    raw: Some(created),
                })
            }
        }
    }
    async fn update(&self, change: impl FnOnce(&mut Vault) -> Result<()>) -> Result<Vault> {
        let Snapshot { raw, mut vault } = self.load().await?;
        let old = vault.legacy().cloned();
        change(&mut vault)?;
        self.replace(
            vault_key()?,
            raw,
            serde_json::to_value(&vault).map_err(|_| Malformed)?,
        )
        .await?;
        // Only the originally imported slot mirrors to pi-ai, never a switched
        // account. A mirror failure cannot roll back a committed grant.
        if old.as_ref() != vault.legacy() {
            let key = legacy_key()?;
            if let Ok(expected) = self.provider.read_record(&key).await {
                // A host login may have replaced the legacy grant independently.
                // Compare normalized claims (pi-ai omits derived email).
                let matches = match (&expected, &old) {
                    (None, None) => true,
                    (Some(CredentialRecord::Grant { payload }), Some(c)) => {
                        Credential::parse(payload.clone()).as_ref().ok() == Some(c)
                    }
                    _ => false,
                };
                if matches {
                    if let Some(c) = vault.legacy() {
                        let _ = self.replace(key, expected, json!(c)).await;
                    } else {
                        let _ = self.provider.delete_record(&key).await;
                    }
                }
            }
        }
        Ok(vault)
    }
}

// login-coordinator.js:93–184,249–296. A replaced attempt can only publish
// to its own watch channel, and cannot commit into a newer attempt's slot.
struct View {
    value: Value,
    answer: Option<oneshot::Sender<String>>,
}
struct Attempt {
    id: String,
    method: String,
    cancel: CancellationToken,
    view: watch::Sender<View>,
}
impl Attempt {
    fn new(method: &str) -> Self {
        let id = codex_handle();
        let value = json!({"id":id,"provider":PROVIDER,"method":method,"phase":"starting","authenticated":false});
        Self {
            id,
            method: method.into(),
            cancel: CancellationToken::new(),
            view: watch::channel(View {
                value,
                answer: None,
            })
            .0,
        }
    }
    fn read(&self) -> Value {
        self.view.borrow().value.clone()
    }
    fn finish(&self, phase: &str, result: Option<Result<Vault>>) {
        let mut value = json!({
            "id": self.id, "provider": PROVIDER, "method": self.method,
            "phase": phase, "authenticated": phase == "authenticated"
        });
        match result {
            Some(Ok(v)) => value["expiresAt"] = v.status()["expiresAt"].clone(),
            Some(Err(error)) => {
                value["error"] = json!(error.key());
                let kind = match error {
                    Mismatch => Some("account-mismatch"),
                    Network => Some("network"),
                    Claim => Some("account-claim"),
                    Callback => Some("callback"),
                    Exchange => Some("token-exchange"),
                    _ => None,
                };
                if let Some(kind) = kind {
                    value["failure"] = json!(kind);
                }
            }
            None => (),
        }
        self.view.send_replace(View {
            value,
            answer: None,
        });
    }
    fn stop(&self) {
        if !matches!(
            self.read()["phase"].as_str(),
            Some("authenticated" | "failed" | "cancelled")
        ) {
            self.cancel.cancel();
            self.finish("cancelled", None);
        }
    }
    fn submit(&self, value: &str) -> Result<()> {
        if value.trim().is_empty() {
            return Err(Invalid);
        }
        let mut result = Err(Invalid);
        self.view.send_modify(|view| {
            let Some(answer) = view.answer.take() else {
                return;
            };
            if answer.send(value.into()).is_err() {
                return;
            }
            view.value["phase"] = json!(if view.value["authUrl"].is_string() {
                "waiting_browser"
            } else {
                "starting"
            });
            if let Some(fields) = view.value.as_object_mut() {
                fields.remove("prompt");
            }
            result = Ok(());
        });
        result
    }
}
fn allowed_url(s: &str) -> bool {
    url::Url::parse(s).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str() == Some("auth.openai.com")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
    })
}
impl PiLoginInteraction for Attempt {
    fn cancellation(&self) -> CancellationToken {
        self.cancel.clone()
    }
    fn notify(&self, event: PiAuthEvent) {
        self.view.send_modify(|view| {
            if self.cancel.is_cancelled() {
                return;
            }
            match event {
                PiAuthEvent::AuthUrl { url, .. } if allowed_url(&url) => {
                    view.value["authUrl"] = json!(url);
                    view.value["phase"] = json!("waiting_browser");
                }
                PiAuthEvent::DeviceCode {
                    verification_uri,
                    user_code,
                } if allowed_url(&verification_uri) => {
                    view.value["deviceCode"] =
                        json!({"verificationUri":verification_uri,"userCode":user_code});
                    view.value["phase"] = json!("waiting_device");
                }
                PiAuthEvent::Progress { .. } => {
                    view.answer = None;
                    if let Some(fields) = view.value.as_object_mut() {
                        fields.remove("prompt");
                    }
                    if view.value["authUrl"].is_string() {
                        view.value["phase"] = json!("waiting_browser");
                    }
                }
                _ => (),
            }
        });
    }
    fn prompt(&self, prompt: PiAuthPrompt) -> BoxFuture<'_, std::result::Result<String, String>> {
        Box::pin(async move {
            if matches!(prompt, PiAuthPrompt::Select { .. }) {
                return Ok(self.method.clone());
            }
            let PiAuthPrompt::ManualCode { .. } = prompt else {
                return Err("unsupported".into());
            };
            let (tx, rx) = oneshot::channel();
            self.view.send_modify(|view| {
                if self.cancel.is_cancelled() {
                    return;
                }
                view.answer = Some(tx);
                view.value["phase"] = json!("waiting_input");
                view.value["prompt"] = json!({"type":"manual_code","message":"manualCode"});
            });
            rx.await.map_err(|_| "cancelled".into())
        })
    }
    fn commit(&self, _: Value) -> BoxFuture<'_, std::result::Result<(), String>> {
        // Only Accounts::complete is allowed to commit a pending grant.
        Box::pin(async { Err("pending".into()) })
    }
}

fn classify(message: String) -> AccountError {
    // login-coordinator.js:213,237: a restriction names its own remedy.
    let reason = message.rsplit(": ").next().unwrap_or_default();
    match restriction(&message).or_else(|| restriction(reason)) {
        Some(Kind::DeviceLimit) => return DeviceLimit,
        Some(Kind::PurchaseLimit) => return PurchaseLimit,
        _ => {}
    }
    let m = message.to_ascii_lowercase();
    if m.contains("accountid") {
        Claim
    } else if m.contains("token exchange failed") {
        Exchange
    } else if m.contains("state mismatch")
        || m.contains("callback")
        || m.contains("authorization code")
    {
        Callback
    } else if m.contains("network") || m.contains("sending request") || m.contains("timed out") {
        Network
    } else {
        Invalid
    }
}
type Rotate = Arc<dyn Fn(String) -> BoxFuture<'static, Result<Value>> + Send + Sync>;
fn rotate(secret: String) -> BoxFuture<'static, Result<Value>> {
    Box::pin(async move {
        refresh_codex(&secret).await.map_err(|e| match e {
            CodexRefreshError::Rejected => Expired,
            CodexRefreshError::Transport => Network,
            CodexRefreshError::Malformed => Malformed,
        })
    })
}
struct Coordinator {
    store: Store,
    login: Option<Arc<Attempt>>,
}
impl Coordinator {
    fn invalidate(&mut self) {
        if let Some(session) = self.login.take() {
            session.stop()
        }
    }
}
impl Drop for Coordinator {
    fn drop(&mut self) {
        self.invalidate()
    }
}

/// Clone the service (not its credentials) for RPC, catalog and transport.
#[derive(Clone)]
pub struct Accounts {
    state: Arc<Mutex<Coordinator>>,
    refresh: Arc<Mutex<()>>,
    rotate: Rotate,
}
impl Accounts {
    pub fn new(provider: Arc<dyn CredentialProvider>) -> Self {
        Self {
            state: Arc::new(Mutex::new(Coordinator {
                store: Store { provider },
                login: None,
            })),
            refresh: Arc::new(Mutex::new(())),
            rotate: Arc::new(rotate),
        }
    }
    async fn snapshot(&self) -> Result<Vault> {
        Ok(self.state.lock().await.store.load().await?.vault)
    }
    /// Credential-store read only; never exchanges tokens.
    pub async fn active_id(&self) -> Result<Option<String>> {
        Ok(self
            .snapshot()
            .await?
            .active()
            .map(|s| s.credential.account_id.clone()))
    }
    /// Where the sign-in in progress is.
    pub async fn login_phase(&self) -> Option<String> {
        let state = self.state.lock().await;
        Some(state.login.as_ref()?.read()["phase"].as_str()?.to_owned())
    }
    pub async fn selected_id(&self) -> Result<Option<String>> {
        Ok(self.snapshot().await?.active().map(|s| s.id.clone()))
    }

    // subscription-credentials.js:10–22; credential-store.js:113–125. The
    // refresh lock serializes rotations but does not block status or logout.
    pub async fn active(&self) -> Result<Access> {
        self.for_slot(None).await
    }
    pub(crate) async fn slot_ids(&self) -> Result<Vec<String>> {
        Ok(self
            .snapshot()
            .await?
            .accounts
            .into_iter()
            .map(|s| s.id)
            .collect())
    }
    // account-usage.js:41–84: resolve one slot without switching the model route.
    pub(crate) async fn for_slot(&self, id: Option<&str>) -> Result<Access> {
        let vault = self.snapshot().await?;
        let slot = vault.slot(id).ok_or(SignedOut)?;
        if slot.credential.fresh() {
            return Ok(slot.access());
        }
        self.rotate(id, &slot.id, None).await
    }
    /// New tokens for the active account, which must still be the one whose
    /// token the server refused (subagent-auth.js:21-34).
    pub(crate) async fn renew(&self, refused: &Access) -> Result<Access> {
        self.rotate(None, &refused.id, Some(&refused.token)).await
    }
    async fn rotate(&self, id: Option<&str>, expected: &str, refused: Option<&str>) -> Result<Access> {
        let guard = self.refresh.clone().lock_owned().await;
        let current = self.snapshot().await?;
        let pinned = current.slot(id).ok_or(SignedOut)?;
        if pinned.id != expected {
            return Err(Changed);
        }
        let usable = match refused {
            Some(token) => pinned.access().token != token,
            None => pinned.credential.fresh(),
        };
        if usable {
            return Ok(pinned.access());
        }
        let require_active = id.is_none();
        let pinned = pinned.clone();
        let this = self.clone();
        // Once the issuer may consume the one-use refresh token, the caller
        // dropping its future must not abandon persistence of the replacement.
        tokio::spawn(async move {
            let _guard = guard;
            let mut next =
                Credential::parse((this.rotate)(pinned.credential.refresh.clone()).await?)?;
            if !pinned.credential.same_user(&next) {
                return Err(Mismatch);
            }
            if next.email.is_none() {
                next.email.clone_from(&pinned.credential.email)
            }
            let state = this.state.lock().await;
            let vault = state
                .store
                .update(|v| {
                    let slot = v
                        .accounts
                        .iter_mut()
                        .find(|s| s.id == pinned.id)
                        .ok_or(Changed)?;
                    if slot.credential != pinned.credential {
                        return Err(Changed);
                    }
                    slot.credential = next;
                    Ok(())
                })
                .await?;
            vault
                .slot((!require_active).then_some(pinned.id.as_str()))
                .filter(|s| s.id == pinned.id)
                .map(Slot::access)
                .ok_or(Changed)
        })
        .await
        .map_err(|_| Unavailable)?
    }
    async fn complete(
        state: &Mutex<Coordinator>,
        session: &Arc<Attempt>,
        target: Target,
        pending: Result<Credential>,
    ) {
        let state = state.lock().await;
        if session.cancel.is_cancelled()
            || !state
                .login
                .as_ref()
                .is_some_and(|s| Arc::ptr_eq(s, session))
        {
            return;
        }
        let result = match pending {
            Ok(c) => state.store.update(|v| v.save_login(&target, c)).await,
            Err(e) => Err(e),
        };
        session.finish(
            if result.is_ok() {
                "authenticated"
            } else {
                "failed"
            },
            Some(result),
        );
    }
    async fn start(&self, p: &Value) -> Result<Value> {
        let method = p["method"]
            .as_str()
            .filter(|m| matches!(*m, "browser" | "device_code"))
            .ok_or(Invalid)?;
        let target = match (p.get("label"), p.get("renewId")) {
            (None, None) => Target::Default,
            (Some(Value::String(name)), None) if name.trim().encode_utf16().count() <= 48 => {
                Target::Add(label(name)?)
            }
            (None, Some(Value::String(id)))
                if (1..=128).contains(&id.len())
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) =>
            {
                Target::Renew(id.clone())
            }
            _ => return Err(Invalid),
        };
        let session = Arc::new(Attempt::new(method));
        let mut ready = session.view.subscribe();
        {
            let mut state = self.state.lock().await;
            state.invalidate();
            state.login = Some(session.clone());
        }
        let weak = Arc::downgrade(&self.state);
        tokio::spawn(async move {
            let result = tokio::select! {
                _=session.cancel.cancelled()=>return,
                r=pending_codex_login(session.as_ref())=>r.map_err(classify).and_then(Credential::parse),
            };
            if let Some(state) = weak.upgrade() {
                Self::complete(&state, &session, target, result).await
            }
        });
        let mut result = ready
            .wait_for(|v| v.value["phase"] != "starting")
            .await
            .map_err(|_| Changed)?
            .value
            .clone();
        if p["openExternal"] == true {
            result["externalOpened"] = json!(false)
        }
        Ok(result)
    }
    /// Make `id` the active account if `expected` still is
    /// (account-vault select with expectedActiveId).
    pub(crate) async fn switch(&self, id: &str, expected: &str) -> Result<bool> {
        let mut state = self.state.lock().await;
        let changed = state
            .store
            .update(|v| {
                if v.active().is_none_or(|slot| slot.id != expected) {
                    return Err(Changed);
                }
                v.select_or_remove(id, false)
            })
            .await;
        match changed {
            Ok(_) => {
                state.invalidate();
                Ok(true)
            }
            Err(Changed) => Ok(false),
            Err(e) => Err(e),
        }
    }
    /// Unwrapped successful values from login-coordinator.js:308–352.
    pub async fn rpc(&self, method: &str, payload: Value) -> Result<Value> {
        let id = || payload["id"].as_str().ok_or(Invalid);
        match method {
            "status" => Ok(self.snapshot().await?.status()),
            "login/start" => self.start(&payload).await,
            "login/status" | "login/cancel" | "login/submit" => {
                let state = self.state.lock().await;
                let id = id()?;
                let session = state.login.as_ref().filter(|s| s.id == id).ok_or(Invalid)?;
                match method {
                    "login/cancel" => session.stop(),
                    "login/submit" => session.submit(payload["value"].as_str().ok_or(Invalid)?)?,
                    _ => (),
                }
                Ok(session.read())
            }
            "account/select" | "account/remove" => {
                let mut state = self.state.lock().await;
                let vault = state
                    .store
                    .update(|v| v.select_or_remove(id()?, method == "account/remove"))
                    .await?;
                state.invalidate();
                Ok(vault.status())
            }
            "logout" => {
                let mut state = self.state.lock().await;
                state.invalidate();
                state.store.provider.delete_record(&legacy_key()?).await?;
                state.store.provider.delete_record(&vault_key()?).await?;
                Ok(Vault::empty().status())
            }
            _ => Err(Invalid),
        }
    }
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use dsh_credentials_credentials::units::u007a::{
        CredentialInfo, CredentialMutation, CredentialRecordEntry, CredentialRecordInfo,
        CredentialRef, ResolvedCredential,
    };
    use std::{collections::HashMap, result::Result as StdResult};
    use tokio::sync::Notify;

    #[derive(Default)]
    pub(crate) struct Memory(Mutex<HashMap<CredentialKey, CredentialRecord>>);
    #[async_trait::async_trait]
    impl CredentialProvider for Memory {
        async fn resolve(
            &self,
            _: &CredentialRef,
        ) -> StdResult<Option<ResolvedCredential>, CredentialStoreError> {
            unreachable!()
        }
        async fn describe(
            &self,
            _: &CredentialRef,
        ) -> StdResult<CredentialInfo, CredentialStoreError> {
            unreachable!()
        }
        async fn set(&self, _: &CredentialRef, _: &str) -> StdResult<(), CredentialStoreError> {
            unreachable!()
        }
        async fn unset(&self, _: &CredentialRef) -> StdResult<(), CredentialStoreError> {
            unreachable!()
        }
        async fn read_record(
            &self,
            key: &CredentialKey,
        ) -> StdResult<Option<CredentialRecord>, CredentialStoreError> {
            Ok(self.0.lock().await.get(key).cloned())
        }
        async fn describe_record(
            &self,
            _: &CredentialKey,
        ) -> StdResult<CredentialRecordInfo, CredentialStoreError> {
            unreachable!()
        }
        async fn list_records(
            &self,
        ) -> StdResult<Vec<CredentialRecordEntry>, CredentialStoreError> {
            unreachable!()
        }
        async fn modify_record<'a>(
            &'a self,
            key: &'a CredentialKey,
            mutate: CredentialMutation<'a>,
        ) -> StdResult<Option<CredentialRecord>, CredentialStoreError> {
            let mut records = self.0.lock().await;
            if let Some(next) = mutate(records.get(key).cloned()).await {
                records.insert(key.clone(), next);
            }
            Ok(records.get(key).cloned())
        }
        async fn delete_record(&self, key: &CredentialKey) -> StdResult<(), CredentialStoreError> {
            self.0.lock().await.remove(key);
            Ok(())
        }
    }

    fn fixture(account: &str, user: &str, version: &str, expires: u64) -> Value {
        let claims = json!({"https://api.openai.com/auth":{"chatgpt_account_id":account,"chatgpt_user_id":user},"email":"user@example.test"});
        let encoded = URL_SAFE_NO_PAD.encode(claims.to_string());
        json!({"type":"oauth","access":format!("fixture.{encoded}.{version}"),"accountId":account,"refresh":format!("secret-{version}"),"expires":expires})
    }
    pub(crate) async fn setup(expires: u64) -> (Arc<Memory>, Accounts) {
        let store = Arc::new(Memory::default());
        store.0.lock().await.insert(
            legacy_key().unwrap(),
            CredentialRecord::Grant {
                payload: fixture("workspace-a", "alice", "old", expires),
            },
        );
        let mut accounts = Accounts::new(store.clone());
        accounts.rotate = Arc::new(|_| panic!("unexpected refresh"));
        (store, accounts)
    }
    async fn pending(accounts: &Accounts) -> Arc<Attempt> {
        let session = Arc::new(Attempt::new("browser"));
        let mut state = accounts.state.lock().await;
        state.invalidate();
        state.login = Some(session.clone());
        session
    }
    async fn add(accounts: &Accounts) -> String {
        let session = pending(accounts).await;
        Accounts::complete(
            &accounts.state,
            &session,
            Target::Add("Second".into()),
            Credential::parse(fixture("workspace-b", "bob", "second", u64::MAX)),
        )
        .await;
        accounts.selected_id().await.unwrap().unwrap()
    }
    #[tokio::test]
    async fn signed_out_adapter_is_disposable_and_does_not_invent_models() {
        use dsh_llm_llm::units::u085c::runtime::LlmRuntime;
        let runtime = LlmRuntime::new();
        let provider = Arc::new(
            crate::Subscription::new(
                Arc::new(Memory::default()),
                std::path::Path::new("."),
                |_| json!({}),
                || "en".into(),
            )
            .unwrap(),
        );
        let registration = runtime
            .register_adapter(&[crate::PROVIDER.into()], provider.clone())
            .unwrap();
        assert_eq!(runtime.list_providers()[0].id, crate::PROVIDER);
        assert!(
            runtime
                .list_models(crate::PROVIDER)
                .await
                .unwrap()
                .is_empty()
        );
        let status = provider.rpc("status", json!({})).await;
        assert_eq!(status["value"]["authenticated"], false);
        assert_eq!(
            provider.rpc("login/start", json!({"method":"bad"})).await["ok"],
            false
        );
        assert_eq!(provider.rpc("unknown", Value::Null).await["ok"], false);
        drop(registration);
        assert!(runtime.list_providers().is_empty());
    }
    #[tokio::test]
    async fn a_failed_turn_moves_between_accounts_within_its_budget() {
        use crate::failover::{Decision, Failed, Failover, resets};
        let (_, accounts) = setup(u64::MAX).await;
        let first = accounts.selected_id().await.unwrap().unwrap();
        let second = add(&accounts).await;
        let failover = Failover::default();
        let failed = |code: &str, step| Failed {
            code: code.into(),
            session: "s".into(),
            turn: 1,
            step,
        };
        let moved = |decision| matches!(decision, Decision::Retry { .. });

        // Spent quota moves at once, and the spent account is not tried again.
        failover.began("s", &second);
        assert!(moved(failover.recover(&failed("QUOTA", 1), &accounts, 0).await));
        assert_eq!(accounts.selected_id().await.unwrap().as_ref(), Some(&first));
        failover.began("s", &first);
        assert_eq!(
            failover.recover(&failed("QUOTA", 1), &accounts, 1).await,
            Decision::Stop
        );
        assert_eq!(accounts.selected_id().await.unwrap().as_ref(), Some(&first));

        // A busy model moves on the second failure in a row.
        failover.clear();
        for expected in [false, true] {
            failover.began("s", &first);
            failover.failed("s", Some("capacity"));
            assert_eq!(
                moved(failover.recover(&failed("SERVER", 2), &accounts, 2).await),
                expected
            );
        }
        assert_eq!(accounts.selected_id().await.unwrap().as_ref(), Some(&second));

        // A spent account comes back when the provider said it would.
        failover.clear();
        failover.began("s", &second);
        failover.failed("s", Some(&resets(120)));
        assert!(moved(failover.recover(&failed("QUOTA", 5), &accounts, 0).await));
        for (step, now, back) in [(6, 119_999, false), (7, 120_000, true)] {
            failover.began("s", &first);
            let decision = failover.recover(&failed("QUOTA", step), &accounts, now).await;
            assert_eq!(moved(decision), back);
        }
        assert_eq!(accounts.selected_id().await.unwrap().as_ref(), Some(&second));

        // A plain server error, a sign-in error, or an unknown session stays put.
        failover.began("s", &second);
        for code in ["SERVER", "AUTH", "CODEX_RESPONSE"] {
            assert_eq!(
                failover.recover(&failed(code, 3), &accounts, 3).await,
                Decision::Pass
            );
        }
        let mut stranger = failed("QUOTA", 1);
        stranger.session = "other".into();
        assert_eq!(
            failover.recover(&stranger, &accounts, 3).await,
            Decision::Pass
        );

        // With nowhere to go, an invited retry gets one try on this account.
        accounts
            .rpc("account/remove", json!({"id":first}))
            .await
            .unwrap();
        failover.failed("s", Some("invited-retry"));
        assert!(moved(failover.recover(&failed("SERVER", 4), &accounts, 4).await));
        failover.began("s", &second);
        failover.failed("s", Some("invited-retry"));
        assert_eq!(
            failover.recover(&failed("SERVER", 4), &accounts, 5).await,
            Decision::Stop
        );
    }
    #[tokio::test]
    async fn migration_switch_removal_and_logout_survive_reopening() {
        let (store, a) = setup(u64::MAX).await;
        let first = a.selected_id().await.unwrap().unwrap();
        let second = add(&a).await;
        assert_ne!(first, second);
        let reopened = Accounts::new(store.clone());
        let status = reopened.rpc("status", Value::Null).await.unwrap();
        assert_eq!(status["accounts"][1]["email"], "user@example.test");
        for private in ["secret-", "fixture.", "workspace-", "accountId"] {
            assert!(!status.to_string().contains(private));
        }
        assert_eq!(
            reopened.active_id().await.unwrap().as_deref(),
            Some("workspace-b")
        );
        reopened
            .rpc("account/select", json!({"id":first}))
            .await
            .unwrap();
        let access = reopened.active().await.unwrap();
        assert_eq!(access.id, first);
        assert_eq!(access.account_id, "workspace-a");
        assert!(access.token.ends_with(".old"));
        reopened
            .rpc("account/remove", json!({"id":first}))
            .await
            .unwrap();
        assert_eq!(reopened.selected_id().await.unwrap(), Some(second.clone()));
        assert!(
            reopened
                .rpc("account/remove", json!({"id":second}))
                .await
                .is_err()
        );
        reopened.rpc("logout", Value::Null).await.unwrap();
        assert!(store.0.lock().await.is_empty());
        assert!(matches!(a.active().await, Err(SignedOut)));
    }
    #[tokio::test]
    async fn renewed_workspace_must_also_match_user_and_stale_attempts_cannot_commit() {
        let (_, a) = setup(u64::MAX).await;
        let id = a.selected_id().await.unwrap().unwrap();
        let stale = pending(&a).await;
        let current = pending(&a).await;
        let grant = || Credential::parse(fixture("workspace-a", "bob", "other", u64::MAX));
        Accounts::complete(&a.state, &stale, Target::Add("Late".into()), grant()).await;
        assert_eq!(stale.read()["phase"], "cancelled");
        Accounts::complete(&a.state, &current, Target::Renew(id), grant()).await;
        assert_eq!(current.read()["failure"], "account-mismatch");
        assert_eq!(a.snapshot().await.unwrap().accounts.len(), 1);
        let cancelled = pending(&a).await;
        a.rpc("login/cancel", json!({"id":cancelled.id}))
            .await
            .unwrap();
        Accounts::complete(&a.state, &cancelled, Target::Add("Late".into()), grant()).await;
        assert!(a.active().await.unwrap().token.ends_with(".old"));
        let logout = pending(&a).await;
        a.rpc("logout", Value::Null).await.unwrap();
        Accounts::complete(&a.state, &logout, Target::Default, grant()).await;
        assert!(a.selected_id().await.unwrap().is_none());
    }
    // tests/auth-security.test.mjs:58–77: gate the rotation, not the clock.
    fn gated(a: &mut Accounts) -> (Arc<Notify>, Arc<Notify>) {
        let started = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let pair = (started.clone(), release.clone());
        a.rotate = Arc::new(move |secret| {
            let (started, release) = pair.clone();
            Box::pin(async move {
                assert_eq!(secret, "secret-old");
                started.notify_one();
                release.notified().await;
                Ok(fixture("workspace-a", "alice", "new", u64::MAX))
            })
        });
        (started, release)
    }
    // tests/subagent-backend.test.mjs:12–29.
    #[tokio::test]
    async fn a_refused_token_is_renewed_once_and_only_for_its_account() -> Result<()> {
        let (_, mut accounts) = setup(u64::MAX).await;
        let refused = accounts.active().await?;
        let (started, release) = gated(&mut accounts);
        let (one, two, ()) = tokio::join!(accounts.renew(&refused), accounts.renew(&refused), async {
            started.notified().await;
            release.notify_one();
        });
        assert!(one?.token.ends_with(".new") && two?.token.ends_with(".new"));
        add(&accounts).await;
        assert!(matches!(accounts.renew(&refused).await, Err(Changed)));
        Ok(())
    }
    #[tokio::test]
    async fn refreshing_inactive_slot_does_not_change_active_selection() -> Result<()> {
        let (_, mut accounts) = setup(0).await;
        let first = accounts.selected_id().await?.ok_or(SignedOut)?;
        let second = add(&accounts).await;
        let (started, release) = gated(&mut accounts);
        let read = accounts.for_slot(Some(&first));
        let (access, ()) = tokio::join!(read, async {
            started.notified().await;
            release.notify_one();
        });
        assert_eq!(access?.id, first);
        assert_eq!(accounts.active().await?.id, second);
        assert!(accounts.for_slot(Some("absent")).await.is_err());
        Ok(())
    }
    #[tokio::test]
    async fn cancelled_waiter_does_not_lose_rotation_or_refresh_twice() {
        let (store, mut a) = setup(0).await;
        assert_eq!(a.active_id().await.unwrap().as_deref(), Some("workspace-a"));
        let (started, release) = gated(&mut a);
        let client = a.clone();
        let waiter = tokio::spawn(async move { client.active().await });
        started.notified().await;
        waiter.abort();
        assert!(waiter.await.is_err());
        release.notify_one();
        let (left, right) = tokio::join!(a.active(), a.active());
        assert!(left.unwrap().token.ends_with(".new"));
        assert!(right.unwrap().token.ends_with(".new"));
        let records = store.0.lock().await;
        for key in [legacy_key().unwrap(), vault_key().unwrap()] {
            let text = serde_json::to_string(&records[&key]).unwrap();
            assert!(text.contains("secret-new"));
            assert!(!text.contains("secret-old"));
        }
    }
    #[tokio::test]
    async fn switching_during_rotation_updates_only_the_original_slot() {
        let (_, mut a) = setup(0).await;
        let (started, release) = gated(&mut a);
        let client = a.clone();
        let waiter = tokio::spawn(async move { client.active().await });
        started.notified().await;
        let second = add(&a).await;
        release.notify_one();
        assert!(matches!(waiter.await.unwrap(), Err(Changed)));
        let access = a.active().await.unwrap();
        assert_eq!(access.id, second);
        assert!(access.token.ends_with(".second"));
        assert_eq!(
            a.snapshot().await.unwrap().accounts[0].credential.refresh,
            "secret-new"
        );
    }
    #[tokio::test]
    async fn failed_refresh_and_malformed_grants_preserve_saved_data() {
        let (store, mut a) = setup(0).await;
        a.rotate = Arc::new(|_| Box::pin(async { Err(Network) }));
        assert!(matches!(a.active().await, Err(Network)));
        assert_eq!(
            a.snapshot().await.unwrap().accounts[0].credential.refresh,
            "secret-old"
        );
        let raw = CredentialRecord::Grant {
            payload: json!({"version":1,"accounts":[]}),
        };
        store
            .0
            .lock()
            .await
            .insert(vault_key().unwrap(), raw.clone());
        assert!(matches!(a.rpc("status", Value::Null).await, Err(Malformed)));
        assert!(store.0.lock().await[&vault_key().unwrap()] == raw);
    }
    #[tokio::test]
    async fn an_old_record_does_not_lock_out_the_others() {
        let (store, a) = setup(0).await;
        add(&a).await;
        let mut vault = json!(a.snapshot().await.unwrap());
        let first = vault["accounts"][0]["credential"].as_object_mut().unwrap();
        first.remove("accountId");
        vault["accounts"][1]["credential"]["accountId"] = json!("another");
        let key = vault_key().unwrap();
        store.0.lock().await.insert(key, CredentialRecord::Grant { payload: vault });
        assert_eq!(a.slot_ids().await.unwrap().len(), 2);
    }
    #[test]
    fn a_restricted_sign_in_says_so() {
        for (message, key) in [
            ("Device limit reached.", "deviceLimit"),
            ("openai-codex token exchange failed (403): Device limit reached", "deviceLimit"),
            ("openai-codex token exchange failed (400): no", "failed_token_exchange"),
        ] {
            assert_eq!(classify(message.into()).key(), key);
        }
    }
    #[tokio::test]
    async fn manual_answer_is_one_shot_and_never_in_public_view() {
        let (_, a) = setup(0).await;
        let session = pending(&a).await;
        session.notify(PiAuthEvent::AuthUrl {
            url: "https://auth.openai.com.evil.test/".into(),
            instructions: None,
        });
        assert!(session.read().get("authUrl").is_none());
        let ask = session.prompt(PiAuthPrompt::ManualCode {
            message: String::new(),
            placeholder: None,
            signal: None,
        });
        let submit = async {
            let mut changes = session.view.subscribe();
            changes.wait_for(|v| v.answer.is_some()).await.unwrap();
            let payload = json!({"id":session.id,"value":"fixture-answer"});
            let view = a.rpc("login/submit", payload.clone()).await.unwrap();
            assert!(!view.to_string().contains("fixture-answer"));
            assert!(a.rpc("login/submit", payload).await.is_err());
        };
        let (answer, ()) = tokio::join!(ask, submit);
        assert_eq!(answer.unwrap(), "fixture-answer");
    }
}
