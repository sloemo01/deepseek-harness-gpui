// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/subprocess/win32-process/src/control-stdio.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InheritedControlStdio {
    pub stdin: NativePtr,
    pub stdout: NativePtr,
    pub stderr: NativePtr,
    pub control: serde_json::Value,
}


// source: packages/subprocess/win32-process/src/errors.ts
#[derive(Clone, Debug, Default)]
pub struct Win32Error {
    pub api: String,
    pub win32_code: f64,
}


// source: packages/subprocess/win32-process/src/ffi.ts
pub type NativePtr = serde_json::Value;


// source: packages/subprocess/win32-process/src/ffi.ts
pub type Ptr = ReturnType<serde_json::Value>;


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Win32BindingContext {
    pub kernel32: ReturnType<serde_json::Value>,
    pub advapi32: ReturnType<serde_json::Value>,
    pub bind: serde_json::Value,
}


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StartupInfoInput {
    pub cb: f64,
    #[serde(rename = "dwFlags")]
    pub dw_flags: f64,
    #[serde(rename = "wShowWindow")]
    pub w_show_window: f64,
    #[serde(rename = "hStdInput")]
    pub h_std_input: NativePtr,
    #[serde(rename = "hStdOutput")]
    pub h_std_output: NativePtr,
    #[serde(rename = "hStdError")]
    pub h_std_error: NativePtr,
    #[serde(rename = "cbReserved2")]
    pub cb_reserved2: Option<f64>,
    #[serde(rename = "lpReserved2")]
    pub lp_reserved2: Option<NativePtr>,
}


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessInfoOutput {
    #[serde(rename = "hProcess")]
    pub h_process: Option<NativePtr>,
    #[serde(rename = "hThread")]
    pub h_thread: Option<NativePtr>,
    #[serde(rename = "dwProcessId")]
    pub dw_process_id: f64,
    #[serde(rename = "dwThreadId")]
    pub dw_thread_id: f64,
}


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Win32ProcessBindings {

}

// omitted interface member MethodSignature closeHandle
// omitted interface member MethodSignature getLastError
// omitted interface member MethodSignature getFileType
// omitted interface member MethodSignature uvGetOsfhandle
// omitted interface member MethodSignature formatMessageW
// omitted interface member MethodSignature createPipe
// omitted interface member MethodSignature setHandleInformation
// omitted interface member MethodSignature createProcessAsUserW
// omitted interface member MethodSignature createProcessW
// omitted interface member MethodSignature readFile
// omitted interface member MethodSignature peekNamedPipe
// omitted interface member MethodSignature waitForSingleObject
// omitted interface member MethodSignature getExitCodeProcess
// omitted interface member MethodSignature createJobObjectW
// omitted interface member MethodSignature setInformationJobObject
// omitted interface member MethodSignature queryInformationJobObject
// omitted interface member MethodSignature assignProcessToJobObject
// omitted interface member MethodSignature resumeThread
// omitted interface member MethodSignature terminateProcess
// omitted interface member MethodSignature terminateJobObject
// omitted interface member MethodSignature getStdHandle


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CurrentTokenProcessBindings {

}

// omitted interface member MethodSignature uvGetOsfhandle


// source: packages/subprocess/win32-process/src/ffi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Win32Types {
    #[serde(rename = "PVOID")]
    pub pvoid: Ptr,
    #[serde(rename = "PPVOID")]
    pub ppvoid: Ptr,
    #[serde(rename = "STARTUPINFOW")]
    pub startupinfow: ReturnType<serde_json::Value>,
    #[serde(rename = "PROCESS_INFORMATION")]
    pub process_information: ReturnType<serde_json::Value>,
}


// source: packages/subprocess/win32-process/src/koffi.ts
pub type Koffi = serde_json::Value;


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessSpawnOptions {
    pub command: String,
    pub args: Vec<String>,
    pub cwd: String,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CurrentTokenProcessSpawnOptions {
    #[serde(rename = "applicationName")]
    pub application_name: String,
    pub env: Readonly<std::collections::HashMap<String, String>>,
    pub stdio: CurrentTokenStdioFileDescriptors,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CurrentTokenStdioFileDescriptors {
    pub stdin: f64,
    pub stdout: f64,
    pub stderr: f64,
    pub control: Option<f64>,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RestrictedProcessSpawnOptions {
    pub token: NativePtr,
    #[serde(rename = "controlFileDescriptor")]
    pub control_file_descriptor: Option<f64>,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpawnedPipedProcess {
    pub pid: f64,
    pub process: NativePtr,
    #[serde(rename = "stdoutRead")]
    pub stdout_read: NativePtr,
    #[serde(rename = "stderrRead")]
    pub stderr_read: NativePtr,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpawnedJobProcess {
    pub pid: f64,
    pub process: NativePtr,
    pub job: NativePtr,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PipePair {
    pub read: NativePtr,
    pub write: NativePtr,
}


// source: packages/subprocess/win32-process/src/process.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProcessStandardHandles {
    pub stdin: NativePtr,
    pub stdout: NativePtr,
    pub stderr: NativePtr,
    pub control: Option<serde_json::Value>,
}


// source: packages/terminal/terminal/src/error.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TerminalErrorCode {
    #[serde(rename = "CLEANUP_FAILED")]
    CLEANUPFAILED,
    #[serde(rename = "DUPLICATE_BACKEND")]
    DUPLICATEBACKEND,
    #[serde(rename = "DUPLICATE_NAME")]
    DUPLICATENAME,
    #[serde(rename = "FOREIGN_SESSION")]
    FOREIGNSESSION,
    #[serde(rename = "INIT_REJECTED")]
    INITREJECTED,
    #[serde(rename = "NO_BACKEND")]
    NOBACKEND,
    #[serde(rename = "NO_SANDBOX")]
    NOSANDBOX,
    #[serde(rename = "NO_SESSION")]
    NOSESSION,
    #[serde(rename = "OWNER_NOT_LIVE")]
    OWNERNOTLIVE,
    #[serde(rename = "SEND_ACTIVE")]
    SENDACTIVE,
    #[serde(rename = "SERVICE_DISPOSING")]
    SERVICEDISPOSING,
    #[serde(rename = "SESSION_CLOSING")]
    SESSIONCLOSING,
    #[serde(rename = "SESSION_EXITED")]
    SESSIONEXITED,
    #[serde(rename = "STARTUP_EXITED")]
    STARTUPEXITED,
    #[serde(rename = "STARTUP_TIMEOUT")]
    STARTUPTIMEOUT,
}


// source: packages/terminal/terminal/src/error.ts
#[derive(Clone, Debug, Default)]
pub struct TerminalError {
    pub code: TerminalErrorCode,
}


// source: packages/terminal/terminal/src/error.ts
#[derive(Clone, Debug, Default)]
pub struct TerminalBackendCleanupError {
    pub errors: Vec<serde_json::Value>,
}


// source: packages/terminal/terminal/src/index.ts
pub type TerminalSessionId = TerminalSessionIdValue;


// source: packages/terminal/terminal/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionRecord {
    pub id: TerminalSessionId,
    pub owner: Agent,
    pub name: Option<String>,
    pub r#type: String,
    pub session: TerminalBackendSession,
    pub active: Option<TerminalSendOperation>,
    pub closing: (),
}


// source: packages/terminal/terminal/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingSpawn {
    pub owner: Agent,
    pub controller: AbortController,
    pub settled: (),
    #[serde(rename = "cleanupFailure")]
    pub cleanup_failure: Option<serde_json::Value>,
}


// source: packages/terminal/terminal/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpawnReservation {
    pub signal: AbortSignal,
}

// omitted interface member MethodSignature release


// source: packages/terminal/terminal/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct TerminalSessionService {
    pub backends: serde_json::Value,
    pub sessions: serde_json::Value,
    pub reserved_names: serde_json::Value,
    pub pending_spawns: serde_json::Value,
    pub owner_cleanups: serde_json::Value,
    pub disposed_owners: serde_json::Value,
    pub next_id: serde_json::Value,
    pub disposing: serde_json::Value,
}


// source: packages/terminal/terminal/src/types.ts
pub type TerminalSessionIdValue = String;


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TerminalWaitReason {
    #[serde(rename = "stdin_read")]
    StdinRead,
    #[serde(rename = "inferred_idle")]
    InferredIdle,
    #[serde(rename = "timeout")]
    Timeout,
    #[serde(rename = "session_exit")]
    SessionExit,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TerminalSignal {
    #[serde(rename = "SIGINT")]
    SIGINT,
    #[serde(rename = "SIGTERM")]
    SIGTERM,
    #[serde(rename = "SIGKILL")]
    SIGKILL,
    #[serde(rename = "SIGTSTP")]
    SIGTSTP,
    #[serde(rename = "SIGHUP")]
    SIGHUP,
}


// source: packages/terminal/terminal/src/types.ts
pub type TerminalSessionStatus = serde_json::Value;


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSpawnRequest {
    pub r#type: String,
    pub name: Option<String>,
    pub cwd: Option<String>,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalBackendSpawnSpec {
    #[serde(rename = "sessionId")]
    pub session_id: TerminalSessionIdValue,
    pub owner: Agent,
    pub signal: Option<AbortSignal>,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSendRequest {
    pub text: String,
    pub submit: bool,
    pub signal: Option<AbortSignal>,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSendRead {
    pub delta: String,
    pub truncated: bool,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSendResult {
    pub viewport: String,
    #[serde(rename = "waitReason")]
    pub wait_reason: TerminalWaitReason,
    #[serde(rename = "sessionStatus")]
    pub session_status: TerminalSessionStatus,
    pub truncated: bool,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSendOperation {
    pub done: TerminalSendResult,
}

// omitted interface member MethodSignature readOutput
// omitted interface member MethodSignature cancel


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalReadRequest {
    pub offset: Option<f64>,
    pub count: Option<f64>,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalReadResult {
    pub text: String,
    #[serde(rename = "totalLines")]
    pub total_lines: f64,
    #[serde(rename = "lineBegin")]
    pub line_begin: f64,
    #[serde(rename = "lineEnd")]
    pub line_end: f64,
    pub truncated: bool,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSignalResult {
    pub delivered: bool,
    #[serde(rename = "targetPgid")]
    pub target_pgid: f64,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSessionSnapshot {
    #[serde(rename = "sessionId")]
    pub session_id: TerminalSessionIdValue,
    pub name: Option<String>,
    pub r#type: String,
    pub pid: Option<f64>,
    pub status: TerminalSessionStatus,
}


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalBackendSession {
    pub motd: String,
    pub pid: Option<f64>,
}

// omitted interface member MethodSignature startSend
// omitted interface member MethodSignature read
// omitted interface member MethodSignature signal
// omitted interface member MethodSignature status
// omitted interface member MethodSignature close


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalBackend {
    pub r#type: String,
}

// omitted interface member MethodSignature spawn


// source: packages/terminal/terminal/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSpawnResult {
    pub motd: String,
}

