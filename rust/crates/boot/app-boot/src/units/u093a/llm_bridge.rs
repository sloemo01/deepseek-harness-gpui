//! Worker projection owner for the Host's model routes.
//!
//! Plugins reach providers through `ctx.llm`. Adapters a plugin registers live
//! in the worker; every other route belongs to a native adapter, and the
//! worker's `llm` projection asks here for its catalog, its model metadata and
//! its streams. Failures cross as `{ "failure": … }` with the provider facts of
//! the oracle's `LlmError`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::{JsHostServiceHandler, NodeJsBridge, within_worker_service_call};
use dsh_llm_llm::units::u085b::types::{GenerateOptions, LlmModelDiscoveryRequest, StreamChunk};
use dsh_llm_llm::units::u085c::{
    LLM_RUNTIME_SERVICE_KEY, LlmError, LlmRuntime, LlmStream, RuntimeSubscription, adapter_failure_chunk,
    replace_with_plugin_adapter,
};
use dsh_prelude::futures::StreamExt;
use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio;
use tokio_util::sync::CancellationToken;

const PREFIX: &str = "llm/";
/// Chunks already available travel together, up to this many per reply.
const STREAM_BATCH: usize = 64;

/// A model stream a plugin reads. Its own task reads the provider: a read the
/// plugin's call left unfinished could hold what the call's answer needs.
struct OpenStream {
    chunks: tokio::sync::Mutex<tokio::sync::mpsc::Receiver<StreamChunk>>,
    cancel: CancellationToken,
    reader: tokio::task::JoinHandle<()>,
}

impl OpenStream {
    fn new(mut source: LlmStream, cancel: CancellationToken) -> Self {
        let (sender, chunks) = tokio::sync::mpsc::channel(STREAM_BATCH);
        let signal = Some(cancel.clone());
        let reader = tokio::spawn(within_worker_service_call(async move {
            while let Some(chunk) = source.next().await {
                let chunk = chunk.unwrap_or_else(|error| adapter_failure_chunk(&error, &signal));
                if sender.send(chunk).await.is_err() {
                    break;
                }
            }
        }));
        Self { chunks: tokio::sync::Mutex::new(chunks), cancel, reader }
    }
}

impl Drop for OpenStream {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

/// Host-side owner of worker `llm` projection operations.
pub struct LlmBridgeHandler {
    services: WeakServices,
    bridge: Weak<NodeJsBridge>,
    streams: Mutex<HashMap<String, Arc<OpenStream>>>,
    topology: Mutex<Option<RuntimeSubscription>>,
    /// Routes whose adapter a plugin replaced.
    replaced: Mutex<Vec<String>>,
}

impl LlmBridgeHandler {
    pub fn new(services: WeakServices, bridge: Weak<NodeJsBridge>) -> Self {
        Self {
            services,
            bridge,
            streams: Mutex::default(),
            topology: Mutex::default(),
            replaced: Mutex::default(),
        }
    }

    /// Push the route list to the worker whenever the registered adapters
    /// change. One task reads and sends it, so the last list sent is the latest.
    fn follow_topology(&self, runtime: &LlmRuntime) {
        let mut topology = self.topology.lock().expect("llm topology poisoned");
        if topology.is_some() {
            return;
        }
        let bridge = self.bridge.clone();
        let followed = runtime.clone();
        let (subscription, mut updates) = topology_changes(runtime);
        tokio::spawn(async move {
            while updates.recv().await.is_some() {
                let Some(bridge) = bridge.upgrade() else { return };
                bridge.push_event("llm/routes", routes(&followed)).await;
            }
        });
        *topology = Some(subscription);
    }

    fn stream(&self, params: &Value) -> Result<Arc<OpenStream>, String> {
        self.streams
            .lock()
            .expect("llm streams poisoned")
            .get(text(params, "streamId")?)
            .cloned()
            .ok_or_else(|| "the model stream is closed".to_owned())
    }

    fn close_all(&self) {
        for (_, stream) in self.streams.lock().expect("llm streams poisoned").drain() {
            stream.cancel.cancel();
        }
    }

    async fn dispatch(&self, runtime: LlmRuntime, method: &str, params: Value) -> Result<Value, String> {
        match method {
            "routes" => {
                self.follow_topology(&runtime);
                Ok(json!({ "value": routes(&runtime) }))
            }
            "replaceRoute" => {
                let provider = text(&params, "provider")?;
                let bridge = self.bridge.upgrade().ok_or("the plugin process is gone")?;
                self.replaced.lock().expect("replaced llm routes poisoned").push(provider.to_owned());
                replace_with_plugin_adapter(&runtime, provider, text(&params, "callbackId")?, bridge);
                Ok(json!({ "value": null }))
            }
            // Both are asked for the adapter the Host has for the route: the
            // worker knows the ones plugins put around it.
            "listModels" => reply(runtime.with_own_adapters().list_models(text(&params, "provider")?).await),
            "resolveModel" => reply(
                runtime
                    .with_own_adapters()
                    .resolve_model_info(text(&params, "provider")?, text(&params, "model")?, None)
                    .await,
            ),
            "discoverModels" => {
                let request: LlmModelDiscoveryRequest =
                    serde_json::from_value(params["request"].clone())
                        .map_err(|error| format!("invalid model discovery request: {error}"))?;
                reply(runtime.discover_models(text(&params, "settingsNs")?, request, None).await)
            }
            "streamOpen" => {
                let mut options: GenerateOptions = serde_json::from_value(params["options"].clone())
                    .map_err(|error| format!("invalid model request: {error}"))?;
                let cancel = CancellationToken::new();
                options.signal = Some(cancel.clone());
                let id = text(&params, "streamId")?.to_owned();
                let source = if params["own"] == true {
                    runtime.with_own_adapters().stream_unobserved(options)
                } else {
                    runtime.stream(options)
                };
                let stream = OpenStream::new(source, cancel);
                self.streams
                    .lock()
                    .expect("llm streams poisoned")
                    .insert(id, Arc::new(stream));
                Ok(json!({ "value": null }))
            }
            "streamNext" => {
                let stream = self.stream(&params)?;
                let mut ready = Vec::new();
                let done = stream.chunks.lock().await.recv_many(&mut ready, STREAM_BATCH).await == 0;
                let chunks = serde_json::to_value(ready).map_err(|error| error.to_string())?;
                Ok(json!({ "value": { "chunks": chunks, "done": done } }))
            }
            "streamAbort" => {
                self.stream(&params)?.cancel.cancel();
                Ok(json!({ "value": null }))
            }
            "streamClose" => {
                let closed = self
                    .streams
                    .lock()
                    .expect("llm streams poisoned")
                    .remove(text(&params, "streamId")?);
                if let Some(stream) = closed {
                    stream.cancel.cancel();
                }
                Ok(json!({ "value": null }))
            }
            other => Err(format!("unknown llm operation {other}")),
        }
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for LlmBridgeHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        let runtime = self
            .services
            .get::<LlmRuntime>(LLM_RUNTIME_SERVICE_KEY)
            .ok_or("llm service is not available")?;
        self.dispatch((*runtime).clone(), method, params).await.map(Some)
    }

    fn worker_exited(&self) {
        self.close_all();
        let replaced = std::mem::take(&mut *self.replaced.lock().expect("replaced llm routes poisoned"));
        if let Some(runtime) = self.services.get::<LlmRuntime>(LLM_RUNTIME_SERVICE_KEY) {
            for provider in replaced {
                runtime.replace_adapter(&provider, None);
            }
        }
    }

    fn worker_suspended(&self) {
        self.close_all();
    }

    fn idle_pin(&self) -> Option<String> {
        let replaced = self.replaced.lock().expect("replaced llm routes poisoned").len();
        if replaced > 0 {
            return Some(format!("plugins answer for {replaced} model route(s) of the app"));
        }
        let open = self.streams.lock().expect("llm streams poisoned").len();
        (open > 0).then(|| format!("{open} plugin model stream(s) open"))
    }
}

fn topology_changes(runtime: &LlmRuntime) -> (RuntimeSubscription, tokio::sync::mpsc::Receiver<()>) {
    let (updated, updates) = tokio::sync::mpsc::channel(1);
    // An unread notification already requests the current route list.
    let subscription = runtime.on_adapters_updated(Arc::new(move || {
        let _ = updated.try_send(());
    }));
    (subscription, updates)
}

/// Every registered route in registration order, and the provider directory.
/// What the worker keeps of the registered adapters, for its synchronous readers.
pub(super) fn routes(runtime: &LlmRuntime) -> Value {
    json!({
        "providers": runtime.list_providers().into_iter().map(|provider| {
            json!({
                "retryPolicy": runtime.provider_retry_policy(&provider.id).ok(),
                "id": provider.id,
                "name": provider.name,
            })
        }).collect::<Vec<_>>(),
        "configurable": runtime.list_configurable_providers(),
    })
}

fn reply<T: serde::Serialize>(outcome: Result<T, LlmError>) -> Result<Value, String> {
    match outcome {
        Ok(value) => Ok(json!({ "value": value })),
        Err(error) => Ok(json!({ "failure": error.failure })),
    }
}

fn text<'a>(params: &'a Value, name: &str) -> Result<&'a str, String> {
    params[name]
        .as_str()
        .ok_or_else(|| format!("llm call is missing {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::{JsBridge, JsBridgeProvider, JsPluginSpec};
    use dsh_cordis::{Context, Plugin, Runtime};
    use dsh_llm_llm::units::u085b::types::{FinishReason, LlmModelInfo, LlmResolvedModelInfo};
    use dsh_llm_llm::units::u085c::{LlmAdapter, LlmServicePlugin};

    /// Answers with the last message's text, or never when asked to hang.
    struct Echo;

    #[dsh_prelude::async_trait]
    impl LlmAdapter for Echo {
        async fn list_models(&self, provider: &str) -> Result<Vec<LlmModelInfo>, LlmError> {
            Ok(vec![serde_json::from_value(json!({ "provider": provider, "id": "seer", "name": "Seer" })).unwrap()])
        }

        async fn resolve_model(
            &self,
            provider: &str,
            model: &str,
            _signal: Option<CancellationToken>,
        ) -> Result<LlmResolvedModelInfo, LlmError> {
            if model != "seer" {
                return Err(LlmError::new("no such model", "MODEL_NOT_FOUND"));
            }
            Ok(serde_json::from_value(json!({
                "provider": provider, "id": model, "name": "Seer", "inputModalities": ["text", "image"],
            }))
            .unwrap())
        }

        fn stream(&self, options: GenerateOptions) -> LlmStream {
            let messages = serde_json::to_value(&options.messages).unwrap();
            let text = messages[0]["content"][0]["text"].as_str().unwrap_or("").to_owned();
            let signal = options.signal.clone().expect("a bridged call can be cancelled");
            let first = StreamChunk::TextDelta { index: 0.0, text: text.clone() };
            dsh_prelude::futures::stream::once(async { Ok(first) })
                .chain(dsh_prelude::futures::stream::once(async move {
                    if text == "hang" {
                        signal.cancelled().await;
                        return Err(LlmError::new("stopped", "ABORTED"));
                    }
                    Ok(StreamChunk::Finish { reason: FinishReason::Stop, replay_state: None })
                }))
                .boxed()
        }
    }

    #[test]
    fn a_stalled_route_follower_only_needs_one_pending_refresh() {
        let llm = LlmRuntime::new();
        let (subscription, mut changes) = topology_changes(&llm);
        let native = llm.register_adapter(&["native".to_owned()], Arc::new(Echo)).unwrap();
        for n in 0..1000 {
            drop(llm.register_adapter(&[format!("temporary-{n}")], Arc::new(Echo)).unwrap());
        }
        let _latest = llm.register_adapter(&["latest".to_owned()], Arc::new(Echo)).unwrap();
        drop(native);
        assert_eq!(changes.len(), 1);
        changes.try_recv().unwrap();
        assert_eq!(routes(&llm)["providers"][0]["id"], "latest");

        // A change during delivery still schedules the next refresh.
        let _next = llm.register_adapter(&["next".to_owned()], Arc::new(Echo)).unwrap();
        changes.try_recv().unwrap();
        assert_eq!(routes(&llm)["providers"][1]["id"], "next");
        drop(subscription);
        assert!(matches!(changes.try_recv(), Err(tokio::sync::mpsc::error::TryRecvError::Disconnected)));
    }

    struct Mount(LlmRuntime, Arc<NodeJsBridge>);

    #[dsh_prelude::async_trait]
    impl Plugin for Mount {
        fn name(&self) -> &'static str {
            "mount-llm-bridge"
        }
        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            LlmServicePlugin::new(self.0.clone()).apply(ctx).await?;
            self.1.add_host_service_handler(Arc::new(LlmBridgeHandler::new(
                ctx.weak_services(),
                Arc::downgrade(&self.1),
            )));
            Ok(())
        }
    }

    const PLUGIN: &str = r#"
export const inject = ['llm'];
export async function apply(ctx) {
  const { llm } = ctx;
  const ask = (text, signal) => llm.stream({
    provider: 'native', model: 'seer', signal,
    messages: [{ id: 'm', role: 'user', content: [{ type: 'text', text }] }],
  });
  const collect = async (stream) => { const all = []; for await (const chunk of stream) all.push(chunk); return all; };
  let listened = 0;
  ctx.on('llm/stream', (_options, next) => { listened += 1; return next(); });
  const info = await llm.resolveModelInfo('native', 'seer');
  const prepared = await llm.prepareCall({ provider: 'native', model: 'seer' });
  const stop = new AbortController();
  const hanging = [];
  for await (const chunk of ask('hang', stop.signal)) { hanging.push(chunk.type); stop.abort(); }
  globalThis.__llmProbe = {
    providers: llm.listProviders(),
    models: (await llm.listModels('native')).map(({ id }) => id),
    modalities: info.inputModalities,
    unknownModel: await llm.resolveModelInfo('native', 'x').catch((error) => [error.name, error.code, error.message]),
    unknownProvider: await llm.resolveModelInfo('none', 'x').catch((error) => error.code),
    answer: await collect(ask('hi')),
    prepared: (await collect(prepared.stream({ ...prepared.config, messages: [{ id: 'm', role: 'user', content: [{ type: 'text', text: 'yo' }] }] }))).length,
    hanging,
    listened,
  };
}
"#;

    #[tokio::test]
    async fn plugins_read_and_call_the_hosts_model_routes() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("probe.mjs"), PLUGIN).unwrap();
        let llm = LlmRuntime::new();
        let _routes = llm.register_adapter(&["native".to_owned()], Arc::new(Echo)).unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        let mut cordis = Runtime::new();
        cordis.mount(&JsBridgeProvider::shared(bridge.clone())).await.unwrap();
        cordis.mount(&Mount(llm.clone(), bridge.clone())).await.unwrap();

        let mut scope = dsh_cordis::js_bridge::EvalScope::new();
        scope.service_names.push("llm".into());
        let spec = JsPluginSpec::new("probe", "./probe.mjs")
            .with_base_url(directory.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();

        let seen = bridge.eval_expression("globalThis.__llmProbe", &scope).await.unwrap().into_json();
        assert_eq!(
            seen,
            json!({
                "providers": [{ "id": "native", "name": "native" }],
                "models": ["seer"],
                "modalities": ["text", "image"],
                "unknownModel": ["LlmError", "MODEL_NOT_FOUND", "no such model"],
                "unknownProvider": "NO_ADAPTER",
                "answer": [
                    { "type": "text-delta", "index": 0, "text": "hi" },
                    { "type": "finish", "reason": { "kind": "stop" } },
                ],
                "prepared": 2,
                "hanging": ["text-delta", "finish"],
                // One listener pass for each of the three calls.
                "listened": 3,
            })
        );

        // A route the Host adds later reaches the worker.
        let _later = llm.register_adapter(&["later".to_owned()], Arc::new(Echo)).unwrap();
        let ids = "llm.listProviders().map(({ id }) => id).join()";
        for _ in 0..100 {
            if bridge.eval_expression(ids, &scope).await.unwrap().into_json() == "native,later" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(bridge.eval_expression(ids, &scope).await.unwrap().into_json(), "native,later");
        cordis.shutdown().await;
    }

    const WRAPPER: &str = r#"
export const inject = ['llm'];
export async function apply(ctx) {
  const { llm } = ctx;
  let listened = 0;
  ctx.on('llm/stream', (_options, next) => { listened += 1; return next(); });
  const wrap = (route, more = {}) => {
    const registration = llm.adapters.get(route), inner = registration.adapter;
    llm.adapters.set(route, { ...registration, adapter: {
      ...inner,
      async resolveModel(...args) { return { ...await inner.resolveModel(...args), name: `Wise ${route}` }; },
      ...more,
    } });
  };
  globalThis.__wrap = () => {
    wrap('native');
    wrap('louder', { async prepareCall(...args) {
      const call = await llm.registration('native').adapter.prepareCall('native', args[1]);
      return { model: { ...call.model, provider: 'louder' }, async* stream(options) {
        for await (const chunk of call.stream({ ...options, provider: 'native' })) yield chunk.type === 'text-delta' ? { ...chunk, text: chunk.text.toUpperCase() } : chunk;
      } };
    } });
    return [...llm.adapters.keys()].join();
  };
  globalThis.__listened = () => listened;
}
"#;

    /// `ctx.llm.adapters.set(…)`: the Host's own readers and calls get what the
    /// plugin's adapter answers, and its own adapter again after the worker.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_adapter_a_plugin_exchanges_serves_the_host() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("wrapper.mjs"), WRAPPER).unwrap();
        let llm = LlmRuntime::new();
        let _routes = llm.register_adapter(&["native".to_owned(), "louder".to_owned()], Arc::new(Echo)).unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        let mut cordis = Runtime::new();
        cordis.mount(&JsBridgeProvider::shared(bridge.clone())).await.unwrap();
        cordis.mount(&Mount(llm.clone(), bridge.clone())).await.unwrap();
        let mut scope = dsh_cordis::js_bridge::EvalScope::new();
        scope.service_names.push("llm".into());
        let spec = JsPluginSpec::new("wrapper", "./wrapper.mjs")
            .with_base_url(directory.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        let name = async |route: &str| llm.resolve_model_info(route, "seer", None).await.unwrap().name;
        let say = async |route: &str| {
            let options = serde_json::from_value(json!({
                "provider": route, "model": "seer",
                "messages": [{ "id": "m", "role": "user", "content": [{ "type": "text", "text": "hi" }] }],
            }))
            .unwrap();
            let mut text = String::new();
            let mut stream = llm.stream(options);
            while let Some(chunk) = stream.next().await {
                match chunk.unwrap() {
                    StreamChunk::TextDelta { text: more, .. } => text += &more,
                    StreamChunk::Finish { reason, .. } => assert_eq!(reason, FinishReason::Stop),
                    other => panic!("{other:?}"),
                }
            }
            text
        };
        assert_eq!((name("native").await, say("louder").await), ("Seer".into(), "hi".into()));

        let routes = bridge.eval_expression("globalThis.__wrap()", &scope).await.unwrap().into_json();
        assert_eq!(routes, "native,louder");
        for _ in 0..100 {
            if name("louder").await != "Seer" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!((name("native").await, name("louder").await), ("Wise native".into(), "Wise louder".into()));
        let before = bridge.eval_expression("globalThis.__listened()", &scope).await.unwrap().into_json();
        assert_eq!((say("native").await, say("louder").await), ("hi".into(), "HI".into()));
        let after = bridge.eval_expression("globalThis.__listened()", &scope).await.unwrap().into_json();
        assert_eq!(after.as_u64().unwrap() - before.as_u64().unwrap(), 2, "one pass of the listeners a call");
        let own = bridge.eval_expression(
            "llm.resolveModelInfo('native', 'seer').then(({ name }) => name)", &scope).await.unwrap().into_json();
        assert_eq!(own, "Wise native", "for plugins too");
        assert!(bridge.suspend_if_idle(&|_| Ok(())).await.unwrap_err().contains("model route"));

        bridge.shutdown().await.unwrap();
        assert_eq!((name("native").await, say("louder").await), ("Seer".into(), "hi".into()));
        cordis.shutdown().await;
    }

    /// Streams numbered pieces; every read is a worker call, as the reads of
    /// native providers are while a plugin listens to `llm/stream`.
    struct ReadsThroughWorker(Arc<NodeJsBridge>);

    const PIECES: usize = 400;

    #[dsh_prelude::async_trait]
    impl LlmAdapter for ReadsThroughWorker {
        fn stream(&self, _options: GenerateOptions) -> LlmStream {
            let bridge = self.0.clone();
            dsh_prelude::futures::stream::unfold(0, move |piece| {
                let bridge = bridge.clone();
                async move {
                    if piece > PIECES {
                        return None;
                    }
                    let scope = dsh_cordis::js_bridge::EvalScope::new();
                    bridge.eval_expression("1", &scope).await.unwrap();
                    let chunk = if piece == PIECES {
                        StreamChunk::Finish { reason: FinishReason::Stop, replay_state: None }
                    } else {
                        StreamChunk::TextDelta { index: 0.0, text: piece.to_string() }
                    };
                    Some((Ok(chunk), piece + 1))
                }
            })
            .boxed()
        }
    }

    const READER: &str = r#"
export const inject = ['llm'];
export function apply({ llm }) {
  globalThis.__readAll = async () => {
    const all = [];
    const messages = [{ id: 'm', role: 'user', content: [{ type: 'text', text: 'go' }] }];
    for await (const chunk of llm.stream({ provider: 'native', model: 'seer', messages })) all.push(chunk.text);
    return all;
  };
}
"#;

    /// A plugin reads a reply whose own reads go through the worker, while
    /// large events keep the worker's input busy. Looking ahead for a further
    /// piece must not leave a read that holds up the answer.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_reply_read_through_the_worker_reaches_a_plugin_whole() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("reader.mjs"), READER).unwrap();
        let llm = LlmRuntime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        let _routes = llm
            .register_adapter(&["native".to_owned()], Arc::new(ReadsThroughWorker(bridge.clone())))
            .unwrap();
        let mut cordis = Runtime::new();
        cordis.mount(&JsBridgeProvider::shared(bridge.clone())).await.unwrap();
        cordis.mount(&Mount(llm, bridge.clone())).await.unwrap();
        let mut scope = dsh_cordis::js_bridge::EvalScope::new();
        scope.service_names.push("llm".into());
        let spec = JsPluginSpec::new("reader", "./reader.mjs")
            .with_base_url(directory.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();

        let busy = tokio::spawn({
            let bridge = bridge.clone();
            async move {
                let args = json!({ "name": "test/none", "filler": "x".repeat(300_000) });
                loop {
                    bridge.push_event("host/event", args.clone()).await;
                    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
                }
            }
        });
        let read = bridge.eval_expression("globalThis.__readAll()", &scope);
        let read = tokio::time::timeout(std::time::Duration::from_secs(30), read).await;
        busy.abort();
        let read = read.expect("the reply stopped on its way").unwrap().into_json();
        let mut expected: Vec<Value> = (0..PIECES).map(|piece| json!(piece.to_string())).collect();
        expected.push(Value::Null);
        assert_eq!(read, Value::Array(expected));
        cordis.shutdown().await;
    }
}
