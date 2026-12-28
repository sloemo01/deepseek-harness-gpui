//! `agent.runMaintenance` for worker plugins: the host owns each claim of an
//! agent's idle phase and the worker releases it when its job settles.
//!
//! A message that enters an idle agent's next turn is offered to the plugins
//! that listen to `agent/inbox/inserted` before its turn starts, as in rc.3,
//! where that event runs inside the delivery. A plugin that claims the agent
//! from its listener holds the turn until its job settles. The worker offers a
//! message of its own itself, because it waits for the delivery.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsh_cordis::js_bridge::{JsBridge, NodeJsBridge};
use dsh_core_agent::{Agent, CancelCause, LiveAgentRegistry, Maintenance, UserMessage};
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::tokio::{self, sync::watch};

/// The longest a message waits for the listeners' synchronous part.
const OFFER_TIMEOUT: Duration = Duration::from_secs(3);

struct Claim {
    maintenance: Maintenance,
    /// False while the host offers the claim and no plugin has taken it.
    taken: bool,
    /// Closes when the claim ends, which releases the cancellation watcher.
    ended: watch::Sender<()>,
}

impl Claim {
    fn new(maintenance: Maintenance, taken: bool) -> Self {
        Self {
            maintenance,
            taken,
            ended: watch::channel(()).0,
        }
    }
}

thread_local! {
    /// Set while the worker waits for the message it sends; receives the facts
    /// of the offer it makes itself.
    static OWN_MESSAGE: std::cell::RefCell<Option<Value>> = const { std::cell::RefCell::new(None) };
}

/// Deliver a message of the worker, which waits. Answers with the offer it has
/// to make to its listeners before [`settle_offer`].
pub(super) fn deliver_own<E>(deliver: impl FnOnce() -> Result<(), E>) -> Result<Value, E> {
    OWN_MESSAGE.set(Some(Value::Null));
    let delivered = deliver();
    let offer = OWN_MESSAGE.take().unwrap_or_default();
    // The worker hears of a refused message only as an error.
    if delivered.is_err() && let Some(id) = offer["agentId"].as_str() {
        settle_offer(id);
    }
    delivered.map(|()| offer)
}

/// End an offer. A message no plugin holds starts its turn.
pub(super) fn settle_offer(id: &str) {
    let declined = with_claims(|claims| {
        claims
            .get(id)
            .is_some_and(|claim| !claim.taken)
            .then(|| claims.remove(id))
    });
    drop(declined);
}

static CLAIMS: Mutex<Option<HashMap<String, Claim>>> = Mutex::new(None);

fn with_claims<T>(read: impl FnOnce(&mut HashMap<String, Claim>) -> T) -> T {
    read(
        CLAIMS
            .lock()
            .expect("plugin maintenance poisoned")
            .get_or_insert_default(),
    )
}

/// Offer an entering message to the listening plugins before its turn starts.
/// Returns false when nothing listens, the message opens no turn, or the agent
/// is busy; the caller then sends `facts` as a plain event.
pub(super) fn offer(
    bridge: &Arc<NodeJsBridge>,
    agent: &Agent,
    message: &UserMessage,
    facts: impl FnOnce() -> Value,
) -> bool {
    if !bridge.listens_to("agent/inbox/inserted")
        || !agent
            .inbox_state()
            .next_turn
            .iter()
            .any(|queued| queued.id() == message.id())
    {
        return false;
    }
    let Ok(maintenance) = agent.begin_maintenance() else {
        return false;
    };
    let id = agent.id().to_string();
    with_claims(|claims| claims.insert(id.clone(), Claim::new(maintenance, false)));
    let facts = facts();
    if OWN_MESSAGE.with_borrow(Option::is_some) {
        OWN_MESSAGE.set(Some(facts));
        return true;
    }
    let bridge = bridge.clone();
    tokio::spawn(async move {
        let offered = bridge
            .call_worker_function(
                "agent/inbox/inserted",
                vec![facts.clone()],
                Some(OFFER_TIMEOUT),
            )
            .await;
        if let Err((message, code)) = offered {
            eprintln!(
                "[plugins] session \"{id}\": a message was not offered to plugins: {message} {}",
                code.unwrap_or_default()
            );
            // A stopped worker starts for the event itself.
            bridge.push_event("agents/inbox", facts).await;
        }
        settle_offer(&id);
    });
    true
}

/// Claim an agent for a plugin's job, synchronously.
pub(super) fn begin(agents: &LiveAgentRegistry, id: &str) -> Result<Value, String> {
    let agent = agents
        .get(&dsh_core::ids::SessionId::from(id.to_owned()))
        .filter(|agent| !agent.is_disposed())
        .ok_or_else(|| "agent maintenance requires a live agent".to_owned())?;
    with_claims(|claims| {
        if let Some(claim) = claims.get_mut(id).filter(|claim| !claim.taken) {
            claim.taken = true;
            return Ok(Value::Null);
        }
        let maintenance = agent
            .begin_maintenance()
            .map_err(|error| error.to_string())?;
        claims.insert(id.to_owned(), Claim::new(maintenance, true));
        Ok(Value::Null)
    })
}

/// Resolve with the cause once the claim is cancelled, or null once it ends.
pub(super) async fn cancelled(id: &str) -> Value {
    let Some((signal, mut ended)) = with_claims(|claims| {
        claims
            .get(id)
            .map(|claim| (claim.maintenance.signal(), claim.ended.subscribe()))
    }) else {
        return Value::Null;
    };
    tokio::select! {
        cause = signal.cancelled() => match cause {
            CancelCause::User => json!({ "kind": "user" }),
            CancelCause::Parent => json!({ "kind": "parent" }),
            CancelCause::Disposed => json!({ "kind": "disposed" }),
            CancelCause::Hook { reason } => json!({ "kind": "hook", "reason": reason }),
        },
        _ = ended.changed() => Value::Null,
    }
}

/// Release the claim of a settled job; a message that waited starts its turn.
pub(super) fn end(id: &str) {
    let ended = with_claims(|claims| claims.remove(id));
    drop(ended);
}

/// Release every claim of a worker that is gone.
pub(super) fn release_all() {
    let claims = CLAIMS.lock().expect("plugin maintenance poisoned").take();
    drop(claims);
}
