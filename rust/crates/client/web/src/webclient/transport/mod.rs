//! Browser transport carriers for the canonical Typert Remote protocol.

#[path = "platform/fetch.rs"]
pub mod fetch;
#[cfg(not(target_arch = "wasm32"))]
#[path = "platform/recovery_driver.rs"]
pub mod recovery_driver;
#[path = "platform/websocket.rs"]
pub mod websocket;
pub mod wire;
