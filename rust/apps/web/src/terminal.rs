//! Local production terminal runtime behind the terminal-controller seam.
//!
//! The controller owns session accounting, validation, stream lifecycle, and
//! publication. This adapter owns only local shell/executable discovery and PTY
//! process primitives. `portable-pty` supplies the PTY allocation and child
//! launch; POSIX foreground/process-group operations stay cfg-gated.

use std::collections::{BTreeMap, HashMap};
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
use dsh_subprocess_subprocess_local::units::u104a::{
    ShellActivity, ShellLaunchSpec, TerminalActivityState as ShellIntegrationState, child_env,
    prepare_shell_activity,
};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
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
                .or_else(posix_user_shell);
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

#[cfg(unix)]
fn posix_user_shell() -> Option<String> {
    use std::ffi::CStr;

    let passwd = unsafe { libc::getpwuid(libc::getuid()) };
    if passwd.is_null() {
        return None;
    }
    let shell = unsafe { (*passwd).pw_shell };
    if shell.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(shell) }
        .to_str()
        .ok()
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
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
        // Oracle `workingDirectory.ensure` validates the recorded path but
        // returns its exact recorded spelling; canonicalization belongs to
        // explicit `set`, not to terminal launch validation. In particular, a
        // symlinked project path remains the shell's stable logical cwd.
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
    shell_activity: Mutex<Option<ShellActivity>>,
}

fn prepare_terminal_launch(
    spec: &TerminalSpawnSpec,
) -> Result<(Vec<String>, BTreeMap<String, String>, Option<ShellActivity>), String> {
    let base_env = child_env(spec.env.clone(), cfg!(windows));
    let shell_activity = prepare_shell_activity(
        &ShellLaunchSpec {
            argv: spec.argv.clone(),
            shell_activity: spec.shell_activity,
        },
        &base_env,
        cfg!(windows),
    )
    .map_err(|error| error.to_string())?;
    if let Some(activity) = shell_activity {
        let argv = activity.argv.clone();
        let env = activity.env.clone();
        Ok((argv, env, Some(activity)))
    } else {
        Ok((spec.argv.clone(), base_env, None))
    }
}

impl PortablePtyProcess {
    fn spawn(spec: TerminalSpawnSpec) -> Result<Self, String> {
        let (argv, env, shell_activity) = prepare_terminal_launch(&spec)?;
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
        // CommandBuilder snapshots the unscrubbed parent environment when it
        // is constructed. Replace that snapshot with the canonical scrubbed
        // child base plus this terminal's explicit overlay rather than leaking
        // ambient credentials or stale DSH_* facts.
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
        if self.outcome.borrow().is_some() {
            return Err("terminal process has exited".into());
        }
        if let Some(activity) = self
            .shell_activity
            .lock()
            .expect("terminal shell activity poisoned")
            .as_mut()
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
        if self.outcome.borrow().is_some() {
            return Err("terminal process has exited".into());
        }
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
            let shell_observation = self
                .shell_activity
                .lock()
                .expect("terminal shell activity poisoned")
                .as_mut()
                .map(|activity| activity.inspect(self.pid));
            let shell_state = shell_observation.and_then(|observation| match observation.state {
                ShellIntegrationState::Idle => Some(SubprocessTerminalActivityState::Idle),
                ShellIntegrationState::Busy => Some(SubprocessTerminalActivityState::Busy),
                ShellIntegrationState::Unknown => None,
            });
            let state = match self.foreground_process_group() {
                Some(group) if group == self.pid => {
                    shell_state.unwrap_or(SubprocessTerminalActivityState::Unknown)
                }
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
        #[cfg(unix)]
        {
            if let Some(activity) = self
                .shell_activity
                .lock()
                .expect("terminal shell activity poisoned")
                .as_mut()
            {
                activity.invalidate();
            }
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
    /// Remove private shell-integration startup files after process quiescence.
    /// Taking the value also makes the ShellActivity RAII drop exact-once when
    /// termination and handle drop race.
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
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[cfg(unix)]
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

    #[cfg(unix)]
    #[test]
    fn posix_user_shell_falls_back_to_the_passwd_database() {
        assert!(posix_user_shell().is_some_and(|shell| shell.starts_with('/')));
    }

    #[test]
    fn terminal_launch_layers_explicit_env_over_the_scrubbed_parent_and_cleans_rc_files() {
        unsafe {
            std::env::set_var("DSH_TERMINAL_AMBIENT_TEST", "stale");
            std::env::set_var("TERMINAL_AMBIENT_TEST_TOKEN", "secret");
        }
        let spec = TerminalSpawnSpec {
            argv: vec!["/bin/zsh".into(), "-i".into()],
            cwd: "/".into(),
            rows: 24,
            cols: 80,
            terminal_type: "xterm-256color".into(),
            env: BTreeMap::from([
                ("DSH_SESSION_ID".to_owned(), "session".to_owned()),
                ("PAGER".to_owned(), "cat".to_owned()),
            ]),
            shell_activity: true,
            grace_ms: 100,
        };
        let prepared = prepare_terminal_launch(&spec);
        unsafe {
            std::env::remove_var("DSH_TERMINAL_AMBIENT_TEST");
            std::env::remove_var("TERMINAL_AMBIENT_TEST_TOKEN");
        }
        let (argv, env, activity) = prepared.expect("zsh launch preparation");
        assert_eq!(argv, vec!["/bin/zsh", "-i"]);
        assert_eq!(
            env.get("DSH_SESSION_ID").map(String::as_str),
            Some("session")
        );
        assert_eq!(env.get("PAGER").map(String::as_str), Some("cat"));
        assert!(!env.contains_key("DSH_TERMINAL_AMBIENT_TEST"));
        assert!(!env.contains_key("TERMINAL_AMBIENT_TEST_TOKEN"));
        let private = env
            .get("ZDOTDIR")
            .expect("zsh integration redirects ZDOTDIR")
            .clone();
        assert!(Path::new(&private).exists());
        assert!(activity.is_some());
        drop(activity);
        assert!(!Path::new(&private).exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "spawns a real interactive zsh on the host"]
    async fn live_zsh_terminal_sources_user_rc_with_cwd_and_scrubbed_env() {
        if !Path::new("/bin/zsh").exists() {
            return;
        }
        let root =
            std::env::temp_dir().join(format!("dsh-terminal-live-zsh-{}", uuid::Uuid::new_v4()));
        let real = root.join("real");
        let link = root.join("link");
        let user_zdotdir = root.join("user-zdotdir");
        let probe = root.join("probe");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::create_dir_all(&user_zdotdir).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        std::fs::write(
            user_zdotdir.join(".zshenv"),
            format!(
                "print -r -- \"${{PWD}}|${{DSH_SESSION_ID:-missing}}|${{DSH_TERMINAL_LIVE_AMBIENT_TEST:-missing}}|${{TERMINAL_LIVE_TOKEN:-missing}}|${{PAGER:-missing}}\" > {}\n",
                probe.display()
            ),
        )
        .unwrap();
        unsafe {
            std::env::set_var("DSH_TERMINAL_LIVE_AMBIENT_TEST", "stale");
            std::env::set_var("TERMINAL_LIVE_TOKEN", "secret");
        }
        let process = PortablePtyProcess::spawn(TerminalSpawnSpec {
            argv: vec!["/bin/zsh".into(), "-i".into()],
            cwd: link.display().to_string(),
            rows: 24,
            cols: 80,
            terminal_type: "xterm-256color".into(),
            env: BTreeMap::from([
                ("DSH_SESSION_ID".to_owned(), "live-session".to_owned()),
                ("PAGER".to_owned(), "cat".to_owned()),
                ("ZDOTDIR".to_owned(), user_zdotdir.display().to_string()),
            ]),
            shell_activity: true,
            grace_ms: 100,
        })
        .expect("live zsh spawns");
        unsafe {
            std::env::remove_var("DSH_TERMINAL_LIVE_AMBIENT_TEST");
            std::env::remove_var("TERMINAL_LIVE_TOKEN");
        }
        for _ in 0..50 {
            if probe.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let observed = std::fs::read_to_string(&probe).expect("user .zshenv wrote probe");
        process.terminate().await.expect("live zsh terminates");
        let fields = observed.trim().split('|').collect::<Vec<_>>();
        let real = real.canonicalize().unwrap();
        assert!(
            fields[0] == link.display().to_string() || fields[0] == real.display().to_string(),
            "zsh starts in the requested working directory: {observed}"
        );
        let expected: &[&str] = &["live-session", "missing", "missing", "cat"];
        assert_eq!(fields.len(), 5, "probe field count: {observed}");
        assert_eq!(
            &fields[1..],
            expected,
            "explicit terminal env survives while ambient credentials and DSH state scrub"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    async fn read_terminal_until(
        process: &PortablePtyProcess,
        needle: &str,
    ) -> Result<String, String> {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            let mut text = String::new();
            loop {
                if text.contains(needle) {
                    return Ok(text);
                }
                match process.read_output().await {
                    Ok(Some(bytes)) => text.push_str(&String::from_utf8_lossy(&bytes)),
                    Ok(None) => return Err(format!("terminal ended before {needle:?}: {text}")),
                    Err(error) => return Err(error),
                }
            }
        })
        .await
        .map_err(|_| format!("timed out waiting for {needle:?}"))?
    }

    /// Live POSIX PTY proof for the two resize edges the unit harness cannot
    /// observe through mocks: initial winsize is present before exec, and
    /// TIOCSWINSZ reaches the foreground process group as SIGWINCH. POSIX may
    /// coalesce rapid same-numbered signals, so the test requires signal
    /// evidence plus the final winsize rather than a one-to-one signal count.
    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "spawns a real local PTY; run explicitly during host validation"]
    async fn posix_resize_reaches_foreground_application_as_sigwinch() {
        let script = "printf 'INITIAL %s\\n' \"$(stty size)\"; trap 'printf \"WINCH %s\\n\" \"$(stty size)\"' WINCH; printf 'READY\\n'; while IFS= read -r line; do case \"$line\" in report*) printf 'SIZE %s\\n' \"$(stty size)\";; quit*) exit 0;; esac; done";
        let process = PortablePtyProcess::spawn(TerminalSpawnSpec {
            argv: vec!["/bin/bash".into(), "-c".into(), script.into()],
            cwd: std::env::temp_dir().display().to_string(),
            rows: 31,
            cols: 97,
            terminal_type: "dumb".into(),
            env: Default::default(),
            shell_activity: false,
            grace_ms: 200,
        })
        .expect("spawn live bash PTY");

        let initial = read_terminal_until(&process, "READY")
            .await
            .expect("shell readiness");
        assert!(
            initial.contains("INITIAL 31 97"),
            "initial spawn winsize missing from {initial:?}"
        );

        for (cols, rows) in [(99, 33), (101, 35), (111, 41)] {
            process.resize(cols, rows).await.expect("resize live PTY");
        }
        process.write("report\n").await.expect("request final size");
        let resized = read_terminal_until(&process, "SIZE 41 111")
            .await
            .expect("final winsize report");
        assert!(
            resized.contains("WINCH"),
            "resize did not deliver SIGWINCH evidence: {resized:?}"
        );

        process.write("quit\n").await.expect("quit live shell");
        let drained = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                match process.read_output().await {
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(error) => panic!("live PTY output failed: {error}"),
                }
            }
        })
        .await;
        assert!(drained.is_ok(), "live shell did not drain and exit");
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(2), process.wait_done())
            .await
            .expect("live shell outcome timed out")
            .expect("live shell outcome failed");
        assert_eq!(outcome.exit_code, Some(0));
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
