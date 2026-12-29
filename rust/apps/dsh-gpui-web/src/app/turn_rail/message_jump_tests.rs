use serde_json::{Value, json};

use super::{Hero, HistoryEntries, HistoryPage};
use crate::stack_segment::measurement::measured;

/// One finished turn with its first message and eight delivered steers, then
/// a result-heavy suffix. The transport fixture itself lives outside the sample.
fn long_log() -> Vec<Value> {
    let mut records = Vec::new();
    let mut push = |kind: &str, data: Value, append: bool| {
        let seq = records.len();
        let mut event = json!({"type":kind,"seq":seq,"time":1_000 + seq,"data":data});
        if append {
            event["surfaceOp"] = json!("append");
        }
        records.push(event);
    };
    let input = |n| {
        json!({"id":format!("u{n}"),"role":"user","source":{"kind":"user"},
        "content":[{"type":"text","text":format!("Check input {n}")}]})
    };
    push("turn/start", json!({"turn":1}), false);
    push("user/message", input(0), true);
    let output = "read result from a synthetic file\n".repeat(240);
    for step in 1..=2_395 {
        if step > 1 && step % 270 == 0 {
            let n = step / 250;
            push(
                "agent/inbox/spliced",
                json!({"target":"next-step","start":0,"removedCount":0,"inserted":[input(n)]}),
                false,
            );
            push(
                "agent/inbox/spliced",
                json!({"target":"next-step","start":0,"removedCount":1,"inserted":[]}),
                false,
            );
            push("user/message", input(n), true);
        }
        let id = format!("call-{step}");
        push("step/start", json!({"turn":1,"step":step}), false);
        push(
            "assistant/message",
            json!({"turn":1,"step":step,"stream":[],"message":{"id":format!("a{step}"),
            "role":"assistant","source":{"kind":"model","provider":"fixture","model":"fixture"},
            "content":[{"type":"tool-call","id":id,"name":"read","arguments":"{\"path\":\"fixture.txt\"}"}]}}),
            true,
        );
        push(
            "tool/call",
            json!({"turn":1,"step":step,"callId":id,"name":"read","arguments":"{}"}),
            false,
        );
        push(
            "tool/result",
            json!({"turn":1,"step":step,"message":{"id":format!("r{step}"),"role":"tool",
            "source":{"kind":"tool","callId":id},"content":[{"type":"text","text":output}]}}),
            true,
        );
        push("step/end", json!({"turn":1,"step":step}), false);
    }
    push(
        "turn/end",
        json!({"turn":1,"reason":{"kind":"completed"}}),
        false,
    );
    records
}

#[gpui::test]
fn measure_a_jump_to_the_first_of_nine_messages(cx: &mut gpui::TestAppContext) {
    use dsh_ui_prelude::{Appearance, Catalog, Locale, Theme};

    let log = long_log();
    let count = log.len();
    assert!((11_900..12_100).contains(&count));
    assert_eq!(
        log.iter()
            .filter(|event| event["type"] == "user/message")
            .count(),
        9
    );
    let cut = count - 250;
    let opening = json!({"turn":1,"startSeq":0,"startedAt":1_000,"usagePrefix":[]});
    let outline = log.iter().filter(|event| event["type"] == "user/message").map(|event| {
        json!({"turn":1,"seq":event["seq"],"prompt":event["data"]["content"][0]["text"],"response":""})
    }).collect::<Vec<_>>();
    let snapshot = json!({"type":"snapshot","cursor":count-1,"hasMore":true,"openingTurn":opening,
        "projections":{"asOfSeq":count-1,"values":{"messageOutline":outline}},
        "records":log[cut..].iter().map(|event| json!({"type":"event","event":event})).collect::<Vec<_>>()});
    let pages: Vec<_> = log[..cut].chunks(2_000).enumerate().rev().map(|(ix, records)| {
        json!({"records":records,"hasMore":ix>0,"openingTurn":if ix>0 {opening.clone()} else {Value::Null}}).to_string()
    }).collect();
    drop(log);
    cx.update(|cx| {
        Theme::init(cx, Appearance::Dark);
        Catalog::init(cx, Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
    let mut outcomes = Vec::new();
    for jump in [false, true] {
        let (view, cx) = cx.add_window_view(Hero::new);
        let result = view.update_in(cx, |hero, window, cx| {
            hero.receive_session(snapshot.clone(), window, cx);
            assert_eq!(hero.turn.rail.items.len(), 9);
            let first = hero.turn.rail.items.first().unwrap().key;
            assert_eq!(hero.turn.rail.landing_for(first, Some(1)), None);
            let memory = measured(|| {
                if jump {
                    let older = pages.iter()
                        .map(|bytes| HistoryEntries::from(serde_json::from_str::<HistoryPage>(bytes).unwrap()))
                        .collect();
                    assert!(hero.prepend_jump(older, false));
                    hero.finish_jump(first, Some(1));
                } else {
                    for bytes in &pages {
                        let page: HistoryPage = serde_json::from_str(bytes).unwrap();
                        hero.prepend_history(page.records, page.has_more, page.opening_turn);
                    }
                }
            });
            assert_eq!(hero.turn.events.len(), count);
            if jump {
                assert_eq!(hero.turn.rail.landed, hero.turn.rail.landing_for(first, Some(1)));
                assert!(memory.peak * 2 <= memory.retained * 3);
            }
            let mode = if jump { "jump" } else { "scroll" };
            eprintln!("{mode}: {count} events, {} raw retained bytes, {} incremental heap bytes retained, {} peak bytes",
                hero.turn.history_bytes, memory.retained, memory.peak);
            (hero.turn.history_bytes, memory)
        });
        outcomes.push(result);
    }
    assert_eq!(
        outcomes[0].0, outcomes[1].0,
        "jump retains the same journal as paging by hand"
    );
}
