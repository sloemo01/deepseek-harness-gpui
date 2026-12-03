//! Agent teamwork: the Lead Session's shared task board.

use serde::Deserialize;

/// The `agentTeam` projection of a root Session.
#[derive(Clone, Default, Deserialize)]
pub(super) struct TeamProjection {
    pub(super) enabled: bool,
}
