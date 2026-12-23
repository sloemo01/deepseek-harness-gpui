//! Exact docking, overlay, section, and row geometry from `SessionPanel.module.css`.

/// 40px clear of the transcript column, past its width handle.
pub const PANEL_CLEAR: f32 = 40.0;
/// 8px from the Chat frame's end edge.
pub const PANEL_EDGE: f32 = 8.0;
/// Minimum docked panel width.
pub const PANEL_MIN_WIDTH: f32 = 300.0;
/// Maximum docked panel width.
pub const PANEL_MAX_WIDTH: f32 = 360.0;
/// Overlay width over the transcript.
pub const PANEL_OVERLAY_WIDTH: f32 = 280.0;
/// Panel top inset.
pub const PANEL_TOP: f32 = 12.0;
/// Bottom clearance in addition to the composer height.
pub const PANEL_BOTTOM_CLEARANCE: f32 = 24.0;
/// The end reserve the panel asks the Conversation body to keep free: 40 + 8 + 300.
pub const PANEL_REQUIRED_RESERVE: f32 = PANEL_CLEAR + PANEL_EDGE + PANEL_MIN_WIDTH;
/// Shared 5px WebKit scrollbar width.
pub const SCROLLBAR_WIDTH: f32 = 5.0;
/// Transparent end border holding the bar 2px from the panel edge.
pub const SCROLLBAR_EDGE_BORDER: f32 = 2.0;
/// Panel vertical padding.
pub const PANEL_VERTICAL_PADDING: f32 = 6.0;
/// Panel start padding.
pub const PANEL_START_PADDING: f32 = 8.0;
/// `calc(8px - 2px - var(--dsh-scrollbar-width))`, 1px with the standard bar.
pub const PANEL_END_PADDING: f32 = PANEL_START_PADDING - SCROLLBAR_EDGE_BORDER - SCROLLBAR_WIDTH;

/// Docked panel width: clamp(300px, gutter − 40px − 8px, 360px).
pub fn docked_width(aside_gutter: f32) -> f32 {
    (aside_gutter - PANEL_CLEAR - PANEL_EDGE).clamp(PANEL_MIN_WIDTH, PANEL_MAX_WIDTH)
}

/// The Conversation reserve-room step, clamped to 0..1px as the CSS registered length is.
pub fn reserve_room(end_reserve_max: f32) -> f32 {
    ((end_reserve_max - PANEL_CLEAR - PANEL_EDGE - PANEL_MIN_WIDTH) * 10_000_000.0 + 1.0)
        .clamp(0.0, 1.0)
}

/// Width of the dock probe. Values below zero are zero and `max-width` caps it at 1px.
pub fn probe_width(aside_gutter: f32, end_reserve_max: f32) -> f32 {
    (aside_gutter - PANEL_CLEAR - PANEL_EDGE - PANEL_MIN_WIDTH + 1.0)
        .max(reserve_room(end_reserve_max))
        .clamp(0.0, 1.0)
}

/// Whether the probe has room (`width >= 1px`, the visibility threshold).
pub fn probe_fits(aside_gutter: f32, end_reserve_max: f32) -> bool {
    probe_width(aside_gutter, end_reserve_max) >= 1.0
}

/// Overlay width: min(280px, 100% − 2 × 8px), floored at zero for degenerate hosts.
pub fn overlay_width(aside_width: f32) -> f32 {
    PANEL_OVERLAY_WIDTH
        .min(aside_width - 2.0 * PANEL_EDGE)
        .max(0.0)
}

/// Maximum panel height above the composer stack.
pub fn panel_max_height(viewport_height: f32, composer_height: f32) -> f32 {
    (viewport_height - composer_height - PANEL_BOTTOM_CLEARANCE).max(0.0)
}

/// Entrance/exit time and cubic-bezier(0.4, 0, 0.2, 1).
pub const PANEL_MOTION_MS: u64 = 160;
pub const PANEL_MOTION_EASING: (f32, f32, f32, f32) = (0.4, 0.0, 0.2, 1.0);

/// Row geometry shared by all marked rows.
pub mod row {
    pub const MIN_HEIGHT: f32 = 28.0;
    pub const INLINE_PADDING: f32 = 6.0;
    pub const GAP: f32 = 8.0;
    pub const ICON_BOX: f32 = 16.0;
    pub const MENU_WIDTH: f32 = 16.0;
    pub const MENU_TARGET: f32 = 24.0;
    pub const MENU_TARGET_BLEED: f32 = -4.0;
    pub const DETAIL_VERTICAL_PADDING: f32 = 4.0;
    pub const DETAIL_FIRST_LINE_ICON_HEIGHT: f32 = 20.0;
    pub const DETAIL_LINE_HEIGHT: f32 = 17.0;
}

/// Section geometry.
pub mod section {
    pub const PADDING_TOP: f32 = 4.0;
    pub const PADDING_BOTTOM: f32 = 6.0;
    pub const SEPARATOR_MARGIN_TOP: f32 = 2.0;
    pub const SEPARATOR_PADDING_TOP: f32 = 8.0;
    pub const SEPARATOR_WIDTH: f32 = 0.5;
    pub const HEAD_MIN_HEIGHT: f32 = 24.0;
    pub const HEAD_INLINE_PADDING: f32 = 6.0;
    pub const HEAD_GAP: f32 = 8.0;
    pub const ACTIONS_GAP: f32 = 2.0;
    pub const GRIP_RIGHT: f32 = 2.0;
    pub const GRIP_BOX: f32 = 24.0;
    pub const GRIP_ICON: f32 = 14.0;
    pub const DROP_LINE_HEIGHT: f32 = 2.0;
    pub const DROP_LINE_INLINE_INSET: f32 = 6.0;
    pub const DROP_BEFORE_TOP: f32 = -1.0;
    pub const DROP_AFTER_BOTTOM: f32 = -2.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_is_one_pixel_exactly_at_the_docking_gutter() {
        assert_eq!(
            [
                probe_width(0.0, 0.0),
                probe_width(347.0, 0.0),
                probe_width(347.5, 0.0),
                probe_width(348.0, 0.0),
                probe_width(900.0, 0.0)
            ],
            [0.0, 0.0, 0.5, 1.0, 1.0]
        );
        assert_eq!(docked_width(348.0), PANEL_MIN_WIDTH);
        assert_eq!(348.0 - docked_width(348.0) - PANEL_EDGE, PANEL_CLEAR);
        assert_eq!([docked_width(377.0), docked_width(500.0)], [329.0, 360.0]);
    }

    #[test]
    fn reserve_step_gives_room_exactly_at_the_requested_reserve() {
        assert_eq!(
            [
                probe_width(260.0, 347.0),
                probe_width(260.0, 347.96),
                probe_width(260.0, 348.0),
                probe_width(260.0, 900.0)
            ],
            [0.0, 0.0, 1.0, 1.0]
        );
        assert!(probe_fits(348.0, 348.0));
        assert!(!probe_fits(347.0, 0.0));
        assert!(probe_fits(348.0, 0.0));
    }

    #[test]
    fn overlay_and_padding_metrics_match_css() {
        assert_eq!(overlay_width(296.0), 280.0);
        assert_eq!(overlay_width(280.0), 264.0);
        assert_eq!(PANEL_END_PADDING, 1.0);
        assert_eq!(PANEL_REQUIRED_RESERVE, 348.0);
    }
}
