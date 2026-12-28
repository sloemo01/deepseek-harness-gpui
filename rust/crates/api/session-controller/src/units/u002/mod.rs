//! Migration unit `u002` for `packages/api/session-controller`.
//!
//! This module implements the Remote Session Controller behavior in native
//! Rust: wire contracts, activation/reuse routing, event history windows,
//! assistant-stream repair and compaction, projection baselines, listener
//! fan-out, state/list/search commands, cancellation, and catalog facades.

pub mod agent;
pub mod agent_program;
pub mod assistant_stream;
pub mod catalog;
pub mod commands;
pub mod compaction;
pub mod composer;
pub mod composition;
pub mod control;
pub mod error;
pub mod event_window;
pub mod fork;
pub mod history;
pub mod history_controller;
pub mod image_offload;
mod js_hooks;
pub mod lifecycle;
pub mod list;
pub mod listeners;
pub mod live;
pub mod locale;
pub mod presets;
pub mod projection_publication;
pub mod projection_store;
pub mod skill_catalog;
pub mod state;
pub mod suggestions;
pub mod titles;
pub mod transport;
pub mod wire;

/// Oracle `Session.toolHistory()` of a live agent, for its model requests.
fn tool_history(
    agent: &dsh_core_agent::Agent,
) -> Result<Option<dsh_prelude::shared::SharedJson>, dsh_core_agent_loop::Failure> {
    let invalid = |error: String| dsh_core_agent_loop::Failure::new("INVALID_SESSION_HISTORY", error);
    let history = agent.session().tool_history().map_err(|error| invalid(error.to_string()))?;
    dsh_prelude::serde_json::to_value(history).map(|history| Some(history.into())).map_err(|error| invalid(error.to_string()))
}
