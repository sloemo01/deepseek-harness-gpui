use std::{cell::Cell, rc::Rc, time::Duration};

use crate::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, Instant, IntoElement, LayoutId, Pixels, Window, px, size,
};

/// The shortest time between two repaints: every second frame of a display that
/// runs at 120 Hz.
const STEP: Duration = Duration::from_millis(12);

/// An element that repeats a change of its looks and never of its size, such
/// as a spinner.
///
/// Its frames repaint it alone: no view renders, and nothing else is laid out
/// or painted again. `build` gets how far the cycle is, from 0 to 1. What it
/// returns has no element with an id and sizes itself.
pub fn live<E: IntoElement>(
    id: impl Into<ElementId>,
    cycle: Duration,
    build: impl Fn(f32) -> E + 'static,
) -> Live {
    Live {
        id: id.into(),
        motion: Motion {
            cycle,
            delay: Duration::ZERO,
            next: Rc::new(|at| at),
            build: Rc::new(move |at| build(at).into_any_element()),
            fills: false,
        },
    }
}

/// See [`live`].
pub struct Live {
    id: ElementId,
    motion: Motion,
}

#[derive(Clone)]
struct Motion {
    cycle: Duration,
    delay: Duration,
    next: Rc<dyn Fn(f32) -> f32>,
    build: Rc<dyn Fn(f32) -> AnyElement>,
    fills: bool,
}

impl Live {
    /// Hold the start of the first cycle for `delay`.
    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.motion.delay = delay;
        self
    }

    /// What `build` returns takes the size of its place, such as `size_full`,
    /// and not one of its own.
    pub fn filling(mut self) -> Self {
        self.motion.fills = true;
        self
    }

    /// Repaint only when the looks change: `next` says at which point of the
    /// cycle that is for the point it gets. Without it they always change.
    pub fn changing_at(mut self, next: impl Fn(f32) -> f32 + 'static) -> Self {
        self.motion.next = Rc::new(next);
        self
    }
}

impl Motion {
    /// How far the cycle is at `now`, and when the looks change next.
    fn at(&self, start: Instant, now: Instant) -> (f32, Instant) {
        let shown = now.saturating_duration_since(start);
        let Some(elapsed) = shown.checked_sub(self.delay) else {
            return (0., start + self.delay);
        };
        let at = crate::frame_time::cycle_after(elapsed, self.cycle);
        let left = ((self.next)(at).min(1.) - at).max(0.);
        (at, now + self.cycle.mul_f32(left).max(STEP))
    }
}

impl IntoElement for Live {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Live {
    type RequestLayoutState = (AnyElement, Instant, Instant);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let now = crate::frame_now();
        let start = window.with_element_state(id.expect("the element has an id"), |start, _| {
            let start = start.unwrap_or(now);
            (start, start)
        });
        let (at, due) = self.motion.at(start, now);
        let mut element = (self.motion.build)(at);
        (element.request_layout(window, cx), (element, start, due))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (element, ..): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (element, start, due): &mut Self::RequestLayoutState,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let (motion, start) = (self.motion.clone(), *start);
        // Rounding must not break a text that just fits its line.
        let spare = if motion.fills { px(0.) } else { px(0.5) };
        let space =
            size(bounds.size.width + spare, bounds.size.height).map(AvailableSpace::Definite);
        let text_space = Rc::new(Cell::new(None));
        let painted = text_space.clone();
        window.paint_live(
            *due,
            |window| {
                let outer = window.text_space.take();
                element.paint(window, cx);
                painted.set(std::mem::replace(&mut window.text_space, outer));
            },
            Rc::new(move |now, window, cx| {
                let (at, due) = motion.at(start, now);
                let mut element = (motion.build)(at);
                // A label measures wider letter by letter than as a line, so
                // its own box can be too narrow for it.
                let space = size(text_space.get().unwrap_or(space.width), space.height);
                window.paint_alone(&mut element, bounds.origin, space, cx);
                Some(due)
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Context, InteractiveElement, ParentElement, Render, Styled, TestAppContext, div, hsla,
    };

    struct Spinner;

    impl Render for Spinner {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let dot = |hue: f32| div().size(px(10.)).bg(hsla(hue, 1., 0.5, 1.));
            let cycle = Duration::from_millis(400);
            div()
                .child(div().id("button").child(dot(0.1)))
                .child(div().opacity(0.5).child(live("spinner", cycle, move |at| dot(at / 2.))))
                .child(dot(0.9))
        }
    }

    #[crate::test]
    fn repaints_alone(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Spinner);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            let before = window.rendered_frame.scene.quads.clone();
            let hitboxes = window.rendered_frame.hitboxes.len();
            assert_eq!(before.len(), 3);
            for _ in 0..2 {
                std::thread::sleep(Duration::from_millis(30));
                assert!(window.live_paint_is_due());
                window.draw_live_paints(cx).clear();
                assert!(!window.live_paint_is_due());
            }
            let after = &window.rendered_frame.scene.quads;
            assert_eq!(after.len(), 3);
            for at in [0, 2] {
                assert_eq!(after[at].background, before[at].background);
            }
            assert_ne!(after[1].background, before[1].background);
            for (after, before) in after.iter().zip(&before) {
                assert_eq!(after.bounds, before.bounds);
                assert_eq!(after.order, before.order);
            }
            assert_eq!(after[1].background.solid.a, 0.5);
            assert_eq!(window.rendered_frame.hitboxes.len(), hitboxes);
        });
    }

    struct Filling;

    impl Render for Filling {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let cycle = Duration::from_millis(400);
            let light = live("light", cycle, |at| div().size_full().bg(hsla(at, 1., 0.5, 1.)));
            div().w(px(94.)).h(px(28.)).child(light.filling())
        }
    }

    #[crate::test]
    fn what_fills_its_place_keeps_its_size_when_repainted_alone(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Filling);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            let before = window.rendered_frame.scene.quads[0].clone();
            std::thread::sleep(Duration::from_millis(30));
            window.draw_live_paints(cx).clear();
            let after = &window.rendered_frame.scene.quads[0];
            assert_ne!(after.background, before.background);
            assert_eq!(after.bounds, before.bounds);
        });
    }

    struct Fading;

    impl Render for Fading {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let fade = |window: &mut Window, alpha: f32| {
                let bounds = Bounds::new(Default::default(), size(px(10.), px(10.)));
                window.paint_quad(crate::fill(bounds, hsla(0., 1., 0.5, alpha)));
            };
            let paint = move |_, (), window: &mut Window, _: &mut App| {
                let mask = crate::ContentMask { bounds: window.content_mask().bounds };
                let again = move |_, window: &mut Window, _: &mut App| {
                    window.with_content_mask(Some(mask.clone()), |window| fade(window, 0.5));
                    window.current_view();
                    None
                };
                let now = Instant::now();
                window.paint_live(now, |window| fade(window, 1.), Rc::new(again));
            };
            div().opacity(0.5).child(crate::canvas(|_, _, _| (), paint).size(px(10.)))
        }
    }

    #[crate::test]
    fn what_ends_has_the_window_drawn(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Fading);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            let alpha = |window: &Window| window.rendered_frame.scene.quads[0].background.solid.a;
            assert_eq!(alpha(window), 0.5);
            assert!(!window.refreshing);
            window.draw_live_paints(cx).clear();
            assert_eq!(alpha(window), 0.25);
            assert!(window.refreshing);
            window.draw(cx).clear();
            assert_eq!(alpha(window), 0.5);
        });
    }

    #[test]
    fn wakes_when_the_looks_change() {
        let start = Instant::now();
        let after = |ms: u64| start + Duration::from_millis(ms);
        let blink = live("blink", Duration::from_millis(1000), |_| crate::div())
            .with_delay(Duration::from_millis(300))
            .changing_at(|at| if at < 0.5 { 0.5 } else { 1. })
            .motion;
        assert_eq!(blink.at(start, after(100)), (0., after(300)));
        let (at, due) = blink.at(start, after(400));
        assert!((at - 0.1).abs() < 1e-3);
        let late = |due: Instant, ms: u64| due.saturating_duration_since(after(ms)).as_micros();
        assert!(late(due, 799) < 1100);
        let (at, due) = blink.at(start, after(1900));
        assert!((at - 0.6).abs() < 1e-3);
        assert!(late(due, 2299) < 1100);
    }
}
