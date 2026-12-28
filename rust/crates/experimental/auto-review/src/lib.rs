//! Rust migration crate for `packages/experimental/auto-review`.
//!
//! The fixed reviewer policy, the closed risk/decision protocol, the denial text
//! and the prompt rendering live in [`units::u076a`]; [`plugin`] is the Cordis
//! face that publishes the Auto preset and the `tools/pre-execute` review gate.

pub mod plugin;
pub mod units;
