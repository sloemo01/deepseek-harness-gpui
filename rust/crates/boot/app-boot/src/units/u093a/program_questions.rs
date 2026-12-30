//! Questions of an agent program that answers a chat in place of a model, such
//! as Claude Code. They use the cards of DSH's own tools.

use std::sync::Arc;

use dsh_cordis::{EVENT_PLANE_SERVICE_KEY, EventPlane, WeakServices};
use dsh_core_agent::{Agent, Cancellation, LiveAgentRegistry};
use dsh_core_tools::units::u022b::ToolSignal;
use dsh_interaction_user_questions::units::u006c::{AskUserQuestionAnswer, AskUserQuestionItem};
use dsh_prelude::serde_json::{self, Value, json};

use super::{
    plan_factory::plan_service,
    user_questions::{Unanswered, ask},
};

async fn put(
    services: &WeakServices,
    agent: &Arc<Agent>,
    signal: &Cancellation,
    fields: Value,
) -> Result<Value, Unanswered> {
    let events = services.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY);
    let agents = services.get::<LiveAgentRegistry>("agents");
    let (Some(events), Some(agents), Value::Object(fields)) = (events, agents, fields) else {
        return Err(Unanswered::NoAnswerer);
    };
    let signal = ToolSignal::linked_with(signal.clone());
    let cancelled = signal.clone();
    super::agent_waits::while_waiting(
        services,
        agent,
        || cancelled.aborted(),
        ask(&events, &agents, agent, signal, fields),
    )
    .await
}

fn why(unanswered: Unanswered) -> String {
    match unanswered {
        Unanswered::NoUser => "This chat has no user of its own to ask.".to_owned(),
        Unanswered::Aborted => "The user stopped the work.".to_owned(),
        Unanswered::NoAnswerer => "Nobody can answer questions here.".to_owned(),
        Unanswered::Dismissed => "The user dismissed the question.".to_owned(),
        Unanswered::Failed(error) => error.message,
    }
}

/// Shows the questions and waits. The error says why there is no answer.
pub async fn ask_user(
    services: &WeakServices,
    agent: &Arc<Agent>,
    signal: &Cancellation,
    questions: Vec<AskUserQuestionItem>,
) -> Result<AskUserQuestionAnswer, String> {
    let answer = put(services, agent, signal, json!({ "questions": questions })).await;
    serde_json::from_value(answer.map_err(why)?).map_err(|error| error.to_string())
}

/// Whether the chat is in plan mode, or will be with its next turn.
pub fn planning(services: &WeakServices, agent: &Arc<Agent>) -> bool {
    let Ok(service) = plan_service(services, agent) else {
        return false;
    };
    service
        .with_agent(agent, |controller, session| controller.get(session))
        .is_ok_and(|state| state.pending.unwrap_or(state.active))
}
