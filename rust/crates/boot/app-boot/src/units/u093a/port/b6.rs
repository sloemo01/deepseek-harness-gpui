//! Native factories for batch `port-b6` (terminal controller and workspace files).
//!
//! Both rows are Remote namespaces whose wire surface is registered by the Host
//! composition that owns the Typert dispatcher, so what these factories mount is
//! each row's service: `terminalController` and `workspaceFiles`. Each row also
//! needs one host port the plugin context cannot supply — the execution
//! environment for terminals, the composed filesystem and its watcher for
//! workspace files — and arrives through [`B6Wiring`].
//!
//! A row whose port the composition did not supply stays unregistered, so a
//! composition without that subsystem still mounts the rest.

use std::sync::Arc;

use crate::units::u093a::{NativeFactory, Registry};
use dsh_api_terminal_controller::plugin::{
    PLUGIN_NAME as TERMINAL_CONTROLLER, TerminalControllerPlugin,
    config_from_value as terminal_controller_config,
};
use dsh_api_terminal_controller::units::u004b::controller::TerminalHostRuntime;
use dsh_api_workspace_files::plugin::{
    PLUGIN_NAME as WORKSPACE_FILES, WorkspaceFilesConfig, WorkspaceFilesHost, WorkspaceFilesPlugin,
};
use dsh_cordis::{EVENT_PLANE_SERVICE_KEY, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::serde_json::Value;

/// Row names owned by this batch, in bundle order.
pub const B6_ROWS: [&str; 2] = [
    "@deepseek-ai/dsh-api-terminal-controller",
    "@deepseek-ai/dsh-api-workspace-files",
];

/// Rows this module binds to a native factory.
pub const B6_NATIVE_ROWS: [&str; 2] = [
    "@deepseek-ai/dsh-api-terminal-controller",
    "@deepseek-ai/dsh-api-workspace-files",
];

/// Host ports the two rows cannot resolve from the plugin context.
#[derive(Default)]
pub struct B6Wiring {
    /// Shell discovery, PTY allocation, sandbox confinement and the working
    /// directory behind `terminalController`.
    pub terminal_runtime: Option<Arc<dyn TerminalHostRuntime>>,
    /// The composed filesystem and the per-target watcher behind
    /// `workspaceFiles`.
    pub workspace_files_host: Option<Arc<dyn WorkspaceFilesHost>>,
}

/// Register every row this batch binds natively and return the count.
pub fn register_b6_factories(registry: &mut Registry, wiring: B6Wiring) -> usize {
    let mut count = 0;
    if let Some(runtime) = wiring.terminal_runtime {
        registry.register_default(
            "@deepseek-ai/dsh-api-terminal-controller",
            Arc::new(TerminalControllerFactory::new(runtime)),
        );
        count += 1;
    }
    if let Some(host) = wiring.workspace_files_host {
        registry.register_default(
            "@deepseek-ai/dsh-api-workspace-files",
            Arc::new(WorkspaceFilesFactory::new(host)),
        );
        count += 1;
    }
    count
}

/// The terminal row reads its limits and optional shell profile, so the loader
/// interpolates its config before `create`.
struct TerminalControllerFactory {
    runtime: Arc<dyn TerminalHostRuntime>,
}

impl TerminalControllerFactory {
    fn new(runtime: Arc<dyn TerminalHostRuntime>) -> Self {
        Self { runtime }
    }
}

impl NativeFactory for TerminalControllerFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config = terminal_controller_config(&config)
            .map_err(|error| anyhow!("{TERMINAL_CONTROLLER} config: {error}"))?;
        Ok(Arc::new(TerminalControllerPlugin::new(
            config,
            self.runtime.clone(),
        )))
    }
}

/// The workspace-files row reads its page, listing and search caps, and its
/// `fs/observed` projection needs the activation event plane.
struct WorkspaceFilesFactory {
    host: Arc<dyn WorkspaceFilesHost>,
    required: [String; 1],
}

impl WorkspaceFilesFactory {
    fn new(host: Arc<dyn WorkspaceFilesHost>) -> Self {
        Self {
            host,
            required: [EVENT_PLANE_SERVICE_KEY.to_owned()],
        }
    }
}

impl NativeFactory for WorkspaceFilesFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config = WorkspaceFilesConfig::from_value(&config)
            .map_err(|error| anyhow!("{WORKSPACE_FILES} config: {error}"))?;
        Ok(Arc::new(WorkspaceFilesPlugin::new(
            config,
            self.host.clone(),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_batch_names_both_rows() {
        assert_eq!(B6_ROWS, B6_NATIVE_ROWS);
        assert_eq!(
            B6_ROWS,
            [
                "@deepseek-ai/dsh-api-terminal-controller",
                "@deepseek-ai/dsh-api-workspace-files",
            ]
        );
    }

    #[test]
    fn a_row_without_its_host_port_stays_unregistered() {
        let mut registry = Registry::default();
        assert_eq!(register_b6_factories(&mut registry, B6Wiring::default()), 0);
        for row in B6_ROWS {
            assert!(
                !registry.has_native(row),
                "{row} keeps its legacy module until its host port exists"
            );
        }
    }
}
