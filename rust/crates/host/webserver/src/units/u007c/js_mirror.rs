//! Mirror of captured legacy-JS web route registrations into the canonical
//! native [`WebServer`] route tables.
//!
//! In the TypeScript oracle, host plugins call `ctx.webServer.register`
//! against the live service during `apply`. In the hybrid runtime those
//! plugins execute inside the isolated Node compatibility worker, so the
//! worker projects the registration surface, captures each oracle route
//! projection verbatim, and keeps the handler/resource closures live
//! in-process. This module is the native half of that seam: every capture
//! becomes one canonical route whose resource body dispatches back into the
//! worker through the bridge, preserving the oracle's routing behavior
//! because the same JavaScript closures perform it.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use base64::Engine as _;
use dsh_cordis::js_bridge::{
    JsBridge, JsWebIndexTapCapture, JsWebPeer, JsWebRouteCapture, JsWebRouteMirror,
    JsWebRouteRequest, JsWebUpgradeCapture, JsWebUpgradeRequest, JsWebUpgradeSocketSink,
};
use dsh_prelude::async_trait;

use super::server::{
    AsyncIndexTap, RegistrationGuard, WebAuthPolicy, WebAuthenticationRule, WebBodyStream, WebGate, WebResourceRoute,
    WebResponse, WebRouteKind, WebServer, WebUpgradeRoute, WebUpgradeSocket, resource, web_upgrade_socket_pair,
};

/// Native mirror sink bound to one [`WebServer`].
///
/// Registrations are retained for exactly the server composition lifetime,
/// matching the disposal ownership documented on the tool mirror: the native
/// runtime's shutdown disposes every fiber before the server is dropped, and
/// a disposed worker callback fails loud on invocation instead of serving
/// stale behavior.
pub struct WebServerRouteMirror {
    server: Arc<WebServer>,
    registrations: Mutex<HashMap<String, RegistrationGuard>>,
}

impl WebServerRouteMirror {
    pub fn new(server: Arc<WebServer>) -> Arc<Self> {
        Arc::new(Self {
            server,
            registrations: Mutex::new(HashMap::new()),
        })
    }

    /// Number of live mirrored registrations, exposed for interop diagnostics.
    pub fn mirrored_count(&self) -> usize {
        self.registrations
            .lock()
            .expect("web route mirror poisoned")
            .len()
    }
}

fn auth_rule_projection(auth: Option<&str>) -> Result<WebAuthenticationRule, String> {
    match auth {
        Some("anonymous") => Ok(WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous)),
        Some("deny") => Ok(WebAuthenticationRule::Fixed(WebAuthPolicy::Deny)),
        // Oracle authPolicy: an omitted rule is 'required'.
        Some("required") | None => Ok(WebAuthenticationRule::Fixed(WebAuthPolicy::Required)),
        // A rule the plugin wrote as a function; the worker applies it.
        Some("route") => Ok(WebAuthenticationRule::Route),
        Some(other) => Err(format!(
            "unsupported web route auth policy projection {other:?}"
        )),
    }
}

/// Who the plugin's own code learns is calling. As in the original, a route
/// that asks for no sign-in is told of nobody, even if the caller has one.
fn told_peer(auth: &WebAuthenticationRule, peer: Option<super::server::WebPeer>) -> Option<super::server::WebPeer> {
    peer.filter(|_| !matches!(auth, WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous)))
}

fn auth_rule(capture: &JsWebRouteCapture) -> Result<WebAuthenticationRule, String> {
    auth_rule_projection(capture.auth.as_deref())
}

fn peer_projection(peer: &Option<super::server::WebPeer>) -> Option<JsWebPeer> {
    peer.as_ref().map(|peer| JsWebPeer {
        id: peer.id.clone(),
        signal_aborted: peer.signal.is_cancelled(),
        principal_kind: peer.principal_kind.clone(),
    })
}

/// A way for an answer to reach its client while the plugin still writes it.
/// Dropped before the answer ended, it tells the plugin that the client left.
fn answer_stream(bridge: &Arc<dyn JsBridge>) -> Option<(String, WebBodyStream)> {
    let (io, socket) = web_upgrade_socket_pair();
    let id = socket.id().to_owned();
    bridge
        .attach_web_upgrade_socket(&id, Arc::new(MirroredUpgradeSocketSink { socket }))
        .inspect_err(|error| dsh_prelude::tracing::debug!(%error, "plugin answers come back whole"))
        .ok()?;
    let (bridge, stream_id) = (bridge.clone(), id.clone());
    let stream = WebBodyStream::new(io.outbound, move |over| {
        bridge.detach_web_upgrade_socket(&stream_id);
        if !over && let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move { bridge.push_web_upgrade_socket_event(&stream_id, "gone", None).await });
        }
    });
    Some((id, stream))
}

/// What the worker's callback answers to `request`; `None` when it leaves the
/// request to the host's own routes. `streams` tells whether the caller can
/// pass on an answer that is still being written.
async fn answer(
    bridge: &Arc<dyn JsBridge>,
    callback_id: &str,
    request: super::server::WebResourceRequest,
    peer: &Option<super::server::WebPeer>,
    streams: bool,
) -> Option<WebResponse> {
    let body_base64 = if request.body.is_empty() {
        None
    } else {
        Some(base64::engine::general_purpose::STANDARD.encode(&request.body))
    };
    let (stream_id, stream) = if streams { answer_stream(bridge) } else { None }.unzip();
    let wire = JsWebRouteRequest {
        method: request.method,
        url: request.url,
        headers: request.headers,
        body_base64,
        peer: peer_projection(peer),
        remote_addr: request.remote_addr,
        local_addr: request.local_addr,
        stream_id,
    };
    let answered = bridge.invoke_web_route(callback_id, wire).await;
    if let Ok(response) = &answered
        && response.streamed
    {
        return Some(WebResponse {
            status: response.status,
            status_text: response.status_text.clone(),
            headers: response.headers.clone(),
            body: Vec::new(),
            body_file: None,
            body_stream: stream,
        });
    }
    if answered.is_ok()
        && let Some(stream) = stream
    {
        stream.unused();
    }
    match answered {
        Ok(response) if response.passed => None,
        Ok(response) => {
            let body = match (&response.body_file, response.body_base64.as_deref()) {
                (Some(file), _) => {
                    let body = dsh_prelude::tokio::fs::read(file).await;
                    let _ = dsh_prelude::tokio::fs::remove_file(file).await;
                    match body {
                        Ok(body) => body,
                        Err(error) => {
                            dsh_prelude::tracing::warn!(%error, "a large web answer was lost");
                            return Some(WebResponse::empty(500));
                        }
                    }
                }
                (None, Some(encoded)) => {
                    base64::engine::general_purpose::STANDARD.decode(encoded).unwrap_or_default()
                }
                (None, None) => Vec::new(),
            };
            Some(WebResponse {
                status: response.status,
                status_text: response.status_text,
                headers: response.headers,
                body,
                body_file: None,
                body_stream: None,
            })
        }
        // Oracle: a route failure before headers are written is
        // the last-resort 400 answer, logged as a warning rather
        // than terminating the process.
        Err(error) => {
            dsh_prelude::tracing::warn!(%error, "mirrored web route resource failed");
            Some(WebResponse::empty(400))
        }
    }
}

struct MirroredUpgradeSocketSink {
    socket: Arc<WebUpgradeSocket>,
}

#[async_trait]
impl JsWebUpgradeSocketSink for MirroredUpgradeSocketSink {
    async fn write(&self, bytes: Vec<u8>) -> Result<(), String> {
        self.socket.write(bytes).await
    }

    async fn end(&self) -> Result<(), String> {
        self.socket.end().await
    }

    async fn destroy(&self) -> Result<(), String> {
        self.socket.destroy().await
    }

    async fn pause(&self) -> Result<(), String> {
        self.socket.pause_read();
        Ok(())
    }

    async fn resume(&self) -> Result<(), String> {
        self.socket.resume_read();
        Ok(())
    }
}

impl JsWebRouteMirror for WebServerRouteMirror {
    fn mirror_route(
        &self,
        capture: &JsWebRouteCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<(), String> {
        let auth = auth_rule(capture)?;
        let callback_id = capture.callback_id.clone();
        let hooks = bridge.clone();
        let rule = auth.clone();
        let resource = resource(move |request, peer| {
            let bridge = bridge.clone();
            let callback_id = callback_id.clone();
            let peer = told_peer(&rule, peer);
            async move {
                answer(&bridge, &callback_id, request, &peer, true)
                    .await
                    .unwrap_or_else(|| WebResponse::empty(404))
            }
        });
        let guard = match capture.kind.as_str() {
            // The listeners of `webserver/request`, asked before any route.
            "request" => {
                let callback_id = capture.callback_id.clone();
                Ok(self.server.on_request(Arc::new(move |request| {
                    let bridge = hooks.clone();
                    let callback_id = callback_id.clone();
                    Box::pin(async move { answer(&bridge, &callback_id, request, &None, true).await })
                })))
            }
            "api-request" | "upgrade" => {
                let callback_id = capture.callback_id.clone();
                let gate = if capture.kind == "upgrade" { WebGate::Upgrade } else { WebGate::Api };
                Ok(self.server.on_gate(gate, Arc::new(move |request, peer| {
                    let bridge = hooks.clone();
                    let callback_id = callback_id.clone();
                    Box::pin(async move { answer(&bridge, &callback_id, request, &peer, gate == WebGate::Api).await })
                })))
            }
            "exact" | "prefix" => {
                let kind = if capture.kind == "exact" {
                    WebRouteKind::Exact
                } else {
                    WebRouteKind::Prefix
                };
                let route = WebResourceRoute {
                    kind,
                    path: capture.path.clone(),
                    resource,
                    auth,
                };
                if capture.resource_style {
                    self.server.register(route)
                } else {
                    self.server.register_handler_resource(route)
                }
            }
            "fallback" => {
                if capture.resource_style {
                    self.server.register_fallback(resource, auth)
                } else {
                    self.server.register_fallback_handler(resource, auth)
                }
            }
            other => {
                return Err(format!("unsupported web route kind projection {other:?}"));
            }
        }
        .map_err(|error| error.to_string())?;
        let mut registrations = self
            .registrations
            .lock()
            .expect("web route mirror poisoned");
        if registrations.contains_key(&capture.callback_id) {
            return Err(format!(
                "duplicate web capture callback id {:?}",
                capture.callback_id
            ));
        }
        registrations.insert(capture.callback_id.clone(), guard);
        Ok(())
    }

    fn mirror_upgrade(
        &self,
        capture: &JsWebUpgradeCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<(), String> {
        let auth = auth_rule_projection(capture.auth.as_deref())?;
        let callback_id = capture.callback_id.clone();
        let rule = auth.clone();
        let handler = Arc::new(move |mut invocation: super::server::WebUpgradeInvocation| {
            let bridge = bridge.clone();
            let callback_id = callback_id.clone();
            invocation.peer = told_peer(&rule, invocation.peer.take());
            Box::pin(async move {
                let socket = invocation.socket.clone();
                let socket_id = socket.id().to_owned();
                let sink = Arc::new(MirroredUpgradeSocketSink {
                    socket: socket.clone(),
                });
                if let Err(error) = bridge.attach_web_upgrade_socket(&socket_id, sink) {
                    dsh_prelude::tracing::warn!(%error, "mirrored web upgrade socket attach failed");
                    let _ = socket.destroy().await;
                    return;
                }

                // Forward transport bytes into the worker for the socket's
                // whole lifetime. The socket read channel itself is bounded;
                // when full, the transport read task waits and TCP receive
                // backpressure — not process memory — absorbs the peer's rate.
                let forward_bridge = bridge.clone();
                let forward_socket = socket.clone();
                let forward_id = socket_id.clone();
                tokio::spawn(async move {
                    loop {
                        forward_socket.wait_read_resumed().await;
                        match forward_socket.read().await {
                            Ok(Some(chunk)) => {
                                let encoded =
                                    base64::engine::general_purpose::STANDARD.encode(chunk);
                                if forward_bridge
                                    .push_web_upgrade_socket_event(
                                        &forward_id,
                                        "data",
                                        Some(encoded),
                                    )
                                    .await
                                    .is_err()
                                {
                                    forward_bridge.detach_web_upgrade_socket(&forward_id);
                                    forward_socket.mark_destroyed();
                                    break;
                                }
                            }
                            Ok(None) => {
                                // Peer EOF is the oracle Duplex readable half-close only.
                                // The write sink stays attached until the worker ends or
                                // destroys its side; bytes may legitimately continue outward.
                                let _ = forward_bridge
                                    .push_web_upgrade_socket_event(&forward_id, "end", None)
                                    .await;
                                break;
                            }
                            Err(error) => {
                                let _ = forward_bridge
                                    .push_web_upgrade_socket_event(
                                        &forward_id,
                                        "error",
                                        Some(error),
                                    )
                                    .await;
                                forward_bridge.detach_web_upgrade_socket(&forward_id);
                                forward_socket.mark_destroyed();
                                break;
                            }
                        }
                    }
                });

                let head_base64 = if invocation.head.is_empty() {
                    None
                } else {
                    Some(base64::engine::general_purpose::STANDARD.encode(&invocation.head))
                };
                let wire = JsWebUpgradeRequest {
                    method: invocation
                        .request
                        .method
                        .unwrap_or_else(|| "GET".to_owned()),
                    url: invocation.request.url,
                    headers: invocation.request.headers,
                    head_base64,
                    socket_id: Some(socket_id.clone()),
                    peer: peer_projection(&invocation.peer),
                    remote_addr: invocation.request.remote_addr,
                };
                // Oracle: upgrade dispatch owns the socket after admission;
                // a handler failure ends the exchange rather than leaking
                // into other routes.
                if let Err(error) = bridge.invoke_web_upgrade(&callback_id, wire).await {
                    dsh_prelude::tracing::warn!(%error, "mirrored web upgrade handler failed");
                    bridge.detach_web_upgrade_socket(&socket_id);
                    let _ = socket.destroy().await;
                }
            }) as super::server::BoxedWebFuture<()>
        });
        let guard = self
            .server
            .register_upgrade(WebUpgradeRoute {
                path: capture.path.clone(),
                handler,
                auth,
            })
            .map_err(|error| error.to_string())?;
        let mut registrations = self
            .registrations
            .lock()
            .expect("web route mirror poisoned");
        if registrations.contains_key(&capture.callback_id) {
            return Err(format!(
                "duplicate web capture callback id {:?}",
                capture.callback_id
            ));
        }
        registrations.insert(capture.callback_id.clone(), guard);
        Ok(())
    }

    fn mirror_index_tap(
        &self,
        capture: &JsWebIndexTapCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<(), String> {
        let callback_id = capture.callback_id.clone();
        let tap: AsyncIndexTap = Arc::new(move |html| {
            let bridge = bridge.clone();
            let callback_id = callback_id.clone();
            Box::pin(async move {
                bridge
                    .invoke_web_index_tap(&callback_id, &html)
                    .await
                    .map_err(|error| anyhow::anyhow!(error.to_string()))
            })
        });
        let guard = self.server.tap_index_async(tap);
        let mut registrations = self
            .registrations
            .lock()
            .expect("web route mirror poisoned");
        if registrations.contains_key(&capture.callback_id) {
            return Err(format!(
                "duplicate web capture callback id {:?}",
                capture.callback_id
            ));
        }
        registrations.insert(capture.callback_id.clone(), guard);
        Ok(())
    }

    fn dispose_capture(&self, callback_id: &str) -> Result<(), String> {
        self.registrations
            .lock()
            .expect("web route mirror poisoned")
            .remove(callback_id)
            .map(|guard| {
                drop(guard);
            })
            .ok_or_else(|| format!("unknown web capture callback id {callback_id:?}"))
    }

    fn worker_exited(&self) {
        let ended = std::mem::take(&mut *self.registrations.lock().expect("web route mirror poisoned"));
        drop(ended);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u007c::server::{
        WebAdmission, WebAuthRequest, WebCompression, WebPeer, WebResourceRequest, WebServerConfig,
        WebServerError, WebTransport, WebUpgradeInvocation, WebUpgradeSocketCommand,
        WebUpgradeSocketIo, web_upgrade_socket_pair,
    };
    use dsh_cordis::js_bridge::{
        JS_WEB_ROUTE_MIRROR_SERVICE_KEY, JsBridgePlugin, JsBridgeProvider, JsPluginSpec,
        JsWebRouteMirrorService, NodeJsBridge,
    };
    use dsh_cordis::{Context, Plugin, Runtime};
    use dsh_prelude::async_trait;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(label: &str) -> std::path::PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "dsh-web-route-mirror-{label}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn config() -> WebServerConfig {
        WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            tls: None,
            compression: WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        }
    }

    struct MirrorProvider {
        server: Arc<WebServer>,
        mirror: Arc<WebServerRouteMirror>,
    }

    #[async_trait]
    impl Plugin for MirrorProvider {
        fn name(&self) -> &'static str {
            "web-route-mirror-provider"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            // The oracle composition provides the live webserver service
            // itself; its presence is what the worker's capture-projection
            // installation and the inject gate consume.
            ctx.provide("webServer", self.server.clone())?;
            // The production composition also owns a connection service. Only
            // its presence crosses this fixture scope; the worker installs the
            // oracle-shaped projection used by legacy admission fences.
            ctx.provide("connection", Arc::new(0_u8))?;
            let mirror: Arc<dyn JsWebRouteMirror> = self.mirror.clone();
            ctx.provide(
                JS_WEB_ROUTE_MIRROR_SERVICE_KEY,
                Arc::new(JsWebRouteMirrorService(mirror)),
            )?;
            Ok(())
        }
    }

    fn read(method: &str, url: &str, body: &[u8]) -> WebResourceRequest {
        WebResourceRequest {
            method: method.into(),
            url: url.into(),
            headers: vec![("host".into(), "127.0.0.1".into())],
            body: body.to_vec(),
            signal: None,
            remote_addr: None,
            local_addr: None,
        }
    }

    /// As an MCP sign-in does: a listener added after start answers the page the
    /// browser returns to, hands every other request on, and then goes away.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn js_listeners_of_web_requests_answer_before_the_routes() {
        let dir = temp_dir("request");
        std::fs::write(
            dir.join("listen.mjs"),
            r#"
export const name = 'listen-fixture';
export const inject = ['webServer'];
export function apply(ctx) {
  const seen = [];
  ctx.effect(() => ctx.webServer.register({
    kind: 'prefix', path: '/control', auth: 'anonymous',
    handler: async (req, res) => {
      if (req.url === '/control/add') {
        const remove = ctx.on('webserver/request', async (request, response, next) => {
          seen.push(request.url);
          const url = new URL(request.url, `http://${request.headers.host}`);
          if (url.pathname === '/back/one') { response.writeHead(200, { 'x-by': 'first' }).end(url.searchParams.get('code')); remove(); return; }
          await next();
        });
        ctx.on('webserver/request', (request, response, next) => {
          if (request.url === '/broken') throw new Error('no');
          return next();
        }, { prepend: true });
      }
      res.writeHead(200).end(JSON.stringify(seen));
    },
  }));
}
"#,
        )
        .unwrap();
        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default()))).await.unwrap();
        runtime
            .mount(&MirrorProvider { server: server.clone(), mirror: mirror.clone() })
            .await
            .unwrap();
        let spec = JsPluginSpec::new("listen-fixture", "./listen.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        assert!(!server.has_request_hooks());

        server.serve_http(read("GET", "/control/add", &[])).await;
        for _ in 0..200 {
            if server.has_request_hooks() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(mirror.mirrored_count(), 2, "one route, and one hook for both listeners");
        assert!(server.run_request_hooks(&read("GET", "/elsewhere?a=1", &[])).await.is_none());
        assert_eq!(server.run_request_hooks(&read("GET", "/broken", &[])).await.unwrap().status, 400);
        let page = server.run_request_hooks(&read("GET", "/back/one?code=abc", &[])).await.unwrap();
        assert_eq!((page.status, page.body.as_slice()), (200, &b"abc"[..]));
        assert!(page.headers.contains(&("x-by".into(), "first".into())));
        assert!(server.run_request_hooks(&read("GET", "/back/one?code=abc", &[])).await.is_none());
        let seen = server.serve_http(read("GET", "/control/seen", &[])).await;
        assert_eq!(seen.body, br#"["/elsewhere?a=1","/back/one?code=abc"]"#);
    }

    /// Listeners see what the host has admitted, with its peer, and may refuse
    /// it; a connection they closed is refused with the status they wrote.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn js_listeners_may_refuse_admitted_calls_and_connections() {
        let dir = temp_dir("gates");
        std::fs::write(
            dir.join("gates.mjs"),
            r#"
export const name = 'gates-fixture';
export const inject = ['webServer'];
export function apply(ctx) {
  ctx.on('connection/request', async (request, response, next) => {
    if (request.url === '/api/one') { response.writeHead(429).end('later'); return; }
    await next();
  });
  ctx.on('webserver/upgrade', (request, socket, head, peer, next) => {
    if (request.url === '/full') { socket.end('HTTP/1.1 503 Service Unavailable\r\nconnection: close\r\n\r\nbusy'); return; }
    if (request.url === '/cut') { socket.destroy(); return; }
    if (peer.id !== 'p1' || head.length !== 0) return;
    return next();
  });
}
"#,
        )
        .unwrap();
        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default()))).await.unwrap();
        runtime.mount(&MirrorProvider { server: server.clone(), mirror }).await.unwrap();
        assert!(!server.has_gate(WebGate::Api) && !server.has_gate(WebGate::Upgrade));
        let spec = JsPluginSpec::new("gates-fixture", "./gates.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        for _ in 0..200 {
            if server.has_gate(WebGate::Api) && server.has_gate(WebGate::Upgrade) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let peer = WebPeer {
            id: "p1".into(),
            signal: Default::default(),
            principal_kind: Some("owner".into()),
        };
        let ask = async |gate, url: &str| {
            let answer = server.pass_gate(gate, &read("GET", url, &[]), Some(&peer)).await;
            answer.map(|answer| (answer.status, String::from_utf8(answer.body).unwrap()))
        };
        assert_eq!(ask(WebGate::Api, "/api/one").await, Some((429, "later".into())));
        assert_eq!(ask(WebGate::Api, "/api/two").await, None);
        assert_eq!(ask(WebGate::Upgrade, "/api/one").await, None);
        assert_eq!(ask(WebGate::Upgrade, "/full").await, Some((503, "busy".into())));
        assert_eq!(ask(WebGate::Upgrade, "/cut").await, Some((403, String::new())));
        runtime.shutdown().await;
    }

    /// What a listener keeps in an `AsyncLocalStorage` around `next()` reaches the
    /// handler of the address, as dsh-email expects of its draft page.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_exact_address_is_answered_inside_the_connection_listeners() {
        let dir = temp_dir("inside");
        std::fs::write(
            dir.join("inside.mjs"),
            r#"
import { AsyncLocalStorage } from 'node:async_hooks';
const caller = new AsyncLocalStorage();
export const name = 'inside-fixture';
export const inject = ['webServer', 'connection'];
export function apply(ctx) {
  const fetch = async (request) => new Response(`${caller.getStore()} ${await request.text()}`);
  for (const path of ['/api/inside/who', '/api/inside/closed']) {
    ctx.connection.fetch.register({ path, methods: ['POST'], requestBody: 'buffered', fetch });
  }
  ctx.on('connection/request', (request, response, next) => {
    if (request.url === '/api/inside/closed') { response.writeHead(429).end('later'); return; }
    return caller.run(request.headers.cookie, next);
  });
}
"#,
        )
        .unwrap();
        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default()))).await.unwrap();
        runtime.mount(&MirrorProvider { server: server.clone(), mirror }).await.unwrap();
        let owner = WebPeer {
            id: "p1".into(),
            signal: Default::default(),
            principal_kind: Some("owner".into()),
        };
        let _auth_seat = server.on_authorize(Arc::new(move |request: &WebAuthRequest, _| {
            let signed_in = request.headers.iter().any(|(name, _)| name == "cookie");
            Some(if signed_in { WebAdmission::allow(Some(owner.clone())) } else { WebAdmission::deny(401) })
        }));
        let spec = JsPluginSpec::new("inside-fixture", "./inside.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        let ask = async |url: &str, cookie: Option<&str>| {
            let mut request = read("POST", url, b"hello");
            request.headers.extend(cookie.map(|cookie| ("cookie".into(), cookie.into())));
            let answer = server.serve_http(request).await;
            (answer.status, String::from_utf8(answer.body).unwrap())
        };
        assert_eq!(ask("/api/inside/who", Some("who=ann")).await, (200, "who=ann hello".into()));
        assert_eq!(ask("/api/inside/closed", Some("who=ann")).await, (429, "later".into()));
        assert_eq!(ask("/api/inside/who", None).await.0, 401);
        runtime.shutdown().await;
    }

    /// One long line would end the worker, and with it every plugin.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_very_large_answer_arrives_and_the_plugins_keep_running() {
        let dir = temp_dir("large");
        std::fs::write(
            dir.join("large.mjs"),
            r#"
import { createRequire } from 'node:module';
export const name = 'large-fixture';
export const inject = ['webServer'];
const large = Buffer.alloc(33 * 1024 * 1024, 'ab');
export function apply(ctx) {
  let files = 0;
  const add = (path, route) => ctx.effect(() => ctx.webServer.register({ kind: 'exact', path, auth: 'anonymous', ...route }));
  add('/large/handler', { handler: async (req, res) => { files += 1; res.writeHead(200, { 'x-by': 'handler' }).end(large); } });
  add('/large/resource', { resource: async (request) => { files += 1; return new Response(large, { status: new URL(request.url).host === 'x' ? 201 : 200 }); } });
  add('/large/count', { handler: async (req, res) => { res.end(String(files)); } });
  // As a plugin looks for the idle time of the Mac.
  add('/idle', { handler: async (req, res) => {
    const { powerMonitor } = createRequire(import.meta.url)('electron');
    res.end(JSON.stringify({ idle: typeof powerMonitor?.getSystemIdleTime === 'function' }));
  } });
}
"#,
        )
        .unwrap();
        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default()))).await.unwrap();
        runtime.mount(&MirrorProvider { server: server.clone(), mirror }).await.unwrap();
        let spec = JsPluginSpec::new("large-fixture", "./large.mjs").with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        for (path, status) in [("/large/handler", 200), ("/large/resource", 201)] {
            let answer = server.serve_http(read("GET", path, &[])).await;
            let body = match answer.body_stream {
                Some(stream) => stream.read_to_end().await.unwrap(),
                None => answer.body,
            };
            assert_eq!((answer.status, body.len()), (status, 33 * 1024 * 1024), "{path}");
            assert!(body.starts_with(b"abab"));
        }
        assert_eq!(server.serve_http(read("GET", "/large/count", &[])).await.body, b"2", "the same worker");
        assert_eq!(server.serve_http(read("GET", "/idle", &[])).await.body, br#"{"idle":false}"#);
        runtime.shutdown().await;
    }

    /// Event streams stay open for as long as a page is, and their plugin stops
    /// its timers when the page is gone.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_client_reads_an_answer_while_the_plugin_writes_it() {
        let dir = temp_dir("events");
        std::fs::write(
            dir.join("events.mjs"),
            r#"
export const name = 'events-fixture';
export const inject = ['webServer'];
export function apply(ctx) {
  const heard = [];
  const add = (path, handler) => ctx.effect(() => ctx.webServer.register({ kind: 'exact', path, auth: 'anonymous', handler }));
  add('/events', (req, res) => {
    res.writeHead(200, { 'content-type': 'text/event-stream' });
    let count = 0;
    const say = () => res.write(`data: ${++count};`);
    say();
    const timer = setInterval(say, 5);
    req.on('close', () => { clearInterval(timer); heard.push('request'); });
    res.on('close', () => heard.push(`answer ${res.writableEnded}`));
  });
  add('/slow', async (req, res) => {
    res.on('close', () => heard.push('slow'));
    await new Promise((resolve) => setTimeout(resolve, 60_000));
  });
  add('/large', async (req, res) => {
    let waited = false;
    for (let i = 0; i < 100; i += 1) if (!res.write(Buffer.alloc(64 * 1024, 97))) { waited = true; await new Promise((go) => res.once('drain', go)); }
    res.end(waited ? '!' : '?');
  });
  add('/heard', (req, res) => { res.end(heard.sort().join()); });
  add('/crash', (req, res) => { res.write('x'); setTimeout(() => { throw new Error('test crash'); }, 40); });
}
"#,
        )
        .unwrap();
        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default()))).await.unwrap();
        runtime.mount(&MirrorProvider { server: server.clone(), mirror }).await.unwrap();
        let spec = JsPluginSpec::new("events-fixture", "./events.mjs").with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        let ask = async |path: &str| server.serve_http(read("GET", path, &[])).await;
        let heard = async |wanted: &str| {
            for _ in 0..500 {
                if ask("/heard").await.body == wanted.as_bytes() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            String::from_utf8(ask("/heard").await.body).unwrap()
        };

        let answer = ask("/events").await;
        assert_eq!((answer.status, answer.headers), (200, vec![("content-type".into(), "text/event-stream".into())]));
        let events = answer.body_stream.unwrap();
        let mut text = String::new();
        while !text.contains("data: 3;") {
            let piece = std::future::poll_fn(|cx| events.poll_piece(cx)).await.unwrap().unwrap();
            text.push_str(&String::from_utf8(piece).unwrap());
        }
        assert!(text.starts_with("data: 1;data: 2;"), "{text}");
        assert_eq!(heard("").await, "", "the page is still there");
        drop(events);
        assert_eq!(heard("answer false,request").await, "answer false,request");
        // Gone before the plugin wrote anything.
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), ask("/slow")).await.is_err());
        assert_eq!(heard("answer false,request,slow").await, "answer false,request,slow");

        let large = ask("/large").await.body_stream.unwrap().read_to_end().await.unwrap();
        assert_eq!((large.len(), large.last()), (100 * 64 * 1024 + 1, Some(&b'!')));
        // The end of the plugins is no end of the answer.
        let broken = ask("/crash").await.body_stream.unwrap().read_to_end().await;
        assert_eq!(broken.unwrap_err().to_string(), "the plugin broke off its answer");
        runtime.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn routes_of_a_worker_that_crashed_are_free_for_the_next_one() {
        let dir = temp_dir("crash");
        std::fs::write(
            dir.join("crash.mjs"),
            r#"
export const name = 'crash-fixture';
export const inject = ['webServer'];
export function apply(ctx) {
  const answer = async (req, res) => { res.writeHead(200).end('up'); };
  ctx.effect(() => ctx.webServer.register({
    kind: 'exact', path: '/crash', auth: 'anonymous',
    handler: async (req, res) => {
      await answer(req, res);
      setTimeout(() => { throw new Error('test crash'); }, 20);
    },
  }));
  // Registered after the activation was reported.
  setTimeout(() => ctx.webServer.register({ kind: 'exact', path: '/later', auth: 'anonymous', handler: answer }), 20);
}
"#,
        )
        .unwrap();
        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let count = async |wanted: usize| {
            for _ in 0..500 {
                if mirror.mirrored_count() == wanted {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            mirror.mirrored_count()
        };
        for _ in 0..2 {
            let mut runtime = Runtime::new();
            runtime.mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default()))).await.unwrap();
            runtime
                .mount(&MirrorProvider { server: server.clone(), mirror: mirror.clone() })
                .await
                .unwrap();
            let spec = JsPluginSpec::new("crash-fixture", "./crash.mjs")
                .with_base_url(dir.to_string_lossy().into_owned());
            runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
            assert_eq!(count(2).await, 2);
            assert_eq!(server.serve_http(read("GET", "/crash", &[])).await.body, b"up");
            assert_eq!(count(0).await, 0, "the ended worker cannot remove its routes");
            runtime.shutdown().await;
        }
    }

    /// The report arrives before the exit, and names the plugin whose code it
    /// was also when only the stack of the error tells.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_host_learns_which_plugin_ended_the_worker() {
        let dir = temp_dir("blame");
        for (folder, name) in [("bad", "bad"), ("bad thing", "good")] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            std::fs::write(
                dir.join(folder).join("index.mjs"),
                r#"
import { EventEmitter } from 'node:events';
export const name = 'NAME-fixture';
export const inject = ['webServer'];
export function apply(ctx) {
  const go = new EventEmitter();
  setInterval(() => go.emit('tick'), 5);
  let own;
  go.on('tick', () => { const run = own; own = undefined; run?.(); });
  const ways = {
    // In the plugin's own time.
    timer: () => { own = () => { throw 'no stack'; }; },
    exit: () => { own = () => process.exit(3); },
    // While the web host calls it.
    request: () => { setTimeout(() => { throw new Error('in a request'); }, 5); },
  };
  ctx.effect(() => ctx.webServer.register({ kind: 'prefix', path: '/NAME', auth: 'anonymous',
    handler: async (req, res) => { ways[req.url.split('/').at(-1)](); res.end('ok'); } }));
}
"#
                .replace("NAME", name),
            )
            .unwrap();
        }
        for (path, message) in [
            ("/bad/timer", "no stack"),
            ("/good/exit", "it ended the process of the plugins with code 3"),
            ("/good/request", "in a request"),
        ] {
            let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
            let server = WebServer::new(config()).unwrap();
            let mirror = WebServerRouteMirror::new(server.clone());
            let bridge = Arc::new(NodeJsBridge::default());
            bridge.add_notify_listener(Arc::new(move |notify| {
                if notify["event"] == "worker/uncaught" {
                    tell.send(notify["args"][0].clone()).unwrap();
                }
            }));
            let mut runtime = Runtime::new();
            runtime.mount(&JsBridgeProvider::new(bridge.clone())).await.unwrap();
            runtime.mount(&MirrorProvider { server: server.clone(), mirror: mirror.clone() }).await.unwrap();
            for (id, folder) in [("bad", "bad"), ("good", "bad thing")] {
                let spec = JsPluginSpec::new(id, "./index.mjs").with_base_url(dir.join(folder).to_string_lossy().into_owned());
                runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
            }
            assert_eq!(server.serve_http(read("GET", path, &[])).await.status, 200);
            let row = path.split('/').nth(1).unwrap();
            let said = tokio::time::timeout(std::time::Duration::from_secs(10), told.recv()).await.unwrap().unwrap();
            assert_eq!(said, serde_json::json!({"row": row, "message": message}), "{path}");
            for _ in 0..500 {
                if mirror.mirrored_count() == 0 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            assert_eq!(mirror.mirrored_count(), 0, "the worker ended");
            assert!(told.try_recv().is_err(), "said once");
            runtime.shutdown().await;
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn captured_js_web_routes_serve_through_native_tables() {
        let dir = temp_dir("serve");
        std::fs::write(
            dir.join("hub.mjs"),
            r#"
export const name = 'hub-fixture';
export const inject = ['webServer', 'connection'];
export function apply(ctx) {
  ctx.effect(() => {
    const disposers = [];
    disposers.push(ctx.webServer.register({
      kind: 'exact',
      path: '/hub/entries',
      auth: 'anonymous',
      resource: async (request) => {
        return new Response(JSON.stringify({ method: request.method, url: request.url }), {
          status: 200,
          headers: { 'content-type': 'application/json' },
        });
      },
    }));
    disposers.push(ctx.webServer.register({
      kind: 'prefix',
      path: '/hub/static',
      auth: 'anonymous',
      resource: async (request) => new Response('prefix:' + new URL(request.url).pathname),
    }));
    disposers.push(ctx.webServer.register({
      kind: 'exact',
      path: '/hub/submit',
      auth: 'anonymous',
      handler: async (request, response) => {
        let body = '';
        for await (const chunk of request) body += Buffer.from(chunk).toString('utf8');
        response.writeHead(201, { 'content-type': 'application/json' });
        response.end(JSON.stringify({ method: request.method, echo: body }));
      },
    }));
    disposers.push(ctx.webServer.register({
      kind: 'exact',
      path: '/hub/submit-events',
      auth: 'anonymous',
      handler: async (request, response) => {
        const chunks = [];
        let body = '';
        await new Promise((resolve, reject) => {
          request.on('data', (chunk) => {
            chunks.push(chunk);
            body += chunk;
          });
          request.on('end', resolve);
          request.on('error', reject);
        });
        response.writeHead(202, { 'content-type': 'application/json' });
        response.end(JSON.stringify({
          method: request.method,
          echo: body,
          eventEcho: Buffer.concat(chunks).toString('utf8'),
        }));
      },
    }));
    disposers.push(ctx.webServer.register({
      kind: 'exact',
      path: '/hub/pocket-rpc',
      auth: 'anonymous',
      handler: async (request, response) => {
        const wire = new Response(JSON.stringify({
          type: 'server-response',
          rpcId: 'probe',
          result: { ok: true, value: { proxyRunning: true } },
        }), { status: 200, headers: { 'content-type': 'application/json' } });
        response.writeHead(wire.status, Object.fromEntries(wire.headers.entries()));
        for await (const chunk of wire.body) response.write(chunk);
        response.end();
      },
    }));
    disposers.push(ctx.webServer.register({
      kind: 'exact',
      path: '/hub/connection-shape',
      auth: 'anonymous',
      resource: async () => new Response(JSON.stringify({
        requestRejection: typeof ctx.connection.requestRejection,
      }), { headers: { 'content-type': 'application/json' } }),
    }));
    disposers.push(ctx.webServer.register({
      kind: 'exact',
      path: '/hub/oversize',
      auth: 'anonymous',
      handler: async (request, response) => {
        try {
          for await (const chunk of request) {
            response.writeHead(413, { 'content-type': 'application/json' });
            response.end(JSON.stringify({ error: 'too large' }));
            request.destroy();
            return;
          }
          response.writeHead(200, { 'content-type': 'application/json' });
          response.end(JSON.stringify({ error: 'unreachable' }));
        } catch (error) {
          response.writeHead(500, { 'content-type': 'application/json' });
          response.end(JSON.stringify({ error: String(error?.message ?? error) }));
        }
      },
    }));
    disposers.push(ctx.webServer.register({
      kind: 'exact',
      path: '/hub/private',
      resource: async () => new Response('never-without-admission'),
    }));
    disposers.push(ctx.webServer.tapIndex((html) => html.replace('</head>', '<script>window.__HUB_TAP__=1</script></head>')));
    return () => {
      for (const dispose of disposers) dispose();
    };
  });
}
"#,
        )
        .unwrap();

        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());

        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime
            .mount(&MirrorProvider {
                server: server.clone(),
                mirror: mirror.clone(),
            })
            .await
            .unwrap();

        let spec = JsPluginSpec::new("hub-fixture", "./hub.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();

        assert_eq!(mirror.mirrored_count(), 9);

        // Exact resource route: the oracle JS closure computes the response.
        let response = server
            .serve_http(read("GET", "http://x/hub/entries", &[]))
            .await;
        assert_eq!(response.status, 200);
        let body: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(body["method"], "GET");
        assert_eq!(body["url"], "http://x/hub/entries");

        // Longest-prefix match reaches the prefix route's JS closure.
        let response = server
            .serve_http(read("GET", "http://x/hub/static/a/b.png", &[]))
            .await;
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"prefix:/hub/static/a/b.png");

        // Resource routes answer only GET/HEAD: the oracle method contract is
        // enforced before the worker is ever invoked.
        let response = server
            .serve_http(read("POST", "http://x/hub/entries", b"ignored"))
            .await;
        assert_eq!(response.status, 405);

        // Raw handler routes see every method and own the response lifecycle;
        // the request body streams into the oracle closure.
        let response = server
            .serve_http(read("POST", "http://x/hub/submit", b"payload-bytes"))
            .await;
        assert_eq!(response.status, 201);
        let body: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(body["method"], "POST");
        assert_eq!(body["echo"], "payload-bytes");

        // A handler that rejects a request while reading may destroy the
        // oracle node request after ending the response. The rejection already
        // committed must remain the wire answer, exactly as modlens's oversized
        // paste and config payload branches require.
        let response = server
            .serve_http(read("POST", "http://x/hub/oversize", b"payload"))
            .await;
        assert_eq!(response.status, 413);
        assert_eq!(response.body, br#"{"error":"too large"}"#);

        // Event-based body readers are the same oracle stream surface: the
        // buffered request emits data and end instead of hanging the route.
        let response = server
            .serve_http(read("POST", "http://x/hub/submit-events", b"event-payload"))
            .await;
        assert_eq!(response.status, 202);
        let body: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(body["method"], "POST");
        assert_eq!(body["echo"], "event-payload");
        assert_eq!(body["eventEcho"], "event-payload");

        // Byte chunks written through a raw handler keep their binary value.
        // dsh-pocket's reverse RPC route reaches this path because Fetch
        // response streams yield Uint8Array chunks rather than strings.
        let response = server
            .serve_http(read("POST", "http://x/hub/pocket-rpc", b"{}"))
            .await;
        assert_eq!(response.status, 200);
        let body_text = std::str::from_utf8(&response.body).unwrap();
        assert!(body_text.starts_with("{\"type\":\"server-response\""));
        let body: serde_json::Value = serde_json::from_str(&body_text).unwrap();
        assert_eq!(body["type"], "server-response");
        assert_eq!(body["rpcId"], "probe");
        assert_eq!(body["result"]["ok"], true);
        assert_eq!(body["result"]["value"]["proxyRunning"], true);

        // The connection projection exposes exactly the oracle service
        // surface. HostConnectionService has no requestRejection helper, so
        // pocket-style plugins take their oracle loopback fallback rather
        // than a bridge-only peer shortcut.
        let response = server
            .serve_http(read("GET", "http://x/hub/connection-shape", &[]))
            .await;
        assert_eq!(response.status, 200);
        let body: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(body["requestRejection"], "undefined");

        // An omitted auth rule is the oracle default 'required'; with no
        // authorization listener composed, admission is unavailable.
        let response = server
            .serve_http(read("GET", "http://x/hub/private", &[]))
            .await;
        assert_eq!(response.status, 503);
        assert_eq!(response.body, b"authentication unavailable");

        // No named route matches and no fallback seat is claimed: 404.
        let response = server
            .serve_http(read("GET", "http://x/nowhere", &[]))
            .await;
        assert_eq!(response.status, 404);

        // The captured tapIndex closure returns into the native render chain
        // after structured rows, preserving the oracle's document transform.
        let peer = WebPeer {
            id: "tap-peer".into(),
            signal: tokio_util::sync::CancellationToken::new(),
            principal_kind: None,
        };
        let rendered = server
            .render_index("<html><head></head><body>shell</body></html>", &peer)
            .await
            .expect("index tap renders");
        assert!(rendered.contains("window.__HUB_TAP__=1"));

        runtime.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn admitted_peer_reaches_required_routes_and_fallback_serves_unmatched() {
        let dir = temp_dir("admission");
        std::fs::write(
            dir.join("hub-fallback.mjs"),
            r#"
export const name = 'hub-fallback-fixture';
export const inject = ['webServer', 'connection'];
export function apply(ctx) {
  ctx.webServer.registerFallback({
    auth: 'anonymous',
    resource: async (request, peer) => new Response('fallback:' + new URL(request.url).pathname + (peer ? ' ' + peer.id : ''), { status: 200 }),
  });
  ctx.webServer.register({
    kind: 'exact',
    path: '/hub/members',
    resource: async (_request, peer) => new Response('members-only:' + (peer?.id ?? 'missing-peer')),
  });
  ctx.webServer.register({
    kind: 'exact',
    path: '/hub/member-raw',
    auth: 'required',
    handler: (_request, response, peer) => {
      response.end('raw-members-only:' + (peer?.id ?? 'missing-peer') + ':' + String(peer?.signal?.aborted) + ':' + String(peer?.principal?.kind));
    },
  });
  ctx.webServer.register({
    kind: 'exact',
    path: '/hub/member-fence',
    auth: 'required',
    handler: (request, response) => {
      const check = ctx.get('connection')?.requestRejection;
      const cloned = { headers: request.headers };
      const state = typeof check !== 'function' ? 'missing' : check(cloned) === undefined ? 'admitted' : 'rejected';
      response.end('fence:' + state);
    },
  });
  ctx.webServer.register({
    kind: 'exact',
    path: '/hub/rule',
    auth: ({ transport, method, url, headers, socket }) => {
      if (headers['x-helper'] === 'banned') return 'deny';
      const known = transport === 'http' && method === 'POST' && url.pathname === '/hub/rule' && socket.remoteAddress === '10.0.0.7';
      return known && headers['x-helper'] === 'key' ? 'anonymous' : 'required';
    },
    handler: ({ socket }, response, peer) => {
      response.end(['rule', peer?.id, socket.remoteAddress, socket.remotePort, socket.remoteFamily].join(' '));
    },
  });
}
"#,
        )
        .unwrap();

        let server = WebServer::new(config()).unwrap();
        // Composition authentication owner: admits every request with a live
        // peer, exactly the oracle authorization bail listener's shape.
        let _auth_seat =
            server.on_authorize(Arc::new(|_request: &WebAuthRequest, policy| match policy {
                crate::units::u007c::server::WebAuthPolicy::Anonymous => {
                    Some(crate::units::u007c::server::WebAdmission::allow(None))
                }
                _ => Some(crate::units::u007c::server::WebAdmission::allow(Some(
                    WebPeer {
                        id: "peer-fixture".into(),
                        signal: tokio_util::sync::CancellationToken::new(),
                        principal_kind: Some("owner".to_owned()),
                    },
                ))),
            }));
        let mirror = WebServerRouteMirror::new(server.clone());

        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime
            .mount(&MirrorProvider {
                server: server.clone(),
                mirror: mirror.clone(),
            })
            .await
            .unwrap();

        let spec = JsPluginSpec::new("hub-fallback-fixture", "./hub-fallback.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();

        assert_eq!(mirror.mirrored_count(), 5);

        // Required policy admitted with a live peer reaches the JS closure.
        let response = server
            .serve_http(read("GET", "http://x/hub/members", &[]))
            .await;
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"members-only:peer-fixture");

        // Raw node-style routes receive the same admitted peer as their third
        // argument, owner principal included, matching the oracle webserver
        // dispatch contract consumed by legacy plugin admission fences
        // (`peer.principal?.kind === 'owner'`).
        let response = server
            .serve_http(read("GET", "http://x/hub/member-raw", &[]))
            .await;
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"raw-members-only:peer-fixture:false:owner");

        // The oracle connection service has no `requestRejection` helper, so
        // a legacy fence that looks for one finds it missing; the route's
        // `required` policy is what admitted the request.
        let response = server
            .serve_http(read("GET", "http://x/hub/member-fence", &[]))
            .await;
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"fence:missing");

        // Unmatched paths reach the fallback seat's JS resource.
        let response = server
            .serve_http(read("GET", "http://x/anything/else", &[]))
            .await;
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"fallback:/anything/else");

        // A rule written as a function decides with the caller's own address.
        let ask = async |caller: &str, helper: &str, known: bool| {
            let mut request = read("POST", "http://x/hub/rule", b"{}");
            request.headers.push(("x-helper".into(), helper.into()));
            request.remote_addr = Some(caller.into());
            let peer = known.then(|| WebPeer {
                id: "someone".into(),
                signal: tokio_util::sync::CancellationToken::new(),
                principal_kind: Some("owner".to_owned()),
            });
            let answer = server.serve_admitted(request, peer).await;
            (answer.status, String::from_utf8(answer.body).unwrap())
        };
        for known in [false, true] {
            let open = (200, "rule  10.0.0.7 4567 IPv4".to_owned());
            assert_eq!(ask("10.0.0.7:4567", "key", known).await, open);
        }
        // A route open to all is not told who called, though the host knows.
        let someone = WebPeer {
            id: "someone".into(),
            signal: tokio_util::sync::CancellationToken::new(),
            principal_kind: Some("owner".to_owned()),
        };
        let open = server.serve_admitted(read("GET", "http://x/open", &[]), Some(someone)).await;
        assert_eq!(open.body, b"fallback:/open");
        assert_eq!(ask("10.0.0.8:4567", "key", false).await, (401, "unauthorized".to_owned()));
        assert_eq!(ask("[fe80::1]:9", "", true).await, (200, "rule someone fe80::1 9 IPv6".to_owned()));
        assert_eq!(ask("10.0.0.7:4567", "banned", true).await, (403, "forbidden".to_owned()));

        runtime.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn injected_context_allows_oracle_service_shadowing_during_route_registration() {
        let dir = temp_dir("inject-shadow");
        std::fs::write(
            dir.join("shadow-register.mjs"),
            r#"
export const name = 'shadow-register-fixture';
export function apply(ctx) {
  const scopeAndRegister = (childCtx, path, body, delayMs) => {
    const own = Object.getOwnPropertyDescriptor(childCtx, 'webServer');
    if (own && (!('value' in own) || (own.configurable === false && own.writable !== true))) {
      throw new TypeError('fixture: cannot scope the injected webServer service safely');
    }
    const webServer = childCtx.webServer;
    const originalRegister = webServer.register;
    const scoped = new Proxy(webServer, {
      get(target, property, receiver) {
        if (property === 'register') {
          return (route) => originalRegister.call(target, {
            ...route,
            handler: (req, res) => route.handler(req, res),
          });
        }
        return Reflect.get(target, property, receiver);
      },
    });
    Object.defineProperty(childCtx, 'webServer', own
      ? { ...own, value: scoped }
      : { value: scoped, configurable: true, enumerable: false, writable: true });
    return (async () => {
      try {
        childCtx.webServer.register({
          kind: 'exact',
          path,
          auth: 'anonymous',
          handler: (_req, res) => res.end(body),
        });
        // Keep the scoped shadow installed across the yield. Registration has
        // already committed, so this exercises concurrent fiber-child isolation
        // without depending on post-activation route mirroring.
        if (delayMs) await new Promise((resolve) => setTimeout(resolve, delayMs));
      } finally {
        if (own) Object.defineProperty(childCtx, 'webServer', own);
        else delete childCtx.webServer;
      }
    })();
  };
  // The first injection remains suspended while its scoped shadow is installed.
  // A sibling injection must receive an independent oracle fiber child rather
  // than observe that shadow on a shared parent context.
  ctx.inject(['webServer'], (childCtx) => {
    void scopeAndRegister(childCtx, '/hub/shadowed-a', 'shadowed-registration-a', 20);
  });
  ctx.inject(['webServer'], (childCtx) => {
    void scopeAndRegister(childCtx, '/hub/shadowed-b', 'shadowed-registration-b', 0);
  });
}
"#,
        )
        .unwrap();

        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime
            .mount(&MirrorProvider {
                server: server.clone(),
                mirror: mirror.clone(),
            })
            .await
            .unwrap();

        let spec = JsPluginSpec::new("shadow-register-fixture", "./shadow-register.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while mirror.mirrored_count() < 2 {
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for both overlapping scoped route registrations"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        for (path, body) in [
            ("/hub/shadowed-a", b"shadowed-registration-a" as &[u8]),
            ("/hub/shadowed-b", b"shadowed-registration-b" as &[u8]),
        ] {
            let response = server
                .serve_http(read("GET", &format!("http://x{path}"), &[]))
                .await;
            assert_eq!(response.status, 200);
            assert_eq!(response.body, body);
        }

        runtime.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn captured_js_upgrade_routes_mirror_into_native_upgrade_table() {
        let dir = temp_dir("upgrade");
        std::fs::write(
            dir.join("upgrade-fixture.mjs"),
            r#"
export const name = 'upgrade-fixture';
export const inject = ['webServer'];
export function apply(ctx) {
  ctx.effect(() => {
    const disposers = [];
    disposers.push(ctx.webServer.registerUpgrade({
      path: '/hub/ws',
      auth: 'anonymous',
      handler: (req, socket, head) => {
        socket.destroy();
      },
    }));
    return () => {
      for (const dispose of disposers) dispose();
    };
  });
}
"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("upgrade-duplicate.mjs"),
            r#"
export const name = 'upgrade-duplicate-fixture';
export const inject = ['webServer'];
export function apply(ctx) {
  ctx.webServer.registerUpgrade({
    path: '/hub/ws',
    auth: 'anonymous',
    handler: (req, socket) => {
      socket.destroy();
    },
  });
}
"#,
        )
        .unwrap();

        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());

        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime
            .mount(&MirrorProvider {
                server: server.clone(),
                mirror: mirror.clone(),
            })
            .await
            .unwrap();

        let spec = JsPluginSpec::new("upgrade-fixture", "./upgrade-fixture.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();

        assert_eq!(mirror.mirrored_count(), 1);

        // The mirrored registration occupies the canonical native upgrade
        // table: a native registration for the same path hits the oracle's
        // duplicate contract exactly as a second in-process registration would.
        let conflict = server.register_upgrade(WebUpgradeRoute {
            path: "/hub/ws".into(),
            handler: Arc::new(|_invocation| Box::pin(async move {})),
            auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
        });
        assert!(matches!(
            conflict,
            Err(WebServerError::DuplicateUpgradeRoute(ref path)) if path == "/hub/ws"
        ));

        // A second JS plugin registering the same exact path fails activation
        // through the mirror, mirroring the oracle's duplicate-throws contract
        // where the second registration throws inside `apply` itself.
        let duplicate = JsPluginSpec::new("upgrade-duplicate-fixture", "./upgrade-duplicate.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        let outcome = runtime.mount(&JsBridgePlugin::new(duplicate)).await;
        assert!(outcome.is_err());

        runtime.shutdown().await;
    }

    fn start_upgrade(
        server: &Arc<WebServer>,
        path: &str,
        headers: Vec<(String, String)>,
        head: Vec<u8>,
    ) -> (WebUpgradeSocketIo, tokio::task::JoinHandle<()>) {
        let route = server
            .upgrade_route(path)
            .expect("upgrade route registered");
        let (io, socket) = web_upgrade_socket_pair();
        let invocation = WebUpgradeInvocation {
            request: WebAuthRequest {
                headers,
                method: Some("GET".into()),
                url: format!("http://x{path}"),
                transport: WebTransport::Upgrade,
                signal: None,
                socket_destroyed: false,
                remote_addr: Some("[::1]:40123".into()),
            },
            peer: None,
            socket,
            head,
        };
        (io, tokio::spawn((route.handler)(invocation)))
    }

    async fn expect_socket_write(
        outbound: &mut tokio::sync::mpsc::Receiver<WebUpgradeSocketCommand>,
        expected: &[u8],
    ) {
        let command = tokio::time::timeout(std::time::Duration::from_secs(3), outbound.recv())
            .await
            .expect("timed out waiting for upgrade socket write")
            .expect("upgrade socket command channel closed");
        match command {
            WebUpgradeSocketCommand::Write(bytes) => assert_eq!(bytes, expected),
            other => panic!("expected socket write, got {other:?}"),
        }
    }

    async fn expect_socket_end(
        outbound: &mut tokio::sync::mpsc::Receiver<WebUpgradeSocketCommand>,
    ) {
        let command = tokio::time::timeout(std::time::Duration::from_secs(3), outbound.recv())
            .await
            .expect("timed out waiting for upgrade socket end")
            .expect("upgrade socket command channel closed");
        assert!(
            matches!(command, WebUpgradeSocketCommand::End),
            "expected socket end, got {command:?}"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn mirrored_upgrade_socket_streams_full_duplex_bytes_through_node_duplex() {
        let dir = temp_dir("upgrade-duplex");
        std::fs::write(
            dir.join("upgrade-duplex.mjs"),
            r#"
import { PassThrough } from 'node:stream';
export const name = 'upgrade-duplex-fixture';
export const inject = ['webServer'];
export function apply(ctx) {
  ctx.webServer.registerUpgrade({
    path: '/hub/pipe', auth: 'anonymous',
    handler: (req, socket) => {
      const upstream = new PassThrough();
      socket.pipe(upstream).pipe(socket);
    },
  });
  ctx.webServer.registerUpgrade({
    path: '/hub/who', auth: 'anonymous',
    handler: ({ socket: { remoteAddress, remotePort, remoteFamily } }, socket) => {
      socket.write([remoteAddress, remotePort, remoteFamily].join(' '));
    },
  });
  ctx.webServer.registerUpgrade({
    path: '/hub/half-close', auth: 'anonymous',
    handler: (req, socket) => {
      socket.once('end', () => {
        socket.write(Buffer.from([0xfe, 0x00, 0x61]));
        socket.end();
      });
      socket.resume();
    },
  });
  ctx.webServer.registerUpgrade({
    path: '/hub/unshift', auth: 'anonymous',
    handler: (req, socket, head) => {
      socket.unshift(head);
      socket.on('data', (chunk) => socket.write(chunk));
      socket.resume();
    },
  });
  ctx.webServer.registerUpgrade({
    path: '/hub/wslike', auth: 'anonymous',
    handler: (req, socket) => {
      socket.setTimeout(0);
      socket.setNoDelay();
      socket.write('HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n');
      socket.on('data', (chunk) => socket.write(chunk));
      socket.resume();
    },
  });
}
"#,
        )
        .unwrap();

        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime
            .mount(&MirrorProvider {
                server: server.clone(),
                mirror: mirror.clone(),
            })
            .await
            .unwrap();
        runtime
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("upgrade-duplex-fixture", "./upgrade-duplex.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();

        // Inspector-style proxying: the real Node pipe implementation carries
        // bytes in both directions without the former unsupported-pipe throw.
        let (io, pipe_handler) = start_upgrade(&server, "/hub/pipe", vec![], vec![]);
        let mut outbound = io.outbound;
        io.inbound.send(b"pipe-alpha".to_vec()).await.unwrap();
        expect_socket_write(&mut outbound, b"pipe-alpha").await;

        let (mut asked, who) = start_upgrade(&server, "/hub/who", vec![], vec![]);
        expect_socket_write(&mut asked.outbound, b"::1 40123 IPv6").await;
        who.await.unwrap();
        drop(io.inbound);
        expect_socket_end(&mut outbound).await;
        pipe_handler.await.unwrap();

        // Peer EOF half-closes only the readable side. The oracle Duplex can
        // still write a final reply and then end its writable side.
        let (io, half_handler) = start_upgrade(&server, "/hub/half-close", vec![], vec![]);
        let mut outbound = io.outbound;
        drop(io.inbound);
        expect_socket_write(&mut outbound, &[0xfe, 0x00, 0x61]).await;
        expect_socket_end(&mut outbound).await;
        half_handler.await.unwrap();

        // ws-style head requeueing uses Node's real unshift/push machinery and
        // preserves exact binary bytes through the echo path.
        let (io, unshift_handler) =
            start_upgrade(&server, "/hub/unshift", vec![], vec![0x00, 0xff, 0x62]);
        let mut outbound = io.outbound;
        expect_socket_write(&mut outbound, &[0x00, 0xff, 0x62]).await;
        drop(io.inbound);
        unshift_handler.await.unwrap();

        // A ws-like handler emits the oracle's duplicate HTTP response head.
        // The worker consumes that negotiation artifact but forwards following
        // protocol bytes exactly, which is what the real ws handleUpgrade path
        // requires when hyper owns the outer 101 response.
        let (io, wslike_handler) = start_upgrade(
            &server,
            "/hub/wslike",
            vec![("upgrade".into(), "websocket".into())],
            vec![],
        );
        let mut outbound = io.outbound;
        io.inbound
            .send(vec![0x81, 0x03, b'w', b's', b'!'])
            .await
            .unwrap();
        expect_socket_write(&mut outbound, &[0x81, 0x03, b'w', b's', b'!']).await;
        drop(io.inbound);
        wslike_handler.await.unwrap();

        runtime.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn post_activation_web_registration_reaches_native_tables() {
        let dir = temp_dir("dynamic");
        std::fs::write(
            dir.join("dynamic-route.mjs"),
            r#"
export const name = 'dynamic-route-fixture';
export const inject = ['webServer'];
export function apply(ctx) {
  setTimeout(() => {
    ctx.webServer.register({
      kind: 'prefix',
      path: '/hub/late',
      auth: 'anonymous',
      resource: async (request) => new Response('late:' + new URL(request.url).pathname),
    });
  }, 20);
}
"#,
        )
        .unwrap();

        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime
            .mount(&MirrorProvider {
                server: server.clone(),
                mirror: mirror.clone(),
            })
            .await
            .unwrap();
        runtime
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("dynamic-route-fixture", "./dynamic-route.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();

        let mut response = server
            .serve_http(read("GET", "http://x/hub/late/state", &[]))
            .await;
        for _ in 0..100 {
            if response.status != 404 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            response = server
                .serve_http(read("GET", "http://x/hub/late/state", &[]))
                .await;
        }
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"late:/hub/late/state");
        runtime.shutdown().await;
    }

    /// A plugin that waits for another service registers its connections and its
    /// changes to the index page once its start is over, and may end them again.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn connections_and_index_taps_of_a_started_plugin_reach_the_server() {
        let dir = temp_dir("late-upgrade");
        std::fs::write(
            dir.join("late.mjs"),
            r#"
export const name = 'late-fixture';
export const inject = ['webServer'];
export function apply(ctx) {
  const given = [];
  ctx.webServer.register({
    kind: 'prefix', path: '/control', auth: 'anonymous',
    handler: (req, res) => {
      if (req.url === '/control/add') {
        given.push(ctx.webServer.registerUpgrade({
          path: '/late/live', auth: 'anonymous', handler: (request, socket) => { socket.end('hello'); },
        }));
        given.push(ctx.webServer.tapIndex((html) => html.replace('</head>', '<script>1</script></head>')));
      } else {
        for (const end of given.splice(0)) end();
      }
      res.writeHead(204).end();
    },
  });
}
"#,
        )
        .unwrap();
        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(Arc::new(NodeJsBridge::default()))).await.unwrap();
        runtime
            .mount(&MirrorProvider { server: server.clone(), mirror: mirror.clone() })
            .await
            .unwrap();
        let spec = JsPluginSpec::new("late-fixture", "./late.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        assert!(server.upgrade_route("/late/live").is_none());

        let registered = async |count: usize| {
            for _ in 0..200 {
                if mirror.mirrored_count() == count {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            panic!("expected {count} registrations, found {}", mirror.mirrored_count());
        };
        server.serve_http(read("GET", "/control/add", &[])).await;
        registered(3).await;
        let route = server.upgrade_route("/late/live").expect("the connection is registered");
        assert!(matches!(route.auth, WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous)));
        let (mut io, handler) = start_upgrade(&server, "/late/live", vec![], vec![]);
        expect_socket_write(&mut io.outbound, b"hello").await;
        handler.await.unwrap();
        let page = server.apply_index_taps("<head></head>").await.unwrap();
        assert_eq!(page, "<head><script>1</script></head>");

        server.serve_http(read("GET", "/control/end", &[])).await;
        registered(1).await;
        assert!(server.upgrade_route("/late/live").is_none());
        assert_eq!(server.apply_index_taps("<head></head>").await.unwrap(), "<head></head>");
        runtime.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn connection_fetch_register_reaches_fetch_closure_with_post_body() {
        let dir = temp_dir("connection-fetch");
        std::fs::write(
            dir.join("fetch-route.mjs"),
            r#"
export const name = 'fetch-route-fixture';
export const inject = ['connection'];
export function apply(ctx) {
  ctx.effect(() => ctx.connection.fetch.register({
    path: '/api/fetch-echo',
    methods: ['POST'],
    requestBody: 'buffered',
    async fetch(request) {
      return new Response(JSON.stringify({ method: request.method, body: await request.text() }), {
        status: 202,
        headers: { 'content-type': 'application/json' },
      });
    },
  }));
}
"#,
        )
        .unwrap();

        let server = WebServer::new(config()).unwrap();
        let _auth_seat = server.on_authorize(Arc::new(|_request: &WebAuthRequest, _policy| {
            Some(crate::units::u007c::server::WebAdmission::allow(Some(
                WebPeer {
                    id: "owner-fixture".into(),
                    signal: tokio_util::sync::CancellationToken::new(),
                    principal_kind: Some("owner".into()),
                },
            )))
        }));
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime
            .mount(&MirrorProvider {
                server: server.clone(),
                mirror: mirror.clone(),
            })
            .await
            .unwrap();
        runtime
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("fetch-route-fixture", "./fetch-route.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();

        let response = server
            .serve_http(read("POST", "http://x/api/fetch-echo", b"payload"))
            .await;
        assert_eq!(response.status, 202);
        let body: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(body["method"], "POST");
        assert_eq!(body["body"], "payload");
        runtime.shutdown().await;
    }

    /// An address that a plugin registers through one started on the root
    /// context answers for as long as that one runs.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_route_of_a_plugin_on_the_root_outlives_the_one_that_started_it() {
        let dir = temp_dir("root-route");
        std::fs::write(
            dir.join("root-route.mjs"),
            r#"
export const name = 'root-route-fixture';
export const inject = ['connection'];
export function apply(ctx) {
  let shared;
  const starter = ctx.plugin((inner) => {
    shared = inner[Symbol.for('cordis.root')].plugin({
      name: 'shared-route',
      inject: ['connection'],
      apply(owner) {
        owner.effect(() => owner.get('connection').fetch.register({
          path: '/api/shared/state',
          methods: ['POST'],
          requestBody: 'streaming',
          async fetch(request) {
            const said = await request.text();
            if (said === 'end the starter') await starter.dispose();
            if (said === 'end') setTimeout(() => { void shared.dispose(); }, 0);
            return new Response(`heard ${said}, starter ${starter.state}`);
          },
        }));
      },
    });
  });
}
"#,
        )
        .unwrap();

        let server = WebServer::new(config()).unwrap();
        let _auth_seat = server.on_authorize(Arc::new(|_request: &WebAuthRequest, _policy| {
            Some(crate::units::u007c::server::WebAdmission::allow(Some(
                WebPeer {
                    id: "owner-fixture".into(),
                    signal: tokio_util::sync::CancellationToken::new(),
                    principal_kind: Some("owner".into()),
                },
            )))
        }));
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime.mount(&JsBridgeProvider::new(bridge.clone())).await.unwrap();
        runtime.mount(&MirrorProvider { server: server.clone(), mirror }).await.unwrap();
        let spec = JsPluginSpec::new("root-route-fixture", "./root-route.mjs").with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();
        let named = async |wanted: bool| {
            for _ in 0..100 {
                if server.has_named_route("/api/shared/state") == wanted {
                    return true;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            false
        };
        let ask = async |body: &'static [u8]| server.serve_http(read("POST", "http://x/api/shared/state", body)).await;

        assert!(named(true).await, "the address is registered");
        assert_eq!(ask(b"one").await.body, b"heard one, starter 2".to_vec());
        assert_eq!(ask(b"end the starter").await.status, 200);
        let after = ask(b"two").await;
        assert_eq!((after.status, after.body), (200, b"heard two, starter 4".to_vec()));
        ask(b"end").await;
        assert!(named(false).await, "the address ends with its plugin");
        runtime.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn connection_rpc_handle_answers_client_request_envelopes() {
        let dir = temp_dir("connection-rpc");
        std::fs::write(
            dir.join("rpc-channel.mjs"),
            r#"
export const name = 'rpc-channel-fixture';
export const inject = ['connection'];
export function apply(ctx) {
  ctx.effect(() => ctx.connection.rpc.handle('/fixture-rpc', async (endpoint, payload) => ({
    ok: true,
    value: { endpoint, args: payload.args },
  })));
}
"#,
        )
        .unwrap();

        let server = WebServer::new(config()).unwrap();
        let mirror = WebServerRouteMirror::new(server.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime
            .mount(&MirrorProvider {
                server: server.clone(),
                mirror: mirror.clone(),
            })
            .await
            .unwrap();
        runtime
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("rpc-channel-fixture", "./rpc-channel.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();

        let peer = WebPeer {
            id: "owner-fixture".into(),
            signal: tokio_util::sync::CancellationToken::new(),
            principal_kind: None,
        };
        let post = |endpoint: &str, body: &str| {
            let mut request = read("POST", &format!("http://x/fixture-rpc/{endpoint}"), body.as_bytes());
            request
                .headers
                .push(("content-type".into(), "application/json".into()));
            request
        };
        let envelope = r#"{"type":"client-request","rpcId":"r1","method":"describe","payload":{"args":{"a":1}}}"#;
        let response = server
            .serve_admitted(post("describe", envelope), Some(peer.clone()))
            .await;
        assert_eq!(response.status, 200);
        let body: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "type": "server-response",
                "rpcId": "r1",
                "result": {"ok": true, "value": {"endpoint": "describe", "args": {"a": 1}}},
            })
        );
        let mismatch = server
            .serve_admitted(post("other", envelope), Some(peer))
            .await;
        let body: serde_json::Value = serde_json::from_slice(&mismatch.body).unwrap();
        assert_eq!(body["result"]["error"]["code"], "gateway/bad-request");
        assert_eq!(
            server.serve_admitted(post("describe", envelope), None).await.status,
            401,
            "channels require an authenticated Peer"
        );
        runtime.shutdown().await;
    }
}
