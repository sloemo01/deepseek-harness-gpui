use super::*;
use crate::stack_segment::measurement::{Bytes, measured};

thread_local! {
    static PHASES: std::cell::Cell<Option<(gpui::Instant, [u128; 3])>> = const { std::cell::Cell::new(None) };
    static REMEASURE: std::cell::Cell<Option<[usize; 2]>> = const { std::cell::Cell::new(None) };
}

pub(super) fn note_phase(phase: usize) {
    if let Some((at, mut sample)) = PHASES.get() {
        sample[phase] = at.elapsed().as_micros();
        PHASES.set(Some((gpui::Instant::now(), sample)));
    }
}

pub(super) fn note_remeasure(rows: usize) {
    if let Some([runs, changed]) = REMEASURE.get() {
        REMEASURE.set(Some([runs + 1, changed + rows]));
    }
}

#[test]
fn contiguous_dirty_rows_share_a_remeasure_without_crossing_a_gap() {
    assert!(changed_runs(std::iter::empty()).next().is_none());
    let dirty = [0, 1, 2, 4, 6, 7, 10];
    let runs: Vec<_> = changed_runs(dirty.into_iter()).collect();
    assert_eq!(runs, [0..3, 4..5, 6..8, 10..11]);
    assert_eq!(runs.into_iter().flatten().collect::<Vec<_>>(), dirty);
}

fn record(seq: usize, kind: &str, data: Value, append: bool) -> Value {
    let mut event = json!({"type": kind, "seq": seq, "time": 1_000 + seq, "data": data});
    if append {
        event["surfaceOp"] = json!("append");
    }
    event
}

fn text(message: String) -> Value {
    json!([{"type": "text", "text": message}])
}

/// Hold the live work constant, including the tool reply the next step adds.
fn history(event_count: usize, paged: bool) -> (Turn, Vec<Value>) {
    assert!(event_count >= 8 && (event_count - 4) % 4 == 0);
    let finished = (event_count - 4) / 4;
    let mut chat = Turn::new();
    chat.session = Some("derive-fixture".into());
    chat.wait_for_end = true;
    if paged {
        // Paging older history gives it room beside the default latest window.
        // Keep that space in this fixture without changing the product budget.
        chat.transcript.budget.max_rows += event_count;
    }
    let mut seq = 0;
    let mut event = |kind, data, append| {
        let at = seq;
        seq += 1;
        record(at, kind, data, append)
    };
    for turn in 1..=finished + 1 {
        chat.fold_open_record(event("turn/start", json!({"turn": turn}), false));
        chat.fold_open_record(event(
            "user/message",
            json!({"id": format!("user-{turn}"), "role": "user", "source": {"kind": "user"},
                "content": text(format!("Synthetic question {turn}"))}),
            true,
        ));
        if turn > finished {
            break;
        }
        if turn == 1 {
            chat.fold_open_record(event("step/start", json!({"turn": turn, "step": 1}), false));
        }
        chat.fold_open_record(event(
            "assistant/message",
            json!({"turn": turn, "step": 1, "stream": [], "message": {
                "id": format!("answer-{turn}"), "role": "assistant",
                "source": {"kind": "model", "provider": "fixture", "model": "fixture"},
                "content": text(format!("Synthetic answer {turn}"))}}),
            true,
        ));
        if turn == 1 {
            chat.fold_open_record(event("step/end", json!({"turn": turn, "step": 1}), false));
        }
        chat.fold_open_record(event(
            "turn/end",
            json!({"turn": turn, "reason": {"kind": "completed"}}),
            false,
        ));
    }
    assert_eq!(chat.events.len(), event_count);
    chat.derive_rows(Change::Placed);
    let turn = finished + 1;
    let incoming = vec![
        event("step/start", json!({"turn": turn, "step": 1}), false),
        event(
            "assistant/message",
            json!({"turn": turn, "step": 1, "stream": [], "message": {
                "id": "fixture-live", "role": "assistant",
                "source": {"kind": "model", "provider": "fixture", "model": "fixture"},
                "content": [{"type": "tool-call", "id": "fixture-read", "name": "read",
                    "arguments": "{\"path\":\"fixture.txt\"}"}]}}),
            true,
        ),
        event(
            "tool/call",
            json!({"turn": turn, "step": 1, "callId": "fixture-read", "name": "read"}),
            false,
        ),
        event(
            "tool/result",
            json!({"turn": turn, "step": 1, "message": {"id": "fixture-result", "role": "tool",
                "source": {"kind": "tool", "callId": "fixture-read"},
                "content": text("Synthetic result".into())}}),
            true,
        ),
        event("step/end", json!({"turn": turn, "step": 1}), false),
    ];
    (chat, incoming)
}

fn ingest(chat: &mut Turn, event: Value) {
    chat.fold_record(&event);
    let frame = serde_json::from_value(json!({"type": "event", "event": event})).unwrap();
    chat.transcript.apply_frame(frame);
    chat.streamed = true;
}

#[test]
fn rederiving_unchanged_rows_keeps_their_text_storage() {
    let (mut chat, _) = history(24, false);
    let before = chat.lines.borrow().clone();
    chat.derive_rows(Change::Arrived);
    let after = chat.lines.borrow();
    assert!(before.as_slice() == after.as_slice());
    let mut checked = 0;
    for (left, right) in before.iter().zip(after.iter()) {
        if let (ChatLine::Assistant { text: left, .. }, ChatLine::Assistant { text: right, .. }) =
            (left, right)
        {
            assert_eq!(left.as_ptr(), right.as_ptr());
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn projection_clipping_remeasures_shifted_rows_as_one_run() {
    let (mut chat, incoming) = history(2_500, false);
    for event in incoming {
        ingest(&mut chat, event);
    }
    REMEASURE.set(Some([0; 2]));
    chat.derive_rows(Change::Arrived);
    let [runs, rows] = REMEASURE.take().unwrap();
    assert!(chat.transcript.dropped() && rows > 1_000);
    assert_eq!(runs, 1);
}

#[test]
#[ignore = "history-size measurement harness; run explicitly"]
fn arriving_step_derivation_cost_by_loaded_history_size() {
    const REPEATS: usize = 5;
    for (events, paged) in [
        (500, false),
        (5_000, false),
        (15_000, false),
        (5_000, true),
        (15_000, true),
    ] {
        let mut ingest_us = [0; REPEATS];
        let mut derive_us = [0; REPEATS];
        let mut phases = [[0; REPEATS]; 3];
        let mut sampled = Bytes::default();
        let mut source_rows = 0;
        let mut lines = 0;
        let mut invalidated = [0; 2];
        let mut retained = [0; 2];
        for repeat in 0..REPEATS {
            let mut fixture = None;
            let opened = measured(|| fixture = Some(history(events, paged)));
            let (mut chat, incoming) = fixture.unwrap();
            let at = gpui::Instant::now();
            let received = measured(|| {
                for event in incoming {
                    ingest(&mut chat, event);
                }
            });
            ingest_us[repeat] = at.elapsed().as_micros();
            assert_eq!(chat.events.len(), events + 5);
            PHASES.set(Some((gpui::Instant::now(), [0; 3])));
            REMEASURE.set(Some([0; 2]));
            let bytes = measured(|| chat.derive_rows(Change::Arrived));
            invalidated = REMEASURE.take().unwrap();
            for (phase, micros) in PHASES.take().unwrap().1.into_iter().enumerate() {
                phases[phase][repeat] = micros;
            }
            derive_us[repeat] = chat.derived.unwrap().1.as_micros();
            sampled.peak = sampled.peak.max(bytes.peak);
            if repeat == 0 {
                sampled.retained = bytes.retained;
                retained = [
                    opened.retained,
                    opened.retained + received.retained + bytes.retained,
                ];
            }
            source_rows = chat.transcript.rows.len();
            lines = chat.lines.borrow().len();
            assert!(
                chat.lines
                    .borrow()
                    .iter()
                    .any(|line| matches!(line, ChatLine::Live { .. }))
            );
        }
        ingest_us.sort();
        derive_us.sort();
        let phase_medians = phases.map(|mut s| {
            s.sort();
            s[REPEATS / 2]
        });
        if paged {
            assert!(source_rows >= events - 2);
        }
        if !paged && events >= 5_000 {
            assert!(invalidated[1] > 1_000 && invalidated[0] < invalidated[1] / 4);
        }
        let window = if paged { "paged" } else { "default" };
        eprintln!(
            "derive history {window} {events} events / {source_rows} transcript rows / {lines} lines: ingest_us={ingest_us:?} derive_us={derive_us:?} derive phases (lines, post, list) median_us={phase_medians:?} remeasure [runs, rows]={invalidated:?} derive_peak_bytes={} first_retained_delta={} first_retained_open_and_after={retained:?}",
            sampled.peak, sampled.retained
        );
    }
}
