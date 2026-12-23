use std::sync::Arc;

use dsh_cordis::js_bridge::{EvalScope, NodeJsBridge};
use dsh_prelude::anyhow::Result;
use dsh_prelude::serde_json::json;
use dsh_preset_agent_preset_registry::units::u103b::{Registry as Presets, SERVICE};
use dsh_vendor_loader::units::u101b::{LegacyModule, LegacyResolver, Registry, activate_with};

use super::super::presets::{LoaderPresetMounter, register_presets};
use super::super::session_persistence_bridge::SessionPersistenceBridgeProvider;

struct Files(String);

impl LegacyResolver for Files {
    fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
        Ok(name.starts_with("./").then(|| LegacyModule { specifier: name.to_owned(), base_url: Some(self.0.clone()) }))
    }
}

/// dsh-plus copies the default preset for each of its bots while it starts.
/// The app's presets start after every installed plugin.
#[tokio::test]
async fn a_starting_plugin_copies_a_preset_of_the_app() {
    let _turn = super::super::agent_plane_bridge::tests::ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let copies = r#"
export const inject = ['agentPresets'];
export async function apply(ctx) {
  const { content } = await ctx.agentPresets.readDocument(ctx.agentPresets.defaultId);
  await ctx.agentPresets.register({ id: 'bot', name: `Bot of ${content.includes('./part.mjs')}`, plugins: [{ id: 'part', name: './part.mjs' }] });
}
"#;
    std::fs::write(directory.path().join("copies.mjs"), copies).unwrap();
    std::fs::write(directory.path().join("part.mjs"), "export function apply() {}").unwrap();
    let files = || {
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Files(directory.path().to_string_lossy().into_owned())));
        registry
    };
    let bridge = Arc::new(NodeJsBridge::default());
    let mut registry = files();
    let mounter = LoaderPresetMounter::new(files(), bridge.clone(), EvalScope::default());
    register_presets(&mut registry, Arc::new(mounter)).unwrap();

    let calls = SessionPersistenceBridgeProvider { bridge: bridge.clone(), profile_dir: None };
    let loaded = activate_with(
        vec![
            json!({ "id": "registry", "name": "@deepseek-ai/dsh-agent-preset-registry", "config": { "default": "one" } }),
            json!({ "id": "definition", "name": "@deepseek-ai/dsh-agent-preset",
                "config": { "id": "one", "plugins": [{ "id": "own", "name": "./part.mjs" }] } }),
            json!({ "id": "copies", "name": "./copies.mjs" }),
        ],
        &registry,
        bridge,
        EvalScope::default(),
        &[],
        &[&calls],
    )
    .await
    .unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);

    let presets = loaded.runtime.get::<Presets>(SERVICE).unwrap();
    // The copy is registered once the app has started.
    let bot = loop {
        if let Some(bot) = presets.roster().await.into_iter().find(|row| row.id == "bot") {
            break bot;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    };
    assert_eq!((bot.name.as_deref(), bot.broken), (Some("Bot of true"), None));
    loaded.runtime.shutdown().await;
}
