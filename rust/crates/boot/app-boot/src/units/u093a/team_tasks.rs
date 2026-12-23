//! `agentTeams.createTask`, `getTask`, `listTasks` and `updateTask` of plugins.
//! They use the board the Team tools use.

use std::collections::HashSet;
use std::sync::Mutex;

use super::*;

/// Calls the plugin gave up, by the key it chose. Aborting is a blocking call,
/// so it may come before the call it is about.
#[derive(Default)]
pub(super) struct Aborted(Mutex<HashSet<String>>);

impl Aborted {
    fn keys(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn wire(error: TeamError) -> String {
    json!({ "code": error.code, "message": error.message }).to_string()
}

fn unreadable(error: serde_json::Error) -> String {
    wire(TeamError::new(error.to_string(), "TEAM_INVALID_ARGUMENT"))
}

impl TeamRuntime {
    /// The exact live tree member a call names.
    fn task_caller(&self, params: &Value) -> Result<Arc<dyn TeamAgent>, String> {
        let unavailable = || {
            wire(TeamError::new(
                "subagent tree access requires the exact live caller",
                "UNAUTHORIZED",
            ))
        };
        let id = params["agentId"].as_str().ok_or_else(unavailable)?;
        let scope = params["scopeKey"].as_str().ok_or_else(unavailable)?;
        self.host
            .live(id)
            .filter(|agent| !agent.is_disposed() && agent.scope_key().id().to_string() == scope)
            .ok_or_else(unavailable)?;
        self.host.root(id).map_err(|_| unavailable())?;
        Ok(Arc::new(Member(id.to_owned())))
    }

    pub(super) fn read_tasks(
        &self,
        service: &str,
        params: &Value,
        aborted: &Aborted,
    ) -> Option<Result<Value, String>> {
        Some(match service {
            "agentTeams/abortTask" => {
                aborted.keys().extend(params["key"].as_str().map(str::to_owned));
                Ok(Value::Null)
            }
            "agentTeams/getTask" => self.task_caller(params).and_then(|caller| {
                let id = params["id"].as_str().unwrap_or_default();
                self.service.get_task(&caller, id).map(|task| json!(task)).map_err(wire)
            }),
            "agentTeams/listTasks" => self.task_caller(params).and_then(|caller| {
                self.service.list_tasks(&caller).map(|tasks| json!(tasks)).map_err(wire)
            }),
            _ => return None,
        })
    }

    pub(super) async fn write_task(
        &self,
        service: &str,
        params: Value,
        aborted: &Aborted,
    ) -> Result<Option<Value>, String> {
        if !matches!(service, "agentTeams/createTask" | "agentTeams/updateTask") {
            return Ok(None);
        }
        let key = params["key"].as_str().unwrap_or_default().to_owned();
        let cancelled = || aborted.keys().contains(&key);
        let mut request = params["request"].clone();
        // The board reports an action it does not know, but not its name.
        let unknown = match &request["action"] {
            Value::String(name) if serde_json::from_value::<domain::TeamTaskAction>(json!(name)).is_err() => {
                Some(name.clone())
            }
            _ => None,
        };
        if unknown.is_some() {
            request["action"] = Value::Null;
        }
        let answer = async {
            let caller = self.task_caller(&params)?;
            if service == "agentTeams/createTask" {
                let request = serde_json::from_value(request).map_err(unreadable)?;
                self.service.create_task(&caller, &request, &cancelled).await.map_err(wire)
            } else {
                let request = serde_json::from_value(request).map_err(unreadable)?;
                self.service.update_task(&caller, &request, &cancelled).await.map_err(|mut error| {
                    if let Some(name) = unknown {
                        error.message = error.message.replace("action undefined", &format!("action {name}"));
                    }
                    wire(error)
                })
            }
        }
        .await;
        aborted.keys().remove(&key);
        answer.map(|task| Some(json!(task)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_api_session_controller::units::u002::composer::TurnCompositionServices;
    use dsh_session_session_persistence::SessionPersistenceRuntime;
    use dsh_session_session_persistence_jsonl::JsonlCompression;
    use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;

    use dsh_core_agent_loop::{
        Cancellation, Failure, ModelAdapter, ModelRoute, PreparedModel,
    };

    struct NoModel;

    #[async_trait]
    impl ModelAdapter for NoModel {
        async fn prepare(
            &self,
            _: &ModelRoute,
            _: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            unreachable!("no turn runs")
        }
    }

    #[tokio::test]
    async fn a_plugin_works_on_the_board_the_tools_use() {
        let root = tempfile::tempdir().unwrap();
        let storage = SessionPersistenceRuntime::new(Arc::new(
            JsonlSessionPersistence::open_root(root.path(), JsonlCompression::None).unwrap(),
        ));
        let session = storage
            .create_session(SessionHeader::new(SessionId::from("lead"), 0))
            .await
            .unwrap();
        let projections = SessionProjectionRuntime::new();
        projections.register_projection(Arc::new(TeamProjectionUnit)).unwrap();
        let _attached = projections.attach(&session);
        let agents = storage.agents();
        let lead = agents.activate(session, AgentOptions::default()).unwrap();
        select_mode(&lead, &projections, true).unwrap();
        let turns = TurnCompositionServices::new(Arc::new(NoModel), Arc::new(ToolRegistry::new()));
        let host = Arc::new(Host {
            subagents: NativeSubagentService::new(agents.clone(), storage, turns, 3, 4),
            agents: Arc::new(agents),
            projections,
        });
        let service =
            TeamService::new(Arc::new(TeamJournal::new(host.clone())), host.clone(), 2, false)
                .unwrap();
        let (runtime, aborted) = (TeamRuntime { host, service }, Aborted::default());
        let scope = lead.scope_key().id().to_string();
        let with = |extra: Value| {
            let mut params = json!({ "agentId": "lead", "scopeKey": scope, "key": "k" });
            params.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            params
        };
        let write = async |member: &str, request: Value| {
            runtime
                .write_task(&format!("agentTeams/{member}"), with(json!({ "request": request })), &aborted)
                .await
        };
        let code = |result: Result<Option<Value>, String>| {
            serde_json::from_str::<Value>(&result.unwrap_err()).unwrap()["code"].clone()
        };

        let task = write("createTask", json!({ "subject": " Read ", "description": "All" }))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            task,
            json!({ "id": "task-1", "revision": 1, "subject": "Read", "description": "All",
                "status": "pending", "blockedBy": [], "writeScopes": [], "ready": true,
                "writeScopeWarnings": [] })
        );
        let claim = json!({ "taskId": "task-1", "expectedRevision": 1, "action": "claim" });
        assert_eq!(
            runtime.read_tasks("agentTeams/abortTask", &json!({ "key": "k" }), &aborted),
            Some(Ok(Value::Null))
        );
        assert_eq!(code(write("updateTask", claim.clone()).await), "ABORTED");
        let claimed = write("updateTask", claim.clone()).await.unwrap().unwrap();
        assert_eq!((&claimed["revision"], &claimed["ownerId"]), (&json!(2), &json!("lead")));
        assert_eq!(code(write("updateTask", claim).await), "TEAM_TASK_STALE_REVISION");
        let burn = json!({ "taskId": "task-1", "expectedRevision": 2, "action": "burn" });
        let refused = write("updateTask", burn).await.unwrap_err();
        assert!(refused.contains("unsupported task action burn"), "{refused}");
        assert_eq!(
            runtime.read_tasks("agentTeams/listTasks", &with(json!({})), &aborted),
            Some(Ok(json!([claimed])))
        );
        assert_eq!(
            runtime.read_tasks("agentTeams/getTask", &with(json!({ "id": "task-1" })), &aborted),
            Some(Ok(claimed))
        );
        let other = json!({ "agentId": "lead", "scopeKey": "another", "id": "task-1" });
        let refused = runtime.read_tasks("agentTeams/getTask", &other, &aborted).unwrap().unwrap_err();
        assert!(refused.contains("UNAUTHORIZED"), "{refused}");
    }
}
