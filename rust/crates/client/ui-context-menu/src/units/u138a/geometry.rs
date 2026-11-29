//! Geometry transcribed from `Menu.module.css` for contextual pointer menus.

/// Outer card padding.
pub const CARD_PADDING: f32 = 4.0;
/// Layout-viewport inset used by contextual popups on every side.
pub const VIEWPORT_MARGIN: f32 = 12.0;
/// Gap between the zero-size pointer anchor and the card.
pub const ANCHOR_GAP: f32 = 4.0;
/// Primary context-menu card width bounds before the viewport clamp.
pub const MIN_WIDTH: f32 = 144.0;
pub const MAX_WIDTH: f32 = 360.0;
/// Child submenu cards use a slightly wider minimum in the oracle stylesheet.
pub const SUBMENU_MIN_WIDTH: f32 = 163.0;
/// Regular row metrics.
pub const ROW_HEIGHT: f32 = 34.0;
pub const ITEM_PADDING_X: f32 = 8.0;
pub const ITEM_GAP: f32 = 6.0;
pub const ICON_SIZE: f32 = 14.0;
pub const FONT_SIZE: f32 = 13.0;
pub const LINE_HEIGHT: f32 = 20.0;
/// Shortcut keycaps inside a menu row (`.shortcut .shortcutKeys`).
pub const SHORTCUT_GAP: f32 = 3.0;
pub const SHORTCUT_FONT_SIZE: f32 = 11.0;
pub const SHORTCUT_LINE_HEIGHT: f32 = 16.0;
/// Group separator and pinned-footer hairline metrics.
pub const SEPARATOR_HEIGHT: f32 = 0.5;
pub const SEPARATOR_MARGIN_Y: f32 = 3.0;
pub const SEPARATOR_MARGIN_X: f32 = 8.0;
/// Radii resolved from `--dsw-radius-md` and `--dsw-radius-lg`.
pub const ROW_RADIUS: f32 = 12.0;
pub const SURFACE_RADIUS: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn point(x: f32, y: f32) -> Self {
        Self::new(x, y, x, y)
    }

    pub const fn width(self) -> f32 {
        self.right - self.left
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortalPlacement {
    BelowAnchor,
    WideBelow,
    AboveAnchor,
    WideAbove,
    Window,
    WideWindow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortalRect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub max_height: f32,
    pub placement: PortalPlacement,
}

fn fits_horizontally(left: f32, width: f32, viewport_width: f32) -> bool {
    left >= VIEWPORT_MARGIN && left + width <= viewport_width - VIEWPORT_MARGIN
}

/// Resolve the browser anchor-position fallback sequence for a contextual
/// bottom/start portal. The oracle's context anchor is a zero-size element at
/// the captured pointer; its initial candidate is four CSS pixels below that
/// point, followed by wide-below, anchor-above, wide-above, window, and
/// wide-window candidates. Wide candidates use the stylesheet's safe end
/// justification. The returned width/height are the measured popup's already
/// clamped dimensions.
pub fn place_contextual_portal(
    anchor: Rect,
    width: f32,
    height: f32,
    viewport: Viewport,
) -> PortalRect {
    let clamped_width = width.min(viewport.width - VIEWPORT_MARGIN * 2.0).max(0.0);
    let clamped_height = height.min(viewport.height - VIEWPORT_MARGIN * 2.0).max(0.0);
    let anchor_left = anchor.left.max(VIEWPORT_MARGIN);
    let wide_left = (viewport.width - clamped_width - VIEWPORT_MARGIN).max(VIEWPORT_MARGIN);
    let below_top = VIEWPORT_MARGIN.max(anchor.bottom + ANCHOR_GAP);
    let above_top = anchor.top - ANCHOR_GAP - clamped_height;
    let candidates = [
        (PortalPlacement::BelowAnchor, anchor_left, below_top),
        (PortalPlacement::WideBelow, wide_left, below_top),
        (PortalPlacement::AboveAnchor, anchor_left, above_top),
        (PortalPlacement::WideAbove, wide_left, above_top),
        (PortalPlacement::Window, anchor_left, VIEWPORT_MARGIN),
        (PortalPlacement::WideWindow, wide_left, VIEWPORT_MARGIN),
    ];
    for (placement, left, top) in candidates {
        let left = left.max(VIEWPORT_MARGIN);
        let vertical =
            top >= VIEWPORT_MARGIN && top + clamped_height <= viewport.height - VIEWPORT_MARGIN;
        if fits_horizontally(left, clamped_width, viewport.width)
            && (vertical
                || matches!(
                    placement,
                    PortalPlacement::Window | PortalPlacement::WideWindow
                ))
        {
            let top = top.max(VIEWPORT_MARGIN);
            return PortalRect {
                left,
                top,
                width: clamped_width,
                max_height: (viewport.height - top - VIEWPORT_MARGIN).max(0.0),
                placement,
            };
        }
    }
    PortalRect {
        left: VIEWPORT_MARGIN,
        top: VIEWPORT_MARGIN,
        width: clamped_width,
        max_height: (viewport.height - VIEWPORT_MARGIN * 2.0).max(0.0),
        placement: PortalPlacement::WideWindow,
    }
}

/// Width bounds after the stylesheet's `calc(100vw - 24px)` clamp.
pub fn width_bounds(viewport_width: f32) -> (f32, f32) {
    (
        MIN_WIDTH
            .min(viewport_width - VIEWPORT_MARGIN * 2.0)
            .max(0.0),
        MAX_WIDTH
            .min(viewport_width - VIEWPORT_MARGIN * 2.0)
            .max(0.0),
    )
}

/// Maximum height of a contextual scrolling card (`100dvh - 24px`).
pub fn context_max_height(viewport_height: f32) -> f32 {
    (viewport_height - VIEWPORT_MARGIN * 2.0).max(0.0)
}

/// Whether neither side of a parent card can hold a child submenu, exactly
/// `submenuNeedsPage` in `menu-submenu-position.ts`.
pub fn submenu_needs_page(parent: Rect, child_width: f32, viewport_width: f32) -> bool {
    let right = parent.right + ANCHOR_GAP + child_width <= viewport_width - VIEWPORT_MARGIN;
    let left = parent.left - ANCHOR_GAP - child_width >= VIEWPORT_MARGIN;
    !right && !left
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmenuLayout {
    SideRight,
    SideLeft,
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubmenuRect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub max_height: f32,
    pub layout: SubmenuLayout,
}

/// Resolve the oracle child-card placement. Side placement tops the child at
/// the parent row unless its measured height would cross the layout viewport;
/// the only horizontal fallback is the parent's left side. When neither side
/// fits, the child becomes the single-panel page at the parent card's origin
/// and inherits at least the parent width.
pub fn place_submenu(
    parent: Rect,
    row_offset: f32,
    width: f32,
    height: f32,
    viewport: Viewport,
) -> SubmenuRect {
    let width = width.min(viewport.width - VIEWPORT_MARGIN * 2.0).max(0.0);
    let height = height.min(viewport.height - VIEWPORT_MARGIN * 2.0).max(0.0);
    let right_fits = parent.right + ANCHOR_GAP + width <= viewport.width - VIEWPORT_MARGIN;
    let left_fits = parent.left - ANCHOR_GAP - width >= VIEWPORT_MARGIN;
    if right_fits || left_fits {
        let row_top = parent.top + row_offset;
        let below_limit = viewport.height - VIEWPORT_MARGIN - height;
        let top = row_top.min(below_limit).max(VIEWPORT_MARGIN);
        return SubmenuRect {
            left: if right_fits {
                parent.right + ANCHOR_GAP
            } else {
                parent.left - ANCHOR_GAP - width
            },
            top,
            width,
            max_height: (viewport.height - top - VIEWPORT_MARGIN).max(0.0),
            layout: if right_fits {
                SubmenuLayout::SideRight
            } else {
                SubmenuLayout::SideLeft
            },
        };
    }
    let left = parent.left.max(VIEWPORT_MARGIN);
    let top = parent.top.max(VIEWPORT_MARGIN);
    SubmenuRect {
        left,
        top,
        width: width
            .max(parent.width())
            .min(viewport.width - VIEWPORT_MARGIN * 2.0)
            .max(0.0),
        max_height: (viewport.height - top - VIEWPORT_MARGIN).max(0.0),
        layout: SubmenuLayout::Page,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_match_menu_stylesheet() {
        assert_eq!(CARD_PADDING, 4.0);
        assert_eq!(VIEWPORT_MARGIN, 12.0);
        assert_eq!(ANCHOR_GAP, 4.0);
        assert_eq!((MIN_WIDTH, MAX_WIDTH), (144.0, 360.0));
        assert_eq!(ROW_HEIGHT, 34.0);
        assert_eq!(ITEM_PADDING_X, 8.0);
        assert_eq!(ITEM_GAP, 6.0);
        assert_eq!(ICON_SIZE, 14.0);
        assert_eq!((FONT_SIZE, LINE_HEIGHT), (13.0, 20.0));
        assert_eq!(
            (SHORTCUT_GAP, SHORTCUT_FONT_SIZE, SHORTCUT_LINE_HEIGHT),
            (3.0, 11.0, 16.0)
        );
        assert_eq!(
            (SEPARATOR_HEIGHT, SEPARATOR_MARGIN_Y, SEPARATOR_MARGIN_X),
            (0.5, 3.0, 8.0)
        );
        assert_eq!((ROW_RADIUS, SURFACE_RADIUS), (12.0, 16.0));
        assert_eq!(width_bounds(390.0), (144.0, 360.0));
        assert_eq!(context_max_height(800.0), 776.0);
    }

    #[test]
    fn contextual_portal_starts_four_pixels_below_the_pointer() {
        let placed = place_contextual_portal(
            Rect::point(200.0, 20.0),
            144.0,
            42.0,
            Viewport {
                width: 500.0,
                height: 400.0,
            },
        );
        assert_eq!(placed.placement, PortalPlacement::BelowAnchor);
        assert_eq!((placed.left, placed.top), (200.0, 24.0));
    }

    #[test]
    fn contextual_portal_flips_above_before_clamping_to_the_window() {
        let placed = place_contextual_portal(
            Rect::point(200.0, 370.0),
            144.0,
            100.0,
            Viewport {
                width: 500.0,
                height: 400.0,
            },
        );
        assert_eq!(placed.placement, PortalPlacement::AboveAnchor);
        assert_eq!((placed.left, placed.top), (200.0, 266.0));
    }

    #[test]
    fn contextual_portal_uses_wide_end_alignment_after_anchor_overflow() {
        let placed = place_contextual_portal(
            Rect::point(490.0, 20.0),
            144.0,
            42.0,
            Viewport {
                width: 500.0,
                height: 400.0,
            },
        );
        assert_eq!(placed.placement, PortalPlacement::WideBelow);
        assert_eq!((placed.left, placed.top), (344.0, 24.0));
    }

    #[test]
    fn submenu_page_is_needed_only_when_neither_side_fits() {
        let parent = Rect::new(100.0, 20.0, 260.0, 180.0);
        assert!(!submenu_needs_page(parent, 163.0, 500.0));
        assert!(submenu_needs_page(
            Rect::new(150.0, 20.0, 350.0, 180.0),
            163.0,
            500.0
        ));
    }

    #[test]
    fn submenu_side_matches_the_oracle_open_in_geometry() {
        let parent = Rect::new(100.0, 324.0, 279.0625, 583.0);
        let placed = place_submenu(
            parent,
            180.5,
            163.0,
            110.0,
            Viewport {
                width: 1440.0,
                height: 900.0,
            },
        );
        assert_eq!(placed.layout, SubmenuLayout::SideRight);
        assert_eq!((placed.left, placed.top), (283.0625, 504.5));
    }

    #[test]
    fn submenu_uses_the_left_fallback_then_the_parent_page() {
        let viewport = Viewport {
            width: 500.0,
            height: 400.0,
        };
        let parent = Rect::new(320.0, 20.0, 470.0, 180.0);
        let placed = place_submenu(parent, 34.0, 163.0, 110.0, viewport);
        assert_eq!(placed.layout, SubmenuLayout::SideLeft);
        assert_eq!(placed.left, 153.0);
        let narrow = Rect::new(170.0, 20.0, 330.0, 180.0);
        let placed = place_submenu(narrow, 34.0, 163.0, 110.0, viewport);
        assert_eq!(placed.layout, SubmenuLayout::Page);
        assert_eq!(
            (placed.left, placed.top, placed.width),
            (170.0, 20.0, 163.0)
        );
    }
}
