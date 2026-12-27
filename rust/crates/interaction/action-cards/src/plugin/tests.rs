//! Plugin-level behaviour of the action-card row: config decoding, the kind
//! registry, live user actions, projection replay and the status notice.

use std::sync::Arc;

use dsh_core_agent::live::LiveAgentRegistry;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_agent::Agent;
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput};
use dsh_core_session::{SESSION_FORMAT_VERSION, SessionHeader, SessionId};
use dsh_cordis::Runtime;
use dsh_prelude::serde_json::{json, Value};
use dsh_prelude::{async_trait, tokio};

use super::*;
use crate::units::u011a::types::{
    ActionCardFields, ActionCardProposal, ActionCardResult, ActionCardVerb, DISMISS,
};
use crate::units::u011a::ActionCardKind;

const ACTION: &str = "test_action";

fn header(id: &str) -> SessionHeader {
    SessionHeader {
        version: SESSION_FORMAT_VERSION,
        id: SessionId::from(id),
        created_at: 1_700_000_000_000,
        is_seeded: false,
        cwd: Some("/tmp".into()),
        parent_session: None,
        origin: None,
        delegation_depth: Some(0),
        agent_preset: None,
    }
}

fn agent(id: &str) -> Arc<Agent> {
    Agent::compose(
        LiveSession::new(header(id), vec![]).expect("session"),
        AgentOptions::default(),
    )
    .expect("agent")
}

fn fields(value: &str) -> ActionCardFields {
    let mut fields = ActionCardFields::new();
    fields.insert("value".to_string(), Value::String(value.to_string()));
    fields
}

/// The one kind the suite registers; `write` is the only verb that needs write
/// access, `publish` the only one that needs global Remote access.
struct TestKind {
    acted: Arc<std::sync::Mutex<Vec<String>>>,
}

#[async_trait]
impl ActionCardKind for TestKind {
    fn action(&self) -> &str {
        ACTION
    }

    fn validate_details(&self, details: &ActionCardFields) -> bool {
        details.get("value").and_then(Value::as_str).is_some()
    }

    fn verb(&self, verb: &str) -> Option<ActionCardVerb> {
        match verb {
            "write" => Some(ActionCardVerb {
                writes: true,
                ..Default::default()
            }),
            "publish" => Some(ActionCardVerb {
                global: true,
                ..Default::default()
            }),
            "start" => Some(ActionCardVerb::default()),
            _ => None,
        }
    }

    fn status_guidance(&self) -> Option<&str> {
        Some("The counter is running.")
    }

    fn dismissal(
        &self,
        _proposal: &ActionCardProposal,
        _payload: Option<&ActionCardFields>,
    ) -> Option<ActionCardFields> {
        Some(fields("dismissed"))
    }

    async fn act(
        &self,
        _agent: &Arc<dyn CardAgent>,
        proposal: &ActionCardProposal,
        verb: &str,
        _payload: Option<&ActionCardFields>,
    ) -> ActionCardResult {
        self.acted.lock().unwrap().push(verb.to_string());
        ActionCardResult::Settled {
            decision: ActionCardDecision {
                card_id: proposal.card_id.clone(),
                action: ACTION.into(),
                phase: verb.into(),
                data: None,
            },
        }
    }
}

struct Services {
    agents: Arc<LiveAgentRegistry>,
    agents_service: bool,
}

#[async_trait]
impl Plugin for Services {
    fn name(&self) -> &'static str {
        "test-services"
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        if self.agents_service {
            ctx.provide("agents", self.agents.clone())?;
        }
        Ok(())
    }
}

struct Harness {
    runtime: Option<Runtime>,
    service: Arc<ActionCardsService>,
    agent: Arc<Agent>,
    acted: Arc<std::sync::Mutex<Vec<String>>>,
    _registration: ActionCardRegistration,
}

impl Harness {
    async fn shutdown(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown().await;
        }
    }
}

async fn harness() -> Harness {
    let agents = Arc::new(LiveAgentRegistry::new());
    let agent = agent("cards-root");
    agents.register(agent.clone()).expect("registered agent");
    let mut runtime = Runtime::new();
    runtime
        .mount(&Services {
            agents: agents.clone(),
            agents_service: true,
        })
        .await
        .expect("agents service");
    runtime
        .mount(&ActionCardsPlugin::default())
        .await
        .expect("action-cards");
    let service = runtime
        .get::<ActionCardsService>(ACTION_CARDS_SERVICE)
        .expect("published service");
    let acted: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
    let registration = service
        .register(Arc::new(TestKind {
            acted: acted.clone(),
        }))
        .expect("kind registered");
    Harness {
        runtime: Some(runtime),
        service,
        agent,
        acted,
        _registration: registration,
    }
}

/// Log an answer whose last block offers a card, as the loop does.
fn offer_card(agent: &Arc<Agent>, fields: Value) -> String {
    let message_id = format!("card-{}", agent.events().len() + 1);
    let text = format!(
        "Here is an option.\n\n```action-card\n{}\n```\n",
        serde_json::to_string(&fields).unwrap()
    );
    agent
        .session()
        .append(SessionEventInput {
            kind: "assistant/message".into(),
            data: json!({
                "turn": 1,
                "step": 1,
                "stream": [],
                "message": {
                    "id": message_id,
                    "role": "assistant",
                    "content": [{"type": "text", "text": text}],
                    "source": {"kind": "model", "provider": "test", "model": "test"},
                },
            }),
            surface_op: Some(json!("append")),
            source_event_seqs: None,
            ignorable: None,
            time: None,
        })
        .expect("appended answer");
    message_id
}

fn proposal_fields() -> Value {
    json!({"action": ACTION, "title": "Counter", "brief": "Keep a counter visible.", "details": {"value": "a"}})
}

#[test]
fn config_decodes_the_switch_and_rejects_a_non_boolean() {
    assert!(Config::from_value(&json!({})).unwrap().enabled);
    assert!(!Config::from_value(&json!({"enabled": false})).unwrap().enabled);
    assert_eq!(
        Config::from_value(&json!({"enabled": "yes"}))
            .err()
            .unwrap()
            .to_string(),
        "action-cards: `enabled` must be a boolean, got \"yes\""
    );
    assert!(ActionCardsPlugin::from_value(&Value::Null).is_ok());
}

#[tokio::test]
async fn the_row_publishes_the_service_and_requires_the_agent_registry() {
    let mut runtime = Runtime::new();
    let error = runtime
        .mount(&ActionCardsPlugin::default())
        .await
        .expect_err("agents is required");
    assert!(
        format!("{error:#}").contains("action-cards requires injected service agents"),
        "{error:#}"
    );

    let harness = harness().await;
    assert!(harness.service.enabled());
    let mut harness = harness;
    harness.shutdown().await;
}

#[tokio::test]
async fn the_projection_replay_recovers_offered_cards() {
    let harness = harness().await;
    let card_id = offer_card(&harness.agent, proposal_fields());
    let view = harness.service.view(&harness.agent);
    let proposal = view.proposals.get(&card_id).expect("recovered proposal");
    assert_eq!(proposal.action, ACTION);
    assert_eq!(proposal.title, "Counter");
    assert_eq!(
        proposal.details.get("value").and_then(Value::as_str),
        Some("a")
    );
    let mut harness = harness;
    harness.shutdown().await;
}

#[tokio::test]
async fn an_unknown_card_and_an_unknown_verb_are_refused() {
    let harness = harness().await;
    assert_eq!(
        serde_json::to_value(
            harness
                .service
                .act(harness.agent.clone(), "missing", "start", None)
                .await
        )
        .unwrap(),
        json!({"status": "refused", "reason": "unknown"})
    );
    let card_id = offer_card(&harness.agent, proposal_fields());
    assert_eq!(
        serde_json::to_value(
            harness
                .service
                .act(harness.agent.clone(), &card_id, "nope", None)
                .await
        )
        .unwrap(),
        json!({"status": "refused", "reason": "unavailable"})
    );
    let mut harness = harness;
    harness.shutdown().await;
}

#[tokio::test]
async fn a_known_verb_reaches_the_kind_and_records_nothing_by_itself() {
    let harness = harness().await;
    let card_id = offer_card(&harness.agent, proposal_fields());
    let result = harness
        .service
        .act(harness.agent.clone(), &card_id, "start", None)
        .await;
    assert_eq!(harness.acted.lock().unwrap().as_slice(), ["start"]);
    assert!(matches!(result, ActionCardResult::Settled { .. }));
    assert!(
        harness.service.view(&harness.agent).decisions.get(&card_id).is_none(),
        "a kind records its own decision through the service"
    );
    let mut harness = harness;
    harness.shutdown().await;
}

#[tokio::test]
async fn dismiss_records_the_decision_with_the_kinds_fields() {
    let harness = harness().await;
    let card_id = offer_card(&harness.agent, proposal_fields());
    let result = harness
        .service
        .act(harness.agent.clone(), &card_id, DISMISS, None)
        .await;
    let ActionCardResult::Settled { decision } = result else {
        panic!("dismiss settles: {result:?}");
    };
    assert_eq!(decision.phase, "dismissed");
    assert_eq!(
        decision.data.as_ref().and_then(|data| data.get("value")),
        Some(&Value::String("dismissed".into()))
    );
    let recorded = harness
        .service
        .view(&harness.agent)
        .decisions
        .get(&card_id)
        .cloned()
        .expect("recorded decision");
    assert_eq!(recorded.phase, "dismissed");
    // Dismissing a settled card returns the decision already in effect.
    let again = harness
        .service
        .act(harness.agent.clone(), &card_id, DISMISS, None)
        .await;
    assert_eq!(
        serde_json::to_value(again).unwrap(),
        serde_json::to_value(ActionCardResult::Settled { decision: recorded }).unwrap()
    );
    let mut harness = harness;
    harness.shutdown().await;
}

#[tokio::test]
async fn recording_for_an_unregistered_action_fails_with_the_oracle_message() {
    let harness = harness().await;
    let error = harness
        .service
        .record(
            &harness.agent,
            &ActionCardDecision {
                card_id: crate::units::u011a::types::ActionCardId::new("card"),
                action: "other".into(),
                phase: "started".into(),
                data: None,
            },
        )
        .unwrap_err();
    assert_eq!(
        error,
        "action-cards: cannot record a decision for unregistered action \"other\""
    );
    let mut harness = harness;
    harness.shutdown().await;
}

#[tokio::test]
async fn a_write_verb_is_refused_under_a_read_only_sandbox() {
    let harness = harness().await;
    let card_id = offer_card(&harness.agent, proposal_fields());
    harness
        .agent
        .append_event("sandbox/mode", json!({"mode": "read-only"}))
        .expect("recorded mode");
    assert_eq!(
        serde_json::to_value(
            harness
                .service
                .act(harness.agent.clone(), &card_id, "write", None)
                .await
        )
        .unwrap(),
        json!({"status": "refused", "reason": "read-only"})
    );
    // A verb that does not write is unaffected.
    let result = harness
        .service
        .act(harness.agent.clone(), &card_id, "start", None)
        .await;
    assert!(matches!(result, ActionCardResult::Settled { .. }));
    let mut harness = harness;
    harness.shutdown().await;
}

#[tokio::test]
async fn a_card_of_a_session_that_is_not_a_live_root_is_refused() {
    let harness = harness().await;
    let detached = agent("cards-detached");
    offer_card(&detached, proposal_fields());
    assert_eq!(
        serde_json::to_value(
            harness
                .service
                .act(detached, "card-1", DISMISS, None)
                .await
        )
        .unwrap(),
        json!({"status": "refused", "reason": "not-live-root"})
    );
    let mut harness = harness;
    harness.shutdown().await;
}

#[tokio::test]
async fn the_status_notice_reports_pending_decisions_until_delivered() {
    let harness = harness().await;
    assert!(harness.service.status_notice(&harness.agent).is_none());
    let card_id = offer_card(&harness.agent, proposal_fields());
    harness
        .service
        .act(harness.agent.clone(), &card_id, DISMISS, None)
        .await;
    let (through, text) = harness
        .service
        .status_notice(&harness.agent)
        .expect("pending decision");
    let preamble = "Latest status of action cards from user actions and background work. \
These are status facts, not a request to start or retry work. Use these receipts instead of the earlier proposal when describing progress.";
    let closing = "Continue with the user’s current request.";
    assert_eq!(
        text,
        format!(
            "{preamble} The counter is running. {closing}\n{}",
            serde_json::to_string(&json!([{"action": ACTION, "title": "Counter", "phase": "dismissed", "data": {"value": "dismissed"}}]))
                .unwrap()
        )
    );
    // Delivering the notice retires the reported decision.
    let message = ActionCardsService::status_message(&harness.agent, through, &text);
    harness.agent.inject(message).expect("queued notice");
    append_status_notice(&harness.agent, through, &text).expect("delivered notice");
    assert!(harness.service.status_notice(&harness.agent).is_none());
    let mut harness = harness;
    harness.shutdown().await;
}

#[tokio::test]
async fn disposal_refuses_new_actions() {
    let mut harness = harness().await;
    let card_id = offer_card(&harness.agent, proposal_fields());
    harness.shutdown().await;
    assert_eq!(
        serde_json::to_value(
            harness
                .service
                .act(harness.agent.clone(), &card_id, "start", None)
                .await
        )
        .unwrap(),
        json!({"status": "refused", "reason": "closing"})
    );
}

#[tokio::test]
async fn duplicate_kind_registration_fails_with_the_oracle_message() {
    let harness = harness().await;
    let error = harness
        .service
        .register(Arc::new(TestKind {
            acted: Arc::default(),
        }))
        .err()
        .expect("duplicate action");
    assert_eq!(
        error,
        "action-cards: action \"test_action\" is already registered"
    );
    let mut harness = harness;
    harness.shutdown().await;
    // The log vocabulary the notice uses stays the projection's.
    assert_eq!(status_source_kind(), "action-cards");
    assert_eq!(
        status_user_message_event(3, "text")["source"]["through"],
        json!(3)
    );
}
