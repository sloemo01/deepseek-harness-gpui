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
    CredentialRef, CredentialRefResolver, DeepSeekAuth, LaunchEnvironment,
};
use dsh_api_session_controller::units::u002::composer::TurnCompositionServices;
use dsh_bundle_headless::units::u103a::runner::HeadlessTreeWorkService;
use dsh_client_modules::units::u137b::{
    BundleRequest, ClientModuleRegistry, boot_injections, release_for_version,
};
use dsh_cordis::{Context, Plugin};
use dsh_core_agent::LiveAgentRegistry;
use dsh_core_agent_default_model::units::u041a::AgentDefaultModelConfig;
use dsh_core_agent_loop::units::u029a::{
    ConfiguredAgentIdentity, DEFAULT_MAX_PARALLEL_TOOL_CALLS, assert_agent_max_tokens,
    validate_configured_agents,
};
use dsh_core_session::units::u023a::SessionStore;
use dsh_core_session::{SESSION_FORMAT_VERSION, SessionHeader};
use dsh_core_system_prompt::units::u042a::{
    PromptSection, SystemPrompt,
    render::{
        DEPLOYMENT_PERSONA_PREFIX_ORDER, DEPLOYMENT_PERSONA_SUFFIX_ORDER, HARNESS_IDENTITY_ORDER,
        PERSONA_PREFIX_SECTION, PERSONA_SUFFIX_SECTION,
    },
};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_extensions_tool_cordis::units::u101a::plugin::ToolCordisPlugin;
use dsh_host_webserver::units::u007c::{
    IndexInjection, IndexInjectionPlacement, WebAuthPolicy, WebAuthenticationRule,
    WebResourceRoute, WebResponse, WebRouteKind, WebServer, WebServerConfig, resource,
};
use dsh_interaction_commands::units::u007c::CommandRuntime;
use dsh_interaction_commands::units::u007c::js_mirror::CommandRuntimeMirror;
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
    serde_json::{self, Value},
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

/// Native owner of the worker-facing credentials projection. Every operation
/// delegates to the same live provider published as `credentials`; record
/// mutation remains serialized inside that provider while the mutation
/// decision is invoked back in the worker through an explicitly bounded,
/// in-flight callback.
struct JsCredentialSurface {
    provider: Arc<dyn dsh_credentials_credentials::units::u007a::CredentialProvider>,
    bridge: Arc<dyn dsh_cordis::js_bridge::JsBridge>,
}

fn js_credential_key(
    params: &Value,
) -> Result<dsh_credentials_credentials::units::u007a::CredentialKey, String> {
    let value = params.get("key").and_then(Value::as_str).unwrap_or("");
    dsh_credentials_credentials::units::u007a::parse_credential_key(value)
        .map_err(|error| error.to_string())
}

fn js_credential_ref(
    params: &Value,
) -> Result<dsh_credentials_credentials::units::u007a::CredentialRef, String> {
    let value = params.get("ref").and_then(Value::as_str).unwrap_or("");
    dsh_credentials_credentials::units::u007a::credential_ref(value)
        .map_err(|error| error.to_string())
}

#[async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for JsCredentialSurface {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        use dsh_credentials_credentials::units::u007a::CredentialRecord;
        let Some(operation) = service.strip_prefix("credentials/") else {
            return Ok(None);
        };
        let error =
            |error: dsh_credentials_credentials::units::u007a::CredentialStoreError| error.message;
        let result = match operation {
            "resolve" => {
                let reference = js_credential_ref(&params)?;
                serde_json::to_value(self.provider.resolve(&reference).await.map_err(error)?)
                    .map_err(|error| error.to_string())?
            }
            "describe" => {
                let reference = js_credential_ref(&params)?;
                serde_json::to_value(self.provider.describe(&reference).await.map_err(error)?)
                    .map_err(|error| error.to_string())?
            }
            "set" => {
                let reference = js_credential_ref(&params)?;
                let value = params.get("value").and_then(Value::as_str).unwrap_or("");
                self.provider.set(&reference, value).await.map_err(error)?;
                Value::Null
            }
            "unset" => {
                let reference = js_credential_ref(&params)?;
                self.provider.unset(&reference).await.map_err(error)?;
                Value::Null
            }
            "readRecord" => {
                let key = js_credential_key(&params)?;
                serde_json::to_value(self.provider.read_record(&key).await.map_err(error)?)
                    .map_err(|error| error.to_string())?
            }
            "describeRecord" => {
                let key = js_credential_key(&params)?;
                serde_json::to_value(self.provider.describe_record(&key).await.map_err(error)?)
                    .map_err(|error| error.to_string())?
            }
            "listRecords" => {
                serde_json::to_value(self.provider.list_records().await.map_err(error)?)
                    .map_err(|error| error.to_string())?
            }
            "modifyRecord" => {
                let key = js_credential_key(&params)?;
                let callback_id = params
                    .get("callbackId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        "credentials.modifyRecord projection omitted callbackId".to_owned()
                    })?
                    .to_owned();
                let bridge = self.bridge.clone();
                let mut mutate = move |current: Option<CredentialRecord>| {
                    let bridge = bridge.clone();
                    let callback_id = callback_id.clone();
                    Box::pin(async move {
                        let args = serde_json::json!([current]);
                        let replacement = bridge
                            .invoke_service_callback(&callback_id, args)
                            .await
                            .map_err(|error| error.to_string())?;
                        if replacement.is_null() {
                            return Ok(None);
                        }
                        serde_json::from_value::<CredentialRecord>(replacement)
                            .map(Some)
                            .map_err(|error| {
                                format!(
                                    "worker credential mutation returned an invalid record: {error}"
                                )
                            })
                    })
                        as dsh_prelude::futures::future::BoxFuture<
                            '_,
                            Result<Option<CredentialRecord>, String>,
                        >
                };
                // A failed projection decision must not become a destructive
                // delete or silent commit. The store seam cannot transport a
                // callback error directly, so carry it on a bounded single-slot
                // side channel and surface it as the operation failure after
                // the provider has released its serialized write lock.
                let mutation_error = Arc::new(std::sync::Mutex::new(None::<String>));
                let mutation_error_writer = mutation_error.clone();
                let mutate = Arc::new(mutate);
                let mut guarded = move |current: Option<CredentialRecord>| {
                    let mutation_error_writer = mutation_error_writer.clone();
                    let mutate = mutate.clone();
                    Box::pin(async move {
                        match mutate(current).await {
                            Ok(replacement) => replacement,
                            Err(message) => {
                                *mutation_error_writer
                                    .lock()
                                    .expect("credential mutation error slot poisoned") =
                                    Some(message);
                                None
                            }
                        }
                    })
                        as dsh_prelude::futures::future::BoxFuture<'_, Option<CredentialRecord>>
                };
                let modified = self
                    .provider
                    .modify_record(&key, &mut guarded)
                    .await
                    .map_err(error)?;
                if let Some(message) = mutation_error
                    .lock()
                    .expect("credential mutation error slot poisoned")
                    .take()
                {
                    return Err(format!("worker credential mutation failed: {message}"));
                }
                serde_json::to_value(modified).map_err(|error| error.to_string())?
            }
            "deleteRecord" => {
                let key = js_credential_key(&params)?;
                self.provider.delete_record(&key).await.map_err(error)?;
                Value::Null
            }
            _ => return Ok(None),
        };
        Ok(Some(result))
    }
}

struct JsConnectionAuthProvider {
    bridge: Arc<dyn dsh_cordis::js_bridge::JsBridge>,
    callback_id: String,
}

impl dsh_client_connection::HostAuthenticationProvider for JsConnectionAuthProvider {
    fn authenticate(
        &self,
        request: &dsh_client_connection_trust::ConnectionTrustRequest,
    ) -> Result<Option<Arc<dsh_client_connection::HostPeer>>, String> {
        let request_json = serde_json::json!({
            "headers": request.headers.clone(),
            "method": request.method.clone(),
            "url": request.url.clone(),
            "aborted": request.aborted,
            "socketDestroyed": request.socket_destroyed,
        });
        let bridge = self.bridge.clone();
        let callback_id = self.callback_id.clone();
        let invoke = async move {
            bridge
                .invoke_service_callback(&callback_id, serde_json::json!([request_json]))
                .await
                .map_err(|error| error.to_string())
        };
        let peer = dsh_prelude::tokio::task::block_in_place(|| {
            dsh_prelude::tokio::runtime::Handle::current().block_on(invoke)
        })?;
        if peer.is_null() {
            return Ok(None);
        }
        let principal = peer
            .get("principal")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({ "kind": "owner" }));
        let interactions = match peer.get("interactions").and_then(Value::as_str) {
            Some("answer") => dsh_client_connection::units::u139b::ConnectionInteractions::Answer,
            _ => dsh_client_connection::units::u139b::ConnectionInteractions::None,
        };
        Ok(Some(Arc::new(dsh_client_connection::HostPeer::new(
            principal,
            interactions,
        ))))
    }
}

struct JsConnectionAuthSurface {
    authentication: Arc<dsh_client_connection::ConnectionAuthentication>,
    bridge: Arc<dyn dsh_cordis::js_bridge::JsBridge>,
    registrations: Arc<
        std::sync::Mutex<HashMap<String, dsh_client_connection::HostAuthenticationRegistration>>,
    >,
}

#[async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for JsConnectionAuthSurface {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        match service {
            "connection.authentication/register" => {
                let registration_id = params
                    .get("registrationId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        "connection authentication registration omitted registrationId".to_owned()
                    })?
                    .to_owned();
                let callback_id = params
                    .get("callbackId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        "connection authentication registration omitted callbackId".to_owned()
                    })?
                    .to_owned();
                let provider = Arc::new(JsConnectionAuthProvider {
                    bridge: self.bridge.clone(),
                    callback_id,
                });
                let registration = self.authentication.register(provider);
                let mut registrations = self
                    .registrations
                    .lock()
                    .expect("js connection authentication registrations poisoned");
                if registrations.len() >= 1024 {
                    return Err(
                        "connection authentication registration budget exhausted".to_owned()
                    );
                }
                if registrations
                    .insert(registration_id, registration)
                    .is_some()
                {
                    return Err("duplicate connection authentication registration".to_owned());
                }
                Ok(Some(Value::Null))
            }
            "connection.authentication/dispose" => {
                if let Some(registration_id) = params.get("registrationId").and_then(Value::as_str)
                {
                    self.registrations
                        .lock()
                        .expect("js connection authentication registrations poisoned")
                        .remove(registration_id);
                }
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }
}

#[path = "authentication_token.rs"]
pub(crate) mod authentication_token;

struct CredentialsLocalFactory;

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
            Arc::new(
                dsh_llm_llm_pi_ai::units::u084a::auth::HarnessCredentialService(erased.clone()),
            ),
        )?;
        if let Some(facade) = ctx.get::<dsh_cordis::js_bridge::JsCompatFacade>(
            dsh_cordis::js_bridge::JS_BRIDGE_SERVICE_KEY,
        ) {
            let registration = facade
                .bridge()
                .register_host_surface(Arc::new(JsCredentialSurface {
                    provider: erased,
                    bridge: facade.bridge().clone(),
                }))
                .map_err(|error| anyhow!(error))?;
            ctx.effect(move || async move {
                drop(registration);
            })?;
        }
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
        ctx.provide("agentDefaultModel", Arc::new(self.service.clone()))?;
        Ok(())
    }
}

struct PiAiFactory([String; 1]);
struct DeepSeekAuthFactory;
struct DeepSeekApiKeyFactory([String; 2]);
struct DeepSeekAccountFactory([String; 2]);

impl NativeFactory for PiAiFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: dsh_llm_llm_pi_ai::units::u084b::config::Config =
            serde_json::from_value(config)?;
        Ok(Arc::new(
            PiAiPlugin::new(config).map_err(dsh_prelude::anyhow::Error::msg)?,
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

struct DeepSeekAuthPlugin;

#[async_trait]
impl Plugin for DeepSeekAuthPlugin {
    fn name(&self) -> &'static str {
        "deepseek-auth"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide(
            "deepseekAuth",
            Arc::new(DeepSeekAuth::new(
                Arc::new(EnvironmentCredentialResolver),
                Arc::new(ProcessLaunchEnvironment),
                None,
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
            .map_err(dsh_prelude::anyhow::Error::msg)?,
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
            .map_err(dsh_prelude::anyhow::Error::msg)?,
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
            let registry = self.registry.clone();
            let route = WebResourceRoute {
                kind: WebRouteKind::Prefix,
                path: dsh_client_modules::units::u137b::PLUGIN_ROUTE.to_owned(),
                auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
                resource: resource(move |request, _peer| {
                    let registry = registry.clone();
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
            ctx.effect(move || async move {
                route_guard.dispose();
            })?;

            let registry = self.registry.clone();
            let injection_guard = webserver.on_index_inject(Arc::new(move |rows, _peer| {
                for row in boot_injections(&registry.graph_for(None)) {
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

/// Fetch-shaped `/api` unary carrier used by the generic composition Host.
/// Oracle `client-connection` owns the authenticated `/api` WebServer route;
/// endpoint dispatch itself remains owned by `api-gateway`. Service lookup is
/// deliberately late and weak because native plugin activation order is
/// composition-owned, while the route closure must not retain the runtime
/// service map after teardown.
fn connection_api_resource(
    services: dsh_cordis::WeakServices,
) -> dsh_host_webserver::units::u007c::WebResource {
    resource(move |request, admitted_peer| {
        let services = services.clone();
        async move {
            use dsh_api_gateway::unary::{
                API_PATH, ServerResponseBody, check_unary_http, parse_body,
            };
            use dsh_api_gateway::{
                AbortSignal, Interactions, PeerScope, Principal, dispatch_unary,
            };
            use dsh_host_webserver::units::u007c::WebResponse;

            fn plain(status: u16, body: impl Into<Vec<u8>>) -> WebResponse {
                WebResponse::new(status, body).header("content-type", "text/plain; charset=utf-8")
            }

            let pathname = request
                .url
                .split(['?', '#'])
                .next()
                .and_then(|value| value.strip_prefix("http://x"))
                .unwrap_or("/");
            let content_type = request
                .headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
                .map(|(_, value)| value.as_str());
            let endpoint = match check_unary_http(API_PATH, &request.method, pathname, content_type)
            {
                Ok(endpoint) => endpoint,
                Err(rejection) => return plain(rejection.status(), rejection.body()),
            };
            let Some(web_peer) = admitted_peer else {
                return plain(401, "unauthorized");
            };
            let Some(gateway) = services.get::<dsh_api_gateway::TypertGateway>("typertGateway")
            else {
                return plain(503, "typertGateway service is unavailable");
            };
            if !gateway.claims_endpoint(endpoint) {
                return plain(404, "not found");
            }
            let body = match parse_body(&request.body) {
                Ok(body) => body,
                Err(rejection) => return plain(rejection.status(), rejection.body()),
            };
            let principal = web_peer
                .principal
                .as_ref()
                .and_then(Principal::from_value)
                .unwrap_or(Principal::Owner);
            let interactions = web_peer
                .interactions
                .as_deref()
                .and_then(Interactions::parse)
                .unwrap_or(Interactions::Answer);
            let peer = PeerScope::new(
                dsh_api_gateway::PeerId::new_unchecked(web_peer.id.clone()),
                principal,
                interactions,
            );
            let signal = AbortSignal::new();
            let forward_cancellation = request.signal.clone().map(|cancellation| {
                let signal = signal.clone();
                dsh_prelude::tokio::spawn(async move {
                    cancellation.cancelled().await;
                    signal.abort(None);
                })
            });
            let response = dispatch_unary(gateway.as_ref(), endpoint, &body, &peer, &signal).await;
            if let Some(forward) = forward_cancellation {
                forward.abort();
            }
            match response.encode() {
                ServerResponseBody::Json(body) => {
                    WebResponse::new(200, body).header("content-type", "application/json")
                }
                // Registry plugin unary methods in scope return plain JSON. Binary
                // attachments remain owned by the native stream/multipart carrier,
                // which the generic composition has not migrated yet.
                ServerResponseBody::Multipart { .. } => plain(
                    500,
                    "handler failure: multipart unary responses are unavailable",
                ),
            }
        }
    })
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
        let authentication = connection.authentication();
        ctx.provide("connection.authentication", authentication.clone())?;
        if let Some(facade) = ctx.get::<dsh_cordis::js_bridge::JsCompatFacade>(
            dsh_cordis::js_bridge::JS_BRIDGE_SERVICE_KEY,
        ) {
            let registration = facade
                .bridge()
                .register_host_surface(Arc::new(JsConnectionAuthSurface {
                    authentication,
                    bridge: facade.bridge().clone(),
                    registrations: Arc::new(std::sync::Mutex::new(HashMap::new())),
                }))
                .map_err(|error| anyhow!(error))?;
            ctx.effect(move || async move {
                drop(registration);
            })?;
        }
        if let Some(webserver) = ctx.get::<dsh_host_webserver::units::u007c::WebServer>("webServer")
        {
            let guard = connection.install_webserver_admission(&webserver);
            ctx.effect(move || async move {
                guard.dispose();
            })?;
            let route_guard = webserver
                .register_handler_resource(WebResourceRoute {
                    kind: WebRouteKind::Prefix,
                    path: "/api".to_owned(),
                    resource: connection_api_resource(ctx.weak_services()),
                    auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
                })
                .map_err(|error| anyhow!("connection: failed to register /api route: {error}"))?;
            ctx.effect(move || async move {
                route_guard.dispose();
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
        Ok(Arc::new(ToolCordisPlugin::new()))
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
}

impl Default for SystemPromptConfig {
    fn default() -> Self {
        Self {
            include_harness_identity: true,
            include_runtime_context: true,
            persona_prefix: String::new(),
            persona_suffix: String::new(),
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
        ctx.provide("systemPrompt", Arc::new(self.service.clone()))?;
        if self.config.include_harness_identity {
            self.service.section(
                ctx,
                None,
                PromptSection::static_text(
                    "harness:identity",
                    HARNESS_IDENTITY_ORDER,
                    "You are an AI agent powered by DeepSeek Harness.",
                ),
            )?;
        }
        self.service.section(
            ctx,
            None,
            PromptSection::static_text(
                PERSONA_PREFIX_SECTION,
                DEPLOYMENT_PERSONA_PREFIX_ORDER,
                self.config.persona_prefix.clone(),
            ),
        )?;
        self.service.section(
            ctx,
            None,
            PromptSection::static_text(
                PERSONA_SUFFIX_SECTION,
                DEPLOYMENT_PERSONA_SUFFIX_ORDER,
                self.config.persona_suffix.clone(),
            ),
        )?;
        if !self.config.include_runtime_context {
            self.service.suppress_runtime_context(ctx, None)?;
        }
        Ok(())
    }
}

struct SystemPromptFactory([String; 1]);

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

struct ToolsPlugin {
    registry: Arc<ToolRegistry>,
}

#[async_trait]
impl Plugin for ToolsPlugin {
    fn name(&self) -> &'static str {
        "tools"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("tools", self.registry.clone())?;
        // Captured legacy-JS tool registrations commit into this exact native
        // registry, just as the oracle's `ctx.tools.register` commits inside
        // plugin apply. The mirror owns no per-invocation state after settlement.
        let mirror: Arc<dyn dsh_cordis::js_bridge::JsToolMirror> =
            dsh_core_tools::units::u022a::js_mirror::ToolRegistryMirror::new(
                (*self.registry).clone(),
            );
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
/// `packages/core/tool-executor-native`. The oracle `apply` selects the native
/// executor on the `tools` service; the Rust `ToolRegistry` owns execution
/// through `execution_pipeline` directly, so the scope-selection indirection
/// has no slot to reproduce. The plugin still requires `tools` so activation
/// ordering matches the oracle inject contract, and verifies the service is
/// the canonical registry before mounting.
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

impl NativeFactory for ToolExecutorNativeFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(NativeToolExecutorPlugin))
    }
}

struct ToolsFactory([String; 1]);

impl NativeFactory for ToolsFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ToolsPlugin {
            registry: Arc::new(ToolRegistry::new()),
        }))
    }
}

#[derive(Debug, Clone, Default, dsh_prelude::serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct AgentLoopConfig {
    agents: Vec<ConfiguredAgent>,
    max_parallel_tool_calls: Option<u64>,
}

#[derive(Debug, Clone, dsh_prelude::serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ConfiguredAgent {
    id: String,
    session_id: Option<String>,
    provider: Option<String>,
    model: Option<String>,
    reasoning_effort: Option<String>,
    max_tokens: Option<u64>,
    cwd: Option<String>,
    resume_session_id: Option<String>,
}

impl Default for ConfiguredAgent {
    fn default() -> Self {
        Self {
            id: String::new(),
            session_id: None,
            provider: None,
            model: None,
            reasoning_effort: None,
            max_tokens: None,
            cwd: None,
            resume_session_id: None,
        }
    }
}

/// Native agent-factory service shell. Configured-agent materialization uses
/// the canonical live Session and Agent registries; turn driving remains owned
/// by the agent-loop runtime lane.
pub struct NativeAgentLoopService {
    agents: Arc<LiveAgentRegistry>,
    sessions: Arc<SessionStore>,
    max_parallel_tool_calls: u64,
}

impl NativeAgentLoopService {
    pub fn agents(&self) -> &LiveAgentRegistry {
        &self.agents
    }

    pub fn sessions(&self) -> &SessionStore {
        &self.sessions
    }

    pub fn max_parallel_tool_calls(&self) -> u64 {
        self.max_parallel_tool_calls
    }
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
        let service = Arc::new(NativeAgentLoopService {
            agents,
            sessions,
            max_parallel_tool_calls: self
                .config
                .max_parallel_tool_calls
                .unwrap_or(DEFAULT_MAX_PARALLEL_TOOL_CALLS as u64),
        });
        ctx.provide("agentLoop", service.clone())?;
        for configured in &self.config.agents {
            if let Some(resume_session_id) = configured
                .resume_session_id
                .as_deref()
                .filter(|id| !id.is_empty())
            {
                if !ctx.has("sessionPersistence") {
                    return Err(dsh_prelude::anyhow::anyhow!(
                        "cannot resume: session persistence is not configured (load a dsh-session-persistence backend)"
                    ));
                }
                let runtime = ctx
                    .get::<dsh_session_session_persistence::SessionPersistenceRuntime>(
                        "sessionPersistenceRuntime",
                    )
                    .ok_or_else(|| {
                        dsh_prelude::anyhow::anyhow!(
                            "cannot resume: session persistence runtime is not configured"
                        )
                    })?;
                let options = dsh_core_agent::units::u031b::AgentOptions {
                    provider: configured.provider.clone(),
                    model: configured.model.clone(),
                    reasoning_effort: configured.reasoning_effort.clone(),
                    max_tokens: configured.max_tokens,
                };
                runtime
                    .resume_agent(&resume_session_id.into(), options)
                    .await
                    .map_err(|error| dsh_prelude::anyhow::anyhow!(error.to_string()))?;
                continue;
            }
            let session_id = configured.session_id.clone().unwrap_or_else(|| {
                format!(
                    "{}-session-{}",
                    configured.id,
                    dsh_prelude::uuid::Uuid::new_v4()
                )
            });
            let header = SessionHeader {
                version: SESSION_FORMAT_VERSION,
                id: session_id.into(),
                created_at: dsh_prelude::chrono::Utc::now().timestamp_millis().max(0) as u64,
                is_seeded: false,
                cwd: configured.cwd.clone(),
                parent_session: None,
                origin: None,
                delegation_depth: Some(0),
                agent_preset: None,
            };
            let session = service
                .sessions
                .create(header, Vec::new())
                .map_err(|error| dsh_prelude::anyhow::anyhow!(error.to_string()))?;
            let options = dsh_core_agent::units::u031b::AgentOptions {
                provider: configured.provider.clone(),
                model: configured.model.clone(),
                reasoning_effort: configured.reasoning_effort.clone(),
                max_tokens: configured.max_tokens,
            };
            service
                .agents
                .activate(session, options)
                .map_err(|error| dsh_prelude::anyhow::anyhow!(error.to_string()))?;
        }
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
        let service = NativeSubagentService::new(
            (*agents).clone(),
            persistence.as_ref().clone(),
            composition,
            self.config.max_depth,
            self.config.max_active_subagents,
        );
        let tree_work: Arc<dyn dsh_bundle_headless::units::u103a::runner::HeadlessTreeWork> =
            service.clone();
        ctx.provide("subagents", Arc::new(HeadlessTreeWorkService(tree_work)))?;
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
        let identities: Vec<_> = config
            .agents
            .iter()
            .map(|agent| ConfiguredAgentIdentity {
                id: &agent.id,
                session_id: agent.session_id.as_deref(),
                resume_session_id: agent.resume_session_id.as_deref(),
            })
            .collect();
        validate_configured_agents(&identities)?;
        if config.max_parallel_tool_calls == Some(0) {
            return Err(dsh_prelude::anyhow::anyhow!(
                "maxParallelToolCalls must be a positive integer"
            ));
        }
        for agent in &config.agents {
            assert_agent_max_tokens(agent.max_tokens)?;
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
    registry.register_default("@deepseek-ai/dsh-commands", Arc::new(CommandsFactory));
    registry.register_default(
        "@deepseek-ai/dsh-tools",
        Arc::new(ToolsFactory(["systemPrompt".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-tool-executor-native",
        Arc::new(ToolExecutorNativeFactory([
            "tools".into(),
            "approval".into(),
        ])),
    );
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
    registry.register_default(
        "@deepseek-ai/dsh-llm-deepseek-api-key",
        Arc::new(DeepSeekApiKeyFactory(["llm".into(), "deepseekAuth".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-llm-deepseek-account",
        Arc::new(DeepSeekAccountFactory([
            "llm".into(),
            "deepseekAuth".into(),
        ])),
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
}

#[cfg(test)]
mod tests {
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
        // reference resolves; no other test in this binary reads this variable.
        unsafe { std::env::set_var("NVIDIA_NIM_API_KEY", "nvapi-test-fixture-key") };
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
            vec!["oauth", "api-key"]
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

    #[dsh_prelude::tokio::test]
    async fn dormant_pi_ai_mount_enumerates_catalog_configurable_providers() {
        // Production-posture boot: the base patch mounts llm-pi-ai with no
        // config at all, and the oracle still enumerates every installed pi-ai
        // catalog provider in the configurable directory so the Models page can
        // offer them before any route exists.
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
                serde_json::json!({"id":"llm-pi-ai","name":"@deepseek-ai/dsh-llm-pi-ai"}),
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
        .expect("dormant llm provider chain boots");
        let llm = boot
            .runtime
            .get::<LlmRuntime>("llm")
            .expect("llm service mounted");
        let configurable = llm.list_configurable_providers();
        let ids: Vec<&str> = configurable
            .iter()
            .map(|provider| provider.provider.as_str())
            .collect();
        assert!(
            ids.contains(&"nvidia"),
            "dormant pi-ai mount must enumerate the nvidia catalog row: {ids:?}"
        );
        assert!(
            ids.contains(&"deepseek-official"),
            "deepseek api-key row must enumerate: {ids:?}"
        );
        boot.runtime.shutdown().await;
    }
}
