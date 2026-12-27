//! Remote methods of plugins for the app's page: `/api/<endpoint>` and the
//! streams of its mux, for endpoints the Host itself does not serve, and for
//! those of its own that a plugin took over.
//!
//! The Host knows from the worker's last report what exists, so it answers
//! for everything else without starting the worker. Arguments, definitions
//! and results are the worker's to check, in `typert_gateway.js`; here a call
//! gets its stop signal, and a stream is let go when nobody reads it.

use std::sync::Weak;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine as _;
use dsh_api_gateway::unary::{PathSegment, RpcAttachment, validate_attachment_placeholders};
use dsh_api_gateway::units::u001::error::{TypertGatewayError, TypertGatewayErrorCode, remote_cancelled};
use dsh_api_gateway::units::u001::host_api::{CarrierUnaryResult, PluginRemotes, StandIns};
use dsh_cordis::js_bridge::{JsBridge as _, JsBridgeError, PageBytes, PageReply, PluginEndpoint};
use dsh_prelude::futures::stream::{self, BoxStream};
use tokio::sync::watch;

use super::*;

type Items = BoxStream<'static, Result<Option<Value>, RemoteFailure>>;

pub(super) struct PluginPageRemotes(pub Weak<NodeJsBridge>);

#[dsh_prelude::async_trait]
impl PluginRemotes for PluginPageRemotes {
    fn claims(&self, endpoint: &str) -> bool {
        self.0.upgrade().is_some_and(|bridge| {
            bridge.plugin_endpoint(endpoint).is_some() || bridge.stand_ins().borrow().contains_key(endpoint)
        })
    }

    fn stand_ins(&self) -> Option<watch::Receiver<StandIns>> {
        Some(self.0.upgrade()?.stand_ins())
    }

    async fn invoke(&self, request: InvokeRemoteRequest) -> Result<CarrierUnaryResult, RemoteFailure> {
        let reply = self.start("call", &request, Map::new()).await?;
        let Some(value) = reply.json.as_deref().map(parsed).transpose()? else {
            return Ok(CarrierUnaryResult::Absent);
        };
        let attachments = reply.attachments.iter().map(attachment).collect::<Option<Vec<_>>>();
        let attachments = attachments.ok_or_else(|| internal("a plugin's result has malformed bytes"))?;
        validate_attachment_placeholders(&value, &attachments).map_err(internal)?;
        Ok(CarrierUnaryResult::Value { value, attachments })
    }

    async fn stream(&self, request: InvokeRemoteRequest, uplink: UplinkInbox) -> Result<Items, RemoteFailure> {
        let mut facts = Map::new();
        if let Some(window) = &request.uplink_window {
            let window = json!({ "maxBytes": window.max_bytes, "frameOverheadBytes": window.frame_overhead_bytes });
            facts.insert("uplinkWindow".to_owned(), window);
        }
        let reply = self.start("open", &request, facts).await?;
        let (Some(bridge), Some(id)) = (self.0.upgrade(), reply.stream_id) else {
            return Err(internal("the plugin worker opened no stream"));
        };
        let page = Arc::new(PageStream { bridge, id, run: reply.run, open: AtomicBool::new(true) });
        let pump = tokio::spawn(pump_uplink(uplink, page.clone()));
        let stand_ins = page.bridge.stand_ins();
        let open = OpenStream { page, pump, signal: request.signal.clone().unwrap_or_default(), endpoint: request.endpoint(), stand_ins };
        Ok(stream::unfold(Some(open), |open| async move {
            let mut open = open?;
            match open.next().await {
                Ok(Some(item)) => Some((Ok(item), Some(open))),
                Ok(None) => None,
                Err(failure) => Some((Err(failure), None)),
            }
        })
        .boxed())
    }
}

impl PluginPageRemotes {
    /// Start one operation that `request.signal` stops, also when the caller goes away.
    async fn start(&self, page: &str, request: &InvokeRemoteRequest, mut params: Map<String, Value>) -> Result<PageReply, RemoteFailure> {
        static NEXT_CALL: AtomicU64 = AtomicU64::new(1);
        let endpoint = request.endpoint();
        let signal = request.signal.clone().unwrap_or_default();
        if signal.is_cancelled() {
            return Err(remote_cancelled(&endpoint, None));
        }
        let bridge = self.0.upgrade().ok_or_else(|| internal("the plugin worker is gone"))?;
        let stands_in = bridge.stand_ins().borrow().contains_key(&endpoint);
        if !stands_in && bridge.plugin_endpoint(&endpoint) != Some(PluginEndpoint::Live) {
            let message = "its strict definition was withdrawn and SRC fallback is forbidden";
            let error = TypertGatewayError::new(TypertGatewayErrorCode::DefinitionUnavailable, endpoint, message);
            return Err(error.remote_failure());
        }
        let call_id = format!("page-call-{}", NEXT_CALL.fetch_add(1, Ordering::Relaxed));
        params.insert("page".to_owned(), json!(page));
        params.insert("endpoint".to_owned(), json!(endpoint));
        params.insert("args".to_owned(), json!(Value::Object(request.args.clone()).to_string()));
        params.insert("callId".to_owned(), json!(call_id));
        let mut stop = StopCall { bridge: bridge.clone(), id: Some(call_id) };
        let reply = tokio::select! {
            reply = bridge.page_remote(Value::Object(params), None) => reply,
            () = signal.wait() => return Err(remote_cancelled(&endpoint, None)),
        };
        stop.id = None;
        accepted(reply)
    }
}

/// Stops the plugin's method when its caller no longer waits.
struct StopCall {
    bridge: Arc<NodeJsBridge>,
    id: Option<String>,
}

impl Drop for StopCall {
    fn drop(&mut self) {
        let (Some(id), Ok(runtime)) = (self.id.take(), tokio::runtime::Handle::try_current()) else { return };
        let bridge = self.bridge.clone();
        runtime.spawn(async move {
            let _ = bridge.abort_invocation(&id, Some("the Remote call was cancelled".to_owned())).await;
        });
    }
}

/// One stream open in the worker.
struct PageStream {
    bridge: Arc<NodeJsBridge>,
    id: String,
    run: u64,
    open: AtomicBool,
}

impl PageStream {
    async fn step(&self, page: &str, item: Option<Value>) -> Result<PageReply, JsBridgeError> {
        let mut params = json!({ "page": page, "streamId": self.id });
        if let Some(item) = item {
            params["item"] = json!(item.to_string());
        }
        self.bridge.page_remote(params, Some(self.run)).await
    }
}

struct OpenStream {
    page: Arc<PageStream>,
    pump: tokio::task::JoinHandle<()>,
    signal: CancelToken,
    endpoint: String,
    stand_ins: watch::Receiver<StandIns>,
}

/// How long the Host may take to notice that the worker ended.
const NOTICED: Duration = Duration::from_secs(1);

impl OpenStream {
    async fn next(&mut self) -> Result<Option<Option<Value>>, RemoteFailure> {
        let stands_in = self.stand_ins.borrow().contains_key(&self.endpoint);
        let reply = tokio::select! {
            biased;
            () = self.signal.wait() => return Err(remote_cancelled(&self.endpoint, None)),
            reply = self.page.step("next", None) => reply,
        };
        if !matches!(&reply, Ok(reply) if !reply.done && reply.error.is_none()) {
            self.page.open.store(false, Ordering::SeqCst);
        }
        if reply.is_err() && stands_in {
            // The worker ended, and the app answers again.
            let _ = tokio::time::timeout(NOTICED, self.stand_ins.wait_for(|now| !now.contains_key(&self.endpoint))).await;
            return Ok(None);
        }
        let reply = accepted(reply)?;
        if reply.done {
            return Ok(None);
        }
        Ok(Some(reply.json.as_deref().map(parsed).transpose()?))
    }
}

impl Drop for OpenStream {
    fn drop(&mut self) {
        self.pump.abort();
        if !self.page.open.swap(false, Ordering::SeqCst) {
            return;
        }
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let page = self.page.clone();
            runtime.spawn(async move {
                let _ = page.step("close", None).await;
            });
        }
    }
}

/// Hand client items to the method, the next one once it took the last. What
/// it has not taken stays in the bounded inbox, as in the original.
async fn pump_uplink(uplink: UplinkInbox, page: Arc<PageStream>) {
    while let Ok(item) = uplink.next().await {
        let Some(item) = item else {
            let _ = page.step("end", None).await;
            return;
        };
        if !matches!(page.step("push", item).await, Ok(reply) if !reply.done && reply.error.is_none()) {
            break;
        }
    }
    uplink.close();
}

fn accepted(reply: Result<PageReply, JsBridgeError>) -> Result<PageReply, RemoteFailure> {
    let mut reply = reply.map_err(internal)?;
    match reply.error.take() {
        Some(failure) => Err(RemoteFailure::with_details(failure.code, failure.message, failure.details)),
        None => Ok(reply),
    }
}

fn attachment(bytes: &PageBytes) -> Option<RpcAttachment> {
    let segment = |segment: &Value| match segment {
        Value::String(key) => Some(PathSegment::Key(key.clone())),
        index => index.as_u64().map(|index| PathSegment::Index(index as usize)),
    };
    let data = base64::engine::general_purpose::STANDARD.decode(&bytes.data).ok()?;
    Some(RpcAttachment { path: bytes.path.iter().map(segment).collect::<Option<_>>()?, bytes: data.into() })
}

fn parsed(json: &str) -> Result<Value, RemoteFailure> {
    serde_json::from_str(json).map_err(internal)
}

fn internal(error: impl std::fmt::Display) -> RemoteFailure {
    RemoteFailure::new("gateway/internal", error.to_string())
}
