//! A finger that draws the sidebar in from the left, or the panel in from the
//! right, and pushes them back, in a page too narrow to dock them.

use super::Hero;
use gpui::{Axis, Bounds, Context, ScrollWheelEvent, TouchPhase, Window, point, px};

/// Any number that no scroller has, for [`Window::takes_wheel`].
const TAKER: usize = usize::MAX;
/// Finger travel within this time gives its speed, in milliseconds.
const FLICK_MS: f64 = 100.0;
/// A finger faster than this, in pixels a millisecond, decides by its direction.
const FLICK_SPEED: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
}

pub(super) struct Swipe {
    pub(super) side: Side,
    /// The share in sight when the finger set off.
    from: f32,
    /// How far the finger opened it since, in pixels.
    travel: f32,
    /// Its width.
    width: f32,
    trail: Vec<(f64, f32)>,
}

impl Swipe {
    fn new(side: Side, from: f32, width: f32, now: f64) -> Self {
        Self { side, from, travel: 0.0, width: width.max(1.0), trail: vec![(now, 0.0)] }
    }

    fn moved(&mut self, dx: f32, now: f64) {
        self.travel += if self.side == Side::Left { dx } else { -dx };
        self.trail.push((now, self.travel));
        self.trail.retain(|(time, _)| now - time <= FLICK_MS);
    }

    /// The share in sight.
    pub(super) fn shown(&self) -> f32 {
        (self.from + self.travel / self.width).clamp(0.0, 1.0)
    }

    /// Whether it opens once the finger lifts at `now`.
    fn opens(&self, now: f64) -> bool {
        let speed = match (self.trail.first(), self.trail.last()) {
            (Some((start, a)), Some((end, b))) if end > start && now - end <= FLICK_MS => (b - a) / (end - start) as f32,
            _ => 0.0,
        };
        if speed.abs() >= FLICK_SPEED { speed > 0.0 } else { self.shown() > 0.5 }
    }
}

impl Hero {
    /// The part of `side` that a finger holds in sight.
    pub(super) fn swiped(&self, side: Side) -> Option<f32> {
        self.swipe.as_ref().filter(|swipe| swipe.side == side).map(Swipe::shown)
    }

    /// A finger's scroll that nothing under it took.
    pub(super) fn swipe(&mut self, event: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(16.0));
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        if !dsh_ui_prelude::touch::is() || !self.drawer() || dx.abs() <= dy.abs() {
            return;
        }
        let now = crate::platform::date_now();
        let place = Bounds::new(point(px(0.0), px(0.0)), window.viewport_size());
        if self.swipe.is_none() {
            let starts = matches!(event.touch_phase, TouchPhase::Started);
            let Some(side) = self.swipe_side(dx).filter(|_| starts) else { return };
            if !window.takes_wheel(Axis::Horizontal, TAKER, true, place) {
                return;
            }
            self.begin_swipe(side, now, window, cx);
        } else if !window.takes_wheel(Axis::Horizontal, TAKER, false, place) {
            // Answering that nothing moves leaves no momentum after the finger.
            return;
        }
        if let Some(swipe) = &mut self.swipe {
            swipe.moved(dx, now);
            self.panels.held = self.swiped(Side::Right);
        }
        window.only_moves(|_| cx.notify());
    }

    /// What a finger going `dx` opens or closes.
    fn swipe_side(&self, dx: f32) -> Option<Side> {
        match (self.sidebar_open(), self.panels.is_open()) {
            (true, _) => (dx < 0.0).then_some(Side::Left),
            (false, true) => (dx > 0.0).then_some(Side::Right),
            (false, false) if dx > 0.0 => Some(Side::Left),
            // Pages have no panel at their right.
            (false, false) => self.pages.active.is_none().then_some(Side::Right),
        }
    }

    fn begin_swipe(&mut self, side: Side, now: f64, window: &mut Window, cx: &mut Context<Self>) {
        let width = f32::from(window.viewport_size().width);
        match side {
            Side::Left => {
                let width = self.expanded_sidebar();
                let from = self.sidebar_width_at(now) / width;
                if !self.sidebar_open() {
                    self.toggle_sidebar(window, cx);
                }
                self.sidebar_slide = None;
                self.swipe = Some(Swipe::new(side, from, width, now));
            }
            Side::Right => {
                let from = self.panels.visible_fraction(now);
                if !self.panels.is_open() {
                    self.toggle_right(window, cx);
                }
                self.panels.stop_slide();
                self.swipe = Some(Swipe::new(side, from, width, now));
            }
        }
    }

    /// The finger lifted: what it held slides on, open or closed.
    pub(super) fn end_swipe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = crate::platform::date_now();
        let Some((side, opens)) = self.swipe.as_ref().map(|swipe| (swipe.side, swipe.opens(now))) else { return };
        match side {
            Side::Left if opens != self.sidebar_open() => self.toggle_sidebar(window, cx),
            Side::Left => self.slide_sidebar_from(now),
            Side::Right if opens != self.panels.is_open() => self.toggle_right(window, cx),
            Side::Right => self.panels.slide_from(now),
        }
        self.swipe = None;
        self.panels.held = None;
        window.only_moves(|_| cx.notify());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Entity, ScrollDelta, TestAppContext, VisualTestContext, size};

    fn swipe(side: Side, from: f32, steps: &[(f64, f32)]) -> Swipe {
        let mut swipe = Swipe::new(side, from, 300.0, 0.0);
        for (now, dx) in steps {
            swipe.moved(*dx, *now);
        }
        swipe
    }

    /// A chat window as wide as a phone.
    fn phone(cx: &mut TestAppContext) -> (Entity<Hero>, &mut VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Light, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        dsh_ui_prelude::touch::set(true);
        cx.simulate_resize(size(px(402.0), px(714.0)));
        cx.run_until_parked();
        (hero, cx)
    }

    /// One event of a finger that went down in the middle of the page.
    fn finger(cx: &mut VisualTestContext, phase: TouchPhase, dx: f32) {
        cx.simulate_event(ScrollWheelEvent {
            position: point(px(200.0), px(300.0)),
            delta: ScrollDelta::Pixels(point(px(dx), px(0.0))),
            touch_phase: phase,
            finger: true,
            ..Default::default()
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_plugins_view_of_the_chat_is_as_wide_as_the_phone(cx: &mut TestAppContext) {
        let (hero, cx) = phone(cx);
        crate::app::plugin_bridge::list_for_test(vec![crate::app::plugin_bridge::SlotEntry {
            slot: "conversation.view".into(),
            id: Some("watched".into()),
            label: Some("Watched videos".into()),
            ..Default::default()
        }]);
        cx.simulate_resize(size(px(390.0), px(844.0)));
        hero.update_in(cx, |hero, window, cx| hero.load_fixture(window, cx));
        cx.run_until_parked();
        hero.update(cx, |hero, cx| {
            hero.plugin_view = Some("watched".into());
            cx.notify();
        });
        cx.run_until_parked();
        // The chat goes before the view comes.
        let later = gpui::Instant::now() + std::time::Duration::from_millis(200);
        gpui::at_test_frame(later, || cx.update(|window, cx| window.draw(cx).clear()));
        let view = cx.debug_bounds("plugin-view").expect("the view is drawn");
        assert_eq!(view.size.width, px(390.0));
        assert!(view.size.height > px(300.0), "{view:?}");
    }

    #[gpui::test]
    fn a_finger_draws_the_sidebar_in_and_back(cx: &mut TestAppContext) {
        let (hero, cx) = phone(cx);
        let shown = |cx: &mut VisualTestContext| {
            hero.read_with(cx, |hero, _| hero.sidebar_width_at(crate::platform::date_now()) / hero.expanded_sidebar())
        };
        let width = hero.read_with(cx, |hero, _| hero.expanded_sidebar());
        assert_eq!(shown(cx), 0.0);
        finger(cx, TouchPhase::Started, width * 0.25);
        finger(cx, TouchPhase::Moved, width * 0.5);
        assert_eq!(shown(cx), 0.75);
        finger(cx, TouchPhase::Ended, 0.0);
        hero.read_with(cx, |hero, _| assert!(hero.sidebar_open() && hero.swipe.is_none()));
        finger(cx, TouchPhase::Started, -width * 0.25);
        finger(cx, TouchPhase::Moved, -width * 0.7);
        finger(cx, TouchPhase::Ended, 0.0);
        hero.read_with(cx, |hero, _| assert!(!hero.sidebar_open() && hero.swipe.is_none()));
    }

    #[gpui::test]
    fn a_finger_draws_the_panel_in_over_the_page(cx: &mut TestAppContext) {
        let (hero, cx) = phone(cx);
        finger(cx, TouchPhase::Started, -100.5);
        hero.read_with(cx, |hero, _| assert_eq!(hero.panels.held, Some(0.25)));
        // The page keeps its width, so nothing in it wraps anew.
        assert_eq!(cx.update(|window, _| super::super::column_width(window)), 402.0);
        finger(cx, TouchPhase::Moved, -200.0);
        finger(cx, TouchPhase::Ended, 0.0);
        hero.read_with(cx, |hero, _| assert!(hero.panels.is_open() && hero.panels.held.is_none()));
        // Back out, past the strip at its edge that takes the pointer.
        hero.update(cx, |hero, _| hero.panels.stop_slide());
        finger(cx, TouchPhase::Started, 100.5);
        finger(cx, TouchPhase::Moved, 97.5);
        finger(cx, TouchPhase::Moved, 103.5);
        hero.read_with(cx, |hero, _| assert_eq!(hero.panels.held, Some(0.25)));
        finger(cx, TouchPhase::Ended, 0.0);
        hero.read_with(cx, |hero, _| assert!(!hero.panels.is_open() && hero.swipe.is_none()));
        // A mostly downward finger scrolls.
        cx.simulate_event(ScrollWheelEvent {
            position: point(px(200.0), px(300.0)),
            delta: ScrollDelta::Pixels(point(px(30.0), px(40.0))),
            touch_phase: TouchPhase::Started,
            ..Default::default()
        });
        hero.read_with(cx, |hero, _| assert!(hero.swipe.is_none()));
    }

    #[gpui::test]
    fn plugin_pages_learn_where_the_sidebar_lies_over_them(cx: &mut TestAppContext) {
        use crate::app::plugin_bridge::drawer_for_test;
        let (_, cx) = phone(cx);
        assert_eq!(drawer_for_test(), None);
        finger(cx, TouchPhase::Started, 100.0);
        let half = drawer_for_test().expect("a drawer under the finger");
        finger(cx, TouchPhase::Moved, 400.0);
        let open = drawer_for_test().expect("an open drawer");
        assert!(half.area.left() < px(0.0) && half.area.left() < open.area.left(), "{half:?} {open:?}");
        assert!(half.light < 1.0 && open.light < half.light, "{half:?} {open:?}");
        assert!(open.area.left() > px(0.0) && open.area.bottom() < px(714.0), "{open:?}");
        finger(cx, TouchPhase::Ended, 0.0);
        finger(cx, TouchPhase::Started, -100.0);
        finger(cx, TouchPhase::Moved, -400.0);
        assert_eq!(drawer_for_test(), None);
    }

    #[test]
    fn what_is_swiped_follows_the_finger() {
        assert_eq!(swipe(Side::Left, 0.0, &[(16.0, 60.0), (32.0, 90.0)]).shown(), 0.5);
        assert_eq!(swipe(Side::Right, 0.0, &[(16.0, -75.0)]).shown(), 0.25);
        assert_eq!(swipe(Side::Right, 1.0, &[(16.0, 75.0)]).shown(), 0.75);
        assert_eq!(swipe(Side::Left, 1.0, &[(16.0, 500.0)]).shown(), 1.0);
    }

    #[test]
    fn a_slow_finger_opens_what_is_half_in_sight() {
        let slow = [(400.0, 100.0), (800.0, 60.0), (950.0, 1.0)];
        assert!(swipe(Side::Left, 0.0, &slow).opens(960.0));
        assert!(!swipe(Side::Left, 0.0, &slow[..1]).opens(900.0));
    }

    #[test]
    fn a_flick_decides_by_its_direction() {
        assert!(swipe(Side::Left, 0.0, &[(16.0, 20.0), (32.0, 25.0)]).opens(40.0));
        assert!(!swipe(Side::Left, 1.0, &[(16.0, -20.0), (32.0, -25.0)]).opens(40.0));
        assert!(!swipe(Side::Right, 1.0, &[(16.0, 20.0), (32.0, 25.0)]).opens(40.0));
        // A finger that rested before it lifted no longer flicks.
        assert!(!swipe(Side::Left, 0.0, &[(16.0, 20.0), (32.0, 25.0)]).opens(400.0));
    }
}
