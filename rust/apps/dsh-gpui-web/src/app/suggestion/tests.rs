use std::time::Duration;

use dsh_client_ui_conversation::units::u119c::input_bar::SuggestionProbe;
use gpui::{Instant, Modifiers, TestAppContext, VisualTestContext, px, size};

use super::*;

const LONG: &str = "Run the full test suite again and fix what still fails. ";

fn start(cx: &mut TestAppContext) -> (gpui::Entity<Hero>, &mut VisualTestContext) {
    cx.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
    let (chat, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
    cx.simulate_resize(size(px(900.0), px(800.0)));
    (chat, cx)
}

fn offer(
    chat: &gpui::Entity<Hero>,
    cx: &mut VisualTestContext,
    session: &str,
    text: &str,
    at: Instant,
) {
    gpui::at_test_frame(at, || {
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some(session.to_owned());
            chat.turn.opening = true;
            chat.turn.draft.clear();
            chat.turn.draft_revision += 1;
            chat.prompt_suggestions
                .insert(session.to_owned(), text.to_owned());
            chat.sync_composer(window, cx);
            chat.focus_composer(window, cx);
            cx.notify();
        });
        cx.run_until_parked();
    });
    draw(cx, at);
}

fn draw(cx: &mut VisualTestContext, at: Instant) {
    gpui::at_test_frame(at, || {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        })
    });
}

fn probe(chat: &gpui::Entity<Hero>, cx: &mut VisualTestContext) -> SuggestionProbe {
    chat.read_with(cx, |chat, cx| chat.composer.read(cx).suggestion_probe())
}

fn draft(chat: &gpui::Entity<Hero>, cx: &mut VisualTestContext) -> String {
    chat.read_with(cx, |chat, _| chat.turn.draft.clone())
}

#[gpui::test]
fn one_arrival_and_then_no_more_frames(cx: &mut TestAppContext) {
    let (chat, cx) = start(cx);
    let at = Instant::now();
    offer(&chat, cx, "arrives", "Run the tests", at);
    assert!(probe(&chat, cx).moving);
    draw(cx, at + Duration::from_secs(2));
    let settled = probe(&chat, cx);
    assert!(!settled.moving);
    assert_eq!((settled.light_runs, settled.glow), (1, 0.6));
    assert_eq!(settled.lines.len(), 1);
}

#[gpui::test]
fn the_suggestion_can_be_taken_at_every_moment(cx: &mut TestAppContext) {
    let (chat, cx) = start(cx);
    for way in ["space", "tab", "click", "phone"] {
        for moment in [0, 100, 300, 700] {
            let at = Instant::now();
            offer(&chat, cx, &format!("{way}-{moment}"), "Run the tests", at);
            let now = at + Duration::from_millis(moment);
            draw(cx, now);
            let key = cx
                .debug_bounds("composer-suggestion-accept")
                .expect("the key");
            gpui::at_test_frame(now, || {
                match way {
                    "click" => cx.simulate_click(key.center(), Modifiers::none()),
                    "phone" => chat.update(cx, |chat, cx| {
                        let editor = chat.composer.read(cx).editor();
                        editor.update(cx, |editor, cx| editor.insert_text(" ", cx));
                    }),
                    key => cx.simulate_keystrokes(key),
                }
                cx.run_until_parked();
            });
            assert_eq!(draft(&chat, cx), "Run the tests", "{way} after {moment} ms");
        }
    }
}

#[gpui::test]
fn the_key_follows_the_last_word_and_the_text_stays_when_taken(cx: &mut TestAppContext) {
    let (chat, cx) = start(cx);
    let long = LONG.repeat(5);
    for width in [900.0, 420.0] {
        cx.simulate_resize(size(px(width), px(800.0)));
        for (turn, text) in ["Tests", LONG.trim_end(), long.trim_end()]
            .into_iter()
            .enumerate()
        {
            let at = Instant::now();
            offer(&chat, cx, &format!("place-{width}-{turn}"), text, at);
            draw(cx, at + Duration::from_secs(2));
            let shown = probe(&chat, cx);
            let (key, card) = (
                shown.key.expect("the key"),
                cx.debug_bounds("composer-card").unwrap(),
            );
            let (first, last) = (shown.lines[0], *shown.lines.last().unwrap());
            let own_line = key.top() >= last.bottom();
            if own_line {
                assert!(
                    (key.left() - first.left()).abs() < px(0.5),
                    "{key:?} {first:?}"
                );
            } else {
                assert!(
                    (key.left() - last.right() - px(8.0)).abs() < px(1.0),
                    "{key:?} {last:?}"
                );
                assert!(
                    (key.center().y - last.center().y).abs() < px(0.5),
                    "{key:?} {last:?}"
                );
            }
            assert!(
                key.right() <= card.right() && key.bottom() <= card.bottom(),
                "{key:?} {card:?}"
            );

            let place = chat.read_with(cx, |chat, cx| chat.composer.read(cx).text_place().1);
            assert!(
                (first.origin.x - place.x).abs() < px(0.5)
                    && (first.origin.y - place.y).abs() < px(0.5)
            );
            gpui::at_test_frame(at + Duration::from_secs(2), || {
                cx.simulate_keystrokes("tab");
                cx.run_until_parked();
            });
            draw(cx, at + Duration::from_secs(3));
            assert_eq!(draft(&chat, cx), text);
            let taken = cx.debug_bounds("composer-card").unwrap();
            let line_of_key = if own_line { first.size.height } else { px(0.0) };
            assert!(
                (card.size.height - line_of_key - taken.size.height).abs() < px(0.5),
                "{card:?} {taken:?}"
            );
        }
    }
}

#[gpui::test]
fn the_box_grows_without_stepping_back(cx: &mut TestAppContext) {
    let (chat, cx) = start(cx);
    cx.simulate_resize(size(px(420.0), px(800.0)));
    let at = Instant::now();
    offer(&chat, cx, "grows", LONG.repeat(5).trim_end(), at);
    let heights: Vec<_> = (0..=20)
        .map(|frame| {
            draw(cx, at + Duration::from_millis(frame * 20));
            cx.debug_bounds("composer-card").unwrap().size.height
        })
        .collect();
    assert!(
        heights.windows(2).all(|pair| pair[0] <= pair[1]),
        "{heights:?}"
    );
    assert!(heights[0] < heights[20], "{heights:?}");
}
