//! Native model requests seen by JS `llm/stream` listeners.
//!
//! The oracle runs every model call inside the `llm/stream` waterfall and its
//! providers send HTTP through `globalThis.fetch`, so a plugin listener can
//! scope a fetch interceptor around the call (billion-context does). Native
//! providers send through [`send_model_request`]: inside a call that a JS
//! listener observes, the request is performed by the worker's `fetch` within
//! that listener chain; otherwise it is sent natively.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context as TaskContext, Poll};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsBridge, JsCompatFacade};
use dsh_prelude::tracing;
use futures::{Stream, StreamExt};
use serde_json::{Value, json};

use super::runtime::{LlmStream, LlmStreamInterceptor, StreamNext};
use crate::units::u085b::types::GenerateOptions;

/// One model call bound to a JS `llm/stream` listener chain.
struct ModelFetchScope {
    bridge: Arc<dyn JsBridge>,
    scope_id: String,
}

impl Drop for ModelFetchScope {
    fn drop(&mut self) {
        let bridge = self.bridge.clone();
        let scope_id = std::mem::take(&mut self.scope_id);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                if let Err(error) = bridge
                    .invoke_model_fetch("close", json!({ "scopeId": scope_id }))
                    .await
                {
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
/// in, when a listener observes it.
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
/// when the current model call has one, natively otherwise.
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
    let head = scope
        .bridge
        .invoke_model_fetch(
            "send",
            json!({
                "scopeId": scope.scope_id,
                "request": {
                    "url": request.url().as_str(),
                    "method": request.method().as_str(),
                    "headers": headers,
                    "bodyBase64": body,
                },
            }),
        )
        .await
        .map_err(|error| ModelSendError::Bridged(error.to_string()))?;
    let status = head["status"].as_u64().unwrap_or(502) as u16;
    let mut response = http::Response::builder().status(status);
    for pair in head["headers"].as_array().into_iter().flatten() {
        if let (Some(name), Some(value)) = (pair[0].as_str(), pair[1].as_str()) {
            response = response.header(name, value);
        }
    }
    let body = futures::stream::unfold(Some(scope), |scope| async move {
        let scope = scope?;
        match scope
            .bridge
            .invoke_model_fetch("next", json!({ "scopeId": scope.scope_id }))
            .await
        {
            Ok(next) if next["done"] == true => None,
            Ok(next) => match BASE64.decode(next["chunkBase64"].as_str().unwrap_or_default()) {
                Ok(bytes) => Some((Ok(bytes::Bytes::from(bytes)), Some(scope))),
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

/// The `llm/stream` options JS listeners receive for a canonical call.
fn listener_options(options: &GenerateOptions) -> Value {
    json!({
        "provider": options.provider,
        "model": options.model,
        "sessionId": options.session_id,
        "purpose": options.purpose,
        "messages": serde_json::to_value(&options.messages).unwrap_or(Value::Null),
    })
}

/// Open a listener scope for one model call, or `None` when no JS
/// `llm/stream` listener exists or the worker cannot be asked.
async fn begin_scope(bridge: &Arc<dyn JsBridge>, options: Value) -> Option<Arc<ModelFetchScope>> {
    match bridge.invoke_model_fetch("begin", json!({ "options": options })).await {
        Ok(value) => value["scopeId"].as_str().map(|scope_id| {
            Arc::new(ModelFetchScope {
                bridge: bridge.clone(),
                scope_id: scope_id.to_owned(),
            })
        }),
        Err(error) => {
            tracing::warn!(%error, "llm/stream JS listeners unavailable; sending natively");
            None
        }
    }
}

/// Run one model call's provider work with its requests bound to the JS
/// `llm/stream` listeners of `bridge`, sending natively when none exist.
///
/// @param bridge - the worker bridge whose listeners observe the call.
/// @param options - the call as the listeners receive it (`provider`, `model`,
/// `sessionId`, `purpose`, `messages`).
/// @param work - provider work that sends through [`send_model_request`].
/// @returns the output of `work`.
pub async fn with_model_fetch_listeners<F: std::future::Future>(
    bridge: &Arc<dyn JsBridge>,
    options: Value,
    work: F,
) -> F::Output {
    match begin_scope(bridge, options).await {
        Some(scope) => MODEL_FETCH_SCOPE.scope(scope, work).await,
        None => work.await,
    }
}

/// Native `llm/stream` interceptor that runs each call through the worker's
/// JS listeners when any exist, binding the call's provider requests to them.
pub struct JsModelFetchInterceptor {
    pub services: WeakServices,
}

impl LlmStreamInterceptor for JsModelFetchInterceptor {
    fn intercept(&self, options: GenerateOptions, next: StreamNext) -> LlmStream {
        let bridge = self
            .services
            .get_str::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .map(|facade| facade.bridge().clone());
        let Some(bridge) = bridge else {
            return next();
        };
        futures::stream::once(async move {
            let scope = begin_scope(&bridge, listener_options(&options)).await;
            let inner = next();
            match scope {
                Some(scope) => ScopedStream { scope, inner }.boxed(),
                None => inner,
            }
        })
        .flatten()
        .boxed()
    }
}

/// Polls the provider stream with its model fetch scope in task-local storage.
struct ScopedStream {
    scope: Arc<ModelFetchScope>,
    inner: LlmStream,
}

impl Stream for ScopedStream {
    type Item = <LlmStream as Stream>::Item;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Option<Self::Item>> {
        let scope = self.scope.clone();
        MODEL_FETCH_SCOPE.sync_scope(scope, || self.inner.as_mut().poll_next(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u085b::types::StreamChunk;
    use crate::units::u085c::runtime::{LlmAdapter, LlmRuntime, LlmServicePlugin};
    use async_trait::async_trait;
    use dsh_cordis::js_bridge::{JsBridgePlugin, JsBridgeProvider, JsPluginSpec, NodeJsBridge};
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
}
