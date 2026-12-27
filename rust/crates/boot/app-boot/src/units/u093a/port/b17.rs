//! Native factories for the Forge UI and terminal panel (`port-b17`).
//!
//! Both rows are optional bundles whose behaviour lives in their owning crates;
//! this module owns only the composition glue: parse the row's config through
//! the schema and hand it to the crate's Cordis plugin. `port-b18` declares this
//! module and binds the factories by package name, which is also what stops the
//! legacy modules from loading.
//!
//! The two rows need Host adapters that `port-b18` supplies at composition
//! time; until they exist the rows wait for them (the native analogue of a
//! Cordis `inject`) instead of mounting half-wired:
//!
//! - `@deepseek-ai/dsh-experimental-client-ui-forge` waits for
//!   `forgeWorktreeProjections` (`WorktreeProjectionRegistry`), the Session
//!   projection lane, and publishes `forgePanelSurface` for the native shell.
//!   Its `forgePanel` Remote methods stay on the legacy Host module: this
//!   factory must not be bound in a profile that mounts the forge WebView UI.
//! - `@deepseek-ai/dsh-terminal-panel` waits for `terminalPanelHost`
//!   (`PanelTerminalHost`), the adapter over the terminal controller and the
//!   Session's sandbox policy, and for the `terminals` registry, `tools`, and
//!   `systemPrompt` services its `apply` registers into.

use std::sync::Arc;

use dsh_cordis::Plugin;
use dsh_experimental_client_ui_forge::plugin::ForgePanelPlugin;
use dsh_experimental_terminal_panel::plugin::TerminalPanelPlugin;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    serde_json::Value,
};
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};

/// The rows this module binds, in composition order.
pub const ROWS: [&str; 2] = [
    "@deepseek-ai/dsh-experimental-client-ui-forge",
    "@deepseek-ai/dsh-terminal-panel",
];

/// `@deepseek-ai/dsh-experimental-client-ui-forge`: the panel's configuration,
/// its `forgeWorktree` projection registration, and its surface descriptor.
struct ForgePanelFactory(Vec<String>);

impl NativeFactory for ForgePanelFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ForgePanelPlugin::parse(config)?))
    }
}

/// `@deepseek-ai/dsh-terminal-panel`: the sidebar terminal backend, its
/// guidance section, and the read-only user-terminal tools.
struct TerminalPanelFactory(Vec<String>);

impl NativeFactory for TerminalPanelFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(TerminalPanelPlugin::parse(config)?))
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// Bind every row of this batch; each registration keeps a launcher-installed factory.
pub fn register(registry: &mut Registry) {
    registry.register_default(
        "@deepseek-ai/dsh-experimental-client-ui-forge",
        Arc::new(ForgePanelFactory(names(&[
            // The row's own `sessionProjections` inject is represented by this
            // narrow lane: configuration and slot registration need nothing
            // else, and the projection is the only service the row registers.
            "forgeWorktreeProjections",
        ]))) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-terminal-panel",
        Arc::new(TerminalPanelFactory(names(&[
            // `terminalController` and `sandboxPolicy` reach the row through
            // this adapter; the other three are the services it registers into.
            "terminalPanelHost",
            "terminals",
            "tools",
            "systemPrompt",
        ]))) as Arc<dyn NativeFactory>,
    );
}

/// Fail loudly when a row this batch claims is not actually bound.
pub fn assert_registered(registry: &Registry) -> Result<()> {
    for row in ROWS {
        if !registry.has_native(row) {
            return Err(anyhow!("port-b17 row {row} has no native factory"));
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
        assert_registered(&registry).expect("both rows are bound");
        assert_eq!(registry.native_factory_count(), ROWS.len());
    }

    #[test]
    fn both_factories_read_their_config() {
        assert!(!ForgePanelFactory(Vec::new()).defers_config_interpolation());
        assert!(!TerminalPanelFactory(Vec::new()).defers_config_interpolation());
    }

    #[test]
    fn factories_parse_config_through_the_owning_crate() {
        let forge = ForgePanelFactory(Vec::new())
            .create(json!({"maxCommits": 3}))
            .expect("forge defaults");
        assert_eq!(forge.name(), "forge-panel");
        assert!(
            ForgePanelFactory(Vec::new())
                .create(json!({"gitCommand": ""}))
                .is_err(),
            "the controller's constructor check runs at composition time"
        );

        let panel = TerminalPanelFactory(Vec::new())
            .create(json!({"backendType": "panel"}))
            .expect("terminal panel defaults");
        assert_eq!(panel.name(), "terminal-panel");
        assert!(
            TerminalPanelFactory(Vec::new())
                .create(json!({"promptSilenceMs": 5_000}))
                .is_err(),
            "the timing rules run at composition time"
        );
    }

    #[test]
    fn factories_name_the_services_their_plugins_read() {
        let forge = ForgePanelFactory(names(&["forgeWorktreeProjections"]));
        assert_eq!(forge.required_services(), ["forgeWorktreeProjections"]);
        let panel = TerminalPanelFactory(names(&[
            "terminalPanelHost",
            "terminals",
            "tools",
            "systemPrompt",
        ]));
        assert_eq!(panel.required_services().len(), 4);
        assert!(
            panel
                .required_services()
                .iter()
                .any(|name| name == "terminals")
        );
    }
}
