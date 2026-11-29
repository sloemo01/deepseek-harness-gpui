//! Rust migration crate for `packages/client/connection`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

#[cfg(not(target_arch = "wasm32"))]
pub mod host;
#[cfg(not(target_arch = "wasm32"))]
pub mod http_rpc;
pub mod units;

#[cfg(not(target_arch = "wasm32"))]
pub use host::{
    ConnectionAuthentication, HostAuthenticationProvider, HostAuthenticationRegistration,
    HostConnectionService, HostPeer, HostPeerAdmission, select_token_entry_url, token_login_url,
    trust_request_from_web,
};
#[cfg(not(target_arch = "wasm32"))]
pub use http_rpc::{HttpUnaryRpc, UnaryRpcError};
