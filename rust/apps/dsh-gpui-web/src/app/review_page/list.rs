//! The list column: the signed-in user's change requests in sections, the
//! search, and the menu that filters and orders them.

use std::cell::Cell;

use dsh_client_ui_primitives::units::u131b::controls::ongoing_spinner;
use dsh_client_ui_primitives::units::u146c::TextInput;
use dsh_client_ui_primitives::units::u146c::atoms::{self, ButtonSize, ButtonVariant};
use dsh_experimental_client_ui_forge::units::u044::types::{ChangeRequestState, ForgeFailureCode};
use dsh_experimental_client_ui_forge::units::u048a::format::{format_ago, format_short_ago};
use dsh_experimental_client_ui_forge::units::u050c::glyphs::change_request_glyph;
use dsh_ui_prelude::components::truncated;
use dsh_ui_prelude::hint::{Side, hint, hover_card};
use dsh_ui_prelude::menu_style::MenuStyle;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Elevation, icon};
use dsh_util_text_search::units::u078a::TextSearchIndex;
use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, Hsla, Pixels, Point, SharedString, Window,
    anchored, canvas, deferred, div, point, prelude::*, px, relative,
};

use super::model::{self, Filter, HintTone, HostFailure, Item, Order, STATES, Scope, Section};
use super::{Menu, ReviewPage, Submenu, bar, below, now, tool_missing};
use crate::app::forge_panel::{self, ForgeCopy};
use crate::app::live_mark::{self, Moves, live_mark};
use crate::app::menu;

/// Title, wrapped title and meta widths of the rows that stand in for a list,
/// in percent.
const SKELETON: [(f32, f32, f32); 6] = [
    (0.94, 0.46, 0.38),
    (0.82, 0.0, 0.45),
    (0.97, 0.63, 0.33),
    (0.71, 0.0, 0.41),
    (0.90, 0.35, 0.48),
    (0.86, 0.57, 0.36),
];

thread_local! {
    static SUBMENU: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
}

/// Whether `position` lies in the list that a filter row opened.
pub(super) fn in_submenu(position: Point<Pixels>) -> bool {
    SUBMENU
        .get()
        .is_some_and(|bounds| bounds.contains(&position))
}

/// How every row of one drawing of the list is written.
struct Rows {
    copy: ForgeCopy,
    filter: Filter,
    order: Order,
    now: i64,
    /// Rows name their repository, and the code host too.
    qualified: bool,
    hosted: bool,
}

impl ReviewPage {
    pub(super) fn render_list(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let copy = forge_panel::copy(cx);
        let query = self.search.read(cx).value().to_owned();
        let search = atoms::input(
            self.search.clone(),
            Some(icon("search-outline").size(16.0).into_any_element()),
            window,
            cx,
        )
        .w_full()
        .on_key_down(cx.listener(|page, event: &gpui::KeyDownEvent, _, cx| {
            if event.keystroke.key == "escape" && !page.search.read(cx).value().is_empty() {
                page.search.update(cx, |input, cx| input.set_value("", cx));
                cx.stop_propagation();
                cx.notify();
            }
        }));
        let theme = cx.theme();
        let scrollbar = self
            .list_bar
            .always(
                &self.list_scroll,
                theme.scrollbar_thumb(Elevation::L1, false),
                theme.scrollbar_thumb(Elevation::L1, true),
            )
            .right(px(2.0));
        let body = self.list_body(&query, copy, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.0))
                    .pt(px(11.0))
                    .pr(px(12.0))
                    .pb(px(11.0))
                    .pl(px(16.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(15.0))
                            .line_height(px(22.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(copy.t("reviewPage.title")),
                    )
                    .child(self.refresh_button(copy, cx))
                    .child(self.filter_button(copy, cx)),
            )
            .child(div().flex_none().px(px(12.0)).pb(px(8.0)).child(search))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("review-list")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.list_scroll)
                            .px(px(8.0))
                            .pb(px(12.0))
                            .children(model::pasted_url(&query).map(|url| {
                                let open = url.clone();
                                div()
                                    .id("review-open-url")
                                    .mb(px(8.0))
                                    .px(px(10.0))
                                    .py(px(8.0))
                                    .border_1()
                                    .border_dashed()
                                    .border_color(p.alias_border_l2)
                                    .rounded(px(radius::SM))
                                    .text_color(p.alias_link)
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                                    .on_click(cx.listener(move |page, _, _, cx| {
                                        page.open_pasted(open.clone(), cx);
                                    }))
                                    .child(copy.t_with("reviewPage.openUrl", &[("url", &url)]))
                            }))
                            .child(body),
                    )
                    .child(scrollbar),
            )
            .into_any_element()
    }

    fn refresh_button(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.refreshing || self.frame.as_ref().is_some_and(|frame| frame.reading);
        icon_button("review-refresh", cx)
            .child(refresh_mark(&format!("review-refresh:{}", cx.entity_id()), busy, cx))
            .child(hint(
                "review-refresh-tip",
                copy.t("reviewPage.refresh"),
                Side::Bottom,
            ))
            .on_click(cx.listener(|page, _, _, cx| {
                live_mark::press(&format!("review-refresh:{}", cx.entity_id()));
                page.refresh_lists(cx);
            }))
            .into_any_element()
    }

    fn filter_button(&mut self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let open = self.menu == Some(Menu::Filter);
        let ink = if self.choices.narrowed() {
            p.alias_state_business_primary
        } else if open {
            p.alias_label_primary
        } else {
            p.alias_label_secondary
        };
        let menu = open.then(|| {
            let content = self.filter_menu(copy, cx);
            below(Menu::Filter, px(28.0), true, content, cx)
        });
        div()
            .relative()
            .flex_none()
            .child(
                icon_button("review-filter", cx)
                    .when(open, |button| button.bg(p.alias_interactive_bg_hover))
                    .child(icon("sliders-two-outline").size(16.0).color(ink))
                    .when(!open, |button| {
                        button.child(
                            hint(
                                "review-filter-tip",
                                copy.t("reviewPage.filter"),
                                Side::Bottom,
                            )
                            .align_end(),
                        )
                    })
                    .on_click(cx.listener(|page, event, window, cx| {
                        page.toggle_menu(Menu::Filter, event, window, cx);
                    })),
            )
            .children(menu)
            .into_any_element()
    }

    fn filter_menu(&mut self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let choices = &self.choices;
        let label = |key: &str, cx: &App| menu::label(copy.t(key), cx);
        let repository = choices
            .scope
            .as_ref()
            .map(|scope| match scope.repository() {
                Some(repository) => repository.path(),
                None => scope.host().to_owned(),
            });
        let leave = cx.listener(|page: &mut Self, hovered: &bool, _, cx| {
            if *hovered && page.submenu.take().is_some() {
                cx.notify();
            }
        });
        let leave = std::rc::Rc::new(leave);
        let plain = |row: gpui::Stateful<gpui::Div>| {
            let leave = leave.clone();
            row.on_hover(move |hovered, window, cx| leave(hovered, window, cx))
        };
        let mut card = menu::surface(cx)
            .min_w(px(220.0))
            .child(label("reviewPage.filter.view", cx));
        for (compact, glyph, key) in [
            (false, "layers-outline", "reviewPage.filter.detailed"),
            (true, "flat-list-outline", "reviewPage.filter.compact"),
        ] {
            card = card.child(plain(
                menu::choice(key, glyph, copy.t(key), choices.compact == compact, cx).on_click(
                    cx.listener(move |page, _, _, cx| {
                        page.choices.compact = compact;
                        page.close_menu(cx);
                    }),
                ),
            ));
        }
        card = card
            .child(menu::separator(cx))
            .child(label("reviewPage.filter.order", cx))
            .child(self.submenu_row(
                Submenu::Order,
                "chevrons-up-down-outline",
                copy.t("reviewPage.filter.sort"),
                copy.t(choices.order.label_key()),
                copy,
                cx,
            ))
            .child(label("reviewPage.filter.state", cx));
        for state in STATES {
            let chosen = choices.states.contains(&state);
            card = card.child(plain(
                state_row(state, copy.t(model::state_key(state)), chosen, cx).on_click(
                    cx.listener(move |page, _, _, cx| {
                        if page.choices.toggle_state(state) {
                            page.filtered(cx);
                        }
                    }),
                ),
            ));
        }
        card = card
            .child(label("reviewPage.filter.repository", cx))
            .child(self.submenu_row(
                Submenu::Repository,
                "folder-close",
                copy.t("reviewPage.filter.repository"),
                repository.map_or_else(|| copy.t("reviewPage.filter.allRepositories"), Into::into),
                copy,
                cx,
            ))
            .child(label("reviewPage.filter.author", cx))
            .child(
                self.submenu_row(
                    Submenu::Author,
                    "edit-outline",
                    copy.t("reviewPage.filter.author"),
                    choices
                        .author
                        .clone()
                        .map_or_else(|| copy.t("reviewPage.filter.allAuthors"), Into::into),
                    copy,
                    cx,
                ),
            )
            .child(label("reviewPage.filter.requests", cx));
        for (direct, glyph, key) in [
            (false, "users-outline", "reviewPage.filter.teamRequests"),
            (true, "user-outline", "reviewPage.filter.directOnly"),
        ] {
            card = card.child(plain(
                menu::choice(key, glyph, copy.t(key), choices.direct_only == direct, cx).on_click(
                    cx.listener(move |page, _, _, cx| {
                        page.choices.direct_only = direct;
                        page.close_menu(cx);
                    }),
                ),
            ));
        }
        card.into_any_element()
    }

    /// A row of the filter menu that shows its choice and opens the others.
    fn submenu_row(
        &self,
        submenu: Submenu,
        glyph: &'static str,
        label: SharedString,
        value: SharedString,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let open = self.submenu == Some(submenu);
        let list = open.then(|| {
            let list = self.submenu_list(submenu, copy, cx);
            div().absolute().top_0().right_0().child(
                deferred(
                    anchored()
                        .offset(point(px(6.0), px(-4.0)))
                        .snap_to_window_with_margin(px(12.0))
                        .child(list),
                )
                .with_priority(3),
            )
        });
        div()
            .id(SharedString::from(format!("review-submenu-{submenu:?}")))
            .relative()
            .menu_row()
            .cursor_pointer()
            .text_color(p.alias_label_primary)
            .when(open, |row| row.bg(p.alias_interactive_bg_hover))
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_hover(cx.listener(move |page, hovered: &bool, _, cx| {
                if *hovered && page.submenu != Some(submenu) {
                    page.submenu = Some(submenu);
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |page, _, _, cx| {
                page.submenu = Some(submenu);
                cx.notify();
            }))
            .child(icon(glyph).size(14.0).color(p.alias_menu_icon))
            .child(div().flex_1().whitespace_nowrap().child(label))
            .child(
                truncated(value)
                    .max_w(px(140.0))
                    .text_color(p.alias_label_tertiary),
            )
            .child(
                icon("chevron-right-outline")
                    .size(12.0)
                    .color(p.alias_label_tertiary),
            )
            .children(list)
            .into_any_element()
    }

    fn submenu_list(
        &self,
        submenu: Submenu,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let choices = &self.choices;
        let mut rows: Vec<AnyElement> = Vec::new();
        match submenu {
            Submenu::Order => {
                for order in Order::ALL {
                    rows.push(
                        menu::choice(
                            order.label_key(),
                            "",
                            copy.t(order.label_key()),
                            choices.order == order,
                            cx,
                        )
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.close_menu(cx);
                            if std::mem::replace(&mut page.choices.order, order) != order {
                                page.filtered(cx);
                            }
                        }))
                        .into_any_element(),
                    );
                }
            }
            Submenu::Repository => {
                rows.push(self.scope_row(
                    None,
                    copy.t("reviewPage.filter.allRepositories"),
                    false,
                    cx,
                ));
                let shown = self
                    .frame
                    .as_ref()
                    .map(model::repositories)
                    .unwrap_or_default();
                let chosen = choices.scope.as_ref().and_then(Scope::repository).cloned();
                let offered = model::merge_repositories(
                    choices
                        .repositories
                        .iter()
                        .cloned()
                        .chain(shown)
                        .chain(chosen),
                );
                let mut hosts: Vec<String> = offered.iter().map(|one| one.host.clone()).collect();
                hosts.dedup();
                let reading = self.frame.as_ref().is_none_or(|frame| frame.reading);
                if !offered.is_empty() || reading {
                    rows.push(menu::separator(cx).into_any_element());
                }
                for host in &hosts {
                    if hosts.len() > 1 {
                        rows.push(self.scope_row(
                            Some(Scope::Host(host.clone())),
                            host.clone().into(),
                            false,
                            cx,
                        ));
                    }
                    for repository in offered.iter().filter(|one| &one.host == host) {
                        rows.push(self.scope_row(
                            Some(Scope::Repository(repository.clone())),
                            repository.path().into(),
                            hosts.len() > 1,
                            cx,
                        ));
                    }
                }
                if offered.is_empty() && reading {
                    rows.push(menu::label(copy.t("reviewPage.loading"), cx).into_any_element());
                }
            }
            Submenu::Author => {
                rows.push(self.author_row(None, copy.t("reviewPage.filter.allAuthors"), cx));
                let shown = self.frame.as_ref().map(model::authors).unwrap_or_default();
                let offered = model::merge_authors(
                    choices
                        .authors
                        .iter()
                        .cloned()
                        .chain(shown)
                        .chain(choices.author.clone()),
                );
                if !offered.is_empty() {
                    rows.push(menu::separator(cx).into_any_element());
                }
                for author in offered {
                    let label = author.clone().into();
                    rows.push(self.author_row(Some(author), label, cx));
                }
            }
        }
        menu::surface(cx)
            .relative()
            .child(
                canvas(|bounds, _, _| SUBMENU.set(Some(bounds)), |_, (), _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(
                div()
                    .id("review-submenu-rows")
                    .flex()
                    .flex_col()
                    .max_h(px(320.0))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .into_any_element()
    }

    fn scope_row(
        &self,
        scope: Option<Scope>,
        label: SharedString,
        nested: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = SharedString::from(format!("review-scope-{scope:?}"));
        menu::choice(id, "", label, self.choices.scope == scope, cx)
            .when(nested, |row| row.pl(px(24.0)))
            .on_click(cx.listener(move |page, _, _, cx| {
                page.close_menu(cx);
                let before = page.choices.query();
                page.choices.scope = scope.clone();
                // One host of several only hides rows that are already read.
                if page.choices.query() != before {
                    page.filtered(cx);
                }
            }))
            .into_any_element()
    }

    fn author_row(
        &self,
        author: Option<String>,
        label: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = SharedString::from(format!("review-author-{author:?}"));
        menu::choice(id, "", label, self.choices.author == author, cx)
            .on_click(cx.listener(move |page, _, _, cx| {
                page.close_menu(cx);
                if page.choices.author != author {
                    page.choices.author = author.clone();
                    page.filtered(cx);
                }
            }))
            .into_any_element()
    }

    /// What is switched off, with the way to turn it on.
    fn parts_off_notice(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::app::forge_parts;
        let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
        let copy = forge_parts::copy(locale);
        let p = cx.theme().palette;
        use dsh_client_ui_primitives::units::u131b::controls::{
            StateDotAppearance, StateDotState, state_dot,
        };
        let busy = self.turning_on.then(|| {
            state_dot(
                StateDotState::Ongoing,
                Some(14.0),
                StateDotAppearance::Dot,
                crate::app::motion::reduced(),
                "review-parts-turning-on",
                cx,
            )
        });
        let action = |id, text: &'static str, variant, icon, disabled, cx: &mut Context<Self>| {
            atoms::button(id, text, variant, ButtonSize::Sm, icon, disabled, None, cx)
        };
        let on = action("review-parts-on", copy.turn_on, ButtonVariant::Primary, busy, self.turning_on, cx);
        let settings =
            action("review-parts-settings", copy.settings, ButtonVariant::Outline, None, false, cx);
        centered(cx)
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.alias_label_primary)
                    .child(copy.title),
            )
            .child(forge_parts::names(&self.parts_off, locale))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(8.0))
                    .mt(px(8.0))
                    .child(on.when(!self.turning_on, |on| {
                        on.on_click(cx.listener(|_, _, _, cx| cx.emit(super::ReviewEvent::TurnOn)))
                    }))
                    .child(settings.on_click(
                        cx.listener(|_, _, _, cx| cx.emit(super::ReviewEvent::HostSettings)),
                    )),
            )
            .into_any_element()
    }

    fn list_body(&mut self, query: &str, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        if !self.parts_off.is_empty() {
            return self.parts_off_notice(cx);
        }
        let Some(frame) = &self.frame else {
            if self.stopped {
                return centered(cx)
                    .child(copy.t("reviewPage.streamFailed"))
                    .child(
                        atoms::button(
                            "review-list-retry",
                            copy.t("retry"),
                            ButtonVariant::Outline,
                            ButtonSize::Sm,
                            None,
                            false,
                            None,
                            cx,
                        )
                        .mt(px(8.0))
                        .on_click(cx.listener(|page, _, _, cx| page.follow_lists(cx))),
                    )
                    .into_any_element();
            }
            return div()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(32.0))
                        .px(px(8.0))
                        .child(bar(px(72.0).into(), 10.0, cx)),
                )
                .children(skeleton(self.choices.compact, SKELETON.len(), cx))
                .into_any_element();
        };
        let choices = &self.choices;
        let host = choices.scope.as_ref().map(Scope::host);
        let sections = model::sections(frame, choices.direct_only, host, choices.order);
        if sections.is_empty() {
            return centered(cx)
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.alias_label_primary)
                        .child(copy.t("reviewPage.noHosts")),
                )
                .child(
                    div()
                        .max_w(px(420.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_tertiary)
                        .child(copy.t("reviewPage.noHostsHint")),
                )
                .into_any_element();
        }
        let failures = model::failures(frame, host);
        let named: Vec<_> = model::repositories(frame)
            .into_iter()
            .filter(|one| host.is_none_or(|host| one.host == host))
            .collect();
        let hosted = named.iter().any(|one| one.host != named[0].host);
        let unread = !failures.is_empty()
            && sections
                .iter()
                .all(|section| section.items.is_none() && !(section.pending && frame.reading));
        let reading = frame.reading;
        let shown: Vec<AnyElement> = sections
            .into_iter()
            .filter(|_| !unread)
            .map(|section| {
                let rows = Rows {
                    copy,
                    filter: section.filter,
                    order: self.choices.order,
                    now: now(),
                    qualified: named.len() > 1,
                    hosted,
                };
                self.section(section, &rows, query, reading, cx)
            })
            .collect();
        let notices = (!failures.is_empty()).then(|| {
            div().pt(px(10.0)).children(
                failures
                    .into_iter()
                    .map(|failure| self.host_failure(failure, copy, cx)),
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(shown)
            .children(notices)
            .into_any_element()
    }

    fn section(
        &self,
        section: Section,
        rows: &Rows,
        query: &str,
        reading: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let copy = rows.copy;
        let filter = section.filter;
        let open = !self.choices.folded.get(&filter).copied().unwrap_or(false);
        let awaited = section.pending && reading;
        let known = section.items.is_some();
        let items = section.items.unwrap_or_default();
        let index = TextSearchIndex::new(items, Item::search_keys);
        let shown: Vec<Item> = index.search(query).into_iter().map(Clone::clone).collect();
        let blank = query.trim().is_empty();
        let count = shown.len();
        let chevron: Hsla = p.alias_label_tertiary.into();
        div()
            .child(
                div()
                    .id(filter.title_key())
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(radius::SM))
                    .text_size(px(12.0))
                    .line_height(px(20.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(move |page, _, _, cx| {
                        let folded = page.choices.folded.entry(filter).or_default();
                        *folded = !*folded;
                        cx.notify();
                    }))
                    .child(fold_chevron(filter.title_key(), open, chevron))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.alias_label_secondary)
                            .child(copy.t(filter.title_key())),
                    )
                    .when(known && !awaited, |header| {
                        header.child(
                            div()
                                .text_color(p.alias_label_tertiary)
                                .child(crate::app::chat::grouped(section.total)),
                        )
                    }),
            )
            .when(open, |section_view| {
                section_view
                    .children(shown.into_iter().map(|item| {
                        if self.choices.compact {
                            self.compact_row(item, rows, cx)
                        } else {
                            self.detailed_row(item, rows, cx)
                        }
                    }))
                    .when(count == 0 && known && !awaited, |view| {
                        view.child(quiet(
                            copy.t(if blank {
                                "reviewPage.empty.section"
                            } else {
                                "reviewPage.empty.search"
                            }),
                            cx,
                        ))
                    })
                    .when(awaited, |view| {
                        view.children(skeleton(
                            self.choices.compact,
                            if count > 0 { 1 } else { 3 },
                            cx,
                        ))
                    })
                    .when(section.truncated && blank, |view| {
                        let more = section.total.saturating_sub(count as u64).to_string();
                        view.child(quiet(
                            copy.t_with("reviewPage.truncated", &[("count", &more)]),
                            cx,
                        ))
                    })
            })
            .into_any_element()
    }

    /// The parts both kinds of rows share: the choice and its colours.
    fn item_row(
        &self,
        item: &Item,
        filter: Filter,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let p = cx.theme().palette;
        let url = item.summary.url.clone();
        let selected = self.choices.selected.as_deref() == Some(url.as_str());
        div()
            .id(SharedString::from(format!("review-item-{filter:?}-{url}")))
            .flex()
            .gap(px(8.0))
            .rounded(px(radius::SM))
            .cursor_pointer()
            .when(selected, |row| row.bg(p.alias_interactive_bg_active))
            .when(!selected, |row| {
                row.hover(move |style| style.bg(p.alias_interactive_bg_hover))
            })
            .on_click(cx.listener(move |page, _, _, cx| page.select(url.clone(), cx)))
    }

    fn detailed_row(&self, item: Item, rows: &Rows, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let summary = &item.summary;
        let hint = model::hint(summary, rows.filter);
        let time = format_short_ago(summary.time(rows.order), rows.now, rows.copy.locale.code());
        let glyph = change_request_glyph(summary.tone(), true, summary.checks(), 16.0, cx)
            .into_any_element();
        self.item_row(&item, rows.filter, cx)
            .items_start()
            .p(px(8.0))
            .child(div().flex_none().pt(px(2.0)).child(glyph))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(summary.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(8.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_label_tertiary)
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .gap_x(px(12.0))
                                    .child(truncated(identity(summary, rows)).max_w_full())
                                    .children(hint.map(|hint| {
                                        // A hint that wraps to the second line has its separator
                                        // outside the row, which clips it.
                                        div()
                                            .relative()
                                            .flex_none()
                                            .child(div().absolute().left(px(-8.0)).child("·"))
                                            .child(hint_text(hint, rows.copy, cx))
                                    })),
                            )
                            .children(time.map(|time| div().flex_none().child(time))),
                    ),
            )
            .into_any_element()
    }

    fn compact_row(&self, item: Item, rows: &Rows, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let summary = item.summary.clone();
        let time = format_short_ago(summary.time(rows.order), rows.now, rows.copy.locale.code());
        let glyph = change_request_glyph(summary.tone(), true, summary.checks(), 16.0, cx)
            .into_any_element();
        let (copy, hint, order, now) = (
            rows.copy,
            model::hint(&summary, rows.filter),
            rows.order,
            rows.now,
        );
        let place = {
            let repository = &summary.r#ref.repository;
            if rows.qualified {
                format!(
                    "{}/{}#{}",
                    repository.owner, repository.name, summary.r#ref.number
                )
            } else {
                format!("#{}", summary.r#ref.number)
            }
        };
        let host = rows.hosted.then(|| item.host.clone());
        let title = summary.title.clone();
        self.item_row(&item, rows.filter, cx)
            .relative()
            .items_center()
            .h(px(32.0))
            .px(px(8.0))
            .child(div().flex_none().child(glyph))
            .child(truncated(title).flex_1())
            .children(time.map(|time| {
                div()
                    .flex_none()
                    .text_size(px(10.0))
                    .text_color(p.alias_label_tertiary)
                    .child(time)
            }))
            .child(
                hover_card(
                    format!("review-card-{:?}-{}", rows.filter, summary.url),
                    move |cx| {
                        let p = cx.theme().palette;
                        let mut facts: Vec<String> = host.iter().cloned().collect();
                        facts.push(place.clone());
                        facts.extend(summary.author.as_ref().map(|author| author.login.clone()));
                        facts.extend(format_ago(summary.time(order), now, copy.locale.code()));
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .max_w(px(320.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .line_height(px(20.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(summary.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(18.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(facts.join(" · ")),
                            )
                            .children(hint.clone().map(|hint| {
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(18.0))
                                    .child(hint_text(hint, copy, cx))
                            }))
                            .into_any_element()
                    },
                )
                .delay(800),
            )
            .into_any_element()
    }

    fn host_failure(
        &self,
        entry: HostFailure,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let host = entry.host.as_str();
        let failed = |message: &str| {
            copy.t_with(
                "reviewPage.listFailed",
                &[("host", host), ("message", message)],
            )
        };
        let text = match entry.failure.code {
            ForgeFailureCode::Unauthenticated => {
                copy.t_with("reviewPage.signIn", &[("host", host)])
            }
            ForgeFailureCode::ToolMissing => {
                tool_missing(copy, &entry.forge, failed(&entry.failure.message))
            }
            ForgeFailureCode::RateLimited => failed(&copy.t("change.failure.rateLimited")),
            _ => failed(&entry.failure.message),
        };
        let command = entry
            .sign_in
            .filter(|_| entry.failure.code == ForgeFailureCode::Unauthenticated);
        let shown = command.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .mx(px(4.0))
            .mb(px(8.0))
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(radius::SM))
            .bg(p.alias_card_fill)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_secondary)
            .child(text)
            .children(shown.map(|command| {
                div()
                    .font_family(cx.theme().typography.code_family.clone())
                    .child(command)
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children(command.map(|command| {
                        use crate::app::clip;
                        let key = format!("review-sign-in:{:?}:{host}", cx.entity().entity_id());
                        atoms::button(
                            SharedString::from(format!("review-sign-in-{host}")),
                            clip::label(&key, copy.t("signin.copy"), copy.t("reviewPage.copied")),
                            ButtonVariant::Outline,
                            ButtonSize::Sm,
                            None,
                            false,
                            None,
                            cx,
                        )
                        .on_click(move |_, window, cx| clip::copy(&key, command.clone(), window, cx))
                    }))
                    .child(
                        atoms::button(
                            SharedString::from(format!("review-settings-{host}")),
                            copy.t("reviewPage.hostSettings"),
                            ButtonVariant::Outline,
                            ButtonSize::Sm,
                            None,
                            false,
                            None,
                            cx,
                        )
                        .on_click(
                            cx.listener(|_, _, _, cx| cx.emit(super::ReviewEvent::HostSettings)),
                        ),
                    ),
            )
            .into_any_element()
    }
}

/// `repository#n · author` as one line of a row.
fn identity(summary: &model::Summary, rows: &Rows) -> String {
    let number = summary.r#ref.number;
    let mut text = if rows.qualified {
        format!("{}#{number}", summary.r#ref.repository.name)
    } else {
        format!("#{number}")
    };
    if let Some(author) = &summary.author {
        text.push_str(" · ");
        text.push_str(&author.login);
    }
    text
}

fn hint_text(hint: model::Hint, copy: ForgeCopy, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let team = hint.team.unwrap_or_default();
    div()
        .whitespace_nowrap()
        .text_color(match hint.tone {
            HintTone::Plain => p.alias_label_secondary,
            HintTone::Error => p.alias_state_error_primary,
            HintTone::Success => p.alias_state_success_primary,
        })
        .child(copy.t_with(hint.key, &[("team", &team)]))
        .into_any_element()
}

fn state_row(
    state: ChangeRequestState,
    label: SharedString,
    chosen: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let glyph = change_request_glyph(model::state_tone(state), false, None, 14.0, cx);
    glyph_row(model::state_key(state), glyph.into_any_element(), label, cx)
        .child(menu::mark(chosen, cx))
}

/// A menu row with a glyph the icon set does not have.
pub(super) fn glyph_row(
    id: &'static str,
    glyph: AnyElement,
    label: SharedString,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .menu_row()
        .cursor_pointer()
        .text_color(p.alias_label_primary)
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .child(glyph)
        .child(div().flex_1().whitespace_nowrap().child(label))
}

/// A 28px button that holds one glyph.
pub(super) fn icon_button(id: &'static str, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
}

/// The refresh glyph, which turns while something is read, once for a press
/// that reads nothing, and stops after a whole turn. `key` keeps one button's
/// turn apart from another's. Where motion is reduced a spinner glyph stands in
/// for it while something is read.
pub(in crate::app) fn refresh_mark(key: &str, busy: bool, cx: &App) -> AnyElement {
    let color = cx.theme().palette.alias_label_secondary;
    if busy && crate::app::motion::reduced() {
        return ongoing_spinner(14.0, color.into(), true, "refresh-busy");
    }
    let moves = if busy {
        // The read's turns take over from the press's.
        live_mark::forget_press(key);
        Moves::Running
    } else {
        Moves::on_press(key)
    };
    live_mark(key, "refresh-outline", moves, 16.0, color.into()).into_any_element()
}

/// A chevron that points down while its group is open and right while closed.
pub(super) fn fold_chevron(key: &str, open: bool, color: Hsla) -> AnyElement {
    crate::app::motion::folding_chevron(&format!("review-fold-{key}"), open, 120, 12.0, color)
}

/// The field a menu searches with.
pub(super) fn search_box(
    field: gpui::Entity<TextInput>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    atoms::input(
        field,
        Some(icon("search-outline").size(16.0).into_any_element()),
        window,
        cx,
    )
    .w_full()
    .into_any_element()
}

fn quiet(text: SharedString, cx: &App) -> gpui::Div {
    div()
        .mt(px(2.0))
        .mr(px(8.0))
        .mb(px(6.0))
        .ml(px(26.0))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(text)
}

/// A message in the middle of an empty column.
pub(super) fn centered(cx: &App) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .px(px(16.0))
        .py(px(32.0))
        .text_center()
        .text_color(cx.theme().palette.alias_label_secondary)
}

fn skeleton(compact: bool, count: usize, cx: &App) -> Vec<AnyElement> {
    let glyph = |cx: &App| bar(px(16.0).into(), 16.0, cx).rounded(px(8.0));
    SKELETON
        .iter()
        .take(count)
        .map(|&(title, wrapped, meta)| {
            if compact {
                return div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(32.0))
                    .px(px(8.0))
                    .child(glyph(cx))
                    .child(div().flex_1().child(bar(relative(title), 10.0, cx)))
                    .child(bar(px(22.0).into(), 8.0, cx))
                    .into_any_element();
            }
            div()
                .flex()
                .gap(px(8.0))
                .p(px(8.0))
                .child(div().pt(px(2.0)).child(glyph(cx)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(bar(relative(title), 10.0, cx).my(px(5.0)))
                        .when(wrapped > 0.0, |text| {
                            text.child(bar(relative(wrapped), 10.0, cx).my(px(5.0)))
                        })
                        .child(bar(relative(meta), 8.0, cx).mt(px(7.0)).mb(px(5.0))),
                )
                .into_any_element()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{
        Context, IntoElement, Render, StyledText, TestAppContext, TextLayout, Window, div,
        prelude::*, px,
    };

    struct Titled(f32, Rc<RefCell<Option<TextLayout>>>);

    impl Render for Titled {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let text = StyledText::new(
                "Rework the pricing page so the annual plan is the default everywhere",
            );
            *self.1.borrow_mut() = Some(text.layout().clone());
            let title = div().line_clamp(2).text_ellipsis().child(text);
            div()
                .flex()
                .child(div().flex().flex_col().w(px(self.0)).child(title))
        }
    }

    #[gpui::test]
    fn a_long_title_fills_two_lines_and_ends_with_an_ellipsis(cx: &mut TestAppContext) {
        for (room, lines, whole) in [(300.0, 2, false), (2000.0, 1, true)] {
            let drawn = Rc::default();
            let (_, cx) = cx.add_window_view(|_, _| Titled(room, Rc::clone(&drawn)));
            cx.update(|window, cx| window.draw(cx).clear());
            let text = drawn.borrow().as_ref().unwrap().wrapped_text();
            assert_eq!(
                (text.lines().count(), !text.ends_with('…')),
                (lines, whole),
                "{text}"
            );
        }
    }
}
