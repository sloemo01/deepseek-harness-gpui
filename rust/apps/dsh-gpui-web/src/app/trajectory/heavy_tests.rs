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
