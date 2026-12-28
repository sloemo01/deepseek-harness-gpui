//! Cordis plugin binding for the action-card host service.
//!
//! Port of `packages/interaction/action-cards/src/index.ts`: the row provides
//! `actionCards`, the kind registry other rows register through, and owns the
//! user-action checks. The `actionCards` Session projection (state version 4)
//! and the `action-card` fence fold are already hosted natively by
//! `dsh-session-session-projection`'s ready units, so this plugin reads the
//! projection instead of registering a second copy of it.
//!
//! Native seams. `act`, `record`, `view` and the kind registry are complete:
//! they run against a live Agent, the live projection state, `sandboxPolicy`
//! and `remoteAccess`. The oracle's `agent/pre-step` notice is exposed as
//! [`ActionCardsService::status_notice`]: the native turn chain has no
//! plugin-facing pre-step hook, so whoever owns that chain must ask for the
//! notice at pre-step and deliver it.

use std::sync::Arc;

use dsh_api_remote_access::units::u009a::{Principal, RemoteAccessResource, RemoteAccessService};
use dsh_core_agent::live::{LiveAgentRegistry, UserMessage};
use dsh_core_agent::Agent;
use dsh_core_session::units::u023a::SessionEventInput;
use dsh_core_session::EventEnvelope;
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_prelude::anyhow::{self, anyhow};
use dsh_prelude::serde_json::{self, Value};
use dsh_prelude::{async_trait, tracing};
use dsh_sandbox_sandbox::units::u110b::SandboxMode;

use crate::units::u011a::projection::{
    ActionCardState, CardContentBlock, CardSessionEvent, fold,
};
use crate::units::u011a::service::{ActionCardKind, ActionCardRegistration, ActionCards, CardAgent};
use crate::units::u011a::types::{
    ActionCardDecision, ActionCardFields, ActionCardProposal, ActionCardResult, ActionCardView,
};

/// The service this row publishes.
pub const ACTION_CARDS_SERVICE: &str = "actionCards";

/// Projection key of the card state the host already registers.
pub const PROJECTION_KEY: &str = "actionCards";

/// Services the row requires. The oracle also injects `sessionProjections`,
/// but the Host's ready units already own the `actionCards` projection unit, so
/// this plugin reads card state by replaying the same fold over the Session log
/// instead of depending back on the projection crate (which folds these units).
/// `sandboxPolicy` and `remoteAccess` stay late-bound, as in the oracle.
pub const REQUIRED_SERVICES: [&str; 1] = ["agents"];

/// Cordis plugin name used by loader diagnostics.
pub const PLUGIN_NAME: &str = "action-cards";

/// Late-bound handle to the deployment's sandbox-mode resolution.
///
/// The oracle reads `ctx.sandboxPolicy.resolve({ session }).mode`. The policy
/// service's crate depends on the projection crate that folds these cards, so
/// this row cannot name that service; a Host that has it provides this handle
/// and every check goes through it. Without one the plugin replays the same
/// `sandbox/mode` projection the service itself reads.
pub const SANDBOX_MODE_SOURCE_SERVICE: &str = "sandboxModeSource";

/// The Session's effective sandbox mode.
pub trait SandboxModeSource: Send + Sync {
    /// The mode a write from this Session would run under.
    fn session_mode(&self, agent: &Arc<Agent>) -> Option<SandboxMode>;
}

/// Service-shaped [`SandboxModeSource`] the plugin resolves late.
pub struct SandboxModeSourceService(pub Arc<dyn SandboxModeSource>);

/// The user switch for the skills that offer cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// List the skills that kinds register through `skillProvider` in later
    /// skill catalogs. Off, those skills can be neither listed nor loaded,
    /// while a card block the model still writes becomes a card.
    pub enabled: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { enabled: true }
    }
}

impl Config {
    /// Decode the row's config payload; `enabled` defaults to true.
    ///
    /// # Errors
    /// Fails when `enabled` is present and not a boolean.
    pub fn from_value(value: &Value) -> anyhow::Result<Self> {
        let Some(object) = value.as_object() else {
            return Ok(Self::default());
        };
        Ok(Self {
            enabled: match object.get("enabled") {
                None => true,
                Some(Value::Bool(enabled)) => *enabled,
                Some(other) => {
                    return Err(anyhow!(
                        "{PLUGIN_NAME}: `enabled` must be a boolean, got {other}"
                    ));
                }
            },
        })
    }
}

/// The published card service.
pub struct ActionCardsService {
    cards: Arc<ActionCards>,
    services: WeakServices,
    enabled: bool,
}

impl ActionCardsService {
    /// Register one action kind for the caller's lifetime.
    ///
    /// # Errors
    /// Fails when another kind already registered the same action.
    pub fn register(
        &self,
        kind: Arc<dyn ActionCardKind>,
    ) -> Result<ActionCardRegistration, String> {
        self.cards.register_owned(kind)
    }

    /// Whether card-kind skills are listed.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Record a card decision in the Session log.
    ///
    /// # Errors
    /// Fails when no kind ever registered the decision's action.
    pub fn record(
        &self,
        agent: &Arc<Agent>,
        decision: &ActionCardDecision,
    ) -> Result<(), String> {
        self.cards.record(&self.card_agent(agent.clone(), None), decision)
    }

    /// Apply a user action to a logged card.
    pub async fn act(
        &self,
        agent: Arc<Agent>,
        card_id: &str,
        verb: &str,
        payload: Option<ActionCardFields>,
    ) -> ActionCardResult {
        self.act_for(None, agent, card_id, verb, payload).await
    }

    /// Apply a user action on behalf of one Remote principal.
    pub async fn act_for(
        &self,
        principal: Option<Principal>,
        agent: Arc<Agent>,
        card_id: &str,
        verb: &str,
        payload: Option<ActionCardFields>,
    ) -> ActionCardResult {
        let card = self.card_agent(agent, principal);
        self.cards.act(card, card_id, verb, payload).await
    }

    /// Read the cards of one Session.
    pub fn view(&self, agent: &Arc<Agent>) -> ActionCardView {
        self.card_state(agent).view
    }

    /// The pending-decision notice a pre-step must prepend, as
    /// `(through, text)`: `through` is the newest reported decision's seq, which
    /// the delivered message's source must carry to retire it.
    pub fn status_notice(&self, agent: &Arc<Agent>) -> Option<(u64, String)> {
        crate::units::u011a::service::status_notice(&self.card_state(agent), &self.cards.kinds_snapshot())
    }

    /// Build the message a pre-step delivers for [`Self::status_notice`].
    pub fn status_message(agent: &Arc<Agent>, through: u64, text: &str) -> UserMessage {
        let mut message = UserMessage::new_text(text, "action-cards");
        if let Some(object) = message.as_value().as_object().cloned() {
            let mut value = Value::Object(object);
            if let Some(source) = value.get_mut("source").and_then(Value::as_object_mut) {
                source.insert("through".into(), through.into());
                source.insert("form".into(), "notice".into());
                source.insert("summary".into(), "Action card status updated".into());
            }
            if let Ok(canonical) = UserMessage::from_value(value) {
                message = canonical;
            }
        }
        let _ = agent;
        message
    }

    /// The live card state of one Session.
    ///
    /// Replays the owning projection's fold over the Session log: the Host's
    /// `actionCards` unit folds these same events, so both reads agree.
    pub fn card_state(&self, agent: &Arc<Agent>) -> ActionCardState {
        card_state_of(agent)
    }

    fn card_agent(
        &self,
        agent: Arc<Agent>,
        principal: Option<Principal>,
    ) -> Arc<dyn CardAgent> {
        Arc::new(LiveCardAgent {
            id: agent.session().id().to_string(),
            agent,
            services: self.services.clone(),
            principal,
        })
    }
}

/// One live Agent seen through the four facts a card action reads.
struct LiveCardAgent {
    id: String,
    agent: Arc<Agent>,
    services: WeakServices,
    principal: Option<Principal>,
}

impl CardAgent for LiveCardAgent {
    fn id(&self) -> &str {
        &self.id
    }

    fn is_live_root(&self) -> bool {
        if self.agent.is_subagent() {
            return false;
        }
        self.services
            .get::<LiveAgentRegistry>("agents")
            .and_then(|agents| agents.get(&self.agent.session().id()))
            .is_some_and(|live| Arc::ptr_eq(&live, &self.agent))
    }

    fn append_decision(&self, decision: &ActionCardDecision) {
        let Ok(data) = serde_json::to_value(decision) else {
            tracing::warn!("{PLUGIN_NAME}: undecodable card decision");
            return;
        };
        if let Err(error) = self.agent.append_event(
            "action-cards/decision",
            data,
        ) {
            tracing::warn!("{PLUGIN_NAME}: cannot record a card decision: {error}");
        }
    }

    fn card_state(&self) -> ActionCardState {
        card_state_of(&self.agent)
    }

    fn sandbox_read_only(&self) -> bool {
        self.services
            .get::<SandboxModeSourceService>(SANDBOX_MODE_SOURCE_SERVICE)
            .and_then(|source| (source.0).session_mode(&self.agent))
            .or_else(|| projected_sandbox_mode(&self.agent))
            == Some(SandboxMode::ReadOnly)
    }

    fn allows_global_remote_access(&self) -> bool {
        match self.services.get::<RemoteAccessService>("remoteAccess") {
            Some(access) => access.allows(
                self.principal.as_ref(),
                "global",
                &RemoteAccessResource::global(),
            ),
            None => true,
        }
    }
}

/// Fold one Session log into the card state the projection publishes.
/// The newest recorded `sandbox/mode` for one Session, as the policy service's
/// `sandboxMode` projection resolves it.
fn projected_sandbox_mode(agent: &Arc<Agent>) -> Option<SandboxMode> {
    agent.events().iter().rev().find_map(|event| {
        if event.kind != "sandbox/mode" {
            return None;
        }
        event
            .data
            .get("mode")
            .and_then(Value::as_str)
            .and_then(|mode| mode.parse().ok())
    })
}

fn card_state_of(agent: &Arc<Agent>) -> ActionCardState {
    let mut state = ActionCardState::init(
        agent.inherited_event_count().get(),
        agent.is_subagent(),
    );
    for event in agent.events() {
        state = fold_event(state, &event);
    }
    state
}

fn fold_event(state: ActionCardState, event: &EventEnvelope) -> ActionCardState {
    fold(&[card_session_event(event)], state)
}

/// The event vocabulary the card fold reads, adapted from the durable envelope
/// exactly as the Host's projection unit adapts it.
fn card_session_event(event: &EventEnvelope) -> CardSessionEvent {
    let seq = event.seq.get();
    match event.kind.as_str() {
        "user/message" => {
            let source = event.data.get("source");
            CardSessionEvent::UserMessage {
                seq,
                source_kind: source
                    .and_then(|source| source.get("kind"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                action_card_through: source
                    .and_then(|source| source.get("through"))
                    .and_then(Value::as_u64),
            }
        }
        "assistant/message" => {
            let message = event.data.get("message").cloned().unwrap_or(Value::Null);
            CardSessionEvent::AssistantMessage {
                seq,
                turn: event.data.get("turn").and_then(Value::as_u64).unwrap_or(0),
                interrupted: event
                    .data
                    .get("interrupted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                message_id: message
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                content: card_content_blocks(&message),
            }
        }
        "action-cards/decision" => CardSessionEvent::Decision {
            seq,
            data: event.data.clone().into(),
        },
        kind if kind.starts_with("plugin:") => CardSessionEvent::PluginRecord {
            seq,
            record_type: kind.to_owned(),
            data: event.data.clone().into(),
        },
        _ => CardSessionEvent::Other { seq },
    }
}

fn card_content_blocks(message: &Value) -> Vec<CardContentBlock> {
    message
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .map(|block| match block.get("type").and_then(Value::as_str) {
                    Some("text") => CardContentBlock::Text(
                        block
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                    ),
                    _ => CardContentBlock::NonText,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The card service row.
pub struct ActionCardsPlugin {
    enabled: bool,
}

impl ActionCardsPlugin {
    /// Build the plugin from a decoded [`Config`].
    pub fn new(config: &Config) -> Self {
        Self {
            enabled: config.enabled,
        }
    }

    /// Parse the row's config payload and build the plugin.
    ///
    /// # Errors
    /// Returns [`Config::from_value`]'s failure.
    pub fn from_value(config: &Value) -> anyhow::Result<Self> {
        Ok(Self::new(&Config::from_value(config)?))
    }
}

impl Default for ActionCardsPlugin {
    fn default() -> Self {
        Self::new(&Config::default())
    }
}

#[async_trait]
impl Plugin for ActionCardsPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        for key in REQUIRED_SERVICES {
            if !ctx.has(key) {
                return Err(anyhow!("{PLUGIN_NAME} requires injected service {key}"));
            }
        }
        let cancellation = ctx.cancellation();
        let cards = Arc::new(ActionCards::new(move || cancellation.is_cancelled()));
        let service = Arc::new(ActionCardsService {
            cards: cards.clone(),
            services: ctx.weak_services(),
            enabled: self.enabled,
        });
        ctx.provide(ACTION_CARDS_SERVICE, service)?;
        // The row's drain effect: refuse new work while in-flight actions settle.
        ctx.effect(move || async move {
            cards.begin_close();
        })?;
        Ok(())
    }
}

/// Outcome of one status-notice delivery, for the pre-step owner's bookkeeping.
pub fn status_source_kind() -> &'static str {
    "action-cards"
}

/// The `action-cards/decision` payload for one decision, as recorded.
pub fn decision_event_data(decision: &ActionCardDecision) -> Option<Value> {
    serde_json::to_value(decision).ok()
}

/// Proposal lookup shared by callers that render one card.
pub fn proposal_of<'a>(
    state: &'a ActionCardState,
    card_id: &str,
) -> Option<&'a ActionCardProposal> {
    state.view.proposals.get(card_id)
}

/// A `user/message` payload carrying a status notice; the projection retires
/// the reported decisions when it folds this event.
pub fn status_user_message_event(through: u64, text: &str) -> Value {
    serde_json::json!({
        "id": dsh_prelude::uuid::Uuid::new_v4().to_string(),
        "role": "user",
        "content": [{ "type": "text", "text": text }],
        "source": { "kind": status_source_kind(), "through": through, "form": "notice", "summary": "Action card status updated" },
    })
}

/// Append one status notice to the Session log. Returns the recorded event.
///
/// # Errors
/// Fails when the Session rejects the event.
pub fn append_status_notice(
    agent: &Arc<Agent>,
    through: u64,
    text: &str,
) -> Result<(), String> {
    agent
        .session()
        .append(SessionEventInput {
            kind: "user/message".into(),
            data: status_user_message_event(through, text),
            surface_op: Some(serde_json::json!("append")),
            source_event_seqs: None,
            ignorable: None,
            time: None,
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests;
