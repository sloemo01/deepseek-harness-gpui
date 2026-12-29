use dsh_client_ui_core::conversation::browser::SessionWireEvent;
use gpui::TestAppContext;
use serde_json::json;

use super::{CHAT_HISTORY_BYTES, FRAME_TRIM_BYTES, Turn};
use crate::stack_segment::measurement::measured;

fn work_turn(steps: usize, bytes: usize) -> Turn {
    let mut turn = Turn::new();
    let mut seq = 0;
    let mut push = |kind, data, op| {
        let raw = json!({"type":kind,"seq":seq,"time":1000+seq,"surfaceOp":op,"data":data});
        seq += 1;
        turn.fold_record(&raw);
        let event: SessionWireEvent = serde_json::from_value(raw).unwrap();
        turn.transcript.append_event(&event);
    };
    push("turn/start", json!({"turn":1}), "neutral");
    push(
        "user/message",
        json!({"role":"user","source":{"kind":"user"},
        "content":[{"type":"text","text":"Review the generated notes"}]}),
        "append",
    );
    let output = "a sample line with text and a quote: \".\"\n".repeat(bytes / 36 + 1);
    for step in 1..=steps {
        let id = format!("read-{step}");
        push("step/start", json!({"turn":1,"step":step}), "neutral");
        push(
            "assistant/message",
            json!({"turn":1,"step":step,"message":{"role":"assistant",
            "source":{"kind":"model","provider":"fixture","model":"fixture"},"content":[{
                "type":"tool-call","id":id,"name":"read","arguments":"{\"path\":\"notes.txt\"}"}]}}),
            "append",
        );
        push(
            "tool/result",
            json!({"turn":1,"step":step,"message":{"role":"tool","source":{"kind":"tool","callId":id},
            "content":[{"type":"text","text":output}]}}),
            "append",
        );
        push("step/end", json!({"turn":1,"step":step}), "neutral");
    }
    turn
}

#[gpui::test]
fn a_large_closed_work_group_separates_derivation_and_journal_trim(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En);
        for steps in [600, 2_000] {
            for bytes in [80, 60_000] {
                let (full, elapsed, reference_bytes, reference_trimmed) = {
                    let mut reference = work_turn(steps, bytes);
                    reference.sync_lines();
                    let start = gpui::Instant::now();
                    let full = measured(|| assert!(!reference.trim_history_up_to(usize::MAX, cx)));
                    (full, start.elapsed(), reference.history_bytes,
                        reference.events.iter().filter(|entry| entry.replay.is_some()).count())
                };
                let mut turn = work_turn(steps, bytes);
                let before = turn.history_bytes;
                let start = gpui::Instant::now();
                turn.sync_lines();
                let derive = start.elapsed();
                let mut slices = 0;
                let mut most = std::time::Duration::ZERO;
                let mut most_removed = 0;
                let sample = measured(|| loop {
                    let bytes_left = turn.history_bytes;
                    let start = gpui::Instant::now();
                    let more = turn.trim_history(cx);
                    most = most.max(start.elapsed());
                    most_removed = most_removed.max(bytes_left - turn.history_bytes);
                    slices += 1;
                    if !more {
                        break;
                    }
                });
                let kept = turn.history_bytes;
                let lines = turn.lines.borrow().len();
                let compacted = turn.events.iter().filter(|entry| entry.replay.is_some()).count();
                eprintln!("{steps} steps, content {bytes}: {lines} lines, derive {derive:?}, unbounded trim {elapsed:?}, {slices} slices up to {most:?}/{most_removed} bytes; {compacted} results trimmed; journal {before}->{kept}; retained unbounded/sliced {}/{}, peak {}/{}", full.retained, sample.retained, full.peak, sample.peak);
                assert!(turn.activity.is_running() && lines >= 2);
                assert_eq!(turn.activity.settled_calls().count(), steps);
                assert_eq!(compacted > 0, bytes > 100);
                assert!(kept <= CHAT_HISTORY_BYTES);
                assert_eq!(kept, reference_bytes, "batching reaches the same bytes");
                assert_eq!(compacted, reference_trimmed);
                assert_eq!(sample.retained, full.retained);
                assert!(most_removed <= FRAME_TRIM_BYTES, "no slice drains the whole backlog");
            }
        }
    });
}
