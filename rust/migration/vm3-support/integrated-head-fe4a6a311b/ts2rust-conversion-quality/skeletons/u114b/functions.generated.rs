// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


// source: packages/subprocess/win32-process/src/control-stdio.ts
pub fn inherited_control_stdio(api: Pick<Win32ProcessBindings, String>, stdio: InheritedControlStdio) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/errors.ts
impl Win32Error {
    pub fn new(api: String, win32_code: f64, detail: Option<String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn is_null_ptr(value: Option<NativePtr>) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn win32_types() -> Win32Types {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn startup_info_type() -> ReturnType<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn process_information_type() -> ReturnType<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn alloc_ptr_slot() -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn alloc_uint32() -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn decode_ptr(slot: NativePtr) -> Option<NativePtr> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn decode_uint32(slot: NativePtr) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn alloc_startup_info() -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn encode_startup_info(startup_info: NativePtr, fields: StartupInfoInput) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn alloc_process_info() -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn decode_process_info(process_info: NativePtr) -> ProcessInfoOutput {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn binding_context() -> Win32BindingContext {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn bindings() -> CurrentTokenProcessBindings {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn extend_win32_process_bindings<Extension>(create: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn load_win32_process_bindings() -> CurrentTokenProcessBindings {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn error_text(api: Win32ProcessBindings, win32_code: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn throw_last_error(api: Win32ProcessBindings, name: String, detail: Option<String>) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub fn throw_win32(api: Win32ProcessBindings, name: String, win32_code: f64, detail: Option<String>) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn quote_arg(argument: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn build_command_line(program: String, args: Vec<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn compare_windows_environment_keys(arg_0: (String, String), arg_1: (String, String)) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn encode_windows_environment(env: Readonly<std::collections::HashMap<String, String>>) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn free_native(pointer: Option<NativePtr>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn close_best_effort(api: Win32ProcessBindings, handle: Option<NativePtr>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn create_pipe(api: Win32ProcessBindings, owned: std::collections::HashSet<NativePtr>) -> PipePair {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn close_owned(api: Win32ProcessBindings, owned: std::collections::HashSet<NativePtr>, handle: NativePtr) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn close_all_owned(api: Win32ProcessBindings, owned: std::collections::HashSet<NativePtr>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn create_restricted_process(api: Win32ProcessBindings, options: RestrictedProcessSpawnOptions, command_line: String, creation_flags: f64, startup_info: NativePtr, process_info: NativePtr) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn spawn_piped_process(api: Win32ProcessBindings, options: RestrictedProcessSpawnOptions) -> SpawnedPipedProcess {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub async fn drain_pipe(api: Win32ProcessBindings, handle: NativePtr) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn wait_for_process_exit(api: Win32ProcessBindings, process: NativePtr) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn create_kill_on_close_job(api: Win32ProcessBindings) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn inherited_standard_handles(api: Win32ProcessBindings, control_file_descriptor: Option<f64>) -> ProcessStandardHandles {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn descriptor_handle(api: Win32ProcessBindings, file_descriptor: f64, label: String) -> NativePtr {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn target_carrier_handles(api: CurrentTokenProcessBindings, descriptors: CurrentTokenStdioFileDescriptors) -> ProcessStandardHandles {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn spawn_job_process(api: Win32ProcessBindings, options: ProcessSpawnOptions, resolve_stdio: serde_json::Value, create_name: String, create: serde_json::Value) -> SpawnedJobProcess {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn spawn_inherited_job_process(api: Win32ProcessBindings, options: RestrictedProcessSpawnOptions) -> SpawnedJobProcess {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn spawn_current_token_job_process(api: CurrentTokenProcessBindings, options: CurrentTokenProcessSpawnOptions) -> SpawnedJobProcess {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn probe_current_token_job_support(api: CurrentTokenProcessBindings) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn poll_process_exit(api: Win32ProcessBindings, process: NativePtr) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn is_job_empty(api: Win32ProcessBindings, job: NativePtr) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn terminate_job(api: Win32ProcessBindings, job: NativePtr, exit_code: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/subprocess/win32-process/src/process.ts
pub fn close_handle_checked(api: Win32ProcessBindings, handle: NativePtr, detail: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal/src/error.ts
impl TerminalError {
    pub fn new(message: String, code: TerminalErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/terminal/terminal/src/error.ts
impl TerminalBackendCleanupError {
    pub fn new(spawn_error: serde_json::Value, cleanup_error: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/terminal/terminal/src/index.ts
pub fn terminal_session_id(value: String) -> TerminalSessionId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/terminal/terminal/src/index.ts
impl TerminalSessionService {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_backend(&self, backend: TerminalBackend) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list_backends(&self) -> Vec<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn spawn(&self, owner: Agent, request: TerminalSpawnRequest, signal: Option<AbortSignal>) -> TerminalSpawnResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn has_owner_activity(&self, owner: Agent) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start_send(&self, owner: Agent, id: TerminalSessionId, request: TerminalSendRequest) -> TerminalSendOperation {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read(&self, owner: Agent, id: TerminalSessionId, request: TerminalReadRequest) -> TerminalReadResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn signal(&self, owner: Agent, id: TerminalSessionId, signal: TerminalSignal) -> TerminalSignalResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn kill(&self, owner: Agent, id: TerminalSessionId, reason: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list(&self, owner: Agent) -> Vec<TerminalSessionSnapshot> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_active(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_live_owner(&self, owner: Agent) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn ensure_owner_cleanup(&self, owner: Agent) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reserve_name(&self, owner: Agent, name: Option<String>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reserve_spawn(&self, owner: Agent) -> SpawnReservation {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remove_pending_spawn(&self, pending: PendingSpawn) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn abort_pending_spawns(&self, owner: Option<Agent>, reason: TerminalError) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn expect_owned(&self, owner: Agent, id: TerminalSessionId) -> SessionRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, record: SessionRecord) -> TerminalSessionSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, record: SessionRecord, motd: String) -> TerminalSpawnResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, record: SessionRecord, motd: Option<String>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn abort_and_close(&self, owner: Option<Agent>, abort_reason: TerminalError, close_reason: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose_owned(&self, owner: Agent) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose_all(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn close_records(&self, records: Vec<SessionRecord>, reason: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}

