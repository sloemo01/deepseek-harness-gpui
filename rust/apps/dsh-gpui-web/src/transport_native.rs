//! Native unary RPC and WebSocket mux, with the same API as the browser
//! transport. Network I/O runs on tokio; mux callbacks run on gpui's
//! foreground thread, where the browser's DOM events would have run them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use futures::{SinkExt as _, StreamExt as _};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::{self, Message};

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

const MAX_RPC_BYTES: u32 = 1024 * 1024;
/// Largest accepted mux text frame. A follow snapshot carries a whole history
/// window in one frame: 19 MB for a chat with 2,000 subagents.
const MAX_MUX_BYTES: usize = 256 << 20;
/// Connections to the Host kept open between requests.
const IDLE_CONNECTIONS: usize = 8;

/// The owned Host this window talks to: its origin, its `Cookie` header and
/// the runtime that performs the I/O.
pub(crate) struct Connection {
    pub base_url: String,
    pub cookie: String,
    pub runtime: tokio::runtime::Handle,
}

static RUNTIME: OnceLock<tokio::runtime::Handle> = OnceLock::new();
/// The Host connection once it is known: the ready Host, or why it never
/// became ready. Requests issued earlier wait for it.
static CONNECTION: OnceLock<Result<(Connection, reqwest::Client), String>> = OnceLock::new();
static SETTLED: tokio::sync::Notify = tokio::sync::Notify::const_new();

thread_local! {
    static FOREGROUND: RefCell<Option<gpui::ForegroundExecutor>> = const { RefCell::new(None) };
}

/// Make the transport usable before the Host is ready: requests and event
/// streams opened from now on wait for [`connect`] or [`fail`]. Call once, on
/// the gpui main thread.
pub(crate) fn prepare(runtime: tokio::runtime::Handle, foreground: gpui::ForegroundExecutor) {
    let _ = RUNTIME.set(runtime);
    FOREGROUND.with_borrow_mut(|slot| *slot = Some(foreground));
}

/// Bind the transport to a ready Host. Call once, on the gpui main thread.
pub(crate) fn connect(connection: Connection, foreground: gpui::ForegroundExecutor) {
    prepare(connection.runtime.clone(), foreground);
    ready(connection);
}

/// The prepared transport's Host is ready; callable from any thread.
pub(crate) fn ready(connection: Connection) {
    // The Host is on this Mac: a proxy set for the web must not get its calls.
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        // Both ends of a connection count against this process's open files.
        .pool_max_idle_per_host(IDLE_CONNECTIONS)
        .build()
        .expect("http client");
    settle(Ok((connection, client)));
}

/// The Host will never become ready: every waiting and later request fails
/// with `error`.
pub(crate) fn fail(error: String) {
    settle(Err(error));
}

fn settle(outcome: Result<(Connection, reqwest::Client), String>) {
    let _ = CONNECTION.set(outcome);
    SETTLED.notify_waiters();
}

async fn connection() -> Result<&'static (Connection, reqwest::Client), String> {
    loop {
        // Registered before the check, so a settle between the two still wakes it.
        let settled = SETTLED.notified();
        if let Some(outcome) = CONNECTION.get() {
            return outcome.as_ref().map_err(Clone::clone);
        }
        settled.await;
    }
}

fn connected() -> Option<&'static (Connection, reqwest::Client)> {
    CONNECTION.get().and_then(|outcome| outcome.as_ref().ok())
}

/// Spawn fire-and-forget Host I/O on the launcher's Tokio runtime. Returns
/// false before the runtime exists; callers with required delivery must retry.
pub(crate) fn spawn_background(
    future: impl std::future::Future<Output = ()> + Send + 'static,
) -> bool {
    let Some(runtime) = RUNTIME.get() else {
        return false;
    };
    runtime.spawn(future);
    true
}

/// Origin of the connected Host, once connected.
pub(crate) fn host_origin() -> Option<&'static str> {
    connected().map(|(connection, _)| origin(&connection.base_url))
}

/// Cookie header of the connected Host, once connected.
pub(crate) fn host_cookie() -> Option<&'static str> {
    connected().map(|(connection, _)| connection.cookie.as_str())
}

fn absolute(base: &str, url: &str) -> String {
    if url.starts_with("http://") || url.starts_with("https://") {
        url.to_owned()
    } else {
        format!("{}/{}", base.trim_end_matches('/'), url.trim_start_matches('/'))
    }
}

/// `DSH_NATIVE_TRACE_RPC=1` records status and length only. Even a partial
/// response may include sign-in challenges, private settings or user media.
fn trace_rpc() -> bool {
    static TRACE: OnceLock<bool> = OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("DSH_NATIVE_TRACE_RPC").is_some_and(|value| value == "1"))
}

fn origin(base: &str) -> &str {
    base.trim_end_matches('/')
}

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

/// Run one request on tokio and return status, content type and body.
async fn send(
    method: reqwest::Method,
    url: String,
    body: Option<String>,
    limit: u32,
) -> Result<(u16, String, Vec<u8>), String> {
    let (connection, client) = connection().await?;
    connection
        .runtime
        .spawn(send_connected(connection, client, method, url, body, limit))
        .await
        .map_err(|error| error.to_string())?
}

async fn send_connected(
    connection: &Connection,
    client: &reqwest::Client,
    method: reqwest::Method,
    url: String,
    body: Option<String>,
    limit: u32,
) -> Result<(u16, String, Vec<u8>), String> {
    let mut request = client
        .request(method, absolute(&connection.base_url, &url))
        .header(reqwest::header::COOKIE, &connection.cookie)
        .header(reqwest::header::ORIGIN, origin(&connection.base_url));
    if let Some(body) = body {
        request = request
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body);
    }
    let response = request.send().await.map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    if bytes.len() > limit as usize {
        return Err(format!("{url} response exceeded {limit} bytes"));
    }
    Ok((status, content_type, bytes.to_vec()))
}

/// The importer must stream on the Host runtime, with the same origin and
/// owner authorization as post_bytes. Never accept a caller-provided URL.
pub(crate) fn chat_import_request(account: bool) -> Option<reqwest::RequestBuilder> {
    let (connection, client) = connected()?;
    let route = if account { "/api/deepseek-chat-import/account" } else { "/api/deepseek-chat-import/archive" };
    Some(client.post(absolute(&connection.base_url, route))
        .header(reqwest::header::COOKIE, &connection.cookie)
        .header(reqwest::header::ORIGIN, origin(&connection.base_url)))
}

/// POST raw `body` to a Host route; answers status and response text.
pub(crate) async fn post_bytes(url: &str, content_type: &str, body: Vec<u8>) -> Result<(u16, String), String> {
    let (connection, client) = connection().await?;
    let request = client
        .post(absolute(&connection.base_url, url))
        .header(reqwest::header::COOKIE, &connection.cookie)
        .header(reqwest::header::ORIGIN, origin(&connection.base_url))
        .header(reqwest::header::CONTENT_TYPE, content_type)
        .body(body);
    connection
        .runtime
        .spawn(async move {
            let response = request.send().await.map_err(|error| error.to_string())?;
            let status = response.status().as_u16();
            let text = response.text().await.map_err(|error| error.to_string())?;
            Ok((status, text))
        })
        .await
        .map_err(|error| error.to_string())?
}

pub async fn http(method: &str, url: &str) -> Result<(u16, String), String> {
    let (status, _, bytes) = http_bytes(method, url, MAX_RPC_BYTES).await?;
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

pub async fn http_bytes(method: &str, url: &str, limit: u32) -> Result<(u16, String, Vec<u8>), String> {
    let method = reqwest::Method::from_bytes(method.as_bytes()).map_err(|error| error.to_string())?;
    send(method, url.to_owned(), None, limit).await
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

pub async fn call(method: &'static str, args: Value) -> Result<(), String> {
    unary_optional::<serde::de::IgnoredAny>(method, args)
        .await
        .map(|_| ())
}

pub async fn read_file_bytes(session: &str, path: &str) -> Result<Vec<u8>, String> {
    read_related_bytes(session, path, None)
        .await
        .map(|(_, data)| data)
}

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

pub(crate) async fn unary_result_within<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
    limit: u32,
) -> Result<Option<T>, UnaryFailure> {
    unary_result_with_deadline(method, args, limit, None).await
}

/// The deadline covers waiting for the Host, the HTTP request, and reading its body.
pub(crate) async fn unary_result_timed<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
    timeout: Duration,
    _executor: &gpui::BackgroundExecutor,
) -> Result<Option<T>, UnaryFailure> {
    unary_result_with_deadline(method, args, MAX_RPC_BYTES, Some(timeout)).await
}

async fn unary_result_with_deadline<T: DeserializeOwned>(
    method: &'static str,
    args: Value,
    limit: u32,
    timeout: Option<Duration>,
) -> Result<Option<T>, UnaryFailure> {
    let rpc_id = uuid::Uuid::new_v4().to_string();
    let body = json!({
        "type": "client-request",
        "rpcId": rpc_id,
        "method": method,
        "payload": {"args": args},
    });
    let url = format!("/api/{method}");
    let body = Some(body.to_string());
    let (status, _, bytes) = if let Some(timeout) = timeout {
        let runtime = RUNTIME.get().ok_or("desktop Host transport is not prepared")?;
        runtime
            .spawn(async move {
                tokio::time::timeout(timeout, async move {
                    let (connection, client) = connection().await?;
                    send_connected(connection, client, reqwest::Method::POST, url, body, limit).await
                })
                .await
                .map_err(|_| format!("{method} timed out"))?
            })
            .await
            .map_err(|error| error.to_string())??
    } else {
        send(reqwest::Method::POST, url, body, limit).await?
    };
    if trace_rpc() {
        log::info!("rpc {method} -> {status} {} bytes", bytes.len());
    }
    if !(200..300).contains(&status) {
        return Err(format!("{method} returned HTTP {status}").into());
    }
    let envelope: RpcEnvelope<T> =
        serde_json::from_slice(&bytes).map_err(|e| format!("{method}: {e}"))?;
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
    let (status, _, bytes) = send(reqwest::Method::POST, route.clone(), Some(body.to_string()), MAX_RPC_BYTES).await?;
    if !(200..300).contains(&status) {
        return Err(format!("{route} returned HTTP {status}").into());
    }
    let envelope: RpcEnvelope<Value> = serde_json::from_slice(&bytes).map_err(|e| format!("{route}: {e}"))?;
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

/// Parse one mux text frame no larger than `limit` bytes.
fn decode_frame(data: &str, limit: usize) -> Result<Frame, String> {
    if data.is_empty() {
        return Err("non-text mux frame".to_owned());
    }
    if data.len() > limit {
        return Err(format!(
            "mux frame of {} bytes exceeded the {limit}-byte size limit",
            data.len()
        ));
    }
    serde_json::from_str::<Frame>(data).map_err(|_| "invalid mux frame".to_owned())
}

enum SocketEvent {
    Text(tungstenite::Utf8Bytes),
    Closed(String),
}

/// One mux connection. Dropping it closes the socket and stops callbacks.
pub struct Mux {
    first_stream: String,
    uplink: futures::channel::mpsc::UnboundedSender<String>,
    io: tokio::task::AbortHandle,
    _deliver: gpui::Task<()>,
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

    pub fn send(&self, value: Value) -> Result<(), String> {
        let frame = json!({"type": "item", "streamId": self.first_stream, "value": value});
        self.uplink
            .unbounded_send(frame.to_string())
            .map_err(|_| "Host event connection closed".to_owned())
    }

    fn open_inner(
        endpoints: &[(&'static str, Value)],
        on_item: impl Fn(&'static str, Value) + 'static,
        on_error: impl Fn(String) + 'static,
        on_end: Option<impl Fn() + 'static>,
        on_remote: Option<Rc<dyn Fn(Value)>>,
    ) -> Result<Self, String> {
        let runtime = RUNTIME.get().ok_or("desktop Host transport is not prepared")?;
        let foreground = FOREGROUND
            .with_borrow(Clone::clone)
            .ok_or("mux opened off the gpui main thread")?;
        let request = async {
            use tungstenite::client::IntoClientRequest;
            use tungstenite::http::HeaderValue;
            let (connection, _) = connection().await?;
            let base = origin(&connection.base_url);
            let url = format!("{}/api/remote.mux", base.replacen("http", "ws", 1));
            let mut request = url.into_client_request().map_err(|error| error.to_string())?;
            for (name, value) in [("cookie", connection.cookie.as_str()), ("origin", base)] {
                let value = HeaderValue::from_str(value).map_err(|error| error.to_string())?;
                request.headers_mut().insert(name, value);
            }
            Ok::<_, String>(request)
        };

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

        let (uplink, mut uplink_rx) = futures::channel::mpsc::unbounded::<String>();
        let (events, mut events_rx) = futures::channel::mpsc::unbounded::<SocketEvent>();
        let io = runtime.spawn(async move {
            let closed = |events: &futures::channel::mpsc::UnboundedSender<SocketEvent>, why: String| {
                let _ = events.unbounded_send(SocketEvent::Closed(why));
            };
            let request = match request.await {
                Ok(request) => request,
                Err(error) => return closed(&events, error),
            };
            let mut socket = match open_socket(request).await {
                Ok(socket) => socket,
                Err(error) => return closed(&events, format!("Host event connection failed ({error})")),
            };
            for frame in open_frames {
                if let Err(error) = socket.send(Message::text(frame)).await {
                    return closed(&events, error.to_string());
                }
            }
            loop {
                tokio::select! {
                    message = socket.next() => match message {
                        Some(Ok(Message::Text(text))) => {
                            if events.unbounded_send(SocketEvent::Text(text)).is_err() {
                                return;
                            }
                        }
                        Some(Ok(Message::Close(frame))) => {
                            let code = frame.map_or(1005, |frame| u16::from(frame.code));
                            return closed(&events, format!("Host event connection closed ({code})"));
                        }
                        Some(Ok(Message::Binary(_))) => {
                            let _ = events.unbounded_send(SocketEvent::Text(Default::default()));
                        }
                        Some(Ok(_)) => {}
                        Some(Err(error)) => return closed(&events, format!("Host event connection closed ({error})")),
                        None => return closed(&events, "Host event connection closed (1006)".into()),
                    },
                    frame = uplink_rx.next() => match frame {
                        Some(frame) => {
                            if let Err(error) = socket.send(Message::text(frame)).await {
                                return closed(&events, error.to_string());
                            }
                        }
                        None => {
                            let _ = socket.close(None).await;
                            return;
                        }
                    },
                }
            }
        });
        let io = io.abort_handle();
        let stop = io.clone();

        let failed = Rc::new(Cell::new(false));
        let deliver = foreground.spawn(async move {
            let fail = |message: String| {
                if !failed.replace(true) {
                    on_error(message);
                }
            };
            while let Some(event) = events_rx.next().await {
                let data = match event {
                    SocketEvent::Closed(why) => {
                        fail(why);
                        break;
                    }
                    SocketEvent::Text(data) => data,
                };
                let frame = decode_frame(&data, MAX_MUX_BYTES);
                drop(data);
                match frame {
                    Ok(Frame::Item { stream_id, value }) => {
                        if let Some((endpoint, _)) = streams.iter().find(|(_, id)| *id == stream_id) {
                            on_item(endpoint, value);
                        }
                    }
                    Ok(Frame::Error { stream_id, error }) => {
                        if let Some((endpoint, _)) = streams.iter().find(|(_, id)| *id == stream_id) {
                            if let Some(on_remote) = &on_remote {
                                if !failed.replace(true) {
                                    on_remote(error);
                                }
                                break;
                            }
                            let error = error
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("stream failed");
                            fail(format!("{endpoint}: {error}"));
                            break;
                        }
                    }
                    Ok(Frame::End { stream_id }) => {
                        if let Some((endpoint, _)) = streams.iter().find(|(_, id)| *id == stream_id) {
                            if let Some(on_end) = &on_end {
                                failed.set(true);
                                on_end();
                            } else {
                                fail(format!("{endpoint} stream ended"));
                            }
                            break;
                        }
                    }
                    Ok(Frame::Other) => {}
                    Err(error) => {
                        fail(error.to_owned());
                        break;
                    }
                }
            }
            stop.abort();
        });
        Ok(Self {
            first_stream,
            uplink,
            io,
            _deliver: deliver,
        })
    }
}

/// Opens the event socket. Tungstenite limits a single frame on its own, to
/// 16 MB, whatever a message may hold.
async fn open_socket(request: tungstenite::handshake::client::Request) -> tungstenite::Result<Socket> {
    let config = tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(MAX_MUX_BYTES))
        .max_frame_size(Some(MAX_MUX_BYTES));
    let (socket, _) = tokio_tungstenite::connect_async_with_config(request, Some(config), false).await?;
    Ok(socket)
}

impl Drop for Mux {
    fn drop(&mut self) {
        self.io.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, MAX_MUX_BYTES, decode_frame, open_socket};
    use futures::{SinkExt as _, StreamExt as _};
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest as _};

    const PREFIX: &str = r#"{"type":"item","streamId":"s","value":""#;
    const SUFFIX: &str = r#""}"#;

    fn item(bytes: usize) -> String {
        let filler = "x".repeat(bytes - PREFIX.len() - SUFFIX.len());
        format!("{PREFIX}{filler}{SUFFIX}")
    }

    #[test]
    fn a_history_snapshot_over_a_megabyte_is_delivered() {
        let frame = item(3 << 20);
        match decode_frame(&frame, MAX_MUX_BYTES) {
            Ok(Frame::Item { stream_id, value }) => {
                assert_eq!(stream_id, "s");
                let text = frame.len() - PREFIX.len() - SUFFIX.len();
                assert_eq!(value.as_str().map(str::len), Some(text));
            }
            _ => panic!("a 3 MiB item frame must decode"),
        }
    }

    /// The state of a chat with 2,000 subagents took 18.7 MB.
    #[test]
    fn a_snapshot_of_thousands_of_subagents_arrives_in_one_frame() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let host = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = host.local_addr().unwrap();
            let bytes = 40 << 20;
            let sending = tokio::spawn(async move {
                let (stream, _) = host.accept().await.unwrap();
                let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
                socket.send(Message::text(item(bytes))).await.unwrap();
                socket
            });
            let request = format!("ws://{address}/").into_client_request().unwrap();
            let mut socket = open_socket(request).await.unwrap();
            let frame = socket.next().await.unwrap().unwrap().into_text().unwrap();
            assert_eq!(frame.len(), bytes);
            assert!(matches!(decode_frame(&frame, MAX_MUX_BYTES), Ok(Frame::Item { .. })));
            sending.await.unwrap();
        });
    }

    #[test]
    fn a_frame_over_the_limit_names_its_size() {
        let frame = item(64);
        let Err(error) = decode_frame(&frame, 63) else {
            panic!("a frame over the limit must be rejected");
        };
        assert_eq!(
            error,
            "mux frame of 64 bytes exceeded the 63-byte size limit"
        );
        assert!(decode_frame(&frame, 64).is_ok());
    }
}
