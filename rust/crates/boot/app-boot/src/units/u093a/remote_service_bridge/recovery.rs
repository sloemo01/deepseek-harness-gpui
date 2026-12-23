//! Optional owner-only worker view of the backend's existing recovery state.
//! In particular, a synchronous decision must never wait for gateway startup,
//! dispatch into JavaScript, or start a second recovery scan.
use super::*;
use dsh_api_gateway::units::u001::types::PrincipalKind;
use dsh_prelude::futures::stream::BoxStream;

pub const BINDING: &str = "sessionAutoResume.native";

/// Only the activated recovery row can supply this typed, generation-local view.
pub struct Binding {
    pub marker: Value,
    pub lifetime: dsh_cordis::Cancellation,
    pub alive: Box<dyn Fn() -> bool + Send + Sync>,
    pub decide: Box<dyn Fn(Value) -> Result<(), RemoteFailure> + Send + Sync>,
    pub watch: Box<dyn Fn() -> Result<BoxStream<'static, Value>, RemoteFailure> + Send + Sync>,
}

impl RemoteServiceBridgeHandler {
    pub(super) fn recovery(&self, params: &Value) -> Option<Arc<Binding>> {
        let row = self.services.get::<Binding>(BINDING)?;
        (self.bridge.peer.principal.kind == PrincipalKind::Owner
            && params["generation"] == row.marker["generation"]
            && !row.lifetime.is_cancelled()
            && (row.alive)())
        .then_some(row)
    }

    fn recovery_method(&self, params: &Value, method: &str) -> Result<Arc<Binding>, String> {
        if self.bridge.peer.principal.kind != PrincipalKind::Owner {
            return Err(failure_text(&RemoteFailure::new(
                "remote-access/denied",
                "Session auto-resume requires owner access",
            )));
        }
        if params["method"] != method {
            return Err(failure_text(&RemoteFailure::new(
                "gateway/method-unknown",
                "Unknown Session auto-resume method",
            )));
        }
        self.recovery(params).ok_or_else(|| {
            failure_text(&RemoteFailure::new(
                "gateway/service-unavailable",
                "Session auto-resume is not active",
            ))
        })
    }

    pub(super) fn recovery_decide(&self, params: &Value) -> Result<Value, String> {
        let row = self.recovery_method(params, "decide")?;
        (row.decide)(params["args"]["decision"].clone()).map_err(|error| failure_text(&error))?;
        Ok(Value::Null)
    }

    pub(super) fn recovery_watch(&self, params: &Value) -> Result<Value, String> {
        let row = self.recovery_method(params, "watch")?;
        let cancel = CancelToken::new();
        let closed = cancel.clone();
        let lifetime = row.lifetime.clone();
        let source = (row.watch)()
            .map_err(|error| failure_text(&error))?
            .take_until(async move {
                tokio::select! {
                    _ = closed.wait() => {},
                    _ = lifetime.cancelled() => {},
                }
            })
            .map(|value| Ok(Some(value)))
            .boxed();
        self.bridge.relay(source, cancel, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_api_gateway::units::u001::types::{Interactions, Principal};

    #[tokio::test]
    async fn recovery_rejects_guest_absent_and_unrecognized_calls_without_waiting_for_gateway() {
        let app = dsh_cordis::Runtime::new();
        let mut handler = RemoteServiceBridgeHandler {
            services: app.weak_services(),
            bridge: Arc::new(RemoteServiceBridge::default()),
        };
        let mut call = json!({"namespace":"sessionAutoResume", "method":"decide",
            "generation":"absent", "args":{"decision":{"resume":[],"dismiss":["fixture"]}}});
        let code =
            |message: String| serde_json::from_str::<Value>(&message).unwrap()["code"].clone();
        assert_eq!(
            handler
                .call_sync("sessionAutoResume/current", &call)
                .unwrap()
                .unwrap(),
            Value::Null
        );
        assert_eq!(
            code(
                handler
                    .call_sync("remote/invoke", &call)
                    .unwrap()
                    .unwrap_err()
            ),
            "gateway/service-unavailable"
        );
        call["method"] = json!("remove");
        assert_eq!(
            code(
                handler
                    .call_sync("remote/invoke", &call)
                    .unwrap()
                    .unwrap_err()
            ),
            "gateway/method-unknown"
        );
        Arc::get_mut(&mut handler.bridge).unwrap().peer = PeerScope::with_id(
            "viewer",
            Principal {
                kind: PrincipalKind::Guest,
                id: None,
            },
            Interactions::None,
            PeerScope::owner().signal,
        );
        call["method"] = json!("decide");
        assert_eq!(
            code(
                handler
                    .call_sync("remote/invoke", &call)
                    .unwrap()
                    .unwrap_err()
            ),
            "remote-access/denied"
        );
        call["method"] = json!("watch");
        assert_eq!(
            code(handler.call("remote/stream/open", call).await.unwrap_err()),
            "remote-access/denied"
        );
        app.shutdown().await;
    }
}
