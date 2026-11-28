//! Native connection protocol, trust fence, RPC envelopes, and recovery controller.

#[cfg(not(target_arch = "wasm32"))]
pub mod controller;
pub mod recovery;
pub mod rpc;
pub mod trust;

#[cfg(not(target_arch = "wasm32"))]
pub use controller::*;
pub use rpc::*;
pub use trust::*;

/// Launch-token exchange route for API clients.
pub const CONNECT_PATH: &str = "/connect";
