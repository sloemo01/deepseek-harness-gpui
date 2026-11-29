//! One PTY, a bounded terminal emulator, and its detachable followers.
//!
//! Process lifetime is independent of follower and component lifetimes. Operations that write, resize, publish
//! baselines or apply output share one asynchronous mutex exactly as the TypeScript promise chain ordered them.

use super::retention::{RetentionFuture, TerminalRetention, TerminalRetentionPolicy};
use super::screen::{TerminalEmulator, TerminalScreenMark as EmulatorMark};
use super::signal::{CancelToken, Cancelled};
use super::stream::{TerminalFollower, TerminalFollowerError};
use super::types::{
    RemoteError, RemoteUplinkWindow, SubprocessOutcome, SubprocessTerminalActivity,
    SubprocessTerminalActivityState, SubprocessTerminalForeground, SubprocessTerminalSignal,
    TerminalControlRefusal, TerminalFrame, TerminalInput, TerminalParty, TerminalProcessState,
    TerminalScreenMarkLines, TerminalScreenPage, TerminalScreenRequest, WebTerminalInfo,
};
use dsh_prelude::tokio::sync::{Mutex as AsyncMutex, Notify, mpsc, watch};
use dsh_prelude::tokio::task::JoinHandle;
use std::collections::HashMap;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Process primitive supplied by the subprocess execution environment.
///
/// `read_output` is the single-consumer ordered byte stream. It ends after queued output when the terminal exits.
#[dsh_prelude::async_trait]
pub trait BrowserTerminalProcess: Send + Sync {
    fn pid(&self) -> u32;
    async fn read_output(&self) -> Result<Option<Vec<u8>>, String>;
    async fn wait_done(&self) -> Result<SubprocessOutcome, String>;
    async fn write(&self, data: &str) -> Result<(), String>;
    async fn resize(&self, cols: usize, rows: usize) -> Result<(), String>;
    async fn inspect_activity(&self) -> Result<SubprocessTerminalActivity, String>;
    async fn inspect_foreground(&self) -> Result<Option<SubprocessTerminalForeground>, String>;
    async fn signal_foreground(&self, signal: SubprocessTerminalSignal) -> Result<u32, String>;
    async fn terminate(&self) -> Result<(), String>;
}

pub type ReleaseCallback = Arc<dyn Fn() -> RetentionFuture<()> + Send + Sync>;

/// Input byte and dimension limits applied at the Remote boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalInputLimits {
    pub max_input_bytes: usize,
    pub max_cols: usize,
    pub max_rows: usize,
}

/// Refused agent terminal operation; the terminal and its other attachments are unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentTerminalError {
    pub code: AgentTerminalErrorCode,
    pub message: String,
}

impl AgentTerminalError {
    pub fn new(code: AgentTerminalErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Why an agent operation on a terminal was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentTerminalErrorCode {
    UserControl,
    NotRunning,
    Unavailable,
}

impl Display for AgentTerminalError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for AgentTerminalError {}

struct TerminalMutableState {
    info: WebTerminalInfo,
    screen: TerminalEmulator,
    screen_disposed: bool,
    exited: bool,
    closing: bool,
    closed: bool,
    followers: HashMap<u64, TerminalFollower>,
    controller: Option<u64>,
}

/// Process, emulator, output followers and retention owner for one browser terminal.
pub struct BrowserTerminal {
    handle: Arc<dyn BrowserTerminalProcess>,
    state: Arc<Mutex<TerminalMutableState>>,
    operations: AsyncMutex<()>,
    sequence: AtomicU64,
    next_follower: AtomicU64,
    revision: AtomicU64,
    revision_notify: Notify,
    max_buffered_bytes: usize,
    release: ReleaseCallback,
    retention: Mutex<Option<Arc<TerminalRetention>>>,
    outcome: watch::Receiver<Option<Result<SubprocessOutcome, String>>>,
    consume_task: Mutex<Option<JoinHandle<()>>>,
    state_listener: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    closing_lock: AsyncMutex<()>,
}

impl BrowserTerminal {
    /// Start output drainage immediately, as the TypeScript constructor does. Allocation commit is still explicit:
    /// `monitor` may only be called after the owner has committed this terminal identity.
    pub fn start(
        handle: Arc<dyn BrowserTerminalProcess>,
        info: WebTerminalInfo,
        scrollback: usize,
        max_buffered_bytes: usize,
        release: Option<ReleaseCallback>,
    ) -> Arc<Self> {
        let screen = TerminalEmulator::new(info.cols, info.rows, scrollback);
        let (outcome_sender, outcome) = watch::channel(None);
        let terminal = Arc::new(Self {
            handle: Arc::clone(&handle),
            state: Arc::new(Mutex::new(TerminalMutableState {
                info,
                screen,
                screen_disposed: false,
                exited: false,
                closing: false,
                closed: false,
                followers: HashMap::new(),
                controller: None,
            })),
            operations: AsyncMutex::new(()),
            sequence: AtomicU64::new(0),
            next_follower: AtomicU64::new(1),
            revision: AtomicU64::new(0),
            revision_notify: Notify::new(),
            max_buffered_bytes,
            release: release.unwrap_or_else(|| Arc::new(|| Box::pin(async {}))),
            retention: Mutex::new(None),
            outcome,
            consume_task: Mutex::new(None),
            state_listener: Mutex::new(None),
            closing_lock: AsyncMutex::new(()),
        });

        let done_handle = Arc::clone(&handle);
        let done_state = Arc::clone(&terminal.state);
        dsh_prelude::tokio::spawn(async move {
            let result = done_handle.wait_done().await;
            // Only successful provider completion is the oracle's early-exit
            // latch; an outcome failure publishes `failed` and must not
            // reclassify unrelated in-flight operation failures as not-running.
            done_state
                .lock()
                .expect("browser terminal state poisoned")
                .exited = result.is_ok();
            let _ = outcome_sender.send(Some(result));
        });

        let consumer = Arc::clone(&terminal);
        let task = dsh_prelude::tokio::spawn(async move { consumer.consume_output().await });
        *terminal
            .consume_task
            .lock()
            .expect("browser terminal consume task poisoned") = Some(task);
        terminal
    }

    /// Start retention monitoring after this allocation is committed to its Session owner.
    pub fn monitor(
        self: &Arc<Self>,
        policy: TerminalRetentionPolicy,
        closing: Arc<dyn Fn() + Send + Sync>,
        closed: Arc<dyn Fn() + Send + Sync>,
        failed: Arc<dyn Fn(String) + Send + Sync>,
    ) {
        let handle = Arc::clone(&self.handle);
        let inspect: super::retention::InspectCallback = Arc::new(move || {
            let handle = Arc::clone(&handle);
            Box::pin(async move { handle.inspect_activity().await })
        });
        let terminal = Arc::clone(self);
        let terminate: super::retention::TerminateCallback = Arc::new(move || {
            let terminal = Arc::clone(&terminal);
            let closing = Arc::clone(&closing);
            let closed = Arc::clone(&closed);
            Box::pin(async move {
                closing();
                let result = terminal.close_process().await;
                if result.is_ok() {
                    closed();
                }
                result
            })
        });
        let retention = TerminalRetention::start(policy, inspect, terminate, failed);
        *self
            .retention
            .lock()
            .expect("browser terminal retention poisoned") = Some(retention);
    }

    /// Retain this committed process independently of output attachment.
    pub fn retain(
        self: &Arc<Self>,
        cancellation: CancelToken,
    ) -> Result<super::retention::TerminalRetentionHold, super::retention::RetainError> {
        let retention = self
            .retention
            .lock()
            .expect("browser terminal retention poisoned")
            .clone();
        let Some(retention) = retention else {
            return Err(super::retention::RetainError::Unavailable(
                RemoteError::terminal_unavailable("Terminal has not been committed"),
            ));
        };
        retention.retain(cancellation)
    }

    /// Attach with exclusive input control; older attachments keep receiving output.
    ///
    /// Rust integration supplies the decoded uplink as an ordered channel. Returning the receiver or aborting the
    /// token interrupts pending reads exactly like returning the TypeScript async iterator.
    pub async fn attach(
        self: &Arc<Self>,
        input: mpsc::Receiver<TerminalInput>,
        limits: TerminalInputLimits,
        cancellation: CancelToken,
        input_window: Option<RemoteUplinkWindow>,
    ) -> Result<TerminalAttachment, Cancelled> {
        cancellation.throw_if_aborted()?;
        let follower = TerminalFollower::new(self.max_buffered_bytes);
        let id = self.next_follower.fetch_add(1, Ordering::Relaxed);
        let baseline = {
            let _operation = self.operations.lock().await;
            cancellation.throw_if_aborted()?;
            {
                let mut state = self.state.lock().expect("browser terminal state poisoned");
                state.controller = Some(id);
            }
            // Oracle ordering matters for replay: existing followers learn about the control
            // transfer before the opening screen is captured, while the new follower is added
            // only after that capture. Consequently every byte is either inside its baseline or
            // in exactly one later output frame—never both, never neither.
            self.broadcast_state();
            let mut state = self.state.lock().expect("browser terminal state poisoned");
            let writable = writable_locked(&state, id);
            let snapshot = TerminalFrame::Snapshot {
                sequence: self.sequence.load(Ordering::SeqCst),
                screen: state.screen.serialize(),
                info: state.info.clone(),
                writable,
                encoded_screen: None,
                styled_screen: Some(state.screen.styled_screen()),
                input_window,
            };
            state.followers.insert(id, follower.clone());
            snapshot
        };
        let input_task =
            self.spawn_input(input, id, follower.clone(), limits, cancellation.clone());
        Ok(TerminalAttachment {
            terminal: Arc::clone(self),
            id,
            follower,
            baseline: Mutex::new(Some(baseline)),
            cancellation,
            input_task: Mutex::new(Some(input_task)),
            detached: Mutex::new(false),
        })
    }

    fn spawn_input(
        self: &Arc<Self>,
        mut input: mpsc::Receiver<TerminalInput>,
        follower_id: u64,
        follower: TerminalFollower,
        limits: TerminalInputLimits,
        cancellation: CancelToken,
    ) -> JoinHandle<()> {
        let terminal = Arc::clone(self);
        dsh_prelude::tokio::spawn(async move {
            let mut expected = 1u64;
            loop {
                let command = dsh_prelude::tokio::select! {
                    command = input.recv() => command,
                    _ = cancellation.cancelled() => None,
                };
                let Some(command) = command else { break };
                if cancellation.is_aborted() || !follower.active() {
                    break;
                }
                if command.sequence() != expected {
                    follower.fail(TerminalFollowerError(
                        "Terminal input sequence has a gap".into(),
                    ));
                    break;
                }
                let sequence = expected;
                expected += 1;
                match terminal
                    .apply_input(command, follower_id, limits, &cancellation)
                    .await
                {
                    Ok(()) => follower.push(TerminalFrame::Ack {
                        sequence,
                        refusal: None,
                    }),
                    Err(InputFailure::Refusal(refusal)) => {
                        follower.push(TerminalFrame::Ack {
                            sequence,
                            refusal: Some(refusal),
                        });
                    }
                    Err(InputFailure::Failed(message)) => {
                        if terminal.exited() {
                            follower.push(TerminalFrame::Ack {
                                sequence,
                                refusal: Some(TerminalControlRefusal::NotRunning),
                            });
                        } else {
                            follower.fail(TerminalFollowerError(message));
                            break;
                        }
                    }
                    Err(InputFailure::Cancelled(_)) => break,
                }
            }
        })
    }

    async fn apply_input(
        &self,
        command: TerminalInput,
        follower_id: u64,
        limits: TerminalInputLimits,
        cancellation: &CancelToken,
    ) -> Result<(), InputFailure> {
        let _operation = self.operations.lock().await;
        cancellation
            .throw_if_aborted()
            .map_err(InputFailure::Cancelled)?;
        self.require_controller(follower_id)?;
        match command {
            TerminalInput::Write { data, typed, .. } => {
                if data.len() > limits.max_input_bytes {
                    return Err(InputFailure::Failed(
                        "Terminal input exceeds the configured limit".into(),
                    ));
                }
                if typed == Some(true) {
                    let mut state = self.state.lock().expect("browser terminal state poisoned");
                    if state.info.control == TerminalParty::Agent {
                        state.info.control = TerminalParty::User;
                        drop(state);
                        self.broadcast_state();
                    }
                }
                if let Some(retention) = self
                    .retention
                    .lock()
                    .expect("browser terminal retention poisoned")
                    .as_ref()
                {
                    retention.invalidate();
                }
                self.handle
                    .write(&data)
                    .await
                    .map_err(InputFailure::Failed)?;
            }
            TerminalInput::Resize { cols, rows, .. } => {
                if cols < 2 || cols > limits.max_cols || rows < 1 || rows > limits.max_rows {
                    return Err(InputFailure::Failed(
                        "Terminal dimensions exceed the configured limits".into(),
                    ));
                }
                self.handle
                    .resize(cols, rows)
                    .await
                    .map_err(InputFailure::Failed)?;
                {
                    let mut state = self.state.lock().expect("browser terminal state poisoned");
                    state.screen.resize(cols, rows);
                    state.info.cols = cols;
                    state.info.rows = rows;
                }
                self.broadcast_state();
            }
        }
        Ok(())
    }

    fn require_controller(&self, follower_id: u64) -> Result<(), InputFailure> {
        let state = self.state.lock().expect("browser terminal state poisoned");
        if state.exited || state.closing || state.info.state != TerminalProcessState::Running {
            return Err(InputFailure::Refusal(TerminalControlRefusal::NotRunning));
        }
        if state.controller != Some(follower_id)
            || !state
                .followers
                .get(&follower_id)
                .is_some_and(TerminalFollower::active)
        {
            return Err(InputFailure::Refusal(TerminalControlRefusal::ReadOnly));
        }
        Ok(())
    }

    fn writable(&self, follower_id: u64) -> bool {
        let state = self.state.lock().expect("browser terminal state poisoned");
        writable_locked(&state, follower_id)
    }

    fn exited(&self) -> bool {
        self.state
            .lock()
            .expect("browser terminal state poisoned")
            .exited
    }

    fn broadcast_state(&self) {
        let state = self.state.lock().expect("browser terminal state poisoned");
        for (id, follower) in &state.followers {
            follower.push(TerminalFrame::State {
                info: state.info.clone(),
                writable: writable_locked(&state, *id),
            });
        }
        drop(state);
        self.advance();
        if let Some(listener) = self
            .state_listener
            .lock()
            .expect("browser terminal listener poisoned")
            .as_ref()
        {
            listener();
        }
    }

    fn broadcast(&self, frame: TerminalFrame) {
        let state = self.state.lock().expect("browser terminal state poisoned");
        for follower in state.followers.values() {
            follower.push(frame.clone());
        }
    }

    /// Set the one listener that reports published state changes to the owner's roster; a later call replaces it.
    pub fn set_state_listener(&self, listener: Arc<dyn Fn() + Send + Sync>) {
        *self
            .state_listener
            .lock()
            .expect("browser terminal listener poisoned") = Some(listener);
    }

    /// Observe shell lifecycle without interpreting output.
    pub async fn inspect_activity(&self) -> SubprocessTerminalActivityState {
        self.handle
            .inspect_activity()
            .await
            .map(|activity| activity.state)
            .unwrap_or(SubprocessTerminalActivityState::Unknown)
    }

    pub fn pid(&self) -> u32 {
        self.handle.pid()
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    /// Wait until output or state changes after a known revision.
    pub async fn changed(&self, after: u64, cancellation: &CancelToken) -> Result<u64, Cancelled> {
        loop {
            let revision = self.revision();
            if revision > after {
                return Ok(revision);
            }
            cancellation.throw_if_aborted()?;
            let notified = self.revision_notify.notified();
            dsh_prelude::tokio::select! {
                _ = notified => {}
                _ = cancellation.cancelled() => cancellation.throw_if_aborted()?,
            }
        }
    }

    fn advance(&self) {
        self.revision.fetch_add(1, Ordering::SeqCst);
        self.revision_notify.notify_waiters();
    }

    /// Write agent input in order with browser input and output.
    pub async fn agent_write(&self, data: &str) -> Result<(), AgentTerminalError> {
        let _operation = self.operations.lock().await;
        self.require_agent_control()?;
        if let Some(retention) = self
            .retention
            .lock()
            .expect("browser terminal retention poisoned")
            .as_ref()
        {
            retention.invalidate();
        }
        self.handle.write(data).await.map_err(|message| {
            AgentTerminalError::new(AgentTerminalErrorCode::Unavailable, message)
        })
    }

    /// Deliver a signal to the foreground process group on the agent's behalf.
    pub async fn agent_signal(
        &self,
        signal: SubprocessTerminalSignal,
    ) -> Result<u32, AgentTerminalError> {
        let _operation = self.operations.lock().await;
        self.require_agent_control()?;
        if let Some(retention) = self
            .retention
            .lock()
            .expect("browser terminal retention poisoned")
            .as_ref()
        {
            retention.invalidate();
        }
        self.handle
            .signal_foreground(signal)
            .await
            .map_err(|message| {
                AgentTerminalError::new(AgentTerminalErrorCode::Unavailable, message)
            })
    }

    /// Inspect the foreground process group without changing input control.
    pub async fn inspect_foreground(&self) -> Result<Option<SubprocessTerminalForeground>, String> {
        self.handle.inspect_foreground().await
    }

    /// Wait until output received before the call, and input queued before it, are applied.
    pub async fn drain(&self) {
        let _operation = self.operations.lock().await;
    }

    /// Render a newest-relative page of the screen as applied so far.
    pub fn read_screen(
        &self,
        request: TerminalScreenRequest,
    ) -> Result<TerminalScreenPage, AgentTerminalError> {
        let state = self.state.lock().expect("browser terminal state poisoned");
        self.require_screen_locked(&state)?;
        Ok(state.screen.read_page(request))
    }

    /// Mark the start of the cursor's logical line on the screen as applied so far.
    pub fn mark_screen(&self) -> Result<TerminalScreenMark, AgentTerminalError> {
        let state = self.state.lock().expect("browser terminal state poisoned");
        self.require_screen_locked(&state)?;
        Ok(TerminalScreenMark {
            terminal_state: Arc::clone(&self.state),
            mark: state.screen.mark(),
        })
    }

    fn require_agent_control(&self) -> Result<(), AgentTerminalError> {
        let state = self.state.lock().expect("browser terminal state poisoned");
        if state.exited || state.closing || state.info.state != TerminalProcessState::Running {
            return Err(AgentTerminalError::new(
                AgentTerminalErrorCode::NotRunning,
                "The terminal is not running",
            ));
        }
        if state.info.control != TerminalParty::Agent {
            return Err(AgentTerminalError::new(
                AgentTerminalErrorCode::UserControl,
                "The user has taken over this terminal",
            ));
        }
        Ok(())
    }

    pub fn screen_released(&self) -> bool {
        self.state
            .lock()
            .expect("browser terminal state poisoned")
            .screen_disposed
    }

    fn require_screen_locked(
        &self,
        state: &TerminalMutableState,
    ) -> Result<(), AgentTerminalError> {
        if state.screen_disposed {
            return Err(AgentTerminalError::new(
                AgentTerminalErrorCode::Unavailable,
                "The terminal was closed",
            ));
        }
        Ok(())
    }

    /// Publish a display name to every attached view.
    pub fn rename(&self, title: impl Into<String>) {
        {
            let mut state = self.state.lock().expect("browser terminal state poisoned");
            state.info.title = title.into();
        }
        self.broadcast_state();
    }

    pub fn info(&self) -> WebTerminalInfo {
        self.state
            .lock()
            .expect("browser terminal state poisoned")
            .info
            .clone()
    }

    /// Terminate the complete provider-owned process range before releasing its screen.
    pub async fn close(self: &Arc<Self>) -> Result<(), String> {
        let retention = self
            .retention
            .lock()
            .expect("browser terminal retention poisoned")
            .clone();
        if let Some(retention) = retention {
            retention.close().await
        } else {
            self.close_process().await
        }
    }

    /// Stop unattended cleanup scheduling and await final process cleanup.
    pub async fn dispose(self: &Arc<Self>) -> Result<(), String> {
        let retention = self
            .retention
            .lock()
            .expect("browser terminal retention poisoned")
            .clone();
        if let Some(retention) = retention {
            retention.dispose().await
        } else {
            self.close_process().await
        }
    }

    /// Provider cleanup without delegating through retention; retention's terminate callback uses this private path.
    pub async fn close_process(self: &Arc<Self>) -> Result<(), String> {
        let _closing = self.closing_lock.lock().await;
        {
            let mut state = self.state.lock().expect("browser terminal state poisoned");
            if state.closed {
                return Ok(());
            }
            state.closing = true;
        }
        if let Err(error) = self.handle.terminate().await {
            // Failure remains retryable: the terminal is no longer closing in the oracle until a later close call
            // re-enters provider termination, while the published process and screen remain unchanged.
            self.state
                .lock()
                .expect("browser terminal state poisoned")
                .closing = false;
            return Err(error);
        }
        let consume_task = self
            .consume_task
            .lock()
            .expect("browser terminal consume task poisoned")
            .take();
        if let Some(task) = consume_task {
            let _ = task.await;
        }
        (self.release)().await;
        let followers = {
            let mut state = self.state.lock().expect("browser terminal state poisoned");
            state.closed = true;
            state
                .followers
                .drain()
                .map(|(_, follower)| follower)
                .collect::<Vec<_>>()
        };
        for follower in followers {
            follower.finish();
        }
        let mut state = self.state.lock().expect("browser terminal state poisoned");
        state.screen_disposed = true;
        state.screen.dispose();
        Ok(())
    }

    async fn consume_output(self: Arc<Self>) {
        let mut decoder = Utf8StreamDecoder::default();
        loop {
            match self.handle.read_output().await {
                Ok(Some(bytes)) => {
                    let data = decoder.push(&bytes, false);
                    self.output(data).await;
                }
                Ok(None) => {
                    let tail = decoder.push(&[], true);
                    self.output(tail).await;
                    break;
                }
                Err(error) => {
                    self.publish_terminal_failure(error);
                    return;
                }
            }
        }
        let result = loop {
            if let Some(result) = self.outcome.borrow().clone() {
                break result;
            }
            let mut outcome = self.outcome.clone();
            if outcome.changed().await.is_err() {
                break Err("Terminal outcome publisher ended".into());
            }
        };
        match result {
            Ok(outcome) => {
                let mut state = self.state.lock().expect("browser terminal state poisoned");
                state.info.state = TerminalProcessState::Exited;
                state.info.exit_code = outcome.exit_code;
            }
            Err(error) => {
                let mut state = self.state.lock().expect("browser terminal state poisoned");
                state.info.state = TerminalProcessState::Failed;
                state.info.error = Some(error);
            }
        }
        self.broadcast_state();
    }

    fn publish_terminal_failure(&self, error: String) {
        {
            let mut state = self.state.lock().expect("browser terminal state poisoned");
            state.info.state = TerminalProcessState::Failed;
            state.info.error = Some(error);
        }
        self.broadcast_state();
    }

    async fn output(&self, data: String) {
        if data.is_empty() {
            return;
        }
        let _operation = self.operations.lock().await;
        {
            let mut state = self.state.lock().expect("browser terminal state poisoned");
            if !state.screen_disposed {
                state.screen.write(&data);
            }
        }
        let sequence = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        self.broadcast(TerminalFrame::Output { sequence, data });
        self.advance();
    }
}

fn writable_locked(state: &TerminalMutableState, follower_id: u64) -> bool {
    !state.exited
        && !state.closing
        && state.info.state == TerminalProcessState::Running
        && state.controller == Some(follower_id)
}

enum InputFailure {
    Refusal(TerminalControlRefusal),
    Failed(String),
    Cancelled(Cancelled),
}

/// One output/input attachment. Its process remains alive when this value detaches or is dropped.
pub struct TerminalAttachment {
    terminal: Arc<BrowserTerminal>,
    id: u64,
    follower: TerminalFollower,
    baseline: Mutex<Option<TerminalFrame>>,
    cancellation: CancelToken,
    input_task: Mutex<Option<JoinHandle<()>>>,
    detached: Mutex<bool>,
}

impl TerminalAttachment {
    /// Receive the baseline first, then ordered follower frames.
    pub async fn next(&self) -> Result<Option<TerminalFrame>, TerminalFollowerError> {
        if let Some(frame) = self
            .baseline
            .lock()
            .expect("terminal attachment baseline poisoned")
            .take()
        {
            return Ok(Some(frame));
        }
        self.follower.next(&self.cancellation).await
    }

    /// Detach output and input without terminating the process, joining the in-flight input operation first.
    pub async fn detach(&self) {
        {
            let mut detached = self
                .detached
                .lock()
                .expect("terminal attachment state poisoned");
            if *detached {
                return;
            }
            *detached = true;
        }
        self.cancellation.abort("Terminal attachment detached");
        self.follower.close();
        {
            let mut state = self
                .terminal
                .state
                .lock()
                .expect("browser terminal state poisoned");
            state.followers.remove(&self.id);
            if state.controller == Some(self.id) {
                state.controller = None;
                drop(state);
                self.terminal.broadcast_state();
            }
        }
        let task = {
            let mut input_task = self
                .input_task
                .lock()
                .expect("terminal attachment input task poisoned");
            input_task.take()
        };
        if let Some(task) = task {
            let _ = task.await;
        }
    }

    pub fn writable(&self) -> bool {
        self.terminal.writable(self.id)
    }

    pub fn follower(&self) -> TerminalFollower {
        self.follower.clone()
    }
}

impl Drop for TerminalAttachment {
    fn drop(&mut self) {
        self.cancellation.abort("Terminal attachment dropped");
        self.follower.close();
        let mut state = self
            .terminal
            .state
            .lock()
            .expect("browser terminal state poisoned");
        state.followers.remove(&self.id);
        if state.controller == Some(self.id) {
            state.controller = None;
        }
    }
}

/// A live emulator marker tied to terminal screen-release validation.
pub struct TerminalScreenMark {
    terminal_state: Arc<Mutex<TerminalMutableState>>,
    mark: EmulatorMark,
}

impl TerminalScreenMark {
    pub fn lines(&mut self) -> Result<TerminalScreenMarkLines, AgentTerminalError> {
        let state = self
            .terminal_state
            .lock()
            .expect("browser terminal state poisoned");
        if state.screen_disposed {
            return Err(AgentTerminalError::new(
                AgentTerminalErrorCode::Unavailable,
                "The terminal was closed",
            ));
        }
        Ok(state.screen.mark_lines(&mut self.mark))
    }

    pub fn dispose(&mut self) {
        self.mark.dispose();
    }
}

/// Incremental UTF-8 decoder preserving a leading BOM and replacing malformed/incomplete tails with U+FFFD.
#[derive(Default)]
struct Utf8StreamDecoder {
    pending: Vec<u8>,
}

impl Utf8StreamDecoder {
    fn push(&mut self, bytes: &[u8], eof: bool) -> String {
        self.pending.extend_from_slice(bytes);
        let mut output = String::new();
        loop {
            match std::str::from_utf8(&self.pending) {
                Ok(valid) => {
                    output.push_str(valid);
                    self.pending.clear();
                    break;
                }
                Err(error) if error.error_len().is_none() && !eof => {
                    let valid_up_to = error.valid_up_to();
                    output.push_str(
                        std::str::from_utf8(&self.pending[..valid_up_to]).expect("valid prefix"),
                    );
                    self.pending.drain(..valid_up_to);
                    break;
                }
                Err(error) => {
                    let valid_up_to = error.valid_up_to();
                    output.push_str(
                        std::str::from_utf8(&self.pending[..valid_up_to]).expect("valid prefix"),
                    );
                    output.push('\u{fffd}');
                    let invalid = valid_up_to
                        + error
                            .error_len()
                            .unwrap_or(self.pending.len() - valid_up_to);
                    self.pending.drain(..invalid.min(self.pending.len()));
                }
            }
            if self.pending.is_empty() {
                break;
            }
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u004b::types::TerminalShell;
    use dsh_prelude::tokio::sync::{Mutex as TokioMutex, mpsc, watch};
    use std::sync::atomic::AtomicBool;
    use dsh_prelude::tokio::time::timeout;
    use std::time::Duration;

    struct ScriptedProcess {
        output_tx: mpsc::UnboundedSender<Vec<u8>>,
        output_rx: TokioMutex<mpsc::UnboundedReceiver<Vec<u8>>>,
        outcome_tx: watch::Sender<Option<SubprocessOutcome>>,
        terminated: AtomicBool,
    }

    impl ScriptedProcess {
        fn new() -> Self {
            let (output_tx, output_rx) = mpsc::unbounded_channel();
            let (outcome_tx, _) = watch::channel(None);
            Self {
                output_tx,
                output_rx: TokioMutex::new(output_rx),
                outcome_tx,
                terminated: AtomicBool::new(false),
            }
        }

        fn emit(&self, data: &str) {
            self.output_tx
                .send(data.as_bytes().to_vec())
                .expect("scripted output receiver");
        }
    }

    #[dsh_prelude::async_trait]
    impl BrowserTerminalProcess for ScriptedProcess {
        fn pid(&self) -> u32 {
            1
        }

        async fn read_output(&self) -> Result<Option<Vec<u8>>, String> {
            if self.terminated.load(Ordering::SeqCst) {
                return Ok(None);
            }
            let mut receiver = self.output_rx.lock().await;
            let chunk = receiver.recv().await;
            if self.terminated.load(Ordering::SeqCst) {
                return Ok(None);
            }
            Ok(chunk)
        }

        async fn wait_done(&self) -> Result<SubprocessOutcome, String> {
            let mut outcome = self.outcome_tx.subscribe();
            loop {
                if let Some(value) = *outcome.borrow() {
                    return Ok(value);
                }
                outcome
                    .changed()
                    .await
                    .map_err(|_| "scripted outcome sender closed".to_owned())?;
            }
        }

        async fn write(&self, _data: &str) -> Result<(), String> {
            Ok(())
        }

        async fn resize(&self, _cols: usize, _rows: usize) -> Result<(), String> {
            Ok(())
        }

        async fn inspect_activity(&self) -> Result<SubprocessTerminalActivity, String> {
            Ok(SubprocessTerminalActivity {
                state: SubprocessTerminalActivityState::Unknown,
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
            Ok(1)
        }

        async fn terminate(&self) -> Result<(), String> {
            if !self.terminated.swap(true, Ordering::SeqCst) {
                let _ = self.outcome_tx.send(Some(SubprocessOutcome {
                    exit_code: Some(0),
                    signal: None,
                }));
                // Wake a blocked output read; the terminated check above turns it into EOF.
                let _ = self.output_tx.send(Vec::new());
            }
            Ok(())
        }
    }

    struct ControlledProcess {
        output: tokio::sync::Mutex<mpsc::Receiver<Vec<u8>>>,
        outcome: watch::Receiver<Option<Result<SubprocessOutcome, String>>>,
        resize_entered: Notify,
        resize_release: Notify,
        block_resize: bool,
        resizes: Mutex<Vec<(usize, usize)>>,
    }

    #[dsh_prelude::async_trait]
    impl BrowserTerminalProcess for ControlledProcess {
        fn pid(&self) -> u32 {
            4242
        }

        async fn read_output(&self) -> Result<Option<Vec<u8>>, String> {
            Ok(self.output.lock().await.recv().await)
        }

        async fn wait_done(&self) -> Result<SubprocessOutcome, String> {
            let mut outcome = self.outcome.clone();
            loop {
                if let Some(result) = outcome.borrow().clone() {
                    return result;
                }
                outcome
                    .changed()
                    .await
                    .map_err(|_| "controlled outcome sender dropped".to_owned())?;
            }
        }

        async fn write(&self, _data: &str) -> Result<(), String> {
            Ok(())
        }

        async fn resize(&self, cols: usize, rows: usize) -> Result<(), String> {
            self.resizes
                .lock()
                .expect("controlled resize log poisoned")
                .push((cols, rows));
            if self.block_resize {
                self.resize_entered.notify_one();
                self.resize_release.notified().await;
                return Err("terminal process has exited".into());
            }
            Ok(())
        }

        async fn inspect_activity(&self) -> Result<SubprocessTerminalActivity, String> {
            Ok(SubprocessTerminalActivity {
                state: SubprocessTerminalActivityState::Unknown,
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
            Ok(4242)
        }

        async fn terminate(&self) -> Result<(), String> {
            Ok(())
        }
    }

    fn info() -> WebTerminalInfo {
        WebTerminalInfo {
            id: "terminal-test".into(),
            title: "bash".into(),
            shell: TerminalShell {
                path: "/bin/bash".into(),
                args: vec!["-i".into()],
                name: "bash".into(),
            },
            cwd: "/workspace".into(),
            cols: 80,
            rows: 24,
            state: TerminalProcessState::Running,
            exit_code: None,
            error: None,
            origin: TerminalParty::User,
            control: TerminalParty::User,
            sandbox_mode: None,
        }
    }

    fn limits() -> TerminalInputLimits {
        TerminalInputLimits {
            max_input_bytes: 1000,
            max_cols: 200,
            max_rows: 100,
        }
    }

    fn controlled(
        block_resize: bool,
    ) -> (
        Arc<ControlledProcess>,
        mpsc::Sender<Vec<u8>>,
        watch::Sender<Option<Result<SubprocessOutcome, String>>>,
    ) {
        let (output_sender, output_receiver) = mpsc::channel(8);
        let (outcome_sender, outcome) = watch::channel(None);
        (
            Arc::new(ControlledProcess {
                output: tokio::sync::Mutex::new(output_receiver),
                outcome,
                resize_entered: Notify::new(),
                resize_release: Notify::new(),
                block_resize,
                resizes: Mutex::new(Vec::new()),
            }),
            output_sender,
            outcome_sender,
        )
    }

    async fn attach(
        terminal: &Arc<BrowserTerminal>,
    ) -> (mpsc::Sender<TerminalInput>, TerminalAttachment) {
        let (input_sender, input) = mpsc::channel(16);
        let attachment = terminal
            .attach(
                input,
                TerminalInputLimits {
                    max_input_bytes: 1000,
                    max_cols: 200,
                    max_rows: 100,
                },
                CancelToken::new(),
                None,
            )
            .await
            .expect("attach controlled terminal");
        assert!(matches!(
            attachment.next().await.expect("baseline frame"),
            Some(TerminalFrame::Snapshot { .. })
        ));
        (input_sender, attachment)
    }

    fn styled_text(screen: &super::super::types::TerminalStyledScreen) -> String {
        screen
            .rows
            .iter()
            .map(|row| {
                row.cells
                    .iter()
                    .filter(|cell| !cell.continuation)
                    .map(|cell| cell.text.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[tokio::test]
    async fn reattach_recovers_exact_screen_without_duplicate_output() {
        let process = Arc::new(ScriptedProcess::new());
        let terminal = BrowserTerminal::start(process.clone(), info(), 100, 100_000, None);
        let cancellation = CancelToken::new();

        let (_first_input, first_receiver) = mpsc::channel(1);
        let first = terminal
            .attach(first_receiver, limits(), CancelToken::new(), None)
            .await
            .expect("first attachment");
        let first_baseline = first
            .next()
            .await
            .expect("first baseline read")
            .expect("first baseline");
        assert!(matches!(
            first_baseline,
            TerminalFrame::Snapshot { sequence: 0, .. }
        ));

        let before = terminal.revision();
        process.emit("hello\r\n");
        dsh_prelude::tokio::time::timeout(
            Duration::from_secs(1),
            terminal.changed(before, &cancellation),
        )
        .await
        .expect("hello output timed out")
        .expect("hello output revision");
        assert!(matches!(
            first.next().await.expect("hello frame").expect("open first stream"),
            TerminalFrame::Output {
                sequence: 1,
                ref data,
            } if data.as_str() == "hello\r\n"
        ));
        first.detach().await;

        let before = terminal.revision();
        process.emit("world");
        dsh_prelude::tokio::time::timeout(
            Duration::from_secs(1),
            terminal.changed(before, &cancellation),
        )
        .await
        .expect("world output timed out")
        .expect("world output revision");

        let (_second_input, second_receiver) = mpsc::channel(1);
        let second = terminal
            .attach(second_receiver, limits(), CancelToken::new(), None)
            .await
            .expect("second attachment");
        let baseline = second
            .next()
            .await
            .expect("second baseline read")
            .expect("second baseline");
        let TerminalFrame::Snapshot {
            sequence,
            screen,
            styled_screen,
            ..
        } = baseline
        else {
            panic!("second attachment did not open with a snapshot");
        };
        assert_eq!(sequence, 2);
        assert!(
            screen.contains("hello"),
            "baseline lost earlier output: {screen}"
        );
        assert!(
            screen.contains("world"),
            "baseline lost detached output: {screen}"
        );
        let styled = styled_screen.expect("native recovery projection");
        let styled_text = styled_text(&styled);
        assert!(
            styled_text.contains("hello"),
            "styled baseline lost hello: {styled_text}"
        );
        assert!(
            styled_text.contains("world"),
            "styled baseline lost world: {styled_text}"
        );

        assert!(
            dsh_prelude::tokio::time::timeout(Duration::from_millis(75), second.next())
                .await
                .is_err(),
            "reattachment replayed output already present in its baseline"
        );
        second.detach().await;
        terminal.close().await.expect("close terminal");
    }

    #[tokio::test]
    async fn in_flight_resize_rejected_during_exit_is_acknowledged_and_output_drains() {
        let (process, output, outcome) = controlled(true);
        let terminal = BrowserTerminal::start(process.clone(), info(), 100, 100_000, None);
        let (input, attachment) = attach(&terminal).await;
        input
            .send(TerminalInput::Resize {
                sequence: 1,
                cols: 90,
                rows: 25,
            })
            .await
            .expect("queue resize");
        timeout(Duration::from_secs(1), process.resize_entered.notified())
            .await
            .expect("resize entered");

        outcome
            .send(Some(Ok(SubprocessOutcome {
                exit_code: Some(7),
                signal: None,
            })))
            .expect("publish outcome");
        timeout(Duration::from_secs(1), async {
            while !terminal.exited() {
                dsh_prelude::tokio::task::yield_now().await;
            }
        })
        .await
        .expect("terminal observed outcome");
        output
            .send(b"FINAL OUTPUT".to_vec())
            .await
            .expect("queue final output");
        drop(output);
        process.resize_release.notify_one();

        let mut frames = Vec::new();
        for _ in 0..6 {
            frames.push(
                timeout(Duration::from_secs(1), attachment.next())
                    .await
                    .expect("frame timed out")
                    .expect("attachment failed")
                    .expect("attachment ended early"),
            );
            let acknowledged = frames.iter().any(|frame| {
                matches!(
                    frame,
                    TerminalFrame::Ack {
                        sequence: 1,
                        refusal: Some(TerminalControlRefusal::NotRunning),
                    }
                )
            });
            let output_drained = frames.iter().any(|frame| {
                matches!(
                    frame,
                    TerminalFrame::Output { data, .. } if data == "FINAL OUTPUT"
                )
            });
            let exit_published = frames.iter().any(|frame| {
                matches!(
                    frame,
                    TerminalFrame::State { info, writable: false }
                        if info.state == TerminalProcessState::Exited && info.exit_code == Some(7)
                )
            });
            if acknowledged && output_drained && exit_published {
                break;
            }
        }
        assert!(frames.iter().any(|frame| matches!(
            frame,
            TerminalFrame::Ack {
                sequence: 1,
                refusal: Some(TerminalControlRefusal::NotRunning),
            }
        )));
        assert!(frames.iter().any(|frame| matches!(
            frame,
            TerminalFrame::Output { data, .. } if data == "FINAL OUTPUT"
        )));
        assert!(frames.iter().any(|frame| matches!(
            frame,
            TerminalFrame::State { info, writable: false }
                if info.state == TerminalProcessState::Exited && info.exit_code == Some(7)
        )));
        terminal.close().await.expect("close controlled terminal");
    }

    #[tokio::test]
    async fn rapid_resizes_reach_the_provider_in_input_order() {
        let (process, output, outcome) = controlled(false);
        let terminal = BrowserTerminal::start(process.clone(), info(), 100, 100_000, None);
        let (input, attachment) = attach(&terminal).await;
        let dimensions = (0..8)
            .map(|index| (90 + index, 25 + usize::from(index % 2)))
            .collect::<Vec<_>>();
        for (index, (cols, rows)) in dimensions.iter().copied().enumerate() {
            input
                .send(TerminalInput::Resize {
                    sequence: index as u64 + 1,
                    cols,
                    rows,
                })
                .await
                .expect("queue rapid resize");
        }

        let mut acknowledgements = Vec::new();
        for _ in 0..32 {
            match timeout(Duration::from_secs(1), attachment.next())
                .await
                .expect("frame timed out")
                .expect("attachment failed")
                .expect("attachment ended early")
            {
                TerminalFrame::Ack { sequence, refusal } => {
                    assert_eq!(refusal, None);
                    acknowledgements.push(sequence);
                    if acknowledgements.len() == dimensions.len() {
                        break;
                    }
                }
                TerminalFrame::State { .. } => {}
                other => panic!("unexpected frame during rapid resize: {other:?}"),
            }
        }
        assert_eq!(
            acknowledgements,
            (1..=dimensions.len() as u64).collect::<Vec<_>>()
        );
        assert_eq!(
            *process
                .resizes
                .lock()
                .expect("controlled resize log poisoned"),
            dimensions
        );
        assert_eq!(terminal.info().cols, 97);
        assert_eq!(terminal.info().rows, 26);

        outcome
            .send(Some(Ok(SubprocessOutcome {
                exit_code: Some(0),
                signal: None,
            })))
            .expect("publish outcome");
        drop(output);
        terminal.close().await.expect("close controlled terminal");
    }

    #[test]
    fn resize_input_wire_shape_is_oracle_exact() {
        assert_eq!(
            dsh_prelude::serde_json::to_value(TerminalInput::Resize {
                sequence: 2,
                cols: 100,
                rows: 30,
            })
            .expect("encode resize"),
            dsh_prelude::serde_json::json!({
                "type": "resize",
                "sequence": 2,
                "cols": 100,
                "rows": 30,
            })
        );
    }
}
