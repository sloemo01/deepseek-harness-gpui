//! `ctx.typertGateway` of the plugins: any Remote method the Host's dispatcher
//! serves, called as the Peer the plugin names.
//!
//! The dispatcher decides by the Peer's principal, as the original's does: an
//! owner may call every method; any other principal is a guest here and is
//! refused, because no plugin policy exists natively. Liveness of the Peer is
//! the worker's to watch, since the Peer object lives there.
//!
//! Operations (`typertGateway/<op>`): `claims`, `invoke`, `cancel`,
//! `stream/open`, `events/open`, `uplink/push` and `uplink/end`. An opened
//! stream is read and closed through `remote/stream/*`. `live` and `pending`
//! answer at once on the blocking channel.
//!
//! Forwarded events reach a plugin as notifications only. Requests that wait
//! for the person, such as approvals, stay with the app: a plugin answers
//! those only after the person allowed it to (`approval_answers`).

use base64::Engine as _;
use dsh_api_gateway::unary::{PathSegment, RpcAttachment};
use dsh_api_gateway::units::u001::types::{
    Interactions, Principal, PrincipalKind, RemoteUplinkWindow,
};

use super::*;

pub(super) const PREFIX: &str = "typertGateway/";

/// Failure of a stream whose uplink the dispatcher refused.
type Violation = Arc<Mutex<Option<RemoteFailure>>>;

impl RemoteServiceBridge {
    /// Facts a plugin reads without waiting. Before the dispatcher opens there
    /// is no client and nothing pending.
    pub(super) fn read_gateway(&self, operation: &str) -> Option<Value> {
        let gateway = self.gateway.get();
        match operation {
            "live" => Some(json!(gateway.is_some_and(|gateway| gateway.has_live_client()))),
            "pending" => {
                let pending = gateway.map(|gateway| gateway.pending_remote_events()).unwrap_or_default();
                Some(
                    pending
                        .into_iter()
                        .map(|event| json!({ "event": event.event, "agentId": event.agent_id }))
                        .collect(),
                )
            }
            _ => None,
        }
    }

    pub(super) async fn call_gateway(&self, operation: &str, params: &Value) -> Result<Value, String> {
        match operation {
            // A plugin's own method must not wait for the dispatcher to open.
            "claims" => Ok(json!(params["endpoint"].as_str().is_some_and(|endpoint| {
                self.gateway.get().is_some_and(|gateway| gateway.claims_endpoint(endpoint))
            }))),
            "invoke" => self.cancellable(params, |signal| self.invoke_as(params, signal)).await,
            "cancel" => {
                self.cancel_call(params);
                Ok(Value::Null)
            }
            "stream/open" => self.cancellable(params, |signal| self.open_as(params, signal)).await,
            "events/open" => self.cancellable(params, |signal| self.observe_as(params, signal)).await,
            "uplink/push" => {
                let Some(uplink) = self.uplink(params) else {
                    return Ok(json!(false));
                };
                let item = params["item"].as_str().map(serde_json::from_str::<Value>).transpose();
                uplink.push(item.map_err(|error| error.to_string())?, 0);
                Ok(json!(uplink.drained().await))
            }
            "uplink/end" => {
                if let Some(uplink) = self.uplink(params) {
                    uplink.end();
                }
                Ok(Value::Null)
            }
            other => Err(format!("unknown typertGateway operation {other}")),
        }
    }

    /// Run one call under the stop signal `cancel` reaches by its `callId`.
    async fn cancellable<F: Future<Output = Result<Value, RemoteFailure>>>(
        &self,
        params: &Value,
        call: impl FnOnce(CancelToken) -> F,
    ) -> Result<Value, String> {
        let id = params["callId"].as_str().ok_or("a gateway call requires callId")?.to_owned();
        let signal = CancelToken::new();
        if params["aborted"] == true {
            signal.cancel("the calling plugin aborted this call");
        }
        self.calls.lock().unwrap().insert(id.clone(), signal.clone());
        let outcome = call(signal).await;
        self.calls.lock().unwrap().remove(&id);
        outcome.map_err(|failure| failure_text(&without_policy(failure)))
    }

    async fn dispatcher(&self) -> Result<Arc<TypertGatewayRuntime>, RemoteFailure> {
        self.gateway_parked().await.map_err(|_| {
            RemoteFailure::new("gateway/unavailable", "This DSH surface serves no Remote dispatcher for plugins")
        })
    }

    async fn invoke_as(&self, params: &Value, signal: CancelToken) -> Result<Value, RemoteFailure> {
        let request = request_as(params, signal)?;
        let (value, attachments, codec) =
            self.dispatcher().await?.dispatcher.invoke_binary_with_result_codec(request).await?;
        if codec.is_undefined(&value) {
            return Ok(json!({}));
        }
        Ok(json!({ "value": value, "attachments": attachments.iter().map(attachment).collect::<Vec<_>>() }))
    }

    async fn open_as(&self, params: &Value, signal: CancelToken) -> Result<Value, RemoteFailure> {
        let request = request_as(params, signal.clone())?;
        let violation = Violation::default();
        let uplink = (params["uplink"] == true).then(|| {
            let (failed, stop) = (violation.clone(), signal.clone());
            // The plugin hands over one item at a time, so nothing piles up.
            UplinkInbox::new(usize::MAX, request.endpoint(), signal.clone(), move |failure| {
                failed.lock().unwrap().get_or_insert(failure);
                stop.cancel("the uplink was refused");
            })
        });
        let source = self.dispatcher().await?.dispatcher.stream(request, uplink.clone()).await?;
        let source = source.map(move |item| {
            item.map_err(|failure| violation.lock().unwrap().take().unwrap_or(failure))
        });
        self.relay(source, signal, uplink).map_err(internal)
    }

    async fn observe_as(&self, params: &Value, signal: CancelToken) -> Result<Value, RemoteFailure> {
        let peer = peer_of(&params["peer"]);
        let events = self.dispatcher().await?.events.observe_remote_events(peer, signal.clone())?;
        self.relay(events.map(|frame| Ok(Some(frame))), signal, None).map_err(internal)
    }

    fn uplink(&self, params: &Value) -> Option<UplinkInbox> {
        self.streams.lock().unwrap().get(params["streamId"].as_str()?)?.uplink.clone()
    }
}

fn internal(message: String) -> RemoteFailure {
    RemoteFailure::new("gateway/internal", message)
}

fn request_as(params: &Value, signal: CancelToken) -> Result<InvokeRemoteRequest, RemoteFailure> {
    let text = |name: &str| {
        params[name].as_str().map(str::to_owned).ok_or_else(|| internal(format!("a gateway call requires {name}")))
    };
    let window = &params["uplinkWindow"];
    let size = |name: &str| window[name].as_u64().and_then(|size| usize::try_from(size).ok());
    Ok(InvokeRemoteRequest {
        namespace: text("namespace")?,
        method: text("method")?,
        args: serde_json::from_str(&text("args")?).map_err(|error| internal(error.to_string()))?,
        uplink_window: size("maxBytes").zip(size("frameOverheadBytes")).map(|(max_bytes, frame_overhead_bytes)| {
            RemoteUplinkWindow { max_bytes, frame_overhead_bytes }
        }),
        peer: peer_of(&params["peer"]),
        signal: Some(signal),
    })
}

/// The Peer the plugin named. Only `owner` is one; every other principal kind,
/// including kinds plugins define, is a guest.
fn peer_of(facts: &Value) -> PeerScope {
    let text = |name: &str| facts[name].as_str().map(str::to_owned);
    let kind = if facts["kind"] == "owner" { PrincipalKind::Owner } else { PrincipalKind::Guest };
    let interactions = if facts["interactions"] == "answer" { Interactions::Answer } else { Interactions::None };
    PeerScope::with_id(
        text("id").unwrap_or_default(),
        Principal { kind, id: text("principalId") },
        interactions,
        CancelToken::new(),
    )
}

fn attachment(attachment: &RpcAttachment) -> Value {
    let path: Vec<Value> = attachment
        .path
        .iter()
        .map(|segment| match segment {
            PathSegment::Key(key) => json!(key),
            PathSegment::Index(index) => json!(index),
        })
        .collect();
    json!({ "path": path, "data": base64::engine::general_purpose::STANDARD.encode(&attachment.bytes) })
}

/// The original always has an access service, whose answer without a policy is
/// `no-allow`; the native dispatcher has none and says so.
fn without_policy(mut failure: RemoteFailure) -> RemoteFailure {
    if failure.code == "remote-access/denied" && failure.details.get("reason") == Some(&json!("access-unavailable")) {
        failure.message = failure.message.replace("(access-unavailable)", "(no-allow)");
        failure.details.insert("reason".to_owned(), json!("no-allow"));
    }
    failure
}

#[cfg(test)]
#[path = "gateway_tests.rs"]
mod tests;
