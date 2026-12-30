//! Waiting messages stay in view however little of the chat is loaded.

use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use super::*;

fn message(id: &str, text: &str) -> Value {
    json!({"id": id, "role": "user", "source": {"kind": "user", "rpcId": format!("rpc-{id}")},
        "content": [{"type": "text", "text": text}]})
}

fn event(seq: i64, kind: &str, data: Value) -> Value {
    json!({"type": "event", "event": {"seq": seq, "time": 1_000 + seq, "type": kind, "data": data}})
}

fn splice(seq: i64, target: &str, start: u64, removed: u64, inserted: &[Value]) -> Value {
    event(
        seq,
        "agent/inbox/spliced",
        json!({"target": target, "start": start, "removedCount": removed, "inserted": inserted}),
    )
}

/// Three messages wait for the next turn and one was steered into this one.
fn log() -> Vec<Value> {
    vec![
        event(0, "turn/start", json!({"turn": 1})),
        splice(1, "next-turn", 0, 0, &[message("a", "one")]),
        splice(2, "next-turn", 1, 0, &[message("b", "two")]),
        splice(3, "next-step", 0, 0, &[message("s", "steered")]),
        splice(4, "next-turn", 2, 0, &[message("c", "three")]),
    ]
}

fn inbox(as_of: i64, next_turn: &[(&str, &str)], next_step: &[(&str, &str)]) -> Value {
    let lane = |lane: &[(&str, &str)]| {
        lane.iter()
            .map(|(id, text)| message(id, text))
            .collect::<Vec<_>>()
    };
    json!({"asOfSeq": as_of, "values": {"inbox": {"next-turn": lane(next_turn), "next-step": lane(next_step)}}})
}

fn at_the_end() -> Value {
    inbox(
        4,
        &[("a", "one"), ("b", "two"), ("c", "three")],
        &[("s", "steered")],
    )
}

fn snapshot(records: &[Value], cursor: i64, projections: Value) -> Value {
    let more = records
        .first()
        .is_some_and(|record| record["event"]["seq"] != 0);
    json!({"type": "snapshot", "cursor": cursor, "hasMore": more, "records": records,
        "projections": projections})
}

fn hero(cx: &mut TestAppContext) -> (gpui::Entity<Hero>, &mut VisualTestContext) {
    cx.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
    cx.add_window_view(Hero::new)
}

/// The strip and the steered messages that were not read.
fn waiting(chat: &Hero) -> (Vec<String>, Vec<String>) {
    let strip = chat
        .queued_rows()
        .iter()
        .map(|row| format!("{}:{}", row.id, row.text))
        .collect();
    let steered = chat
        .turn
        .activity
        .waiting_steering()
        .map(|(id, _)| id.to_owned())
        .collect();
    (strip, steered)
}

fn shows(chat: &Hero, strip: &[&str], steered: &[&str], when: &str) {
    let owned = |rows: &[&str]| rows.iter().map(|row| (*row).to_owned()).collect::<Vec<_>>();
    assert_eq!(waiting(chat), (owned(strip), owned(steered)), "{when}");
}

const ALL: &[&str] = &["a:one", "b:two", "c:three"];

#[gpui::test]
fn a_reload_shows_what_waits_wherever_the_page_begins(cx: &mut TestAppContext) {
    let (chat, cx) = hero(cx);
    let log = log();
    chat.update_in(cx, |chat, window, cx| {
        for cut in 0..=log.len() {
            // A chat opened anew, with nothing kept from before.
            chat.turn = Turn::new();
            chat.receive_session(snapshot(&log[cut..], 4, at_the_end()), window, cx);
            shows(chat, ALL, &["s"], &format!("page from {cut}"));
        }
    });
}

#[gpui::test]
fn what_follows_a_reload_changes_the_message_it_means(cx: &mut TestAppContext) {
    let (chat, cx) = hero(cx);
    let log = log();
    chat.update_in(cx, |chat, window, cx| {
        let mut all = log.clone();
        chat.receive_session(snapshot(&log[4..], 4, at_the_end()), window, cx);
        let steps = [
            (
                splice(5, "next-turn", 0, 1, &[]),
                vec!["b:two", "c:three"],
                vec!["s"],
                "delivery",
            ),
            (
                splice(6, "next-turn", 0, 1, &[message("b", "new")]),
                vec!["b:new", "c:three"],
                vec!["s"],
                "edit",
            ),
            (
                splice(7, "next-turn", 1, 1, &[]),
                vec!["b:new"],
                vec!["s"],
                "delete",
            ),
            (
                splice(8, "next-turn", 0, 1, &[]),
                vec![],
                vec!["s"],
                "steer, leaving",
            ),
            (
                splice(9, "next-step", 1, 0, &[message("b", "new")]),
                vec![],
                vec!["s", "b"],
                "steer, arriving",
            ),
        ];
        for (frame, strip, steered, when) in steps {
            all.push(frame.clone());
            chat.receive_session(frame, window, cx);
            shows(chat, &strip, &steered, when);
        }

        chat.prepend_history(
            all[2..4].iter().map(|row| row["event"].clone()).collect(),
            true,
            None,
        );
        shows(chat, &[], &["s", "b"], "an older page");
        chat.prepend_history(
            all[..2].iter().map(|row| row["event"].clone()).collect(),
            false,
            None,
        );
        shows(chat, &[], &["s", "b"], "the first page");

        let now = inbox(9, &[], &[("s", "steered"), ("b", "new")]);
        chat.receive_session(snapshot(&all[6..], 9, now), window, cx);
        shows(chat, &[], &["s", "b"], "a second snapshot");
    });
}

#[gpui::test]
fn older_pages_in_front_apply_nothing_twice(cx: &mut TestAppContext) {
    let (chat, cx) = hero(cx);
    let log = log();
    chat.update_in(cx, |chat, window, cx| {
        chat.receive_session(snapshot(&log[4..], 4, at_the_end()), window, cx);
        let events = |range: std::ops::Range<usize>| {
            log[range].iter().map(|row| row["event"].clone()).collect()
        };
        chat.prepend_history(events(2..4), true, None);
        shows(chat, ALL, &["s"], "an older page");
        chat.prepend_history(events(0..2), false, None);
        shows(chat, ALL, &["s"], "the first page");
    });
}

#[gpui::test]
fn coming_back_to_a_chat_shows_what_waits_beside_its_saved_page(cx: &mut TestAppContext) {
    let (chat, cx) = hero(cx);
    let log = log();
    chat.update_in(cx, |chat, window, cx| {
        chat.show_history_page(
            json!({"cursor": 4, "hasMore": true, "records": &log[4..]}),
            cx,
        );
        chat.turn.requested_resume = chat.turn.preview_cursor.take();
        chat.receive_session(
            json!({"type": "snapshot", "cursor": 4, "resumedAfterSeq": 4,
            "hasMore": true, "records": [], "projections": at_the_end()}),
            window,
            cx,
        );
        shows(chat, ALL, &["s"], "resumed");
    });
}

#[gpui::test]
fn without_the_hosts_lanes_only_the_message_an_event_means_leaves(cx: &mut TestAppContext) {
    let (chat, cx) = hero(cx);
    let log = log();
    chat.update_in(cx, |chat, window, cx| {
        chat.receive_session(snapshot(&log[4..], 4, json!({})), window, cx);
        shows(chat, &["c:three"], &[], "an older Host");
        chat.receive_session(splice(5, "next-turn", 0, 1, &[]), window, cx);
        shows(chat, &["c:three"], &[], "another message was delivered");
        chat.receive_session(
            splice(6, "next-step", 1, 0, &[message("t", "later")]),
            window,
            cx,
        );
        shows(
            chat,
            &["c:three"],
            &["t"],
            "steered behind one that is not loaded",
        );
        chat.receive_session(splice(7, "next-turn", 0, 1, &[]), window, cx);
        chat.receive_session(splice(8, "next-turn", 0, 1, &[]), window, cx);
        shows(chat, &[], &["t"], "it was delivered");
    });
}
