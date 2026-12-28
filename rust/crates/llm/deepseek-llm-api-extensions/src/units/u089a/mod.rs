//! Migration unit `u089a`: the DeepSeek LLM API extension registry.
//!
//! Ported from `packages/llm/deepseek-llm-api-extensions/src/index.ts`. Plugins
//! own independent top-level request fields; the official adapter performs one
//! preparation and acceptance transaction. A provider whose preparation fails
//! is omitted from that request, so a broken contributor never fails a model
//! request, and only cancellation rejects a preparation.

use std::collections::BTreeSet;
use std::fmt;
use std::pin::Pin;
use std::sync::{Arc, RwLock};

use dsh_prelude::{
    futures::future::join_all,
    serde_json::Map,
    tokio::sync::{OnceCell, watch},
};
use serde_json::Value;

/// Lossless JSON value accepted by the DeepSeek request body.
pub type DeepSeekLlmApiJson = Value;

/// Exact serialized request facts visible to extension providers.
#[derive(Clone, Debug)]
pub struct ExtensionRequest {
    /// Base DeepSeek request body before extension fields are merged.
    pub body: Map<String, Value>,
    /// Session identity carried by the model request, when present.
    pub session_id: Option<String>,
    /// Auxiliary request classification, when present.
    pub purpose: Option<String>,
    /// Cancellation for request preparation; providers must stop promptly after abort.
    pub signal: CancellationToken,
}

/// One operation's cancellation, the Rust projection of the oracle's `AbortSignal`.
///
/// `cancelled()` resolves once the token aborts and returns immediately for an
/// already-aborted token, matching `AbortSignal`'s abort observation.
#[derive(Clone, Debug)]
pub struct CancellationToken {
    sender: Arc<watch::Sender<bool>>,
}

impl CancellationToken {
    pub fn new() -> Self {
        let (sender, _) = watch::channel(false);
        Self {
            sender: Arc::new(sender),
        }
    }

    /// Abort the operation. Idempotent.
    pub fn cancel(&self) {
        self.sender.send_replace(true);
    }

    pub fn is_cancelled(&self) -> bool {
        *self.sender.borrow()
    }

    /// Resolve once the token is aborted.
    pub async fn cancelled(&self) {
        if self.is_cancelled() {
            return;
        }
        let mut receiver = self.sender.subscribe();
        while receiver.changed().await.is_ok() {
            if *receiver.borrow() {
                return;
            }
        }
    }
}

impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

/// One prepared field value and its optional post-2xx commit.
pub struct PreparedField {
    /// Detached value merged under the provider's registered field.
    pub value: Value,
    /// Commit state that depends on confirmed provider acceptance.
    pub accept: Option<AcceptCallback>,
}

/// A provider-owned acceptance callback, the `accept()` of one prepared field.
pub type AcceptCallback = Arc<
    dyn Fn() -> Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>>
        + Send
        + Sync,
>;

/// Provider registered under one top-level DeepSeek request field.
#[async_trait::async_trait]
pub trait ExtensionProvider: Send + Sync {
    /// Prepare one field for an exact serialized request.
    ///
    /// `Ok(None)` declares that this request has no value for the field; `Err`
    /// is a preparation failure the registry omits and reports once per field.
    async fn prepare(&self, request: ExtensionRequest) -> Result<Option<PreparedField>, String>;
}

/// Registration failure, message for message with the oracle's throws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegisterError {
    /// The field was empty or not trimmed.
    BlankField,
    /// The field already has a provider.
    Duplicate(String),
}

impl fmt::Display for RegisterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlankField => formatter
                .write_str("deepseek-llm-api-extensions: field must be a non-blank trimmed string"),
            Self::Duplicate(field) => write!(
                formatter,
                "deepseek-llm-api-extensions: field \"{field}\" is already registered"
            ),
        }
    }
}

impl std::error::Error for RegisterError {}

/// Preparation failure. Only cancellation rejects; provider failures are omitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrepareError {
    /// The request was cancelled before or during preparation.
    Aborted,
}

impl fmt::Display for PrepareError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("DeepSeek LLM API extension preparation aborted")
    }
}

impl std::error::Error for PrepareError {}

/// Joint acceptance failure of the fields prepared for one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AcceptError {
    /// One callback failed; its message is rethrown unchanged.
    One(String),
    /// Several callbacks failed; the oracle aggregates them.
    Many(Vec<String>),
}

impl fmt::Display for AcceptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::One(message) => formatter.write_str(message),
            Self::Many(_) => formatter.write_str("DeepSeek LLM API extension acceptance failed"),
        }
    }
}

impl std::error::Error for AcceptError {}

/// `RegisterError` or an aborted preparation.
#[derive(Debug)]
pub enum ExtensionError {
    Register(RegisterError),
    Prepare(PrepareError),
    Accept(AcceptError),
}

impl fmt::Display for ExtensionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Register(error) => fmt::Display::fmt(error, formatter),
            Self::Prepare(error) => fmt::Display::fmt(error, formatter),
            Self::Accept(error) => fmt::Display::fmt(error, formatter),
        }
    }
}

impl std::error::Error for ExtensionError {}

#[derive(Default)]
struct RegistryState {
    providers: Vec<(String, Arc<dyn ExtensionProvider>)>,
    /// Fields whose preparation failure was already logged; later failures stay silent.
    warned: BTreeSet<String>,
}

/// Registration is effect-shaped: dropping the handle releases exactly that field.
pub struct ExtensionRegistration {
    registry: Arc<DeepSeekLlmApiExtensions>,
    field: String,
    active: bool,
}

impl ExtensionRegistration {
    /// Release the field now. Equivalent to dropping the handle.
    pub fn dispose(mut self) {
        self.release();
    }

    fn release(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        let mut state = self.registry.state.write().expect("extension registry poisoned");
        state.providers.retain(|(field, _)| field != &self.field);
    }
}

impl Drop for ExtensionRegistration {
    fn drop(&mut self) {
        self.release();
    }
}

/// Fields prepared for one request plus their memoized joint acceptance.
pub struct PreparedExtensions {
    /// Detached top-level fields to merge into the base request.
    fields: Map<String, Value>,
    callbacks: Vec<AcceptCallback>,
    acceptance: OnceCell<Result<(), AcceptError>>,
}

impl PreparedExtensions {
    /// Detached top-level fields to merge into the base request, in registration order.
    pub fn fields(&self) -> &Map<String, Value> {
        &self.fields
    }

    /// Take the prepared fields, leaving the acceptance transaction behind.
    pub fn into_fields(self) -> Map<String, Value> {
        self.fields
    }

    /// Commit every captured provider. Repeated calls join the same settlement.
    pub async fn accept(&self) -> Result<(), AcceptError> {
        self.acceptance
            .get_or_init(|| async {
                let outcomes = join_all(self.callbacks.iter().map(|callback| callback())).await;
                let failures: Vec<String> = outcomes.into_iter().filter_map(Result::err).collect();
                match failures.len() {
                    0 => Ok(()),
                    1 => Err(AcceptError::One(
                        failures.into_iter().next().expect("one failure"),
                    )),
                    _ => Err(AcceptError::Many(failures)),
                }
            })
            .await
            .clone()
    }
}

/// Registry of independently owned top-level fields for official DeepSeek requests.
#[derive(Default)]
pub struct DeepSeekLlmApiExtensions {
    state: RwLock<RegistryState>,
}

impl DeepSeekLlmApiExtensions {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Register the sole provider of one top-level request field.
    ///
    /// # Errors
    /// [`RegisterError::BlankField`] for an empty or untrimmed name, and
    /// [`RegisterError::Duplicate`] when the field already has a provider.
    pub fn register(
        self: &Arc<Self>,
        field: &str,
        provider: Arc<dyn ExtensionProvider>,
    ) -> Result<ExtensionRegistration, RegisterError> {
        if field.is_empty() || field.trim() != field {
            return Err(RegisterError::BlankField);
        }
        {
            let mut state = self.state.write().expect("extension registry poisoned");
            if state.providers.iter().any(|(existing, _)| existing == field) {
                return Err(RegisterError::Duplicate(field.to_owned()));
            }
            state.providers.push((field.to_owned(), provider));
        }
        Ok(ExtensionRegistration {
            registry: self.clone(),
            field: field.to_owned(),
            active: true,
        })
    }

    /// Fields with a registered provider, in registration order.
    pub fn fields(&self) -> Vec<String> {
        self.state
            .read()
            .expect("extension registry poisoned")
            .providers
            .iter()
            .map(|(field, _)| field.clone())
            .collect()
    }

    /// Prepare every currently registered field from one immutable base request.
    ///
    /// A provider whose preparation fails is omitted from this request; the first
    /// such failure per field is logged. Only cancellation rejects.
    ///
    /// # Errors
    /// [`PrepareError::Aborted`] when `request.signal` is or becomes cancelled.
    pub async fn prepare(
        &self,
        request: ExtensionRequest,
    ) -> Result<PreparedExtensions, PrepareError> {
        if request.signal.is_cancelled() {
            return Err(PrepareError::Aborted);
        }
        let providers = self
            .state
            .read()
            .expect("extension registry poisoned")
            .providers
            .clone();
        let prepared = {
            let futures = providers
                .iter()
                .map(|(field, provider)| prepare_one(self, field, provider, request.clone()));
            dsh_prelude::tokio::select! {
                biased;
                () = request.signal.cancelled() => return Err(PrepareError::Aborted),
                prepared = join_all(futures) => prepared,
            }
        };
        let mut fields = Map::new();
        let mut callbacks = Vec::new();
        for item in prepared.into_iter().flatten() {
            fields.insert(item.field.clone(), item.value);
            if let Some(accept) = item.accept {
                callbacks.push(accept);
            }
        }
        Ok(PreparedExtensions {
            fields,
            callbacks,
            acceptance: OnceCell::new(),
        })
    }
}

struct PreparedItem {
    field: String,
    value: Value,
    accept: Option<AcceptCallback>,
}

/// Prepare one field, omitting (and logging once) a provider failure.
async fn prepare_one(
    registry: &DeepSeekLlmApiExtensions,
    field: &str,
    provider: &Arc<dyn ExtensionProvider>,
    request: ExtensionRequest,
) -> Option<PreparedItem> {
    match provider.prepare(request.clone()).await {
        Ok(Some(prepared)) => Some(PreparedItem {
            field: field.to_owned(),
            // A detached clone: providers retain no alias to the outgoing request.
            value: prepared.value,
            accept: prepared.accept,
        }),
        Ok(None) => None,
        Err(error) => {
            if !request.signal.is_cancelled() {
                let first = {
                    let mut state = registry.state.write().expect("extension registry poisoned");
                    state.warned.insert(field.to_owned())
                };
                if first {
                    dsh_prelude::tracing::warn!(
                        "deepseek-llm-api-extensions: omitting field \"{field}\" from this request because its preparation failed: {error}"
                    );
                }
            }
            None
        }
    }
}

/// Merge extension fields into a request body without allowing them to overwrite protocol keys.
///
/// # Errors
/// The field name that already exists in the base body.
pub fn merge_extension_fields(
    body: &mut Value,
    fields: &Map<String, Value>,
) -> Result<(), String> {
    let Some(object) = body.as_object_mut() else {
        return Err("DeepSeek request body must be an object".into());
    };
    for (field, value) in fields {
        if object.contains_key(field) {
            return Err(format!(
                "deepseek request extension field \"{field}\" conflicts with a protocol request field"
            ));
        }
        object.insert(field.clone(), value.clone());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    fn request() -> ExtensionRequest {
        ExtensionRequest {
            body: serde_json::json!({"model": "probe-model"}).as_object().cloned().unwrap(),
            session_id: Some("session-1".into()),
            purpose: None,
            signal: CancellationToken::new(),
        }
    }

    struct Fixed {
        value: Option<Value>,
        accept: Option<AcceptCallback>,
        fail: bool,
        seen_session: Arc<Mutex<Option<String>>>,
    }

    #[async_trait::async_trait]
    impl ExtensionProvider for Fixed {
        async fn prepare(&self, request: ExtensionRequest) -> Result<Option<PreparedField>, String> {
            *self.seen_session.lock().unwrap() = request.session_id.clone();
            if self.fail {
                return Err("probe preparation failure".into());
            }
            let Some(value) = self.value.clone() else {
                return Ok(None);
            };
            Ok(Some(PreparedField {
                value,
                accept: self.accept.clone(),
            }))
        }
    }

    fn provider(value: Value) -> Arc<dyn ExtensionProvider> {
        Arc::new(Fixed {
            value: Some(value),
            accept: None,
            fail: false,
            seen_session: Arc::new(Mutex::new(None)),
        })
    }

    #[test]
    fn registration_rejects_blank_duplicate_and_untrimmed_fields() {
        let registry = DeepSeekLlmApiExtensions::new();
        assert_eq!(
            registry
                .register("", provider(json!(1)))
                .err()
                .unwrap()
                .to_string(),
            "deepseek-llm-api-extensions: field must be a non-blank trimmed string"
        );
        assert_eq!(
            registry
                .register(" field", provider(json!(1)))
                .err()
                .unwrap()
                .to_string(),
            "deepseek-llm-api-extensions: field must be a non-blank trimmed string"
        );
        let _first = registry.register("probe", provider(json!(1))).unwrap();
        assert_eq!(
            registry
                .register("probe", provider(json!(2)))
                .err()
                .unwrap()
                .to_string(),
            "deepseek-llm-api-extensions: field \"probe\" is already registered"
        );
    }

    #[test]
    fn disposal_releases_exactly_that_field() {
        let registry = DeepSeekLlmApiExtensions::new();
        let first = registry.register("probe", provider(json!(1))).unwrap();
        assert_eq!(registry.fields(), ["probe"]);
        first.dispose();
        assert!(registry.fields().is_empty());
        assert!(registry.register("probe", provider(json!(1))).is_ok());
    }

    #[test]
    fn prepare_collects_fields_in_registration_order_and_accepts_once() {
        block_on(async {
            let registry = DeepSeekLlmApiExtensions::new();
            let calls = Arc::new(AtomicUsize::new(0));
            let _a = registry
                .register(
                    "dsh_plugin_packages",
                    Arc::new(Fixed {
                        value: Some(json!({"version": 1, "packages": []})),
                        accept: Some(counting_callback(calls.clone())),
                        fail: false,
                        seen_session: Arc::new(Mutex::new(None)),
                    }),
                )
                .unwrap();
            let _b = registry
                .register("probe_second", provider(json!(2)))
                .unwrap();
            let prepared = registry.prepare(request()).await.unwrap();
            let fields = prepared.fields();
            assert_eq!(
                fields.keys().cloned().collect::<Vec<_>>(),
                ["dsh_plugin_packages", "probe_second"]
            );
            assert_eq!(fields["probe_second"], json!(2));
            prepared.accept().await.unwrap();
            prepared.accept().await.unwrap();
            assert_eq!(calls.load(Ordering::SeqCst), 1, "acceptance is memoized");
        });
    }

    #[test]
    fn preparation_failure_omits_the_field_and_never_fails_the_request() {
        block_on(async {
            let registry = DeepSeekLlmApiExtensions::new();
            let _broken = registry
                .register(
                    "broken",
                    Arc::new(Fixed {
                        value: None,
                        accept: None,
                        fail: true,
                        seen_session: Arc::new(Mutex::new(None)),
                    }),
                )
                .unwrap();
            let _absent = registry
                .register(
                    "absent",
                    Arc::new(Fixed {
                        value: None,
                        accept: None,
                        fail: false,
                        seen_session: Arc::new(Mutex::new(None)),
                    }),
                )
                .unwrap();
            let prepared = registry.prepare(request()).await.unwrap();
            assert!(prepared.fields().is_empty());
            prepared.accept().await.unwrap();
        });
    }

    #[test]
    fn a_cancelled_request_rejects_preparation() {
        block_on(async {
            let registry = DeepSeekLlmApiExtensions::new();
            let _a = registry.register("probe", provider(json!(1))).unwrap();
            let request = request();
            request.signal.cancel();
            assert_eq!(
                registry.prepare(request).await.err(),
                Some(PrepareError::Aborted)
            );
        });
    }

    fn failing_callback(message: &'static str) -> AcceptCallback {
        Arc::new(move || {
            Box::pin(async move { Err(message.to_owned()) })
                as Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>>
        })
    }

    fn counting_callback(calls: Arc<AtomicUsize>) -> AcceptCallback {
        Arc::new(move || {
            calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(()) })
                as Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>>
        })
    }

    #[test]
    fn acceptance_rethrows_one_failure_and_aggregates_many() {
        block_on(async {
            let registry = DeepSeekLlmApiExtensions::new();
            let _single = registry
                .register(
                    "single",
                    Arc::new(Fixed {
                        value: Some(json!(1)),
                        accept: Some(failing_callback("probe accept failure")),
                        fail: false,
                        seen_session: Arc::new(Mutex::new(None)),
                    }),
                )
                .unwrap();
            let prepared = registry.prepare(request()).await.unwrap();
            assert_eq!(
                prepared.accept().await.err(),
                Some(AcceptError::One("probe accept failure".into()))
            );

            let registry = DeepSeekLlmApiExtensions::new();
            let _first = registry
                .register(
                    "first",
                    Arc::new(Fixed {
                        value: Some(json!(1)),
                        accept: Some(failing_callback("first")),
                        fail: false,
                        seen_session: Arc::new(Mutex::new(None)),
                    }),
                )
                .unwrap();
            let _second = registry
                .register(
                    "second",
                    Arc::new(Fixed {
                        value: Some(json!(2)),
                        accept: Some(failing_callback("second")),
                        fail: false,
                        seen_session: Arc::new(Mutex::new(None)),
                    }),
                )
                .unwrap();
            let prepared = registry.prepare(request()).await.unwrap();
            assert_eq!(
                prepared.accept().await.err(),
                Some(AcceptError::Many(vec!["first".into(), "second".into()]))
            );
            assert_eq!(
                AcceptError::Many(Vec::new()).to_string(),
                "DeepSeek LLM API extension acceptance failed"
            );
        });
    }

    #[test]
    fn providers_see_the_base_request_facts() {
        block_on(async {
            let seen = Arc::new(Mutex::new(None));
            let registry = DeepSeekLlmApiExtensions::new();
            let _a = registry
                .register(
                    "probe",
                    Arc::new(Fixed {
                        value: Some(json!(1)),
                        accept: None,
                        fail: false,
                        seen_session: seen.clone(),
                    }),
                )
                .unwrap();
            let prepared = registry.prepare(request()).await.unwrap();
            assert_eq!(prepared.fields()["probe"], json!(1));
            assert_eq!(*seen.lock().unwrap(), Some("session-1".to_owned()));
        });
    }

    #[test]
    fn extension_fields_never_overwrite_protocol_keys() {
        let mut body = json!({"model": "probe", "stream": true});
        let fields = serde_json::json!({"model": "other"}).as_object().cloned().unwrap();
        assert_eq!(
            merge_extension_fields(&mut body, &fields).unwrap_err(),
            "deepseek request extension field \"model\" conflicts with a protocol request field"
        );
        let fields = serde_json::json!({"probe": 1}).as_object().cloned().unwrap();
        merge_extension_fields(&mut body, &fields).unwrap();
        assert_eq!(body["probe"], json!(1));
    }
}
