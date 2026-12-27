//! The phone's own saved defaults, and DSH's permissions and projects in its words.
use serde_json::{Map, Value, json};
use std::{fs, path::PathBuf, sync::Mutex};

const SHARED: &[&str] = &["juniper", "maple", "spruce", "ember", "vale", "breeze", "arbor", "sol", "cove"];
const NEWEST: &[&str] = &[
    "aube", "bubbie", "haetsal", "hanul", "himari", "leher", "miko", "neer", "porto", "rindo", "rio", "rivage", "selva",
    "sonna", "tinta", "viola",
];
/// The voices Codex offers for each version of a live call.
pub fn voices() -> Value {
    let newest = [SHARED, NEWEST].concat();
    json!({
        "v1": SHARED,
        "v2": ["alloy", "ash", "ballad", "coral", "echo", "sage", "shimmer", "verse", "marin", "cedar"],
        "v3": newest, "defaultV1": "cove", "defaultV2": "marin",
    })
}

/// The phone's saved defaults, nested like a config file and kept across restarts.
pub struct PhoneConfig {
    file: Option<PathBuf>,
    value: Mutex<Value>,
}
impl PhoneConfig {
    pub fn open(file: Option<PathBuf>) -> Self {
        let value = file
            .as_ref()
            .and_then(|file| serde_json::from_slice::<Value>(&fs::read(file).ok()?).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        Self { file, value: Mutex::new(value) }
    }
    pub fn read(&self) -> Value {
        self.value.lock().unwrap().clone()
    }
    pub fn write(&self, edits: &Value) {
        let Some(edits) = edits.as_array() else { return };
        let mut value = self.value.lock().unwrap();
        for edit in edits.iter().take(50) {
            let path: Vec<&str> =
                edit["keyPath"].as_str().unwrap_or("").split('.').filter(|part| !part.is_empty()).collect();
            let Some((last, parents)) = path.split_last().filter(|_| path.len() <= 6) else { continue };
            if path.iter().any(|part| part.starts_with("__") || *part == "constructor" || *part == "prototype") {
                continue;
            }
            let mut node = value.as_object_mut().expect("config is an object");
            for part in parents {
                let child = node.entry(*part).or_insert_with(|| json!({}));
                if !child.is_object() {
                    *child = Value::Object(Map::new());
                }
                node = child.as_object_mut().expect("just made an object");
            }
            match &edit["value"] {
                Value::Null => drop(node.remove(*last)),
                set => drop(node.insert((*last).into(), set.clone())),
            }
        }
        // Without a file, or when it cannot be written, the defaults last for this run.
        if let Some(file) = &self.file {
            if let Some(folder) = file.parent() {
                let _ = fs::create_dir_all(folder);
            }
            let _ = fs::write(file, value.to_string());
        }
    }
}

pub fn sandbox(preset: &str, cwd: Option<&str>) -> Value {
    if matches!(preset, "danger-full-access" | "auto") {
        return json!({ "type": "dangerFullAccess" });
    }
    json!({
        "type": "workspaceWrite", "writableRoots": cwd.into_iter().collect::<Vec<_>>(), "networkAccess": false,
        "excludeTmpdirEnvVar": false, "excludeSlashTmp": false,
    })
}

pub fn permission_preset(params: &Value) -> Option<&'static str> {
    match params["sandboxPolicy"]["type"].as_str().or_else(|| params["sandbox"].as_str())? {
        "dangerFullAccess" | "danger-full-access" => Some("danger-full-access"),
        "workspaceWrite" | "workspace-write" => Some("workspace-write"),
        _ => None,
    }
}

pub fn project(entry: &Value, position: usize) -> Value {
    let text = |key: &str| entry[key].as_str().filter(|text| !text.is_empty());
    let folder = || text("path")?.split('/').rfind(|part| !part.is_empty());
    let updated = crate::turns::seconds(entry["updatedAt"].as_f64());
    json!({
        "id": entry["id"], "name": text("title").or_else(folder).unwrap_or("Workspace"),
        "roots": [{ "path": entry["path"] }], "metadata": {}, "position": position,
        "createdAt": crate::turns::seconds(entry["createdAt"].as_f64()), "updatedAt": updated,
        "recencyAt": entry["sessionIds"].as_array().filter(|ids| !ids.is_empty()).map(|_| updated),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_defaults_stay_nested_and_survive_a_restart() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("state/config.json");
        PhoneConfig::open(Some(file.clone())).write(&json!([
            {"keyPath": "model", "value": "openai-codex/gpt-6-sol"},
            {"keyPath": "model_reasoning_effort", "value": "high"},
            {"keyPath": "sandbox_workspace_write.network_access", "value": false},
            {"keyPath": "__proto__.polluted", "value": true},
        ]));
        let again = PhoneConfig::open(Some(file.clone()));
        assert_eq!(
            again.read(),
            json!({"model": "openai-codex/gpt-6-sol", "model_reasoning_effort": "high", "sandbox_workspace_write": {"network_access": false}})
        );
        again.write(&json!([{"keyPath": "model_reasoning_effort", "value": null}]));
        assert!(PhoneConfig::open(Some(file)).read().get("model_reasoning_effort").is_none());
        assert_eq!(PhoneConfig::open(None).read(), json!({}));
    }
    #[test]
    fn permissions_go_both_ways() {
        assert_eq!(permission_preset(&json!({"sandboxPolicy": {"type": "dangerFullAccess"}})), Some("danger-full-access"));
        assert_eq!(permission_preset(&json!({"sandbox": "workspace-write"})), Some("workspace-write"));
        assert_eq!(permission_preset(&json!({"sandbox": "read-only"})), None);
        assert_eq!(sandbox("auto", None)["type"], "dangerFullAccess");
        assert_eq!(sandbox("workspace-write", Some("/w"))["writableRoots"], json!(["/w"]));
    }
    #[test]
    fn a_workspace_without_a_title_is_named_after_its_folder() {
        let entry = json!({"id": "w", "path": "/a/code/", "title": "", "createdAt": 1000, "updatedAt": 5999, "sessionIds": []});
        let value = project(&entry, 2);
        assert_eq!((&value["name"], &value["updatedAt"], &value["recencyAt"]), (&json!("code"), &json!(5), &Value::Null));
    }
}
