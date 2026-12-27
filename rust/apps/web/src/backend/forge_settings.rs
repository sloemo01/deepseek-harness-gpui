//! The three volatile fields exposed by the Forge bundle's official row forms.
//! Use the same durable settings and loader/config path as the other official
//! cards. The provider's executable and other ordinary options stay private.
use super::{SettingsBackend, Value, json};
use dsh_vendor_loader::units::u101b::activation::LoaderService;

pub(super) const ROWS: [&str; 3] = ["forge-github", "forge-gitlab", "worktree"];

fn package(ns: &str) -> Option<&'static str> {
    Some(match ns {
        "forge-github" => "@deepseek-ai/dsh-experimental-forge-github",
        "forge-gitlab" => "@deepseek-ai/dsh-forge-gitlab",
        "worktree" => "@deepseek-ai/dsh-experimental-worktree",
        _ => return None,
    })
}

pub(super) fn matches_plugin(ns: &str, entry: &Value) -> bool {
    package(ns).is_none_or(|name| entry["name"] == name)
}

pub(super) fn available(settings: &SettingsBackend) -> Vec<&'static str> {
    let Some(loader) = settings.profile_service::<LoaderService>("loader") else {
        // A standalone settings store has no profile directory to filter against.
        return ROWS.to_vec();
    };
    let entries = loader.entries();
    ROWS.into_iter()
        .filter(|ns| {
            entries.iter().any(|row| {
                row.id == *ns
                    && Some(row.name.as_str()) == package(ns)
                    && row.fiber_live
                    && !row.disabled
            })
        })
        .collect()
}

fn field(ns: &str) -> Option<&'static str> {
    match ns {
        "forge-github" | "forge-gitlab" => Some("hosts"),
        "worktree" => Some("retainOnArchive"),
        _ => None,
    }
}

pub(super) fn project(ns: &str, config: &Value) -> Value {
    let Some(field) = field(ns) else {
        return config.clone();
    };
    config
        .get(field)
        .map_or_else(|| json!({}), |value| json!({(field): value}))
}

pub(super) fn schema(ns: &str) -> Value {
    let Some(field) = field(ns) else {
        return json!({"type":"object"});
    };
    let mut shape = if field == "hosts" {
        json!({"type":"array", "inner":{"type":"string"}, "meta":{"min":1}})
    } else {
        json!({"type":"boolean", "meta":{}})
    };
    shape["meta"]["volatile"] = json!(true);
    shape["meta"]["default"] = super::plugin_row_defaults(ns).expect("official row")[field].clone();
    json!({"type":"object","dict":{(field):shape}})
}

pub(super) fn validate(ns: &str, config: &Value) -> Result<(), String> {
    let Some(field) = field(ns) else {
        return Ok(());
    };
    let Some(object) = config.as_object() else {
        return Err(format!("{ns}: expected a settings object"));
    };
    if object.is_empty() {
        return Ok(());
    } // unset restores the schema default
    if object.len() != 1 || !object.contains_key(field) {
        return Err(format!("{ns}: only {field} is editable"));
    }
    if field == "hosts" {
        static HOST: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?i-u)^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*(:[0-9]+)?$").expect("forge host pattern")
        });
        if !object[field].as_array().is_some_and(|hosts| {
            !hosts.is_empty()
                && hosts
                    .iter()
                    .all(|host| host.as_str().is_some_and(|host| HOST.is_match(host)))
        }) {
            return Err(format!(
                "{ns}: expected a nonempty list of host names with optional ports"
            ));
        }
    } else if !object[field].is_boolean() {
        return Err(format!("{ns}: expected a boolean for {field}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{
        apply_saved_plugin_settings, seed_settings_from_profile_patch,
        settings_controller::SettingsFormsPort,
    };
    use super::*;

    #[tokio::test]
    async fn forge_settings_persist_only_the_three_live_fields() {
        let root = tempfile::tempdir().unwrap();
        let patch = root.path().join("cordis.patch.yml");
        std::fs::write(
            &patch,
            "- id: forge-github\n  config:\n    hosts: [gh.example]\n    executable: ignored\n",
        )
        .unwrap();
        seed_settings_from_profile_patch(root.path(), &patch)
            .await
            .unwrap();
        let store = SettingsBackend::open(root.path()).await.unwrap();
        let described = store.describe_redacted().unwrap();
        let row = |name: &str| described.iter().find(|row| row.ns == name).unwrap();
        assert_eq!(row("forge-github").value, json!({"hosts":["gh.example"]}));
        assert_eq!(row("forge-gitlab").value, json!({"hosts":["gitlab.com"]}));
        assert_eq!(row("worktree").value, json!({"retainOnArchive":false}));
        for (ns, name, value) in [
            ("forge-github", "hosts", json!(["ghe.example:8443"])),
            ("forge-gitlab", "hosts", json!(["gitlab.example"])),
            ("worktree", "retainOnArchive", json!(true)),
        ] {
            let ops = json!([{"op":"set","path":[name],"value":value}]);
            let saved = store.mutate(ns.into(), ops.clone(), Some(0)).await.unwrap();
            assert_eq!(saved["value"][name], value);
            assert_eq!(saved["revision"], 1);
            assert_eq!(
                store
                    .mutate(ns.into(), ops, Some(0))
                    .await
                    .unwrap_err()
                    .code,
                "settings/conflict"
            );
        }
        for bad in [
            json!({"hosts":[]}),
            json!({"hosts":["https://bad.example"]}),
            json!({"hosts":["-bad"]}),
            json!({"hosts":[42]}),
            json!({"executable":"other"}),
        ] {
            assert_eq!(
                store
                    .update("forge-github".into(), bad, Some(1))
                    .await
                    .unwrap_err()
                    .code,
                "settings/rejected"
            );
        }
        assert!(
            store
                .update(
                    "worktree".into(),
                    json!({"retainOnArchive":"true"}),
                    Some(1)
                )
                .await
                .is_err()
        );
        drop(store);
        let mut entries =
            ROWS.map(|id| json!({"id":id,"name":package(id),"config":{"untouched":1}}));
        apply_saved_plugin_settings(root.path(), &mut entries, &Default::default())
            .await
            .unwrap();
        assert_eq!(
            entries[0]["config"],
            json!({"untouched":1,"hosts":["ghe.example:8443"]})
        );
        assert_eq!(entries[1]["config"]["hosts"], json!(["gitlab.example"]));
        assert_eq!(entries[2]["config"]["retainOnArchive"], true);
        let mut unrelated = [json!({"id":"forge-github","name":"other"})];
        apply_saved_plugin_settings(root.path(), &mut unrelated, &Default::default())
            .await
            .unwrap();
        assert!(unrelated[0].get("config").is_none());
    }
    #[tokio::test]
    async fn forge_settings_migrate_missing_rows_and_keep_resets_on_reboot() {
        let root = tempfile::tempdir().unwrap();
        let patch = root.path().join("cordis.patch.yml");
        std::fs::write(&patch,"- id: forge-github\n  config:\n    hosts: [gh.example]\n- id: worktree\n  config:\n    retainOnArchive: true\n").unwrap();
        std::fs::write(root.path().join("settings.json"),json!({"worktree":{"revision":7,"value":{"retainOnArchive":false}},"other":{"revision":9,"value":{}}}).to_string()).unwrap();
        seed_settings_from_profile_patch(root.path(), &patch)
            .await
            .unwrap();
        let store = SettingsBackend::open(root.path()).await.unwrap();
        let directory = store.describe_redacted().unwrap();
        assert_eq!(
            directory
                .iter()
                .find(|r| r.ns == "forge-github")
                .unwrap()
                .value["hosts"],
            json!(["gh.example"])
        );
        assert_eq!(
            directory
                .iter()
                .find(|r| r.ns == "worktree")
                .unwrap()
                .revision,
            7
        );
        store
            .mutate(
                "forge-github".into(),
                json!([{"op":"unset","path":["hosts"]}]),
                Some(0),
            )
            .await
            .unwrap();
        drop(store);
        seed_settings_from_profile_patch(root.path(), &patch)
            .await
            .unwrap();
        let mut rows = [
            json!({"name":package("forge-github"),"id":"forge-github","config":{"hosts":["gh.example"]}}),
        ];
        apply_saved_plugin_settings(root.path(), &mut rows, &Default::default())
            .await
            .unwrap();
        assert_eq!(rows[0]["config"]["hosts"], json!(["github.com"]));
        assert_eq!(
            super::super::saved_settings_document(root.path())
                .await
                .unwrap()
                .unwrap()["other"]["revision"],
            9
        );
    }

    // NodeJsBridge caches its module beneath DSH_HOME. Isolate the environment
    // in a child process rather than mutating the test runner's shared home.
    #[test]
    fn forge_settings_notify_the_running_provider_and_reset_defaults() {
        let root = tempfile::tempdir().unwrap();
        let marker = root.path().join("passed");
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("forge_settings_worker_child")
            .arg("--ignored")
            .env("DSH_HOME", root.path())
            .env("DSH_FORGE_TEST_HOME", root.path())
            .env("NODE_COMPILE_CACHE", root.path().join("compile"))
            .status()
            .unwrap();
        assert!(result.success() && marker.exists());
    }

    #[tokio::test]
    #[ignore = "spawned only by the isolated forge settings test"]
    async fn forge_settings_worker_child() {
        let Some(home) = std::env::var_os("DSH_FORGE_TEST_HOME") else {
            return;
        };
        assert_eq!(std::env::var_os("DSH_HOME").as_ref(), Some(&home));
        use dsh_cordis::js_bridge::{
            EvalScope, JsBridge, JsBridgeProvider, JsPluginSpec, NodeJsBridge,
        };
        use std::sync::Arc;
        let root = tempfile::tempdir().unwrap();
        let plugin = root.path().join("provider.mjs");
        std::fs::write(&plugin,r#"
const write = Symbol.for('cosmokit.volatile.write');
function volatile(value) {return { get: () => value, [write](next) { value = next; } };}
export const Config = { '~standard': { validate: config => ({value:{hosts:volatile(config.hosts ?? ['github.com'])}}) } };
export function apply(ctx, config) {ctx.provide('hostFixture', { read: () => config.hosts.get() });}
"#).unwrap();
        let bridge: Arc<dyn JsBridge> = Arc::new(NodeJsBridge::default());
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        let spec = JsPluginSpec::new("forge-github", plugin.to_string_lossy().into_owned());
        bridge
            .activate_plugin(&spec, &EvalScope::default())
            .await
            .unwrap();
        let store = SettingsBackend::open(root.path()).await.unwrap();
        store.bind_profile_services(runtime.weak_services());
        let scope = EvalScope {
            service_names: vec!["hostFixture".into()],
            ..EvalScope::default()
        };
        let read = || async {
            bridge
                .eval_expression("ctx.hostFixture.read()", &scope)
                .await
                .unwrap()
                .into_json()
        };
        assert_eq!(read().await, json!(["github.com"]));
        store
            .mutate(
                "forge-github".into(),
                json!([{"op":"set","path":["hosts"],"value":["example.test"]}]),
                Some(0),
            )
            .await
            .unwrap();
        assert_eq!(read().await, json!(["example.test"]));
        store
            .mutate(
                "forge-github".into(),
                json!([{"op":"unset","path":["hosts"]}]),
                Some(1),
            )
            .await
            .unwrap();
        assert_eq!(read().await, json!(["github.com"]));
        std::fs::write(std::path::PathBuf::from(home).join("passed"), b"ok").unwrap();
    }
}
