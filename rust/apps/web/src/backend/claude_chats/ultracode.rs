//! Whether Claude plans the work of a chat for many agents. The choice is a
//! record in the chat's log, so a copy of the chat keeps it and other readers
//! of the log skip it. Subagents never have it.

use dsh_core_agent::Agent;
use dsh_core_session::units::u023a::{SessionRuntimeError, append_plugin_record};
use dsh_session_session_projection::units::u038a::{ProjectionEvent, SessionProjection};
use serde_json::{Value, json};

const RECORD: &str = "plugin:claude-agent/ultracode";

fn read(kind: &str, data: &Value) -> Option<bool> {
    (kind == RECORD).then(|| data["enabled"].as_bool())?
}

/// `None` in a chat where nobody chose.
pub fn chosen(agent: &Agent) -> Option<bool> {
    if agent.is_subagent() {
        return None;
    }
    let last = |event: &dsh_core::events::EventEnvelope| read(&event.kind, &event.data);
    agent
        .session()
        .read_events(|events| events.iter().rev().find_map(last))
}

/// Counts from Claude's next step on.
pub fn choose(agent: &Agent, enabled: bool) -> Result<(), SessionRuntimeError> {
    if chosen(agent).unwrap_or_default() == enabled {
        return Ok(());
    }
    append_plugin_record(&agent.session(), RECORD, json!({ "enabled": enabled })).map(drop)
}

/// The choice for the window: `null` when nobody chose.
pub struct UltracodeProjection;

impl SessionProjection for UltracodeProjection {
    fn id(&self) -> &str {
        "claudeUltracode"
    }

    fn version(&self) -> u32 {
        1
    }

    fn initial_state(&self) -> Value {
        Value::Null
    }

    fn apply(&self, state: &Value, event: &ProjectionEvent) -> Value {
        read(&event.kind, &event.data).map_or_else(|| state.clone(), Value::Bool)
    }

    fn validate_state(&self, state: &Value) -> bool {
        state.is_null() || state.is_boolean()
    }

    fn validate_view(&self, view: &Value) -> bool {
        self.validate_state(view)
    }

    fn has_wire_view(&self) -> bool {
        true
    }

    fn wire_view(&self, state: &Value) -> Option<Value> {
        Some(state.clone())
    }

    fn wire_summary(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{compose_dispatcher_with_backend, tests::DesktopProfile};
    use std::sync::Arc;

    #[tokio::test(flavor = "multi_thread")]
    async fn a_choice_stays_with_its_chat_and_reaches_no_subagent() {
        let desktop = DesktopProfile::open().await;
        let dispatcher = compose_dispatcher_with_backend(desktop.backend.clone());
        let chat = desktop.chat().await;
        let id = chat.id().to_string();
        let call = async |service: &str, method: &str, request: Value| {
            let invoked = crate::backend::tests::invoke(&dispatcher, service, method, request);
            invoked.await.unwrap()
        };
        let shown = async || {
            let read = json!({ "request": { "sessionId": id } });
            call("session", "projections", read).await["values"]["claudeUltracode"].clone()
        };
        let choose = async |enabled: bool| {
            let choice = json!({ "sessionId": id, "enabled": enabled });
            call("claude", "setUltracode", choice).await
        };
        assert_eq!((chosen(&chat), shown().await), (None, Value::Null));
        // Off already.
        choose(false).await;
        assert_eq!(chosen(&chat), None);
        choose(true).await;
        assert_eq!((chosen(&chat), shown().await), (Some(true), json!(true)));

        let started = desktop
            .subagents()
            .start_activation(
                chat.clone(),
                json!({ "provider": "fork", "prompt": "Look", "label": "Look" }),
            )
            .await
            .expect("the subagent starts");
        let child = desktop.agent(started["id"].as_str().unwrap());
        assert_eq!(chosen(&child), None);

        // Also after the chat was closed and read from the disk again.
        desktop.backend.close_chats(&[chat.id()]).await;
        let agents = &desktop.backend.session_agents;
        agents.resolve_agent(&id).await.unwrap();
        let chat: Arc<Agent> = desktop.agent(&id);
        assert_eq!(chosen(&chat), Some(true));
        choose(false).await;
        assert_eq!((chosen(&chat), shown().await), (Some(false), json!(false)));
        desktop.close().await;
    }
}
