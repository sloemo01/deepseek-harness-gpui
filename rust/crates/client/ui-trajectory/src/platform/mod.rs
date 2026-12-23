//! Browser (Leptos) rendering layer for the trajectory swimlane surface.
//!
//! The V27 rebuild of this crate was GPUI-only; this module is the exact
//! oracle swimlane ported to the browser rendering layer so the web mount can
//! assemble the trajectory tab with minimal glue: project transcript rows
//! through [`build_turn_models`], mount [`TrajectorySwimlaneView`], and link
//! [`TRAJECTORY_CSS`] into the artifact stylesheet cascade.

pub mod ledger;
pub mod table;
pub mod timeline;
pub mod toolbar;
pub mod view;

pub use ledger::{TrajectoryCellRow, TrajectoryGroupHeaderRow, TrajectoryTurnHeaderRow};
pub use table::TrajectoryDenseTable;
pub use timeline::TrajectoryTimeline;
pub use toolbar::TrajectoryToolbar;
pub use view::{SwimlaneInputRow, SwimlaneRowKind, TrajectorySwimlaneView, build_turn_models};

/// The exact oracle trajectory stylesheet (views, toolbar, timeline, cell,
/// turn, and group-header modules), class keys mechanically prefixed per
/// source file. Exported for the artifact cascade; runtime code must link the
/// asset rather than injecting this text.
pub const TRAJECTORY_CSS: &str = include_str!("trajectory.css");
