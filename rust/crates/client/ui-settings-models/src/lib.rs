//! Rust migration crate for `packages/client/ui-settings-models`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

pub mod section;
mod title_model;
pub use title_model::{AuxiliaryModelCard, Scope as AuxiliaryScope, builtin_titles};
pub mod units;
