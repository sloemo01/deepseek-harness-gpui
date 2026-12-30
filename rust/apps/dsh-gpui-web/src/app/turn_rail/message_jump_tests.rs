use std::cell::Cell;
use std::rc::Rc;

use serde_json::{Value, json};

use super::{Hero, HistoryEntries, HistoryPage};
use crate::stack_segment::measurement::measured;

struct PromptLog {
    frames: Vec<Value>,
    prompts: Vec<u64>,
    outline: Vec<Value>,
}

impl PromptLog {
    fn new(count: usize, interval: usize) -> Self {
        use super::run_memory::{record, start, step};

        let mut frames = start()["records"].as_array().unwrap().clone();
        let mut prompts = vec![1];
        let mut outline = vec![json!({"turn":1,"seq":1,"prompt":"Read the sample files.","response":""})];
        let mut seq = 2;
        for index in 1..=(count - 1) * interval {
            if index % interval == 0 {
                let ix = index / interval;
                let text = format!("Check prompt {ix}");
                let input = json!({"id":format!("prompt-{ix}"),"role":"user","source":{"kind":"user"},
                    "content":[{"type":"text","text":text}]});
                for splice in [
                    json!({"target":"next-step","start":0,"removedCount":0,"inserted":[input]}),
                    json!({"target":"next-step","start":0,"removedCount":1,"inserted":[]}),
                ] {
                    frames.push(record(seq, "agent/inbox/spliced", splice));
                    seq += 1;
                }
                prompts.push(seq as u64);
                outline.push(json!({"turn":1,"seq":seq,"prompt":text,"response":""}));
                frames.push(record(seq, "user/message", input));
                seq += 1;
            }
            for mut event in step(index) {
                event["event"]["seq"] = json!(seq);
                frames.push(event);
                seq += 1;
            }
        }
        Self { frames, prompts, outline }
    }

    fn opening(cut: usize) -> Value {
        if cut == 0 { Value::Null } else {
            json!({"turn":1,"startSeq":0,"startedAt":3_000,"usagePrefix":[]})
        }
    }

    fn page(&self, before: u64) -> HistoryPage {
        let end = before as usize;
        let start = end.saturating_sub(64);
        serde_json::from_value(json!({"records":self.frames[start..end].iter().map(|frame| &frame["event"]).collect::<Vec<_>>(),
            "hasMore":start != 0,"openingTurn":Self::opening(start)})).unwrap()
    }

    fn open_at_end(&self, hero: &mut Hero, window: &mut gpui::Window, cx: &mut gpui::Context<Hero>) {
        let cut = self.frames.len() - 36;
        let cursor = self.frames.len() - 1;
        hero.receive_session(json!({"type":"snapshot","cursor":cursor,"hasMore":true,"openingTurn":Self::opening(cut),
            "records":&self.frames[cut..], "projections":{"asOfSeq":cursor,"values":{"messageOutline":self.outline}}}), window, cx);
    }

    fn follow(&self, hero: &mut Hero, window: &mut gpui::Window, cx: &mut gpui::Context<Hero>) {
        hero.receive_session(super::run_memory::start(), window, cx);
        for frame in &self.frames[2..] {
            hero.receive_session(frame.clone(), window, cx);
        }
        hero.turn.rail.read_outlines(Some(self.frames.len() as i64 - 1), &mut json!({"messageOutline":self.outline}));
        hero.turn.sync_lines();
        hero.turn.sync_rail();
    }
}

fn follow_clipped_prompts(hero: &mut Hero, window: &mut gpui::Window, cx: &mut gpui::Context<Hero>) -> Vec<u64> {
    hero.turn.session = Some("clipped-navigation".into());
    hero.turn.transcript.budget.max_rows = 32;
    let log = PromptLog::new(17, 10);
    log.follow(hero, window, cx);
    assert!(!hero.turn.has_more && hero.turn.transcript.dropped());
    assert_eq!(hero.turn.rail.items.iter().map(|item| item.message_seq().unwrap()).collect::<Vec<_>>(), log.prompts);
    log.prompts
}

#[gpui::test]
fn clipped_local_prompts_that_are_still_drawn_have_loaded_marks(cx: &mut gpui::TestAppContext) {
    use super::{Anchor, super::chat::ChatLine};
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    view.update_in(cx, |hero, window, cx| {
        let prompts = follow_clipped_prompts(hero, window, cx);
        let lines = hero.turn.lines.borrow();
        let line = lines.iter().position(|line| matches!(line, ChatLine::User { text, .. }
            if text.as_ref() == "Check prompt 16")).expect("the latest prompt is still drawn");
        let actual = hero.turn.rail.items.last().unwrap();
        assert_eq!(actual.message_seq(), prompts.last().copied());
        assert!(matches!(actual.anchor, Anchor::Loaded { line: anchor } if anchor == line),
            "the drawn prompt must not be treated as an unloaded target");
    });
}

#[gpui::test]
fn clipped_local_prompts_are_reachable_from_each_mark(cx: &mut gpui::TestAppContext) {
    use super::{Anchor, super::chat::ChatLine};
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    let prompts = view.update_in(cx, |hero, window, cx| {
        let prompts = follow_clipped_prompts(hero, window, cx);
        let mark = hero.turn.rail.items.first().unwrap();
        assert_eq!(mark.message_seq(), Some(prompts[0]));
        assert!(matches!(mark.anchor, Anchor::Unloaded { .. }));
        hero.navigate_turn(mark.key, window, cx);
        prompts
    });
    cx.run_until_parked();
    view.read_with(cx, |hero, _| {
        let index = hero.turn.rail.landed.expect("the locally recorded first prompt must be reached");
        assert!(matches!(&hero.turn.lines.borrow()[index], ChatLine::User { text, .. }
            if text.as_ref() == "Read the sample files."));
    });
    for seq in prompts.into_iter().skip(1) {
        view.update_in(cx, |hero, window, cx| {
            let mark = hero.turn.rail.items.iter().find(|item| item.message_seq() == Some(seq)).unwrap().key;
            hero.navigate_turn(mark, window, cx);
            let line = hero.turn.rail.landed.expect("each delivered prompt has its own landing");
            assert!(matches!(&hero.turn.lines.borrow()[line], ChatLine::User { key, .. }
                if key == &format!("seq:{seq}:0")));
        });
    }
}

fn more_work(hero: &mut Hero, turn: u64, steps: usize, window: &mut gpui::Window, cx: &mut gpui::Context<Hero>) {
    let mut seq = hero.turn.events.last().and_then(|row| row.seq).unwrap() + 1;
    for index in 0..steps {
        for mut frame in super::run_memory::step(1_000 + seq as usize + index) {
            frame["event"]["seq"] = json!(seq);
            frame["event"]["data"]["turn"] = json!(turn);
            hero.receive_session(frame, window, cx);
            seq += 1;
        }
    }
    hero.turn.sync_lines();
}

#[gpui::test]
fn clipped_local_answers_mark_the_prompt_even_after_its_row_is_gone(cx: &mut gpui::TestAppContext) {
    use super::Anchor;
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    view.update_in(cx, |hero, window, cx| {
        follow_clipped_prompts(hero, window, cx);
        let latest = hero.turn.rail.items.last().unwrap().key;
        assert_eq!(hero.active_turn(), Some(latest));
        more_work(hero, 1, 40, window, cx);
        assert!(hero.turn.rail.items.iter().all(|mark| matches!(mark.anchor, Anchor::Unloaded { .. })));
        assert_eq!(hero.active_turn(), Some(latest), "the visible answer still belongs to this prompt");
    });
}

#[gpui::test]
fn clipped_local_promptless_rounds_land_at_their_start(cx: &mut gpui::TestAppContext) {
    use super::{Anchor, MarkKey, run_memory::record, super::chat::ChatLine};
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    view.update_in(cx, |hero, window, cx| {
        follow_clipped_prompts(hero, window, cx);
        let mut turns = Vec::new();
        for turn in 2..=4 {
            let seq = hero.turn.events.last().and_then(|row| row.seq).unwrap() as usize + 1;
            turns.push(json!({"turn":turn,"seq":seq + 1}));
            hero.receive_session(record(seq, "turn/end", json!({"turn":turn - 1,"reason":{"kind":"completed"}})), window, cx);
            hero.receive_session(record(seq + 1, "turn/start", json!({"turn":turn})), window, cx);
            hero.receive_session(record(seq + 2, "user/message", json!({"role":"user","id":format!("goal-{turn}"),
                "source":{"kind":"goal"},"content":[{"type":"text","text":"Continue the goal"}]})), window, cx);
            more_work(hero, turn, if turn == 4 { 40 } else { 1 }, window, cx);
        }
        let mut outlines = json!({"turnOutline":turns,"messageOutline":hero.turn.rail.message_outline});
        hero.turn.rail.read_outlines(hero.turn.events.last().and_then(|row| row.seq), &mut outlines);
        hero.turn.sync_rail();
        assert_eq!(hero.turn.rail.items.len(), 20);
        let latest = MarkKey::turn(4);
        assert!(matches!(hero.turn.rail.item(latest).unwrap().anchor, Anchor::Unloaded { .. }),
            "the visible tail must not replace a turn's actual start as its click target");
        assert_eq!(hero.active_turn(), Some(latest));
        for turn in (2..=4).rev() {
            hero.navigate_turn(MarkKey::turn(turn), window, cx);
            assert!(!hero.turn.transcript.dropped());
            let line = hero.turn.rail.landed.unwrap();
            assert!(matches!(&hero.turn.lines.borrow()[line], ChatLine::Trigger { key, .. }
                if key == &format!("turn:{turn}:trigger")));
        }
    });
}

#[gpui::test]
fn opening_at_the_end_can_page_to_every_prompt(cx: &mut gpui::TestAppContext) {
    use super::super::chat::ChatLine;
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    let log = Rc::new(PromptLog::new(17, 10));
    let requests = Rc::new(Cell::new(0));
    view.update_in(cx, |hero, window, cx| {
        hero.turn.session = Some("opened-at-end".into());
        hero.turn.transcript.budget.max_rows = 32;
        log.open_at_end(hero, window, cx);
        assert!(hero.turn.has_more);
        assert_eq!(hero.turn.rail.items.len(), 17);
    });
    for &seq in log.prompts.iter().rev() {
        view.update_in(cx, |hero, window, cx| {
            let mark = hero.turn.rail.items.iter().find(|item| item.message_seq() == Some(seq)).unwrap().key;
            let (log, requests) = (log.clone(), requests.clone());
            hero.navigate_turn_with(mark, async move |_: &Value, before, _: Option<i64>| {
                requests.set(requests.get() + 1);
                Ok(log.page(before))
            }, window, cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |hero, _| {
            let ix = hero.turn.rail.landed.expect("the exact prompt was reached");
            assert!(matches!(&hero.turn.lines.borrow()[ix], ChatLine::User { key, .. } if key == &format!("seq:{seq}:0")));
            assert!(hero.turn.rail.busy.is_none());
        });
    }
    assert!(requests.get() >= 2, "older pages used the same jump task as a real click");
    view.read_with(cx, |hero, _| {
        assert!(!hero.turn.has_more);
        assert_eq!(hero.turn.events.len(), log.frames.len());
    });
}

#[gpui::test]
fn an_incomplete_jump_keeps_the_page_and_allows_retry(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    let log = Rc::new(PromptLog::new(17, 10));
    view.update_in(cx, |hero, window, cx| {
        hero.turn.session = Some("paged-failure".into());
        log.open_at_end(hero, window, cx);
        hero.turn.follow.release();
    });
    draw(cx);
    let (mark, before, top) = view.update_in(cx, |hero, window, cx| {
        let mark = hero.turn.rail.items.first().unwrap().key;
        let before = hero.window_first_seq();
        let top = hero.turn.list.logical_scroll_top();
        let log = log.clone();
        let attempts = Cell::new(0);
        hero.navigate_turn_with(mark, async move |_: &Value, before, _: Option<i64>| {
            let n = attempts.replace(attempts.get() + 1);
            if n == 0 { Ok(log.page(before)) } else { Err("synthetic page unavailable".into()) }
        }, window, cx);
        assert_eq!(hero.turn.rail.busy, Some(mark));
        (mark, before, (top.item_ix, top.offset_in_item))
    });
    cx.run_until_parked();
    view.update_in(cx, |hero, window, cx| {
        assert_eq!(hero.window_first_seq(), before, "failed jump cannot install its partial pages");
        assert!(hero.turn.rail.busy.is_none() && hero.turn.rail.landed.is_none());
        let current = hero.turn.list.logical_scroll_top();
        assert_eq!((current.item_ix, current.offset_in_item), top);
        hero.navigate_turn_with(mark, async move |_: &Value, before, _: Option<i64>| Ok(log.page(before)), window, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |hero, _| {
        assert!(hero.turn.rail.landed.is_some());
        assert_eq!(hero.turn.rail.landed, hero.turn.rail.landing_for(mark, Some(1)));
    });
}

#[gpui::test]
fn an_older_page_cannot_land_in_a_different_chat(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    let log = PromptLog::new(17, 10);
    let (send, receive) = futures::channel::oneshot::channel::<HistoryPage>();
    let reply = view.update_in(cx, |hero, window, cx| {
        hero.turn.session = Some("waiting-before-switch".into());
        log.open_at_end(hero, window, cx);
        let mark = hero.turn.rail.items.first().unwrap().key;
        let packet = Cell::new(Some(receive));
        hero.navigate_turn_with(mark, async move |_: &Value, _, _: Option<i64>| {
            packet.take().unwrap().await.map_err(|_| "fixture sender gone".into())
        }, window, cx);
        assert_eq!(hero.turn.rail.busy, Some(mark));
        log.page(hero.window_first_seq().unwrap())
    });
    cx.run_until_parked();
    view.update_in(cx, |hero, window, cx| {
        let generation = hero.turn.follow_generation + 1;
        hero.turn = super::super::composer::Turn::new();
        hero.turn.follow_generation = generation;
        hero.turn.session = Some("newer-session".into());
        hero.receive_session(super::run_memory::start(), window, cx);
    });
    assert!(send.send(reply).is_ok());
    cx.run_until_parked();
    view.read_with(cx, |hero, _| {
        assert_eq!(hero.turn.session.as_deref(), Some("newer-session"));
        assert!(hero.turn.rail.landed.is_none() && hero.turn.rail.busy.is_none());
        assert_eq!(hero.turn.events.len(), 2);
    });
}

fn draw(cx: &mut gpui::VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.draw(cx).clear());
    }
}

#[gpui::test]
fn a_landing_stays_at_its_inset_while_work_arrives(cx: &mut gpui::TestAppContext) {
    use gpui::{px, size};
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    cx.simulate_resize(size(px(1600.0), px(900.0)));
    let seq = view.update_in(cx, |hero, window, cx| follow_clipped_prompts(hero, window, cx)[6]);
    draw(cx);
    let mark = view.update_in(cx, |hero, window, cx| {
        let mark = hero.turn.rail.items.iter().find(|item| item.message_seq() == Some(seq)).unwrap().key;
        hero.navigate_turn(mark, window, cx);
        mark
    });
    draw(cx);
    let check = |hero: &Hero| {
        let line = hero.turn.rail.landing_for(mark, Some(seq)).unwrap();
        let row = hero.turn.list.bounds_for_item(line).expect("landed prompt is laid out");
        let inset = row.top() - hero.turn.list.viewport_bounds().top();
        assert!((inset - px(24.0)).abs() < px(0.5), "landing inset is {inset:?}");
        assert_eq!(hero.active_turn(), Some(mark));
    };
    view.read_with(cx, |hero, _| check(hero));
    view.update_in(cx, |hero, window, cx| more_work(hero, 1, 200, window, cx));
    draw(cx);
    view.read_with(cx, |hero, _| check(hero));

    let later = view.update_in(cx, |hero, _, cx| {
        let other = hero.turn.rail.items.iter().find(|item| item.key > mark).unwrap();
        let line = hero.turn.rail.landing_for(other.key, other.message_seq()).unwrap();
        hero.turn.list.scroll_to(gpui::ListOffset { item_ix: line, offset_in_item: px(0.0) });
        cx.notify();
        other.key
    });
    draw(cx);
    view.read_with(cx, |hero, _| assert_eq!(hero.active_turn(), Some(later)));
}

#[gpui::test]
fn sixty_prompt_marks_scroll_independently_and_both_ends_click(cx: &mut gpui::TestAppContext) {
    use gpui::{Modifiers, ScrollDelta, ScrollWheelEvent, TouchPhase, point, px, size};
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    cx.simulate_resize(size(px(1600.0), px(800.0)));
    let (first, last) = view.update_in(cx, |hero, window, cx| {
        hero.turn.session = Some("sixty-mark-scroll".into());
        hero.turn.transcript.budget.max_rows = 32;
        PromptLog::new(60, 3).follow(hero, window, cx);
        assert_eq!(hero.turn.rail.items.len(), 60);
        (hero.turn.rail.items.first().unwrap().key, hero.turn.rail.items.last().unwrap().key)
    });
    draw(cx);
    let wheel = |cx: &mut gpui::VisualTestContext, delta| {
        let at = cx.debug_bounds("conversation-turn-rail").expect("the rail is drawn").center();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.simulate_event(ScrollWheelEvent {
            position: at, delta: ScrollDelta::Pixels(point(px(0.0), px(delta))),
            touch_phase: TouchPhase::Started, wheel: true, ..Default::default()
        });
        draw(cx);
    };
    view.update_in(cx, |hero, _, cx| {
        hero.turn.follow.release();
        hero.turn.list.scroll_to(gpui::ListOffset { item_ix: 2, offset_in_item: px(0.0) });
        cx.notify();
    });
    draw(cx);
    let position = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |hero, _| {
        let top = hero.turn.list.logical_scroll_top();
        (top.item_ix, top.offset_in_item)
    });
    let before = position(cx);
    wheel(cx, 2_000.0);
    assert_eq!(position(cx), before, "scrolling the rail must not scroll the transcript");
    assert_eq!(first.name(), "turn-mark-1");
    let at = cx.debug_bounds("turn-mark-1").expect("first mark materializes at the top").center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    draw(cx);
    view.read_with(cx, |hero, _| {
        assert_eq!(hero.turn.rail.preview, Some(first));
        assert!(hero.turn.rail.busy.is_none() && hero.turn.rail.landed.is_none());
        assert!(hero.turn.transcript.dropped());
    });
    assert!(cx.debug_bounds("turn-preview").is_some());
    cx.simulate_click(at, Modifiers::default());
    draw(cx);
    view.read_with(cx, |hero, _| {
        assert!(hero.turn.rail.landed.is_some());
        assert_eq!(hero.turn.rail.landed, hero.turn.rail.landing_for(first, Some(1)));
        let row = hero.turn.list.bounds_for_item(hero.turn.rail.landed.unwrap()).unwrap();
        assert_eq!(row.top() - hero.turn.list.viewport_bounds().top(), px(24.0));
    });
    wheel(cx, -2_000.0);
    assert_eq!(last.name(), "turn-mark-1-message-530");
    let at = cx.debug_bounds("turn-mark-1-message-530").expect("last mark materializes at the bottom").center();
    cx.simulate_click(at, Modifiers::default());
    draw(cx);
    view.read_with(cx, |hero, _| {
        assert!(hero.turn.rail.landed.is_some());
        assert_eq!(hero.turn.rail.landed, hero.turn.rail.landing_for(last, last.extra));
        let row = hero.turn.list.bounds_for_item(hero.turn.rail.landed.unwrap()).unwrap();
        assert!((row.top() - hero.turn.list.viewport_bounds().top() - px(24.0)).abs() < px(0.5));
    });
}

#[gpui::test]
fn jumping_back_then_following_releases_the_extra_projection(cx: &mut gpui::TestAppContext) {
    use crate::stack_segment::measurement::current;
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(Hero::new);
    view.update_in(cx, |hero, window, cx| {
        follow_clipped_prompts(hero, window, cx);
        let mark = hero.turn.rail.items.first().unwrap().key;
        let mut samples = [0; 2];
        let raw_bytes = hero.turn.history_bytes;
        measured(|| {
            hero.navigate_turn(mark, window, cx);
            assert!(!hero.turn.transcript.dropped());
            assert!(hero.turn.transcript.rows.len() > 32);
            samples[0] = current().retained;
            hero.turn.follow.start();
            hero.settle_transcript(window);
            samples[1] = current().retained;
        });
        assert_eq!(hero.turn.transcript.budget.max_rows, 32);
        assert!(hero.turn.transcript.rows.len() <= 32);
        assert_eq!(hero.turn.history_bytes, raw_bytes);
        assert!(samples[0] > samples[1], "returning to follow releases the expanded reader window");
        eprintln!("Local rail jump, retained above the clipped fixture: jumped {} B, following {} B", samples[0], samples[1]);
    });
}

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
