use super::*;
use dsh_client_ui_trajectory::measurement as counts;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

thread_local! {
    pub(super) static REDUCED: Cell<bool> = const { Cell::new(false) };
}

fn chat(cx: &mut TestAppContext) -> (Entity<Hero>, &mut VisualTestContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        );
        dsh_ui_prelude::components::InputModality::init(cx);
    });
    let (hero, cx) = cx.add_window_view(Hero::new);
    cx.simulate_resize(size(px(1200.0), px(800.0)));
    hero.update_in(cx, |hero, window, cx| hero.load_fixture(window, cx));
    cx.run_until_parked();
    (hero, cx)
}

fn after(start: Instant, ms: u64) -> Instant {
    start + Duration::from_millis(ms)
}

/// Draw a picture for the moment `at`.
fn draw(cx: &mut VisualTestContext, at: Instant) {
    gpui::at_test_frame(at, || cx.update(|window, cx| window.draw(cx).clear()));
}

/// Deliver the frames that were asked for, at the moment `at`.
fn frame(cx: &mut VisualTestContext, at: Instant) {
    gpui::at_test_frame(at, || cx.simulate_frame());
}

fn act(
    hero: &Entity<Hero>,
    cx: &mut VisualTestContext,
    at: Instant,
    act: impl FnOnce(&mut Hero, &mut Window, &mut Context<Hero>),
) {
    gpui::at_test_frame(at, || {
        hero.update_in(cx, |hero, window, cx| {
            act(hero, window, cx);
            cx.notify();
        });
        cx.run_until_parked();
    });
}

fn to_trajectory(hero: &Entity<Hero>, cx: &mut VisualTestContext, at: Instant) {
    act(hero, cx, at, |hero, window, cx| {
        if hero.trajectory_entity().is_none() {
            hero.open_trajectory(window, cx);
            hero.trajectory_waits(cx);
        }
    });
}

fn to_chat(hero: &Entity<Hero>, cx: &mut VisualTestContext, at: Instant) {
    act(hero, cx, at, |hero, _, _| hero.close_trajectory());
}

fn snapshot(messages: usize) -> Value {
    let records: Vec<Value> = (0..messages)
        .map(|n| {
            json!({"event": {"seq": n + 2, "time": 1_000 + n * 20, "type": "user/message", "surfaceOp": "append",
                "data": {"turn": 1, "message": {"role": "user", "id": format!("m{n}"), "source": {"kind": "human"},
                    "content": [{"type": "text", "text": format!("Synthetic message {n}")}]}}}})
        })
        .collect();
    let start = json!({"event": {"seq": 1, "time": 1, "type": "turn/start", "data": {"turn": 1}}});
    json!({"type": "snapshot", "records": std::iter::once(start).chain(records).collect::<Vec<_>>()})
}

fn rows(hero: &Entity<Hero>, cx: &mut VisualTestContext, at: Instant, messages: usize) {
    act(hero, cx, at, |hero, _, cx| {
        hero.trajectory_received(&snapshot(messages), cx);
    });
}

fn shown(hero: &Entity<Hero>, cx: &mut VisualTestContext) -> Shown {
    hero.read_with(cx, |hero, _| hero.tab_change.drawn.clone())
}

fn settled(hero: &Entity<Hero>, cx: &mut VisualTestContext) -> bool {
    hero.read_with(cx, |hero, _| hero.tab_change.change.is_none())
}

fn drawn(cx: &mut VisualTestContext, at: Instant, selector: &'static str) -> bool {
    gpui::at_test_frame(at, || {
        cx.redraw_debug_bounds();
        cx.debug_bounds(selector).is_some()
    })
}

#[gpui::test]
fn the_chat_stays_until_the_rows_are_there_or_it_has_waited(cx: &mut TestAppContext) {
    let (hero, cx) = chat(cx);
    let start = Instant::now() + Duration::from_secs(1);
    to_trajectory(&hero, cx, start);
    for ms in [0, 100, 199] {
        draw(cx, after(start, ms));
        assert_eq!(shown(&hero, cx), Shown::rest(Page::Chat), "{ms}");
    }
    draw(cx, after(start, 200));
    draw(cx, after(start, 245));
    let old = shown(&hero, cx);
    assert!(
        old.page == Page::Chat
            && old.leaving
            && old.opacity > 0.0
            && old.opacity < 1.0
            && old.shift < 0.0
    );
    draw(cx, after(start, 291));
    let new = shown(&hero, cx);
    assert_eq!(
        (new.page, new.opacity, new.shift),
        (Page::Trajectory, 0.0, FROM)
    );
    draw(cx, after(start, 520));
    assert_eq!(shown(&hero, cx), Shown::rest(Page::Trajectory));
    assert!(!drawn(cx, after(start, 520), "trajectory-loading"));
    assert!(!drawn(cx, after(start, 520), "trajectory-no-timing"));
    cx.executor().advance_clock(Duration::from_millis(450));
    cx.run_until_parked();
    assert!(drawn(cx, after(start, 600), "trajectory-loading"));

    rows(&hero, cx, after(start, 2_000), 3);
    let first = shown(&hero, cx);
    assert_eq!((first.opacity, first.shift, first.veil), (1.0, 0.0, 1.0));
    draw(cx, after(start, 2_200));
    assert_eq!(shown(&hero, cx), Shown::rest(Page::Trajectory));
    assert!(settled(&hero, cx));
}

#[gpui::test]
fn one_page_goes_before_the_other_comes_and_then_nothing_moves(cx: &mut TestAppContext) {
    let (hero, cx) = chat(cx);
    let start = Instant::now() + Duration::from_secs(1);
    to_trajectory(&hero, cx, start);
    rows(&hero, cx, after(start, 10), 3);
    let mut pages = Vec::new();
    for step in 2..60 {
        frame(cx, after(start, step * 8));
        let now = shown(&hero, cx);
        if now.page == Page::Chat {
            assert!(now.shift <= 0.0);
        } else {
            assert!(now.shift >= 0.0 && !now.leaving);
        }
        pages.push(now.page);
    }
    let came = pages
        .iter()
        .position(|page| *page == Page::Trajectory)
        .expect("it came");
    assert!(pages[..came].iter().all(|page| *page == Page::Chat));
    assert!(pages[came..].iter().all(|page| *page == Page::Trajectory));
    assert_eq!(shown(&hero, cx), Shown::rest(Page::Trajectory));
    assert!(settled(&hero, cx));
}

#[gpui::test]
fn there_back_and_there_again_ends_on_trajectory(cx: &mut TestAppContext) {
    let (hero, cx) = chat(cx);
    let start = Instant::now() + Duration::from_secs(1);
    to_trajectory(&hero, cx, start);
    to_chat(&hero, cx, after(start, 40));
    to_trajectory(&hero, cx, after(start, 80));
    rows(&hero, cx, after(start, 90), 3);
    for step in 0..60 {
        frame(cx, after(start, 100 + step * 8));
    }
    assert_eq!(shown(&hero, cx), Shown::rest(Page::Trajectory));
    assert!(settled(&hero, cx));
    hero.read_with(cx, |hero, _| {
        assert!(hero.trajectory.is_some() && hero.tab_change.left.is_none())
    });
}

#[gpui::test]
fn leaving_releases_the_trajectory_and_the_chat_keeps_its_place(cx: &mut TestAppContext) {
    let (hero, cx) = chat(cx);
    let start = Instant::now() + Duration::from_secs(1);
    let place = |hero: &Entity<Hero>, cx: &mut VisualTestContext| {
        hero.read_with(cx, |hero, _| {
            let top = hero.turn.list.logical_scroll_top();
            (top.item_ix, top.offset_in_item)
        })
    };
    let before = place(&hero, cx);
    to_trajectory(&hero, cx, start);
    rows(&hero, cx, after(start, 10), 3);
    for step in 2..60 {
        frame(cx, after(start, step * 8));
    }
    to_chat(&hero, cx, after(start, 1_000));
    let now = shown(&hero, cx);
    assert!(now.page == Page::Trajectory && now.leaving);
    hero.read_with(cx, |hero, _| {
        assert!(hero.trajectory.is_none() && hero.tab_change.left.is_some())
    });
    draw(cx, after(start, 1_091));
    assert_eq!(shown(&hero, cx).page, Page::Chat);
    hero.read_with(cx, |hero, _| assert!(hero.tab_change.left.is_none()));
    draw(cx, after(start, 1_400));
    assert_eq!(shown(&hero, cx), Shown::rest(Page::Chat));
    assert_eq!(place(&hero, cx), before);
}

#[gpui::test]
fn another_chat_and_reduced_motion_change_in_one_picture(cx: &mut TestAppContext) {
    let (hero, cx) = chat(cx);
    let start = Instant::now() + Duration::from_secs(1);
    REDUCED.set(true);
    act(&hero, cx, start, |hero, _, _| {
        hero.plugin_view = Some("watched".into())
    });
    assert_eq!(
        shown(&hero, cx),
        Shown::rest(Page::Plugin("watched".into()))
    );
    assert!(settled(&hero, cx));
    act(&hero, cx, start, |hero, _, _| hero.plugin_view = None);
    REDUCED.set(false);

    to_trajectory(&hero, cx, start);
    rows(&hero, cx, after(start, 10), 3);
    for step in 2..60 {
        frame(cx, after(start, step * 8));
    }
    act(&hero, cx, after(start, 1_000), |hero, window, cx| {
        hero.open_session(None, window, cx)
    });
    assert_eq!(shown(&hero, cx), Shown::rest(Page::Chat));
    assert!(settled(&hero, cx));
    hero.read_with(cx, |hero, _| assert!(hero.tab_change.left.is_none()));

    // The same chat again, straight from the start page.
    act(&hero, cx, after(start, 2_000), |hero, window, cx| {
        hero.load_fixture(window, cx)
    });
    assert_eq!(shown(&hero, cx), Shown::rest(Page::Chat));
    assert!(settled(&hero, cx));
}

#[gpui::test]
fn a_long_trajectory_is_not_derived_again_while_it_moves(cx: &mut TestAppContext) {
    let (hero, cx) = chat(cx);
    let start = Instant::now() + Duration::from_secs(1);
    to_trajectory(&hero, cx, start);
    rows(&hero, cx, after(start, 10), 5_000);
    // Up to the second picture of the new page, the first that can be seen.
    let mut at = 16;
    while !(shown(&hero, cx).page == Page::Trajectory && shown(&hero, cx).opacity > 0.0) {
        assert!(at < 500, "it came");
        frame(cx, after(start, at));
        at += 8;
    }
    counts::start();
    while !settled(&hero, cx) {
        assert!(at < 1_000, "it arrives");
        frame(cx, after(start, at));
        at += 8;
    }
    let counted = counts::take();
    // The picture at rest is built as any other, the ones on the way are not.
    counts::start();
    act(&hero, cx, after(start, at), |_, window, _| window.refresh());
    let one = counts::take();
    assert!(one.ledger_inputs >= 5_000);
    assert!(
        counted.ledger_inputs <= one.ledger_inputs,
        "{counted:?} {one:?}"
    );
}

#[gpui::test]
fn a_pinned_session_panel_keeps_its_room_while_the_chat_still_shows(cx: &mut TestAppContext) {
    let (hero, cx) = chat(cx);
    cx.simulate_resize(size(px(2000.0), px(800.0)));
    hero.update(cx, |hero, _| hero.session_panel_pinned = true);
    let start = Instant::now() + Duration::from_secs(1);
    draw(cx, start);
    let room = |cx: &mut VisualTestContext| {
        hero.update_in(cx, |hero, window, _| {
            hero.session_panel_layout(window, true)
        })
    };
    let before = room(cx);
    assert!(before.is_some());
    to_trajectory(&hero, cx, start);
    // It leaves from 200 ms on, and takes 90 ms to go.
    for ms in [0, 100, 200, 245] {
        draw(cx, after(start, ms));
        assert_eq!(shown(&hero, cx).page, Page::Chat, "{ms}");
        assert_eq!(room(cx), before, "{ms}");
    }
    draw(cx, after(start, 291));
    assert_eq!(room(cx), None);
    draw(cx, after(start, 600));
    assert_eq!(shown(&hero, cx), Shown::rest(Page::Trajectory));
}
