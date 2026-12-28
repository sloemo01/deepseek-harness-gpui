//! Rust migration crate for `packages/experimental/deepseek-chat-import`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

#[cfg(not(target_arch = "wasm32"))]
pub mod plugin;
pub mod units;
