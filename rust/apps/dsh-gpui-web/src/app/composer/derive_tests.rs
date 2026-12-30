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
    history_with_tool(event_count, paged, false)
}

fn history_with_tool(event_count: usize, paged: bool, old_tool: bool) -> (Turn, Vec<Value>) {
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
        let mut content = text(format!("Synthetic answer {turn}"));
        if turn == 1 && old_tool {
            content.as_array_mut().unwrap().insert(
                0,
                json!({
                    "type": "tool-call", "id": "historical-tool", "name": "read", "arguments": "{}",
                }),
            );
        }
        chat.fold_open_record(event(
            "assistant/message",
            json!({"turn": turn, "step": 1, "stream": [], "message": {
                "id": format!("answer-{turn}"), "role": "assistant",
                "source": {"kind": "model", "provider": "fixture", "model": "fixture"},
                "content": content}}),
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

fn update(chat: &mut Turn) -> bool {
    let local = chat.derive_streamed_rows();
    if !local {
        chat.derive_rows(Change::Arrived);
    }
    local
}

fn compare_full(chat: &Turn) {
    let left = chat.lines.borrow();
    // Derive against the same folded records: ToolCall intentionally compares
    // identity, so two separate Activity folds are not a useful line oracle.
    let echoes: Vec<_> = chat
        .echoes
        .iter()
        .filter(|echo| !echo.queued && !chat.activity.observed(&echo.request))
        .collect();
    let (mut right, turns, _) = chat::derive_lines(
        &chat.transcript.rows,
        &chat.expanded,
        &chat.feedback,
        &chat.activity,
        chat.wait_for_end,
        &[],
        chat.prefs,
        chat.session.as_deref(),
        &chat.presented,
        chat.projections.borrow().action_cards.as_deref(),
        &echoes,
        chat::ProjectionHead::read(&chat.transcript, &chat.activity),
        None,
    );
    chat.moving_rows.seat_retiring_programs(&mut right);
    assert_eq!(left.len(), right.len());
    for (ix, (line, expected)) in left.iter().zip(right.iter()).enumerate() {
        assert!(
            line == expected,
            "different chat line at {ix}, {:?} vs {:?}",
            line.key(),
            expected.key()
        );
    }
    assert_eq!(chat.loaded_turns, turns);
    assert_eq!(
        chat.loaded_messages,
        super::super::turn_rail::loaded_messages(&chat.transcript.rows, &right, &chat.activity)
    );
}

struct SelectionFixture(gpui::TextSelection);

impl gpui::Render for SelectionFixture {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        self.0.begin_frame(gpui::rgb(0xaaccff).into());
        gpui::div()
            .flex()
            .flex_col()
            .child(gpui::selectable_row(
                &self.0,
                2,
                gpui::div().h(px(28.0)).child("Earlier answer"),
            ))
            .child(gpui::selectable_row(
                &self.0,
                4,
                gpui::div().h(px(28.0)).child("Active prompt"),
            ))
    }
}

#[gpui::test]
fn selection_across_the_cut_keeps_the_prefix_and_follows_tail_insertion(
    cx: &mut gpui::TestAppContext,
) {
    let selection = gpui::TextSelection::default();
    let (_, cx) = cx.add_window_view(|_, _| SelectionFixture(selection.clone()));
    cx.update(|window, cx| window.draw(cx).clear());
    selection.press(gpui::point(px(0.0), px(8.0)), 1, false);
    selection.press(gpui::point(px(140.0), px(36.0)), 1, true);
    selection.release();
    assert_eq!(selection.held_rows(), Some((2, 4)));
    let before = [ChatLine::Inherited {
        key: "selected".into(),
    }];
    let after = [
        ChatLine::Inherited {
            key: "inserted".into(),
        },
        before[0].clone(),
    ];
    keep_selection(&selection, &before, &after, 4);
    assert_eq!(selection.held_rows(), Some((2, 5)));
    keep_selection(&selection, &after, &after[..1], 4);
    assert_eq!(selection.held_rows(), None);
}

#[test]
fn ordinary_arrivals_replace_only_the_active_turn_and_match_full_derivation() {
    let (mut chat, incoming) = history(500, false);
    assert!(
        chat.derive_tail.is_some(),
        "the last prompt starts a separate group after a finished turn"
    );
    for event in incoming {
        let kind = event["type"].as_str().unwrap().to_owned();
        ingest(&mut chat, event);
        assert!(
            update(&mut chat),
            "{kind} can rederive only the active turn"
        );
        compare_full(&chat);
    }
    let seq = chat.events.len();
    let turn = chat.derive_tail.unwrap().turn;
    for (kind, data) in [
        ("workspace-root/change", json!({"path": "/fixture"})),
        (
            "turn/end",
            json!({"turn": turn, "reason": {"kind": "completed"}}),
        ),
    ]
    .into_iter()
    {
        let event = record(seq + usize::from(kind == "turn/end"), kind, data, false);
        ingest(&mut chat, event);
        if kind == "turn/end" {
            chat.wait_for_end = false;
        }
        assert!(!update(&mut chat), "{kind} uses the full derivation");
        compare_full(&chat);
    }
}

#[test]
fn live_chunks_coalesce_and_a_mixed_batch_keeps_the_full_fallback() {
    let (mut chat, incoming) = history_with_tool(64, false, true);
    for chunk in [
        json!({"type": "text-delta", "text": "A partial "}),
        json!({"type": "text-delta", "text": "reply"}),
        json!({"type": "reasoning-delta", "index": 1, "text": "Thinking"}),
    ] {
        chat.transcript
            .apply_frame(SessionFollowFrame::AssistantStream {
                frame: json!({"type": "chunk", "attemptId": "fixture-attempt", "chunk": chunk}),
            });
        chat.streamed = true;
        assert!(update(&mut chat));
        compare_full(&chat);
    }
    let durable_count = chat.events.len();
    let cut = chat.derive_tail.unwrap();
    let before = chat.lines.borrow().as_ptr();
    for event in incoming.iter().cloned() {
        ingest(&mut chat, event);
    }
    assert_eq!(
        chat.lines.borrow().as_ptr(),
        before,
        "receiving a burst does not derive the rows"
    );
    assert_eq!(chat.events.len(), durable_count + incoming.len());
    assert!(update(&mut chat));
    compare_full(&chat);

    let seq = chat.events.len();
    let late_result = record(
        seq,
        "tool/result",
        json!({"turn": cut.turn, "step": 2, "message": {
            "id": "late-result", "role": "tool", "source": {"kind": "tool", "callId": "historical-tool"},
            "content": text("A delayed result for the first turn".into()),
        }}),
        true,
    );
    let old_call = |chat: &Turn| {
        chat.activity
            .steps(1)
            .iter()
            .filter_map(|step| step.call.as_ref())
            .find(|call| call.call_id() == "historical-tool")
            .unwrap()
            .clone()
    };
    let previous = old_call(&chat);
    ingest(&mut chat, late_result);
    ingest(
        &mut chat,
        record(
            seq + 1,
            "step/start",
            json!({"turn": cut.turn, "step": 2}),
            false,
        ),
    );
    assert_ne!(
        old_call(&chat),
        previous,
        "the late result did change the older call"
    );
    assert!(
        !update(&mut chat),
        "a later local record does not hide a prefix-changing result"
    );
    compare_full(&chat);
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
    // A block leaves headroom; place this batch at the next clip boundary.
    chat.transcript.budget.max_rows = chat.transcript.rows.len();
    let prior_drop = chat.transcript.dropped_rows();
    for event in incoming {
        ingest(&mut chat, event);
    }
    REMEASURE.set(Some([0; 2]));
    assert!(
        !update(&mut chat),
        "dropping prefix rows invalidates the cut"
    );
    let [runs, rows] = REMEASURE.take().unwrap();
    assert!(chat.transcript.dropped_rows() > prior_drop && rows > 1_000);
    assert_eq!(runs, 1);
    compare_full(&chat);
}

#[test]
#[ignore = "history-size measurement harness; run explicitly"]
fn arriving_step_derivation_cost_by_loaded_history_size() {
    const REPEATS: usize = 5;
    for (events, paged, at_cut) in [
        (500, false, false),
        (5_000, false, false),
        (15_000, false, false),
        (5_000, true, false),
        (15_000, true, false),
        (5_000, false, true),
        (15_000, false, true),
    ] {
        let mut ingest_us = [0; REPEATS];
        let mut derive_us = [0; REPEATS];
        let mut phases = [[0; REPEATS]; 3];
        let mut sampled = Bytes::default();
        let mut source_rows = 0;
        let mut lines = 0;
        let mut invalidated = [0; 2];
        let mut retained = [0; 2];
        let mut crossed_cut = false;
        for repeat in 0..REPEATS {
            let mut fixture = None;
            let opened = measured(|| fixture = Some(history(events, paged)));
            let (mut chat, incoming) = fixture.unwrap();
            if at_cut {
                chat.transcript.budget.max_rows = chat.transcript.rows.len();
            }
            let prior_drop = chat.transcript.dropped_rows();
            let at = gpui::Instant::now();
            let received = measured(|| {
                for event in incoming {
                    ingest(&mut chat, event);
                }
            });
            ingest_us[repeat] = at.elapsed().as_micros();
            crossed_cut = chat.transcript.dropped_rows() > prior_drop;
            assert!(!at_cut || crossed_cut);
            assert_eq!(chat.events.len(), events + 5);
            PHASES.set(Some((gpui::Instant::now(), [0; 3])));
            REMEASURE.set(Some([0; 2]));
            let bytes = measured(|| {
                update(&mut chat);
            });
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
        if crossed_cut && events >= 5_000 {
            assert!(invalidated[1] > 1_000 && invalidated[0] < invalidated[1] / 4);
        }
        let window = if paged { "paged" } else if crossed_cut { "default clip boundary" } else { "default" };
        eprintln!(
            "derive history {window} {events} events / {source_rows} transcript rows / {lines} lines: ingest_us={ingest_us:?} derive_us={derive_us:?} derive phases (lines, post, list) median_us={phase_medians:?} remeasure [runs, rows]={invalidated:?} derive_peak_bytes={} first_retained_delta={} first_retained_open_and_after={retained:?}",
            sampled.peak, sampled.retained
        );
    }
}
