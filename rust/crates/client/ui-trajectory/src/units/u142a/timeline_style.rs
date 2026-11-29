//! Geometry and color resolution transcribed from `TrajectoryTimeline.module.css`.
//!
//! The stylesheet resolves every color through `color-mix(in srgb, …)` against
//! live theme tokens; the native port evaluates the same expressions against
//! the active prelude palette, so dark and light themes both match the oracle.

use dsh_ui_prelude::Palette;
use dsh_ui_prelude::gpui::Rgba;

use crate::units::u132a::TrajectoryCellKind;
use crate::units::u140b::style::srgb_mix;

/// `.root` border-bottom width.
pub const ROOT_BORDER: f32 = 0.5;
/// `.plot` height.
pub const PLOT_HEIGHT: f32 = 50.0;
/// `.labels` column width.
pub const LABELS_WIDTH: f32 = 44.0;
/// `.labels` border-right width.
pub const LABELS_BORDER: f32 = 0.5;
/// `.labels` font size (10px overriding the xs-13 shorthand).
pub const LABELS_FONT_SIZE: f32 = 10.0;
/// Lane label vertical positions (`nth-child` 1..3).
pub const LABEL_TOPS: [f32; 3] = [7.0, 21.0, 35.0];
/// `.lanes` top inset.
pub const LANES_TOP: f32 = 7.0;
/// `.lanes` bottom inset.
pub const LANES_BOTTOM: f32 = 7.0;
/// Lane pitch: `top: calc(var(--trajectory-span-lane) * 14px)`.
pub const LANE_PITCH: f32 = 14.0;
/// `.span` height.
pub const SPAN_HEIGHT: f32 = 8.0;
/// `.span` border-radius.
pub const SPAN_RADIUS: f32 = 1.0;
/// `.span` `min-width`.
pub const SPAN_MIN_WIDTH: f32 = 2.0;
/// Per-edge span gap cap (`min(widthPercent * 0.08%, 1px)`).
pub const SPAN_GAP_MAX: f32 = 1.0;
/// `.span[data-equal-duration='true']` fixed width.
pub const EQUAL_DURATION_WIDTH: f32 = 8.0;
/// `.turnBoundary` width.
pub const TURN_BOUNDARY_WIDTH: f32 = 0.5;
/// `.earlierHistory` width.
pub const EARLIER_WIDTH: f32 = 28.0;

/// `.span` background for one kind, before state overrides.
pub fn span_color(kind: TrajectoryCellKind, p: &Palette) -> Rgba {
    match kind {
        TrajectoryCellKind::User => p.alias_state_business_primary,
        TrajectoryCellKind::Context => {
            srgb_mix(p.alias_state_success_primary, p.alias_label_secondary, 0.68)
        }
        TrajectoryCellKind::Message => decoding_color(p),
        TrajectoryCellKind::Tool | TrajectoryCellKind::Subtool => p.alias_state_warn_label,
        TrajectoryCellKind::System | TrajectoryCellKind::Compacted => p.alias_label_secondary,
    }
}

/// `--trajectory-assistant-decoding-color`.
pub fn decoding_color(p: &Palette) -> Rgba {
    srgb_mix(
        p.alias_brand_primary_new_colorprimary_new_color,
        p.alias_state_error_secondary,
        0.60,
    )
}

/// `--trajectory-assistant-ttft-color`: 54% decoding color over `bg-layer-2`.
pub fn ttft_color(p: &Palette) -> Rgba {
    srgb_mix(decoding_color(p), p.alias_bg_layer_2, 0.54)
}

/// `.span[data-error='true']`.
pub fn error_color(p: &Palette) -> Rgba {
    p.alias_state_error_primary
}

/// `.turnBoundary` background.
pub fn turn_boundary_color(p: &Palette) -> Rgba {
    p.alias_border_l2
}

/// `color-mix(in srgb, color weight%, transparent)` — the weight applies to
/// the alpha channel because the second mix input is fully transparent.
fn srgb_mix_alpha(color: Rgba, weight: f32) -> Rgba {
    Rgba {
        a: color.a * weight,
        ..color
    }
}

/// `.selection` background at rest.
pub fn selection_wash(p: &Palette) -> Rgba {
    srgb_mix_alpha(p.alias_state_business_primary, 0.12)
}

/// `.selection[data-dragging='true']`.
pub fn selection_wash_dragging(p: &Palette) -> Rgba {
    srgb_mix_alpha(p.alias_state_business_primary, 0.18)
}

/// The ±100vw shadow wash dimming the region outside the selection:
/// `color-mix(in srgb, bg-layer-1 58%, transparent)`.
pub fn selection_dim(p: &Palette) -> Rgba {
    srgb_mix_alpha(p.alias_bg_layer_1, 0.58)
}

/// `.selectionEdges` edge color.
pub fn selection_edge(p: &Palette) -> Rgba {
    p.alias_state_business_primary
}

/// `.hoverLine` color.
pub fn hover_line_color(p: &Palette) -> Rgba {
    p.alias_state_business_primary
}

/// Outer ring for the current record: solid business primary at 2px.
pub fn ring_current(p: &Palette) -> Rgba {
    p.alias_state_business_primary
}

/// Outer ring for a hovered record: business primary at 80% over transparent.
pub fn ring_hover(p: &Palette) -> Rgba {
    srgb_mix_alpha(p.alias_state_business_primary, 0.8)
}

/// The shared 1px inner ring: solid `bg-layer-2` separating span and outer ring.
pub fn ring_inner(p: &Palette) -> Rgba {
    p.alias_bg_layer_2
}

/// `.earlierHistory` background: `linear-gradient(to right, bg-layer-2 0,
/// bg-layer-2 38%, transparent 100%)`. The solid first stop covers 0–38% and
/// the fade runs to fully transparent at the trailing edge.
pub fn earlier_background(p: &Palette) -> dsh_ui_prelude::gpui::Background {
    use dsh_ui_prelude::gpui::{linear_color_stop, linear_gradient};
    linear_gradient(
        90.0,
        linear_color_stop(p.alias_bg_layer_2, 0.38),
        linear_color_stop(
            Rgba {
                a: 0.0,
                ..p.alias_bg_layer_2
            },
            1.0,
        ),
    )
}
