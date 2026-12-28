//! Migration unit `u156a`: native subagent catalog, lineage switcher,
//! Session-panel section, and read-only composer presentation.

#[cfg(not(target_arch = "wasm32"))]
pub mod controller;
pub mod activity;
pub mod copy;
mod culling;
pub mod lineage;
#[cfg(test)]
mod locales;
pub mod model;
pub mod plugin;
pub mod readonly;
pub mod section;
pub mod switcher;
pub mod tree;

#[cfg(not(target_arch = "wasm32"))]
pub use controller::*;
pub use copy::*;
pub use lineage::*;
pub use model::*;
pub use plugin::*;
pub use readonly::*;
pub use section::*;
pub use switcher::*;
pub use tree::*;
