// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/llm/llm-deepseek/src/listing-cache.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ListingCacheDependencies {
    pub settings: Option<serde_json::Value>,
    pub credential: serde_json::Value,
    pub load: serde_json::Value,
    pub now: serde_json::Value,
    pub info: serde_json::Value,
    pub warn: serde_json::Value,
    pub changed: serde_json::Value,
}


// source: packages/llm/llm-deepseek/src/listing-cache.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ListingView {
    pub authenticated: bool,
    pub listing: Option<ModelListing>,
}


// source: packages/llm/llm-deepseek/src/listing-cache.ts
#[derive(Clone, Debug, Default)]
pub struct ModelListingCache {
    pub scope: Option<String>,
    pub listing: Option<ModelListing>,
    pub settled_at: Option<f64>,
    pub inflight: (),
    pub request: Option<AbortController>,
    pub generation: serde_json::Value,
    pub failing: serde_json::Value,
    pub closed: serde_json::Value,
    pub timer: Option<ReturnType<serde_json::Value>>,
    pub pending: serde_json::Value,
}


// source: packages/llm/llm-deepseek/src/listing-config.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelListingConfig {
    #[serde(rename = "modelsTimeoutMs")]
    pub models_timeout_ms: Volatile<f64>,
    #[serde(rename = "modelsMaxAgeMs")]
    pub models_max_age_ms: Volatile<f64>,
}


// source: packages/llm/llm-deepseek/src/listing-config.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelListingOptions {
    #[serde(rename = "modelsTimeoutMs")]
    pub models_timeout_ms: Option<f64>,
    #[serde(rename = "modelsMaxAgeMs")]
    pub models_max_age_ms: Option<f64>,
}


// source: packages/llm/llm-deepseek/src/listing-config.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ListingTiming {
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: f64,
    #[serde(rename = "maxAgeMs")]
    pub max_age_ms: f64,
}


// source: packages/llm/llm-deepseek/src/listing-config.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ListingSettings {
    pub url: String,
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub type ClientRequirement = serde_json::Value;


// source: packages/llm/llm-deepseek/src/listing.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ListedFacts {
    #[serde(rename = "inputModalities")]
    pub input_modalities: Vec<ModelModality>,
    #[serde(rename = "contextWindow")]
    pub context_window: Option<f64>,
    #[serde(rename = "maxOutputTokens")]
    pub max_output_tokens: Option<f64>,
    #[serde(rename = "systemPromptUpdate")]
    pub system_prompt_update: Option<String>,
    #[serde(rename = "toolUpdate")]
    pub tool_update: Option<String>,
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub type ListedBadge = serde_json::Value;


// source: packages/llm/llm-deepseek/src/listing.ts
pub type ListedCapabilities = serde_json::Value;


// source: packages/llm/llm-deepseek/src/listing.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ListingEntry {
    pub id: String,
    pub name: Option<String>,
    pub requirement: ClientRequirement,
    pub capabilities: ListedCapabilities,
    pub badge: Option<ListedBadge>,
}


// source: packages/llm/llm-deepseek/src/listing.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelListing {
    pub entries: Vec<ListingEntry>,
    pub skipped: f64,
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub type Fields = Readonly<std::collections::HashMap<String, serde_json::Value>>;


// source: packages/llm/llm-deepseek/src/replay.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReplayBlock {
    pub r#type: String,
    pub signature: Option<String>,
}


// source: packages/llm/llm-deepseek/src/request-files.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ImageWireLocation {
    pub message: f64,
    pub image: f64,
}


// source: packages/llm/llm-deepseek/src/request-files.ts
#[derive(Clone, Debug, Default)]
pub struct FileResolutionFailure {

}


// source: packages/llm/llm-deepseek/src/request-files.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UsedRequestFile {
    pub version: RequestImageAttachment,
    #[serde(rename = "fileId")]
    pub file_id: DeepSeekFileId,
    pub location: ImageWireLocation,
}


// source: packages/llm/llm-deepseek/src/request-files.ts
#[derive(Clone, Debug, Default)]
pub struct RequestFiles {
    pub used: Vec<UsedRequestFile>,
    pub retried: serde_json::Value,
    pub backoff: FileRequestBackoff,
}


// source: packages/llm/llm-deepseek/src/translate.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Block {
    pub index: f64,
    pub content: Extract<ContentBlock, serde_json::Value>,
    pub replay: ReplayBlock,
    pub closed: bool,
    pub json: String,
}


// source: packages/llm/llm-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekCatalogModel {
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    #[serde(rename = "contextWindow")]
    pub context_window: Option<f64>,
    #[serde(rename = "maxTokens")]
    pub max_tokens: Option<f64>,
    #[serde(rename = "inputModalities")]
    pub input_modalities: Option<Vec<ModelModality>>,
    #[serde(rename = "imagePixelBudget")]
    pub image_pixel_budget: Option<serde_json::Value>,
    #[serde(rename = "imageTargetBytes")]
    pub image_target_bytes: Option<f64>,
    #[serde(rename = "systemPromptUpdate")]
    pub system_prompt_update: Option<SystemPromptUpdate>,
    #[serde(rename = "toolUpdate")]
    pub tool_update: Option<ToolUpdate>,
}


// source: packages/llm/llm-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekConnectionOptions {
    #[serde(rename = "baseURL")]
    pub base_url: String,
    pub defaults: RequestDefaults,
    #[serde(rename = "maxTokens")]
    pub max_tokens: f64,
    #[serde(rename = "defaultContextWindow")]
    pub default_context_window: f64,
    pub models: Vec<DeepSeekCatalogModel>,
    #[serde(rename = "streamIdleTimeoutMs")]
    pub stream_idle_timeout_ms: f64,
    #[serde(rename = "maxRequestFilesBytes")]
    pub max_request_files_bytes: f64,
    #[serde(rename = "maxInlineRequestImageBytes")]
    pub max_inline_request_image_bytes: f64,
    #[serde(rename = "maxImagesPerRequest")]
    pub max_images_per_request: f64,
    #[serde(rename = "imageOffloadByteQuantum")]
    pub image_offload_byte_quantum: f64,
    #[serde(rename = "inlineImageOffloadByteQuantum")]
    pub inline_image_offload_byte_quantum: f64,
    #[serde(rename = "imageOffloadCountQuantum")]
    pub image_offload_count_quantum: f64,
    #[serde(rename = "filesApiTimeoutMs")]
    pub files_api_timeout_ms: f64,
    #[serde(rename = "filePolicy")]
    pub file_policy: DeepSeekFilePolicy,
    #[serde(rename = "retryPolicy")]
    pub retry_policy: ResolvedRetryPolicy,
}


// source: packages/llm/llm-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekRequestAuth {
    pub headers: Readonly<std::collections::HashMap<String, String>>,
    pub revoked: Option<AbortSignal>,
    #[serde(rename = "onRequestError")]
    pub on_request_error: Option<serde_json::Value>,
}


// source: packages/llm/llm-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekAdapterOptions<Connection> {
    #[serde(rename = "onReplayDegrade")]
    pub on_replay_degrade: Option<serde_json::Value>,
    #[serde(rename = "onExtensionsOmitted")]
    pub on_extensions_omitted: Option<serde_json::Value>,
    #[serde(rename = "onExtensionsUnaccepted")]
    pub on_extensions_unaccepted: Option<serde_json::Value>,
    #[serde(rename = "providerName")]
    pub provider_name: Option<String>,
    #[serde(rename = "discoverModels")]
    pub discover_models: Option<serde_json::Value>,
    pub options: serde_json::Value,
    pub connect: Option<serde_json::Value>,
    pub admit: Option<serde_json::Value>,
    #[serde(rename = "resolveAuth")]
    pub resolve_auth: serde_json::Value,
    #[serde(rename = "missingCredential")]
    pub missing_credential: Option<serde_json::Value>,
    #[serde(rename = "resolveUserId")]
    pub resolve_user_id: serde_json::Value,
    #[serde(rename = "resolveAttachments")]
    pub resolve_attachments: Option<serde_json::Value>,
    #[serde(rename = "resolveImageAccess")]
    pub resolve_image_access: Option<serde_json::Value>,
    #[serde(rename = "resolveFiles")]
    pub resolve_files: Option<serde_json::Value>,
    #[serde(rename = "prepareExtensions")]
    pub prepare_extensions: serde_json::Value,
}


// source: packages/llm/llm-deepseek/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RequestDefaults {
    pub thinking: Option<String>,
    #[serde(rename = "reasoningEffort")]
    pub reasoning_effort: Option<String>,
}


// source: packages/llm/llm-deepseek/src/upload-index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DeepSeekUploadRecord {
    pub scope: DeepSeekFileScopeType,
    #[serde(rename = "attachmentId")]
    pub attachment_id: AttachmentId,
    #[serde(rename = "variantId")]
    pub variant_id: ImageVariantIdType,
    #[serde(rename = "fileId")]
    pub file_id: DeepSeekFileIdType,
    pub bytes: f64,
    #[serde(rename = "createdAt")]
    pub created_at: f64,
    #[serde(rename = "expiresAt")]
    pub expires_at: f64,
}


// source: packages/llm/llm-deepseek/src/upload-index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StoredIndex {
    #[serde(rename = "formatVersion")]
    pub format_version: f64,
    pub records: Vec<DeepSeekUploadRecord>,
}


// source: packages/llm/llm-deepseek/src/upload-index.ts
#[derive(Clone, Debug, Default)]
pub struct InvalidUploadIndexError {

}


// source: packages/llm/llm-deepseek/src/upload-index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UploadIndexCommit {
    pub record: DeepSeekUploadRecord,
    pub accepted: bool,
}


// source: packages/llm/llm-deepseek/src/upload-index.ts
#[derive(Clone, Debug, Default)]
pub struct DeepSeekUploadIndex {
    pub path: String,
}


// source: packages/llm/llm-deepseek/src/wire-types.ts
pub type WireInput = serde_json::Value;


// source: packages/llm/llm-deepseek/src/wire-types.ts
pub type WireBlock = serde_json::Value;


// source: packages/llm/llm-deepseek/src/wire-types.ts
pub type WireMessage = serde_json::Value;


// source: packages/llm/llm-deepseek/src/wire-types.ts
pub type WireRequest = serde_json::Value;

