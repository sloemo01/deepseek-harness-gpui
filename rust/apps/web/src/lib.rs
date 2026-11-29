//! Rust migration crate for `apps/web`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

pub mod account_backend;
pub mod backend;
pub mod command_plane;
mod permission_plane;
pub mod profile_settings;
pub(crate) mod shortcuts;
mod skills;
pub mod terminal;
pub mod title_plane;
pub mod units;
pub mod webhost;
pub mod workspace_changes;
pub mod workspace_files;
