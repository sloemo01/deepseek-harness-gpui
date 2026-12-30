//! Keyless measurements of the shell, the transcript list and live-follow input.

mod heavy_sidebar;

use std::cell::Cell;
use std::rc::Rc;

use dsh_ui_prelude::navigation::{NavigationRow, SessionActivity, SessionDecoration, SessionRow};
use gpui::{
    AnyElement, App, IntoElement, ListOffset, TestAppContext, VisualTestContext, div, px, size,
};
use serde_json::{Value, json};

use super::{Hero, chat::ChatLine, composer::Turn};
use crate::stack_segment::measurement::{current, measured};

const FINISHED: &str = "Synthetic finished reply ";
const ARRIVALS: usize = 20;

#[derive(Clone, Copy, Debug, Default)]
struct Builds {
    finished: usize,
    live: usize,
    groups: usize,
    sidebar: usize,
    dock: usize,
    spinner: usize,
}

thread_local! {
    static BUILDS: Cell<Option<Builds>> = const { Cell::new(None) };
    static SPINNER_ZERO: Cell<Option<gpui::Instant>> = const { Cell::new(None) };
}

fn count(f: impl FnOnce(&mut Builds)) {
    BUILDS.with(|slot| {
        if let Some(mut builds) = slot.get() {
            f(&mut builds);
            slot.set(Some(builds));
        }
    });
}

fn spinner_time() -> Option<f64> {
    count(|builds| builds.spinner += 1);
    let from = SPINNER_ZERO.get().unwrap_or_else(gpui::frame_now);
    Some(
        gpui::frame_now()
            .saturating_duration_since(from)
            .as_secs_f64()
            * 1000.0,
    )
}

pub(super) fn note_line(line: &ChatLine) {
    count(|builds| match line {
        ChatLine::Assistant { text, .. } if text.starts_with(FINISHED) => builds.finished += 1,
        ChatLine::Live { .. } => builds.live += 1,
        ChatLine::Summary { key, .. } if key == "nested-wheel-fixture" => builds.groups += 1,
        _ => {}
    });
}

pub(super) fn note_dock_pane() {
    count(|builds| builds.dock += 1);
}

#[derive(Debug)]
struct SidebarCounter;

impl SessionDecoration for SidebarCounter {
    fn trailing(&self, _: &App) -> AnyElement {
        count(|builds| builds.sidebar += 1);
        div().into_any_element()
    }

    fn hover(&self, _: &App) -> AnyElement {
        div().into_any_element()
    }
}

#[derive(Debug)]
struct SidebarProbe(Rc<Cell<gpui::Point<gpui::Pixels>>>);

impl SessionDecoration for SidebarProbe {
    fn trailing(&self, _: &App) -> AnyElement {
        count(|builds| builds.sidebar += 1);
        let top = self.0.clone();
        gpui::canvas(|_, _, _| (), move |bounds, (), _, _| top.set(bounds.origin)).into_any_element()
    }

    fn hover(&self, _: &App) -> AnyElement {
        div().into_any_element()
    }
}

fn log(old_turns: usize, old_tool: bool) -> (Value, Vec<Value>) {
    let mut seq = 0;
    let mut event = |kind, data, append: bool| {
        let at = seq;
        seq += 1;
        let mut event = json!({"type":kind,"seq":at,"time":1_000+at,"data":data});
        if append {
            event["surfaceOp"] = json!("append");
        }
        json!({"type":"event","event":event})
    };
    let text = |label: String| json!([{"type":"text","text":label}]);
    let mut records = Vec::new();
    for turn in 1..=old_turns + 1 {
        records.push(event("turn/start", json!({"turn":turn}), false));
        records.push(event(
            "user/message",
            json!({"id":format!("u{turn}"),"role":"user","source":{"kind":"user"},
            "content":text(format!("Question {turn}"))}),
            true,
        ));
        if turn == 1 && old_tool {
            records.push(event("assistant/message", json!({"turn":1,"step":1,"message":{
                "source":{"kind":"model","provider":"fixture","model":"fixture"},"content":[{
                    "type":"tool-call","id":"older-read","name":"read","arguments":"{\"path\":\"older.txt\"}"}]}}), true));
        }
        if turn <= old_turns {
            records.push(event("assistant/message", json!({"turn":turn,"step":1,"stream":[],
                "message":{"id":format!("a{turn}"),"role":"assistant","source":{"kind":"model","provider":"fixture","model":"fixture"},
                    "content":text(format!("{FINISHED}{turn}"))}}), true));
            records.push(event(
                "turn/end",
                json!({"turn":turn,"reason":{"kind":"completed"}}),
                false,
            ));
        }
    }
    let snapshot = json!({"type":"snapshot","cursor":records.last().unwrap()["event"]["seq"],"hasMore":false,
        "records":records,"projections":{}});

    let live = old_turns + 1;
    let mut updates = Vec::new();
    for step in 1..=ARRIVALS / 5 {
        let id = format!("call-{step}");
        updates.push(event("step/start", json!({"turn":live,"step":step}), false));
        updates.push(event("assistant/message", json!({"turn":live,"step":step,"stream":[],
            "message":{"id":format!("live-{step}"),"role":"assistant","source":{"kind":"model","provider":"fixture","model":"fixture"},
                "content":[{"type":"tool-call","id":id,"name":"read","arguments":"{}"}]}}), true));
        updates.push(event(
            "tool/call",
            json!({"turn":live,"step":step,"callId":id,"name":"read"}),
            false,
        ));
        updates.push(event(
            "tool/result",
            json!({"turn":live,"step":step,"message":{"id":format!("r{step}"),
            "role":"tool","source":{"kind":"tool","callId":id},"content":text("Result".into())}}),
            true,
        ));
        updates.push(event("step/end", json!({"turn":live,"step":step}), false));
    }
    (snapshot, updates)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrollFixture {
    GroupWheel,
    GroupThumb,
    SidebarWheel,
    DockSplit,
    TurnRailWheel,
}

fn nested_scroll(cx: &mut TestAppContext, large: bool, input: ScrollFixture) {
    use super::{activity::{Step, StepKind}, steps::{self, Member, Seat}};
    use gpui::{Modifiers, MouseButton, ScrollDelta, ScrollWheelEvent, TouchPhase, point};

    const KEY: &str = "nested-wheel-fixture";
    let split = input == ScrollFixture::DockSplit;
    let drag = input == ScrollFixture::GroupThumb || split;
    let sidebar = input == ScrollFixture::SidebarWheel;
    let turn_rail = input == ScrollFixture::TurnRailWheel;
    let sessions = if sidebar { 96 } else { 12 };
    let (height, turns, members) = if large {
        (7600.0, 65, 2_000)
    } else if turn_rail {
        (1200.0, 144, 30)
    } else {
        (1200.0, 18, 30)
    };
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut hero = Hero::new(window, cx);
        hero.draft_restored = true;
        hero.model_catalog_pending = true;
        hero
    });
    cx.simulate_resize(size(px(if turn_rail { 2520.0 } else { 1806.0 }), px(height)));
    let at = gpui::Instant::now();
    SPINNER_ZERO.set(Some(at));
    let mut checkpoints = [0; 3];
    let mut peak_at = [0; 4];
    let mut totals = Builds::default();
    let mut edge = Builds::default();
    let row_position = Rc::new(Cell::new(point(px(0.0), px(0.0))));
    let usage = measured(|| {
        view.update_in(cx, |hero, window, cx| {
            hero.workspace_baseline_ready = true;
            hero.sessions.baseline_ready = true;
            hero.sessions.view.group_by = super::sidebar_view::GroupBy::Flat;
            hero.sessions.items = vec![serde_json::from_value(json!({"sessionId":"sidebar-0"})).unwrap()];
            hero.receive_session(log(turns, false).0, window, cx);
            let sample = ChatLine::Summary {
                key: KEY.into(), history_span: None, top: 0.0, kinds: vec![StepKind::Read],
                live: None, expanded: true, members: (0..members).map(|ix| Member {
                    key: format!("{KEY}:{ix}"), step: Step::new(StepKind::Read), expanded: false,
                    depth: 0, seat: Seat::Row, guides: Vec::new(),
                }).collect(),
            };
            hero.turn.lines.borrow_mut().insert(2, sample);
            hero.turn.list.splice(2..2, 1);
            hero.sessions.open = true;
            hero.sessions.list.update(cx, |list, cx| {
                let rows = (0..sessions).map(|index| NavigationRow::Session {
                    id: format!("sidebar-{index}").into(), title: format!("Sidebar chat {index}").into(), depth: 0,
                    row: SessionRow {
                        activity: if index == 0 { SessionActivity::Running } else { SessionActivity::Idle },
                        decoration: Some(if sidebar && index == 8 {
                            Rc::new(SidebarProbe(row_position.clone()))
                        } else {
                            Rc::new(SidebarCounter)
                        }), ..SessionRow::default()
                    },
                }).collect();
                list.replace_rows(rows, window, cx);
                list.set_spinner_clock(spinner_time);
            });
            hero.panels.show_redraw_fixture();
            if split {
                hero.panels.split_redraw_fixture();
            }
            hero.turn.follow.release();
            hero.turn.list.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.0) });
            cx.notify();
        });
        gpui::at_test_frame(at, || draw(cx));
        let settled = at + std::time::Duration::from_millis(360);
        gpui::at_test_frame(settled, || draw(cx));
        let handle = steps::fixture_scroll_handle(KEY).expect("the open group is drawn");
        let box_bounds = handle.bounds();
        let position = if turn_rail {
            cx.debug_bounds("conversation-turn-rail").expect("a wide chat has a turn rail").center()
        } else if split {
            crate::diagnostics::painted_dock_divider().expect("the dock divider painted").center()
        } else if sidebar {
            let row = row_position.get();
            assert!(row.x > px(60.0) && row.y > px(150.0), "the sidebar row painted: {row:?}");
            // Keep the probe in a different row from the pointer; hover actions
            // replace that row's trailing decoration while a mouse is on it.
            point(px(85.0), row.y + px(180.0))
        } else if drag {
            point(box_bounds.right() - px(dsh_ui_prelude::metrics::scrollbar::WIDTH / 2.0), box_bounds.top() + px(8.0))
        } else { box_bounds.center() };
        assert!(handle.max_offset().height > px(150.0));
        cx.simulate_mouse_move(position, None, Modifiers::default());
        gpui::at_test_frame(settled, || draw(cx));
        if drag {
            cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
            gpui::at_test_frame(settled, || draw(cx));
        }
        checkpoints[0] = current().retained;
        peak_at[0] = current().peak;
        let before = handle.offset().y;
        let transcript = view.read_with(cx, |hero, _| hero.turn.list.logical_scroll_top());
        let (rail_before, rail_max) = view.read_with(cx, |hero, _| hero.turn.rail.fixture_scroll());
        if turn_rail {
            assert!(rail_max > 260.0, "the rail is longer than the viewport");
        }
        let dy = if turn_rail && rail_max - rail_before < 122.0 { 6.0 } else { -6.0 };
        let sidebar_y = sidebar.then(|| row_position.get().y);
        let drag_delta = |step| if split {
            point(px(step), px(0.0))
        } else {
            point(px(0.0), px(step))
        };
        let release = |cx: &mut VisualTestContext| {
            gpui::at_test_frame(settled + std::time::Duration::from_millis(168), || {
                if split {
                    BUILDS.set(Some(Builds::default()));
                }
                cx.simulate_mouse_up(position + drag_delta(20.0), MouseButton::Left, Modifiers::default());
                if split {
                    let released = BUILDS.take().unwrap();
                    assert_eq!((released.finished, released.groups, released.sidebar), (0, 0, 0),
                        "releasing a divider without a text selection should not redraw unrelated panes");
                }
            });
        };
        let wheel = |cx: &mut VisualTestContext, dy, touch_phase| {
            cx.simulate_event(ScrollWheelEvent {
                position, delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
                modifiers: Modifiers::default(), touch_phase, wheel: true, ..Default::default()
            });
        };
        BUILDS.set(Some(Builds::default()));
        for frame in 0..20 {
            gpui::at_test_frame(settled + std::time::Duration::from_millis(8 * (frame + 1)), || {
                if drag {
                    cx.simulate_mouse_move(position + drag_delta((frame + 1) as f32), MouseButton::Left, Modifiers::default());
                } else {
                    wheel(cx, dy, if frame == 0 { TouchPhase::Started } else { TouchPhase::Moved });
                }
                draw(cx);
            });
        }
        totals = BUILDS.replace(None).unwrap();
        checkpoints[1] = current().retained;
        peak_at[1] = current().peak;
        if sidebar || split || turn_rail {
            if turn_rail {
                let (after, _) = view.read_with(cx, |hero, _| hero.turn.rail.fixture_scroll());
                assert_eq!(after, rail_before - 20.0 * dy);
                gpui::at_test_frame(settled + std::time::Duration::from_millis(168), || {
                    wheel(cx, rail_max, TouchPhase::Moved);
                    draw(cx);
                    assert_eq!(view.read_with(cx, |hero, _| hero.turn.rail.fixture_scroll().0), 0.0);
                });
                BUILDS.set(Some(Builds::default()));
                gpui::at_test_frame(settled + std::time::Duration::from_millis(176), || {
                    wheel(cx, 6.0, TouchPhase::Moved);
                    draw(cx);
                });
                edge = BUILDS.take().unwrap();
            } else if let Some(y) = sidebar_y {
                assert_eq!(y - row_position.get().y, px(120.0), "wheel at {position:?}; {totals:?}");
            } else {
                let after = crate::diagnostics::painted_dock_divider().unwrap().center();
                assert!((after.x - position.x - px(20.0)).abs() <= px(1.0), "divider moved with the pointer: {position:?} → {after:?}");
                release(cx);
            }
            assert_eq!(before, handle.offset().y);
            let after = view.read_with(cx, |hero, _| hero.turn.list.logical_scroll_top());
            assert_eq!(transcript.item_ix, after.item_ix);
            assert_eq!(transcript.offset_in_item, after.offset_in_item);
        } else if drag {
            assert!(before - handle.offset().y > px(20.0), "the held scrollbar moved the inner box");
            release(cx);
        } else {
            assert_eq!(before - handle.offset().y, px(120.0), "20 events reached the inner box");
        }
        peak_at[2] = current().peak;
        view.update_in(cx, |hero, window, cx| hero.open_session(None, window, cx));
        gpui::at_test_frame(settled + std::time::Duration::from_millis(480), || draw(cx));
        checkpoints[2] = current().retained;
        peak_at[3] = current().peak;
    });
    eprintln!("{input:?} ({turns} turns, {members} members): {totals:?}, retained={checkpoints:?}, peak={}; peak by phase={peak_at:?}", usage.peak);
    if sidebar {
        assert!(totals.sidebar >= 20, "redraw the moved sidebar");
        assert!(totals.finished <= 2 && totals.groups <= 2 && totals.dock <= 2,
            "the sidebar wheel rebuilt unrelated surfaces: {totals:?}");
    } else if turn_rail {
        eprintln!("turn rail at a scroll edge: {edge:?}");
        assert!(totals.finished <= 2 && totals.groups <= 2 && totals.sidebar <= 2 && totals.dock <= 1,
            "the turn rail rebuilt unrelated surfaces: {totals:?}");
        assert_eq!((edge.finished, edge.groups, edge.sidebar, edge.dock), (0, 0, 0, 0),
            "an outward wheel at the rail's upper edge is a no-op");
    } else if split {
        assert_eq!(totals.dock, 40, "both dock panes follow all 20 held moves");
        assert!(totals.finished <= 2 && totals.groups <= 2 && totals.sidebar <= 2,
            "the dock divider rebuilt unrelated surfaces: {totals:?}");
    } else {
        assert!(totals.groups >= 20);
        assert!(totals.finished <= 2 && totals.sidebar <= 2 && totals.dock <= 2,
            "the nested {input:?} rebuilt unrelated surfaces: {totals:?}");
    }
}

#[gpui::test]
fn wheel_inside_a_short_work_group_does_not_rebuild_the_shell(cx: &mut TestAppContext) {
    nested_scroll(cx, false, ScrollFixture::GroupWheel);
}

#[gpui::test]
fn wheel_inside_a_long_work_group_does_not_rebuild_the_shell(cx: &mut TestAppContext) {
    nested_scroll(cx, true, ScrollFixture::GroupWheel);
}

#[gpui::test]
fn dragging_a_short_work_group_scrollbar_reuses_unmoved_panes(cx: &mut TestAppContext) {
    nested_scroll(cx, false, ScrollFixture::GroupThumb);
}

#[gpui::test]
fn dragging_a_long_work_group_scrollbar_reuses_unmoved_panes(cx: &mut TestAppContext) {
    nested_scroll(cx, true, ScrollFixture::GroupThumb);
}

#[gpui::test]
fn wheel_in_the_sidebar_leaves_the_chat_and_dock_still(cx: &mut TestAppContext) {
    nested_scroll(cx, false, ScrollFixture::SidebarWheel);
}

#[gpui::test]
fn dragging_the_dock_divider_reuses_the_chat_and_sidebar(cx: &mut TestAppContext) {
    nested_scroll(cx, false, ScrollFixture::DockSplit);
}

#[gpui::test]
fn wheeling_the_turn_rail_reuses_the_chat_and_dock(cx: &mut TestAppContext) {
    nested_scroll(cx, false, ScrollFixture::TurnRailWheel);
}

#[gpui::test]
fn scrolling_draft_attachments_reuses_stationary_panes(cx: &mut TestAppContext) {
    use super::attachments::{Attachment, Upload};
    use gpui::{ScrollDelta, ScrollWheelEvent, TouchPhase, point};
    cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut hero = Hero::new(window, cx);
        hero.draft_restored = true;
        hero.model_catalog_pending = true;
        hero
    });
    cx.simulate_resize(size(px(1806.0), px(1200.0)));
    let at = gpui::Instant::now();
    let settled = at + std::time::Duration::from_millis(640);
    let mut counts = [Builds::default(); 2];
    let mut checkpoints = [0; 4];
    let usage = measured(|| {
        view.update_in(cx, |hero, window, cx| {
            hero.workspace_baseline_ready = true;
            hero.sessions.baseline_ready = true;
            hero.sessions.view.group_by = super::sidebar_view::GroupBy::Flat;
            hero.sessions.items = vec![serde_json::from_value(json!({"sessionId":"sidebar-0"})).unwrap()];
            hero.receive_session(log(18, false).0, window, cx);
            hero.sessions.open = true;
            hero.sessions.list.update(cx, |list, cx| {
                let rows = (0..12).map(|index| NavigationRow::Session {
                    id: format!("sidebar-{index}").into(), title: format!("Sidebar chat {index}").into(), depth: 0,
                    row: SessionRow { decoration: Some(Rc::new(SidebarCounter)), ..Default::default() },
                }).collect();
                list.replace_rows(rows, window, cx);
            });
            hero.panels.show_redraw_fixture();
            hero.turn.follow.release();
            hero.turn.list.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.0) });
            hero.turn.attachments = (0..24).map(|ix| Attachment {
                id: uuid::Uuid::from_u128(ix),
                file: crate::platform::file_from_bytes(&format!("sample-{ix}.txt"), "text/plain", vec![0]).unwrap(),
                state: Upload::Ready(format!("synthetic-{ix}")),
                edited: None,
            }).collect();
            hero.sync_composer(window, cx);
            cx.notify();
        });
        gpui::at_test_frame(at, || draw(cx));
        for frame in 1..35 {
            gpui::at_test_frame(at + std::time::Duration::from_millis(frame * 16), || cx.simulate_frame());
        }
        let handle = view.read_with(cx, |hero, _| hero.attachment_strip.fixture_handle());
        let pointer = || {
            let bounds = handle.bounds();
            point(bounds.left() + px(200.0), bounds.center().y)
        };
        let wheel = |cx: &mut VisualTestContext, delta, phase| {
            cx.simulate_event(ScrollWheelEvent {
                position: pointer(),
                delta: ScrollDelta::Pixels(point(px(delta), px(0.0))),
                touch_phase: phase,
                wheel: true,
                ..Default::default()
            });
        };
        // Reveal both arrows and paint their assets before measuring the
        // steady scroll. A cold icon's load completion may redraw any view.
        gpui::at_test_frame(at + std::time::Duration::from_millis(560), || {
            cx.simulate_mouse_move(pointer(), None, Default::default());
            wheel(cx, -20.0, TouchPhase::Started);
        });
        for ms in [576, 592, 608, 624] {
            gpui::at_test_frame(at + std::time::Duration::from_millis(ms), || {
                cx.simulate_frame();
                cx.run_until_parked();
            });
        }
        gpui::at_test_frame(settled, || {
            cx.simulate_frame();
            // Renew kept drawings once outside the sample, not when their
            // normal idle expiry first meets a wheel event.
            cx.update(|window, _| window.refresh());
        });
        assert!(handle.max_offset().width > px(400.0));
        let initial = handle.offset().x;
        let transcript = view.read_with(cx, |hero, _| hero.turn.list.logical_scroll_top());
        let at_frame = |ms| settled + std::time::Duration::from_millis(ms);
        checkpoints[0] = current().retained;
        BUILDS.set(Some(Builds::default()));
        for frame in 0..10 {
            gpui::at_test_frame(at_frame(8 * (frame + 1)), || {
                wheel(cx, -10.0, if frame == 0 { TouchPhase::Started } else { TouchPhase::Moved });
                cx.simulate_frame();
            });
        }
        counts[0] = BUILDS.take().unwrap();
        checkpoints[1] = current().retained;
        assert_eq!(initial - handle.offset().x, px(100.0), "rail at {:?}; {:?}", handle.bounds(), counts[0]);

        assert!(cx.debug_bounds("draft-attachment-right").is_some(), "the paging arrow paints");
        let before_page = handle.offset().x;
        gpui::at_test_frame(at_frame(88), || {
            // Use the same paging request as the arrow with motion enabled, so
            // the scheduled frames are independent of system motion settings.
            view.update_in(cx, |hero, window, _| {
                hero.attachment_strip.fixture_start_page();
                window.refresh();
            });
        });
        let page_target = view.read_with(cx, |hero, _| hero.attachment_strip.fixture_page_target());
        assert!(page_target.is_some(), "the rail is paging from {before_page}");
        BUILDS.set(Some(Builds::default()));
        gpui::at_test_frame(at_frame(96), || cx.simulate_frame());
        let first_page = handle.offset().x;
        for frame in 0..16 {
            gpui::at_test_frame(at_frame(104 + 8 * frame), || cx.simulate_frame());
        }
        counts[1] = BUILDS.take().unwrap();
        checkpoints[2] = current().retained;
        assert!(first_page <= before_page && handle.offset().x < first_page - px(100.0),
            "the attachment strip advances during scheduled paging frames: {before_page:?}, {first_page:?}, {:?} towards {page_target:?}", handle.offset().x);
        for frame in 0..32 {
            gpui::at_test_frame(at_frame(240 + frame * 16), || cx.simulate_frame());
        }
        assert_eq!(handle.offset().x, px(page_target.unwrap()), "paging settles at its target");
        assert!(view.read_with(cx, |hero, _| hero.attachment_strip.fixture_page_target()).is_none());
        let after = view.read_with(cx, |hero, _| hero.turn.list.logical_scroll_top());
        assert_eq!(transcript.item_ix, after.item_ix);
        assert_eq!(transcript.offset_in_item, after.offset_in_item);
        view.update_in(cx, |hero, window, cx| hero.open_session(None, window, cx));
        gpui::at_test_frame(at_frame(820), || draw(cx));
        checkpoints[3] = current().retained;
    });
    eprintln!("attachment wheel/paging: {counts:?}, retained={checkpoints:?}, peak={}", usage.peak);
    for builds in counts {
        assert!(builds.finished <= 2 && builds.sidebar <= 2 && builds.dock <= 1,
            "attachment scroll rebuilt unrelated surface: {builds:?}");
    }
}

fn rolling_scroll(
    cx: &mut TestAppContext,
    large: bool,
    force_full: bool,
) -> (Builds, Builds, [usize; 2]) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut hero = Hero::new(window, cx);
        hero.draft_restored = true;
        hero.model_catalog_pending = true;
        hero
    });
    // The regular row style has a minimum turn height. Keep at least 30
    // finished replies in sight without changing their spacing for the test.
    let (height, turns) = if large { (7600.0, 65) } else { (1200.0, 18) };
    cx.simulate_resize(size(px(1806.0), px(height)));
    let (snapshot, updates) = log(turns, false);
    let sidebar = (0..12)
        .map(|index| NavigationRow::Session {
            id: format!("sidebar-{index}").into(),
            title: format!("Sidebar chat {index}").into(),
            depth: 0,
            row: SessionRow {
                activity: if index == 0 {
                    SessionActivity::Running
                } else {
                    SessionActivity::Idle
                },
                decoration: Some(Rc::new(SidebarCounter)),
                ..Default::default()
            },
        })
        .collect();

    let mut first = Builds::default();
    let mut scrolling = Builds::default();
    let mut checkpoints = [0; 4];
    let mut state_uses = [0; 2];
    let opening = gpui::Instant::now();
    SPINNER_ZERO.set(Some(opening));
    let settled = opening + std::time::Duration::from_millis(300);
    let memory = measured(|| {
        view.update_in(cx, |hero, window, cx| {
            // Keep the sidebar in its settled list state, not the launch fade.
            hero.workspace_baseline_ready = true;
            hero.sessions.baseline_ready = true;
            hero.sessions.view.group_by = super::sidebar_view::GroupBy::Flat;
            hero.sessions.items =
                vec![serde_json::from_value(json!({"sessionId":"sidebar-0"})).unwrap()];
            hero.receive_session(snapshot, window, cx);
            hero.sessions.open = true;
            hero.sessions.list.update(cx, |list, cx| {
                list.replace_rows(sidebar, window, cx);
                list.set_spinner_clock(spinner_time);
            });
            hero.panels.show_redraw_fixture();
            hero.turn.follow.release();
            hero.turn.list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.0),
            });
            cx.notify();
        });
        gpui::at_test_frame(opening, || draw(cx));
        view.update_in(cx, |hero, window, _| {
            hero.turn.follow.release();
            hero.turn.list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.0),
            });
            window.refresh();
        });
        BUILDS.set(Some(Builds::default()));
        gpui::at_test_frame(settled, || {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            })
        });
        first = BUILDS.replace(Some(Builds::default())).unwrap();
        checkpoints[0] = current().retained;
        state_uses[0] = cx.update(|window, _| window.frame_state_uses());
        state_uses[1] = state_uses[0];
        for (index, frame) in updates.into_iter().enumerate() {
            let step_ended = frame["event"]["type"] == "step/end";
            view.update_in(cx, |hero, window, cx| {
                hero.turn.list.scroll_by(px(2.0));
                hero.receive_session(frame, window, cx);
                if step_ended {
                    // Apply the chrome changes of a successful unary reply
                    // without a connection to a Host or a model catalog.
                    hero.refresh_conversation_chrome("synthetic", json!({}), true, window, cx);
                }
            });
            let picture = settled + std::time::Duration::from_millis((index as u64 + 1) * 8);
            gpui::at_test_frame(picture, || {
                cx.update(|window, cx| {
                    if force_full {
                        window.refresh();
                    }
                    window.draw(cx).clear();
                    state_uses[1] = state_uses[1].max(window.frame_state_uses());
                })
            });
        }
        scrolling = BUILDS.take().unwrap();
        checkpoints[1] = current().retained;
        view.update_in(cx, |hero, _, cx| {
            let end = hero.turn.list.item_count();
            hero.turn.list.scroll_to(ListOffset {
                item_ix: end,
                offset_in_item: px(0.0),
            });
            cx.notify();
        });
        draw(cx);
        checkpoints[2] = current().retained;
        view.update_in(cx, |hero, window, cx| {
            hero.turn = Turn::new();
            hero.panels = Default::default();
            hero.sessions
                .list
                .update(cx, |list, cx| list.replace_rows(Vec::new(), window, cx));
            cx.notify();
        });
        draw(cx);
        checkpoints[3] = current().retained;
    });
    eprintln!(
        "{turns} turns; full {force_full}; initial {first:?}; during {ARRIVALS} arrivals {scrolling:?}; state uses initial/most {state_uses:?}; retained opened/older/bottom/closed {checkpoints:?}, peak {}",
        memory.peak
    );
    assert!(
        first.finished >= if large { 30 } else { 4 } && first.sidebar == 12 && first.dock == 1,
        "fixture did not show its expected contents"
    );
    assert!(
        scrolling.spinner > 0,
        "the spinner paints on kept as well as full frames"
    );
    (first, scrolling, state_uses)
}

#[gpui::test]
fn full_redraw_reference_for_live_scrolling(cx: &mut TestAppContext) {
    let (first, scrolling, _) = rolling_scroll(cx, true, true);
    assert!(scrolling.finished >= first.finished * (ARRIVALS - 1));
}

#[gpui::test]
fn arriving_steps_do_not_rebuild_finished_rows_or_unchanged_chrome(cx: &mut TestAppContext) {
    let (first, scrolling, uses) = rolling_scroll(cx, true, false);
    assert!(
        scrolling.finished < first.finished * 4 && scrolling.sidebar < 48 && scrolling.dock < 4,
        "unchanged visible content rebuilt during scrolling: {scrolling:?}"
    );
    assert!(
        uses[1] <= uses[0] * 2,
        "the same rows do not grow the state-use ranges: {uses:?}"
    );
}

#[gpui::test]
fn a_short_transcript_also_reuses_rows_during_live_scrolling(cx: &mut TestAppContext) {
    let (first, scrolling, uses) = rolling_scroll(cx, false, false);
    assert!(
        scrolling.finished < first.finished * 4 && scrolling.sidebar < 48 && scrolling.dock < 4
    );
    assert!(uses[1] <= uses[0] * 2);
}

#[gpui::test]
fn full_redraw_reference_for_a_short_transcript(cx: &mut TestAppContext) {
    let (first, scrolling, _) = rolling_scroll(cx, false, true);
    assert!(scrolling.finished >= first.finished * (ARRIVALS - 1));
}

#[gpui::test]
fn late_chat_details_and_new_preferences_replace_kept_rows(cx: &mut TestAppContext) {
    use dsh_client_ui_settings_general::units::u158b::general_controls::TranscriptViewMode;
    use dsh_ui_prelude::{Appearance, Catalog, Locale, Theme};

    cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
    let (snapshot, _) = log(12, true);
    let next = snapshot["cursor"].as_i64().unwrap() + 1;
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut hero = Hero::new(window, cx);
        hero.draft_restored = true;
        hero.turn.prefs.detail = TranscriptViewMode::Verbose;
        hero.receive_session(snapshot, window, cx);
        hero.turn.follow.release();
        hero.turn.list.scroll_to(ListOffset {
            item_ix: 0,
            offset_in_item: px(0.0),
        });
        hero
    });
    cx.simulate_resize(size(px(1100.0), px(900.0)));
    draw(cx);
    view.update_in(cx, |hero, window, cx| {
        hero.receive_session(json!({"type":"event","event":{"seq":next,"time":6000,"type":"tool/result","surfaceOp":"append","data":{
            "turn":1,"message":{"role":"tool","source":{"kind":"tool","callId":"older-read"},
                "content":[{"type":"text","text":"The older result is now ready."}]}}}}), window, cx);
    });
    draw(cx);
    BUILDS.set(Some(Builds::default()));
    view.update_in(cx, |hero, window, cx| {
        let feedback_key = {
            let lines = hero.turn.lines.borrow();
            let call = lines.iter().flat_map(|line| match line {
                ChatLine::Step { member, .. } => std::slice::from_ref(member),
                ChatLine::Summary { members, .. } => members.as_slice(),
                _ => &[],
            }).filter_map(|member| member.step.call.as_ref()).find(|call| call.call_id() == "older-read").unwrap();
            assert_eq!(call.result_seq(), Some(next));
            lines.iter().find_map(|line| match line {
                ChatLine::Actions { key, .. } => key.strip_suffix(":actions").map(str::to_owned), _ => None,
            }).unwrap()
        };
        hero.set_feedback(feedback_key, true, cx);
        assert!(hero.turn.lines.borrow().iter().any(|line| matches!(line, ChatLine::Actions { feedback: Some(true), .. })));

        hero.sessions.items.push(serde_json::from_value(json!({"sessionId":"synthetic"})).unwrap());
        hero.turn.session = Some("synthetic".to_owned());
        hero.receive_session(json!({"type":"event","event":{"seq":next+1,"time":6100,"type":"session/title", "data":{"title":"New title"}}}), window, cx);
        assert_eq!(hero.sessions.title_of("synthetic").unwrap(), "New title");
        hero.turn.session = None;
        hero.turn.prefs.font_size += 6.0;
        super::settings::adopt_cached(Some("light"), Some("zh"), cx);
        cx.refresh_windows();
    });
    draw(cx);
    assert!(BUILDS.take().unwrap().finished > 0);
    cx.update(|_, cx| {
        assert_eq!(cx.global::<Theme>().appearance, Appearance::Light);
        assert_ne!(cx.global::<Catalog>().locale(), Locale::En);
    });

    // The button is still a real clickable control while older rows are kept.
    draw(cx);
    let button = cx
        .debug_bounds("transcript-to-bottom")
        .expect("away from the bottom");
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    for _ in 0..64 {
        draw(cx);
    }
    assert!(view.read_with(cx, |hero, _| hero.turn.follow.is_following()));
    BUILDS.set(Some(Builds::default()));
    view.update_in(cx, |hero, window, cx| hero.redraw_turn_clock(window, cx));
    draw(cx);
    assert!(
        BUILDS.take().unwrap().live > 0,
        "the elapsed row updates at the bottom"
    );
    view.update_in(cx, |hero, window, cx| {
        hero.receive_session(
            json!({"type":"event","event":{"seq":next+2,"time":12000,"type":"turn/end","data":{
            "turn":13,"reason":{"kind":"completed"}}}}),
            window,
            cx,
        );
        assert!(!hero.turn_running());
        assert!(
            hero.turn
                .activity
                .duration(13)
                .is_some_and(|duration| duration > 10_000)
        );
        assert!(
            hero.turn
                .lines
                .borrow()
                .iter()
                .all(|line| !matches!(line, ChatLine::Live { .. }))
        );
    });
}
