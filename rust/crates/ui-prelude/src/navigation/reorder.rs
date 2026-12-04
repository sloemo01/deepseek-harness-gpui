//! Reordering rows of a [`NavigationList`](super::NavigationList) by dragging.
//!
//! A session moves only within its own group, and a pinned one only among the
//! pinned rows. A workspace moves only among workspaces of the same parent. The
//! last marker shown is where the row lands, wherever the button is released.

use std::ops::Range;

use gpui::{
    App, Bounds, Context, DragMoveEvent, Entity, IntoElement, PathBuilder, Pixels, Render,
    ScrollHandle, SharedString, Window, canvas, div, point, prelude::*, px, size,
};

use super::{
    NavigationEvent, NavigationId, NavigationList, NavigationMode, NavigationRow, parent_index,
    row_element,
};
use crate::ActiveTheme;
use crate::metrics::{focus::RING_WIDTH, sidebar};

/// The dragged row, as GPUI's drag value.
pub struct DraggedRow(pub(super) NavigationId);

impl DraggedRow {
    /// The dragged session; `None` for a workspace.
    pub fn session(&self) -> Option<&SharedString> {
        match &self.0 {
            NavigationId::Session(id) => Some(id),
            NavigationId::Workspace(_) | NavigationId::Overflow(_) => None,
        }
    }
}

/// Where a dragged row would land.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) row: NavigationId,
    pub(super) after: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Reorder {
    source: NavigationId,
    over: Option<Target>,
    /// Another drop target is under the pointer.
    claimed: bool,
}

/// Whether a drag of `row` can start.
pub(super) fn movable(row: &NavigationRow) -> bool {
    match row {
        NavigationRow::Session { row, .. } => !row.blank && !row.archived && row.checked.is_none(),
        NavigationRow::WorkspaceGroup { id, .. } => !id.is_empty(),
        NavigationRow::WorkspaceChoice { .. } | NavigationRow::Overflow { .. } => false,
    }
}

/// The header of a workspace and everything listed below it.
fn section(rows: &[NavigationRow], index: usize) -> Range<usize> {
    let depth = rows[index].depth();
    let end = rows[index + 1..]
        .iter()
        .position(|row| matches!(row, NavigationRow::WorkspaceGroup { .. }) && row.depth() <= depth)
        .map_or(rows.len(), |offset| index + 1 + offset);
    index..end
}

/// Whether the session at `target` can take the place of the one at `source`.
fn session_accepts(rows: &[NavigationRow], source: usize, target: usize) -> bool {
    let (
        NavigationRow::Session {
            row: from, depth, ..
        },
        NavigationRow::Session {
            row: to,
            depth: target_depth,
            ..
        },
    ) = (&rows[source], &rows[target])
    else {
        return false;
    };
    depth == target_depth
        && parent_index(rows, source) == parent_index(rows, target)
        && from.pinned == (to.pinned && !to.archived)
}

/// Whether a drop on `target` would change the visible order.
fn moves(order: &[NavigationId], source: &NavigationId, target: &Target) -> bool {
    let position = |id| order.iter().position(|row| row == id);
    let (Some(from), Some(to)) = (position(source), position(&target.row)) else {
        return false;
    };
    let slot = to + usize::from(target.after);
    from != to && slot != from && slot != from + 1
}

impl Reorder {
    pub(super) fn source(&self) -> &NavigationId {
        &self.source
    }

    /// The event that moves the row, or `None` when it stays where it is.
    fn event(self, rows: &[NavigationRow]) -> Option<NavigationEvent> {
        let over = self.over?;
        let source = rows.iter().position(|row| row.id() == self.source)?;
        let parent = parent_index(rows, source);
        let order: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(index, row)| match row {
                NavigationRow::Session { .. } => session_accepts(rows, source, *index),
                NavigationRow::WorkspaceGroup { .. } => {
                    matches!(self.source, NavigationId::Workspace(_))
                        && parent_index(rows, *index) == parent
                }
                _ => false,
            })
            .map(|(_, row)| row.id())
            .collect();
        if !moves(&order, &self.source, &over) {
            return None;
        }
        match (self.source, over.row) {
            (NavigationId::Session(session), NavigationId::Session(target)) => {
                Some(NavigationEvent::MoveSession {
                    workspace: parent.map(|index| match rows[index].id() {
                        NavigationId::Workspace(id)
                        | NavigationId::Session(id)
                        | NavigationId::Overflow(id) => id,
                    }),
                    session,
                    target,
                    after: over.after,
                })
            }
            (NavigationId::Workspace(workspace), NavigationId::Workspace(target)) => {
                Some(NavigationEvent::MoveWorkspace {
                    workspace,
                    target,
                    after: over.after,
                })
            }
            _ => None,
        }
    }
}

/// Window bounds of the rows in `range`, with the scroll offset applied.
fn span(scroll: &ScrollHandle, range: Range<usize>) -> Option<Bounds<Pixels>> {
    let first = scroll.bounds_for_item(range.start)?;
    let last = scroll.bounds_for_item(range.end.checked_sub(1)?)?;
    let offset = point(px(0.0), scroll.offset().y);
    Some(Bounds::from_corners(
        first.origin + offset,
        last.bottom_right() + offset,
    ))
}

/// A copy of the dragged row that follows the pointer.
pub(super) struct RowPreview {
    row: NavigationRow,
    width: Pixels,
}

impl RowPreview {
    pub(super) fn new(row: NavigationRow, width: Pixels, cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self { row, width })
    }
}

impl Render for RowPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div().w(self.width).bg(p.specific_sidebar_fill).child(
            row_element(&self.row, NavigationMode::Tree, None, None, None, true, cx)
                .border(px(RING_WIDTH))
                .border_color(gpui::transparent_black())
                .bg(p.alias_interactive_bg_hover),
        )
    }
}

impl NavigationList {
    /// The session being dragged.
    pub fn dragged_session(&self) -> Option<SharedString> {
        match &self.reorder.as_ref()?.source {
            NavigationId::Session(id) => Some(id.clone()),
            NavigationId::Workspace(_) | NavigationId::Overflow(_) => None,
        }
    }

    /// Say whether a drop target outside the list is under the pointer. A drop
    /// there leaves the list as it is.
    pub fn claim_drop(&mut self, claimed: bool) {
        if let Some(drag) = &mut self.reorder {
            drag.claimed = claimed;
        }
    }

    pub(super) fn drag_row(&mut self, event: &DragMoveEvent<DraggedRow>, cx: &mut Context<Self>) {
        let id = event.drag(cx).0.clone();
        if self.reorder.as_ref().is_none_or(|drag| drag.source != id) {
            self.reorder = Some(Reorder {
                source: id.clone(),
                over: None,
                claimed: false,
            });
            self.card_shown = None;
            self.card_timer = None;
        }
        let Some(source) = self.index_of(&id) else {
            return;
        };
        let position = event.event.position;
        if !self.scroll.bounds().contains(&position) {
            return;
        }
        let over = match &id {
            NavigationId::Session(_) => {
                let hit = (0..self.rows.len()).find(|index| {
                    session_accepts(&self.rows, source, *index)
                        && span(&self.scroll, *index..*index + 1)
                            .is_some_and(|bounds| bounds.contains(&position))
                });
                let Some(index) = hit else {
                    return;
                };
                let Some(bounds) = span(&self.scroll, index..index + 1) else {
                    return;
                };
                let blank =
                    matches!(&self.rows[index], NavigationRow::Session { row, .. } if row.blank);
                Some(Target {
                    row: self.rows[index].id(),
                    after: blank || position.y >= bounds.center().y,
                })
            }
            NavigationId::Workspace(_) => {
                let parent = parent_index(&self.rows, source);
                let mut inside = false;
                let mut target = None;
                for (index, row) in self.rows.iter().enumerate() {
                    if !matches!(row, NavigationRow::WorkspaceGroup { .. }) {
                        continue;
                    }
                    let Some(bounds) = span(&self.scroll, section(&self.rows, index))
                        .filter(|bounds| bounds.contains(&position))
                    else {
                        continue;
                    };
                    inside = true;
                    if movable(row) && parent_index(&self.rows, index) == parent {
                        target = Some(Target {
                            row: row.id(),
                            after: position.y >= bounds.center().y,
                        });
                        break;
                    }
                }
                if !inside {
                    return;
                }
                target
            }
            NavigationId::Overflow(_) => return,
        };
        if let Some(drag) = &mut self.reorder
            && drag.over != over
        {
            drag.over = over;
            cx.notify();
        }
    }

    pub(super) fn drop_row(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.reorder.take() else {
            return;
        };
        if !drag.claimed
            && let Some(event) = drag.event(&self.rows)
        {
            // The caller republishes a session's place at once, where it was
            // dropped; a workspace waits for the Host.
            self.settle = matches!(event, NavigationEvent::MoveSession { .. });
            cx.emit(event);
        }
        cx.notify();
    }

    /// The line and chevron where the dragged row would land.
    pub(super) fn drop_marker(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let over = self.reorder.as_ref()?.over.as_ref()?;
        let index = self.index_of(&over.row)?;
        let workspace = matches!(over.row, NavigationId::Workspace(_));
        let rows = if workspace {
            section(&self.rows, index)
        } else {
            index..index + 1
        };
        let top = workspace && index == 0 && !over.after;
        let after = over.after;
        let scroll = self.scroll.clone();
        let color = cx.theme().palette.alias_state_business_primary;
        Some(
            canvas(
                |_, _, _| (),
                move |list, (), window, _| {
                    let Some(bounds) = span(&scroll, rows) else {
                        return;
                    };
                    let edge = if workspace { 3.0 } else { 2.0 };
                    let line = if after {
                        bounds.bottom() + px(edge - 2.0)
                    } else {
                        bounds.top() - px(edge)
                    };
                    let left = bounds.left() - px(sidebar::PAINT_INSET);
                    let right = bounds.right() + px(sidebar::PAINT_INSET)
                        - px(if workspace { 0.0 } else { 4.0 });
                    let mut mask = list;
                    if top {
                        mask.origin.y -= px(8.0);
                        mask.size.height += px(8.0);
                    }
                    window.with_content_mask(Some(gpui::ContentMask { bounds: mask }), |window| {
                        let band = point(left, line - px(5.0));
                        window.paint_quad(gpui::fill(
                            Bounds::new(
                                point(left + px(4.0), line),
                                size(right - left - px(4.0), px(2.0)),
                            ),
                            color,
                        ));
                        let mut chevron = PathBuilder::stroke(px(2.0));
                        chevron.move_to(band + point(px(0.05), px(0.0)));
                        chevron.line_to(band + point(px(4.5), px(6.0)));
                        chevron.line_to(band + point(px(0.05), px(12.0)));
                        if let Ok(path) = chevron.build() {
                            window.paint_path(path, color);
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::SessionRow;
    use super::*;

    fn group(id: &'static str, depth: usize) -> NavigationRow {
        NavigationRow::WorkspaceGroup {
            id: id.into(),
            title: id.into(),
            depth,
            expanded: true,
            contains_current: false,
            card: None,
        }
    }

    fn session(id: &'static str, depth: usize, pinned: bool) -> NavigationRow {
        NavigationRow::Session {
            id: id.into(),
            title: id.into(),
            depth,
            row: SessionRow {
                pinned,
                ..SessionRow::default()
            },
        }
    }

    fn rows() -> Vec<NavigationRow> {
        vec![
            group("w1", 0),
            group("nested", 1),
            session("n1", 2, false),
            session("p1", 1, true),
            session("p2", 1, true),
            session("a", 1, false),
            session("b", 1, false),
            group("w2", 0),
            session("c", 1, false),
        ]
    }

    fn drop(source: NavigationId, row: NavigationId, after: bool) -> Option<NavigationEvent> {
        Reorder {
            source,
            over: Some(Target { row, after }),
            claimed: false,
        }
        .event(&rows())
    }

    fn s(id: &'static str) -> NavigationId {
        NavigationId::Session(id.into())
    }

    fn w(id: &'static str) -> NavigationId {
        NavigationId::Workspace(id.into())
    }

    #[test]
    fn sessions_move_within_their_group_and_pin_section() {
        assert_eq!(
            drop(s("b"), s("a"), false),
            Some(NavigationEvent::MoveSession {
                workspace: Some("w1".into()),
                session: "b".into(),
                target: "a".into(),
                after: false,
            })
        );
        assert_eq!(drop(s("a"), s("p1"), false), None);
        assert_eq!(drop(s("a"), s("c"), false), None);
        assert_eq!(drop(s("a"), s("n1"), false), None);
    }

    #[test]
    fn a_drop_that_keeps_the_order_moves_nothing() {
        assert_eq!(drop(s("a"), s("b"), false), None);
        assert_eq!(drop(s("a"), s("a"), true), None);
        assert_eq!(drop(w("w1"), w("w2"), false), None);
    }

    #[test]
    fn workspaces_move_among_siblings() {
        assert_eq!(
            drop(w("w1"), w("w2"), true),
            Some(NavigationEvent::MoveWorkspace {
                workspace: "w1".into(),
                target: "w2".into(),
                after: true,
            })
        );
        assert_eq!(drop(w("nested"), w("w2"), true), None);
    }

    #[test]
    fn a_section_holds_nested_workspaces_and_sessions() {
        let rows = rows();
        assert_eq!(section(&rows, 0), 0..7);
        assert_eq!(section(&rows, 7), 7..9);
    }
}
