//! The `forgeWorktree` Session projection: its definition, its event vocabulary,
//! and the registration port the native projection lane implements.
//!
//! Port of `packages/experimental/client-ui-forge/src/worktree.ts`'s
//! `forgeWorktreeProjection`: the first turn or step start locks the request,
//! `workspace-root/change` follows the Session's directory, and the first
//! creation of an open request applies until the first step start. The wire
//! view publishes the created worktree only while the Session works inside it,
//! so Session summaries show it in exactly that period.

use serde_json::Value;

use crate::units::u044::types::{ForgeSessionWorktree, ForgeWorktreeState, WorktreeRecord};
use crate::units::u044::worktree::{
    CREATED_RECORD, STATE_VERSION, WORKTREE_RECORD, WorktreeEvent, apply_worktree_event,
    worktree_wire_view,
};

/// Projection key owned by this package (`forgeWorktreeProjection.key`).
pub const WORKTREE_PROJECTION_KEY: &str = "forgeWorktree";

/// Persisted-cache invalidation version (`forgeWorktreeProjection.stateVersion`).
pub const WORKTREE_PROJECTION_STATE_VERSION: u64 = STATE_VERSION as u64;

/// Field a `workspace-root/change` event carries.
const WORKSPACE_ROOT_CHANGE: &str = "workspace-root/change";
const TURN_START: &str = "turn/start";
const STEP_START: &str = "step/start";

/// Decode one committed Session event into the worktree unit's vocabulary.
///
/// Plugin records are ignorable events whose type is in the `plugin:`
/// namespace, exactly as `pluginRecordOf` reads them.
pub fn event_of(event: &Value) -> WorktreeEvent {
    let Some(kind) = event.get("type").and_then(Value::as_str) else {
        return WorktreeEvent::Other;
    };
    let data = event.get("data");
    match kind {
        TURN_START => WorktreeEvent::TurnStart,
        STEP_START => WorktreeEvent::StepStart,
        WORKSPACE_ROOT_CHANGE => match data
            .and_then(|data| data.get("cwd"))
            .and_then(Value::as_str)
        {
            Some(cwd) if !cwd.is_empty() => WorktreeEvent::WorkspaceRootChange {
                cwd: cwd.to_owned(),
            },
            _ => WorktreeEvent::Other,
        },
        CREATED_RECORD if is_plugin_record(event) => {
            match created_worktree_of(data.unwrap_or(&Value::Null)) {
                Some(created) => created,
                None => WorktreeEvent::Other,
            }
        }
        WORKTREE_RECORD if is_plugin_record(event) => match data
            .and_then(|data| serde_json::from_value::<WorktreeRecord>(data.clone()).ok())
        {
            Some(record) => WorktreeEvent::Record(record),
            None => WorktreeEvent::Other,
        },
        _ => WorktreeEvent::Other,
    }
}

fn is_plugin_record(event: &Value) -> bool {
    event.get("ignorable").and_then(Value::as_bool) == Some(true)
}

fn created_worktree_of(data: &Value) -> Option<WorktreeEvent> {
    let field = |name: &str| data.get(name).and_then(Value::as_str).map(str::to_owned);
    Some(WorktreeEvent::CreatedByService {
        path: field("path").filter(|path| !path.is_empty())?,
        branch: field("branch").filter(|branch| !branch.is_empty())?,
        base_commit: field("baseCommit").filter(|commit| !commit.is_empty())?,
        repository_root: field("repositoryRoot").filter(|root| !root.is_empty())?,
    })
}

/// The `forgeWorktree` unit: pure definition data with no registry dependency.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorktreeProjection;

impl WorktreeProjection {
    pub fn key(&self) -> &'static str {
        WORKTREE_PROJECTION_KEY
    }

    pub fn state_version(&self) -> u64 {
        WORKTREE_PROJECTION_STATE_VERSION
    }

    /// State for the empty log; the Session header supplies the starting directory.
    pub fn init(&self, header: &Value) -> ForgeWorktreeState {
        let cwd = header
            .get("cwd")
            .and_then(Value::as_str)
            .filter(|cwd| !cwd.is_empty())
            .map(str::to_owned);
        ForgeWorktreeState::initial(cwd)
    }

    /// Pure transition: previous state and one committed event.
    pub fn apply(&self, state: &ForgeWorktreeState, event: &Value) -> ForgeWorktreeState {
        apply_worktree_event(state.clone(), event_of(event))
    }

    /// Client view: the created worktree only while the directory stays inside it.
    pub fn wire(&self, state: &ForgeWorktreeState) -> Option<ForgeSessionWorktree> {
        worktree_wire_view(state).cloned()
    }
}

/// Withdrawal of one projection registration, run when the row is disposed.
pub struct ProjectionWithdrawal(Box<dyn FnOnce() + Send>);

impl ProjectionWithdrawal {
    pub fn new(withdraw: impl FnOnce() + Send + 'static) -> Self {
        Self(Box::new(withdraw))
    }

    pub fn withdraw(self) {
        (self.0)();
    }
}

/// Cross-lane registration facade; the Session projection lane implements it by
/// registering the definition, replaying durable events, and returning a
/// withdrawal.
pub trait WorktreeProjectionRegistry: Send + Sync {
    fn register_worktree_projection(
        &self,
        projection: WorktreeProjection,
    ) -> Result<ProjectionWithdrawal, String>;
}

/// Service key a Host adapter publishes [`WorktreeProjectionRegistry`] under.
pub const FORGE_PROJECTIONS_SERVICE: &str = "forgeWorktreeProjections";

/// The Host adapter as the plugin consumes it; sized so the service map can hold it.
#[derive(Clone)]
pub struct WorktreeProjectionService(pub std::sync::Arc<dyn WorktreeProjectionRegistry>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u044::types::ForgeWorktreeRequest;
    use serde_json::json;

    fn request() -> Value {
        json!({
            "type": WORKTREE_RECORD,
            "ignorable": true,
            "data": {"action": "request", "from": "origin/main", "name": "feature"}
        })
    }

    fn created() -> Value {
        json!({
            "type": CREATED_RECORD,
            "ignorable": true,
            "data": {
                "path": "/repo/.worktrees/feature",
                "branch": "feature",
                "baseCommit": "0123456789abcdef0123456789abcdef01234567",
                "repositoryRoot": "/repo"
            }
        })
    }

    #[test]
    fn definition_matches_the_oracle() {
        let projection = WorktreeProjection;
        assert_eq!(projection.key(), "forgeWorktree");
        assert_eq!(projection.state_version(), 8);
        let state = projection.init(&json!({"cwd": "/repo"}));
        assert_eq!(state, ForgeWorktreeState::initial(Some("/repo".into())));
        assert_eq!(projection.init(&json!({})).cwd, None);
        assert!(projection.wire(&state).is_none());
    }

    #[test]
    fn a_request_locks_at_the_first_turn_and_survives_creation() {
        let projection = WorktreeProjection;
        let state = projection.init(&json!({"cwd": "/repo"}));
        let state = projection.apply(&state, &request());
        assert_eq!(
            state.request,
            Some(ForgeWorktreeRequest {
                from: Some("origin/main".into()),
                name: Some("feature".into()),
            })
        );
        let state = projection.apply(&state, &created());
        let created = state.created.as_ref().expect("the service creation applies");
        assert_eq!(created.branch, "feature");
        assert_eq!(created.from.as_deref(), Some("origin/main"));
        assert_eq!(created.base_commit.len(), 40);
        // The wire view publishes the worktree only from inside its directory.
        assert!(projection.wire(&state).is_none());
        let inside = projection.apply(
            &state,
            &json!({"type": "workspace-root/change", "data": {"cwd": "/repo/.worktrees/feature/src"}}),
        );
        assert_eq!(
            projection.wire(&inside).map(|worktree| worktree.path),
            Some("/repo/.worktrees/feature".to_owned())
        );
        let outside = projection.apply(
            &inside,
            &json!({"type": "workspace-root/change", "data": {"cwd": "/other"}}),
        );
        assert!(projection.wire(&outside).is_none());
    }

    #[test]
    fn turn_and_step_starts_lock_the_request_exactly_once() {
        let projection = WorktreeProjection;
        let state = projection.init(&json!({"cwd": "/repo"}));
        let state = projection.apply(&state, &json!({"type": "turn/start"}));
        assert!(state.locked);
        let late = projection.apply(&state, &request());
        assert_eq!(late.request, None, "a locked Session takes no new request");
        let stepped = projection.apply(&state, &json!({"type": "step/start"}));
        assert!(stepped.stepped);
        // A creation arriving after the first step start no longer applies.
        let requested = projection.apply(&projection.init(&json!({"cwd": "/repo"})), &request());
        let requested = projection.apply(&requested, &json!({"type": "step/start"}));
        assert!(projection
            .apply(&requested, &created())
            .created
            .is_none());
    }

    #[test]
    fn non_record_events_and_malformed_records_are_ignored() {
        let projection = WorktreeProjection;
        let state = projection.init(&json!({"cwd": "/repo"}));
        assert_eq!(event_of(&json!({"type": "message/user"})), WorktreeEvent::Other);
        assert_eq!(event_of(&json!({"type": WORKTREE_RECORD})), WorktreeEvent::Other);
        assert_eq!(
            event_of(&json!({
                "type": WORKTREE_RECORD,
                "ignorable": true,
                "data": {"action": "nonsense"}
            })),
            WorktreeEvent::Other
        );
        assert_eq!(
            event_of(&json!({"type": CREATED_RECORD, "ignorable": true, "data": {"path": ""}})),
            WorktreeEvent::Other
        );
        let unchanged = projection.apply(&state, &json!({"type": "unknown/event"}));
        assert_eq!(unchanged, state);
    }

    #[test]
    fn restoring_and_restored_track_an_incomplete_checkout() {
        let projection = WorktreeProjection;
        let mut state = projection.init(&json!({"cwd": "/repo"}));
        state.request = Some(ForgeWorktreeRequest {
            from: None,
            name: None,
        });
        state = projection.apply(&state, &created());
        state = projection.apply(
            &state,
            &json!({"type": WORKTREE_RECORD, "ignorable": true, "data": {"action": "restoring"}}),
        );
        assert!(state.restoring);
        state = projection.apply(
            &state,
            &json!({"type": WORKTREE_RECORD, "ignorable": true, "data": {"action": "restored"}}),
        );
        assert!(!state.restoring);
    }
}
