//! Docked-surface gesture state machines, ported from `components/DockSurface.tsx`.
//!
//! Rendering layers own pointer capture and pixels; this module owns the exact
//! hit-testing, drag threshold, preview, clamping, and one-intent settlement
//! rules. Nothing here mutates the layout: a release returns the intent the
//! embedder records, so the operation sequence remains the source of truth.

use indexmap::IndexMap;

use super::measure::{MeasureNode, fit_of, pane_elements};
use crate::units::u128b::types::{PaneId, SplitId, TabId};
use crate::units::u128c::constraints::{FLOAT_DEFAULT_SIZE, MIN_PANE_FRACTION, clamp_sizes};
use crate::units::u128c::geometry::{
    DropTarget, HalvesFit, Rect, Size, contains_point, divider_sizes, float_rect_at,
    insertion_index, passed_threshold, zone_in_rect,
};

/// Body drop geometry offered by the surface.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DropZones {
    /// All four edge bands plus the centre.
    Edges,
    /// Left/right halves while a row split is available; otherwise the centre.
    Horizontal,
}

impl Default for DropZones {
    fn default() -> Self {
        Self::Edges
    }
}

/// Resolve where a pointer sits inside the docked surface.
///
/// This is the TypeScript `hitTest` rule over the native measured-node model:
/// strip slots that preserve the dragged tab's position produce no target;
/// edge zones are offered only while the split is within budget and both halves
/// have room. `None` inside the surface leaves the layout unchanged on release.
pub fn hit_test(
    root: &MeasureNode,
    x: f64,
    y: f64,
    tab_id: &TabId,
    can_split: bool,
    fits: &IndexMap<PaneId, HalvesFit>,
    drop_zones: DropZones,
) -> Option<DropTarget> {
    for (pane_id, pane) in pane_elements(root) {
        let rect = pane.rect;
        if !contains_point(&rect, x, y) {
            continue;
        }
        if let Some(strip) = pane.first_descendant_with_attr("dockkit-strip") {
            if contains_point(&strip.rect, x, y) {
                let mut tabs = Vec::new();
                strip.descendants_with_attr("dockkit-tab", &mut tabs);
                let index =
                    insertion_index(&tabs.iter().map(|tab| tab.rect).collect::<Vec<_>>(), x);
                let source_index = tabs.iter().position(|tab| {
                    tab.attributes
                        .get("dockkit-tab")
                        .is_some_and(|id| id == &tab_id.to_string())
                });
                if source_index.is_some_and(|source| index == source || index == source + 1) {
                    return None;
                }
                return Some(DropTarget::Strip { pane_id, index });
            }
        }
        let zone = match drop_zones {
            DropZones::Horizontal => {
                if can_split && fit_of(fits, &pane_id).row {
                    if x < rect.x + rect.width / 2.0 {
                        crate::units::u128b::types::DockZone::Left
                    } else {
                        crate::units::u128b::types::DockZone::Right
                    }
                } else {
                    crate::units::u128b::types::DockZone::Center
                }
            }
            DropZones::Edges => zone_in_rect(&rect, x, y, None),
        };
        if zone != crate::units::u128b::types::DockZone::Center {
            let fit = fit_of(fits, &pane_id);
            let room = match zone {
                crate::units::u128b::types::DockZone::Left
                | crate::units::u128b::types::DockZone::Right => fit.row,
                crate::units::u128b::types::DockZone::Top
                | crate::units::u128b::types::DockZone::Bottom => fit.column,
                crate::units::u128b::types::DockZone::Center => unreachable!(),
            };
            if !can_split || !room {
                return None;
            }
        }
        return Some(DropTarget::Zone { pane_id, zone });
    }
    None
}

/// Fractions closer than this are the same split: renormalizing recorded sizes
/// moves them by no more.
pub const SIZE_TOLERANCE: f64 = 1e-9;

/// Whether two fraction lists describe the same split.
pub fn same_sizes(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(size, other)| (size - other).abs() < SIZE_TOLERANCE)
}

/// A divider drag: the split it moves, the boundary, and the fractions it
/// started from.
#[derive(Clone, PartialEq, Debug)]
pub struct DividerDrag {
    /// The split being resized.
    pub split_id: SplitId,
    /// Boundary between child `index` and `index + 1`.
    pub index: usize,
    /// The split's axis.
    pub axis: crate::units::u128b::types::SplitAxis,
    /// Pointer coordinate along the axis at the press.
    pub origin: f64,
    /// The split's pixel extent along the axis.
    pub extent: f64,
    /// Fractions at the press.
    pub sizes: Vec<f64>,
}

impl DividerDrag {
    /// Begin from the measured split container, exactly as a divider press does.
    pub fn press(
        split: &crate::units::u128b::types::SplitNode,
        index: usize,
        x: f64,
        y: f64,
        container: Rect,
    ) -> Self {
        Self {
            split_id: split.id.clone(),
            index,
            axis: split.axis,
            origin: match split.axis {
                crate::units::u128b::types::SplitAxis::Row => x,
                crate::units::u128b::types::SplitAxis::Column => y,
            },
            extent: match split.axis {
                crate::units::u128b::types::SplitAxis::Row => container.width,
                crate::units::u128b::types::SplitAxis::Column => container.height,
            },
            sizes: split.sizes.clone(),
        }
    }

    /// Fractions the drag has reached, clamped to the pane minimum.
    pub fn sizes_at(&self, x: f64, y: f64, minimum: Option<f64>) -> Vec<f64> {
        let moved = match self.axis {
            crate::units::u128b::types::SplitAxis::Row => x,
            crate::units::u128b::types::SplitAxis::Column => y,
        } - self.origin;
        let delta = if self.extent > 0.0 {
            moved / self.extent
        } else {
            0.0
        };
        clamp_sizes(
            &divider_sizes(&self.sizes, self.index, delta),
            minimum.or(Some(MIN_PANE_FRACTION)),
        )
    }

    /// Net release fractions, or `None` when the gesture returned to the same
    /// split (including being pushed further into the clamp).
    pub fn release(&self, x: f64, y: f64, minimum: Option<f64>) -> Option<Vec<f64>> {
        let sizes = self.sizes_at(x, y, minimum);
        if same_sizes(&sizes, &self.sizes) {
            None
        } else {
            Some(sizes)
        }
    }
}

/// Live tab-drag facts a renderer draws.
#[derive(Clone, PartialEq, Debug)]
pub struct TabDragFrame {
    /// The tab being dragged.
    pub tab_id: TabId,
    /// Where it would land if released now.
    pub drop_target: Option<DropTarget>,
}

/// The settled result of a tab drag.
#[derive(Clone, PartialEq, Debug)]
pub enum TabDragSettlement {
    /// No settled intent: a click, a release on a no-op target, or a release
    /// inside the surface clear of every effective target.
    None,
    /// Release outside the surface: float at the drop point.
    FloatTab {
        /// The dragged tab.
        tab_id: TabId,
        /// Rectangle whose header sits under the pointer.
        rect: crate::units::u128b::types::FloatRect,
    },
    /// Release over a strip caret slot.
    PlaceTab {
        /// The dragged tab.
        tab_id: TabId,
        /// Destination pane.
        pane_id: PaneId,
        /// Caret slot counted over the strip as drawn.
        index: usize,
    },
    /// Release over a pane body zone.
    DropTab {
        /// The dragged tab.
        tab_id: TabId,
        /// Destination pane.
        pane_id: PaneId,
        /// Body zone.
        zone: crate::units::u128b::types::DockZone,
    },
}

/// One chip press that may become a tab drag. A press is not a drag until
/// either axis travels the kit threshold; a release before that reports nothing.
pub struct TabDrag {
    tab_id: TabId,
    start_x: f64,
    start_y: f64,
    dragging: bool,
}

impl TabDrag {
    /// Begin at the press point.
    pub fn press(tab_id: TabId, x: f64, y: f64) -> Self {
        Self {
            tab_id,
            start_x: x,
            start_y: y,
            dragging: false,
        }
    }

    /// Whether the pointer has travelled far enough to lift the chip.
    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// Follow the pointer. Before the threshold this returns `None`; after it,
    /// the frame carries the lifted tab and the current effective drop target.
    #[expect(
        clippy::too_many_arguments,
        reason = "the hit-test inputs are the oracle contract"
    )]
    pub fn pointer_move(
        &mut self,
        root: &MeasureNode,
        x: f64,
        y: f64,
        can_split: bool,
        fits: &IndexMap<PaneId, HalvesFit>,
        drop_zones: DropZones,
    ) -> Option<TabDragFrame> {
        if !self.dragging {
            if !passed_threshold(self.start_x, self.start_y, x, y) {
                return None;
            }
            self.dragging = true;
        }
        Some(TabDragFrame {
            tab_id: self.tab_id.clone(),
            drop_target: hit_test(root, x, y, &self.tab_id, can_split, fits, drop_zones),
        })
    }

    /// Settle the gesture at its release point. The returned value is the one
    /// intent the gesture represents; drag frames never mutate the layout.
    #[expect(
        clippy::too_many_arguments,
        reason = "the hit-test inputs are the oracle contract"
    )]
    pub fn pointer_up(
        &mut self,
        root: &MeasureNode,
        x: f64,
        y: f64,
        can_split: bool,
        fits: &IndexMap<PaneId, HalvesFit>,
        drop_zones: DropZones,
    ) -> TabDragSettlement {
        if !self.dragging {
            return TabDragSettlement::None;
        }
        let target = hit_test(root, x, y, &self.tab_id, can_split, fits, drop_zones);
        let Some(target) = target else {
            if contains_point(&root.rect, x, y) {
                return TabDragSettlement::None;
            }
            return TabDragSettlement::FloatTab {
                tab_id: self.tab_id.clone(),
                rect: float_rect_at(
                    x,
                    y,
                    Size {
                        width: FLOAT_DEFAULT_SIZE.0,
                        height: FLOAT_DEFAULT_SIZE.1,
                    },
                ),
            };
        };
        match target {
            DropTarget::Strip { pane_id, index } => TabDragSettlement::PlaceTab {
                tab_id: self.tab_id.clone(),
                pane_id,
                index,
            },
            DropTarget::Zone { pane_id, zone } => TabDragSettlement::DropTab {
                tab_id: self.tab_id.clone(),
                pane_id,
                zone,
            },
        }
    }
}
