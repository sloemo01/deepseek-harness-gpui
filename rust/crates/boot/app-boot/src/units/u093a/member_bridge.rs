//! Reads of `computerUse` and `workspaceChanges` for plugins in the worker.

#[cfg(target_os = "macos")]
use dsh_computer_use_computer_use::units::u114a::computer_use_provider_name;
use dsh_computer_use_computer_use::units::u114a::{ComputerUseRegistry, SERVICE_NAME as COMPUTER_USE};
use dsh_cordis::{WeakServices, js_bridge::JsHostServiceHandler};
use dsh_deliverables_workspace_changes::units::u040a::{Cancellation, WorkspaceChangesRegistry};
use dsh_prelude::serde_json::{Value, json};

pub struct MemberBridgeHandler {
    services: WeakServices,
}

impl MemberBridgeHandler {
    pub fn new(services: WeakServices) -> Self {
        Self { services }
    }

    fn changes(&self) -> Option<std::sync::Arc<WorkspaceChangesRegistry>> {
        self.services.get("workspaceChanges")
    }
}

/// The chat and the event that announced its changes.
fn announced(params: &Value) -> Option<(&str, u64)> {
    params["sessionId"].as_str().zip(params["seq"].as_u64())
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for MemberBridgeHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if service != "workspaceChanges/diff" {
            return self.call_sync(service, &params).transpose();
        }
        let (Some(changes), Some((session, seq)), Some(index)) =
            (self.changes(), announced(&params), params["index"].as_u64().and_then(|index| usize::try_from(index).ok()))
        else {
            return Ok(Some(Value::Null));
        };
        let diff = changes.diff(session, seq, index, &Cancellation::default()).await;
        Ok(Some(json!(diff.map_err(|error| error.to_string())?)))
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        match service {
            "computerUse/providerName" => {
                let registry = self.services.get::<ComputerUseRegistry>(COMPUTER_USE);
                let registered = registry.and_then(|registry| registry.provider_name());
                // DSH's own provider holds the place of the original's `dsh-cua`.
                #[cfg(target_os = "macos")]
                let registered = registered.or_else(|| {
                    self.services.has(super::COMPUTER_USE).then(|| computer_use_provider_name("dsh-cua"))
                });
                Some(Ok(json!(registered)))
            }
            "workspaceChanges/summary" => {
                let found = self.changes().zip(announced(params));
                Some(Ok(json!(found.and_then(|(changes, (session, seq))| changes.summary(session, seq)))))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u093d::{PluginPackagesConfig, PluginPackagesPlugin};
    use dsh_computer_use_computer_use::{plugin::ComputerUsePlugin, units::u114a::computer_use_provider_name};
    use dsh_cordis::{Context, Plugin, Runtime};
    use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec, NodeJsBridge};
    use dsh_deliverables_workspace_changes::units::u040a::plugin::ApplyDependencies;
    use dsh_deliverables_workspace_changes::units::u040a::{Config, SessionHeaderFacts, WorkspaceChangeEmitter, apply};
    use dsh_prelude::tokio;
    use std::sync::Arc;

    #[tokio::test]
    async fn plugins_read_packages_and_the_computer_use_provider() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("node_modules/@scope/some-plugin");
        std::fs::create_dir_all(&package).unwrap();
        let manifest = r#"{ "name": "@scope/some-plugin", "version": "1.2.3", "description": "Does things" }"#;
        std::fs::write(package.join("package.json"), manifest).unwrap();
        let plugin = r#"
export const inject = ['pluginPackages', 'computerUse', 'remoteAccess', 'hmr', 'llm'];
export async function apply(ctx) {
  const { pluginPackages: packages, computerUse } = ctx, name = '@scope/some-plugin';
  const found = packages.packageOf(`${name}/part`, import.meta.url);
  const taken = (() => { try { computerUse.register('mine'); } catch (error) { return error.message; } })();
  globalThis.__members = {
    found: [found.name, found.version, found.dir.endsWith(name), found.manifest.description, found === packages.packageOf(name, import.meta.url)],
    meta: packages.metaOf(name, import.meta.url),
    none: [packages.packageOf('@scope/none', import.meta.url), packages.packageOf('./file.mjs', import.meta.url), packages.metaOf('./x', import.meta.url)].every((read) => read === undefined),
    provider: computerUse.providerName, taken,
    access: ['owner', 'peer'].map((kind) => [
      ctx.remoteAccess.decide({ principal: { kind }, action: 'session/list', resources: [] }),
      ctx.remoteAccess.decide({ principal: { kind }, action: 'remoteAccess/follow', resources: [] }).kind,
      ctx.remoteAccess.snapshotFor({ kind }),
    ]),
    baseDir: ctx.hmr.baseDir,
    models: await ctx.llm.remoteDiscoverModels('llm-none', { baseURL: 'http://127.0.0.1:1' })
      .catch(({ name, isDSHRemoteError, code, details }) => ({ name, isDSHRemoteError, code, details })),
  };
}
"#;
        std::fs::write(dir.path().join("members.mjs"), plugin).unwrap();
        let mut runtime = Runtime::new();
        runtime.mount(&PluginPackagesPlugin::new(PluginPackagesConfig::default())).await.unwrap();
        runtime.mount(&ComputerUsePlugin).await.unwrap();
        let registry = runtime.get::<ComputerUseRegistry>(COMPUTER_USE).unwrap();
        let _held = registry.register(computer_use_provider_name("dsh-cua")).unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        bridge.add_host_service_handler(Arc::new(MemberBridgeHandler::new(runtime.weak_services())));
        bridge.add_host_service_handler(Arc::new(super::super::plugin_packages_bridge::PluginPackagesBridgeHandler(runtime.weak_services())));
        let mut scope = EvalScope::new();
        let names = ["pluginPackages", "computerUse", "remoteAccess", "hmr", "llm"];
        scope.service_names.extend(names.map(String::from));
        scope.services.insert("profileContext".into(), json!({ "dir": dir.path() }).into());
        let spec = JsPluginSpec::new("members", "./members.mjs").with_base_url(dir.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        let read = bridge.eval_expression("globalThis.__members", &scope).await.unwrap().into_json();
        assert_eq!(read["found"], json!(["@scope/some-plugin", "1.2.3", true, "Does things", true]));
        assert_eq!(read["meta"], json!({ "title": "@scope/some-plugin", "description": "Does things" }));
        assert_eq!(read["none"], true);
        assert_eq!(read["provider"], "dsh-cua");
        assert_eq!(read["taken"], "computer use provider \"dsh-cua\" is already registered");
        let denied = json!({ "kind": "deny", "reason": "no-allow" });
        assert_eq!(
            read["access"],
            json!([
                [{ "kind": "allow" }, "allow", { "type": "baseline", "owner": true }],
                [denied, "allow", { "type": "baseline", "owner": false, "grants": [] }],
            ])
        );
        assert_eq!(read["baseDir"], format!("{}/", dir.path().display()));
        assert_eq!(
            read["models"],
            json!({
                "name": "RemoteError",
                "isDSHRemoteError": true,
                "code": "llm/model-discovery-rejected",
                "details": { "settingsNs": "llm-none", "baseURL": "http://127.0.0.1:1" },
            })
        );
        bridge.shutdown().await.unwrap();
    }

    struct Announces;

    #[dsh_prelude::async_trait]
    impl WorkspaceChangeEmitter for Announces {
        async fn append_workspace_changes(&self, _: u64) -> Option<u64> {
            Some(5)
        }
    }

    struct Provides(Arc<WorkspaceChangesRegistry>);

    #[dsh_prelude::async_trait]
    impl Plugin for Provides {
        fn name(&self) -> &'static str {
            "workspace-changes"
        }

        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            Ok(ctx.provide("workspaceChanges", self.0.clone())?)
        }
    }

    #[tokio::test]
    async fn plugins_read_the_changes_the_host_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().to_string_lossy().into_owned();
        let dependencies = ApplyDependencies {
            temp_root: std::env::temp_dir().to_string_lossy().into_owned(),
            warn: Arc::new(|_| {}),
            info: Arc::new(|_| {}),
        };
        let changes = Arc::new(apply(&Config::default(), dependencies, &Cancellation::default()).await.unwrap());
        let facts = SessionHeaderFacts { cwd: Some(cwd.clone()), origin: None, delegation_depth: None };
        changes.turn_start("mine", &facts, Some(cwd.clone()), 1, Arc::new(Announces));
        let file = dir.path().join("one.txt");
        changes.capture_session_intent("mine", file.to_string_lossy().into_owned()).await;
        std::fs::write(&file, "first\nsecond\n").unwrap();
        changes.observe_tool_result("mine", 1, 3);
        changes.turn_stopping("mine", 1).await;
        let mut runtime = Runtime::new();
        runtime.mount(&Provides(changes.clone())).await.unwrap();
        let plugin = r#"
export async function apply(ctx) {
  const changes = ctx.get('workspaceChanges'), signal = new AbortController().signal;
  const stopped = AbortSignal.abort(new Error('stopped'));
  const { turn, files, total, added, deleted } = changes.summary('mine', 5);
  globalThis.__changes = {
    summary: [turn, files.map((file) => file.display), total, added, deleted],
    diff: await changes.diff('mine', 5, 0, signal),
    none: [changes.summary('mine', 6), changes.summary('other', 5), await changes.diff('mine', 5, 1, signal), await changes.diff('other', 5, 0)]
      .every((read) => read === undefined),
    stopped: await changes.diff('mine', 5, 0, stopped).catch((error) => error.message),
  };
}
"#;
        std::fs::write(dir.path().join("changes.mjs"), plugin).unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        bridge.add_host_service_handler(Arc::new(MemberBridgeHandler::new(runtime.weak_services())));
        let mut scope = EvalScope::new();
        scope.service_names.push("workspaceChanges".into());
        let spec = JsPluginSpec::new("changes", "./changes.mjs").with_base_url(cwd);
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        let read = bridge.eval_expression("globalThis.__changes", &scope).await.unwrap().into_json();
        assert_eq!(read["summary"], json!([1, ["one.txt"], 1, 2, 0]));
        assert_eq!(read["diff"]["kind"], "text");
        assert_eq!(read["diff"]["hunks"][0]["lines"], json!(["+first", "+second"]));
        assert_eq!(read["none"], true);
        assert_eq!(read["stopped"], "stopped");
        bridge.shutdown().await.unwrap();
        changes.dispose_all().await;
    }
}
