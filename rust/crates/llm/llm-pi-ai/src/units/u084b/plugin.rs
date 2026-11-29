//! Cordis composition for the pi-ai provider plugin.

use std::sync::{Arc, RwLock};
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

use super::config::{Config, InstalledCatalog, PiAiCatalogSource, resolve_profiles};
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

/// Native pi-ai provider plugin. Configuration is the loader-composed row
/// configuration; changing it remounts the plugin through the Loader exactly
/// as the oracle does for non-volatile settings generations.
pub struct PiAiPlugin {
    config: RwLock<Config>,
}

impl PiAiPlugin {
    pub fn new(config: Config) -> Result<Self, String> {
        resolve_profiles(&config.providers, "strict")?;
        Ok(Self {
            config: RwLock::new(config),
        })
    }

    fn resolved(
        &self,
    ) -> Result<IndexMap<String, super::config::ResolvedPiAiProviderProfile>, String> {
        let config = self.config.read().expect("pi-ai config poisoned");
        resolve_profiles(&config.providers, "deferred")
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
        let resolved = self.resolved().map_err(anyhow::Error::msg)?;
        let adapter_profiles =
            adapter_profiles_from_config(&resolved).map_err(anyhow::Error::msg)?;
        let shared = Arc::new(RwLock::new(Arc::new(adapter_profiles)));
        let profiles_snapshot = shared.clone();
        let profiles = Box::new(move || {
            profiles_snapshot
                .read()
                .expect("pi-ai profiles poisoned")
                .clone()
        });
        let configured = Arc::new(RwLock::new(
            self.config
                .read()
                .expect("pi-ai config poisoned")
                .providers
                .clone(),
        ));
        let credential_store = crate::units::u084a::auth::credential_store_from(ctx);
        let auth_context = crate::units::u084a::auth::auth_context_from(ctx);
        let request_auth = PiAiAuthResolver::new(credential_store, auth_context.clone());
        // The oracle resolves the key reference from the volatile-current
        // configuration generation of the request's route, so a settings
        // generation reaches the next call without a remount; reading the
        // registration-time static map would strand settings-driven routes
        // with no credential reference.
        let configured_for_adapter = configured.clone();
        let adapter_auth_context = auth_context.clone();
        let resolve_api_key: Box<crate::units::u084a::adapter::ResolveApiKeyFn> = Box::new(
            move |provider, _profile| -> BoxFuture<'_, Result<Option<String>, LlmError>> {
                let reference = configured_for_adapter
                    .read()
                    .expect("pi-ai configured profiles poisoned")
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
        let adapter = Arc::new(PiAiAdapter::new(PiAiAdapterOptions {
            configurable_providers: Vec::new(),
            profiles,
            resolve_api_key,
            runtime: Arc::new(NativeOpenAiPiAiRuntime::with_auth(request_auth)),
            prepare_headers: None,
            resolve_attachments: None,
            resolve_image_access: None,
            on_replay_degrade: None,
            on_thinking_omitted: None,
        }));
        let canonical = Arc::new(CanonicalPiAiAdapter::new(adapter));
        let discovery_profiles = configured.clone();
        let discovery_auth_context = auth_context.clone();
        let discovery = Arc::new(
            move |request: dsh_llm_llm::units::u085b::types::LlmModelDiscoveryRequest,
                  signal: Option<tokio_util::sync::CancellationToken>| {
                let profiles = discovery_profiles.clone();
                let discovery_auth_context = discovery_auth_context.clone();
                Box::pin(async move {
                    let provider = request.provider.clone();
                    let stored = provider
                        .as_deref()
                        .and_then(|route| {
                            profiles
                                .read()
                                .expect("pi-ai configured profiles poisoned")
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
        let lifecycle = Arc::new(
            PiAiLifecycle::new(
                runtime,
                "llm-pi-ai",
                canonical,
                Some(discovery),
                Box::new(|message| tracing::error!("{message}")),
            )
            .map_err(|error| anyhow::anyhow!(error.to_string()))?,
        );
        let provider_ids = crate::units::u084a::model::catalog_provider_ids();
        let lookup = |route: &str| {
            crate::units::u084a::model::catalog_provider(route)
                .map(crate::units::u084c::provider::pi_provider_descriptor_from_catalog)
        };
        lifecycle
            .refresh(
                &resolved,
                &PiAiCatalogMembership {
                    provider_ids: &provider_ids,
                    provider: &lookup,
                },
            )
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        // Volatile settings control: the oracle's `loader/volatile-update`
        // listener resolves the section's `providers` generation over the same
        // catalog and re-registers in place. A section without the key hands
        // the volatile field back to static configuration; an unparseable or
        // unresolvable generation keeps the previous one serving and logs,
        // exactly the oracle listener's diagnostic posture.
        let static_providers = self
            .config
            .read()
            .expect("pi-ai config poisoned")
            .providers
            .clone();
        let volatile_shared = shared.clone();
        let volatile_configured = configured.clone();
        let volatile_lifecycle = lifecycle.clone();
        let sink = dsh_llm_llm::units::u085c::runtime::VolatileSettingsSink::new(Box::new(
            move |section: Option<&Value>| {
                let effective = match section.and_then(|value| value.get("providers")) {
                    Some(providers) => match serde_json::from_value::<
                        IndexMap<String, super::config::PiAiProviderProfile>,
                    >(providers.clone())
                    {
                        Ok(providers) => providers,
                        Err(error) => {
                            tracing::error!(
                                "llm-pi-ai: settings section providers are not a valid configuration: {error}"
                            );
                            return;
                        }
                    },
                    None => static_providers.clone(),
                };
                let resolved = match resolve_profiles(&effective, "deferred") {
                    Ok(resolved) => resolved,
                    Err(error) => {
                        tracing::error!("llm-pi-ai: settings-driven configuration is invalid: {error}");
                        return;
                    }
                };
                let adapter_profiles = match adapter_profiles_from_config(&resolved) {
                    Ok(profiles) => profiles,
                    Err(error) => {
                        tracing::error!("llm-pi-ai: settings-driven adapter state is invalid: {error}");
                        return;
                    }
                };
                *volatile_shared
                    .write()
                    .expect("pi-ai profiles poisoned") = Arc::new(adapter_profiles);
                *volatile_configured
                    .write()
                    .expect("pi-ai configured profiles poisoned") = effective;
                let provider_ids = crate::units::u084a::model::catalog_provider_ids();
                let lookup = |route: &str| {
                    crate::units::u084a::model::catalog_provider(route)
                        .map(crate::units::u084c::provider::pi_provider_descriptor_from_catalog)
                };
                volatile_lifecycle.volatile_update(
                    &resolved,
                    &PiAiCatalogMembership {
                        provider_ids: &provider_ids,
                        provider: &lookup,
                    },
                );
            },
        ));
        ctx.provide("llmPiAiControl", Arc::new(sink))
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        let authorization = ctx
            .get::<dsh_credentials_authorization::units::u005b::AuthorizationService>(
                "authorization",
            );
        let registrations = if let Some(authorization) = authorization {
            let executor = std::sync::Arc::new(
                crate::units::u084b::login_executor::NativePiLoginExecutor::new(),
            );
            let registrations = crate::units::u084b::login::register_pi_ai_flows(
                authorization.as_ref(),
                executor,
                &provider_ids,
                &lookup,
                |message| tracing::warn!("{message}"),
            )
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            Some(registrations)
        } else {
            // The oracle makes this injection optional: a composition without
            // the authorization seam has no sign-in surface, while model routing
            // and environment credentials continue to work.
            None
        };
        ctx.effect(move || async move {
            drop(registrations);
            drop(lifecycle);
        })
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        Ok(())
    }
}
