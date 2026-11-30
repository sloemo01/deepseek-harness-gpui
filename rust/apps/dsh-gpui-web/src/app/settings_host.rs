//! Coded unary Host calls for the Settings sections. Unlike
//! [`crate::transport::unary`], a refusal keeps its Remote error `code`
//! (`settings/conflict`, `pluginManager/...`) so the shared reducers can
//! branch on it.

use js_sys::Uint8Array;
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestCredentials, RequestInit, RequestMode, Response};

const MAX_RPC_BYTES: u32 = 2 * 1024 * 1024;

/// A refused or failed Host call.
#[derive(Clone, Debug)]
pub(crate) struct HostRpcError {
    pub code: String,
    pub message: String,
}

impl HostRpcError {
    fn transport(message: impl Into<String>) -> Self {
        Self {
            code: "transport/unavailable".into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for HostRpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(rename = "rpcId")]
    rpc_id: String,
    result: EnvelopeResult,
}

#[derive(Deserialize)]
struct EnvelopeResult {
    ok: bool,
    value: Option<Value>,
    error: Option<Value>,
}

fn js_error(error: JsValue) -> HostRpcError {
    HostRpcError::transport(error.as_string().unwrap_or_else(|| format!("{error:?}")))
}

/// Call one Host endpoint with named-object arguments. A successful call
/// without a value answers `Value::Null`.
pub(crate) async fn rpc(method: &'static str, args: Value) -> Result<Value, HostRpcError> {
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
    let request =
        Request::new_with_str_and_init(&format!("/api/{method}"), &options).map_err(js_error)?;
    request
        .headers()
        .set("content-type", "application/json")
        .map_err(js_error)?;
    let window = web_sys::window().ok_or_else(|| HostRpcError::transport("no window"))?;
    let response: Response = JsFuture::from(window.fetch_with_request(&request))
        .await
        .and_then(JsCast::dyn_into)
        .map_err(js_error)?;
    if !response.ok() {
        return Err(HostRpcError {
            code: "gateway/http".into(),
            message: format!("{method} returned HTTP {}", response.status()),
        });
    }
    let buffer = JsFuture::from(response.array_buffer().map_err(js_error)?)
        .await
        .map_err(js_error)?;
    let buffer = Uint8Array::new(&buffer);
    if buffer.length() > MAX_RPC_BYTES {
        return Err(HostRpcError::transport(format!(
            "{method} response exceeded {MAX_RPC_BYTES} bytes"
        )));
    }
    let envelope: Envelope = serde_json::from_slice(&buffer.to_vec())
        .map_err(|error| HostRpcError::transport(format!("{method}: {error}")))?;
    if envelope.rpc_id != rpc_id {
        return Err(HostRpcError::transport(format!(
            "{method} returned a mismatched RPC id"
        )));
    }
    if envelope.result.ok {
        return Ok(envelope.result.value.unwrap_or(Value::Null));
    }
    let error = envelope.result.error.unwrap_or_default();
    Err(HostRpcError {
        code: error
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("remote/failed")
            .to_owned(),
        message: error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("request failed")
            .to_owned(),
    })
}
