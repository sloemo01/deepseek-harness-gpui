//! Migration unit `u007c` for `packages/host/webserver`.
//!
//! Implements structured index injections, bind-address validation, route and
//! fallback registration with disposal, first-decision admission, in-process
//! resource reads, and index rendering behind narrow host-integration facades.

pub mod injections;
pub mod js_mirror;
pub mod server;

pub use injections::{
    IndexInjection, IndexInjectionPlacement, READY_MARKUP, render_index_injections,
};
pub use server::{
    AsyncIndexTap, RegistrationGuard, TlsConfig, WEB_UPGRADE_SOCKET_BUFFER_CHUNKS, WebAdmission, WebBodyStream,
    WebAuthPolicy, WebAuthRequest, WebAuthenticationRule, WebCompression, WebEntryUrl, WebFileBody,
    WebGate, WebGateHook, WebPeer, WebRequestHook, WebResource, WebResourceRequest, WebResourceRoute, WebResponse,
    WebRouteKind, WebServer, WebServerConfig, WebServerError, WebTransport, WebUpgradeHook,
    WebUpgradeInvocation, WebUpgradeNext, WebUpgradeRoute, WebUpgradeSocket,
    WebUpgradeSocketCommand, WebUpgradeSocketIo, bind_url_host, is_loopback_host, is_wildcard_host,
    normalize_bind_address, owner_resource, resource, url_pathname, validate_config, web_upgrade_socket_pair,
};
