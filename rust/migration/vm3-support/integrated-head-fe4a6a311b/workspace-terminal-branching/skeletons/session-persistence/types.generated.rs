// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/session/session-persistence/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPersistenceSnapshot {
    pub header: SessionHeader,
    #[serde(rename = "formatStatus")]
    pub format_status: Option<String>,
    pub revision: SessionPersistenceRevision,
    #[serde(rename = "eventCount")]
    pub event_count: Option<f64>,
    #[serde(rename = "sizeBytes")]
    pub size_bytes: Option<f64>,
    pub location: Option<SessionLocation>,
}


// source: packages/session/session-persistence/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPersistenceCreateOptions {
    pub signal: Option<AbortSignal>,
    #[serde(rename = "inheritedEventCount")]
    pub inherited_event_count: Option<SessionLogOffset>,
    #[serde(rename = "parentSource")]
    pub parent_source: Option<serde_json::Value>,
}


// source: packages/session/session-persistence/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionStorageMetadata {
    pub meta: SessionHeader,
    #[serde(rename = "inheritedEventCount")]
    pub inherited_event_count: SessionLogOffset,
}


// source: packages/session/session-persistence/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionInspection {
    pub events: Vec<SessionEvent>,
}


// source: packages/session/session-persistence/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPersistenceOpenOptions {
    pub signal: Option<AbortSignal>,
}


// source: packages/session/session-persistence/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPersistenceStatOptions {
    pub signal: Option<AbortSignal>,
}


// source: packages/session/session-persistence/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPersistenceListOptions {
    pub signal: Option<AbortSignal>,
}


// source: packages/session/session-persistence/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SessionPersistence {
    pub identity: Symbol,
}


// source: packages/session/session-persistence/src/handle.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SessionAccess {
    #[serde(rename = "read")]
    Read,
    #[serde(rename = "write")]
    Write,
}


// source: packages/session/session-persistence/src/handle.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionHandleReadOptions {
    pub signal: Option<AbortSignal>,
}


// source: packages/session/session-persistence/src/handle.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionHandleReadResult {
    #[serde(rename = "eventState")]
    pub event_state: SessionSeedEventState,
    pub events: Vec<SessionEvent>,
}


// source: packages/session/session-persistence/src/handle.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionHandleAppendOptions {
    pub signal: Option<AbortSignal>,
}


// source: packages/session/session-persistence/src/handle.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionHandleFlushOptions {
    pub signal: Option<AbortSignal>,
}


// source: packages/session/session-persistence/src/handle.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionHandle {
    pub id: SessionId,
    pub header: SessionHeader,
    #[serde(rename = "inheritedEventCount")]
    pub inherited_event_count: SessionLogOffset,
    pub access: SessionAccess,
}

// omitted interface member MethodSignature read
// omitted interface member MethodSignature append
// omitted interface member MethodSignature flush
// omitted interface member MethodSignature close


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LegacySessionSnapshot {
    pub header: SessionHeader,
    #[serde(rename = "inheritedEventCount")]
    pub inherited_event_count: SessionLogOffsetType,
    pub events: Vec<SessionEvent>,
}


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PreparedLegacySession {

}

// omitted interface member MethodSignature commit


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub root: String,
    pub compression: Option<JsonlCompression>,
    #[serde(rename = "listConcurrency")]
    pub list_concurrency: Option<f64>,
}


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GenerationHeader {
    pub header: SessionHeader,
    #[serde(rename = "formatStatus")]
    pub format_status: NonNullable<serde_json::Value>,
}


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FrozenStoredEvents {
    #[serde(rename = "eventState")]
    pub event_state: String,
}


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StoredLogBase {
    pub meta: SessionHeader,
    #[serde(rename = "tornTruncateTo")]
    pub torn_truncate_to: Option<f64>,
    #[serde(rename = "recoveredTail")]
    pub recovered_tail: Vec<SessionEvent>,
    #[serde(rename = "inheritedEventCount")]
    pub inherited_event_count: SessionLogOffsetType,
    pub revision: PersistenceRevision,
}


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CurrentStoredLog {
    pub status: String,
}


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PreparedStoredLog {
    pub status: String,
    #[serde(rename = "validateRelatedSources")]
    pub validate_related_sources: serde_json::Value,
    pub publication: serde_json::Value,
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub type StoredLog = serde_json::Value;


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResolvedJsonlGeneration {
    #[serde(rename = "sourcePath")]
    pub source_path: String,
    #[serde(rename = "sourceVersion")]
    pub source_version: f64,
    #[serde(rename = "currentPath")]
    pub current_path: String,
}


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ListedHeader {
    pub revision: PersistenceRevision,
    pub metadata: Option<GenerationHeader>,
}


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MigrationPreparation {
    #[serde(rename = "sourcePath")]
    pub source_path: String,
    #[serde(rename = "sourceRevision")]
    pub source_revision: PersistenceRevision,
    pub controller: AbortController,
    pub promise: PreparedStoredLog,
    pub settled: bool,
    pub waiters: f64,
}


// source: packages/session/session-persistence-jsonl/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct JsonlSessionPersistence {
    pub root: String,
    pub compression: JsonlCompression,
    pub list_limit: LimitFunction,
    pub root_encoding_check: (),
    pub generation_format: Omit<JsonlGenerationFormatAdapter, String>,
    pub cold_log_memo: serde_json::Value,
    pub listed_headers: serde_json::Value,
    pub migration_preparations: serde_json::Value,
}


// source: packages/session/session-persistence-jsonl/src/storage.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct JsonlHandleStorage {

}

// omitted interface member MethodSignature persistBatch
// omitted interface member MethodSignature persistHeader
// omitted interface member MethodSignature truncateTornTail
// omitted interface member MethodSignature resolveCurrentLog
// omitted interface member MethodSignature readStoredLog
// omitted interface member MethodSignature hasPendingSession
// omitted interface member MethodSignature acquireWriteLease
// omitted interface member MethodSignature releaseHandle


// source: packages/session/session-persistence-jsonl/src/storage.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StorageHandleState {
    pub cursor: f64,
    pub materialized: bool,
    #[serde(rename = "tornTruncateTo")]
    pub torn_truncate_to: Option<f64>,
    #[serde(rename = "recoveredTail")]
    pub recovered_tail: Option<Vec<SessionEvent>>,
    #[serde(rename = "inheritedEventCount")]
    pub inherited_event_count: SessionLogOffset,
    pub primed: Option<SessionHandleReadResult>,
}


// source: packages/session/session-persistence-jsonl/src/storage.ts
#[derive(Clone, Debug, Default)]
pub struct JsonlSessionHandle {
    pub chain: serde_json::Value,
    pub closing: (),
    pub observed_length: serde_json::Value,
    pub buffered: Vec<SessionEvent>,
    pub batch_timer: Option<ReturnType<serde_json::Value>>,
    pub drain_paused: serde_json::Value,
    pub draining: (),
}


// source: packages/session/session-persistence-jsonl/src/storage.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingSession {
    pub header: SessionHeader,
    pub revision: SessionPersistenceRevision,
    #[serde(rename = "inheritedEventCount")]
    pub inherited_event_count: SessionLogOffset,
}


// source: packages/session/session-persistence-jsonl/src/storage.ts
#[derive(Clone, Debug, Default)]
pub struct JsonlBackendTracker {
    pub open_handles: serde_json::Value,
    pub writers: serde_json::Value,
    pub pending: serde_json::Value,
    pub counter: serde_json::Value,
}


// source: packages/session/session-persistence-sqlite/src/persistence.ts
#[derive(Clone, Debug, Default)]
pub struct SqliteSessionPersistence {
    pub directory: String,
    pub sqlite: SqliteStore,
    pub migration: LegacySessionMigration,
    pub root_path: String,
    pub jsonl: JsonlBackend,
    pub list_limit: LimitFunction,
    pub published_routes: serde_json::Value,
}


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
pub type SegmentId = String;


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingAppend {
    pub header: SessionHeader,
    pub batch: Vec<SessionEvent>,
    pub frames: Vec<EncodedFrame>,
    pub resolve: serde_json::Value,
    pub reject: serde_json::Value,
}


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
pub type Metadata = Z::Infer<serde_json::Value>;


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
pub type Segment = Z::Infer<serde_json::Value>;


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SqliteStoreOptions {
    pub path: String,
    #[serde(rename = "legacyRoot")]
    pub legacy_root: String,
    pub compression: FrameCompression,
    #[serde(rename = "frameEvents")]
    pub frame_events: f64,
    pub publish: serde_json::Value,
    #[serde(rename = "acquireCreationLease")]
    pub acquire_creation_lease: serde_json::Value,
    pub report: serde_json::Value,
}


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
#[derive(Clone, Debug, Default)]
pub struct SqliteStore {
    pub path: String,
    pub legacy_root: String,
    pub compression: FrameCompression,
    pub frame_events: f64,
    pub published: serde_json::Value,
    pub acquire_creation_lease: serde_json::Value,
    pub report: serde_json::Value,
    pub pending_creates: serde_json::Value,
    pub creating: serde_json::Value,
    pub directory_syncs: serde_json::Value,
    pub statements: serde_json::Value,
    pub ready: Option<DatabaseSync>,
    pub closing: (),
    pub failure: Option<Error>,
    pub chains: serde_json::Value,
    pub handles: serde_json::Value,
    pub writers: serde_json::Value,
    pub commit_queue: Vec<PendingAppend>,
    pub commit_drain: (),
}


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
#[derive(Clone, Debug, Default)]
pub struct SqliteSessionHandle {
    pub closed: serde_json::Value,
    pub pending: (),
    pub closing: (),
    pub failure: Option<Error>,
    pub primed: Option<Vec<SessionEvent>>,
    pub buffer: LiveWriteBuffer,
}

