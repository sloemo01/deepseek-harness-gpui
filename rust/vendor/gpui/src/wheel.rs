//! Which of the scrollers under the pointer a wheel event moves.
//!
//! As in a browser, the innermost one that can move takes the event, and keeps
//! those that follow without a pause. At its end nothing else starts to move
//! until the wheel or the fingers rested. A finger on the content itself keeps
//! its scroller until it lifts, however long it rests in between.

use crate::{Axis, Bounds, Instant, IsZero, Pixels, Point, ScrollWheelEvent, TouchPhase, Window};
use std::time::Duration;

/// A longer time without a wheel event ends a run of them.
const PAUSE: Duration = Duration::from_millis(200);

/// What a wheel event moved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Scrolled {
    /// No content, though a scroller at its end may have taken the event.
    #[default]
    Nothing,
    /// The content of the scroller at this place.
    Within(Bounds<Pixels>),
    /// Something without a scroller of GPUI's own, or possibly nothing.
    Unknown,
}

/// The wheel events that follow each other without a pause.
#[derive(Default)]
pub(crate) struct WheelRun {
    last: Option<Instant>,
    x: Taker,
    y: Taker,
    /// What the current event moved, once a scroller took it.
    scrolled: Option<Scrolled>,
}

#[derive(Clone, Copy, Default)]
struct Taker {
    /// The scroller that took the run's events along this axis.
    scroller: Option<usize>,
    /// Whether it took the current one.
    took: bool,
}

impl WheelRun {
    fn taker(&mut self, axis: Axis) -> &mut Taker {
        match axis {
            Axis::Horizontal => &mut self.x,
            Axis::Vertical => &mut self.y,
        }
    }

    fn start(&mut self, begins: bool, finger: bool, now: Instant) {
        let paused = !finger && self.last.is_none_or(|last| now.duration_since(last) > PAUSE);
        for taker in [&mut self.x, &mut self.y] {
            if begins || paused {
                taker.scroller = None;
            }
            taker.took = false;
        }
        self.scrolled = None;
        self.last = Some(now);
    }

    /// Let go of a scroller that `delta` did not reach: it is gone, or the
    /// pointer left it.
    fn end(&mut self, delta: Point<Pixels>) {
        for (taker, moved) in [(&mut self.x, delta.x), (&mut self.y, delta.y)] {
            if !taker.took && !moved.is_zero() {
                taker.scroller = None;
            }
        }
    }
}

impl Window {
    /// Whether `scroller`, any number that stays its own, is the one to move by
    /// the wheel event being dispatched. `moves` says whether it could, `place`
    /// where it is. Ask from a bubbling listener, so that the innermost scroller
    /// asks first.
    pub fn takes_wheel(&mut self, axis: Axis, scroller: usize, moves: bool, place: Bounds<Pixels>) -> bool {
        let taker = self.wheel_run.taker(axis);
        let takes = !taker.took && taker.scroller.map_or(moves, |taken| taken == scroller);
        if takes {
            *taker = Taker { scroller: Some(scroller), took: true };
            let scrolled = &mut self.wheel_run.scrolled;
            if moves {
                *scrolled = Some(Scrolled::Within(place));
            } else {
                scrolled.get_or_insert_default();
            }
        }
        takes
    }

    /// What the wheel event just dispatched moved. `noticed` says whether
    /// anything stopped the event or asked for a frame.
    pub(crate) fn scrolled(&self, noticed: bool) -> Scrolled {
        self.wheel_run.scrolled.unwrap_or(if noticed { Scrolled::Unknown } else { Scrolled::Nothing })
    }

    pub(crate) fn with_wheel_run(&mut self, event: &ScrollWheelEvent, dispatch: impl FnOnce(&mut Self)) {
        self.wheel_run.start(matches!(event.touch_phase, TouchPhase::Started), event.finger, Instant::now());
        dispatch(self);
        let delta = event.delta.pixel_delta(self.line_height());
        self.wheel_run.end(delta);
    }

    /// Have the next wheel event start a run of its own.
    #[cfg(any(test, feature = "test-support"))]
    pub fn rest_wheel(&mut self) {
        self.wheel_run = WheelRun::default();
    }
}

#[cfg(test)]
mod tests {
    use super::{PAUSE, Taker, WheelRun};
    use crate::Instant;
    use crate::{
        self as gpui, Bounds, Context, InteractiveElement, IntoElement, ListAlignment, ListState, ParentElement,
        Pixels, PlatformInput, Render, ScrollDelta, ScrollHandle, ScrollWheelEvent, Scrolled,
        StatefulInteractiveElement, Styled, TestAppContext, Window, div, list, point, px, size,
    };

    /// A page of 900px with a box of 300px for 400px of text at its top, and a
    /// list whose second row holds the same box.
    struct Page {
        page: ScrollHandle,
        text: ScrollHandle,
        rows: ListState,
        listed: bool,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let handle = self.text.clone();
            let text = move || {
                let text = div().id("text").w_full().h(px(300.)).overflow_y_scroll().track_scroll(&handle);
                text.child(div().w_full().h(px(400.)))
            };
            if self.listed {
                let rows = list(self.rows.clone(), move |ix, _, _| match ix {
                    0 => text().into_any_element(),
                    _ => div().w_full().h(px(100.)).into_any_element(),
                });
                return div().size(px(500.)).child(rows.size_full());
            }
            let page = div().id("page").size(px(500.)).overflow_y_scroll().track_scroll(&self.page);
            let rest = div().w_full().h(px(600.)).flex_none();
            div().size(px(500.)).child(page.flex().flex_col().child(text().flex_none()).child(rest))
        }
    }

    fn page(listed: bool, cx: &mut TestAppContext) -> (crate::Entity<Page>, &mut crate::VisualTestContext) {
        cx.add_window_view(|_, _| Page {
            page: ScrollHandle::new(),
            text: ScrollHandle::new(),
            rows: ListState::new(20, ListAlignment::Top, px(50.)),
            listed,
        })
    }

    fn wheel(y: f32, down: f32, window: &mut Window, cx: &mut crate::App) -> Scrolled {
        let delta = ScrollDelta::Pixels(point(px(0.), px(-down)));
        let event = ScrollWheelEvent { position: point(px(50.), px(y)), delta, ..Default::default() };
        let result = window.dispatch_event(PlatformInput::ScrollWheel(event), cx);
        window.draw(cx).clear();
        result.scrolled
    }

    fn places(view: &crate::Entity<Page>, cx: &crate::App) -> (Pixels, Pixels) {
        let view = view.read(cx);
        let outer = match view.listed {
            true => view.rows.logical_scroll_top().offset_in_item,
            false => -view.page.offset().y,
        };
        (-view.text.offset().y, outer)
    }

    #[crate::test]
    fn a_box_scrolls_without_the_page_around_it(cx: &mut TestAppContext) {
        for listed in [false, true] {
            let mut cx = cx.clone();
            let (view, cx) = page(listed, &mut cx);
            cx.update(|window, cx| {
                window.draw(cx).clear();
                wheel(50., 60., window, cx);
                assert_eq!(places(&view, cx), (px(60.), px(0.)));
                // Past its end, the page still rests.
                wheel(50., 60., window, cx);
                wheel(50., 60., window, cx);
                assert_eq!(places(&view, cx), (px(100.), px(0.)));
                // A new run at the end moves the page, and goes on doing so.
                window.rest_wheel();
                wheel(50., 30., window, cx);
                assert_eq!(places(&view, cx), (px(100.), px(30.)));
                wheel(50., -10., window, cx);
                assert_eq!(places(&view, cx), (px(100.), px(20.)));
                window.rest_wheel();
                wheel(50., -10., window, cx);
                assert_eq!(places(&view, cx), (px(90.), px(20.)));
            });
        }
    }

    #[crate::test]
    fn a_wheel_event_says_what_it_moved(cx: &mut TestAppContext) {
        let place = |height| Scrolled::Within(Bounds::new(point(px(0.), px(0.)), size(px(500.), px(height))));
        for listed in [false, true] {
            let mut cx = cx.clone();
            let (_, cx) = page(listed, &mut cx);
            cx.update(|window, cx| {
                window.draw(cx).clear();
                assert_eq!(wheel(50., -10., window, cx), Scrolled::Nothing);
                assert_eq!(wheel(50., 100., window, cx), place(300.));
                // At its end the box holds the event and stands still.
                assert_eq!(wheel(50., 10., window, cx), Scrolled::Nothing);
                window.rest_wheel();
                assert_eq!(wheel(400., 10., window, cx), place(500.));
            });
        }
    }

    #[test]
    fn a_finger_that_rests_keeps_its_scroller_and_a_wheel_does_not() {
        for finger in [true, false] {
            let (mut run, down) = (WheelRun::default(), Instant::now());
            run.start(true, finger, down);
            run.x = Taker { scroller: Some(7), took: true };
            run.start(false, finger, down + PAUSE / 2);
            assert_eq!(run.x.scroller, Some(7));
            run.start(false, finger, down + PAUSE * 5);
            assert_eq!(run.x.scroller, finger.then_some(7));
            // The next finger begins anew.
            run.start(true, finger, down + PAUSE * 5);
            assert_eq!(run.x.scroller, None);
        }
    }

    #[crate::test]
    fn a_pointer_that_leaves_a_box_scrolls_the_page(cx: &mut TestAppContext) {
        let (view, cx) = page(false, cx);
        cx.update(|window, cx| {
            window.draw(cx).clear();
            wheel(50., 60., window, cx);
            // The first event finds that the box is not there.
            wheel(400., 10., window, cx);
            wheel(400., 10., window, cx);
            assert_eq!(places(&view, cx), (px(60.), px(10.)));
        });
    }
}
