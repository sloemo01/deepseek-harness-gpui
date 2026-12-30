use std::sync::Arc;

use dsh_core_agent_loop::ModelMessage;
use dsh_llm_llm::units::u085b::{
    message::RequestMessage,
    types::{
        GenerateOptions, LlmCallConfig, LlmCallControls, LlmResolvedModelInfo, StreamChunk as ProviderChunk,
        ToolSchema,
    },
};
use dsh_llm_llm::units::u085c::{error::LlmError, output_cap::fit_output_cap, runtime::PreparedLlmCall};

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
    let thrown = error.thrown;
    let error = error.failure;
    let mut failure = Failure::new(error.code, error.message);
    failure.provider.thrown = thrown;
    failure.provider.status = error.status.map(|status| status as u16);
    failure.provider.provider_retry_after_ms = error.provider_retry_after_ms.map(|ms| ms as u64);
    failure.provider.request_id = error.request_id;
    failure.provider.trace_id = error.trace_id;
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
        self.prepare_with(route, None, signal).await
    }

    async fn prepare_selecting_effort(
        &self,
        route: &ModelRoute,
        select: &dsh_core_agent_loop::ReasoningEffortSelector,
        signal: &Cancellation,
    ) -> Result<Box<dyn PreparedModel>, Failure> {
        self.prepare_with(route, Some(select), signal).await
    }
}

impl ProfileModel {
    async fn prepare_with(
        &self,
        route: &ModelRoute,
        select: Option<&dsh_core_agent_loop::ReasoningEffortSelector>,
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
        let prepare = self.runtime.prepare_call_with(
            LlmCallConfig {
                provider: route.provider.clone(),
                model: route.model.clone(),
                reasoning_effort: route.reasoning_effort.clone(),
                max_tokens: route.max_tokens.map(|tokens| tokens as f64),
                ..Default::default()
            },
            Some(token.clone()),
            Some(move |controls: &LlmCallControls, info: &LlmResolvedModelInfo| {
                let mut controls = controls.clone();
                if let Some(select) = select {
                    let efforts = info
                        .reasoning
                        .iter()
                        .flat_map(|reasoning| reasoning.efforts.iter())
                        .map(|effort| effort.id.clone())
                        .collect::<Vec<_>>();
                    if let Some(effort) = select(&efforts) {
                        controls.reasoning_effort = Some(effort);
                    }
                }
                Ok(controls)
            }),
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

fn tool_schemas(tools: Vec<ToolDefinition>) -> Result<Vec<ToolSchema>, Failure> {
    tools
        .into_iter()
        .map(|tool| {
            let Ok(parameters) = tool.parameters.try_into() else {
                return Err(failure(
                    "INVALID_TOOL_SCHEMA",
                    format!("{} has non-object parameters", tool.name),
                ));
            };
            Ok(ToolSchema {
                name: tool.name,
                description: tool.description,
                parameters,
                defer_loading: tool.defer_loading,
            })
        })
        .collect()
}

/// `max_tokens` lowered to the room `request` leaves in the context window, for
/// a call that does not go through [`LlmRuntime`], which does this itself.
pub(super) fn fitted_max_tokens(
    request: &ModelRequest,
    max_tokens: Option<u64>,
    context_window: Option<u64>,
) -> Option<u64> {
    if max_tokens.is_none() || context_window.is_none() {
        return max_tokens;
    }
    let messages = request.messages.iter().cloned().map(request_message).collect::<Result<_, _>>();
    let (Ok(messages), Ok(tools)) = (messages, tool_schemas(request.header.tools.clone())) else {
        return max_tokens;
    };
    let options = GenerateOptions {
        provider: request.header.config.provider.clone(),
        model: request.header.config.model.clone(),
        reasoning_effort: None,
        max_tokens: max_tokens.map(|tokens| tokens as f64),
        temperature: None,
        stop: None,
        messages,
        system: None,
        tools: Some(tools),
        tool_history: None,
        signal: None,
        session_id: None,
        purpose: None,
    };
    fit_output_cap(&options, context_window.map(|window| window as f64)).map(|tokens| tokens as u64)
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
        let purpose = purpose(&request).map(str::to_owned);
        let mut messages = request.messages;
        // A title call's prompt is its `system` option, as listeners read it.
        let system = (purpose.as_deref() == Some("session-title")
            && messages.first().is_some_and(|message| message.message.role == MessageRole::System))
        .then(|| messages.remove(0))
        .map(|message| text_of(&message.message.content));
        let tool_history = request
            .tool_history
            .as_deref()
            .map(dsh_prelude::serde::Deserialize::deserialize)
            .transpose()
            .map_err(|error: dsh_prelude::serde_json::Error| failure("INVALID_SESSION_HISTORY", error.to_string()))?;
        let messages = messages
            .into_iter()
            .map(request_message)
            .collect::<Result<_, _>>()?;
        let tools = tool_schemas(request.header.tools)?;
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
                system,
                tools: Some(tools),
                tool_history,
                signal: Some(token.clone()),
                session_id: Some(request.session_id.as_str().into()),
                purpose,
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
            loop_chunk(chunk)
        })))
    }
}

/// The provider's chunk as the agent loop reads it.
fn loop_chunk(chunk: ProviderChunk) -> Result<StreamChunk, Failure> {
    let mut wire = dsh_prelude::serde_json::to_value(chunk)
        .map_err(|error| failure("INVALID_MODEL_STREAM", error.to_string()))?;
    // A plugin's provider may name the reason by its text alone. The original
    // then ends the answer as usual.
    if wire["type"] == "finish" && wire["reason"].is_string() {
        wire["reason"] = dsh_prelude::serde_json::json!({ "kind": "stop" });
    }
    dsh_prelude::serde_json::from_value(wire)
        .map_err(|error| failure("INVALID_MODEL_STREAM", error.to_string()))
}

/// What a request outside the agent's own turns is for (`purpose` in
/// session-title-llm/src/index.ts:270 and compaction-basic/src/summarizer.ts:158).
/// A prompt suggestion repeats the chat's request, so it keeps none.
fn text_of(content: &Value) -> String {
    content.as_array().into_iter().flatten().filter_map(|block| block["text"].as_str()).collect()
}

fn purpose(request: &ModelRequest) -> Option<&'static str> {
    if request.position.turn != 0 {
        return None;
    }
    let sent_by = |kinds: &[&str]| {
        request.messages.iter().any(|message| {
            message
                .message
                .source
                .as_ref()
                .and_then(|source| source["kind"].as_str())
                .is_some_and(|kind| kinds.contains(&kind))
        })
    };
    if sent_by(&["session-title", "dsh-session-title-llm"]) {
        Some("session-title")
    } else if sent_by(&["prompt-suggestion"]) {
        None
    } else {
        Some("compaction")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::{from_value, json, to_value};

    #[test]
    fn a_reason_given_as_text_ends_the_answer_as_usual() {
        let read = |reason: Value| {
            let chunk = from_value(json!({ "type": "finish", "reason": reason })).unwrap();
            loop_chunk(chunk).map(|chunk| to_value(chunk).unwrap()["reason"]["kind"].clone())
        };
        for (reason, kind) in [
            (json!("stop"), "stop"),
            (json!("length"), "stop"),
            (json!({ "kind": "tool-calls" }), "tool-calls"),
            (json!({ "kind": "max-tokens" }), "max-tokens"),
        ] {
            assert_eq!(read(reason).unwrap(), kind);
        }
        assert_eq!(read(json!({ "kind": "unheard-of" })).unwrap_err().code, "INVALID_MODEL_STREAM");
    }

    #[test]
    fn a_lowered_limit_reaches_the_agent_loop() {
        let chunk = from_value(json!({ "type": "finish", "reason": { "kind": "max-tokens", "maxTokens": 1_494 } })).unwrap();
        let Ok(StreamChunk::Finish { reason, .. }) = loop_chunk(chunk) else { panic!("no finish") };
        assert_eq!(reason, dsh_core_agent_loop::FinishReason::MaxTokens { max_tokens: Some(1_494) });
    }

    #[test]
    fn a_call_outside_the_runtime_lowers_its_output_limit_near_the_end_of_the_window() {
        let message = from_value(json!({ "role": "user", "content": [{ "type": "text", "text": "a".repeat(32_000) }] })).unwrap();
        let route = ModelRoute { provider: "nvidia-nim".into(), model: "m".into(), reasoning_effort: None, max_tokens: Some(4_000) };
        let request = ModelRequest {
            session_id: "s".into(),
            position: StepPosition { turn: 1, step: 1 },
            header: RequestHeader { config: route, adapter_defaults: None, tools: Vec::new() },
            messages: vec![ModelMessage { message, replay_state: None, tool_call_id: None, is_error: false }],
            tool_history: None,
        };
        assert_eq!(fitted_max_tokens(&request, Some(4_000), Some(10_000)), Some(1_494));
        assert_eq!(fitted_max_tokens(&request, Some(4_000), Some(100_000)), Some(4_000));
        assert_eq!(fitted_max_tokens(&request, Some(4_000), None), Some(4_000));
        assert_eq!(fitted_max_tokens(&request, None, Some(10_000)), None);
    }
}
