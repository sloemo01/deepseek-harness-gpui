//! Forwarded Remote event activation for the standalone browser host.
//!
//! The oracle Web bundle activates `api-remotes` inside the Host Cordis runtime
//! after the Typert Gateway exists. This module is the Rust browser launcher
//! composition of that same seam: one native event-plane provider, then the
//! application-selected forwarded-event source. The source owns a fixed
//! 31-entry allowlist listener set; no cache grows with connected Clients here.
//! Shutdown consumes the runtime, cancels the Gateway registration, and drops
//! every listener through the Cordis effect stack.

use std::sync::Arc;

use dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime;
use dsh_api_remotes::units::u010b::host::ApiRemotesPlugin;
use dsh_cordis::{EVENT_PLANE_SERVICE_KEY, EventPlane, EventPlaneProvider, Runtime};

/// Owning handle for the browser host's forwarded-event activation.
pub struct ForwardedRemoteEvents {
    runtime: Runtime,
}

impl ForwardedRemoteEvents {
    /// Cancel the source and unwind listener/service effects newest-first.
    pub async fn shutdown(self) {
        self.runtime.shutdown().await;
    }

    #[cfg(test)]
    pub(crate) fn plane(&self) -> Arc<EventPlane> {
        self.runtime
            .get::<EventPlane>(EVENT_PLANE_SERVICE_KEY)
            .expect("forwarded Remote events activation provides the Cordis event plane")
    }
}

/// Activate the oracle `api-remotes` contribution over a fresh Host event plane.
///
/// Activation happens before the web listener publishes readiness so a browser
/// can never observe a ready transport whose `$events` source is absent.
pub async fn activate_forwarded_remote_events(
    gateway: Arc<TypertGatewayRuntime>,
) -> Result<ForwardedRemoteEvents, String> {
    let mut runtime = Runtime::new();
    let provider = EventPlaneProvider::new(Arc::new(EventPlane::new()));
    if let Err(error) = runtime.mount(&provider).await {
        runtime.shutdown().await;
        return Err(format!(
            "webhost: failed to mount the Cordis event plane: {error}"
        ));
    }
    let remotes = ApiRemotesPlugin::new(gateway);
    if let Err(error) = runtime.mount(&remotes).await {
        runtime.shutdown().await;
        return Err(format!(
            "webhost: failed to mount api-remotes forwarded events: {error}"
        ));
    }
    Ok(ForwardedRemoteEvents { runtime })
}
