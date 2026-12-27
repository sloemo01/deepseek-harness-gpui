//! Migration unit `u005b` for `packages/credentials/authorization`.
//!
//! Implements the authorization flow registry, one-attempt-per-key lifecycle,
//! cancellation race, declined-prompt classification, method validation,
//! interaction containment, and commit confirmation behind narrow credentials
//! and event facades.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dsh_credentials_credentials::units::u007a::{
    CredentialKey, CredentialProvider, CredentialRecord,
};
use dsh_prelude::{
    async_trait,
    serde::{Deserialize, Serialize},
};
use tokio_util::sync::CancellationToken;

/// Stable authorization failure.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct AuthorizationError {
    pub message: String,
    pub code: &'static str,
}

impl AuthorizationError {
    pub fn new(message: impl Into<String>, code: &'static str) -> Self {
        Self {
            message: message.into(),
            code,
        }
    }

    pub fn declined() -> Self {
        Self::new("the authorization prompt was declined", "DECLINED")
    }

    pub fn is_declined(&self) -> bool {
        self.code == "DECLINED"
    }
}

/// One way a flow can obtain its credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationMethod {
    pub id: String,
    pub label: String,
}

/// A running flow's report to whoever is watching it. Never carries a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationNotice {
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationPromptOption {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A question a flow must have answered before it can continue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum AuthorizationPrompt {
    #[serde(rename = "text")]
    Text {
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
    },
    #[serde(rename = "secret")]
    Secret {
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
    },
    #[serde(rename = "select")]
    Select {
        message: String,
        options: Vec<AuthorizationPromptOption>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthorizationStatus {
    Authorized,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthorizationSettlement {
    Authorized,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationOutcome {
    pub status: AuthorizationStatus,
}

/// A registered flow as a surface sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizationEntry {
    pub key: CredentialKey,
    pub label: String,
    pub methods: Vec<AuthorizationMethod>,
    pub in_flight: bool,
}

/// What a running flow is given to talk to the human and commit its record.
#[async_trait]
pub trait AuthorizationSession: Send + Sync {
    fn method(&self) -> &str;
    fn cancellation(&self) -> CancellationToken;
    async fn commit(&self, record: CredentialRecord) -> Result<(), AuthorizationError>;
    fn notify(&self, notice: AuthorizationNotice);
    async fn prompt(&self, prompt: AuthorizationPrompt) -> Result<String, AuthorizationError>;
}

/// A plugin's knowledge of how to obtain one credential.
#[async_trait]
pub trait AuthorizationFlow: Send + Sync {
    fn key(&self) -> &CredentialKey;
    fn label(&self) -> &str;
    /// Non-empty methods, most preferred first.
    fn methods(&self) -> &[AuthorizationMethod];
    async fn run(&self, session: &dyn AuthorizationSession) -> Result<(), AuthorizationError>;
}

/// The surface half of one attempt.
#[async_trait]
pub trait AuthorizationInteraction: Send + Sync {
    fn notify(&self, notice: AuthorizationNotice) -> Result<(), String>;
    async fn prompt(&self, prompt: AuthorizationPrompt) -> Result<String, AuthorizationError>;
}

struct InFlight {
    cancellation: CancellationToken,
    committing: bool,
}

#[derive(Default)]
struct State {
    flows: HashMap<CredentialKey, Arc<dyn AuthorizationFlow>>,
    running: HashMap<CredentialKey, InFlight>,
    settled: Vec<SettledListener>,
}

/// Told of one finished attempt, after its key is free again.
pub type SettledListener = Arc<dyn Fn(&CredentialKey, AuthorizationSettlement) + Send + Sync>;

/// `ctx.authorization`: a registry of credential-obtaining flows, one attempt
/// at a time per key. Construct with the credential store the seam confirms
/// commits through.
pub struct AuthorizationService {
    credentials: Arc<dyn CredentialProvider>,
    state: Arc<Mutex<State>>,
}

impl AuthorizationService {
    pub fn new(credentials: Arc<dyn CredentialProvider>) -> Self {
        Self {
            credentials,
            state: Arc::new(Mutex::new(State::default())),
        }
    }

    /// Hear of every attempt that ends, failures included: the original's
    /// `authorization/settled`.
    pub fn on_settled(&self, listener: SettledListener) {
        let mut state = self.state.lock().expect("authorization state poisoned");
        state.settled.push(listener);
    }

    /// Offer a way to obtain one credential. The returned disposer withdraws it
    /// and cancels any in-flight attempt owned by that flow.
    pub fn register_flow(
        &self,
        flow: Arc<dyn AuthorizationFlow>,
    ) -> Result<AuthorizationFlowRegistration, AuthorizationError> {
        let key = flow.key().clone();
        let mut state = self.state.lock().expect("authorization state poisoned");
        if state.flows.contains_key(&key) {
            return Err(AuthorizationError::new(
                format!("an authorization flow for \"{key}\" is already registered"),
                "DUPLICATE_FLOW",
            ));
        }
        if flow.methods().is_empty()
            || flow
                .methods()
                .iter()
                .any(|method| method.id.is_empty() || method.label.is_empty())
        {
            return Err(AuthorizationError::new(
                format!("authorization flow for \"{key}\" must offer named methods"),
                "INVALID_FLOW",
            ));
        }
        state.flows.insert(key.clone(), flow);
        drop(state);
        Ok(AuthorizationFlowRegistration {
            key,
            state: self.state.clone(),
            disposed: false,
        })
    }

    pub fn list(&self) -> Vec<AuthorizationEntry> {
        let state = self.state.lock().expect("authorization state poisoned");
        state
            .flows
            .values()
            .map(|flow| entry(flow.as_ref(), state.running.contains_key(flow.key())))
            .collect()
    }

    pub fn describe(&self, key: &CredentialKey) -> Option<AuthorizationEntry> {
        let state = self.state.lock().expect("authorization state poisoned");
        state
            .flows
            .get(key)
            .map(|flow| entry(flow.as_ref(), state.running.contains_key(key)))
    }

    /// Withdraw the attempt running for a key, unless it has entered its commit.
    pub fn cancel(&self, key: &CredentialKey) {
        let state = self.state.lock().expect("authorization state poisoned");
        if let Some(running) = state.running.get(key) {
            if !running.committing {
                running.cancellation.cancel();
            }
        }
    }

    /// Keys whose sign-in is stored. API keys are not sign-ins.
    pub async fn signed_in(&self) -> Result<Vec<CredentialKey>, AuthorizationError> {
        let stored = self.credentials.list_records().await.map_err(|error| {
            AuthorizationError::new(
                format!("stored sign-ins could not be read: {error}"),
                "STORE_FAILED",
            )
        })?;
        Ok(stored
            .into_iter()
            .filter(|entry| entry.kind == "grant")
            .map(|entry| entry.key)
            .collect())
    }

    /// Delete the stored sign-in of a registered flow. An API key stored under
    /// the same key stays. While it runs, the key counts as in flight, so that
    /// no attempt can store a new sign-in in between.
    pub async fn sign_out(&self, key: &CredentialKey) -> Result<(), AuthorizationError> {
        struct Claim<'a>(&'a Mutex<State>, &'a CredentialKey);
        impl Drop for Claim<'_> {
            fn drop(&mut self) {
                let mut state = self.0.lock().expect("authorization state poisoned");
                state.running.remove(self.1);
            }
        }
        let _claim = {
            let mut state = self.state.lock().expect("authorization state poisoned");
            if !state.flows.contains_key(key) {
                return Err(AuthorizationError::new(
                    format!("no authorization flow is registered for \"{key}\""),
                    "NO_FLOW",
                ));
            }
            if state.running.contains_key(key) {
                return Err(AuthorizationError::new(
                    format!("an authorization attempt for \"{key}\" is already running"),
                    "ALREADY_IN_FLIGHT",
                ));
            }
            state.running.insert(
                key.clone(),
                InFlight {
                    cancellation: CancellationToken::new(),
                    committing: true,
                },
            );
            Claim(&self.state, key)
        };
        if !self.signed_in().await?.contains(key) {
            return Ok(());
        }
        self.credentials.delete_record(key).await.map_err(|error| {
            AuthorizationError::new(
                format!("the sign-in for \"{key}\" could not be deleted: {error}"),
                "STORE_FAILED",
            )
        })
    }

    /// Run one attempt. A second caller is refused rather than joined.
    pub async fn begin(
        &self,
        key: CredentialKey,
        method: Option<String>,
        interaction: Arc<dyn AuthorizationInteraction>,
        caller_cancellation: Option<CancellationToken>,
    ) -> Result<AuthorizationOutcome, AuthorizationError> {
        let flow = {
            let state = self.state.lock().expect("authorization state poisoned");
            state.flows.get(&key).cloned()
        }
        .ok_or_else(|| {
            AuthorizationError::new(
                format!("no authorization flow is registered for \"{key}\""),
                "NO_FLOW",
            )
        })?;
        let method = method.unwrap_or_else(|| flow.methods()[0].id.clone());
        if !flow
            .methods()
            .iter()
            .any(|candidate| candidate.id == method)
        {
            return Err(AuthorizationError::new(
                format!("authorization flow for \"{key}\" offers no method \"{method}\""),
                "UNKNOWN_METHOD",
            ));
        }
        if caller_cancellation
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            return Ok(AuthorizationOutcome {
                status: AuthorizationStatus::Cancelled,
            });
        }

        let cancellation = CancellationToken::new();
        {
            let mut state = self.state.lock().expect("authorization state poisoned");
            if state.running.contains_key(&key) {
                return Err(AuthorizationError::new(
                    format!("an authorization attempt for \"{key}\" is already running"),
                    "ALREADY_IN_FLIGHT",
                ));
            }
            state.running.insert(
                key.clone(),
                InFlight {
                    cancellation: cancellation.clone(),
                    committing: false,
                },
            );
        }

        struct Slot {
            service_state: Arc<Mutex<State>>,
            key: CredentialKey,
            settlement: AuthorizationSettlement,
        }
        impl Drop for Slot {
            fn drop(&mut self) {
                // A listener may begin the next attempt, so the key is free first.
                let listeners = {
                    let mut state = self.service_state.lock().expect("authorization state poisoned");
                    state.running.remove(&self.key);
                    state.settled.clone()
                };
                for listener in listeners {
                    listener(&self.key, self.settlement);
                }
            }
        }
        let mut slot = Slot {
            service_state: self.state.clone(),
            key: key.clone(),
            // What an attempt ends as when its caller is dropped.
            settlement: AuthorizationSettlement::Cancelled,
        };
        let outcome = self.attempt(flow, key, method, interaction, caller_cancellation, cancellation).await;
        slot.settlement = match &outcome {
            Ok(AuthorizationOutcome { status: AuthorizationStatus::Authorized }) => AuthorizationSettlement::Authorized,
            Ok(AuthorizationOutcome { status: AuthorizationStatus::Cancelled }) => AuthorizationSettlement::Cancelled,
            Err(_) => AuthorizationSettlement::Failed,
        };
        outcome
    }

    /// Run the flow, then hold it to its half of the commit contract.
    async fn attempt(
        &self,
        flow: Arc<dyn AuthorizationFlow>,
        key: CredentialKey,
        method: String,
        interaction: Arc<dyn AuthorizationInteraction>,
        caller_cancellation: Option<CancellationToken>,
        cancellation: CancellationToken,
    ) -> Result<AuthorizationOutcome, AuthorizationError> {

        let observed = Arc::new(Mutex::new(Observed {
            declined: false,
            committed: false,
        }));
        let session = RuntimeAuthorizationSession {
            method: method.clone(),
            cancellation: cancellation.clone(),
            interaction,
            credentials: self.credentials.clone(),
            key: key.clone(),
            state: self.state.clone(),
            observed: observed.clone(),
        };

        let run = flow.run(&session);
        tokio::pin!(run);
        let parent = caller_cancellation.unwrap_or_default();
        let outcome = tokio::select! {
            result = &mut run => {
                match result {
                    Ok(()) => {
                        let observed = observed.lock().expect("observed poisoned");
                        if !observed.committed {
                            drop(observed);
                            return Err(AuthorizationError::new(
                                format!("authorization flow for \"{key}\" resolved without committing a credential record in this attempt"),
                                "NOT_COMMITTED",
                            ));
                        }
                        Ok(AuthorizationOutcome { status: AuthorizationStatus::Authorized })
                    }
                    Err(error) if error.is_declined() || cancellation.is_cancelled() || parent.is_cancelled() => {
                        Ok(AuthorizationOutcome { status: AuthorizationStatus::Cancelled })
                    }
                    Err(error) => Err(error),
                }
            }
            _ = cancellation.cancelled() => Ok(AuthorizationOutcome { status: AuthorizationStatus::Cancelled }),
            _ = parent.cancelled() => {
                cancellation.cancel();
                Ok(AuthorizationOutcome { status: AuthorizationStatus::Cancelled })
            },
        }?;
        // A withdrawn attempt has no record to confirm.
        if outcome.status == AuthorizationStatus::Cancelled {
            return Ok(outcome);
        }

        let stored = self
            .credentials
            .describe_record(&key)
            .await
            .map_err(|error| {
                AuthorizationError::new(
                    format!("credential record confirmation failed: {error}"),
                    "NOT_COMMITTED",
                )
            })?;
        if !stored.configured {
            return Err(AuthorizationError::new(
                format!(
                    "authorization flow for \"{key}\" deleted its credential record instead of committing one"
                ),
                "NOT_COMMITTED",
            ));
        }
        Ok(outcome)
    }
}

fn entry(flow: &dyn AuthorizationFlow, in_flight: bool) -> AuthorizationEntry {
    AuthorizationEntry {
        key: flow.key().clone(),
        label: flow.label().to_owned(),
        methods: flow.methods().to_vec(),
        in_flight,
    }
}

/// Registration disposer. Dropping it withdraws the flow, mirroring fiber disposal.
pub struct AuthorizationFlowRegistration {
    key: CredentialKey,
    state: Arc<Mutex<State>>,
    disposed: bool,
}

impl AuthorizationFlowRegistration {
    pub fn dispose(mut self) {
        self.dispose_inner();
    }
    fn dispose_inner(&mut self) {
        if self.disposed {
            return;
        }
        self.disposed = true;
        let mut state = self.state.lock().expect("authorization state poisoned");
        state.flows.remove(&self.key);
        if let Some(running) = state.running.get(&self.key) {
            if !running.committing {
                running.cancellation.cancel();
            }
        }
    }
}

impl Drop for AuthorizationFlowRegistration {
    fn drop(&mut self) {
        self.dispose_inner();
    }
}

struct Observed {
    declined: bool,
    committed: bool,
}

struct RuntimeAuthorizationSession {
    method: String,
    cancellation: CancellationToken,
    interaction: Arc<dyn AuthorizationInteraction>,
    credentials: Arc<dyn CredentialProvider>,
    key: CredentialKey,
    state: Arc<Mutex<State>>,
    observed: Arc<Mutex<Observed>>,
}

#[async_trait]
impl AuthorizationSession for RuntimeAuthorizationSession {
    fn method(&self) -> &str {
        &self.method
    }
    fn cancellation(&self) -> CancellationToken {
        self.cancellation.clone()
    }

    async fn commit(&self, record: CredentialRecord) -> Result<(), AuthorizationError> {
        if self.cancellation.is_cancelled() {
            return Err(AuthorizationError::new(
                "authorization attempt is no longer active",
                "CANCELLED",
            ));
        }
        {
            let mut state = self.state.lock().expect("authorization state poisoned");
            let running = state.running.get_mut(&self.key).ok_or_else(|| {
                AuthorizationError::new("authorization attempt is no longer active", "CANCELLED")
            })?;
            running.committing = true;
        }
        let key = self.key.clone();
        let mut once = Some(record);
        let mut mutate = move |_current| {
            let record = once.take();
            Box::pin(async move { record })
                as dsh_prelude::futures::future::BoxFuture<'_, Option<CredentialRecord>>
        };
        self.credentials
            .modify_record(&key, &mut mutate)
            .await
            .map_err(|error| {
                AuthorizationError::new(
                    format!("credential commit failed: {error}"),
                    "COMMIT_FAILED",
                )
            })?;
        self.observed.lock().expect("observed poisoned").committed = true;
        Ok(())
    }

    fn notify(&self, notice: AuthorizationNotice) {
        // Fire-and-forget containment: a closed surface loses the notice, never the attempt.
        let _ = self.interaction.notify(notice);
    }

    async fn prompt(&self, prompt: AuthorizationPrompt) -> Result<String, AuthorizationError> {
        match self.interaction.prompt(prompt).await {
            Ok(answer) => Ok(answer),
            Err(error) => {
                if error.is_declined() {
                    self.observed.lock().expect("observed poisoned").declined = true;
                }
                Err(error)
            }
        }
    }
}
