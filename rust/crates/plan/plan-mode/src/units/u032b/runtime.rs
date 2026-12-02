use std::sync::{Arc, Mutex};

use dsh_core_agent::{Agent, UserMessage};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::{
    ProjectionEvent, SessionProjection, SessionProjectionRegistry,
};
use serde_json::Value;

use super::{
    PLAN_MODE_EVENT_TYPE, PLAN_PROJECTION_DEFINITION, PLAN_PROJECTION_KEY,
    PLAN_PROJECTION_STATE_VERSION, PlanModeConfig, PlanModeController, PlanSessionFacade,
    PlanSessionKey, PlanUnitState, PlanUserMessage, decode_projection_event, parse_plan_projection,
    parse_plan_unit_state, plan_mode_event_data,
};

pub const SERVICE: &str = "planMode";

struct RegisteredPlanProjection;

impl SessionProjection for RegisteredPlanProjection {
    fn id(&self) -> &str {
        PLAN_PROJECTION_KEY
    }

    fn version(&self) -> u32 {
        PLAN_PROJECTION_STATE_VERSION
    }

    fn initial_state(&self) -> Value {
        state_json(PLAN_PROJECTION_DEFINITION.init())
    }

    fn apply(&self, state: &Value, event: &ProjectionEvent) -> Value {
        if !matches!(event.kind.as_str(), PLAN_MODE_EVENT_TYPE | "command/run" | "command/done") {
            return state.clone();
        }
        let Ok(event) = decode_projection_event(&event.kind, &event.data) else {
            return state.clone();
        };
        let Ok(state) = parse_plan_unit_state(state) else {
            return self.initial_state();
        };
        state_json(PLAN_PROJECTION_DEFINITION.apply(&state, &event))
    }

    fn validate_state(&self, state: &Value) -> bool {
        parse_plan_unit_state(state).is_ok()
    }

    fn has_wire_view(&self) -> bool {
        true
    }

    fn wire_view(&self, state: &Value) -> Option<Value> {
        let state = parse_plan_unit_state(state).ok()?;
        Some(serde_json::to_value(PLAN_PROJECTION_DEFINITION.view(&state))
            .expect("plan projection view serializes"))
    }

    fn validate_view(&self, view: &Value) -> bool {
        parse_plan_projection(view).is_ok()
    }
}

fn state_json(state: PlanUnitState) -> Value {
    serde_json::to_value(state).expect("plan projection state serializes")
}

pub struct PlanModeService {
    projections: Arc<SessionProjectionRuntime>,
    controller: Mutex<PlanModeController>,
}

impl PlanModeService {
    pub fn new(config: PlanModeConfig, projections: Arc<SessionProjectionRuntime>) -> Result<Self> {
        let mut controller = PlanModeController::new(config).map_err(dsh_prelude::anyhow::Error::msg)?;
        projections.registry().register_projection(Arc::new(RegisteredPlanProjection))
            .map_err(dsh_prelude::anyhow::Error::msg)?;
        controller.mark_projection_ready();
        Ok(Self { projections, controller: Mutex::new(controller) })
    }

    pub fn with_agent<R>(
        &self,
        agent: &Agent,
        operation: impl FnOnce(&mut PlanModeController, &mut dyn PlanSessionFacade) -> R,
    ) -> R {
        let mut session = AgentPlanSession { agent, projections: &self.projections };
        operation(&mut self.controller.lock().expect("plan controller poisoned"), &mut session)
    }

    pub fn forget_agent(&self, agent: &Agent) {
        self.with_agent(agent, |controller, session| controller.forget_session(&session.session_key()));
    }

    pub fn dispose(&self) {
        let mut controller = self.controller.lock().expect("plan controller poisoned");
        if !controller.is_disposed() {
            controller.dispose();
            let projections: &SessionProjectionRegistry = self.projections.registry();
            projections.release(PLAN_PROJECTION_KEY);
        }
    }
}

impl Drop for PlanModeService {
    fn drop(&mut self) {
        self.dispose();
    }
}

struct AgentPlanSession<'a> {
    agent: &'a Agent,
    projections: &'a SessionProjectionRuntime,
}

impl PlanSessionFacade for AgentPlanSession<'_> {
    fn session_key(&self) -> PlanSessionKey {
        PlanSessionKey::new(self.agent.scope_key().id().to_string())
    }

    fn plan_projection_state(&self) -> Result<PlanUnitState> {
        let session = self.projections.facade_of(&self.agent.id())
            .ok_or_else(|| anyhow!("plan mode requires an attached session"))?;
        let state = self.projections.registry().state_of(PLAN_PROJECTION_KEY, session.as_ref())
            .ok_or_else(|| anyhow!("plan projection is not registered"))?;
        Ok(parse_plan_unit_state(&state)?)
    }

    fn has_open_turn(&self) -> bool {
        self.agent.turn_boundary().open_turn_start_seq.is_some()
    }

    fn append_plan_mode(&mut self, active: bool) -> Result<()> {
        self.agent.append_event(PLAN_MODE_EVENT_TYPE, plan_mode_event_data(active))?;
        Ok(())
    }

    fn inject_user_message(&mut self, message: PlanUserMessage) -> Result<()> {
        self.agent.inject(UserMessage::from_value(serde_json::to_value(message)?)?)?;
        Ok(())
    }

    fn steer_user_message(&mut self, message: PlanUserMessage) -> Result<()> {
        self.agent.steer(UserMessage::from_value(serde_json::to_value(message)?)?)?;
        Ok(())
    }
}
