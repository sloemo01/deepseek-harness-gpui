// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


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

