//! Native owner of the Computer Use panel's PTC execution reads
//! (`cuaAccess/ptcConfiguration`, `cuaAccess/enablePersistentPtc`).
//!
//! The oracle answers from the JavaScript `ptcRuntime` that its `run_code`
//! executor shares. Here `run_code` runs on the native executor's own Node
//! runtime, so the JavaScript runtime's mode and its `ptc-runtime` profile row
//! do not describe, or change, how PTC programs run. The panel therefore reads
//! the native executor's retention, and the profile row is not offered for
//! editing.

use std::sync::Arc;

use dsh_boot_app_boot::units::u093a::NATIVE_RUN_CODE_RETAINS_STATE;
use serde_json::{Value, json};

use super::{
    GatewayInvocation, RegisteredRemoteMethod, RemoteFailure, TypertGatewayDispatcher,
    UnaryHandler, UnitHandlerFn, descriptor, failure, require_js_remote_owner,
};

const NAMESPACE: &str = "cuaAccess";
pub(super) const PTC_CONFIGURATION: &str = "ptcConfiguration";
pub(super) const ENABLE_PERSISTENT_PTC: &str = "enablePersistentPtc";

/// The oracle's code for a profile without a shared PTC runtime: DSH has no
/// program runtime for Computer use.
const UNAVAILABLE: &str = "cua/ptc-runtime-unavailable";
const UNAVAILABLE_MESSAGE: &str = "DSH has no program runtime for Computer use, so it cannot keep memory across calls";

/// `ptcConfiguration()`: whether PTC programs keep memory across calls, and
/// whether a profile entry can switch them to persistent execution.
fn ptc_configuration(retains_state: bool) -> Value {
    json!({ "persistent": retains_state, "writable": false })
}

/// `enablePersistentPtc()`: an already persistent runtime is left intact;
/// otherwise there is no runtime to switch.
fn enable_persistent_ptc(retains_state: bool) -> Result<Value, RemoteFailure> {
    if retains_state {
        return Ok(Value::Null);
    }
    Err(failure(UNAVAILABLE, UNAVAILABLE_MESSAGE))
}

fn answer(
    method: &'static str,
    invocation: &GatewayInvocation,
    retains_state: bool,
) -> Result<Value, RemoteFailure> {
    require_js_remote_owner(&format!("{NAMESPACE}/{method}"), invocation)?;
    match method {
        PTC_CONFIGURATION => Ok(ptc_configuration(retains_state)),
        _ => enable_persistent_ptc(retains_state),
    }
}

/// Claim both endpoints before the JS Remote table, so the worker's
/// `cuaAccess` Service keeps serving only the permission and approval methods.
pub(super) fn register(dispatcher: &mut TypertGatewayDispatcher) {
    for method in [PTC_CONFIGURATION, ENABLE_PERSISTENT_PTC] {
        let mut descriptor = descriptor(NAMESPACE, method, Vec::new(), false);
        descriptor.service = NAMESPACE.to_owned();
        let function: UnitHandlerFn = Arc::new(move |_args, invocation: Arc<GatewayInvocation>| {
            let outcome = answer(method, &invocation, NATIVE_RUN_CODE_RETAINS_STATE);
            Box::pin(async move { outcome })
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

    #[test]
    fn per_call_execution_reads_as_not_persistent_and_not_writable() {
        assert_eq!(
            ptc_configuration(false),
            json!({ "persistent": false, "writable": false })
        );
        assert_eq!(
            ptc_configuration(true),
            json!({ "persistent": true, "writable": false })
        );
    }

    #[test]
    fn enabling_refuses_without_a_program_runtime_and_keeps_a_persistent_runtime() {
        let refused = enable_persistent_ptc(false).unwrap_err();
        assert_eq!(refused.code, "cua/ptc-runtime-unavailable");
        assert_eq!(refused.message, UNAVAILABLE_MESSAGE);
        assert_eq!(enable_persistent_ptc(true).unwrap(), Value::Null);
    }
}
