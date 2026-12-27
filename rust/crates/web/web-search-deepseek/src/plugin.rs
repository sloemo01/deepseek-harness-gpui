//! Cordis plugin half of `packages/web/web-search-deepseek`.
//!
//! The TypeScript row reads `web` and `deepseekAuth`, resolves one options
//! snapshot per operation, and registers a search provider whose `ready()`
//! answers whether that snapshot has a credential to send. The native host
//! supplies the same adapters over `ctx.web`, `ctx.deepseekAuth`, and the
//! launcher's frozen `launchEnvironment` snapshot.

use std::collections::BTreeMap;
use std::sync::Arc;

use dsh_account_deepseek_auth::units::u004a::{
    AuthorizeFailure, CredentialRef, DeepSeekApiKeyHeader, DeepSeekAuth, DeepSeekAuthBilling,
    DeepSeekAuthCandidateResolution, DeepSeekAuthConnection, DeepSeekAuthDestination,
    DeepSeekAuthKind, DeepSeekAuthRequest, DeepSeekAuthorization,
};
use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow, bail},
    async_trait,
    serde_json::Value,
};
use dsh_util_launch_environment::units::u078a::{
    DSH_LAUNCH_ENVIRONMENT_KEY, LaunchEnvironmentSnapshot, process_launch_environment_snapshot,
};
use dsh_web_web::units::u109b::{
    CancellationToken, LocalizedText, SearchProvider, SearchRequest, SearchResult, WebError,
    WebRuntime,
};

use crate::units::u108c::plugin as unit_plugin;
use crate::units::u108c::plugin::{
    ApiKeyHeader, AuthBilling, CredentialRefError, DeepSeekAuthFacade,
    SearchAuthCandidateResolution, SearchAuthRequest, SearchCredentialCandidate,
    SearchCredentialKindKey, SearchProviderRegistration, WebSearchDeepseekConfig,
    WebSearchDeepseekHost, WebSearchProviderRegistry, apply,
};
use crate::units::u108c::provider::{
    DEEPSEEK_DEFAULT_API_VERSION, DEEPSEEK_DEFAULT_MAX_TOKENS, DEEPSEEK_DEFAULT_MAX_USES,
    DEEPSEEK_DEFAULT_MODEL, DEEPSEEK_PROVIDER_ID, DEEPSEEK_SEARCH_PROVIDER_DESCRIPTION,
    DeepSeekSearchProvider, RejectFuture, SearchAuthorizeError, SearchAuthorization,
    SearchCredentialKind,
};
use crate::units::u108c::types::DeepSeekSearchLlmRequest;

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "web-search-deepseek";

/// The web seam this provider registers into, and the DeepSeek authentication its
/// searches ask for credentials.
pub const INJECT: [&str; 2] = ["web", "deepseekAuth"];

/// Parse one row's `config` object and apply the schema defaults.
///
/// # Errors
/// The schemastery-shaped field error for a declared value outside its type or
/// lower bound, and the credential-reference brand error for `apiKeyEnv`.
pub fn config_from_value(value: &Value) -> Result<WebSearchDeepseekConfig> {
    let config = WebSearchDeepseekConfig {
        api_key: optional_string(value, "apiKey")?,
        api_key_env: string_or(value, "apiKeyEnv", unit_plugin::DEFAULT_API_KEY_ENV)?,
        base_url: optional_string(value, "baseURL")?,
        model: string_or(value, "model", DEEPSEEK_DEFAULT_MODEL)?,
        api_version: string_or(value, "apiVersion", DEEPSEEK_DEFAULT_API_VERSION)?,
        max_tokens: positive_integer_or(value, "maxTokens", DEEPSEEK_DEFAULT_MAX_TOKENS)?,
        max_uses: positive_integer_or(value, "maxUses", DEEPSEEK_DEFAULT_MAX_USES)?,
    };
    config.validate().map_err(|error| anyhow!(error))?;
    Ok(config)
}

fn optional_string(value: &Value, field: &str) -> Result<Option<String>> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(other) => Err(anyhow!(
            "$.{field} expected string but got {}",
            display_json(other)
        )),
    }
}

fn string_or(value: &Value, field: &str, default: &str) -> Result<String> {
    Ok(optional_string(value, field)?.unwrap_or_else(|| default.to_owned()))
}

fn positive_integer_or(value: &Value, field: &str, default: usize) -> Result<usize> {
    let number = match value.get(field) {
        None | Some(Value::Null) => return Ok(default),
        Some(Value::Number(number)) => number
            .as_f64()
            .ok_or_else(|| anyhow!("$.{field} expected number but got {number}"))?,
        Some(other) => {
            return Err(anyhow!(
                "$.{field} expected number but got {}",
                display_json(other)
            ));
        }
    };
    if !(number >= 1.0) {
        bail!("{field} expected number >= 1");
    }
    Ok(number as usize)
}

fn display_json(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => format!("{value:?}"),
        Value::Array(values) => values.len().to_string(),
        Value::Object(_) => "object".into(),
    }
}

/// `ctx.deepseekAuth` narrowed to the registry and readiness operations this row calls.
struct NativeDeepSeekAuth {
    auth: Arc<DeepSeekAuth>,
}

impl NativeDeepSeekAuth {
    fn request(&self, request: &SearchAuthRequest) -> Option<DeepSeekAuthRequest> {
        let connections = request
            .connections
            .iter()
            .map(|(kind, connection)| {
                let kind = match kind {
                    SearchCredentialKindKey::ApiKey => DeepSeekAuthKind::ApiKey,
                    SearchCredentialKindKey::Account => DeepSeekAuthKind::Account,
                };
                let reference = CredentialRef::new(&connection.reference).ok()?;
                Some((
                    kind,
                    DeepSeekAuthConnection {
                        base_url: connection.base_url.clone(),
                        reference: Some(reference),
                        owner: None,
                    },
                ))
            })
            .collect::<Option<BTreeMap<_, _>>>()?;
        Some(DeepSeekAuthRequest {
            consumer: request.consumer.clone(),
            accepts: request
                .accepts
                .iter()
                .map(|kind| match kind {
                    SearchCredentialKind::ApiKey => DeepSeekAuthKind::ApiKey,
                    SearchCredentialKind::Account => DeepSeekAuthKind::Account,
                })
                .collect(),
            billing: Some(match request.billing {
                AuthBilling::Auto => DeepSeekAuthBilling::Auto,
                AuthBilling::ApiKey => DeepSeekAuthBilling::ApiKey,
                AuthBilling::Account => DeepSeekAuthBilling::Account,
            }),
            route: request.route.clone(),
            destination: DeepSeekAuthDestination::Url(request.destination_url.clone()),
            connections,
            api_key_headers: Some(
                request
                    .api_key_headers
                    .iter()
                    .map(|header| match header {
                        ApiKeyHeader::XApiKey => DeepSeekApiKeyHeader::XApiKey,
                        ApiKeyHeader::Authorization => DeepSeekApiKeyHeader::Authorization,
                    })
                    .collect(),
            ),
        })
    }
}

fn authorize_failure(error: AuthorizeFailure) -> SearchAuthorizeError {
    Box::new(error)
}

#[async_trait]
impl DeepSeekAuthFacade for NativeDeepSeekAuth {
    fn route_kind(
        &self,
        route: Option<&str>,
    ) -> Option<SearchCredentialKind> {
        self.auth.route_kind(route).map(|kind| match kind {
            DeepSeekAuthKind::ApiKey => SearchCredentialKind::ApiKey,
            DeepSeekAuthKind::Account => SearchCredentialKind::Account,
        })
    }

    async fn authorize(
        &self,
        request: &SearchAuthRequest,
        signal: &CancellationToken,
    ) -> Result<Option<SearchAuthorization>, SearchAuthorizeError> {
        let Some(request) = self.request(request) else {
            return Ok(None);
        };
        let authorization = self
            .auth
            .authorize(&request, Some(signal))
            .await
            .map_err(authorize_failure)?;
        Ok(authorization.map(map_authorization))
    }

    fn candidates(&self, request: &SearchAuthRequest) -> Vec<SearchAuthCandidateResolution> {
        let Some(request) = self.request(request) else {
            return vec![SearchAuthCandidateResolution::Unresolved];
        };
        self.auth
            .candidates(&request)
            .into_iter()
            .map(|resolution| match resolution {
                DeepSeekAuthCandidateResolution::Unresolved(_) => {
                    SearchAuthCandidateResolution::Unresolved
                }
                DeepSeekAuthCandidateResolution::Candidate(candidate) => {
                    SearchAuthCandidateResolution::Candidate(Box::new(
                        NativeSearchCredentialCandidate { candidate },
                    ))
                }
            })
            .collect()
    }
}

fn map_authorization(authorization: DeepSeekAuthorization) -> SearchAuthorization {
    SearchAuthorization {
        kind: match authorization.kind {
            DeepSeekAuthKind::ApiKey => SearchCredentialKind::ApiKey,
            DeepSeekAuthKind::Account => SearchCredentialKind::Account,
        },
        endpoint: authorization.endpoint,
        headers: authorization.headers,
        reject: authorization.reject.map(|reject| {
            Arc::new(move || reject())
                as Arc<dyn Fn() -> RejectFuture + Send + Sync>
        }),
        revoked: authorization.revoked,
    }
}

struct NativeSearchCredentialCandidate {
    candidate: dsh_account_deepseek_auth::units::u004a::DeepSeekAuthCandidate,
}

#[async_trait]
impl SearchCredentialCandidate for NativeSearchCredentialCandidate {
    async fn configured(&self) -> Result<bool, SearchAuthorizeError> {
        self.candidate
            .configured()
            .await
            .map_err(|error| Box::new(error) as SearchAuthorizeError)
    }
}

/// Host facts `index.ts` reads from the launch environment, the current initiator, and
/// the initiating session log.
struct NativeSearchHost {
    launch_environment: LaunchEnvironmentSnapshot,
}

impl WebSearchDeepseekHost for NativeSearchHost {
    fn launch_environment_value(&self, name: &str) -> Option<String> {
        self.launch_environment.get(name).map(|entry| entry.value)
    }

    /// The native host has no `currentInitiator()` stack: a search that no agent
    /// initiated resolves no route, exactly as the oracle's optional chain does when
    /// no initiator is active.
    fn current_initiator_route(&self) -> Option<String> {
        None
    }

    /// Without an initiator there is no session to append to; the oracle's optional
    /// chain skips the append in the same state.
    fn record_llm_request(&self, _request: &DeepSeekSearchLlmRequest) -> Result<(), WebError> {
        Ok(())
    }
}

/// `ctx.web` narrowed to the registration operation this row performs.
struct WebSeamRegistry {
    web: Arc<WebRuntime>,
}

impl WebSearchProviderRegistry for WebSeamRegistry {
    fn register_search_provider(
        &self,
        registration: SearchProviderRegistration,
    ) -> Result<Box<dyn FnOnce() + Send>, WebError> {
        let provider = Arc::new(RegisteredSearchProvider {
            provider: registration.provider,
            ready: registration.ready,
        });
        let guard = self.web.register_search_provider(provider)?;
        Ok(Box::new(move || drop(guard)))
    }
}

/// The seam-facing projection of the DeepSeek provider: same id, description, and
/// availability, plus the plugin's readiness answer.
struct RegisteredSearchProvider {
    provider: Arc<DeepSeekSearchProvider>,
    ready: Arc<
        dyn Fn(
                Option<String>,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<bool, CredentialRefError>> + Send>,
            > + Send
            + Sync,
    >,
}

fn description_text() -> LocalizedText {
    let description = DEEPSEEK_SEARCH_PROVIDER_DESCRIPTION;
    BTreeMap::from([
        ("en".to_owned(), description.en.to_owned()),
        ("zh".to_owned(), description.zh.to_owned()),
        ("ja".to_owned(), description.ja.to_owned()),
        ("es".to_owned(), description.es.to_owned()),
        ("fr".to_owned(), description.fr.to_owned()),
        ("de".to_owned(), description.de.to_owned()),
        ("ru".to_owned(), description.ru.to_owned()),
        ("pt".to_owned(), description.pt.to_owned()),
    ])
}

#[async_trait]
impl SearchProvider for RegisteredSearchProvider {
    fn id(&self) -> &str {
        DEEPSEEK_PROVIDER_ID
    }

    fn description(&self) -> Option<LocalizedText> {
        Some(description_text())
    }

    fn available(&self) -> bool {
        self.provider.available()
    }

    async fn ready(&self, llm_provider: Option<&str>) -> bool {
        match (self.ready)(llm_provider.map(str::to_owned)).await {
            Ok(ready) => ready,
            // `apply` validated `apiKeyEnv` at mount, so a later failure can only come from a
            // replaced section; the oracle's rejection propagates, a boolean cannot.
            Err(error) => {
                dsh_prelude::tracing::warn!(
                    "web-search-deepseek: readiness check failed: {error}"
                );
                false
            }
        }
    }

    async fn search(
        &self,
        request: SearchRequest<'_>,
        cancellation: &CancellationToken,
    ) -> Result<SearchResult, WebError> {
        self.provider.search(request, cancellation).await
    }
}

/// The DeepSeek web-search provider row.
pub struct WebSearchDeepseekPlugin {
    config: WebSearchDeepseekConfig,
}

impl WebSearchDeepseekPlugin {
    pub fn new(config: WebSearchDeepseekConfig) -> Self {
        Self { config }
    }
}

#[async_trait]
impl Plugin for WebSearchDeepseekPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let web = ctx
            .get::<WebRuntime>("web")
            .ok_or_else(|| anyhow!("web-search-deepseek requires the web service"))?;
        let auth = ctx
            .get::<DeepSeekAuth>("deepseekAuth")
            .ok_or_else(|| anyhow!("web-search-deepseek requires the deepseekAuth service"))?;
        let launch_environment = ctx
            .get::<LaunchEnvironmentSnapshot>(DSH_LAUNCH_ENVIRONMENT_KEY)
            .map(|snapshot| (*snapshot).clone())
            .unwrap_or_else(process_launch_environment_snapshot);

        self.config.validate().map_err(|error| anyhow!(error))?;
        let registry = WebSeamRegistry { web };
        let host = Arc::new(NativeSearchHost { launch_environment });
        let facade = Arc::new(NativeDeepSeekAuth { auth });
        let config = self.config.clone();
        let dispose = apply(&registry, host, facade, move || config.clone())
            .map_err(|error| anyhow!("{error}"))?;
        ctx.effect(move || async move { dispose() })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_account_deepseek_auth::units::u004a::facades::BoxedResultFuture;
    use dsh_account_deepseek_auth::units::u004a::{CredentialRef, CredentialRefResolver, LaunchEnvironment};
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use dsh_web_web::units::u109b::{Volatile, WebRuntime, WebRuntimeConfig};

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    struct CredentialStore {
        present: bool,
    }

    impl CredentialRefResolver for CredentialStore {
        fn resolve<'a>(&'a self, _reference: &'a CredentialRef) -> BoxedResultFuture<Option<String>> {
            let value = self.present.then(|| "sk-test".to_owned());
            Box::pin(async move { Ok(value) })
        }

        fn configured<'a>(&'a self, _reference: &'a CredentialRef) -> BoxedResultFuture<bool> {
            let present = self.present;
            Box::pin(async move { Ok(present) })
        }
    }

    struct EmptyEnvironment;

    impl LaunchEnvironment for EmptyEnvironment {
        fn get(&self, _name: &str) -> Option<String> {
            None
        }
    }

    fn auth(present: bool) -> Arc<DeepSeekAuth> {
        Arc::new(DeepSeekAuth::new(
            Arc::new(CredentialStore { present }),
            Arc::new(EmptyEnvironment),
            None,
        ))
    }

    struct WebSeam;

    #[async_trait]
    impl Plugin for WebSeam {
        fn name(&self) -> &'static str {
            "test-web-seam"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(
                "web",
                Arc::new(WebRuntime::new(WebRuntimeConfig {
                    search_provider: Volatile::new(None),
                    fetch_provider: Volatile::new(None),
                })),
            )?;
            Ok(())
        }
    }

    struct AuthSeam(Arc<DeepSeekAuth>);

    #[async_trait]
    impl Plugin for AuthSeam {
        fn name(&self) -> &'static str {
            "test-deepseek-auth-seam"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("deepseekAuth", self.0.clone())?;
            Ok(())
        }
    }

    #[test]
    fn config_fills_every_defaulted_field() {
        let config = config_from_value(&json!({})).unwrap();
        assert_eq!(config, WebSearchDeepseekConfig::default());
        let config = config_from_value(&json!({
            "apiKey": "sk-literal",
            "apiKeyEnv": "MY_KEY",
            "baseURL": "https://probe.invalid/v1",
            "model": "probe-model",
            "apiVersion": "2099-01-01",
            "maxTokens": 8,
            "maxUses": 2,
        }))
        .unwrap();
        assert_eq!(config.api_key.as_deref(), Some("sk-literal"));
        assert_eq!(config.api_key_env, "MY_KEY");
        assert_eq!(config.base_url.as_deref(), Some("https://probe.invalid/v1"));
        assert_eq!(config.model, "probe-model");
        assert_eq!(config.api_version, "2099-01-01");
        assert_eq!(config.max_tokens, 8);
        assert_eq!(config.max_uses, 2);
    }

    #[test]
    fn config_rejects_out_of_range_and_unbranded_values() {
        assert_eq!(
            config_from_value(&json!({"maxTokens": 0}))
                .unwrap_err()
                .to_string(),
            "maxTokens expected number >= 1"
        );
        assert_eq!(
            config_from_value(&json!({"maxUses": 0}))
                .unwrap_err()
                .to_string(),
            "maxUses expected number >= 1"
        );
        assert_eq!(
            config_from_value(&json!({"model": 7})).unwrap_err().to_string(),
            "$.model expected string but got 7"
        );
        assert!(
            config_from_value(&json!({"apiKeyEnv": "not-a-ref"}))
                .unwrap_err()
                .to_string()
                .contains("must match /^[A-Za-z_][A-Za-z0-9_]*$/")
        );
    }

    #[test]
    fn plugin_registers_the_deepseek_provider_with_its_localized_description() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&WebSeam).await.unwrap();
            runtime.mount(&AuthSeam(auth(false))).await.unwrap();
            runtime
                .mount(&WebSearchDeepseekPlugin::new(
                    WebSearchDeepseekConfig::default(),
                ))
                .await
                .unwrap();
            let web = runtime.get::<WebRuntime>("web").unwrap();
            let listed = web.list_providers();
            assert_eq!(listed.search.len(), 1);
            assert_eq!(listed.search[0].id, "deepseek-official");
            let description = listed.search[0]
                .description
                .as_ref()
                .expect("the provider declares a picker description");
            assert_eq!(description.len(), 8);
            assert_eq!(
                description.get("en").map(String::as_str),
                Some(DEEPSEEK_SEARCH_PROVIDER_DESCRIPTION.en)
            );
            let provider = web
                .select_search_provider(Some("deepseek-official"))
                .expect("the only provider auto-selects");
            assert!(provider.available());
            // No credential is configured for either kind.
            assert!(!provider.ready(None).await);
            runtime.shutdown().await;
        });
    }

    #[test]
    fn readiness_follows_the_configured_api_key() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&WebSeam).await.unwrap();
            runtime.mount(&AuthSeam(auth(true))).await.unwrap();
            runtime
                .mount(&WebSearchDeepseekPlugin::new(
                    WebSearchDeepseekConfig::default(),
                ))
                .await
                .unwrap();
            let web = runtime.get::<WebRuntime>("web").unwrap();
            let provider = web.select_search_provider(None).unwrap();
            assert!(
                provider.ready(Some("deepseek-official")).await,
                "the referenced API key is configured"
            );
            runtime.shutdown().await;
        });
    }

    #[test]
    fn route_kind_maps_the_connected_deployment() {
        let auth = auth(false);
        let guard = auth
            .connect(
                DeepSeekAuthKind::ApiKey,
                "deepseek-official",
                Arc::new(|| {
                    Ok(DeepSeekAuthConnection {
                        base_url: "https://probe.invalid/v1".into(),
                        reference: Some(CredentialRef::new("DEEPSEEK_API_KEY").unwrap()),
                        owner: None,
                    })
                }),
            )
            .unwrap();
        let facade = NativeDeepSeekAuth { auth };
        assert_eq!(
            facade.route_kind(Some("deepseek-official")),
            Some(SearchCredentialKind::ApiKey)
        );
        assert_eq!(facade.route_kind(Some("deepseek-account")), None);
        drop(guard);
        assert_eq!(facade.route_kind(Some("deepseek-official")), None);
    }

    #[test]
    fn plugin_requires_both_seams() {
        block_on(async {
            let mut runtime = Runtime::new();
            let error = runtime
                .mount(&WebSearchDeepseekPlugin::new(
                    WebSearchDeepseekConfig::default(),
                ))
                .await
                .expect_err("mounting without web fails");
            assert!(format!("{error:#}").contains("requires the web service"));
            let mut runtime = Runtime::new();
            runtime.mount(&WebSeam).await.unwrap();
            let error = runtime
                .mount(&WebSearchDeepseekPlugin::new(
                    WebSearchDeepseekConfig::default(),
                ))
                .await
                .expect_err("mounting without deepseekAuth fails");
            assert!(format!("{error:#}").contains("requires the deepseekAuth service"));
        });
    }
}
