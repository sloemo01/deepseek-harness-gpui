//! Magnifying the picture of a Live View with two fingers.
use gpui::{Bounds, Pixels, Point, point, px, size};

const MOST: f32 = 6.;

/// How much larger than fitted the picture is, and how far its middle is moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Zoom {
    factor: f32,
    pan: Point<Pixels>,
}

impl Default for Zoom {
    fn default() -> Self {
        Self { factor: 1., pan: Point::default() }
    }
}

impl Zoom {
    pub(super) fn factor(&self) -> f32 {
        self.factor
    }

    pub(super) fn magnified(&self) -> bool {
        self.factor > 1.
    }

    /// The picture's place in `pane`, where it takes `fit` unmagnified. Its
    /// edges stay outside the pane, or it stays in the middle.
    pub(super) fn place(&self, fit: Bounds<Pixels>, pane: Bounds<Pixels>) -> Bounds<Pixels> {
        let side = size(fit.size.width * self.factor, fit.size.height * self.factor);
        let hold = |pan: Pixels, side: Pixels, room: Pixels| {
            let reach = ((side - room) / 2.).max(px(0.));
            pan.clamp(-reach, reach)
        };
        let middle = fit.center()
            + point(hold(self.pan.x, side.width, pane.size.width), hold(self.pan.y, side.height, pane.size.height));
        Bounds::new(point(middle.x - side.width / 2., middle.y - side.height / 2.), side)
    }

    /// Make the picture `by` times larger, with what was at `from` now at `to`.
    pub(super) fn pinch(
        &self,
        by: f32,
        from: Point<Pixels>,
        to: Point<Pixels>,
        fit: Bounds<Pixels>,
        pane: Bounds<Pixels>,
    ) -> Self {
        let factor = (self.factor * by).clamp(1., MOST);
        if factor <= 1.001 {
            return Self::default();
        }
        let before = self.place(fit, pane).center();
        let grown = factor / self.factor;
        let middle = point(to.x - (from.x - before.x) * grown, to.y - (from.y - before.y) * grown);
        Self { factor, pan: middle - fit.center() }.held(fit, pane)
    }

    pub(super) fn moved(&self, by: Point<Pixels>, fit: Bounds<Pixels>, pane: Bounds<Pixels>) -> Self {
        Self { factor: self.factor, pan: self.pan + by }.held(fit, pane)
    }

    /// Without travel past the ends, which a move back would have to undo.
    fn held(self, fit: Bounds<Pixels>, pane: Bounds<Pixels>) -> Self {
        Self { pan: self.place(fit, pane).center() - fit.center(), ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    /// A 400 by 200 picture in a 400 by 300 pane.
    fn boxes() -> (Bounds<Pixels>, Bounds<Pixels>) {
        (Bounds::new(at(0., 50.), size(px(400.), px(200.))), Bounds::new(at(0., 0.), size(px(400.), px(300.))))
    }

    fn share(rect: Bounds<Pixels>, finger: Point<Pixels>) -> (f32, f32) {
        ((finger.x - rect.origin.x) / rect.size.width, (finger.y - rect.origin.y) / rect.size.height)
    }

    #[test]
    fn what_is_between_the_fingers_stays_between_them() {
        let (fit, pane) = boxes();
        let start = Zoom::default();
        assert_eq!(start.place(fit, pane), fit);
        let once = start.pinch(3., at(100., 120.), at(100., 120.), fit, pane);
        let was = share(fit, at(100., 120.));
        let now = share(once.place(fit, pane), at(100., 120.));
        assert!((was.0 - now.0).abs() < 1e-3 && (was.1 - now.1).abs() < 1e-3, "{was:?} {now:?}");
        // Two fingers that move together take the picture along.
        let moved = once.pinch(1., at(100., 120.), at(140., 130.), fit, pane);
        let now = share(moved.place(fit, pane), at(140., 130.));
        assert!((was.0 - now.0).abs() < 1e-3 && (was.1 - now.1).abs() < 1e-3, "{was:?} {now:?}");
    }

    #[test]
    fn the_picture_never_leaves_its_pane() {
        let (fit, pane) = boxes();
        let zoom = Zoom::default().pinch(2., at(200., 150.), at(200., 150.), fit, pane);
        let far = zoom.moved(at(900., -900.), fit, pane).place(fit, pane);
        assert_eq!((far.left(), far.bottom()), (pane.left(), pane.bottom()));
        // A way back starts at once.
        let back = zoom.moved(at(900., 0.), fit, pane).moved(at(-10., 0.), fit, pane).place(fit, pane);
        assert_eq!(back.left(), px(-10.));
        // Not higher than the pane yet: it stays in the middle.
        let flat = Zoom::default().pinch(1.2, at(0., 60.), at(0., 90.), fit, pane).place(fit, pane);
        assert_eq!(flat.center().y, pane.center().y);
    }

    #[test]
    fn it_ends_at_the_fitted_size_and_at_the_largest() {
        let (fit, pane) = boxes();
        let zoom = Zoom::default().pinch(100., at(10., 60.), at(10., 60.), fit, pane);
        assert_eq!(zoom.factor(), MOST);
        assert_eq!(zoom.pinch(0.01, at(10., 60.), at(10., 60.), fit, pane), Zoom::default());
    }
}
