//! Native Rust/GPUI migration of `packages/experimental/client-ui-stats/src/client/StatsTable.tsx`.
//!
//! The module is split into a platform-neutral statistics/row behavior core and
//! a GPUI render adapter. Its public surface is limited to behavior present in
//! the TypeScript oracle.

pub mod format;
pub mod interactions;
pub mod logic;
pub mod model;
pub mod projection;
pub mod rows;
pub mod totals;
pub mod tree;
pub mod view;

pub use format::*;
pub use interactions::*;
pub use logic::*;
pub use model::*;
pub use projection::*;
pub use rows::*;
pub use totals::*;
pub use tree::*;
pub use view::*;
