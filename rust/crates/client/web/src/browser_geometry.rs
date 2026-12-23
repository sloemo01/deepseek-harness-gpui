//! Browser shell frame geometry mirrored from the TypeScript `ui-layout` contract.

pub const CENTER_MIN: f64 = 400.0;
pub const SIDEBAR_MIN: f64 = 264.0;
pub const SIDEBAR_MAX: f64 = 420.0;
pub const SIDEBAR_DEFAULT: f64 = 280.0;
pub const SIDEBAR_COLLAPSED: f64 = 56.0;
pub const SIDEBAR_DRAWER_BREAKPOINT: f64 = 768.0;
pub const SIDEBAR_AUTO_COLLAPSE: f64 = 1024.0;
pub const RIGHTBAR_MIN: f64 = 300.0;
pub const RIGHTBAR_MAX_RATIO: f64 = 0.7;
pub const RIGHTBAR_DEFAULT_RATIO: f64 = 0.45;

pub fn clamp_width(px: f64, min: f64, max: f64) -> f64 {
    px.round().clamp(min, max)
}

pub fn rightbar_preference(width: Option<f64>, viewport: f64) -> f64 {
    width.unwrap_or_else(|| {
        (viewport * RIGHTBAR_DEFAULT_RATIO)
            .round()
            .max(RIGHTBAR_MIN)
    })
}

pub fn rightbar_track(width: Option<f64>, viewport: f64, sidebar: f64, open: bool) -> f64 {
    if !open {
        return 0.0;
    }
    let available = viewport - sidebar - CENTER_MIN;
    if available < RIGHTBAR_MIN {
        return 0.0;
    }
    let requested = clamp_width(
        rightbar_preference(width, viewport),
        RIGHTBAR_MIN,
        viewport * RIGHTBAR_MAX_RATIO,
    );
    requested.min(available)
}

pub fn sidebar_collapsed(viewport: f64, sidebar_closed: bool, narrow_expanded: bool) -> bool {
    if viewport < SIDEBAR_AUTO_COLLAPSE {
        !narrow_expanded
    } else {
        sidebar_closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_match_oracle_column_contract() {
        assert_eq!(clamp_width(263.6, SIDEBAR_MIN, SIDEBAR_MAX), SIDEBAR_MIN);
        assert_eq!(clamp_width(280.4, SIDEBAR_MIN, SIDEBAR_MAX), 280.0);
        assert_eq!(clamp_width(420.4, SIDEBAR_MIN, SIDEBAR_MAX), SIDEBAR_MAX);
        assert_eq!(rightbar_preference(None, 1440.0), 648.0);
        assert_eq!(rightbar_preference(None, 500.0), RIGHTBAR_MIN);
    }

    #[test]
    fn right_track_shrinks_then_disappears_before_center_minimum() {
        assert_eq!(rightbar_track(Some(500.0), 1440.0, 280.0, false), 0.0);
        assert_eq!(rightbar_track(Some(500.0), 1440.0, 280.0, true), 500.0);
        assert_eq!(rightbar_track(Some(900.0), 1000.0, 280.0, true), 320.0);
        assert_eq!(rightbar_track(Some(500.0), 900.0, 280.0, true), 0.0);
    }

    #[test]
    fn narrow_sidebar_override_does_not_rewrite_wide_close_state() {
        assert!(sidebar_collapsed(1000.0, false, false));
        assert!(!sidebar_collapsed(1000.0, false, true));
        assert!(!sidebar_collapsed(1200.0, false, false));
        assert!(sidebar_collapsed(1200.0, true, true));
    }
}
