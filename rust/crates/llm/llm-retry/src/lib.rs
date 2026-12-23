//! Rust migration crate for `packages/llm/llm-retry`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

pub mod units;

pub mod plugin;

pub use plugin::{LlmRetryPlugin, PLUGIN_NAME, REQUIRED_SERVICES, validate_config};
pub use units::u089a::LlmRetryExecutor;
