//! Geometry and motion constants transcribed from the client stylesheets.

/// `--dsw-radius-*` (`base.css`).
pub mod radius {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 20.0;
    pub const PANEL: f32 = 28.0;
    pub const PILL: f32 = 999.0;
}

/// `--ds-transition-duration*` and `--ds-ease-in-out` (`base.css`).
pub mod motion {
    use std::time::Duration;

    pub const FAST: Duration = Duration::from_millis(100);
    pub const STANDARD: Duration = Duration::from_millis(200);
    pub const SLOW: Duration = Duration::from_millis(300);
    /// `cubic-bezier(0.4, 0, 0.2, 1)`.
    pub const EASE_IN_OUT: (f32, f32, f32, f32) = (0.4, 0.0, 0.2, 1.0);
    /// CSS's `ease`, `ease-in` and `ease-out`.
    pub const EASE: (f32, f32, f32, f32) = (0.25, 0.1, 0.25, 1.0);
    pub const EASE_IN: (f32, f32, f32, f32) = (0.42, 0.0, 1.0, 1.0);
    pub const EASE_OUT: (f32, f32, f32, f32) = (0.0, 0.0, 0.58, 1.0);
    /// Sets off quickly and comes to rest slowly.
    pub const GLIDE: (f32, f32, f32, f32) = (0.22, 1.0, 0.36, 1.0);

    /// Evaluate [`EASE_IN_OUT`] at linear progress `t` (Newton iteration on x).
    pub fn ease_in_out(t: f32) -> f32 {
        cubic_bezier(EASE_IN_OUT, t)
    }

    pub fn cubic_bezier((x1, y1, x2, y2): (f32, f32, f32, f32), t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let bez = |a: f32, b: f32, s: f32| {
            let u = 1.0 - s;
            3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
        };
        let dbez = |a: f32, b: f32, s: f32| {
            let u = 1.0 - s;
            3.0 * u * u * a + 6.0 * u * s * (b - a) + 3.0 * s * s * (1.0 - b)
        };
        let mut s = t;
        for _ in 0..8 {
            let dx = dbez(x1, x2, s);
            if dx.abs() < 1e-6 {
                break;
            }
            s = (s - (bez(x1, x2, s) - t) / dx).clamp(0.0, 1.0);
        }
        bez(y1, y2, s)
    }
}

/// `focus.css`.
pub mod focus {
    pub const RING_WIDTH: f32 = 2.0;
}

/// `scrollbar.css`.
pub mod scrollbar {
    pub const WIDTH: f32 = 5.0;
}

/// `SidebarRoot.module.css`.
pub mod sidebar {
    pub const FONT_SIZE: f32 = 14.0;
    pub const INLINE_PADDING: f32 = 8.0;
    pub const BLOCK_PADDING: f32 = 6.0;
    pub const ROW_PADDING: f32 = 12.0;
    pub const LABEL_GAP: f32 = 6.0;
    pub const PAINT_INSET: f32 = 3.0;
    /// Corner of the painted row: the oracle's 12px radius loses its 3px
    /// transparent inline border on one axis, so this averages 9px and 12px.
    pub const ROW_RADIUS: f32 = 10.5;
    /// macOS traffic-light strip holding the panel toggle.
    pub const TOP_STRIP_HEIGHT: f32 = 52.0;
    /// `.topStrip + .logoRow` overlap.
    pub const TOP_STRIP_LOGO_OVERLAP: f32 = 12.0;
    pub const LOGO_ROW_HEIGHT: f32 = 60.0;
    pub const LOGO_ROW_GAP: f32 = 8.0;
    pub const BRAND_MARK: f32 = 24.0;
    pub const BRAND_NAME_SIZE: f32 = 18.0;
    pub const BRAND_NAME_LINE_HEIGHT: f32 = 24.0;
    pub const BRAND_NAME_LETTER_SPACING_EM: f32 = 0.04;
    pub const ICON_BUTTON: f32 = 28.0;
    pub const NEW_SESSION_HEIGHT: f32 = 38.0;
    pub const NEW_SESSION_PADDING_Y: f32 = 8.0;
    pub const NEW_SESSION_PADDING_X: f32 = 12.0;
    pub const NEW_SESSION_LINE_HEIGHT: f32 = 22.0;
    pub const NEW_SESSION_BORDER: f32 = 0.5;
    pub const RAIL_PADDING_TOP: f32 = 18.0;
    pub const RAIL_PADDING_X: f32 = 10.0;
    pub const RAIL_PADDING_BOTTOM: f32 = 6.0;
    pub const RAIL_BUTTON: f32 = 36.0;
    pub const RAIL_GAP: f32 = 12.0;
}

/// `ConversationRoot.module.css` and `HeroShell.module.css`.
pub mod conversation {
    pub const HEADER_MIN_HEIGHT: f32 = 76.0;
    pub const HEADER_BLANK_HEIGHT: f32 = 52.0;
    pub const HEADER_PADDING_TOP: f32 = 10.0;
    pub const HEADER_PADDING_LEFT: f32 = 20.0;
    pub const HEADER_PADDING_RIGHT: f32 = 28.0;
    pub const TITLE_ROW_MIN_HEIGHT: f32 = 30.0;
    pub const TAB_MARGIN_TOP: f32 = 10.0;
    pub const TAB_HIT_BOX: f32 = 35.0;
    pub const TAB_INDICATOR: f32 = 2.0;
    pub const CHAT_CONTENT_MIN: f32 = 680.0;
    pub const CHAT_CONTENT_MAX: f32 = 920.0;
    /// Least width the reader may drag the transcript to (`CONTENT_MIN`).
    pub const CHAT_CONTENT_USER_MIN: f32 = 640.0;
    /// Column width kept outside a dragged transcript (`CONTENT_EDGE_BUDGET`).
    pub const CHAT_CONTENT_EDGE_BUDGET: f32 = 176.0;
    /// Gap between the transcript edge and its width handle.
    pub const WIDTH_HANDLE_GAP: f32 = 24.0;
    /// Widest hit area of a width handle.
    pub const WIDTH_HANDLE_MAX: f32 = 10.0;
    pub const CHAT_CONTENT_RATIO: f32 = 0.64;
    pub const HERO_PADDING_X: f32 = 24.0;
    pub const HERO_STACK_GAP: f32 = 12.0;
    pub const HERO_HEADLINE_SIZE: f32 = 26.0;
    pub const HERO_HEADLINE_LINE_HEIGHT: f32 = 32.0;
    pub const HERO_HEADLINE_WEIGHT: f32 = 500.0;
    pub const HERO_HEADLINE_GAP: f32 = 10.0;
    pub const HERO_TITLE_GAP: f32 = 7.0;

    /// The reader's dragged transcript width, as `f32` bits; `0` means none.
    static USER_WIDTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    /// The reader's chosen transcript width (`dsh.conversation.contentWidth`).
    pub fn user_content_width() -> Option<f32> {
        let bits = USER_WIDTH.load(std::sync::atomic::Ordering::Relaxed);
        (bits != 0).then(|| f32::from_bits(bits))
    }

    /// Replace the reader's transcript width; `None` returns to the default.
    pub fn set_user_content_width(width: Option<f32>) {
        let bits = width
            .filter(|width| width.is_finite() && *width > 0.0)
            .map_or(0, f32::to_bits);
        USER_WIDTH.store(bits, std::sync::atomic::Ordering::Relaxed);
    }

    /// `resolveContentWidth`: a preference is kept within
    /// `[640, max(640, column - 176)]`; without one the width is
    /// `clamp(680px, column * 0.64, 920px)`.
    pub fn resolve_content_width(column: f32, preference: Option<f32>) -> f32 {
        match preference {
            Some(preference) => {
                let max = CHAT_CONTENT_USER_MIN.max(column - CHAT_CONTENT_EDGE_BUDGET);
                preference.max(CHAT_CONTENT_USER_MIN).min(max)
            }
            None => (column * CHAT_CONTENT_RATIO).clamp(CHAT_CONTENT_MIN, CHAT_CONTENT_MAX),
        }
    }

    /// `--dsh-chat-content-width`: the reader's width or the default clamp.
    /// The oracle applies it as the transcript column's `max-width` with
    /// `width: 100%` (ChatView `.column`), so the used width is capped by the
    /// column itself; narrow columns run the transcript edge-to-edge while the
    /// composer's own side clearance insets its card.
    pub fn chat_content_width(column: f32) -> f32 {
        resolve_content_width(column, user_content_width()).min(column.max(0.0))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn default_width_follows_the_column() {
            assert_eq!(resolve_content_width(800.0, None), 680.0);
            assert_eq!(resolve_content_width(1250.0, None), 800.0);
            assert_eq!(resolve_content_width(2000.0, None), 920.0);
        }

        #[test]
        fn a_preference_stays_between_the_minimum_and_the_edge_budget() {
            assert_eq!(resolve_content_width(1400.0, Some(300.0)), 640.0);
            assert_eq!(resolve_content_width(1400.0, Some(1000.0)), 1000.0);
            assert_eq!(resolve_content_width(1000.0, Some(1000.0)), 824.0);
            assert_eq!(resolve_content_width(700.0, Some(1000.0)), 640.0);
        }
    }
}

/// `InputBar.module.css`.
pub mod composer {
    pub const CARD_RADIUS: f32 = super::radius::PANEL;
    pub const CARD_PADDING_TOP: f32 = 8.0;
    pub const CARD_GAP: f32 = 12.0;
    pub const SIDE_CLEARANCE: f32 = 16.0;
    pub const DOCK_BOTTOM: f32 = 4.0;
    pub const INPUT_MIN_DOCKED: f32 = 36.0;
    pub const INPUT_MIN_HERO: f32 = 52.0;
    pub const INPUT_PADDING: (f32, f32, f32, f32) = (4.0, 8.0, 0.0, 14.0);
    pub const SCROLL_MARGIN_RIGHT: f32 = 4.0;
    pub const TEXT_MAX_HEIGHT: f32 = 336.0;
    pub const ROW_PADDING: (f32, f32, f32) = (4.0, 8.0, 8.0);
    pub const ROW_GAP: f32 = 12.0;
    pub const ROUND_BUTTON: f32 = 32.0;
    pub const PENDING_DOT: f32 = 8.0;

    /// `--dsh-composer-card-max-width`: chat content width + 32px.
    pub fn card_max_width(column: f32) -> f32 {
        super::conversation::chat_content_width(column) + 32.0
    }
}

/// Empty, loading, error, and retry surfaces (`WorkspaceBrowser`,
/// `WorkspacePicker`, input-trigger `MenuView`, and primitive `Toast`).
pub mod states {
    use std::time::Duration;

    /// Shared skeleton pulse: 2s `cubic-bezier(0.36, 0, 0.64, 1)`.
    pub const SKELETON_PULSE: Duration = Duration::from_millis(2000);
    pub const SKELETON_PULSE_EASE: (f32, f32, f32, f32) = (0.36, 0.0, 0.64, 1.0);
    pub const SKELETON_OPACITY_LOW: f32 = 0.6;
    pub const SKELETON_LOW_AT: f32 = 0.4;
    pub const SKELETON_RECOVERY_AT: f32 = 0.8;

    /// Opacity of the shared skeleton pulse at `progress` in `[0, 1]`:
    /// 1 → 0.6 at 40% → 1 at 80–100%, each segment eased by
    /// [`SKELETON_PULSE_EASE`].
    ///
    /// @param progress Linear progress through one pulse period.
    /// @returns The opacity for that progress.
    pub fn skeleton_opacity(progress: f32) -> f32 {
        let ease = |t: f32| super::motion::cubic_bezier(SKELETON_PULSE_EASE, t.clamp(0.0, 1.0));
        let depth = 1.0 - SKELETON_OPACITY_LOW;
        if progress < SKELETON_LOW_AT {
            1.0 - depth * ease(progress / SKELETON_LOW_AT)
        } else if progress < SKELETON_RECOVERY_AT {
            SKELETON_OPACITY_LOW
                + depth * ease((progress - SKELETON_LOW_AT) / (SKELETON_RECOVERY_AT - SKELETON_LOW_AT))
        } else {
            1.0
        }
    }

    /// Input-trigger menu pending rows.
    pub const MENU_SKELETON_ROW_MIN_HEIGHT: f32 = 34.0;
    pub const MENU_SKELETON_ROW_PADDING_X: f32 = 8.0;
    pub const MENU_SKELETON_ROW_PADDING_Y: f32 = 6.0;
    pub const MENU_SKELETON_BAR_HEIGHT: f32 = 18.0;
    pub const MENU_SKELETON_WIDTHS: [f32; 2] = [0.32, 0.48];

    /// Workspace content-search pending rows.
    pub const SEARCH_SKELETON_ROW_MIN_HEIGHT: f32 = 48.0;
    pub const SEARCH_SKELETON_ROW_PADDING_TOP: f32 = 6.0;
    pub const SEARCH_SKELETON_ROW_PADDING_BOTTOM: f32 = 7.0;
    pub const SEARCH_SKELETON_DOT: f32 = 16.0;
    pub const SEARCH_SKELETON_BARS_GAP: f32 = 6.0;
    pub const SEARCH_SKELETON_TITLE_WIDTH: f32 = 0.65;
    pub const SEARCH_SKELETON_TITLE_HEIGHT: f32 = 16.0;
    pub const SEARCH_SKELETON_SNIPPET_WIDTH: f32 = 0.9;
    pub const SEARCH_SKELETON_SNIPPET_HEIGHT: f32 = 13.0;

    /// Workspace empty/search-empty text blocks.
    pub const SEARCH_EMPTY_PADDING_X: f32 = 12.0;
    pub const SEARCH_EMPTY_PADDING_Y: f32 = 16.0;
    pub const EMPTY_STATE_MARGIN_TOP: f32 = 80.0;
    pub const EMPTY_STATE_PADDING_X: f32 = 12.0;
    pub const EMPTY_STATE_GAP: f32 = 8.0;
    pub const EMPTY_STATE_ICON: f32 = 24.0;
    pub const EMPTY_STATE_ICON_MARGIN_BOTTOM: f32 = 4.0;
    pub const EMPTY_STATE_FONT_SIZE: f32 = 13.0;
    pub const EMPTY_STATE_LINE_HEIGHT: f32 = 20.0;

    /// Folder-error modal, menu status, and small form error copy.
    pub const ERROR_TEXT_MARGIN_TOP: f32 = 8.0;
    pub const ERROR_TEXT_FONT_SIZE: f32 = 12.0;
    pub const ERROR_TEXT_LINE_HEIGHT: f32 = 18.0;
    pub const MODAL_ACTION_MIN_WIDTH: f32 = 72.0;

    /// Primitive Toast geometry and motion.
    pub const TOAST_TOP: f32 = 40.0;
    pub const TOAST_Z_INDEX: u16 = 1100;
    pub const TOAST_GAP: f32 = 10.0;
    pub const TOAST_MAX_WIDTH: f32 = 640.0;
    pub const TOAST_VIEWPORT_MARGIN: f32 = 48.0;
    pub const TOAST_PADDING_X: f32 = 16.0;
    pub const TOAST_PADDING_Y: f32 = 12.0;
    pub const TOAST_FONT_SIZE: f32 = 14.0;
    pub const TOAST_LINE_HEIGHT: f32 = 22.0;
    /// Detail-document loading skeleton and failure row.
    pub const DETAIL_DOCUMENT_SECTION_GAP: f32 = 12.0;
    pub const DETAIL_DOCUMENT_SKELETON_GAP: f32 = 10.0;
    pub const DETAIL_DOCUMENT_BAR_HEIGHT: f32 = 12.0;
    pub const DETAIL_DOCUMENT_LONG_MAX_WIDTH: f32 = 480.0;
    pub const DETAIL_DOCUMENT_LONG_WIDTH: f32 = 0.9;
    pub const DETAIL_DOCUMENT_SHORT_MAX_WIDTH: f32 = 240.0;
    pub const DETAIL_DOCUMENT_SHORT_WIDTH: f32 = 0.5;
    pub const DETAIL_DOCUMENT_FAILURE_GAP: f32 = 10.0;
    pub const DETAIL_DOCUMENT_ERROR_GAP: f32 = 6.0;
    pub const DETAIL_DOCUMENT_ERROR_FONT_SIZE: f32 = 13.0;
    pub const DETAIL_DOCUMENT_ERROR_LINE_HEIGHT: f32 = 20.0;
    pub const DETAIL_DOCUMENT_MAX_HEIGHT: f32 = 560.0;
    pub const DETAIL_DOCUMENT_MAX_HEIGHT_VH: f32 = 0.6;
    pub const DETAIL_DOCUMENT_PADDING_Y: f32 = 12.0;
    pub const DETAIL_DOCUMENT_RULE_WIDTH: f32 = 0.5;

    /// Connection-recovery indicator geometry and motion.
    pub const CONNECTION_INDICATOR_HEIGHT: f32 = 28.0;
    pub const CONNECTION_INDICATOR_PADDING_X: f32 = 8.0;
    pub const CONNECTION_INDICATOR_ICON: f32 = 14.0;
    pub const CONNECTION_INDICATOR_GAP: f32 = 4.0;
    pub const CONNECTION_INDICATOR_BORDER_WIDTH: f32 = 1.0;
    pub const CONNECTION_INDICATOR_FONT_SIZE: f32 = 12.0;
    pub const CONNECTION_INDICATOR_LINE_HEIGHT: f32 = 18.0;
    pub const CONNECTION_INDICATOR_ENTER: Duration = Duration::from_millis(150);
    pub const CONNECTION_INDICATOR_EXIT: Duration = Duration::from_millis(150);
    pub const CONNECTION_INDICATOR_COLOR_TRANSITION: Duration = Duration::from_millis(160);
    pub const CONNECTION_INDICATOR_DOT_CYCLE: Duration = Duration::from_millis(1500);
    pub const CONNECTION_INDICATOR_SECOND_DOT_AT: f32 = 0.3333;
    pub const CONNECTION_INDICATOR_THIRD_DOT_AT: f32 = 0.6666;

    /// Popup-select error/status strip geometry.
    pub const POPUP_STATUS_PADDING_X: f32 = 8.0;
    pub const POPUP_STATUS_PADDING_Y: f32 = 7.0;
    pub const POPUP_STATUS_FONT_SIZE: f32 = 12.0;
    pub const POPUP_ERROR_GAP: f32 = 6.0;
    pub const POPUP_ERROR_PADDING_X: f32 = 7.0;
    pub const POPUP_ERROR_PADDING_Y: f32 = 5.0;
    pub const POPUP_ERROR_FONT_SIZE: f32 = 11.0;
    pub const POPUP_RETRY_PADDING_X: f32 = 7.0;
    pub const POPUP_RETRY_PADDING_Y: f32 = 2.0;
    pub const POPUP_RETRY_BORDER_WIDTH: f32 = 0.5;

    /// Directory browser status/error strips and floating slow-scan pill.
    pub const DIRECTORY_STATUS_PADDING: f32 = 4.0;
    pub const DIRECTORY_STATUS_RESERVED_RIGHT: f32 = 120.0;
    pub const DIRECTORY_STATUS_FONT_SIZE: f32 = 12.0;
    pub const DIRECTORY_STATUS_LINE_HEIGHT: f32 = 18.0;
    pub const DIRECTORY_LOADING_RIGHT: f32 = 16.0;
    pub const DIRECTORY_LOADING_BOTTOM: f32 = 8.0;
    pub const DIRECTORY_LOADING_PADDING_X: f32 = 8.0;
    pub const DIRECTORY_LOADING_PADDING_Y: f32 = 2.0;

    pub const TOAST_ENTER_Y: f32 = -6.0;
    pub const TOAST_ENTER: Duration = Duration::from_millis(160);
    pub const TOAST_HOLD_DEFAULT: Duration = Duration::from_millis(3000);
    pub const TOAST_FADE: Duration = Duration::from_millis(1000);
}

/// `apps/desktop/src/main.ts` and `windows-layout.ts`.
pub mod window {
    pub const DEFAULT_SIZE: (f32, f32) = (1280.0, 820.0);
    pub const MIN_SIZE: (f32, f32) = (520.0, 600.0);
    pub const TRAFFIC_LIGHT_POSITION: (f32, f32) = (16.0, 18.0);
    /// `AppFrame.module.css` leading chrome clearance past the traffic lights.
    pub const MAC_LEADING_CLEARANCE: f32 = 160.0;
    pub const MAC_LEADING_CLEARANCE_FULLSCREEN: f32 = 84.0;
    pub const WINDOWS_TITLEBAR_HEIGHT: f32 = 40.0;
    /// Native Windows caption buttons are 46px wide.
    pub const WINDOWS_CAPTION_BUTTON_WIDTH: f32 = 46.0;
}

#[cfg(test)]
mod tests {
    #[test]
    fn ease_in_out_hits_endpoints() {
        assert!(super::motion::ease_in_out(0.0).abs() < 1e-4);
        assert!((super::motion::ease_in_out(1.0) - 1.0).abs() < 1e-4);
        assert!(super::motion::ease_in_out(0.5) > 0.5);
    }

    #[test]
    fn chat_width_clamps() {
        assert_eq!(super::conversation::chat_content_width(1000.0), 680.0);
        assert_eq!(super::conversation::chat_content_width(2000.0), 920.0);
        assert_eq!(super::conversation::chat_content_width(500.0), 500.0);
    }
}
