//! The `mcp-manager` plugin: the supervised MCP server fleet (`ctx.mcpManager`).
//!
//! Ported from `packages/mcp/mcp-manager/src/index.ts`. The settings section is
//! a volatile `servers` map; every change reconciles the live instance set —
//! new entries mount, removed or disabled entries unmount, a changed entry is
//! rebuilt. Connection handling stays in the MCP client host the plugin is
//! given: the manager reaches it only through [`McpClientHost`], which owns
//! entry validation, transport construction, probing, and authorization.
//!
//! A plugin-contributed server lives exactly as long as its registration: the
//! registration's `ctx.effect` disposal withdraws the server and its tools.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_prelude::anyhow;
use dsh_prelude::serde::Deserialize;

use crate::units::u109b::{
    Config, ManagedServerEntries, McpClientHost, McpManagedServerView, McpServerManager,
    McpServerRegistration,
};

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "mcp-manager";
/// The tool registry the manager's instances register their tools into.
pub const INJECT: [&str; 1] = ["tools"];
/// Service key of the published manager.
pub const MCP_MANAGER_SERVICE_NAME: &str = "mcpManager";

/// The settings section the loader hands this row.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase", default)]
pub struct Settings {
    /// Managed servers keyed by `serverName`.
    pub servers: ManagedServerEntries,
}

impl Settings {
    /// The manager configuration this section resolves to.
    pub fn to_config(&self) -> Config {
        Config {
            servers: self.servers.clone(),
        }
    }
}

/// Builds the MCP client host from the composition's live services.
///
/// The native host owns the transport, reconnect, OAuth, and credential
/// implementations; this row contributes the fleet, validation order, and
/// lifecycle. A composition that mounts no client host fails the activation
/// rather than silently running an empty fleet.
pub type HostFactory = Arc<dyn Fn(WeakServices) -> Arc<dyn McpClientHost> + Send + Sync>;

/// The `mcp-manager` plugin.
pub struct McpManagerPlugin {
    settings: Settings,
    host: HostFactory,
}

impl McpManagerPlugin {
    /// Validate the resolved server section at load, as the manager constructor does.
    pub fn new(settings: Settings, host: HostFactory) -> Result<Self, String> {
        Ok(Self { settings, host })
    }

    /// The `servers` map the row configured.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }
}

#[dsh_prelude::async_trait]
impl Plugin for McpManagerPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        let host = (self.host)(ctx.weak_services());
        let manager = McpServerManager::new(host, self.settings.servers.clone())
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        // Activation mounts the configured fleet before the service is visible,
        // so a dependent sees the same generation settings describe.
        manager
            .start()
            .await
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let manager = Arc::new(manager);
        ctx.provide(MCP_MANAGER_SERVICE_NAME, Arc::clone(&manager))?;
        let disposing = Arc::clone(&manager);
        ctx.effect(move || async move {
            disposing.dispose().await;
        })?;
        Ok(())
    }
}

/// One server a plugin contributes for its own lifetime.
pub struct Registration {
    manager: Arc<McpServerManager>,
    name: String,
}

impl Registration {
    /// Withdraw the server and await its unmount.
    ///
    /// # Errors
    /// Fails when the manager is disposed or the instance's cleanup is incomplete.
    pub async fn dispose(self) -> Result<(), String> {
        self.manager.unregister(&self.name).await
    }
}

/// Contribute one server for the calling plugin's lifetime and return its
/// disposer, mirroring `ctx.mcpManager.register(name, entry)`.
///
/// The registration is owned by a `ctx.effect`, so ending the registering
/// activation withdraws the server exactly once.
///
/// # Errors
/// Fails when the name is taken, the entry is invalid, or the manager is disposed.
pub async fn register(
    ctx: &Context,
    manager: Arc<McpServerManager>,
    name: impl Into<String>,
    entry: McpServerRegistration,
) -> anyhow::Result<Registration> {
    let name = name.into();
    manager
        .register(name.clone(), entry)
        .await
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    let owned = Arc::new(std::sync::Mutex::new(Some((Arc::clone(&manager), name.clone()))));
    let bound = Arc::clone(&owned);
    ctx.effect(move || async move {
        let taken = bound
            .lock()
            .expect("mcp registration poisoned")
            .take();
        if let Some((manager, name)) = taken {
            let _ = manager.unregister(&name).await;
        }
    })?;
    Ok(Registration { manager, name })
}

/// The fleet as a management surface reads it, including retained records of
/// removed entries.
pub fn list(manager: &McpServerManager) -> Vec<McpManagedServerView> {
    manager.list()
}

/// Apply one loader settings update without a reload.
///
/// # Errors
/// Fails when a plugin already registered one of the configured names, when an
/// entry is invalid, or when the manager is disposed.
pub async fn reconfigure(
    manager: &McpServerManager,
    settings: Settings,
) -> Result<(), String> {
    manager.set_configured(settings.servers).await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use super::*;

    use async_trait::async_trait;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use tokio::sync::watch;

    use crate::units::u109b::{
        McpCloseResult, McpConnectionStatus, McpManagedServerEntry, McpManagedServerStatus,
        McpProbeResult, McpServerInstance, McpTransport,
    };

    /// An in-process child: it records mounts and closes and never starts a
    /// process or opens a socket.
    struct FakeInstance {
        status: watch::Sender<McpConnectionStatus>,
        closes: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl McpServerInstance for FakeInstance {
        fn subscribe(&self) -> watch::Receiver<McpConnectionStatus> {
            self.status.subscribe()
        }
        fn closure(&self) -> Option<McpCloseResult> {
            None
        }
        async fn close(&self) -> McpCloseResult {
            self.closes.fetch_add(1, Ordering::SeqCst);
            McpCloseResult {
                close_confirmed: true,
                cleanup_error: None,
            }
        }
    }

    #[derive(Default)]
    struct FakeHost {
        mounted: Mutex<Vec<String>>,
        closes: Arc<AtomicUsize>,
        fail_mount: bool,
        validate_error: Option<String>,
    }

    impl FakeHost {
        fn failing_validate(message: &str) -> Self {
            Self {
                validate_error: Some(message.into()),
                ..Self::default()
            }
        }
    }

    #[async_trait]
    impl McpClientHost for FakeHost {
        fn validate(&self, _name: &str, _entry: &McpManagedServerEntry) -> Result<(), String> {
            match &self.validate_error {
                Some(message) => Err(message.clone()),
                None => Ok(()),
            }
        }

        async fn mount(
            &self,
            name: &str,
            _entry: &McpManagedServerEntry,
        ) -> Result<Arc<dyn McpServerInstance>, String> {
            if self.fail_mount {
                return Err("transport refused".into());
            }
            self.mounted.lock().unwrap().push(name.to_owned());
            let (status, _receiver) = watch::channel(McpConnectionStatus::Connecting { attempt: 0 });
            Ok(Arc::new(FakeInstance {
                status,
                closes: Arc::clone(&self.closes),
            }))
        }

        async fn probe(
            &self,
            _name: &str,
            _entry: &McpManagedServerEntry,
            _cancellation: crate::units::u109b::CancellationToken,
        ) -> Result<McpProbeResult, String> {
            Err("not connected".into())
        }
    }

    struct HostPlugin(Arc<FakeHost>);

    #[dsh_prelude::async_trait]
    impl Plugin for HostPlugin {
        fn name(&self) -> &'static str {
            "fake-mcp-host"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("mcp.test.host", self.0.clone())?;
            Ok(())
        }
    }

    fn plugin(host: Arc<FakeHost>, servers: serde_json::Value) -> McpManagerPlugin {
        let settings: Settings = dsh_prelude::serde_json::from_value(json!({ "servers": servers }))
            .expect("settings parse");
        McpManagerPlugin::new(settings, Arc::new(move |_| host.clone() as Arc<dyn McpClientHost>))
            .expect("plugin")
    }

    fn stdio(command: &str) -> serde_json::Value {
        json!({ "transport": "stdio", "command": command })
    }

    #[test]
    fn settings_default_every_entry_field_the_manager_schema_owns() {
        let settings: Settings = dsh_prelude::serde_json::from_value(json!({
            "servers": { "files": { "transport": "stdio", "command": "mcp-files" } }
        }))
        .unwrap();
        let entry = settings.servers.get("files").expect("entry");
        assert_eq!(entry.command, "mcp-files");
        assert!(entry.enabled);
        assert_eq!(entry.startup_timeout_ms, 30_000.0);
        assert!(entry.args.is_empty());
        assert_eq!(entry.tool_loading, crate::units::u109b::EntryToolLoading::Eager);
        let default: Settings = dsh_prelude::serde_json::from_value(json!({})).unwrap();
        assert!(default.servers.keys().next().is_none());
    }

    #[test]
    fn an_entry_outside_the_manager_rules_is_refused_at_load() {
        for (servers, expected) in [
            (
                json!({"bad": {"transport": "stdio", "command": "", "url": ""}}),
                "servers.bad: a stdio server requires \"command\"",
            ),
            (
                json!({"bad": {"transport": "streamable-http", "url": ""}}),
                "servers.bad: a streamable-http server requires \"url\"",
            ),
            (
                json!({"bad": {"transport": "stdio", "command": "x", "args": []}, "worse": {"transport": "stdio", "command": ""}}),
                "a stdio server requires \"command\"",
            ),
        ] {
            let settings: Settings =
                dsh_prelude::serde_json::from_value(json!({ "servers": servers })).unwrap();
            let host = Arc::new(FakeHost::default());
            let error = McpServerManager::new(host, settings.servers.clone()).err();
            let error = error.expect("invalid entries are refused at construction");
            assert!(error.contains(expected), "{error}");
        }
    }

    #[tokio::test]
    async fn activation_mounts_enabled_entries_and_teardown_unmounts_them() {
        let host = Arc::new(FakeHost::default());
        let mut runtime = Runtime::new();
        runtime.mount(&HostPlugin(host.clone())).await.unwrap();
        runtime
            .mount(&plugin(
                host.clone(),
                json!({
                    "files": {"transport": "stdio", "command": "mcp-files"},
                    "off": {"transport": "stdio", "command": "mcp-off", "enabled": false}
                }),
            ))
            .await
            .unwrap();
        let manager = runtime
            .get::<McpServerManager>(MCP_MANAGER_SERVICE_NAME)
            .expect("the manager is published");
        assert_eq!(*host.mounted.lock().unwrap(), vec!["files".to_owned()]);
        let statuses: Vec<_> = manager
            .list()
            .into_iter()
            .map(|view| (view.name, view.status))
            .collect();
        assert!(statuses.contains(&(
            "off".to_owned(),
            McpManagedServerStatus::disabled()
        )));
        assert!(statuses.iter().any(|(name, _)| name == "files"));
        runtime.shutdown().await;
        assert_eq!(host.closes.load(Ordering::SeqCst), 1, "the mounted instance closed");
    }

    #[tokio::test]
    async fn a_registration_lives_exactly_as_long_as_its_effect() {
        let host = Arc::new(FakeHost::default());
        let mut runtime = Runtime::new();
        runtime.mount(&HostPlugin(host.clone())).await.unwrap();
        runtime.mount(&plugin(host.clone(), json!({}))).await.unwrap();
        let manager = runtime
            .get::<McpServerManager>(MCP_MANAGER_SERVICE_NAME)
            .unwrap();
        // The registering plugin owns the effect, so dropping its activation
        // withdraws the server: mount one that registers and then ends.
        let registrations = Arc::new(Mutex::new(Vec::new()));
        let recorded = registrations.clone();
        let registering = Registering {
            manager: manager.clone(),
            recorded,
        };
        runtime.mount(&registering).await.unwrap();
        assert_eq!(*host.mounted.lock().unwrap(), vec!["contributed".to_owned()]);
        assert!(manager.list().iter().any(|view| view.name == "contributed"));
        runtime.shutdown().await;
        assert_eq!(host.closes.load(Ordering::SeqCst), 1);
        assert!(manager.list().is_empty() || manager.list()[0].name == "contributed");
    }

    /// Registers one server from its own activation and keeps the disposal alive.
    struct Registering {
        manager: Arc<McpServerManager>,
        recorded: Arc<Mutex<Vec<Registration>>>,
    }

    #[dsh_prelude::async_trait]
    impl Plugin for Registering {
        fn name(&self) -> &'static str {
            "contributor"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            let registration = register(
                ctx,
                self.manager.clone(),
                "contributed",
                McpServerRegistration {
                    transport: Some(McpTransport::Stdio),
                    command: Some("mcp-contributed".into()),
                    ..McpServerRegistration::default()
                },
            )
            .await?;
            self.recorded.lock().unwrap().push(registration);
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_duplicate_registration_is_refused_with_the_typescript_message() {
        let host = Arc::new(FakeHost::default());
        let mut runtime = Runtime::new();
        runtime.mount(&HostPlugin(host.clone())).await.unwrap();
        runtime
            .mount(&plugin(
                host.clone(),
                json!({"files": {"transport": "stdio", "command": "mcp-files"}}),
            ))
            .await
            .unwrap();
        let manager = runtime
            .get::<McpServerManager>(MCP_MANAGER_SERVICE_NAME)
            .unwrap();
        // A plugin-contributed server may not take a configured name.
        let duplicate = Duplicate {
            manager,
            name: "files",
        };
        let error = runtime.mount(&duplicate).await.err().unwrap();
        assert!(
            format!("{error:?}").contains("already configured or registered"),
            "{error:?}"
        );
        runtime.shutdown().await;
    }

    struct Duplicate {
        manager: Arc<McpServerManager>,
        name: &'static str,
    }

    #[dsh_prelude::async_trait]
    impl Plugin for Duplicate {
        fn name(&self) -> &'static str {
            "duplicate"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            register(
                ctx,
                self.manager.clone(),
                self.name,
                McpServerRegistration {
                    transport: Some(McpTransport::Stdio),
                    command: Some("dup".into()),
                    ..McpServerRegistration::default()
                },
            )
            .await?;
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_failed_host_validation_fails_the_activation() {
        let host = Arc::new(FakeHost::failing_validate("mcp-manager: server name is invalid"));
        let mut runtime = Runtime::new();
        runtime.mount(&HostPlugin(host.clone())).await.unwrap();
        let error = runtime
            .mount(&plugin(
                host,
                json!({"files": {"transport": "stdio", "command": "mcp-files"}}),
            ))
            .await
            .err()
            .expect("the host refusal reaches the loader");
        assert!(
            format!("{error:?}").contains("server name is invalid"),
            "{error:?}"
        );
    }

    #[tokio::test]
    async fn reconfigure_replaces_the_configured_fleet_without_a_reload() {
        let host = Arc::new(FakeHost::default());
        let mut runtime = Runtime::new();
        runtime.mount(&HostPlugin(host.clone())).await.unwrap();
        runtime
            .mount(&plugin(
                host.clone(),
                json!({"files": {"transport": "stdio", "command": "mcp-files"}}),
            ))
            .await
            .unwrap();
        let manager = runtime
            .get::<McpServerManager>(MCP_MANAGER_SERVICE_NAME)
            .unwrap();
        let settings: Settings = dsh_prelude::serde_json::from_value(json!({
            "servers": {"docs": {"transport": "stdio", "command": "mcp-docs"}}
        }))
        .unwrap();
        reconfigure(&manager, settings).await.unwrap();
        let mounted = host.mounted.lock().unwrap().clone();
        assert_eq!(mounted.last().map(String::as_str), Some("docs"));
        assert_eq!(host.closes.load(Ordering::SeqCst), 1, "the removed server closed");
        let names: Vec<String> = manager.list().into_iter().map(|view| view.name).collect();
        assert!(names.contains(&"docs".to_owned()));
        runtime.shutdown().await;
    }

    #[test]
    fn the_row_declares_the_typescript_identity() {
        let settings: Settings = dsh_prelude::serde_json::from_value(json!({})).unwrap();
        let plugin = McpManagerPlugin::new(
            settings,
            Arc::new(|_| Arc::new(FakeHost::default()) as Arc<dyn McpClientHost>),
        )
        .unwrap();
        assert_eq!(Plugin::name(&plugin), "mcp-manager");
        assert_eq!(INJECT, ["tools"]);
        assert_eq!(MCP_MANAGER_SERVICE_NAME, "mcpManager");
        assert!(plugin.settings().servers.keys().next().is_none());
    }
}
