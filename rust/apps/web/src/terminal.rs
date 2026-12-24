//! Local production terminal runtime behind the terminal-controller seam.
//!
//! The controller owns session accounting, validation, stream lifecycle, and
//! publication. This adapter owns only local shell/executable discovery and PTY
//! process primitives. `portable-pty` supplies the PTY allocation and child
//! launch; POSIX foreground/process-group operations stay cfg-gated.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use dsh_api_terminal_controller::units::u004b::controller::{
    TerminalHostRuntime, TerminalSpawnSpec,
};
use dsh_api_terminal_controller::units::u004b::shells::{
    ShellResolutionError, TerminalShellRuntime,
};
use dsh_api_terminal_controller::units::u004b::signal::CancelToken;
use dsh_api_terminal_controller::units::u004b::terminal::BrowserTerminalProcess;
use dsh_api_terminal_controller::units::u004b::types::{
    SandboxExecutionPolicy, SessionId, SubprocessOutcome, SubprocessPlatform,
    SubprocessTerminalActivity, SubprocessTerminalActivityState, SubprocessTerminalEnvironment,
    SubprocessTerminalForeground, SubprocessTerminalSignal,
};
use dsh_boot_app_boot::units::u093a::sandbox_bridge::SandboxBridgeHandler;
use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_subprocess_subprocess::units::u111c::SubprocessTerminalPlatform;
use dsh_subprocess_subprocess_local::units::u104a::{
    ShellActivity, ShellLaunchSpec, TerminalActivityState as LocalActivityState,
    local_terminal_environment, prepare_shell_activity, terminal_child_environment,
};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

/// Shared synchronous handoff from the backend's projection-aware working
/// directory resolution to the terminal controller's synchronous runtime seam.
/// `BrowserBackend` owns writes and refreshes the entry from the committed
/// `workingDirectory` projection immediately before environment/spawn use;
/// the runtime only reads it. Entries replace one small string per served
/// Session, so retention is bounded by the Host's Session catalog and no event
/// payloads or terminal output are retained here.
pub type TerminalSessionCwdMap = Arc<Mutex<HashMap<String, String>>>;

/// Local execution environment used by the browser/desktop Host composition.
pub struct LocalTerminalRuntime {
    fallback_cwd: String,
    session_cwds: TerminalSessionCwdMap,
    /// The booted profile, whose sandbox confines Agent terminals.
    profile: Option<WeakServices>,
}

impl LocalTerminalRuntime {
    pub fn new(fallback_cwd: impl Into<String>, session_cwds: TerminalSessionCwdMap) -> Arc<Self> {
        Self::with_sandbox(fallback_cwd, session_cwds, None)
    }

    /// A runtime that can also confine Agent terminals with the profile's sandbox.
    pub fn with_sandbox(
        fallback_cwd: impl Into<String>,
        session_cwds: TerminalSessionCwdMap,
        profile: Option<WeakServices>,
    ) -> Arc<Self> {
        Arc::new(Self {
            fallback_cwd: fallback_cwd.into(),
            session_cwds,
            profile,
        })
    }

    fn cancellation_error(cancellation: &CancelToken) -> Result<(), ShellResolutionError> {
        cancellation
            .throw_if_aborted()
            .map_err(|error| ShellResolutionError::Cancelled(error.0))
    }
}

#[async_trait]
impl TerminalShellRuntime for LocalTerminalRuntime {
    async fn terminal_environment(
        &self,
        cancellation: &CancelToken,
    ) -> Result<SubprocessTerminalEnvironment, ShellResolutionError> {
        Self::cancellation_error(cancellation)?;
        let environment = local_terminal_environment();
        #[cfg(windows)]
        let environment = if std::env::var_os("DSH_WINDOWS_NATIVE_DESKTOP").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            let mut environment = environment;
            let path = dsh_shell_pwsh_local::units::u108c::resolve_current_pwsh_path(None);
            if Path::new(&path).is_absolute() {
                environment.default_shell = Some(path);
            }
            environment
        } else {
            environment
        };
        Ok(SubprocessTerminalEnvironment {
            platform: match environment.platform {
                SubprocessTerminalPlatform::Windows => SubprocessPlatform::Windows,
                SubprocessTerminalPlatform::Posix => SubprocessPlatform::Posix,
            },
            default_shell: environment.default_shell,
        })
    }

    async fn resolve_executable(
        &self,
        executable: &str,
        cancellation: &CancelToken,
    ) -> Result<Option<String>, ShellResolutionError> {
        Self::cancellation_error(cancellation)?;
        if executable.is_empty() {
            return Err(ShellResolutionError::Transport(
                "subprocess-local: executable must be non-empty".into(),
            ));
        }
        let path = Path::new(executable);
        let has_separator =
            executable.contains('/') || (cfg!(windows) && executable.contains('\\'));
        if path.is_absolute() {
            return Ok(is_executable_file(path).then(|| executable.to_owned()));
        }
        if has_separator {
            return Err(ShellResolutionError::Transport(format!(
                "subprocess-local: command {executable:?} is a relative path; use an absolute path or a bare PATH name"
            )));
        }
        #[cfg(windows)]
        if std::env::var_os("DSH_WINDOWS_NATIVE_DESKTOP").as_deref()
            == Some(std::ffi::OsStr::new("1"))
            && (executable.eq_ignore_ascii_case("bash") || executable.eq_ignore_ascii_case("bash.exe"))
            && let Some(path) = dsh_host::windows_environment::git_bash()
        {
            return Ok(Some(path.to_string_lossy().into_owned()));
        }
        let path_env = std::env::var_os("PATH").unwrap_or_default();
        let host_cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        for directory in std::env::split_paths(&path_env) {
            Self::cancellation_error(cancellation)?;
            let directory = absolutize_path(&directory, &host_cwd);
            #[cfg(windows)]
            let candidates = windows_executable_candidates(&directory, executable);
            #[cfg(not(windows))]
            let candidates = vec![directory.join(executable)];
            for candidate in candidates {
                if is_executable_file(&candidate) {
                    return Ok(Some(candidate.display().to_string()));
                }
            }
        }
        Self::cancellation_error(cancellation)?;
        Ok(None)
    }
}

fn absolutize_path(directory: &Path, host_cwd: &Path) -> PathBuf {
    let combined = if directory.as_os_str().is_empty() || directory.is_relative() {
        host_cwd.join(directory)
    } else {
        directory.to_path_buf()
    };
    let mut normalized = PathBuf::new();
    for component in combined.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if normalized.as_os_str().is_empty() {
                    normalized.push("..");
                } else {
                    normalized.pop();
                }
            }
            part => normalized.push(part.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() {
        host_cwd.to_path_buf()
    } else {
        normalized
    }
}

#[cfg(windows)]
fn windows_executable_candidates(directory: &Path, executable: &str) -> Vec<PathBuf> {
    if Path::new(executable).extension().is_some() {
        return vec![directory.join(executable)];
    }
    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    extensions
        .split(';')
        .filter(|extension| !extension.is_empty())
        .map(|extension| directory.join(format!("{executable}{extension}")))
        .collect()
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    if !std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return false;
    }
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
}

#[async_trait]
impl TerminalHostRuntime for LocalTerminalRuntime {
    fn working_directory(&self, session: &SessionId) -> String {
        self.session_cwds
            .lock()
            .expect("terminal session cwd map poisoned")
            .get(session)
            .cloned()
            .unwrap_or_else(|| self.fallback_cwd.clone())
    }

    async fn ensure_working_directory(
        &self,
        session: &SessionId,
        cancellation: &CancelToken,
    ) -> Result<String, String> {
        cancellation.throw_if_aborted().map_err(|error| error.0)?;
        let cwd = self.working_directory(session);
        let metadata = tokio::fs::metadata(&cwd).await.map_err(|error| {
            format!("terminal working directory {cwd:?} is unavailable: {error}")
        })?;
        if !metadata.is_dir() {
            return Err(format!(
                "terminal working directory {cwd:?} is not a directory"
            ));
        }
        cancellation.throw_if_aborted().map_err(|error| error.0)?;
        Ok(cwd)
    }

    async fn spawn_terminal(
        &self,
        spec: TerminalSpawnSpec,
        cancellation: &CancelToken,
    ) -> Result<Arc<dyn BrowserTerminalProcess>, String> {
        cancellation.throw_if_aborted().map_err(|error| error.0)?;
        PortablePtyProcess::spawn(spec)
            .map(|process| Arc::new(process) as Arc<dyn BrowserTerminalProcess>)
    }

    async fn confine(
        &self,
        argv: Vec<String>,
        policy: SandboxExecutionPolicy,
        cancellation: &CancelToken,
    ) -> Result<Option<Vec<String>>, String> {
        cancellation.throw_if_aborted().map_err(|error| error.0)?;
        let Some(profile) = &self.profile else {
            return Ok(None);
        };
        let confined = SandboxBridgeHandler::new(profile.clone())
            .call("sandbox/confine", json!({ "argv": argv, "policy": policy }))
            .await
            .map_err(|error| {
                serde_json::from_str::<Value>(&error)
                    .ok()
                    .and_then(|failure| failure["message"].as_str().map(str::to_owned))
                    .unwrap_or(error)
            })?;
        cancellation.throw_if_aborted().map_err(|error| error.0)?;
        confined
            .map(|confined| serde_json::from_value(confined["argv"].clone()))
            .transpose()
            .map_err(|error| format!("the sandbox returned no command: {error}"))
    }

    async fn remove_file(&self, path: &str, _grace_ms: u64) -> Result<(), String> {
        match tokio::fs::remove_file(path).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

type OutputReceiver = mpsc::Receiver<Result<Vec<u8>, String>>;
type OutputSender = mpsc::Sender<Result<Vec<u8>, String>>;
type SharedOutcome = Result<SubprocessOutcome, String>;
#[cfg(windows)]
type PtyWriter = Arc<Mutex<Box<dyn Write + Send>>>;
#[cfg(not(windows))]
type PtyWriter = Mutex<Box<dyn Write + Send>>;

/// One local PTY process adapted to the controller's process primitive.
struct PortablePtyProcess {
    pid: u32,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: PtyWriter,
    output: tokio::sync::Mutex<OutputReceiver>,
    outcome: watch::Receiver<Option<SharedOutcome>>,
    killer: Mutex<Box<dyn portable_pty::ChildKiller + Send + Sync>>,
    grace_ms: u64,
    terminate_started: AtomicBool,
    activity_revision: AtomicU64,
    activity_key: Mutex<String>,
    shell_activity: Mutex<Option<ShellActivity>>,
}

fn prepare_terminal_launch(
    spec: &TerminalSpawnSpec,
) -> Result<
    (
        Vec<String>,
        BTreeMap<OsString, OsString>,
        Option<ShellActivity>,
    ),
    String,
> {
    if spec
        .argv
        .first()
        .filter(|program| !program.is_empty())
        .is_none()
    {
        return Err("subprocess-local: terminal argv must contain a program".to_owned());
    }

    let mut target_env = terminal_child_environment(spec.env.clone());
    let activity_env: BTreeMap<String, String> = target_env
        .iter()
        .filter_map(|(key, value)| Some((key.to_str()?.to_owned(), value.to_str()?.to_owned())))
        .collect();
    let shell_activity = prepare_shell_activity(
        &ShellLaunchSpec {
            argv: spec.argv.clone(),
            shell_activity: spec.shell_activity,
        },
        &activity_env,
        cfg!(windows),
    )
    .map_err(|error| format!("subprocess-local: shell activity preparation failed: {error}"))?;
    let argv = shell_activity
        .as_ref()
        .map(|activity| activity.argv.clone())
        .unwrap_or_else(|| spec.argv.clone());
    if let Some(activity) = &shell_activity {
        target_env.extend(
            activity
                .env
                .iter()
                .map(|(key, value)| (OsString::from(key), OsString::from(value))),
        );
    }
    Ok((argv, target_env, shell_activity))
}

impl PortablePtyProcess {
    fn spawn(spec: TerminalSpawnSpec) -> Result<Self, String> {
        let (argv, target_env, shell_activity) = prepare_terminal_launch(&spec)?;
        let mut process = Self::spawn_process(&spec, argv, target_env);
        if let Ok(process) = &mut process {
            process.shell_activity = Mutex::new(shell_activity);
        } else if let Some(activity) = shell_activity {
            activity.dispose();
        }
        process
    }

    fn spawn_process(
        spec: &TerminalSpawnSpec,
        argv: Vec<String>,
        env: BTreeMap<OsString, OsString>,
    ) -> Result<Self, String> {
        let program = argv
            .first()
            .filter(|program| !program.is_empty())
            .ok_or_else(|| "subprocess-local: terminal argv must contain a program".to_owned())?;
        let system = native_pty_system();
        let pair = system
            .openpty(PtySize {
                rows: spec.rows.min(u16::MAX as usize) as u16,
                cols: spec.cols.min(u16::MAX as usize) as u16,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| error.to_string())?;
        let mut command = CommandBuilder::new(program);
        command.args(argv.iter().skip(1));
        command.cwd(&spec.cwd);
        command.env_clear();
        for (key, value) in &env {
            command.env(key, value);
        }
        command.env("TERM", &spec.terminal_type);
        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| error.to_string())?;
        drop(pair.slave);
        let pid = child.process_id().ok_or_else(|| {
            "subprocess-local: terminal child did not publish a process id".to_owned()
        })?;
        let killer = child.clone_killer();
        let (outcome_sender, outcome) = watch::channel(None::<SharedOutcome>);
        std::thread::spawn(move || {
            let result = child.wait().map(|status| SubprocessOutcome {
                exit_code: Some(status.exit_code() as i32),
                signal: status.signal().and_then(signal_number),
            });
            let _ = outcome_sender.send(Some(result.map_err(|error| error.to_string())));
        });
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|error| error.to_string())?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|error| error.to_string())?;
        let (output_sender, output_receiver) = mpsc::channel(32);
        let writer = Mutex::new(writer);
        #[cfg(windows)]
        let writer = Arc::new(writer);
        #[cfg(windows)]
        let startup_writer = writer.clone();
        std::thread::spawn(move || {
            read_terminal_output(
                reader,
                output_sender,
                #[cfg(windows)]
                startup_writer,
            )
        });
        Ok(Self {
            pid,
            master: Mutex::new(pair.master),
            writer,
            output: tokio::sync::Mutex::new(output_receiver),
            outcome,
            killer: Mutex::new(killer),
            grace_ms: spec.grace_ms,
            terminate_started: AtomicBool::new(false),
            activity_revision: AtomicU64::new(0),
            activity_key: Mutex::new(String::new()),
            shell_activity: Mutex::new(None),
        })
    }

    fn publish_activity(
        &self,
        state: SubprocessTerminalActivityState,
        evidence_revision: u64,
    ) -> SubprocessTerminalActivity {
        let key = format!("{evidence_revision}:{state:?}");
        let mut observed = self
            .activity_key
            .lock()
            .expect("terminal activity key poisoned");
        if *observed != key {
            *observed = key;
            self.activity_revision.fetch_add(1, Ordering::Relaxed);
        }
        SubprocessTerminalActivity {
            state,
            revision: self.activity_revision.load(Ordering::Relaxed),
        }
    }

    fn invalidate_shell_activity(&self) {
        if let Some(activity) = self
            .shell_activity
            .lock()
            .expect("terminal shell activity poisoned")
            .as_mut()
        {
            activity.invalidate();
        }
    }

    fn dispose_shell_activity(&self) {
        if let Some(activity) = self
            .shell_activity
            .lock()
            .expect("terminal shell activity poisoned")
            .take()
        {
            activity.dispose();
        }
    }

    async fn wait_outcome_for(&self, duration: std::time::Duration) -> bool {
        if self.outcome.borrow().is_some() {
            return true;
        }
        let mut outcome = self.outcome.clone();
        tokio::time::timeout(duration, async move {
            loop {
                if outcome.borrow().is_some() {
                    return;
                }
                if outcome.changed().await.is_err() {
                    return;
                }
            }
        })
        .await
        .is_ok()
    }

    #[cfg(unix)]
    fn signal_process_group(&self, signal: i32) -> Result<(), String> {
        let result = unsafe { libc::kill(-(self.pid as libc::pid_t), signal) };
        if result == 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            return Ok(());
        }
        Err(format!("terminal process-group signal failed: {error}"))
    }

    #[cfg(unix)]
    fn foreground_process_group(&self) -> Option<u32> {
        let fd = self
            .master
            .lock()
            .expect("terminal master poisoned")
            .as_raw_fd()?;
        match unsafe { libc::tcgetpgrp(fd) } {
            pid if pid > 0 => u32::try_from(pid).ok(),
            _ => None,
        }
    }
}

/// ConPTY can ask for the cursor position before starting the child. Return
/// None for that initial query and preserve ordinary output byte for byte.
#[cfg(windows)]
fn conpty_startup(reader: &mut dyn Read) -> std::io::Result<Option<Vec<u8>>> {
    const QUERY: &[u8] = b"\x1b[6n";
    let mut prefix = Vec::with_capacity(QUERY.len());
    for expected in QUERY {
        let mut byte = [0];
        loop {
            match reader.read(&mut byte) {
                Ok(0) => return Ok(Some(prefix)),
                Ok(_) => break,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
        prefix.push(byte[0]);
        if byte[0] != *expected {
            return Ok(Some(prefix));
        }
    }
    Ok(None)
}

fn read_terminal_output(
    mut reader: Box<dyn Read + Send>,
    output: OutputSender,
    #[cfg(windows)] writer: PtyWriter,
) {
    #[cfg(windows)]
    {
        // Never hold the input lock while waiting for the child's first byte.
        match conpty_startup(&mut *reader) {
            Ok(Some(prefix)) => {
                if !prefix.is_empty() && output.blocking_send(Ok(prefix)).is_err() {
                    return;
                }
            }
            Ok(None) => {
                let mut writer = writer.lock().expect("terminal writer poisoned");
                if let Err(error) = writer.write_all(b"\x1b[1;1R").and_then(|_| writer.flush()) {
                    let _ = output.blocking_send(Err(error.to_string()));
                    return;
                }
            }
            Err(error) => {
                let _ = output.blocking_send(Err(error.to_string()));
                return;
            }
        }
        drop(writer);
    }
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                if output.blocking_send(Ok(buffer[..count].to_vec())).is_err() {
                    break;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => {
                let _ = output.blocking_send(Err(error.to_string()));
                break;
            }
        }
    }
}

fn signal_number(signal: &str) -> Option<i32> {
    match signal {
        "SIGHUP" => Some(1),
        "SIGINT" => Some(2),
        "SIGQUIT" => Some(3),
        "SIGILL" => Some(4),
        "SIGTRAP" => Some(5),
        "SIGABRT" => Some(6),
        "SIGBUS" => Some(7),
        "SIGFPE" => Some(8),
        "SIGKILL" => Some(9),
        "SIGUSR1" => Some(10),
        "SIGSEGV" => Some(11),
        "SIGUSR2" => Some(12),
        "SIGPIPE" => Some(13),
        "SIGALRM" => Some(14),
        "SIGTERM" => Some(15),
        "SIGTSTP" => Some(18),
        _ => None,
    }
}

#[async_trait]
impl BrowserTerminalProcess for PortablePtyProcess {
    fn pid(&self) -> u32 {
        self.pid
    }

    async fn read_output(&self) -> Result<Option<Vec<u8>>, String> {
        match self.output.lock().await.recv().await {
            Some(Ok(bytes)) => Ok(Some(bytes)),
            Some(Err(error)) => Err(error),
            None => Ok(None),
        }
    }

    async fn wait_done(&self) -> Result<SubprocessOutcome, String> {
        loop {
            if let Some(result) = self.outcome.borrow().clone() {
                return result;
            }
            let mut outcome = self.outcome.clone();
            outcome
                .changed()
                .await
                .map_err(|_| "terminal outcome waiter ended".to_owned())?;
        }
    }

    async fn write(&self, data: &str) -> Result<(), String> {
        self.invalidate_shell_activity();
        let mut writer = self.writer.lock().expect("terminal writer poisoned");
        writer
            .write_all(data.as_bytes())
            .map_err(|error| error.to_string())?;
        writer.flush().map_err(|error| error.to_string())
    }

    async fn resize(&self, cols: usize, rows: usize) -> Result<(), String> {
        self.master
            .lock()
            .expect("terminal master poisoned")
            .resize(PtySize {
                rows: rows.min(u16::MAX as usize) as u16,
                cols: cols.min(u16::MAX as usize) as u16,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| error.to_string())
    }

    async fn inspect_activity(&self) -> Result<SubprocessTerminalActivity, String> {
        #[cfg(unix)]
        {
            let foreground = self.foreground_process_group();
            if foreground == Some(self.pid) {
                let shell = self
                    .shell_activity
                    .lock()
                    .expect("terminal shell activity poisoned")
                    .as_mut()
                    .map(|activity| activity.inspect(self.pid));
                if let Some(shell) = shell {
                    let state = match shell.state {
                        LocalActivityState::Idle => SubprocessTerminalActivityState::Idle,
                        LocalActivityState::Busy => SubprocessTerminalActivityState::Busy,
                        LocalActivityState::Unknown => SubprocessTerminalActivityState::Unknown,
                    };
                    return Ok(self.publish_activity(state, shell.revision));
                }
            }
            let state = match foreground {
                Some(group) if group == self.pid => SubprocessTerminalActivityState::Idle,
                Some(_) => SubprocessTerminalActivityState::Busy,
                None => SubprocessTerminalActivityState::Unknown,
            };
            return Ok(self.publish_activity(state, 0));
        }
        #[cfg(not(unix))]
        {
            Ok(self.publish_activity(SubprocessTerminalActivityState::Unknown, 0))
        }
    }

    async fn inspect_foreground(&self) -> Result<Option<SubprocessTerminalForeground>, String> {
        #[cfg(unix)]
        {
            return Ok(self.foreground_process_group().map(|process_group_id| {
                SubprocessTerminalForeground {
                    process_group_id,
                    input_waiting: false,
                }
            }));
        }
        #[cfg(not(unix))]
        {
            Ok(None)
        }
    }

    async fn signal_foreground(&self, signal: SubprocessTerminalSignal) -> Result<u32, String> {
        self.invalidate_shell_activity();
        #[cfg(unix)]
        {
            let group = self
                .foreground_process_group()
                .ok_or_else(|| "terminal foreground process group is unavailable".to_owned())?;
            let number = match signal {
                SubprocessTerminalSignal::SIGINT => libc::SIGINT,
                SubprocessTerminalSignal::SIGTERM => libc::SIGTERM,
                SubprocessTerminalSignal::SIGKILL => libc::SIGKILL,
                SubprocessTerminalSignal::SIGTSTP => libc::SIGTSTP,
                SubprocessTerminalSignal::SIGHUP => libc::SIGHUP,
            };
            let result = unsafe { libc::kill(-(group as libc::pid_t), number) };
            if result == 0 {
                return Ok(group);
            }
            return Err(format!(
                "terminal foreground signal failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        #[cfg(not(unix))]
        {
            let _ = signal;
            Err("terminal foreground signalling is not implemented on this platform".into())
        }
    }

    async fn terminate(&self) -> Result<(), String> {
        if self.terminate_started.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        #[cfg(unix)]
        self.signal_process_group(libc::SIGTERM)?;
        #[cfg(not(unix))]
        {
            self.killer
                .lock()
                .expect("terminal killer poisoned")
                .kill()
                .map_err(|error| error.to_string())?;
        }
        if self
            .wait_outcome_for(std::time::Duration::from_millis(self.grace_ms))
            .await
        {
            self.dispose_shell_activity();
            return Ok(());
        }
        #[cfg(unix)]
        self.signal_process_group(libc::SIGKILL)?;
        self.killer
            .lock()
            .expect("terminal killer poisoned")
            .kill()
            .map_err(|error| error.to_string())?;
        self.dispose_shell_activity();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_api_terminal_controller::units::u004b::types::TerminalSandboxMode;

    #[cfg(unix)]
    #[tokio::test]
    async fn ensure_working_directory_preserves_the_recorded_symlink_path() {
        let root =
            std::env::temp_dir().join(format!("dsh-terminal-cwd-test-{}", uuid::Uuid::new_v4()));
        let real = root.join("real");
        let link = root.join("link");
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let session = "session-symlink".to_owned();
        let cwds = Arc::new(Mutex::new(HashMap::from([(
            session.clone(),
            link.display().to_string(),
        )])));
        let runtime = LocalTerminalRuntime::new(root.display().to_string(), cwds);
        let cwd = runtime
            .ensure_working_directory(&session, &CancelToken::new())
            .await
            .expect("symlinked working directory validates");
        assert_eq!(cwd, link.display().to_string());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// An Agent terminal in a confined mode writes inside its workspace only.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn the_profiles_sandbox_confines_an_agent_command() {
        use dsh_sandbox_sandbox_local::units::u110b::{Config, LocalSandboxProvider};
        struct Sandbox;
        #[async_trait]
        impl dsh_cordis::Plugin for Sandbox {
            fn name(&self) -> &'static str {
                "sandbox"
            }
            async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
                let provider = LocalSandboxProvider::new(Config::default());
                ctx.provide("sandbox", Arc::new(provider.map_err(dsh_prelude::anyhow::Error::msg)?))?;
                Ok(())
            }
        }
        let mut profile = dsh_cordis::Runtime::new();
        profile.mount(&Sandbox).await.unwrap();
        // The temporary folder is writable in every mode, so the refused file
        // goes beside this source file.
        let work = tempfile::tempdir().unwrap();
        let outside = Path::new(env!("CARGO_MANIFEST_DIR")).join("sandbox-probe-must-not-exist");
        let runtime =
            LocalTerminalRuntime::with_sandbox("/", TerminalSessionCwdMap::default(), Some(profile.weak_services()));
        let script = format!("touch '{}/in'; touch '{}'", work.path().display(), outside.display());
        let policy = SandboxExecutionPolicy {
            mode: TerminalSandboxMode::WorkspaceWrite,
            workspace_root: work.path().display().to_string(),
            additional_writable_roots: None,
            session_id: None,
        };
        let argv = vec!["/bin/sh".into(), "-c".into(), script];
        let confined = runtime.confine(argv, policy, &CancelToken::new()).await.unwrap().unwrap();
        std::process::Command::new(&confined[0]).args(&confined[1..]).output().unwrap();
        let escaped = outside.exists();
        let _ = std::fs::remove_file(&outside);
        assert!(work.path().join("in").exists() && !escaped);
    }

    #[test]
    fn relative_path_entries_resolve_against_the_host_cwd_like_the_oracle() {
        assert_eq!(
            absolutize_path(Path::new("bin/../lib"), Path::new("/host/work")),
            PathBuf::from("/host/work/lib")
        );
        assert_eq!(
            absolutize_path(Path::new(""), Path::new("/host/work")),
            PathBuf::from("/host/work")
        );
        assert_eq!(
            absolutize_path(Path::new("/opt/../bin"), Path::new("/host/work")),
            PathBuf::from("/bin")
        );
    }

    #[cfg(windows)]
    #[test]
    fn conpty_answers_only_the_initial_cursor_query() {
        let mut input = &b"\x1b[6nprompt"[..];
        assert!(conpty_startup(&mut input).unwrap().is_none());
        assert_eq!(input, b"prompt");
        for bytes in [&b"\x1b[2Jtext"[..], &b"\x1b["[..], &b"prompt"[..]] {
            let mut input = bytes;
            let mut prefix = conpty_startup(&mut input).unwrap().unwrap();
            prefix.extend(input);
            assert_eq!(prefix, bytes);
        }
    }

    #[test]
    fn terminal_launch_layers_explicit_env_over_scrubbed_parent_and_prepares_zsh() {
        unsafe {
            std::env::set_var("DSH_TERMINAL_V38_AMBIENT_TEST", "stale");
            std::env::set_var("TERMINAL_V38_AMBIENT_TOKEN", "secret");
        }
        let spec = TerminalSpawnSpec {
            argv: vec!["/bin/zsh".into(), "-i".into()],
            cwd: "/".into(),
            rows: 24,
            cols: 80,
            terminal_type: "xterm-256color".into(),
            env: BTreeMap::from([
                ("DSH_SESSION_ID".to_owned(), "session".to_owned()),
                (
                    "TERMINAL_V38_EXPLICIT_TOKEN".to_owned(),
                    "deliberate".to_owned(),
                ),
            ]),
            shell_activity: true,
            grace_ms: 100,
        };
        let prepared = prepare_terminal_launch(&spec);
        unsafe {
            std::env::remove_var("DSH_TERMINAL_V38_AMBIENT_TEST");
            std::env::remove_var("TERMINAL_V38_AMBIENT_TOKEN");
        }
        let (argv, env, activity) = prepared.expect("zsh launch preparation");
        assert_eq!(argv, vec!["/bin/zsh", "-i"]);
        assert_eq!(
            env.get(std::ffi::OsStr::new("DSH_SESSION_ID"))
                .and_then(|value| value.to_str()),
            Some("session")
        );
        assert_eq!(
            env.get(std::ffi::OsStr::new("TERMINAL_V38_EXPLICIT_TOKEN"))
                .and_then(|value| value.to_str()),
            Some("deliberate")
        );
        assert!(!env.contains_key(std::ffi::OsStr::new("DSH_TERMINAL_V38_AMBIENT_TEST")));
        assert!(!env.contains_key(std::ffi::OsStr::new("TERMINAL_V38_AMBIENT_TOKEN")));
        let activity = activity.expect("zsh shell activity integration");
        let private = activity
            .env
            .get("ZDOTDIR")
            .expect("zsh integration redirects ZDOTDIR")
            .clone();
        assert!(Path::new(&private).exists());
        activity.dispose();
        assert!(!Path::new(&private).exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn zsh_shell_activity_reaches_idle_and_input_invalidates_prompt_evidence() {
        if !is_executable_file(Path::new("/bin/zsh")) {
            return;
        }
        let home =
            std::env::temp_dir().join(format!("dsh-terminal-zsh-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join(".zshrc"), "").unwrap();
        let process = PortablePtyProcess::spawn(TerminalSpawnSpec {
            argv: vec!["/bin/zsh".into(), "-i".into()],
            cwd: home.display().to_string(),
            rows: 24,
            cols: 80,
            terminal_type: "xterm-256color".into(),
            env: BTreeMap::from([("HOME".to_owned(), home.display().to_string())]),
            shell_activity: true,
            grace_ms: 100,
        })
        .expect("interactive zsh spawns");
        let private = process
            .shell_activity
            .lock()
            .expect("terminal shell activity poisoned")
            .as_ref()
            .and_then(|activity| activity.env.get("ZDOTDIR").cloned())
            .expect("zsh integration redirects ZDOTDIR");

        let mut state = SubprocessTerminalActivityState::Unknown;
        for _ in 0..40 {
            state = process
                .inspect_activity()
                .await
                .expect("activity inspection succeeds")
                .state;
            if state == SubprocessTerminalActivityState::Idle {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(state, SubprocessTerminalActivityState::Idle);

        process.write("sleep 1\r").await.expect("input writes");
        let invalidated = process
            .inspect_activity()
            .await
            .expect("post-input inspection succeeds")
            .state;
        assert_ne!(invalidated, SubprocessTerminalActivityState::Idle);
        process.terminate().await.expect("zsh terminates");
        assert!(!Path::new(&private).exists());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[tokio::test]
    async fn local_shell_discovery_resolves_posix_shell() {
        let runtime = LocalTerminalRuntime::new(
            std::env::temp_dir().display().to_string(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        let cancellation = CancelToken::new();
        if cfg!(windows) {
            return;
        }
        let shell = runtime
            .resolve_executable("sh", &cancellation)
            .await
            .expect("shell lookup transport succeeds");
        assert!(shell.is_some(), "sh should resolve on POSIX test hosts");
    }
}
