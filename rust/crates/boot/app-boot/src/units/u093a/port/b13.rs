//! Native factories for the Forge providers (`port-b13`).
//!
//! Each row's behaviour lives in its owning crate; this module owns only the
//! composition glue the legacy module used to perform: parse the row's config,
//! hand it to the crate's Cordis plugin, and bind it as a default factory so an
//! embedding launcher can still install a narrower test double first.
//!
//! The rows are an optional bundle: `forge` publishes the provider registry,
//! `forge-github` and `forge-gitlab` register one provider each, and
//! `forge-session` binds change requests to Sessions.

use std::sync::Arc;

use dsh_cordis::Plugin;
use dsh_experimental_forge::plugin::ForgePlugin;
use dsh_experimental_forge_github::plugin::ForgeGithubPlugin;
use dsh_experimental_forge_gitlab::plugin::ForgeGitlabPlugin;
use dsh_experimental_forge_session::plugin::ForgeSessionPlugin;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    serde_json::Value,
};
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};

/// The rows this module binds, in composition order.
pub const ROWS: [&str; 4] = [
    "@deepseek-ai/dsh-experimental-forge",
    "@deepseek-ai/dsh-experimental-forge-github",
    "@deepseek-ai/dsh-forge-gitlab",
    "@deepseek-ai/dsh-experimental-forge-session",
];

/// `@deepseek-ai/dsh-experimental-forge`: the provider registry and polling loop.
struct ForgeFactory;

impl NativeFactory for ForgeFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ForgePlugin::from_value(&config)?))
    }
}

/// `@deepseek-ai/dsh-experimental-forge-github`: the `gh`-backed provider.
struct ForgeGithubFactory(Vec<String>);

impl NativeFactory for ForgeGithubFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ForgeGithubPlugin::from_value(&config)?))
    }
}

/// `@deepseek-ai/dsh-forge-gitlab`: the `glab`-backed provider.
struct ForgeGitlabFactory(Vec<String>);

impl NativeFactory for ForgeGitlabFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ForgeGitlabPlugin::from_value(&config)?))
    }
}

/// `@deepseek-ai/dsh-experimental-forge-session`: Session change-request bindings.
struct ForgeSessionFactory(Vec<String>);

impl NativeFactory for ForgeSessionFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ForgeSessionPlugin::from_value(&config)?))
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// Bind every row of this batch; each registration keeps a launcher-installed
/// factory. Returns the number of rows bound.
pub fn register(registry: &mut Registry) -> usize {
    registry.register_default(
        "@deepseek-ai/dsh-experimental-forge",
        Arc::new(ForgeFactory) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-experimental-forge-github",
        Arc::new(ForgeGithubFactory(names(&["forge"]))) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-forge-gitlab",
        Arc::new(ForgeGitlabFactory(names(&["forge"]))) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-experimental-forge-session",
        Arc::new(ForgeSessionFactory(names(&[
            "forge",
            "sessions",
            "sessionProjections",
        ]))) as Arc<dyn NativeFactory>,
    );
    ROWS.len()
}

/// Fail loudly when a row this batch claims is not actually bound.
pub fn assert_registered(registry: &Registry) -> Result<()> {
    for row in ROWS {
        if !registry.has_native(row) {
            return Err(anyhow!("port-b13 row {row} has no native factory"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    #[test]
    fn every_batch_row_is_bound_exactly_once() {
        let mut registry = Registry::default();
        register(&mut registry);
        assert_registered(&registry).expect("all four rows are bound");
        assert_eq!(registry.native_factory_count(), ROWS.len());
    }

    #[test]
    fn the_rows_read_their_config() {
        // The registry validates the cadence before the plugin is built.
        assert_eq!(
            ForgeFactory
                .create(json!({"activeIntervalMs": 0}))
                .err()
                .expect("rejected cadence")
                .to_string(),
            "forge: activeIntervalMs must be a positive integer no greater than 2147483647"
        );
        assert!(
            ForgeFactory
                .create(json!({"activeIntervalMs": 1_000, "maxBackoffMs": 2_000}))
                .is_ok()
        );
        assert!(
            ForgeGithubFactory(Vec::new())
                .create(json!({"hosts": []}))
                .is_err()
        );
        assert!(
            ForgeGitlabFactory(Vec::new())
                .create(json!({}))
                .is_ok()
        );
        assert!(
            ForgeSessionFactory(Vec::new())
                .create(json!({"discoveryTimeoutMs": 5_000}))
                .is_ok()
        );
    }
}
