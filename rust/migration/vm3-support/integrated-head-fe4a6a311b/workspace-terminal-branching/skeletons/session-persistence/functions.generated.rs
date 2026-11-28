// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


// source: packages/session/session-persistence/src/index.ts
impl SessionPersistence {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create(&self, header: SessionHeader, options: Option<SessionPersistenceCreateOptions>) -> SessionHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn open(&self, id: SessionId, access: SessionAccess, options: Option<SessionPersistenceOpenOptions>) -> SessionHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn flush(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stat(&self, id: SessionId, options: Option<SessionPersistenceStatOptions>) -> Option<SessionPersistenceSnapshot> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list(&self, options: Option<SessionPersistenceListOptions>) -> Vec<SessionPersistenceSnapshot> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn assert_zstd_header_frame(plaintext: Buffer) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn freeze_stored_event(event: SessionEvent) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn freeze_stored_events(events: Vec<SessionEvent>) -> FrozenStoredEvents {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn file_revision(identity: JsonlPhysicalIdentity) -> PersistenceRevision {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn corpus_digest(revisions: Vec<(String, String)>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn is_enoent(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn settle_limited<T, R>(limit: LimitFunction, items: Vec<T>, task: serde_json::Value) -> Vec<PromiseSettledResult<R>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn settled_values<R>(outcomes: Vec<PromiseSettledResult<R>>) -> Vec<R> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn is_errno_exception(error: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn abort_error(signal: AbortSignal) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub fn wait_with_abort<T>(operation: T, signal: Option<AbortSignal>) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/index.ts
impl JsonlSessionPersistence {
    pub fn new(ctx: Context, config: Config, tracker: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn locate(&self, meta: SessionHeader) -> SessionLocation {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn prepare(&self, id: SessionId, signal: Option<AbortSignal>) -> PreparedLegacySession {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn has_stored_jsonl(&self, id: SessionId) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn create(&self, header: SessionHeader, options: Option<SessionPersistenceCreateOptions>) -> SessionHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn open(&self, id: SessionId, access: SessionAccess, options: Option<SessionPersistenceOpenOptions>) -> SessionHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn flush(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn stat(&self, id: SessionId, options: Option<SessionPersistenceStatOptions>) -> Option<SessionPersistenceSnapshot> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn list(&self, options: Option<SessionPersistenceListOptions>) -> Vec<SessionPersistenceSnapshot> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn require_stored_log(&self, id: SessionId, signal: Option<AbortSignal>) -> StoredLog {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn load_stored_migration(&self, id: SessionId, selected: ResolvedJsonlGeneration, source_revision: PersistenceRevision, signal: AbortSignal) -> PreparedStoredLog {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn wait_for_preparation(&self, id: SessionId, preparation: MigrationPreparation, signal: Option<AbortSignal>) -> PreparedStoredLog {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn prepare_stored_migration(&self, id: SessionId, selected: ResolvedJsonlGeneration, signal: AbortSignal) -> PreparedStoredLog {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn publish_stored_migration(&self, id: SessionId, stored: PreparedStoredLog) -> CurrentStoredLog {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn generation_failure(&self, id: SessionId, selected: ResolvedJsonlGeneration, error: serde_json::Value) -> Error {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_stored_log(&self, path: String, expected_id: SessionId, signal: Option<AbortSignal>) -> CurrentStoredLog {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn decode_stored_log(&self, path: String, expected_id: SessionId, buffer: Buffer, revision: PersistenceRevision, signal: Option<AbortSignal>) -> CurrentStoredLog {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn memoize_stored_log(&self, id: SessionId, stored: StoredLog) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve_current_log(&self, id: SessionId, signal: Option<AbortSignal>) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn persist_batch(&self, header: SessionHeader, events: Vec<SessionEvent>, is_materialized: bool, inherited_event_count: SessionLogOffsetType) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn persist_header(&self, header: SessionHeader, inherited_event_count: SessionLogOffsetType) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn truncate_torn_tail(&self, header: SessionHeader, truncate_to: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn has_pending_session(&self, id: SessionId) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_handle(&self, handle: JsonlSessionHandle, materialized: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn acquire_lease(&self, id: SessionId, cwd: Option<String>, dir: serde_json::Value) -> SessionWriteLease {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn acquire_write_lease(&self, header: SessionHeader) -> SessionWriteLease {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_zstd_prefix(&self, buffer: Buffer, signal: Option<AbortSignal>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn list_generations(&self, signal: Option<AbortSignal>) -> Vec<ResolvedJsonlGeneration> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn map_session_directories(&self, task: serde_json::Value, signal: Option<AbortSignal>) -> Vec<R> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn historical_corpus_revision(&self, signal: Option<AbortSignal>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn list_artifacts(&self, signal: Option<AbortSignal>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_listed_header(&self, selected: ResolvedJsonlGeneration, signal: Option<AbortSignal>) -> Option<GenerationHeader> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_generation_header(&self, selected: ResolvedJsonlGeneration, expected_id: Option<SessionId>, signal: Option<AbortSignal>) -> Option<GenerationHeader> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current_header(&self, header: serde_json::Value) -> SessionHeader {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn materialize(&self, meta: SessionHeader, inherited_event_count: SessionLogOffsetType, events: Vec<SessionEvent>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn materialize_posix(&self, project: String, dir: String, final_path: String, id: SessionId, content: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn materialize_win32(&self, project: String, dir: String, final_path: String, id: SessionId, content: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn reject_existing_log(&self, final_path: String, id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn write_synced_temp_file(&self, final_path: String, content: serde_json::Value) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn encode_materialization(&self, meta: SessionHeader, inherited_event_count: SessionLogOffsetType, events: Vec<SessionEvent>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn encode_event_batch(&self, events: Vec<SessionEvent>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn sync_dir_posix(&self, dir: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn append_lines(&self, meta: SessionHeader, events: Vec<SessionEvent>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn rollback_append(&self, path: String, size: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn repair(&self, meta: SessionHeader, offset: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_first_line(&self, path: String, signal: Option<AbortSignal>) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_first_zstd_line(&self, path: String, signal: Option<AbortSignal>) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve_generation_in_directory(&self, dir: String, signal: Option<AbortSignal>) -> Option<ResolvedJsonlGeneration> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn find_log(&self, id: SessionId, signal: Option<AbortSignal>) -> Option<ResolvedJsonlGeneration> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_usable_root(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn assert_stored_identity(&self, path: String, stored_version: f64, meta: SessionHeader, expected_id: Option<SessionId>, signal: Option<AbortSignal>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn validate_source_identity(&self, selected: ResolvedJsonlGeneration, header_value: Readonly<std::collections::HashMap<String, serde_json::Value>>, expected_id: SessionId, signal: Option<AbortSignal>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn same_file(&self, path: String, expected_path: String, signal: Option<AbortSignal>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn list_project_dirs(&self, signal: Option<AbortSignal>) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn list_session_dirs(&self, project: String, signal: Option<AbortSignal>) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn ensure_root_encoding(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn check_root_encoding(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn reject_legacy_flat_artifact(&self, project: String, id: SessionId, signal: Option<AbortSignal>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn reject_opposite_artifact(&self, cwd: Option<String>, id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn find_opposite_generation_in_directory(&self, dir: String) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn opposite_compression(&self) -> JsonlCompression {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn encoding_mismatch(&self, path: String) -> Error {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn legacy_layout(&self, path: String) -> Error {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn exists(&self, path: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn assert_log_parent_allows_absence(&self, path: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/session/session-persistence-jsonl/src/index.ts
pub async fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-jsonl/src/storage.ts
impl JsonlSessionHandle {
    pub fn new(storage: JsonlHandleStorage, id: SessionId, header: SessionHeader, access: SessionAccess, state: StorageHandleState, lease: Option<SessionWriteLease>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn inherited_event_count(&self) -> SessionLogOffset {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close_completion(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read(&self, offset: serde_json::Value, length: serde_json::Value, options: Option<SessionHandleReadOptions>) -> SessionHandleReadResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_primed(&self, source: SessionHandleReadResult, offset: f64, length: f64) -> SessionHandleReadResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_current(&self, path: String, offset: f64, length: f64, signal: Option<AbortSignal>) -> SessionHandleReadResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn append(&self, events: Vec<SessionEvent>, options: Option<SessionHandleAppendOptions>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn flush(&self, options: Option<SessionHandleFlushOptions>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn symbol_async_dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enqueue_live(&self, event: SessionEvent, report_background_failure: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn drain_live(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn drain_buffered(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn persist_contiguous(&self, batch: Vec<SessionEvent>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn ensure_lease(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enqueue_chain(&self, op: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn run(&self, operation: String, op: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_open(&self, operation: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/session/session-persistence-jsonl/src/storage.ts
impl JsonlBackendTracker {
    pub fn new(name: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_created(&self, header: SessionHeader, inherited_event_count: SessionLogOffset) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn claim_write(&self, id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_claim(&self, id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pending_of(&self, id: SessionId) -> Option<PendingSession> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn has_pending(&self, id: SessionId) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close_completion(&self, id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pending_entries(&self) -> IterableIterator<(SessionId, PendingSession)> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn materialized(&self, id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn adopt(&self, handle: JsonlSessionHandle) -> JsonlSessionHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release(&self, handle: JsonlSessionHandle, materialized: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn flush_all(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn install(&self, ctx: Context) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/session/session-persistence-sqlite/src/persistence.ts
impl SqliteSessionPersistence {
    pub fn new(ctx: Context, owner: Context, config: Config, jsonl: JsonlBackend) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn acquire_creation_lease(&self, header: SessionHeader) -> SessionWriteLease {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn marker_path(&self, id: SessionId) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_marker(&self, text: String, path: String, id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn selected(&self, id: SessionId, signal: Option<AbortSignal>) -> Option<SessionPersistenceSnapshot> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn publish(&self, id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn sync_directory(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn create(&self, header: SessionHeader, options: Option<SessionPersistenceCreateOptions>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn open(&self, id: SessionId, access: SessionAccess, options: Option<SessionPersistenceOpenOptions>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn stat(&self, id: SessionId, options: Option<SessionPersistenceStatOptions>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn list(&self, options: Option<SessionPersistenceListOptions>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn flush(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
pub fn segment_id(value: String) -> SegmentId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
pub fn is_absent(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
pub fn as_error(error: serde_json::Value) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
pub fn unknown_outcome(cause: serde_json::Value) -> HarnessError {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
impl SqliteStore {
    pub fn new(options: SqliteStoreOptions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn corruption(&self, context: String, error: serde_json::Value) -> SessionPersistenceCorruptionError {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn parse_header(&self, id: SessionId, text: String) -> SessionHeader {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn database(&self) -> DatabaseSync {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn assert_routing_database(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn initialize(&self) -> DatabaseSync {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn ensure_directory(&self, target: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn schema_state(&self, db: DatabaseSync) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_schema(&self, db: DatabaseSync) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_ancestry_schema(&self, db: DatabaseSync) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn transaction(&self, db: DatabaseSync, operation: serde_json::Value, mode: String) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_healthy(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn check(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn statement(&self, db: DatabaseSync, sql: String) -> StatementSync {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn row(&self, db: DatabaseSync, id: SessionId) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn parse_metadata(&self, raw: serde_json::Value, id: SessionId) -> Metadata {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn segment(&self, db: DatabaseSync, id: SegmentId) -> Segment {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn parents(&self, db: DatabaseSync, id: SegmentId, offset: f64, nodes: std::collections::HashMap<SegmentId, Segment>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new_segment(&self, db: DatabaseSync, id: SegmentId, parent: Option<Segment>, end: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_trace(&self, db: DatabaseSync, header: SessionHeader, head: SegmentId, inherited_count: f64, frames: Vec<EncodedFrame>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_frames(&self, db: DatabaseSync, segment: SegmentId, start: f64, frames: Vec<EncodedFrame>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn encode_batch(&self, batch: Vec<SessionEvent>) -> Vec<EncodedFrame> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cut(&self, db: DatabaseSync, source: Metadata, end: f64) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn create(&self, header: SessionHeader, options: Option<SessionPersistenceCreateOptions>) -> SqliteSessionHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn create_fork(&self, header: SessionHeader, inherited_count: f64, source: NonNullable<serde_json::Value>, signal: Option<AbortSignal>) -> SqliteSessionHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn open(&self, id: SessionId, access: SessionAccess, signal: Option<AbortSignal>, ownership: Option<serde_json::Value>) -> SqliteSessionHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn acquire_session_lease(&self, header: SessionHeader) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn import_legacy(&self, header: SessionHeader, inherited_count: SessionLogOffset, events: Vec<SessionEvent>, signal: Option<AbortSignal>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn route(&self, id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn acquire_write_lease(&self, header: SessionHeader, created: bool) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn admit(&self, header: SessionHeader, access: SessionAccess, inherited_count: serde_json::Value, created: serde_json::Value, ownership: Option<serde_json::Value>) -> SqliteSessionHandle {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read(&self, header: SessionHeader, offset: f64, length: f64) -> Vec<SessionEvent> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn append(&self, header: SessionHeader, batch: Vec<SessionEvent>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn schedule_commits(&self, db: DatabaseSync) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn drain_commits(&self, db: DatabaseSync) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn take_commit_group(&self) -> Vec<PendingAppend> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn ensure_row(&self, db: DatabaseSync, header: SessionHeader) -> Metadata {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn materialize(&self, header: SessionHeader) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn stat(&self, id: SessionId, signal: Option<AbortSignal>) -> Option<SessionPersistenceSnapshot> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, id: SessionId, row: Metadata, header: SessionHeader) -> SessionPersistenceSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn database_file_exists(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn exists(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn has_database(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn scan(&self, signal: Option<AbortSignal>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn install(&self, ctx: Context, before_close: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn report_failure(&self, id: SessionId, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn flush(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/session/session-persistence-sqlite/src/sqlite.ts
impl SqliteSessionHandle {
    pub fn new(header: SessionHeader, access: SessionAccess, store: SqliteStore, release: serde_json::Value, acquire_lease: serde_json::Value, check_storage: serde_json::Value, inherited_event_count: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn id(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close_completion(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn check(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read(&self, offset: serde_json::Value, length: serde_json::Value, options: Option<SessionHandleReadOptions>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prime(&self, events: Vec<SessionEvent>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn receive(&self, event: SessionEvent) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn drain_live(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn append(&self, events: Vec<SessionEvent>, options: Option<SessionHandleAppendOptions>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn flush(&self, options: Option<SessionHandleFlushOptions>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enqueue(&self, operation: serde_json::Value, signal: Option<AbortSignal>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn symbol_async_dispose(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}

