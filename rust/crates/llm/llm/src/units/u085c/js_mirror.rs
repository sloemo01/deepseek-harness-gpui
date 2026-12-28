//! Native mirror for LLM adapters owned by JavaScript plugin activations.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use async_stream::stream;
use async_trait::async_trait;
use dsh_cordis::js_bridge::{
    JsBridge, JsLlmAdapterCapture, JsLlmDirectoryCapture, JsLlmMirror, JsLlmTopologyHandler,
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::units::u085b::retry_policy::ResolvedRetryPolicy;
use crate::units::u085b::types::*;

use super::error::LlmError;
use super::runtime::{
    AdapterRegistrationHandle, BoxFutureSend, DispatchFn, LlmAdapter, LlmRuntime, LlmStream,
    PreparedAdapterCall,
};

struct AdapterEntry {
    handle: AdapterRegistrationHandle,
    adapter: Arc<JsRemoteLlmAdapter>,
}

struct SharedMirrorState {
    runtime: LlmRuntime,
    adapters: Mutex<HashMap<String, AdapterEntry>>,
}

pub struct JsLlmRuntimeMirror {
    shared: Arc<SharedMirrorState>,
}

impl JsLlmRuntimeMirror {
    pub fn new(runtime: LlmRuntime) -> Self {
        Self {
            shared: Arc::new(SharedMirrorState {
                runtime,
                adapters: Mutex::new(HashMap::new()),
            }),
        }
    }
}

fn parse_retry_policies(
    capture: &JsLlmAdapterCapture,
) -> Result<BTreeMap<String, ResolvedRetryPolicy>, String> {
    let mut retry_policies = BTreeMap::new();
    for (provider, value) in &capture.retry_policies {
        let policy: ResolvedRetryPolicy = serde_json::from_value(value.clone())
            .map_err(|err| format!("invalid captured retry policy for {provider}: {err}"))?;
        retry_policies.insert(provider.clone(), policy);
    }
    Ok(retry_policies)
}

impl JsLlmTopologyHandler for SharedMirrorState {
    fn replace_adapter(&self, capture: &JsLlmAdapterCapture) -> Result<(), String> {
        let retry_policies = parse_retry_policies(capture)?;
        let mut adapters = self.adapters.lock().expect("js llm adapters poisoned");
        let entry = adapters
            .get_mut(&capture.callback_id)
            .ok_or_else(|| format!("unknown mirrored llm adapter {}", capture.callback_id))?;
        entry
            .handle
            .replace(&capture.providers)
            .map_err(|err| err.to_string())?;
        *entry
            .adapter
            .provider_names
            .lock()
            .expect("js llm adapter metadata poisoned") = capture.provider_names.clone();
        *entry
            .adapter
            .retry_policies
            .lock()
            .expect("js llm adapter metadata poisoned") = retry_policies;
        Ok(())
    }

    fn dispose_adapter(&self, callback_id: &str) -> Result<(), String> {
        let entry = self
            .adapters
            .lock()
            .expect("js llm adapters poisoned")
            .remove(callback_id)
            .ok_or_else(|| format!("unknown mirrored llm adapter {callback_id}"))?;
        entry.handle.dispose();
        Ok(())
    }

    fn worker_exited(&self) {
        let ended = std::mem::take(&mut *self.adapters.lock().expect("js llm adapters poisoned"));
        for entry in ended.into_values() {
            entry.handle.dispose();
        }
    }
}

impl JsLlmMirror for JsLlmRuntimeMirror {
    fn mirror_adapter(
        &self,
        capture: &JsLlmAdapterCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<(), String> {
        let retry_policies = parse_retry_policies(capture)?;
        let adapter = Arc::new(JsRemoteLlmAdapter {
            callback_id: capture.callback_id.clone(),
            provider_names: Mutex::new(capture.provider_names.clone()),
            retry_policies: Mutex::new(retry_policies),
            bridge: bridge.clone(),
        });
        let handle = self
            .shared
            .runtime
            .register_adapter(&capture.providers, adapter.clone())
            .map_err(|err| err.to_string())?;
        self.shared
            .adapters
            .lock()
            .expect("js llm adapters poisoned")
            .insert(
                capture.callback_id.clone(),
                AdapterEntry { handle, adapter },
            );
        bridge.set_llm_topology_handler(Some(self.shared.clone()));
        Ok(())
    }

    fn mirror_directory(
        &self,
        capture: &JsLlmDirectoryCapture,
        _bridge: Arc<dyn JsBridge>,
    ) -> Result<Box<dyn FnOnce() + Send>, String> {
        let mut entries = Vec::with_capacity(capture.entries.len());
        for value in &capture.entries {
            entries.push(
                serde_json::from_value::<LlmConfigurableProvider>(value.clone())
                    .map_err(|err| format!("invalid captured configurable provider: {err}"))?,
            );
        }
        let handle = self
            .shared
            .runtime
            .register_configurable_providers(&entries)
            .map_err(|err| err.to_string())?;
        Ok(Box::new(move || handle.dispose()))
    }
}

struct JsRemoteLlmAdapter {
    callback_id: String,
    provider_names: Mutex<BTreeMap<String, String>>,
    retry_policies: Mutex<BTreeMap<String, ResolvedRetryPolicy>>,
    bridge: Arc<dyn JsBridge>,
}

fn mirror_abort_error() -> LlmError {
    LlmError::new("LLM request aborted", "ABORTED")
}

/// Invoke the process boundary with caller cancellation as a first-class race.
/// Dropping the invocation future releases the local wait immediately; stream
/// close remains owned by `StreamCloseGuard`, so no remote stream state is
/// retained by this adapter after cancellation.
async fn invoke_cancellable(
    bridge: &Arc<dyn JsBridge>,
    callback_id: &str,
    operation: &str,
    payload: Value,
    signal: Option<CancellationToken>,
) -> Result<Value, LlmError> {
    let invocation = bridge.invoke_llm_adapter(callback_id, operation, payload);
    let outcome = match signal {
        Some(signal) => {
            tokio::select! {
                outcome = invocation => Ok(outcome),
                _ = signal.cancelled() => Err(mirror_abort_error()),
            }
        }
        None => Ok(invocation.await),
    };
    match outcome {
        Err(error) => Err(error),
        Ok(Ok(mut value)) => LlmError::from_worker(&mut value).map_or(Ok(value), Err),
        Ok(Err(err)) => Err(LlmError::new(err.to_string(), "TRANSPORT")),
    }
}

impl JsRemoteLlmAdapter {
    async fn invoke(&self, operation: &str, payload: Value) -> Result<Value, LlmError> {
        invoke_cancellable(&self.bridge, &self.callback_id, operation, payload, None).await
    }
}

/// Answer for `provider` with the adapter a plugin set for it in the registry.
pub fn replace_with_plugin_adapter(
    runtime: &LlmRuntime,
    provider: &str,
    callback_id: &str,
    bridge: Arc<dyn JsBridge>,
) {
    let adapter = PluginReplacement {
        provider: provider.to_owned(),
        own: runtime.with_own_adapters(),
        plugin: Arc::new(JsRemoteLlmAdapter {
            callback_id: callback_id.to_owned(),
            provider_names: Mutex::default(),
            retry_policies: Mutex::default(),
            bridge,
        }),
    };
    runtime.replace_adapter(provider, Some(Arc::new(adapter)));
}

/// A plugin's adapter around the one registered for a route. The plugin
/// answers for the models; a stream it left as it was stays in this process.
struct PluginReplacement {
    provider: String,
    own: LlmRuntime,
    plugin: Arc<JsRemoteLlmAdapter>,
}

#[async_trait]
impl LlmAdapter for PluginReplacement {
    fn call_retry_policy(&self) -> Option<ResolvedRetryPolicy> {
        self.own.adapter(&self.provider).ok()?.call_retry_policy()
    }

    fn image_request_pricing(&self, provider: &str, model: &str) -> Option<Arc<dyn LlmImageRequestPricing>> {
        self.own.adapter(provider).ok()?.image_request_pricing(provider, model)
    }

    fn image_request_target(&self, provider: &str, model: &str, image: &ImageAttachmentRef) -> ImageRequestTarget {
        match self.own.adapter(provider) {
            Ok(own) => own.image_request_target(provider, model, image),
            Err(_) => self.plugin.image_request_target(provider, model, image),
        }
    }

    async fn list_models(&self, provider: &str) -> Result<Vec<LlmModelInfo>, LlmError> {
        self.plugin.list_models(provider).await
    }

    fn configured_models(&self, provider: &str) -> Result<Vec<LlmModelInfo>, LlmError> {
        self.own.adapter(provider)?.configured_models(provider)
    }

    async fn resolve_model(
        &self,
        provider: &str,
        model: &str,
        signal: Option<CancellationToken>,
    ) -> Result<LlmResolvedModelInfo, LlmError> {
        self.plugin.resolve_model(provider, model, signal).await
    }

    fn stream(&self, options: GenerateOptions) -> LlmStream {
        self.plugin.stream(options)
    }

    fn prepare_call(
        self: Arc<Self>,
        provider: String,
        model: String,
        signal: Option<CancellationToken>,
    ) -> BoxFutureSend<Result<PreparedAdapterCall, LlmError>> {
        Box::pin(async move {
            let answer = invoke_cancellable(
                &self.plugin.bridge,
                &self.plugin.callback_id,
                "prepareCall",
                json!({ "provider": provider, "model": model }),
                signal.clone(),
            )
            .await?;
            let resolved = resolved_model(&answer)?;
            let dispatch: DispatchFn = if answer["own"] == true {
                let plugin = self.plugin.clone();
                Arc::new(move |options| plugin.stream(options))
            } else {
                self.own.adapter(&provider)?.prepare_call(provider, model, signal).await?.dispatch
            };
            Ok(PreparedAdapterCall { model: resolved, dispatch })
        })
    }
}

fn resolved_model(answer: &Value) -> Result<LlmResolvedModelInfo, LlmError> {
    serde_json::from_value(answer.get("model").cloned().unwrap_or(Value::Null)).map_err(|err| {
        LlmError::new(
            format!("invalid remote llm resolveModel response: {err}"),
            "MALFORMED_RESPONSE",
        )
    })
}

struct StreamCloseGuard {
    bridge: Arc<dyn JsBridge>,
    callback_id: String,
    stream_id: String,
}

impl Drop for StreamCloseGuard {
    fn drop(&mut self) {
        let bridge = self.bridge.clone();
        let callback_id = self.callback_id.clone();
        let stream_id = self.stream_id.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let _ = bridge
                    .invoke_llm_adapter(
                        &callback_id,
                        "streamClose",
                        json!({ "streamId": stream_id }),
                    )
                    .await;
            });
        }
    }
}

#[async_trait]
impl LlmAdapter for JsRemoteLlmAdapter {
    fn provider_info(&self, provider: &str) -> LlmProviderInfo {
        LlmProviderInfo {
            id: provider.to_owned(),
            name: self
                .provider_names
                .lock()
                .expect("js llm adapter metadata poisoned")
                .get(provider)
                .cloned()
                .unwrap_or_else(|| provider.to_owned()),
        }
    }

    fn provider_retry_policy(&self, provider: &str) -> Option<ResolvedRetryPolicy> {
        self.retry_policies
            .lock()
            .expect("js llm adapter metadata poisoned")
            .get(provider)
            .cloned()
    }

    async fn list_models(&self, provider: &str) -> Result<Vec<LlmModelInfo>, LlmError> {
        let value = self
            .invoke("listModels", json!({ "provider": provider }))
            .await?;
        serde_json::from_value(value.get("models").cloned().unwrap_or(Value::Null)).map_err(|err| {
            LlmError::new(
                format!("invalid remote llm listModels response: {err}"),
                "MALFORMED_RESPONSE",
            )
        })
    }

    async fn resolve_model(
        &self,
        provider: &str,
        model: &str,
        signal: Option<CancellationToken>,
    ) -> Result<LlmResolvedModelInfo, LlmError> {
        let value = invoke_cancellable(
            &self.bridge,
            &self.callback_id,
            "resolveModel",
            json!({ "provider": provider, "model": model }),
            signal,
        )
        .await?;
        resolved_model(&value)
    }

    fn stream(&self, options: GenerateOptions) -> LlmStream {
        let bridge = self.bridge.clone();
        let callback_id = self.callback_id.clone();
        Box::pin(stream! {
            let signal = options.signal.clone();
            let started = match invoke_cancellable(
                &bridge,
                &callback_id,
                "streamStart",
                json!({
                    "options": options,
                    "scopeId": super::model_fetch::current_scope_id(),
                }),
                signal.clone(),
            )
            .await
            {
                Ok(value) => value,
                Err(err) => {
                    yield Err(err);
                    return;
                }
            };
            let Some(stream_id) = started.get("streamId").and_then(Value::as_str).map(str::to_owned) else {
                yield Err(LlmError::new(
                    "invalid remote llm streamStart response: missing streamId",
                    "MALFORMED_RESPONSE",
                ));
                return;
            };
            let guard = StreamCloseGuard {
                bridge: bridge.clone(),
                callback_id: callback_id.clone(),
                stream_id: stream_id.clone(),
            };
            loop {
                let next = match invoke_cancellable(
                    &bridge,
                    &callback_id,
                    "streamNext",
                    json!({ "streamId": stream_id }),
                    signal.clone(),
                )
                .await
                {
                    Ok(value) => value,
                    Err(err) => {
                        yield Err(err);
                        break;
                    }
                };
                if next.get("done").and_then(Value::as_bool).unwrap_or(false) {
                    break;
                }
                match serde_json::from_value::<StreamChunk>(next.get("chunk").cloned().unwrap_or(Value::Null)) {
                    Ok(chunk) => yield Ok(chunk),
                    Err(err) => {
                        yield Err(LlmError::new(
                            format!("invalid remote llm stream chunk: {err}"),
                            "MALFORMED_RESPONSE",
                        ));
                        break;
                    }
                }
            }
            drop(guard);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u085b::types::FinishReason;
    use dsh_cordis::js_bridge::{JsBridgePlugin, JsBridgeProvider, JsPluginSpec, NodeJsBridge};
    use dsh_cordis::{Plugin, Runtime};
    use futures::StreamExt;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct MountLlm {
        runtime: LlmRuntime,
    }

    #[async_trait]
    impl Plugin for MountLlm {
        fn name(&self) -> &'static str {
            "mount-llm"
        }

        async fn apply(&self, ctx: &dsh_cordis::Context) -> anyhow::Result<()> {
            super::super::runtime::LlmServicePlugin::new(self.runtime.clone())
                .apply(ctx)
                .await
        }
    }

    #[tokio::test]
    async fn js_adapter_streams_inside_llm_stream_listeners() {
        let dir = std::env::temp_dir().join(format!("dsh-js-llm-listener-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("plugin.mjs"),
            r#"import { AsyncLocalStorage } from 'node:async_hooks'
export const name = 'js-llm-listener'
export const inject = ['llm']
const als = new AsyncLocalStorage()
export function apply(ctx) {
  ctx.on('llm/stream', (options, next) => {
    const inner = next()[Symbol.asyncIterator]()
    return { [Symbol.asyncIterator]() { return {
      next: () => als.run(options.sessionId, () => inner.next()),
      return: (value) => inner.return?.(value) ?? { done: true, value },
    } } }
  })
  ctx.llm.registerAdapter(['js-scoped'], {
    providerInfo(provider) { return { id: provider, name: 'Scoped' } },
    providerRetryPolicy() { return undefined },
    async listModels(provider) { return [{ provider, id: 'm', name: 'M' }] },
    async resolveModel(provider, model) {
      return { provider, id: model, name: 'M', inputModalities: ['text'], context: { contextWindow: 128 } }
    },
    async *stream() {
      yield { type: 'text-delta', index: 0, text: String(als.getStore()) }
    },
  })
}
"#,
        )
        .unwrap();
        let mut cordis = Runtime::new();
        cordis
            .mount(&JsBridgeProvider::shared(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        let llm = LlmRuntime::new();
        cordis.mount(&MountLlm { runtime: llm.clone() }).await.unwrap();
        cordis
            .mount(&JsBridgePlugin::new(JsPluginSpec {
                id: "js-llm-listener".into(),
                specifier: "./plugin.mjs".into(),
                base_url: Some(dir.to_string_lossy().into_owned()),
                config: Value::Null,
                inject: vec!["llm".into()],
                disabled: None,
                keep_failed: false,
            }))
            .await
            .unwrap();
        let mut stream = llm.stream(GenerateOptions {
            provider: "js-scoped".into(),
            model: "m".into(),
            reasoning_effort: None,
            messages: Vec::new(),
            system: None,
            tools: None,
            tool_history: None,
            temperature: None,
            max_tokens: None,
            stop: None,
            signal: None,
            session_id: Some("s-9".into()),
            purpose: None,
        });
        match stream.next().await {
            Some(Ok(StreamChunk::TextDelta { text, .. })) => assert_eq!(text, "s-9"),
            other => panic!("unexpected chunk {other:?}"),
        }
        drop(stream);
        cordis.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Gives the test a context to mount rows under, as the loader does.
    struct TakeContext(std::sync::OnceLock<dsh_cordis::Context>);

    #[async_trait]
    impl Plugin for TakeContext {
        fn name(&self) -> &'static str {
            "take-context"
        }

        async fn apply(&self, ctx: &dsh_cordis::Context) -> anyhow::Result<()> {
            let _ = self.0.set(ctx.clone());
            Ok(())
        }
    }

    /// What a plugin offered is free again once it is unloaded, and once the
    /// worker it ran in has ended.
    #[tokio::test]
    async fn js_providers_leave_with_their_plugin_and_its_worker() {
        let dir = std::env::temp_dir().join(format!("dsh-js-llm-leave-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("plugin.mjs"),
            r#"export const name = 'js-llm-leave'
export const inject = ['llm']
export function apply(ctx, config) {
  ctx.llm.registerConfigurableProviders([{ provider: 'js-own', displayName: 'Own', settingsNs: 'own', settingsPath: ['own'] }])
  ctx.llm.registerAdapter(['js-own'], {
    providerInfo(provider) { return { id: provider, name: 'Own' } },
    providerRetryPolicy() { return undefined },
    async listModels() { return [] },
    async resolveModel(provider, model) { return { provider, id: model, name: 'M' } },
    async *stream() {},
  })
  if (config?.crash) setTimeout(() => { throw new Error('test crash') }, 200)
}
"#,
        )
        .unwrap();
        let mut cordis = Runtime::new();
        cordis
            .mount(&JsBridgeProvider::shared(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        let llm = LlmRuntime::new();
        cordis.mount(&MountLlm { runtime: llm.clone() }).await.unwrap();
        let root = TakeContext(Default::default());
        cordis.mount(&root).await.unwrap();
        let context = root.0.into_inner().unwrap();
        let offered = || (llm.list_providers().len(), llm.list_configurable_providers().len());
        for crash in [false, true, false] {
            let mut row = context.child_runtime();
            row.mount(&JsBridgePlugin::new(JsPluginSpec {
                id: "js-llm-leave".into(),
                specifier: "./plugin.mjs".into(),
                base_url: Some(dir.to_string_lossy().into_owned()),
                config: serde_json::json!({ "crash": crash }),
                inject: vec!["llm".into()],
                disabled: None,
                keep_failed: false,
            }))
            .await
            .unwrap();
            assert_eq!(offered(), (1, 1));
            if crash {
                for _ in 0..500 {
                    if offered().0 == 0 {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                assert_eq!(offered().0, 0, "the ended worker cannot remove its adapter");
            }
            row.shutdown().await;
            assert_eq!(offered(), (0, 0));
        }
        cordis.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn js_adapter_mirrors_into_native_runtime_and_streams() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("dsh-js-llm-mirror-{stamp}.mjs"));
        let mut file = std::fs::File::create(&path).unwrap();
        write!(
            file,
            r#"export const name = 'js-llm-test'
export const inject = ['llm']
export function apply(ctx) {{
  globalThis.__jsLlmTestHandle = ctx.llm.registerAdapter(['js-test'], {{
    providerInfo(provider) {{ return {{ id: provider, name: 'JS Test' }} }},
    providerRetryPolicy() {{ return undefined }},
    async listModels(provider) {{ return [{{ provider, id: 'echo', name: 'Echo' }}] }},
    async resolveModel(provider, model) {{
      return {{ provider, id: model, name: 'Echo', inputModalities: ['text'], context: {{ contextWindow: 128 }} }}
    }},
    async *stream(options) {{
      if (options.model === 'pending') {{
        try {{
          yield {{ type: 'text-delta', index: 0, text: 'pending' }}
          await new Promise((resolve, reject) => {{
            options.signal.addEventListener('abort', () => reject(new Error('aborted')), {{ once: true }})
          }})
        }} finally {{
          globalThis.__jsLlmClosed = (globalThis.__jsLlmClosed ?? 0) + 1
        }}
      }} else {{
        yield {{ type: 'text-delta', index: 0, text: 'hi' }}
        yield {{ type: 'finish', reason: {{ kind: 'stop' }} }}
      }}
    }},
  }})
}}
"#
        )
        .unwrap();
        drop(file);

        let mut cordis = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        cordis
            .mount(&JsBridgeProvider::shared(bridge.clone()))
            .await
            .unwrap();
        let llm = LlmRuntime::new();
        cordis
            .mount(&MountLlm {
                runtime: llm.clone(),
            })
            .await
            .unwrap();
        cordis
            .mount(&JsBridgePlugin::new(JsPluginSpec {
                id: "js-llm-test".into(),
                specifier: path.to_string_lossy().into_owned(),
                base_url: None,
                config: Value::Null,
                inject: vec!["llm".into()],
                disabled: None,
                keep_failed: false,
            }))
            .await
            .unwrap();

        assert!(
            llm.list_providers()
                .iter()
                .any(|provider| provider.id == "js-test")
        );
        bridge
            .eval_expression(
                "globalThis.__jsLlmTestHandle.replace(['js-test-replaced'])",
                &dsh_cordis::js_bridge::EvalScope::default(),
            )
            .await
            .unwrap();
        for _ in 0..100 {
            if llm
                .list_providers()
                .iter()
                .any(|provider| provider.id == "js-test-replaced")
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(
            llm.list_providers()
                .iter()
                .any(|provider| provider.id == "js-test-replaced")
        );
        assert!(
            !llm.list_providers()
                .iter()
                .any(|provider| provider.id == "js-test")
        );
        let mut stream = llm.stream(GenerateOptions {
            provider: "js-test-replaced".into(),
            model: "echo".into(),
            reasoning_effort: None,
            messages: Vec::new(),
            system: None,
            tools: None,
            tool_history: None,
            temperature: None,
            max_tokens: None,
            stop: None,
            signal: None,
            session_id: None,
            purpose: None,
        });
        let mut text = String::new();
        let mut finished = false;
        while let Some(item) = stream.next().await {
            match item.unwrap() {
                StreamChunk::TextDelta { text: delta, .. } => text.push_str(&delta),
                StreamChunk::Finish { .. } => finished = true,
                _ => {}
            }
        }
        assert_eq!(text, "hi");
        assert!(finished);

        let cancellation = CancellationToken::new();
        let mut pending = llm.stream(GenerateOptions {
            provider: "js-test-replaced".into(),
            model: "pending".into(),
            reasoning_effort: None,
            messages: Vec::new(),
            system: None,
            tools: None,
            tool_history: None,
            temperature: None,
            max_tokens: None,
            stop: None,
            signal: Some(cancellation.clone()),
            session_id: None,
            purpose: None,
        });
        assert!(matches!(
            pending.next().await.map(Result::unwrap),
            Some(StreamChunk::TextDelta { .. })
        ));
        cancellation.cancel();
        let mut aborted = false;
        while let Some(item) = pending.next().await {
            if let StreamChunk::Finish {
                reason: FinishReason::Aborted { failure },
                ..
            } = item.unwrap()
            {
                assert_eq!(failure.code, "ABORTED");
                aborted = true;
            }
        }
        assert!(aborted);
        drop(pending);
        for _ in 0..100 {
            let closed = bridge
                .eval_expression(
                    "globalThis.__jsLlmClosed ?? 0",
                    &dsh_cordis::js_bridge::EvalScope::default(),
                )
                .await
                .unwrap();
            if matches!(
                closed,
                dsh_cordis::js_bridge::EvalValue::Value(Value::Number(ref count))
                    if count.as_u64() == Some(1)
            ) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let closed = bridge
            .eval_expression(
                "globalThis.__jsLlmClosed ?? 0",
                &dsh_cordis::js_bridge::EvalScope::default(),
            )
            .await
            .unwrap();
        assert!(matches!(
            closed,
            dsh_cordis::js_bridge::EvalValue::Value(Value::Number(ref count))
                if count.as_u64() == Some(1)
        ));
        bridge.shutdown().await.unwrap();
        let _ = std::fs::remove_file(path);
    }
}
