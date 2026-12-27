//! The scrolling areas around a text field, to bring its caret into view when a
//! touch keyboard takes part of the window.

use std::{cell::RefCell, rc::Rc};

use crate::{Bounds, EntityId, Pixels, Point, Size, px};

/// How much of the window stays between a caret brought into view and the edge.
const ROOM: Pixels = px(16.);

/// An area that scrolls up and down, as last painted.
#[derive(Clone)]
pub(crate) struct Scroller {
    pub(crate) offset: Rc<RefCell<Point<Pixels>>>,
    pub(crate) farthest: Size<Pixels>,
    pub(crate) bounds: Bounds<Pixels>,
    /// The view to draw again once the area has moved.
    pub(crate) view: EntityId,
}

/// Scrolls each of `around`, the innermost last, as far as `caret` is out of its
/// view. Returns the views that have to be drawn again.
pub(crate) fn bring_into_view(mut caret: Bounds<Pixels>, around: &[Scroller]) -> Vec<EntityId> {
    let mut moved = Vec::new();
    for scroller in around.iter().rev() {
        let view = scroller.bounds;
        let by = if caret.top() < view.top() {
            view.top() + ROOM - caret.top()
        } else if caret.bottom() > view.bottom() {
            (view.bottom() - ROOM - caret.bottom()).max(view.top() - caret.top())
        } else {
            continue;
        };
        let mut offset = scroller.offset.borrow_mut();
        let y = (offset.y + by).clamp(-scroller.farthest.height, px(0.));
        if y != offset.y {
            caret.origin.y += y - offset.y;
            offset.y = y;
            moved.push(scroller.view);
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{point, size};

    fn scroller(top: f32, height: f32, content: f32, offset: f32) -> Scroller {
        Scroller {
            offset: Rc::new(RefCell::new(point(px(0.), px(offset)))),
            farthest: size(px(0.), px(content - height)),
            bounds: Bounds::new(point(px(0.), px(top)), size(px(300.), px(height))),
            view: EntityId::from(1),
        }
    }

    fn caret(top: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(20.), px(top)), size(px(1.), px(20.)))
    }

    #[test]
    fn a_caret_in_view_moves_nothing() {
        let around = [scroller(100., 300., 900., -50.)];
        assert!(bring_into_view(caret(380.), &around).is_empty());
        assert_eq!(around[0].offset.borrow().y, px(-50.));
    }

    #[test]
    fn a_caret_below_or_above_comes_into_view_with_room() {
        let around = [scroller(100., 300., 900., -50.)];
        assert_eq!(bring_into_view(caret(500.), &around).len(), 1);
        // From 520 at its foot to 384, 16 above the area's edge.
        assert_eq!(around[0].offset.borrow().y, px(-186.));
        bring_into_view(caret(60.), &around);
        assert_eq!(around[0].offset.borrow().y, px(-130.));
    }

    #[test]
    fn an_area_goes_no_farther_than_its_content() {
        let around = [scroller(100., 300., 420., -50.)];
        bring_into_view(caret(900.), &around);
        assert_eq!(around[0].offset.borrow().y, px(-120.));
        assert!(bring_into_view(caret(900.), &around).is_empty());
    }

    #[test]
    fn the_outer_area_moves_only_by_what_the_inner_one_leaves() {
        let (outer, inner) = (scroller(0., 200., 1000., 0.), scroller(150., 100., 400., 0.));
        let around = [outer, inner];
        assert_eq!(bring_into_view(caret(260.), &around).len(), 2);
        assert_eq!(around[1].offset.borrow().y, px(-46.));
        // The caret's foot is now at 234, and the outer area ends at 200.
        assert_eq!(around[0].offset.borrow().y, px(-50.));
    }
}
