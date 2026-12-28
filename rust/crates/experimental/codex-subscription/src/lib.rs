//! Native ChatGPT subscription provider. Credentials never cross the client RPC boundary.
#![recursion_limit = "256"]
pub mod accounts;
pub mod catalog;
mod compaction;
pub mod connectors;
mod diagnostics;
mod events;
pub mod failover;
mod failure;
pub mod images;
pub mod locale;
pub mod original;
mod predictions;
pub mod preferences;
mod provider;
mod quota;
mod reasoning;
mod remote;
pub mod request;
mod subtasks;
pub use dsh_subagent_subagent_codex::units::u041b::{
    ContentBlock as SubtaskText, SubagentResult as SubtaskOutput, SubagentStopReason as SubtaskStop,
};
pub use subtasks::{RunningSubtask, SUBTASK_PROVIDER, Subtask, SubtaskHost};
pub mod tools;
mod sockets;
mod transport;
mod voice;
pub use provider::{METHODS, PROVIDER, Subscription, USER_AGENT, WebFailure};
pub mod web_settings;
