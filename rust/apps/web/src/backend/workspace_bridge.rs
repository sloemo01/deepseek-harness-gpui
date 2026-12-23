//! The application's Workspaces for the plugin worker. Its `workspaceRegistry`
//! (`cordis/src/js_bridge/workspace_registry.js`) reads them here, creates and
//! names them, attaches the Sessions plugins create, and changes the rest
//! through the `workspace/*` Remotes.
use super::*;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsHostServiceHandler};
use dsh_workspace_workspace::units::u036b::{Workspace, WorkspaceId};
use tokio::sync::watch;

struct Handler(watch::Receiver<Option<Arc<BackendStores>>>);

/// Answer the plugin worker's `workspaceRegistry/*` calls.
pub(super) fn install(services: &dsh_cordis::WeakServices, stores: Arc<BackendStores>) {
    let _ = stores.live.set(services.clone());
    if let Some(bridge) = services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) {
        bridge.bridge().add_host_service_handler(Arc::new(Handler(watch::channel(Some(stores)).1)));
    }
}

/// The same answers for a Host that opens its stores while the profile
/// starts, because a plugin may create its Workspace while it starts. A call
/// waits for the stores; once the sender is dropped without them, nobody
/// answers here.
pub fn starting_workspaces() -> (watch::Sender<Option<Arc<BackendStores>>>, Arc<dyn JsHostServiceHandler>) {
    let (sender, stores) = watch::channel(None);
    (sender, Arc::new(Handler(stores)))
}

fn workspace_of(stores: &BackendStores, params: &Value) -> Result<Workspace, String> {
    let id = params["id"].as_str().unwrap_or_default();
    stores.workspace.get(&WorkspaceId::new(id)).ok_or_else(|| format!("workspace '{id}' no longer exists"))
}

fn state(workspaces: &WorkspaceRegistry) -> Value {
    let rows: Vec<Value> = workspaces
        .list()
        .iter()
        .map(|workspace| {
            json!({
                "id": workspace.id, "path": workspace.path(), "title": workspace.title(),
                "sessionIds": workspace.session_ids(),
                "createdAt": workspace.created_at(), "updatedAt": workspace.updated_at(),
            })
        })
        .collect();
    json!({
        "workspaces": rows,
        "archivedSessionIds": workspaces.archived_session_ids(),
        "pinnedSessionIds": workspaces.pinned_session_ids(),
    })
}

fn session_headers(stores: &BackendStores, params: &Value) -> Result<Value, String> {
    let Ok(workspace) = workspace_of(stores, params) else { return Ok(json!([])) };
    let headers = workspace.session_headers().map_err(|error| error.to_string())?;
    serde_json::to_value(headers).map_err(|error| error.to_string())
}

impl Handler {
    async fn stores(&self) -> Option<Arc<BackendStores>> {
        self.0.clone().wait_for(Option::is_some).await.ok()?.clone()
    }

    fn stores_blocking(&self) -> Option<Arc<BackendStores>> {
        let ready = self.0.borrow().clone();
        ready.or_else(|| tokio::runtime::Handle::try_current().ok()?.block_on(self.stores()))
    }
}

#[async_trait]
impl JsHostServiceHandler for Handler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(operation) = service.strip_prefix("workspaceRegistry/") else { return Ok(None) };
        if !matches!(operation, "attachSession" | "create" | "setTitle") {
            return Ok(None);
        }
        let Some(stores) = self.stores().await else { return Ok(None) };
        let text = |key: &str| params[key].as_str().unwrap_or_default();
        match operation {
            "attachSession" => {
                let workspace = workspace_of(&stores, &params)?;
                stores.learn_session(text("sessionId"));
                workspace.attach_session(text("sessionId")).await.map_err(|error| error.to_string())?;
                stores.announce(&workspace);
                Ok(Some(Value::Null))
            }
            "create" => {
                let title = params["title"].as_str().map(str::to_owned);
                let workspace = stores.workspace.create(text("path"), title).await.map_err(|error| error.to_string())?;
                stores.announce(&workspace);
                Ok(Some(json!(workspace.id)))
            }
            _ => {
                let workspace = workspace_of(&stores, &params)?;
                workspace.set_title(text("title").to_owned()).await.map_err(|error| error.to_string())?;
                stores.announce(&workspace);
                Ok(Some(Value::Null))
            }
        }
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        match service {
            "workspaceRegistry/state" => Some(Ok(state(&self.stores_blocking()?.workspace))),
            "workspaceRegistry/sessionHeaders" => Some(session_headers(&*self.stores_blocking()?, params)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn stores() -> (tempfile::TempDir, String, Arc<BackendStores>) {
        let directory = tempfile::tempdir().unwrap();
        let path = std::fs::canonicalize(directory.path()).unwrap().join("project");
        std::fs::create_dir(&path).unwrap();
        let stores = BackendStores::open(&directory.path().join("state")).await.unwrap();
        (directory, path.to_string_lossy().into_owned(), stores)
    }

    fn handler(stores: &Arc<BackendStores>) -> Handler {
        Handler(watch::channel(Some(stores.clone())).1)
    }

    #[tokio::test]
    async fn the_worker_reads_the_applications_workspaces() {
        let (_directory, path, stores) = stores().await;
        let handler = handler(&stores);
        let read = |service: &str, params: Value| handler.call_sync(service, &params).unwrap().unwrap();
        assert_eq!(read("workspaceRegistry/state", json!({}))["workspaces"], json!([]));

        let created = stores.workspace.create(&path, Some("Mine".into())).await.unwrap();
        let state = read("workspaceRegistry/state", json!({}));
        assert_eq!(state["workspaces"][0]["id"], json!(created.id));
        assert_eq!((&state["workspaces"][0]["path"], &state["workspaces"][0]["title"]), (&json!(path), &json!("Mine")));
        assert_eq!((&state["archivedSessionIds"], &state["pinnedSessionIds"]), (&json!([]), &json!([])));
        assert_eq!(read("workspaceRegistry/sessionHeaders", json!({ "id": created.id })), json!([]));
        assert_eq!(read("workspaceRegistry/sessionHeaders", json!({ "id": "gone" })), json!([]));
        assert!(handler.call_sync("workspaces/other", &json!({})).is_none());
    }

    #[tokio::test]
    async fn a_plugin_attaches_the_session_it_created() {
        let (_directory, path, stores) = stores().await;
        let workspace = stores.workspace.create(&path, None).await.unwrap();
        for (id, cwd) in [("mine", path.as_str()), ("elsewhere", "/")] {
            stores.catalog.add_live(
                serde_json::from_value(json!({ "version": 1, "id": id, "created_at": 1, "createdAt": 1, "cwd": cwd, "is_seeded": false, "isSeeded": false }))
                    .unwrap(),
            );
        }
        let handler = handler(&stores);
        let attach = |session: &str| handler.call("workspaceRegistry/attachSession", json!({ "id": workspace.id, "sessionId": session }));
        assert_eq!(attach("mine").await, Ok(Some(Value::Null)));
        assert_eq!(workspace.session_ids().len(), 1);
        assert!(attach("elsewhere").await.unwrap_err().contains("its cwd resolves to '/'"));
        assert_eq!(handler.call("workspaces/other", json!({})).await, Ok(None));
    }

    /// ds-bot makes its chats through `agents.create`, which no list hears of.
    #[tokio::test]
    async fn a_plugin_attaches_a_session_only_the_live_store_knows() {
        let (_directory, path, stores) = stores().await;
        let workspace = stores.workspace.create(&path, None).await.unwrap();
        let live = dsh_core_session::units::u023a::SessionStore::new();
        let header = |id: &str| CoreSessionHeader {
            version: dsh_core::events::SESSION_FORMAT_VERSION,
            id: CoreSessionId::from(id),
            created_at: 1,
            is_seeded: false,
            cwd: Some(path.clone()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        live.create(header("hers"), Vec::new()).unwrap();
        struct Sessions(dsh_core_session::units::u023a::SessionStore);
        #[async_trait]
        impl dsh_cordis::Plugin for Sessions {
            fn name(&self) -> &'static str {
                "sessions"
            }
            async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
                Ok(ctx.provide("sessions", Arc::new(self.0.clone()))?)
            }
        }
        let mut runtime = dsh_cordis::Runtime::new();
        runtime.mount(&Sessions(live)).await.unwrap();
        let handler = handler(&stores);
        let attach = |session: &str| handler.call("workspaceRegistry/attachSession", json!({ "id": workspace.id, "sessionId": session }));
        assert!(attach("hers").await.unwrap_err().contains("holds no such session"), "no profile runs yet");
        install(&runtime.weak_services(), stores.clone());
        let mut shown = stores.workspace_events.subscribe();
        assert_eq!(attach("hers").await, Ok(Some(Value::Null)));
        assert_eq!(workspace.session_ids().len(), 1);
        assert!(matches!(shown.recv().await.unwrap(), WorkspaceFollowFrame::Upsert { .. }), "open windows hear of it");
        assert!(attach("nobody").await.is_err());
        runtime.shutdown().await;
    }

    /// dsh-fish creates its Workspace while it starts, before the backend is up.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_plugin_creates_its_workspace_while_the_application_starts() {
        let (_directory, path, stores) = stores().await;
        let (ready, handler) = starting_workspaces();
        let early = {
            let handler = handler.clone();
            tokio::task::spawn_blocking(move || handler.call_sync("workspaceRegistry/state", &json!({})))
        };
        let created = handler.call("workspaceRegistry/create", json!({ "path": path, "title": "Hers" }));
        let mut shown = stores.workspace_events.subscribe();
        let (created, ()) = tokio::join!(created, async {
            tokio::task::yield_now().await;
            ready.send_replace(Some(stores.clone()));
        });
        assert!(early.await.unwrap().unwrap().is_ok(), "a blocking read waits too");
        let id = created.unwrap().unwrap();
        assert!(matches!(shown.recv().await.unwrap(), WorkspaceFollowFrame::Upsert { workspace } if workspace.title == "Hers"));

        let again = handler.call("workspaceRegistry/create", json!({ "path": path, "title": "Other" })).await;
        assert_eq!(again, Ok(Some(id.clone())), "one Workspace for a directory");
        handler.call("workspaceRegistry/setTitle", json!({ "id": id, "title": "Renamed" })).await.unwrap();
        let rows = stores.workspace.list();
        assert_eq!((rows.len(), json!(rows[0].id), rows[0].title()), (1, id, "Renamed".to_owned()));
        assert!(handler.call("workspaceRegistry/setTitle", json!({ "id": "gone", "title": "x" })).await.is_err());

        let (never, unanswered) = starting_workspaces();
        drop(never);
        assert_eq!(unanswered.call("workspaceRegistry/create", json!({ "path": path })).await, Ok(None));
    }
}
