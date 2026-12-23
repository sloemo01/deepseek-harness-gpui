//! Coded unary Host calls for the Settings sections. Unlike
//! [`crate::transport::unary`], a refusal keeps its Remote error `code`
//! (`settings/conflict`, `pluginManager/...`) so the shared reducers can
//! branch on it.

use serde_json::Value;

use crate::transport::UnaryFailure;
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

/// Call one Host endpoint with named-object arguments. A successful call
/// without a value answers `Value::Null`.
pub(crate) async fn rpc(method: &'static str, args: Value) -> Result<Value, HostRpcError> {
    match crate::transport::unary_result_within::<Value>(method, args, MAX_RPC_BYTES).await {
        Ok(value) => Ok(value.unwrap_or(Value::Null)),
        Err(UnaryFailure::Transport(message)) if message.contains(" returned HTTP ") => {
            Err(HostRpcError { code: "gateway/http".into(), message })
        }
        Err(UnaryFailure::Transport(message)) => Err(HostRpcError::transport(message)),
        Err(UnaryFailure::Remote(error)) => Err(HostRpcError {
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
        }),
    }
}
