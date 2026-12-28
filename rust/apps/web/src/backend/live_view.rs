//! Native owner of Live View for DSH in a browser (`liveView/follow`): one
//! ordered channel between a page and the window its chat's agent works in,
//! held by the native computer-use provider. Only the owner's own browser
//! may open it; a paired remote browser is refused.

use std::sync::Arc;

use dsh_boot_app_boot::units::u093a::{COMPUTER_USE, ComputerUse};
use dsh_cordis::WeakServices;
use futures::StreamExt as _;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::{
    GatewayInvocation, RemoteFailure, StreamHandlerFn, TypertGatewayDispatcher, bad_request,
    register_stream_with_uplink, require_js_remote_owner,
};

const NAMESPACE: &str = "liveView";
const FOLLOW: &str = "follow";

/// Claim the endpoint before the JS Remote table. The provider is looked up
/// at each call, because switching the plugin on or off replaces it.
pub(super) fn register(dispatcher: &mut TypertGatewayDispatcher, services: &WeakServices) {
    let services = services.clone();
    let follow: StreamHandlerFn = Arc::new(move |args: Vec<Value>, invocation: Arc<GatewayInvocation>| {
        let services = services.clone();
        Box::pin(async move {
            require_js_remote_owner(&format!("{NAMESPACE}/{FOLLOW}"), &invocation)?;
            let session = args.first().and_then(Value::as_str).filter(|session| !session.is_empty());
            let session = session.ok_or_else(|| bad_request("expected a session id"))?.to_owned();
            let Some(provider) = services.get::<ComputerUse>(COMPUTER_USE) else {
                // Computer use is off: there is no window to follow.
                let none = json!({ "target": null, "seen": 0, "can": { "preview": false } });
                return Ok(futures::stream::once(async move { Ok::<_, RemoteFailure>(Some(none)) }).boxed());
            };
            let mut uplink = invocation.take_uplink()?;
            let (up, commands) = mpsc::channel(16);
            let page = provider.web_follow(session, commands);
            tokio::spawn(async move {
                loop {
                    let command = tokio::select! {
                        () = up.closed() => break,
                        command = uplink.next() => command,
                    };
                    match command {
                        Ok(Some(Some(command))) => {
                            if up.send(command).await.is_err() {
                                break;
                            }
                        }
                        Ok(Some(None)) => {}
                        Ok(None) | Err(_) => break,
                    }
                }
            });
            let said = futures::stream::unfold(page, |mut page| async move {
                page.recv().await.map(|said| (Ok::<_, RemoteFailure>(Some(said)), page))
            });
            Ok(said.boxed())
        })
    });
    register_stream_with_uplink(dispatcher, NAMESPACE, FOLLOW, vec!["sessionId"], true, follow);
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_api_gateway::units::u001::types::{
        CancelToken, Interactions, InvokeRemoteRequest, PeerScope, Principal, PrincipalKind,
    };

    #[tokio::test]
    async fn only_the_owner_may_follow_and_hears_when_computer_use_is_off() {
        let runtime = dsh_cordis::Runtime::new();
        let mut dispatcher = TypertGatewayDispatcher::new();
        register(&mut dispatcher, &runtime.weak_services());
        let request = |session: &str, peer| InvokeRemoteRequest {
            namespace: NAMESPACE.into(),
            method: FOLLOW.into(),
            args: json!({ "sessionId": session }).as_object().unwrap().clone(),
            uplink_window: None,
            peer,
            signal: None,
        };
        for kind in [PrincipalKind::Guest, PrincipalKind::Agent] {
            let peer = PeerScope::with_id("other", Principal { kind, id: None }, Interactions::None, CancelToken::new());
            let denied = dispatcher.stream(request("chat", peer), None).await.err().unwrap();
            assert_eq!(denied.code, "remote-access/denied");
        }
        assert!(dispatcher.stream(request("", PeerScope::owner()), None).await.is_err());
        let mut said = dispatcher.stream(request("chat", PeerScope::owner()), None).await.unwrap();
        assert_eq!(said.next().await.unwrap().unwrap().unwrap()["target"], Value::Null);
        assert!(said.next().await.is_none());
    }
}
