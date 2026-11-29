//! Migration unit `u128b`: the dockkit embedder contract, measurement rules,
//! pointer-gesture ownership, internal render prop shares, and native style
//! constants.
//!
//! Native Rust port of `packages/client/ui-dockkit`'s `contract/**`,
//! `components/measure.ts`, `components/pointer.ts`, `components/render.ts`,
//! and `components/dockkit.module.css`. The layout model in [`types`] is the
//! canonical contract type set consumed by the engine unit (`u128c`); behavior
//! is platform-neutral except for explicit pointer/measurement adapter
//! facades, which GPUI renderers implement at the event/layout boundary.

pub mod adapter;
pub mod float_gestures;
pub mod measure;
pub mod pointer;
pub mod render;
pub mod stylesheet;
pub mod surface_gestures;
pub mod tab_strip;
pub mod types;

pub use adapter::{DockIntents, DockLabels, DropZoneLabels, TabMenuExtras, TabRenderer};
pub use float_gestures::{
    DrawnSample, FloatFrame, FloatGesture, FloatGestureMode, FloatLayerGestures, FloatRelease,
    FloatReturn, FloatSettlement, FloatSpringStart, ReachedFloat, VELOCITY_WINDOW_MS, Velocity,
    dragged_rect, float_bounds, raised, release_velocity, return_record_matches, same_rect,
    sample_drawn,
};
pub use measure::{
    MeasureNode, MeasuredStyle, NO_RECT, UNMEASURED, chip_minimum, divider_size, fit_of,
    measure_pane_fits, pane_elements, px, same_fits, split_control_footprint,
};
pub use pointer::{
    GestureFollowers, GestureOwner, PointerCaptureTarget, PointerEventData, PointerFollowers,
    PointerId, SharedCaptureTarget, capture_pointer,
};
pub use render::{
    GetTabTriggerProps, PaneCallbacks, SplitBlock, TabTriggerHandlers, TriggerContextMenuEvent,
    TriggerKeyEvent,
};
pub use surface_gestures::{
    DividerDrag, DropZones, SIZE_TOLERANCE, TabDrag, TabDragFrame, TabDragSettlement, hit_test,
    same_sizes,
};
pub use tab_strip::{
    ActiveChipScroll, ChipKeyAction, HiddenSides, STRIP_FADE, activation_changes,
    active_chip_scroll_delta, active_chip_scroll_left, chip_key_action, chip_to_focus,
    hidden_sides, middle_click_closes, pane_click_focuses, quiet_chip, selects,
    split_blocked_title, split_control_hidden, strip_window_drag_claimed,
};
pub use types::*;

#[cfg(test)]
mod tests;
