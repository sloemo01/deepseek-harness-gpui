//! Host-side terminal controller behavior migrated from `packages/api/terminal-controller/src`.
//!
//! The modules in this unit preserve the package boundary without depending on Cordis or Typert integration:
//! wire types and errors, screen projection/emulation, follower queues, shell discovery, retention, terminal
//! process ownership, agent access, and the Session-owned controller core.

// Browser clients use only the wire types; the Host modules need OS timers.
#[cfg(not(target_arch = "wasm32"))]
pub mod agent;
#[cfg(not(target_arch = "wasm32"))]
pub mod controller;
#[cfg(not(target_arch = "wasm32"))]
pub mod retention;
#[cfg(not(target_arch = "wasm32"))]
pub mod screen;
#[cfg(not(target_arch = "wasm32"))]
pub mod shells;
#[cfg(not(target_arch = "wasm32"))]
pub mod signal;
#[cfg(not(target_arch = "wasm32"))]
pub mod stream;
#[cfg(not(target_arch = "wasm32"))]
pub mod terminal;
pub mod types;

#[cfg(not(target_arch = "wasm32"))]
pub use agent::{
    AgentTerminal, AgentTerminalError, AgentTerminalErrorCode, AgentTerminalHandle,
    AgentTerminalRequest,
};
#[cfg(not(target_arch = "wasm32"))]
pub use controller::{
    TerminalController, TerminalControllerConfig, TerminalControllerError, TerminalHostRuntime,
    TerminalSpawnSpec, terminal_title,
};
#[cfg(not(target_arch = "wasm32"))]
pub use retention::{TerminalRetention, TerminalRetentionPolicy};
#[cfg(not(target_arch = "wasm32"))]
pub use screen::{
    TerminalBuffer, TerminalBufferKind, TerminalEmulator, TerminalScreenMark, cursor_line_start,
    last_content_row, page_lines, render_lines, tail_within,
};
#[cfg(not(target_arch = "wasm32"))]
pub use shells::{TerminalShellRuntime, discover_shells, find_shell, resolve_shell, shell_profile};
#[cfg(not(target_arch = "wasm32"))]
pub use signal::{CancelToken, Cancelled};
#[cfg(not(target_arch = "wasm32"))]
pub use stream::{TerminalFollower, TerminalFollowerError, encoded_frame_bytes};
#[cfg(not(target_arch = "wasm32"))]
pub use terminal::{
    BrowserTerminal, BrowserTerminalProcess, TerminalAttachment, TerminalInputLimits,
};
pub use types::*;
