//! Migration unit `u142a`: the overview timeline swimlane and the composed
//! trajectory tab surface.
//!
//! `timeline_view` is the native GPUI port of `TrajectoryTimeline.tsx` — the
//! temporal swimlane visualization the audit flagged as entirely missing from
//! the Rust surface. `view_state` is the presentation-free port of
//! `TrajectoryView.tsx`'s collapse/search/focus derivation; `composed_view`
//! assembles toolbar + timeline + ledger into the exact oracle tab surface.

#[cfg(any(not(target_arch = "wasm32"), feature = "gpui-wasm"))]
pub mod composed_view;
#[cfg(any(not(target_arch = "wasm32"), feature = "gpui-wasm"))]
pub mod timeline_style;
#[cfg(any(not(target_arch = "wasm32"), feature = "gpui-wasm"))]
pub mod timeline_view;
pub mod tooltip;
pub mod view_state;

#[cfg(any(not(target_arch = "wasm32"), feature = "gpui-wasm"))]
pub use composed_view::{TrajectoryView, TrajectoryViewEvent, TrajectoryViewInput};
#[cfg(any(not(target_arch = "wasm32"), feature = "gpui-wasm"))]
pub use timeline_view::{
    TrajectoryTimelineEvent, TrajectoryTimelineSnapshot, TrajectoryTimelineView,
};
pub use tooltip::{
    TimelineRecordDetail, assistant_timing_detail, format_recorded_time, timeline_record_detail,
    timeline_tooltip_label,
};
pub use view_state::{
    TrajectoryViewState, all_collapsed, collapsible_assistant_ids, collapsible_tool_ids,
    collapsible_turn_ids, timeline_mode, toggle_id, toggle_set,
};

#[cfg(test)]
mod tests;
