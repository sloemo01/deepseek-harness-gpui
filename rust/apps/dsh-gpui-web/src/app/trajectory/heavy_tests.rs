use super::*;
use crate::stack_segment::measurement::{current, measured};
use dsh_client_ui_trajectory::measurement as counts;
use gpui::{Modifiers, ScrollDelta, ScrollWheelEvent, TestAppContext, TouchPhase, point, px, size};
use serde_json::Value;

struct Page(Entity<TrajectoryView>);

impl gpui::Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(self.0.clone()))
    }
}

fn log(events: usize) -> Vec<Value> {
    (0..events).map(|at| {
        let step = (at - at.min(2)) / 4 + 1;
        let call = format!("call-{step}");
        let (kind, data) = match at {
            0 => ("turn/start", json!({"turn": 1})),
            1 => ("user/message", json!({"turn": 1, "message": {"role": "user", "id": "fixture-user",
                "source": {"kind": "human"}, "content": [{"type":"text","text":"Inspect a synthetic workspace"}]}})),
            _ => match (at - 2) % 4 {
                0 => ("step/start", json!({"turn": 1, "step": step})),
                1 => ("assistant/message", json!({"turn": 1, "step": step, "message": {"role": "assistant",
                    "id": format!("fixture-assistant-{step}"), "source": {"kind": "model", "provider": "fixture", "model": "fixture"},
                    "content": [{"type": "tool-call", "id": call, "name": "read", "arguments":"{\"path\":\"fixture.txt\"}"}]}})),
                2 => ("tool/result", json!({"turn": 1, "step": step, "message": {"role": "tool", "id": format!("fixture-tool-{step}"),
                    "source": {"kind": "tool", "callId": call}, "content": [{"type":"text", "text": format!("Sample output {step}")}]}})),
                _ => ("step/end", json!({"turn": 1, "step": step})),
            },
        };
        json!({"type": "event", "event": {"seq": at + 1, "time": 1_000 + at * 20, "type": kind,
            "data": data, "surfaceOp": "append"}})
    }).collect()
}

fn input(feed: &Feed, t: &Translator) -> TrajectoryViewInput {
    let snapshot = feed.snapshot();
    let mut input = TrajectoryLayoutInput::from_snapshot(&snapshot);
    let partial = input.partial.take();
    input.partial = partial.clone().map(|mut partial| {
        partial.blocks.clear();
        partial
    });
    let finalized = derive_trajectory_layout(&input, t);
    let last = finalized
        .iter()
        .flat_map(|turn| &turn.groups)
        .flat_map(|group| &group.cells)
        .map(|cell| cell.index)
        .max()
        .unwrap_or(0);
    TrajectoryViewInput {
        turns: append_trajectory_partial_layout(&finalized, partial.as_ref(), last, t),
        partial_search_turns: append_trajectory_partial_layout(&[], partial.as_ref(), last, t),
        request_numbers: request_numbers(&snapshot, t),
        ..Default::default()
    }
}

fn run(cx: &mut TestAppContext, events: usize) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (page, cx) = cx.add_window_view(|_, cx| {
        let t = Translator::new(locale_of(cx));
        let toolbar =
            cx.new(|cx| TrajectoryToolbarView::new(TrajectoryView::idle_toolbar(t.clone()), cx));
        let timeline = cx.new(|cx| TrajectoryTimelineView::new(t.clone(), cx));
        let table = cx.new(|cx| TrajectoryTable::new(locale_of(cx), cx));
        Page(cx.new(|cx| TrajectoryView::new(t, toolbar, timeline, table, cx)))
    });
    cx.simulate_resize(size(px(1280.0), px(821.0)));
    let view = page.read_with(cx, |page, _| page.0.clone());
    let t = Translator::new(cx.update(|_, cx| locale_of(cx)));
    let at = gpui::Instant::now();
    let mut retained = [0; 4];
    let mut peak_at = [0; 5];
    let mut wheel_counts = counts::Counts::default();
    let mut change_counts = counts::Counts::default();
    let mut chart_counts = counts::Counts::default();
    let mut wheel_us = 0;
    let bytes = measured(|| {
        let mut feed = Feed::default();
        let mut records = log(events + 8);
        let extra = records.split_off(events);
        assert!(feed.receive(&json!({"type": "snapshot", "records": records})));
        let first = input(&feed, &t);
        peak_at[0] = current().peak;
        view.update(cx, |view, cx| view.update_input(first, cx));
        cx.run_until_parked();
        let ledger = cx.debug_bounds("trajectory-table-scroll").unwrap();
        let chart = cx.debug_bounds("trajectory-timeline-track").unwrap();
        let wheel = |cx: &mut gpui::VisualTestContext, dy: f32, i: u64| {
            gpui::at_test_frame(at + Duration::from_millis(80 + i * 8), || {
                cx.simulate_event(ScrollWheelEvent {
                    position: ledger.center(),
                    delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
                    modifiers: Modifiers::default(),
                    touch_phase: if i == 0 {
                        TouchPhase::Started
                    } else {
                        TouchPhase::Moved
                    },
                    wheel: true,
                    ..Default::default()
                });
                cx.update(|window, cx| window.draw(cx).clear());
            })
        };
        retained[0] = current().retained;
        peak_at[1] = current().peak;
        counts::start();
        let started = gpui::Instant::now();
        for i in 0..6 {
            wheel(cx, 36.0, i);
        }
        wheel_us = started.elapsed().as_micros();
        wheel_counts = counts::take();
        retained[1] = current().retained;
        peak_at[2] = current().peak;
        counts::start();
        for (i, batch) in extra.chunks(2).enumerate() {
            for event in batch {
                feed.receive(event);
            }
            view.update(cx, |view, cx| view.update_input(input(&feed, &t), cx));
            gpui::at_test_frame(at + Duration::from_millis(140 + i as u64 * 8), || {
                cx.update(|window, cx| window.draw(cx).clear())
            });
        }
        change_counts = counts::take();
        peak_at[3] = current().peak;
        counts::start();
        for i in 0..4 {
            gpui::at_test_frame(at + Duration::from_millis(180 + i * 8), || {
                cx.simulate_mouse_move(
                    point(chart.left() + px(80.0 + i as f32 * 9.0), chart.center().y),
                    None,
                    Modifiers::default(),
                );
                cx.update(|window, cx| window.draw(cx).clear());
            });
        }
        chart_counts = counts::take();
        peak_at[4] = current().peak;
        wheel(cx, -(events as f32) * 64.0, 32);
        retained[2] = current().retained;
        drop(extra);
        drop(feed);
        view.update(cx, |view, cx| {
            view.update_input(TrajectoryViewInput::default(), cx)
        });
        cx.run_until_parked();
        retained[3] = current().retained;
    });
    eprintln!(
        "trajectory {events} events: wheel/6 {wheel_counts:?} {wheel_us}us; arrivals/4 {change_counts:?}; chart hover/4 {chart_counts:?}; retained={retained:?}; cumulative peak by feed/open/wheel/arrivals/hover={peak_at:?}; peak_bytes={}",
        bytes.peak
    );
    assert!(wheel_counts.ledger_built > 0 && wheel_counts.ledger_in_clip > 0);
    assert!(change_counts.ledger_built > 0 && chart_counts.chart_spans_painted > 0);
    assert_eq!(wheel_counts.chart_inputs, 0, "scrolling the ledger cannot rederive the same chart");
    assert_eq!(chart_counts.chart_inputs, 0, "chart hover only changes a marker");
    assert!(change_counts.chart_inputs > 0, "real arrivals still update chart geometry");
}

#[gpui::test]
fn trajectory_ledger_and_timeline_small_history(cx: &mut TestAppContext) {
    run(cx, 98);
}

#[gpui::test]
#[ignore = "heavy trajectory baseline; run explicitly"]
fn trajectory_ledger_and_timeline_5000_events(cx: &mut TestAppContext) {
    run(cx, 5_000);
}

/// Every event of a turn names the turn. If each had a copy of it, the work
/// would grow with the square of the steps, and the click on the tab would hang.
#[gpui::test]
fn a_turn_with_twice_the_steps_takes_twice_the_work(_: &mut TestAppContext) {
    let peak = |steps: usize| {
        let mut feed = Feed::default();
        assert!(feed.receive(&json!({"type": "snapshot", "records": log(2 + steps * 4)})));
        measured(|| drop(feed.snapshot())).peak
    };
    let (one, two) = (peak(150), peak(300));
    assert!(two * 10 < one * 25, "{one} B for 150 steps, {two} B for 300");
}

#[derive(Default)]
struct ReleasePage(Option<gpui::AnyView>);

impl gpui::Render for ReleasePage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().flex_col().child(
            div().flex_1().min_h_0().children(self.0.iter().cloned()),
        )
    }
}

/// Mount and unmount the production view in a keyless window. The synthetic
/// producer lives outside the measured allocations; no Host follow is opened.
fn close_cycles<V: gpui::Render>(
    cx: &mut TestAppContext,
    label: &str,
    selector: &'static str,
    create: impl Fn(&mut Context<ReleasePage>) -> Entity<V>,
) {
    const ROUNDS: usize = 20;
    let (root, cx) = cx.add_window_view(|_, _| ReleasePage::default());
    cx.simulate_resize(size(px(1100.0), px(760.0)));
    let picture = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| window.draw(cx).clear());
        cx.run_until_parked();
    };
    let cycle = |cx: &mut gpui::VisualTestContext| {
        let released = root.update(cx, |root, cx| {
            let child = create(cx);
            let released = child.downgrade();
            root.0 = Some(child.into());
            cx.notify();
            released
        });
        picture(cx);
        assert!(cx.debug_bounds(selector).is_some(), "{label} was not mounted");
        root.update(cx, |root, cx| {
            root.0 = None;
            cx.notify();
        });
        picture(cx);
        assert!(released.upgrade().is_none(), "closed {label} still has a strong owner");
    };
    cycle(cx);
    let mut closed = [0; ROUNDS];
    let mem = measured(|| {
        for bytes in &mut closed {
            cycle(cx);
            *bytes = current().retained;
        }
    });
    eprintln!("{label}: retained after the last close {} B, peak {} B", closed[ROUNDS - 1], mem.peak);
    assert!(closed[ROUNDS - 1] <= closed[0] + 1024, "{label} keeps more with each close: {closed:?}");
}

struct EmptyPage;

impl gpui::Render for EmptyPage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().debug_selector(|| "empty-page".to_owned()).size_full().child("Nothing here")
    }
}

#[gpui::test]
fn an_empty_page_leaves_nothing_behind(cx: &mut TestAppContext) {
    dsh_setup(cx);
    close_cycles(cx, "Empty page", "empty-page", |cx| cx.new(|_| EmptyPage));
}

fn dsh_setup(cx: &mut TestAppContext) {
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
}

#[gpui::test]
fn a_closed_trajectory_leaves_nothing_behind(cx: &mut TestAppContext) {
    dsh_setup(cx);
    let t = cx.update(|cx| Translator::new(locale_of(cx)));
    let source = {
        let mut feed = Feed::default();
        assert!(feed.receive(&json!({"type":"snapshot","records":log(640)})));
        input(&feed, &t)
    };
    close_cycles(cx, "Trajectory (640 events)", "trajectory-table-scroll", |cx| {
        let toolbar = cx.new(|cx| TrajectoryToolbarView::new(TrajectoryView::idle_toolbar(t.clone()), cx));
        let timeline = cx.new(|cx| TrajectoryTimelineView::new(t.clone(), cx));
        let table = cx.new(|cx| TrajectoryTable::new(locale_of(cx), cx));
        cx.new(|cx| {
            let mut view = TrajectoryView::new(t.clone(), toolbar, timeline, table, cx);
            view.update_input(source.clone(), cx);
            view
        })
    });
}

#[gpui::test]
fn a_closed_timeline_leaves_nothing_behind(cx: &mut TestAppContext) {
    use dsh_experimental_timeline::units::u053b::records::TimelineView;
    use dsh_experimental_timeline::units::u057b::{panel::TimelinePanelView, task_actions::PlaybackState};

    dsh_setup(cx);
    let tasks: Vec<_> = (0..203).map(|ix| json!({"id":format!("task-{ix}"),"parent":null,
        "title":format!("Synthetic task {ix}"),"status":"pending","done":[0,1],"timeShare":1,
        "remaining":null,"mode":"serial","note":"Review synthetic progress. ".repeat(20),
        "createdAt":0,"updatedAt":0})).collect();
    let data: TimelineView = serde_json::from_value(json!({"trees":[{"id":"plan","title":"Synthetic plan",
        "description":"","tasks":tasks,"createdAt":0}],"annotations":[],"activeTreeId":"plan","reports":[],"error":null})).unwrap();
    close_cycles(cx, "Timeline (203 tasks)", "timeline-row-task-0", |cx| {
        cx.new(|cx| {
            let playback = PlaybackState { annotations: Default::default(), trees: data.trees.clone().into(), now: 60_000.0 };
            let mut panel = TimelinePanelView::new("timeline-fixture", playback, "en", cx);
            panel.view = Some(Rc::new(data.clone()));
            panel.sidebar_expanded_visible = true;
            panel
        })
    });
}
