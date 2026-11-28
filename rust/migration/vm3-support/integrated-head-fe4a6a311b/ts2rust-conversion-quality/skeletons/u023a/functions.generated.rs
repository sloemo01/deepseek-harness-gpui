// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


// source: packages/core/session/src/fork-error.ts
impl SessionForkError {
    pub fn new(message: String, code: SessionForkErrorCode) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/core/session/src/fork.ts
pub fn build_fork_seed(events: Vec<SessionEvent>, boundary: SessionSeqType) -> Vec<SessionEvent> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
pub fn adopt_session_event<T>(event: T) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
pub fn snapshot_session_event<T>(event: T) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
pub fn collect_session_callbacks(ctx: Context, args: Vec<serde_json::Value>) -> Vec<SessionCallback> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
pub fn invoke_contained_session_observers(ctx: Context, name: String, id: SessionId, args: Vec<serde_json::Value>, callbacks: Vec<SessionCallback>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
pub fn is_plugin_record_type(r#type: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
pub fn assert_plugin_record_event(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
pub fn append_plugin_record<K>(session: Session, r#type: K, data: NoInfer<serde_json::Value>) -> SessionSeq {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
pub fn plugin_record_of(event: SessionEvent) -> Option<PluginRecord> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
pub fn snapshot_append(r#type: SessionEventType, data: Option<serde_json::Value>, opts: Option<SurfaceIntent>, subject: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
pub fn create_append_event(snapshot: ReturnType<serde_json::Value>, seq: SessionSeq) -> SessionEvent {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/index.ts
impl Session {
    pub fn surface(&self) -> SessionSurface {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn id(&self) -> SessionId {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create(id: SessionId, seed: Option<Vec<SessionEvent>>, header: Option<SessionHeader>, inherited_event_count: Option<SessionLogOffset>, projections: Option<Vec<SessionMessageProjection>>) -> Session {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn from_restore(id: SessionId, seed: Vec<SessionEvent>, header: SessionHeader, inherited_event_count: SessionLogOffset, event_state: SessionSeedEventState, projections: Option<Vec<SessionMessageProjection>>) -> Session {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(id: SessionId, seed: Option<Vec<SessionEvent>>, header: Option<SessionHeader>, mode: SessionSeedMode, supplied_inherited_event_count: Option<SessionLogOffset>, projections: Vec<SessionMessageProjection>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn event_at(&self, seq: SessionSeq) -> Option<SessionEvent> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot_events(&self, from_seq: SessionLogOffset, to_seq_exclusive: SessionLogOffset) -> Vec<SessionEvent> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn own_events(&self) -> Vec<SessionEvent> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_own_seq(&self, seq: SessionSeq) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn seq(&self) -> SessionLogOffset {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current_batch_publication(&self) -> Option<SessionEvent> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append(&self, inputs: Vec<SessionEventInput>) -> Vec<SessionEvent> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append(&self, r#type: T, data: serde_json::Value, opts: Vec<serde_json::Value>) -> SessionEvent<T> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append(&self, r#type: serde_json::Value, data: Option<serde_json::Value>, opts: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append_events(&self, inputs: Vec<SessionEventInput>) -> Vec<SessionEvent> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn append_record(&self, r#type: PluginRecordType, data: serde_json::Value) -> SessionSeq {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publication_entry(&self) -> Option<SessionEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn commit(&self, event: SessionEvent, entry: Option<SessionEntry>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn request_header(&self) -> Option<EpochHeader> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn request_context(&self) -> Option<RequestContext> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn tool_history(&self) -> ToolHistory {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn derive_messages(&self) -> Vec<Message> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn derive_event_message(&self, event: SessionEvent) -> Option<Message> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/core/session/src/index.ts
impl SessionStore {
    pub fn message_projections(&self) -> Vec<SessionMessageProjection> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_message_projection(&self, projection: SessionMessageProjection) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create(&self, id: Option<SessionId>, options: Option<CreateSessionOptions>) -> Session {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prepare(&self, id: Option<SessionId>, options: Option<PrepareSessionOptions>) -> Session {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enter(&self, session: Session) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn detach_entered(&self, entry: SessionEntry) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn announce(&self, session: Session) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn emit_disposed(&self, entry: SessionEntry) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn flush(&self, session: Session) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn live_entry_for(&self, session: Session) -> SessionEntry {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get(&self, id: SessionId) -> Option<Session> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list(&self) -> Vec<Session> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fork(&self, source: SessionForkSource, boundary: Option<SessionSeq>, child_session_id: Option<SessionId>) -> Session {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fork_boundary(&self, session_id: SessionId, events: Vec<SessionEvent>, requested_boundary: Option<SessionSeq>) -> Option<SessionSeq> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_fork_source(&self, source: SessionForkSource) -> Session {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/core/session/src/preparation.ts
impl SessionPreparation {
    pub fn new(session: Session, options: SessionPreparationOptions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create(session: Session, options: Option<SessionPreparationOptions>) -> SessionPreparation {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn symbol_dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/core/session/src/repair.ts
pub fn open_turn_closers(events: Vec<SessionEvent>, cause: OpenTurnCloseCause) -> Vec<SessionEvent> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/repair.ts
impl ToolCallRecovery {
    pub fn new(cause: OpenTurnCloseCause) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn observe(&self, event: SessionEvent) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn results(&self) -> Vec<SessionEvent<String>> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/core/session/src/repair.ts
pub fn interrupted_turn_closers(events: Vec<SessionEvent>) -> Vec<SessionEvent> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/request-header.ts
pub fn canonical_header(header: EpochHeader) -> EpochHeader {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/request-header.ts
pub fn same_schema(a: ToolSchema, b: ToolSchema) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/request-header.ts
pub fn header_equals(a: EpochHeader, b: EpochHeader) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/request-header.ts
pub fn fold_request_header(events: Vec<SessionEvent>, from: Option<EpochHeader>) -> Option<EpochHeader> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/seq-ranges.ts
pub fn is_strictly_increasing(values: Vec<SessionSeqType>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/seq-ranges.ts
pub fn encode_seq_ranges(values: Vec<SessionSeqType>) -> Vec<EncodedSeq> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/seq-ranges.ts
pub fn decode_seq_ranges(value: serde_json::Value, max_entries: serde_json::Value) -> Vec<SessionSeqType> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/core/session/src/seq-ranges.ts
pub fn assert_seq(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}

