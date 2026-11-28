//! Rust migration crate for `packages/client/web`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

#[cfg(target_arch = "wasm32")]
pub mod browser_app;
#[cfg(not(target_arch = "wasm32"))]
pub mod composition;
#[cfg(not(target_arch = "wasm32"))]
pub mod navigation;
#[cfg(not(target_arch = "wasm32"))]
pub mod units;
#[cfg(not(target_arch = "wasm32"))]
pub mod webclient;
