//! Owner share-management operations behind the `liveshareShares` Remote.
//!
//! Behavior port of `host/share-operations.ts`. This trait states the one interface the
//! Remote service calls, so no surface owns a second copy of a side effect. Failures are
//! `LiveshareError` values with a `liveshareShares/` code, which the gateway carries to
//! the client unchanged.

use crate::units::u049d::{
    AddShareSessionsRequest, CreateShareRequest, CreatedShare, LiveshareResult,
    OwnerIdentityRequest, OwnerIdentityStatus, OwnerRelayState, OwnerShareList,
    RelayConnectivityView, RelayPublishView, SetRelayRequest, SetShareCapabilitiesRequest,
    ShareAudit, ShareAuditRequest, ShareCapabilities, ShareCapabilityOffers, SharePermissions,
    ShareSessions, StopShareRequest, StopShareResult, TestPublishRequest,
    UpdateSharePermissionsRequest,
};

/// The fourteen owner operations behind the share-management surface.
///
/// Each method owns one operation's business order; the owner implementation in the
/// host's assembly supplies the share map, Relay authority, worker channel, and
/// persistence queue the operations read.
#[dsh_prelude::async_trait]
pub trait OwnerShareOperations: Send + Sync {
    /// Publish one Session and store the share.
    async fn create(&self, request: CreateShareRequest) -> LiveshareResult<CreatedShare>;

    /// Add source Sessions to one share this host publishes.
    async fn add_sessions(
        &self,
        request: AddShareSessionsRequest,
    ) -> LiveshareResult<ShareSessions>;

    /// Refresh titles and Relay authority, then list this host's shares.
    async fn list(&self) -> LiveshareResult<OwnerShareList>;

    async fn reconnect(&self, request: crate::units::u049d::ReconnectShareRequest) -> LiveshareResult<()>;

    /// Stop one share locally, revoke its forks, and delete its Relay row when reachable.
    async fn stop(&self, request: StopShareRequest) -> LiveshareResult<StopShareResult>;

    /// Change one share's tier, fork switch, or both.
    async fn update_permissions(
        &self,
        request: UpdateSharePermissionsRequest,
    ) -> LiveshareResult<SharePermissions>;

    /// Replace one share's exposed plugin endpoints.
    async fn set_capabilities(
        &self,
        request: SetShareCapabilitiesRequest,
    ) -> LiveshareResult<ShareCapabilities>;

    /// Read the endpoints plugins currently offer.
    fn capabilities(&self) -> LiveshareResult<ShareCapabilityOffers>;

    /// Read the address the owner saved, which is also the address new shares publish to.
    fn relay(&self) -> LiveshareResult<OwnerRelayState>;

    /// Choose the Relay address later shares publish to.
    async fn set_relay(&self, request: SetRelayRequest) -> LiveshareResult<OwnerRelayState>;

    /// Report this host's owner identity for one Relay address.
    async fn identity(&self, request: OwnerIdentityRequest)
    -> LiveshareResult<OwnerIdentityStatus>;

    /// Read the Relay's durable audit trail for one share.
    async fn audit(&self, request: ShareAuditRequest) -> LiveshareResult<ShareAudit>;

    /// Check that the effective Relay answers at all.
    async fn test_relay(&self) -> LiveshareResult<RelayConnectivityView>;

    /// Register one throwaway share to check whether this host may publish.
    async fn test_publish(&self, request: TestPublishRequest) -> LiveshareResult<RelayPublishView>;
}

// The host composition hands its concrete operation set to the remote registry.
use crate::units::u059a::OwnerShareOperations as NativeOperations;
#[dsh_prelude::async_trait]
impl OwnerShareOperations for NativeOperations {
    async fn create(&self, request: CreateShareRequest) -> LiveshareResult<CreatedShare> {
        NativeOperations::create(self, request).await
    }
    async fn add_sessions(&self, request: AddShareSessionsRequest) -> LiveshareResult<ShareSessions> {
        NativeOperations::add_sessions(self, request).await
    }
    async fn list(&self) -> LiveshareResult<OwnerShareList> {
        NativeOperations::list(self).await
    }
    async fn reconnect(&self, request: crate::units::u049d::ReconnectShareRequest) -> LiveshareResult<()> {
        NativeOperations::reconnect(self, request).await
    }
    async fn stop(&self, request: StopShareRequest) -> LiveshareResult<StopShareResult> {
        NativeOperations::stop(self, request).await
    }
    async fn update_permissions(&self, request: UpdateSharePermissionsRequest) -> LiveshareResult<SharePermissions> {
        NativeOperations::update_permissions(self, request).await
    }
    async fn set_capabilities(&self, request: SetShareCapabilitiesRequest) -> LiveshareResult<ShareCapabilities> {
        NativeOperations::set_capabilities(self, request).await
    }
    async fn set_relay(&self, request: SetRelayRequest) -> LiveshareResult<OwnerRelayState> {
        NativeOperations::set_relay(self, request).await
    }
    async fn identity(&self, request: OwnerIdentityRequest) -> LiveshareResult<OwnerIdentityStatus> {
        NativeOperations::identity(self, request).await
    }
    async fn audit(&self, request: ShareAuditRequest) -> LiveshareResult<ShareAudit> {
        NativeOperations::audit(self, request).await
    }
    async fn test_relay(&self) -> LiveshareResult<RelayConnectivityView> {
        NativeOperations::test_relay(self).await
    }
    async fn test_publish(&self, request: TestPublishRequest) -> LiveshareResult<RelayPublishView> {
        NativeOperations::test_publish(self, request).await
    }
    fn capabilities(&self) -> LiveshareResult<ShareCapabilityOffers> {
        Ok(NativeOperations::capabilities(self))
    }
    fn relay(&self) -> LiveshareResult<OwnerRelayState> {
        Ok(NativeOperations::relay(self))
    }
}
