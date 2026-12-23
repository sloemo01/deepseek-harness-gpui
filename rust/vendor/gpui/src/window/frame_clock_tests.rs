use super::*;
use crate::{Styled, TestAppContext, div, live};

struct Root(Option<Duration>);

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        match self.0 {
            Some(every) => live("spinner", every, |_| div().size(px(10.)))
                .changing_at(|_| 1.)
                .into_any_element(),
            None => div().into_any_element(),
        }
    }
}

/// A drawn window that has had no use for a frame for a while.
fn rest(w: &mut Window, cx: &mut App) {
    w.draw(cx).clear();
    w.needs_present.set(false);
    w.next_frame_callbacks.borrow_mut().clear();
    let past = Instant::now() - Duration::from_secs(2);
    w.full_rate_until.set(past);
    w.rest_frames_if_quiet(cx);
    assert!(!w.frames.resting.get(), "one quiet frame is not enough");
    w.frames.quiet.set(Some(past));
    w.rest_frames_if_quiet(cx);
}

#[crate::test]
fn a_quiet_window_rests_until_something_needs_a_frame(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, _| Root(None));
    let resting = |w: &Window| w.frames.resting.get();

    cx.update(|w, cx| {
        rest(w, cx);
        assert!(resting(w));
    });
    view.update(cx, |_, cx| cx.notify());
    cx.update(|w, cx| {
        assert!(!resting(w), "a changed view");
        rest(w, cx);
        w.on_next_frame(|_, _| ());
        assert!(!resting(w), "a frame callback");
        rest(w, cx);
        w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent::default()), cx);
        assert!(!resting(w), "input");
        rest(w, cx);
        w.refresh();
        assert!(!resting(w), "a refresh");
    });
}

#[crate::test]
fn only_a_run_of_input_that_acts_keeps_the_full_rate(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Root(None));
    cx.update(|w, cx| {
        w.active.set(true);
        let mut follows = |w: &mut Window, input: PlatformInput, times: usize| {
            w.full_rate_until.set(Instant::now());
            w.recent_input.clear();
            for _ in 0..times {
                w.dispatch_event(input.clone(), cx);
            }
            w.follows_input()
        };
        let moved = MouseMoveEvent::default();
        let dragged = MouseMoveEvent { pressed_button: Some(MouseButton::Left), ..Default::default() };
        assert!(!follows(w, PlatformInput::MouseMove(moved), INPUT_RUN));
        assert!(follows(w, PlatformInput::MouseMove(dragged), INPUT_RUN));
        assert!(follows(w, PlatformInput::ScrollWheel(Default::default()), INPUT_RUN));
        assert!(!follows(w, PlatformInput::ScrollWheel(Default::default()), INPUT_RUN - 1));
        assert!(!follows(w, PlatformInput::MouseDown(Default::default()), 1));
    });
}

#[crate::test]
fn an_unhurried_window_lets_ticks_pass_unless_it_is_used(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Root(None));
    cx.update(|w, cx| {
        w.touched_at.set(Instant::now() - Duration::from_secs(2));
        w.drawn_at.set(Instant::now());
        assert!(!w.lets_tick_pass());
        w.unhurried();
        assert!(w.lets_tick_pass());
        w.drawn_at.set(Instant::now() - UNHURRIED_FRAME);
        assert!(!w.lets_tick_pass(), "the next frame is due");
        w.drawn_at.set(Instant::now());
        w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent::default()), cx);
        assert!(!w.lets_tick_pass(), "the window is in use");
    });
}

#[crate::test]
fn a_live_paint_wakes_a_resting_window_in_time(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Root(Some(Duration::from_secs(10))));
    cx.update(|w, cx| {
        rest(w, cx);
        assert!(w.frames.resting.get());
    });
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    cx.update(|w, _| assert!(w.frames.resting.get()));
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    cx.update(|w, _| assert!(!w.frames.resting.get()));
}

#[crate::test]
fn a_window_with_a_fast_live_paint_does_not_rest(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Root(Some(Duration::from_millis(50))));
    cx.update(|w, cx| {
        rest(w, cx);
        assert!(!w.frames.resting.get());
    });
}

#[test]
fn a_pointer_that_crosses_a_list_changes_its_cursor_only_now_and_then() {
    let start = Instant::now();
    let ms = Duration::from_millis;
    let mut set = SetCursor::default();
    assert_eq!(set.wait(CursorStyle::PointingHand, start), None, "the first shows at once");
    set.last = Some((CursorStyle::PointingHand, start));
    assert_eq!(set.wait(CursorStyle::PointingHand, start + ms(5)), None);
    assert_eq!(set.wait(CursorStyle::Arrow, start + ms(5)), Some(CURSOR_GAP - ms(5)));
    assert_eq!(set.wait(CursorStyle::Arrow, start + CURSOR_GAP), None);
}
