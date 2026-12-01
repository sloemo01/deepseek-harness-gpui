//! Left sidebar shell from the oracle `Sidebar` and `WorkspaceBrowser` views.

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
/// Oracle gap between the New Session button and the first navigation row.
const NAV_MARGIN_TOP: f32 = 18.0;
/// Oracle gap between the last navigation row and the Workspaces header.
const WORKSPACES_MARGIN_TOP: f32 = 10.0;

impl Hero {
    /// Current sidebar width that the main column must leave free.
    pub(super) fn sidebar_width(&self) -> f32 {
        if self.sessions.open {
            SIDEBAR_WIDTH
        } else {
            RAIL_WIDTH
        }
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
        self.pages.account_menu = false;
        self.settings.open = true;
        crate::diagnostics::set_settings_open(true);
        self.settings.focus.focus(window);
        self.load_settings(window, cx);
        self.refresh_selected_remote_settings(window, cx);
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
        let animate = self.sidebar_generation > 0 && !super::motion::reduced();
        let content = if wide {
            self.wide_sidebar(cx).into_any_element()
        } else {
            self.rail(cx).into_any_element()
        };
        let column = div()
            .id(SharedString::from(format!(
                "sidebar-{}",
                self.sidebar_generation
            )))
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .w(px(to))
            .overflow_hidden()
            .bg(p.specific_sidebar_fill)
            .border_r(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l1)
            .font_family(cx.theme().typography.text_family.clone())
            .child(content);
        if animate {
            column
                .with_animation(
                    "sidebar-width",
                    Animation::new(motion::STANDARD).with_easing(ease_in_out),
                    move |column, delta| column.w(px(from + (to - from) * delta)),
                )
                .into_any_element()
        } else {
            column.into_any_element()
        }
    }

    fn wide_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let code = theme.typography.code_family.clone();
        let version: SharedString = env!("DSH_BUILD_LABEL").into();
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
                    .mt(px(NAV_MARGIN_TOP))
                    .px(px(sb::PAINT_INSET))
                    .child(self.panel_list(cx)),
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
                    .on_click(
                        cx.listener(|hero, _, window, cx| hero.open_session(None, window, cx)),
                    )
                    .child(
                        icon("new-chat-outline")
                            .size(18.0)
                            .color(p.alias_label_primary),
                    ),
            )
            .child(div().flex_1())
            .child(self.account_launcher(false, cx))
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
            .child(
                icon("new-chat-outline")
                    .medium()
                    .size(14.0)
                    .color(p.alias_label_primary),
            )
            .child(truncated(cx.t(ns::SIDEBAR, "session.new")))
    }

    fn workspace_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let menu_open = self.sessions.menu.is_some() || self.sessions.workspace_menu.is_some();
        self.sessions
            .list
            .update(cx, |list, cx| list.set_plain_rows(menu_open, cx));
        let p = cx.theme().palette;
        let flat = self.sessions.view.group_by == super::sidebar_view::GroupBy::Flat;
        // Oracle WorkspaceBrowser: grouped views are empty only without
        // workspace groups; the flat view only without session rows.
        let empty = !self.sessions.failed
            && if flat {
                self.sessions.items.is_empty()
            } else {
                self.workspaces.is_empty()
            };
        let header = match self.search_header(cx) {
            Some(search) => search,
            None => div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .h(px(36.0))
                .pl(px(11.0))
                .child(
                    div()
                        .flex_1()
                        .text_color(p.alias_label_secondary)
                        .line_height(px(20.0))
                        .child(cx.t(
                            ns::WORKSPACE,
                            if flat {
                                "section.sessions"
                            } else {
                                "section.workspaces"
                            },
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
                        div().mb(px(4.0)).child(
                            icon("queue-outline")
                                .size(24.0)
                                .color(p.alias_label_caption),
                        ),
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
        div()
            .flex()
            .items_center()
            .justify_between()
            .pr(px(8.0))
            .child(self.account_launcher(true, cx))
            .children(self.connection_pill(cx))
    }
}
