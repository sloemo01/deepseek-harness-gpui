//! Headless Automation preparation and list counts. No Host requests or installed profile.

use super::*;
use crate::stack_segment::measurement::{current, measured};
use dsh_client_ui_schedule::units::u148a::model::ScheduleRecord;
use dsh_client_ui_schedule::units::u149a::task_manager::TaskRowProbe;
use gpui::{ScrollDelta, ScrollWheelEvent, TouchPhase};
use std::{cell::Cell, time::Duration};

const NOW_MS: i64 = 4_070_908_800_000; // 2099-01-01T00:00:00Z
const WHEELS: usize = 4;
const WHEEL_DY: f32 = -24.0;

fn catalog_entry(ix: usize) -> ScheduleCatalogEntry {
    let mut entry = task(&format!("fixture-{ix:04}"));
    let ScheduleRecord::RRule(record) = &mut entry.record else {
        unreachable!();
    };
    record.title = format!("Morning summary {ix:04}");
    entry
}

#[derive(Clone, Copy, Debug, Default)]
struct Visits {
    indexed: usize,
    cloned_results: usize,
    built: usize,
    paint_callbacks: usize,
    in_clip: usize,
    first: Option<usize>,
    last: Option<usize>,
}

thread_local! {
    static VISITS: Cell<Visits> = const { Cell::new(Visits {
        indexed: 0, cloned_results: 0, built: 0, paint_callbacks: 0, in_clip: 0, first: None, last: None,
    }) };
}

fn searched(indexed: usize, cloned_results: usize) {
    let mut visits = VISITS.get();
    visits.indexed += indexed;
    visits.cloned_results += cloned_results;
    VISITS.set(visits);
}

fn built() {
    let mut visits = VISITS.get();
    visits.built += 1;
    VISITS.set(visits);
}

fn painted(id: &str, in_clip: bool) {
    let mut visits = VISITS.get();
    visits.paint_callbacks += 1;
    if in_clip {
        let ix: usize = id.strip_prefix("fixture-").unwrap().parse().unwrap();
        visits.in_clip += 1;
        visits.first = Some(visits.first.map_or(ix, |first| first.min(ix)));
        visits.last = Some(visits.last.map_or(ix, |last| last.max(ix)));
    }
    VISITS.set(visits);
}

fn sample(at: gpui::Instant, f: impl FnOnce()) -> Visits {
    VISITS.set(Visits::default());
    gpui::at_test_frame(at, f);
    VISITS.take()
}

#[derive(Default)]
struct Shell {
    page: Option<Entity<AutomationPage>>,
    shown: bool,
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(
            self.page
                .as_ref()
                .filter(|_| self.shown)
                .map(|page| page.clone().into_any_element()),
        )
    }
}

fn picture(cx: &mut VisualTestContext) {
    cx.simulate_frame();
    cx.update(|window, cx| window.draw(cx).clear());
}

fn wheel(cx: &mut VisualTestContext, scroll: &ScrollHandle, dy: f32, touch_phase: TouchPhase) {
    let bounds = scroll.bounds();
    cx.simulate_event(ScrollWheelEvent {
        position: point(bounds.left() + px(8.0), bounds.center().y),
        delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
        touch_phase,
        wheel: true,
        ..Default::default()
    });
    picture(cx);
}

fn baseline(rows: usize, count_rows: bool) {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
        if count_rows {
            cx.set_global(TaskRowProbe {
                searched,
                built,
                painted,
            });
        }
    });
    let (shell, cx) = app.add_window_view(|_, _| Shell::default());
    cx.simulate_resize(size(px(1000.0), px(700.0)));
    picture(cx);
    cx.run_until_parked();
    let from = gpui::Instant::now();
    let at = |ms| from + Duration::from_millis(ms);
    let mut bytes = [(0, 0); 6];
    let mut scene = || {
        let mut checkpoint = |ix: usize| {
            if !count_rows {
                let usage = current();
                bytes[ix] = (usage.retained, usage.peak);
            }
        };
        let page = shell.update(cx, |shell, cx| {
            let page = cx.new(|cx| {
                let mut page = AutomationPage::unloaded(Vec::new(), cx);
                page.records = (0..rows).map(catalog_entry).collect();
                page.state = CatalogState::Ready;
                page.fixture_now = Some(NOW_MS);
                page.new_session_limit = Limit::Seconds(60);
                page
            });
            shell.page = Some(page.clone());
            shell.shown = true;
            cx.notify();
            page
        });
        let scroll = page.read_with(cx, |page, _| page.list_scroll.clone());
        let opened = sample(at(16), || picture(cx));
        checkpoint(0);
        assert_eq!(scroll.offset().y, px(0.0));
        assert!(scroll.max_offset().height > px(-WHEEL_DY * WHEELS as f32));

        let moving: [Visits; WHEELS] = std::array::from_fn(|ix| {
            let visits = sample(at(32 + ix as u64 * 16), || {
                let phase = if ix == 0 {
                    TouchPhase::Started
                } else {
                    TouchPhase::Moved
                };
                wheel(cx, &scroll, WHEEL_DY, phase);
            });
            assert_eq!(scroll.offset().y, px(WHEEL_DY * (ix + 1) as f32));
            visits
        });
        checkpoint(1);

        let distance = f32::from(scroll.max_offset().height) + 1.0;
        let bottom = sample(at(112), || {
            wheel(cx, &scroll, -distance, TouchPhase::Started)
        });
        assert_eq!(scroll.offset().y, -scroll.max_offset().height);
        checkpoint(2);
        let top = sample(at(128), || {
            wheel(cx, &scroll, distance, TouchPhase::Started)
        });
        assert_eq!(scroll.offset().y, px(0.0));
        checkpoint(3);

        // The test platform has no display loop. Report delivered callbacks and
        // deliberately requested pictures at rest separately, without refreshing.
        let idle_ticks: [Visits; 3] = std::array::from_fn(|ix| {
            sample(at(640 + ix as u64 * 16), || {
                cx.simulate_frame();
                cx.run_until_parked();
            })
        });
        let idle_pictures: [Visits; 3] =
            std::array::from_fn(|ix| sample(at(688 + ix as u64 * 16), || picture(cx)));
        shell.update(cx, |shell, cx| {
            shell.shown = false;
            cx.notify();
        });
        let closed = sample(at(736), || picture(cx));
        checkpoint(4);

        if count_rows {
            assert!(opened.built > 0 && opened.in_clip > 0);
            assert_eq!(opened.first, Some(0));
            assert_eq!(bottom.last, Some(rows - 1));
            assert_eq!(top.first, Some(0));
            assert!(moving.iter().all(|visits| visits.in_clip > 0));
            assert_eq!((closed.built, closed.paint_callbacks), (0, 0));

            shell.update(cx, |shell, cx| {
                shell.shown = true;
                cx.notify();
            });
            page.update(cx, |page, cx| page.open_task("fixture-0000".into(), cx));
            sample(at(752), || picture(cx));
            let adjacent = sample(at(768), || {
                page.update(cx, |page, cx| {
                    page.detail_apply(TaskEditorGesture::Title("Evening summary".into()), cx);
                });
                picture(cx);
            });
            page.read_with(cx, |page, _| {
                assert_eq!(page.detail_draft().unwrap().title, "Evening summary");
                assert_eq!(
                    page.task("fixture-0000").unwrap().title(),
                    "Morning summary 0000"
                );
            });
            let mut search = |ms, text: &str| {
                sample(at(ms), || {
                    page.update(cx, |page, cx| {
                        page.gesture(TaskManagerGesture::Search(text.into()), cx);
                    });
                    picture(cx);
                })
            };
            let whitespace = search(772, " \t\u{2003}");
            let nonblank = search(776, "SUMMARY 0000");
            eprintln!(
                "Automation {rows} active tasks: open {opened:?}; wheel {moving:?}; \
                 bottom {bottom:?}; top {top:?}; idle ticks {idle_ticks:?}; \
                 idle pictures {idle_pictures:?}; detail edit {adjacent:?}; closed {closed:?}; \
                 whitespace {whitespace:?}; nonblank {nonblank:?}"
            );
            for visits in [opened, bottom, top, adjacent, closed, whitespace]
                .into_iter()
                .chain(moving)
                .chain(idle_ticks)
                .chain(idle_pictures)
            {
                assert_eq!((visits.indexed, visits.cloned_results), (0, 0));
            }
            assert!(whitespace.built >= rows);
            assert_eq!(whitespace.first, Some(0));
            assert!(nonblank.cloned_results > 0);
            assert_eq!(nonblank.indexed, rows * nonblank.cloned_results);
            assert_eq!(nonblank.built, nonblank.cloned_results);
            assert_eq!((nonblank.first, nonblank.last), (Some(0), Some(0)));
        }

        // Like the shell, hiding the page above retains it. This last sample
        // additionally drops the entity, without discarding the GPUI window.
        shell.update(cx, |shell, cx| {
            shell.page = None;
            shell.shown = false;
            cx.notify();
        });
        drop(page);
        drop(scroll);
        sample(at(784), || picture(cx));
        cx.run_until_parked();
        checkpoint(5);
    };
    if count_rows {
        scene();
    } else {
        let usage = measured(scene);
        eprintln!(
            "Automation {rows} active tasks: (retained, cumulative peak) bytes \
             open/scroll/bottom/top/closed/released {bytes:?}; peak {}",
            usage.peak,
        );
    }
    app.quit();
}

#[test]
fn automation_list_baseline_20() {
    baseline(20, true);
    baseline(20, false);
}

#[test]
#[ignore = "heavy Automation list paint and allocation sample; run explicitly"]
fn automation_list_baseline_200() {
    baseline(200, true);
    baseline(200, false);
}
