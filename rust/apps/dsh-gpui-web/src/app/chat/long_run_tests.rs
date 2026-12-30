use serde_json::{Value, json};

use super::{ChatLine, Hero, TranscriptViewMode};
use crate::app::composer::Turn;

fn event(seq: usize, kind: &str, data: Value) -> Value {
    let mut event = json!({"type":kind,"seq":seq,"time":3000 + seq * 25,"data":data});
    if matches!(kind, "user/message" | "assistant/message" | "tool/result") {
        event["surfaceOp"] = json!("append");
    }
    json!({"type":"event","event":event})
}

fn finished_log(text_count: usize, extra_blocks: usize) -> Vec<Value> {
    let mut log = vec![event(0, "turn/start", json!({"turn":1})), event(1, "user/message", json!({
        "id":"input","role":"user","source":{"kind":"user"},
        "content":[{"type":"text","text":"Check the fixture"}],
    }))];
    for step in 1..=9 {
        let call = format!("file-{step}");
        let mut content = Vec::new();
        if step <= text_count {
            content.push(json!({"type":"text","text":format!("Checked file {step}.")}));
        } else {
            content.push(json!({"type":"text","text":"   "}));
        }
        content.push(json!({"type":"tool-call","id":call,"name":"read","arguments":"{}"}));
        if step == 1 {
            for _ in 0..extra_blocks {
                content.push(json!({"type":"text","text":"Another block in the same reply."}));
            }
        }
        log.push(event(log.len(), "assistant/message", json!({"turn":1,"step":step,"stream":[],"message":{
            "id":format!("a{step}"),"role":"assistant","source":{"kind":"model"},"content":content,
        }})));
        log.push(event(log.len(), "tool/result", json!({"turn":1,"step":step,"message":{
            "id":format!("r{step}"),"role":"tool","source":{"kind":"tool","callId":call},
            "content":[{"type":"text","text":"synthetic output"}],
        }})));
    }
    log.push(event(log.len(), "turn/end", json!({"turn":1,"reason":{"kind":"completed"}})));
    log
}

fn snapshot(log: &[Value], cut: usize) -> Value {
    let opening = if cut == 0 { Value::Null } else {
        json!({"turn":1,"startSeq":0,"startedAt":3000,"usagePrefix":[]})
    };
    json!({"type":"snapshot","cursor":log.len()-1,"hasMore":cut > 0,
        "records":log[cut..],"openingTurn":opening,"projections":{}})
}

fn open(hero: &Hero) -> (bool, bool) {
    hero.turn.lines.borrow().iter().find_map(|line| match line {
        ChatLine::Disclosure { expanded, foldable, .. } => Some((*expanded, *foldable)),
        _ => None,
    }).expect("the completed turn has a disclosure")
}

#[gpui::test]
fn only_seven_distinct_nonempty_text_replies_keep_a_complete_run_open(cx: &mut gpui::TestAppContext) {
    use dsh_ui_prelude::{Appearance, Locale};
    cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    view.update_in(cx, |hero, window, cx| {
        for mode in TranscriptViewMode::ALL {
            for text_count in [6, 7] {
                for final_reply_only in [false, true] {
                    hero.turn = Turn::new();
                    hero.turn.prefs.detail = mode;
                    hero.turn.prefs.final_reply_only = final_reply_only;
                    let log = finished_log(text_count, 3);
                    hero.receive_session(snapshot(&log, 0), window, cx);
                    let verbose = mode == TranscriptViewMode::Verbose;
                    assert_eq!(open(hero), (verbose || text_count > 6 && !final_reply_only, !verbose),
                        "{mode:?}, {text_count} nonempty replies, final-only {final_reply_only}");
                }
            }
        }
    });
}

#[gpui::test]
fn a_completed_turn_with_its_start_unloaded_is_open_even_with_few_visible_replies(cx: &mut gpui::TestAppContext) {
    use dsh_ui_prelude::{Appearance, Locale};
    cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    view.update_in(cx, |hero, window, cx| {
        hero.turn.prefs.detail = TranscriptViewMode::Compact;
        let log = finished_log(7, 0);
        hero.receive_session(snapshot(&log, 10), window, cx);
        assert_eq!(open(hero), (true, true));
        assert!(hero.turn.lines.borrow().iter().any(|line| matches!(line, ChatLine::Summary { .. } | ChatLine::Step { .. })));
        for (start, end) in [(6,10), (2,6), (0,2)] {
            let records = log[start..end].iter().map(|frame| frame["event"].clone()).collect();
            hero.prepend_history(records, start > 0, None);
            assert_eq!(open(hero), (true, true), "after prepending {start}..{end}");
        }
        assert!(!hero.turn.has_more);
    });
}

#[gpui::test]
fn finishing_and_starting_a_goal_round_keep_the_readers_row(cx: &mut gpui::TestAppContext) {
    use dsh_ui_prelude::{Appearance, Locale};
    use gpui::{ListOffset, px, size};
    cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    cx.simulate_resize(size(px(1200.0), px(640.0)));
    let log = finished_log(9, 0);
    view.update_in(cx, |hero, window, cx| {
        hero.turn.prefs.detail = TranscriptViewMode::Compact;
        hero.receive_session(snapshot(&log[..log.len()-1], 0), window, cx);
    });
    let draw = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..3 { cx.update(|window, cx| window.draw(cx).clear()); }
    };
    draw(cx);
    let anchor = view.update_in(cx, |hero, _, cx| {
        let lines = hero.turn.lines.borrow();
        assert!(matches!(lines.last(), Some(ChatLine::Live { .. })));
        let index = lines.iter().position(|line| matches!(line, ChatLine::Assistant { text, .. }
            if text.as_ref() == "Checked file 3.")).unwrap();
        hero.turn.follow.release();
        hero.turn.list.scroll_to(ListOffset { item_ix: index, offset_in_item: px(5.0) });
        cx.notify();
        lines[index].key().unwrap().to_owned()
    });
    draw(cx);
    let sample = |hero: &Hero| {
        let lines = hero.turn.lines.borrow();
        let at = lines.iter().position(|line| line.key() == Some(anchor.as_str())).unwrap();
        let top = hero.turn.list.logical_scroll_top();
        assert_eq!((top.item_ix, top.offset_in_item), (at, px(5.0)));
        let work = lines.iter().filter(|line| matches!(line, ChatLine::Step { .. } | ChatLine::Summary { .. })).count();
        assert!(work > 0);
        work
    };
    let work = view.read_with(cx, |hero, _| sample(hero));
    view.update_in(cx, |hero, window, cx| {
        hero.receive_session(log.last().unwrap().clone(), window, cx);
        hero.turn.sync_lines();
        assert_eq!(open(hero), (true, true));
    });
    draw(cx);
    assert_eq!(view.read_with(cx, |hero, _| sample(hero)), work);
    view.update_in(cx, |hero, window, cx| {
        hero.receive_session(event(log.len(), "turn/start", json!({"turn":2})), window, cx);
        hero.receive_session(event(log.len() + 1, "user/message", json!({"id":"goal-prompt","role":"user",
            "source":{"kind":"goal","goalId":"fixture","revision":1},"content":[{"type":"text","text":"Continue the fixture"}]})), window, cx);
        hero.turn.sync_lines();
        assert_eq!(open(hero), (true, true));
    });
    draw(cx);
    assert_eq!(view.read_with(cx, |hero, _| sample(hero)), work);
}

#[gpui::test]
fn a_manual_fold_survives_leaving_and_reopening_the_chat(cx: &mut gpui::TestAppContext) {
    use dsh_ui_prelude::{Appearance, Locale};
    cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    view.update_in(cx, |hero, window, cx| {
        let log = finished_log(7, 0);
        hero.turn.session = Some("reader-fold".into());
        hero.receive_session(snapshot(&log, 10), window, cx);
        assert_eq!(open(hero), (true, true));
        let toggle = hero.turn.lines.borrow().iter().find_map(|line| match line {
            ChatLine::Disclosure { toggle, .. } => Some(toggle.clone()),
            _ => None,
        }).unwrap();
        hero.toggle_turn(toggle, cx);
        assert_eq!(open(hero), (false, true));
        hero.open_session(None, window, cx);
        assert!(hero.turn.session.is_none());
        hero.open_session(Some("reader-fold"), window, cx);
        hero.receive_session(snapshot(&log, 0), window, cx);
        assert_eq!(open(hero), (false, true));
    });
}
