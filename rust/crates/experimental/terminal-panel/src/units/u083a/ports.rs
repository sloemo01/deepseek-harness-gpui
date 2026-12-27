//! Host ports behind the sidebar terminal backend.
//!
//! The oracle reaches the Session's terminal controller and sandbox policy
//! through `ctx.terminalController` and `ctx.sandboxPolicy`. The native Host
//! supplies both through one adapter implementing [`PanelTerminalHost`]; the
//! backend, session, and send state machines below depend on nothing else, so
//! they run against a fixture in tests.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use dsh_prelude::async_trait;
use dsh_terminal_terminal::units::u114b::CancellationToken;

use super::{SandboxPolicySummary, TerminalForeground, TerminalScreenPage};

/// Whether a terminal belongs to the main conversation or to a subagent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelOrigin {
    Main,
    Subagent,
}

/// Top-level process state of one terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelProcessState {
    Running,
    Exited,
}

/// Who may type into the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelControl {
    Agent,
    User,
}

/// Metadata the controller publishes for one terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelTerminalInfo {
    pub id: String,
    pub title: String,
    pub cwd: String,
    pub state: PanelProcessState,
    pub exit_code: Option<i32>,
    pub control: PanelControl,
}

/// One rendered screen page request, in the controller's terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelScreenRequest {
    /// Offset from the newest retained line.
    pub offset: usize,
    /// Requested line count.
    pub count: usize,
    /// Bound on the returned text.
    pub max_bytes: usize,
}

/// Shell lifecycle the controller can observe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelActivity {
    Busy,
    Idle,
    Unknown,
}

/// Signals the panel forwards to the foreground process group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelSignal {
    Interrupt,
    Terminate,
    Kill,
    Suspend,
    Hangup,
}

/// Coded failure from the controller, matching `AgentTerminalError.code`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelErrorCode {
    /// The person typed into the terminal, so the Agent lost control.
    UserControl,
    /// The terminal is not observable, for example while closing.
    Unavailable,
    /// Anything else; reported unchanged.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelHostError {
    pub code: PanelErrorCode,
    pub message: String,
}

impl PanelHostError {
    pub fn new(code: PanelErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn other(message: impl Into<String>) -> Self {
        Self::new(PanelErrorCode::Other, message)
    }

    /// The failure a model sees for a taken-over or unavailable terminal.
    pub fn model_message(&self) -> String {
        match self.code {
            PanelErrorCode::UserControl => super::TAKEN_OVER.to_owned(),
            _ => self.message.clone(),
        }
    }
}

/// Request to open one Agent terminal under a caller-resolved sandbox policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelOpenRequest {
    pub title: String,
    pub cwd: Option<PathBuf>,
    pub cols: u32,
    pub rows: u32,
    pub policy: SandboxPolicySummary,
    pub preferred_shells: Vec<String>,
    pub environment: BTreeMap<String, String>,
}

/// Lines rendered past a screen mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelScreenLines {
    pub lines: Vec<String>,
    pub truncated: bool,
}

/// Cursor over the lines a send has already read.
pub trait PanelScreenMark: Send {
    /// Render everything not yet consumed; the last line may still change.
    fn lines(&self) -> Result<PanelScreenLines, PanelHostError>;
    fn dispose(&self);
}

/// One committed Agent terminal.
#[async_trait]
pub trait PanelTerminal: Send + Sync {
    fn pid(&self) -> u32;
    fn info(&self) -> PanelTerminalInfo;
    fn revision(&self) -> u64;
    /// Wait for a revision after `after`, the cancellation, or the terminal's end.
    async fn changed(&self, after: u64, cancellation: &CancellationToken) -> Result<u64, PanelHostError>;
    /// Wait until output received before the call, and input queued before it, are applied.
    async fn drain(&self);
    async fn write(&self, data: &str) -> Result<(), PanelHostError>;
    fn read(&self, request: PanelScreenRequest) -> Result<TerminalScreenPage, PanelHostError>;
    fn mark(&self) -> Box<dyn PanelScreenMark>;
    async fn inspect_foreground(&self) -> Result<Option<TerminalForeground>, String>;
    async fn signal(&self, signal: PanelSignal) -> Result<u32, PanelHostError>;
    /// Keep the terminal running, but prevent a return to the ended session.
    fn release(&self);
    async fn close(&self) -> Result<(), PanelHostError>;
}

/// Terminal controller plus sandbox policy, as the panel consumes them.
#[async_trait]
pub trait PanelTerminalHost: Send + Sync {
    /// Session origin, read from the Session header.
    fn origin_of(&self, session: &str) -> Option<PanelOrigin>;
    /// Resolve the Session's sandbox policy, as the bash tool does.
    fn policy_of(&self, session: &str) -> SandboxPolicySummary;
    async fn open(
        &self,
        session: &str,
        request: PanelOpenRequest,
        cancellation: &CancellationToken,
    ) -> Result<Arc<dyn PanelTerminal>, PanelHostError>;
    /// List the Session's retained terminals without resolving an Agent.
    fn list(&self, session: &str) -> Vec<PanelTerminalInfo>;
    fn read_screen(
        &self,
        session: &str,
        id: &str,
        request: PanelScreenRequest,
    ) -> Result<TerminalScreenPage, PanelHostError>;
    async fn inspect_activity(&self, session: &str, id: &str) -> PanelActivity;
}

/// The service key a Host adapter publishes [`PanelTerminalHost`] under.
pub const PANEL_TERMINAL_HOST_SERVICE: &str = "terminalPanelHost";
