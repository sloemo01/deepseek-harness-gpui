//! Rust migration crate for `packages/experimental/translator`.
//!
//! The behaviour library lives in [`units::u075b`]; [`plugin`] is the Cordis
//! face that publishes it as the `translator` service.

pub mod plugin;
pub mod units;
