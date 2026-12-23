//! Cordis composition for the pi-ai provider plugin.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use futures::{StreamExt, future::BoxFuture, stream::BoxStream};
use indexmap::IndexMap;
use serde_json::{Map, Value};

use dsh_llm_llm::chat_completions::{ChatCompletions, ChatConfig, ChatEvent, RetryPolicy};
use dsh_llm_llm::units::u085a::{FinishReason, LlmError, LlmFailure, StreamChunk, TokenUsage};
use dsh_llm_llm::units::u085c::runtime::{LlmRuntime, ModelDiscoveryFn, ModelDiscoveryFuture};

use crate::units::u084a::adapter::{
    PiAiAdapter, PiAiAdapterOptions, PiAiRuntime, PiAiStreamOptions,
};
use crate::units::u084a::compose::{CanonicalPiAiAdapter, adapter_profiles_from_config};
use crate::units::u084a::model::PiAiModel;
use crate::units::u084c::auth::PiAiAuthResolver;
use crate::units::u084c::openai_completions::NativeOpenAiPiAiRuntime;
use crate::units::u084c::pi::PiMessage;
use crate::units::u084c::prefix_binding::PrefixBoundContext;

use super::config::{Config, InstalledCatalog, PiAiCatalogSource, PiAiProviderProfile, resolve_profiles};
use super::discovery::{
    ApiKeyResolver, LlmModelDiscoveryOperation, StoredModelDiscoveryProfile,
    discover_models_with_catalog,
};
use super::index::{PiAiCatalogMembership, PiAiLifecycle};

fn text_content(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        other => other.to_string(),
    }
}

fn openai_messages(context: &PrefixBoundContext) -> Vec<Value> {
    let mut messages = Vec::new();
    if let Some(system) = context.context.system_prompt.as_ref() {
        messages.push(serde_json::json!({"role":"system","content":system}));
    }
    for message in &context.context.messages {
        match message {
            PiMessage::System { content, .. } => {
                messages.push(serde_json::json!({"role":"system","content":text_content(content)}))
            }
            PiMessage::User { content, .. } => {
                messages.push(serde_json::json!({"role":"user","content":text_content(content)}))
            }
            PiMessage::Assistant(assistant) => {
                let text = assistant
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        crate::units::u084c::pi::PiAssistantContent::Text { text, .. } => {
                            Some(text.clone())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("");
                let calls: Vec<Value> = assistant
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        crate::units::u084c::pi::PiAssistantContent::ToolCall {
                            id,
                            name,
                            arguments,
                            ..
                        } => Some(serde_json::json!({
                            "id": id,
                            "type": "function",
                            "function": {"name": name, "arguments": arguments.to_string()},
                        })),
                        _ => None,
                    })
                    .collect();
                let mut row = Map::new();
                row.insert("role".into(), "assistant".into());
                row.insert("content".into(), text.into());
                if !calls.is_empty() {
                    row.insert("tool_calls".into(), calls.into());
                }
                messages.push(Value::Object(row));
            }
            PiMessage::ToolResult {
                tool_call_id,
                content,
                ..
            } => messages.push(serde_json::json!({
                "role":"tool",
                "tool_call_id":tool_call_id,
                "content":content.iter().map(text_content).collect::<Vec<_>>().join(""),
            })),
        }
    }
    messages
}

fn finish_reason(reason: dsh_llm_llm::chat_completions::FinishReason) -> FinishReason {
    match reason {
        dsh_llm_llm::chat_completions::FinishReason::Stop => FinishReason::Stop,
        dsh_llm_llm::chat_completions::FinishReason::ToolCalls => FinishReason::ToolCalls,
        dsh_llm_llm::chat_completions::FinishReason::Length => FinishReason::MaxTokens,
        other => FinishReason::Other(Value::String(format!("{other:?}"))),
    }
}

/// OpenAI-compatible provider I/O behind the pi-ai adapter runtime seam.
pub struct OpenAiCompletionsPiAiRuntime {
    auth: PiAiAuthResolver,
}

impl OpenAiCompletionsPiAiRuntime {
    pub fn new(auth: PiAiAuthResolver) -> Self {
        Self { auth }
    }
}

#[async_trait]
impl PiAiRuntime for OpenAiCompletionsPiAiRuntime {
    async fn stream_simple(
        &self,
        mut model: PiAiModel,
        context: PrefixBoundContext,
        mut stream_options: PiAiStreamOptions,
    ) -> Result<BoxStream<'static, StreamChunk>, LlmError> {
        if model.api != "openai-completions" {
            return Err(LlmError::new(
                format!(
                    "pi-ai protocol \"{}\" has no native provider transport in this build",
                    model.api
                ),
                "UNSUPPORTED_PROTOCOL",
            ));
        }
        let resolution = self
            .auth
            .resolve(
                &model,
                stream_options.api_key.as_deref(),
                stream_options.signal.as_ref(),
            )
            .await?;
        let Some(auth) = resolution else {
            return Err(LlmError::new(
                format!("Provider is not configured: {}", model.provider),
                "MISSING_CREDENTIAL",
            ));
        };
        if let Some(base_url) = auth.base_url {
            model.base_url = Some(base_url);
        }
        stream_options.api_key = auth.api_key.or_else(|| {
            auth.headers.iter().find_map(|(name, value)| {
                (name.eq_ignore_ascii_case("authorization")
                    || name.eq_ignore_ascii_case("cf-aig-authorization"))
                .then(|| value.strip_prefix("Bearer ").unwrap_or(value).to_owned())
            })
        });
        let Some(base_url) = model.base_url.clone().filter(|value| !value.is_empty()) else {
            return Err(LlmError::new(
                format!("pi-ai model \"{}\" has no baseURL", model.id),
                "INVALID_ADAPTER_STATE",
            ));
        };
        let client = ChatCompletions::new(ChatConfig {
            base_url,
            model: model.id.clone(),
            api_key_env: "PI_AI_REQUEST_API_KEY".into(),
            api_key: stream_options
                .api_key
                .map(dsh_llm_llm::chat_completions::ChatApiKey::new),
            retry: RetryPolicy::default(),
            read_timeout: Duration::from_millis(
                stream_options.timeout_ms.unwrap_or(120_000.0).max(1.0) as u64,
            ),
        })
        .map_err(|error| LlmError::new(error.to_string(), "INVALID_ADAPTER_STATE"))?;
        let mut body = Map::new();
        body.insert("messages".into(), openai_messages(&context).into());
        if let Some(tools) = context.context.tools.as_ref() {
            body.insert(
                "tools".into(),
                tools
                    .iter()
                    .map(|tool| {
                        serde_json::json!({
                            "type":"function",
                            "function": tool,
                        })
                    })
                    .collect::<Vec<_>>()
                    .into(),
            );
        }
        if let Some(max_tokens) = stream_options.max_tokens {
            body.insert("max_tokens".into(), max_tokens.into());
        }
        if let Some(temperature) = stream_options.temperature {
            body.insert("temperature".into(), temperature.into());
        }
        let include_usage = model
            .compat()
            .and_then(|compat| compat.get("supportsUsageInStreaming"))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if include_usage {
            body.insert(
                "stream_options".into(),
                serde_json::json!({"include_usage": true}),
            );
        }
        let cancel = tokio_util::sync::CancellationToken::new();
        let events = async_stream::stream! {
            let events = client.stream(body, cancel);
            tokio::pin!(events);
            while let Some(event) = events.next().await {
                yield match event {
                    Ok(ChatEvent::TextDelta(text)) => StreamChunk::TextDelta { index: 0.0, text },
                    Ok(ChatEvent::ReasoningDelta(text)) => {
                        StreamChunk::ReasoningDelta { index: 0.0, text }
                    }
                    Ok(ChatEvent::ToolCallDelta {
                        index,
                        id,
                        name,
                        arguments,
                    }) => StreamChunk::ToolCallDelta {
                        index: f64::from(index),
                        id: id.unwrap_or_default(),
                        name,
                        arguments_delta: arguments.unwrap_or_default(),
                    },
                    Ok(ChatEvent::ToolCall(call)) => StreamChunk::ToolCallDelta {
                        index: f64::from(call.index),
                        id: call.id,
                        name: Some(call.name),
                        arguments_delta: call.arguments,
                    },
                    Ok(ChatEvent::Usage(usage)) => StreamChunk::Usage {
                        usage: TokenUsage {
                            input_tokens: usage.input_tokens as f64,
                            output_tokens: usage.output_tokens as f64,
                            total_tokens: usage.total_tokens.map(|value| value as f64),
                            cache_read_tokens: (usage.cache_read_tokens > 0)
                                .then_some(usage.cache_read_tokens as f64),
                            cache_write_tokens: (usage.cache_write_tokens > 0)
                                .then_some(usage.cache_write_tokens as f64),
                            reasoning_tokens: None,
                        },
                    },
                    Ok(ChatEvent::Finish(reason)) => StreamChunk::Finish {
                        reason: finish_reason(reason),
                        replay_state: None,
                    },
                    Err(error) => StreamChunk::Finish {
                        reason: FinishReason::Error {
                            failure: LlmFailure::new(error.to_string(), "TRANSPORT"),
                        },
                        replay_state: None,
                    },
                };
            }
        };
        Ok(Box::pin(events))
    }
}

/// Service key of [`PiAiProviderRows`].
pub const PI_AI_PROVIDERS_SERVICE_KEY: &str = "piAiProviders";

/// One provider route that a plugin adds beside the adapter's own.
#[derive(Clone, Debug)]
pub struct PiAiProviderRow {
    pub provider: String,
    pub profile: PiAiProviderProfile,
    /// Entry id of the plugin's row, where the route is configured.
    pub entry: Option<String>,
}

/// Why the adapter refused a set of routes.
#[derive(Debug)]
pub enum RowsError {
    /// A field of a profile is invalid.
    Profile(String),
    /// The model service refused, such as a route of another adapter.
    Route(LlmError),
}

impl std::fmt::Display for RowsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Profile(message) => f.write_str(message),
            Self::Route(error) => error.fmt(f),
        }
    }
}

/// The routes in effect, in each form a request or a listing needs.
struct ServedRoutes {
    configured: IndexMap<String, PiAiProviderProfile>,
    resolved: IndexMap<String, super::config::ResolvedPiAiProviderProfile>,
    adapter: Arc<IndexMap<String, crate::units::u084a::adapter::ResolvedPiAiProviderProfile>>,
    rows: HashMap<String, String>,
}

impl ServedRoutes {
    /// Lay `rows` over the adapter's own routes; the last to name a route wins.
    fn new(own: &IndexMap<String, PiAiProviderProfile>, rows: &[PiAiProviderRow]) -> Result<Self, String> {
        let mut configured = own.clone();
        let mut entries = HashMap::new();
        for row in rows {
            configured.insert(row.provider.clone(), row.profile.clone());
            match &row.entry {
                Some(entry) => entries.insert(row.provider.clone(), entry.clone()),
                None => entries.remove(&row.provider),
            };
        }
        let resolved = resolve_profiles(&configured, "deferred")?;
        let adapter = Arc::new(adapter_profiles_from_config(&resolved)?);
        Ok(Self { configured, resolved, adapter, rows: entries })
    }
}

type SharedRoutes = Arc<RwLock<Arc<ServedRoutes>>>;

fn served(routes: &SharedRoutes) -> Arc<ServedRoutes> {
    routes.read().expect("pi-ai routes poisoned").clone()
}

/// The original's `piAiProviders`: the routes that plugins add to the mounted
/// adapter. It holds no registrations itself, so their owner offers them again
/// to an adapter that is mounted anew.
pub struct PiAiProviderRows {
    own: IndexMap<String, PiAiProviderProfile>,
    routes: SharedRoutes,
    /// Empty once the adapter is unmounted.
    lifecycle: Mutex<Option<PiAiLifecycle>>,
}

impl PiAiProviderRows {
    /// Serve exactly `rows` beside the adapter's own routes. If they cannot be
    /// served, such as for a route of another adapter, everything stays as it
    /// was.
    pub fn serve(&self, rows: &[PiAiProviderRow]) -> Result<(), RowsError> {
        let lifecycle = self.lifecycle.lock().expect("pi-ai lifecycle poisoned");
        let Some(lifecycle) = lifecycle.as_ref() else {
            return Ok(());
        };
        let next = Arc::new(ServedRoutes::new(&self.own, rows).map_err(RowsError::Profile)?);
        let previous = std::mem::replace(
            &mut *self.routes.write().expect("pi-ai routes poisoned"),
            next.clone(),
        );
        if let Err(error) = refresh(lifecycle, &next) {
            *self.routes.write().expect("pi-ai routes poisoned") = previous.clone();
            if let Err(error) = refresh(lifecycle, &previous) {
                tracing::error!("llm-pi-ai: the previous provider routes could not be restored: {error}");
            }
            return Err(RowsError::Route(error));
        }
        Ok(())
    }
}

fn refresh(lifecycle: &PiAiLifecycle, routes: &ServedRoutes) -> Result<(), LlmError> {
    let provider_ids = crate::units::u084a::model::catalog_provider_ids();
    let lookup = |route: &str| {
        crate::units::u084a::model::catalog_descriptor(route)
            .map(crate::units::u084c::provider::pi_provider_descriptor_from_catalog)
    };
    lifecycle.refresh_with_rows(
        &routes.resolved,
        &routes.rows,
        &PiAiCatalogMembership { provider_ids: &provider_ids, provider: &lookup },
    )
}

/// Native pi-ai provider plugin. Configuration is the loader-composed row
/// configuration; changing it remounts the plugin through the Loader exactly
/// as the oracle does for non-volatile settings generations.
pub struct PiAiPlugin {
    config: RwLock<Config>,
    images: Option<Box<MountImages>>,
}

/// Stored images as one mounted plugin reaches them.
pub struct PiAiImages {
    /// The attachment store, resolved for each request with an image.
    pub attachments: Box<crate::units::u084a::adapter::ResolveAttachmentsFn>,
    /// Path at which the model's tools can read an image.
    pub access: crate::units::u084b::context::ImageAccessResolver,
}

/// Builds [`PiAiImages`] from the context the plugin is applied to.
pub type MountImages = dyn Fn(&dsh_cordis::Context) -> PiAiImages + Send + Sync;

impl PiAiPlugin {
    pub fn new(config: Config) -> Result<Self, String> {
        resolve_profiles(&config.providers, "strict")?;
        Ok(Self {
            config: RwLock::new(config),
            images: None,
        })
    }

    /// Accept image input, reading stored images through `mount`. Without it a
    /// request containing an image fails as unsupported.
    pub fn with_images(
        mut self,
        mount: impl Fn(&dsh_cordis::Context) -> PiAiImages + Send + Sync + 'static,
    ) -> Self {
        self.images = Some(Box::new(mount));
        self
    }
}

#[async_trait]
impl dsh_cordis::Plugin for PiAiPlugin {
    fn name(&self) -> &'static str {
        "llm-pi-ai"
    }

    async fn apply(&self, ctx: &dsh_cordis::Context) -> anyhow::Result<()> {
        let runtime: Arc<LlmRuntime> = ctx
            .get(dsh_llm_llm::units::u085c::runtime::LLM_RUNTIME_SERVICE_KEY)
            .ok_or_else(|| anyhow::anyhow!("llm-pi-ai: missing required service llm"))?;
        let own = self
            .config
            .read()
            .expect("pi-ai config poisoned")
            .providers
            .clone();
        let first = Arc::new(ServedRoutes::new(&own, &[]).map_err(anyhow::Error::msg)?);
        let routes: SharedRoutes = Arc::new(RwLock::new(first.clone()));
        let profile_routes = routes.clone();
        let profiles = Box::new(move || served(&profile_routes).adapter.clone());
        let credential_store = crate::units::u084a::auth::credential_store_from(ctx);
        let auth_context = crate::units::u084a::auth::auth_context_from(ctx);
        let request_auth = PiAiAuthResolver::new(credential_store, auth_context.clone());
        let key_routes = routes.clone();
        let adapter_auth_context = auth_context.clone();
        let resolve_api_key: Box<crate::units::u084a::adapter::ResolveApiKeyFn> = Box::new(
            move |provider, _profile| -> BoxFuture<'_, Result<Option<String>, LlmError>> {
                let reference = served(&key_routes)
                    .configured
                    .get(provider)
                    .and_then(|profile| profile.api_key_env.clone());
                let auth_context = adapter_auth_context.clone();
                Box::pin(async move {
                    let Some(name) = reference else {
                        return Ok(None);
                    };
                    let value = auth_context
                        .env(&name)
                        .await
                        .map_err(|error| LlmError::new(error.to_string(), "CREDENTIAL_STORE"))?;
                    if let Some(value) = value.filter(|value| !value.is_empty()) {
                        return dsh_credentials_credentials::units::u007a::normalize_api_key(&value)
                            .map(Some)
                            .map_err(|rejection| {
                                LlmError::new(
                                    format!(
                                        "pi-ai provider {provider}: credential reference {name} is invalid ({rejection:?})"
                                    ),
                                    "INVALID_CREDENTIAL",
                                )
                            });
                    }
                    Err(LlmError::new(
                        format!(
                            "pi-ai provider {provider}: credential reference {name} is not configured"
                        ),
                        "MISSING_CREDENTIAL",
                    ))
                })
            },
        );
        let (resolve_attachments, resolve_image_access) = match &self.images {
            Some(mount) => {
                let images = mount(ctx);
                (Some(images.attachments), Some(images.access))
            }
            None => (None, None),
        };
        let adapter = Arc::new(PiAiAdapter::new(PiAiAdapterOptions {
            configurable_providers: Vec::new(),
            profiles,
            resolve_api_key,
            runtime: Arc::new(NativeOpenAiPiAiRuntime::with_auth(request_auth)),
            prepare_headers: Some(super::request_headers::from_plugins(ctx)),
            resolve_attachments,
            resolve_image_access,
            on_replay_degrade: None,
            on_thinking_omitted: None,
        }));
        let canonical = Arc::new(CanonicalPiAiAdapter::new(adapter));
        let discovery_routes = routes.clone();
        let discovery_auth_context = auth_context.clone();
        let discovery = Arc::new(
            move |request: dsh_llm_llm::units::u085b::types::LlmModelDiscoveryRequest,
                  signal: Option<tokio_util::sync::CancellationToken>| {
                let routes = served(&discovery_routes);
                let discovery_auth_context = discovery_auth_context.clone();
                Box::pin(async move {
                    let provider = request.provider.clone();
                    let stored = provider
                        .as_deref()
                        .and_then(|route| {
                            routes
                                .resolved
                                .get(route)
                                .map(|profile| (route.to_owned(), profile.clone()))
                        })
                        .map(|(provider_id, profile)| {
                            let resolve_api_key = profile.api_key_env.clone().map(|name| {
                                let auth_context = discovery_auth_context.clone();
                                let provider_id = provider_id.clone();
                                Arc::new(move || {
                                    let name = name.clone();
                                    let provider_id = provider_id.clone();
                                    let auth_context = auth_context.clone();
                                    Box::pin(async move {
                                        let value = auth_context.env(&name).await.map_err(|error| {
                                            LlmError::new(error.to_string(), "CREDENTIAL_STORE")
                                        })?;
                                        if let Some(value) =
                                            value.filter(|value| !value.is_empty())
                                        {
                                            return match dsh_credentials_credentials::units::u007a::normalize_api_key(&value) {
                                                Ok(value) => Ok(Some(value)),
                                                Err(dsh_credentials_credentials::units::u007a::ApiKeyRejection::Empty) => Err(LlmError::new(
                                                    format!(
                                                        "llm-pi-ai: the API key resolved from {name} is blank; set {name} to the raw key (the web Models page writes it) or export it in the launching environment"
                                                    ),
                                                    "INVALID_CREDENTIAL",
                                                )),
                                                Err(dsh_credentials_credentials::units::u007a::ApiKeyRejection::IllegalCharacters) => Err(LlmError::new(
                                                    format!(
                                                        "llm-pi-ai: the API key resolved from {name} contains characters no HTTP header can carry; set {name} to the raw key alone (the web Models page writes it)"
                                                    ),
                                                    "INVALID_CREDENTIAL",
                                                )),
                                            };
                                        }
                                        Err(LlmError::new(
                                            format!(
                                                "llm-pi-ai: no credential for provider route \"{provider_id}\"; its profile resolves {name}, which is not set — store {name} through the credentials service (the web Models page writes it) or export it, and remove apiKeyEnv only if this provider should authenticate from pi-ai's own environment discovery"
                                            ),
                                            "MISSING_CREDENTIAL",
                                        ))
                                    })
                                        as std::pin::Pin<
                                            Box<
                                                dyn std::future::Future<
                                                        Output = Result<Option<String>, LlmError>,
                                                    > + Send,
                                            >,
                                        >
                                }) as ApiKeyResolver
                            });
                            StoredModelDiscoveryProfile {
                                headers: profile.headers,
                                resolve_api_key,
                            }
                        });
                    let catalog_models = provider.as_deref().map(|route| {
                        InstalledCatalog
                            .models(route)
                            .values()
                            .cloned()
                            .collect::<Vec<_>>()
                    });
                    discover_models_with_catalog(
                        LlmModelDiscoveryOperation {
                            provider: request.provider,
                            base_url: request.base_url,
                            api: request.api,
                            api_key: request.api_key,
                            signal,
                        },
                        stored,
                        catalog_models,
                    )
                    .await
                }) as ModelDiscoveryFuture
            },
        ) as ModelDiscoveryFn;
        let lifecycle = PiAiLifecycle::new(
            runtime,
            "llm-pi-ai",
            canonical,
            Some(discovery),
            Box::new(|message| tracing::error!("{message}")),
        )
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        refresh(&lifecycle, &first).map_err(|error| anyhow::anyhow!(error.to_string()))?;
        // The oracle makes this injection optional: a composition without the
        // authorization seam has no sign-in surface, while model routing and
        // environment credentials continue to work. Flows bind whenever the
        // seam appears, whatever the mount order.
        let registrations = Arc::new(std::sync::Mutex::new(Vec::new()));
        let bound = registrations.clone();
        let flow_provider_ids = crate::units::u084a::model::catalog_provider_ids();
        ctx.on_service::<dsh_credentials_authorization::units::u005b::AuthorizationService>(
            "authorization",
            move |authorization| {
                let executor = Arc::new(
                    crate::units::u084b::login_executor::NativePiLoginExecutor::new(),
                );
                let lookup = |route: &str| {
                    crate::units::u084a::model::catalog_descriptor(route)
                        .map(crate::units::u084c::provider::pi_provider_descriptor_from_catalog)
                };
                match crate::units::u084b::login::register_pi_ai_flows(
                    authorization.as_ref(),
                    executor,
                    &flow_provider_ids,
                    &lookup,
                    |message| tracing::warn!("{message}"),
                ) {
                    Ok(handle) => bound.lock().expect("pi-ai flows poisoned").push(handle),
                    Err(error) => tracing::error!("llm-pi-ai: sign-in flows: {error}"),
                }
            },
        )
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let rows = Arc::new(PiAiProviderRows { own, routes, lifecycle: Mutex::new(Some(lifecycle)) });
        let mounted = rows.clone();
        ctx.effect(move || async move {
            registrations.lock().expect("pi-ai flows poisoned").clear();
            mounted.lifecycle.lock().expect("pi-ai lifecycle poisoned").take();
        })
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        ctx.provide(PI_AI_PROVIDERS_SERVICE_KEY, rows)?;
        Ok(())
    }
}
