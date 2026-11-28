// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


// source: packages/subagent/subagent-spawn-in-process/src/index.ts
impl SpawnInProcessProvider {
    pub fn new(name: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prepare_continuable(&self) -> ContinuableCreateSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subagent/subagent-spawn-in-process/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/workflow/workflow/src/index.ts
impl WorkflowError {
    pub fn new(message: String, code: WorkflowErrorCode, options: Option<serde_json::Value>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/workflow/workflow/src/index.ts
pub fn is_fatal_workflow_error(error: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/workflow/workflow/src/index.ts
impl WorkflowEngine {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start(&self, request: WorkflowStartRequest) -> WorkflowRun {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn emit_workflow_event(&self, name: WorkflowEventName, args: Vec<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/workflow/workflow/src/index.ts
pub fn render_listener_error(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/workflow/workflow/src/types.ts
pub fn workflow_run_id(id: String) -> WorkflowRunId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/workspace/workspace/src/entity.ts
impl WorkspaceMoveInvalidError {
    pub fn new(message: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/workspace/workspace/src/entity.ts
impl WorkspaceEntity {
    pub fn new(host: WorkspaceEntityHost, id: WorkspaceId, record: WorkspaceRecord) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn path(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn title(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn created_at(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn updated_at(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn session_ids(&self) -> Vec<SessionId> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_session_headers(&self) -> Vec<SessionHeader> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn set_title(&self, title: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn attach_session(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn insert_session_before(&self, session_id: SessionId, before_session_id: Option<SessionId>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn detach_session(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn status(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn mutate(&self, r#fn: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/workspace/workspace/src/index.ts
pub fn workspace_id(id: String) -> WorkspaceId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/workspace/workspace/src/index.ts
impl WorkspaceUnknownSessionError {
    pub fn new(session_id: SessionId, verb: String) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/workspace/workspace/src/index.ts
impl WorkspaceActiveSessionError {
    pub fn new(session_id: SessionId, activity: Vec<SessionActivity>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/workspace/workspace/src/index.ts
impl WorkspaceArchivedSessionPinError {
    pub fn new(session_id: SessionId) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/workspace/workspace/src/index.ts
impl WorkspaceOrderInvalidError {
    pub fn new(workspace_id: WorkspaceId) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/workspace/workspace/src/index.ts
pub fn same_ids(left: Vec<WorkspaceId>, right: Vec<WorkspaceId>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/workspace/workspace/src/index.ts
pub fn compare_headers(left: SessionHeader, right: SessionHeader) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/workspace/workspace/src/index.ts
impl WorkspaceRegistry {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn service_init(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn create(&self, path: String, title: Option<String>) -> Workspace {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn initialize_default(&self, resolve_directory: serde_json::Value) -> Option<Workspace> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get(&self, id: WorkspaceId) -> Option<Workspace> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list(&self) -> Vec<Workspace> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn delete(&self, id: WorkspaceId) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn insert_before(&self, id: WorkspaceId, before_id: Option<WorkspaceId>) -> Vec<WorkspaceId> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn archived_session_ids(&self) -> Vec<SessionId> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn archive_session(&self, session_id: SessionId, options: ArchiveSessionOptions) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn unarchive_session(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pinned_session_ids(&self) -> Vec<SessionId> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pin_session(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn unpin_session(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn session_known(&self, id: SessionId) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn stop_session_activity(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve_by_path(&self, path: String) -> Option<Workspace> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn create_canonical(&self, canonical: String, title: Option<String>, first_use: serde_json::Value) -> WorkspaceEntity {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn delete_known(&self, id: WorkspaceId) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn recover_pending_mutation(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn bootstrap(&self, headers: Vec<SessionHeader>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn validate_stored_state(&self, state: WorkspaceDomainState) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild_entities(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn replace_header_index(&self, headers: Vec<SessionHeader>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn index_headers(&self, headers: Vec<SessionHeader>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn index_header(&self, header: SessionHeader) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn list_stored_headers(&self) -> Vec<SessionHeader> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn index_live_sessions(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn report_filtered_candidates(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_session_header(&self, id: SessionId) -> SessionHeader {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn require_table(&self) -> KvTable<WorkspaceId, WorkspaceRecord> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn require_state(&self) -> WorkspaceDomainState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn set_state(&self, state: WorkspaceDomainState) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enqueue_operation(&self, operation: serde_json::Value) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/workspace/workspace/src/index.ts
pub fn same_session_ids(left: Vec<SessionId>, right: Vec<SessionId>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/workspace/workspace/src/paths.ts
pub fn fully_qualified_workspace_path(path: String, platform: NodeJS::Platform) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/workspace/workspace/src/paths.ts
pub fn default_workspace_title(path: String, platform: NodeJS::Platform) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/workspace/workspace/src/paths.ts
pub async fn realpath_normalize(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}

