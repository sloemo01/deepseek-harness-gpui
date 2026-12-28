//! The `web-deepseek-api` plugin: the DeepSeek Search and Fetch APIs in `ctx.web`.
//!
//! Registers `deepseek-search-api` and `deepseek-fetch-api` over one live
//! settings section, exactly as `packages/web/web-deepseek-api/src/index.ts`
//! does. Each provider resolves its ordered credentials through `ctx.deepseekAuth`
//! and follows the initiating conversation's model route for `auto` billing; the
//! registration disposers belong to this activation, so teardown withdraws both
//! providers and emits the web registry's change event.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use dsh_account_deepseek_auth::units::u004a::DeepSeekAuth;
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_prelude::anyhow;
use dsh_prelude::serde::Deserialize;
use dsh_web_web::units::u109b::runtime::{ProviderRegistration, WebRuntime};
use dsh_web_web::units::u109b::{
    CancellationToken, FetchProvider, FetchResult, LocalizedText, SearchProvider, SearchRequest,
    SearchResult, WebError,
};

use crate::auth::NativeDeepSeekAuth;
use crate::units::u112b::DeepSeekSearchApiProvider;
use crate::units::u112b::DeepSeekFetchApiProvider;
use crate::units::u112b::{
    Billing, Config, ConfigError, CurrentInitiator, DeepSeekAuthService, FetchProviderRegistration,
    PLUGIN_NAME, ReadyCallback, SearchProviderRegistration, WebProviderRegistry, apply,
};

/// Service key of `ctx.web`, the provider registry composition provides.
pub const WEB_SERVICE_KEY: &str = "web";
/// Service key of `ctx.deepseekAuth`, the DeepSeek credential ordering.
pub const DEEPSEEK_AUTH_SERVICE_KEY: &str = "deepseekAuth";

/// Settings read by the next search or fetch; each field carries the schema
/// default of the TypeScript row.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Search API results per search, 1 through 50.
    pub count: f64,
    /// Most Search requests started in any one-second window.
    pub search_requests_per_second: f64,
    /// Send the triggering user question as `ori_question`.
    pub send_original_question: bool,
    /// Credential Search sends without its own endpoint settings.
    pub search_billing: Billing,
    /// Credential Fetch sends without its own endpoint settings.
    pub fetch_billing: Billing,
    /// Own Search API base including its path prefix.
    pub search_base_url: Option<String>,
    /// Own Search API credential reference.
    pub search_api_key_env: Option<String>,
    /// Own Fetch API base including its path prefix.
    pub fetch_base_url: Option<String>,
    /// Own Fetch API credential reference.
    pub fetch_api_key_env: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            count: crate::units::u112b::DEEPSEEK_DEFAULT_COUNT,
            search_requests_per_second:
                crate::units::u112b::DEEPSEEK_SEARCH_REQUESTS_PER_SECOND,
            send_original_question: true,
            search_billing: Billing::Auto,
            fetch_billing: Billing::Auto,
            search_base_url: None,
            search_api_key_env: None,
            fetch_base_url: None,
            fetch_api_key_env: None,
        }
    }
}

impl Billing {
    /// Read the schema's closed union spelling.
    fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "account" => Some(Self::Account),
            "api-key" => Some(Self::ApiKey),
            _ => None,
        }
    }
}

/// `Billing` arrives as the schema's string union.
impl<'de> Deserialize<'de> for Billing {
    fn deserialize<D: dsh_prelude::serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).ok_or_else(|| {
            dsh_prelude::serde::de::Error::custom(format!(
                "web-deepseek-api billing must be one of auto, account, api-key, got \"{value}\""
            ))
        })
    }
}

impl Settings {
    /// The settings section the provider closures read.
    pub fn to_config(&self) -> Config {
        Config {
            count: self.count.into(),
            search_requests_per_second: self.search_requests_per_second.into(),
            send_original_question: self.send_original_question.into(),
            search_billing: self.search_billing.into(),
            fetch_billing: self.fetch_billing.into(),
            search_base_url: self.search_base_url.clone().into(),
            search_api_key_env: self.search_api_key_env.clone().into(),
            fetch_base_url: self.fetch_base_url.clone().into(),
            fetch_api_key_env: self.fetch_api_key_env.clone().into(),
        }
    }

    /// Validate the resolved section against the same schema the TypeScript row
    /// applies at plugin load.
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.to_config().validate()
    }
}

/// Builds the plugin's view of the initiating conversation from live services.
///
/// The native host has no async-local initiator: tool calls carry their agent
/// explicitly. The composition therefore supplies this factory, which reads the
/// session the current operation belongs to.
pub type InitiatorFactory =
    Arc<dyn Fn(WeakServices) -> Arc<dyn CurrentInitiator> + Send + Sync>;

/// The `web-deepseek-api` plugin.
pub struct WebDeepSeekApiPlugin {
    config: Config,
    initiator: InitiatorFactory,
}

impl WebDeepSeekApiPlugin {
    /// Validate the settings section and retain the initiator factory.
    ///
    /// # Errors
    /// Fails with the schema diagnostic of an out-of-range numeric setting or a
    /// credential reference outside the POSIX identifier grammar.
    pub fn new(settings: Settings, initiator: InitiatorFactory) -> Result<Self, String> {
        settings.validate().map_err(|error| error.to_string())?;
        Ok(Self {
            config: settings.to_config(),
            initiator,
        })
    }
}

/// The `ctx.web` registry, holding each registration until the activation ends.
struct RuntimeRegistry {
    runtime: Arc<WebRuntime>,
    registrations: Mutex<Vec<ProviderRegistration>>,
    /// First registry refusal; the TypeScript registrar throws instead.
    failure: Mutex<Option<String>>,
}

impl WebProviderRegistry for RuntimeRegistry {
    fn register_search_provider(&self, registration: SearchProviderRegistration) {
        let provider = Arc::new(RegisteredSearch {
            provider: Arc::clone(&registration.provider),
            description: registration.description.to_localized_text(),
            ready: Arc::clone(&registration.ready),
        });
        match self.runtime.register_search_provider(provider) {
            Ok(guard) => self
                .registrations
                .lock()
                .expect("web-deepseek-api registrations poisoned")
                .push(guard),
            Err(error) => {
                let mut failure = self
                    .failure
                    .lock()
                    .expect("web-deepseek-api failure poisoned");
                failure.get_or_insert_with(|| format!("{PLUGIN_NAME}: {error}"));
            }
        }
    }

    fn register_fetch_provider(&self, registration: FetchProviderRegistration) {
        let provider = Arc::new(RegisteredFetch {
            provider: Arc::clone(&registration.provider),
            description: registration.description.to_localized_text(),
            ready: Arc::clone(&registration.ready),
        });
        match self.runtime.register_fetch_provider(provider) {
            Ok(guard) => self
                .registrations
                .lock()
                .expect("web-deepseek-api registrations poisoned")
                .push(guard),
            Err(error) => {
                let mut failure = self
                    .failure
                    .lock()
                    .expect("web-deepseek-api failure poisoned");
                failure.get_or_insert_with(|| format!("{PLUGIN_NAME}: {error}"));
            }
        }
    }
}

struct RegisteredSearch {
    provider: Arc<DeepSeekSearchApiProvider>,
    description: LocalizedText,
    ready: ReadyCallback,
}

#[async_trait]
impl SearchProvider for RegisteredSearch {
    fn id(&self) -> &str {
        self.provider.provider_id()
    }

    fn description(&self) -> Option<LocalizedText> {
        Some(self.description.clone())
    }

    fn available(&self) -> bool {
        DeepSeekSearchApiProvider::available(self.provider.as_ref())
    }

    async fn ready(&self, llm_provider: Option<&str>) -> bool {
        (self.ready)(llm_provider.map(str::to_owned)).await
    }

    async fn search(
        &self,
        request: SearchRequest<'_>,
        cancellation: &CancellationToken,
    ) -> Result<SearchResult, WebError> {
        self.provider.search(request, cancellation).await
    }
}

struct RegisteredFetch {
    provider: Arc<DeepSeekFetchApiProvider>,
    description: LocalizedText,
    ready: ReadyCallback,
}

#[async_trait]
impl FetchProvider for RegisteredFetch {
    fn id(&self) -> &str {
        self.provider.provider_id()
    }

    fn description(&self) -> Option<LocalizedText> {
        Some(self.description.clone())
    }

    fn available(&self) -> bool {
        DeepSeekFetchApiProvider::available(self.provider.as_ref())
    }

    async fn ready(&self, llm_provider: Option<&str>) -> bool {
        (self.ready)(llm_provider.map(str::to_owned)).await
    }

    async fn fetch(
        &self,
        url: &str,
        cancellation: &CancellationToken,
    ) -> Result<FetchResult, WebError> {
        self.provider.fetch(url, cancellation).await
    }
}

#[async_trait]
impl Plugin for WebDeepSeekApiPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        let web = ctx
            .get::<WebRuntime>(WEB_SERVICE_KEY)
            .ok_or_else(|| anyhow::anyhow!("{PLUGIN_NAME} requires {WEB_SERVICE_KEY}"))?;
        let auth = ctx
            .get::<DeepSeekAuth>(DEEPSEEK_AUTH_SERVICE_KEY)
            .ok_or_else(|| anyhow::anyhow!("{PLUGIN_NAME} requires {DEEPSEEK_AUTH_SERVICE_KEY}"))?;
        let service: Arc<dyn DeepSeekAuthService> = Arc::new(NativeDeepSeekAuth::new(auth));
        let initiator = (self.initiator)(ctx.weak_services());
        let registry = RuntimeRegistry {
            runtime: web,
            registrations: Mutex::default(),
            failure: Mutex::default(),
        };
        apply(&registry, self.config.clone(), service, initiator)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let failure = registry
            .failure
            .lock()
            .expect("web-deepseek-api failure poisoned")
            .take();
        if let Some(failure) = failure {
            return Err(anyhow::anyhow!("{failure}"));
        }
        let registrations = Arc::new(registry.registrations);
        ctx.effect(move || async move {
            registrations
                .lock()
                .expect("web-deepseek-api registrations poisoned")
                .clear();
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use dsh_account_deepseek_auth::units::u004a::{
        AccountCredentialProvider, AccountRequestCredential, CredentialRef, CredentialRefResolver,
        LaunchEnvironment, facades::BoxedResultFuture,
    };
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use dsh_web_web::units::u109b::runtime::WebRuntimeConfig;

    /// The frozen launch environment, which is also where the credentials
    /// facade reads a reference from when no credentials service is mounted.
    #[derive(Clone, Default)]
    struct Environment(BTreeMap<String, String>);

    impl LaunchEnvironment for Environment {
        fn get(&self, name: &str) -> Option<String> {
            self.0.get(name).cloned()
        }
    }

    impl CredentialRefResolver for Environment {
        fn resolve<'a>(&'a self, reference: &'a CredentialRef) -> BoxedResultFuture<Option<String>> {
            let value = self.0.get(reference.as_str()).cloned();
            Box::pin(async move { Ok(value) })
        }

        fn configured<'a>(&'a self, reference: &'a CredentialRef) -> BoxedResultFuture<bool> {
            let configured = self.0.get(reference.as_str()).is_some_and(|v| !v.is_empty());
            Box::pin(async move { Ok(configured) })
        }
    }

    struct NoAccount;

    impl AccountCredentialProvider for NoAccount {
        fn resolve_request_credential<'a>(
            &'a self,
            _endpoint: &'a str,
        ) -> BoxedResultFuture<Option<AccountRequestCredential>> {
            Box::pin(async { Ok(None) })
        }
    }

    /// Composition stand-in: the two services the row injects.
    struct Services {
        web: Arc<WebRuntime>,
        auth: Arc<DeepSeekAuth>,
    }

    #[async_trait]
    impl Plugin for Services {
        fn name(&self) -> &'static str {
            "test-services"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide(WEB_SERVICE_KEY, self.web.clone())?;
            ctx.provide(DEEPSEEK_AUTH_SERVICE_KEY, self.auth.clone())?;
            Ok(())
        }
    }

    fn services(api_key: Option<&str>) -> (Services, Arc<WebRuntime>) {
        let mut environment = Environment::default();
        if let Some(key) = api_key {
            environment.0.insert("DEEPSEEK_API_KEY".into(), key.into());
        }
        let auth = DeepSeekAuth::new(
            Arc::new(environment.clone()),
            Arc::new(environment),
            Some(Arc::new(NoAccount)),
        );
        let web = Arc::new(WebRuntime::new(WebRuntimeConfig::default()));
        (
            Services {
                web: web.clone(),
                auth: Arc::new(auth),
            },
            web,
        )
    }

    fn plugin(settings: Settings) -> WebDeepSeekApiPlugin {
        WebDeepSeekApiPlugin::new(settings, Arc::new(|_| Arc::new(crate::units::u112b::NoInitiator)))
            .unwrap()
    }

    async fn mounted(settings: Settings, api_key: Option<&str>) -> (Runtime, Arc<WebRuntime>) {
        let (services, web) = services(api_key);
        let mut runtime = Runtime::new();
        runtime.mount(&services).await.unwrap();
        runtime.mount(&plugin(settings)).await.unwrap();
        (runtime, web)
    }

    #[test]
    fn settings_carry_the_schema_defaults() {
        let settings: Settings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(settings, Settings::default());
        assert_eq!(settings.count, 10.0);
        assert_eq!(settings.search_requests_per_second, 5.0);
        assert!(settings.send_original_question);
        assert_eq!(settings.search_billing, Billing::Auto);
        let parsed: Settings = serde_json::from_value(json!({
            "count": 50,
            "searchRequestsPerSecond": 1,
            "sendOriginalQuestion": false,
            "searchBilling": "api-key",
            "fetchBilling": "account",
            "fetchBaseURL": "https://example.test/v1/tools",
            "fetchApiKeyEnv": "EXAMPLE_KEY"
        }))
        .unwrap();
        assert_eq!(parsed.count, 50.0);
        assert_eq!(parsed.search_billing, Billing::ApiKey);
        assert_eq!(parsed.fetch_billing, Billing::Account);
        assert_eq!(parsed.fetch_api_key_env.as_deref(), Some("EXAMPLE_KEY"));
    }

    #[test]
    fn settings_outside_the_schema_are_refused_at_load() {
        let initiator: InitiatorFactory =
            Arc::new(|_| Arc::new(crate::units::u112b::NoInitiator));
        for raw in [
            json!({"count": 0}),
            json!({"count": 51}),
            json!({"count": 2.5}),
            json!({"searchRequestsPerSecond": 0}),
            json!({"searchApiKeyEnv": "not-a-reference"}),
            json!({"fetchApiKeyEnv": "1BAD"}),
        ] {
            let settings: Settings = serde_json::from_value(raw.clone()).unwrap_or_default();
            let error = settings.validate().err().map(|error| error.to_string());
            assert!(error.is_some(), "{raw} validated");
            assert!(
                WebDeepSeekApiPlugin::new(settings, initiator.clone()).is_err(),
                "{raw} loaded"
            );
        }
        let error = serde_json::from_value::<Settings>(json!({"searchBilling": "prepaid"}))
            .err()
            .expect("an unknown billing is refused");
        assert!(error.to_string().contains("searchBilling") || error.to_string().contains("billing"));
    }

    #[tokio::test]
    async fn registers_both_api_providers_and_withdraws_them_at_teardown() {
        let (runtime, web) = mounted(Settings::default(), None).await;
        let providers = web.list_providers();
        assert_eq!(
            providers.search.iter().map(|info| info.id.as_str()).collect::<Vec<_>>(),
            ["deepseek-search-api"]
        );
        assert_eq!(
            providers.fetch.iter().map(|info| info.id.as_str()).collect::<Vec<_>>(),
            ["deepseek-fetch-api"]
        );
        assert_eq!(
            providers.search[0].description.as_ref().unwrap()["en"],
            "Incurs charges, paid by the account or API key chosen under Billing."
        );
        assert!(providers.fetch[0].description.as_ref().unwrap()["zh"].contains("计费方式"));
        runtime.shutdown().await;
        assert!(web.list_providers().search.is_empty());
        assert!(web.list_providers().fetch.is_empty());
    }

    #[tokio::test]
    async fn a_second_registration_of_the_same_provider_fails_the_activation() {
        let (services, _web) = services(None);
        let mut runtime = Runtime::new();
        runtime.mount(&services).await.unwrap();
        runtime.mount(&plugin(Settings::default())).await.map_err(|e| format!("{e:?}")).unwrap();
        let error = runtime.mount(&plugin(Settings::default())).await.err().map(|e| format!("{e:?}")).unwrap();
        assert!(error.contains("already registered"), "{error}");
    }

    #[tokio::test]
    async fn a_missing_registry_or_auth_service_fails_the_activation() {
        let mut runtime = Runtime::new();
        let error = runtime.mount(&plugin(Settings::default())).await.err().unwrap();
        assert!(format!("{error:?}").contains("requires web"), "{error:?}");
        let (services, _web) = services(None);
        let mut runtime = Runtime::new();
        let only_web = OnlyWeb(services.web.clone());
        runtime.mount(&only_web).await.unwrap();
        let error = runtime.mount(&plugin(Settings::default())).await.err().unwrap();
        assert!(format!("{error:?}").contains("requires deepseekAuth"), "{error:?}");
    }

    struct OnlyWeb(Arc<WebRuntime>);

    #[async_trait]
    impl Plugin for OnlyWeb {
        fn name(&self) -> &'static str {
            "only-web"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide(WEB_SERVICE_KEY, self.0.clone())?;
            Ok(())
        }
    }

    #[test]
    fn a_credential_reference_outside_the_identifier_grammar_is_refused() {
        let settings = Settings {
            search_api_key_env: Some("bad ref".into()),
            ..Settings::default()
        };
        let error = WebDeepSeekApiPlugin::new(
            settings,
            Arc::new(|_| Arc::new(crate::units::u112b::NoInitiator)),
        )
        .err()
        .expect("refused");
        assert!(error.contains("searchApiKeyEnv"), "{error}");
    }

    #[test]
    fn the_plugin_reports_its_typescript_identity() {
        let plugin = plugin(Settings::default());
        assert_eq!(Plugin::name(&plugin), "web-deepseek-api");
        assert_eq!(crate::units::u112b::INJECT, ["web", "deepseekAuth"]);
    }
}
