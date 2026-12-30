//! The Timeline panel in a window.

use dsh_experimental_timeline::units::u053b::records::TimelineView;
use dsh_experimental_timeline::units::u057b::panel::{PanelEvent, TimelinePanelView};
use dsh_experimental_timeline::units::u057b::store::TimelineTab;
use dsh_experimental_timeline::units::u057b::task_actions::PlaybackState;
use dsh_experimental_timeline::units::u057b::task_tree::TaskTreeEvent;
use gpui::{
    Bounds, Entity, Modifiers, Pixels, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext, point, px, size,
};
use serde_json::{Value, json};

mod heavy;

const NOTE: &str = "Picked the branches the Changes tab compares, then checked the list \
                    with a long name, a missing base and a repository without any remote";

fn task(id: &str, parent: Option<&str>, status: &str) -> Value {
    json!({
        "id": id, "parent": parent, "title": format!("{id}: a title that is longer than the panel is wide, so it has to end early"),
        "status": status, "done": [if status == "done" { 1 } else { 0 }, 1], "timeShare": 1, "remaining": null,
        "mode": "serial", "note": NOTE, "createdAt": 0, "updatedAt": 0,
    })
}

/// One plan with a group and `more` tasks after it.
fn plan(more: usize) -> TimelineView {
    let mut tasks = vec![
        task("group", None, "active"),
        task("first", Some("group"), "done"),
        task("second", Some("group"), "active"),
    ];
    tasks.extend((0..more).map(|index| task(&format!("more-{index}"), None, "pending")));
    serde_json::from_value(json!({
        "trees": [{ "id": "plan", "title": "DSH remaining rc.4 work", "description": "", "tasks": tasks, "createdAt": 0 }],
        "annotations": [], "activeTreeId": "plan", "reports": [], "error": null,
    }))
    .expect("view")
}

fn panel(view: TimelineView, cx: &mut gpui::Context<TimelinePanelView>) -> TimelinePanelView {
    let playback = PlaybackState { annotations: Default::default(), trees: view.trees.clone().into(), now: 60_000.0 };
    let mut panel = TimelinePanelView::new("session", playback, "en", cx);
    panel.view = Some(std::rc::Rc::new(view));
    panel.sidebar_expanded_visible = true;
    panel
}

fn setup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
}

/// A panel of 340 × 420 with one group and `more` tasks after it.
fn shown(cx: &mut TestAppContext, more: usize) -> (Entity<TimelinePanelView>, &mut VisualTestContext) {
    setup(cx);
    let view = plan(more);
    let (panel, cx) = cx.add_window_view(|_, cx| panel(view, cx));
    cx.simulate_resize(size(px(340.0), px(420.0)));
    cx.run_until_parked();
    (panel, cx)
}

fn widen(cx: &mut VisualTestContext, width: f32) {
    cx.simulate_resize(size(px(width), px(420.0)));
    cx.run_until_parked();
}

fn seen(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not drawn"))
}

fn press(cx: &mut VisualTestContext, at: gpui::Point<Pixels>) {
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

/// Text longer than its row ends early there, for tasks and for subtasks.
#[gpui::test]
fn long_notes_stay_on_one_line_inside_their_rows(cx: &mut TestAppContext) {
    let (_, cx) = shown(cx, 1);
    widen(cx, 460.0);
    let height = seen(cx, "timeline-row-more-0").size.height;
    assert!(height >= px(52.0) && height < px(60.0), "two lines of text, not {height}");
    for (row, note) in [
        ("timeline-row-group", "timeline-note-group"),
        ("timeline-row-first", "timeline-note-first"),
        ("timeline-row-more-0", "timeline-note-more-0"),
    ] {
        let (row, note) = (seen(cx, row), seen(cx, note));
        assert_eq!(row.size.height, height);
        assert_eq!(row.right(), px(444.0), "the row ends at the panel's padding");
        // The bar, the percentage and their gaps keep their room.
        assert!(note.right() <= row.right() - px(40.0 + 50.0 + 12.0 + 4.0), "{note:?} in {row:?}");
    }
    assert!(seen(cx, "timeline-row-first").left() > seen(cx, "timeline-row-group").left());
}

/// A narrow panel gives a title the room of its row's bar and a second line.
#[gpui::test]
fn a_narrow_panel_makes_room_for_titles(cx: &mut TestAppContext) {
    let (_, cx) = shown(cx, 1);
    let (row, note) = (seen(cx, "timeline-row-first"), seen(cx, "timeline-note-first"));
    assert!(row.size.height > px(60.0), "two lines of title over the note, not {}", row.size.height);
    assert_eq!(row.right(), px(324.0));
    assert!(note.right() > row.right() - px(40.0 + 50.0) && note.right() < row.right());
    widen(cx, 460.0);
    let wide = seen(cx, "timeline-row-first").size.height;
    assert!(wide < px(60.0), "one line again, not {wide}");
    widen(cx, 340.0);
    assert_eq!(seen(cx, "timeline-row-first"), row);
}

/// The menu opens over the plan, and closes without the same press opening it again.
#[gpui::test]
fn the_menu_covers_the_plan_instead_of_moving_it(cx: &mut TestAppContext) {
    let (panel, cx) = shown(cx, 1);
    let before = seen(cx, "timeline-row-group");
    let button = seen(cx, "timeline-tree-actions").center();
    // The window keeps the place of what it no longer draws, so this asks the panel.
    let open = |cx: &mut VisualTestContext| panel.update(cx, |panel, cx| panel.menu_open(cx));
    press(cx, button);
    let menu = seen(cx, "timeline-popup");
    assert!(open(cx));
    assert_eq!(seen(cx, "timeline-row-group"), before);
    assert!(menu.left() >= px(0.0) && menu.right() <= px(340.0));
    press(cx, button);
    assert!(!open(cx), "the second press closes it");
    press(cx, button);
    assert!(open(cx));
    press(cx, point(px(20.0), px(410.0)));
    assert!(!open(cx), "so does a press elsewhere");
    press(cx, button);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!open(cx), "and Escape");
    press(cx, button);
    assert!(panel.update(cx, |panel, cx| panel.close_menu(cx)), "the app's Escape finds the open menu");
    assert!(!panel.update(cx, |panel, cx| panel.close_menu(cx)), "and leaves the key alone without one");
    cx.run_until_parked();

    panel.update(cx, |panel, _| panel.take_events());
    press(cx, button);
    let delete = seen(cx, "timeline-popup-remove").center();
    press(cx, delete);
    let events = panel.update(cx, |panel, _| panel.take_events());
    assert_eq!(events, [PanelEvent::TaskTree(TaskTreeEvent::Remove("plan".into()))]);
    assert!(!open(cx));
    let plans = panel.update(cx, |panel, _| panel.view.as_ref().map_or(0, |view| view.trees.len()));
    assert_eq!(plans, 1, "the plan stays until the app deletes it");
}

/// A group's arrow hides its subtasks and shows them again, and so does the menu.
#[gpui::test]
fn a_group_folds_and_unfolds(cx: &mut TestAppContext) {
    let (_, cx) = shown(cx, 1);
    let row = seen(cx, "timeline-row-group");
    let arrow = point(row.left() + px(14.0), row.center().y);
    // The row below moves up to the group when the subtasks are gone.
    let below = |cx: &mut VisualTestContext| seen(cx, "timeline-row-more-0").top();
    let unfolded = below(cx);
    assert!(unfolded > row.bottom());
    press(cx, arrow);
    assert_eq!(below(cx), row.bottom());
    press(cx, arrow);
    assert_eq!(below(cx), unfolded);
    let button = seen(cx, "timeline-tree-actions").center();
    press(cx, button);
    let collapse = seen(cx, "timeline-popup-collapse").center();
    press(cx, collapse);
    assert_eq!(below(cx), row.bottom());
}

/// A plan longer than the panel scrolls to its last task.
#[gpui::test]
fn a_long_plan_scrolls(cx: &mut TestAppContext) {
    let (_, cx) = shown(cx, 14);
    assert!(seen(cx, "timeline-row-more-13").top() > px(420.0));
    cx.simulate_event(ScrollWheelEvent {
        position: point(px(170.0), px(300.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-5000.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(seen(cx, "timeline-row-more-13").bottom() <= px(420.0));
}

/// A pressed tab and a pressed task stay open when the panel draws again.
#[gpui::test]
fn tabs_and_tasks_open(cx: &mut TestAppContext) {
    let (panel, cx) = shown(cx, 1);
    let place = |cx: &mut VisualTestContext| {
        cx.refresh().expect("refresh");
        cx.run_until_parked();
        panel.update(cx, |panel, _| (panel.state.tab, panel.state.current_page().is_some()))
    };
    let title = seen(cx, "timeline-row-group").center();
    let tab = seen(cx, "timeline-tab-reports").center();
    press(cx, tab);
    assert_eq!(place(cx), (TimelineTab::Timeline, false));
    let tab = seen(cx, "timeline-tab-tasks").center();
    press(cx, tab);
    assert_eq!(place(cx), (TimelineTab::Tasks, false));
    press(cx, title);
    assert_eq!(place(cx), (TimelineTab::Tasks, true));
}

/// The plan's button asks once and waits; a failed request can be sent again.
#[gpui::test]
fn the_pause_button_asks_once(cx: &mut TestAppContext) {
    let (panel, cx) = shown(cx, 1);
    let button = seen(cx, "timeline-plan-playback");
    assert_eq!(button.size, size(px(30.0), px(30.0)));
    press(cx, button.center());
    press(cx, button.center());
    let sent = |events: Vec<PanelEvent>| {
        events.iter().filter(|event| matches!(event, PanelEvent::TaskTree(TaskTreeEvent::Request(_)))).count()
    };
    assert_eq!(sent(panel.update(cx, |panel, _| panel.take_events())), 1);
    panel.update(cx, |panel, cx| panel.control_settled(false, false, cx));
    cx.run_until_parked();
    let button = seen(cx, "timeline-plan-playback").center();
    press(cx, button);
    assert_eq!(sent(panel.update(cx, |panel, _| panel.take_events())), 1);
}

/// The panel under a tab strip, as the sidebar shows it.
struct Docked(Entity<TimelinePanelView>);

impl gpui::Render for Docked {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement as _, Styled as _};
        gpui::div().flex().flex_col().size_full().overflow_hidden()
            .child(gpui::div().flex_none().h(px(40.0)))
            .child(self.0.clone())
    }
}

/// The last task ends above the window's edge, and tasks far away are not built.
#[gpui::test]
fn a_long_plan_scrolls_to_its_last_task(cx: &mut TestAppContext) {
    setup(cx);
    let (_, cx) = cx.add_window_view(|_, cx| Docked(gpui::AppContext::new(cx, |cx| panel(plan(60), cx))));
    cx.simulate_resize(size(px(460.0), px(420.0)));
    cx.run_until_parked();
    for _ in 0..3 {
        cx.simulate_event(ScrollWheelEvent {
            position: point(px(200.0), px(300.0)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-9000.0))),
            ..Default::default()
        });
        cx.run_until_parked();
    }
    let last = seen(cx, "timeline-row-more-59");
    assert!(last.bottom() <= px(420.0 - 12.0) && last.bottom() > px(340.0), "{last:?}");
}
