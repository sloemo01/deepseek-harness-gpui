//! Rust migration crate for `packages/client/ui-attachment`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

pub mod browser_model;

#[cfg(target_arch = "wasm32")]
#[path = "platform/browser.rs"]
pub mod browser;

#[cfg(not(target_arch = "wasm32"))]
pub mod units;
