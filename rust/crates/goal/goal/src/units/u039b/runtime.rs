use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::{ProjectionEvent, SessionProjection};
use serde_json::{Value, json};

use super::{
    GOAL_CHANGE_VERSION, GoalAgent, GoalAgentRegistry, GoalChangeMeta, GoalError, GoalEvent,
    GoalProjection, GoalProjectionState, GoalProjectionStore, GoalService, GoalServiceConfig,
    apply_goal_projection, decode_goal_change,
};

pub const SERVICE: &str = "goals";
const PROJECTION: &str = "goal";

pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as f64
}

struct RegisteredGoalProjection;

impl SessionProjection for RegisteredGoalProjection {
    fn id(&self) -> &str {
        PROJECTION
    }

    fn version(&self) -> u32 {
        6
    }

    fn initial_state(&self) -> Value {
        json!(GoalProjectionState::default())
    }

    fn apply(&self, state: &Value, event: &ProjectionEvent) -> Value {
        let event = match event.kind.as_str() {
            "goal/change" => GoalEvent::Change {
                seq: event.seq,
                data: &event.data,
            },
            "user/message" if event.data["source"]["kind"] == "goal" => {
                let source = &event.data["source"];
                GoalEvent::UserMessage {
                    seq: event.seq,
                    source_kind: "goal",
                    goal_id: source["goalId"].as_str(),
                    revision: source["revision"].as_u64(),
                    round: source["round"].as_u64(),
                }
            }
            _ => return state.clone(),
        };
        let state = serde_json::from_value(state.clone()).expect("validated goal state");
        json!(apply_goal_projection(&state, &event))
    }

    fn validate_state(&self, state: &Value) -> bool {
        let Ok(state) = serde_json::from_value::<GoalProjectionState>(state.clone()) else {
            return false;
        };
        let mut ids = HashSet::new();
        state
            .seen_goal_ids
            .iter()
            .all(|id| !id.is_empty() && ids.insert(id))
            && state
                .failure
                .as_ref()
                .is_none_or(|failure| !failure.is_empty())
            && state.current.as_ref().is_none_or(|current| {
                valid_projection(current)
                    && ids.contains(&current.goal.id)
                    && current.updated_at >= current.created_at
                    && current.rounds_started <= current.goal.max_goal_rounds
            })
    }

    fn has_wire_view(&self) -> bool {
        true
    }

    fn wire_view(&self, state: &Value) -> Option<Value> {
        state.get("current").cloned()
    }

    fn validate_view(&self, view: &Value) -> bool {
        serde_json::from_value::<Option<GoalProjection>>(view.clone())
            .is_ok_and(|current| current.as_ref().is_none_or(valid_projection))
    }
}

fn valid_projection(current: &GoalProjection) -> bool {
    current.created_at.is_finite()
        && current.updated_at.is_finite()
        && current.goal.revision != 0
        && !current.goal.id.is_empty()
        && !current.goal.objective.is_empty()
        && current.goal.max_goal_rounds != 0
}

struct ProjectionReader(Arc<SessionProjectionRuntime>);

impl GoalProjectionStore for ProjectionReader {
    fn state_of(&self, id: &str) -> GoalProjectionState {
        self.0
            .facade_of(&id.into())
            .and_then(|session| self.0.registry().state_of(PROJECTION, session.as_ref()))
            .and_then(|state| serde_json::from_value(state).ok())
            .unwrap_or_else(|| GoalProjectionState {
                failure: Some("goal state requires an attached session and projection".into()),
                ..Default::default()
            })
    }
}

struct LiveGoalAgent {
    id: String,
    agent: Arc<Agent>,
}

impl GoalAgent for LiveGoalAgent {
    fn id(&self) -> &str {
        &self.id
    }

    fn append_goal_change(&self, change: &GoalChangeMeta) -> Result<(), GoalError> {
        let value = encode_change(change);
        decode_goal_change(&value).map_err(|error| GoalError::new(error, "GOAL_STATE_INVALID"))?;
        self.agent
            .append_event("goal/change", value)
            .map(|_| ())
            .map_err(|error| GoalError::new(error.to_string(), "GOAL_APPEND_FAILED"))
    }
}

fn encode_change(change: &GoalChangeMeta) -> Value {
    match change {
        GoalChangeMeta::Snapshot(change) => json!({
            "kind": "goal/change", "version": GOAL_CHANGE_VERSION,
            "operation": change.operation.as_str(), "goal": change.goal,
            "roundsStarted": change.rounds_started,
            "createdAt": change.created_at as u64, "updatedAt": change.updated_at as u64,
        }),
        GoalChangeMeta::Clear(change) => json!({
            "kind": "goal/change", "version": GOAL_CHANGE_VERSION,
            "operation": "clear", "cleared": change.cleared, "clearedAt": change.cleared_at as u64,
        }),
    }
}

struct AgentRegistry(Arc<LiveAgentRegistry>);

impl GoalAgentRegistry for AgentRegistry {
    fn is_live(&self, agent: &Arc<dyn GoalAgent>) -> bool {
        self.0
            .get(&agent.id().into())
            .is_some_and(|live| !live.is_disposed())
    }
}

pub struct GoalRuntime {
    agents: Arc<LiveAgentRegistry>,
    projections: Arc<SessionProjectionRuntime>,
    service: Arc<GoalService>,
    operation: Mutex<()>,
}

impl GoalRuntime {
    pub fn new(
        config: GoalServiceConfig,
        agents: Arc<LiveAgentRegistry>,
        projections: Arc<SessionProjectionRuntime>,
    ) -> Result<Arc<Self>, GoalError> {
        let service = GoalService::new(
            config,
            Arc::new(AgentRegistry(agents.clone())),
            Arc::new(ProjectionReader(projections.clone())),
        )?;
        projections
            .registry()
            .register_projection(Arc::new(RegisteredGoalProjection))
            .map_err(|error| GoalError::new(error, "GOAL_PROJECTION_UNAVAILABLE"))?;
        Ok(Arc::new(Self {
            agents,
            projections,
            service,
            operation: Mutex::new(()),
        }))
    }

    pub fn with_agent<T>(
        &self,
        agent: Arc<Agent>,
        run: impl FnOnce(&GoalService, &Arc<dyn GoalAgent>) -> Result<T, GoalError>,
    ) -> Result<T, GoalError> {
        let _operation = self.operation.lock().expect("goal operation poisoned");
        if !self.is_live(&agent) {
            return Err(GoalError::new(
                "goal target is no longer live",
                "GOAL_AGENT_NOT_LIVE",
            ));
        }
        let facade: Arc<dyn GoalAgent> = Arc::new(LiveGoalAgent {
            id: agent.id().to_string(),
            agent,
        });
        run(&self.service, &facade)
    }

    pub fn is_live(&self, agent: &Arc<Agent>) -> bool {
        !agent.is_disposed()
            && self
                .agents
                .get(&agent.id())
                .is_some_and(|live| Arc::ptr_eq(agent, &live))
    }

    pub fn forget_agent(&self, agent: &Agent) {
        let _operation = self.operation.lock().expect("goal operation poisoned");
        self.service.forget_agent(agent.id().as_str());
    }

    pub fn on_changed(&self, listener: impl Fn(&str, &super::GoalChanged) + Send + Sync + 'static) {
        self.service.on_changed(Box::new(listener));
    }

    /// The session, and the goal's id, revision and activation unless it was cleared.
    pub fn on_activation_changed(
        &self,
        listener: impl Fn(&str, Option<(super::GoalId, u64, super::GoalActivation)>) + Send + Sync + 'static,
    ) {
        self.service.on_activation_changed(Box::new(listener));
    }
}

impl Drop for GoalRuntime {
    fn drop(&mut self) {
        self.projections.registry().release(PROJECTION);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u039b::{GoalOperation, GoalPhase, GoalSnapshot, GoalSnapshotChangeMeta};

    #[test]
    fn checkpoint_and_suffix_keep_the_typed_goal_view() {
        let projection = RegisteredGoalProjection;
        let change = GoalChangeMeta::Snapshot(GoalSnapshotChangeMeta {
            operation: GoalOperation::Create,
            goal: GoalSnapshot {
                id: "goal-1".into(),
                revision: 1,
                objective: "Improve the workspace".into(),
                phase: GoalPhase::Active,
                blocked_reason: None,
                max_goal_rounds: 8,
            },
            rounds_started: 0,
            created_at: 1000.0,
            updated_at: 1000.0,
        });
        let create = ProjectionEvent {
            kind: "goal/change".into(),
            seq: 1,
            time: 1000,
            surface_op: None,
            data: encode_change(&change).into(),
        };
        assert_eq!(decode_goal_change(&create.data).unwrap(), Some(change));
        let checkpoint = projection.apply(&projection.initial_state(), &create);
        assert!(projection.validate_state(&checkpoint));
        let restored = serde_json::from_slice(&serde_json::to_vec(&checkpoint).unwrap()).unwrap();
        let round = ProjectionEvent {
            kind: "user/message".into(),
            seq: 2,
            time: 1001,
            surface_op: Some(json!("append")),
            data: json!({"source": {"kind": "goal", "goalId": "goal-1", "revision": 1, "round": 1}}).into(),
        };
        let all = projection.apply(&checkpoint, &round);
        let suffix = projection.apply(&restored, &round);
        assert_eq!(all, suffix);
        let view = projection.wire_view(&suffix).unwrap();
        assert!(projection.validate_view(&view));
        assert_eq!(view["roundsStarted"], 1);
        assert_eq!(view["goal"]["phase"], "active");
    }
}
