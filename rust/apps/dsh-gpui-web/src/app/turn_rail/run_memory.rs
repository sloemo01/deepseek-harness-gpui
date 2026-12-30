//! Synthetic follow stream with a single turn larger than the default projection.

use super::super::chat::ChatLine;
use super::*;
use crate::stack_segment::measurement::{current, measured};
use serde_json::json;

pub(super) fn record(seq: usize, kind: &str, data: Value) -> Value {
    let mut event = json!({"type":kind,"seq":seq,"time":3_000 + seq,"data":data});
    if matches!(kind, "user/message" | "assistant/message" | "tool/result") {
        event["surfaceOp"] = json!("append");
    }
    json!({"type":"event","event":event})
}

pub(super) fn start() -> Value {
    json!({"type":"snapshot","cursor":1,"hasMore":false,"projections":{},"records":[
        record(0, "turn/start", json!({"turn":1})),
        record(1, "user/message", json!({"id":"first","role":"user","source":{"kind":"user"},
            "content":[{"type":"text","text":"Read the sample files."}]}))
    ]})
}

pub(super) fn step(step: usize) -> [Value; 2] {
    let id = format!("call-{step}");
    let args = format!(r#"{{"file_path":"fixture/sample-{step}.txt"}}"#);
    [
        record(
            step * 2,
            "assistant/message",
            json!({"turn":1,"step":step,"stream":[],"message":{
            "id":format!("answer-{step}"),"role":"assistant","source":{"kind":"model"},"content":[
                {"type":"text","text":format!("Finished checking sample {step}.")},
                {"type":"tool-call","name":"read","id":id,"arguments":args}
            ]}}),
        ),
        record(
            step * 2 + 1,
            "tool/result",
            json!({"turn":1,"step":step,"message":{"id":format!("result-{step}"),"role":"tool",
                "toolCallId":id,"source":{"kind":"tool","callId":id},
                "content":[{"type":"text","text":"A short synthetic file."}]}}),
        ),
    ]
}

#[gpui::test]
#[ignore = "matched ten-thousand-step follow memory measurement"]
fn one_open_run_with_ten_thousand_steps(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (view, cx) = cx.add_window_view(Hero::new);
    gpui::at_test_frame(gpui::Instant::now(), || {
        view.update_in(cx, |chat, window, cx| {
            let mut derive = [0u128; 40];
            let mut retained = [(0, 0); 4];
            let mut pictures = [0; 4];
            let before = gpui::Instant::now();
            let bytes = measured(|| {
                chat.receive_session(start(), window, cx);
                for index in 1..=10_000 {
                    for event in step(index) {
                        chat.receive_session(event, window, cx);
                    }
                    if index % 50 == 0 {
                        let start = gpui::Instant::now();
                        chat.turn.sync_lines();
                        let elapsed = start.elapsed().as_micros();
                        if index > 8_000 {
                            derive[(index - 8_050) / 50] = elapsed;
                        }
                    }
                    if index % 2_500 == 0 {
                        let sample = index / 2_500 - 1;
                        let bytes = current();
                        retained[sample] = (bytes.retained, bytes.peak);
                        let lines = chat.turn.lines.borrow();
                        pictures[sample] = lines.len();
                        assert!(lines.iter().all(|line| !matches!(line,
                            ChatLine::Summary { expanded: false, members, .. } if members.capacity() != 0)));
                    }
                }
            });
            let elapsed = before.elapsed().as_millis();
            assert_eq!(chat.turn.events.len(), 20_002);
            assert!(chat.turn.running() && chat.turn.transcript.dropped());
            derive.sort_unstable();
            eprintln!(
                "10,000 steps: retained/peak {retained:?}; final retained/peak {}/{} B; lines {pictures:?}; last live {}; projected {}; history {}; derive median/p95/max {} / {} / {} us; total {elapsed} ms",
                bytes.retained, bytes.peak,
                matches!(chat.turn.lines.borrow().last(), Some(ChatLine::Live { .. })),
                chat.turn.transcript.rows.len(), chat.turn.history_bytes,
                derive[20], derive[37], derive[39],
            );
        });
    });
}
