//! Rust migration crate for `packages/client/ui-trajectory`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

// Shared dependency face. The native units consume the migration prelude;
// the browser target cannot compile tokio, so it consumes the re-exported
// serialization/time crates directly through the same `crate::prelude` path.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use dsh_prelude as prelude;
#[cfg(target_arch = "wasm32")]
pub(crate) mod prelude {
    pub use chrono;
    pub use serde_json;
}

pub mod units;

#[cfg(feature = "test-support")]
pub mod measurement;

#[cfg(all(target_arch = "wasm32", feature = "leptos-browser"))]
#[path = "platform/mod.rs"]
pub mod web;
