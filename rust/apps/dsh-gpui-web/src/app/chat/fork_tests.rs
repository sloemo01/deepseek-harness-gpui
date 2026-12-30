//! Where the fork button of a turn's last reply works.

use std::collections::{HashMap, HashSet};

use dsh_client_ui_core::conversation::browser::TranscriptProjection;
use serde_json::{Value, json};

use super::*;

/// The point each actions row of the chat forks at, `None` where the button is
/// grey. Events are numbered from 1.
fn fork_points(events: &[(&str, Value)]) -> Vec<Option<u64>> {
    let mut activity = Activity::default();
    let records: Vec<_> = (1..)
        .zip(events)
        .map(|(seq, (kind, data))| {
            let time = 1_000 * seq;
            let event = json!({"type": kind, "seq": seq, "time": time, "data": data, "surfaceOp": "append"});
            activity.apply(&event);
            json!({"type": "event", "seq": seq, "time": time, "event": event})
        })
        .collect();
    let frame = json!({"type": "snapshot", "cursor": records.len(), "hasMore": false,
        "records": records, "projections": {}});
    let mut transcript = TranscriptProjection::default();
    transcript.apply_frame(serde_json::from_value(frame).unwrap());
    let (lines, _, _) = derive_lines(
        &transcript.rows,
        &HashSet::new(),
        &HashMap::new(),
        &activity,
        false,
        &[],
        ChatPrefs::default(),
        None,
        &Default::default(),
        None,
        &[],
        ProjectionHead::read(&transcript, &activity),
        None,
    );
    lines
        .iter()
        .filter_map(|line| match line {
            ChatLine::Actions { seq, .. } => Some(seq.map(|seq| seq as u64)),
            _ => None,
        })
        .collect()
}

/// A turn with a reply, then `rest`, closed by the reason `end`.
fn turn(rest: &[(&'static str, Value)], end: Value) -> Vec<(&'static str, Value)> {
    let mut events = vec![
        ("turn/start", json!({"turn": 1})),
        (
            "user/message",
            json!({"id": "u", "role": "user", "content": [{"type": "text", "text": "go"}],
            "source": {"kind": "user"}}),
        ),
        ("step/start", json!({"turn": 1, "step": 1})),
        (
            "assistant/message",
            json!({"turn": 1, "step": 1, "message": {
            "source": {"provider": "p", "model": "m"}, "content": [{"type": "text", "text": "on it"}]}}),
        ),
        ("step/end", json!({"turn": 1, "step": 1})),
    ];
    events.extend(rest.iter().cloned());
    events.push(("turn/end", json!({"turn": 1, "reason": end})));
    events
}

#[test]
fn a_finished_stopped_or_failed_turn_forks_at_its_end() {
    let tool = [(
        "tool/call",
        json!({"turn": 1, "step": 1, "callId": "c", "name": "bash", "arguments": "{}"}),
    )];
    for end in [
        json!({"kind": "completed"}),
        json!({"kind": "aborted"}),
        json!({"kind": "max-tokens"}),
        json!({"kind": "error", "error": {"message": "model gave up"}}),
    ] {
        for rest in [&[][..], &tool[..]] {
            let events = turn(rest, end.clone());
            assert_eq!(
                fork_points(&events),
                [Some(events.len() as u64)],
                "{end} after {} more",
                rest.len()
            );
        }
    }
}

#[test]
fn a_turn_the_app_was_closed_in_cannot_be_forked() {
    let events = turn(&[], json!({"kind": "interrupted"}));
    assert_eq!(fork_points(&events), [None]);
}
