//! Session-owned user terminals with the execution environment's system-user permissions.
//!
//! Cordis service registration and Typert method decoration are integration concerns outside this unit. This is
//! the complete host behavior core: validation, idempotent allocation, capacity accounting, shell resolution,
//! launch metadata, retention wiring, roster publication, rename/close ownership and agent access.

use super::agent::{AgentTerminalHandle, AgentTerminalRequest};
use super::retention::{RetentionFuture, TerminalRetention};
use super::shells::{TerminalShellRuntime, discover_shells, find_shell, resolve_shell};
use super::signal::CancelToken;
use super::terminal::{BrowserTerminal, BrowserTerminalProcess, TerminalInputLimits};
use super::types::{
    RemoteError, RemoteUplinkWindow, SandboxExecutionPolicy, SessionId,
    SubprocessTerminalActivityState, TerminalCreateRequest, TerminalEnvironment, TerminalFrame,
    TerminalInput, TerminalParty, TerminalProcessState, TerminalSandboxMode, TerminalScreenPage,
    TerminalScreenRequest, TerminalShell, WebTerminalId, WebTerminalInfo, valid_terminal_identity,
};
use dsh_prelude::tokio::sync::{Notify, mpsc, watch};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::sync::{Arc, Mutex};

/// Deployment limits and an optional shell profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalControllerConfig {
    pub shell: Option<TerminalShell>,
    pub shell_candidates: Vec<String>,
    pub max_terminals: usize,
    pub max_agent_terminals: usize,
    pub max_cols: usize,
    pub max_rows: usize,
    pub scrollback: usize,
    pub max_buffered_bytes: usize,
    pub max_input_bytes: usize,
    pub dispose_grace_ms: u64,
    pub unattended_timeout_ms: u64,
    pub activity_poll_interval_ms: u64,
    pub cleanup_retry_ms: u64,
}

impl Default for TerminalControllerConfig {
    fn default() -> Self {
        Self {
            shell: None,
            shell_candidates: ["zsh", "bash", "fish", "pwsh", "powershell", "cmd"]
                .iter()
                .map(ToString::to_string)
                .collect(),
            max_terminals: 8,
            max_agent_terminals: 4,
            max_cols: 500,
            max_rows: 200,
            scrollback: 1000,
            max_buffered_bytes: 2 * 1024 * 1024,
            max_input_bytes: 64 * 1024,
            dispose_grace_ms: 1000,
            unattended_timeout_ms: 7_200_000,
            activity_poll_interval_ms: 30_000,
            cleanup_retry_ms: 60_000,
        }
    }
}

/// Fully specified terminal process launch passed to the subprocess provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalSpawnSpec {
    pub argv: Vec<String>,
    pub cwd: String,
    pub rows: usize,
    pub cols: usize,
    pub terminal_type: String,
    pub env: BTreeMap<String, String>,
    pub shell_activity: bool,
    pub grace_ms: u64,
}

/// Host execution-environment seam used by this controller. Implementations bridge subprocess, working-directory
/// and sandbox providers while keeping the controller's business rules in this package.
#[dsh_prelude::async_trait]
pub trait TerminalHostRuntime: TerminalShellRuntime {
    fn working_directory(&self, session: &SessionId) -> String;
    async fn ensure_working_directory(
        &self,
        session: &SessionId,
        cancellation: &CancelToken,
    ) -> Result<String, String>;
    async fn spawn_terminal(
        &self,
        spec: TerminalSpawnSpec,
        cancellation: &CancelToken,
    ) -> Result<Arc<dyn BrowserTerminalProcess>, String>;
    /// Confine argv for a non-danger policy. `Ok(None)` means no sandbox provider exists.
    async fn confine(
        &self,
        argv: Vec<String>,
        policy: SandboxExecutionPolicy,
        cancellation: &CancelToken,
    ) -> Result<Option<Vec<String>>, String>;
    async fn remove_file(&self, path: &str, grace_ms: u64) -> Result<(), String>;
}

/// Host-controller failures. Domain errors carry the exact typed-remote code; validation failures are ordinary errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalControllerError {
    Remote(RemoteError),
    Validation(String),
    Execution(String),
    Cancelled(String),
}

impl TerminalControllerError {
    fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }

    fn execution(message: impl Into<String>) -> Self {
        Self::Execution(message.into())
    }
}

impl Display for TerminalControllerError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Remote(error) => error.fmt(formatter),
            Self::Validation(message) | Self::Execution(message) | Self::Cancelled(message) => {
                formatter.write_str(message)
            }
        }
    }
}

impl Error for TerminalControllerError {}

pub type ControllerResult<T> = Result<T, TerminalControllerError>;

struct PendingCreation {
    sender: watch::Sender<Option<ControllerResult<WebTerminalInfo>>>,
    receiver: watch::Receiver<Option<ControllerResult<WebTerminalInfo>>>,
}

impl PendingCreation {
    fn new() -> Self {
        let (sender, receiver) = watch::channel(None);
        Self { sender, receiver }
    }

    async fn wait(&self) -> ControllerResult<WebTerminalInfo> {
        let mut receiver = self.receiver.clone();
        loop {
            if let Some(result) = receiver.borrow().clone() {
                return result;
            }
            if receiver.changed().await.is_err() {
                return Err(TerminalControllerError::execution(
                    "Terminal creation settlement was dropped",
                ));
            }
        }
    }

    fn complete(&self, result: ControllerResult<WebTerminalInfo>) {
        let _ = self.sender.send(Some(result));
    }
}

struct TerminalAllocation {
    info: WebTerminalInfo,
    cleanup: Arc<TerminalRetention>,
}

struct OwnedSession {
    lifetime: CancelToken,
    closed_ids: Mutex<HashSet<WebTerminalId>>,
    terminals: Mutex<HashMap<WebTerminalId, Arc<BrowserTerminal>>>,
    pending: Mutex<HashMap<WebTerminalId, Arc<PendingCreation>>>,
    allocations: Mutex<HashMap<WebTerminalId, TerminalAllocation>>,
    agent_pending: Mutex<HashSet<WebTerminalId>>,
}

impl OwnedSession {
    fn new() -> Self {
        Self {
            lifetime: CancelToken::new(),
            closed_ids: Mutex::new(HashSet::new()),
            terminals: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            allocations: Mutex::new(HashMap::new()),
            agent_pending: Mutex::new(HashSet::new()),
        }
    }
}

struct TerminalLaunch {
    argv: Vec<String>,
    env: BTreeMap<String, String>,
    info: WebTerminalInfo,
    release: Option<super::terminal::ReleaseCallback>,
}

struct CancelOnDrop(CancelToken);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.abort("Terminal allocation settled");
    }
}

/// Abort allocation work when the caller, controller, or owning Session ends. The returned completion token is
/// owned by the allocation scope so the fan-in task cannot outlive a settled allocation.
fn allocation_cancellation(
    request: &CancelToken,
    controller: &CancelToken,
    owner: &CancelToken,
) -> (CancelToken, CancelOnDrop) {
    let combined = CancelToken::new();
    if let Some(reason) = request
        .reason()
        .or_else(|| controller.reason())
        .or_else(|| owner.reason())
    {
        combined.abort(reason);
    }
    let completion = CancelToken::new();
    let task_request = request.clone();
    let task_controller = controller.clone();
    let task_owner = owner.clone();
    let task_combined = combined.clone();
    let task_completion = completion.clone();
    dsh_prelude::tokio::spawn(async move {
        dsh_prelude::tokio::select! {
            _ = task_request.cancelled() => {
                if let Some(reason) = task_request.reason() {
                    task_combined.abort(reason);
                }
            }
            _ = task_controller.cancelled() => {
                if let Some(reason) = task_controller.reason() {
                    task_combined.abort(reason);
                }
            }
            _ = task_owner.cancelled() => {
                if let Some(reason) = task_owner.reason() {
                    task_combined.abort(reason);
                }
            }
            _ = task_completion.cancelled() => {}
        }
    });
    (combined, CancelOnDrop(completion))
}

/// Validate a terminal display title.
pub fn terminal_title(title: &str) -> ControllerResult<String> {
    if title.trim().is_empty() || title.chars().count() > 120 {
        return Err(TerminalControllerError::validation(
            "Terminal title must contain 1–120 characters",
        ));
    }
    Ok(title.trim().to_owned())
}

/// Typed Remote control of transient Session-owned terminal processes.
pub struct TerminalController<R: TerminalHostRuntime> {
    runtime: Arc<R>,
    config: TerminalControllerConfig,
    owners: Arc<Mutex<HashMap<SessionId, Arc<OwnedSession>>>>,
    rosters: Mutex<HashMap<SessionId, Vec<Arc<Notify>>>>,
    lifetime: CancelToken,
}

impl<R: TerminalHostRuntime + 'static> TerminalController<R> {
    pub fn new(runtime: Arc<R>, config: TerminalControllerConfig) -> Arc<Self> {
        Arc::new(Self {
            runtime,
            config,
            owners: Arc::new(Mutex::new(HashMap::new())),
            rosters: Mutex::new(HashMap::new()),
            lifetime: CancelToken::new(),
        })
    }

    /// Read the Session's current directory and terminal limits without filesystem validation or shell lookup.
    pub fn environment(
        &self,
        session: &SessionId,
        cancellation: &CancelToken,
    ) -> ControllerResult<TerminalEnvironment> {
        cancellation
            .throw_if_aborted()
            .map_err(|error| TerminalControllerError::Cancelled(error.0))?;
        Ok(TerminalEnvironment {
            cwd: self.runtime.working_directory(session),
            max_input_bytes: self.config.max_input_bytes,
            max_buffered_bytes: self.config.max_buffered_bytes,
            max_cols: self.config.max_cols,
            max_rows: self.config.max_rows,
            scrollback: self.config.scrollback,
        })
    }

    /// Discover installed shells in the Session's execution environment.
    pub async fn shells(&self, cancellation: &CancelToken) -> ControllerResult<Vec<TerminalShell>> {
        cancellation
            .throw_if_aborted()
            .map_err(|error| TerminalControllerError::Cancelled(error.0))?;
        discover_shells(
            self.runtime.as_ref(),
            self.config.shell.as_ref(),
            &self.config.shell_candidates,
            cancellation,
        )
        .await
        .map_err(|error| TerminalControllerError::execution(error.to_string()))
    }

    /// List retained terminals without resolving or activating an Agent.
    pub fn list(&self, session: &SessionId) -> Vec<WebTerminalInfo> {
        list_from_owners(&self.owners, session)
    }

    /// Allocate a user shell once for a caller-generated identity.
    pub async fn create(
        self: &Arc<Self>,
        session: &SessionId,
        request: TerminalCreateRequest,
        cancellation: &CancelToken,
    ) -> ControllerResult<WebTerminalInfo> {
        self.lifetime
            .throw_if_aborted()
            .map_err(|error| TerminalControllerError::Cancelled(error.0))?;
        if !valid_terminal_identity(&request.id) {
            return Err(TerminalControllerError::validation(
                "Invalid terminal identity",
            ));
        }
        self.dimensions(request.cols, request.rows)?;
        let owner = self.owner(session);
        owner
            .lifetime
            .throw_if_aborted()
            .map_err(|error| TerminalControllerError::Cancelled(error.0))?;
        self.require_open(&owner, &request.id)?;
        let (pending, already_pending) = {
            let terminals = owner
                .terminals
                .lock()
                .expect("terminal session terminals poisoned");
            if let Some(existing) = terminals.get(&request.id) {
                return Ok(existing.info());
            }
            let allocations = owner
                .allocations
                .lock()
                .expect("terminal allocations poisoned");
            let mut pending_map = owner.pending.lock().expect("terminal pending poisoned");
            if let Some(pending) = pending_map.get(&request.id).cloned() {
                (pending, true)
            } else {
                let count = terminals.len() + allocations.len() + pending_map.len();
                if count >= self.config.max_terminals {
                    return Err(TerminalControllerError::Remote(
                        RemoteError::terminal_limit_reached(self.config.max_terminals),
                    ));
                }
                let pending = Arc::new(PendingCreation::new());
                pending_map.insert(request.id.clone(), Arc::clone(&pending));
                (pending, false)
            }
        };
        if already_pending {
            let info = pending.wait().await?;
            self.require_open(&owner, &request.id)?;
            return Ok(info);
        }

        let outcome = async {
            let launch = self
                .user_launch(session, &request, request.id.clone(), cancellation)
                .await?;
            let terminal = self
                .allocate(
                    session,
                    Arc::clone(&owner),
                    request.id.clone(),
                    cancellation,
                    launch,
                )
                .await?;
            Ok(terminal.info())
        }
        .await;
        owner
            .pending
            .lock()
            .expect("terminal pending poisoned")
            .remove(&request.id);
        pending.complete(outcome.clone());
        outcome
    }

    /// Open a terminal for the Session's Agent under a caller-resolved sandbox policy.
    pub async fn open_for_agent(
        self: &Arc<Self>,
        session: &SessionId,
        request: AgentTerminalRequest,
        cancellation: &CancelToken,
    ) -> ControllerResult<Arc<AgentTerminalHandle>> {
        self.lifetime
            .throw_if_aborted()
            .map_err(|error| TerminalControllerError::Cancelled(error.0))?;
        let title = terminal_title(&request.title)?;
        self.dimensions(request.cols, request.rows)?;
        let owner = self.owner(session);
        owner
            .lifetime
            .throw_if_aborted()
            .map_err(|error| TerminalControllerError::Cancelled(error.0))?;
        self.require_capacity(&owner)?;
        let mut controlled: HashSet<WebTerminalId> = owner
            .agent_pending
            .lock()
            .expect("agent pending poisoned")
            .iter()
            .cloned()
            .collect();
        for info in owner
            .terminals
            .lock()
            .expect("terminal session terminals poisoned")
            .values()
            .map(|terminal| terminal.info())
        {
            if info.origin == TerminalParty::Agent
                && info.control == TerminalParty::Agent
                && info.state == TerminalProcessState::Running
            {
                controlled.insert(info.id);
            }
        }
        for info in owner
            .allocations
            .lock()
            .expect("terminal allocations poisoned")
            .values()
            .map(|allocation| allocation.info.clone())
        {
            if info.origin == TerminalParty::Agent
                && info.control == TerminalParty::Agent
                && info.state == TerminalProcessState::Running
            {
                controlled.insert(info.id);
            }
        }
        if controlled.len() >= self.config.max_agent_terminals {
            return Err(TerminalControllerError::Remote(
                RemoteError::terminal_limit_reached(self.config.max_agent_terminals),
            ));
        }
        let id = dsh_prelude::uuid::Uuid::new_v4().to_string();
        owner
            .agent_pending
            .lock()
            .expect("agent pending poisoned")
            .insert(id.clone());
        let result = async {
            let launch_request = AgentTerminalRequest { title, ..request };
            let launch = self
                .agent_launch(session, &id, &launch_request, cancellation)
                .await?;
            let terminal = self
                .allocate(
                    session,
                    Arc::clone(&owner),
                    id.clone(),
                    cancellation,
                    launch,
                )
                .await?;
            let close_controller = Arc::clone(self);
            let close_session = session.clone();
            let close_id = id.clone();
            let close_terminal = Arc::new(move || {
                let close_controller = Arc::clone(&close_controller);
                let close_session = close_session.clone();
                let close_id = close_id.clone();
                Box::pin(async move {
                    close_controller
                        .close(&close_session, &close_id)
                        .await
                        .map_err(|error| error.to_string())
                }) as RetentionFuture<Result<(), String>>
            });
            Ok(Arc::new(AgentTerminalHandle::new(terminal, close_terminal)))
        }
        .await;
        owner
            .agent_pending
            .lock()
            .expect("agent pending poisoned")
            .remove(&id);
        result
    }

    /// Render a page of any terminal in the Agent's Session, including terminals the person opened.
    pub async fn read_screen(
        &self,
        session: &SessionId,
        id: &WebTerminalId,
        request: TerminalScreenRequest,
    ) -> ControllerResult<TerminalScreenPage> {
        let terminal = self.terminal(session, id)?;
        terminal.drain().await;
        if terminal.screen_released() {
            return Err(TerminalControllerError::Remote(
                RemoteError::terminal_unavailable("Terminal was closed in this Session"),
            ));
        }
        terminal.read_screen(request).map_err(|error| {
            TerminalControllerError::Remote(RemoteError::terminal_unavailable(error.message))
        })
    }

    /// Observe whether a Session terminal's shell is running a command.
    pub async fn inspect_activity(
        &self,
        session: &SessionId,
        id: &WebTerminalId,
    ) -> ControllerResult<SubprocessTerminalActivityState> {
        Ok(self.terminal(session, id)?.inspect_activity().await)
    }

    /// Attach terminal input and output to one physical Remote stream.
    pub async fn attach(
        &self,
        session: &SessionId,
        id: &WebTerminalId,
        input: mpsc::Receiver<TerminalInput>,
        cancellation: CancelToken,
        input_window: Option<RemoteUplinkWindow>,
    ) -> ControllerResult<super::terminal::TerminalAttachment> {
        let terminal = self.terminal(session, id)?;
        terminal
            .attach(
                input,
                TerminalInputLimits {
                    max_input_bytes: self.config.max_input_bytes,
                    max_cols: self.config.max_cols,
                    max_rows: self.config.max_rows,
                },
                cancellation,
                input_window,
            )
            .await
            .map_err(|error| TerminalControllerError::Cancelled(error.0))
    }

    /// Rename a terminal without changing its shell.
    pub fn rename(
        &self,
        session: &SessionId,
        id: &WebTerminalId,
        title: &str,
    ) -> ControllerResult<()> {
        let trimmed = terminal_title(title)?;
        self.terminal(session, id)?.rename(trimmed);
        Ok(())
    }

    /// Close an identity to future creation and kill its process range; repeated closes succeed.
    pub async fn close(
        self: &Arc<Self>,
        session: &SessionId,
        id: &WebTerminalId,
    ) -> ControllerResult<()> {
        let owner = self.owner(session);
        owner
            .closed_ids
            .lock()
            .expect("terminal closed ids poisoned")
            .insert(id.clone());
        let pending = owner
            .pending
            .lock()
            .expect("terminal pending poisoned")
            .get(id)
            .cloned();
        if let Some(pending) = pending {
            // Creation reports its failure; close still owns any process it
            // committed before that failure.
            let _ = pending.wait().await;
        }
        let terminal = owner
            .terminals
            .lock()
            .expect("terminal session terminals poisoned")
            .get(id)
            .cloned();
        if let Some(terminal) = terminal {
            terminal
                .close()
                .await
                .map_err(TerminalControllerError::Execution)?;
            owner
                .terminals
                .lock()
                .expect("terminal session terminals poisoned")
                .remove(id);
        } else {
            let allocation = owner
                .allocations
                .lock()
                .expect("terminal allocations poisoned")
                .get(id)
                .map(|allocation| Arc::clone(&allocation.cleanup));
            let Some(cleanup) = allocation else {
                return Ok(());
            };
            cleanup
                .close()
                .await
                .map_err(TerminalControllerError::Execution)?;
            owner
                .allocations
                .lock()
                .expect("terminal allocations poisoned")
                .remove(id);
        }
        self.changed(session);
        Ok(())
    }

    /// Watch the Session's retained terminals as whole sets. The first item is the current set; later items follow
    /// creation, removal, or any published state change.
    pub fn watch(
        &self,
        session: &SessionId,
        cancellation: CancelToken,
    ) -> mpsc::Receiver<Vec<WebTerminalInfo>> {
        let (sender, receiver) = mpsc::channel(16);
        let listener = Arc::new(Notify::new());
        self.rosters
            .lock()
            .expect("terminal controller rosters poisoned")
            .entry(session.clone())
            .or_default()
            .push(Arc::clone(&listener));
        let owners = Arc::clone(&self.owners);
        let session = session.clone();
        dsh_prelude::tokio::spawn(async move {
            let mut dirty = true;
            loop {
                if cancellation.is_aborted() {
                    break;
                }
                if dirty {
                    dirty = false;
                    if sender
                        .send(list_from_owners(&owners, &session))
                        .await
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                dsh_prelude::tokio::select! {
                    _ = listener.notified() => dirty = true,
                    _ = cancellation.cancelled() => break,
                }
            }
        });
        receiver
    }

    /// Retain an existing terminal for a window without activating its Agent or taking input control.
    pub fn retain(
        &self,
        session: &SessionId,
        id: &WebTerminalId,
        cancellation: CancelToken,
    ) -> ControllerResult<super::retention::TerminalRetentionHold> {
        let owner = self
            .owners
            .lock()
            .expect("terminal controller owners poisoned")
            .get(session)
            .cloned();
        let Some(owner) = owner else {
            return Err(TerminalControllerError::Remote(
                RemoteError::terminal_unavailable("Terminal is closing or unavailable"),
            ));
        };
        if owner
            .closed_ids
            .lock()
            .expect("terminal closed ids poisoned")
            .contains(id)
            || owner.lifetime.is_aborted()
        {
            return Err(TerminalControllerError::Remote(
                RemoteError::terminal_unavailable("Terminal is closing or unavailable"),
            ));
        }
        let terminal = owner
            .terminals
            .lock()
            .expect("terminal session terminals poisoned")
            .get(id)
            .cloned();
        let Some(terminal) = terminal else {
            return Err(TerminalControllerError::Remote(
                RemoteError::terminal_unavailable("Terminal is closing or unavailable"),
            ));
        };
        terminal.retain(cancellation).map_err(|error| match error {
            super::retention::RetainError::Cancelled(error) => {
                TerminalControllerError::Cancelled(error.0)
            }
            super::retention::RetainError::Unavailable(error) => {
                TerminalControllerError::Remote(error)
            }
        })
    }

    /// Dispose one Session owner and every terminal it still owns.
    pub async fn dispose_owner(&self, session: &SessionId) -> ControllerResult<()> {
        let owner = self
            .owners
            .lock()
            .expect("terminal controller owners poisoned")
            .get(session)
            .cloned();
        let Some(owner) = owner else { return Ok(()) };
        owner.lifetime.abort("Terminal Session owner disposed");
        let pending: Vec<_> = owner
            .pending
            .lock()
            .expect("terminal pending poisoned")
            .values()
            .cloned()
            .collect();
        for creation in pending {
            let _ = creation.wait().await;
        }
        let terminals: Vec<_> = owner
            .terminals
            .lock()
            .expect("terminal session terminals poisoned")
            .values()
            .cloned()
            .collect();
        let allocations: Vec<_> = owner
            .allocations
            .lock()
            .expect("terminal allocations poisoned")
            .values()
            .map(|allocation| Arc::clone(&allocation.cleanup))
            .collect();
        let mut errors = Vec::new();
        for terminal in terminals {
            if let Err(error) = terminal.dispose().await {
                errors.push(error);
            }
        }
        for cleanup in allocations {
            if let Err(error) = cleanup.dispose().await {
                errors.push(error);
            }
        }
        if errors.is_empty() {
            owner
                .terminals
                .lock()
                .expect("terminal session terminals poisoned")
                .clear();
            owner
                .allocations
                .lock()
                .expect("terminal allocations poisoned")
                .clear();
            let mut owners = self
                .owners
                .lock()
                .expect("terminal controller owners poisoned");
            if owners
                .get(session)
                .is_some_and(|current| Arc::ptr_eq(current, &owner))
            {
                owners.remove(session);
            }
        }
        self.changed(session);
        if errors.is_empty() {
            Ok(())
        } else {
            Err(TerminalControllerError::execution(format!(
                "Session terminal cleanup failed: {}",
                errors.join("; ")
            )))
        }
    }

    /// Dispose every owner when the host service unloads.
    pub async fn dispose(&self) -> ControllerResult<()> {
        self.lifetime.abort("Terminal controller disposed");
        let sessions: Vec<_> = self
            .owners
            .lock()
            .expect("terminal controller owners poisoned")
            .keys()
            .cloned()
            .collect();
        let mut errors = Vec::new();
        for session in sessions {
            if let Err(error) = self.dispose_owner(&session).await {
                errors.push(error.to_string());
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(TerminalControllerError::execution(format!(
                "Browser terminal cleanup failed: {}",
                errors.join("; ")
            )))
        }
    }

    fn owner(&self, session: &SessionId) -> Arc<OwnedSession> {
        self.owners
            .lock()
            .expect("terminal controller owners poisoned")
            .entry(session.clone())
            .or_insert_with(|| Arc::new(OwnedSession::new()))
            .clone()
    }

    fn changed(&self, session: &SessionId) {
        if let Some(listeners) = self
            .rosters
            .lock()
            .expect("terminal controller rosters poisoned")
            .get(session)
        {
            for listener in listeners {
                listener.notify_one();
            }
        }
    }

    fn require_capacity(&self, owner: &OwnedSession) -> ControllerResult<()> {
        let count = owner
            .terminals
            .lock()
            .expect("terminal session terminals poisoned")
            .len()
            + owner
                .pending
                .lock()
                .expect("terminal pending poisoned")
                .len()
            + owner
                .allocations
                .lock()
                .expect("terminal allocations poisoned")
                .len();
        if count >= self.config.max_terminals {
            return Err(TerminalControllerError::Remote(
                RemoteError::terminal_limit_reached(self.config.max_terminals),
            ));
        }
        Ok(())
    }

    async fn allocate(
        self: &Arc<Self>,
        session: &SessionId,
        owner: Arc<OwnedSession>,
        id: WebTerminalId,
        cancellation: &CancelToken,
        launch: TerminalLaunch,
    ) -> ControllerResult<Arc<BrowserTerminal>> {
        let spec = TerminalSpawnSpec {
            argv: launch.argv,
            cwd: launch.info.cwd.clone(),
            rows: launch.info.rows,
            cols: launch.info.cols,
            terminal_type: "xterm-256color".into(),
            env: launch.env,
            shell_activity: true,
            grace_ms: self.config.dispose_grace_ms,
        };
        let (allocation_signal, _allocation_settled) =
            allocation_cancellation(cancellation, &self.lifetime, &owner.lifetime);
        let handle = self
            .runtime
            .spawn_terminal(spec, &allocation_signal)
            .await
            .map_err(TerminalControllerError::Execution)?;
        let allocation_error = allocation_signal
            .throw_if_aborted()
            .err()
            .or_else(|| cancellation.throw_if_aborted().err())
            .or_else(|| self.lifetime.throw_if_aborted().err())
            .or_else(|| owner.lifetime.throw_if_aborted().err());
        if let Some(error) = allocation_error {
            let reason = error.0;
            let inspect_handle = Arc::clone(&handle);
            let inspect: super::retention::InspectCallback = Arc::new(move || {
                let inspect_handle = Arc::clone(&inspect_handle);
                Box::pin(async move { inspect_handle.inspect_activity().await })
            });
            let terminate_owner = Arc::clone(&owner);
            let terminate_id = id.clone();
            let terminate_session = session.clone();
            let terminate_controller = Arc::clone(self);
            let terminate_handle = Arc::clone(&handle);
            let release = launch.release.clone();
            let terminate: super::retention::TerminateCallback = Arc::new(move || {
                let terminate_owner = Arc::clone(&terminate_owner);
                let terminate_id = terminate_id.clone();
                let terminate_session = terminate_session.clone();
                let terminate_controller = Arc::clone(&terminate_controller);
                let terminate_handle = Arc::clone(&terminate_handle);
                let release = release.clone();
                Box::pin(async move {
                    terminate_owner
                        .closed_ids
                        .lock()
                        .expect("terminal closed ids poisoned")
                        .insert(terminate_id.clone());
                    terminate_handle.terminate().await?;
                    if let Some(release) = release {
                        release().await;
                    }
                    terminate_owner
                        .allocations
                        .lock()
                        .expect("terminal allocations poisoned")
                        .remove(&terminate_id);
                    terminate_controller.changed(&terminate_session);
                    Ok(())
                })
            });
            let failed: super::retention::FailureCallback = Arc::new(|error| {
                dsh_prelude::tracing::error!(error = %error, "Browser terminal allocation cleanup failed");
            });
            let cleanup = TerminalRetention::start(
                super::retention::TerminalRetentionPolicy {
                    unattended_timeout_ms: self.config.unattended_timeout_ms,
                    activity_poll_interval_ms: self.config.activity_poll_interval_ms,
                    cleanup_retry_ms: self.config.cleanup_retry_ms,
                },
                inspect,
                terminate,
                failed,
            );
            let mut info = launch.info.clone();
            info.state = TerminalProcessState::Failed;
            info.error = Some(reason.clone());
            owner
                .allocations
                .lock()
                .expect("terminal allocations poisoned")
                .insert(
                    id.clone(),
                    TerminalAllocation {
                        info,
                        cleanup: Arc::clone(&cleanup),
                    },
                );
            self.changed(session);
            return match cleanup.close().await {
                Ok(()) => Err(TerminalControllerError::Cancelled(reason)),
                Err(cleanup_error) => Err(TerminalControllerError::execution(format!(
                    "Terminal allocation cleanup failed: {cleanup_error}; allocation error: {reason}"
                ))),
            };
        }
        let terminal = BrowserTerminal::start(
            handle,
            launch.info,
            self.config.scrollback,
            self.config.max_buffered_bytes,
            launch.release,
        );
        owner
            .terminals
            .lock()
            .expect("terminal session terminals poisoned")
            .insert(id.clone(), Arc::clone(&terminal));
        owner
            .allocations
            .lock()
            .expect("terminal allocations poisoned")
            .remove(&id);

        let changed_controller = Arc::clone(self);
        let changed_session = session.clone();
        let closed_ids_id = id.clone();
        let closing_owner = Arc::clone(&owner);
        let closing = Arc::new(move || {
            closing_owner
                .closed_ids
                .lock()
                .expect("terminal closed ids poisoned")
                .insert(closed_ids_id.clone());
        });
        let closed_owner = Arc::clone(&owner);
        let closed_session = session.clone();
        let closed_id = id.clone();
        let closed_controller = Arc::clone(self);
        let closed = Arc::new(move || {
            closed_owner
                .terminals
                .lock()
                .expect("terminal session terminals poisoned")
                .remove(&closed_id);
            closed_controller.changed(&closed_session);
        });
        let failed = Arc::new(|error: String| {
            dsh_prelude::tracing::error!(error = %error, "Browser terminal cleanup failed");
        });
        terminal.monitor(
            super::retention::TerminalRetentionPolicy {
                unattended_timeout_ms: self.config.unattended_timeout_ms,
                activity_poll_interval_ms: self.config.activity_poll_interval_ms,
                cleanup_retry_ms: self.config.cleanup_retry_ms,
            },
            closing,
            closed,
            failed,
        );
        let listener_controller = Arc::clone(self);
        let listener_session = session.clone();
        terminal.set_state_listener(Arc::new(move || {
            listener_controller.changed(&listener_session)
        }));
        self.changed(session);
        self.require_open(&owner, &id)?;
        let _ = changed_controller;
        let _ = changed_session;
        Ok(terminal)
    }

    async fn user_launch(
        &self,
        session: &SessionId,
        request: &TerminalCreateRequest,
        id: WebTerminalId,
        cancellation: &CancelToken,
    ) -> ControllerResult<TerminalLaunch> {
        let cwd = self
            .runtime
            .ensure_working_directory(session, cancellation)
            .await
            .map_err(TerminalControllerError::Execution)?;
        let shell = match &request.shell_path {
            None => resolve_shell(
                self.runtime.as_ref(),
                self.config.shell.as_ref(),
                cancellation,
            )
            .await
            .map_err(|error| TerminalControllerError::execution(error.to_string()))?,
            Some(path) => self
                .shells(cancellation)
                .await?
                .into_iter()
                .find(|candidate| candidate.path == *path)
                .ok_or_else(|| {
                    TerminalControllerError::validation(
                        "Selected shell is not available in this execution environment",
                    )
                })?,
        };
        let env = BTreeMap::from([("DSH_SESSION_ID".to_owned(), session.clone())]);
        Ok(TerminalLaunch {
            argv: std::iter::once(shell.path.clone())
                .chain(shell.args.iter().cloned())
                .collect(),
            env,
            info: WebTerminalInfo {
                id,
                shell: shell.clone(),
                title: shell.name,
                cwd,
                cols: request.cols,
                rows: request.rows,
                state: TerminalProcessState::Running,
                exit_code: None,
                error: None,
                origin: TerminalParty::User,
                control: TerminalParty::User,
                sandbox_mode: None,
            },
            release: None,
        })
    }

    async fn agent_launch(
        &self,
        session: &SessionId,
        id: &WebTerminalId,
        request: &AgentTerminalRequest,
        cancellation: &CancelToken,
    ) -> ControllerResult<TerminalLaunch> {
        let cwd = match &request.cwd {
            Some(cwd) => cwd.clone(),
            None => self
                .runtime
                .ensure_working_directory(session, cancellation)
                .await
                .map_err(TerminalControllerError::Execution)?,
        };
        let shell = self
            .agent_shell(&request.preferred_shells, cancellation)
            .await?;
        let mut argv: Vec<String> = std::iter::once(shell.path.clone())
            .chain(shell.args.iter().cloned())
            .collect();
        if request.policy.mode != TerminalSandboxMode::DangerFullAccess {
            argv = self
                .runtime
                .confine(argv, request.policy.clone(), cancellation)
                .await
                .map_err(TerminalControllerError::Execution)?
                .ok_or_else(|| {
                    TerminalControllerError::validation(format!(
                        "Agent terminals in sandbox mode {:?} require a sandbox provider in the execution environment",
                        request.policy.mode
                    ))
                })?;
        }
        let environment = self
            .runtime
            .terminal_environment(cancellation)
            .await
            .map_err(|error| TerminalControllerError::execution(error.to_string()))?;
        let history_file = format!("/tmp/dsh-agent-history-{id}");
        let keeps_history = environment.platform == super::types::SubprocessPlatform::Posix
            && request.policy.mode == TerminalSandboxMode::WorkspaceWrite;
        let confined = environment.platform == super::types::SubprocessPlatform::Posix
            && request.policy.mode != TerminalSandboxMode::DangerFullAccess;
        let mut env = request.env.clone().unwrap_or_default();
        env.insert("DSH_SESSION_ID".into(), session.clone());
        if confined {
            env.insert(
                "HISTFILE".into(),
                if keeps_history {
                    history_file.clone()
                } else {
                    String::new()
                },
            );
        }
        let release = keeps_history.then(|| {
            let runtime = Arc::clone(&self.runtime);
            let grace_ms = self.config.dispose_grace_ms;
            Arc::new(move || {
                let runtime = Arc::clone(&runtime);
                let history_file = history_file.clone();
                Box::pin(async move {
                    if let Err(error) = runtime.remove_file(&history_file, grace_ms).await {
                        dsh_prelude::tracing::warn!(path = %history_file, error = %error, "Agent terminal history cleanup failed");
                    }
                }) as RetentionFuture<()>
            }) as super::terminal::ReleaseCallback
        });
        Ok(TerminalLaunch {
            argv,
            env,
            info: WebTerminalInfo {
                id: id.clone(),
                shell,
                title: request.title.clone(),
                cwd,
                cols: request.cols,
                rows: request.rows,
                state: TerminalProcessState::Running,
                exit_code: None,
                error: None,
                origin: TerminalParty::Agent,
                control: TerminalParty::Agent,
                sandbox_mode: Some(request.policy.mode),
            },
            release,
        })
    }

    async fn agent_shell(
        &self,
        preferred: &[String],
        cancellation: &CancelToken,
    ) -> ControllerResult<TerminalShell> {
        if !preferred.is_empty() {
            let shells = self.shells(cancellation).await?;
            for name in preferred {
                if let Some(shell) = find_shell(&shells, name) {
                    return Ok(shell);
                }
            }
        }
        resolve_shell(
            self.runtime.as_ref(),
            self.config.shell.as_ref(),
            cancellation,
        )
        .await
        .map_err(|error| TerminalControllerError::execution(error.to_string()))
    }

    fn terminal(
        &self,
        session: &SessionId,
        id: &WebTerminalId,
    ) -> ControllerResult<Arc<BrowserTerminal>> {
        let owner = self
            .owners
            .lock()
            .expect("terminal controller owners poisoned")
            .get(session)
            .cloned();
        let terminal = owner.as_ref().and_then(|owner| {
            owner
                .terminals
                .lock()
                .expect("terminal session terminals poisoned")
                .get(id)
                .cloned()
        });
        let Some(terminal) = terminal else {
            return Err(TerminalControllerError::Remote(
                RemoteError::terminal_unavailable("Terminal no longer exists in this Session"),
            ));
        };
        if let Some(owner) = owner {
            self.require_open(&owner, id)?;
        }
        Ok(terminal)
    }

    fn require_open(&self, owner: &OwnedSession, id: &WebTerminalId) -> ControllerResult<()> {
        if owner
            .closed_ids
            .lock()
            .expect("terminal closed ids poisoned")
            .contains(id)
        {
            return Err(TerminalControllerError::Remote(
                RemoteError::terminal_unavailable("Terminal was closed in this Session"),
            ));
        }
        Ok(())
    }

    fn dimensions(&self, cols: usize, rows: usize) -> ControllerResult<()> {
        if cols < 2 || cols > self.config.max_cols || rows < 1 || rows > self.config.max_rows {
            return Err(TerminalControllerError::validation(
                "Terminal dimensions exceed the configured limits",
            ));
        }
        Ok(())
    }
}

/// Read the current owner map at each publication point. Rosters can start before a Session owner exists and must
/// follow owner disposal and recreation rather than capturing an owner generation.
fn list_from_owners(
    owners: &Mutex<HashMap<SessionId, Arc<OwnedSession>>>,
    session: &SessionId,
) -> Vec<WebTerminalInfo> {
    let Some(owner) = owners
        .lock()
        .expect("terminal controller owners poisoned")
        .get(session)
        .cloned()
    else {
        return Vec::new();
    };
    let mut terminals: Vec<_> = owner
        .terminals
        .lock()
        .expect("terminal session terminals poisoned")
        .values()
        .map(|terminal| terminal.info())
        .collect();
    terminals.extend(
        owner
            .allocations
            .lock()
            .expect("terminal allocations poisoned")
            .values()
            .map(|allocation| allocation.info.clone()),
    );
    terminals
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u004b::types::{
        SubprocessOutcome, SubprocessPlatform, SubprocessTerminalActivity,
        SubprocessTerminalEnvironment, SubprocessTerminalForeground, SubprocessTerminalSignal,
    };
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct MockProcess {
        terminated: AtomicBool,
        notify: Notify,
        terminate_attempts: AtomicUsize,
        remaining_terminate_failures: AtomicUsize,
    }

    impl MockProcess {
        fn new() -> Self {
            Self::with_terminate_failures(0)
        }

        fn with_terminate_failures(failures: usize) -> Self {
            Self {
                terminated: AtomicBool::new(false),
                notify: Notify::new(),
                terminate_attempts: AtomicUsize::new(0),
                remaining_terminate_failures: AtomicUsize::new(failures),
            }
        }
    }

    #[dsh_prelude::async_trait]
    impl BrowserTerminalProcess for MockProcess {
        fn pid(&self) -> u32 {
            1
        }

        async fn read_output(&self) -> Result<Option<Vec<u8>>, String> {
            while !self.terminated.load(Ordering::SeqCst) {
                self.notify.notified().await;
            }
            Ok(None)
        }

        async fn wait_done(&self) -> Result<SubprocessOutcome, String> {
            while !self.terminated.load(Ordering::SeqCst) {
                self.notify.notified().await;
            }
            Ok(SubprocessOutcome {
                exit_code: Some(0),
                signal: None,
            })
        }

        async fn write(&self, _data: &str) -> Result<(), String> {
            Ok(())
        }

        async fn resize(&self, _cols: usize, _rows: usize) -> Result<(), String> {
            Ok(())
        }

        async fn inspect_activity(&self) -> Result<SubprocessTerminalActivity, String> {
            Ok(SubprocessTerminalActivity {
                state: SubprocessTerminalActivityState::Idle,
                revision: 0,
            })
        }

        async fn inspect_foreground(&self) -> Result<Option<SubprocessTerminalForeground>, String> {
            Ok(None)
        }

        async fn signal_foreground(
            &self,
            _signal: SubprocessTerminalSignal,
        ) -> Result<u32, String> {
            Ok(0)
        }

        async fn terminate(&self) -> Result<(), String> {
            self.terminate_attempts.fetch_add(1, Ordering::SeqCst);
            if self
                .remaining_terminate_failures
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |remaining| {
                    remaining.checked_sub(1)
                })
                .is_ok()
            {
                return Err("cleanup failed".into());
            }
            self.terminated.store(true, Ordering::SeqCst);
            self.notify.notify_waiters();
            Ok(())
        }
    }

    #[derive(Default)]
    struct MockRuntime;

    #[dsh_prelude::async_trait]
    impl TerminalShellRuntime for MockRuntime {
        async fn terminal_environment(
            &self,
            _cancellation: &CancelToken,
        ) -> Result<SubprocessTerminalEnvironment, crate::units::u004b::shells::ShellResolutionError>
        {
            Ok(SubprocessTerminalEnvironment {
                platform: SubprocessPlatform::Posix,
                default_shell: Some("/bin/sh".into()),
            })
        }

        async fn resolve_executable(
            &self,
            executable: &str,
            _cancellation: &CancelToken,
        ) -> Result<Option<String>, crate::units::u004b::shells::ShellResolutionError> {
            Ok(Some(executable.to_owned()))
        }
    }

    #[dsh_prelude::async_trait]
    impl TerminalHostRuntime for MockRuntime {
        fn working_directory(&self, _session: &SessionId) -> String {
            "/tmp".into()
        }

        async fn ensure_working_directory(
            &self,
            _session: &SessionId,
            _cancellation: &CancelToken,
        ) -> Result<String, String> {
            Ok("/tmp".into())
        }

        async fn spawn_terminal(
            &self,
            _spec: TerminalSpawnSpec,
            _cancellation: &CancelToken,
        ) -> Result<Arc<dyn BrowserTerminalProcess>, String> {
            Ok(Arc::new(MockProcess::new()))
        }

        async fn confine(
            &self,
            argv: Vec<String>,
            _policy: SandboxExecutionPolicy,
            _cancellation: &CancelToken,
        ) -> Result<Option<Vec<String>>, String> {
            Ok(Some(argv))
        }

        async fn remove_file(&self, _path: &str, _grace_ms: u64) -> Result<(), String> {
            Ok(())
        }
    }

    fn controller() -> Arc<TerminalController<MockRuntime>> {
        TerminalController::new(Arc::new(MockRuntime), TerminalControllerConfig::default())
    }

    #[derive(Default)]
    struct BlockingRuntime {
        inner: MockRuntime,
        entered: AtomicBool,
        release: Notify,
    }

    #[dsh_prelude::async_trait]
    impl TerminalShellRuntime for BlockingRuntime {
        async fn terminal_environment(
            &self,
            cancellation: &CancelToken,
        ) -> Result<SubprocessTerminalEnvironment, crate::units::u004b::shells::ShellResolutionError>
        {
            self.inner.terminal_environment(cancellation).await
        }

        async fn resolve_executable(
            &self,
            executable: &str,
            cancellation: &CancelToken,
        ) -> Result<Option<String>, crate::units::u004b::shells::ShellResolutionError> {
            self.inner
                .resolve_executable(executable, cancellation)
                .await
        }
    }

    #[dsh_prelude::async_trait]
    impl TerminalHostRuntime for BlockingRuntime {
        fn working_directory(&self, session: &SessionId) -> String {
            self.inner.working_directory(session)
        }

        async fn ensure_working_directory(
            &self,
            session: &SessionId,
            cancellation: &CancelToken,
        ) -> Result<String, String> {
            self.inner
                .ensure_working_directory(session, cancellation)
                .await
        }

        async fn spawn_terminal(
            &self,
            spec: TerminalSpawnSpec,
            cancellation: &CancelToken,
        ) -> Result<Arc<dyn BrowserTerminalProcess>, String> {
            self.entered.store(true, Ordering::SeqCst);
            self.release.notified().await;
            self.inner.spawn_terminal(spec, cancellation).await
        }

        async fn confine(
            &self,
            argv: Vec<String>,
            policy: SandboxExecutionPolicy,
            cancellation: &CancelToken,
        ) -> Result<Option<Vec<String>>, String> {
            self.inner.confine(argv, policy, cancellation).await
        }

        async fn remove_file(&self, path: &str, grace_ms: u64) -> Result<(), String> {
            self.inner.remove_file(path, grace_ms).await
        }
    }

    struct SpawnCancellingRuntime {
        inner: MockRuntime,
        process: Arc<MockProcess>,
        removed_files: Mutex<Vec<String>>,
    }

    impl SpawnCancellingRuntime {
        fn new(process: Arc<MockProcess>) -> Self {
            Self {
                inner: MockRuntime,
                process,
                removed_files: Mutex::new(Vec::new()),
            }
        }
    }

    #[dsh_prelude::async_trait]
    impl TerminalShellRuntime for SpawnCancellingRuntime {
        async fn terminal_environment(
            &self,
            cancellation: &CancelToken,
        ) -> Result<SubprocessTerminalEnvironment, crate::units::u004b::shells::ShellResolutionError>
        {
            self.inner.terminal_environment(cancellation).await
        }

        async fn resolve_executable(
            &self,
            executable: &str,
            cancellation: &CancelToken,
        ) -> Result<Option<String>, crate::units::u004b::shells::ShellResolutionError> {
            self.inner
                .resolve_executable(executable, cancellation)
                .await
        }
    }

    #[dsh_prelude::async_trait]
    impl TerminalHostRuntime for SpawnCancellingRuntime {
        fn working_directory(&self, session: &SessionId) -> String {
            self.inner.working_directory(session)
        }

        async fn ensure_working_directory(
            &self,
            session: &SessionId,
            cancellation: &CancelToken,
        ) -> Result<String, String> {
            self.inner
                .ensure_working_directory(session, cancellation)
                .await
        }

        async fn spawn_terminal(
            &self,
            _spec: TerminalSpawnSpec,
            cancellation: &CancelToken,
        ) -> Result<Arc<dyn BrowserTerminalProcess>, String> {
            cancellation.abort("request disconnected");
            Ok(Arc::clone(&self.process) as Arc<dyn BrowserTerminalProcess>)
        }

        async fn confine(
            &self,
            argv: Vec<String>,
            policy: SandboxExecutionPolicy,
            cancellation: &CancelToken,
        ) -> Result<Option<Vec<String>>, String> {
            self.inner.confine(argv, policy, cancellation).await
        }

        async fn remove_file(&self, path: &str, grace_ms: u64) -> Result<(), String> {
            self.removed_files
                .lock()
                .expect("removed files poisoned")
                .push(path.to_owned());
            self.inner.remove_file(path, grace_ms).await
        }
    }

    fn create_request(id: &str) -> TerminalCreateRequest {
        TerminalCreateRequest {
            shell_path: None,
            id: id.into(),
            cols: 80,
            rows: 24,
        }
    }

    #[test]
    fn title_validation_trims_and_bounds() {
        assert_eq!(terminal_title("  Build  ").unwrap(), "Build");
        assert!(terminal_title("   ").is_err());
        assert!(terminal_title(&"x".repeat(121)).is_err());
    }

    #[tokio::test]
    async fn watch_tracks_owner_created_after_watch_started() {
        let controller = controller();
        let session = "session-a".to_owned();
        let cancellation = CancelToken::new();
        let mut watch = controller.watch(&session, cancellation.clone());
        let initial =
            dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(1), watch.recv())
                .await
                .expect("initial roster timed out")
                .expect("initial roster missing");
        assert!(initial.is_empty());

        controller
            .create(&session, create_request("terminal-a"), &CancelToken::new())
            .await
            .expect("create terminal");
        let update =
            dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(1), watch.recv())
                .await
                .expect("created roster timed out")
                .expect("created roster missing");
        assert_eq!(
            update
                .iter()
                .map(|terminal| terminal.id.as_str())
                .collect::<Vec<_>>(),
            vec!["terminal-a"]
        );

        cancellation.abort("test complete");
        controller.dispose().await.expect("dispose controller");
    }

    #[tokio::test]
    async fn watch_does_not_lose_a_change_while_roster_publication_is_full() {
        let controller = controller();
        let session = "session-a".to_owned();
        let cancellation = CancelToken::new();
        let mut watch = controller.watch(&session, cancellation.clone());
        assert!(
            dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(1), watch.recv())
                .await
                .expect("initial roster timed out")
                .expect("initial roster missing")
                .is_empty()
        );

        for _ in 0..16 {
            let before = watch.len();
            controller.changed(&session);
            for _ in 0..20 {
                if watch.len() > before {
                    break;
                }
                dsh_prelude::tokio::task::yield_now().await;
            }
        }
        assert_eq!(watch.len(), 16, "roster channel did not fill");

        controller.changed(&session);
        for _ in 0..5 {
            dsh_prelude::tokio::task::yield_now().await;
        }
        controller
            .create(&session, create_request("terminal-a"), &CancelToken::new())
            .await
            .expect("create terminal");
        let mut published_creation = false;
        for _ in 0..20 {
            let Some(roster) = dsh_prelude::tokio::time::timeout(
                std::time::Duration::from_millis(200),
                watch.recv(),
            )
            .await
            .ok()
            .flatten() else {
                break;
            };
            if roster.iter().any(|terminal| terminal.id == "terminal-a") {
                published_creation = true;
                break;
            }
        }
        assert!(
            published_creation,
            "change published while the roster channel was full was lost"
        );

        cancellation.abort("test complete");
        controller.dispose().await.expect("dispose controller");
    }

    #[tokio::test]
    async fn watch_is_session_scoped_and_survives_owner_recreation() {
        let controller = controller();
        let session = "session-a".to_owned();
        let other_session = "session-b".to_owned();
        let cancellation = CancelToken::new();
        let other_cancellation = CancelToken::new();
        let mut watch = controller.watch(&session, cancellation.clone());
        let mut other_watch = controller.watch(&other_session, other_cancellation.clone());
        assert!(
            dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(1), watch.recv(),)
                .await
                .expect("initial roster timed out")
                .expect("initial roster missing")
                .is_empty()
        );
        assert!(
            dsh_prelude::tokio::time::timeout(
                std::time::Duration::from_secs(1),
                other_watch.recv(),
            )
            .await
            .expect("other initial roster timed out")
            .expect("other initial roster missing")
            .is_empty()
        );

        controller
            .create(&session, create_request("terminal-a"), &CancelToken::new())
            .await
            .expect("create terminal");
        let update =
            dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(1), watch.recv())
                .await
                .expect("created roster timed out")
                .expect("created roster missing");
        assert_eq!(update.len(), 1);
        assert!(
            dsh_prelude::tokio::time::timeout(
                std::time::Duration::from_millis(100),
                other_watch.recv(),
            )
            .await
            .is_err(),
            "session-b received session-a roster activity"
        );

        controller
            .dispose_owner(&session)
            .await
            .expect("dispose owner");
        let mut removed = Vec::new();
        for _ in 0..8 {
            let roster =
                dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(1), watch.recv())
                    .await
                    .expect("disposal roster timed out")
                    .expect("disposal roster missing");
            removed = roster;
            if removed.is_empty() {
                break;
            }
        }
        assert!(removed.is_empty());
        while watch.try_recv().is_ok() {}

        controller
            .create(&session, create_request("terminal-b"), &CancelToken::new())
            .await
            .expect("create reconnected terminal");
        let mut reconnected = Vec::new();
        for _ in 0..8 {
            reconnected =
                dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(1), watch.recv())
                    .await
                    .expect("reconnected roster timed out")
                    .expect("reconnected roster missing");
            if reconnected
                .iter()
                .any(|terminal| terminal.id == "terminal-b")
            {
                break;
            }
        }
        assert_eq!(
            reconnected
                .iter()
                .map(|terminal| terminal.id.as_str())
                .collect::<Vec<_>>(),
            vec!["terminal-b"]
        );

        cancellation.abort("test complete");
        other_cancellation.abort("test complete");
        controller.dispose().await.expect("dispose controller");
    }

    #[tokio::test]
    async fn close_waits_for_pending_user_create_and_closes_the_result() {
        let runtime = Arc::new(BlockingRuntime::default());
        let controller =
            TerminalController::new(Arc::clone(&runtime), TerminalControllerConfig::default());
        let session = "session-a".to_owned();
        let create_controller = Arc::clone(&controller);
        let create_session = session.clone();
        let mut create_task = dsh_prelude::tokio::spawn(async move {
            create_controller
                .create(
                    &create_session,
                    create_request("terminal-a"),
                    &CancelToken::new(),
                )
                .await
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        while !runtime.entered.load(Ordering::SeqCst) {
            assert!(
                std::time::Instant::now() < deadline,
                "terminal spawn did not start"
            );
            dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }

        let close_controller = Arc::clone(&controller);
        let close_session = session.clone();
        let mut close_task = dsh_prelude::tokio::spawn(async move {
            close_controller
                .close(&close_session, &"terminal-a".to_owned())
                .await
        });
        assert!(
            dsh_prelude::tokio::time::timeout(
                std::time::Duration::from_millis(25),
                &mut close_task,
            )
            .await
            .is_err(),
            "close completed before the pending create finished"
        );
        runtime.release.notify_one();
        let create_result = create_task.await.expect("create task joined");
        assert!(
            create_result.is_err(),
            "oracle allocation reports the close after publishing its terminal"
        );
        close_task
            .await
            .expect("close task joined")
            .expect("close terminal");
        assert!(controller.list(&session).is_empty());
        controller.dispose().await.expect("dispose controller");
    }

    #[tokio::test]
    async fn post_spawn_cancellation_terminates_committed_process_before_rejecting() {
        let process = Arc::new(MockProcess::new());
        let runtime = Arc::new(SpawnCancellingRuntime::new(Arc::clone(&process)));
        let controller =
            TerminalController::new(Arc::clone(&runtime), TerminalControllerConfig::default());
        let session = "session-a".to_owned();
        let result = controller
            .create(&session, create_request("terminal-a"), &CancelToken::new())
            .await;
        assert!(
            matches!(result, Err(TerminalControllerError::Cancelled(ref reason)) if reason == "request disconnected"),
            "post-spawn cancellation did not preserve the caller reason: {result:?}"
        );
        assert_eq!(process.terminate_attempts.load(Ordering::SeqCst), 1);
        assert!(controller.list(&session).is_empty());
        controller.dispose().await.expect("dispose controller");
    }

    #[tokio::test]
    async fn failed_allocation_remains_published_until_close_retries_cleanup() {
        let process = Arc::new(MockProcess::with_terminate_failures(1));
        let runtime = Arc::new(SpawnCancellingRuntime::new(Arc::clone(&process)));
        let controller =
            TerminalController::new(Arc::clone(&runtime), TerminalControllerConfig::default());
        let session = "session-a".to_owned();
        let result = controller
            .create(&session, create_request("terminal-a"), &CancelToken::new())
            .await;
        assert!(
            matches!(result, Err(TerminalControllerError::Execution(ref error)) if error.contains("cleanup failed")),
            "failed allocation cleanup did not fail the create: {result:?}"
        );
        let listed = controller.list(&session);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "terminal-a");
        assert_eq!(listed[0].state, TerminalProcessState::Failed);
        assert_eq!(listed[0].error.as_deref(), Some("request disconnected"));
        assert_eq!(process.terminate_attempts.load(Ordering::SeqCst), 1);

        controller
            .close(&session, &"terminal-a".to_owned())
            .await
            .expect("close retries allocation cleanup");
        assert_eq!(process.terminate_attempts.load(Ordering::SeqCst), 2);
        assert!(controller.list(&session).is_empty());
        controller.dispose().await.expect("dispose controller");
    }

    #[tokio::test]
    async fn failed_allocation_survives_failed_session_disposal_for_retry() {
        let process = Arc::new(MockProcess::with_terminate_failures(2));
        let runtime = Arc::new(SpawnCancellingRuntime::new(Arc::clone(&process)));
        let controller =
            TerminalController::new(Arc::clone(&runtime), TerminalControllerConfig::default());
        let session = "session-a".to_owned();
        let result = controller
            .create(&session, create_request("terminal-a"), &CancelToken::new())
            .await;
        assert!(
            matches!(result, Err(TerminalControllerError::Execution(ref error)) if error.contains("cleanup failed")),
            "failed allocation cleanup did not fail the create: {result:?}"
        );

        let disposal = controller.dispose_owner(&session).await;
        assert!(
            matches!(disposal, Err(TerminalControllerError::Execution(ref error)) if error.contains("cleanup failed")),
            "failed allocation cleanup did not fail owner disposal: {disposal:?}"
        );
        let listed = controller.list(&session);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].state, TerminalProcessState::Failed);
        assert_eq!(process.terminate_attempts.load(Ordering::SeqCst), 2);

        controller
            .close(&session, &"terminal-a".to_owned())
            .await
            .expect("close retries allocation cleanup after failed disposal");
        assert_eq!(process.terminate_attempts.load(Ordering::SeqCst), 3);
        assert!(controller.list(&session).is_empty());
        controller.dispose().await.expect("dispose controller");
    }

    #[tokio::test]
    async fn failed_agent_allocation_releases_launch_resources_after_retry() {
        let process = Arc::new(MockProcess::with_terminate_failures(1));
        let runtime = Arc::new(SpawnCancellingRuntime::new(Arc::clone(&process)));
        let controller =
            TerminalController::new(Arc::clone(&runtime), TerminalControllerConfig::default());
        let session = "session-a".to_owned();
        let result = controller
            .open_for_agent(
                &session,
                AgentTerminalRequest {
                    title: "agent terminal".into(),
                    cwd: None,
                    cols: 80,
                    rows: 24,
                    policy: SandboxExecutionPolicy {
                        mode: TerminalSandboxMode::WorkspaceWrite,
                        workspace_root: "/tmp".into(),
                        additional_writable_roots: None,
                        session_id: Some(session.clone()),
                    },
                    preferred_shells: Vec::new(),
                    env: None,
                },
                &CancelToken::new(),
            )
            .await;
        let error = result
            .err()
            .expect("failed agent allocation cleanup did not fail open");
        assert!(
            matches!(&error, TerminalControllerError::Execution(message) if message.contains("cleanup failed")),
            "failed agent allocation cleanup did not fail open: {error:?}"
        );
        let listed = controller.list(&session);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].state, TerminalProcessState::Failed);
        assert_eq!(listed[0].error.as_deref(), Some("request disconnected"));
        assert!(
            runtime
                .removed_files
                .lock()
                .expect("removed files poisoned")
                .is_empty(),
            "release ran although termination failed"
        );

        controller
            .close(&session, &listed[0].id)
            .await
            .expect("close retries agent allocation cleanup");
        assert_eq!(process.terminate_attempts.load(Ordering::SeqCst), 2);
        assert!(controller.list(&session).is_empty());
        assert_eq!(
            runtime
                .removed_files
                .lock()
                .expect("removed files poisoned")
                .as_slice(),
            &[format!("/tmp/dsh-agent-history-{}", listed[0].id)]
        );
        controller.dispose().await.expect("dispose controller");
    }

    #[tokio::test]
    async fn attachment_snapshot_is_not_followed_by_its_own_control_state() {
        let controller = controller();
        let session = "session-a".to_owned();
        controller
            .create(&session, create_request("terminal-a"), &CancelToken::new())
            .await
            .expect("create terminal");
        let (input_sender, input_receiver) = mpsc::channel(4);
        let attachment = controller
            .attach(
                &session,
                &"terminal-a".to_owned(),
                input_receiver,
                CancelToken::new(),
                None,
            )
            .await
            .expect("attach terminal");
        let baseline =
            dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(1), attachment.next())
                .await
                .expect("snapshot timed out")
                .expect("snapshot stream failed")
                .expect("snapshot missing");
        assert!(matches!(baseline, TerminalFrame::Snapshot { .. }));

        input_sender
            .send(TerminalInput::Write {
                sequence: 1,
                data: "x".into(),
                typed: None,
            })
            .await
            .expect("input channel accepts write");
        let frame =
            dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(1), attachment.next())
                .await
                .expect("ack timed out")
                .expect("ack stream failed")
                .expect("ack missing");
        assert!(
            matches!(
                frame,
                TerminalFrame::Ack {
                    sequence: 1,
                    refusal: None
                }
            ),
            "new attachment received a pre-snapshot state duplicate or wrong frame: {frame:?}"
        );

        attachment.detach().await;
        controller.dispose().await.expect("dispose controller");
    }
}
