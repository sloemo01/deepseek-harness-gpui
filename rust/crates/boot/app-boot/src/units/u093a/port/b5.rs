//! Native factories for batch `port-b5` (recommendations and the workspace
//! dependency tool).
//!
//! `@deepseek-ai/dsh-tool-workspace-dependencies` registers
//! `load_workspace_dependencies` from its `{source, root}` config, so its
//! factory interpolates config exactly as the Loader does.
//! `@deepseek-ai/dsh-plugin-recommendations` reads no config: it resolves the
//! profile owner and the skill registry from the context at apply time, and its
//! card kind is handed to the action-card owner through
//! [`CardKinds`].
//! `@deepseek-ai/dsh-creation-recommendations` is not bound here: the native
//! host exposes neither a disposable agent-lifecycle observer nor a disposable
//! tool guard, so the row's turn-boundary recovery and its `plugin_manager`
//! guard cannot be torn down. See `ds-reports/port-b5.md`.

use std::sync::Arc;

use crate::units::u093a::{NativeFactory, Registry};
use dsh_cordis::Plugin;
use dsh_extensions_plugin_recommendations::plugin::{CardKinds, PluginRecommendationsPlugin};
use dsh_extensions_plugin_recommendations::units::u102a::PluginManager as BundleCatalog;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    serde_json::Value,
};
use dsh_skill_tool_workspace_dependencies::plugin::WorkspaceDependenciesPlugin;
use dsh_skill_tool_workspace_dependencies::units::u033c::Config as WorkspaceDependenciesConfig;

/// Row names owned by this batch, in bundle order.
pub const B5_ROWS: [&str; 3] = [
    "@deepseek-ai/dsh-creation-recommendations",
    "@deepseek-ai/dsh-plugin-recommendations",
    "@deepseek-ai/dsh-tool-workspace-dependencies",
];

/// Rows this module binds to a native factory.
pub const B5_NATIVE_ROWS: [&str; 2] = [
    "@deepseek-ai/dsh-plugin-recommendations",
    "@deepseek-ai/dsh-tool-workspace-dependencies",
];

/// Rows this batch leaves on the legacy runtime. The page-creation row needs a
/// disposable agent-lifecycle observer and a disposable pre-execute guard,
/// neither of which the native host offers yet, so its module keeps running.
pub const B5_UNBOUND_ROWS: [&str; 1] = ["@deepseek-ai/dsh-creation-recommendations"];

/// The card-kind owner this batch's recommendation rows register into.
pub type B5CardKinds = Arc<dyn CardKinds>;

/// Host facts the recommendation row cannot resolve from its own config.
///
/// The bundle catalog is the profile owner's `pluginManager`; `app-boot` cannot
/// name that crate (it depends on `app-boot`), so the composition supplies the
/// adapter. Without it the row stays on the legacy runtime.
#[derive(Default)]
pub struct B5Wiring {
    pub bundles: Option<Arc<dyn BundleCatalog>>,
    pub card_kinds: Option<B5CardKinds>,
}

struct WorkspaceDependenciesFactory;

impl NativeFactory for WorkspaceDependenciesFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: WorkspaceDependenciesConfig = dsh_prelude::serde_json::from_value(config)?;
        Ok(Arc::new(
            WorkspaceDependenciesPlugin::new(config).map_err(|error| anyhow!(error))?,
        ))
    }
}

struct PluginRecommendationsFactory {
    bundles: Arc<dyn BundleCatalog>,
    card_kinds: Option<B5CardKinds>,
}

impl NativeFactory for PluginRecommendationsFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row reads no config; evaluating `!!js` here would only pay bridge
        // and worker startup cost for a discarded value.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(PluginRecommendationsPlugin::new(
            self.bundles.clone(),
            self.card_kinds.clone(),
        )))
    }
}

/// Register every row this batch binds natively and return the count.
///
/// `card_kinds` is the action-card owner's kind registry; without it the
/// recommendation row still publishes its service and skill but offers no
/// card, exactly as a composition without an action-card service behaves.
pub fn register_b5_factories(registry: &mut Registry, wiring: B5Wiring) -> usize {
    registry.register_default(
        "@deepseek-ai/dsh-tool-workspace-dependencies",
        Arc::new(WorkspaceDependenciesFactory),
    );
    let mut count = 1;
    if let Some(bundles) = wiring.bundles {
        registry.register_default(
            "@deepseek-ai/dsh-plugin-recommendations",
            Arc::new(PluginRecommendationsFactory {
                bundles,
                card_kinds: wiring.card_kinds,
            }),
        );
        count += 1;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_extensions_plugin_recommendations::plugin::PLUGIN_NAME as PLUGIN_RECOMMENDATIONS_NAME;
    use dsh_prelude::{async_trait, serde_json::json};
    use dsh_skill_tool_workspace_dependencies::plugin::PLUGIN_NAME as WORKSPACE_DEPENDENCIES_NAME;

    #[test]
    fn the_batch_binds_the_rows_it_implements() {
        assert_eq!(B5_ROWS.len(), 3);
        assert_eq!(B5_NATIVE_ROWS.len(), 2);
        for row in B5_NATIVE_ROWS {
            assert!(B5_ROWS.contains(&row), "{row} is not a batch row");
        }
        for row in B5_UNBOUND_ROWS {
            assert!(B5_ROWS.contains(&row), "{row} is not a batch row");
        }
    }

    #[test]
    fn the_workspace_dependency_row_reads_its_payload_config() {
        let factory = WorkspaceDependenciesFactory;
        assert!(!factory.defers_config_interpolation());
        let plugin = factory
            .create(json!({"source": "/payload", "root": null}))
            .unwrap();
        assert_eq!(plugin.name(), WORKSPACE_DEPENDENCIES_NAME);
        let plugin = factory
            .create(json!({"source": "/payload", "root": "/runtime"}))
            .unwrap();
        assert_eq!(plugin.name(), WORKSPACE_DEPENDENCIES_NAME);
    }

    #[test]
    fn the_workspace_dependency_row_rejects_a_relative_payload() {
        let failure = WorkspaceDependenciesFactory
            .create(json!({"source": "payload"}))
            .err()
            .expect("relative source is rejected at load");
        assert_eq!(
            failure.to_string(),
            "workspace dependencies: source and root must be absolute paths"
        );
    }

    struct EmptyCatalog;

    #[async_trait]
    impl dsh_extensions_plugin_recommendations::units::u102a::Catalog for EmptyCatalog {
        async fn list_bundles(
            &self,
        ) -> Result<Vec<dsh_extensions_plugin_recommendations::units::u102a::Bundle>> {
            Ok(Vec::new())
        }
    }

    impl dsh_extensions_plugin_recommendations::units::u102a::PluginManager for EmptyCatalog {
        fn enable(
            &self,
            _bundle: &str,
        ) -> Result<dsh_cordis::BoxFuture<'static, Result<dsh_extensions_plugin_recommendations::units::u102a::ChangeResult>>>
        {
            Ok(Box::pin(async { Err(anyhow!("no bundles")) }))
        }
    }

    fn empty_catalog() -> Arc<dyn dsh_extensions_plugin_recommendations::units::u102a::PluginManager> {
        Arc::new(EmptyCatalog)
    }

    #[test]
    fn the_recommendation_row_defers_unused_config_and_names_itself() {
        let factory = PluginRecommendationsFactory {
            bundles: empty_catalog(),
            card_kinds: None,
        };
        assert!(factory.defers_config_interpolation());
        assert!(factory.required_services().is_empty());
        let plugin = factory.create(Value::Null).unwrap();
        assert_eq!(plugin.name(), PLUGIN_RECOMMENDATIONS_NAME);
    }

    #[test]
    fn registering_claims_both_native_rows_once() {
        let mut registry = Registry::default();
        let wiring = || B5Wiring {
            bundles: Some(empty_catalog()),
            card_kinds: None,
        };
        assert_eq!(register_b5_factories(&mut registry, wiring()), 2);
        assert!(registry.has_native("@deepseek-ai/dsh-tool-workspace-dependencies"));
        assert!(registry.has_native("@deepseek-ai/dsh-plugin-recommendations"));
        assert!(!registry.has_native("@deepseek-ai/dsh-creation-recommendations"));
        // `register_default` keeps a factory the launcher installed first.
        assert_eq!(register_b5_factories(&mut registry, wiring()), 2);
    }

    #[test]
    fn a_row_without_its_bundle_catalog_stays_unregistered() {
        let mut registry = Registry::default();
        assert_eq!(
            register_b5_factories(&mut registry, B5Wiring::default()),
            1
        );
        assert!(registry.has_native("@deepseek-ai/dsh-tool-workspace-dependencies"));
        assert!(
            !registry.has_native("@deepseek-ai/dsh-plugin-recommendations"),
            "the recommendation row keeps its legacy module until the profile owner supplies a catalog"
        );
    }

    #[test]
    fn a_second_registration_keeps_the_installed_factory() {
        let mut registry = Registry::default();
        let wiring = || B5Wiring {
            bundles: Some(empty_catalog()),
            card_kinds: None,
        };
        register_b5_factories(&mut registry, wiring());
        let installed = registry.native_factory_count();
        register_b5_factories(&mut registry, wiring());
        assert_eq!(registry.native_factory_count(), installed);
    }
}
