//! Native model calls seen by JS `llm/stream` listeners.
//!
//! The oracle runs every model call inside the `llm/stream` waterfall and its
//! providers send HTTP through `globalThis.fetch`. A plugin listener can look
//! at the request, replace or rewrite the reply's chunks, and scope a fetch
//! interceptor around the call (billion-context does).
//!
//! [`JsModelFetchInterceptor`] asks the worker before each call. Unless a
//! listener wrapped the reply, the call stays native. Otherwise the reply's
//! chunks go through the listeners, and [`send_model_request`] has the worker's
//! `fetch` perform the provider's HTTP within them.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsBridge, JsCompatFacade, within_worker_service_call};
use dsh_prelude::tracing;
use futures::StreamExt;
use serde_json::{Value, json};

use super::error::LlmError;
use super::runtime::{LlmStream, LlmStreamInterceptor, StreamNext, adapter_failure_chunk};
use crate::units::u085b::types::{GenerateOptions, StreamChunk};

/// The event whose listeners see model calls.
const LLM_STREAM: &str = "llm/stream";
/// Most chunks one message to the listeners carries.
const FEED_BATCH: usize = 64;

/// One model call that JS `llm/stream` listeners were told of.
struct ModelFetchScope {
    bridge: Arc<dyn JsBridge>,
    scope_id: String,
    /// The reply came to its end; a call dropped before that was cancelled.
    finished: AtomicBool,
}

impl ModelFetchScope {
    async fn invoke(&self, operation: &str, mut payload: Value) -> Result<Value, LlmError> {
        payload["scopeId"] = self.scope_id.as_str().into();
        self.bridge
            .invoke_model_fetch(operation, payload)
            .await
            .map_err(|error| LlmError::new(error.to_string(), "TRANSPORT"))
    }
}

impl Drop for ModelFetchScope {
    fn drop(&mut self) {
        let bridge = self.bridge.clone();
        let closed = json!({
            "scopeId": self.scope_id,
            "cancelled": !self.finished.load(Ordering::Acquire),
        });
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                if let Err(error) = bridge.invoke_model_fetch("close", closed).await {
                    tracing::debug!(%error, "model fetch scope close failed");
                }
            });
        }
    }
}

tokio::task_local! {
    static MODEL_FETCH_SCOPE: Arc<ModelFetchScope>;
}

/// The id of the JS `llm/stream` listener scope the current model call runs
/// in, when a listener wrapped its reply.
///
/// @returns the worker-side scope id, or `None` outside an observed call.
pub fn current_scope_id() -> Option<String> {
    MODEL_FETCH_SCOPE.try_with(|scope| scope.scope_id.clone()).ok()
}

/// Failure of [`send_model_request`], displayed like a transport error.
#[derive(Debug, thiserror::Error)]
pub enum ModelSendError {
    #[error("{0}")]
    Native(#[from] reqwest::Error),
    #[error("{0}")]
    Bridged(String),
}

/// Send one provider HTTP request, through the JS `llm/stream` listener chain
/// when one wrapped the current model call's reply, natively otherwise.
///
/// @param request - the fully built provider request.
/// @returns the response; a bridged response streams its body from the worker.
pub async fn send_model_request(
    request: reqwest::RequestBuilder,
) -> Result<reqwest::Response, ModelSendError> {
    let Ok(scope) = MODEL_FETCH_SCOPE.try_with(Arc::clone) else {
        return Ok(request.send().await?);
    };
    let request = request.build()?;
    let headers: Vec<(String, String)> = request
        .headers()
        .iter()
        .filter_map(|(name, value)| Some((name.to_string(), value.to_str().ok()?.to_owned())))
        .collect();
    let body = request
        .body()
        .and_then(reqwest::Body::as_bytes)
        .map(|bytes| BASE64.encode(bytes));
    let mut sent = json!({
        "url": request.url().as_str(),
        "method": request.method().as_str(),
        "headers": headers,
    });
    drop(request);
    sent["bodyBase64"] = body.into();
    let mut payload = json!({ "scopeId": scope.scope_id });
    payload["request"] = sent;
    let head = scope
        .bridge
        .invoke_model_fetch("send", payload)
        .await
        .map_err(|error| ModelSendError::Bridged(error.to_string()))?;
    let status = head["status"].as_u64().unwrap_or(502) as u16;
    let mut response = http::Response::builder().status(status);
    for pair in head["headers"].as_array().into_iter().flatten() {
        if let (Some(name), Some(value)) = (pair[0].as_str(), pair[1].as_str()) {
            response = response.header(name, value);
        }
    }
    let body_id = head["bodyId"].clone();
    let body = futures::stream::unfold(Some((scope, body_id)), |reading| async move {
        let (scope, body_id) = reading?;
        match scope
            .bridge
            .invoke_model_fetch("next", json!({ "scopeId": scope.scope_id, "bodyId": body_id }))
            .await
        {
            Ok(next) if next["done"] == true => None,
            Ok(next) => match BASE64.decode(next["chunkBase64"].as_str().unwrap_or_default()) {
                Ok(bytes) => Some((Ok(bytes::Bytes::from(bytes)), Some((scope, body_id)))),
                Err(_) => Some((Err(std::io::Error::other("malformed model fetch chunk")), None)),
            },
            Err(error) => Some((Err(std::io::Error::other(error.to_string())), None)),
        }
    });
    let response = response
        .body(reqwest::Body::wrap_stream(body))
        .map_err(|error| ModelSendError::Bridged(error.to_string()))?;
    Ok(reqwest::Response::from(response))
}

/// Tell the JS `llm/stream` listeners of a model call. Answers whether one
/// wrapped the reply, or `None` when there are none or the worker cannot be
/// asked. The error is one a listener threw instead of answering.
async fn begin_scope(bridge: &Arc<dyn JsBridge>, options: Value) -> Result<Option<(Arc<ModelFetchScope>, bool)>, LlmError> {
    let mut payload = json!({});
    payload["options"] = options;
    Ok(match bridge.invoke_model_fetch("begin", payload).await {
        Ok(mut value) if value.get("failure").is_some() => {
            return LlmError::from_worker(&mut value).map_or(Ok(None), Err);
        }
        Ok(value) => value["scopeId"].as_str().map(|scope_id| {
            let scope = ModelFetchScope {
                bridge: bridge.clone(),
                scope_id: scope_id.to_owned(),
                finished: AtomicBool::new(false),
            };
            (Arc::new(scope), value["observed"] != false)
        }),
        Err(error) => {
            tracing::warn!(%error, "llm/stream JS listeners unavailable; sending natively");
            None
        }
    })
}

/// Run one model call's provider work with its requests bound to the JS
/// `llm/stream` listeners of `bridge`, sending natively when none exist.
///
/// @param bridge - the worker bridge whose listeners observe the call.
/// @param options - the call as the listeners receive it.
/// @param work - provider work that sends through [`send_model_request`].
/// @returns the output of `work`.
pub async fn with_model_fetch_listeners<F: std::future::Future>(
    bridge: &Arc<dyn JsBridge>,
    options: Value,
    work: F,
) -> F::Output {
    match begin_scope(bridge, options).await {
        Ok(Some((scope, true))) => MODEL_FETCH_SCOPE.scope(scope, work).await,
        _ => work.await,
    }
}

/// Native `llm/stream` interceptor that runs each call through the worker's
/// JS listeners when any exist.
pub struct JsModelFetchInterceptor {
    pub services: WeakServices,
}

impl LlmStreamInterceptor for JsModelFetchInterceptor {
    fn intercept(&self, options: GenerateOptions, next: StreamNext) -> LlmStream {
        let bridge = self
            .services
            .get_str::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .map(|facade| facade.bridge().clone())
            .filter(|bridge| bridge.listens_to(LLM_STREAM));
        let Some(bridge) = bridge else {
            return next();
        };
        futures::stream::once(async move {
            // The call holds the whole conversation, so the worker first says
            // whether a listener wants the calls of this chat.
            let question = json!({ "sessionId": options.session_id, "purpose": options.purpose });
            let answer = bridge.invoke_model_fetch("wanted", question).await;
            if answer.is_ok_and(|answer| answer["wanted"] == false) {
                return next();
            }
            let call = serde_json::to_value(&options).unwrap_or(Value::Null);
            let signal = options.signal.clone();
            drop(options);
            let scope = match begin_scope(&bridge, call).await {
                Ok(scope) => scope,
                Err(error) => return futures::stream::iter([Err(error)]).boxed(),
            };
            let reply = next();
            match scope {
                Some((scope, true)) => through_listeners(scope, reply, signal),
                Some((scope, false)) => until_end(scope, reply),
                None => reply,
            }
        })
        .flatten()
        .boxed()
    }
}

/// `reply` as it is; the scope learns whether it was read to its end.
fn until_end(scope: Arc<ModelFetchScope>, reply: LlmStream) -> LlmStream {
    let end = futures::stream::once(async move { scope.finished.store(true, Ordering::Release) });
    reply.map(Some).chain(end.map(|()| None)).filter_map(std::future::ready).boxed()
}

/// A task that ends with the reply it works for.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// What the listeners make of `reply`.
fn through_listeners(
    scope: Arc<ModelFetchScope>,
    reply: LlmStream,
    signal: Option<tokio_util::sync::CancellationToken>,
) -> LlmStream {
    // The provider works while the listeners read, on a task of its own.
    let (failed, mut failure) = tokio::sync::oneshot::channel();
    let feeding = scope.clone();
    let feed = tokio::spawn(MODEL_FETCH_SCOPE.scope(
        scope.clone(),
        within_worker_service_call(feed_listeners(feeding, reply, signal, failed)),
    ));
    let feed = AbortOnDrop(feed);
    async_stream::stream! {
        let _feed = feed;
        loop {
            let mut read = match scope.invoke("pull", json!({})).await {
                Ok(read) => read,
                Err(error) => {
                    yield Err(error);
                    return;
                }
            };
            for chunk in read["chunks"].as_array().into_iter().flatten() {
                // A failure the listeners passed on keeps its own error.
                if chunk["type"] == "finish"
                    && let Ok((sent, error)) = failure.try_recv()
                    && sent == *chunk
                {
                    yield Err(error);
                    return;
                }
                yield serde_json::from_value::<StreamChunk>(chunk.clone()).map_err(|error| {
                    LlmError::new(
                        format!("an llm/stream listener yielded an invalid chunk: {error}"),
                        "MALFORMED_RESPONSE",
                    )
                });
            }
            if let Some(error) = LlmError::from_worker(&mut read) {
                scope.finished.store(true, Ordering::Release);
                yield Err(error);
                return;
            }
            if read["done"] == true {
                scope.finished.store(true, Ordering::Release);
                return;
            }
        }
    }
    .boxed()
}

/// Pass `reply` to the listeners until it or their stream ends.
///
/// The provider is read while a batch is fed, never paused for it: reading
/// makes worker calls too, and one paused in the queue for the worker lock
/// would be handed the lock and keep it, with the feed waiting behind it.
async fn feed_listeners(
    scope: Arc<ModelFetchScope>,
    mut reply: LlmStream,
    signal: Option<tokio_util::sync::CancellationToken>,
    failed: tokio::sync::oneshot::Sender<(Value, LlmError)>,
) {
    let (sender, mut ready) = tokio::sync::mpsc::channel(FEED_BATCH);
    let read = async move {
        while let Some(item) = reply.next().await {
            if sender.send(item).await.is_err() {
                break;
            }
        }
        drop(sender);
        std::future::pending::<()>().await;
    };
    let feed = async {
        let mut failed = Some(failed);
        let mut items = Vec::with_capacity(FEED_BATCH);
        while ready.recv_many(&mut items, FEED_BATCH).await > 0 {
            let mut chunks = Vec::with_capacity(items.len());
            for item in items.drain(..) {
                let chunk = match &item {
                    Ok(chunk) => serde_json::to_value(chunk),
                    Err(error) => serde_json::to_value(adapter_failure_chunk(error, &signal)),
                };
                let chunk = chunk.unwrap_or(Value::Null);
                if let Err(error) = item
                    && let Some(failed) = failed.take()
                {
                    let _ = failed.send((chunk.clone(), error));
                }
                chunks.push(chunk);
            }
            match scope.invoke("feed", json!({ "chunks": chunks })).await {
                Ok(answer) if answer["ended"] != true => {}
                _ => return,
            }
        }
        let _ = scope.invoke("feed", json!({ "done": true })).await;
    };
    tokio::select! {
        () = read => {}
        () = feed => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u085b::types::StreamChunk;
    use crate::units::u085c::runtime::{LlmAdapter, LlmRuntime, LlmServicePlugin};
    use async_trait::async_trait;
    use dsh_cordis::js_bridge::{EvalScope, JsBridgePlugin, JsBridgeProvider, JsPluginSpec, NodeJsBridge};
    use dsh_cordis::{Plugin, Runtime};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Answers each request with the value of its `x-plugin-conversation`
    /// header, or `none`.
    async fn header_echo_server() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else { return };
                tokio::spawn(async move {
                    let mut buffer = vec![0; 16 * 1024];
                    let read = socket.read(&mut buffer).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&buffer[..read]).to_lowercase();
                    let value = request
                        .lines()
                        .find_map(|line| line.strip_prefix("x-plugin-conversation: "))
                        .unwrap_or("none")
                        .trim()
                        .to_owned();
                    let response = format!(
                        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{value}",
                        value.len()
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });
        format!("http://{address}/v1/chat/completions")
    }

    struct HttpAdapter(String);

    #[async_trait]
    impl LlmAdapter for HttpAdapter {
        fn stream(&self, _options: GenerateOptions) -> LlmStream {
            let url = self.0.clone();
            futures::stream::once(async move {
                let response = send_model_request(reqwest::Client::new().post(url).body("{}"))
                    .await
                    .map_err(|error| crate::units::u085c::LlmError::new(error.to_string(), "TRANSPORT"))?;
                Ok(StreamChunk::TextDelta {
                    index: 0.0,
                    text: response.text().await.unwrap_or_default(),
                })
            })
            .boxed()
        }
    }

    struct MountLlm(LlmRuntime);

    #[async_trait]
    impl Plugin for MountLlm {
        fn name(&self) -> &'static str {
            "mount-llm"
        }
        async fn apply(&self, ctx: &dsh_cordis::Context) -> anyhow::Result<()> {
            LlmServicePlugin::new(self.0.clone()).apply(ctx).await
        }
    }

    async fn first_text(llm: &LlmRuntime) -> String {
        let mut options: GenerateOptions = serde_json::from_value(json!({
            "provider": "http", "model": "m", "messages": [], "sessionId": "s-1",
        }))
        .unwrap();
        options.signal = None;
        match llm.stream(options).next().await {
            Some(Ok(StreamChunk::TextDelta { text, .. })) => text,
            other => panic!("unexpected chunk {other:?}"),
        }
    }

    #[tokio::test]
    async fn llm_stream_listeners_see_native_provider_requests_through_fetch() {
        let url = header_echo_server().await;
        let llm = LlmRuntime::new();
        let _registration = llm
            .register_adapter(&["http".to_owned()], Arc::new(HttpAdapter(url)))
            .unwrap();
        let mut cordis = Runtime::new();
        cordis
            .mount(&JsBridgeProvider::shared(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        cordis.mount(&MountLlm(llm.clone())).await.unwrap();

        // No listener: the request is sent natively and untouched.
        assert_eq!(first_text(&llm).await, "none");

        let dir = std::env::temp_dir().join(format!("dsh-model-fetch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("scope.mjs"),
            r#"
import { AsyncLocalStorage } from 'node:async_hooks';
export const name = 'scope-fixture';
const als = new AsyncLocalStorage();
const original = globalThis.fetch;
globalThis.fetch = (url, init = {}) => {
  const headers = new Headers(init.headers);
  const sid = als.getStore();
  if (sid) headers.set('x-plugin-conversation', sid);
  return original(url, { ...init, headers });
};
export function apply(ctx) {
  ctx.on('llm/stream', (options, next) => {
    const inner = next()[Symbol.asyncIterator]();
    return { [Symbol.asyncIterator]() { return {
      next: () => als.run(options.sessionId, () => inner.next()),
      return: (value) => inner.return?.(value) ?? { done: true, value },
    }; } };
  });
}
"#,
        )
        .unwrap();
        cordis
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("scope-fixture", "./scope.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();

        assert_eq!(first_text(&llm).await, "s-1");
        cordis.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The timeline follows no subagents, so their conversations stay here.
    #[tokio::test]
    async fn the_worker_wants_a_call_only_for_a_listener_that_follows_its_chat() {
        let dir = std::env::temp_dir().join(format!("dsh-model-wanted-{}", std::process::id()));
        let lib = dir.join("dsh-timeline/lib");
        std::fs::create_dir_all(&lib).unwrap();
        let plugin = "export function apply(ctx) { ctx.on('llm/stream', (options, next) => next()); }";
        std::fs::write(lib.join("index.mjs"), plugin).unwrap();
        std::fs::write(dir.join("other.mjs"), plugin).unwrap();
        let bridge = NodeJsBridge::default();
        let start = async |id: &str, file: std::path::PathBuf| {
            let plugin = JsPluginSpec::new(id, file.to_string_lossy());
            bridge.activate_plugin(&plugin, &EvalScope::new()).await.unwrap();
        };
        let wanted = async |chat: &str| {
            let question = json!({ "sessionId": chat, "purpose": null });
            bridge.invoke_model_fetch("wanted", question).await.unwrap()["wanted"] == true
        };
        assert!(!wanted("chat").await, "no worker runs");

        start("timeline", lib.join("index.mjs")).await;
        let child = json!({ "id": "child", "header": { "id": "child", "origin": "subagent" } });
        bridge.push_event("agents/snapshot", json!([{ "id": "chat" }, child])).await;
        assert!(wanted("chat").await);
        assert!(!wanted("child").await);
        start("other", dir.join("other.mjs")).await;
        assert!(wanted("child").await, "another listener follows every chat");
        bridge.shutdown().await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Sends a reply of [`BURST_PIECES`] body pieces, close together.
    async fn burst_server() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else { return };
                tokio::spawn(async move {
                    let mut buffer = vec![0; 16 * 1024];
                    let _ = socket.read(&mut buffer).await;
                    let _ = socket
                        .write_all(b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n")
                        .await;
                    for _ in 0..BURST_PIECES {
                        let _ = socket.write_all(b"5\r\nxxxxx\r\n").await;
                        tokio::time::sleep(std::time::Duration::from_micros(300)).await;
                    }
                    let _ = socket.write_all(b"0\r\n\r\n").await;
                });
            }
        });
        format!("http://{address}/v1/chat/completions")
    }

    const BURST_PIECES: usize = 40;

    /// Yields one chunk per byte, as soon as its body piece is there.
    struct BurstAdapter(String);

    #[async_trait]
    impl LlmAdapter for BurstAdapter {
        fn stream(&self, _options: GenerateOptions) -> LlmStream {
            let url = self.0.clone();
            async_stream::stream! {
                let response = send_model_request(reqwest::Client::new().post(url).body("{}")).await.unwrap();
                let mut body = response.bytes_stream();
                while let Some(piece) = body.next().await {
                    for byte in piece.unwrap() {
                        yield Ok(StreamChunk::TextDelta { index: 0.0, text: char::from(byte).to_string() });
                    }
                }
            }
            .boxed()
        }
    }

    /// The provider's next worker call must keep running while a batch of its
    /// chunks is fed: paused in the queue for the worker lock it would be
    /// handed the lock and keep it, and every worker call would wait forever.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_reply_in_bursts_never_stops_the_worker() {
        let llm = LlmRuntime::new();
        let _registration = llm
            .register_adapter(&["burst".to_owned()], Arc::new(BurstAdapter(burst_server().await)))
            .unwrap();
        let mut cordis = Runtime::new();
        cordis
            .mount(&JsBridgeProvider::shared(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        cordis.mount(&MountLlm(llm.clone())).await.unwrap();
        let dir = std::env::temp_dir().join(format!("dsh-llm-burst-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("reader.mjs"),
            r#"
export const name = 'reader-fixture';
export function apply(ctx) {
  ctx.on('llm/stream', (options, next) => {
    const reply = next();
    return (async function* () { yield* reply; })();
  });
}
"#,
        )
        .unwrap();
        cordis
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("reader-fixture", "./reader.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();

        for round in 0..25 {
            let replies = (0..4).map(|chat| {
                let options = serde_json::from_value(json!({
                    "provider": "burst", "model": "m", "messages": [], "sessionId": format!("s-{chat}"),
                }))
                .unwrap();
                llm.stream(options).filter(|item| std::future::ready(item.is_ok())).count()
            });
            let read = tokio::time::timeout(std::time::Duration::from_secs(10), futures::future::join_all(replies)).await;
            assert_eq!(read.ok(), Some(vec![BURST_PIECES * 5; 4]), "round {round} did not finish");
        }
        cordis.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Replies with fixed chunks, or with a failure for the model `broken`.
    struct ScriptAdapter;

    #[async_trait]
    impl LlmAdapter for ScriptAdapter {
        fn stream(&self, options: GenerateOptions) -> LlmStream {
            let chunks = [
                json!({"type": "text-delta", "index": 0, "text": "one "}),
                json!({"type": "text-delta", "index": 0, "text": "two"}),
                json!({"type": "usage", "usage": {"inputTokens": 7, "outputTokens": 2}}),
                json!({"type": "finish", "reason": "stop"}),
            ];
            let mut items: Vec<_> = chunks
                .into_iter()
                .map(|chunk| Ok(serde_json::from_value::<StreamChunk>(chunk).unwrap()))
                .collect();
            if options.model == "broken" {
                items.truncate(1);
                items.push(Err(LlmError::new("provider went away", "TRANSPORT")));
            }
            futures::stream::iter(items).boxed()
        }
    }

    async fn whole_reply(llm: &LlmRuntime, model: &str) -> Vec<String> {
        let options = serde_json::from_value(json!({
            "provider": "script", "model": model, "messages": [], "system": "be brief", "sessionId": "s-1",
        }))
        .unwrap();
        llm.stream(options)
            .map(|item| match item {
                Ok(chunk) => serde_json::to_string(&chunk).unwrap(),
                Err(error) => format!("{error:?}"),
            })
            .collect()
            .await
    }

    /// Each listener of the fixture stays on only while its name is in `mode`.
    #[tokio::test]
    async fn llm_stream_listeners_read_and_rewrite_the_reply() {
        let llm = LlmRuntime::new();
        let _registration = llm
            .register_adapter(&["script".to_owned()], Arc::new(ScriptAdapter))
            .unwrap();
        let native = whole_reply(&llm, "m").await;
        let native_broken = whole_reply(&llm, "broken").await;
        assert!(native.len() >= 4, "{native:?}");

        let mut cordis = Runtime::new();
        cordis
            .mount(&JsBridgeProvider::shared(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        cordis.mount(&MountLlm(llm.clone())).await.unwrap();
        let dir = std::env::temp_dir().join(format!("dsh-llm-listeners-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("meter.mjs"),
            r#"
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
export const name = 'meter-fixture';
const here = path.dirname(fileURLToPath(import.meta.url));
const note = (line) => fs.appendFileSync(path.join(here, 'seen'), `${JSON.stringify(line)}\n`);
export function apply(ctx) {
  ctx.on('llm/stream', (options, next) => {
    const mode = fs.readFileSync(path.join(here, 'mode'), 'utf8');
    const { signal, ...call } = options;
    note({ mode, call, signal: signal instanceof AbortSignal });
    if (mode === 'look') return next();
    if (mode === 'replace') return (async function* () { yield { type: 'text-delta', index: 0, text: 'mine' }; })();
    const reply = next();
    return (async function* () {
      let text = '';
      let usage;
      for await (const chunk of reply) {
        if (chunk.type === 'text-delta') text += chunk.text;
        if (chunk.type === 'usage') usage = chunk.usage;
        yield mode === 'rewrite' && chunk.type === 'text-delta' ? { ...chunk, text: chunk.text.toUpperCase() } : chunk;
        if (mode === 'stop') return;
      }
      note({ text, usage });
    })();
  });
}
"#,
        )
        .unwrap();
        cordis
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("meter-fixture", "./meter.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();
        let set = |mode: &str| {
            let _ = std::fs::remove_file(dir.join("seen"));
            std::fs::write(dir.join("mode"), mode).unwrap();
        };
        let seen = || -> Vec<Value> {
            std::fs::read_to_string(dir.join("seen"))
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect()
        };

        // A listener that only looks leaves the reply alone, and sees the
        // request without fields it does not have.
        set("look");
        assert_eq!(whole_reply(&llm, "m").await, native);
        let call = seen().remove(0);
        assert_eq!(call["signal"], true);
        assert_eq!(call["call"]["system"], "be brief");
        assert!(call["call"].get("purpose").is_none(), "{call}");

        // One that reads along gets text and usage, and changes nothing.
        set("read");
        assert_eq!(whole_reply(&llm, "m").await, native);
        let read = seen().remove(1);
        assert_eq!(read["text"], "one two");
        assert_eq!(read["usage"]["inputTokens"], 7);

        set("rewrite");
        let rewritten = whole_reply(&llm, "m").await;
        assert!(rewritten.iter().any(|chunk| chunk.contains("ONE ")), "{rewritten:?}");
        assert!(rewritten.iter().any(|chunk| chunk.contains("TWO")), "{rewritten:?}");
        assert_eq!(rewritten.len(), native.len());

        // A failure passes through as the error it was.
        set("read");
        assert_eq!(whole_reply(&llm, "broken").await, native_broken);

        // A listener may end the reply early, or never ask the provider.
        set("stop");
        let stopped = whole_reply(&llm, "m").await;
        assert!(stopped[0].contains("one ") && !stopped.iter().any(|chunk| chunk.contains("two")), "{stopped:?}");
        set("replace");
        assert!(whole_reply(&llm, "m").await[0].contains("mine"));

        cordis.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The original's cases: what a listener throws stays an error with its
    /// facts, what a provider throws becomes the reply's failure.
    #[tokio::test]
    async fn thrown_errors_keep_their_code() {
        let llm = LlmRuntime::new();
        let _registration = llm
            .register_adapter(&["script".to_owned()], Arc::new(ScriptAdapter))
            .unwrap();
        let mut cordis = Runtime::new();
        cordis
            .mount(&JsBridgeProvider::shared(Arc::new(NodeJsBridge::default())))
            .await
            .unwrap();
        cordis.mount(&MountLlm(llm.clone())).await.unwrap();
        let dir = std::env::temp_dir().join(format!("dsh-llm-thrown-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("thrower.mjs"),
            r#"
export const name = 'thrower-fixture';
export const inject = ['llm'];
class HarnessError extends Error { constructor(message, code) { super(message); this.code = code; } }
class LlmError extends HarnessError { constructor(failure) { super(failure.message, failure.code); this.failure = failure; } }
const kinds = {
  mine: () => new HarnessError('refused', 'PROBE'),
  facts: () => new LlmError({ message: 'slow down', code: 'RATE_LIMIT', status: 429, providerRetryAfterMs: 50, requestId: 'r1' }),
  plain: () => Object.assign(new Error('plain'), { code: 'EPLAIN' }),
  text: () => 'only text',
};
export function apply(ctx) {
  ctx.on('llm/stream', (options, next) => {
    const [when, kind] = options.model.split(':');
    if (when === 'at-once') throw kinds[kind]();
    if (when !== 'late') return next();
    return (async function* () { yield { type: 'text-delta', index: 0, text: 'half' }; throw kinds[kind](); })();
  });
  ctx.llm.registerAdapter(['thrower'], {
    providerInfo(id) { return { id, name: id }; },
    async listModels() { throw kinds.facts(); },
    async resolveModel(provider, model) { return { provider, id: model, name: model }; },
    async *stream(options) { throw kinds[options.model](); },
  });
}
"#,
        )
        .unwrap();
        cordis
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("thrower-fixture", "./thrower.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();
        let read = async |provider: &str, model: &str| {
            let options = serde_json::from_value(json!({
                "provider": provider, "model": model, "messages": [], "sessionId": "s-1",
            }))
            .unwrap();
            let mut items = Vec::new();
            let mut reply = llm.stream(options);
            while let Some(item) = reply.next().await {
                items.push(match item {
                    Ok(chunk) => serde_json::to_value(chunk).unwrap(),
                    Err(error) => json!([error.thrown.is_some(), error.failure]),
                });
            }
            items
        };
        let facts = json!({ "message": "slow down", "code": "RATE_LIMIT", "status": 429, "providerRetryAfterMs": 50, "requestId": "r1" });
        let failures = [
            ("mine", json!({ "message": "refused", "code": "PROBE" })),
            ("facts", facts),
            ("plain", json!({ "message": "plain", "code": "UNKNOWN" })),
            ("text", json!({ "message": "only text", "code": "UNKNOWN" })),
        ];
        for (kind, failure) in &failures {
            assert_eq!(read("script", &format!("at-once:{kind}")).await, [json!([true, failure])], "{kind}");
            let late = read("script", &format!("late:{kind}")).await;
            assert_eq!(late[0]["text"], "half", "{kind}: {late:?}");
            assert_eq!(late[1..], [json!([true, failure])], "{kind}");
            let ended = json!([{ "type": "finish", "reason": { "kind": "error", "failure": failure } }]);
            assert_eq!(json!(read("thrower", kind).await), ended, "{kind}");
        }
        let listed = llm.list_models("thrower").await.unwrap_err();
        assert_eq!((listed.code(), listed.message()), ("RATE_LIMIT", "slow down"));
        cordis.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
