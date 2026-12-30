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
fn a_complete_run_stays_open_from_two_replies_and_in_compact_from_seven(cx: &mut gpui::TestAppContext) {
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
                    let kept = !final_reply_only && (text_count > 6 || mode != TranscriptViewMode::Compact);
                    assert_eq!(open(hero), (verbose || kept, !verbose),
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

fn work_rows(hero: &Hero) -> Vec<String> {
    hero.turn.lines.borrow().iter()
        .filter(|line| matches!(line, ChatLine::Step { .. } | ChatLine::Summary { .. } | ChatLine::Assistant { .. }))
        .filter_map(|line| line.key().map(str::to_owned))
        .collect()
}

#[gpui::test]
fn the_end_of_a_run_with_two_replies_leaves_its_rows_alone(cx: &mut gpui::TestAppContext) {
    use dsh_ui_prelude::{Appearance, Locale};
    cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    view.update_in(cx, |hero, window, cx| {
        for mode in [TranscriptViewMode::Standard, TranscriptViewMode::Detailed] {
            hero.turn = Turn::new();
            hero.turn.prefs.detail = mode;
            let log = finished_log(2, 0);
            hero.receive_session(snapshot(&log[..log.len() - 1], 0), window, cx);
            hero.turn.sync_lines();
            assert!(matches!(hero.turn.lines.borrow().last(), Some(ChatLine::Live { .. })), "{mode:?}");
            let running = work_rows(hero);
            assert!(running.len() > 2, "{mode:?}");
            hero.receive_session(log.last().unwrap().clone(), window, cx);
            hero.turn.sync_lines();
            assert_eq!(open(hero), (true, true), "{mode:?}");
            assert_eq!(work_rows(hero), running, "{mode:?}");
        }
    });
}

#[gpui::test]
fn one_answer_after_work_folds_and_an_answered_question_keeps_the_rows(cx: &mut gpui::TestAppContext) {
    use dsh_ui_prelude::{Appearance, Locale};
    cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    let log = |asked: bool| {
        let arguments = json!({"questions":[{"id":"a","question":"Which one?"}]}).to_string();
        let name = if asked { "ask_user_question" } else { "read" };
        let result = if asked { json!({"answers":[{"id":"a","selected":["Table"]}]}).to_string() }
            else { "synthetic output".to_owned() };
        let mut log = vec![
            event(0, "turn/start", json!({"turn":1})),
            event(1, "user/message", json!({"id":"input","role":"user","source":{"kind":"user"},
                "content":[{"type":"text","text":"Check the fixture"}]})),
        ];
        for (step, call, name, arguments, result) in [
            (1, "work", "read", "{}".to_owned(), "synthetic output".to_owned()),
            (2, "second", name, arguments, result),
        ] {
            log.push(event(log.len(), "assistant/message", json!({"turn":1,"step":step,"stream":[],"message":{
                "id":format!("a{step}"),"role":"assistant","source":{"kind":"model"},
                "content":[{"type":"tool-call","id":call,"name":name,"arguments":arguments}]}})));
            log.push(event(log.len(), "tool/call",
                json!({"turn":1,"step":step,"callId":call,"name":name,"arguments":arguments})));
            log.push(event(log.len(), "tool/result", json!({"turn":1,"step":step,"message":{
                "id":format!("r{step}"),"role":"tool","source":{"kind":"tool","callId":call},
                "content":[{"type":"text","text":result}]}})));
        }
        // Two text blocks of one message are still one reply.
        log.push(event(log.len(), "assistant/message", json!({"turn":1,"step":3,"stream":[],"message":{
            "id":"a3","role":"assistant","source":{"kind":"model"},
            "content":[{"type":"text","text":"Done."},{"type":"text","text":"Nothing else."}]}})));
        log.push(event(log.len(), "turn/end", json!({"turn":1,"reason":{"kind":"completed"}})));
        log
    };
    view.update_in(cx, |hero, window, cx| {
        for mode in [TranscriptViewMode::Compact, TranscriptViewMode::Standard, TranscriptViewMode::Detailed] {
            for asked in [false, true] {
                hero.turn = Turn::new();
                hero.turn.prefs.detail = mode;
                hero.receive_session(snapshot(&log(asked), 0), window, cx);
                let answered = hero.turn.lines.borrow().iter().any(|line| matches!(line, ChatLine::Answers { .. }));
                assert_eq!(answered, asked, "{mode:?}");
                let kept = asked && mode != TranscriptViewMode::Compact;
                assert_eq!(open(hero), (kept, true), "{mode:?}, question {asked}");
            }
        }
    });
}

#[gpui::test]
fn a_kept_run_folded_by_hand_stays_folded(cx: &mut gpui::TestAppContext) {
    use dsh_ui_prelude::{Appearance, Locale};
    cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    view.update_in(cx, |hero, window, cx| {
        let log = finished_log(2, 0);
        hero.receive_session(snapshot(&log, 0), window, cx);
        for expected in [false, true] {
            let toggle = hero.turn.lines.borrow().iter().find_map(|line| match line {
                ChatLine::Disclosure { toggle, .. } => Some(toggle.clone()),
                _ => None,
            }).unwrap();
            hero.toggle_turn(toggle, cx);
            hero.turn.sync_lines();
            assert_eq!(open(hero), (expected, true));
        }
    });
}
