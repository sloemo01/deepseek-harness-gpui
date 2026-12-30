//! A workspace with more folders than its main one: the two Remotes that
//! change and check them, and the rights they give the workspace's chats.

use std::sync::Arc;

use dsh_sandbox_sandbox_policy::units::u106c::service::SandboxPolicyService;
use dsh_workspace_workspace::units::u036b::{
    WorkspaceFoldersError, WorkspaceId, folder_available,
};

use super::*;

#[derive(Deserialize, Serialize)]
struct Resource {
    kind: String,
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateRequest {
    environment_id: String,
    resources: Vec<Resource>,
    previous_resources: Option<Vec<Resource>>,
}

#[derive(Deserialize)]
struct CheckRequest {
    resources: Vec<Resource>,
}

fn invalid(message: impl Into<String>) -> RemoteFailure {
    failure("workspace/environment-resources-invalid", message)
}

fn folders_of(resources: Vec<Resource>) -> Result<Vec<String>, RemoteFailure> {
    resources
        .into_iter()
        .map(|resource| match resource.kind.as_str() {
            "dir" => Ok(resource.path),
            other => Err(bad_request(format!(
                "unknown environment resource kind '{other}'"
            ))),
        })
        .collect()
}

/// Gives the chats of a workspace, and their subagents, its other folders.
pub(super) fn connect(backend: &Arc<BrowserBackend>, services: &dsh_cordis::WeakServices) {
    let Some(policy) = services.get::<SandboxPolicyService>("sandboxPolicy") else {
        return;
    };
    let backend = Arc::downgrade(backend);
    policy.set_session_roots_source(Arc::new(move |session| {
        let Some(backend) = backend.upgrade() else { return Vec::new() };
        let header = session.header();
        let mut sessions = vec![header.id.as_str().to_owned()];
        // A stored parent id alone does not prove that this agent works for that chat.
        if header.origin == Some(CoreOrigin::Subagent)
            && let Some(agent) = backend.runtime.agents().get(&header.id)
            && agent.session().object_id() == session.object_id()
            && let Some(subagents) = backend.settings.subagents()
            && let Ok(root) = subagents.root_of(agent)
            && root.id() != header.id
        {
            sessions.push(root.id().as_str().to_owned());
        }
        backend.workspace.writable_folders_of(&sessions)
    }));
}

impl BrowserBackend {
    async fn workspace_update_environment(
        &self,
        request: UpdateRequest,
    ) -> Result<Value, RemoteFailure> {
        let _mutation = self.workspace_mutations.lock().await;
        let id = WorkspaceId::from(request.environment_id.as_str());
        let unknown = || {
            failure(
                "workspace/environment-not-found",
                format!("environment \"{}\" not found", request.environment_id),
            )
        };
        let workspace = self.workspace.get(&id).ok_or_else(unknown)?;
        let mut folders = folders_of(request.resources)?;
        if folders.is_empty() {
            return Err(invalid("an environment needs at least one directory"));
        }
        if folders.remove(0) != workspace.path() {
            return Err(invalid("the main folder of a workspace cannot be changed"));
        }
        if let Some(previous) = request.previous_resources
            && !std::iter::once(workspace.path())
                .chain(workspace.other_folders())
                .eq(folders_of(previous)?)
        {
            return Err(failure(
                "workspace/environment-changed",
                "the workspace folders changed while this edit was open",
            ));
        }
        self.workspace
            .set_other_folders(&id, folders)
            .await
            .map_err(|error| match error {
                WorkspaceFoldersError::UnknownWorkspace => unknown(),
                WorkspaceFoldersError::Invalid(message) => invalid(message),
                WorkspaceFoldersError::Storage(message) => internal(message),
            })?;
        self.emit_workspace_upsert(&workspace);
        let resources = std::iter::once(workspace.path())
            .chain(workspace.other_folders())
            .map(|path| Resource {
                kind: "dir".into(),
                path,
            })
            .collect::<Vec<_>>();
        Ok(
            json!({ "environment": { "environmentId": request.environment_id, "resources": resources } }),
        )
    }
}

async fn check_resources(request: CheckRequest) -> Result<Value, RemoteFailure> {
    let folders = folders_of(request.resources)?;
    // A disk that sleeps can take seconds to answer.
    let unavailable = tokio::task::spawn_blocking(move || {
        folders
            .into_iter()
            .filter(|path| !folder_available(path))
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|error| internal(error.to_string()))?;
    Ok(json!({ "unavailable": unavailable }))
}

pub(super) fn register(dispatcher: &mut TypertGatewayDispatcher, backend: &Arc<BrowserBackend>) {
    register_unary(dispatcher, "workspace", "canUpdateEnvironment", vec![], {
        Arc::new(|_, invocation| Box::pin(async move {
            require_owner(&invocation, "Changing workspace folders")?;
            Ok(json!(true))
        }))
    });
    register_unary(
        dispatcher,
        "workspace",
        "updateEnvironment",
        vec!["request"],
        {
            let backend = backend.clone();
            Arc::new(move |args, invocation| {
                let backend = backend.clone();
                Box::pin(async move {
                    require_owner(&invocation, "Changing workspace folders")?;
                    let request = decode(&args, 0, "workspace/updateEnvironment request")?;
                    backend.workspace_update_environment(request).await
                })
            })
        },
    );
    register_unary(
        dispatcher,
        "workspace",
        "checkResources",
        vec!["request"],
        {
            Arc::new(|args, _invocation| {
                Box::pin(async move {
                    check_resources(decode(&args, 0, "workspace/checkResources request")?).await
                })
            })
        },
    );
}
