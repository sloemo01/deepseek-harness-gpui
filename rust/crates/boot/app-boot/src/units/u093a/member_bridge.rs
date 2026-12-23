//! Reads of `computerUse` for plugins in the worker.

use dsh_computer_use_computer_use::units::u114a::{ComputerUseRegistry, SERVICE_NAME as COMPUTER_USE};
use dsh_cordis::{WeakServices, js_bridge::JsHostServiceHandler};
use dsh_prelude::serde_json::{Value, json};

pub struct MemberBridgeHandler {
    services: WeakServices,
}

impl MemberBridgeHandler {
    pub fn new(services: WeakServices) -> Self {
        Self { services }
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for MemberBridgeHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        self.call_sync(service, &params).transpose()
    }

    fn call_sync(&self, service: &str, _: &Value) -> Option<Result<Value, String>> {
        (service == "computerUse/providerName").then(|| {
            let registry = self.services.get::<ComputerUseRegistry>(COMPUTER_USE);
            Ok(json!(registry.and_then(|registry| registry.provider_name())))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u093d::{PluginPackagesConfig, PluginPackagesPlugin};
    use dsh_computer_use_computer_use::{plugin::ComputerUsePlugin, units::u114a::computer_use_provider_name};
    use dsh_cordis::Runtime;
    use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec, NodeJsBridge};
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
}
