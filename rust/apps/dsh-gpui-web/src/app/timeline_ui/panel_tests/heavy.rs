use super::*;
use crate::stack_segment::measurement::{current, measured};
use dsh_experimental_timeline::units::u057a::{
    TimelineProjection, TimelineSessionEvent, TimelineSessionHeader,
};
use dsh_experimental_timeline::units::u057b::measurement as counts;
use std::rc::Rc;

const START: f64 = 1_800_000_000_000.0;
const INTERVAL: f64 = 900_000.0;

fn projected(tasks: usize, reports: usize, events: usize) -> TimelineView {
    let mut view = plan(tasks);
    for ix in 0..reports {
        let start = START + ix as f64 * INTERVAL;
        view.reports.push(serde_json::from_value(json!({
            "id": format!("fixture-report-{ix}"), "level": 0, "start": start, "end": start + INTERVAL,
            "policy": "scheduled", "children": [], "source": "model", "toolCount": 5,
            "covered": ix + 1, "contextSeq": ix + 1, "summary": {"progress": ["Synthetic completed work"]},
        })).unwrap());
    }
    let projection = TimelineProjection;
    let mut state = projection.init(
        &TimelineSessionHeader {
            id: "fixture".into(),
            created_at: START,
            is_seeded: false,
        },
        0,
    );
    state.view = serde_json::from_value(serde_json::to_value(&view).unwrap()).unwrap();
    for seq in 1..=events as u64 {
        let time = START + seq as f64 * 1_000.0;
        let event = match seq % 5 {
            1 => TimelineSessionEvent::TurnStart { seq, time },
            3 => TimelineSessionEvent::ToolCall { seq },
            0 => TimelineSessionEvent::TurnEnd { seq, time },
            _ => TimelineSessionEvent::Other { seq },
        };
        state = projection.apply(&state, &event);
    }
    assert_eq!(state.tool_count, (events / 5) as u64);
    let projected =
        serde_json::from_value(serde_json::to_value(projection.wire_view(&state)).unwrap())
            .unwrap();
    assert_eq!(
        view, projected,
        "ordinary conversation events do not generate one Timeline row each"
    );
    projected
}

fn run(cx: &mut TestAppContext, events: usize, tasks: usize, reports: usize) {
    setup(cx);
    let view = projected(tasks, reports, events);
    let (panel, cx) = cx.add_window_view(|_, cx| panel(TimelineView::default(), cx));
    cx.simulate_resize(size(px(460.0), px(700.0)));
    cx.run_until_parked();
    let mut samples = [counts::Counts::default(); 4];
    let mut retained = [0; 4];
    let at = gpui::Instant::now();
    let picture = |cx: &mut VisualTestContext| cx.update(|window, cx| window.draw(cx).clear());
    let wheel = |cx: &mut VisualTestContext, position, dy| {
        cx.simulate_event(ScrollWheelEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
            wheel: true,
            touch_phase: gpui::TouchPhase::Moved,
            ..Default::default()
        });
        picture(cx);
    };
    let mem = measured(|| {
        panel.update(cx, |panel, cx| {
            panel.playback.now = START + (reports + 1) as f64 * INTERVAL;
            panel.playback.trees = view.trees.clone().into();
            panel.view = Some(Rc::new(view));
            cx.notify();
        });
        cx.run_until_parked();
        retained[0] = current().retained;
        let before = seen(cx, "timeline-row-more-0").top();
        counts::start();
        for ix in 0..4 {
            gpui::at_test_frame(at + std::time::Duration::from_millis(20 + 8 * ix), || {
                wheel(cx, point(px(180.0), px(300.0)), -24.0);
            });
        }
        samples[0] = counts::take();
        assert!(
            seen(cx, "timeline-row-more-0").top() < before,
            "task list moves"
        );
        retained[1] = current().retained;
        counts::start();
        gpui::at_test_frame(at + std::time::Duration::from_millis(80), || {
            panel.update(cx, |panel, cx| {
                panel.running = true;
                cx.notify();
            });
            picture(cx);
        });
        samples[1] = counts::take();
        counts::start();
        panel.update(cx, |panel, cx| {
            panel.state.tab = TimelineTab::Timeline;
            cx.notify();
        });
        cx.run_until_parked();
        picture(cx);
        samples[2] = counts::take();
        let report_box = seen(cx, "timeline-report-scroll");
        counts::start();
        for ix in 0..4 {
            gpui::at_test_frame(at + std::time::Duration::from_millis(120 + 8 * ix), || {
                wheel(cx, report_box.center(), -36.0);
            });
        }
        samples[3] = counts::take();
        retained[2] = current().retained;
        panel.update(cx, |panel, cx| {
            panel.view = None;
            panel.playback.trees = Default::default();
            cx.notify();
        });
        picture(cx);
        retained[3] = current().retained;
    });
    eprintln!(
        "Timeline {events} conversation events; {tasks} additional tasks, {reports} reports: tasks wheel/4 {:?}, running {:?}, reports open {:?}, reports wheel/4 {:?}, retained={retained:?} peak={}",
        samples[0], samples[1], samples[2], samples[3], mem.peak
    );
    assert!(samples[0].tasks_painted > 0 && samples[0].tasks_in_clip > 0);
    assert!(samples[2].reports_built > 0 && samples[2].reports_in_clip > 0);
}

#[gpui::test]
fn timeline_panel_counts_a_small_chat(cx: &mut TestAppContext) {
    run(cx, 100, 20, 5);
}

#[gpui::test]
#[ignore = "heavy Timeline panel baseline; run explicitly"]
fn timeline_panel_counts_a_5000_event_chat(cx: &mut TestAppContext) {
    run(cx, 5_000, 200, 80);
}
