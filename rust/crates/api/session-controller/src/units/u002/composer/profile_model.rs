use std::sync::Arc;

use dsh_core_agent_loop::ModelMessage;
use dsh_llm_llm::units::u085b::{
    message::RequestMessage,
    types::{GenerateOptions, LlmCallConfig, ToolSchema},
};
use dsh_llm_llm::units::u085c::{error::LlmError, runtime::PreparedLlmCall};

use super::*;

pub(super) struct ProfileModel {
    pub(super) runtime: Arc<LlmRuntime>,
    pub(super) legacy_nim: OpenAiCompletionsModelAdapter,
}

struct PreparedProfileModel {
    route: ModelRoute,
    call: PreparedLlmCall,
}

fn provider_failure(error: LlmError) -> Failure {
    let error = error.failure;
    let mut failure = Failure::new(error.code, error.message);
    failure.provider.status = error.status.map(|status| status as u16);
    failure.provider.provider_retry_after_ms = error.provider_retry_after_ms.map(|ms| ms as u64);
    failure.provider.request_id = error.request_id;
    failure.provider.offload_images = error.offload_images.map(|count| count as u64);
    failure
}

#[async_trait]
impl ModelAdapter for ProfileModel {
    async fn prepare(
        &self,
        route: &ModelRoute,
        signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        if route.provider == "nvidia-nim"
            && !self
                .runtime
                .list_providers()
                .iter()
                .any(|provider| provider.id == route.provider)
        {
            return self.legacy_nim.prepare(route, signal).await;
        }
        if signal.cause().is_some() {
            return Err(failure("ABORTED", "model preparation was cancelled"));
        }
        let token = CancellationToken::new();
        let prepare = self.runtime.prepare_call(
            LlmCallConfig {
                provider: route.provider.clone(),
                model: route.model.clone(),
                reasoning_effort: route.reasoning_effort.clone(),
                max_tokens: route.max_tokens.map(|tokens| tokens as f64),
                ..Default::default()
            },
            Some(token.clone()),
        );
        tokio::pin!(prepare);
        let call = tokio::select! {
            prepared = &mut prepare => prepared,
            _ = signal.cancelled() => {
                token.cancel();
                let _ = prepare.await;
                return Err(failure("ABORTED", "model preparation was cancelled"));
            }
        }
        .map_err(provider_failure)?;
        let route = ModelRoute {
            provider: call.config.provider.clone(),
            model: call.config.model.clone(),
            reasoning_effort: call.config.reasoning_effort.clone(),
            max_tokens: call.config.max_tokens.map(|tokens| tokens as u64),
        };
        Ok(Box::new(PreparedProfileModel { route, call }))
    }
}

fn request_message(message: ModelMessage) -> Result<RequestMessage, Failure> {
    let mut value = canonical_loop_message(&message.message);
    if let Some(call_id) = message.tool_call_id {
        value["toolCallId"] = call_id.as_str().into();
        value["isError"] = message.is_error.into();
    }
    dsh_prelude::serde_json::from_value(value)
        .map_err(|error| failure("INVALID_SESSION_HISTORY", error.to_string()))
}

impl PreparedModel for PreparedProfileModel {
    fn route(&self) -> &ModelRoute {
        &self.route
    }

    fn context_window(&self) -> Option<u64> {
        self.call
            .context
            .as_ref()
            .map(|context| context.context_window as u64)
    }

    fn system_prompt_in_history(&self) -> bool {
        self.call.system_prompt_update.is_some()
    }

    fn retry_policy(&self) -> Option<Value> {
        // Oracle boundary shape: the retry waterfall validates the untrusted
        // config shape (`backoff` nested, strict keys, defaults applied), while
        // `ResolvedRetryPolicy` serializes flat — passing the flat resolved
        // serialization across the Value boundary always fails validation with
        // INVALID_RETRY_POLICY. Project back into the oracle config shape here.
        let policy = &self.call.retry_policy;
        let (mode, backoff, extras) = match policy {
            dsh_llm_llm::units::u085b::retry_policy::ResolvedRetryPolicy::Normal {
                max_retries,
                retryable_codes,
                initial_delay_ms,
                max_delay_ms,
                jitter_ratio,
            } => (
                "normal",
                (initial_delay_ms, max_delay_ms, jitter_ratio),
                Some(json!({
                    "maxRetries": max_retries,
                    "retryableCodes": retryable_codes,
                })),
            ),
            dsh_llm_llm::units::u085b::retry_policy::ResolvedRetryPolicy::Always {
                initial_delay_ms,
                max_delay_ms,
                jitter_ratio,
            } => (
                "always",
                (initial_delay_ms, max_delay_ms, jitter_ratio),
                None,
            ),
        };
        let mut value = json!({
            "mode": mode,
            "backoff": {
                "initialDelayMs": backoff.0,
                "maxDelayMs": backoff.1,
                "jitterRatio": backoff.2,
            },
        });
        if let (Some(extras), Some(object)) = (extras, value.as_object_mut()) {
            for (key, extra) in extras.as_object()? {
                object.insert(key.clone(), extra.clone());
            }
        }
        Some(value)
    }

    fn stream(
        self: Box<Self>,
        request: ModelRequest,
        signal: Cancellation,
    ) -> Result<ModelStream, Failure> {
        let messages = request
            .messages
            .into_iter()
            .map(request_message)
            .collect::<Result<_, _>>()?;
        let tools = request
            .header
            .tools
            .into_iter()
            .map(|tool| {
                let parameters = match tool.parameters {
                    Value::Object(parameters) => parameters,
                    _ => {
                        return Err(failure(
                            "INVALID_TOOL_SCHEMA",
                            format!("{} has non-object parameters", tool.name),
                        ));
                    }
                };
                Ok(ToolSchema {
                    name: tool.name,
                    description: tool.description,
                    parameters,
                    defer_loading: tool.defer_loading,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let token = CancellationToken::new();
        let config = &self.call.config;
        let stream = self
            .call
            .stream(GenerateOptions {
                provider: config.provider.clone(),
                model: config.model.clone(),
                reasoning_effort: config.reasoning_effort.clone(),
                max_tokens: config.max_tokens,
                temperature: config.temperature,
                stop: config.stop.clone(),
                messages,
                system: None,
                tools: Some(tools),
                tool_history: None,
                signal: Some(token.clone()),
                session_id: Some(request.session_id.as_str().into()),
                purpose: None,
            })
            .map_err(provider_failure)?;
        let cancel = tokio::spawn(async move {
            signal.cancelled().await;
            token.cancel();
        });
        struct AbortOnDrop(tokio::task::JoinHandle<()>);
        impl Drop for AbortOnDrop {
            fn drop(&mut self) {
                self.0.abort();
            }
        }
        let cancel = AbortOnDrop(cancel);
        Ok(Box::pin(stream.map(move |chunk| {
            let _cancel = &cancel;
            let chunk = chunk.map_err(provider_failure)?;
            let wire = dsh_prelude::serde_json::to_value(chunk)
                .map_err(|error| failure("INVALID_MODEL_STREAM", error.to_string()))?;
            dsh_prelude::serde_json::from_value(wire)
                .map_err(|error| failure("INVALID_MODEL_STREAM", error.to_string()))
        })))
    }
}
