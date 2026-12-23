//! DeepSeek catalog, connection, and request-local facade types.
//!
//! The TypeScript implementation references the attachment store, anonymous identity,
//! and DeepSeek Files store through service interfaces. Those cross-lane services are
//! still being ported, so this module keeps the exact data shapes and narrow traits
//! the DeepSeek behavior needs without depending on unfinished owners.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use dsh_llm_llm::units::u085a::{
    ImageAttachmentRef, ModelModality, ResolvedRetryPolicy, ToolUpdate,
};

/// Attachment identity is owned by the attachment plane and re-exported through
/// the LLM vocabulary, matching the oracle's `@deepseek-ai/dsh-attachment/types`
/// import in `file-id.ts`/`upload-index.ts`.
pub use dsh_llm_llm::units::u085a::{AttachmentId, ImageVariantId};

/// Opaque identifier returned by the DeepSeek Files API, branded after wire
/// validation exactly as `DeepSeekFileId` in the oracle's `file-id.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DeepSeekFileId(String);

impl DeepSeekFileId {
    /// Brand a provider-returned file identifier after wire validation.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl std::fmt::Display for DeepSeekFileId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for DeepSeekFileId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq<str> for DeepSeekFileId {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

/// Non-secret digest identifying one endpoint and API-key file namespace,
/// branded as `DeepSeekFileScope` in the oracle's `file-id.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DeepSeekFileScope(String);

impl DeepSeekFileScope {
    /// Brand a locally derived namespace digest.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl std::fmt::Display for DeepSeekFileScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for DeepSeekFileScope {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq<str> for DeepSeekFileScope {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

pub type AnonymousUserId = String;

pub type BoxFutureSend<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;
pub type Headers = BTreeMap<String, String>;

/// Exact request-image transformation identity and normalized facts used by
/// Files diagnostics. `data_base64` is already encoded because request
/// serialization is the only byte-plane consumer owned by this unit.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RequestImageVersion {
    pub variant_id: ImageVariantId,
    pub attachment: ImageAttachmentRef,
    pub data_base64: String,
    pub media_type: String,
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
}

/// Execution-world access to immutable normalized image bytes.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImageAttachmentAccess {
    pub readonly_path: String,
}

pub type ImageAttachmentAccessResolver =
    Arc<dyn Fn(&ImageAttachmentRef) -> Option<ImageAttachmentAccess> + Send + Sync>;

/// One optional model entry advertised by a direct-fetch adapter.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeepSeekCatalogModel {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_modalities: Option<Vec<ModelModality>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_pixel_budget: Option<ImagePixelBudget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_target_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_prompt_update: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_update: Option<ToolUpdate>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum ImagePixelBudget {
    Pixels(u64),
    Low(ImagePixelBudgetLow),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ImagePixelBudgetLow {
    #[serde(rename = "low")]
    Low,
}

/// Adapter-level request defaults from plugin configuration.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RequestDefaults {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", rename = "reasoningEffort")]
    pub reasoning_effort: Option<String>,
}

/// Expiry, refresh, and bounded-recovery policy of the Files store.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeepSeekFilePolicy {
    pub expires_after_seconds: u64,
    pub refresh_margin_seconds: u64,
    pub quota_cleanup_batch: u64,
    pub upload_concurrency: usize,
    pub upload_timeout_ms: u64,
    pub upload_max_retries: u32,
    pub upload_retry_delay_ms: u64,
}

/// Validated connection facts for one operation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeepSeekConnectionOptions {
    #[serde(rename = "baseURL")]
    pub base_url: String,
    pub defaults: RequestDefaults,
    pub max_tokens: u64,
    pub default_context_window: u64,
    pub models: Vec<DeepSeekCatalogModel>,
    pub stream_idle_timeout_ms: u64,
    pub max_request_files_bytes: u64,
    pub max_inline_request_image_bytes: u64,
    pub max_images_per_request: u64,
    pub image_offload_byte_quantum: u64,
    pub inline_image_offload_byte_quantum: u64,
    pub image_offload_count_quantum: u64,
    pub files_api_timeout_ms: u64,
    pub file_policy: DeepSeekFilePolicy,
    pub retry_policy: ResolvedRetryPolicy,
}

/// Authentication released for one request and its file operations.
///
/// `on_request_error` mirrors the oracle's `DeepSeekAuthorization`-derived
/// callback: it maps one terminal request failure to the failure the consumer
/// reports, or returns it unchanged. The error plane is the legacy `u085a`
/// [`LlmError`](dsh_llm_llm::units::u085a::LlmError) the adapter streams in.
#[derive(Clone)]
pub struct DeepSeekRequestAuth {
    pub headers: Headers,
    pub revoked: Option<CancellationToken>,
    pub on_request_error: Option<
        Arc<
            dyn Fn(
                    dsh_llm_llm::units::u085a::LlmError,
                ) -> BoxFutureSend<dsh_llm_llm::units::u085a::LlmError>
                + Send
                + Sync,
        >,
    >,
}

/// Connection facts needed by file operations.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeepSeekFileConnection {
    #[serde(rename = "baseURL")]
    pub base_url: String,
    pub headers: Headers,
}

/// Result of one file-id resolution.
#[derive(Clone, Debug, PartialEq)]
pub struct DeepSeekFileReference {
    pub record: crate::units::u087b::upload_index::DeepSeekUploadRecord,
    pub uploaded: bool,
}

/// Timeout/backoff decision shared by cache misses in one model request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileRequestBackoff {
    /// `None` before the first cache miss, `Some(None)` once uploads are admitted,
    /// and `Some(Some(reason))` while timeout backoff skips them.
    pub skipped_after: Option<Option<String>>,
}

/// Narrow facade of the process-wide DeepSeek Files store consumed by request-files.
/// The owning file-store unit can implement this trait without this unit depending
/// on its transport and quota recovery internals.
#[async_trait]
pub trait DeepSeekFileStoreFacade: Send + Sync {
    async fn ensure_uploaded(
        &self,
        version: RequestImageVersion,
        connection: DeepSeekFileConnection,
        policy: DeepSeekFilePolicy,
        signal: CancellationToken,
        backoff: Arc<tokio::sync::Mutex<FileRequestBackoff>>,
    ) -> Result<DeepSeekFileReference, Box<dyn std::error::Error + Send + Sync>>;

    async fn invalidate(
        &self,
        generations: Vec<(ImageVariantId, DeepSeekFileId)>,
        connection: DeepSeekFileConnection,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
}

/// Immutable request object passed to extension contributors.
#[derive(Clone, Debug)]
pub struct DeepSeekLlmApiExtensionRequest {
    pub revoked: Option<CancellationToken>,
    /// Derived from the final native transport, never from a model or provider name.
    pub session_log_allowed: bool,
    /// Host of the outgoing request.
    pub hostname: String,
    pub body: Arc<Value>,
    pub provider: String,
    pub model: String,
    pub purpose: Option<String>,
    pub session_id: Option<String>,
    pub signal: Option<CancellationToken>,
}

impl DeepSeekLlmApiExtensionRequest {
    pub fn cancelled(&self) -> bool {
        self.signal.as_ref().is_some_and(CancellationToken::is_cancelled)
            || self.revoked.as_ref().is_some_and(CancellationToken::is_cancelled)
    }
}

/// The transport rechecks a log's live permit after serializing the body.
#[derive(Clone)]
pub struct PreparedDeepSeekLlmApiExtensions {
    pub log_permit: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    pub fields: Map<String, Value>,
    pub accept: Arc<dyn Fn() -> BoxFutureSend<Result<(), String>> + Send + Sync>,
}

pub type PrepareExtensions = Arc<
    dyn Fn(
            DeepSeekLlmApiExtensionRequest,
        ) -> BoxFutureSend<Result<PreparedDeepSeekLlmApiExtensions, String>>
        + Send
        + Sync,
>;

/// Fields of the plugins in the JavaScript worker, found through the services of
/// the route that sends the request. A failure leaves them out.
pub type PreparePluginExtensions = Arc<
    dyn Fn(
            dsh_cordis::WeakServices,
            DeepSeekLlmApiExtensionRequest,
        ) -> BoxFutureSend<PreparedDeepSeekLlmApiExtensions>
        + Send
        + Sync,
>;

/// Shared slot through which a contributor (the session-log upload) supplies
/// request-body extensions to every DeepSeek route adapter, beside those of the
/// worker's plugins. Providers read the slot per request, so contributor and
/// route plugins may activate in any order.
#[derive(Default)]
pub struct RequestExtensionsHub {
    prepare: std::sync::RwLock<Option<PrepareExtensions>>,
    plugins: Option<PreparePluginExtensions>,
}

impl RequestExtensionsHub {
    /// A hub with no contributor.
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// A hub that also asks the worker's plugins.
    pub fn with_plugins(plugins: PreparePluginExtensions) -> Arc<Self> {
        Arc::new(Self { plugins: Some(plugins), ..Self::default() })
    }

    /// Install or clear the contributor.
    pub fn set(&self, prepare: Option<PrepareExtensions>) {
        *self.prepare.write().expect("extensions hub poisoned") = prepare;
    }

    /// A late activation disposer may not clear a replacement contributor.
    pub fn clear_if_current(&self, owner: &PrepareExtensions) {
        let mut slot = self.prepare.write().expect("extensions hub poisoned");
        if slot.as_ref().is_some_and(|current| Arc::ptr_eq(current, owner)) {
            *slot = None;
        }
    }

    /// Preparation hook for route adapters: the fields of the current
    /// contributor and of the plugins `services` reaches.
    pub fn prepare_fn(self: &Arc<Self>, services: dsh_cordis::WeakServices) -> PrepareExtensions {
        let hub = self.clone();
        Arc::new(move |request| {
            let current = hub.prepare.read().expect("extensions hub poisoned").clone();
            let plugins = hub.plugins.clone().map(|plugins| plugins(services.clone(), request.clone()));
            Box::pin(async move {
                let native = async {
                    match current {
                        Some(prepare) => prepare(request).await,
                        None => Ok(PreparedDeepSeekLlmApiExtensions::empty()),
                    }
                };
                let plugins = async {
                    match plugins {
                        Some(plugins) => plugins.await,
                        None => PreparedDeepSeekLlmApiExtensions::empty(),
                    }
                };
                let (native, plugins) = futures::join!(native, plugins);
                Ok(native?.joined(plugins))
            })
        })
    }
}

impl PreparedDeepSeekLlmApiExtensions {
    /// No field and nothing to accept.
    pub fn empty() -> Self {
        Self { log_permit: None, fields: Map::new(), accept: Arc::new(|| Box::pin(async { Ok(()) })) }
    }

    /// Both sets of fields, accepted together. The session log has its own
    /// rules for where it may go, so a plugin's field cannot take its name.
    fn joined(mut self, plugins: Self) -> Self {
        for (field, value) in plugins.fields {
            if field != "dsh_session_log" {
                self.fields.entry(field).or_insert(value);
            }
        }
        let (native, plugins) = (self.accept, plugins.accept);
        self.accept = Arc::new(move || {
            let both = (native(), plugins());
            Box::pin(async move {
                let (native, plugins) = futures::join!(both.0, both.1);
                native.and(plugins)
            })
        });
        self
    }
}

#[cfg(test)]
#[test]
fn stale_extension_disposer_keeps_replacement_installed() {
    let hub = RequestExtensionsHub::new();
    let old: PrepareExtensions = Arc::new(|_| panic!("unused contributor"));
    let current: PrepareExtensions = Arc::new(|_| panic!("unused replacement"));
    hub.set(Some(old.clone()));
    hub.set(Some(current.clone()));
    hub.clear_if_current(&old);
    assert!(Arc::ptr_eq(hub.prepare.read().unwrap().as_ref().unwrap(), &current));
    hub.clear_if_current(&current);
    assert!(hub.prepare.read().unwrap().is_none());
}

/// Operation-local hooks of the adapter. This mirrors the TypeScript shape while
/// keeping service lookup types narrow until their owning lanes land.
#[derive(Clone, Default)]
pub struct DeepSeekAdapterOptions {
    pub on_replay_degrade: Option<Arc<dyn Fn(String, String, String) + Send + Sync>>,
    pub on_extensions_omitted:
        Option<Arc<dyn Fn(String, String, Vec<String>, String) + Send + Sync>>,
    pub on_extensions_unaccepted: Option<Arc<dyn Fn(String, String, String) + Send + Sync>>,
    pub provider_name: Option<String>,
    pub prepare_extensions: Option<PrepareExtensions>,
}
