//! Local production terminal runtime behind the terminal-controller seam.
//!
//! The controller owns session accounting, validation, stream lifecycle, and
//! publication. This adapter owns only local shell/executable discovery and PTY
//! process primitives. `portable-pty` supplies the PTY allocation and child
//! launch; POSIX foreground/process-group operations stay cfg-gated.

use std::collections::HashMap;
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
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use tokio::sync::{mpsc, watch};

use dsh_subprocess_subprocess::units::u111c::{merge_child_env, scrubbed_parent_env};
use dsh_subprocess_subprocess_local::units::u104a::{
    ShellActivity, ShellLaunchSpec, prepare_shell_activity,
};

/// Shared synchronous map of session ids to their durable initial working
/// directories. `BrowserBackend` owns writes; the runtime only reads it.
pub type TerminalSessionCwdMap = Arc<Mutex<HashMap<String, String>>>;

/// Local execution environment used by the browser/desktop Host composition.
pub struct LocalTerminalRuntime {
    fallback_cwd: String,
    session_cwds: TerminalSessionCwdMap,
}

impl LocalTerminalRuntime {
    pub fn new(fallback_cwd: impl Into<String>, session_cwds: TerminalSessionCwdMap) -> Arc<Self> {
        Arc::new(Self {
            fallback_cwd: fallback_cwd.into(),
            session_cwds,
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
        #[cfg(windows)]
        {
            let default_shell = std::env::var("ComSpec")
                .ok()
                .filter(|value| !value.is_empty());
            return Ok(SubprocessTerminalEnvironment {
                platform: SubprocessPlatform::Windows,
                default_shell,
            });
        }
        #[cfg(not(windows))]
        {
            let default_shell = std::env::var("SHELL")
                .ok()
                .filter(|value| !value.is_empty())
                .or_else(passwd_shell);
            return Ok(SubprocessTerminalEnvironment {
                platform: SubprocessPlatform::Posix,
                default_shell,
            });
        }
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
        let path_env = std::env::var_os("PATH").unwrap_or_default();
        for directory in std::env::split_paths(&path_env) {
            Self::cancellation_error(cancellation)?;
            let directory = if directory.as_os_str().is_empty() {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
            } else {
                directory
            };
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

/// The account's login shell from the passwd entry, matching the oracle's
/// `userInfo().shell` fallback when `SHELL` is absent or empty.
#[cfg(not(windows))]
fn passwd_shell() -> Option<String> {
    // SAFETY: getpwuid returns a pointer to a static passwd entry owned by the
    // C library; it is read-only here and never freed.
    let entry = unsafe { libc::getpwuid(libc::getuid()) };
    if entry.is_null() {
        return None;
    }
    let shell = unsafe { (*entry).pw_shell };
    if shell.is_null() {
        return None;
    }
    let bytes = unsafe { std::ffi::CStr::from_ptr(shell) }.to_bytes();
    let value = String::from_utf8_lossy(bytes).into_owned();
    (!value.is_empty()).then_some(value)
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    let Ok(c_path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // The oracle verifies execute permission with access(X_OK) rather than
    // trusting mode bits: ACLs and group membership decide the effective right.
    // SAFETY: c_path is a valid NUL-terminated string for the duration of the call.
    let permitted = unsafe { libc::access(c_path.as_ptr(), libc::X_OK) };
    permitted == 0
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
        tokio::fs::canonicalize(&cwd)
            .await
            .map(|path| path.display().to_string())
            .map_err(|error| {
                format!("terminal working directory {cwd:?} does not resolve: {error}")
            })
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
        _argv: Vec<String>,
        _policy: SandboxExecutionPolicy,
        cancellation: &CancelToken,
    ) -> Result<Option<Vec<String>>, String> {
        cancellation.throw_if_aborted().map_err(|error| error.0)?;
        Ok(None)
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

/// One local PTY process adapted to the controller's process primitive.
struct PortablePtyProcess {
    pid: u32,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    output: tokio::sync::Mutex<OutputReceiver>,
    outcome: watch::Receiver<Option<SharedOutcome>>,
    killer: Mutex<Box<dyn portable_pty::ChildKiller + Send + Sync>>,
    grace_ms: u64,
    terminate_started: AtomicBool,
    activity_revision: AtomicU64,
    /// Shell-integration startup files for a plain interactive bash/zsh launch.
    /// Owned here so termination removes the private directory exactly once.
    shell_activity: Mutex<Option<ShellActivity>>,
}

/// Build the child environment the way the oracle's `childEnv` does: the
/// scrubbed ambient base (credential-shaped names and ambient `DSH_*` removed,
/// proxy routing restored when active) with the caller's explicit entries
/// merged over it. The scrubbed base is complete, so the PTY command never
/// inherits the raw parent environment.
fn terminal_child_env(spec: &TerminalSpawnSpec) -> std::collections::BTreeMap<String, String> {
    let merged = merge_child_env(
        scrubbed_parent_env(),
        spec.env
            .iter()
            .map(|(key, value)| (std::ffi::OsString::from(key), Some(std::ffi::OsString::from(value)))),
    );
    // Node decodes environment bytes as UTF-8 with replacement, so lossy
    // conversion here matches the oracle for non-UTF-8 ambient entries.
    merged
        .into_iter()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

impl PortablePtyProcess {
    fn spawn(spec: TerminalSpawnSpec) -> Result<Self, String> {
        let program = spec
            .argv
            .first()
            .filter(|program| !program.is_empty())
            .ok_or_else(|| "subprocess-local: terminal argv must contain a program".to_owned())?;
        let env = terminal_child_env(&spec);
        // Opt-in bash/zsh startup integration: a plain `[shell, -i]` launch is
        // rewritten so the shell keeps sourcing the user's startup files while
        // prompt hooks publish lifecycle evidence. Custom arguments and wrapped
        // executables stay unmodified, exactly like the oracle.
        let mut argv = spec.argv.clone();
        let mut env = env;
        let mut shell_activity = None;
        if spec.shell_activity {
            let launch = ShellLaunchSpec {
                argv: argv.clone(),
                shell_activity: true,
            };
            if let Some(integration) =
                prepare_shell_activity(&launch, &env, cfg!(windows)).map_err(|error| {
                    format!("subprocess-local: shell integration setup failed: {error}")
                })?
            {
                argv = integration.argv.clone();
                env = integration.env.clone();
                shell_activity = Some(integration);
            }
        }
        let program = argv.first().filter(|program| !program.is_empty()).unwrap_or(program);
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
        command.env("PWD", &spec.cwd);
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
        std::thread::spawn(move || read_terminal_output(reader, output_sender));
        Ok(Self {
            pid,
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            output: tokio::sync::Mutex::new(output_receiver),
            outcome,
            killer: Mutex::new(killer),
            grace_ms: spec.grace_ms,
            terminate_started: AtomicBool::new(false),
            activity_revision: AtomicU64::new(0),
            shell_activity: Mutex::new(shell_activity),
        })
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

fn read_terminal_output(mut reader: Box<dyn Read + Send>, output: OutputSender) {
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
        if let Some(activity) = self.shell_activity.lock().expect("shell activity poisoned").as_mut()
        {
            activity.invalidate();
        }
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
        let revision = self.activity_revision.fetch_add(1, Ordering::Relaxed) + 1;
        #[cfg(unix)]
        {
            let state = match self.foreground_process_group() {
                Some(group) if group == self.pid => SubprocessTerminalActivityState::Idle,
                Some(_) => SubprocessTerminalActivityState::Busy,
                None => SubprocessTerminalActivityState::Unknown,
            };
            return Ok(SubprocessTerminalActivity { state, revision });
        }
        #[cfg(not(unix))]
        {
            Ok(SubprocessTerminalActivity {
                state: SubprocessTerminalActivityState::Unknown,
                revision,
            })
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
        if let Some(activity) = self.shell_activity.lock().expect("shell activity poisoned").as_mut()
        {
            activity.invalidate();
        }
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

impl PortablePtyProcess {
    /// Remove the private shell-integration startup directory exactly once.
    fn dispose_shell_activity(&self) {
        if let Some(activity) = self
            .shell_activity
            .lock()
            .expect("shell activity poisoned")
            .take()
        {
            activity.dispose();
        }
    }
}

impl Drop for PortablePtyProcess {
    fn drop(&mut self) {
        // RAII backstop for the private integration files: termination is the
        // documented owner, but a dropped handle must never leak the directory.
        if let Ok(mut guard) = self.shell_activity.lock()
            && let Some(activity) = guard.take()
        {
            activity.dispose();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn spawn_spec(argv: &[&str]) -> TerminalSpawnSpec {
        TerminalSpawnSpec {
            argv: argv.iter().map(|arg| (*arg).to_owned()).collect(),
            cwd: std::env::temp_dir().display().to_string(),
            rows: 24,
            cols: 80,
            terminal_type: "xterm-256color".into(),
            env: Default::default(),
            shell_activity: true,
            grace_ms: 500,
        }
    }

    #[test]
    fn explicit_env_entries_merge_over_the_scrubbed_base() {
        let mut spec = spawn_spec(&["/bin/sh", "-i"]);
        spec.env
            .insert("DSH_SESSION_ID".into(), "session-explicit".into());
        spec.env.insert("AMBIENT_KEY".into(), "explicit-wins".into());
        let env = terminal_child_env(&spec);
        // Explicit `DSH_*` and credential-shaped entries survive the scrub by
        // deliberate caller opt-in, matching the oracle's childEnv.
        assert_eq!(env.get("DSH_SESSION_ID"), Some(&"session-explicit".to_owned()));
        assert_eq!(env.get("AMBIENT_KEY"), Some(&"explicit-wins".to_owned()));
        // Ambient harness facts never leak implicitly.
        assert!(!env.contains_key("DSH_SUBPROCESS_RUNNER"));
    }

    /// Live end-to-end launch of a plain interactive bash through the shell
    /// integration: the rewrite must keep user startup files sourcing, the
    /// prompt hooks must publish lifecycle evidence, and termination must
    /// remove the private directory. Ignored by default because it spawns a
    /// real PTY shell; run explicitly on unix hosts with bash >= 4.4.
    #[cfg(unix)]
    #[tokio::test]
    #[ignore]
    async fn bash_integration_publishes_activity_and_cleans_up() {
        let bash = ["/opt/homebrew/bin/bash", "/usr/local/bin/bash", "/bin/bash"]
            .iter()
            .find(|path| Path::new(path).exists())
            .map(|path| (*path).to_owned());
        let Some(bash) = bash else { return };
        let mut spec = spawn_spec(&[&bash, "-i"]);
        spec.env.insert("DSH_SESSION_ID".into(), "test-session".into());
        let process = PortablePtyProcess::spawn(spec).expect("spawn integrated bash");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut integrated = false;
        while std::time::Instant::now() < deadline {
            let idle = {
                let mut guard = process.shell_activity.lock().expect("shell activity poisoned");
                guard.as_mut().is_some_and(|activity| {
                    activity.inspect(process.pid).state
                        == dsh_subprocess_subprocess_local::units::u104a::TerminalActivityState::Idle
                })
            };
            if idle {
                integrated = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        process.terminate().await.expect("terminate");
        assert!(
            process
                .shell_activity
                .lock()
                .expect("shell activity poisoned")
                .is_none(),
            "termination disposes the integration directory"
        );
        // bash 3.2 (macOS /bin/bash) does not support the integration hooks;
        // the script itself refuses them, so only bash >= 4.4 can publish.
        if bash != "/bin/bash" {
            assert!(integrated, "bash integration published idle evidence");
        }
    }
}
