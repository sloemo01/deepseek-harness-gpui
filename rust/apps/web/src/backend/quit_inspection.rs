//! What quitting DSH now would interrupt, which the Mac window asks before it quits.
use std::time::Duration;

use dsh_schedule_schedule::units::u024c::types::ScheduleStatus;

use super::*;

/// The plugins' scheduler gets less time than the window waits for the whole
/// answer, so a slow one can't make a running chat quit without a question.
const PLUGIN_SCHEDULE_DEADLINE: Duration = Duration::from_millis(700);

pub(super) fn register(dispatcher: &mut TypertGatewayDispatcher, backend: &Arc<BrowserBackend>) {
    let backend = backend.clone();
    register_unary(dispatcher, "desktop", "quitInspection", vec![], {
        Arc::new(move |_args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                require_owner(&invocation, "Quit inspection")?;
                Ok(backend.quit_inspection().await)
            })
        })
    });
}

impl BrowserBackend {
    async fn quit_inspection(&self) -> Value {
        json!({
            "activeTasks": self.has_active_work().await,
            "scheduledTasks": self.has_scheduled_work().await,
        })
    }

    /// A turn or compaction, a queued message, a job or a terminal command.
    /// Subagents are agents of their own.
    async fn has_active_work(&self) -> bool {
        let agents = self.agent_host.live_registry().list();
        let chat_works = agents.iter().any(|agent| {
            #[cfg(unix)]
            if self
                .claude_chats
                .as_ref()
                .is_some_and(|chats| chats.works(agent.id().as_str()))
            {
                return true;
            }
            !agent.is_settled() || agent.inbox_state().has_pending()
        });
        // The empty name lists the jobs that belong to no chat.
        chat_works
            || self.has_running_jobs("")
            || agents
                .iter()
                .any(|agent| self.has_running_jobs(agent.id().as_str()))
            || self.terminals.any_busy().await
    }

    /// Whether a task would come due again, which it can't while DSH is closed.
    async fn has_scheduled_work(&self) -> bool {
        if self.owns_scheduled_tasks() {
            return self
                .schedule
                .catalog()
                .iter()
                .any(|task| task.status == ScheduleStatus::Active);
        }
        let catalog = self.ask_schedule_row("catalog", Vec::new());
        match tokio::time::timeout(PLUGIN_SCHEDULE_DEADLINE, catalog).await {
            Ok(Ok(tasks)) => tasks
                .as_array()
                .into_iter()
                .flatten()
                .any(|task| task["status"] == "active"),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::backend_with_session;
    use super::*;
    use dsh_api_gateway::units::u001::types::{CancelToken, InvokeRemoteRequest, PeerScope};
    use dsh_schedule_schedule::units::u024c::types::{
        AtInput, ScheduleCreateRequest, ScheduleTargetRequest, ScheduleTiming,
    };

    async fn ask(backend: &Arc<BrowserBackend>) -> Value {
        compose_dispatcher_with_backend(backend.clone())
            .invoke(InvokeRemoteRequest {
                namespace: "desktop".into(),
                method: "quitInspection".into(),
                args: Default::default(),
                uplink_window: None,
                peer: PeerScope::owner(),
                signal: None,
            })
            .await
            .expect("quit inspection")
    }

    #[tokio::test]
    async fn quitting_is_asked_about_for_queued_messages_and_tasks_to_come() {
        let (backend, session_id, root) = backend_with_session().await;
        assert_eq!(
            ask(&backend).await,
            json!({ "activeTasks": false, "scheduledTasks": false })
        );

        let mut stream = backend
            .session_follow_stream(SessionFollowRequest {
                address: SessionAddress::Session {
                    session_id: dsh_api_session_controller::units::u003::SessionId(session_id.clone()),
                },
                max_messages: None,
                turn_window: None,
                activate: Some(true),
                assistant_stream: None,
                max_bytes: None,
                after_seq: None,
                compact_durable_streams: None,
            })
            .await
            .expect("follow stream");
        stream
            .next()
            .await
            .expect("snapshot frame")
            .expect("frame ok");
        let agent = backend
            .agent_host
            .live_registry()
            .get(&CoreSessionId::from(session_id.as_str()))
            .expect("loaded");
        agent
            .inbox_append(
                dsh_core_agent::InboxTarget::NextTurn,
                dsh_core_agent::UserMessage::new_text("later", "user"),
            )
            .expect("queued");
        assert_eq!(
            ask(&backend).await,
            json!({ "activeTasks": true, "scheduledTasks": false })
        );

        let request = ScheduleCreateRequest {
            title: "Later".to_owned(),
            prompt: "Prompt".to_owned(),
            timing: ScheduleTiming::At {
                at: AtInput::Instant("2099-01-01T00:00:00.000Z".to_owned()),
            },
            target: Some(ScheduleTargetRequest::Session { session_id }),
        };
        backend
            .schedule_endpoints()
            .create(
                request,
                crate::schedule::schedule_cancellation(&CancelToken::new()),
            )
            .await
            .expect("create task");
        assert_eq!(
            ask(&backend).await,
            json!({ "activeTasks": true, "scheduledTasks": true })
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
