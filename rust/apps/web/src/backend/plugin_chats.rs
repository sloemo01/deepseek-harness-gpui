//! Chats a plugin ends: `sessions.liveEntryFor(…).detach()` lets go of one, as
//! a plugin that deletes chats does before it removes their files, and
//! `ctx.parallel('workspace/session-stop', …)` stops the work of one, and
//! `workspaceRegistry.deleteSession(…)` deletes one for good.
use std::sync::Weak;
use std::time::Duration;

use super::archive_admission::ArchiveAdmission;
use super::*;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsHostServiceHandler};

/// How long a turn that runs in a detached chat gets to end.
const STOP_GRACE: Duration = Duration::from_secs(5);

struct Handler(Weak<BrowserBackend>);

/// Answer the plugin worker's `chats/*` calls.
pub(super) fn connect(backend: &Arc<BrowserBackend>, services: &dsh_cordis::WeakServices) {
    if let Some(bridge) = services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) {
        bridge.bridge().add_host_service_handler(Arc::new(Handler(Arc::downgrade(backend))));
    }
}

#[async_trait::async_trait]
impl JsHostServiceHandler for Handler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(request) = service.strip_prefix("chats/") else {
            return Ok(None);
        };
        let Some(backend) = self.0.upgrade() else {
            return Ok(None);
        };
        let id = params["id"].as_str().ok_or("a chat request names its chat")?;
        match request {
            "delete" => {
                // The refusals cross as data: plugins tell them apart by name.
                return Ok(Some(match backend.delete_for_plugin(id).await {
                    Ok(ids) => json!({ "sessionIds": ids }),
                    Err(refusal) => json!({ "error": { "name": refusal.name, "message": refusal.message } }),
                }));
            }
            "detach" => backend.detach_chat(id).await,
            "stop" => {
                ArchiveAdmission::stop_running(&backend, id).await;
                backend.stop_scheduled_tasks(id).await;
            }
            _ => return Ok(None),
        }
        Ok(Some(Value::Null))
    }
}

impl BrowserBackend {
    /// Close `id` here and in the windows. What is stored of it stays.
    async fn detach_chat(&self, id: &str) {
        let _claim = self.session_agents.hold_claim(id).await;
        let session = CoreSessionId::from(id);
        if let Some(agent) = self.agent_host.live_registry().get(&session) {
            if !agent.is_settled() {
                let _ = agent.cancel(dsh_core_agent::CancelCause::Disposed, false);
                if tokio::time::timeout(STOP_GRACE, agent.when_idle()).await.is_err() {
                    tracing::warn!("chat \"{id}\" did not stop before a plugin's detach closed it");
                }
            }
            if let Err(error) = self.runtime.flush_session(&agent.session()).await {
                tracing::warn!("saving chat \"{id}\" before a plugin's detach failed: {error}");
            }
        }
        self.close_chats(&[session]).await;
        if let Err(error) = self.emit_host_event("api-session/removed", vec![json!(id)]) {
            tracing::warn!("api-session/removed listener failed: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_chat_a_plugin_detaches_is_closed_and_can_be_opened_again() {
        let (backend, id, root) = super::super::tests::backend_with_session().await;
        let handler = Handler(Arc::downgrade(&backend));
        let live = |id: &str| backend.agent_host.live_registry().get(&CoreSessionId::from(id)).is_some();
        backend.session_agents.resolve_agent(&id).await.unwrap();
        assert!(live(&id));
        let before = backend.read_session(&id).await.unwrap().1.len();

        assert_eq!(handler.call("chats/detach", json!({ "id": id })).await, Ok(Some(Value::Null)));
        assert!(!live(&id));
        assert_eq!(backend.read_session(&id).await.unwrap().1.len(), before, "nothing is written to its log");
        assert_eq!(handler.call("chats/detach", json!({ "id": id })).await, Ok(Some(Value::Null)), "again");
        assert_eq!(handler.call("sessions/flush", json!({ "id": id })).await, Ok(None), "another owner's call");
        let _ = std::fs::remove_dir_all(root);
    }
}
