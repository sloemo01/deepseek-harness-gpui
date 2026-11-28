// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/core/session/src/fork-error.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SessionForkErrorCode {
    #[serde(rename = "SESSION_NOT_FOUND")]
    SESSIONNOTFOUND,
    #[serde(rename = "SESSION_NOT_LIVE")]
    SESSIONNOTLIVE,
    #[serde(rename = "SESSION_ALREADY_EXISTS")]
    SESSIONALREADYEXISTS,
    #[serde(rename = "INVALID_BOUNDARY")]
    INVALIDBOUNDARY,
}


// source: packages/core/session/src/fork-error.ts
#[derive(Clone, Debug, Default)]
pub struct SessionForkError {

}


// source: packages/core/session/src/index.ts
pub type SessionCallback = serde_json::Value;


// source: packages/core/session/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionEntry {
    pub id: SessionId,
    pub session: Session,
    pub carrier: Scoped<Session>,
    #[serde(rename = "emitCtx")]
    pub emit_ctx: Context,
    pub announcement: String,
    pub appending: bool,
    #[serde(rename = "detachRequested")]
    pub detach_requested: bool,
}

// omitted interface member MethodSignature detach


// source: packages/core/session/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub log: Vec<SessionEvent>,
    pub batch_publication: Option<SessionEvent>,
    pub surface_manager: SurfaceManager,
    pub header: SessionHeader,
    pub inherited_event_count: SessionLogOffset,
    pub first_live_seq: SessionLogOffset,
    pub first_lifecycle_seq: SessionLogOffset,
    pub events_snapshot: Option<Vec<SessionEvent>>,
    pub header_fold: Option<EpochHeader>,
    pub header_fold_seq: serde_json::Value,
    pub context_fold: Option<RequestContext>,
    pub context_fold_seq: serde_json::Value,
    pub tool_history_projection: serde_json::Value,
    pub tool_history_seq: serde_json::Value,
    pub derived: Vec<Message>,
    pub derived_nodes: serde_json::Value,
    pub derived_generation: serde_json::Value,
}


// source: packages/core/session/src/index.ts
pub type SessionForkSource = serde_json::Value;


// source: packages/core/session/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SessionStore {
    pub store: serde_json::Value,
    pub counter: serde_json::Value,
    pub projections: Vec<SessionMessageProjection>,
}


// source: packages/core/session/src/preparation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionPreparationOptions {
    pub release: Option<serde_json::Value>,
}


// source: packages/core/session/src/preparation.ts
#[derive(Clone, Debug, Default)]
pub struct SessionPreparation {
    pub released: serde_json::Value,
    pub session: Session,
}


// source: packages/core/session/src/repair.ts
pub type OpenTurnCloseCause = serde_json::Value;


// source: packages/core/session/src/repair.ts
#[derive(Clone, Debug, Default)]
pub struct ToolCallRecovery {
    pub pending_calls: serde_json::Value,
    pub last: Option<Pick<SessionEvent, String>>,
}


// source: packages/core/session/src/seq-ranges.ts
pub type EncodedSeq = serde_json::Value;

