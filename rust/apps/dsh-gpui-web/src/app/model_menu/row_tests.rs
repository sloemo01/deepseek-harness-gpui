//! Keyless first-open composer fixtures.

use std::cell::RefCell;

use gpui::{
    Context, Entity, ParentElement, Render, Styled, TestAppContext, VisualTestContext, div, px,
    size,
};
use serde_json::json;

use super::*;

type Labels = (String, Option<String>, u64);
thread_local! {
    static DRAWN: RefCell<Option<Vec<Labels>>> = const { RefCell::new(None) };
    static CHIP_LEFT: std::cell::Cell<gpui::Pixels> = const { std::cell::Cell::new(px(0.0)) };
}

pub(super) fn observe_bounds(bounds: gpui::Bounds<gpui::Pixels>) {
    CHIP_LEFT.set(bounds.left());
}

pub(super) fn observe(name: &str, effort: Option<&str>, scope: u64) {
    DRAWN.with_borrow_mut(|drawn| {
        if let Some(drawn) = drawn {
            drawn.push((name.to_owned(), effort.map(str::to_owned), scope));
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
    let hero =
        cx.new(|cx| {
            let mut hero = Hero::new(window, cx);
            *hero.model_catalog.borrow_mut() = Some(serde_json::from_value(json!({
            "default": { "provider": "fixture", "model": "alpha", "reasoningEffort": "low" },
            "groups": [{ "id": "fixture", "name": "Fixture", "models": [
                { "id": "alpha", "name": "Alpha", "reasoning": {
                    "defaultEffort": "low", "efforts": [{ "id": "low", "name": "Low" }]
                } },
                { "id": "beta", "name": "Stored Beta", "reasoning": {
                    "defaultEffort": "high", "efforts": [{ "id": "high", "name": "High" }]
                } }
            ] }]
        })).unwrap());
            hero.sync_composer(window, cx);
            hero
        });
    Fixture(hero)
}

fn paint(cx: &mut VisualTestContext) -> Option<Labels> {
    DRAWN.with_borrow_mut(|drawn| *drawn = Some(Vec::new()));
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
    DRAWN.with_borrow_mut(|drawn| drawn.take().unwrap().pop())
}

#[gpui::test]
fn first_open_never_presents_the_catalog_default_as_the_stored_model(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1180.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    hero.update_in(cx, |hero, window, cx| hero.sync_composer(window, cx));
    let start = paint(cx).unwrap();
    assert_eq!(start, ("Alpha".into(), Some("Low".into()), 0));
    hero.update_in(cx, |hero, window, cx| {
        hero.turn = super::super::composer::Turn::new();
        hero.turn.session = Some("stored".into());
        hero.turn.opening = true;
        hero.permission.enter_chat();
        hero.sync_composer(window, cx);
    });
    // Waiting may keep the old painted label. It must not re-resolve the
    // catalog default when the catalog changes while the read is held.
    hero.update_in(cx, |hero, window, cx| {
        let mut catalog = hero.model_catalog.borrow_mut();
        let default = &mut catalog.as_mut().unwrap().default;
        default.model = "beta".into();
        default.reasoning_effort = Some("high".into());
        drop(catalog);
        hero.sync_composer(window, cx);
    });
    assert_eq!(
        paint(cx),
        Some(start),
        "the held first read must not paint a new catalog guess"
    );
    hero.update_in(cx, |hero, window, cx| {
        hero.permission.projection_answer(0, false);
        hero.sync_composer(window, cx);
    });
    assert!(paint(cx).is_none(), "no model is known after the cold read fails");

    hero.update_in(cx, |hero, window, cx| {
        hero.turn.projections.borrow_mut().model_selection = Some(
            serde_json::from_value(json!({
                "next": { "provider": "fixture", "model": "beta", "reasoningEffort": "high" }
            }))
            .unwrap(),
        );
        hero.permission.projection_answer(0, true);
        hero.sync_composer(window, cx);
    });
    assert_eq!(
        paint(cx),
        Some(("Stored Beta".into(), Some("High".into()), 1))
    );
    hero.update_in(cx, |hero, window, cx| {
        hero.permission.projection_answer(0, false);
        hero.sync_composer(window, cx);
    });
    assert_eq!(
        paint(cx),
        Some(("Stored Beta".into(), Some("High".into()), 1)),
        "a failed refresh keeps the model already read for this chat"
    );
    hero.update_in(cx, |hero, window, cx| {
        hero.permission.projection_answer(0, true);
        hero.sync_composer(window, cx);
    });
    assert_eq!(paint(cx).unwrap().0, "Stored Beta");
}

#[gpui::test]
fn a_late_plan_does_not_take_its_full_width_on_the_first_frame(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    dsh_client_ui_core::spring::follow_clock(gpui::frame_now);
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1180.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    hero.update_in(cx, |hero, window, cx| {
        hero.turn.session = Some("stored".into());
        hero.turn.opening = true;
        hero.sync_composer(window, cx);
    });
    let room = |cx: &mut VisualTestContext| {
        hero.read_with(cx, |hero, cx| hero.composer.read(cx).model_space().get())
    };
    paint(cx);
    let before = room(cx);
    hero.update_in(cx, |hero, window, cx| {
        hero.turn.projections.borrow_mut().plan =
            Some(serde_json::from_value(json!({ "active": true })).unwrap());
        hero.sync_composer(window, cx);
    });
    let now = gpui::Instant::now();
    gpui::at_test_frame(now, || paint(cx));
    let first = room(cx);
    for frame in 1..=8 {
        gpui::at_test_frame(now + std::time::Duration::from_millis(frame * 80), || {
            paint(cx)
        });
    }
    let rest = room(cx);
    assert!(
        before - rest > 30.0,
        "the actual plan consumes space: {before} → {rest}"
    );
    assert!(
        before - first < (before - rest) * 0.3,
        "plan jumped into the model's room: {before} → {first} → {rest}"
    );
}

#[gpui::test]
fn a_wider_model_leaves_left_controls_in_place_when_there_is_room(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Light,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1180.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    let set_model = |hero: &mut Hero, id, effort| {
        let mut values = hero.turn.projections.borrow_mut();
        values.model_selection = Some(
            serde_json::from_value(json!({ "next": {
            "provider": "fixture", "model": id, "reasoningEffort": effort
        } }))
            .unwrap(),
        );
    };
    hero.update_in(cx, |hero, window, cx| {
        hero.turn.session = Some("same-session".into());
        hero.turn.opening = true;
        hero.permission.projection_answer(0, true);
        hero.turn.projections.borrow_mut().permissions = Some(super::super::chat::Permissions {
            current_value: Some("read-only".into()),
        });
        set_model(hero, "alpha", "low");
        hero.sync_composer(window, cx);
    });
    let start = gpui::Instant::now();
    gpui::at_test_frame(start, || paint(cx));
    // Measure after the independent access-label morph has settled.
    let now = start + std::time::Duration::from_millis(500);
    let before = gpui::at_test_frame(now, || paint(cx).unwrap());
    let anchor =
        |cx: &mut VisualTestContext| hero.read_with(cx, |hero, _| hero.permission.trigger_bounds());
    let left = anchor(cx);
    assert!(left.size.width > px(25.0));
    hero.update_in(cx, |hero, window, cx| {
        set_model(hero, "beta", "high");
        hero.sync_composer(window, cx);
    });
    let first = gpui::at_test_frame(now + std::time::Duration::from_millis(16), || {
        paint(cx).unwrap()
    });
    assert_eq!(
        first.2, before.2,
        "a same-chat choice keeps the label animation identity"
    );
    assert_eq!(first.0, "Stored Beta");
    assert_eq!(anchor(cx), left);
    gpui::at_test_frame(now + std::time::Duration::from_millis(500), || paint(cx));
    assert_eq!(anchor(cx), left);
}

#[gpui::test]
fn codex_speed_and_quota_enter_without_a_one_frame_jump(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    dsh_client_ui_core::spring::follow_clock(gpui::frame_now);
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1180.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    hero.update_in(cx, |hero, window, cx| {
        *hero.model_catalog.borrow_mut() = Some(
            serde_json::from_value(json!({
                "default": { "provider": "openai-codex", "model": "fixture" },
                "groups": [{ "id": "openai-codex", "name": "Codex", "models": [
                    { "id": "fixture", "name": "Codex fixture", "codex": { "supportsFast": true } }
                ] }]
            }))
            .unwrap(),
        );
        hero.turn.session = Some("stored-codex".into());
        hero.turn.projections.borrow_mut().model_selection = Some(
            serde_json::from_value(json!({
                "next": { "provider": "openai-codex", "model": "fixture" }
            }))
            .unwrap(),
        );
        hero.turn.opening = true;
        hero.quota.mode = "bar".into();
        hero.sync_composer(window, cx);
    });
    paint(cx).unwrap();
    let mut before = CHIP_LEFT.get();
    let start = gpui::Instant::now();
    for (index, signal) in ["speed", "quota"].into_iter().enumerate() {
        let now = start + std::time::Duration::from_millis(index as u64 * 720);
        gpui::at_test_frame(now, || {
            hero.update_in(cx, |hero, window, cx| {
                if signal == "speed" {
                    hero.turn.codex_picker.ready = true;
                    hero.turn.codex_picker.choices = serde_json::from_value(json!({ "speedShortcut": "icon" })).unwrap();
                } else {
                    hero.quota.fixture_reading(json!({ "windows": [{ "pool": "codex", "seconds": 18000, "remaining": 85 }] }));
                }
                hero.sync_composer(window, cx);
            });
            paint(cx);
        });
        let first = CHIP_LEFT.get();
        for frame in 1..=8 {
            gpui::at_test_frame(now + std::time::Duration::from_millis(frame * 80), || {
                paint(cx)
            });
        }
        let rest = CHIP_LEFT.get();
        assert!(
            before - rest > px(15.0),
            "{signal} took no width: {before:?} to {rest:?}"
        );
        assert!(
            before - first < px(12.0),
            "{signal} jumped straight to its width: {before:?} to {first:?} to {rest:?}"
        );
        before = rest;
    }
}

/// Leaving a subscription model takes the quota and the bolt out of the row. They
/// close over some frames, and the open picker stays where it is.
#[gpui::test]
fn leaving_codex_closes_its_seats_and_keeps_the_picker_in_place(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    dsh_client_ui_core::spring::follow_clock(gpui::frame_now);
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1180.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    let choose = |hero: &mut Hero, provider: &str, model: &str| {
        hero.turn.projections.borrow_mut().model_selection = Some(
            serde_json::from_value(json!({ "next": { "provider": provider, "model": model, "reasoningEffort": "high" } }))
                .unwrap(),
        );
    };
    let levels = json!({ "defaultEffort": "high", "efforts": [{ "id": "low", "name": "Low" }, { "id": "high", "name": "High" }] });
    let start = gpui::Instant::now();
    let at = |ms: u64| start + std::time::Duration::from_millis(ms);
    gpui::at_test_frame(at(0), || {
        hero.update_in(cx, |hero, window, cx| {
            *hero.model_catalog.borrow_mut() = Some(
                serde_json::from_value(json!({
                    "default": { "provider": "openai-codex", "model": "astra" },
                    "groups": [
                        { "id": "openai-codex", "name": "Codex", "models": [
                            { "id": "astra", "name": "Astra", "codex": { "supportsFast": true }, "reasoning": levels }
                        ] },
                        { "id": "fixture", "name": "Fixture", "models": [{ "id": "other", "name": "Other", "reasoning": levels }] }
                    ]
                }))
                .unwrap(),
            );
            hero.turn.session = Some("stored-codex".into());
            choose(hero, "openai-codex", "astra");
            hero.turn.opening = true;
            hero.quota.mode = "bar".into();
            hero.quota.fixture_reading(json!({ "windows": [{ "pool": "codex", "seconds": 18000, "remaining": 85 }] }));
            hero.turn.codex_picker.ready = true;
            hero.turn.codex_picker.choices = serde_json::from_value(json!({ "speedShortcut": "icon" })).unwrap();
            hero.sync_composer(window, cx);
        });
        paint(cx).unwrap();
    });
    for frame in 1..=12 {
        gpui::at_test_frame(at(frame * 60), || paint(cx));
    }
    gpui::at_test_frame(at(800), || {
        hero.update_in(cx, |hero, window, cx| hero.show_picker(window, cx));
        paint(cx);
    });
    for frame in 1..=10 {
        gpui::at_test_frame(at(800 + frame * 60), || paint(cx));
    }
    let picker = |cx: &mut VisualTestContext| cx.debug_bounds("composer-model-card").expect("the picker is open");
    let (left, card) = (CHIP_LEFT.get(), picker(cx));
    gpui::at_test_frame(at(1500), || {
        hero.update_in(cx, |hero, window, cx| {
            choose(hero, "fixture", "other");
            hero.sync_composer(window, cx);
        });
        paint(cx);
    });
    let mut last = left;
    let mut way = px(0.0);
    for frame in 0..=60 {
        gpui::at_test_frame(at(1500 + frame * 8), || paint(cx));
        let next = CHIP_LEFT.get();
        assert!((next - last).abs() < px(9.0), "the button jumps from {last:?} to {next:?} in frame {frame}");
        assert_eq!(picker(cx).right(), card.right(), "the picker moves in frame {frame}");
        way += (next - last).abs();
        last = next;
    }
    assert!(way > px(20.0), "the quota and the bolt gave their room back: {way:?}");
    assert!(motion::is_gone("composer-codex-quota") && motion::is_gone("composer-codex-speed"));
}

#[test]
fn short_level_names_are_short_and_never_the_same() {
    use dsh_ui_prelude::Locale::*;
    let level = |id: &str, name: &str| (Some(id.to_owned()), SharedString::from(name.to_owned()));
    let all = [
        level("off", "Off"), level("low", "Low"), level("medium", "Medium"), level("high", "High"),
        level("xhigh", "Extra high"), level("max", "Maximum"), level("ultra", "Ultra"), level("persistent", "Persistent"),
    ];
    assert_eq!(stop_names(&all, En), ["Off", "Low", "Med", "High", "XHigh", "Max", "Ultra", "Persistent"]);
    for locale in [En, Zh, Ja, Es, Fr, De, Ru, Pt] {
        let names = stop_names(&all, locale);
        assert!(names.iter().take(7).all(|name| name.chars().count() <= 7), "{names:?}");
        assert!(names.iter().enumerate().all(|(at, name)| !names[..at].contains(name)), "{names:?}");
    }
    // A level of its own keeps its name, and so do two that would share one.
    assert_eq!(stop_names(&[level("deep-think", "Deep think"), level("low", "Low")], En), ["Deep think", "Low"]);
    assert_eq!(stop_names(&[level("off", "Off"), level("none", "No thinking")], En), ["Off", "No thinking"]);
}

#[gpui::test]
fn late_agent_mode_and_pen_make_room_over_multiple_frames(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    dsh_client_ui_core::spring::follow_clock(gpui::frame_now);
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1180.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    hero.update_in(cx, |hero, window, cx| {
        hero.turn.session = Some("stored-modes".into());
        hero.turn.opening = true;
        hero.sync_composer(window, cx);
    });
    let room = |cx: &mut VisualTestContext| {
        hero.read_with(cx, |hero, cx| hero.composer.read(cx).model_space().get())
    };
    paint(cx);
    let mut before = room(cx);
    let start = gpui::Instant::now();
    let mut transitions = Vec::new();
    for (index, signal) in ["agent mode", "pen"].into_iter().enumerate() {
        let now = start + std::time::Duration::from_millis(index as u64 * 720);
        gpui::at_test_frame(now, || {
            hero.update_in(cx, |hero, window, cx| {
                if signal == "agent mode" {
                    super::super::composer_preset::fixture_roster();
                    *hero.turn.projections.borrow_mut() = serde_json::from_value(json!({
                        "sessionListMetadata": { "blank": false }, "agentPresetSelectable": true, "agentPreset": "standard"
                    })).unwrap();
                } else {
                    super::super::codex::sketch::FIXTURE_BOARDS_AVAILABLE.set(true);
                    hero.turn.codex_picker.choices = serde_json::from_value(json!({ "imageSketch": true, "imageEditing": true })).unwrap();
                }
                hero.sync_composer(window, cx);
            });
            cx.run_until_parked();
            paint(cx);
        });
        let first = room(cx);
        for frame in 1..=8 {
            gpui::at_test_frame(now + std::time::Duration::from_millis(frame * 80), || {
                paint(cx)
            });
        }
        let rest = room(cx);
        transitions.push((signal, before, first, rest));
        before = rest;
    }
    super::super::codex::sketch::FIXTURE_BOARDS_AVAILABLE.set(false);
    assert!(
        transitions
            .iter()
            .all(|(_, before, first, rest)| before - rest > 15.0
                && before - first < (before - rest) * 0.2),
        "expected both controls to grow from near zero: {transitions:?}"
    );
}

#[gpui::test]
fn fast_teamwork_and_ultracode_already_use_growing_marks(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    dsh_client_ui_core::spring::follow_clock(gpui::frame_now);
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1180.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    let start = gpui::Instant::now();
    for (index, (provider, mark)) in [
        ("openai-codex", "fast"),
        ("fixture", "teamwork"),
        ("claude-code", "ultracode"),
    ]
    .into_iter()
    .enumerate()
    {
        let base = start + std::time::Duration::from_millis(index as u64 * 1400);
        gpui::at_test_frame(base, || {
            hero.update_in(cx, |hero, window, cx| {
                *hero.model_catalog.borrow_mut() = Some(serde_json::from_value(json!({
                    "default": { "provider": provider, "model": "fixture" },
                    "groups": [{ "id": provider, "name": "Fixture", "models": [{
                        "id": "fixture", "name": "Fixture", "codex": { "supportsFast": true },
                        "reasoning": { "defaultEffort": "xhigh", "efforts": [{ "id": "xhigh", "name": "Extra high" }] }
                    }] }]
                })).unwrap());
                hero.turn.session = Some("mark-fixture".into());
                *hero.turn.projections.borrow_mut() = serde_json::from_value(json!({
                    "modelSelection": { "next": { "provider": provider, "model": "fixture" } },
                    "agentTeam": { "enabled": false }
                })).unwrap();
                hero.turn.codex_picker.choices = Default::default();
                hero.turn.opening = true;
                hero.sync_composer(window, cx);
            });
            paint(cx).expect("fixture model");
        });
        for frame in 1..=8 {
            gpui::at_test_frame(base + std::time::Duration::from_millis(frame * 80), || {
                paint(cx)
            });
        }
        let before = CHIP_LEFT.get();
        let now = base + std::time::Duration::from_millis(660);
        gpui::at_test_frame(now, || {
            hero.update_in(cx, |hero, window, cx| {
                match mark {
                    "fast" => {
                        hero.turn.codex_picker.ready = true;
                        hero.turn.codex_picker.choices =
                            serde_json::from_value(json!({ "speedMode": "fast" })).unwrap();
                    }
                    "teamwork" => {
                        hero.turn.projections.borrow_mut().agent_team =
                            Some(serde_json::from_value(json!({ "enabled": true })).unwrap())
                    }
                    _ => hero.turn.projections.borrow_mut().claude_ultracode = Some(true),
                }
                hero.sync_composer(window, cx);
            });
            paint(cx);
        });
        let first = CHIP_LEFT.get();
        for frame in 1..=8 {
            gpui::at_test_frame(now + std::time::Duration::from_millis(frame * 80), || {
                paint(cx)
            });
        }
        let rest = CHIP_LEFT.get();
        assert!(
            before - rest > px(10.0),
            "{mark} did not appear: {before:?} to {rest:?}"
        );
        assert!(
            before - first < px(8.0),
            "{mark} entered in one frame: {before:?} to {first:?} to {rest:?}"
        );
    }
}

#[gpui::test]
fn teamwork_stands_between_the_model_and_its_effort(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Light,
            dsh_ui_prelude::Locale::En,
        )
    });
    dsh_client_ui_core::spring::follow_clock(gpui::frame_now);
    let (view, cx) = cx.add_window_view(seat);
    cx.simulate_resize(size(px(1180.0), px(820.0)));
    let hero = view.read_with(cx, |view, _| view.0.clone());
    let start = gpui::Instant::now();
    gpui::at_test_frame(start, || {
        hero.update_in(cx, |hero, window, cx| {
            hero.turn.session = Some("team".into());
            *hero.turn.projections.borrow_mut() = serde_json::from_value(json!({
                "modelSelection": { "next": { "provider": "fixture", "model": "alpha", "reasoningEffort": "low" } },
                "agentTeam": { "enabled": true }
            }))
            .unwrap();
            hero.turn.opening = true;
            hero.sync_composer(window, cx);
        });
        paint(cx).expect("fixture model");
    });
    for frame in 1..=8 {
        gpui::at_test_frame(start + std::time::Duration::from_millis(frame * 80), || paint(cx));
    }
    let mark = cx.debug_bounds("composer-team-glyph").expect("team mark");
    let effort = cx.debug_bounds("composer-effort").expect("effort");
    assert!(mark.right() <= effort.left(), "{mark:?} {effort:?}");
}
