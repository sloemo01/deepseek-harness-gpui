//! Cordis face of `@deepseek-ai/dsh-cli-account`.
//!
//! The oracle plugin is the `CliAccounts` service published as `cliAccounts`.
//! It reads one setting (`commandTimeoutMs`), injects `subprocess` and
//! `systemPrompt`, and registers a plugin's account on the Plugins page only
//! while `connectorAccounts` is mounted. This module owns that mounting and the
//! two host adapters; the registration lifecycle itself is the crate's
//! behaviour library.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};

use crate::units::u028a::context::{
    CliPathContextRegistry, PromptContextDisposer, PromptContextRegistration, PromptContextText,
};
use crate::units::u028a::executor::{CliSubprocessRuntime, LocalCliSubprocessRuntime};
use crate::units::u028a::runtime::{CliAccountLogger, TracingCliAccountLogger};
use crate::units::u028a::service::{
    CliAccounts, CliAccountsServices, Config, ConnectorAccountsRegistryProvider,
    ErasedConnectorAccountRegistration,
};

/// Cordis service key published by the oracle service class.
pub const CLI_ACCOUNTS_SERVICE_KEY: &str = "cliAccounts";

/// Plugin name used in activation diagnostics.
pub const PLUGIN_NAME: &str = "cli-account";

/// Service the plugin injects for runtime-context registration.
pub const SYSTEM_PROMPT_SERVICE_KEY: &str = "systemPrompt";

/// Runtime-context registry backed by the native `systemPrompt` service.
///
/// The native registry has no per-registration removal: a context lives for
/// the activation that registered it. A withdrawn registration therefore keeps
/// its entry with empty text, and a later registration of the same name files a
/// generation-suffixed entry. The oracle name stays reserved exactly while the
/// registration is live, so duplicate names still fail loudly and a withdrawn
/// name can be registered again.
pub struct SystemPromptCliContexts {
    ctx: Context,
    prompt: Arc<dsh_core_system_prompt::units::u042a::SystemPrompt>,
    live: Arc<Mutex<BTreeMap<String, ()>>>,
    generation: AtomicU64,
}

impl SystemPromptCliContexts {
    /// Adapt the `systemPrompt` service visible from `ctx`.
    pub fn from_context(ctx: &Context) -> Option<Self> {
        let prompt = ctx.get::<dsh_core_system_prompt::units::u042a::SystemPrompt>(
            SYSTEM_PROMPT_SERVICE_KEY,
        )?;
        Some(Self {
            ctx: ctx.clone(),
            prompt,
            live: Arc::new(Mutex::new(BTreeMap::new())),
            generation: AtomicU64::new(1),
        })
    }

    fn register_prompt_context(
        &self,
        name: String,
        order: i64,
        required: bool,
        interpolate: bool,
        provider: Arc<
            dyn Fn(
                    &dsh_core_system_prompt::units::u042a::AssembleContext,
                ) -> Result<String, String>
                + Send
                + Sync,
        >,
    ) -> Result<(), dsh_core_system_prompt::units::u042a::SystemPromptError> {
        self.prompt.context(
            &self.ctx,
            None,
            dsh_core_system_prompt::units::u042a::PromptContext {
                name,
                order,
                text: dsh_core_system_prompt::units::u042a::ContributionText::Dynamic(provider),
                interpolate: Some(interpolate),
                required: Some(required),
            },
        )
    }
}

impl CliPathContextRegistry for SystemPromptCliContexts {
    fn context_order(&self, key: &str) -> i64 {
        self.prompt.get_context_order(key).unwrap_or(0)
    }

    fn register_context(
        &self,
        registration: PromptContextRegistration,
    ) -> std::result::Result<PromptContextDisposer, String> {
        let PromptContextRegistration {
            name,
            order,
            required,
            interpolate,
            text,
        } = registration;
        {
            let mut live = self.live.lock().map_err(|_| {
                format!("runtime context \"{name}\" registry is unavailable")
            })?;
            if live.contains_key(&name) {
                return Err(format!(
                    "the runtime context \"{name}\" is already registered"
                ));
            }
            live.insert(name.clone(), ());
        }
        let live_names = self.live.clone();
        let alive = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let rendered = match text {
            PromptContextText::Static(text) => RenderedText {
                text,
                ready: None,
            },
            PromptContextText::ReadyGated { text, ready } => RenderedText {
                text,
                ready: Some(ready),
            },
        };
        let provider = {
            let alive = alive.clone();
            Arc::new(move |_: &dsh_core_system_prompt::units::u042a::AssembleContext| {
                Ok(if alive.load(Ordering::SeqCst) {
                    rendered.render()
                } else {
                    String::new()
                })
            })
        };
        // The oracle's name stands while no previous registration left a stale
        // entry behind; a re-registration after withdrawal needs a distinct
        // name because the native registry cannot remove one.
        let mut outcome = self.register_prompt_context(
            name.clone(),
            order,
            required,
            interpolate,
            provider.clone(),
        );
        if matches!(
            outcome,
            Err(
                dsh_core_system_prompt::units::u042a::SystemPromptError::DuplicateContext(_)
                    | dsh_core_system_prompt::units::u042a::SystemPromptError::DuplicateContextInScope { .. }
            )
        ) {
            outcome = self.register_prompt_context(
                format!("{name}#{}", self.generation.fetch_add(1, Ordering::SeqCst)),
                order,
                required,
                interpolate,
                provider,
            );
        }
        outcome.map_err(|error| error.to_string())?;
        Ok(Box::new(move || {
            alive.store(false, Ordering::SeqCst);
            if let Ok(mut live) = live_names.lock() {
                live.remove(&name);
            }
        }))
    }
}

struct RenderedText {
    text: String,
    ready: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
}

impl RenderedText {
    fn render(&self) -> String {
        match &self.ready {
            None => self.text.clone(),
            Some(ready) if ready() => self.text.clone(),
            Some(_) => String::new(),
        }
    }
}

/// The Plugins page registry seam before its native service exists.
///
/// The oracle injects `connectorAccounts`; a registration made while it is
/// absent is retained and installed when the registry attaches, and the
/// caller's disposer withdraws either form. Until the page registry's own
/// native row lands, [`LateConnectorAccounts::attach`] is the only way to
/// install retained registrations.
#[derive(Default, Clone)]
pub struct LateConnectorAccounts {
    state: Arc<Mutex<LateState>>,
}

#[derive(Default)]
struct LateState {
    provider: Option<Arc<dyn ConnectorAccountsRegistryProvider>>,
    pending: Vec<Option<PendingRegistration>>,
}

struct PendingRegistration {
    registration: ErasedConnectorAccountRegistration,
    installed: Option<Box<dyn FnOnce() + Send + 'static>>,
}

impl LateConnectorAccounts {
    pub fn new() -> Self {
        Self::default()
    }

    /// Supply (or replace) the page registry and install everything retained
    /// so far. Registrations installed by a previous provider are withdrawn.
    pub fn attach(&self, provider: Arc<dyn ConnectorAccountsRegistryProvider>) {
        let mut state = self.state.lock().expect("late registry poisoned");
        for slot in state.pending.iter_mut() {
            let Some(pending) = slot.as_mut() else {
                continue;
            };
            if let Some(disposer) = pending.installed.take() {
                disposer();
            }
            if let Ok(disposer) = provider.register_account(pending.registration.clone()) {
                pending.installed = Some(disposer);
            }
        }
        state.provider = Some(provider);
    }

    /// Number of registrations currently withheld or installed through this
    /// seam. Test and diagnostics surface only.
    pub fn len(&self) -> usize {
        self.state
            .lock()
            .map(|state| state.pending.iter().flatten().count())
            .unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl ConnectorAccountsRegistryProvider for LateConnectorAccounts {
    fn register_account(
        &self,
        registration: ErasedConnectorAccountRegistration,
    ) -> std::result::Result<Box<dyn FnOnce() + Send + 'static>, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "connectorAccounts registry is unavailable".to_string())?;
        if let Some(provider) = state.provider.clone() {
            return provider.register_account(registration);
        }
        let index = state.pending.len();
        state.pending.push(Some(PendingRegistration {
            registration,
            installed: None,
        }));
        drop(state);
        let shared = Arc::clone(&self.state);
        Ok(Box::new(move || {
            if let Ok(mut state) = shared.lock()
                && let Some(slot) = state.pending.get_mut(index)
                && let Some(mut pending) = slot.take()
                && let Some(disposer) = pending.installed.take()
            {
                disposer();
            }
        }))
    }
}

/// Publishes one [`CliAccounts`] service.
pub struct CliAccountsPlugin {
    config: Config,
    subprocess: Arc<dyn CliSubprocessRuntime>,
    connector_accounts: Arc<LateConnectorAccounts>,
    logger: Arc<dyn CliAccountLogger>,
}

impl CliAccountsPlugin {
    /// Build the plugin with the crate's live-pipe subprocess runtime and a
    /// late-load Plugins page seam.
    pub fn new(config: Config) -> Self {
        Self {
            config,
            subprocess: Arc::new(LocalCliSubprocessRuntime),
            connector_accounts: Arc::new(LateConnectorAccounts::new()),
            logger: Arc::new(TracingCliAccountLogger),
        }
    }

    /// Resolve the row's `commandTimeoutMs` config.
    pub fn resolve(value: Value) -> Result<Self> {
        let config: Config = dsh_prelude::serde_json::from_value(value)
            .map_err(|error| anyhow!("cli-account config: {error}"))?;
        Ok(Self::new(config))
    }

    /// Replace the subprocess runtime, for a host that tracks child processes
    /// through its own registry.
    pub fn with_subprocess(mut self, subprocess: Arc<dyn CliSubprocessRuntime>) -> Self {
        self.subprocess = subprocess;
        self
    }

    /// Hand the Plugins page registry to the seam that retains registrations
    /// made before it exists.
    pub fn connector_accounts(&self) -> Arc<LateConnectorAccounts> {
        self.connector_accounts.clone()
    }
}

#[async_trait]
impl Plugin for CliAccountsPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let system_prompt = SystemPromptCliContexts::from_context(ctx).ok_or_else(|| {
            anyhow!("cli-account requires the systemPrompt service to register CLI runtime context")
        })?;
        let services = CliAccountsServices {
            subprocess: self.subprocess.clone(),
            system_prompt: Arc::new(system_prompt),
            connector_accounts: self.connector_accounts.clone(),
            logger: self.logger.clone(),
        };
        ctx.provide(
            CLI_ACCOUNTS_SERVICE_KEY,
            Arc::new(CliAccounts::new(services, self.config)),
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future)
    }

    use super::*;
    use crate::units::u028a::context::CliPathContext;
    use crate::units::u028a::types::{
        CliAccountView, ConnectorAccountActivationCopy, ConnectorAccountCopy,
        ConnectorAccountDisplay, ConnectorAccountOperation, ConnectorAccountPhase,
    };
    use crate::units::u028a::{CliAccountRegistration, CliPerform};
    use dsh_core_system_prompt::units::u042a::SystemPrompt;
    use dsh_prelude::serde_json::json;

    /// Provides the native `systemPrompt` service for the mounted row.
    struct PromptProvider(Arc<SystemPrompt>);

    #[async_trait]
    impl Plugin for PromptProvider {
        fn name(&self) -> &'static str {
            "test-system-prompt"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(SYSTEM_PROMPT_SERVICE_KEY, self.0.clone())?;
            Ok(())
        }
    }

    fn localized(text: &str) -> BTreeMap<String, String> {
        BTreeMap::from([("en".to_string(), text.to_string())])
    }

    fn display() -> ConnectorAccountDisplay {
        ConnectorAccountDisplay {
            phase: ConnectorAccountPhase::Disconnected,
            status: localized("Disconnected"),
            badge: None,
            buttons: vec![],
            connect: None,
            detail: None,
            notes: vec![],
            failure: None,
        }
    }

    fn registration() -> CliAccountRegistration<String> {
        let perform: CliPerform<String, String, String, String> =
            Arc::new(|_, _, _| Box::pin(async { Ok(()) }));
        CliAccountRegistration {
            name: "fixture".into(),
            package_name: "@acme/fixture".into(),
            cli: CliPathContext::new("Fixture", "fixture-cli", "/opt/fixture/bin/fixture-cli"),
            account: "unchecked".to_string(),
            check: "check".into(),
            cancellable: vec![],
            authorization_hosts: vec![],
            perform,
            dictionaries: BTreeMap::from([(
                "en".to_string(),
                BTreeMap::from([("title".to_string(), "Fixture".to_string())]),
            )]),
            operations: Arc::new(|_text| {
                vec![ConnectorAccountOperation {
                    kind: "connect".to_string(),
                    notice: None,
                }]
            }),
            copy: Arc::new(|text| ConnectorAccountCopy {
                title: text("title", None),
                hint: text("title", None),
                activation: ConnectorAccountActivationCopy {
                    title: text("title", None),
                    body: text("title", None),
                    connect: text("title", None),
                },
            }),
            present: Arc::new(|_view: CliAccountView<String, String, String, String>, _text| display()),
        }
    }

    fn assembled_context(prompt: &SystemPrompt) -> String {
        prompt
            .assemble(None)
            .map(|assembly| {
                assembly
                    .contexts
                    .iter()
                    .map(|context| context.text.clone())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    }

    #[test]
    fn mounting_publishes_the_service_and_the_cli_runtime_context() {
        block_on(async {
        let prompt = Arc::new(SystemPrompt::new());
        let mut runtime = dsh_cordis::Runtime::new();
        runtime.mount(&PromptProvider(prompt.clone())).await.unwrap();
        let plugin = CliAccountsPlugin::resolve(json!({ "commandTimeoutMs": 1_000 })).unwrap();
        let accounts = plugin.connector_accounts();
        runtime.mount(&plugin).await.unwrap();
        let service = runtime
            .get::<CliAccounts>(CLI_ACCOUNTS_SERVICE_KEY)
            .expect("cliAccounts service is published");
        let handle = service.register(registration()).unwrap();
        assert_eq!(handle.snapshot().account, "unchecked");
        assert_eq!(accounts.len(), 1, "the page registration is retained");
        let text = assembled_context(&prompt);
        assert!(
            text.contains("Fixture CLI: run `fixture-cli` by its absolute path \"/opt/fixture/bin/fixture-cli\""),
            "{text}"
        );
        let duplicate = service.register(registration()).unwrap_err();
        assert_eq!(
            duplicate.message(),
            "the runtime context \"fixture:cli\" is already registered"
        );
        runtime.shutdown().await;
        });
    }

    #[test]
    fn withdrawing_a_registration_frees_its_runtime_context_name() {
        block_on(async {
        let prompt = Arc::new(SystemPrompt::new());
        let mut runtime = dsh_cordis::Runtime::new();
        runtime.mount(&PromptProvider(prompt.clone())).await.unwrap();
        let service_plugin = CliAccountsPlugin::resolve(json!({})).unwrap();
        let accounts = service_plugin.connector_accounts();
        runtime.mount(&service_plugin).await.unwrap();
        let service = runtime
            .get::<CliAccounts>(CLI_ACCOUNTS_SERVICE_KEY)
            .expect("cliAccounts service is published");
        let first = service.register(registration()).unwrap();
        assert!(assembled_context(&prompt).contains("Fixture CLI"));
        first.dispose().await;
        assert_eq!(accounts.len(), 0, "withdrawal removes the retained page account");
        assert!(!assembled_context(&prompt).contains("Fixture CLI"));
        let second = service.register(registration()).unwrap();
        assert!(assembled_context(&prompt).contains("Fixture CLI"));
        second.dispose().await;
        runtime.shutdown().await;
        });
    }

    #[test]
    fn mounting_without_the_system_prompt_service_fails_loud() {
        block_on(async {
        let mut runtime = dsh_cordis::Runtime::new();
        let error = runtime
            .mount(&CliAccountsPlugin::resolve(json!({})).unwrap())
            .await
            .err()
            .expect("missing systemPrompt rejected");
        assert!(
            format!("{error:#}").contains("requires the systemPrompt service"),
            "{error:#}"
        );
        });
    }

    #[test]
    fn deadline_config_matches_the_oracle_schema() {
        assert_eq!(
            CliAccountsPlugin::resolve(json!({}))
                .unwrap()
                .config
                .command_timeout_ms,
            30_000.0
        );
        assert_eq!(
            CliAccountsPlugin::resolve(json!({ "commandTimeoutMs": 1.5 }))
                .unwrap()
                .config
                .command_timeout_ms,
            1.5
        );
        let error = CliAccountsPlugin::resolve(json!({ "commandTimeoutMs": 0 }))
            .err()
            .expect("zero deadline rejected");
        assert!(
            format!("{error:#}").contains("commandTimeoutMs must be a number between 1"),
            "{error:#}"
        );
    }
}
