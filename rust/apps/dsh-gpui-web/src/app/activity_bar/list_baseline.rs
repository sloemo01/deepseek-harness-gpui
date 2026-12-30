//! Native Background Jobs header popover, with post-filter roster frames and no Host.

use super::{FINISHED_ROW_PITCH, Hero, JobStatus, JobView, Popover};
use crate::stack_segment::measurement::{current, measured};
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Modifiers, ParentElement, Pixels, Render,
    ScrollDelta, ScrollHandle, ScrollWheelEvent, Styled, TestAppContext, TouchPhase,
    VisualTestContext, Window, div, point, px, size,
};
use std::{cell::Cell, time::Duration};

const SESSION: &str = "jobs-list-fixture";
const LIVE: usize = 3;
const WHEELS: usize = 4;
const WHEEL_DY: f32 = -20.0;

#[derive(Clone, Copy, Debug, Default)]
struct Visits {
    built: usize,
    painted: usize,
    in_clip: usize,
    first: Option<usize>,
    last: Option<usize>,
    last_built: Option<usize>,
    changed_built: usize,
    changed_in_clip: usize,
    finished_hit: Option<(usize, Bounds<Pixels>)>,
    variable_finished: bool,
}

thread_local! {
    static SAMPLE: Cell<Option<(Visits, Option<usize>)>> = const { Cell::new(None) };
}

pub(super) fn probe_row(row: AnyElement, id: &str) -> AnyElement {
    let Some((mut visits, changed)) = SAMPLE.get() else {
        return row;
    };
    let index = id.strip_prefix("fixture-job-").unwrap().parse().unwrap();
    visits.built += 1;
    visits.last_built = Some(visits.last_built.map_or(index, |last| last.max(index)));
    visits.changed_built += usize::from(changed == Some(index));
    SAMPLE.set(Some((visits, changed)));
    RowProbe { row, index }.into_any_element()
}

/// Delegate the row's layout unchanged. Count entry into its paint, not GPU primitives.
struct RowProbe {
    row: AnyElement,
    index: usize,
}

impl IntoElement for RowProbe {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for RowProbe {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.row.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.row.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((mut visits, changed)) = SAMPLE.get() {
            visits.painted += 1;
            let clip = window.content_mask().bounds;
            if bounds.intersects(&clip) {
                visits.in_clip += 1;
                visits.first.get_or_insert(self.index);
                visits.last = Some(self.index);
                visits.changed_in_clip += usize::from(changed == Some(self.index));
                if self.index >= LIVE {
                    visits.variable_finished |= bounds.size.height != px(FINISHED_ROW_PITCH);
                    if bounds.top() >= clip.top() && bounds.bottom() <= clip.bottom() {
                        visits.finished_hit.get_or_insert((self.index, bounds));
                    }
                }
            }
            SAMPLE.set(Some((visits, changed)));
        }
        self.row.paint(window, cx);
    }
}

struct Shell(Entity<Hero>);

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (pills, popover) = self.0.update(cx, |hero, cx| {
            (
                hero.activity_pills(1_280.0, &[], &"Fixture".into(), window, cx),
                hero.activity_popover(window, cx),
            )
        });
        div().size_full().p_4().children(pills).children(popover)
    }
}

fn roster(n: usize, now: u64, stopping: usize) -> Vec<JobView> {
    (0..n)
        .map(|index| {
            let live = index < LIVE;
            let status = match (live, index < stopping) {
                (true, true) => JobStatus::Stopping,
                (true, false) => JobStatus::Running,
                (false, _) => JobStatus::Completed,
            };
            JobView {
                id: format!("fixture-job-{index:04}"),
                kind: "bash".into(),
                label: format!("Synthetic report {index:04}"),
                owner: Some(SESSION.into()),
                status,
                started_at: now.saturating_sub(33_000 + index as u64 * 100),
                finished_at: (!live).then_some(now.saturating_sub(10_000)),
                exit_code: (!live).then_some(0),
                ..JobView::default()
            }
        })
        .collect()
}

fn picture(cx: &mut VisualTestContext) {
    cx.simulate_frame();
    cx.update(|window, cx| window.draw(cx).clear());
}

fn wheel(cx: &mut VisualTestContext, scroll: &ScrollHandle, dy: f32, touch_phase: TouchPhase) {
    let bounds = scroll.bounds();
    cx.simulate_event(ScrollWheelEvent {
        position: point(bounds.left() + px(12.0), bounds.center().y),
        delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
        touch_phase,
        wheel: true,
        ..Default::default()
    });
}

fn baseline(n: usize, count_rows: bool, check_details: bool) {
    // This uses the ordinary keyless Hero constructor. Do not install a platform
    // or prepare a Host runtime; only the activity surfaces render in this window.
    assert!(crate::transport::host_origin().is_none());
    let mut app = TestAppContext::single();
    app.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (shell, cx) = app.add_window_view(|window, cx| {
        let hero = cx.new(|cx| Hero::new(window, cx));
        cx.observe(&hero, |_, _, cx| cx.notify()).detach();
        Shell(hero)
    });
    cx.simulate_resize(size(px(1280.0), px(700.0)));
    let hero = shell.read_with(cx, |shell, _| shell.0.clone());
    assert!(hero.read_with(cx, |hero, _| hero._mux.is_none()));
    picture(cx);
    cx.run_until_parked();

    let now = crate::platform::date_now() as u64;
    let start = gpui::Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let sample = |cx: &mut VisualTestContext,
                  ms,
                  changed,
                  action: &mut dyn FnMut(&mut VisualTestContext)| {
        gpui::at_test_frame(at(ms), || {
            SAMPLE.set(count_rows.then_some((Visits::default(), changed)));
            action(cx);
            picture(cx);
            SAMPLE
                .take()
                .map_or(Visits::default(), |(visits, _)| visits)
        })
    };
    let mut bytes = [(0, 0); 6];
    let mut scene = || {
        let mut checkpoint = |ix: usize| {
            if !count_rows {
                let usage = current();
                bytes[ix] = (usage.retained, usage.peak);
            }
        };
        let publish = |cx: &mut VisualTestContext, stopping| {
            hero.update(cx, |hero, cx| {
                hero.publish_jobs_fixture(SESSION, roster(n, now, stopping), cx)
            });
        };
        hero.update_in(cx, |hero, window, _| {
            hero.turn.session = Some(SESSION.to_owned());
            hero.sync_viewport(window);
        });
        sample(cx, 0, None, &mut |cx| publish(cx, 0));
        let pill = hero.read_with(cx, |hero, _| {
            hero.pill_bounds(Popover::Jobs).get().unwrap().center()
        });
        let folded = sample(cx, 16, None, &mut |cx| {
            cx.simulate_click(pill, Modifiers::none())
        });
        assert!(hero.read_with(cx, |hero, _| hero.activity.open == Some(Popover::Jobs)));
        for ms in [116, 216, 316, 416] {
            gpui::at_test_frame(at(ms), || picture(cx));
        }
        let opened = sample(cx, 432, None, &mut |cx| {
            hero.update(cx, |hero, cx| hero.toggle_activity_finished(cx));
        });
        checkpoint(0);

        let scroll = hero.read_with(cx, |hero, _| {
            hero.activity.scroll[Popover::Jobs.index()].clone()
        });
        let focus = check_details.then(|| {
            let focus = hero.read_with(cx, |hero, _| hero.activity_focus(Popover::Jobs).clone());
            cx.update(|window, _| focus.focus(window));
            focus
        });
        assert_eq!(scroll.offset().y, px(0.0));
        assert!(scroll.max_offset().height > px(-WHEEL_DY * WHEELS as f32));
        let moving: [Visits; WHEELS] = std::array::from_fn(|ix| {
            let phase = if ix == 0 {
                TouchPhase::Started
            } else {
                TouchPhase::Moved
            };
            let visits = sample(cx, 448 + 16 * ix as u64, None, &mut |cx| {
                wheel(cx, &scroll, WHEEL_DY, phase)
            });
            assert_eq!(scroll.offset().y, px(WHEEL_DY * (ix + 1) as f32));
            visits
        });
        checkpoint(1);

        let distance = f32::from(scroll.max_offset().height) + 1.0;
        let bottom = sample(cx, 512, None, &mut |cx| {
            wheel(cx, &scroll, -distance, TouchPhase::Started)
        });
        assert_eq!(scroll.offset().y, -scroll.max_offset().height);
        if let Some(focus) = &focus {
            assert!(cx.update(|window, _| focus.is_focused(window)));
        }
        checkpoint(2);
        // A single job begins stopping in each roster replacement, first off-screen and then in view.
        let offscreen = sample(cx, 528, Some(0), &mut |cx| publish(cx, 1));
        let top = sample(cx, 544, None, &mut |cx| {
            wheel(cx, &scroll, distance, TouchPhase::Started)
        });
        assert_eq!(scroll.offset().y, px(0.0));
        checkpoint(3);
        let visible = sample(cx, 560, Some(1), &mut |cx| publish(cx, 2));
        if check_details {
            let (index, row) = visible.finished_hit.expect("a finished row is fully visible");
            let key = format!("fixture-job-{index:04}");
            let max = scroll.max_offset();
            let expanded = sample(cx, 576, Some(index), &mut |cx| {
                cx.simulate_click(row.center(), Modifiers::none());
            });
            assert!(hero.read_with(cx, |hero, _| hero.activity.expanded.contains(&key)));
            assert!(expanded.changed_in_clip > 0 && expanded.variable_finished);
            assert!(scroll.max_offset().height > max.height);
            assert_eq!(scroll.offset().y, px(0.0));
            sample(cx, 592, None, &mut |cx| {
                cx.simulate_click(row.center(), Modifiers::none());
            });
            assert!(!hero.read_with(cx, |hero, _| hero.activity.expanded.contains(&key)));
            assert_eq!(scroll.max_offset(), max);
            let settled = sample(cx, 600, Some(index), &mut |_| {});
            assert_eq!(settled.finished_hit, Some((index, row)));
            assert!(!settled.variable_finished);

            // GPUI's truncation still lays out explicit newlines. A producer's
            // multiline row must contribute its real, taller height.
            for (ms, description) in [(608, false), (616, true)] {
                let multiline = sample(cx, ms, Some(index), &mut |cx| {
                    let mut rows = roster(n, now, 2);
                    if description {
                        assert!(!rows[index].label.contains('\n'));
                        rows[index].description = Some("first\nsecond".into());
                    } else {
                        rows[index].kind = "first\nsecond".into();
                    }
                    hero.update(cx, |hero, cx| hero.publish_jobs_fixture(SESSION, rows, cx));
                });
                assert!(multiline.changed_in_clip > 0 && multiline.variable_finished);
                assert!(scroll.max_offset().height > max.height);
                assert_eq!(scroll.offset().y, px(0.0));
            }
        }
        let closing_at = if check_details { 624 } else { 576 };
        let closed = sample(cx, closing_at, None, &mut |cx| {
            assert!(hero.update(cx, |hero, cx| hero.dismiss_activity(cx)));
        });
        for ms in [100, 200, 300, 400].map(|ms| closing_at + ms) {
            gpui::at_test_frame(at(ms), || picture(cx));
        }
        checkpoint(4);

        drop(scroll);
        hero.update(cx, |hero, cx| {
            hero.jobs = None;
            hero.turn.session = None;
            cx.notify();
        });
        cx.executor().advance_clock(Duration::from_secs(1));
        gpui::at_test_frame(at(closing_at + 416), || picture(cx));
        cx.run_until_parked();
        checkpoint(5);

        if count_rows {
            assert!(folded.built >= LIVE);
            assert_eq!(
                folded.last_built,
                Some(LIVE - 1),
                "finished jobs are folded in every open draw"
            );
            assert_eq!(opened.first, Some(0));
            assert!(
                opened.last.is_some_and(|last| last < n - 1),
                "not all jobs fit: {opened:?}"
            );
            assert!(moving.iter().all(|frame| frame.in_clip > 0));
            for frame in [opened, bottom, top, offscreen, visible]
                .into_iter()
                .chain(moving)
            {
                // A sample can draw twice. Outside the clip, only the three
                // live cards and a one-row margin at each edge may be mounted.
                assert!(frame.built <= frame.in_clip + 4 * LIVE + 8, "{frame:?}");
                assert!(frame.painted <= frame.in_clip + 4 * LIVE + 8, "{frame:?}");
                assert!(!frame.variable_finished, "single-line finished pitch changed: {frame:?}");
            }
            assert_eq!(bottom.last, Some(n - 1));
            assert_eq!(top.first, Some(0));
            assert_eq!(offscreen.changed_in_clip, 0);
            assert!(visible.changed_in_clip > 0);
            assert_eq!((closed.built, closed.painted), (0, 0));
            eprintln!(
                "Background Jobs {n} ({LIVE} running): default {folded:?}; expanded {opened:?}; wheel {moving:?}; \
                 bottom {bottom:?}; top {top:?}; offscreen update {offscreen:?}; visible update {visible:?}; \
                 closed (no new row paint; closing snapshot can replay) {closed:?}"
            );
        }
    };
    if count_rows {
        scene();
    } else {
        let usage = measured(scene);
        eprintln!(
            "Background Jobs {n}: probe-off (retained, cumulative peak) bytes \
             expanded/scroll/bottom/top/closed-settled/released {bytes:?}; peak {}",
            usage.peak,
        );
    }
    app.quit();
}

#[test]
fn jobs_list_baseline_20() {
    baseline(20, true, false);
    baseline(20, false, false);
}

#[test]
#[ignore = "heavy Background Jobs paint and allocation sample; run explicitly"]
fn jobs_list_baseline_200() {
    baseline(200, true, false);
    baseline(200, false, false);
}

#[test]
fn jobs_list_baseline_keeps_focus_and_expanded_detail_height() {
    baseline(200, true, true);
}
