use super::*;
use gpui::{Modifiers, ScrollDelta, ScrollWheelEvent, TouchPhase, point};
use std::time::Duration;

thread_local! {
    static PAINTS: Cell<Option<usize>> = const { Cell::new(None) };
}

#[derive(Debug)]
struct RowProbe(Option<Rc<Cell<gpui::Point<gpui::Pixels>>>>);

impl SessionDecoration for RowProbe {
    fn trailing(&self, _: &App) -> AnyElement {
        count(|builds| builds.sidebar += 1);
        let position = self.0.clone();
        gpui::canvas(
            |_, _, _| (),
            move |bounds, (), _, _| {
                if let Some(paints) = PAINTS.get() {
                    PAINTS.set(Some(paints + 1));
                }
                if let Some(position) = position {
                    position.set(bounds.origin);
                }
            },
        )
        .into_any_element()
    }

    fn hover(&self, cx: &App) -> AnyElement {
        self.trailing(cx)
    }
}

fn begin() {
    BUILDS.set(Some(Builds::default()));
    PAINTS.set(Some(0));
}

fn end() -> (Builds, usize) {
    (BUILDS.take().unwrap(), PAINTS.take().unwrap())
}

fn measure(cx: &mut TestAppContext, rows: usize) {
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
    cx.simulate_resize(size(px(1806.0), px(1000.0)));
    let at = gpui::Instant::now();
    let settled = at + Duration::from_millis(420);
    SPINNER_ZERO.set(Some(at));
    let start = Rc::new(Cell::new(point(px(0.0), px(0.0))));
    let last = Rc::new(Cell::new(point(px(0.0), px(0.0))));
    let mut checkpoints = [0; 4];
    let mut scroll = None;
    let mut arrivals = None;
    let mut edges = [None, None];
    let bytes = measured(|| {
        let (snapshot, updates) = log(18, false);
        gpui::at_test_frame(at, || {
            view.update_in(cx, |hero, window, cx| {
                hero.workspace_baseline_ready = true;
                hero.sessions.baseline_ready = true;
                hero.sessions.view.group_by = super::super::sidebar_view::GroupBy::Flat;
                hero.sessions.items =
                    vec![serde_json::from_value(json!({"sessionId": "heavy-sidebar-0"})).unwrap()];
                hero.receive_session(snapshot, window, cx);
                hero.sessions.open = true;
                hero.panels.show_redraw_fixture();
                hero.turn.follow.release();
                hero.turn.list.scroll_to(ListOffset {
                    item_ix: 0,
                    offset_in_item: px(0.0),
                });
                hero.sessions.list.update(cx, |list, cx| {
                    list.set_spinner_clock(spinner_time);
                    list.replace_rows(
                        (0..rows)
                            .map(|ix| NavigationRow::Session {
                                id: format!("heavy-sidebar-{ix}").into(),
                                title: format!("Synthetic conversation {ix}").into(),
                                depth: 0,
                                row: SessionRow {
                                    activity: if ix % 13 == 0 {
                                        SessionActivity::Running
                                    } else {
                                        SessionActivity::Idle
                                    },
                                    decoration: Some(Rc::new(RowProbe(if ix == 8 {
                                        Some(start.clone())
                                    } else if ix + 1 == rows {
                                        Some(last.clone())
                                    } else {
                                        None
                                    }))),
                                    ..SessionRow::default()
                                },
                            })
                            .collect(),
                        window,
                        cx,
                    );
                });
                cx.notify();
            })
        });
        gpui::at_test_frame(at, || draw(cx));
        gpui::at_test_frame(settled, || draw(cx));
        let row = start.get();
        assert!(
            row.x > px(60.0) && row.y > px(150.0),
            "the probe row is drawn at {row:?}"
        );
        let position = point(px(85.0), row.y + px(180.0));
        let wheel = |cx: &mut VisualTestContext, dy, phase| {
            cx.simulate_event(ScrollWheelEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
                modifiers: Modifiers::default(),
                touch_phase: phase,
                wheel: true,
                ..Default::default()
            })
        };
        cx.simulate_mouse_move(position, None, Modifiers::default());
        gpui::at_test_frame(settled, || draw(cx));
        checkpoints[0] = current().retained;
        let before = start.get().y;
        begin();
        for i in 0..8 {
            gpui::at_test_frame(settled + Duration::from_millis(8 * (i + 1)), || {
                wheel(
                    cx,
                    -6.0,
                    if i == 0 {
                        TouchPhase::Started
                    } else {
                        TouchPhase::Moved
                    },
                );
                draw(cx);
            });
        }
        scroll = Some(end());
        assert_eq!(
            before - start.get().y,
            px(48.0),
            "all eight wheels reach the sidebar"
        );
        checkpoints[1] = current().retained;
        begin();
        for (i, frame) in updates.into_iter().take(10).enumerate() {
            gpui::at_test_frame(settled + Duration::from_millis(80 + i as u64 * 8), || {
                view.update_in(cx, |hero, window, cx| {
                    hero.receive_session(frame, window, cx)
                });
                draw(cx);
            });
        }
        arrivals = Some(end());
        begin();
        gpui::at_test_frame(settled + Duration::from_millis(168), || {
            wheel(cx, -(rows as f32) * 45.0, TouchPhase::Moved);
            draw(cx);
        });
        edges[0] = Some(end());
        assert!(
            last.get().y > px(0.0) && last.get().y < px(1000.0),
            "bottom is reachable: {:?}",
            last.get()
        );
        checkpoints[2] = current().retained;
        begin();
        gpui::at_test_frame(settled + Duration::from_millis(176), || {
            wheel(cx, rows as f32 * 45.0, TouchPhase::Moved);
            draw(cx);
        });
        edges[1] = Some(end());
        assert!(
            (start.get().y - before).abs() < px(1.0),
            "top is reachable again"
        );
        gpui::at_test_frame(settled + Duration::from_millis(184), || {
            view.update_in(cx, |hero, window, cx| {
                hero.sessions.open = false;
                hero.turn = Turn::new();
                hero.panels = Default::default();
                hero.sessions
                    .list
                    .update(cx, |list, cx| list.replace_rows(Vec::new(), window, cx));
                cx.notify();
            });
            draw(cx);
        });
        gpui::at_test_frame(settled + Duration::from_millis(750), || draw(cx));
        checkpoints[3] = current().retained;
    });
    eprintln!(
        "sidebar {rows}: scroll/8={scroll:?}, adjacent arrivals/10={arrivals:?}, bottom/top={edges:?}, retained open/scroll/bottom/closed={checkpoints:?}, peak={}",
        bytes.peak
    );
    let (arrival_builds, _) = arrivals.unwrap();
    assert!(arrival_builds.spinner > 0, "visible session rings keep moving during arrivals");
    assert!(arrival_builds.spinner <= 60, "offscreen rings must not sample their phases: {arrival_builds:?}");
}

#[gpui::test]
fn sidebar_scroll_and_arrivals_with_96_chats(cx: &mut TestAppContext) {
    measure(cx, 96);
}

#[gpui::test]
#[ignore = "heavy sidebar measurement; run explicitly"]
fn sidebar_scroll_and_arrivals_with_2000_chats(cx: &mut TestAppContext) {
    measure(cx, 2_000);
}
