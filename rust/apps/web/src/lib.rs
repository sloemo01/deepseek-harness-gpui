//! Rust migration crate for `apps/web`.
//!
//! Implementation ownership during the migration is split by generated unit
//! directories. Integration passes are expected to replace this compatibility
//! layout with idiomatic crate modules after the behavior is available.

pub mod account_backend;
pub mod backend;
pub mod session_state;
mod background_jobs;
pub mod command_plane;
mod office_fonts;
mod office_preview;
mod pdf_preview;
mod permission_plane;
pub mod plugin_inventory;
pub mod plugin_management;
mod plugin_market;
pub mod profile_settings;
pub mod pairing;
pub mod directory_apps;
pub mod present_host;
pub mod remote_connection;
pub mod schedule;
pub mod session_content;
mod session_list_index;
pub use session_list_index::composition_fingerprint;
pub(crate) mod session_trash;
pub(crate) mod shortcuts;
pub mod skill_assets;
pub mod speech;
mod skills;
pub mod terminal;
pub mod title_plane;
pub mod units;
pub mod webhost;
pub mod workspace_changes;
pub mod workspace_files;
