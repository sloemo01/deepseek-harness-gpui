//! Native factories for product plugins owned by finished migration units.
//!
//! Factories construct one plugin per composed row. They do not share plugin
//! instances across rows, retain activation state after disposal, or start
//! unbounded background work; row count and plugin-owned bounds therefore govern
//! their memory use.

use std::collections::HashMap;
use std::sync::Arc;

use super::subagent_service::{NativeSubagentService, SubagentProviderDescriptor};
use dsh_account_deepseek_auth::units::u004a::facades::BoxedResultFuture;
use dsh_account_deepseek_auth::units::u004a::{
    AccountCredentialProvider, AccountRequestCredential, CredentialRef, CredentialRefResolver, DeepSeekAuth, LaunchEnvironment,
};
use dsh_api_session_controller::units::u002::composer::TurnCompositionServices;
use dsh_bundle_headless::units::u103a::runner::HeadlessTreeWorkService;
use dsh_client_modules::units::u137b::{
    BundleRequest, ClientModuleRegistry, Principal, boot_injections, release_for_version,
};
use dsh_cordis::{
    Context, Plugin,
    js_bridge::{JS_BRIDGE_SERVICE_KEY, JsBridge, JsCompatFacade},
};
use dsh_core_scope::units::u041a::{PRESET_REGISTRATION_SCOPE_SERVICE, ScopeKey};
use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig;
use dsh_core_agent_loop::units::u029a::DEFAULT_MAX_PARALLEL_TOOL_CALLS;
mod agent_loop;
pub use agent_loop::NativeAgentLoopService;
pub(super) use agent_loop::AgentLoopBridge;
use dsh_core_session::units::u023a::SessionStore;
#[cfg(test)]
use dsh_core_session::SessionHeader;
use dsh_core_system_prompt::units::u042a::{
    ContributionText, PromptSection, SystemPrompt,
    render::{
        BEHAVIOR_PROGRESS_UPDATES_DETAIL_ORDER, BEHAVIOR_PROGRESS_UPDATES_ORDER, DEPLOYMENT_PERSONA_PREFIX_ORDER,
        DEPLOYMENT_PERSONA_SUFFIX_ORDER, HARNESS_IDENTITY_ORDER,
        PERSONA_PREFIX_SECTION, PERSONA_SUFFIX_SECTION, PROGRESS_UPDATES_DETAIL_SECTION, PROGRESS_UPDATES_DETAIL_TEXT,
    },
};
use dsh_core_tools::units::u022a::{
    TOOL_REGISTRATION_SCOPE_SERVICE, ToolOrder, ToolRegistration, ToolRegistry,
};
use dsh_core_tools::units::u022b::{
    HarnessError, ToolDefinition, ToolOutputDefinition, ToolRunContext,
};
use dsh_extensions_tool_cordis::units::u101a::plugin::ToolCordisPlugin;
use dsh_extensions_tool_cordis::units::u101a::{
    AbortSignal, AgentHandle, CordisInspectFacade, CordisInspectHandle, CordisInspectProviderView,
    CordisInspectTool, CordisToolsFacade, CordisToolsHandle, HostCordisInspectProviderRegistration,
    InspectPlatform, InspectQueryFailure, RegistrationDisposer, ToolExecutionContext,
};
use dsh_host_webserver::units::u007c::{
    IndexInjection, IndexInjectionPlacement, RegistrationGuard, WebAuthPolicy, WebAuthenticationRule,
    WebPeer, WebResourceRoute, WebResponse, WebRouteKind, WebServer, WebServerConfig, resource,
};
use dsh_interaction_commands::units::u007c::CommandRuntime;
use dsh_interaction_commands::units::u007c::js_mirror::CommandRuntimeMirror;
use super::host_events::{EARLY_CREDENTIAL_CHANGES, EarlyCredentialChanges};
use dsh_interaction_user_approval::units::u009c::{
    ApprovalConfig, ApprovalPlugin, ApprovalService as UserApprovalService,
    ToolPipelineApprovalService,
};
use dsh_llm_llm::units::u085c::{LlmRuntime, LlmServicePlugin};
use dsh_llm_llm_deepseek::units::u087b::config::DeepSeekOptions;
use dsh_llm_llm_deepseek_account::units::u090a::DeepSeekAccountPlugin;
use dsh_llm_llm_deepseek_api_key::units::u090a::DeepSeekApiKeyPlugin;
use dsh_llm_llm_pi_ai::units::u084b::plugin::PiAiPlugin;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::{self, Value, json},
};
use dsh_session_session_checkpoint_policy::units::u038a::SessionCheckpointPolicyPlugin;
use dsh_session_session_projection::integration::{
    SessionProjectionRuntime, TurnOutlineRegistrationAdapter,
};
use dsh_session_session_telemetry_otel::units::u036a::{
    Config as SessionTelemetryConfig, OpenTelemetryBackendDependencies,
    OpenTelemetrySessionBackendPlugin,
};
use dsh_session_session_turn_outline::units::u032b::TurnOutlinePlugin;
use dsh_spill_spill::units::u029b::{self as spill, SpillStore};
use dsh_spill_spill_local::units::u038b::{Config as SpillConfig, LocalSpillStore};
use dsh_util_launch_environment::process_launch_environment_snapshot;
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};

#[path = "authentication_token.rs"]
pub(crate) mod authentication_token;

pub(crate) struct CredentialsLocalFactory;

impl NativeFactory for CredentialsLocalFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: dsh_credentials_credentials_local::units::u005b::Config =
            serde_json::from_value(config)?;
        Ok(Arc::new(CredentialsLocalPlugin { config }))
    }
}

struct CredentialsLocalPlugin {
    config: dsh_credentials_credentials_local::units::u005b::Config,
}

#[async_trait]
impl Plugin for CredentialsLocalPlugin {
    fn name(&self) -> &'static str {
        "credentials-local"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let provider = Arc::new(
            dsh_credentials_credentials_local::units::u005b::LocalCredentialProvider::open(
                self.config.clone(),
            )
            .await
            .map_err(|error| anyhow!(error.to_string()))?,
        );
        let erased: Arc<dyn dsh_credentials_credentials::units::u007a::CredentialProvider> =
            provider.clone();
        ctx.provide(
            "credentials",
            Arc::new(dsh_llm_llm_pi_ai::units::u084a::auth::HarnessCredentialService(erased)),
        )?;
        // The same store, concrete, for hosts that also relay its change events
        // (the web backend's credentials Remote), so Settings and the model
        // routes read and write one file.
        ctx.provide("credentials.local", provider.clone())?;
        ctx.provide(EARLY_CREDENTIAL_CHANGES, Arc::new(EarlyCredentialChanges::of(&provider)))?;
        ctx.effect(move || async move {
            provider.close().await;
        })?;
        Ok(())
    }
}

struct AuthorizationFactory([String; 1]);

impl NativeFactory for AuthorizationFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(AuthorizationPlugin))
    }
}

struct AuthorizationPlugin;

#[async_trait]
impl Plugin for AuthorizationPlugin {
    fn name(&self) -> &'static str {
        "authorization"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let credentials = ctx
            .get::<dsh_llm_llm_pi_ai::units::u084a::auth::HarnessCredentialService>("credentials")
            .ok_or_else(|| anyhow!("authorization: missing required service credentials"))?;
        ctx.provide(
            "authorization",
            Arc::new(
                dsh_credentials_authorization::units::u005b::AuthorizationService::new(
                    credentials.0.clone(),
                ),
            ),
        )?;
        Ok(())
    }
}

struct LlmFactory;

struct AgentDefaultModelFactory;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentDefaultModelRowConfig {
    provider: String,
    model: String,
    reasoning_effort: Option<String>,
}

impl NativeFactory for AgentDefaultModelFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: AgentDefaultModelRowConfig = serde_json::from_value(config)?;
        Ok(Arc::new(AgentDefaultModelPlugin {
            service: AgentDefaultModelConfig::new(
                config.provider,
                config.model,
                config.reasoning_effort,
                None,
            )
            .map_err(|error| anyhow!(error.to_string()))?,
        }))
    }
}

struct AgentDefaultModelPlugin {
    service: AgentDefaultModelConfig,
}

#[async_trait]
impl Plugin for AgentDefaultModelPlugin {
    fn name(&self) -> &'static str {
        "agent-default-model"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        super::plugin_default_model::register(&self.service);
        ctx.provide("agentDefaultModel", Arc::new(self.service.clone()))?;
        let service = self.service.clone();
        ctx.provide(
            "agentDefaultModelSelection",
            Arc::new(dsh_cordis::js_bridge::JsServiceSource(Box::new(move || {
                super::plugin_default_model::scope_value(&service)
            }))),
        )?;
        Ok(())
    }
}

/// Requires `llm` and `authorization`: the plugin registers sign-in flows once
/// at apply time and the loader has no reactive optional injection, so waiting
/// for `authorization` keeps flow registration independent of row order.
struct PiAiFactory([String; 1]);
struct DeepSeekAuthFactory;
struct DeepSeekApiKeyFactory([String; 2], Arc<dsh_llm_llm_deepseek::units::u087b::types::RequestExtensionsHub>);
struct DeepSeekAccountFactory([String; 2], Arc<dsh_llm_llm_deepseek::units::u087b::types::RequestExtensionsHub>);

impl NativeFactory for PiAiFactory {
    fn supports_live_config(&self) -> bool {
        true
    }

    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: dsh_llm_llm_pi_ai::units::u084b::config::Config =
            serde_json::from_value(config)?;
        Ok(Arc::new(
            PiAiPlugin::new(config)
                .map_err(dsh_prelude::anyhow::Error::msg)?
                .with_images(super::model_images::mount),
        ))
    }
}

struct EnvironmentCredentialResolver;

impl CredentialRefResolver for EnvironmentCredentialResolver {
    fn resolve<'a>(&'a self, reference: &'a CredentialRef) -> BoxedResultFuture<Option<String>> {
        let value = std::env::var(reference.as_str())
            .ok()
            .filter(|value| !value.is_empty());
        Box::pin(async move { Ok(value) })
    }

    fn configured<'a>(&'a self, reference: &'a CredentialRef) -> BoxedResultFuture<bool> {
        let configured = std::env::var(reference.as_str())
            .ok()
            .is_some_and(|value| !value.is_empty());
        Box::pin(async move { Ok(configured) })
    }
}

struct ProcessLaunchEnvironment;

impl LaunchEnvironment for ProcessLaunchEnvironment {
    fn get(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}

/// Service key of the account credential seat the Host binds after boot.
pub const ACCOUNT_CREDENTIALS_SERVICE: &str = "deepseekAccount.credentials";

/// Late-bound account credential provider: the profile boots before the Host
/// opens its account store, so `deepseekAuth` reads the provider per request.
#[derive(Default)]
pub struct AccountCredentialSeat(std::sync::OnceLock<Arc<dyn AccountCredentialProvider>>);

impl AccountCredentialSeat {
    /// Bind the Host's account service; later binds are ignored.
    pub fn bind(&self, provider: Arc<dyn AccountCredentialProvider>) {
        let _ = self.0.set(provider);
    }
}

impl AccountCredentialProvider for AccountCredentialSeat {
    fn resolve_request_credential<'a>(
        &'a self,
        endpoint: &'a str,
    ) -> BoxedResultFuture<Option<AccountRequestCredential>> {
        match self.0.get() {
            Some(provider) => provider.resolve_request_credential(endpoint),
            None => Box::pin(async { Ok(None) }),
        }
    }
}

struct DeepSeekAuthPlugin;

#[async_trait]
impl Plugin for DeepSeekAuthPlugin {
    fn name(&self) -> &'static str {
        "deepseek-auth"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let seat = Arc::new(AccountCredentialSeat::default());
        ctx.provide(ACCOUNT_CREDENTIALS_SERVICE, seat.clone())?;
        ctx.provide(
            "deepseekAuth",
            Arc::new(DeepSeekAuth::new(
                Arc::new(EnvironmentCredentialResolver),
                Arc::new(ProcessLaunchEnvironment),
                Some(seat),
            )),
        )?;
        Ok(())
    }
}

impl NativeFactory for DeepSeekAuthFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(DeepSeekAuthPlugin))
    }
}

#[derive(serde::Deserialize)]
struct DeepSeekApiKeyRowConfig {
    #[serde(flatten)]
    options: DeepSeekOptions,
    #[serde(rename = "modelsTimeoutMs")]
    models_timeout_ms: Option<f64>,
    #[serde(rename = "modelsMaxAgeMs")]
    models_max_age_ms: Option<f64>,
    #[serde(rename = "apiKeyEnv")]
    api_key_env: Option<String>,
}

impl NativeFactory for DeepSeekApiKeyFactory {
    fn supports_live_config(&self) -> bool {
        true
    }

    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: DeepSeekApiKeyRowConfig = serde_json::from_value(config)?;
        Ok(Arc::new(
            DeepSeekApiKeyPlugin::new(
                config.options,
                config.models_timeout_ms,
                config.models_max_age_ms,
                config.api_key_env,
                Some(process_launch_environment_snapshot()),
            )
            .map_err(dsh_prelude::anyhow::Error::msg)?
            .with_extensions(self.1.clone())
            .with_images(Arc::new(super::model_images::mount_deepseek)),
        ))
    }
}

#[derive(serde::Deserialize)]
struct DeepSeekAccountRowConfig {
    #[serde(flatten)]
    options: DeepSeekOptions,
    #[serde(rename = "modelOverrides", default)]
    model_overrides:
        HashMap<String, dsh_llm_llm_deepseek::units::u087b::listed_catalog::ModelOverride>,
    #[serde(rename = "modelsTimeoutMs")]
    models_timeout_ms: Option<f64>,
    #[serde(rename = "modelsMaxAgeMs")]
    models_max_age_ms: Option<f64>,
}

impl NativeFactory for DeepSeekAccountFactory {
    fn supports_live_config(&self) -> bool {
        true
    }

    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: DeepSeekAccountRowConfig = serde_json::from_value(config)?;
        Ok(Arc::new(
            DeepSeekAccountPlugin::new(
                config.options,
                config.model_overrides,
                config.models_timeout_ms,
                config.models_max_age_ms,
                Some(process_launch_environment_snapshot()),
                None,
            )
            .map_err(dsh_prelude::anyhow::Error::msg)?
            .with_extensions(self.1.clone())
            .with_images(Arc::new(super::model_images::mount_deepseek)),
        ))
    }
}

struct WebServerFactory;

impl NativeFactory for WebServerFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: WebServerConfig = serde_json::from_value(config)?;
        Ok(Arc::new(WebServerPlugin { config }))
    }
}

struct WebServerPlugin {
    config: WebServerConfig,
}

#[async_trait]
impl Plugin for WebServerPlugin {
    fn name(&self) -> &'static str {
        "webserver"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let server = WebServer::new(self.config.clone())?;
        // The JS reverse-route plane is part of the webserver composition:
        // captured legacy-JS route registrations mirror into this exact
        // service instance's tables, exactly where the oracle's
        // `ctx.webServer.register` commits inside the plugin's apply.
        let mirror: Arc<dyn dsh_cordis::js_bridge::JsWebRouteMirror> =
            dsh_host_webserver::units::u007c::js_mirror::WebServerRouteMirror::new(server.clone());
        ctx.provide("webServer", server)?;
        ctx.provide(
            dsh_cordis::js_bridge::JS_WEB_ROUTE_MIRROR_SERVICE_KEY,
            Arc::new(dsh_cordis::js_bridge::JsWebRouteMirrorService(mirror)),
        )?;
        Ok(())
    }
}

/// Native `webApp` projection. The socket owner records its bound port on the
/// `webServer` service after listen; URL consumers therefore read a live fact
/// rather than an activation-time guess. The retained startup config is one
/// small immutable row value, not a cache; it carries the exact print/open
/// decisions made by composition for the transport owner.
pub struct WebAppService {
    server: Arc<WebServer>,
    config: dsh_bundle_web_app::units::u099c::WebAppConfig,
}

impl WebAppService {
    pub fn advertised_url(&self) -> std::result::Result<String, String> {
        if let Some(public_url) = &self.config.public_url {
            return Ok(public_url.clone());
        }
        self.server.origin().map_err(|error| error.to_string())
    }

    /// Effective `web-runtime` row configuration after composition and patch
    /// evaluation. The clone is bounded by the row's single optional URL.
    pub fn startup_config(&self) -> dsh_bundle_web_app::units::u099c::WebAppConfig {
        self.config.clone()
    }
}

struct WebRuntimePlugin {
    config: WebRuntimeConfig,
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct WebRuntimeConfig {
    #[serde(default)]
    public_url: Option<String>,
    #[serde(default = "default_true")]
    surface_context: bool,
    #[serde(default = "default_true")]
    open_browser: bool,
    #[serde(default = "default_true")]
    print_url: bool,
}

fn default_true() -> bool {
    true
}

#[async_trait]
impl Plugin for WebRuntimePlugin {
    fn name(&self) -> &'static str {
        "web-runtime"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let server = ctx
            .get::<WebServer>("webServer")
            .ok_or_else(|| anyhow!("web-runtime requires webServer"))?;
        ctx.provide(
            "webApp",
            Arc::new(WebAppService {
                server,
                config: dsh_bundle_web_app::units::u099c::WebAppConfig {
                    open_browser: self.config.open_browser,
                    print_url: self.config.print_url,
                    surface_context: self.config.surface_context,
                    public_url: self.config.public_url.clone(),
                },
            }),
        )?;
        Ok(())
    }
}

struct WebRuntimeFactory([String; 1]);

impl NativeFactory for WebRuntimeFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let mut config: WebRuntimeConfig = serde_json::from_value(config)?;
        if config.public_url.as_ref().is_some_and(|url| url.is_empty()) {
            config.public_url = None;
        }
        // Oracle: the web-app Config schema transform validates and normalizes
        // the advertised root at load — an unusable root fails the row, and a
        // valid one is canonicalized to end in `/`.
        if let Some(public_url) = config.public_url.clone() {
            let parsed = dsh_bundle_web_app::units::u099c::parse_config_public_url(&public_url)
                .map_err(|error| anyhow!("{error}"))?;
            config.public_url = Some(parsed.href);
        }
        Ok(Arc::new(WebRuntimePlugin { config }))
    }
}

/// Authenticated route serving the composed client entry graph (the value the
/// index carries as `window.__DSH_BOOT__`) as JSON.
pub const CLIENT_BOOT_ROUTE: &str = "/plugins-boot.json";

/// Whose settings a page's graph carries: the owner's only for the owner. A
/// Peer whose principal is not known counts as someone else.
fn page_principal(peer: Option<&WebPeer>) -> Option<Principal> {
    peer.map(|peer| Principal { kind: peer.principal_kind.clone().unwrap_or_default() })
}

/// Response of [`CLIENT_BOOT_ROUTE`]: the current graph, never cached.
async fn client_boot_response(
    registry: &Arc<ClientModuleRegistry>,
    method: &str,
    principal: Option<Principal>,
) -> WebResponse {
    registry.activate_deferred_entries().await;
    if method != "GET" && method != "HEAD" {
        return WebResponse::empty(405).header("allow", "GET, HEAD");
    }
    match serde_json::to_vec(&registry.graph_for(principal.as_ref())) {
        Ok(body) => {
            let mut response = WebResponse::empty(200)
                .header("content-type", "application/json; charset=utf-8")
                .header("cache-control", "no-store");
            if method == "GET" {
                response.body = body;
            }
            response
        }
        Err(error) => {
            dsh_prelude::tracing::warn!(%error, "client-modules: boot graph does not serialize");
            WebResponse::empty(500)
        }
    }
}

/// Register the client-modules routes on `webserver`: anonymous bundle, chunk
/// and asset bytes under `/plugins`, and the authenticated
/// [`CLIENT_BOOT_ROUTE`] for pages whose script policy admits no inline boot
/// rows. Each returned guard removes its route when disposed.
/// @param webserver - server the routes are added to.
/// @param registry - the registry whose graph and bundles they serve.
/// @returns one guard per registered route.
pub fn register_client_module_routes(
    webserver: &WebServer,
    registry: &Arc<ClientModuleRegistry>,
) -> Result<Vec<RegistrationGuard>> {
    let bundles = registry.clone();
    let route = WebResourceRoute {
        kind: WebRouteKind::Prefix,
        path: dsh_client_modules::units::u137b::PLUGIN_ROUTE.to_owned(),
        auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
        resource: resource(move |request, _peer| {
            let registry = bundles.clone();
            async move {
                let if_none_match = request
                    .headers
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("if-none-match"))
                    .map(|(_, value)| value.clone());
                let response = registry
                    .fetch_bundle(&BundleRequest {
                        method: request.method,
                        url: request.url,
                        if_none_match,
                    })
                    .await;
                let mut out = WebResponse::empty(response.status);
                for (name, value) in response.headers {
                    out = out.header(name, value);
                }
                out.body = response.body.unwrap_or_default();
                out
            }
        }),
    };
    let route_guard = webserver
        .register(route)
        .map_err(|error| anyhow!("{error}"))?;
    let graph = registry.clone();
    let boot_route = WebResourceRoute {
        kind: WebRouteKind::Exact,
        path: CLIENT_BOOT_ROUTE.to_owned(),
        auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
        resource: resource(move |request, peer| {
            let registry = graph.clone();
            async move { client_boot_response(&registry, &request.method, page_principal(peer.as_ref())).await }
        }),
    };
    let boot_guard = match webserver.register(boot_route) {
        Ok(guard) => guard,
        Err(error) => {
            route_guard.dispose();
            return Err(anyhow!("{error}"));
        }
    };
    Ok(vec![route_guard, boot_guard])
}

/// Complete the deferred client-entry scan before an index page reads the
/// graph, so a page loaded directly gets the same rows as
/// [`CLIENT_BOOT_ROUTE`]. The scan runs once; later calls return at once.
/// On a multi-thread runtime it runs under `block_in_place` so the worker's
/// other tasks move to another thread while it enumerates packages.
fn scan_deferred_before_index(registry: &ClientModuleRegistry) {
    if !registry.has_deferred_entries() {
        return;
    }
    let scan = || {
        if let Err(error) = registry.scan_deferred_entries() {
            dsh_prelude::tracing::warn!(%error, "client-modules: deferred scan before index failed");
        }
    };
    match dsh_prelude::tokio::runtime::Handle::try_current() {
        Ok(handle)
            if handle.runtime_flavor() == dsh_prelude::tokio::runtime::RuntimeFlavor::MultiThread =>
        {
            dsh_prelude::tokio::task::block_in_place(scan)
        }
        _ => scan(),
    }
}

struct ClientModulesPlugin {
    registry: Arc<ClientModuleRegistry>,
}

#[async_trait]
impl Plugin for ClientModulesPlugin {
    fn name(&self) -> &'static str {
        "client-modules"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("clientModules", self.registry.clone())?;
        if let Some(webserver) = ctx.get::<WebServer>("webServer") {
            let guards = register_client_module_routes(&webserver, &self.registry)?;
            ctx.effect(move || async move {
                for guard in guards {
                    guard.dispose();
                }
            })?;

            let registry = self.registry.clone();
            let injection_guard = webserver.on_index_inject(Arc::new(move |rows, peer| {
                scan_deferred_before_index(&registry);
                for row in boot_injections(&registry.graph_for(page_principal(Some(peer)).as_ref())) {
                    let converted = match row.kind.as_str() {
                        "global" => row
                            .name
                            .zip(row.value)
                            .map(|(name, value)| IndexInjection::Global { name, value }),
                        "script" => row.text.map(|text| IndexInjection::Script {
                            placement: if row.placement.as_deref() == Some("body") {
                                IndexInjectionPlacement::Body
                            } else {
                                IndexInjectionPlacement::Head
                            },
                            text,
                        }),
                        "script-src" => row.src.map(|src| IndexInjection::ScriptSrc {
                            placement: if row.placement.as_deref() == Some("body") {
                                IndexInjectionPlacement::Body
                            } else {
                                IndexInjectionPlacement::Head
                            },
                            src,
                        }),
                        "script-preload" => {
                            row.src.map(|src| IndexInjection::ScriptPreload { src })
                        }
                        "style" => row.text.map(|text| IndexInjection::Style { text }),
                        "html" => row.text.map(|html| IndexInjection::Html {
                            placement: if row.placement.as_deref() == Some("body") {
                                IndexInjectionPlacement::Body
                            } else {
                                IndexInjectionPlacement::Head
                            },
                            html,
                        }),
                        _ => None,
                    };
                    if let Some(converted) = converted {
                        rows.push(converted);
                    }
                }
            }));
            ctx.effect(move || async move {
                injection_guard.dispose();
            })?;
        }
        Ok(())
    }
}

struct ClientModulesFactory;

impl NativeFactory for ClientModulesFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        let registry =
            ClientModuleRegistry::new_arc(release_for_version(env!("CARGO_PKG_VERSION")))
                .map_err(|error| anyhow!("{error}"))?;
        Ok(Arc::new(ClientModulesPlugin { registry }))
    }
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectionConfig {
    #[serde(default)]
    trusted_hosts: Vec<String>,
}

struct ConnectionPlugin {
    config: ConnectionConfig,
}

#[async_trait]
impl Plugin for ConnectionPlugin {
    fn name(&self) -> &'static str {
        "connection"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let connection =
            dsh_client_connection::HostConnectionService::new(self.config.trusted_hosts.clone());
        ctx.provide("connection", connection.clone())?;
        ctx.provide("connection.authentication", connection.authentication())?;
        if let Some(webserver) = ctx.get::<dsh_host_webserver::units::u007c::WebServer>("webServer")
        {
            let guard = connection.install_webserver_admission(&webserver);
            ctx.effect(move || async move {
                guard.dispose();
            })?;
        }
        let shutdown = connection.clone();
        ctx.effect(move || async move {
            shutdown.dispose();
        })?;
        Ok(())
    }
}

struct ConnectionFactory;

impl NativeFactory for ConnectionFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: ConnectionConfig = serde_json::from_value(config)?;
        Ok(Arc::new(ConnectionPlugin { config }))
    }
}

impl NativeFactory for LlmFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(LlmServicePlugin::new(LlmRuntime::new())))
    }
}

struct ApprovalFactory;

impl NativeFactory for ApprovalFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: ApprovalConfig = serde_json::from_value(config)?;
        Ok(Arc::new(ApprovalPlugin::new(config)))
    }
}

struct CheckpointPolicyFactory([String; 4]);

impl NativeFactory for CheckpointPolicyFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(SessionCheckpointPolicyPlugin::new()))
    }
}

struct TurnOutlineFactory([String; 1]);

impl NativeFactory for TurnOutlineFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(TurnOutlinePlugin))
    }
}

struct ToolCordisFactory([String; 2]);

impl NativeFactory for ToolCordisFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(NativeToolCordisPlugin))
    }
}

struct NativeToolCordisPlugin;

#[async_trait]
impl Plugin for NativeToolCordisPlugin {
    fn name(&self) -> &'static str {
        dsh_extensions_tool_cordis::units::u101a::SESSION_PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = ctx
            .get::<ToolRegistry>("tools")
            .ok_or_else(|| anyhow!("tool-cordis requires injected service tools"))?;
        let scope = ctx
            .get::<ScopeKey>(TOOL_REGISTRATION_SCOPE_SERVICE)
            .as_deref()
            .copied();
        let tools = CordisToolsHandle::new(Arc::new(CordisToolRegistry { registry, scope }));
        let inspect = match ctx.get::<CordisInspectHandle>("cordisInspect") {
            Some(inspect) => (*inspect).clone(),
            None => {
                let bridge = ctx
                    .get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
                    .ok_or_else(|| {
                        anyhow!("tool-cordis requires injected service cordisInspect")
                    })?;
                let inspect = BridgeCordisInspect {
                    bridge: bridge.bridge().clone(),
                    scope,
                };
                inspect.list().await?;
                CordisInspectHandle::new(Arc::new(inspect))
            }
        };
        ToolCordisPlugin::new()
            .apply_with_services(ctx, &tools, &inspect)
            .await
    }
}

struct BridgeCordisInspect {
    bridge: Arc<dyn JsBridge>,
    scope: Option<ScopeKey>,
}

struct CordisInspectInvocation {
    bridge: Arc<dyn JsBridge>,
    id: String,
    pending: bool,
}

impl Drop for CordisInspectInvocation {
    fn drop(&mut self) {
        if self.pending {
            let bridge = self.bridge.clone();
            let id = self.id.clone();
            if let Ok(runtime) = dsh_prelude::tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    if let Err(error) = bridge.abort_invocation(&id, None).await {
                        dsh_prelude::tracing::debug!(%error, "Cordis inspect cancellation failed");
                    }
                });
            }
        }
    }
}

fn inspect_bridge_failure(error: impl std::fmt::Display) -> InspectQueryFailure {
    InspectQueryFailure::new(error.to_string(), Some("INSPECT_FAILED".into()))
}

impl BridgeCordisInspect {
    async fn invoke(&self, request: Value) -> Result<Value, InspectQueryFailure> {
        let mut invocation = CordisInspectInvocation {
            bridge: self.bridge.clone(),
            id: dsh_prelude::uuid::Uuid::new_v4().to_string(),
            pending: request["kind"] == "query",
        };
        let result = self
            .bridge
            .invoke_cordis_inspect(&invocation.id, request)
            .await
            .map_err(inspect_bridge_failure)?;
        invocation.pending = false;
        if let Some(error) = result.get("error") {
            return Err(InspectQueryFailure {
                message: error["message"]
                    .as_str()
                    .unwrap_or("Cordis inspection failed")
                    .to_owned(),
                code: error["code"].as_str().map(str::to_owned),
                name: error["name"].as_str().map(str::to_owned),
            });
        }
        result
            .get("data")
            .cloned()
            .ok_or_else(|| inspect_bridge_failure("missing Cordis inspection result"))
    }
}

#[async_trait]
impl CordisInspectFacade for BridgeCordisInspect {
    fn register(
        &self,
        _: HostCordisInspectProviderRegistration,
    ) -> Result<Box<dyn RegistrationDisposer>, String> {
        Err("Cordis inspect providers are owned by the Host worker".into())
    }

    async fn list(&self) -> Result<Vec<CordisInspectProviderView>, InspectQueryFailure> {
        serde_json::from_value(self.invoke(json!({"kind": "list"})).await?)
            .map_err(inspect_bridge_failure)
    }

    async fn query(
        &self,
        platform: InspectPlatform,
        provider: &str,
        method: &str,
        input: Option<Value>,
        agent: AgentHandle,
        signal: AbortSignal,
    ) -> Result<Value, InspectQueryFailure> {
        if signal.is_aborted() {
            return Err(InspectQueryFailure::new(
                "Cordis inspection aborted",
                Some("TOOL_ABORTED".into()),
            ));
        }
        let agent = agent
            .downcast_ref::<Agent>()
            .ok_or_else(|| inspect_bridge_failure("Cordis inspection requires a native Agent"))?;
        let mut request = json!({
            "kind": "query",
            "platform": platform,
            "provider": provider,
            "method": method,
            "agent": { "id": agent.id().as_str(), "routingKey": self.scope.map(ScopeKey::id) },
        });
        if let Some(input) = input {
            request["input"] = input;
        }
        self.invoke(request).await
    }
}

struct CordisToolRegistry {
    registry: Arc<ToolRegistry>,
    scope: Option<ScopeKey>,
}

struct CordisToolRegistration(ToolRegistration);

impl RegistrationDisposer for CordisToolRegistration {
    fn dispose(self: Box<Self>) {
        drop(self.0);
    }
}

/// The parameter object a Cordis tool declares. JSON Schema also permits a
/// boolean schema, and a plugin that declares one must not panic the Host.
fn tool_parameter_object(parameters: &Value) -> serde_json::Map<String, Value> {
    parameters.as_object().cloned().unwrap_or_default()
}

impl CordisToolsFacade for CordisToolRegistry {
    fn register_cordis_inspect(
        &self,
        tool: CordisInspectTool,
    ) -> std::result::Result<Box<dyn RegistrationDisposer>, String> {
        let schema = tool.schema();
        let execute = tool.clone();
        let render = tool.clone();
        let definition = Arc::new(ToolDefinition {
            name: schema.name.to_owned(),
            description: schema.description.to_owned(),
            parameters: tool_parameter_object(&schema.parameters),
            defer_loading: None,
            timeout_ms: None,
            output: ToolOutputDefinition {
                schema: tool.output_schema(),
                render: Arc::new(move |args, value| {
                    serde_json::from_value(Value::Array(render.render_output(args, value))).map_err(
                        |error| {
                            HarnessError::named(
                                "HarnessError",
                                error.to_string(),
                                "CORDIS_INSPECT_OUTPUT",
                            )
                        },
                    )
                }),
                presentation_meta: None,
            },
            execute: Arc::new(move |args, exec: ToolRunContext| {
                let tool = execute.clone();
                Box::pin(async move {
                    let caller = exec.signal();
                    let signal = AbortSignal::new();
                    let context = ToolExecutionContext {
                        agent: exec.agent.map(|agent| agent as AgentHandle),
                        signal: signal.clone(),
                    };
                    dsh_prelude::tokio::select! {
                        biased;
                        _ = caller.wait() => {
                            signal.abort();
                            Err(caller.reason().unwrap_or_else(|| HarnessError::named(
                                "AbortError", "tool call aborted", dsh_core_tools::units::u022b::TOOL_ABORTED,
                            )))
                        }
                        result = tool.execute(&args, context) => result.map_err(|error| {
                            HarnessError::named(
                                "HarnessError", error.to_string(), error.harness_code().unwrap_or("CORDIS_INSPECT_FAILED"),
                            )
                        }),
                    }
                })
            }),
            project_content: None,
            finalize_content: None,
            is_concurrency_safe: Some(Arc::new(move |args| tool.is_concurrency_safe(args))),
            present_call: None,
            present_result: None,
        });
        let registration = match self.scope {
            Some(scope) => self.registry.register_scoped(scope, definition),
            None => self.registry.register(definition),
        }
        .map_err(|error| error.message)?;
        Ok(Box::new(CordisToolRegistration(registration)))
    }

    fn schemas(&self, agent: &AgentHandle) -> Value {
        let scope = agent
            .downcast_ref::<Agent>()
            .map(Agent::scope_key)
            .or(self.scope);
        serde_json::to_value(self.registry.schemas(scope)).expect("tool schemas serialize")
    }
}

struct SessionTelemetryFactory([String; 2]);

impl NativeFactory for SessionTelemetryFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: SessionTelemetryConfig = serde_json::from_value(config)?;
        Ok(Arc::new(OpenTelemetrySessionBackendPlugin::new(
            config,
            OpenTelemetryBackendDependencies::default(),
        )))
    }
}

struct LocalSpillPlugin {
    store: Arc<LocalSpillStore>,
}

#[async_trait]
impl Plugin for LocalSpillPlugin {
    fn name(&self) -> &'static str {
        "spill-local"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        spill::provide(ctx, self.store.clone() as Arc<dyn SpillStore>)?;
        if self.store.config.cleanup_period_days > 0 {
            let store = self.store.clone();
            let sweep = dsh_prelude::tokio::task::spawn_blocking(move || {
                store.run_cleanup(&|message| {
                    dsh_prelude::tracing::warn!("spill-local cleanup: {message}");
                });
            });
            ctx.effect(move || async move {
                if let Err(error) = sweep.await {
                    dsh_prelude::tracing::warn!(
                        "spill-local cleanup sweep failed to join: {error}"
                    );
                }
            })?;
        }
        Ok(())
    }
}

struct SpillFactory;

impl NativeFactory for SpillFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: SpillConfig = serde_json::from_value(config)?;
        Ok(Arc::new(LocalSpillPlugin {
            store: Arc::new(LocalSpillStore::new(config)?),
        }))
    }
}

struct SessionStorePlugin {
    store: SessionStore,
}

#[async_trait]
impl Plugin for SessionStorePlugin {
    fn name(&self) -> &'static str {
        "session"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        if let Some(plane) = ctx.get::<dsh_cordis::EventPlane>(dsh_cordis::EVENT_PLANE_SERVICE_KEY)
        {
            self.store.set_event_plane(plane);
        }
        ctx.provide("sessions", Arc::new(self.store.clone()))?;
        Ok(())
    }
}

struct SessionStoreFactory;

impl NativeFactory for SessionStoreFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(SessionStorePlugin {
            store: SessionStore::new(),
        }))
    }
}

struct AgentRegistryPlugin {
    registry: LiveAgentRegistry,
}

#[async_trait]
impl Plugin for AgentRegistryPlugin {
    fn name(&self) -> &'static str {
        "agent"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("agents", Arc::new(self.registry.clone()))?;
        Ok(())
    }
}

struct AgentRegistryFactory([String; 1]);

impl NativeFactory for AgentRegistryFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(AgentRegistryPlugin {
            registry: LiveAgentRegistry::new(),
        }))
    }
}

struct SessionProjectionPlugin {
    service: Arc<dsh_session_session_turn_outline::units::u032b::SessionProjectionRegistryService>,
    runtime: Arc<SessionProjectionRuntime>,
}

#[async_trait]
impl Plugin for SessionProjectionPlugin {
    fn name(&self) -> &'static str {
        "session-projection"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        if let Some(persistence) = ctx
            .get::<dsh_session_session_persistence::SessionPersistenceRuntime>(
                "sessionPersistenceRuntime",
            )
        {
            persistence.install_projection_runtime(self.runtime.clone());
        }
        ctx.provide("sessionProjections", self.service.clone())?;
        ctx.provide("sessionProjectionRuntime", self.runtime.clone())?;
        Ok(())
    }
}

struct SessionProjectionFactory;

impl NativeFactory for SessionProjectionFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        let runtime = SessionProjectionRuntime::new();
        runtime
            .register_ready_units()
            .map_err(dsh_prelude::anyhow::Error::msg)?;
        Ok(Arc::new(SessionProjectionPlugin {
            service: Arc::new(TurnOutlineRegistrationAdapter::new(runtime.clone()).into_service()),
            runtime,
        }))
    }
}

#[derive(Debug, dsh_prelude::serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SystemPromptConfig {
    #[serde(default = "default_true")]
    include_harness_identity: bool,
    #[serde(default = "default_true")]
    include_runtime_context: bool,
    #[serde(default)]
    persona_prefix: String,
    #[serde(default)]
    persona_suffix: String,
    #[serde(default)]
    tool_order: Option<Vec<String>>,
}

impl Default for SystemPromptConfig {
    fn default() -> Self {
        Self {
            include_harness_identity: true,
            include_runtime_context: true,
            persona_prefix: String::new(),
            persona_suffix: String::new(),
            tool_order: None,
        }
    }
}

/// Service of the persona a `system-prompt` row configures.
pub const PERSONA_TEXTS_SERVICE: &str = "systemPrompt.persona";

/// One persona text. Every prompt assembly reads it anew, so a saved setting
/// reaches the next one.
#[derive(Default)]
pub struct PersonaText(Arc<std::sync::RwLock<String>>);

impl PersonaText {
    pub fn set(&self, text: &str) {
        text.clone_into(&mut self.0.write().expect("persona text poisoned"));
    }
}

/// What a `system-prompt` row configures and every prompt reads anew.
#[derive(Default)]
pub struct PersonaTexts {
    pub prefix: PersonaText,
    pub suffix: PersonaText,
    identity_off: Arc<std::sync::atomic::AtomicBool>,
    runtime_context_off: Arc<std::sync::atomic::AtomicBool>,
    tool_order: ToolOrder,
}

impl PersonaTexts {
    /// Take up what a saved change of the row changed.
    pub fn apply(&self, before: &Value, after: &Value) {
        use std::sync::atomic::Ordering::Relaxed;
        let changed = |name: &str| before[name] != after[name];
        for (name, text) in [("personaPrefix", &self.prefix), ("personaSuffix", &self.suffix)] {
            if changed(name) {
                text.set(after[name].as_str().unwrap_or_default());
            }
        }
        for (name, off) in [
            ("includeHarnessIdentity", &self.identity_off),
            ("includeRuntimeContext", &self.runtime_context_off),
        ] {
            if changed(name) {
                off.store(after[name] == false, Relaxed);
            }
        }
        if changed("toolOrder") {
            let taken = serde_json::from_value::<Option<Vec<String>>>(after["toolOrder"].clone())
                .map_err(|error| error.to_string())
                .and_then(|names| self.tool_order.set(names));
            if let Err(error) = taken {
                eprintln!("[tools] toolOrder update ignored, the running order stays: {error}");
            }
        }
    }
}

struct SystemPromptPlugin {
    service: SystemPrompt,
    config: SystemPromptConfig,
}

#[async_trait]
impl Plugin for SystemPromptPlugin {
    fn name(&self) -> &'static str {
        "system-prompt"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let persona = PersonaTexts::default();
        let identity_off = persona.identity_off.clone();
        identity_off.store(!self.config.include_harness_identity, std::sync::atomic::Ordering::Relaxed);
        self.service.section(
            ctx,
            None,
            PromptSection {
                text: ContributionText::Dynamic(Arc::new(move |_| {
                    Ok(if identity_off.load(std::sync::atomic::Ordering::Relaxed) {
                        String::new()
                    } else {
                        "You are an AI agent powered by DeepSeek Harness.".to_owned()
                    })
                })),
                ..PromptSection::static_text("harness:identity", HARNESS_IDENTITY_ORDER, "")
            },
        )?;
        if let Err(error) = persona.tool_order.set(self.config.tool_order.clone()) {
            eprintln!("[tools] toolOrder ignored: {error}");
        }
        for (section, order, text, configured) in [
            (PERSONA_PREFIX_SECTION, DEPLOYMENT_PERSONA_PREFIX_ORDER, &persona.prefix, &self.config.persona_prefix),
            (PERSONA_SUFFIX_SECTION, DEPLOYMENT_PERSONA_SUFFIX_ORDER, &persona.suffix, &self.config.persona_suffix),
        ] {
            text.set(configured);
            let text = text.0.clone();
            self.service.section(
                ctx,
                None,
                PromptSection {
                    text: ContributionText::Dynamic(Arc::new(move |_| {
                        Ok(text.read().expect("persona text poisoned").clone())
                    })),
                    ..PromptSection::static_text(section, order, "")
                },
            )?;
        }
        persona.runtime_context_off
            .store(!self.config.include_runtime_context, std::sync::atomic::Ordering::Relaxed);
        self.service.suppress_runtime_context_while(ctx, None, persona.runtime_context_off.clone())?;
        ctx.provide(PERSONA_TEXTS_SERVICE, Arc::new(persona))?;
        // Last: the tools plugin reads the tool order once it sees the registry.
        ctx.provide("systemPrompt", Arc::new(self.service.clone()))?;
        Ok(())
    }
}

struct SystemPromptFactory([String; 1]);

struct ProgressUpdates;

#[async_trait]
impl Plugin for ProgressUpdates {
    fn name(&self) -> &'static str {
        "progress-updates"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let prompt = ctx.get::<SystemPrompt>("systemPrompt")
            .ok_or_else(|| dsh_prelude::anyhow::anyhow!("systemPrompt service is unavailable"))?;
        let agents = ctx.get::<LiveAgentRegistry>("agents")
            .ok_or_else(|| anyhow!("agents service is unavailable"))?;
        let scope = ctx.get::<ScopeKey>(PRESET_REGISTRATION_SCOPE_SERVICE).as_deref().copied();
        prompt.section(ctx, scope, PromptSection::static_text(
            "behavior:progress-updates", BEHAVIOR_PROGRESS_UPDATES_ORDER,
            concat!(
                "Send the user a 1–2 sentence update before starting and at natural checkpoints so they can follow along. ",
                "Say what you just found or finished, and what you're doing next.",
            ),
        ))?;
        prompt.section(ctx, scope, PromptSection {
            interpolate: Some(false),
            text: ContributionText::Dynamic(Arc::new(move |assembly| {
                if assembly.scope.and_then(|scope| agents.get_by_scope(scope)).is_some_and(|agent| agent.is_subagent()) {
                    return Ok(String::new());
                }
                Ok(PROGRESS_UPDATES_DETAIL_TEXT.to_owned())
            })),
            ..PromptSection::static_text(PROGRESS_UPDATES_DETAIL_SECTION, BEHAVIOR_PROGRESS_UPDATES_DETAIL_ORDER, "")
        })?;
        Ok(())
    }
}

struct ProgressUpdatesFactory([String; 2]);

impl NativeFactory for ProgressUpdatesFactory {
    fn required_services(&self) -> &[String] { &self.0 }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> { Ok(Arc::new(ProgressUpdates)) }
}

impl NativeFactory for SystemPromptFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config = if config.is_null() {
            SystemPromptConfig::default()
        } else {
            serde_json::from_value(config)?
        };
        Ok(Arc::new(SystemPromptPlugin {
            service: SystemPrompt::new(),
            config,
        }))
    }
}

struct ToolsPlugin;

#[async_trait]
impl Plugin for ToolsPlugin {
    fn name(&self) -> &'static str {
        "tools"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let prompt = ctx
            .get::<SystemPrompt>("systemPrompt")
            .ok_or_else(|| anyhow!("tools requires the systemPrompt service"))?;
        let mut registry = ToolRegistry::with_scope_graph(prompt.scope_graph());
        if let Some(settings) = ctx.get::<PersonaTexts>(PERSONA_TEXTS_SERVICE) {
            registry = registry.with_tool_order(settings.tool_order.clone());
        }
        ctx.provide("tools", Arc::new(registry.clone()))?;
        let mut more = registry
            .register(Arc::new(super::more_tools::definition(&registry)))
            .map_err(|error| anyhow!(error.message))?;
        ctx.effect(move || async move { more.dispose() })?;
        // Captured legacy-JS tool registrations commit into this exact native
        // registry, just as the oracle's `ctx.tools.register` commits inside
        // plugin apply. The mirror owns no per-invocation state after settlement.
        let mirror: Arc<dyn dsh_cordis::js_bridge::JsToolMirror> =
            dsh_core_tools::units::u022a::js_mirror::ToolRegistryMirror::new(registry);
        ctx.provide(
            dsh_cordis::js_bridge::JS_TOOL_MIRROR_SERVICE_KEY,
            Arc::new(dsh_cordis::js_bridge::JsToolMirrorService(mirror)),
        )?;
        Ok(())
    }
}

struct CommandsPlugin {
    runtime: Arc<CommandRuntime>,
}

#[async_trait]
impl Plugin for CommandsPlugin {
    fn name(&self) -> &'static str {
        "commands"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("commands", self.runtime.clone())?;
        let mirror: Arc<dyn dsh_cordis::js_bridge::JsCommandMirror> =
            CommandRuntimeMirror::new(self.runtime.clone());
        ctx.provide(
            dsh_cordis::js_bridge::JS_COMMAND_MIRROR_SERVICE_KEY,
            Arc::new(dsh_cordis::js_bridge::JsCommandMirrorService(mirror)),
        )?;
        Ok(())
    }
}

struct CommandsFactory;

impl NativeFactory for CommandsFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(CommandsPlugin {
            runtime: Arc::new(CommandRuntime::new()),
        }))
    }
}

/// Native execution plugin for the mounting scope, ported from
/// `packages/core/tool-executor-native`. A preset selects native execution for
/// its scope, whatever root the app has. The app's own row has nothing to
/// select, as the Rust `ToolRegistry` executes natively by default; it connects
/// the approval service.
struct NativeToolExecutorPlugin;

#[async_trait]
impl Plugin for NativeToolExecutorPlugin {
    fn name(&self) -> &'static str {
        "native-tool-executor"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = ctx
            .get::<ToolRegistry>("tools")
            .ok_or_else(|| anyhow!("native-tool-executor requires the tools service"))?;
        if let Some(scope) = ctx.get::<ScopeKey>(TOOL_REGISTRATION_SCOPE_SERVICE).as_deref().copied() {
            let selection = dsh_core_tool_executor_native::units::u024a::apply(&registry, Some(scope))
                .map_err(|error| anyhow!(error.message))?;
            return Ok(ctx.effect(move || async move { drop(selection) })?);
        }
        if let Some(approval) = ctx.get::<UserApprovalService>("approval") {
            registry.set_approval(Some(Arc::new(ToolPipelineApprovalService::new(approval))));
            let registry = registry.clone();
            ctx.effect(move || async move {
                registry.set_approval(None);
            })?;
        }
        Ok(())
    }
}

struct ToolExecutorNativeFactory([String; 2]);

/// Whether a row states no setting but these.
pub(super) fn has_only(config: &Value, settings: &[&str]) -> bool {
    match config {
        Value::Null => true,
        Value::Object(config) => config.keys().all(|key| settings.contains(&key.as_str())),
        _ => false,
    }
}

impl NativeFactory for ToolExecutorNativeFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    /// A list of allowed tools is the package's own to apply.
    fn covers(&self, config: &Value) -> bool {
        has_only(config, &[])
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(NativeToolExecutorPlugin))
    }
}

struct ToolsFactory([String; 1]);

struct TodoToolFactory([String; 1]);

impl NativeFactory for TodoToolFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(TodoToolPlugin(serde_json::from_value(config)?)))
    }
}

struct TodoToolPlugin(dsh_todo_tool_todo::units::u026c::Config);

#[async_trait]
impl Plugin for TodoToolPlugin {
    fn name(&self) -> &'static str {
        "@deepseek-ai/dsh-tool-todo"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let tools = ctx
            .get::<ToolRegistry>("tools")
            .ok_or_else(|| anyhow!("tool-todo requires the tools service"))?;
        let tool = dsh_todo_tool_todo::units::u026c::todo_tool_definition(self.0)
            .map_err(|error| anyhow!(error.message))?;
        let registration = tools
            .register_in_context(ctx, Arc::new(tool))
            .map_err(|error| anyhow!(error.message))?;
        ctx.effect(move || async move {
            drop(registration);
        })?;
        Ok(())
    }
}

impl NativeFactory for ToolsFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ToolsPlugin))
    }
}

#[derive(Debug, Clone, Default, dsh_prelude::serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct AgentLoopConfig {
    // rc.4 accepts arbitrary legacy startup entries but never starts them.
    agents: Value,
    max_parallel_tool_calls: Option<u64>,
}

struct AgentLoopPlugin {
    config: AgentLoopConfig,
}

#[async_trait]
impl Plugin for AgentLoopPlugin {
    fn name(&self) -> &'static str {
        "agent-loop"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let agents = ctx.get::<LiveAgentRegistry>("agents").ok_or_else(|| {
            dsh_prelude::anyhow::anyhow!("agent-loop requires injected service agents")
        })?;
        let sessions = ctx.get::<SessionStore>("sessions").ok_or_else(|| {
            dsh_prelude::anyhow::anyhow!("agent-loop requires injected service sessions")
        })?;
        if match &self.config.agents {
            Value::Null | Value::Bool(false) => false,
            Value::Array(rows) => !rows.is_empty(),
            Value::String(value) => !value.is_empty(),
            Value::Number(n) => n.as_f64() != Some(0.0),
            _ => true,
        } {
            dsh_prelude::tracing::warn!("agent-loop.agents is deprecated and ignored. Create and resume Agents through ctx.agents.");
        }
        let service = Arc::new(NativeAgentLoopService::new(
            ctx.weak_services(), agents, sessions,
            self.config.max_parallel_tool_calls.unwrap_or(DEFAULT_MAX_PARALLEL_TOOL_CALLS as u64),
        ));
        ctx.provide("agentLoop", service.clone())?;
        ctx.effect(move || async move { service.shutdown().await })?;
        Ok(())
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubagentRowConfig {
    #[serde(default = "default_subagent_max_depth")]
    max_depth: usize,
    #[serde(default = "default_subagent_max_active")]
    max_active_subagents: usize,
}

fn default_subagent_max_depth() -> usize {
    1
}

fn default_subagent_max_active() -> usize {
    8
}

struct SubagentFactory([String; 4]);

impl NativeFactory for SubagentFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: SubagentRowConfig = serde_json::from_value(config)?;
        Ok(Arc::new(SubagentPlugin { config }))
    }
}

struct SubagentPlugin {
    config: SubagentRowConfig,
}

#[async_trait]
impl Plugin for SubagentPlugin {
    fn name(&self) -> &'static str {
        "subagent"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let agents = ctx
            .get::<LiveAgentRegistry>("agents")
            .ok_or_else(|| anyhow!("subagent: missing required service agents"))?;
        let persistence = ctx
            .get::<dsh_session_session_persistence::SessionPersistenceRuntime>(
                "sessionPersistenceRuntime",
            )
            .ok_or_else(|| {
                anyhow!("subagent: missing required service sessionPersistenceRuntime")
            })?;
        let tools = ctx
            .get::<ToolRegistry>("tools")
            .ok_or_else(|| anyhow!("subagent: missing required service tools"))?;
        let system_prompt = ctx
            .get::<SystemPrompt>("systemPrompt")
            .ok_or_else(|| anyhow!("subagent: missing required service systemPrompt"))?;
        let composition = TurnCompositionServices::nvidia_nim_smoke(tools.clone())
            .with_system_prompt(system_prompt);
        let composition = match ctx.get::<dsh_cordis::js_bridge::JsCompatFacade>(
            dsh_cordis::js_bridge::JS_BRIDGE_SERVICE_KEY,
        ) {
            Some(facade) => composition.with_js_bridge(facade.bridge().clone()),
            None => composition,
        };
        let composition = match ctx.get::<dsh_preset_agent_preset_registry::units::u103b::Registry>(
            "agentPresets",
        ) {
            Some(presets) => composition.with_preset_registry(presets),
            None => composition,
        };
        let service = NativeSubagentService::new(
            (*agents).clone(),
            persistence.as_ref().clone(),
            composition,
            self.config.max_depth,
            self.config.max_active_subagents,
        );
        service.set_approval_pinned(ctx.has("approval"));
        service.bind_services(ctx.weak_services());
        // A provider registers synchronously while its plugin is being applied,
        // before the late agent-plane bridge has a roster to publish.
        if let Some(facade) = ctx.get::<dsh_cordis::js_bridge::JsCompatFacade>(
            dsh_cordis::js_bridge::JS_BRIDGE_SERVICE_KEY,
        ) {
            service.install_provider_bridge(facade.bridge().as_ref());
        }
        let tree_work: Arc<dyn dsh_bundle_headless::units::u103a::runner::HeadlessTreeWork> =
            service.clone();
        ctx.provide("subagents", Arc::new(HeadlessTreeWorkService(tree_work)))?;
        // Delegation tools register for the providers they find when they load.
        let mirrored = Arc::downgrade(&service);
        ctx.provide(
            "subagentSnapshot",
            Arc::new(dsh_cordis::js_bridge::JsServiceSource(Box::new(move || {
                mirrored
                    .upgrade()
                    .map_or(Value::Null, |service| service.mirror_snapshot())
            }))),
        )?;
        ctx.provide("subagents.runtime", service)?;
        Ok(())
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubagentProviderRowConfig {
    #[serde(default)]
    provider_name: Option<String>,
}

struct SpawnSubagentProviderFactory([String; 1]);

impl NativeFactory for SpawnSubagentProviderFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: SubagentProviderRowConfig = serde_json::from_value(config)?;
        Ok(Arc::new(SubagentProviderPlugin {
            provider_name: config.provider_name.unwrap_or_else(|| "spawn".into()),
            fork: false,
        }))
    }
}

struct ForkSubagentProviderFactory([String; 1]);

impl NativeFactory for ForkSubagentProviderFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: SubagentProviderRowConfig = serde_json::from_value(config)?;
        Ok(Arc::new(SubagentProviderPlugin {
            provider_name: config.provider_name.unwrap_or_else(|| "fork".into()),
            fork: true,
        }))
    }
}

struct SubagentProviderPlugin {
    provider_name: String,
    fork: bool,
}

#[async_trait]
impl Plugin for SubagentProviderPlugin {
    fn name(&self) -> &'static str {
        if self.fork {
            "subagent-fork-in-process"
        } else {
            "subagent-spawn-in-process"
        }
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let service = ctx
            .get::<NativeSubagentService>("subagents.runtime")
            .ok_or_else(|| anyhow!("{}: missing required service subagents", self.name()))?;
        let descriptor = if self.fork {
            SubagentProviderDescriptor::fork(self.provider_name.clone())
        } else {
            SubagentProviderDescriptor::spawn(self.provider_name.clone())
        };
        service
            .register_provider(descriptor)
            .map_err(|error| anyhow!(error))?;
        let unregister = service.clone();
        let name = self.provider_name.clone();
        ctx.effect(move || async move {
            unregister.unregister_provider(&name);
        })?;
        Ok(())
    }
}

struct AgentLoopFactory([String; 6]);

impl NativeFactory for AgentLoopFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: AgentLoopConfig = serde_json::from_value(config)?;
        if config.max_parallel_tool_calls == Some(0) {
            return Err(dsh_prelude::anyhow::anyhow!(
                "maxParallelToolCalls must be a positive integer"
            ));
        }
        Ok(Arc::new(AgentLoopPlugin { config }))
    }
}

/// Install factories whose complete runtime implementation is present in the
/// Rust workspace. Launcher-registered test doubles still win because every
/// binding is a default.
pub fn register_core_factories(registry: &mut Registry) {
    registry.register_default("@deepseek-ai/dsh-session", Arc::new(SessionStoreFactory));
    registry.register_default(
        "@deepseek-ai/dsh-session-projection",
        Arc::new(SessionProjectionFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-agent",
        Arc::new(AgentRegistryFactory(["sessionProjections".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-system-prompt",
        Arc::new(SystemPromptFactory(["sessionProjections".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-progress-updates",
        Arc::new(ProgressUpdatesFactory(["systemPrompt".into(), "agents".into()])),
    );
    registry.register_default("@deepseek-ai/dsh-commands", Arc::new(CommandsFactory));
    registry.register_default(
        "@deepseek-ai/dsh-tools",
        Arc::new(ToolsFactory(["systemPrompt".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-tool-todo",
        Arc::new(TodoToolFactory(["tools".into()])),
    );
    // Plugins still compose rows of the name the package had before rc.4.
    for name in ["@deepseek-ai/dsh-tool-registry-native", "@deepseek-ai/dsh-tool-executor-native"] {
        registry.register_default(
            name,
            Arc::new(ToolExecutorNativeFactory([
                "tools".into(),
                "approval".into(),
            ])),
        );
    }
    registry.register_default(
        "@deepseek-ai/dsh-agent-loop",
        Arc::new(AgentLoopFactory([
            "agents".into(),
            "sessions".into(),
            "llm".into(),
            "tools".into(),
            "systemPrompt".into(),
            "sessionProjections".into(),
        ])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-credentials-local",
        Arc::new(CredentialsLocalFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-authorization",
        Arc::new(AuthorizationFactory(["credentials".into()])),
    );
    registry.register_default("@deepseek-ai/dsh-llm", Arc::new(LlmFactory));
    registry.register_default(
        "@deepseek-ai/dsh-agent-default-model",
        Arc::new(AgentDefaultModelFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-llm-pi-ai",
        Arc::new(PiAiFactory(["llm".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-deepseek-auth",
        Arc::new(DeepSeekAuthFactory),
    );
    // One hub per registry: the session-log contributor and every DeepSeek
    // route plugin meet through it regardless of activation order.
    let request_extensions = dsh_llm_llm_deepseek::units::u087b::types::RequestExtensionsHub::with_plugins(
        Arc::new(super::llm_request_extensions::prepare),
    );
    super::session_log_factory::register_session_log_factory(registry, request_extensions.clone());
    registry.register_default(
        "@deepseek-ai/dsh-llm-deepseek-api-key",
        Arc::new(DeepSeekApiKeyFactory(
            ["llm".into(), "deepseekAuth".into()],
            request_extensions.clone(),
        )),
    );
    registry.register_default(
        "@deepseek-ai/dsh-llm-deepseek-account",
        Arc::new(DeepSeekAccountFactory(
            ["llm".into(), "deepseekAuth".into()],
            request_extensions,
        )),
    );
    registry.register_default("@deepseek-ai/dsh-user-approval", Arc::new(ApprovalFactory));
    registry.register_default(
        "@deepseek-ai/dsh-session-checkpoint-policy",
        Arc::new(CheckpointPolicyFactory([
            "llm".into(),
            "sessions".into(),
            "tools".into(),
            "sessionPersistence".into(),
        ])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-session-turn-outline",
        Arc::new(TurnOutlineFactory(["sessionProjections".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-subagent",
        Arc::new(SubagentFactory([
            "agents".into(),
            "sessionPersistenceRuntime".into(),
            "tools".into(),
            "systemPrompt".into(),
        ])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-subagent-spawn-in-process",
        Arc::new(SpawnSubagentProviderFactory(["subagents".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-subagent-fork-in-process",
        Arc::new(ForkSubagentProviderFactory(["subagents".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-tool-cordis",
        Arc::new(ToolCordisFactory(["tools".into(), "cordisInspect".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-session-telemetry-otel",
        Arc::new(SessionTelemetryFactory(["sessions".into(), "otel".into()])),
    );
    registry.register_default("@deepseek-ai/dsh-spill-local", Arc::new(SpillFactory));
    registry.register_default(
        "@deepseek-ai/dsh-host-webserver",
        Arc::new(WebServerFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-web-app",
        Arc::new(WebRuntimeFactory(["webServer".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-client-remote-connection",
        Arc::new(super::remote_connection::RemoteConnectionFactory::new()),
    );
    registry.register_default(
        "@deepseek-ai/dsh-client-modules",
        Arc::new(ClientModulesFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-client-connection",
        Arc::new(ConnectionFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-host-authentication-token",
        Arc::new(authentication_token::AuthenticationTokenFactory::new()),
    );
    super::sandbox_factories::register_sandbox_factories(registry);
    super::ptc_factories::register_ptc_factories(registry);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_boolean_tool_parameter_schema_registers_as_an_empty_object() {
        assert!(tool_parameter_object(&serde_json::json!(true)).is_empty());
        assert_eq!(
            tool_parameter_object(&serde_json::json!({"path": {"type": "string"}})).len(),
            1
        );
    }

    use super::*;
    use dsh_cordis::js_bridge::{DisabledJsBridge, EvalScope};
    use dsh_prelude::serde_json::json;
    use dsh_session_session_turn_outline::units::u032b::SessionProjectionRegistryService;
    use dsh_vendor_loader::units::u101b::{LoaderService, activate};

    struct StartupProvider;

    #[async_trait]
    impl Plugin for StartupProvider {
        fn name(&self) -> &'static str {
            "test-web-startup"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("webStartup", Arc::new(()))?;
            Ok(())
        }
    }

    #[tokio::test]
    async fn client_module_routes_serve_the_boot_graph_until_disposed() {
        use dsh_client_modules::units::u137b::{ClientModuleRegistry, release_for_version};
        use dsh_host_webserver::units::u007c::{WebCompression, WebPeer, WebResourceRequest};
        let server = WebServer::new(WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            tls: None,
            compression: WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        })
        .unwrap();
        let registry = ClientModuleRegistry::new_arc(release_for_version("0.0.0-test")).unwrap();
        let guards = register_client_module_routes(&server, &registry).unwrap();
        assert_eq!(guards.len(), 2);
        let peer = WebPeer {
            id: "p".into(),
            signal: tokio_util::sync::CancellationToken::new(),
            principal_kind: None,
        };
        let read = |method: &str, url: &str| WebResourceRequest {
            method: method.into(),
            url: url.into(),
            headers: vec![],
            body: vec![],
            signal: None,
            remote_addr: None,
            local_addr: None,
        };
        let url = format!("http://x{CLIENT_BOOT_ROUTE}");
        let get = server.read_resource(read("GET", &url), peer.clone()).await.unwrap();
        assert_eq!(get.status, 200);
        let graph: dsh_prelude::serde_json::Value = dsh_prelude::serde_json::from_slice(&get.body).unwrap();
        assert!(graph["entries"].is_array());
        assert!(graph["batches"].is_array());
        let head = server.read_resource(read("HEAD", &url), peer.clone()).await.unwrap();
        assert_eq!(head.status, 200);
        assert!(head.body.is_empty());
        let post = server.read_resource(read("POST", &url), peer.clone()).await.unwrap();
        assert_eq!(post.status, 405);
        for guard in guards {
            guard.dispose();
        }
        let gone = server.read_resource(read("GET", &url), peer).await;
        assert!(gone.is_err() || gone.is_ok_and(|response| response.status == 404));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn index_page_runs_the_deferred_entry_scan_before_reading_the_graph() {
        use dsh_client_modules::units::u137b::{ClientModuleRegistry, release_for_version};
        use dsh_host_webserver::units::u007c::{WebCompression, WebPeer};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let server = WebServer::new(WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            tls: None,
            compression: WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        })
        .unwrap();
        let registry = ClientModuleRegistry::new_arc(release_for_version("0.0.0-test")).unwrap();
        struct ServerProvider(Arc<WebServer>);
        #[async_trait]
        impl Plugin for ServerProvider {
            fn name(&self) -> &'static str {
                "test-web-server"
            }
            async fn apply(&self, ctx: &Context) -> Result<()> {
                ctx.provide("webServer", self.0.clone())?;
                Ok(())
            }
        }
        let mut runtime = dsh_cordis::Runtime::new();
        runtime.mount(&ServerProvider(server.clone())).await.unwrap();
        runtime
            .mount(&ClientModulesPlugin { registry: registry.clone() })
            .await
            .unwrap();
        let peer = WebPeer {
            id: "p".into(),
            signal: tokio_util::sync::CancellationToken::new(),
            principal_kind: None,
        };
        // An index rendered before the provider is set must not mark the scan done.
        server.render_index("<html><head></head><body></body></html>", &peer).await.unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        registry.defer_entries({
            let calls = calls.clone();
            move || {
                calls.fetch_add(1, Ordering::SeqCst);
                Vec::new()
            }
        });
        assert!(registry.has_deferred_entries());
        server.render_index("<html><head></head><body></body></html>", &peer).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(!registry.has_deferred_entries());
        server.render_index("<html><head></head><body></body></html>", &peer).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_refused_credentials_file_stops_the_start_with_its_reason() {
        let mut registry = Registry::default();
        register_core_factories(&mut registry);
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(".credentials.yaml");
        std::fs::write(&path, "version: made-up-marker-7Q\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let required = crate::units::u093a::required_startup_entry_ids()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let failure = activate(
            vec![serde_json::json!({"id":"credentials","name":"@deepseek-ai/dsh-credentials-local","config":{"path":path.to_string_lossy()}})],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &required,
        )
        .await
        .err()
        .expect("the start fails")
        .to_string();
        assert!(failure.contains("does not recognize"), "no reason in the failure");
        assert!(!failure.contains("made-up-marker-7Q"), "the failure quotes the file");
    }

    #[tokio::test]
    async fn web_connection_rows_boot_natively() {
        let root = tempfile::tempdir().unwrap();
        let credential_home = root.path().to_string_lossy().to_string();
        let entries = vec![
            json!({
                "id": "webserver",
                "name": "@deepseek-ai/dsh-host-webserver",
                "inject": ["webStartup"],
                "config": {
                    "host": "127.0.0.1",
                    "port": 0,
                    "tls": null,
                    "compression": "gzip",
                    "compressionLevel": 1,
                    "compressionThresholdBytes": 1024
                }
            }),
            json!({
                "id": "web-runtime",
                "name": "@deepseek-ai/dsh-web-app",
                "inject": ["webStartup"],
                "config": {
                    "publicUrl": null,
                    "surfaceContext": true,
                    "openBrowser": false,
                    "printUrl": false
                }
            }),
            json!({
                "id": "remote-connection",
                "name": "@deepseek-ai/dsh-client-remote-connection",
                "config": { "pollIntervalMs": 750 }
            }),
            json!({
                "id": "modules",
                "name": "@deepseek-ai/dsh-client-modules"
            }),
            json!({
                "id": "connection",
                "name": "@deepseek-ai/dsh-client-connection",
                "inject": ["webStartup"],
                "config": { "trustedHosts": [] }
            }),
            json!({
                "id": "credentials-local",
                "name": "@deepseek-ai/dsh-credentials-local",
                "config": { "dshHome": credential_home, "watch": false }
            }),
            json!({
                "id": "authentication-token",
                "name": "@deepseek-ai/dsh-host-authentication-token",
                "config": {}
            }),
        ];
        let tree = dsh_vendor_include::units::u102a::compose(entries, Vec::new(), |_, _| {})
            .expect("test entries compose");
        let composition = super::super::Composition {
            name: "desktop".into(),
            directory: root.path().to_owned(),
            tree,
            layers: Vec::new(),
            warnings: Vec::new(),
            skipped_bundles: Vec::new(),
        };
        let environment = super::super::environment(root.path(), root.path(), Vec::new(), |_| {})
            .expect("empty environment");
        let booted = super::super::boot_with(
            composition,
            &Registry::default(),
            Arc::new(DisabledJsBridge::new()),
            &environment,
            root.path(),
            root.path(),
            &[
                "webserver".into(),
                "web-runtime".into(),
                "remote-connection".into(),
                "modules".into(),
                "connection".into(),
                "credentials-local".into(),
                "authentication-token".into(),
            ],
            &[&StartupProvider],
        )
        .await
        .expect("web rows boot without a JavaScript bridge");
        for service in ["webServer", "webApp", "clientModules", "connection"] {
            assert!(
                booted.runtime.has(service),
                "missing composed service {service}"
            );
        }
        assert!(booted.active.iter().any(|row| row == "webserver"));
        assert!(booted.active.iter().any(|row| row == "web-runtime"));
        assert!(booted.active.iter().any(|row| row == "modules"));
        assert!(booted.active.iter().any(|row| row == "connection"));
        assert!(
            booted
                .active
                .iter()
                .any(|row| row == "authentication-token")
        );
        assert!(booted.runtime.has("connection.authentication"));
        let web_app = booted
            .runtime
            .get::<WebAppService>("webApp")
            .expect("webApp service mounted");
        let startup_config = web_app.startup_config();
        assert!(!startup_config.open_browser);
        assert!(!startup_config.print_url);
        assert!(startup_config.surface_context);
        assert_eq!(startup_config.public_url, None);
        let webserver = booted
            .runtime
            .get::<WebServer>("webServer")
            .expect("webServer service mounted");
        webserver.set_listened_port(3081);
        let remote = booted
            .runtime
            .get::<super::super::RemoteConnectionService>("remoteConnection")
            .expect("remoteConnection service mounted");
        let status = remote
            .status(None)
            .expect("deployment is available after bind");
        assert_eq!(status["url"], "http://127.0.0.1:3081/");
        assert_eq!(status["availability"], "unreachable-host");
        assert_eq!(status["ticket"], "none");
        assert_eq!(status["pollIntervalMs"], 750);
        assert_eq!(
            remote.pairing_requests(),
            json!({"requests": [], "pollIntervalMs": 2000})
        );
        let guard = webserver
            .register(dsh_host_webserver::units::u007c::WebResourceRoute {
                kind: dsh_host_webserver::units::u007c::WebRouteKind::Exact,
                path: "/protected".into(),
                resource: dsh_host_webserver::units::u007c::resource(|_, _| async {
                    dsh_host_webserver::units::u007c::WebResponse::new(200, b"ok".to_vec())
                }),
                auth: dsh_host_webserver::units::u007c::WebAuthenticationRule::Fixed(
                    dsh_host_webserver::units::u007c::WebAuthPolicy::Required,
                ),
            })
            .expect("test route registers");
        let response = webserver
            .serve_http(dsh_host_webserver::units::u007c::WebResourceRequest {
                method: "GET".into(),
                url: "http://x/protected".into(),
                headers: vec![("host".into(), "127.0.0.1:3080".into())],
                body: Vec::new(),
                signal: None,
                remote_addr: None,
                local_addr: None,
            })
            .await;
        assert_eq!(response.status, 401);
        let connect = webserver
            .serve_http(dsh_host_webserver::units::u007c::WebResourceRequest {
                method: "GET".into(),
                url: "http://x/connect?token=wrong".into(),
                headers: vec![("host".into(), "127.0.0.1:3080".into())],
                body: Vec::new(),
                signal: None,
                remote_addr: None,
                local_addr: None,
            })
            .await;
        assert_eq!(connect.status, 401);
        guard.dispose();
        booted.runtime.shutdown().await;
    }
}

#[cfg(test)]
mod core_chain_tests {
    use super::*;
    use dsh_cordis::js_bridge::{DisabledJsBridge, EvalScope};
    use dsh_session_session_turn_outline::units::u032b::SessionProjectionRegistryService;
    use dsh_vendor_loader::units::u101b::{LoaderService, activate};

    #[dsh_prelude::tokio::test]
    async fn core_service_chain_activates_with_oracle_inject_order() {
        let mut registry = Registry::default();
        register_core_factories(&mut registry);
        let boot = activate(
            vec![
                serde_json::json!({"id":"agent-loop","name":"@deepseek-ai/dsh-agent-loop","config":{"agents":[]}}),
                serde_json::json!({"id":"tools","name":"@deepseek-ai/dsh-tools"}),
                serde_json::json!({"id":"system-prompt","name":"@deepseek-ai/dsh-system-prompt","config":{"personaPrefix":""}}),
                serde_json::json!({"id":"agent","name":"@deepseek-ai/dsh-agent"}),
                serde_json::json!({"id":"session-projection","name":"@deepseek-ai/dsh-session-projection"}),
                serde_json::json!({"id":"session","name":"@deepseek-ai/dsh-session"}),
                serde_json::json!({"id":"llm","name":"@deepseek-ai/dsh-llm"}),
            ],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["agent-loop".into()],
        )
        .await
        .expect("core service chain boots");

        assert!(boot.active.contains(&"agent-loop".to_owned()));
        assert!(boot.runtime.get::<SessionStore>("sessions").is_some());
        assert!(boot.runtime.get::<LiveAgentRegistry>("agents").is_some());
        assert!(boot.runtime.get::<ToolRegistry>("tools").is_some());
        assert!(boot.runtime.get::<SystemPrompt>("systemPrompt").is_some());
        assert!(
            boot.runtime
                .get::<SessionProjectionRegistryService>("sessionProjections")
                .is_some()
        );
        assert!(boot.runtime.get::<LoaderService>("loader").is_some());
        let loader = boot.runtime.get::<LoaderService>("loader").unwrap();
        let entries = loader.entries();
        let agent_loop = entries
            .iter()
            .find(|entry| entry.id == "agent-loop")
            .expect("loader exposes agent-loop");
        assert!(agent_loop.fiber_live);
        assert!(!agent_loop.disabled);
        assert!(!agent_loop.is_tree);
        boot.runtime.shutdown().await;
    }
    #[tokio::test]
    async fn saved_prompt_settings_reach_the_next_request() {
        let mut registry = Registry::default();
        register_core_factories(&mut registry);
        let config = json!({"includeHarnessIdentity": false, "toolOrder": ["read", "<unlisted-tools>", "bash"]});
        let boot = activate(
            vec![
                json!({"id":"tools","name":"@deepseek-ai/dsh-tools"}),
                json!({"id":"system-prompt","name":"@deepseek-ai/dsh-system-prompt","config":config}),
                json!({"id":"session-projection","name":"@deepseek-ai/dsh-session-projection"}),
            ],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["tools".into()],
        )
        .await
        .expect("prompt rows boot");
        let prompt = boot.runtime.get::<SystemPrompt>("systemPrompt").unwrap();
        let tools = boot.runtime.get::<ToolRegistry>("tools").unwrap();
        let settings = boot.runtime.get::<PersonaTexts>(PERSONA_TEXTS_SERVICE).unwrap();
        let identity = || {
            let assembly = prompt.assemble(None).unwrap();
            let section = assembly.sections.iter().find(|section| section.name == "harness:identity");
            (section.map(|section| section.text.clone()).unwrap_or_default(), assembly.runtime_context_suppressed)
        };
        let order = || {
            let mut names = ["bash", "edit", "read"];
            tools.tool_order().sort(&mut names, &["bash", "edit", "read"], |name| name);
            names
        };
        assert_eq!(identity(), (String::new(), false));
        assert_eq!(order(), ["read", "edit", "bash"]);

        let on = json!({"includeHarnessIdentity": true, "includeRuntimeContext": false});
        settings.apply(&config, &on);
        assert_eq!(identity(), ("You are an AI agent powered by DeepSeek Harness.".to_owned(), true));
        assert_eq!(order(), ["bash", "edit", "read"]);
        boot.runtime.shutdown().await;
    }

    /// Plan mode and goals fail every model step of a Session whose state the
    /// projections do not hold, so each profile joins the two services itself.
    #[dsh_prelude::tokio::test]
    async fn a_profiles_stored_sessions_reach_its_projections_in_either_mount_order() {
        let root = tempfile::tempdir().unwrap();
        let storage = serde_json::json!({"id":"session-persistence","name":"@deepseek-ai/dsh-session-persistence-jsonl","config":{"root":root.path().to_string_lossy()}});
        let projection = serde_json::json!({"id":"session-projection","name":"@deepseek-ai/dsh-session-projection"});
        for (name, joined) in [
            ("storage-first", [storage.clone(), projection.clone()]),
            ("projections-first", [projection, storage]),
        ] {
            let mut registry = Registry::default();
            register_core_factories(&mut registry);
            super::super::persistence::register_persistence_backends(&mut registry);
            let mut rows = vec![
                serde_json::json!({"id":"session","name":"@deepseek-ai/dsh-session"}),
                serde_json::json!({"id":"agent","name":"@deepseek-ai/dsh-agent"}),
            ];
            rows.extend(joined);
            let boot = activate(
                rows,
                &registry,
                Arc::new(DisabledJsBridge::default()),
                EvalScope::default(),
                &["session-persistence".into(), "session-projection".into()],
            )
            .await
            .expect("storage and projections boot");
            let storage = boot
                .runtime
                .get::<dsh_session_session_persistence::SessionPersistenceRuntime>(
                    "sessionPersistenceRuntime",
                )
                .expect("runtime service");
            let projections = boot
                .runtime
                .get::<SessionProjectionRuntime>("sessionProjectionRuntime")
                .expect("projection service");
            let session = storage
                .create_session(SessionHeader::new(name.into(), 100))
                .await
                .expect("create durable");
            assert!(projections.facade_of(&session.id()).is_some(), "{name}");
            boot.runtime.shutdown().await;
        }
    }

    #[dsh_prelude::tokio::test]
    async fn persistence_runtime_shares_profile_session_and_agent_stores() {
        let mut registry = Registry::default();
        register_core_factories(&mut registry);
        super::super::persistence::register_persistence_backends(&mut registry);
        let root = tempfile::tempdir().unwrap();
        let boot = activate(
            vec![
                serde_json::json!({"id":"session-persistence","name":"@deepseek-ai/dsh-session-persistence-jsonl","config":{"root":root.path().to_string_lossy()}}),
                serde_json::json!({"id":"agent-loop","name":"@deepseek-ai/dsh-agent-loop","config":{"agents":[]}}),
                serde_json::json!({"id":"tools","name":"@deepseek-ai/dsh-tools"}),
                serde_json::json!({"id":"system-prompt","name":"@deepseek-ai/dsh-system-prompt","config":{"personaPrefix":""}}),
                serde_json::json!({"id":"agent","name":"@deepseek-ai/dsh-agent"}),
                serde_json::json!({"id":"session-projection","name":"@deepseek-ai/dsh-session-projection"}),
                serde_json::json!({"id":"session","name":"@deepseek-ai/dsh-session"}),
                serde_json::json!({"id":"llm","name":"@deepseek-ai/dsh-llm"}),
            ],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["agent-loop".into()],
        )
        .await
        .expect("persistence and agent loop boot");
        let runtime = boot
            .runtime
            .get::<dsh_session_session_persistence::SessionPersistenceRuntime>(
                "sessionPersistenceRuntime",
            )
            .expect("runtime service");
        let sessions = boot
            .runtime
            .get::<SessionStore>("sessions")
            .expect("canonical sessions");
        let header = SessionHeader::new("profile-shared".into(), 100);
        let session = runtime
            .create_session(header)
            .await
            .expect("create durable");
        let canonical = sessions
            .get(&session.id())
            .expect("runtime-created Session entered canonical store");
        assert_eq!(canonical.id(), session.id());
        runtime
            .flush_session(&session)
            .await
            .expect("flush durable");
        assert!(root.path().read_dir().unwrap().count() > 0);
        boot.runtime.shutdown().await;
    }
    #[dsh_prelude::tokio::test]
    async fn llm_provider_factories_activate_and_expose_production_catalogs() {
        // The NIM route's declared models list only once its credential
        // reference resolves; no other test in this binary reads these variables.
        unsafe { std::env::set_var("NVIDIA_NIM_API_KEY", "nvapi-test-fixture-key") };
        // The official route lists models only once its credential resolves.
        unsafe { std::env::set_var("DEEPSEEK_API_KEY", "sk-test-fixture-key") };
        let mut registry = Registry::default();
        register_core_factories(&mut registry);
        let root = tempfile::tempdir().unwrap();
        let credentials_path = root.path().join(".credentials.yaml");
        let boot = activate(
            vec![
                serde_json::json!({"id":"authorization","name":"@deepseek-ai/dsh-authorization"}),
                serde_json::json!({"id":"credentials","name":"@deepseek-ai/dsh-credentials-local","config":{"path":credentials_path.to_string_lossy()}}),
                serde_json::json!({"id":"llm","name":"@deepseek-ai/dsh-llm"}),
                serde_json::json!({"id":"deepseek-auth","name":"@deepseek-ai/dsh-deepseek-auth"}),
                serde_json::json!({"id":"llm-deepseek","name":"@deepseek-ai/dsh-llm-deepseek-api-key"}),
                serde_json::json!({"id":"llm-deepseek-account","name":"@deepseek-ai/dsh-llm-deepseek-account"}),
                serde_json::json!({"id":"llm-pi-ai","name":"@deepseek-ai/dsh-llm-pi-ai","config":{"providers":{"nvidia":{"displayName":"NVIDIA NIM","apiKeyEnv":"NVIDIA_NIM_API_KEY","api":"openai-completions","baseURL":"https://integrate.api.nvidia.com/v1","models":[{"id":"nvidia/nemotron-3.5-bolt-e4b","name":"Nemotron 3.5 Bolt E4B","input":["text"]}]}}}}),
            ],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[
                "llm".into(),
                "deepseek-auth".into(),
                "llm-deepseek".into(),
                "llm-deepseek-account".into(),
                "llm-pi-ai".into(),
            ],
        )
        .await
        .expect("llm provider chain boots");

        for row in [
            "authorization",
            "credentials",
            "llm",
            "deepseek-auth",
            "llm-deepseek",
            "llm-deepseek-account",
            "llm-pi-ai",
        ] {
            assert!(boot.active.contains(&row.to_owned()), "{row} inactive");
        }
        let authorization = boot
            .runtime
            .get::<dsh_credentials_authorization::units::u005b::AuthorizationService>(
                "authorization",
            )
            .expect("authorization service mounted");
        let flows = authorization.list();
        let codex = flows
            .iter()
            .find(|flow| flow.key.as_str() == "llm-pi-ai/openai-codex")
            .expect("openai-codex sign-in flow registered");
        assert_eq!(codex.methods.len(), 1);
        assert_eq!(codex.methods[0].id, "oauth");
        let anthropic = flows
            .iter()
            .find(|flow| flow.key.as_str() == "llm-pi-ai/anthropic")
            .expect("anthropic sign-in flow registered");
        assert_eq!(
            anthropic
                .methods
                .iter()
                .map(|method| method.id.as_str())
                .collect::<Vec<_>>(),
            ["api-key"],
            "Claude Code signs in by itself"
        );
        let openai = flows
            .iter()
            .find(|flow| flow.key.as_str() == "llm-pi-ai/openai")
            .expect("openai sign-in flow registered");
        assert!(
            openai.methods.iter().all(|method| method.id != "oauth"),
            "openai ChatGPT OAuth must remain unserved"
        );
        let llm = boot
            .runtime
            .get::<LlmRuntime>("llm")
            .expect("llm service mounted");
        let providers: Vec<String> = llm
            .list_providers()
            .into_iter()
            .map(|provider| provider.id)
            .collect();
        assert!(providers.contains(&"deepseek-official".to_owned()));
        assert!(providers.contains(&"deepseek-account".to_owned()));
        assert!(providers.contains(&"nvidia".to_owned()));

        let nvidia_models = llm
            .list_models("nvidia")
            .await
            .expect("configured NIM route lists declared models");
        assert!(
            nvidia_models
                .iter()
                .any(|model| model.id == "nvidia/nemotron-3.5-bolt-e4b")
        );
        let deepseek_models = llm
            .list_models("deepseek-official")
            .await
            .expect("deepseek official route lists its production catalog");
        assert!(
            deepseek_models
                .iter()
                .any(|model| model.id == "deepseek-flash"),
            "deepseek official catalog lacks deepseek-flash: {deepseek_models:?}"
        );
        let configurable = llm.list_configurable_providers();
        assert!(
            configurable
                .iter()
                .any(|provider| provider.provider == "nvidia")
        );
        boot.runtime.shutdown().await;
    }

    async fn pi_ai_boot(order_authorization_first: bool, with_authorization: bool) -> dsh_vendor_loader::units::u101b::Booted {
        let mut registry = Registry::default();
        register_core_factories(&mut registry);
        let root = tempfile::tempdir().unwrap();
        let credentials_path = root.path().join(".credentials.yaml");
        let mut rows = vec![
            serde_json::json!({"id":"credentials","name":"@deepseek-ai/dsh-credentials-local","config":{"path":credentials_path.to_string_lossy()}}),
            serde_json::json!({"id":"llm","name":"@deepseek-ai/dsh-llm"}),
            serde_json::json!({"id":"llm-pi-ai","name":"@deepseek-ai/dsh-llm-pi-ai"}),
        ];
        if with_authorization {
            let row = serde_json::json!({"id":"authorization","name":"@deepseek-ai/dsh-authorization"});
            if order_authorization_first {
                rows.insert(1, row);
            } else {
                rows.push(row);
            }
        }
        let boot = activate(
            rows,
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["llm".into(), "llm-pi-ai".into()],
        )
        .await
        .expect("pi-ai chain boots");
        std::mem::forget(root);
        boot
    }

    #[dsh_prelude::tokio::test]
    async fn llm_pi_ai_activates_without_authorization() {
        let boot = pi_ai_boot(true, false).await;
        assert!(boot.active.contains(&"llm-pi-ai".to_owned()));
        assert!(
            boot.runtime
                .get::<dsh_credentials_authorization::units::u005b::AuthorizationService>(
                    "authorization"
                )
                .is_none()
        );
        boot.runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn llm_pi_ai_binds_sign_in_flows_when_authorization_mounts_later() {
        let boot = pi_ai_boot(false, true).await;
        let authorization = boot
            .runtime
            .get::<dsh_credentials_authorization::units::u005b::AuthorizationService>(
                "authorization",
            )
            .expect("authorization mounted");
        assert!(
            authorization
                .list()
                .iter()
                .any(|flow| flow.key.as_str() == "llm-pi-ai/anthropic"),
            "late authorization did not receive pi-ai flows"
        );
        boot.runtime.shutdown().await;
    }
}
