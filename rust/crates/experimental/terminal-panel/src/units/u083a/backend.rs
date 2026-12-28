//! Terminal registry backend whose sessions are Agent terminals in the Session's sidebar.
//!
//! Port of `packages/experimental/terminal-panel/src/backend.ts` and
//! `session.ts`: the startup wait, the send readiness loop, the output
//! retention window, the launch-policy guard, and takeover handling. PTY
//! allocation belongs to [`PanelTerminalHost`]; this module owns only the
//! registry-facing state machines.

use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use dsh_prelude::async_trait;
use dsh_prelude::tokio::sync::watch;
use dsh_terminal_terminal::units::u114b::{
    Backend, BackendSession, CancellationToken, ReadRequest, ReadResult, SendOperation, SendRead,
    SendRequest, SendResult, Signal, SpawnSpec, Status, TerminalBackendCleanupError, TerminalError,
    WaitReason, error_codes,
};

use super::ports::{
    PanelControl, PanelErrorCode, PanelHostError, PanelOpenRequest, PanelOrigin, PanelProcessState,
    PanelScreenMark, PanelScreenRequest, PanelSignal, PanelTerminal, PanelTerminalHost,
    PanelTerminalInfo,
};
use super::{
    DEFAULT_READ_LINES, POLICY_CHANGED, SUBAGENT_REFUSAL, SandboxPolicySummary, TAKEN_OVER,
    TerminalForeground, TerminalPanelConfig, TerminalScreenPage, newest_bytes, same_policy,
    waits_for_input,
};

/// Startup thresholds and the bound of the returned startup screen.
#[derive(Clone, Copy, Debug)]
pub struct StartupOptions {
    startup_silence_ms: u64,
    startup_timeout_ms: u64,
    probe_interval_ms: u64,
    max_read_bytes: usize,
}

impl From<&TerminalPanelConfig> for StartupOptions {
    fn from(config: &TerminalPanelConfig) -> Self {
        Self {
            startup_silence_ms: config.startup_silence_ms,
            startup_timeout_ms: config.startup_timeout_ms,
            probe_interval_ms: config.probe_interval_ms,
            max_read_bytes: config.max_read_bytes,
        }
    }
}

/// Thresholds that decide when a send returns, and the byte bound of returned text.
#[derive(Clone, Copy, Debug)]
pub struct PanelSendOptions {
    pub prompt_silence_ms: u64,
    pub probe_interval_ms: u64,
    pub idle_silence_ms: u64,
    pub timeout_ms: u64,
    pub max_read_bytes: usize,
}

impl From<&TerminalPanelConfig> for PanelSendOptions {
    fn from(config: &TerminalPanelConfig) -> Self {
        Self {
            prompt_silence_ms: config.prompt_silence_ms,
            probe_interval_ms: config.probe_interval_ms,
            idle_silence_ms: config.idle_silence_ms,
            timeout_ms: config.timeout_ms,
            max_read_bytes: config.max_read_bytes,
        }
    }
}

/// The sandbox policy an Agent terminal launched under and the policy its Session resolves now.
pub struct PanelTerminalPolicy {
    pub launched: SandboxPolicySummary,
    pub current: Box<dyn Fn() -> SandboxPolicySummary + Send + Sync>,
}

/// Milliseconds since the wait began; every silence and deadline compares this clock.
fn now_ms(origin: Instant) -> u64 {
    u64::try_from(origin.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Inspect the foreground process group, treating an inspection failure as unknown.
async fn inspect(terminal: &Arc<dyn PanelTerminal>) -> Option<TerminalForeground> {
    terminal.inspect_foreground().await.ok().flatten()
}

/// Wait for a revision after `revision`, a delay, or `stop`, whichever comes first.
async fn changed_within(
    terminal: &Arc<dyn PanelTerminal>,
    revision: u64,
    delay_ms: u64,
    stop: &CancellationToken,
) -> Result<bool, PanelHostError> {
    if terminal.revision() > revision {
        return Ok(true);
    }
    let wait = CancellationToken::new();
    let timer_token = wait.clone();
    let timer = dsh_prelude::tokio::spawn(async move {
        dsh_prelude::tokio::select! {
            _ = dsh_prelude::tokio::time::sleep(Duration::from_millis(delay_ms)) => timer_token.cancel(),
            _ = timer_token.cancelled() => {}
        }
    });
    let stop_token = stop.clone();
    let bridged = wait.clone();
    let bridge = dsh_prelude::tokio::spawn(async move {
        stop_token.cancelled().await;
        bridged.cancel();
    });
    let outcome = terminal.changed(revision, &wait).await;
    timer.abort();
    bridge.abort();
    match outcome {
        Ok(_) => Ok(true),
        Err(_) if wait.is_cancelled() => Ok(false),
        Err(error) => Err(error),
    }
}

/// Map the controller's metadata onto the registry's session status.
pub fn status_of(info: &PanelTerminalInfo) -> Status {
    match info.state {
        PanelProcessState::Running => Status::Running,
        PanelProcessState::Exited => Status::Exited {
            exit_code: info.exit_code,
            signal: None,
        },
    }
}

fn screen_request(offset: usize, count: usize, max_bytes: usize) -> PanelScreenRequest {
    PanelScreenRequest {
        offset,
        count,
        max_bytes,
    }
}

/// Wait until the shell has printed, gone silent and owns the foreground, then render the screen.
pub async fn startup(
    terminal: &Arc<dyn PanelTerminal>,
    options: StartupOptions,
    cancellation: &CancellationToken,
) -> Result<String, PanelHostError> {
    let origin = Instant::now();
    let deadline = options.startup_timeout_ms;
    let mut revision = terminal.revision();
    // A screen printed before startup began counts as output; the revision alone also advances on attachment state.
    let printed = !terminal
        .read(screen_request(0, usize::MAX, options.max_read_bytes))?
        .text
        .is_empty();
    let mut last_change = printed.then_some(0);
    let mut last_probe: Option<u64> = None;
    loop {
        if cancellation.is_cancelled() {
            return Err(PanelHostError::other("the terminal startup was cancelled"));
        }
        if terminal.info().state != PanelProcessState::Running {
            return Err(PanelHostError::other(
                "The terminal shell exited during startup",
            ));
        }
        let time = now_ms(origin);
        if time >= deadline {
            return Err(PanelHostError::other(format!(
                "The terminal shell did not reach its prompt within {} ms",
                options.startup_timeout_ms
            )));
        }
        let probe_due = last_probe
            .is_none_or(|probe| time.saturating_sub(probe) >= options.probe_interval_ms);
        if last_change.is_some_and(|at| time.saturating_sub(at) >= options.startup_silence_ms)
            && probe_due
        {
            last_probe = Some(time);
            let foreground = inspect(terminal).await;
            if terminal.revision() != revision {
                revision = terminal.revision();
                last_change = Some(now_ms(origin));
                continue;
            }
            // An unobservable foreground leaves silence as the only evidence that startup files finished.
            if foreground
                .as_ref()
                .is_none_or(|foreground| waits_for_input(terminal.pid(), Some(foreground)))
            {
                break;
            }
            continue;
        }
        let wake = match last_change {
            None => deadline,
            Some(at) => deadline.min(
                at.saturating_add(options.startup_silence_ms).max(
                    // An unprobed terminal has no deadline of its own yet, matching `-Infinity`.
                    last_probe
                        .map(|probe| probe.saturating_add(options.probe_interval_ms))
                        .unwrap_or(0),
                ),
            ),
        };
        if changed_within(
            terminal,
            revision,
            wake.saturating_sub(now_ms(origin)),
            cancellation,
        )
        .await?
        {
            revision = terminal.revision();
            last_change = Some(now_ms(origin));
        }
    }
    terminal.drain().await;
    Ok(terminal
        .read(screen_request(0, usize::MAX, options.max_read_bytes))?
        .text)
}

/// Never allow hand-back to a session that ended or failed to start.
async fn close_or_release(terminal: &Arc<dyn PanelTerminal>) -> Result<(), PanelHostError> {
    if terminal.info().control != PanelControl::Agent {
        terminal.release();
        return Ok(());
    }
    match terminal.close().await {
        Ok(()) => Ok(()),
        // A typed input can also arrive after the control check.
        Err(error) if error.code == PanelErrorCode::UserControl => {
            terminal.release();
            Ok(())
        }
        Err(error) => Err(error),
    }
}

const NO_LINES: super::ports::PanelScreenLines = super::ports::PanelScreenLines {
    lines: Vec::new(),
    truncated: false,
};

/// A send's output, rendered from a screen mark that moves past the lines already read.
struct OutputReader {
    terminal: Arc<dyn PanelTerminal>,
    mark: Box<dyn PanelScreenMark>,
    max_bytes: usize,
}

impl OutputReader {
    fn new(terminal: Arc<dyn PanelTerminal>, max_bytes: usize) -> Self {
        let mark = terminal.mark();
        Self {
            terminal,
            mark,
            max_bytes,
        }
    }

    /// Take the complete lines written since the previous read; the last line may still change and is read next time.
    fn consume(&mut self) -> SendRead {
        let rendered = self.render();
        let complete = rendered
            .lines
            .split_last()
            .map(|(_, rest)| rest)
            .unwrap_or(&[]);
        if complete.is_empty() && !rendered.truncated {
            return SendRead::default();
        }
        self.mark.dispose();
        self.mark = self.terminal.mark();
        let joined = complete
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>();
        let (delta, truncated) = newest_bytes(&joined, self.max_bytes);
        SendRead {
            delta,
            truncated: truncated || rendered.truncated,
        }
    }

    /// Render everything not yet read.
    fn remainder(&mut self) -> SendRead {
        let rendered = self.render();
        let (text, truncated) = newest_bytes(&rendered.lines.join("\n"), self.max_bytes);
        SendRead {
            delta: text,
            truncated: truncated || rendered.truncated,
        }
    }

    fn dispose(&mut self) {
        self.mark.dispose();
    }

    /// An unreadable mark renders no lines, exactly as an unavailable screen does.
    fn render(&mut self) -> super::ports::PanelScreenLines {
        match self.mark.lines() {
            Ok(lines) => lines,
            Err(_) => NO_LINES,
        }
    }
}

#[derive(Default)]
struct SendFlags {
    finished: bool,
    cancel_requested: bool,
    write_issued: bool,
}

/// One send: writes the input, then waits for readiness, silence, the deadline or the end of the session.
pub struct PanelSend {
    terminal: Arc<dyn PanelTerminal>,
    flags: Arc<Mutex<SendFlags>>,
    reader: Arc<Mutex<Option<OutputReader>>>,
    /// Ends the wait because the Agent's session was closed or released.
    stop: CancellationToken,
    outcome: watch::Receiver<Option<Result<SendResult, TerminalError>>>,
}

struct SendTask {
    terminal: Arc<dyn PanelTerminal>,
    options: PanelSendOptions,
    flags: Arc<Mutex<SendFlags>>,
    reader: Arc<Mutex<Option<OutputReader>>>,
    stop: CancellationToken,
    sender: watch::Sender<Option<Result<SendResult, TerminalError>>>,
    /// Clears the session's active-send slot once this send publishes its outcome.
    settled: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl PanelSend {
    fn start(
        terminal: Arc<dyn PanelTerminal>,
        request: SendRequest,
        options: PanelSendOptions,
        settled: Box<dyn FnOnce() + Send>,
    ) -> Arc<Self> {
        let (sender, receiver) = watch::channel(None);
        let flags = Arc::new(Mutex::new(SendFlags::default()));
        let reader: Arc<Mutex<Option<OutputReader>>> = Arc::new(Mutex::new(None));
        let stop = CancellationToken::new();
        let send = Arc::new(Self {
            terminal: Arc::clone(&terminal),
            flags: Arc::clone(&flags),
            reader: Arc::clone(&reader),
            stop: stop.clone(),
            outcome: receiver,
        });
        let task = SendTask {
            terminal,
            options,
            flags,
            reader,
            stop,
            sender,
            settled: Mutex::new(Some(settled)),
        };
        dsh_prelude::tokio::spawn(async move { task.run(request).await });
        send
    }

    fn interrupt(&self) {
        let terminal = Arc::clone(&self.terminal);
        // The interrupt is queued behind the written input, so it reaches the command that input started.
        dsh_prelude::tokio::spawn(async move {
            // After takeover or exit nothing can be interrupted; the wait still settles by readiness or deadline.
            let _ = terminal.signal(PanelSignal::Interrupt).await;
        });
    }

    fn is_finished(&self) -> bool {
        self.flags
            .lock()
            .expect("panel send flags poisoned")
            .finished
    }

    /// End the wait because the Agent's session was closed or released.
    fn release(&self) {
        self.stop.cancel();
    }
}

impl SendTask {
    async fn run(&self, request: SendRequest) {
        let outcome = self.run_send(&request).await;
        self.flags
            .lock()
            .expect("panel send flags poisoned")
            .finished = true;
        if let Some(mut reader) = self
            .reader
            .lock()
            .expect("panel send reader poisoned")
            .take()
        {
            reader.dispose();
        }
        self.sender.send_replace(Some(outcome));
        // Only the settling send clears the slot, so a send started meanwhile keeps it.
        if let Some(settled) = self.settled.lock().expect("panel send settled poisoned").take() {
            settled();
        }
    }

    fn cancel_requested(&self) -> bool {
        self.flags
            .lock()
            .expect("panel send flags poisoned")
            .cancel_requested
    }

    async fn run_send(&self, request: &SendRequest) -> Result<SendResult, TerminalError> {
        let terminal = Arc::clone(&self.terminal);
        terminal.drain().await;
        let reader = OutputReader::new(Arc::clone(&terminal), self.options.max_read_bytes);
        *self.reader.lock().expect("panel send reader poisoned") = Some(reader);
        let mut input = request.text.clone();
        if request.submit {
            input.push('\r');
        }
        if !input.is_empty() && !self.cancel_requested() {
            self.flags
                .lock()
                .expect("panel send flags poisoned")
                .write_issued = true;
            if let Err(error) = terminal.write(&input).await {
                return Err(TerminalError::plain(error.model_message()));
            }
        }
        let origin = Instant::now();
        let mut revision = terminal.revision();
        // The send begins at the origin, so silence and the deadline are measured from 0.
        let mut last_change = 0u64;
        let mut last_probe: Option<u64> = None;
        loop {
            if self.stop.is_cancelled() || terminal.info().state != PanelProcessState::Running {
                return self.settle(WaitReason::SessionExit).await;
            }
            let time = now_ms(origin);
            if time >= self.options.timeout_ms {
                return self.settle(WaitReason::Timeout).await;
            }
            if time.saturating_sub(last_change) >= self.options.idle_silence_ms {
                return self.settle(WaitReason::InferredIdle).await;
            }
            if time.saturating_sub(last_change) >= self.options.prompt_silence_ms
                && last_probe.is_none_or(|probe| {
                    time.saturating_sub(probe) >= self.options.probe_interval_ms
                })
            {
                last_probe = Some(time);
                let foreground = inspect(&terminal).await;
                if terminal.revision() != revision {
                    revision = terminal.revision();
                    last_change = now_ms(origin);
                } else if waits_for_input(terminal.pid(), foreground.as_ref()) {
                    return self.settle(WaitReason::StdinRead).await;
                }
                continue;
            }
            let probe_at = last_probe
                .map(|probe| probe.saturating_add(self.options.probe_interval_ms))
                .unwrap_or(0);
            let wake = self
                .options
                .timeout_ms
                .min(last_change.saturating_add(self.options.idle_silence_ms))
                .min(
                    last_change
                        .saturating_add(self.options.prompt_silence_ms)
                        .max(probe_at),
                );
            match changed_within(
                &terminal,
                revision,
                wake.saturating_sub(now_ms(origin)),
                &self.stop,
            )
            .await
            {
                Ok(true) => {
                    revision = terminal.revision();
                    last_change = now_ms(origin);
                }
                Ok(false) => {}
                Err(error) => return Err(TerminalError::plain(error.model_message())),
            }
        }
    }

    async fn settle(&self, wait_reason: WaitReason) -> Result<SendResult, TerminalError> {
        self.terminal.drain().await;
        let remainder = self
            .reader
            .lock()
            .expect("panel send reader poisoned")
            .as_mut()
            .map(OutputReader::remainder)
            .unwrap_or_default();
        Ok(SendResult {
            viewport: remainder.delta,
            wait_reason,
            session_status: status_of(&self.terminal.info()),
            truncated: remainder.truncated,
        })
    }
}

#[async_trait]
impl SendOperation for PanelSend {
    async fn done(&self) -> Result<SendResult, TerminalError> {
        let mut receiver = self.outcome.clone();
        loop {
            if let Some(outcome) = receiver.borrow().clone() {
                return outcome;
            }
            if receiver.changed().await.is_err() {
                return Err(TerminalError::plain("PTY send outcome was dropped"));
            }
        }
    }

    fn read_output(&self) -> SendRead {
        if self.is_finished() {
            return SendRead::default();
        }
        self.reader
            .lock()
            .expect("panel send reader poisoned")
            .as_mut()
            .map(OutputReader::consume)
            .unwrap_or_default()
    }

    fn cancel(&self) -> bool {
        let mut flags = self.flags.lock().expect("panel send flags poisoned");
        if flags.finished {
            return false;
        }
        let first = !flags.cancel_requested;
        flags.cancel_requested = true;
        let write_issued = flags.write_issued;
        drop(flags);
        if first && write_issued {
            self.interrupt();
        }
        true
    }
}

/// Registry session over one Agent terminal; closing before takeover ends the terminal,
/// afterwards it only releases it. The shell keeps its launch policy, so a send is
/// refused once the Session resolves a different one.
pub struct PanelTerminalSession {
    terminal: Arc<dyn PanelTerminal>,
    motd: String,
    options: PanelSendOptions,
    policy: PanelTerminalPolicy,
    active: Arc<Mutex<Option<Weak<PanelSend>>>>,
    closing: Mutex<bool>,
}

impl PanelTerminalSession {
    pub fn new(
        terminal: Arc<dyn PanelTerminal>,
        motd: String,
        options: PanelSendOptions,
        policy: PanelTerminalPolicy,
    ) -> Self {
        Self {
            terminal,
            motd,
            options,
            policy,
            active: Arc::new(Mutex::new(None)),
            closing: Mutex::new(false),
        }
    }

    fn closing(&self) -> bool {
        *self.closing.lock().expect("panel session closing poisoned")
    }

    /// Fallible read, used by callers that can report the registry's absent error channel.
    pub fn read_checked(&self, request: ReadRequest) -> Result<ReadResult, String> {
        let offset = request.offset.unwrap_or(0);
        let count = request.count.unwrap_or(DEFAULT_READ_LINES as usize);
        if count == 0 {
            return Err("PTY read count must be a positive safe integer".into());
        }
        let page = self
            .terminal
            .read(screen_request(offset, count, self.options.max_read_bytes))
            .map_err(|error| error.model_message())?;
        Ok(read_result_of(&page))
    }
}

fn read_result_of(page: &TerminalScreenPage) -> ReadResult {
    ReadResult {
        text: page.text.clone(),
        total_lines: page.total_lines as usize,
        line_begin: page.line_begin as usize,
        line_end: page.line_end as usize,
        truncated: page.truncated,
    }
}

#[async_trait]
impl BackendSession for PanelTerminalSession {
    fn motd(&self) -> &str {
        &self.motd
    }

    fn pid(&self) -> Option<u32> {
        Some(self.terminal.pid())
    }

    fn start_send(&self, request: SendRequest) -> Result<Arc<dyn SendOperation>, TerminalError> {
        if self.closing() {
            return Err(TerminalError::plain("PTY session is closing"));
        }
        if self
            .active
            .lock()
            .expect("panel session active send poisoned")
            .is_some()
        {
            return Err(TerminalError::new(
                error_codes::SEND_ACTIVE,
                "PTY session already has an active send",
            ));
        }
        let info = self.terminal.info();
        if info.state != PanelProcessState::Running {
            return Err(TerminalError::plain("PTY session has exited"));
        }
        if info.control != PanelControl::Agent {
            return Err(TerminalError::plain(TAKEN_OVER));
        }
        if !same_policy(&self.policy.launched, &(self.policy.current)()) {
            return Err(TerminalError::plain(POLICY_CHANGED));
        }
        if request.cancellation.is_cancelled() {
            return Err(TerminalError::plain("PTY send aborted before write"));
        }
        let slot = Arc::clone(&self.active);
        let send = PanelSend::start(
            Arc::clone(&self.terminal),
            request,
            self.options,
            Box::new(move || {
                let mut active = slot.lock().expect("panel session active send poisoned");
                *active = None;
            }),
        );
        let weak = Arc::downgrade(&send);
        *self
            .active
            .lock()
            .expect("panel session active send poisoned") = Some(weak);
        Ok(send)
    }

    fn read(&self, request: ReadRequest) -> ReadResult {
        // The registry's read carries no error channel; callers validate offset and count.
        self.read_checked(request).unwrap_or_default()
    }

    async fn signal(&self, signal: Signal) -> Result<u32, TerminalError> {
        if self.closing() {
            return Err(TerminalError::plain("PTY session is closing"));
        }
        let panel_signal = match signal {
            Signal::Int => PanelSignal::Interrupt,
            Signal::Term => PanelSignal::Terminate,
            Signal::Kill => PanelSignal::Kill,
            Signal::Tstp => PanelSignal::Suspend,
            Signal::Hup => PanelSignal::Hangup,
        };
        self.terminal
            .signal(panel_signal)
            .await
            .map_err(|error| TerminalError::plain(error.model_message()))
    }

    fn status(&self) -> Status {
        status_of(&self.terminal.info())
    }

    async fn close(&self, _reason: &str) -> Result<(), TerminalError> {
        *self.closing.lock().expect("panel session closing poisoned") = true;
        let release = || {
            if let Some(active) = self
                .active
                .lock()
                .expect("panel session active send poisoned")
                .take()
                .and_then(|active| active.upgrade())
            {
                active.release();
            }
        };
        let result = close_or_release(&self.terminal).await;
        // A failed close still ends the wait of the send in flight; the registry reports the failure.
        release();
        result.map_err(|error| TerminalError::plain(error.message))
    }
}

/// The identifying parts of one registry spawn the backend acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelSpawn {
    /// Registry identity, used as the display title when the caller names none.
    pub session: String,
    /// Live owner; the Host resolves it to the Session its controller addresses.
    pub owner: String,
    pub name: Option<String>,
    pub cwd: Option<std::path::PathBuf>,
}

impl PanelSpawn {
    fn of(spec: &SpawnSpec) -> Self {
        Self {
            session: spec.session_id.to_string(),
            owner: spec.owner.0.clone(),
            name: spec.name.clone(),
            cwd: spec.cwd.clone(),
        }
    }
}

/// Opens each registry session as a sidebar terminal under the Session's sandbox policy.
pub struct PanelTerminalBackend {
    host: Arc<dyn PanelTerminalHost>,
    config: TerminalPanelConfig,
}

impl PanelTerminalBackend {
    pub fn new(host: Arc<dyn PanelTerminalHost>, config: TerminalPanelConfig) -> Arc<Self> {
        Arc::new(Self { host, config })
    }

    pub fn config(&self) -> &TerminalPanelConfig {
        &self.config
    }

    /// Spawn one session from the registry's identifying parts.
    pub async fn spawn_panel(
        &self,
        spawn: &PanelSpawn,
        aborted: bool,
        cancellation: &CancellationToken,
    ) -> Result<Arc<PanelTerminalSession>, TerminalError> {
        if aborted || cancellation.is_cancelled() {
            return Err(TerminalError::aborted());
        }
        if self.host.origin_of(&spawn.owner) == Some(PanelOrigin::Subagent) {
            return Err(TerminalError::plain(SUBAGENT_REFUSAL));
        }
        let policy = self.host.policy_of(&spawn.owner);
        let open = PanelOpenRequest {
            title: spawn.name.clone().unwrap_or_else(|| spawn.session.clone()),
            cwd: spawn.cwd.clone(),
            cols: self.config.cols,
            rows: self.config.rows,
            policy: policy.clone(),
            preferred_shells: self.config.preferred_shells.clone(),
            environment: self.config.environment.clone(),
        };
        let terminal = match self.host.open(&spawn.owner, open, cancellation).await {
            Ok(terminal) => terminal,
            Err(error) => return Err(TerminalError::plain(error.model_message())),
        };
        let rendered = match startup(&terminal, StartupOptions::from(&self.config), cancellation).await
        {
            Ok(rendered) => rendered,
            Err(error) => {
                if let Err(cleanup) = close_or_release(&terminal).await {
                    return Err(TerminalBackendCleanupError::new(
                        TerminalError::plain(error.message),
                        TerminalError::plain(cleanup.message),
                    )
                    .into());
                }
                return Err(TerminalError::plain(error.message));
            }
        };
        let host = Arc::clone(&self.host);
        let session_owner = spawn.owner.clone();
        Ok(Arc::new(PanelTerminalSession::new(
            terminal,
            rendered,
            PanelSendOptions::from(&self.config),
            PanelTerminalPolicy {
                launched: policy,
                current: Box::new(move || host.policy_of(&session_owner)),
            },
        )))
    }
}

#[async_trait]
impl Backend for PanelTerminalBackend {
    fn kind(&self) -> &str {
        &self.config.backend_type
    }

    async fn spawn(
        &self,
        spec: SpawnSpec,
        cancellation: &CancellationToken,
    ) -> Result<Arc<dyn BackendSession>, TerminalError> {
        let spawn = PanelSpawn::of(&spec);
        self.spawn_panel(&spawn, spec.signal.is_cancelled(), cancellation)
            .await
            .map(|session| session as Arc<dyn BackendSession>)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u083a::ports::{
        PanelActivity, PanelScreenLines, PanelTerminalInfo,
    };
    use std::sync::atomic::{AtomicBool, Ordering};

    struct FakeMark {
        lines: Vec<String>,
        disposed: Arc<AtomicBool>,
    }

    impl PanelScreenMark for FakeMark {
        fn lines(&self) -> Result<PanelScreenLines, PanelHostError> {
            Ok(PanelScreenLines {
                lines: self.lines.clone(),
                truncated: false,
            })
        }
        fn dispose(&self) {
            self.disposed.store(true, Ordering::SeqCst);
        }
    }

    struct FakeTerminal {
        pid: u32,
        info: Mutex<PanelTerminalInfo>,
        revision: watch::Sender<u64>,
        screen: Mutex<Vec<String>>,
        writes: Mutex<Vec<String>>,
        foreground: Mutex<Option<TerminalForeground>>,
        signals: Mutex<Vec<PanelSignal>>,
        closed: AtomicBool,
        released: AtomicBool,
        marks: Mutex<Vec<Arc<AtomicBool>>>,
    }

    impl FakeTerminal {
        fn new(pid: u32, control: PanelControl) -> Arc<Self> {
            let (revision, _) = watch::channel(1u64);
            Arc::new(Self {
                pid,
                info: Mutex::new(PanelTerminalInfo {
                    id: "t1".into(),
                    title: "dev server".into(),
                    cwd: "/repo".into(),
                    state: PanelProcessState::Running,
                    exit_code: None,
                    control,
                }),
                revision,
                screen: Mutex::new(Vec::new()),
                writes: Mutex::new(Vec::new()),
                foreground: Mutex::new(None),
                signals: Mutex::new(Vec::new()),
                closed: AtomicBool::new(false),
                released: AtomicBool::new(false),
                marks: Mutex::new(Vec::new()),
            })
        }

        fn push(&self, line: &str) {
            self.screen
                .lock()
                .expect("fake screen poisoned")
                .push(line.to_owned());
            self.bump();
        }

        fn bump(&self) {
            let next = *self.revision.borrow() + 1;
            self.revision.send_replace(next);
        }
    }

    #[async_trait]
    impl PanelTerminal for FakeTerminal {
        fn pid(&self) -> u32 {
            self.pid
        }
        fn info(&self) -> PanelTerminalInfo {
            self.info.lock().expect("fake info poisoned").clone()
        }
        fn revision(&self) -> u64 {
            *self.revision.borrow()
        }
        async fn changed(
            &self,
            after: u64,
            cancellation: &CancellationToken,
        ) -> Result<u64, PanelHostError> {
            let mut receiver = self.revision.subscribe();
            loop {
                if *receiver.borrow() > after {
                    return Ok(*receiver.borrow());
                }
                dsh_prelude::tokio::select! {
                    _ = receiver.changed() => {}
                    _ = cancellation.cancelled() => {
                        return Err(PanelHostError::other("cancelled"));
                    }
                }
            }
        }
        async fn drain(&self) {}
        async fn write(&self, data: &str) -> Result<(), PanelHostError> {
            self.writes
                .lock()
                .expect("fake writes poisoned")
                .push(data.to_owned());
            self.bump();
            Ok(())
        }
        fn read(&self, request: PanelScreenRequest) -> Result<TerminalScreenPage, PanelHostError> {
            let screen = self.screen.lock().expect("fake screen poisoned").clone();
            let count = request.count.min(screen.len());
            let page = screen[screen.len() - count..].join("\n");
            Ok(TerminalScreenPage {
                text: page,
                total_lines: screen.len() as u32,
                line_begin: 0,
                line_end: screen.len() as u32,
                truncated: false,
            })
        }
        fn mark(&self) -> Box<dyn PanelScreenMark> {
            let disposed = Arc::new(AtomicBool::new(false));
            self.marks
                .lock()
                .expect("fake marks poisoned")
                .push(Arc::clone(&disposed));
            Box::new(FakeMark {
                lines: self.screen.lock().expect("fake screen poisoned").clone(),
                disposed,
            })
        }
        async fn inspect_foreground(&self) -> Result<Option<TerminalForeground>, String> {
            Ok(self
                .foreground
                .lock()
                .expect("fake foreground poisoned")
                .clone())
        }
        async fn signal(&self, signal: PanelSignal) -> Result<u32, PanelHostError> {
            self.signals
                .lock()
                .expect("fake signals poisoned")
                .push(signal);
            Ok(self.pid)
        }
        fn release(&self) {
            self.released.store(true, Ordering::SeqCst);
        }
        async fn close(&self) -> Result<(), PanelHostError> {
            self.closed.store(true, Ordering::SeqCst);
            self.bump();
            Ok(())
        }
    }

    struct FakeHost {
        terminal: Arc<FakeTerminal>,
        origin: Option<PanelOrigin>,
        policy: Mutex<SandboxPolicySummary>,
    }

    impl FakeHost {
        fn open_host(terminal: Arc<FakeTerminal>, origin: Option<PanelOrigin>) -> Self {
            Self {
                terminal,
                origin,
                policy: Mutex::new(policy("workspace-write")),
            }
        }

        fn set_policy(&self, next: SandboxPolicySummary) {
            *self.policy.lock().expect("fake policy poisoned") = next;
        }
    }

    #[async_trait]
    impl PanelTerminalHost for FakeHost {
        fn origin_of(&self, _session: &str) -> Option<PanelOrigin> {
            self.origin
        }
        fn policy_of(&self, _session: &str) -> SandboxPolicySummary {
            self.policy.lock().expect("fake policy poisoned").clone()
        }
        async fn open(
            &self,
            _session: &str,
            _request: PanelOpenRequest,
            _cancellation: &CancellationToken,
        ) -> Result<Arc<dyn PanelTerminal>, PanelHostError> {
            Ok(self.terminal.clone())
        }
        fn list(&self, _session: &str) -> Vec<PanelTerminalInfo> {
            Vec::new()
        }
        fn read_screen(
            &self,
            _session: &str,
            _id: &str,
            _request: PanelScreenRequest,
        ) -> Result<TerminalScreenPage, PanelHostError> {
            Err(PanelHostError::other("unused"))
        }
        async fn inspect_activity(&self, _session: &str, _id: &str) -> PanelActivity {
            PanelActivity::Unknown
        }
    }

    fn policy(mode: &str) -> SandboxPolicySummary {
        SandboxPolicySummary {
            mode: mode.into(),
            workspace_root: "/repo".into(),
            additional_writable_roots: Vec::new(),
        }
    }

    fn config() -> TerminalPanelConfig {
        TerminalPanelConfig {
            startup_silence_ms: 1,
            startup_timeout_ms: 200,
            prompt_silence_ms: 1,
            probe_interval_ms: 1,
            idle_silence_ms: 5,
            timeout_ms: 200,
            ..TerminalPanelConfig::default()
        }
    }

    fn spawn() -> PanelSpawn {
        PanelSpawn {
            session: "pty-1".into(),
            owner: "session-1".into(),
            name: None,
            cwd: Some("/repo".into()),
        }
    }

    #[tokio::test]
    async fn startup_waits_for_silence_then_renders_the_screen() {
        let terminal = FakeTerminal::new(41, PanelControl::Agent);
        terminal.push("$ ");
        let rendered = startup(
            &(terminal.clone() as Arc<dyn PanelTerminal>),
            StartupOptions::from(&config()),
            &CancellationToken::new(),
        )
        .await
        .expect("startup settles");
        assert_eq!(rendered, "$ ");
    }

    #[tokio::test]
    async fn startup_reports_an_exited_shell() {
        let terminal = FakeTerminal::new(42, PanelControl::Agent);
        terminal
            .info
            .lock()
            .expect("fake info poisoned")
            .state = PanelProcessState::Exited;
        let failure = startup(
            &(terminal.clone() as Arc<dyn PanelTerminal>),
            StartupOptions::from(&config()),
            &CancellationToken::new(),
        )
        .await
        .expect_err("exited shell");
        assert_eq!(failure.message, "The terminal shell exited during startup");
    }

    #[tokio::test]
    async fn startup_reports_the_configured_deadline() {
        let terminal = FakeTerminal::new(43, PanelControl::Agent);
        // A foreground that never waits for input keeps startup polling until the deadline.
        *terminal.foreground.lock().expect("fake foreground poisoned") = Some(TerminalForeground {
            process_group_id: 99,
            input_waiting: false,
        });
        terminal.push("loading");
        let options = StartupOptions {
            startup_timeout_ms: 5,
            ..StartupOptions::from(&config())
        };
        let failure = startup(
            &(terminal.clone() as Arc<dyn PanelTerminal>),
            options,
            &CancellationToken::new(),
        )
        .await
        .expect_err("deadline");
        assert_eq!(
            failure.message,
            "The terminal shell did not reach its prompt within 5 ms"
        );
    }

    #[tokio::test]
    async fn backend_spawn_refuses_subagents() {
        let terminal = FakeTerminal::new(7, PanelControl::Agent);
        let backend = PanelTerminalBackend::new(
            Arc::new(FakeHost::open_host(
                Arc::clone(&terminal),
                Some(PanelOrigin::Subagent),
            )),
            config(),
        );
        let failure = match backend
            .spawn_panel(&spawn(), false, &CancellationToken::new())
            .await
        {
            Ok(_) => panic!("subagents cannot open terminals"),
            Err(failure) => failure,
        };
        assert_eq!(failure.message, SUBAGENT_REFUSAL);
    }

    #[tokio::test]
    async fn backend_spawn_renders_the_startup_screen() {
        let terminal = FakeTerminal::new(7, PanelControl::Agent);
        terminal.push("ready");
        let backend = PanelTerminalBackend::new(
            Arc::new(FakeHost::open_host(Arc::clone(&terminal), Some(PanelOrigin::Main))),
            config(),
        );
        let session = backend
            .spawn_panel(&spawn(), false, &CancellationToken::new())
            .await
            .expect("session opens");
        assert_eq!(session.motd(), "ready");
        assert_eq!(session.pid(), Some(7));
        assert_eq!(session.status(), Status::Running);
        assert_eq!(backend.kind(), "shell");
    }

    #[tokio::test]
    async fn a_taken_over_terminal_refuses_a_send() {
        let terminal = FakeTerminal::new(7, PanelControl::User);
        terminal.push("$ ");
        let backend = PanelTerminalBackend::new(
            Arc::new(FakeHost::open_host(terminal.clone(), None)),
            config(),
        );
        let session = backend
            .spawn_panel(&spawn(), false, &CancellationToken::new())
            .await
            .expect("session opens");
        let failure = match session.start_send(SendRequest {
            text: "ls".into(),
            submit: true,
            cancellation: CancellationToken::new(),
        }) {
            Ok(_) => panic!("the person owns the terminal"),
            Err(failure) => failure,
        };
        assert_eq!(failure.message, TAKEN_OVER);
        session.close("done").await.expect("release settles");
        assert!(terminal.released.load(Ordering::SeqCst));
        assert!(!terminal.closed.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn a_policy_change_refuses_input_after_the_launch() {
        let terminal = FakeTerminal::new(7, PanelControl::Agent);
        terminal.push("$ ");
        let host = Arc::new(FakeHost::open_host(Arc::clone(&terminal), None));
        let backend = PanelTerminalBackend::new(Arc::clone(&host) as Arc<dyn PanelTerminalHost>, config());
        let session = backend
            .spawn_panel(&spawn(), false, &CancellationToken::new())
            .await
            .expect("session opens");
        let send = |text: &str| SendRequest {
            text: text.into(),
            submit: true,
            cancellation: CancellationToken::new(),
        };
        let first = session.start_send(send("ls")).expect("first send starts");
        let active = match session.start_send(send("pwd")) {
            Ok(_) => panic!("one send at a time"),
            Err(failure) => failure,
        };
        assert_eq!(active.code, error_codes::SEND_ACTIVE);
        let _ = first.done().await;
        host.set_policy(policy("read-only"));
        let failure = match session.start_send(send("rm -rf target")) {
            Ok(_) => panic!("the launch policy is stale"),
            Err(failure) => failure,
        };
        assert_eq!(failure.message, POLICY_CHANGED);
    }

    #[tokio::test]
    async fn a_send_writes_input_and_settles_after_idle_silence() {
        let terminal = FakeTerminal::new(7, PanelControl::Agent);
        terminal.push("$ ");
        let backend = PanelTerminalBackend::new(
            Arc::new(FakeHost::open_host(Arc::clone(&terminal), None)),
            config(),
        );
        let session = backend
            .spawn_panel(&spawn(), false, &CancellationToken::new())
            .await
            .expect("session opens");
        let send = session
            .start_send(SendRequest {
                text: "make".into(),
                submit: true,
                cancellation: CancellationToken::new(),
            })
            .expect("send starts");
        let result = send.done().await.expect("send settles");
        assert_eq!(
            terminal
                .writes
                .lock()
                .expect("fake writes poisoned")
                .as_slice(),
            ["make\r"]
        );
        assert_eq!(result.wait_reason, WaitReason::InferredIdle);
        assert_eq!(result.session_status, Status::Running);
        // A settled send refuses cancellation exactly as the oracle's `finished` guard does.
        assert!(!send.cancel());
    }

    #[tokio::test]
    async fn closing_before_takeover_ends_the_terminal_and_releases_the_send() {
        let terminal = FakeTerminal::new(7, PanelControl::Agent);
        terminal.push("$ ");
        let backend = PanelTerminalBackend::new(
            Arc::new(FakeHost::open_host(Arc::clone(&terminal), None)),
            config(),
        );
        let session = backend
            .spawn_panel(&spawn(), false, &CancellationToken::new())
            .await
            .expect("session opens");
        let send = session
            .start_send(SendRequest {
                text: "watch".into(),
                submit: false,
                cancellation: CancellationToken::new(),
            })
            .expect("send starts");
        session.close("done").await.expect("close settles");
        assert!(terminal.closed.load(Ordering::SeqCst));
        assert_eq!(
            send.done().await.expect("released").wait_reason,
            WaitReason::SessionExit
        );
        assert!(
            session
                .signal(Signal::Int)
                .await
                .expect_err("a closing session refuses signals")
                .message
                .contains("PTY session is closing")
        );
    }

    #[tokio::test]
    async fn read_pages_the_screen_and_rejects_a_zero_count() {
        let terminal = FakeTerminal::new(7, PanelControl::Agent);
        terminal.push("one");
        terminal.push("two");
        let backend = PanelTerminalBackend::new(
            Arc::new(FakeHost::open_host(terminal, None)),
            config(),
        );
        let session = backend
            .spawn_panel(&spawn(), false, &CancellationToken::new())
            .await
            .expect("session opens");
        let page = session
            .read_checked(ReadRequest {
                offset: Some(0),
                count: Some(1),
            })
            .expect("read");
        assert_eq!(page.text, "two");
        assert_eq!(page.total_lines, 2);
        assert_eq!(
            session
                .read_checked(ReadRequest {
                    offset: Some(0),
                    count: Some(0),
                })
                .expect_err("zero count"),
            "PTY read count must be a positive safe integer"
        );
    }
}
