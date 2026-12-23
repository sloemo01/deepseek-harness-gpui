//! Rust migration crate for `packages/experimental/worktree`.
//!
//! The Git, path and process behavior lives in [`units::u079b`]; [`plugin`] is the
//! Cordis face that publishes it as the `worktrees` service.

pub mod plugin;
pub mod units;
