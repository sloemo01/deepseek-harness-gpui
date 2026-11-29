//! Migration unit `u142a`: the overview timeline swimlane and the composed
//! trajectory tab surface.
//!
//! `timeline_view` is the native GPUI port of `TrajectoryTimeline.tsx` — the
//! temporal swimlane visualization the audit flagged as entirely missing from
//! the Rust surface. `view_state` is the presentation-free port of
//! `TrajectoryView.tsx`'s collapse/search/focus derivation; `composed_view`
//! assembles toolbar + timeline + ledger into the exact oracle tab surface.

pub mod composed_view;
pub mod timeline_style;
pub mod timeline_view;
pub mod tooltip;
pub mod view_state;

pub use composed_view::{TrajectoryView, TrajectoryViewEvent, TrajectoryViewInput};
pub use timeline_view::{
    TrajectoryTimelineEvent, TrajectoryTimelineSnapshot, TrajectoryTimelineView,
    assistant_timing_detail,
};
pub use tooltip::{
    TimelineRecordDetail, format_recorded_time, timeline_record_detail, timeline_tooltip_label,
};
pub use view_state::{
    TrajectoryViewState, all_collapsed, collapsible_assistant_ids, collapsible_tool_ids,
    collapsible_turn_ids, timeline_mode, toggle_id, toggle_set,
};

#[cfg(test)]
mod tests;
