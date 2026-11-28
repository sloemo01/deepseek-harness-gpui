//! Browser transport carriers for the canonical Typert Remote protocol.

#[cfg(not(target_arch = "wasm32"))]
pub mod fetch;
#[cfg(not(target_arch = "wasm32"))]
pub mod recovery_driver;
pub mod websocket;
pub mod wire;
