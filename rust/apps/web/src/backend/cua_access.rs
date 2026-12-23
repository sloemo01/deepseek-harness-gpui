//! Native owner of the computer use panel's reads and actions
//! (`cuaAccess/*`): macOS permissions and the user's decision for each
//! application, held by the native computer-use provider.
//!
//! The provider's service is looked up at each call, because switching the
//! plugin on or off replaces it.

use std::sync::Arc;

#[cfg(target_os = "macos")]
use dsh_boot_app_boot::units::u093a::{COMPUTER_USE, ComputerUse};
use dsh_cordis::WeakServices;
use serde_json::Value;

use super::{
    GatewayInvocation, RegisteredRemoteMethod, RemoteFailure, TypertGatewayDispatcher,
    UnaryHandler, UnitHandlerFn, bad_request, descriptor, internal, require_js_remote_owner,
};

const NAMESPACE: &str = "cuaAccess";

const METHODS: [(&str, &[&str]); 7] = [
    ("systemStatus", &[]),
    ("applications", &[]),
    ("applicationIcons", &[]),
    ("requestPermission", &["permission", "locale"]),
    ("openSettings", &["permission", "locale"]),
    ("revoke", &["id"]),
    ("retryApproval", &["id"]),
];

#[cfg(any(target_os = "macos", test))]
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
#[cfg(any(target_os = "macos", test))]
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

#[cfg(target_os = "macos")]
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
        _ => return Err(bad_request("unknown computer use method")),
    }
    .map_err(internal)
}

/// Claim the endpoints before the JS Remote table.
pub(super) fn register(dispatcher: &mut TypertGatewayDispatcher, services: &WeakServices) {
    for (method, parameters) in METHODS {
        let mut descriptor = descriptor(NAMESPACE, method, parameters.to_vec(), false);
        descriptor.service = NAMESPACE.to_owned();
        let services = services.clone();
        let function: UnitHandlerFn = Arc::new(move |args, invocation: Arc<GatewayInvocation>| {
            let services = services.clone();
            Box::pin(async move {
                require_js_remote_owner(&format!("{NAMESPACE}/{method}"), &invocation)?;
                #[cfg(target_os = "macos")]
                {
                    let provider = services
                        .get::<ComputerUse>(COMPUTER_USE)
                        .ok_or_else(|| internal("Computer use is switched off."))?;
                    answer(&provider, method, &args).await
                }
                #[cfg(windows)]
                {
                    let _ = (services, args);
                    Err(internal("Computer use is not available on Windows yet"))
                }
            })
        });
        dispatcher.register(RegisteredRemoteMethod {
            descriptor,
            resources: Vec::new(),
            handler: Arc::new(UnaryHandler { function }),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
