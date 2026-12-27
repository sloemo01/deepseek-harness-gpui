//! Geometry transcribed from the unit's CSS modules, plus the two alias tokens
//! the prelude palette does not carry yet.

use dsh_ui_prelude::Palette;
use dsh_ui_prelude::gpui::{Bounds, Pixels, Rgba, Size};
use dsh_ui_prelude::menu_style;

/// `--dsw-alias-settings-card-fill: var(--dsw-alias-bg-layer-2)`.
pub fn settings_card_fill(p: &Palette) -> Rgba {
    p.alias_bg_layer_2
}

/// `--dsw-alias-settings-card-stroke: var(--dsw-alias-border-l4)`.
pub fn settings_card_stroke(p: &Palette) -> Rgba {
    p.alias_border_l4
}

/// `AgentPresetLabel.module.css`.
pub mod label {
    pub const GAP: f32 = 4.0;
    pub const MAX_WIDTH: f32 = 180.0;
    pub const HEIGHT: f32 = 22.0;
    pub const FONT: f32 = 12.0;
    pub const ICON: f32 = 14.0;
    /// `@container (max-width: 540px)` hides the label first.
    pub const HIDE_BELOW_ROW: f32 = 540.0;

    /// The CSS container query includes its 540px boundary.
    pub fn visible(row_width: f32) -> bool {
        row_width > HIDE_BELOW_ROW
    }
}

/// `AgentPresetSeat.module.css`.
pub mod seat {
    use super::{Bounds, Pixels, Size, menu_style};

    pub const ANCHOR_MIN: f32 = 54.0;
    pub const MAX_WIDTH: f32 = 240.0;
    pub const MIN_HEIGHT: f32 = 28.0;
    pub const PAD_X: f32 = 8.0;
    pub const GAP: f32 = 4.0;
    pub const FONT: f32 = 13.0;
    pub const LINE: f32 = 20.0;
    pub const ICON: f32 = 16.0;
    pub const CHEVRON: f32 = 14.0;
    pub const ITEM_MAX: f32 = 280.0;
    pub const ITEM_DESC_FONT: f32 = 12.0;
    pub const ITEM_DESC_LINE: f32 = 16.0;

    /// Space between the menu and the window's edge.
    const EDGE: f32 = 8.0;
    /// A menu this high needs no more room.
    const ENOUGH: f32 = 380.0;

    /// Where the New Session page's menu goes.
    pub struct MenuPlace {
        pub width: f32,
        /// How far it starts beside its chip's left edge.
        pub shift: f32,
        /// Its largest height.
        pub height: f32,
        pub above: bool,
    }

    /// The place of a menu `width` across at `chip`: below it, and above it
    /// where the window has too little room below.
    pub fn menu_place(chip: Bounds<Pixels>, width: f32, window: Size<Pixels>) -> MenuPlace {
        let width = width.min(f32::from(window.width) - 2.0 * EDGE).max(0.0);
        let left = f32::from(chip.left());
        let shift = (f32::from(window.width) - EDGE - width).min(left).max(EDGE) - left;
        let above = f32::from(chip.top()) - menu_style::ANCHOR - EDGE;
        let below = f32::from(window.height - chip.bottom()) - menu_style::ANCHOR - EDGE;
        let up = below < ENOUGH && above > below;
        MenuPlace { width, shift, height: (if up { above } else { below }).max(0.0), above: up }
    }
}

/// `AgentPresetSection.module.css`.
pub mod section {
    pub const GAP: f32 = 24.0;
    pub const MAX_WIDTH: f32 = 720.0;
    pub const GROUP_GAP: f32 = 10.0;
    pub const GROUP_EXTRA: f32 = 8.0;
    pub const CARD_MIN: f32 = 268.0;
    pub const CARD_GAP: f32 = 12.0;
    pub const CARD_BORDER: f32 = 0.5;
    pub const CARD_PAD: (f32, f32, f32) = (14.0, 16.0, 12.0);
    pub const DESC_LINES: usize = 4;
    pub const DESC_FONT: f32 = 13.0;
    pub const DESC_LINE: f32 = 13.0 * 1.55;
    pub const NAME_FONT: f32 = 15.0;
    pub const NAME_LINE: f32 = 15.0 * 1.4;
    pub const ID_FONT: f32 = 11.0;
    pub const ID_LINE: f32 = 21.0;
    pub const CREATOR_HEIGHT: f32 = 44.0;
    pub const VIEWER_WIDTH: f32 = 720.0;
    pub const VIEWER_MAX_HEIGHT: f32 = 560.0;
    pub const VIEWER_FONT: f32 = 12.5;

    /// `repeat(auto-fill, minmax(268px, 1fr))` column count for a content width.
    pub fn columns(width: f32) -> usize {
        (((width + CARD_GAP) / (CARD_MIN + CARD_GAP)).floor() as usize).max(1)
    }

    /// Width of one grid item at this content width. CSS grid distributes the
    /// free space equally while never shrinking below the 268px track minimum.
    pub fn card_width(width: f32) -> f32 {
        let columns = columns(width) as f32;
        ((width - CARD_GAP * (columns - 1.0)) / columns).max(CARD_MIN)
    }

    /// Used width of a half-point border after snapping to whole device pixels.
    pub fn hairline_width(device_pixel_ratio: f32) -> f32 {
        (CARD_BORDER * device_pixel_ratio).floor().max(1.0) / device_pixel_ratio
    }

    /// Content-box width inside one card's border and horizontal body padding.
    pub fn card_content_width(width: f32, border: f32) -> f32 {
        (card_width(width) - border * 2.0 - CARD_PAD.1 * 2.0).max(0.0)
    }
}

/// `PresetGuideDialog.module.css`.
pub mod guide {
    pub const WIDTH: f32 = 640.0;
    pub const HEIGHT: f32 = 600.0;
    pub const HEADER_PAD: (f32, f32, f32, f32) = (24.0, 24.0, 20.0, 28.0);
    pub const TITLE_FONT: f32 = 20.0;
    pub const TITLE_LINE: f32 = 28.0;
    pub const CLOSE: f32 = 32.0;
    pub const TABS_MARGIN: (f32, f32) = (28.0, 22.0);
    pub const EXAMPLE_GAP: f32 = 28.0;
}

#[cfg(test)]
mod tests {
    use super::seat::menu_place;
    use dsh_ui_prelude::gpui::{Bounds, point, px, size};

    #[test]
    fn the_menu_stays_inside_the_window() {
        let chip = |x: f32, y: f32| Bounds::new(point(px(x), px(y)), size(px(140.0), px(28.0)));
        let wide = menu_place(chip(500.0, 400.0), 340.0, size(px(1280.0), px(860.0)));
        assert_eq!((wide.width, wide.shift, wide.above), (340.0, 0.0, false));
        let phone = menu_place(chip(190.0, 330.0), 340.0, size(px(402.0), px(778.0)));
        assert_eq!((phone.width, 190.0 + phone.shift + phone.width), (340.0, 394.0));
        assert_eq!((phone.above, phone.height), (false, 778.0 - 358.0 - 14.0));
        let narrow = menu_place(chip(170.0, 330.0), 340.0, size(px(320.0), px(568.0)));
        assert_eq!((narrow.width, 170.0 + narrow.shift, narrow.above), (304.0, 8.0, true));
        assert_eq!(narrow.height, 330.0 - 14.0);
    }

    #[test]
    fn auto_fill_columns() {
        assert_eq!(super::section::columns(720.0), 2);
        assert_eq!(super::section::columns(560.0), 2);
        assert_eq!(super::section::columns(500.0), 1);
    }

    #[test]
    fn grid_card_width_matches_css_auto_fill_tracks() {
        assert_eq!(super::section::card_width(720.0), 354.0);
        assert_eq!(super::section::card_width(552.0), 270.0);
        assert_eq!(super::section::card_width(564.0), 276.0);
        assert_eq!(super::section::card_width(500.0), 500.0);
        assert_eq!(super::section::card_width(200.0), 268.0);
    }

    #[test]
    fn hairline_width_snaps_to_whole_device_pixels() {
        assert_eq!(super::section::hairline_width(1.0), 1.0);
        assert_eq!(super::section::hairline_width(1.5), 1.0 / 1.5);
        assert_eq!(super::section::hairline_width(2.0), 0.5);
    }

    #[test]
    fn card_content_width_subtracts_used_border_and_padding() {
        assert_eq!(super::section::card_content_width(564.0, 1.0), 242.0);
        assert_eq!(super::section::card_content_width(564.0, 0.5), 243.0);
        assert_eq!(super::section::card_content_width(720.0, 0.5), 321.0);
    }

    #[test]
    fn header_label_container_boundary_is_inclusive() {
        assert!(!super::label::visible(540.0));
        assert!(!super::label::visible(539.99));
        assert!(super::label::visible(540.01));
    }
}
