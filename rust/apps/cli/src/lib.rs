//! Rust migration crate for `apps/cli`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

pub mod browser_surface_factories;
pub mod js_bridge_diet;
pub mod profile_resolution;
pub mod units;
