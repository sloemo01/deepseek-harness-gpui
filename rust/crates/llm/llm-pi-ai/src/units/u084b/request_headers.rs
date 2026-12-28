//! Plugins that add headers to a pi-ai inference call.
use std::collections::BTreeMap;
use std::sync::Arc;

use dsh_cordis::Context;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsBridge, JsCompatFacade};
use serde_json::{Value, json};

use crate::units::u084a::adapter::{HeaderErrorKind, PiAiRequestHeaderContext, PrepareHeadersFn, PreparedHeaders};

/// The event's name in the original.
const EVENT: &str = "llm-pi-ai/request-headers";

/// Asks the worker's plugins, while one of them listens.
pub(super) fn from_plugins(ctx: &Context) -> Box<PrepareHeadersFn> {
    let services = ctx.weak_services();
    Box::new(move |request, headers| {
        let bridge = services
            .get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .map(|facade| facade.bridge().clone())
            .filter(|bridge| bridge.listens_to(EVENT));
        Box::pin(async move {
            match bridge {
                Some(bridge) => ask(&bridge, &request, headers).await,
                None => Ok(headers),
            }
        })
    })
}

/// A worker that ends meanwhile fails the call: the request must not leave
/// without what a listener was adding.
async fn ask(
    bridge: &Arc<dyn JsBridge>,
    request: &PiAiRequestHeaderContext,
    headers: BTreeMap<String, String>,
) -> PreparedHeaders {
    let input = json!({ "request": request, "headers": headers });
    let id = format!("{EVENT}:{}", uuid::Uuid::new_v4());
    let answer = bridge.invoke_waterfall(&id, EVENT, input, Value::Null, None).await.map_err(|error| (HeaderErrorKind::Other, format!("the plugins could not be asked: {error}")))?;
    if let Some(failed) = answer.get("failed") {
        return Err(match (failed["type"] == true, failed["message"].as_str()) {
            (true, _) => (HeaderErrorKind::TypeError, String::new()),
            (_, Some(message)) => (HeaderErrorKind::Other, message.to_owned()),
            (_, None) => (HeaderErrorKind::Other, crate::units::u084a::adapter::request_header_diagnostic(HeaderErrorKind::Other, None)),
        });
    }
    serde_json::from_value(answer["headers"].clone()).map_err(|_| (HeaderErrorKind::TypeError, String::new()))
}

#[cfg(test)]
#[path = "request_headers_tests.rs"]
mod tests;
