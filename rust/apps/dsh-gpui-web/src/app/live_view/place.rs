//! Where the small Live View of DSH in a browser stands inside the page.
use gpui::{Bounds, Pixels, Point, Size, point, px, size};

/// The panel's first and smallest size, and its first distance from the page's
/// right edge and top: below the chat's header, off the message box.
const FIRST: (f32, f32) = (720., 520.);
const LEAST: (f32, f32) = (360., 260.);
const INSET: f32 = 16.;
const TOP: f32 = 88.;

/// Where the panel is. Until the person moves it: at the top right.
#[derive(Default)]
pub(super) struct Place {
    pub(super) bounds: Option<Bounds<Pixels>>,
    pub(super) drag: Option<Drag>,
}

/// A move, or a resize of the sides named by `edges` (-1 left or top, 1 right
/// or bottom).
#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub(super) edges: Option<(i8, i8)>,
    pub(super) from: Point<Pixels>,
    pub(super) bounds: Bounds<Pixels>,
}

impl Drag {
    pub(super) fn to(&self, at: Point<Pixels>) -> Bounds<Pixels> {
        let (dx, dy) = (at.x - self.from.x, at.y - self.from.y);
        let Some((x, y)) = self.edges else {
            return Bounds::new(point(self.bounds.origin.x + dx, self.bounds.origin.y + dy), self.bounds.size);
        };
        let side = |edge: i8, origin: Pixels, length: Pixels, by: Pixels, least: f32| match edge {
            -1 => {
                let length_now = (length - by).max(px(least));
                (origin + length - length_now, length_now)
            }
            1 => (origin, (length + by).max(px(least))),
            _ => (origin, length),
        };
        let (left, width) = side(x, self.bounds.origin.x, self.bounds.size.width, dx, LEAST.0);
        let (top, height) = side(y, self.bounds.origin.y, self.bounds.size.height, dy, LEAST.1);
        Bounds::new(point(left, top), size(width, height))
    }
}

/// `bounds` kept inside a page of `page`, smaller when it does not fit.
pub(super) fn inside(bounds: Bounds<Pixels>, page: Size<Pixels>) -> Bounds<Pixels> {
    let width = bounds.size.width.min(page.width).max(px(1.));
    let height = bounds.size.height.min(page.height).max(px(1.));
    let left = bounds.origin.x.min(page.width - width).max(px(0.));
    let top = bounds.origin.y.min(page.height - height).max(px(0.));
    Bounds::new(point(left, top), size(width, height))
}

impl Place {
    /// The pointer moved to `at`, with the left button `held` or not. Whether
    /// the panel changed. A quick click ends before the next frame, so a drag
    /// also ends at the first move without the button.
    pub(super) fn moved(&mut self, at: Point<Pixels>, held: bool, page: Size<Pixels>) -> bool {
        let Some(drag) = self.drag else {
            return false;
        };
        if held {
            self.bounds = Some(inside(drag.to(at), page));
        } else {
            self.drag = None;
        }
        held
    }

    pub(super) fn on(&self, page: Size<Pixels>) -> Bounds<Pixels> {
        inside(
            self.bounds.unwrap_or_else(|| {
                let first = size(
                    px(FIRST.0).min(page.width - px(2. * INSET)),
                    px(FIRST.1).min(page.height - px(2. * INSET)),
                );
                Bounds::new(point(page.width - first.width - px(INSET), px(TOP)), first)
            }),
            page,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    #[test]
    fn opens_at_the_top_right_and_fits_a_small_page() {
        let place = Place::default();
        assert_eq!(place.on(size(px(1280.), px(860.))), at(544., 88., 720., 520.));
        assert_eq!(place.on(size(px(500.), px(400.))), at(16., 32., 468., 368.));
    }

    #[test]
    fn stays_inside_the_page_when_moved_or_when_the_page_shrinks() {
        let page = size(px(1000.), px(800.));
        let drag = Drag { edges: None, from: point(px(500.), px(500.)), bounds: at(200., 200., 400., 300.) };
        assert_eq!(inside(drag.to(point(px(550.), px(520.))), page), at(250., 220., 400., 300.));
        assert_eq!(inside(drag.to(point(px(2000.), px(-900.))), page), at(600., 0., 400., 300.));
        let place = Place { bounds: Some(at(600., 500., 400., 300.)), drag: None };
        assert_eq!(place.on(size(px(700.), px(600.))), at(300., 300., 400., 300.));
    }

    #[test]
    fn a_drag_ends_when_the_button_is_no_longer_held() {
        let page = size(px(1000.), px(800.));
        let bounds = at(200., 200., 400., 300.);
        let drag = Some(Drag { edges: None, from: point(px(500.), px(210.)), bounds });
        let mut place = Place { bounds: Some(bounds), drag };
        assert!(place.moved(point(px(510.), px(230.)), true, page));
        assert_eq!(place.on(page), at(210., 220., 400., 300.));
        assert!(!place.moved(point(px(300.), px(500.)), false, page));
        assert!(!place.moved(point(px(300.), px(500.)), true, page));
        assert_eq!(place.on(page), at(210., 220., 400., 300.));
    }

    #[test]
    fn an_edge_moves_alone_and_stops_at_the_least_size() {
        let bounds = at(200., 200., 600., 500.);
        let from = point(px(200.), px(200.));
        let drag = |edges| Drag { edges: Some(edges), from, bounds };
        assert_eq!(drag((-1, -1)).to(point(px(150.), px(180.))), at(150., 180., 650., 520.));
        assert_eq!(drag((-1, 0)).to(point(px(900.), px(900.))), at(440., 200., 360., 500.));
        assert_eq!(drag((1, 1)).to(point(px(-900.), px(-900.))), at(200., 200., 360., 260.));
    }
}
