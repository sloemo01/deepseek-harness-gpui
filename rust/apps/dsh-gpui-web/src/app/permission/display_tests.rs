//! The real composer chip while a session becomes available before its projections.

use std::cell::RefCell;

use gpui::{
    Context, Entity, ParentElement, Render, Styled, TestAppContext, VisualTestContext, div, size,
};

use super::*;

#[derive(Debug, PartialEq)]
struct Chip {
    value: String,
    label: SharedString,
    glyph: Option<&'static str>,
    icon_only: bool,
    scope: u64,
    selected: Option<String>,
}

thread_local! {
    static DRAWN: RefCell<Option<Vec<Chip>>> = const { RefCell::new(None) };
}

pub(super) fn observe(
    value: &str,
    label: &SharedString,
    glyph: Option<&'static str>,
    icon_only: bool,
    scope: u64,
    selected: Option<&str>,
) {
    DRAWN.with_borrow_mut(|drawn| {
        if let Some(drawn) = drawn {
            drawn.push(Chip {
                value: value.to_owned(),
                label: label.clone(),
                glyph,
                icon_only,
                scope,
                selected: selected.map(str::to_owned),
            });
        }
    });
}

struct Fixture(Entity<Hero>);

impl Render for Fixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.read(cx).composer.clone())
    }
}

fn seat(window: &mut Window, cx: &mut Context<Fixture>) -> Fixture {
    let hero = cx.new(|cx| {
        let mut hero = Hero::new(window, cx);
        hero.settings.general.permission = Some(FULL.to_owned());
        hero.sync_composer(window, cx);
        hero
    });
    Fixture(hero)
}

fn paint(cx: &mut VisualTestContext, hero: &Entity<Hero>) -> Option<(Chip, Pixels)> {
    DRAWN.with_borrow_mut(|drawn| *drawn = Some(Vec::new()));
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
    let last = DRAWN.with_borrow_mut(|drawn| drawn.take().unwrap().pop())?;
    let width = hero.read_with(cx, |hero, _| hero.permission.anchor.get().size.width);
    Some((last, width))
}

#[gpui::test]
fn creating_a_session_does_not_flash_workspace_write(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1200.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    hero.update_in(cx, |hero, window, cx| hero.sync_composer(window, cx));
    let before = paint(cx, &hero).expect("start page access mode");
    assert_eq!(before.0.value, FULL);
    assert_eq!(before.0.glyph, Some("permission-full-access"));
    hero.update_in(cx, |hero, window, cx| {
        // Creation has answered; the session/projections reply has not.
        hero.turn.session = Some("new-chat".to_owned());
        hero.sync_composer(window, cx);
    });
    let (mut during, width) = paint(cx, &hero).unwrap();
    assert!(during.selected.is_none());
    during.selected = before.0.selected.clone();
    assert_eq!(
        (during, width),
        before,
        "an unanswered projection changes nothing"
    );
}

fn project(hero: &mut Hero, value: Option<&str>, revision: u64, success: bool) {
    hero.permission.projection_answer(revision, success);
    if success {
        hero.turn.projections.borrow_mut().permissions = Some(super::super::chat::Permissions {
            current_value: value.map(str::to_owned),
        });
    }
}

#[gpui::test]
fn a_stored_chat_carries_the_label_then_hands_it_over_without_morphing(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1200.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    hero.update_in(cx, |hero, window, cx| hero.sync_composer(window, cx));
    let (before, width) = paint(cx, &hero).unwrap();
    hero.update_in(cx, |hero, window, cx| {
        // Model exactly the local handoff of open_session, without starting Host reads.
        hero.turn = super::super::composer::Turn::new();
        hero.turn.session = Some("stored".into());
        hero.turn.opening = true;
        hero.permission.enter_chat();
        hero.sync_composer(window, cx);
        assert!(hero.session_permission().is_none());
    });
    let delayed = gpui::Instant::now() + std::time::Duration::from_millis(950);
    let (waiting, during) = gpui::at_test_frame(delayed, || paint(cx, &hero).unwrap());
    assert_eq!(
        (&waiting.value, waiting.scope, during),
        (&before.value, before.scope, width)
    );
    assert!(waiting.selected.is_none());
    hero.update_in(cx, |hero, window, cx| {
        project(hero, Some("read-only"), 0, true);
        hero.sync_composer(window, cx);
    });
    let (own, first) = gpui::at_test_frame(delayed, || paint(cx, &hero).unwrap());
    let (_, rest) = gpui::at_test_frame(delayed + std::time::Duration::from_millis(500), || {
        paint(cx, &hero).unwrap()
    });
    assert_eq!(own.value, "read-only");
    assert_eq!(own.selected.as_deref(), Some("read-only"));
    assert_ne!(own.scope, before.scope);
    assert_eq!(first, rest, "no transition from the other chat's letters");

    hero.update_in(cx, |hero, window, cx| {
        project(hero, None, 0, false);
        hero.sync_composer(window, cx);
    });
    assert!(paint(cx, &hero).is_none());
    hero.update_in(cx, |hero, window, cx| {
        project(hero, Some(FULL), 0, true);
        hero.sync_composer(window, cx);
    });
    assert_eq!(paint(cx, &hero).unwrap().0.value, FULL);
}

#[gpui::test]
fn a_pending_choice_and_its_acknowledgement_outrank_an_old_projection(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Light,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1200.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    hero.update_in(cx, |hero, window, cx| {
        // The start page has a selected mode, and creation reuses an old blank.
        hero.permission.pending = Some("read-only".into());
        hero.sync_composer(window, cx);
    });
    let chosen = paint(cx, &hero).unwrap().0;
    assert_eq!(chosen.value, "read-only");
    hero.update_in(cx, |hero, window, cx| {
        hero.turn.session = Some("blank".into());
        project(hero, Some(DEFAULT), 0, true);
        hero.sync_composer(window, cx);
        assert_eq!(hero.session_permission().as_deref(), Some(DEFAULT));
    });
    assert_eq!(paint(cx, &hero).unwrap().0.value, "read-only");
    hero.update_in(cx, |hero, window, cx| {
        hero.permission.pending = None;
        hero.permission.confirm_write("read-only".into());
        project(hero, Some(DEFAULT), 0, true);
        hero.sync_composer(window, cx);
    });
    let held = paint(cx, &hero).unwrap().0;
    assert_eq!(held.value, "read-only");
    assert_eq!(held.scope, chosen.scope);
    assert!(held.selected.is_none());
    hero.update_in(cx, |hero, window, cx| {
        project(
            hero,
            Some("read-only"),
            hero.permission.projection_request(),
            true,
        );
        hero.sync_composer(window, cx);
    });
    assert_eq!(
        paint(cx, &hero).unwrap().0.selected.as_deref(),
        Some("read-only")
    );
}

#[gpui::test]
fn a_pick_in_the_same_chat_still_animates_and_the_narrow_chip_keeps_its_shield(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Light,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1200.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    hero.update_in(cx, |hero, window, cx| {
        hero.turn.session = Some("open".into());
        project(hero, Some(FULL), 0, true);
        hero.sync_composer(window, cx);
    });
    let (before, before_width) = paint(cx, &hero).unwrap();
    hero.update_in(cx, |hero, window, cx| {
        hero.permission.saving = Some(DEFAULT.into());
        hero.sync_composer(window, cx);
    });
    let changed = gpui::Instant::now();
    let (picked, first) = gpui::at_test_frame(changed, || paint(cx, &hero).unwrap());
    let (_, rest) = gpui::at_test_frame(changed + std::time::Duration::from_millis(500), || {
        paint(cx, &hero).unwrap()
    });
    assert_eq!(picked.scope, before.scope);
    assert_eq!(picked.value, DEFAULT);
    assert_ne!(first, rest, "the actual same-chat pick morphs");
    assert!(rest > before_width);

    cx.simulate_resize(size(px(430.0), px(820.0)));
    hero.update_in(cx, |hero, window, cx| hero.sync_composer(window, cx));
    let (compact, _) = paint(cx, &hero).unwrap();
    assert!(compact.icon_only);
    assert_eq!(compact.glyph, Some("permission-workspace-write"));
}
