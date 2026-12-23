//! Rust migration crate for `packages/core/tool-executor-ptc`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

pub mod calls;
pub mod dispatch_log;
pub mod executor;
pub mod run_code;
pub mod units;
