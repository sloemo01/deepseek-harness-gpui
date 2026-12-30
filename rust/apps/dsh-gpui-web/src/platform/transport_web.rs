//! Same-origin unary RPC and WebSocket mux for the GPUI browser client.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use futures::future::{Either, select};
use js_sys::{JsString, Uint8Array};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AbortController, AbortSignal, CloseEvent, Event, MessageEvent, Request, RequestCredentials,
    RequestInit, RequestMode, Response, WebSocket,
};

const MAX_RPC_BYTES: u32 = 1024 * 1024;
/// Largest accepted mux text frame, matching the native transport: a follow
/// snapshot carries a whole history window, so it may exceed a megabyte.
const MAX_MUX_BYTES: usize = 64 << 20;

#[derive(Deserialize)]
struct RpcEnvelope<T> {
    #[serde(rename = "rpcId")]
    rpc_id: String,
    result: RpcResult<T>,
}

#[derive(Deserialize)]
struct RpcResult<T> {
    ok: bool,
    value: Option<T>,
    error: Option<Value>,
}

fn js_error(error: JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}

/// Same-origin authenticated request to a document route; returns the HTTP
/// status and the response text (empty for no-content answers).
pub async fn http(method: &str, url: &str) -> Result<(u16, String), String> {
    let (status, _, bytes) = http_bytes(method, url, MAX_RPC_BYTES).await?;
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

pub async fn http_bytes(method: &str, url: &str, limit: u32) -> Result<(u16, String, Vec<u8>), String> {
    let options = RequestInit::new();
    options.set_method(method);
    options.set_mode(RequestMode::SameOrigin);
    options.set_credentials(RequestCredentials::SameOrigin);
    let request = Request::new_with_str_and_init(url, &options).map_err(js_error)?;
    let window = web_sys::window().ok_or("browser window is unavailable")?;
    let response: Response = JsFuture::from(window.fetch_with_request(&request))
        .await
        .and_then(JsCast::dyn_into)
        .map_err(js_error)?;
    let status = response.status();
    let content_type = response.headers().get("content-type").map_err(js_error)?.unwrap_or_default();
    let buffer = JsFuture::from(response.array_buffer().map_err(js_error)?)
        .await
        .map_err(js_error)?;
    let buffer = Uint8Array::new(&buffer);
    if buffer.length() > limit {
        return Err(format!("{url} response exceeded {limit} bytes"));
    }
    Ok((status, content_type, buffer.to_vec()))
}

pub async fn unary<T: DeserializeOwned>(method: &'static str, args: Value) -> Result<T, String> {
    unary_optional(method, args)
        .await?
        .ok_or_else(|| format!("{method} returned no value"))
}

/// Largest answer that lists every chat, or holds one chat's projections. It
/// grows with the user's history, so it may be far above an ordinary call's.
pub(crate) const LIST_BYTES: u32 = 96 * 1024 * 1024;

/// [`unary`] with a caller-chosen response size limit.
pub(crate) async fn unary_within<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
    limit: u32,
) -> Result<T, String> {
    unary_result_within(method, args, limit)
        .await
        .map_err(|error| error.message(method))?
        .ok_or_else(|| format!("{method} returned no value"))
}

/// A call whose successful result carries no value, such as a mark or a
/// delete; any value the Host returns is ignored.
pub async fn call(method: &'static str, args: Value) -> Result<(), String> {
    unary_optional::<serde::de::IgnoredAny>(method, args)
        .await
        .map(|_| ())
}

/// The whole content of a workspace file, read in ranges whose JSON stays
/// below [`MAX_RPC_BYTES`].
pub async fn read_file_bytes(session: &str, path: &str) -> Result<Vec<u8>, String> {
    read_related_bytes(session, path, None)
        .await
        .map(|(_, data)| data)
}

/// [`read_file_bytes`] of a path relative to the file `base`, with the
/// absolute path of the file that was read.
pub async fn read_related_bytes(
    session: &str,
    path: &str,
    base: Option<&str>,
) -> Result<(String, Vec<u8>), String> {
    const RANGE: u64 = 256 * 1024;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Part {
        absolute_path: String,
        version: String,
        data: Vec<u8>,
        eof: bool,
    }
    let mut data = Vec::new();
    let mut version = None;
    loop {
        let mut options = json!({"range": {"offset": data.len(), "length": RANGE}});
        if let Some(base) = base {
            options["baseFile"] = json!(base);
        }
        let part = unary::<Part>(
            "workspaceFiles/readBytes",
            json!({"workspaceFileScopeId": session, "path": path, "options": options}),
        )
        .await?;
        if version.get_or_insert_with(|| part.version.clone()) != &part.version {
            return Err(format!("{path} changed while it was read"));
        }
        let empty = part.data.is_empty();
        data.extend(part.data);
        if part.eof || empty {
            return Ok((part.absolute_path, data));
        }
    }
}

pub async fn unary_optional<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
) -> Result<Option<T>, String> {
    unary_result(method, args)
        .await
        .map_err(|error| error.message(method))
}

#[derive(Debug)]
pub(crate) enum UnaryFailure {
    Transport(String),
    Remote(Value),
}

impl UnaryFailure {
    /// Whether the Host refused the call for the reason `code`.
    pub(crate) fn is(&self, code: &str) -> bool {
        matches!(self, Self::Remote(error) if error.get("code").and_then(Value::as_str) == Some(code))
    }

    pub(crate) fn message(self, method: &str) -> String {
        match self {
            Self::Transport(message) => message,
            Self::Remote(error) => {
                let message = error.get("message").and_then(Value::as_str).unwrap_or("request failed");
                format!("{method}: {message}")
            }
        }
    }
}

impl From<String> for UnaryFailure {
    fn from(message: String) -> Self {
        Self::Transport(message)
    }
}

impl From<&str> for UnaryFailure {
    fn from(message: &str) -> Self {
        Self::Transport(message.to_owned())
    }
}

pub(crate) async fn unary_result<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
) -> Result<Option<T>, UnaryFailure> {
    unary_result_within(method, args, MAX_RPC_BYTES).await
}

/// [`unary_result`] with a caller-chosen response size limit.
pub(crate) async fn unary_result_within<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
    limit: u32,
) -> Result<Option<T>, UnaryFailure> {
    unary_result_with_signal(method, args, limit, None).await
}

/// Abort fetch and body reading when the deadline expires.
pub(crate) async fn unary_result_timed<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
    timeout: Duration,
    executor: &gpui::BackgroundExecutor,
) -> Result<Option<T>, UnaryFailure> {
    let controller = AbortController::new().map_err(js_error)?;
    let signal = controller.signal();
    let call = Box::pin(unary_result_with_signal(method, args, MAX_RPC_BYTES, Some(&signal)));
    match select(call, Box::pin(executor.timer(timeout))).await {
        Either::Left((result, _)) => result,
        Either::Right(((), _)) => {
            controller.abort();
            Err(format!("{method} timed out").into())
        }
    }
}

async fn unary_result_with_signal<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
    limit: u32,
    signal: Option<&AbortSignal>,
) -> Result<Option<T>, UnaryFailure> {
    let rpc_id = uuid::Uuid::new_v4().to_string();
    let body = json!({
        "type": "client-request",
        "rpcId": rpc_id,
        "method": method,
        "payload": {"args": args},
    });
    let options = RequestInit::new();
    options.set_method("POST");
    options.set_mode(RequestMode::SameOrigin);
    options.set_credentials(RequestCredentials::SameOrigin);
    options.set_body(&JsValue::from_str(&body.to_string()));
    if let Some(signal) = signal {
        options.set_signal(Some(signal));
    }
    let request =
        Request::new_with_str_and_init(&format!("/api/{method}"), &options).map_err(js_error)?;
    request
        .headers()
        .set("content-type", "application/json")
        .map_err(js_error)?;
    let window = web_sys::window().ok_or("browser window is unavailable")?;
    let response: Response = JsFuture::from(window.fetch_with_request(&request))
        .await
        .and_then(JsCast::dyn_into)
        .map_err(js_error)?;
    if !response.ok() {
        return Err(format!("{method} returned HTTP {}", response.status()).into());
    }

    let buffer = JsFuture::from(response.array_buffer().map_err(js_error)?)
        .await
        .map_err(js_error)?;
    let buffer = Uint8Array::new(&buffer);
    if buffer.length() > limit {
        return Err(format!("{method} response exceeded {limit} bytes").into());
    }
    let envelope: RpcEnvelope<T> =
        serde_json::from_slice(&buffer.to_vec()).map_err(|e| format!("{method}: {e}"))?;
    if envelope.rpc_id != rpc_id {
        return Err(format!("{method} returned a mismatched RPC id").into());
    }
    if envelope.result.ok {
        return Ok(envelope.result.value);
    }
    Err(UnaryFailure::Remote(
        envelope.result.error.unwrap_or_default(),
    ))
}

/// Call `endpoint` on a plugin's authenticated RPC channel (`/timeline`), as
/// the original client's `connection.rpc.call(channel, endpoint, payload)`:
/// the request posts to `{channel}/{endpoint}` and carries `payload` bare.
pub(crate) async fn channel_call(channel: &str, endpoint: &str, payload: Value) -> Result<Value, UnaryFailure> {
    let rpc_id = uuid::Uuid::new_v4().to_string();
    let body = json!({
        "type": "client-request",
        "rpcId": rpc_id,
        "method": endpoint,
        "payload": payload,
    });
    let route = format!("{channel}/{endpoint}");
    let options = RequestInit::new();
    options.set_method("POST");
    options.set_mode(RequestMode::SameOrigin);
    options.set_credentials(RequestCredentials::SameOrigin);
    options.set_body(&JsValue::from_str(&body.to_string()));
    let request = Request::new_with_str_and_init(&route, &options).map_err(js_error)?;
    request.headers().set("content-type", "application/json").map_err(js_error)?;
    let window = web_sys::window().ok_or("browser window is unavailable")?;
    let response: Response =
        JsFuture::from(window.fetch_with_request(&request)).await.and_then(JsCast::dyn_into).map_err(js_error)?;
    if !response.ok() {
        return Err(format!("{route} returned HTTP {}", response.status()).into());
    }
    let buffer = JsFuture::from(response.array_buffer().map_err(js_error)?).await.map_err(js_error)?;
    let buffer = Uint8Array::new(&buffer);
    if buffer.length() > MAX_RPC_BYTES {
        return Err(format!("{route} response exceeded {MAX_RPC_BYTES} bytes").into());
    }
    let envelope: RpcEnvelope<Value> = serde_json::from_slice(&buffer.to_vec()).map_err(|e| format!("{route}: {e}"))?;
    if envelope.rpc_id != rpc_id {
        return Err(format!("{route} returned a mismatched RPC id").into());
    }
    if envelope.result.ok {
        return Ok(envelope.result.value.unwrap_or(Value::Null));
    }
    Err(UnaryFailure::Remote(envelope.result.error.unwrap_or_default()))
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[serde(rename_all_fields = "camelCase")]
enum Frame {
    Item {
        stream_id: String,
        value: Value,
    },
    Error {
        stream_id: String,
        error: Value,
    },
    End {
        stream_id: String,
    },
    #[serde(other)]
    Other,
}

/// Owns the three DOM listeners for one mux connection. Items are validated
/// and applied during the message event. No client-side queue retains frames.
pub struct Mux {
    socket: WebSocket,
    first_stream: String,
    _open: Closure<dyn FnMut(Event)>,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _close: Closure<dyn FnMut(CloseEvent)>,
}

impl Mux {
    pub fn open(
        endpoints: &[(&'static str, Value)],
        on_item: impl Fn(&'static str, Value) + 'static,
        on_error: impl Fn(String) + 'static,
    ) -> Result<Self, String> {
        Self::open_inner(endpoints, on_item, on_error, None::<fn()>, None)
    }

    pub fn open_finite(
        endpoint: &'static str,
        args: Value,
        on_item: impl Fn(Value) + 'static,
        on_error: impl Fn(String) + 'static,
        on_end: impl Fn() + 'static,
    ) -> Result<Self, String> {
        Self::open_inner(
            &[(endpoint, args)],
            move |_, value| on_item(value),
            on_error,
            Some(on_end),
            None,
        )
    }

    /// A finite stream whose Host failure reaches `on_remote` as the whole Remote error (code, message and details)
    /// instead of `on_error`; transport failures still reach `on_error`.
    pub fn open_finite_remote(
        endpoint: &'static str,
        args: Value,
        on_item: impl Fn(Value) + 'static,
        on_remote: impl Fn(Value) + 'static,
        on_error: impl Fn(String) + 'static,
        on_end: impl Fn() + 'static,
    ) -> Result<Self, String> {
        Self::open_inner(
            &[(endpoint, args)],
            move |_, value| on_item(value),
            on_error,
            Some(on_end),
            Some(Rc::new(on_remote) as Rc<dyn Fn(Value)>),
        )
    }

    /// Send one uplink item on the first stream. The caller waits for that
    /// stream's first item, so the socket is already open.
    pub fn send(&self, value: Value) -> Result<(), String> {
        let frame = json!({"type": "item", "streamId": self.first_stream, "value": value});
        self.socket
            .send_with_str(&frame.to_string())
            .map_err(js_error)
    }

    fn open_inner(
        endpoints: &[(&'static str, Value)],
        on_item: impl Fn(&'static str, Value) + 'static,
        on_error: impl Fn(String) + 'static,
        on_end: Option<impl Fn() + 'static>,
        on_remote: Option<Rc<dyn Fn(Value)>>,
    ) -> Result<Self, String> {
        let location = web_sys::window()
            .ok_or("browser window is unavailable")?
            .location();
        let scheme = if location.protocol().map_err(js_error)? == "https:" {
            "wss"
        } else {
            "ws"
        };
        let url = format!(
            "{scheme}://{}/api/remote.mux",
            location.host().map_err(js_error)?
        );
        let socket = WebSocket::new(&url).map_err(js_error)?;

        let streams: Vec<_> = endpoints
            .iter()
            .map(|(endpoint, _)| (*endpoint, uuid::Uuid::new_v4().to_string()))
            .collect();
        let open_frames: Vec<_> = streams
            .iter()
            .zip(endpoints)
            .map(|((endpoint, id), (_, args))| {
                json!({
                    "type": "open",
                    "streamId": id,
                    "endpoint": endpoint,
                    "payload": {"args": args},
                })
                .to_string()
            })
            .collect();

        let first_stream = streams.first().map_or_else(String::new, |(_, id)| id.clone());
        let failed = Rc::new(Cell::new(false));
        let failed_on_end = failed.clone();
        let on_error = Rc::new(on_error);
        let fail = Rc::new(move |message| {
            if !failed.replace(true) {
                on_error(message);
            }
        });
        let open_socket = socket.clone();
        let send_failed = fail.clone();
        let open = Closure::<dyn FnMut(Event)>::new(move |_| {
            for frame in &open_frames {
                if let Err(error) = open_socket.send_with_str(frame) {
                    send_failed(js_error(error));
                    let _ = open_socket.close();
                    break;
                }
            }
        });
        let message_socket = socket.clone();
        let message_failed = fail.clone();
        let message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            let result = (|| {
                let data = event
                    .data()
                    .dyn_into::<JsString>()
                    .map_err(|_| "non-text mux frame".to_owned())?;
                // UTF-16 length bounds the work before the copy; the UTF-8
                // length is the one the limit names.
                if data.length() as usize > MAX_MUX_BYTES {
                    return Err(format!(
                        "mux frame of {} UTF-16 units exceeded the {MAX_MUX_BYTES}-byte size limit",
                        data.length()
                    ));
                }
                let data = String::from(data);
                if data.len() > MAX_MUX_BYTES {
                    return Err(format!(
                        "mux frame of {} bytes exceeded the {MAX_MUX_BYTES}-byte size limit",
                        data.len()
                    ));
                }
                serde_json::from_str::<Frame>(&data).map_err(|_| "invalid mux frame".to_owned())
            })();
            drop(event);
            match result {
                Ok(Frame::Item { stream_id, value }) => {
                    if let Some((endpoint, _)) = streams.iter().find(|(_, id)| *id == stream_id) {
                        on_item(endpoint, value);
                    }
                }
                Ok(Frame::Error { stream_id, error }) => {
                    if let Some((endpoint, _)) = streams.iter().find(|(_, id)| *id == stream_id) {
                        if let Some(on_remote) = &on_remote {
                            if !failed_on_end.replace(true) {
                                on_remote(error);
                            }
                            let _ = message_socket.close();
                            return;
                        }
                        let error = error
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("stream failed");
                        message_failed(format!("{endpoint}: {error}"));
                        let _ = message_socket.close();
                    }
                }
                Ok(Frame::End { stream_id }) => {
                    if let Some((endpoint, _)) = streams.iter().find(|(_, id)| *id == stream_id) {
                        if let Some(on_end) = &on_end {
                            failed_on_end.set(true);
                            on_end();
                        } else {
                            message_failed(format!("{endpoint} stream ended"));
                        }
                        let _ = message_socket.close();
                    }
                }
                Ok(Frame::Other) => {}
                Err(error) => {
                    message_failed(error.to_owned());
                    let _ = message_socket.close();
                }
            }
        });
        let close = Closure::<dyn FnMut(CloseEvent)>::new(move |event: CloseEvent| {
            fail(format!("Host event connection closed ({})", event.code()));
        });
        socket.set_onopen(Some(open.as_ref().unchecked_ref()));
        socket.set_onmessage(Some(message.as_ref().unchecked_ref()));
        socket.set_onclose(Some(close.as_ref().unchecked_ref()));
        Ok(Self {
            socket,
            first_stream,
            _open: open,
            _message: message,
            _close: close,
        })
    }
}

impl Drop for Mux {
    fn drop(&mut self) {
        self.socket.set_onopen(None);
        self.socket.set_onmessage(None);
        self.socket.set_onclose(None);
        let _ = self.socket.close();
    }
}

/// Run `future` beside the page; always true in the browser.
pub(crate) fn spawn_background(future: impl std::future::Future<Output = ()> + 'static) -> bool {
    wasm_bindgen_futures::spawn_local(future);
    true
}

/// Origin of the connected Host, which served this page.
pub(crate) fn host_origin() -> Option<&'static str> {
    thread_local! {
        static ORIGIN: Option<&'static str> = web_sys::window()
            .and_then(|window| window.location().origin().ok())
            .map(|origin| &*origin.leak());
    }
    ORIGIN.with(|origin| *origin)
}
