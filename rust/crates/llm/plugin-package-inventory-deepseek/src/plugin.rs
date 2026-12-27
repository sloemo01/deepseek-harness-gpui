//! Cordis plugin half of `packages/llm/plugin-package-inventory-deepseek`.
//!
//! The TypeScript row contributes the `dsh_plugin_packages` extension field to
//! official DeepSeek requests. Host entries and the requesting agent's standing
//! preset are resolved at request time; installed dependencies and plugin fibers
//! without Loader-backed package identity are excluded.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use dsh_cordis::{Context, Plugin};
use dsh_llm_deepseek_llm_api_extensions::units::u089a::{
    AcceptCallback, DeepSeekLlmApiExtensions, ExtensionProvider, ExtensionRequest, PreparedField,
};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};
use dsh_vendor_loader::units::u101b::LoaderService;

use crate::units::u089a::{
    ActiveEntry, PLUGIN_PACKAGES_FIELD, PluginPackageInventoryConfig, collect_active_plugin_packages,
    inventory_wire_value,
};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "plugin-package-inventory-deepseek";

/// Services required to locate host entries and contribute the field.
pub const INJECT: [&str; 2] = ["deepseekLlmApiExtensions", "loader"];

/// Parse one row's `config` object.
///
/// # Errors
/// The schemastery-shaped field type error when `enabled` is not a boolean.
pub fn config_from_value(value: &Value) -> Result<PluginPackageInventoryConfig> {
    match value.get("enabled") {
        None | Some(Value::Null) => Ok(PluginPackageInventoryConfig::default()),
        Some(Value::Bool(enabled)) => Ok(PluginPackageInventoryConfig { enabled: *enabled }),
        Some(other) => Err(anyhow!("$.enabled expected boolean but got {other}")),
    }
}

/// Resolves the `dsh_plugin_packages` field from the live Loader entry table.
struct InventoryProvider {
    loader: Arc<LoaderService>,
    tree_base: PathBuf,
    anchors: Vec<PathBuf>,
    config: PluginPackageInventoryConfig,
    /// Unreadable identities are re-resolved on every request; log each module once.
    unreadable: Mutex<HashSet<String>>,
}

#[async_trait]
impl ExtensionProvider for InventoryProvider {
    async fn prepare(&self, _request: ExtensionRequest) -> Result<Option<PreparedField>, String> {
        let entries = self
            .loader
            .entries()
            .into_iter()
            // Groups are structural rows, disabled rows were never mounted, and a
            // row whose fiber is not live never activated.
            .filter(|entry| !entry.is_tree && !entry.disabled && entry.fiber_live)
            .map(|entry| ActiveEntry {
                module_name: entry.name,
                base_dir: None,
            })
            .collect::<Vec<_>>();
        let mut unreadable = self
            .unreadable
            .lock()
            .expect("unreadable package set poisoned");
        let mut warnings = Vec::new();
        let inventory = collect_active_plugin_packages(
            &entries,
            &self.anchors,
            &self.tree_base,
            &self.config,
            &mut unreadable,
            &mut warnings,
        );
        for warning in warnings {
            dsh_prelude::tracing::warn!(
                "plugin-package-inventory-deepseek: omitting unreadable package identity: {warning}"
            );
        }
        Ok(Some(PreparedField {
            value: inventory_wire_value(&inventory),
            accept: None::<AcceptCallback>,
        }))
    }
}

/// The plugin-package inventory row.
pub struct PluginPackageInventoryPlugin {
    config: PluginPackageInventoryConfig,
}

impl PluginPackageInventoryPlugin {
    pub fn new(config: PluginPackageInventoryConfig) -> Self {
        Self { config }
    }
}

/// Directories a bare package can be resolved from: the process working
/// directory and the running executable's directory. The native host has no
/// `ctx.baseUrl`; these are the two anchors it can prove.
fn package_anchors() -> (PathBuf, Vec<PathBuf>) {
    let mut anchors = Vec::new();
    if let Ok(directory) = std::env::current_dir() {
        anchors.push(directory);
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        anchors.push(directory.to_path_buf());
    }
    let tree_base = anchors
        .first()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("/"));
    (tree_base, anchors)
}

#[async_trait]
impl Plugin for PluginPackageInventoryPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        if !self.config.enabled {
            return Ok(());
        }
        let registry = ctx.get::<DeepSeekLlmApiExtensions>("deepseekLlmApiExtensions").ok_or_else(
            || anyhow!("plugin-package-inventory-deepseek requires the deepseekLlmApiExtensions service"),
        )?;
        let loader = ctx
            .get::<LoaderService>("loader")
            .ok_or_else(|| anyhow!("plugin-package-inventory-deepseek requires the loader service"))?;
        let (tree_base, anchors) = package_anchors();
        let provider = Arc::new(InventoryProvider {
            loader,
            tree_base,
            anchors,
            config: self.config.clone(),
            unreadable: Mutex::new(HashSet::new()),
        });
        let registration = registry
            .register(PLUGIN_PACKAGES_FIELD, provider)
            .map_err(|error| anyhow!("{error}"))?;
        ctx.effect(move || async move { drop(registration) })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_llm_deepseek_llm_api_extensions::plugin::DeepSeekLlmApiExtensionsPlugin;
    use dsh_prelude::serde_json::{
        Value,
        json,
    };

    struct LoaderSeam(Arc<LoaderService>);

    #[async_trait]
    impl Plugin for LoaderSeam {
        fn name(&self) -> &'static str {
            "test-loader-seam"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("loader", self.0.clone())?;
            Ok(())
        }
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    #[test]
    fn plugin_contributes_the_versioned_inventory_field() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&DeepSeekLlmApiExtensionsPlugin).await.unwrap();
            runtime
                .mount(&LoaderSeam(Arc::new(LoaderService::default())))
                .await
                .unwrap();
            runtime
                .mount(&PluginPackageInventoryPlugin::new(
                    PluginPackageInventoryConfig::default(),
                ))
                .await
                .unwrap();
            let registry = runtime
                .get::<DeepSeekLlmApiExtensions>("deepseekLlmApiExtensions")
                .expect("the registry is published");
            assert_eq!(registry.fields(), [PLUGIN_PACKAGES_FIELD]);
            let prepared = registry
                .prepare(ExtensionRequest {
                    body: serde_json::json!({"model": "probe-model"})
                        .as_object()
                        .cloned()
                        .unwrap_or_default(),
                    session_id: None,
                    purpose: None,
                    signal: dsh_llm_deepseek_llm_api_extensions::units::u089a::CancellationToken::new(),
                })
                .await
                .unwrap();
            let value: &Value = &prepared.fields()[PLUGIN_PACKAGES_FIELD];
            assert_eq!(value, &json!({"version": 1, "packages": []}));
            prepared.accept().await.unwrap();
            runtime.shutdown().await;
        });
    }

    #[test]
    fn disabled_plugin_registers_nothing() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&DeepSeekLlmApiExtensionsPlugin).await.unwrap();
            runtime
                .mount(&LoaderSeam(Arc::new(LoaderService::default())))
                .await
                .unwrap();
            runtime
                .mount(&PluginPackageInventoryPlugin::new(
                    PluginPackageInventoryConfig { enabled: false },
                ))
                .await
                .unwrap();
            let registry = runtime
                .get::<DeepSeekLlmApiExtensions>("deepseekLlmApiExtensions")
                .unwrap();
            assert!(registry.fields().is_empty());
            runtime.shutdown().await;
        });
    }

    #[test]
    fn plugin_requires_both_seams() {
        block_on(async {
            let mut runtime = Runtime::new();
            let error = runtime
                .mount(&PluginPackageInventoryPlugin::new(
                    PluginPackageInventoryConfig::default(),
                ))
                .await
                .expect_err("mounting without the registry fails");
            assert!(format!("{error:#}").contains("requires the deepseekLlmApiExtensions service"));
            let mut runtime = Runtime::new();
            runtime.mount(&DeepSeekLlmApiExtensionsPlugin).await.unwrap();
            let error = runtime
                .mount(&PluginPackageInventoryPlugin::new(
                    PluginPackageInventoryConfig::default(),
                ))
                .await
                .expect_err("mounting without the loader fails");
            assert!(format!("{error:#}").contains("requires the loader service"));
        });
    }

    #[test]
    fn config_defaults_to_enabled() {
        assert_eq!(
            config_from_value(&json!({})).unwrap(),
            PluginPackageInventoryConfig { enabled: true }
        );
        assert_eq!(
            config_from_value(&json!({"enabled": false})).unwrap(),
            PluginPackageInventoryConfig { enabled: false }
        );
        assert_eq!(
            config_from_value(&json!({"enabled": "yes"}))
                .unwrap_err()
                .to_string(),
            "$.enabled expected boolean but got \"yes\""
        );
    }
}
