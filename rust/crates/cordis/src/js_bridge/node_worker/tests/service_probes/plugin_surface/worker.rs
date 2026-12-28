//! Worker shape, not profile availability or a promise that an operation succeeds.
//! Only synthetic native scopes are installed. No provider packages are loaded.
use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsHostServiceHandler, NodeJsBridge};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet, env, fs, path::Path, process::Command, sync::Arc, time::Duration,
};

const CHILD: &str = "DSH_SURFACE_WORKER_CHILD";

pub(super) fn observe(_rust: &Path, original: &BTreeSet<String>) -> BTreeSet<String> {
    let names: BTreeSet<_> = original
        .iter()
        .filter_map(|row| {
            row.strip_prefix("host/service/").or_else(|| {
                row.strip_prefix("host/member/")
                    .or_else(|| row.strip_prefix("host/property/"))?
                    .split_once('/')
                    .map(|(name, _)| name)
            })
        })
        .collect();
    assert!(!names.is_empty(), "no original host service candidates");
    // NodeJsBridge caches its module before EvalScope takes effect. Re-enter
    // with a private environment rather than changing HOME in a parallel test.
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("names.json"),
        serde_json::to_vec(&names).unwrap(),
    )
    .unwrap();
    let module = module_path!().split_once("::").unwrap().1;
    let mut cmd = Command::new(env::current_exe().unwrap());
    cmd.args(["--ignored", "--exact", &format!("{module}::probe_child")])
        .current_dir(home.path())
        .env_clear()
        .env(CHILD, home.path())
        .env("PATH", env::var_os("PATH").unwrap());
    for var in ["HOME", "USERPROFILE", "DSH_HOME", "TMPDIR", "TMP", "TEMP"] {
        cmd.env(var, home.path());
    }
    assert!(
        cmd.status().unwrap().success(),
        "isolated surface probe failed"
    );
    // libtest returns success for zero matches. Require this run's output too.
    let rows = fs::read(home.path().join("observed.json")).expect("worker child did not complete");
    let observed: BTreeSet<String> = serde_json::from_slice(&rows).unwrap();
    observed
        .into_iter()
        .filter(|row| original.contains(&row.replacen("runtime/", "host/", 1)))
        .collect()
}

// Only answer projection-generation checks and the empty mirror bootstrap.
// No RPC dispatcher, storage, agent, timers for recovery, or model credentials.
struct SyntheticHost;

#[async_trait::async_trait]
impl JsHostServiceHandler for SyntheticHost {
    async fn call(&self, service: &str, _: Value) -> Result<Option<Value>, String> {
        Ok((service == "mirror/snapshot").then(|| json!({"agents": []})))
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if params["generation"] != "1" {
            return None;
        }
        Some(Ok(match service {
            "compaction/current" => json!({"generation":"1", "nativeCompaction":true}),
            "sessionAutoResume/current" => {
                json!({"generation":"1", "nativeSessionAutoResume":true})
            }
            _ => return None,
        }))
    }
}

#[tokio::test]
#[ignore = "re-entered by observe with isolated worker cache and HOME"]
async fn probe_child() {
    let home = env::var_os(CHILD).expect("run the surface comparison, not its isolated child");
    let home = Path::new(&home);
    assert_eq!(fs::canonicalize(home).unwrap(), env::current_dir().unwrap());
    let mut names: BTreeSet<String> =
        serde_json::from_slice(&fs::read("names.json").unwrap()).unwrap();
    names.extend([
        "sessions".into(),
        "sessionLogDeepSeek".into(),
        "surfaceUnbridged".into(),
        "surfaceData".into(),
    ]);
    let mut scope = EvalScope::new().with_cwd(home).with_dsh_home(home);
    scope.service_names = names.into_iter().collect();
    scope.services = serde_json::from_value(json!({
        "surfaceData": {"method": true},
        "sandboxPolicyDefaults": {"mode":"read-only", "workspaceRoot":home, "additionalWritableRoots":[]},
        "compaction.workerBridge": {"generation":"1", "nativeCompaction":true},
        "sessionData": {"generation":"1"},
        "sessionLogDeepSeek": {"generation":"1"},
        "sessionAutoResume": {"generation":"1", "nativeSessionAutoResume":true},
        "fileUploads": {"generation":"1", "agentResolverRegistered":true},
        "toolResultPruner": {"nativePruner":true, "marker":"...", "config":{"thresholdChars":64,"headChars":1,"tailChars":1}}
    })).unwrap();
    let bridge = NodeJsBridge::default();
    bridge.add_host_service_handler(Arc::new(SyntheticHost));
    let expr = format!(
        "({})({})",
        include_str!("worker.js"),
        serde_json::to_string(&scope.service_names).unwrap()
    );
    let import_limits = json!({
        "generation":"1", "maxUploadBytes":33554432, "maxSessions":1000, "account":false
    });
    let result = tokio::time::timeout(Duration::from_secs(30), async {
        // This service is announced by a route marker, never a name alone.
        bridge
            .push_event("deepseekChatImport/provided", import_limits)
            .await;
        let value = bridge.eval_expression(&expr, &scope).await;
        bridge.shutdown().await.unwrap();
        value.unwrap().into_json()
    })
    .await
    .expect("worker shape probe timed out");
    let rows: BTreeSet<String> = serde_json::from_value(result).unwrap();
    assert!(rows.contains("runtime/member/sessions/list"));
    assert!(rows.contains("runtime/service/sessionLogDeepSeek"));
    assert!(rows.contains("runtime/member/sessionLogDeepSeek/registerExclusion"));
    assert!(!rows.contains("runtime/service/surfaceUnbridged"));
    assert!(!rows.contains("runtime/service/surfaceData"));
    let output = fs::File::create_new("observed.json").unwrap();
    serde_json::to_writer(output, &rows).unwrap();
}
