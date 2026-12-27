//! Native style values translated from `timeline.css`.
//!
//! GPUI does not interpret CSS custom properties or selectors. These constants preserve the
//! oracle's concrete geometry; semantic colors are resolved from `dsh_ui_prelude::Theme` at
//! render time so light/dark/platform palettes remain identical to the design system.

use dsh_ui_prelude::gpui::{FontFeatures, Rgba, Styled};
use dsh_ui_prelude::theme::Theme;

pub const CONTENT_FONT_SIZE: f32 = 13.0;
pub const CONTENT_LINE_HEIGHT: f32 = 1.5;
pub const PANEL_PADDING: f32 = 16.0;
pub const PANEL_HEADER_BOTTOM: f32 = 16.0;
pub const TAB_GAP: f32 = 20.0;
pub const TAB_BOTTOM_MARGIN: f32 = 20.0;
pub const TAB_VERTICAL_PADDING_TOP: f32 = 10.0;
pub const TAB_VERTICAL_PADDING_BOTTOM: f32 = 12.0;
pub const TAB_UNDERLINE_HEIGHT: f32 = 2.0;
pub const COUNT_RADIUS: f32 = 5.0;
pub const OVERVIEW_PADDING_Y: f32 = 14.0;
pub const OVERVIEW_PADDING_X: f32 = 16.0;
pub const OVERVIEW_RADIUS: f32 = 8.0;
pub const OVERVIEW_PROGRESS_HEIGHT: f32 = 8.0;
pub const PROGRESS_HEIGHT: f32 = 6.0;
pub const TASK_PROGRESS_WIDTH: f32 = 40.0;
pub const TASK_PROGRESS_HEIGHT: f32 = 4.0;
pub const TASK_ROW_MIN_HEIGHT: f32 = 52.0;
pub const TREE_NEST_BORDER: f32 = 1.5;
/// Start of a subtask group inside its parent row, where its line runs.
pub const TREE_NEST_MARGIN: f32 = 11.0;
/// The middle of a row with one line of title, where its dot is.
pub const TREE_CONNECTOR_TOP: f32 = 27.0;
pub const TREE_CONNECTOR_WIDTH: f32 = 12.0;
/// The bend of the line into the last subtask.
pub const TREE_CONNECTOR_BEND: f32 = 6.0;
/// A plan narrower than this drops the bars of its rows and gives titles a second line.
pub const TREE_COMPACT_WIDTH: f32 = 380.0;
pub const STATUS_DOT: f32 = 6.0;
/// `.78em` of the content size.
pub const SMALL_FONT: f32 = 10.14;
/// `.75em` of the content size.
pub const COUNTER_FONT: f32 = 9.75;
pub const TAG_FONT: f32 = 11.0;
/// Room that a task's title keeps in a narrow panel, where its bar gives way.
pub const TASK_TITLE_MIN: f32 = 104.0;
/// `8ch` at [`SMALL_FONT`].
pub const PERCENT_WIDTH: f32 = 50.0;
pub const ICON_BUTTON: f32 = 30.0;
pub const ESTIMATE_HELP_BUTTON: f32 = 24.0;
pub const TASK_ACTION_MIN_HEIGHT: f32 = 40.0;
pub const PLAYBACK_HEIGHT: f32 = 30.0;
pub const CARD_MARGIN_TOP: f32 = 6.0;
pub const CARD_MARGIN_BOTTOM: f32 = 12.0;
pub const CARD_MARGIN_START: f32 = 22.0;
pub const CARD_HEADER_PADDING_X: f32 = 14.0;
pub const CARD_RADIUS: f32 = 8.0;
pub const CARD_PROGRESS_FONT: f32 = 26.0;
pub const CARD_PROGRESS_LINE: f32 = 30.0;
pub const CARD_META_FONT: f32 = 11.0;
pub const CARD_TASK_MIN_HEIGHT: f32 = 32.0;
pub const CARD_COMPACT_WIDTH: f32 = 600.0;
pub const CARD_NARROW_WIDTH: f32 = 360.0;
pub const ANNOTATION_PADDING: f32 = 12.0;
pub const ANNOTATION_GAP: f32 = 12.0;
pub const EDITOR_TEXTAREA_MIN_HEIGHT: f32 = 64.0;
pub const EDITOR_TEXTAREA_MAX_HEIGHT: f32 = 180.0;
pub const EMPTY_PADDING_Y: f32 = 24.0;
pub const EMPTY_PADDING_X: f32 = 16.0;
pub const FOCUS_RING_WIDTH: f32 = 2.0;
pub const FOCUS_RING_OFFSET: f32 = 3.0;
pub const ENTER_FADE_MS: u64 = 150;
pub const CONTROL_HOVER_MS: u64 = 500;
pub const PROGRESS_TRANSITION_MS: u64 = 320;
pub const CONTROL_FLOW_MS: u64 = 3000;

fn mix(alpha: f32, color: Rgba) -> Rgba {
    Rgba {
        a: color.a * alpha,
        ..color
    }
}

/// Digits of one width (`tabular-nums`), so a counting number keeps its place.
pub fn tabular<E: Styled>(mut element: E) -> E {
    element.text_style().get_or_insert_default().font_features =
        Some(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])));
    element
}

/// Status color selected by the same data-state mapping as the CSS variables.
pub fn status_color(theme: &Theme, status: &str) -> Rgba {
    let p = &theme.palette;
    match status {
        "done" => p.alias_state_success_primary,
        "active" => p.alias_state_business_primary,
        "blocked" => p.alias_state_warn_primary,
        _ => p.alias_label_secondary,
    }
}

/// Report-level colors (`--timeline-level`) for levels zero through four.
pub fn level_color(theme: &Theme, level: u32) -> Rgba {
    let p = &theme.palette;
    match level {
        1 => p.alias_state_success_primary,
        2 => p.alias_state_done_primary,
        3 => p.alias_state_warn_primary,
        4 => p.alias_state_error_primary,
        _ => p.alias_chart_messages,
    }
}

/// Priority badge foreground color (`--timeline-priority`).
pub fn priority_color(theme: &Theme, priority: Option<&str>) -> Rgba {
    let p = &theme.palette;
    match priority {
        Some("P0") => p.alias_state_error_primary,
        Some("P1") => p.alias_state_warn_primary,
        Some("P2") => p.alias_state_business_primary,
        _ => p.alias_label_secondary,
    }
}

/// CSS `color-mix(in srgb, color <alpha>, transparent)`.
pub fn faded(color: Rgba, alpha: f32) -> Rgba {
    mix(alpha, color)
}

/// CSS `color-mix(in srgb, first <share>, second)`, which weighs each color by its opacity.
pub fn mixed(first: Rgba, second: Rgba, share: f32) -> Rgba {
    let (one, two) = (first.a * share, second.a * (1.0 - share));
    let a = one + two;
    if a <= 0.0 {
        return Rgba { a: 0.0, ..first };
    }
    let channel = |first: f32, second: f32| (first * one + second * two) / a;
    Rgba {
        r: channel(first.r, second.r),
        g: channel(first.g, second.g),
        b: channel(first.b, second.b),
        a,
    }
}

/// The lines from a task to its subtasks (`--timeline-line`).
pub fn tree_line_color(theme: &Theme) -> Rgba {
    let p = &theme.palette;
    mixed(p.alias_label_secondary, p.alias_border_l1, 0.5)
}

/// CSS `color-mix(in srgb, currentColor 8%, transparent)` used by badges and actions.
pub fn color_mix_8(color: Rgba) -> Rgba {
    mix(0.08, color)
}

/// CSS `color-mix(in srgb, currentColor 25%, transparent)` used by quiet borders.
pub fn color_mix_15(color: Rgba) -> Rgba {
    mix(0.15, color)
}

pub fn color_mix_25(color: Rgba) -> Rgba {
    mix(0.25, color)
}

/// Segmented blocked-work stripe base approximation. Native striped paint belongs to the
/// renderer integration; the base color and geometry are kept here.
pub fn blocked_stripe_color(theme: &Theme) -> Rgba {
    mix(0.22, theme.palette.alias_label_secondary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mix_weighs_colors_by_their_opacity() {
        let white = Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let clear = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        assert_eq!(mixed(white, clear, 0.5), Rgba { a: 0.5, ..white });
        let black = Rgba { a: 1.0, ..clear };
        assert_eq!(
            mixed(white, black, 0.5),
            Rgba {
                r: 0.5,
                g: 0.5,
                b: 0.5,
                a: 1.0
            }
        );
    }
}
