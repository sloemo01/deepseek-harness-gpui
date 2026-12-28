//! Soft fades over the ends of a strip that scrolls sideways, where a part of
//! its content is out of view.

use gpui::{
    AnyElement, Bounds, Div, Hsla, Pixels, ScrollHandle, Stateful, Window, canvas, fill,
    linear_color_stop, linear_gradient, prelude::*, px,
};

/// Width of a fade.
pub const WIDTH: f32 = 24.0;

/// Whether the strip hides content to the left and to the right.
fn hidden(handle: &ScrollHandle) -> [bool; 2] {
    let before = -handle.offset().x;
    [
        before > px(1.0),
        before < handle.max_offset().width - px(1.0),
    ]
}

/// Paint the fades of the strip at `bounds`. `ground` is the color behind it.
pub fn paint(bounds: Bounds<Pixels>, handle: &ScrollHandle, ground: Hsla, window: &mut Window) {
    let [left, right] = hidden(handle);
    #[cfg(test)]
    tests::PAINTED.set([left, right]);
    let mut band = bounds;
    band.size.width = px(WIDTH);
    let mut paint = |band, from: Hsla, to: Hsla| {
        window.paint_quad(fill(
            band,
            linear_gradient(
                90.0,
                linear_color_stop(from, 0.0),
                linear_color_stop(to, 1.0),
            ),
        ));
    };
    if left {
        paint(band, ground, ground.opacity(0.0));
    }
    if right {
        band.origin.x = bounds.right() - px(WIDTH);
        paint(band, ground.opacity(0.0), ground);
    }
}

/// `strip` as it is for a mouse. For a finger `handle` scrolls it, and the fades
/// over it let taps through; `seat` then takes the strip's place in its parent.
/// A page that scrolls down around it needs [`page`].
pub fn strip(
    seat: Div,
    mut strip: Stateful<Div>,
    handle: &ScrollHandle,
    ground: impl Into<Hsla>,
) -> AnyElement {
    if !crate::touch::is() {
        return strip.into_any_element();
    }
    let (handle, ground) = (handle.clone(), ground.into());
    strip.style().restrict_scroll_to_axis = Some(true);
    seat.relative()
        .child(strip.track_scroll(&handle))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| paint(bounds, &handle, ground, window),
            )
            .absolute()
            .inset_0(),
        )
        .into_any_element()
}

/// `page`, which scrolls down, for a finger without the sideways swipes that
/// are meant for a strip in it.
pub fn page(mut page: Stateful<Div>) -> Stateful<Div> {
    if crate::touch::is() {
        page.style().restrict_scroll_to_axis = Some(true);
    }
    page
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Render, ScrollDelta, ScrollWheelEvent, div, point};

    use super::*;

    thread_local! {
        pub(super) static PAINTED: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
    }

    /// Tabs of 100 points in a strip of 250.
    struct Tabs {
        handle: ScrollHandle,
        count: usize,
        tapped: Rc<Cell<Option<usize>>>,
    }

    impl Render for Tabs {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let tabs = div()
                .id("tabs")
                .flex()
                .w_full()
                .overflow_x_scroll()
                .children((0..self.count).map(|tab| {
                    let tapped = self.tapped.clone();
                    div()
                        .id(tab)
                        .flex_none()
                        .w(px(100.0))
                        .h(px(44.0))
                        .on_click(move |_, _, _| tapped.set(Some(tab)))
                }));
            div()
                .w(px(250.0))
                .child(strip(div().w_full(), tabs, &self.handle, gpui::white()))
        }
    }

    #[gpui::test]
    fn a_fade_shows_only_over_a_side_that_hides_tabs(cx: &mut gpui::TestAppContext) {
        crate::touch::set(true);
        let tapped = Rc::new(Cell::new(None));
        let (page, cx) = cx.add_window_view(|_, _| Tabs {
            handle: ScrollHandle::new(),
            count: 5,
            tapped: tapped.clone(),
        });
        cx.run_until_parked();
        assert_eq!(PAINTED.get(), [false, true], "at the start");
        let swipe = |cx: &mut gpui::VisualTestContext, by: f32| {
            cx.simulate_event(ScrollWheelEvent {
                position: point(px(100.0), px(20.0)),
                delta: ScrollDelta::Pixels(point(px(by), px(0.0))),
                touch_phase: gpui::TouchPhase::Moved,
                ..Default::default()
            });
            cx.run_until_parked();
            PAINTED.get()
        };
        assert_eq!(swipe(cx, -40.0), [true, true], "in the middle");
        cx.simulate_click(point(px(5.0), px(20.0)), gpui::Modifiers::default());
        assert_eq!(tapped.take(), Some(0), "a tap goes through the fade");
        assert_eq!(swipe(cx, -500.0), [true, false], "at the end");
        assert_eq!(swipe(cx, 500.0), [false, true], "back at the start");
        page.update(cx, |tabs, cx| {
            tabs.count = 2;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(PAINTED.get(), [false, false], "everything fits");
        crate::touch::set(false);
    }

    /// Tabs at the top of a page that scrolls down.
    struct Page {
        tabs: ScrollHandle,
        page: ScrollHandle,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let tabs = div()
                .id("tabs")
                .flex()
                .w_full()
                .overflow_x_scroll()
                .children((0..5).map(|_| div().flex_none().w(px(100.0)).h(px(44.0))));
            page(div().id("page"))
                .w(px(250.0))
                .h(px(200.0))
                .overflow_y_scroll()
                .track_scroll(&self.page)
                .child(strip(div().w_full(), tabs, &self.tabs, gpui::white()))
                .child(div().h(px(600.0)))
        }
    }

    #[gpui::test]
    fn a_swipe_moves_the_tabs_or_the_page_and_never_both(cx: &mut gpui::TestAppContext) {
        crate::touch::set(true);
        let (tabs, page) = (ScrollHandle::new(), ScrollHandle::new());
        let (_, cx) = cx.add_window_view({
            let (tabs, page) = (tabs.clone(), page.clone());
            |_, _| Page { tabs, page }
        });
        cx.run_until_parked();
        let mut swipe = |x: f32, y: f32| {
            let event = gpui::PlatformInput::ScrollWheel(ScrollWheelEvent {
                position: point(px(100.0), px(20.0)),
                delta: ScrollDelta::Pixels(point(px(x), px(y))),
                touch_phase: gpui::TouchPhase::Started,
                ..Default::default()
            });
            let scrolled = cx.update(|window, cx| window.dispatch_event(event, cx).scrolled);
            cx.run_until_parked();
            (
                f32::from(tabs.offset().x),
                f32::from(page.offset().y),
                scrolled != gpui::Scrolled::Nothing,
            )
        };
        assert_eq!(swipe(-40.0, 0.0), (-40.0, 0.0, true), "sideways");
        assert_eq!(swipe(-500.0, 0.0), (-250.0, 0.0, true), "to the end");
        // Momentum after this one would swallow the next tap.
        assert_eq!(swipe(-40.0, 0.0), (-250.0, 0.0, false), "past the end");
        assert_eq!(swipe(0.0, -20.0), (-250.0, -20.0, true), "down");
        crate::touch::set(false);
    }

    #[gpui::test]
    fn a_mouse_sees_no_fade(cx: &mut gpui::TestAppContext) {
        crate::touch::set(false);
        let handle = ScrollHandle::new();
        let (_, cx) = cx.add_window_view(|_, _| Tabs {
            handle,
            count: 5,
            tapped: Rc::default(),
        });
        cx.run_until_parked();
        assert_eq!(PAINTED.get(), [false, false]);
    }
}
