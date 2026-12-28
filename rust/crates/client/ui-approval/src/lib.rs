//! Rust migration crate for `packages/client/ui-approval`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

#[cfg(target_arch = "wasm32")]
#[path = "platform/browser.rs"]
pub mod browser;

pub mod units;
