//! Native owner of the computer use panel's reads and actions
//! (`cuaAccess/*`): macOS permissions and the user's decision for each
//! application, held by the native computer-use provider.
//!
//! The provider's service is looked up at each call, because switching the
//! plugin on or off replaces it.

use std::sync::Arc;

use dsh_boot_app_boot::units::u093a::{COMPUTER_USE, ComputerUse, computer_use_apps};
use dsh_cordis::WeakServices;
use futures::StreamExt as _;
use serde_json::{Value, json};

use super::{
    GatewayInvocation, RegisteredRemoteMethod, RemoteFailure, StreamHandler, StreamHandlerFn,
    TypertGatewayDispatcher, UnaryHandler, UnitHandlerFn, bad_request, descriptor, internal,
    require_js_remote_owner,
};

const NAMESPACE: &str = "cuaAccess";

/// Whether a plugin shows previews or animations of the work: only plugins of
/// the original's page do, and this provider replaces theirs.
const PAGE_EXTRAS: [&str; 2] = ["previewAvailable", "animationsAvailable"];

const METHODS: [(&str, &[&str]); 11] = [
    (PAGE_EXTRAS[0], &[]),
    (PAGE_EXTRAS[1], &[]),
    ("systemStatus", &[]),
    ("applications", &[]),
    ("applicationIcons", &[]),
    ("requestPermission", &["permission", "locale"]),
    ("openSettings", &["permission", "locale"]),
    ("revoke", &["id"]),
    ("retryApproval", &["id"]),
    ("systemInputConfiguration", &[]),
    ("setSystemInputBlocked", &["blocked"]),
];

fn permission(args: &[Value]) -> Result<&str, RemoteFailure> {
    match args {
        [Value::String(name), Value::String(locale)]
            if matches!(name.as_str(), "accessibility" | "screenRecording")
                && !locale.trim().is_empty() => Ok(name),
        _ => Err(bad_request("expected a supported permission and locale")),
    }
}

/// Opening the settings pane does not imply consent. Read the same provider's
/// current observations, even if the selected permission is still denied.
async fn request_and_observe<'a, R, S>(
    args: &'a [Value],
    request: impl FnOnce(&'a str) -> R,
    observe: impl FnOnce() -> S,
) -> Result<Value, RemoteFailure>
where
    R: std::future::Future<Output = Result<(), String>>,
    S: std::future::Future<Output = Result<Value, String>>,
{
    request(permission(args)?).await.map_err(internal)?;
    observe().await.map_err(internal)
}

async fn answer(provider: &ComputerUse, method: &str, args: &[Value]) -> Result<Value, RemoteFailure> {
    let text = || {
        args.first().and_then(Value::as_str).ok_or_else(|| bad_request("expected a text argument"))
    };
    let done = |()| Value::Null;
    match method {
        "systemStatus" => provider.system_status().await,
        "applications" => Ok(provider.applications()),
        "applicationIcons" => provider.application_icons().await,
        "requestPermission" => return request_and_observe(
            args, |name| provider.request_permission(name), || provider.system_status(),
        ).await,
        "openSettings" => provider.open_settings(permission(args)?).await.map(done),
        "revoke" => provider.revoke(text()?).await.map(done),
        "retryApproval" => provider.retry_approval(text()?).map(done),
        "systemInputConfiguration" => Ok(provider.system_input_configuration()),
        "setSystemInputBlocked" => {
            let blocked = args.first().and_then(Value::as_bool).ok_or_else(|| bad_request("expected true or false"))?;
            provider.set_system_input_blocked(blocked).map(done)
        }
        _ => return Err(bad_request("unknown computer use method")),
    }
    .map_err(internal)
}

/// Claim the endpoints before the JS Remote table.
pub(super) fn register(dispatcher: &mut TypertGatewayDispatcher, services: &WeakServices) {
    register_session_apps(dispatcher, services);
    for (method, parameters) in METHODS {
        let mut descriptor = descriptor(NAMESPACE, method, parameters.to_vec(), false);
        descriptor.service = NAMESPACE.to_owned();
        let services = services.clone();
        let function: UnitHandlerFn = Arc::new(move |args, invocation: Arc<GatewayInvocation>| {
            let services = services.clone();
            Box::pin(async move {
                require_js_remote_owner(&format!("{NAMESPACE}/{method}"), &invocation)?;
                if PAGE_EXTRAS.contains(&method) {
                    return Ok(Value::Bool(false));
                }
                let provider = services
                    .get::<ComputerUse>(COMPUTER_USE)
                    .ok_or_else(|| internal("Computer use is switched off."))?;
                answer(&provider, method, &args).await
            })
        });
        dispatcher.register(RegisteredRemoteMethod {
            descriptor,
            resources: Vec::new(),
            handler: Arc::new(UnaryHandler { function }),
        });
    }
}

/// The applications a chat worked in, for its Session panel. Both answer while
/// computer use is off, when there is none.
fn register_session_apps(dispatcher: &mut TypertGatewayDispatcher, services: &WeakServices) {
    let mut icon = descriptor(NAMESPACE, "sessionAppIcon", vec!["sessionId", "id"], false);
    icon.service = NAMESPACE.to_owned();
    let services = services.clone();
    let function: UnitHandlerFn = Arc::new(move |args, invocation: Arc<GatewayInvocation>| {
        let services = services.clone();
        Box::pin(async move {
            require_js_remote_owner("cuaAccess/sessionAppIcon", &invocation)?;
            let [Value::String(session), Value::String(id)] = args.as_slice() else {
                return Err(bad_request("expected a session and an application"));
            };
            let icon = match services.get::<ComputerUse>(COMPUTER_USE) {
                Some(provider) => provider.session_app_icon(session, id).await,
                None => None,
            };
            Ok(json!(icon))
        })
    });
    dispatcher.register(RegisteredRemoteMethod {
        descriptor: icon,
        resources: Vec::new(),
        handler: Arc::new(UnaryHandler { function }),
    });

    let mut follow = descriptor(NAMESPACE, "sessionApps", vec!["sessionId"], true);
    follow.service = NAMESPACE.to_owned();
    let function: StreamHandlerFn = Arc::new(move |args: Vec<Value>, invocation: Arc<GatewayInvocation>| {
        Box::pin(async move {
            require_js_remote_owner("cuaAccess/sessionApps", &invocation)?;
            let session = args.first().and_then(Value::as_str).filter(|session| !session.is_empty());
            let session = session.ok_or_else(|| bad_request("expected a session id"))?;
            let lists = futures::stream::unfold(computer_use_apps::follow(session.to_owned()), |mut chat| async move {
                let list = chat.next().await;
                Some((Ok::<_, RemoteFailure>(Some(list)), chat))
            });
            Ok(lists.boxed())
        })
    });
    dispatcher.register(RegisteredRemoteMethod {
        descriptor: follow,
        resources: Vec::new(),
        handler: Arc::new(StreamHandler { function }),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_owner_hears_of_a_chats_applications_and_also_while_computer_use_is_off() {
        use dsh_api_gateway::units::u001::types::{
            CancelToken, Interactions, InvokeRemoteRequest, PeerScope, Principal, PrincipalKind,
        };
        let runtime = dsh_cordis::Runtime::new();
        let mut dispatcher = TypertGatewayDispatcher::new();
        register(&mut dispatcher, &runtime.weak_services());
        let request = |method: &str, args: Value, peer| InvokeRemoteRequest {
            namespace: NAMESPACE.into(),
            method: method.into(),
            args: args.as_object().unwrap().clone(),
            uplink_window: None,
            peer,
            signal: None,
        };
        for kind in [PrincipalKind::Guest, PrincipalKind::Agent] {
            let peer = || PeerScope::with_id("other", Principal { kind, id: None }, Interactions::None, CancelToken::new());
            let apps = request("sessionApps", json!({ "sessionId": "chat" }), peer());
            let denied = dispatcher.stream(apps, None).await.err().unwrap();
            assert_eq!(denied.code, "remote-access/denied");
            let icon = request("sessionAppIcon", json!({ "sessionId": "chat", "id": "a" }), peer());
            assert_eq!(dispatcher.invoke(icon).await.unwrap_err().code, "remote-access/denied");
            let preview = request("previewAvailable", json!({}), peer());
            assert_eq!(dispatcher.invoke(preview).await.unwrap_err().code, "remote-access/denied");
        }
        for extra in PAGE_EXTRAS {
            let shown = dispatcher.invoke(request(extra, json!({}), PeerScope::owner())).await;
            assert_eq!(shown.unwrap(), false, "{extra}");
        }
        let nameless = request("sessionApps", json!({ "sessionId": "" }), PeerScope::owner());
        assert!(dispatcher.stream(nameless, None).await.is_err());
        let apps = request("sessionApps", json!({ "sessionId": "chat" }), PeerScope::owner());
        let mut lists = dispatcher.stream(apps, None).await.unwrap();
        assert_eq!(lists.next().await.unwrap().unwrap().unwrap(), json!([]));
        let quiet = tokio::time::timeout(std::time::Duration::from_millis(50), lists.next()).await;
        assert!(quiet.is_err(), "nothing changed, and the stream stays open");
        let icon = request("sessionAppIcon", json!({ "sessionId": "chat", "id": "a" }), PeerScope::owner());
        assert_eq!(dispatcher.invoke(icon).await.unwrap(), Value::Null);
    }

    #[tokio::test]
    async fn request_returns_observed_denial_not_an_assumed_grant() {
        let args = [json!("screenRecording"), json!("fr")];
        let status = json!({"platform":"darwin", "accessibility":true, "screenRecording":false,
            "helper":{"pid":7}, "parent":{"pid":8}});
        let actual = request_and_observe(&args, |name| async move {
            assert_eq!(name, "screenRecording");
            Ok(())
        }, || async { Ok(status.clone()) }).await.unwrap();
        assert_eq!(actual, status);
    }

    #[tokio::test]
    async fn bad_arguments_and_failed_requests_stop_before_observation() {
        for args in [vec![], vec![json!("accessibility")], vec![json!("other"), json!("en")],
            vec![json!("screenRecording"), Value::Null], vec![json!("accessibility"), json!(" ")]] {
            assert!(request_and_observe(&args, |_| async { panic!("invalid request dispatched") },
                || async { panic!("invalid request observed") }).await.is_err());
        }
        let args = [json!("accessibility"), json!("en")];
        let err = request_and_observe(&args, |_| async { Err("request refused".into()) },
            || async { panic!("failed request observed") }).await.unwrap_err();
        assert_eq!(err.message, "request refused");
        let err = request_and_observe(&args, |_| async { Ok(()) },
            || async { Err("observation failed".into()) }).await.unwrap_err();
        assert_eq!(err.message, "observation failed");
    }
}
