//! Saving a task's Workspace. A Host from before tasks kept a Workspace id takes
//! the request and drops the id, so the folder is sent to it in a second change.

use dsh_client_ui_schedule::units::u149a::ProjectChoices;
use serde_json::{Value, json};

use super::{call, refusal, transport};

/// The create settings of a create or edit request.
fn create_of(request: &Value) -> &Value {
    let target = request
        .pointer("/patch/target")
        .unwrap_or(&request["target"]);
    &target["create"]
}

/// The main folder of the Workspace a request names.
pub(super) fn folder_of(request: &Value, projects: &ProjectChoices) -> Option<String> {
    let id = create_of(request)["workspaceId"].as_str()?;
    projects.choice(id).map(|choice| choice.path.clone())
}

/// The change that names `folder`, when the answer shows the Host dropped the id.
fn folder_change(request: &Value, answer: &Value, folder: &str) -> Option<Value> {
    let id = create_of(request)["workspaceId"].as_str()?;
    let stored = answer.pointer("/target/create")?;
    if stored["workspaceId"].as_str() == Some(id) {
        return None;
    }
    let mut target = request
        .pointer("/patch/target")
        .unwrap_or(&request["target"])
        .clone();
    let create = target["create"].as_object_mut()?;
    create.remove("workspaceId");
    create.insert("cwd".to_owned(), json!(folder));
    Some(json!({
        "action": "update",
        "id": answer["id"],
        "patch": { "target": target },
        "expectedUpdatedAt": answer["updatedAt"],
    }))
}

/// `schedule/create` or `schedule/edit`, completed for a Host that keeps folders.
pub(super) async fn call_with_folder(
    method: &'static str,
    request: Value,
    folder: Option<String>,
) -> Result<Value, transport::UnaryFailure> {
    let answer = call(method, request.clone()).await?;
    let change = match &folder {
        Some(folder) if refusal(&answer).is_none() => folder_change(&request, &answer, folder),
        _ => None,
    };
    let Some(change) = change else {
        return Ok(answer);
    };
    let changed = call("schedule/edit", change).await;
    let failed = changed
        .as_ref()
        .map_or(true, |value| refusal(value).is_some());
    // A new task must not stay behind to run in another folder.
    if failed && method == "schedule/create" {
        let delete = json!({ "action": "delete", "id": answer["id"] });
        if let Err(error) = call("schedule/edit", delete).await {
            log::warn!("schedule/edit: {error:?}");
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn created(create: Value) -> Value {
        json!({ "id": "task-1", "updatedAt": "then", "target": { "kind": "new", "create": create } })
    }

    #[test]
    fn a_host_that_drops_the_workspace_id_is_sent_the_folder() {
        let request =
            json!({ "title": "t", "target": { "kind": "new", "create": { "workspaceId": "w" } } });
        assert_eq!(
            folder_change(&request, &created(json!({})), "/repo"),
            Some(json!({
                "action": "update",
                "id": "task-1",
                "patch": { "target": { "kind": "new", "create": { "cwd": "/repo" } } },
                "expectedUpdatedAt": "then",
            }))
        );
        assert_eq!(
            folder_change(&request, &created(json!({ "workspaceId": "w" })), "/repo"),
            None
        );
        let edit = json!({ "action": "update", "id": "task-1", "patch": { "title": "t" } });
        assert_eq!(folder_change(&edit, &created(json!({})), "/repo"), None);
    }
}
