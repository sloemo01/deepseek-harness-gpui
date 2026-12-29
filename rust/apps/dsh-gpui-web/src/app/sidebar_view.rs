//! Sidebar View options (group, order, archive filter) and session search.
//!
//! View options persist in browser storage under the oracle key
//! `dsh.workspace.view.v5`. Search swaps the Workspaces header for a field
//! and lists the chats found until the field is cleared or closed.
//! While the sidebar is compact or hidden the search is a box instead, see
//! `quick_search`.

use dsh_ui_prelude::menu_style;
use dsh_client_ui_core::states::{normalized_workspace_search_query, search_skeleton_rows};
use dsh_client_ui_core::workspace::text_search::{Closeness, SearchKeys, TextSearchIndex, closeness};
use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::metrics::{motion::cubic_bezier, radius, sidebar, states as metrics};
use dsh_ui_prelude::{ActiveTheme, Localize, icon, locale::ns};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, Entity, Focusable, KeyDownEvent, MouseButton,
    SharedString, Subscription, Window, div, prelude::*, px,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::search_excerpt::{Marked, SearchHit};
use super::session_order::SessionOrders;
use super::{Hero, shared_preferences};
use crate::transport;

const MAX_RESULTS: usize = 50;
/// The rows of the search results that show a workspace, which are all as high.
const SEARCH_ROW: u64 = 0x5ea2_c401;
const SEARCH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(150);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum GroupBy {
    #[default]
    Workspace,
    #[serde(rename = "workspace-tree")]
    Tree,
    Flat,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum OrderBy {
    Manual,
    #[default]
    Updated,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum ArchiveFilter {
    #[default]
    #[serde(rename = "default")]
    Hide,
    #[serde(rename = "show")]
    All,
    Only,
}

/// The persisted subset of the oracle workspace view store.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct ViewOptions {
    pub(super) group_by: GroupBy,
    pub(super) order_by: OrderBy,
    pub(super) archived_filter: ArchiveFilter,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredView {
    #[serde(flatten)]
    options: ViewOptions,
    #[serde(default)]
    session_order_by_account: SessionOrders,
}

/// Press-guard id of the view options menu.
pub(super) const VIEW_MENU: &str = "view-menu";

fn storage() -> Option<crate::platform::Storage> {
    crate::platform::local_storage()
}

impl ViewOptions {
    pub(super) fn load() -> (Self, SessionOrders) {
        let stored: StoredView = shared_preferences::get(shared_preferences::SIDEBAR_VIEW)
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        (stored.options, stored.session_order_by_account)
    }

    pub(super) fn save(self, orders: &SessionOrders) {
        let stored = StoredView {
            options: self,
            session_order_by_account: orders.clone(),
        };
        if let Ok(text) = serde_json::to_string(&stored) {
            shared_preferences::set(shared_preferences::SIDEBAR_VIEW, text);
        }
    }
}

#[derive(Clone, Copy)]
enum ViewPick {
    Group(GroupBy),
    Order(OrderBy),
    Filter(ArchiveFilter),
    /// Starts selection mode.
    Select,
}

/// One message of `session/searchStream`.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(super) enum SearchFrame {
    /// Chats found since the last one, best first.
    Matches { items: Vec<SearchHit> },
    Done,
}

/// Open session search: its field, the last query and its matches.
pub(super) struct SessionSearch {
    pub(super) input: Entity<ComposerInput>,
    pub(super) query: String,
    generation: u64,
    pub(super) pending: bool,
    pub(super) hits: Vec<SearchHit>,
    /// `hits` are of the text before this one.
    stale: bool,
    /// The answer on its way; dropping it ends the search.
    answer: Option<transport::Mux>,
    /// Whether the field is open; it stays mounted while it closes.
    expanded: bool,
    /// Whether it is, or last was, the box in the middle of the window that
    /// stands in for the field of a compact or hidden sidebar.
    pub(super) floating: bool,
    /// The box's highlighted row, `None` for its first.
    pub(super) active: Option<super::quick_search::Place>,
    pub(super) scroll: gpui::ScrollHandle,
    /// How far the box's list scrolls to show the row a key went to, until the
    /// wheel takes over.
    pub(super) reveal: Option<f32>,
    /// The box's rows as last drawn, for frames that only scroll them.
    pub(super) rows: std::cell::Cell<Option<std::rc::Rc<[super::quick_search::Group]>>>,
    pub(super) scrolling: std::cell::Cell<bool>,
    /// Chats the box lists beyond the first ones, by workspace path.
    pub(super) more: std::collections::HashMap<SharedString, usize>,
    /// What had the focus before the box took it.
    before: Option<gpui::FocusHandle>,
    /// When `expanded` last flipped, in ms since the epoch; 0 lands without motion.
    flipped_at: f64,
    _changes: Subscription,
}

/// `.searchSlot` and `.sectionLabel` widths: 180 ms. Opacity: 120 ms.
const SEARCH_GROW_MS: f64 = 180.0;
const SEARCH_FADE_MS: f64 = 120.0;

thread_local! {
    /// Last laid-out width of the section header's content box.
    static HEADER_WIDTH: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

impl SessionSearch {
    pub(super) fn expanded(&self) -> bool {
        self.expanded
    }

    /// Open amounts of the grow (180 ms) and fade (120 ms) transitions, each
    /// 0 when closed and 1 when open, with `--ds-ease-in-out`.
    fn progress(&self, window: &Window) -> (f32, f32) {
        if self.floating {
            return (0.0, 0.0);
        }
        let elapsed = crate::platform::date_now() - self.flipped_at;
        if elapsed < SEARCH_GROW_MS && !super::motion::reduced() {
            window.request_frame_here();
        }
        let at = |ms: f64| {
            let t = if super::motion::reduced() { 1.0 } else { (elapsed / ms).clamp(0.0, 1.0) as f32 };
            let t = dsh_ui_prelude::metrics::motion::ease_in_out(t);
            if self.expanded { t } else { 1.0 - t }
        };
        (at(SEARCH_GROW_MS), at(SEARCH_FADE_MS))
    }

    /// Highlight the first row again, at the top of the list.
    fn restart_list(&mut self) {
        self.active = None;
        self.more.clear();
        self.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        self.reveal = None;
        self.rows.take();
        super::quick_search::jump();
    }

    pub(super) fn focused(&self, window: &gpui::Window, cx: &gpui::App) -> bool {
        self.input.read(cx).focus_handle(cx).is_focused(window)
    }
}

impl SessionSearch {
    /// Take a part of the server's answer to the text in the field.
    pub(super) fn answered(&mut self, frame: Result<SearchFrame, String>) {
        self.rows.take();
        if std::mem::take(&mut self.stale) {
            self.hits.clear();
        }
        match frame {
            Ok(SearchFrame::Matches { items }) => {
                self.hits.extend(items);
                self.hits.truncate(MAX_RESULTS);
            }
            Ok(SearchFrame::Done) => self.end_search(),
            Err(error) => {
                self.end_search();
                log::warn!("session/searchStream: {error}");
            }
        }
    }

    fn end_search(&mut self) {
        self.pending = false;
        self.answer = None;
    }

    /// What the search found in a chat's text.
    pub(super) fn excerpt(&self, id: &str) -> Option<Marked> {
        self.hits.iter().find(|hit| hit.session_id == id)?.excerpt()
    }
}

impl Hero {
    pub(super) fn toggle_view_menu(&mut self, cx: &mut Context<Self>) {
        self.sessions.view_menu = !self.sessions.view_menu;
        cx.notify();
    }

    pub(super) fn set_archive_filter(
        &mut self,
        filter: ArchiveFilter,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_view(ViewPick::Filter(filter), window, cx);
    }

    fn pick_view(&mut self, pick: ViewPick, window: &mut Window, cx: &mut Context<Self>) {
        match pick {
            ViewPick::Group(group) => self.sessions.view.group_by = group,
            ViewPick::Order(order) => self.set_order_by(order),
            ViewPick::Filter(filter) => {
                self.sessions.view.archived_filter = filter;
                // The answer holds only chats that were shown.
                if let Some(search) = self.sessions.search.as_mut() {
                    let query = std::mem::take(&mut search.query);
                    self.run_search(query, window, cx);
                }
            }
            ViewPick::Select => {
                self.sessions.view_menu = false;
                return self.enter_selection(window, cx);
            }
        }
        self.sessions.view.save(&self.sessions.orders);
        self.sessions.view_menu = false;
        self.sessions.list.update(cx, |list, _| list.settle_next());
        self.publish_sessions(window, cx);
    }

    /// Oracle View options menu anchored below its header button.
    pub(super) fn view_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.sessions.view_menu {
            return None;
        }
        let p = cx.theme().palette;
        let view = self.sessions.view;
        let owner = cx.weak_entity();
        let label = |key: &str| super::menu::label(cx.t(ns::WORKSPACE, key), cx);
        let separator = || super::menu::separator(cx);
        let item =
            |id: &'static str, glyph: &'static str, text: SharedString, selected: bool, pick: ViewPick| {
                let owner = owner.clone();
                super::menu::choice(id, glyph, text, selected, cx).on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |hero, cx| hero.pick_view(pick, window, cx));
                })
            };
        let menu = super::menu::card(cx)
            .min_w(px(220.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(label("groupBy.label"))
            .child(item(
                "view-group-workspace",
                "folder-close",
                cx.t(ns::WORKSPACE, "groupBy.workspace"),
                view.group_by == GroupBy::Workspace,
                ViewPick::Group(GroupBy::Workspace),
            ))
            .child(item(
                "view-group-tree",
                "workspace-tree-outline",
                cx.t(ns::WORKSPACE, "groupBy.workspaceTree"),
                view.group_by == GroupBy::Tree,
                ViewPick::Group(GroupBy::Tree),
            ))
            .child(item(
                "view-group-flat",
                "flat-list-outline",
                cx.t(ns::WORKSPACE, "groupBy.flat"),
                view.group_by == GroupBy::Flat,
                ViewPick::Group(GroupBy::Flat),
            ))
            .child(separator())
            .child(label("orderBy.label"))
            .child(item(
                "view-order-manual",
                "chevrons-up-down-outline",
                cx.t(ns::WORKSPACE, "orderBy.manual"),
                view.order_by == OrderBy::Manual,
                ViewPick::Order(OrderBy::Manual),
            ))
            .child(item(
                "view-order-updated",
                "clock-outline",
                cx.t(ns::WORKSPACE, "orderBy.updated"),
                view.order_by == OrderBy::Updated,
                ViewPick::Order(OrderBy::Updated),
            ))
            .child(separator())
            .child(label("filterBy.label"))
            .child(item(
                "view-filter-hide",
                "archive-off-outline",
                cx.t(ns::WORKSPACE, "viewOptions.hideArchived"),
                view.archived_filter == ArchiveFilter::Hide,
                ViewPick::Filter(ArchiveFilter::Hide),
            ))
            .child(item(
                "view-filter-all",
                "queue-outline",
                cx.t(ns::WORKSPACE, "viewOptions.showArchived"),
                view.archived_filter == ArchiveFilter::All,
                ViewPick::Filter(ArchiveFilter::All),
            ))
            .child(item(
                "view-filter-only",
                "archive-check-outline",
                cx.t(ns::WORKSPACE, "viewOptions.onlyArchived"),
                view.archived_filter == ArchiveFilter::Only,
                ViewPick::Filter(ArchiveFilter::Only),
            ))
            .child(separator())
            .child(item(
                "view-select",
                "check-circle-outline",
                super::session_select::select_label(cx),
                false,
                ViewPick::Select,
            ));
        let dismiss = cx.weak_entity();
        let button = self.sessions.view_button.get();
        let anchor = button.top_right() + gpui::point(px(0.0), button.size.height + px(menu_style::ANCHOR));
        Some(
            gpui::deferred(
                div()
                    .id("view-menu-scrim")
                    .absolute()
                    .inset_0()
                    .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                        super::press::dismissed(VIEW_MENU, event.position);
                        let _ = dismiss.update(cx, |hero, cx| {
                            hero.sessions.view_menu = false;
                            cx.notify();
                        });
                    })
                    .child(
                        // Oracle Menu align="end": under the button, right
                        // edges aligned.
                        gpui::anchored()
                            .anchor(gpui::Corner::TopRight)
                            .position(anchor)
                            .snap_to_window_with_margin(px(8.0))
                            .child(super::motion::menu("view-menu", menu)),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// Open the search: the field of an open sidebar, or the box in the middle of
    /// the window while the sidebar is compact, hidden or only slid over the chat.
    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let flipped_at = crate::platform::date_now();
        let floating = self.drawer() || !self.sidebar_open();
        // The box has a list to look through first; a tap on its field brings
        // the keyboard.
        if !floating {
            window.open_soft_keyboard();
        }
        if floating {
            self.close_drawer(window, cx);
        }
        let before = window.focused(cx);
        let placeholder = if floating {
            super::quick_search::placeholder(cx)
        } else {
            cx.t(ns::WORKSPACE, "search.placeholder")
        };
        if let Some(search) = self.sessions.search.as_mut() {
            if !search.expanded || search.floating != floating {
                search.input.update(cx, |input, cx| input.set_placeholder(placeholder, cx));
                if !search.expanded {
                    search.before = before;
                }
                search.expanded = true;
                search.flipped_at = flipped_at;
                search.floating = floating;
                if floating {
                    super::quick_search::settle();
                }
                cx.notify();
            }
            window.focus(&search.input.read(cx).focus_handle(cx));
            return;
        }
        if floating {
            super::quick_search::settle();
        }
        let input = cx.new(|cx| ComposerInput::new(Draft::new(""), placeholder, cx));
        let changes = cx.subscribe_in(&input, window, |hero, input, event, window, cx| {
            if let ComposerInputEvent::DraftChanged = event {
                let query = normalized_workspace_search_query(input.read(cx).draft().text());
                hero.run_search(query, window, cx);
            }
        });
        window.focus(&input.read(cx).focus_handle(cx));
        self.sessions.search = Some(SessionSearch {
            input,
            query: String::new(),
            generation: 0,
            pending: false,
            hits: Vec::new(),
            stale: false,
            answer: None,
            expanded: true,
            floating,
            active: None,
            scroll: Default::default(),
            reveal: None,
            rows: Default::default(),
            scrolling: Default::default(),
            more: Default::default(),
            before,
            flipped_at,
            _changes: changes,
        });
        cx.notify();
    }

    /// Empty the field and collapse it back into the search button.
    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = self.sessions.search.as_mut() else {
            return;
        };
        if search.expanded {
            search.expanded = false;
            search.flipped_at = crate::platform::date_now();
        }
        search.query.clear();
        search.generation += 1;
        search.end_search();
        search.hits.clear();
        search.restart_list();
        let before = search.before.take().filter(|_| search.floating);
        if search.focused(window, cx) {
            match before {
                Some(before) => window.focus(&before),
                None => window.blur(),
            }
        }
        search.input.update(cx, |input, cx| input.set_draft(Draft::new(""), cx));
        cx.notify();
    }

    /// Empty the open field and stay in it.
    pub(super) fn empty_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = &self.sessions.search {
            search.input.clone().update(cx, |input, cx| input.set_draft(Draft::new(""), cx));
            self.run_search(String::new(), window, cx);
            window.keep_soft_keyboard();
            self.focus_search(window, cx);
        }
    }

    pub(super) fn focus_search(&self, window: &mut Window, cx: &gpui::App) {
        if let Some(search) = &self.sessions.search {
            window.focus(&search.input.read(cx).focus_handle(cx));
        }
    }

    fn run_search(&mut self, query: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = self.sessions.search.as_mut() else {
            return;
        };
        if search.query == query {
            return;
        }
        // The chats found by their text stay while the next letter of the same word
        // is searched: the list would shrink and grow with each.
        search.stale = !query.is_empty() && (query.starts_with(&search.query) || search.query.starts_with(&query));
        if !search.stale {
            search.hits.clear();
        }
        search.answer = None;
        search.query.clone_from(&query);
        search.generation += 1;
        let generation = search.generation;
        let input_id = search.input.entity_id();
        search.restart_list();
        search.pending = !query.is_empty();
        cx.notify();
        if query.is_empty() {
            return;
        }
        cx.spawn_in(window, async move |owner, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            if !owner
                .update(cx, |hero, _| {
                    hero.sessions.search.as_ref().is_some_and(|search| {
                        search.input.entity_id() == input_id && search.generation == generation
                    })
                })
                .unwrap_or(false)
            {
                return;
            }
            let _ = owner.update(cx, |hero, cx| hero.ask_search(query, generation, cx));
        })
        .detach();
    }

    /// Look for `query` in the chats' text and take the answer as it comes.
    fn ask_search(&mut self, query: String, generation: u64, cx: &mut Context<Self>) {
        let archived = match self.sessions.view.archived_filter {
            ArchiveFilter::Hide => "exclude",
            ArchiveFilter::All => "include",
            ArchiveFilter::Only => "only",
        };
        let owner = cx.weak_entity();
        let cx_here = cx.to_async();
        let take = std::rc::Rc::new(move |frame: Result<SearchFrame, String>| {
            let _ = owner.update(&mut cx_here.clone(), |hero, cx| {
                let search = hero.sessions.search.as_mut().filter(|search| search.generation == generation && search.pending);
                if let Some(search) = search {
                    search.answered(frame);
                    cx.notify();
                }
            });
        });
        let (failed, ended) = (take.clone(), take.clone());
        let answer = transport::Mux::open_finite(
            "session/searchStream",
            json!({ "request": { "query": query, "archived": archived, "expanded": true } }),
            {
                let take = take.clone();
                move |frame| take(serde_json::from_value(frame).map_err(|error| error.to_string()))
            },
            move |error| failed(Err(error)),
            move || ended(Ok(SearchFrame::Done)),
        );
        if let Some(search) = self.sessions.search.as_mut() {
            match answer {
                Ok(answer) => search.answer = Some(answer),
                Err(error) => search.answered(Err(error)),
            }
        }
        cx.notify();
    }

    /// The Workspaces section header: title, the search control and the view
    /// and add buttons. Opening search grows the field out of its button over
    /// 180 ms while the title and the buttons shrink, slide 4 px and fade over
    /// 120 ms; closing reverses it.
    pub(super) fn section_header(
        &self,
        title: SharedString,
        enter_opacity: f32,
        actions: Vec<AnyElement>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let search = self.sessions.search.as_ref();
        let expanded = search.is_some_and(|search| search.expanded && !search.floating);
        let (grow, fade) = search.map_or((0.0, 0.0), |search| search.progress(window));
        let lerp = |from: f32, to: f32| from + (to - from) * grow;
        // `.sectionHeader` against `:has(.searchExpanded)`: 12 px left padding
        // and 1 px right padding closed, 4 px on both sides open.
        let (pad_left, pad_right) = (lerp(12.0, 4.0), lerp(1.0, 4.0));
        let width = HEADER_WIDTH.get();
        let slot_max = if width > 0.0 { 28.0 + (width - 28.0).max(0.0) * grow } else if expanded { f32::MAX } else { 28.0 };
        let collapsed = expanded && grow >= 1.0;
        // `.search` transitions only its border colour, from `currentColor`;
        // the border, height and radius of `.searchExpanded` apply at once.
        let (from, to) = (p.alias_label_secondary, p.alias_border_l4);
        let border = gpui::Rgba {
            r: from.r + (to.r - from.r) * grow,
            g: from.g + (to.g - from.g) * grow,
            b: from.b + (to.b - from.b) * grow,
            a: from.a + (to.a - from.a) * grow,
        };
        let pill = div()
            .id("session-search")
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(px(if expanded { 32.0 } else { 28.0 }))
            .pr(px(lerp(0.0, 4.0)))
            .rounded(px(if expanded { radius::MD } else { radius::SM }))
            .when(expanded, |pill| {
                pill.border(dsh_ui_prelude::components::hairline())
                    .border_color(border)
            })
            .overflow_hidden()
            .cursor_text()
            .text_size(px(13.0))
            .text_color(p.alias_label_primary)
            .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 4.0)), px(dsh_ui_prelude::touch::pick(0.0, 4.0)))
            .on_click(cx.listener(|hero, _, window, cx| hero.open_search(window, cx)))
            .when(expanded, |pill| {
                pill.on_key_down(cx.listener(|hero, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        hero.close_search(window, cx);
                    }
                }))
                .on_mouse_down_out(cx.listener(|hero, _, window, cx| {
                    let Some(search) = &hero.sessions.search else {
                        return;
                    };
                    if search.focused(window, cx) {
                        window.blur();
                    }
                    if search.query.is_empty() {
                        hero.close_search(window, cx);
                    }
                }))
            })
            .child(
                div()
                    .id("search-sessions")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(28.0))
                    .h_full()
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .text_color(p.alias_label_tertiary)
                    .when(!expanded, |button| {
                        button
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .relative()
                            .child(
                                dsh_ui_prelude::hint::hint(
                                    "search-sessions-hint",
                                    cx.t(ns::WORKSPACE, "search"),
                                    dsh_ui_prelude::hint::Side::Bottom,
                                )
                                .keys(super::shortcuts_web::keys("session.search"))
                                .delay(500),
                            )
                    })
                    .child(icon("search-outline").size(if expanded { 11.0 } else { 14.0 })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .when(expanded, |field| field.ml(px(-2.0)))
                    .opacity(fade)
                    .child(
                        // Like an `<input>`, the text keeps one line while the
                        // pill is narrower than its open width: button 28,
                        // clear 24 and right padding 4.
                        div()
                            .w_full()
                            .min_w(px((width - 56.0).max(0.0)))
                            .whitespace_nowrap()
                            .children(search.map(|search| search.input.clone())),
                    ),
            )
            .when(expanded, |pill| {
                pill.child(
                    div()
                        .id("session-search-clear")
                        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 8.0)), px(dsh_ui_prelude::touch::pick(0.0, 6.0)))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(24.0))
                        .rounded(px(radius::SM))
                        .cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(|hero, _, window, cx| {
                            cx.stop_propagation();
                            hero.close_search(window, cx);
                        }))
                        .child(icon("close-outline").size(14.0).color(p.alias_label_secondary)),
                )
            });
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .h(px(36.0))
            .pl(px(pad_left))
            .pr(px(pad_right))
            .overflow_hidden()
            .text_color(p.alias_label_tertiary)
            .child(
                gpui::canvas(
                    move |bounds, _, _| HEADER_WIDTH.set(f32::from(bounds.size.width) - pad_left - pad_right),
                    |_, (), _, _| (),
                )
                .absolute()
                .inset_0(),
            )
            .when(!collapsed, |header| {
                header.child(
                    div()
                        .relative()
                        .left(px(-1.0 - 4.0 * grow))
                        .flex_none()
                        .max_w(gpui::relative(0.45 * (1.0 - grow)))
                        .min_w_0()
                        // The header's 4 px gap (to 0) and the label's own 0 to -4 px margin.
                        .mr(px(lerp(4.0, -4.0)))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .line_height(px(20.0))
                        .opacity(enter_opacity * (1.0 - fade))
                        .child(title),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .min_w_0()
                    .max_w(px(slot_max))
                    .ml_auto()
                    .child(pill),
            )
            .when(!collapsed, |header| {
                header.child(
                    div()
                        .relative()
                        .left(px(4.0 * grow))
                        .ml(px(lerp(4.0, 0.0)))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(4.0))
                        .max_w(px(60.0 * (1.0 - grow)))
                        .overflow_hidden()
                        .opacity(1.0 - fade)
                        .children(actions),
                )
            })
            .into_any_element()
    }

    /// Title of the workspace at `cwd`, or the path of an unlisted one.
    pub(super) fn workspace_label(&self, cwd: &str, cx: &gpui::App) -> String {
        self.workspaces
            .iter()
            .find(|workspace| workspace.path == cwd)
            .map(|workspace| workspace.display_title(&cx.t(ns::COMMON, "workspace.defaultName")))
            .unwrap_or_else(|| cwd.to_owned())
    }

    /// Whether the sidebar's archive filter lets the session through.
    fn session_shown(&self, id: &str) -> bool {
        let archived = self.sessions.archived.contains(id);
        match self.sessions.view.archived_filter {
            ArchiveFilter::Hide => !archived,
            ArchiveFilter::All => true,
            ArchiveFilter::Only => archived,
        }
    }

    /// Started sessions the archive filter lets through, last used first.
    fn started_sessions(&self) -> Vec<&super::sessions::SessionSummary> {
        let mut sessions: Vec<_> = self
            .sessions
            .items
            .iter()
            .filter(|row| !row.blank && self.session_shown(&row.session_id))
            .collect();
        sessions.sort_by_key(|row| std::cmp::Reverse(row.updated_at));
        sessions
    }

    pub(super) fn recent_sessions(&self) -> Vec<SharedString> {
        self.started_sessions().into_iter().map(|row| row.session_id.clone()).collect()
    }

    /// Sessions whose title, workspace or id holds the words of `query`, then those
    /// whose text does, then those whose title only resembles them.
    pub(super) fn found_sessions(&self, search: &SessionSearch, cx: &gpui::App) -> Vec<SharedString> {
        let query = search.query.as_str();
        let names = |row: &super::sessions::SessionSummary| {
            vec![
                row.title()
                    .map(ToString::to_string)
                    .unwrap_or_else(|| cx.t(ns::WORKSPACE, "session.untitled").to_string()),
                row.cwd.as_deref().map(|cwd| self.workspace_label(cwd, cx)).unwrap_or_default(),
            ]
        };
        let index = TextSearchIndex::new(self.started_sessions(), |row| SearchKeys {
            fuzzy: names(row),
            substring: vec![row.session_id.to_string()],
        });
        let mut named: Vec<_> = index
            .search(query)
            .into_iter()
            .map(|row| {
                let mut keys = names(row);
                keys.push(row.session_id.to_string());
                (closeness(&keys, query), row.session_id.clone())
            })
            .collect();
        named.sort_by_key(|(closeness, _)| *closeness);
        // A chat that holds the words leads one whose title only looks like them.
        let loose = named.partition_point(|(closeness, _)| *closeness <= Closeness::Words);
        let (named, loose) = named.split_at(loose);
        let mut ids: Vec<SharedString> = Vec::new();
        let mut add = |id: &SharedString| {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        };
        named.iter().for_each(|(_, id)| add(id));
        search.hits.iter().map(|hit| &hit.session_id).filter(|id| self.session_shown(id)).for_each(&mut add);
        // They wait for the rest of the answer, which would push them down.
        if !search.pending || ids.is_empty() {
            for (_, id) in loose {
                if !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
        }
        ids.truncate(MAX_RESULTS);
        ids
    }

    /// Search matches as rows: the title, and below it the passage that matched or
    /// the workspace.
    pub(super) fn search_results(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::diagnostics::search_hit_bounds(None);
        let search = self.sessions.search.as_ref()?;
        if search.query.is_empty() || search.floating {
            return None;
        }
        let p = cx.theme().palette;
        let ids = self.found_sessions(search, cx);
        let mut column = div()
            .id("session-search-results")
            .flex()
            .flex_col()
            .map(|list| {
                if dsh_ui_prelude::touch::is() {
                    return list.flex_none();
                }
                list.flex_1().min_h_0().overflow_y_scroll()
            })
            // `.listArea` rows span the section's 8 px to 272 px and paint 3 px
            // inside their border box.
            .px(px(sidebar::PAINT_INSET))
            .gap(px(2.0));
        if ids.is_empty() && !search.pending {
            return Some(
                column
                    .child(
                        // `.empty`: 16px 12px padding, 13px tertiary text.
                        div()
                            .py(px(16.0))
                            .px(px(12.0 - sidebar::PAINT_INSET))
                            .line_height(px(16.0))
                            .text_size(px(13.0))
                            .text_color(p.alias_label_tertiary)
                            .child(cx.t(ns::WORKSPACE, "search.noMatches")),
                    )
                    .into_any_element(),
            );
        }
        let count = search_skeleton_rows(search.pending, ids.len());
        for (index, id) in ids.into_iter().enumerate() {
            let title = self.sessions.title_of(&id).unwrap_or_else(|| id.clone());
            let title = Marked::words(title, &search.query);
            let excerpt = search.excerpt(&id);
            let workspace = self
                .sessions
                .cwd_of(&id)
                .filter(|_| excerpt.is_none())
                .map(|cwd| Marked::words(self.workspace_label(&cwd, cx).into(), &search.query));
            let content = excerpt.as_ref().map_or(SEARCH_ROW, |excerpt| {
                use std::hash::{Hash, Hasher};
                let mut content = std::hash::DefaultHasher::new();
                excerpt.text.hash(&mut content);
                content.finish()
            });
            let unread = self
                .sessions
                .reads
                .get(id.as_ref())
                .is_some_and(super::sessions::ReadState::unread);
            let open = id.clone();
            let shown = self.turn.session.as_deref() == Some(id.as_ref());
            let on_click = cx.listener(move |hero, _, window, cx| {
                hero.close_search(window, cx);
                hero.open_session(Some(open.as_ref()), window, cx)
            });
            let key = SharedString::from(format!("search-hit:{id}"));
            column = column.child(gpui::lazy_block(key.clone(), content, px(0.0), move |_, cx| {
                div()
                    .id(key)
                    .flex()
                    .flex_col()
                    // `.searchResultRow`: 6 px padding, 9 px inside the paint
                    // inset, then the 16 px slot and the 6 px label gap.
                    .min_h(px(48.0))
                    .justify_center()
                    .gap(px(2.0))
                    .py(px(6.0))
                    .pl(px(sidebar::ROW_PADDING - sidebar::PAINT_INSET + 16.0 + sidebar::LABEL_GAP))
                    .pr(px(sidebar::ROW_PADDING - sidebar::PAINT_INSET))
                    .rounded(px(radius::LG))
                    .cursor_pointer()
                    .when(shown, |row| row.bg(p.alias_interactive_bg_hover))
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(on_click)
                    .when(index == 0, |row| {
                        row.relative().child(
                            gpui::canvas(
                                |_, _, _| (),
                                move |bounds, (), _, _| {
                                    crate::diagnostics::search_hit_bounds(Some((
                                        id.to_string(),
                                        bounds,
                                    )));
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .mr(px(6.0))
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .text_color(p.alias_label_primary)
                            .when(unread, |row| {
                                row.child(
                                    div()
                                        .absolute()
                                        .left(px(-17.0))
                                        .size(px(6.0))
                                        .rounded_full()
                                        .bg(p.alias_state_success_primary),
                                )
                            })
                            .child(title.line(cx)),
                    )
                    .children(excerpt.map(|excerpt| {
                        div()
                            .text_size(px(12.0))
                            .line_height(px(17.0))
                            .text_color(p.alias_label_tertiary)
                            .child(excerpt.two_lines(cx))
                    }))
                    .children(workspace.map(|workspace| {
                        div()
                            .text_size(px(12.0))
                            .line_height(px(17.0))
                            .text_color(p.alias_label_tertiary)
                            .child(workspace.line(cx))
                    }))
                    .into_any_element()
            }));
        }
        if count > 0 {
            let rows = div().flex().flex_col().children((0..count).map(|_| {
                let bar = |width, height| {
                    div()
                        .w(gpui::relative(width))
                        .h(px(height))
                        .rounded(px(radius::XS))
                        .bg(p.alias_bg_skeleton)
                };
                div()
                    .flex()
                    .items_start()
                    .gap(px(sidebar::LABEL_GAP))
                    .min_h(px(metrics::SEARCH_SKELETON_ROW_MIN_HEIGHT))
                    .px(px(sidebar::ROW_PADDING - sidebar::PAINT_INSET))
                    .pt(px(metrics::SEARCH_SKELETON_ROW_PADDING_TOP))
                    .pb(px(metrics::SEARCH_SKELETON_ROW_PADDING_BOTTOM))
                    .child(
                        div()
                            .flex_none()
                            .size(px(metrics::SEARCH_SKELETON_DOT))
                            .rounded_full()
                            .bg(p.alias_bg_skeleton),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(metrics::SEARCH_SKELETON_BARS_GAP))
                            .child(bar(
                                metrics::SEARCH_SKELETON_TITLE_WIDTH,
                                metrics::SEARCH_SKELETON_TITLE_HEIGHT,
                            ))
                            .child(bar(
                                metrics::SEARCH_SKELETON_SNIPPET_WIDTH,
                                metrics::SEARCH_SKELETON_SNIPPET_HEIGHT,
                            )),
                    )
            }));
            column = if super::motion::reduced() {
                column.child(rows)
            } else {
                column.child(rows.with_animation(
                    "workspace-search-skeleton",
                    Animation::new(metrics::SKELETON_PULSE).repeat(),
                    |rows, phase| {
                        let low_at = metrics::SKELETON_LOW_AT;
                        let recovery = metrics::SKELETON_RECOVERY_AT;
                        let amount = 1.0 - metrics::SKELETON_OPACITY_LOW;
                        let opacity = if phase < low_at {
                            1.0 - amount
                                * cubic_bezier(metrics::SKELETON_PULSE_EASE, phase / low_at)
                        } else if phase < recovery {
                            metrics::SKELETON_OPACITY_LOW
                                + amount
                                    * cubic_bezier(
                                        metrics::SKELETON_PULSE_EASE,
                                        (phase - low_at) / (recovery - low_at),
                                    )
                        } else {
                            1.0
                        };
                        rows.opacity(opacity)
                    },
                ))
            };
        }
        Some(column.into_any_element())
    }
}
