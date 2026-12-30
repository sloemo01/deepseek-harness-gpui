//! `agent/paused` and `agent/resumed`: tells the plugins that a chat waits for
//! an approval or an answer, and that it goes on.

use std::future::Future;
use std::sync::Arc;

use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::{JsBridge, NodeJsBridge};
use dsh_core_agent::Agent;
use dsh_interaction_user_approval::units::u009c::{ApprovalService, WaitEnd};
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::{tokio, tokio::sync::mpsc, uuid};

const PAUSED: &str = "agent/paused";
const RESUMED: &str = "agent/resumed";

/// Send every wait of `approval` to the plugins that listen. One queue keeps
/// the two events of a wait in order, and nothing waits for the listeners.
pub(super) fn tell_plugins(bridge: &Arc<NodeJsBridge>, approval: &ApprovalService) {
    let (queue, mut events) = mpsc::unbounded_channel::<(&'static str, String, Value)>();
    let target = Arc::downgrade(bridge);
    tokio::spawn(async move {
        while let Some((name, chat, item)) = events.recv().await {
            let Some(bridge) = target.upgrade() else {
                return;
            };
            bridge
                .push_event(
                    "host/event",
                    json!({ "name": name, "agentId": chat, "items": [item] }),
                )
                .await;
        }
    });
    let listeners = Arc::downgrade(bridge);
    approval.set_wait_listener(Arc::new(move |chat: &str| -> WaitEnd {
        let id = uuid::Uuid::new_v4().to_string();
        let listens = |name| {
            listeners
                .upgrade()
                .is_some_and(|bridge| bridge.listens_to(name))
        };
        if listens(PAUSED) {
            let _ = queue.send((PAUSED, chat.to_owned(), json!({ "id": id })));
        }
        let (queue, listeners, chat) = (queue.clone(), listeners.clone(), chat.to_owned());
        Box::new(move |cancelled| {
            if listeners
                .upgrade()
                .is_some_and(|bridge| bridge.listens_to(RESUMED))
            {
                let mut item = json!({ "id": id });
                if cancelled {
                    item["cancelled"] = true.into();
                }
                let _ = queue.send((RESUMED, chat, item));
            }
        })
    }));
}

/// A question that DSH asks the user itself, from `agent`'s chat.
pub(super) async fn while_waiting<T>(
    services: &WeakServices,
    agent: &Agent,
    cancelled: impl Fn() -> bool,
    ask: impl Future<Output = T>,
) -> T {
    // A delegated task has no user to wait for.
    let waiting = (!agent.is_subagent())
        .then(|| services.get::<ApprovalService>("approval"))
        .flatten()
        .and_then(|approval| approval.waiting(Some(agent.id().to_string())));
    let answer = ask.await;
    if let Some(waiting) = waiting {
        waiting.over(cancelled());
    }
    answer
}
