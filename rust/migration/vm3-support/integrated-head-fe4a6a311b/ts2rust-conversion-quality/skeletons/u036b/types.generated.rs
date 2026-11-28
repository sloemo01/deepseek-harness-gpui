// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/subagent/subagent-spawn-in-process/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "providerName")]
    pub provider_name: String,
}


// source: packages/subagent/subagent-spawn-in-process/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SpawnInProcessProvider {
    pub capabilities: SubagentCapabilities,
    pub inherits_parent_context: serde_json::Value,
}


// source: packages/workflow/workflow/src/index.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum WorkflowEventName {
    #[serde(rename = "workflow/start")]
    WorkflowStart,
    #[serde(rename = "workflow/phase")]
    WorkflowPhase,
    #[serde(rename = "workflow/log")]
    WorkflowLog,
    #[serde(rename = "workflow/agent-start")]
    WorkflowAgentStart,
    #[serde(rename = "workflow/agent-end")]
    WorkflowAgentEnd,
    #[serde(rename = "workflow/end")]
    WorkflowEnd,
}


// source: packages/workflow/workflow/src/index.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum WorkflowErrorCode {
    #[serde(rename = "SCRIPT_PARSE")]
    SCRIPTPARSE,
    #[serde(rename = "META_INVALID")]
    METAINVALID,
    #[serde(rename = "INVALID_ARGUMENT")]
    INVALIDARGUMENT,
    #[serde(rename = "UNSUPPORTED_OPTION")]
    UNSUPPORTEDOPTION,
    #[serde(rename = "UNSUPPORTED_SCHEMA")]
    UNSUPPORTEDSCHEMA,
    #[serde(rename = "AGENT_CAP")]
    AGENTCAP,
    #[serde(rename = "ITEM_CAP")]
    ITEMCAP,
    #[serde(rename = "AGENT_START")]
    AGENTSTART,
    #[serde(rename = "AGENT_RESULT")]
    AGENTRESULT,
    #[serde(rename = "RESULT_UNSERIALIZABLE")]
    RESULTUNSERIALIZABLE,
    #[serde(rename = "CANCELLED")]
    CANCELLED,
    #[serde(rename = "RUN_FAILED")]
    RUNFAILED,
}


// source: packages/workflow/workflow/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct WorkflowError {
    pub code: WorkflowErrorCode,
    pub fatal: bool,
}


// source: packages/workflow/workflow/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct WorkflowEngine {

}


// source: packages/workflow/workflow/src/runtime-types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkflowStartRequest {
    pub script: String,
    pub meta: WorkflowMeta,
    pub args: Option<serde_json::Value>,
    #[serde(rename = "subagentProvider")]
    pub subagent_provider: Option<String>,
    #[serde(rename = "maxTotalAgents")]
    pub max_total_agents: Option<f64>,
    pub parent: Agent,
    pub signal: Option<AbortSignal>,
}


// source: packages/workflow/workflow/src/runtime-types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkflowRun {
    pub id: WorkflowRunId,
    pub meta: WorkflowMeta,
    pub result: WorkflowResult,
}

// omitted interface member MethodSignature cancel
// omitted interface member MethodSignature dispose


// source: packages/workflow/workflow/src/types.ts
pub type WorkflowRunId = String;


// source: packages/workflow/workflow/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkflowPhase {
    pub title: String,
    pub detail: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
}


// source: packages/workflow/workflow/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkflowMeta {
    pub name: String,
    pub description: String,
    #[serde(rename = "whenToUse")]
    pub when_to_use: Option<String>,
    pub phases: Option<Vec<WorkflowPhase>>,
}


// source: packages/workflow/workflow/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum WorkflowStopReason {
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "cancelled")]
    Cancelled,
    #[serde(rename = "error")]
    Error,
}


// source: packages/workflow/workflow/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkflowResult {
    pub value: serde_json::Value,
    #[serde(rename = "stopReason")]
    pub stop_reason: WorkflowStopReason,
    pub error: Option<String>,
    #[serde(rename = "errorCode")]
    pub error_code: Option<WorkflowErrorCode>,
    #[serde(rename = "agentsStarted")]
    pub agents_started: f64,
}


// source: packages/workflow/workflow/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkflowRunInfo {
    pub id: WorkflowRunId,
    pub meta: WorkflowMeta,
}


// source: packages/workflow/workflow/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkflowAgentInfo {
    pub seq: f64,
    pub label: String,
    pub phase: Option<String>,
    #[serde(rename = "childId")]
    pub child_id: SessionId,
}


// source: packages/workflow/workflow/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum WorkflowAgentOutcome {
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "cancelled")]
    Cancelled,
}


// source: packages/workflow/workflow/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkflowAgentEndInfo {
    pub outcome: WorkflowAgentOutcome,
}


// source: packages/workflow/workflow/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkflowResultInfo {
    #[serde(rename = "stopReason")]
    pub stop_reason: WorkflowStopReason,
    pub error: Option<String>,
    #[serde(rename = "errorCode")]
    pub error_code: Option<WorkflowErrorCode>,
    #[serde(rename = "agentsStarted")]
    pub agents_started: f64,
}


// source: packages/workspace/workspace/src/entity.ts
#[derive(Clone, Debug, Default)]
pub struct WorkspaceMoveInvalidError {

}


// source: packages/workspace/workspace/src/entity.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WorkspaceEntityHost {

}

// omitted interface member MethodSignature table
// omitted interface member MethodSignature candidateMatches
// omitted interface member MethodSignature readSessionHeader
// omitted interface member MethodSignature sessionHeader
// omitted interface member MethodSignature rememberSessionPath


// source: packages/workspace/workspace/src/entity.ts
#[derive(Clone, Debug, Default)]
pub struct WorkspaceEntity {
    pub record: WorkspaceRecord,
}


// source: packages/workspace/workspace/src/index.ts
pub type WorkspaceId = WorkspaceIdBrand;


// source: packages/workspace/workspace/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct WorkspaceUnknownSessionError {

}


// source: packages/workspace/workspace/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct WorkspaceActiveSessionError {

}


// source: packages/workspace/workspace/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct WorkspaceArchivedSessionPinError {

}


// source: packages/workspace/workspace/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct WorkspaceOrderInvalidError {

}


// source: packages/workspace/workspace/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionActivityRequest {
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
}


// source: packages/workspace/workspace/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ArchiveSessionOptions {
    #[serde(rename = "stopActivity")]
    pub stop_activity: Option<bool>,
}


// source: packages/workspace/workspace/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BootstrapGroup {
    pub path: String,
    pub headers: Vec<SessionHeader>,
    #[serde(rename = "newestAt")]
    pub newest_at: f64,
}


// source: packages/workspace/workspace/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct WorkspaceRegistry {
    pub inject: serde_json::Value,
    pub table: KvTable<WorkspaceId, WorkspaceRecord>,
    pub global: DomainGlobal<WorkspaceDomainState>,
    pub state: WorkspaceDomainState,
    pub entities: serde_json::Value,
    pub headers: serde_json::Value,
    pub session_paths: serde_json::Value,
    pub missing_session_paths: serde_json::Value,
    pub invalid_session_paths: serde_json::Value,
    pub operation_tail: (),
    pub host: WorkspaceEntityHost,
}


// source: packages/workspace/workspace/src/spec.ts
pub type WorkspaceRecord = Z::Infer<serde_json::Value>;


// source: packages/workspace/workspace/src/spec.ts
pub type WorkspaceDomainState = Z::Infer<serde_json::Value>;


// source: packages/workspace/workspace/src/types.ts
pub type WorkspaceId = String;


// source: packages/workspace/workspace/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionActivityKindMap {

}


// source: packages/workspace/workspace/src/types.ts
pub type SessionActivityKind = serde_json::Value;


// source: packages/workspace/workspace/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionActivityItem {
    pub id: String,
    pub label: Option<String>,
}


// source: packages/workspace/workspace/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionActivity {
    pub kind: SessionActivityKind,
    pub items: Option<Vec<SessionActivityItem>>,
}


// source: packages/workspace/workspace/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub path: String,
    pub title: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    #[serde(rename = "sessionIds")]
    pub session_ids: Vec<SessionId>,
}

// omitted interface member MethodSignature getSessionHeaders
// omitted interface member MethodSignature setTitle
// omitted interface member MethodSignature attachSession
// omitted interface member MethodSignature insertSessionBefore
// omitted interface member MethodSignature detachSession
// omitted interface member MethodSignature status

