//! Left sidebar shell from the oracle `Sidebar` and `WorkspaceBrowser` views.

use std::time::Duration;

use dsh_ui_prelude::{
    ActiveTheme, FishLogo, Localize,
    components::{icon_button, truncated},
    icons::icon,
    locale::ns,
    metrics::{motion, radius, sidebar as sb},
};
use gpui::{
    Animation, AnimationExt, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled,
    Window, div, ease_in_out, prelude::*, px,
};

use super::Hero;

/// Expanded oracle sidebar column width.
pub(super) const SIDEBAR_WIDTH: f32 = 280.0;
/// Collapsed rail width: `RAIL_BUTTON` plus both rail paddings.
pub(super) const RAIL_WIDTH: f32 = sb::RAIL_BUTTON + 2.0 * sb::RAIL_PADDING_X;
/// Oracle navigation row height (`Plugins` to `Automation tasks` pitch).
const NAV_ROW_HEIGHT: f32 = 34.0;
/// Oracle gap between the New Session button and the first navigation row.
const NAV_MARGIN_TOP: f32 = 17.0;
/// Oracle gap between the last navigation row and the Workspaces header.
const WORKSPACES_MARGIN_TOP: f32 = 11.0;

impl Hero {
    /// Current sidebar width that the main column must leave free.
    pub(super) fn sidebar_width(&self) -> f32 {
        if self.sessions.open { SIDEBAR_WIDTH } else { RAIL_WIDTH }
    }

    pub(super) fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sessions.open = !self.sessions.open;
        self.sidebar_generation += 1;
        if self.sessions.open {
            self.refresh_sessions(window, cx);
        }
        super::set_sidebar_width(self.sidebar_width());
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace_open = false;
        self.more_open = false;
        self.settings.open = true;
        crate::diagnostics::set_settings_open(true);
        self.settings.focus.focus(window);
        self.load_settings(window, cx);
        cx.notify();
    }

    pub(super) fn left_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let wide = self.sessions.open;
        let (from, to) = if wide {
            (RAIL_WIDTH, SIDEBAR_WIDTH)
        } else {
            (SIDEBAR_WIDTH, RAIL_WIDTH)
        };
        let animate = self.sidebar_generation > 0;
        let content = if wide {
            self.wide_sidebar(cx).into_any_element()
        } else {
            self.rail(cx).into_any_element()
        };
        div()
            .id(SharedString::from(format!("sidebar-{}", self.sidebar_generation)))
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .w(px(to))
            .overflow_hidden()
            .bg(p.specific_sidebar_fill)
            .border_r(px(0.5))
            .border_color(p.alias_border_l1)
            .font_family(cx.theme().typography.text_family.clone())
            .child(content)
            .with_animation(
                "sidebar-width",
                Animation::new(if animate {
                    motion::STANDARD
                } else {
                    Duration::from_millis(1)
                })
                .with_easing(ease_in_out),
                move |column, delta| column.w(px(from + (to - from) * delta)),
            )
    }

    fn wide_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let code = theme.typography.code_family.clone();
        let version: SharedString = env!("CARGO_PKG_VERSION").into();
        div()
            .flex()
            .flex_col()
            .size_full()
            .py(px(sb::BLOCK_PADDING))
            .px(px(sb::INLINE_PADDING))
            .text_size(px(sb::FONT_SIZE))
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(sb::LOGO_ROW_GAP))
                    .h(px(sb::LOGO_ROW_HEIGHT))
                    .pl(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(5.0))
                            .child(FishLogo::new(sb::BRAND_MARK))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_start()
                                    .gap(px(1.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .line_height(px(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(cx.t(ns::COMMON, "brand.localBuild")),
                                    )
                                    .child(
                                        div()
                                            .px(px(2.0))
                                            .h(px(10.0))
                                            .rounded(px(2.0))
                                            .bg(p.alias_label_primary)
                                            .text_color(p.alias_bg_base)
                                            .font_family(code)
                                            .text_size(px(6.0))
                                            .line_height(px(10.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(version),
                                    ),
                            ),
                    )
                    .child(self.sidebar_toggle(cx)),
            )
            .child(self.new_session_button(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .mt(px(NAV_MARGIN_TOP))
                    .px(px(sb::PAINT_INSET))
                    .child(
                        nav_row("nav-plugins", "plugin-pinwheel-outline", cx.t("pluginManager", "panel"), cx)
                            .when(self.settings.plugins_page, |row| {
                                row.bg(p.alias_interactive_bg_hover_solid)
                            })
                            .on_click(cx.listener(|hero, _, window, cx| hero.open_plugins_page(window, cx))),
                    )
                    .child(nav_row("nav-schedules", "clock-outline", cx.t("schedule.manager", "panel"), cx))
                    .child(nav_row("nav-more", "apps-add-outline", cx.t(ns::SIDEBAR, "panels.more"), cx)),
            )
            .child(self.workspace_section(cx))
            .child(self.sidebar_footer(cx))
    }

    fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .flex()
            .flex_col()
            .items_center()
            .size_full()
            .gap(px(sb::RAIL_GAP))
            .pt(px(sb::RAIL_PADDING_TOP))
            .px(px(sb::RAIL_PADDING_X))
            .pb(px(sb::RAIL_PADDING_BOTTOM))
            .child(
                div()
                    .id("sidebar-toggle")
                    .group("rail-toggle")
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(sb::RAIL_BUTTON))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|hero, _, window, cx| hero.toggle_sidebar(window, cx)))
                    .child(
                        div()
                            .group_hover("rail-toggle", |s| s.invisible())
                            .child(FishLogo::new(sb::BRAND_MARK)),
                    )
                    .child(
                        div()
                            .absolute()
                            .invisible()
                            .group_hover("rail-toggle", |s| s.visible())
                            .child(icon("panel-left-outline").size(18.0)),
                    ),
            )
            .child(
                div()
                    .id("new-session-rail")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(sb::RAIL_BUTTON))
                    .rounded(px(radius::MD))
                    .border(px(sb::NEW_SESSION_BORDER))
                    .border_color(p.alias_border_l3)
                    .bg(p.alias_button_elevated_fill)
                    .hover(move |s| s.bg(p.alias_button_floating_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(|hero, _, window, cx| hero.open_session(None, window, cx)))
                    .child(icon("new-chat-outline").size(18.0).color(p.alias_label_primary)),
            )
            .child(div().flex_1())
            .child(
                icon_button("more-rail", "ellipsis-outline", 18.0, cx)
                    .track_focus(&self.settings.opener)
                    .size(px(sb::RAIL_BUTTON))
                    .on_click(cx.listener(|hero, _, window, cx| hero.open_settings(window, cx))),
            )
    }

    fn sidebar_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        icon_button("sidebar-toggle", "panel-left-outline", 16.0, cx)
            .on_click(cx.listener(|hero, _, window, cx| hero.toggle_sidebar(window, cx)))
    }

    fn new_session_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .id("new-session")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(sb::LABEL_GAP))
            .mx(px(sb::PAINT_INSET + 1.0))
            .h(px(sb::NEW_SESSION_HEIGHT))
            .px(px(sb::NEW_SESSION_PADDING_X))
            .rounded(px(radius::MD))
            .border(px(sb::NEW_SESSION_BORDER))
            .border_color(p.alias_border_l3)
            .bg(p.alias_button_elevated_fill)
            .hover(move |s| s.bg(p.alias_button_floating_hover))
            .cursor_pointer()
            .font_weight(FontWeight::MEDIUM)
            .line_height(px(sb::NEW_SESSION_LINE_HEIGHT))
            .on_click(cx.listener(|hero, _, window, cx| hero.open_session(None, window, cx)))
            .child(icon("new-chat-outline").medium().size(14.0).color(p.alias_label_primary))
            .child(truncated(cx.t(ns::SIDEBAR, "session.new")))
    }

    fn workspace_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let empty = self.sessions.items.is_empty() && !self.sessions.failed;
        let flat = self.sessions.view.group_by == super::sidebar_view::GroupBy::Flat;
        let header = match self.search_header(cx) {
            Some(search) => search,
            None => div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .h(px(32.0))
                .pl(px(11.0))
                .child(
                    div()
                        .flex_1()
                        .text_color(p.alias_label_secondary)
                        .line_height(px(20.0))
                        .child(cx.t(
                            ns::WORKSPACE,
                            if flat { "section.sessions" } else { "section.workspaces" },
                        )),
                )
                .child(
                    icon_button("search-sessions", "search-outline", 16.0, cx)
                        .on_click(cx.listener(|hero, _, window, cx| hero.open_search(window, cx))),
                )
                .child(
                    icon_button("filter-sessions", "sliders-two-outline", 16.0, cx)
                        .when(self.sessions.view_menu, |button| {
                            button.bg(p.alias_interactive_bg_hover)
                        })
                        .on_click(cx.listener(|hero, _, _, cx| hero.toggle_view_menu(cx))),
                )
                .child(
                    icon_button("add-workspace", "project-add-outline", 16.0, cx).on_click(
                        cx.listener(|hero, _, window, cx| hero.open_add_workspace(window, cx)),
                    ),
                )
                .into_any_element(),
        };
        if let Some(results) = self.search_results(cx) {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .mt(px(WORKSPACES_MARGIN_TOP))
                .child(header)
                .child(results);
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .mt(px(WORKSPACES_MARGIN_TOP))
            .child(header)
            .child(if empty {
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .mt(px(80.0))
                    .px(px(12.0))
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(p.alias_label_tertiary)
                    .child(
                        div()
                            .mb(px(4.0))
                            .child(icon("queue-outline").size(24.0).color(p.alias_label_caption)),
                    )
                    .child(cx.t(ns::WORKSPACE, "empty.none"))
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .when(self.sessions.failed, |column| {
                        column.child(cx.t(ns::COMMON, "load.failed"))
                    })
                    .child(self.sessions.list.clone())
                    .into_any_element()
            })
    }

    fn sidebar_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let item = |id: &'static str, label: SharedString, cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(40.0))
                .px(px(12.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .text_size(px(14.0))
                .line_height(px(22.0))
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                .on_click(cx.listener(move |hero, _, window, cx| {
                    hero.more_open = false;
                    if id == "more-settings" {
                        hero.open_settings(window, cx);
                    }
                    cx.notify();
                }))
                .child(label)
        };
        let menu = self.more_open.then(|| {
            div()
                .absolute()
                .left(px(sb::PAINT_INSET))
                .bottom(px(36.0))
                .w(px(116.0))
                .flex()
                .flex_col()
                .p(px(4.0))
                .rounded(px(12.0))
                .bg(p.alias_bg_base)
                .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
                .occlude()
                .child(item("more-settings", cx.t("settings", "title"), cx))
                .child(item("more-feedback", cx.t("settings.account", "contactUs"), cx))
                .child(item("more-sign-in", cx.t("settings.account", "signIn"), cx))
        });
        div()
            .relative()
            .flex_none()
            .children(menu)
            .child(
                div()
                    .id("sidebar-more")
                    .track_focus(&self.settings.opener)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(32.0))
                    .mx(px(sb::PAINT_INSET))
                    .mb(px(4.0))
                    .px(px(8.0))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .line_height(px(20.0))
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|hero, _, _, cx| {
                        hero.more_open = !hero.more_open;
                        cx.notify();
                    }))
                    .child(icon("ellipsis-outline").size(16.0).color(p.alias_label_secondary))
                    .child(cx.t(ns::COMMON, "more")),
            )
    }
}

fn nav_row(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    cx: &Context<Hero>,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(NAV_ROW_HEIGHT))
        .px(px(7.0))
        .rounded(px(radius::MD))
        .cursor_pointer()
        .line_height(px(22.0))
        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        .child(icon(glyph).size(16.0).color(p.alias_label_primary))
        .child(truncated(label))
}
