//! What an archived session still has running: its turn, its subagents, its
//! background jobs, and whatever a plugin answers for `workspace/session-*`
//! (the rc.4 `archive-admission` modules, one provider here).
use std::sync::{Arc, Weak};

use super::*;
use dsh_api_job_controller::units::u008a::JobRegistryFacade as _;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsBridge, JsCompatFacade};
use dsh_core_agent::units::u031b::AgentRuntimeStatus;
use dsh_core_agent::{Agent, CancelCause};
use dsh_workspace_workspace::units::u036b::{
    SessionActivity, SessionActivityItem, WorkspaceActivityProvider,
};

pub(super) struct ArchiveAdmission(pub(super) Weak<BrowserBackend>);

impl ArchiveAdmission {
    fn running_agent(backend: &BrowserBackend, id: &str) -> Option<Arc<Agent>> {
        backend
            .agent_host
            .live_registry()
            .get(&CoreSessionId::from(id))
            .filter(|agent| agent.status() == AgentRuntimeStatus::Running)
    }

    /// The running subagents below `id`, at any depth, with their task labels.
    fn running_children(backend: &BrowserBackend, id: &str) -> Vec<(Arc<Agent>, Option<String>)> {
        let Some(subagents) = backend.settings.subagents() else {
            return Vec::new();
        };
        subagents
            .children_snapshot()
            .into_iter()
            .filter(|link| {
                link.root_id == id
                    || link.parent_id == id
                    || link.ancestors.iter().any(|known| known == id)
            })
            .filter_map(|link| Some((Self::running_agent(backend, &link.child_id)?, link.label)))
            .collect()
    }

    /// Cancel the turn of `id`, end its background jobs and close its subagents.
    pub(super) async fn stop_running(backend: &BrowserBackend, id: &str) {
        if let Some(agent) = Self::running_agent(backend, id) {
            let _ = agent.cancel(CancelCause::User, false);
        }
        if let Some(jobs) = backend.background_jobs.get() {
            for job in jobs.list(id) {
                if !job.status.terminal() {
                    jobs.stop_with_session(id, job.id.as_str());
                }
            }
        }
        if let Some(subagents) = backend.settings.subagents() {
            subagents.dispose_stopped(&[id.to_owned()]).await;
        }
    }

    /// The plugins' own listeners, or `fallback` when none listens.
    async fn ask_plugins(
        &self,
        event: &str,
        session: &WorkspaceSessionId,
        fallback: Value,
    ) -> Result<Value, WorkspaceError> {
        let Some(backend) = self.0.upgrade() else {
            return Ok(fallback);
        };
        backend
            .ask_session_plugins(event, session.as_str(), fallback)
            .await
            .map_err(WorkspaceError::internal)
    }
}

/// What a plugin's `workspace/session-*` listener receives. A stop names a list
/// of chats since 0.4.0-alpha.2; plugins from before read `sessionId`.
fn session_request(event: &str, session: &str) -> Value {
    let mut request = json!({ "sessionId": session });
    if event == "workspace/session-stop" {
        request["sessionIds"] = json!([session]);
    }
    request
}

impl BrowserBackend {
    async fn ask_session_plugins(
        &self,
        event: &str,
        session: &str,
        fallback: Value,
    ) -> Result<Value, String> {
        let Some(worker) = self
            .settings
            .profile_service::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .filter(|worker| worker.bridge().listens_to(event))
        else {
            return Ok(fallback);
        };
        worker
            .bridge()
            .invoke_waterfall(
                &format!("{event}:{}", uuid::Uuid::new_v4()),
                event,
                session_request(event, session),
                fallback,
                None,
            )
            .await
            .map_err(|error| error.to_string())
    }

    /// End what `session` runs and what would start it again, as archiving does:
    /// its active tasks are deleted, and a restored chat does not get them back.
    pub(super) async fn stop_session_tasks(&self, session: &str) {
        self.stop_scheduled_tasks(session).await;
        ArchiveAdmission::stop_running(self, session).await;
        if let Err(error) = self
            .ask_session_plugins("workspace/session-stop", session, Value::Null)
            .await
        {
            tracing::warn!("stopping the plugins' work of session \"{session}\" failed: {error}");
        }
    }

    /// The part of [`Self::stop_session_tasks`] that is this backend's own.
    pub(super) async fn stop_scheduled_tasks(&self, session: &str) {
        if self.owns_scheduled_tasks()
            && let Err(error) = self.schedule.stop_session_tasks(session).await
        {
            tracing::warn!("stopping follow-ups of session \"{session}\" failed: {error}");
        }
    }

    /// Delete every task that delivers to one of the purged `sessions`, also
    /// the paused and ended ones.
    pub(super) async fn purge_session_tasks(&self, sessions: &[String]) -> Result<(), String> {
        if self.owns_scheduled_tasks() {
            for id in sessions {
                let purged = self.schedule.purge_session_tasks(id).await;
                purged.map_err(|error| error.to_string())?;
            }
            return Ok(());
        }
        let tasks = self.ask_schedule_row("catalog", Vec::new()).await?;
        for task in tasks.as_array().into_iter().flatten() {
            let target = &task["target"];
            let purged = target["sessionId"]
                .as_str()
                .is_some_and(|id| sessions.iter().any(|purged| purged == id));
            if purged && target["kind"] != "new" {
                let request = json!({ "id": task["id"], "action": "delete" });
                self.ask_schedule_row("edit", vec![request]).await?;
            }
        }
        Ok(())
    }

    /// Call one `schedule` method of the profile's scheduler.
    pub(super) async fn ask_schedule_row(&self, method: &str, args: Vec<Value>) -> Result<Value, String> {
        use dsh_cordis::js_bridge::{JsRemoteReply, JsRemoteRequest};
        let entry = JS_SCHEDULE_METHODS
            .iter()
            .find(|entry| entry.method == method)
            .ok_or_else(|| format!("unknown schedule method {method}"))?;
        let worker = self
            .settings
            .profile_service::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .ok_or("no plugin host runs")?;
        let call = js_remote_call(entry, args, format!("schedule:{}", uuid::Uuid::new_v4()));
        let reply = worker
            .bridge()
            .invoke_remote(JsRemoteRequest::Call(call))
            .await
            .map_err(|error| error.to_string())?;
        match reply {
            JsRemoteReply::Ok { value } => Ok(value),
            other => Err(js_remote_failure(&format!("schedule/{method}"), other).message),
        }
    }
}

#[async_trait]
impl WorkspaceActivityProvider for ArchiveAdmission {
    async fn activity(
        &self,
        session: &WorkspaceSessionId,
    ) -> Result<Vec<SessionActivity>, WorkspaceError> {
        let mut activity = Vec::new();
        if let Some(backend) = self.0.upgrade() {
            if Self::running_agent(&backend, session.as_str()).is_some() {
                activity.push(SessionActivity {
                    kind: "turn".into(),
                    items: None,
                });
            }
            let mut group = |kind: &str, items: Vec<SessionActivityItem>| {
                if !items.is_empty() {
                    activity.push(SessionActivity {
                        kind: kind.into(),
                        items: Some(items),
                    });
                }
            };
            group(
                "subagent",
                Self::running_children(&backend, session.as_str())
                    .into_iter()
                    .map(|(agent, label)| SessionActivityItem {
                        id: agent.id().to_string(),
                        label,
                    })
                    .collect(),
            );
            group(
                "job",
                backend
                    .background_jobs
                    .get()
                    .map(|jobs| jobs.list(session.as_str()))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|job| !job.status.terminal() && job.owner.is_some())
                    .map(|job| SessionActivityItem {
                        id: job.id.as_str().to_owned(),
                        label: Some(job.label),
                    })
                    .collect(),
            );
        }
        let plugins = self
            .ask_plugins("workspace/session-activity", session, json!([]))
            .await?;
        // A plugin's answer that is no activity list is not a reason to refuse.
        activity
            .extend(serde_json::from_value::<Vec<SessionActivity>>(plugins).unwrap_or_default());
        Ok(activity)
    }

    async fn stop(&self, session: &WorkspaceSessionId) -> Result<(), WorkspaceError> {
        if let Some(backend) = self.0.upgrade() {
            Self::stop_running(&backend, session.as_str()).await;
        }
        self.ask_plugins("workspace/session-stop", session, Value::Null)
            .await
            .map(drop)
    }

    async fn archived(&self, session: &WorkspaceSessionId) -> Result<(), WorkspaceError> {
        self.ask_plugins("workspace/session-archived", session, Value::Null)
            .await
            .map(drop)
    }

    async fn unarchiving(&self, session: &WorkspaceSessionId) -> Result<(), WorkspaceError> {
        self.ask_plugins("workspace/session-unarchiving", session, Value::Null)
            .await
            .map(drop)
    }
}
