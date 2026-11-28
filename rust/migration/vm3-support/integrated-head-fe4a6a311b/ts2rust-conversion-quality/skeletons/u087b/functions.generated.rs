// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


// source: packages/llm/llm-deepseek/src/listing-cache.ts
pub async fn abandonable(task: (), signal: Option<AbortSignal>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing-cache.ts
impl ModelListingCache {
    pub fn new(dependencies: ListingCacheDependencies) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current(&self) -> ListingView {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn view(&self, settings: ListingSettings, signal: Option<AbortSignal>) -> ListingView {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invalidate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rescope(&self, scope: Option<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start(&self, settings: ListingSettings, headers: Readonly<std::collections::HashMap<String, String>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn notify(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn schedule(&self, settings: ListingSettings) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn refresh(&self, previous: ListingSettings) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/llm/llm-deepseek/src/listing-config.ts
pub fn resolve_listing_timing(options: ModelListingOptions, owner: String) -> ListingTiming {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn model_listing_url(base_url: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn fields_of(value: serde_json::Value) -> Option<Fields> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn known_modalities(value: serde_json::Value) -> Option<Vec<ModelModality>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn capacity(value: serde_json::Value) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn requirement_of(entry: Fields) -> ClientRequirement {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn badge_text(value: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn localized_badge_text(value: serde_json::Value) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn optional_fields(value: serde_json::Value) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn badge_of(entry: Fields) -> Option<ListedBadge> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn capabilities_of(entry: Fields) -> ListedCapabilities {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub fn parse_model_listing(body: serde_json::Value) -> ModelListing {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/listing.ts
pub async fn request_model_listing(url: String, headers: Readonly<std::collections::HashMap<String, String>>, signal: AbortSignal) -> ModelListing {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/messages-api.ts
pub fn messages_api_root(base_url: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/model-info.ts
pub fn catalog_model_info(provider: String, model: DeepSeekCatalogModel, badge: Option<LlmModelBadge>) -> LlmModelInfo {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/model-info.ts
pub fn model_info(connection: DeepSeekConnectionOptions, provider: String, model: String) -> LlmResolvedModelInfo {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/replay.ts
pub fn object(value: serde_json::Value, code: BuiltinLlmFailureCode) -> std::collections::HashMap<String, serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/replay.ts
pub fn replay_state(model: String, blocks: Vec<ReplayBlock>) -> ReplayEnvelope {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/replay.ts
pub fn read_replay(message: Message, model: String, on_degrade: Option<serde_json::Value>) -> Option<Vec<ReplayBlock>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/replay.ts
pub fn validate_replay(message: Message, model: String) -> Option<Vec<ReplayBlock>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-extensions.ts
pub async fn prepare_request_extensions(body: serde_json::Value, options: Omit<DeepSeekLlmApiExtensionRequest, String>, prepare: serde_json::Value, on_omitted: serde_json::Value, on_unaccepted: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-files.ts
impl FileResolutionFailure {
    pub fn new(cause: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/llm/llm-deepseek/src/request-files.ts
pub fn provider_rejected_normalized_image(detail: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-files.ts
pub fn provider_rejected_file_id(detail: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-files.ts
pub fn detail_names_file_id(detail: String, file_id: DeepSeekFileId) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-files.ts
pub fn stale_mappings(files: Vec<UsedRequestFile>, detail: String) -> Vec<UsedRequestFile> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-files.ts
pub fn normalized_image_facts(file: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-files.ts
pub fn normalized_image_diagnostic(files: Vec<UsedRequestFile>, provider_message: String, provider_detail: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-files.ts
impl RequestFiles {
    pub fn new(files: DeepSeekFileStore, connection: DeepSeekFileConnection, policy: DeepSeekFilePolicy, signal: AbortSignal, activity: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin_attempt(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve_all(&self, versions: std::collections::HashMap<AttachmentId, RequestImageAttachment>) -> std::collections::HashMap<AttachmentId, DeepSeekFileId> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn record(&self, version: RequestImageAttachment, file_id: DeepSeekFileId, location: ImageWireLocation) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn retry(&self, detail: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn error_message(&self, status: f64, message: String, detail: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/llm/llm-deepseek/src/request-pricing.ts
pub fn resolve_request_image_target_bytes(model: DeepSeekCatalogModel) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-pricing.ts
pub fn resolve_request_image_target(model: DeepSeekCatalogModel, source: Pick<ImageAttachmentRef, String>) -> ImageRequestTarget {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-pricing.ts
pub fn text_only_price(block: ImageBlock) -> LlmImageRequestPrice {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/request-pricing.ts
pub fn deep_seek_image_request_pricing(connection: DeepSeekConnectionOptions, model: String, resolve_access: Option<ImageAttachmentAccessResolver>) -> LlmImageRequestPricing {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/serialize.ts
pub fn unsupported(r#type: String) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/serialize.ts
pub fn tool_input(raw: String) -> std::collections::HashMap<String, serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/serialize.ts
pub fn assistant(message: Message, model: String, on_replay_degrade: Option<serde_json::Value>) -> Vec<WireBlock> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/serialize.ts
pub fn serialize(options: GenerateOptions<String>, connection: Connection, history: Vec<RequestMessage>, images: std::collections::HashMap<serde_json::Value, RequestImageAttachment>, access: ImageAttachmentAccessResolver, on_replay_degrade: Option<serde_json::Value>, file_ids: Option<std::collections::HashMap<serde_json::Value, DeepSeekFileId>>) -> WireRequest {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/sse.ts
pub async fn parse_sse(body: ReadableStream<BufferSource>, activity: serde_json::Value) -> AsyncGenerator<std::collections::HashMap<String, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/translate.ts
pub fn string(value: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/translate.ts
pub fn malformed(detail: String) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/translate.ts
pub fn index_of(event: std::collections::HashMap<String, serde_json::Value>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/translate.ts
pub fn update_usage(usage: TokenUsage, raw: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/translate.ts
pub fn start_block(event: std::collections::HashMap<String, serde_json::Value>, index: f64) -> Block {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/translate.ts
pub fn delta_chunk(block: Block, raw: serde_json::Value) -> Option<StreamChunk> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/translate.ts
pub fn refusal(details: serde_json::Value) -> LlmError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/translate.ts
pub fn stop_reason(raw: serde_json::Value) -> FinishReason {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/translate.ts
pub async fn translate(events: AsyncIterable<std::collections::HashMap<String, serde_json::Value>>, model: String) -> AsyncGenerator<StreamChunk> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/transport.ts
pub fn provider_error_detail(raw: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/transport.ts
pub fn retry_after_ms(headers: Option<Headers>) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/transport.ts
pub fn provider_error(raw: serde_json::Value, status: Option<f64>, headers: Option<Headers>) -> LlmError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/upload-index.ts
impl InvalidUploadIndexError {

}


// source: packages/llm/llm-deepseek/src/upload-index.ts
pub fn deep_seek_file_scope(base_url: String, credentials: String) -> DeepSeekFileScopeType {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/upload-index.ts
pub fn absent(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/upload-index.ts
pub fn parse_record(value: serde_json::Value) -> DeepSeekUploadRecord {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/upload-index.ts
pub fn parse_index(text: String) -> StoredIndex {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/upload-index.ts
pub fn reusable(record: DeepSeekUploadRecord, now: f64, refresh_margin_ms: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/llm/llm-deepseek/src/upload-index.ts
impl DeepSeekUploadIndex {
    pub fn new(path: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn load(&self, signal: Option<AbortSignal>) -> StoredIndex {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn save(&self, index: StoredIndex) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn get(&self, scope: DeepSeekFileScopeType, variant_id: ImageVariantIdType, now: f64, refresh_margin_ms: f64, signal: Option<AbortSignal>) -> Option<DeepSeekUploadRecord> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn commit(&self, candidate: DeepSeekUploadRecord, now: f64, refresh_margin_ms: f64) -> UploadIndexCommit {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn remove(&self, scope: DeepSeekFileScopeType, generations: Vec<Pick<DeepSeekUploadRecord, String>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn clear(&self, scope: DeepSeekFileScopeType) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}

