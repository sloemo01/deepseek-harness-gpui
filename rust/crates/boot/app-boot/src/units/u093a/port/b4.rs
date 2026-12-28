//! Native factories for the Web and LLM provider seams (`port-b4`).
//!
//! Each row's behaviour lives in its owning crate; this module owns only the
//! composition glue the legacy module used to perform: parse the row's config,
//! hand it to the crate's Cordis plugin, and bind it as a default factory so an
//! embedding launcher can still install a narrower test double first.

use std::sync::Arc;

use dsh_cordis::Plugin;
use dsh_llm_deepseek_llm_api_extensions::plugin::DeepSeekLlmApiExtensionsPlugin;
use dsh_llm_plugin_package_inventory_deepseek::plugin::{
    PluginPackageInventoryPlugin, config_from_value as inventory_config_from_value,
};
use dsh_mcp_mcp_resources::plugin::McpResourcesPlugin;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    serde_json::Value,
};
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};
use dsh_web_web::plugin::{WebConfig, WebPlugin};
use dsh_web_web_fetch_http::plugin::{FetchHttpConfig, FetchHttpPlugin};
use dsh_web_web_search_deepseek::plugin::{
    WebSearchDeepseekPlugin, config_from_value as search_config_from_value,
};

/// The rows this module binds, in composition order.
pub const ROWS: [&str; 6] = [
    "@deepseek-ai/dsh-web",
    "@deepseek-ai/dsh-web-fetch-http",
    "@deepseek-ai/dsh-web-search-deepseek",
    "@deepseek-ai/dsh-deepseek-llm-api-extensions",
    "@deepseek-ai/dsh-plugin-package-inventory-deepseek",
    "@deepseek-ai/dsh-mcp-resources",
];

/// `@deepseek-ai/dsh-web`: the `web` search and fetch provider registry.
struct WebFactory;

impl NativeFactory for WebFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(WebPlugin::new(WebConfig::from_value(
            &config,
        )?)))
    }
}

/// `@deepseek-ai/dsh-web-fetch-http`: the anonymous HTTP(S) fetch provider.
struct WebFetchHttpFactory(Vec<String>);

impl NativeFactory for WebFetchHttpFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config = FetchHttpConfig::from_value(&config)?;
        config.validate()?;
        Ok(Arc::new(FetchHttpPlugin::new(config)))
    }
}

/// `@deepseek-ai/dsh-web-search-deepseek`: the DeepSeek Messages search provider.
struct WebSearchDeepseekFactory(Vec<String>);

impl NativeFactory for WebSearchDeepseekFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(WebSearchDeepseekPlugin::new(
            search_config_from_value(&config)?,
        )))
    }
}

/// `@deepseek-ai/dsh-deepseek-llm-api-extensions`: the request-field registry.
struct DeepSeekLlmApiExtensionsFactory;

impl NativeFactory for DeepSeekLlmApiExtensionsFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row is a Service with no config schema; evaluating `!!js` here would
        // only pay bridge and worker startup cost for a discarded value.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(DeepSeekLlmApiExtensionsPlugin))
    }
}

/// `@deepseek-ai/dsh-plugin-package-inventory-deepseek`: the `dsh_plugin_packages` field.
struct PluginPackageInventoryFactory(Vec<String>);

impl NativeFactory for PluginPackageInventoryFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(PluginPackageInventoryPlugin::new(
            inventory_config_from_value(&config)?,
        )))
    }
}

/// `@deepseek-ai/dsh-mcp-resources`: scoped resource providers and the shared tools.
struct McpResourcesFactory(Vec<String>);

impl NativeFactory for McpResourcesFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row reads no config.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(McpResourcesPlugin))
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// Bind every row of this batch; each registration keeps a launcher-installed
/// factory. Returns the number of rows bound.
pub fn register(registry: &mut Registry) -> usize {
    registry.register_default(
        "@deepseek-ai/dsh-web",
        Arc::new(WebFactory) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-web-fetch-http",
        Arc::new(WebFetchHttpFactory(names(&["web"]))) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-web-search-deepseek",
        Arc::new(WebSearchDeepseekFactory(names(&["web", "deepseekAuth"])))
            as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-deepseek-llm-api-extensions",
        Arc::new(DeepSeekLlmApiExtensionsFactory) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-plugin-package-inventory-deepseek",
        Arc::new(PluginPackageInventoryFactory(names(&[
            "deepseekLlmApiExtensions",
            // The oracle also injects `agents` for the requesting agent's standing
            // preset; the native host has no `agentPresets.inspectCompositions`
            // equivalent yet, so only the two services the plugin uses are named.
            "loader",
        ]))) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-mcp-resources",
        Arc::new(McpResourcesFactory(names(&["tools"]))) as Arc<dyn NativeFactory>,
    );
    ROWS.len()
}

/// Fail loudly when a row this batch claims is not actually bound.
pub fn assert_registered(registry: &Registry) -> Result<()> {
    for row in ROWS {
        if !registry.has_native(row) {
            return Err(anyhow!("port-b4 row {row} has no native factory"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_batch_row_is_bound_exactly_once() {
        let mut registry = Registry::default();
        register(&mut registry);
        assert_registered(&registry).expect("all six rows are bound");
        assert_eq!(registry.native_factory_count(), ROWS.len());
    }

    #[test]
    fn factories_that_read_no_config_defer_interpolation() {
        assert!(DeepSeekLlmApiExtensionsFactory.defers_config_interpolation());
        assert!(McpResourcesFactory(Vec::new()).defers_config_interpolation());
        assert!(!WebFactory.defers_config_interpolation());
        assert!(!WebSearchDeepseekFactory(Vec::new()).defers_config_interpolation());
    }

    #[test]
    fn config_is_parsed_by_the_owning_crate() {
        assert_eq!(
            WebConfig::from_value(&dsh_prelude::serde_json::json!({}))
                .expect("defaults")
                .search_provider,
            None
        );
        assert!(
            WebSearchDeepseekFactory(Vec::new())
                .create(dsh_prelude::serde_json::json!({"maxUsages": 1}))
            .is_ok()
        );
    }
}
