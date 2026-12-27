//! Native factories for batch `port-b12`: optional client UIs and the
//! all-prompts title provider.
//!
//! Three of the five rows contribute nothing on the host face (`stats`,
//! `voice-input`, `session-inspector`): their `apply()` is empty and the
//! contribution lives on the client face, where the native client plane owns
//! it as data in the unit. Binding them to a native no-op plugin stops an empty
//! JavaScript module from being loaded into the worker without changing
//! behaviour.
//!
//! `client-ui-cot-translation` provides the `cotTranslation` Remote service and
//! registers with `typertGateway`; its translator and Session-activation seams
//! live in other lanes, so the factory is registered only when the composition
//! root supplies them. Until then the row keeps its legacy JavaScript module.
//!
//! `session-title-all-prompts-llm` registers a provider with `sessionTitle`.
//! That provider cannot generate without the auxiliary title host, so a
//! composition that supplies none fails the row loudly instead of registering a
//! provider that would always fail a user's title request.

use std::sync::Arc;

use dsh_cordis::Plugin;
use dsh_experimental_client_ui_cot_translation::plugin::{
    CotTranslationPlugin, CotTranslationSeams,
};
use dsh_experimental_client_ui_cot_translation::units::u074a::{
    CotTranslatorBackend, SessionActivator,
};
use dsh_experimental_client_ui_stats::plugin::StatsPlugin;
use dsh_experimental_client_ui_voice_input::plugin::VoiceInputPlugin;
use dsh_experimental_session_inspector::plugin::SessionInspectorPlugin;
use dsh_experimental_session_title_all_prompts_llm::plugin::AllPromptsTitlePlugin;
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::{async_trait, serde_json::Value};
use dsh_session_session_title_first_prompt_llm::plugin::TitleLlmHost;

use crate::units::u093a::session_controller_bridge::SessionControllerBridgeService;
use crate::units::u093a::{NativeFactory, Registry};

/// Row names owned by this batch, in bundle order.
pub const B12_ROWS: [&str; 5] = [
    "@deepseek-ai/dsh-experimental-client-ui-cot-translation",
    "@deepseek-ai/dsh-experimental-client-ui-stats",
    "@deepseek-ai/dsh-experimental-client-ui-voice-input",
    "@deepseek-ai/dsh-experimental-session-inspector",
    "@deepseek-ai/dsh-session-title-all-prompts-llm",
];

/// The translator and Session-activation seams the cot-translation row needs.
pub struct CotTranslationWiring {
    pub translator: Arc<dyn CotTranslatorBackend>,
    pub activator: Arc<dyn SessionActivator>,
}

/// Composition facts the two cross-lane rows cannot resolve themselves.
#[derive(Default)]
pub struct B12Wiring {
    /// `ctx.sessionController.resolveAgent`, adapted by
    /// [`SessionControllerActivator`].
    pub cot_translation: Option<CotTranslationWiring>,
    /// The auxiliary title-request surfaces; the `port-b2` batch options carry
    /// the same host so one adapter serves both title providers.
    pub title_host: Option<Arc<dyn TitleLlmHost>>,
}

/// `sessionController.resolveAgent` as the cot-translation row's Session
/// activation. The oracle resolves a tagged result and throws only its `error`
/// member, so an error member becomes the refusal and anything else succeeds.
pub struct SessionControllerActivator(Arc<SessionControllerBridgeService>);

impl SessionControllerActivator {
    pub fn new(service: Arc<SessionControllerBridgeService>) -> Self {
        Self(service)
    }

    /// Share one activation seam between the composition root and the row.
    pub fn shared(self) -> Arc<dyn SessionActivator> {
        Arc::new(self)
    }
}

#[async_trait]
impl SessionActivator for SessionControllerActivator {
    async fn resolve_agent(&self, session_id: &str) -> std::result::Result<(), String> {
        let result = self.0.resolve_agent(session_id.to_owned()).await?;
        match result.get("error") {
            None => Ok(()),
            Some(error) => Err(error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Session activation failed")
                .to_owned()),
        }
    }
}

/// `@deepseek-ai/dsh-session-title-all-prompts-llm`
struct AllPromptsTitleFactory {
    required: [String; 3],
    host: Option<Arc<dyn TitleLlmHost>>,
}

impl NativeFactory for AllPromptsTitleFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let host = self.host.clone().ok_or_else(|| {
            anyhow!(
                "session-title-all-prompts-llm: the composition must supply the auxiliary title host"
            )
        })?;
        Ok(Arc::new(AllPromptsTitlePlugin::parse(config, host)?))
    }
}

/// `@deepseek-ai/dsh-experimental-client-ui-cot-translation`
struct CotTranslationFactory {
    required: [String; 2],
    translator: Arc<dyn CotTranslatorBackend>,
    activator: Arc<dyn SessionActivator>,
}

impl NativeFactory for CotTranslationFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(CotTranslationPlugin::parse(
            config,
            CotTranslationSeams {
                translator: Arc::clone(&self.translator),
                activator: Arc::clone(&self.activator),
            },
        )?))
    }
}

/// A client-UI row whose host `apply()` contributes nothing.
struct ClientUiFactory {
    package: &'static str,
}

impl NativeFactory for ClientUiFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row declares no config schema, so evaluating `!!js` here would
        // only pay bridge cost for a discarded value.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(match self.package {
            "@deepseek-ai/dsh-experimental-client-ui-stats" => Arc::new(StatsPlugin),
            "@deepseek-ai/dsh-experimental-client-ui-voice-input" => Arc::new(VoiceInputPlugin),
            "@deepseek-ai/dsh-experimental-session-inspector" => Arc::new(SessionInspectorPlugin),
            other => return Err(anyhow!("client-ui row {other} has no native plugin")),
        })
    }
}

/// Bind every row this batch ports and return how many rows were bound.
///
/// Both cross-lane rows are conditional: without their composition facts the
/// row stays unregistered so its legacy JavaScript module keeps serving it.
/// `cot-translation` also needs the app plane to route the two
/// `typertGateway` methods it registers through the desktop dispatcher, and the
/// title row needs the auxiliary [`TitleLlmHost`], which no Host builds yet.
pub fn register_b12_factories(registry: &mut Registry, wiring: &B12Wiring) -> usize {
    let mut count = 0;
    if let Some(cot) = &wiring.cot_translation {
        registry.register_default(
            "@deepseek-ai/dsh-experimental-client-ui-cot-translation",
            Arc::new(CotTranslationFactory {
                required: ["translator".to_owned(), "sessionController".to_owned()],
                translator: Arc::clone(&cot.translator),
                activator: Arc::clone(&cot.activator),
            }),
        );
        count += 1;
    }
    for package in [
        "@deepseek-ai/dsh-experimental-client-ui-stats",
        "@deepseek-ai/dsh-experimental-client-ui-voice-input",
        "@deepseek-ai/dsh-experimental-session-inspector",
    ] {
        registry.register_default(package, Arc::new(ClientUiFactory { package }));
        count += 1;
    }
    if let Some(host) = wiring.title_host.clone() {
        registry.register_default(
            "@deepseek-ai/dsh-session-title-all-prompts-llm",
            Arc::new(AllPromptsTitleFactory {
                required: [
                    "sessionTitle".to_owned(),
                    "llm".to_owned(),
                    "sessions".to_owned(),
                ],
                host: Some(host),
            }),
        );
        count += 1;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_prelude::serde_json::json;
    use dsh_session_session_title_first_prompt_llm::plugin::UnavailableTitleLlmHost;

    #[test]
    fn client_ui_rows_bind_without_any_composition_facts() {
        let mut registry = Registry::default();
        let count = register_b12_factories(&mut registry, &B12Wiring::default());
        assert_eq!(count, 3, "the three client-UI rows");
        for package in &B12_ROWS[1..4] {
            assert!(registry.has_native(package), "{package}");
        }
        assert!(
            !registry.has_native("@deepseek-ai/dsh-experimental-client-ui-cot-translation"),
            "the cot row needs its cross-lane seams and stays on the legacy path without them"
        );
        assert!(
            !registry.has_native("@deepseek-ai/dsh-session-title-all-prompts-llm"),
            "a title provider without the auxiliary host stays on its legacy module"
        );
    }

    #[test]
    fn client_ui_factories_take_no_config_and_serve_the_right_plugin() {
        let factory = ClientUiFactory {
            package: "@deepseek-ai/dsh-experimental-client-ui-stats",
        };
        assert!(factory.required_services().is_empty());
        assert!(factory.defers_config_interpolation());
        assert_eq!(
            factory.create(json!({})).unwrap().name(),
            dsh_experimental_client_ui_stats::plugin::NAME
        );
        let factory = ClientUiFactory {
            package: "@deepseek-ai/dsh-experimental-client-ui-voice-input",
        };
        assert_eq!(
            factory.create(json!({})).unwrap().name(),
            dsh_experimental_client_ui_voice_input::plugin::NAME
        );
        let factory = ClientUiFactory {
            package: "@deepseek-ai/dsh-experimental-session-inspector",
        };
        assert_eq!(
            factory.create(json!({})).unwrap().name(),
            dsh_experimental_session_inspector::plugin::NAME
        );
    }

    #[test]
    fn the_title_row_fails_loud_without_the_auxiliary_host() {
        let factory = AllPromptsTitleFactory {
            required: [
                "sessionTitle".to_owned(),
                "llm".to_owned(),
                "sessions".to_owned(),
            ],
            host: None,
        };
        assert_eq!(
            factory
                .create(json!({}))
                .err()
                .expect("no host")
                .to_string(),
            "session-title-all-prompts-llm: the composition must supply the auxiliary title host"
        );

        let factory = AllPromptsTitleFactory {
            required: [
                "sessionTitle".to_owned(),
                "llm".to_owned(),
                "sessions".to_owned(),
            ],
            host: Some(Arc::new(UnavailableTitleLlmHost)),
        };
        let plugin = factory
            .create(json!({
                "targetWords": 5,
                "targetCjkCharacters": 10,
                "maxInputBytes": 1000,
                "maxOutputTokens": 32,
                "timeoutMs": 1000,
            }))
            .expect("host supplied");
        assert_eq!(
            plugin.name(),
            "session-title-all-prompts-llm",
            "the plugin identity is the registered provider id"
        );
    }

    #[test]
    fn the_title_factory_declares_the_provider_services() {
        let factory = AllPromptsTitleFactory {
            required: [
                "sessionTitle".to_owned(),
                "llm".to_owned(),
                "sessions".to_owned(),
            ],
            host: None,
        };
        assert_eq!(
            factory.required_services(),
            ["sessionTitle", "llm", "sessions"]
        );
        assert_eq!(
            B12_ROWS[4],
            "@deepseek-ai/dsh-session-title-all-prompts-llm"
        );
    }
}
