//! Children that run in another program instead of a DSH session. They have no
//! session of their own: the parent's catalog names them and their closing
//! output arrives as a settlement notice (subagent/src/manager.ts, `external`).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use dsh_core::ids::SessionId;
use dsh_core_agent::Agent;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;
use dsh_prelude::tokio::sync::watch;
use dsh_subagent_subagent::units::u021a::SubagentResult;
use tokio_util::sync::CancellationToken;

/// One task for the other program.
pub struct OutsideTask {
    pub parent: Arc<Agent>,
    pub prompt: Vec<String>,
    pub cwd: String,
    /// The request's `agentOptions`, empty without one.
    pub options: Value,
    /// Cancels the start and, once started, the run.
    pub cancel: CancellationToken,
}

#[async_trait]
pub trait OutsideRun: Send + Sync {
    /// Wait for the closing output, then end the program. Called once.
    async fn finish(self: Box<Self>) -> SubagentResult;
}

/// The program that can run independent subtasks in place of `spawn`.
#[async_trait]
pub trait OutsideSubagents: Send + Sync {
    fn provider(&self) -> &str;
    /// Whether independent subtasks go to this program now.
    fn chosen(&self) -> bool;
    async fn start(&self, task: OutsideTask) -> Result<Box<dyn OutsideRun>, String>;
}

pub(super) struct OutsideChild {
    pub(super) id: SessionId,
    pub(super) parent: Arc<Agent>,
    pub(super) root_id: SessionId,
    pub(super) name: String,
    pub(super) path: Option<String>,
    pub(super) cancel: CancellationToken,
    /// Set when its tree is being torn down: there is nobody to tell.
    pub(super) dropped: AtomicBool,
    pub(super) done: watch::Sender<Option<SubagentResult>>,
}
