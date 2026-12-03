//! Agent teamwork selection: the `agentTeam` client view and its Remote write.
//!
//! The task tools and their guidance come from the composed Agent Teams
//! plugins. They read the same `team/mode` and `team/task` events this view folds.

use std::sync::Arc;

use dsh_core_agent::Agent;
use dsh_prelude::serde_json::{self, Value, json};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::{
    ProjectionEvent, SessionLogOffset, SessionProjection,
};
use dsh_team_agent_team::units::u041c::{
    TeamEvent, TeamProjection, TeamProjectionState, TeamTaskEventData, TeamTaskSnapshot,
    empty_team_state, team_projection_apply, team_projection_view,
};

pub(crate) const TEAM_PROJECTION_KEY: &str = "agentTeam";
/// Must follow `stateVersion` of the TypeScript definition.
const TEAM_STATE_VERSION: u32 = 7;

/// Registry adapter of the Agent Teams projection.
pub(crate) struct TeamProjectionUnit;

fn state_of(value: &Value) -> TeamProjectionState {
    serde_json::from_value(value.clone()).expect("validated team state")
}

fn failed(state: &TeamProjectionState, message: String) -> TeamProjectionState {
    let mut next = state.clone();
    next.failure.get_or_insert(message);
    next
}

fn apply(state: &TeamProjectionState, event: &ProjectionEvent) -> TeamProjectionState {
    let invalid = || format!("persisted Agent Teams {} payload is invalid", event.kind);
    match event.kind.as_str() {
        "team/mode" => match event.data["enabled"].as_bool() {
            Some(enabled) => team_projection_apply(
                state,
                &TeamEvent::Mode {
                    seq: event.seq,
                    enabled,
                },
            ),
            None => failed(state, invalid()),
        },
        "team/task" if state.failure.is_none() => {
            let (Some(version), Some(team_id)) = (
                event.data["version"].as_u64(),
                event.data["teamId"].as_str(),
            ) else {
                return failed(state, invalid());
            };
            // Another Team's tasks, or a version this build cannot read, are
            // settled by the fold before the task itself is decoded.
            if team_id != state.id {
                return state.clone();
            }
            if version != 2 {
                return failed(
                    state,
                    format!("unsupported Agent Teams event version {version}"),
                );
            }
            match serde_json::from_value::<TeamTaskSnapshot>(event.data["task"].clone()) {
                Ok(task) => team_projection_apply(
                    state,
                    &TeamEvent::Task {
                        data: TeamTaskEventData {
                            version,
                            team_id,
                            task: &task,
                        },
                    },
                ),
                Err(_) => failed(state, invalid()),
            }
        }
        _ => state.clone(),
    }
}

impl SessionProjection for TeamProjectionUnit {
    fn id(&self) -> &str {
        TEAM_PROJECTION_KEY
    }

    fn version(&self) -> u32 {
        TEAM_STATE_VERSION
    }

    fn initial_state(&self) -> Value {
        json!(empty_team_state("", 0))
    }

    fn init(&self, header: &Value, inherited_event_count: SessionLogOffset) -> Value {
        json!(empty_team_state(
            header["id"].as_str().unwrap_or_default(),
            inherited_event_count,
        ))
    }

    fn apply(&self, state: &Value, event: &ProjectionEvent) -> Value {
        if !matches!(event.kind.as_str(), "team/mode" | "team/task") {
            return state.clone();
        }
        json!(apply(&state_of(state), event))
    }

    fn validate_state(&self, state: &Value) -> bool {
        serde_json::from_value::<TeamProjectionState>(state.clone()).is_ok()
    }

    fn validate_view(&self, view: &Value) -> bool {
        serde_json::from_value::<TeamProjection>(view.clone()).is_ok()
    }

    fn has_wire_view(&self) -> bool {
        true
    }

    fn wire_view(&self, state: &Value) -> Option<Value> {
        Some(json!(team_projection_view(&state_of(state))))
    }
}

/// Record a root Session's selection. A repeated selection appends nothing.
///
/// Returns the `(code, message)` of a refused write. The caller flushes.
pub(crate) fn select_mode(
    agent: &Arc<Agent>,
    projections: &SessionProjectionRuntime,
    enabled: bool,
) -> Result<(), (&'static str, String)> {
    if agent.is_subagent() {
        return Err((
            "TEAM_LEAD_REQUIRED",
            "change Team mode from the root Session".to_owned(),
        ));
    }
    let current = projections
        .facade_of(&agent.id())
        .and_then(|session| {
            projections
                .registry()
                .state_of(TEAM_PROJECTION_KEY, session.as_ref())
        })
        .is_some_and(|state| state["enabled"] == true);
    if current != enabled {
        agent
            .append_event("team/mode", json!({ "enabled": enabled }))
            .map_err(|error| ("agentTeams/set-enabled-failed", error.to_string()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, seq: u64, data: Value) -> ProjectionEvent {
        serde_json::from_value(
            json!({ "kind": kind, "type": kind, "seq": seq, "time": 0, "data": data }),
        )
        .expect("projection event")
    }

    fn task(revision: u64) -> Value {
        json!({
            "version": 2, "teamId": "root",
            "task": {
                "id": "task-1", "revision": revision, "subject": "Read the code",
                "description": "All of it", "status": "pending", "blockedBy": [], "writeScopes": [],
            },
        })
    }

    #[test]
    fn mode_and_tasks_reach_the_client_view() {
        let unit = TeamProjectionUnit;
        let mut state = unit.init(&json!({ "id": "root" }), 0);
        assert_eq!(
            unit.wire_view(&state),
            Some(json!({ "enabled": false, "tasks": [] }))
        );
        state = unit.apply(&state, &event("team/mode", 0, json!({ "enabled": true })));
        state = unit.apply(&state, &event("team/task", 1, task(1)));
        assert!(unit.validate_state(&state));
        let view = unit.wire_view(&state).expect("view");
        assert_eq!(view["enabled"], true);
        assert_eq!(view["tasks"][0]["ready"], true);
        assert!(unit.validate_view(&view));
    }

    #[test]
    fn inherited_modes_and_other_teams_are_ignored() {
        let unit = TeamProjectionUnit;
        let state = unit.init(&json!({ "id": "fork" }), 5);
        let state = unit.apply(&state, &event("team/mode", 2, json!({ "enabled": true })));
        let state = unit.apply(&state, &event("team/task", 3, task(1)));
        assert_eq!(
            unit.wire_view(&state),
            Some(json!({ "enabled": false, "tasks": [] }))
        );
    }

    #[test]
    fn an_unreadable_task_keeps_the_board_and_names_the_failure() {
        let unit = TeamProjectionUnit;
        let state = unit.init(&json!({ "id": "root" }), 0);
        let state = unit.apply(&state, &event("team/task", 0, task(1)));
        let state = unit.apply(
            &state,
            &event("team/task", 1, json!({ "version": 2, "teamId": "root" })),
        );
        let view = unit.wire_view(&state).expect("view");
        assert_eq!(view["tasks"].as_array().map(Vec::len), Some(1));
        assert!(
            view["failure"]
                .as_str()
                .is_some_and(|text| text.contains("team/task"))
        );
    }
}
