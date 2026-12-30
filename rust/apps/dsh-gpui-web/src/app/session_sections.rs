//! The sections of the Session panel and their order (rc.4 `SessionPanel.tsx`
//! and `sections.ts`). The reader moves a section by dragging its title row
//! above or below another one; Environment always comes first. The order holds
//! for every chat and every window of one Host.

use std::rc::Rc;

use dsh_client_ui_session_panel::units::u126b::{
    DropPlacement, ENVIRONMENT_SECTION_ID, SectionOrderSource, SectionReorder,
    SessionPanelSectionEntry, can_reorder, order_sections,
};
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::icons::icon;
use dsh_ui_prelude::locale::Localize;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, touch};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Div, DragMoveEvent, SharedString, Stateful, Window, div, point, px,
};

use super::Hero;
use super::shared_preferences::{self, SECTION_ORDER};

/// The scroller that holds the sections.
pub(super) const SCROLLER: &str = "session-panel";
/// Space beside the sections, on either side.
const PADDING: f32 = 8.0;
const CHANGE_REQUESTS: &str = "change-requests";
const SUBAGENTS: &str = "subagents";
const SHARED_TASKS: &str = "shared-tasks";
const BACKGROUND_JOBS: &str = "background-jobs";
const COMPUTER_USE: &str = "computer-use-apps";
/// Plugins' sections come after those of DSH.
const PLUGIN_ORDER: i32 = i32::MAX;
/// Where a plugin adds a section.
const PLUGIN_SLOT: &str = "conversation.session.panel.section";

/// The reader's order, and the drag under way.
pub(super) struct PanelSections {
    order: SectionOrderSource,
    reorder: SectionReorder,
}

impl PanelSections {
    /// The order this client saved last.
    pub(super) fn stored() -> Self {
        let chosen = shared_preferences::get(SECTION_ORDER)
            .and_then(|text| serde_json::from_str(&text).ok());
        let save = |order: &str| shared_preferences::set(SECTION_ORDER, order.to_owned());
        Self {
            order: SectionOrderSource::restore(chosen.as_ref(), Some(Rc::new(save))),
            reorder: SectionReorder::default(),
        }
    }
}

/// The section whose title row the pointer holds.
struct DraggedSection(String);

/// The copy of a title row under the pointer.
struct Ghost {
    label: SharedString,
    width: f32,
    /// How far the row begins left of what was grabbed.
    shift: f32,
}

impl gpui::Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div().relative().child(
            div()
                .absolute()
                .left(px(-self.shift))
                .top_0()
                .w(px(self.width))
                .rounded(px(radius::SM))
                .bg(p.alias_bg_layer_1)
                // The line it is about to land on stays visible under it.
                .opacity(0.6)
                .child(title_row(self.label.clone(), None, true, cx).child(grip(cx))),
        )
    }
}

/// One section as the panel draws it now.
struct Section {
    entry: SessionPanelSectionEntry,
    /// What its title row says at the end.
    trailing: String,
    body: AnyElement,
    /// A plugin's section without content is there, but takes no room.
    shown: bool,
}

/// The sections of DSH itself, in the order they have before the reader moves
/// one.
fn own_sections(cx: &App) -> Vec<SessionPanelSectionEntry> {
    [
        (
            ENVIRONMENT_SECTION_ID,
            cx.t("sessionPanel", "section.environment"),
            0,
        ),
        (
            CHANGE_REQUESTS,
            super::forge_panel::copy(cx).t("tab.title").into(),
            100,
        ),
        (SUBAGENTS, cx.t("subagent", "section.title"), 200),
        (SHARED_TASKS, cx.t("agent-team", "tasks"), 250),
        (BACKGROUND_JOBS, cx.t("job", "list.aria"), 300),
        (COMPUTER_USE, super::computer_apps::title(cx), 400),
    ]
    .into_iter()
    .map(|(id, label, order)| SessionPanelSectionEntry {
        id: id.into(),
        label: label.to_string(),
        order,
    })
    .collect()
}

/// The sections of DSH and then those of plugins.
fn all_sections(cx: &App) -> Vec<SessionPanelSectionEntry> {
    let mut sections = own_sections(cx);
    for entry in super::plugin_bridge::catalog_of(&[PLUGIN_SLOT]) {
        let (true, Some(id), Some(label)) = (entry.slot == PLUGIN_SLOT, entry.id, entry.label)
        else {
            continue;
        };
        if sections.iter().all(|section| section.id != id) {
            sections.push(SessionPanelSectionEntry {
                id,
                label,
                order: PLUGIN_ORDER,
            });
        }
    }
    sections
}

/// The title row of a section, `movable` with room for its grip.
fn title_row(
    label: impl Into<SharedString>,
    trailing: Option<Div>,
    movable: bool,
    cx: &App,
) -> Div {
    let p = cx.theme().palette;
    let grip_room = if movable && touch::is() {
        grip_size().0
    } else {
        6.0
    };
    div()
        .relative()
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .h(px(if movable { grip_size().1 } else { 24.0 }))
        .pl(px(6.0))
        .pr(px(grip_room))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .child(
            div()
                .flex_none()
                .max_w_full()
                .truncate()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(p.alias_label_secondary)
                .child(label.into()),
        )
        .children(trailing)
}

/// What a title row says at its end.
fn trailing(text: String, cx: &App) -> Option<Div> {
    let ink = cx.theme().palette.alias_label_tertiary;
    let text = (!text.is_empty()).then(|| div().min_w_0().truncate().text_color(ink).child(text));
    text.map(|text| div().flex().flex_1().min_w_0().justify_end().child(text))
}

/// Width and height of the grip.
fn grip_size() -> (f32, f32) {
    (touch::pick(24.0, 40.0), touch::pick(24.0, 36.0))
}

fn grip(cx: &App) -> Div {
    let (width, height) = grip_size();
    let p = cx.theme().palette;
    div()
        .absolute()
        .top_0()
        .right(px(touch::pick(2.0, 0.0)))
        .w(px(width))
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(radius::XS))
        .text_color(p.alias_label_tertiary)
        .hover(move |grip| grip.text_color(p.alias_label_primary))
        // This cursor also keeps a finger from scrolling the page with it.
        .cursor_grab()
        .child(icon("drag-handle-outline").size(14.0))
}

impl Hero {
    /// Take over the order another window saved.
    pub(super) fn reload_section_order(&mut self) {
        self.panel_sections = PanelSections::stored();
    }

    /// The place of each of DSH's own sections, first to last.
    pub(super) fn section_order(&self, cx: &App) -> Vec<String> {
        let sections = order_sections(&own_sections(cx), &self.panel_sections.order.preferred());
        sections.into_iter().map(|section| section.id).collect()
    }

    /// What the section `id` shows, or `None` while it has nothing.
    fn section_body(&self, id: &str, cx: &mut Context<Self>) -> Option<(String, AnyElement)> {
        let plain = |body: AnyElement| (String::new(), body);
        match id {
            ENVIRONMENT_SECTION_ID => self.environment_section(cx).map(plain),
            CHANGE_REQUESTS => self.change_requests_section(cx),
            SUBAGENTS => self.subagents_section(cx),
            SHARED_TASKS => self.team_section(cx),
            BACKGROUND_JOBS => {
                let view = self
                    .jobs_section()
                    .filter(|view| !view.read(cx).is_empty())?;
                Some(plain(view.into_any_element()))
            }
            COMPUTER_USE => self.computer_apps_section(cx).map(plain),
            _ => None,
        }
    }

    /// The sections in the reader's order, in a panel `width` wide.
    pub(super) fn session_sections(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let ordered = self.panel_sections.order.project(&all_sections(cx));
        let sections: Vec<Section> = ordered
            .into_iter()
            .filter_map(|entry| {
                if entry.order == PLUGIN_ORDER {
                    let (body, shown) = plugin_section(&entry.id);
                    return Some(Section {
                        entry,
                        trailing: String::new(),
                        body,
                        shown,
                    });
                }
                let (trailing, body) = self.section_body(&entry.id, cx)?;
                Some(Section {
                    entry,
                    trailing,
                    body,
                    shown: true,
                })
            })
            .collect();
        let shown = sections.iter().filter(|section| section.shown);
        let movable = shown
            .filter(|section| section.entry.id != ENVIRONMENT_SECTION_ID)
            .count();
        let first = sections.iter().position(|section| section.shown);
        div()
            .flex_none()
            .px(px(PADDING))
            .py(px(6.0))
            .on_drag_move::<DraggedSection>(cx.listener(
                |_, event: &DragMoveEvent<DraggedSection>, _, cx| {
                    scroll_at_edge(event.event.position, cx);
                },
            ))
            .on_drop::<DraggedSection>(cx.listener(|hero, _, _, cx| hero.drop_section(cx)))
            .children(sections.into_iter().enumerate().map(|(index, section)| {
                if section.shown {
                    self.section_frame(
                        section,
                        first == Some(index),
                        movable,
                        width - 2.0 * PADDING,
                        cx,
                    )
                } else {
                    section.body
                }
            }))
    }

    fn section_frame(
        &self,
        section: Section,
        first: bool,
        movable: usize,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let id = section.entry.id;
        // A drag that ended outside the panel leaves its marks behind.
        let reorder = cx
            .is_dragging::<DraggedSection>()
            .then_some(&self.panel_sections.reorder);
        let dragged = reorder.is_some_and(|reorder| reorder.dragged.as_ref() == Some(&id));
        let target = reorder.and_then(|reorder| reorder.target.as_ref());
        let line = target
            .filter(|(target, _)| *target == id)
            .map(|(_, placement)| {
                let line = div()
                    .debug_selector(|| "panel-drop-line".into())
                    .absolute()
                    .left(px(6.0))
                    .right(px(6.0))
                    .h(px(2.0))
                    .rounded(px(1.0))
                    .bg(p.alias_state_business_primary);
                match placement {
                    DropPlacement::Before => line.top(px(-1.0)),
                    DropPlacement::After => line.bottom(px(-2.0)),
                }
            });
        let title = if id == ENVIRONMENT_SECTION_ID {
            title_row(
                section.entry.label,
                trailing(section.trailing, cx),
                false,
                cx,
            )
            .into_any_element()
        } else {
            self.movable_title(
                &id,
                section.entry.label,
                section.trailing,
                dragged,
                movable,
                width,
                cx,
            )
            .into_any_element()
        };
        let selector = format!("panel-section-{id}");
        div()
            .debug_selector(move || selector)
            // Padding and not a margin, so that no gap between two sections
            // takes the line away.
            .when(!first, |section| section.pt(px(2.0)))
            .on_drag_move::<DraggedSection>(cx.listener(move |hero, event, _, cx| {
                hero.drag_over_section(&id, event, cx);
            }))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .pt(px(if first { 4.0 } else { 8.0 }))
                    .pb(px(6.0))
                    .when(!first, |section| {
                        section.border_t(hairline()).border_color(p.alias_border_l2)
                    })
                    .when(dragged, |section| section.opacity(0.5))
                    .child(title)
                    .child(section.body)
                    .children(line),
            )
            .into_any_element()
    }

    /// The title row that a mouse drags anywhere, and a finger by its grip.
    fn movable_title(
        &self,
        id: &str,
        label: String,
        text: String,
        dragged: bool,
        movable: usize,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let label = SharedString::from(label);
        let name = SharedString::from(format!("panel-title-{id}"));
        let selector = name.to_string();
        let moves = can_reorder(movable);
        // A mouse sees the grip in its place.
        let trailing =
            trailing(text, cx)
                .filter(|_| !dragged)
                .map(|trailing| match moves && !touch::is() {
                    true => trailing.group_hover(name.clone(), |text| text.opacity(0.0)),
                    false => trailing,
                });
        let row = title_row(label.clone(), trailing, true, cx)
            .id(name.clone())
            .group(name.clone())
            .debug_selector(move || selector);
        if !moves {
            return row;
        }
        let owner = cx.weak_entity();
        let from_grip = touch::is();
        let shift = if from_grip {
            width - grip_size().0
        } else {
            0.0
        };
        let start = move |section: &DraggedSection, _, _: &mut Window, cx: &mut App| {
            let _ = owner.update(cx, |hero, cx| {
                let reorder = &mut hero.panel_sections.reorder;
                reorder.end();
                reorder.drag_start(&section.0, movable);
                cx.notify();
            });
            cx.new(|_| Ghost {
                label: label.clone(),
                width,
                shift,
            })
        };
        let part = SharedString::from(format!("panel-grip-{id}"));
        let selector = part.to_string();
        let grip = grip(cx).id(part).debug_selector(move || selector);
        let section = DraggedSection(id.to_owned());
        if from_grip {
            return row.child(grip.on_drag(section, start));
        }
        let grip = if dragged {
            grip
        } else {
            touch::reveal(grip, name)
        };
        row.child(grip).on_drag(section, start)
    }

    fn drag_over_section(
        &mut self,
        id: &str,
        event: &DragMoveEvent<DraggedSection>,
        cx: &mut Context<Self>,
    ) {
        let (at, bounds) = (event.event.position, event.bounds);
        let [x, y, left, top, width, height] = [
            at.x,
            at.y,
            bounds.left(),
            bounds.top(),
            bounds.size.width,
            bounds.size.height,
        ]
        .map(f32::from);
        let reorder = &mut self.panel_sections.reorder;
        let before = reorder.target.clone();
        if bounds.contains(&at) {
            reorder.drag_over(id, y, top, height);
        } else {
            reorder.drag_leave(id, x, y, left, top, width, height);
        }
        if reorder.target != before {
            cx.notify();
        }
    }

    /// Put the dragged section where the line shows.
    fn drop_section(&mut self, cx: &mut Context<Self>) {
        let SectionReorder { dragged, target } = std::mem::take(&mut self.panel_sections.reorder);
        let (Some(dragged), Some((target, placement))) = (dragged, target) else {
            return;
        };
        let order = &self.panel_sections.order;
        let live = order.project(&all_sections(cx));
        if order.move_section(&live, &dragged, &target, placement.as_str()) {
            cx.notify();
        }
    }
}

/// Bring the sections past the end of a low panel under a pointer that holds
/// one there.
fn scroll_at_edge(at: gpui::Point<gpui::Pixels>, _: &mut App) {
    const EDGE: f32 = 24.0;
    let (handle, _) = super::tool_cards::scroller(SCROLLER);
    let view = handle.bounds();
    if at.x < view.left() || at.x > view.right() {
        return;
    }
    let step = if at.y < view.top() + px(EDGE) {
        px(8.0)
    } else if at.y > view.bottom() - px(EDGE) {
        px(-8.0)
    } else {
        return;
    };
    let offset = handle.offset();
    // Every move of a drag draws the window again.
    handle.set_offset(point(
        offset.x,
        (offset.y + step).clamp(-handle.max_offset().height, px(0.0)),
    ));
}

/// The content of a plugin's section, and whether it has any.
fn plugin_section(id: &str) -> (AnyElement, bool) {
    let surface = format!("session-panel-section:{id}");
    let height = super::plugin_bridge::measure(&surface).map_or(0.0, |(_, height)| height);
    let content =
        serde_json::json!({ "kind": "slot", "slot": PLUGIN_SLOT, "only": id }).to_string();
    let body = div()
        .w_full()
        .h(px(height.max(1.0)))
        .child(super::plugin_bridge::surface(surface, content));
    (body.into_any_element(), height > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_client_ui_subagent::units::u156a::{
        Activity, CatalogRow, ProjectionState, SubagentCatalogSnapshot, SubagentMode,
    };
    use dsh_ui_prelude::Locale;
    use gpui::{
        Bounds, Entity, Modifiers, MouseButton, Pixels, Point, Size, TestAppContext,
        VisualTestContext, size,
    };
    use serde_json::json;

    const JOBS: &str = "panel-section-background-jobs";
    const APPS: &str = "panel-section-computer-use-apps";
    const FOLDER: &str = "panel-section-environment";

    /// A chat in a folder, with two jobs, in a window with room for its panel.
    fn chat(cx: &mut TestAppContext) -> (Entity<Hero>, &mut VisualTestContext) {
        chat_in(cx, size(px(1500.0), px(900.0)))
    }

    fn chat_in(
        cx: &mut TestAppContext,
        window: Size<Pixels>,
    ) -> (Entity<Hero>, &mut VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
            super::super::computer_use::switched_on(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(window);
        cx.run_until_parked();
        hero.update_in(cx, |hero, window, cx| {
            hero.turn.session = Some("chat".to_owned());
            let turn = json!({"type": "event", "seq": 1, "time": 1, "event": {
                "type": "turn/start", "seq": 1, "time": 1, "data": {"turn": 1}, "surfaceOp": "append"}});
            let projections = json!({"workingDirectory": "/tmp/project"});
            hero.receive_session(json!({"type": "snapshot", "cursor": 1, "hasMore": false,
                "records": [turn], "projections": projections}), window, cx);
        });
        cx.run_until_parked();
        hero.update(cx, |hero, cx| {
            hero.turn.projections.borrow_mut().working_directory = Some("/tmp/project".into());
            let jobs = hero.jobs.as_ref().expect("the chat's jobs are followed");
            let job = |id: &str| {
                serde_json::from_value(json!({"id": id, "kind": "shell", "label": id,
                "status": "running", "startedAt": 1, "output": {"total": 0, "earliest": 0}}))
                .unwrap()
            };
            jobs.snapshot()
                .borrow_mut()
                .rows
                .insert("chat".into(), vec![job("one"), job("two")]);
            let (snapshot, view) = (jobs.snapshot().clone(), jobs.view().clone());
            view.update(cx, |view, cx| view.update(&snapshot.borrow(), cx));
            cx.notify();
        });
        cx.run_until_parked();
        (hero, cx)
    }

    fn use_application(hero: &Entity<Hero>, cx: &mut VisualTestContext) {
        hero.update(cx, |hero, cx| {
            hero.receive_computer_apps(
                "chat",
                json!([{"appId": "com.example.stand-in", "appName": "Stand-in",
                "lastUsedAt": 5, "status": "running"}]),
                cx,
            );
        });
        cx.run_until_parked();
    }

    fn there(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
        cx.debug_bounds(name)
            .unwrap_or_else(|| panic!("{name} is not there"))
    }

    fn move_to(cx: &mut VisualTestContext, at: Point<Pixels>, held: Option<MouseButton>) {
        cx.simulate_mouse_move(at, held, Modifiers::default());
        cx.run_until_parked();
    }

    /// Press at `from`, move to `to` and leave the button down.
    fn hold(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
        move_to(cx, from, None);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        move_to(cx, from + point(px(0.0), px(4.0)), Some(MouseButton::Left));
        move_to(cx, to - point(px(0.0), px(1.0)), Some(MouseButton::Left));
        move_to(cx, to, Some(MouseButton::Left));
    }

    fn let_go(cx: &mut VisualTestContext, at: Point<Pixels>) {
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    }

    /// The section that shows the line.
    fn target(hero: &Entity<Hero>, cx: &mut VisualTestContext) -> Option<String> {
        hero.read_with(cx, |hero, _| {
            let target = hero.panel_sections.reorder.target.clone();
            target.map(|(section, _)| section)
        })
    }

    fn saved() -> Option<Vec<String>> {
        serde_json::from_str(&shared_preferences::unsent(SECTION_ORDER)?).ok()
    }

    /// The upper half of a section, and the lower one.
    fn halves(section: Bounds<Pixels>) -> [Point<Pixels>; 2] {
        let near = px(6.0);
        [
            point(section.center().x, section.top() + near),
            point(section.center().x, section.bottom() - near),
        ]
    }

    #[gpui::test]
    fn a_section_dragged_by_its_title_lands_where_the_line_shows_and_stays(
        cx: &mut TestAppContext,
    ) {
        let (hero, cx) = chat(cx);
        use_application(&hero, cx);
        assert!(there(cx, FOLDER).bottom() <= there(cx, JOBS).top());
        assert!(there(cx, JOBS).bottom() <= there(cx, APPS).top());
        let island = |cx: &mut VisualTestContext| {
            hero.read_with(cx, |hero, cx| {
                let parts = hero.session_island(cx).into_iter();
                parts
                    .filter(|part| part.ongoing())
                    .map(|part| part.id)
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(island(cx), [BACKGROUND_JOBS, COMPUTER_USE]);

        let title = there(cx, "panel-title-computer-use-apps").center();
        let above = halves(there(cx, JOBS))[0];
        hold(cx, title, above);
        let line = there(cx, "panel-drop-line");
        assert!(
            (line.top() - there(cx, JOBS).top()).abs() <= px(3.0),
            "{line:?} {:?}",
            there(cx, JOBS)
        );
        assert_eq!(saved(), None, "nothing moves before the button is let go");
        let_go(cx, above);
        assert_eq!(target(&hero, cx), None);
        assert!(there(cx, FOLDER).bottom() <= there(cx, APPS).top());
        assert!(there(cx, APPS).bottom() <= there(cx, JOBS).top());
        assert_eq!(island(cx), [COMPUTER_USE, BACKGROUND_JOBS]);
        let order = saved().expect("the order is saved");
        let place = |id: &str| order.iter().position(|section| section == id);
        assert_eq!(place(ENVIRONMENT_SECTION_ID), Some(0));
        assert!(place(COMPUTER_USE) < place(BACKGROUND_JOBS), "{order:?}");

        // And below it again.
        let title = there(cx, "panel-title-computer-use-apps").center();
        let below = halves(there(cx, JOBS))[1];
        hold(cx, title, below);
        let_go(cx, below);
        assert_eq!(island(cx), [BACKGROUND_JOBS, COMPUTER_USE]);
    }

    /// A subagent at work, beside the two jobs of the chat.
    fn delegate(hero: &Entity<Hero>, cx: &mut VisualTestContext) {
        hero.update(cx, |hero, cx| {
            let child = CatalogRow {
                id: "child".into(),
                created_at: 1,
                mode: SubagentMode::Continuable,
                label: Some("Read the parser".into()),
                name: None,
                activity: Activity::Running,
            };
            let children = SubagentCatalogSnapshot {
                state: ProjectionState::Ready,
                error: None,
                entries: vec![child],
            };
            std::rc::Rc::make_mut(&mut hero.subagents.catalogs).insert("chat".into(), children);
            cx.notify();
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_smallest_window_keeps_the_button_that_opens_the_panel(cx: &mut TestAppContext) {
        let (hero, cx) = chat_in(cx, size(px(520.0), px(700.0)));
        use_application(&hero, cx);
        delegate(&hero, cx);
        let button = there(cx, "session-panel-toggle");
        assert!(button.right() < px(520.0), "{button:?}");
    }

    #[gpui::test]
    fn a_phone_keeps_the_title_beside_three_activities(cx: &mut TestAppContext) {
        let (hero, cx) = chat_in(cx, size(px(393.0), px(740.0)));
        dsh_ui_prelude::touch::set(true);
        let whole = there(cx, "conversation-title").size;
        use_application(&hero, cx);
        delegate(&hero, cx);
        let title = there(cx, "conversation-title");
        let panel = there(cx, "session-panel-toggle");
        let (more, right) = (
            there(cx, "conversation-more"),
            there(cx, "toggle-right-sidebar"),
        );
        dsh_ui_prelude::touch::set(false);
        assert_eq!(title.size, whole, "the title is not cut");
        assert!(title.right() <= panel.left() && panel.right() <= more.left() + px(2.0));
        assert_eq!(more.size, right.size);
        assert!(right.right() <= px(393.0), "{right:?}");
    }

    #[gpui::test]
    fn a_list_opened_beside_the_title_closes_when_the_window_gets_small(cx: &mut TestAppContext) {
        let (hero, cx) = chat(cx);
        delegate(&hero, cx);
        hero.update_in(cx, |hero, window, cx| {
            hero.toggle_activity(super::super::activity_bar::Popover::Jobs, window, cx);
            assert!(hero.activity_open());
        });
        cx.simulate_resize(size(px(520.0), px(700.0)));
        cx.run_until_parked();
        assert!(!hero.read_with(cx, |hero, _| hero.activity_open()));
    }

    #[gpui::test]
    fn a_narrow_chat_in_a_wide_window_keeps_its_title(cx: &mut TestAppContext) {
        let (hero, cx) = chat_in(cx, size(px(900.0), px(740.0)));
        let whole = there(cx, "conversation-title").size;
        hero.update_in(cx, |hero, window, cx| hero.toggle_right(window, cx));
        hero.update(cx, |hero, cx| {
            hero.panels.stop_slide();
            cx.notify();
        });
        cx.run_until_parked();
        delegate(&hero, cx);
        let column = hero.update_in(cx, |hero, window, _| hero.column_width(window));
        assert!((380.0..560.0).contains(&column), "{column}");
        hero.update_in(cx, |hero, window, cx| {
            hero.toggle_activity(super::super::activity_bar::Popover::Jobs, window, cx);
        });
        cx.run_until_parked();
        assert!(
            !hero.read_with(cx, |hero, _| hero.activity_open()),
            "no counts"
        );
        assert_eq!(there(cx, "conversation-title").size, whole);
        let edge = hero.read_with(cx, |hero, _| hero.sidebar_width()) + column;
        assert!(there(cx, "conversation-more").right() <= px(edge));
    }

    /// How often the window is told to draw within one minute.
    fn drawings(hero: &Entity<Hero>, cx: &mut VisualTestContext) -> usize {
        let count = std::rc::Rc::new(std::cell::Cell::new(0));
        let drawn = count.clone();
        let _watch = cx.update(|_, cx| cx.observe(hero, move |_, _| drawn.set(drawn.get() + 1)));
        cx.executor()
            .advance_clock(super::super::computer_apps::CLOCK);
        cx.run_until_parked();
        count.get()
    }

    #[gpui::test]
    fn an_open_panel_writes_the_times_anew_once_a_minute(cx: &mut TestAppContext) {
        let (hero, cx) = chat(cx);
        // A running job has a clock of its own, of one second.
        hero.update(cx, |hero, cx| {
            let jobs = hero.jobs.as_ref().unwrap();
            jobs.snapshot().borrow_mut().rows.clear();
            let (snapshot, view) = (jobs.snapshot().clone(), jobs.view().clone());
            view.update(cx, |view, cx| view.update(&snapshot.borrow(), cx));
        });
        let list = |status: &str| {
            json!([{"appId": "com.example.stand-in", "appName": "Stand-in",
                "lastUsedAt": 5, "status": status}])
        };
        hero.update(cx, |hero, cx| {
            hero.session_panel_pinned = false;
            hero.receive_computer_apps("chat", list("done"), cx);
        });
        cx.run_until_parked();
        // What starts with the window is over after a few minutes.
        for _ in 0..5 {
            drawings(&hero, cx);
        }
        let closed = drawings(&hero, cx);
        hero.update(cx, |hero, _| hero.session_panel_pinned = true);
        assert_eq!(drawings(&hero, cx), closed + 1, "beside the chat");
        cx.simulate_resize(size(px(700.0), px(700.0)));
        hero.update(cx, |hero, _| {
            hero.session_panel_pinned = false;
            hero.set_environment_overlay(true);
        });
        cx.run_until_parked();
        assert_eq!(drawings(&hero, cx), closed + 1, "over the chat");
        hero.update(cx, |hero, cx| {
            hero.receive_computer_apps("chat", list("inactive"), cx)
        });
        cx.run_until_parked();
        assert_eq!(drawings(&hero, cx), closed, "no application shows a time");
    }

    #[gpui::test]
    fn environment_stays_first(cx: &mut TestAppContext) {
        let (hero, cx) = chat(cx);
        use_application(&hero, cx);
        // Its own title row does not move.
        let folder = there(cx, FOLDER);
        let title = point(folder.center().x, folder.top() + px(14.0));
        let below = halves(there(cx, APPS))[1];
        hold(cx, title, below);
        assert!(!cx.update(|_, cx| cx.has_active_drag()));
        let_go(cx, below);
        assert_eq!(saved(), None);
        // What is dropped above it lands below it.
        let title = there(cx, "panel-title-computer-use-apps").center();
        let above = halves(there(cx, FOLDER))[0];
        hold(cx, title, above);
        assert!(there(cx, "panel-drop-line").top() > there(cx, FOLDER).center().y);
        let_go(cx, above);
        assert!(there(cx, FOLDER).bottom() <= there(cx, APPS).top());
        assert!(there(cx, APPS).bottom() <= there(cx, JOBS).top());
        assert_eq!(
            saved().expect("the order is saved")[..2],
            [ENVIRONMENT_SECTION_ID, COMPUTER_USE]
        );
    }

    #[gpui::test]
    fn a_section_alone_has_nothing_to_pass(cx: &mut TestAppContext) {
        let (_, cx) = chat(cx);
        assert!(
            cx.debug_bounds(APPS).is_none(),
            "computer use did nothing in this chat"
        );
        assert!(cx.debug_bounds("panel-grip-background-jobs").is_none());
        let title = there(cx, "panel-title-background-jobs").center();
        let above = halves(there(cx, FOLDER))[0];
        hold(cx, title, above);
        assert!(!cx.update(|_, cx| cx.has_active_drag()));
        let_go(cx, above);
        assert_eq!(saved(), None);
    }

    #[gpui::test]
    fn a_drag_let_go_beside_the_panel_changes_nothing(cx: &mut TestAppContext) {
        let (hero, cx) = chat(cx);
        use_application(&hero, cx);
        let title = there(cx, "panel-title-computer-use-apps").center();
        let above = halves(there(cx, JOBS))[0];
        hold(cx, title, above);
        let beside = point(px(300.0), px(400.0));
        assert_eq!(target(&hero, cx).as_deref(), Some(BACKGROUND_JOBS));
        move_to(cx, beside, Some(MouseButton::Left));
        assert_eq!(target(&hero, cx), None);
        let_go(cx, beside);
        assert_eq!(saved(), None);
        assert!(there(cx, JOBS).bottom() <= there(cx, APPS).top());
    }

    #[gpui::test]
    fn the_section_of_computer_use_has_a_row_for_the_application(cx: &mut TestAppContext) {
        let (hero, cx) = chat(cx);
        use_application(&hero, cx);
        let row = there(cx, "computer-app-com.example.stand-in");
        let section = there(cx, APPS);
        assert!(section.contains(&row.center()) && row.size.height >= px(28.0));
        // Another chat's answer that comes late is not this chat's.
        hero.update(cx, |hero, cx| {
            hero.receive_computer_apps("other", json!([]), cx);
            assert_eq!(hero.active_computer_apps(), 1);
            // Finished, it is still listed but not counted.
            let finished = json!([{"appId": "com.example.stand-in", "appName": "Stand-in",
                "lastUsedAt": 5, "status": "inactive"}]);
            hero.receive_computer_apps("chat", finished, cx);
            assert_eq!(hero.active_computer_apps(), 0);
            assert!(hero.computer_apps_section(cx).is_some());
        });
    }

    #[gpui::test]
    fn a_finger_moves_a_section_by_its_grip_alone(cx: &mut TestAppContext) {
        let (hero, cx) = chat(cx);
        touch::set(true);
        cx.simulate_resize(size(px(402.0), px(714.0)));
        hero.update(cx, |hero, cx| {
            hero.set_environment_overlay(true);
            cx.notify();
        });
        use_application(&hero, cx);
        let grip = there(cx, "panel-grip-computer-use-apps");
        assert!(
            grip.size.width >= px(40.0) && grip.size.height >= px(36.0),
            "{grip:?}"
        );
        let title = there(cx, "panel-title-computer-use-apps");
        assert!(title.contains(&grip.center()));
        // The rest of the row is there to scroll by.
        let above = halves(there(cx, JOBS))[0];
        hold(cx, point(title.left() + px(30.0), title.center().y), above);
        assert!(!cx.update(|_, cx| cx.has_active_drag()));
        let_go(cx, above);
        assert_eq!(saved(), None);
        hold(cx, grip.center(), above);
        assert!(cx.update(|_, cx| cx.has_active_drag()));
        let_go(cx, above);
        assert!(there(cx, APPS).bottom() <= there(cx, JOBS).top());
        assert!(saved().is_some());
        touch::set(false);
    }

    #[test]
    fn the_saved_order_holds_and_a_new_section_finds_its_place() {
        let own = |id: &str, order| SessionPanelSectionEntry {
            id: id.into(),
            label: id.into(),
            order,
        };
        let sections = [
            own(ENVIRONMENT_SECTION_ID, 0),
            own(SUBAGENTS, 200),
            own(BACKGROUND_JOBS, 300),
            own(COMPUTER_USE, 400),
        ];
        let saved = [COMPUTER_USE.to_owned(), SUBAGENTS.to_owned()];
        let order: Vec<_> = order_sections(&sections, &saved)
            .into_iter()
            .map(|section| section.id)
            .collect();
        assert_eq!(
            order,
            [
                ENVIRONMENT_SECTION_ID,
                COMPUTER_USE,
                SUBAGENTS,
                BACKGROUND_JOBS
            ]
        );
    }
}
