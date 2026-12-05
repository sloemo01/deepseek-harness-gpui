//! Left sidebar shell from the oracle `Sidebar` and `WorkspaceBrowser` views.

use dsh_ui_prelude::{
    ActiveTheme, FishLogo, Localize,
    components::{icon_button, truncated},
    hint::{Side, hint, shortcut_keys},
    icons::icon,
    locale::ns,
    metrics::{motion, radius, sidebar as sb},
};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, IntoElement, ParentElement,
    SharedString, Styled, Window, div, prelude::*, px,
};

use dsh_ui_prelude::navigation::NavigationId;

/// Height of the macOS window's top strip over the sidebar; its 2px foot
/// centres the 28px toggle at y 25, level with the traffic lights.
const WINDOW_STRIP_HEIGHT: f32 = 52.0;
/// How far the logo row tucks back under the strip.
const WINDOW_STRIP_TUCK: f32 = 12.0;
/// Inline band the macOS window chrome takes from the main column's start
/// while the sidebar is hidden: traffic lights to x 68, the seat's two 28px
/// controls from x 88, then 8px of air. In full screen only the controls
/// remain, from x 12.
const LEADING_CLEARANCE: f32 = 160.0;
const LEADING_CLEARANCE_FULLSCREEN: f32 = 84.0;

use super::Hero;

/// Expanded oracle sidebar column width.
pub(super) const SIDEBAR_WIDTH: f32 = 280.0;
/// Collapsed rail width: `RAIL_BUTTON` plus both rail paddings.
pub(super) const RAIL_WIDTH: f32 = sb::RAIL_BUTTON + 2.0 * sb::RAIL_PADDING_X;
/// Oracle gap between the New Session button and the first navigation row.
const NAV_MARGIN_TOP: f32 = 18.0;
/// Oracle gap between the last navigation row and the Workspaces header.
const WORKSPACES_MARGIN_TOP: f32 = 10.0;
/// Oracle `SIDEBAR_AUTO_COLLAPSE`: narrower windows start with the rail.
const AUTO_COLLAPSE_BELOW: f32 = 1024.0;
/// Oracle `SIDEBAR_DRAWER_BREAKPOINT`: narrower windows have no rail, and the
/// expanded sidebar covers the main column.
const DRAWER_BELOW: f32 = 768.0;
const RAIL_SETTLE_MS: f32 = 150.0;
const RAIL_ENTER_OFFSET: f32 = 49.0;

pub(super) struct SidebarSlide {
    started: f64,
    from: f32,
}

impl SidebarSlide {
    fn elapsed(&self, now: f64) -> f32 {
        (now - self.started).max(0.0) as f32
    }

    fn width(&self, now: f64, target: f32) -> f32 {
        let progress = self.elapsed(now) / motion::SLOW.as_millis() as f32;
        self.from + (target - self.from) * motion::ease_in_out(progress)
    }
}

impl Hero {
    /// Current sidebar width that the main column must leave free.
    pub(super) fn sidebar_width(&self) -> f32 {
        self.sidebar_column(crate::platform::date_now())
    }

    fn sidebar_width_at(&self, now: f64) -> f32 {
        let target = self.sidebar_target_width();
        self.sidebar_slide
            .as_ref()
            .map_or(target, |slide| slide.width(now, target))
    }

    fn sidebar_target_width(&self) -> f32 {
        if self.sidebar_open() {
            SIDEBAR_WIDTH
        } else if self.drawer() || crate::platform::darwin_frame() {
            // The macOS frame keeps no rail: the window strip's seat holds
            // the reopen controls instead.
            0.0
        } else {
            RAIL_WIDTH
        }
    }

    /// Whether the sidebar shows its full content.
    pub(super) fn sidebar_open(&self) -> bool {
        if self.sessions.viewport < AUTO_COLLAPSE_BELOW {
            self.sessions.narrow_open
        } else {
            self.sessions.open
        }
    }

    /// Whether the window is too narrow for the sidebar to have a column.
    pub(super) fn drawer(&self) -> bool {
        self.sessions.viewport < DRAWER_BELOW
    }

    /// Follow the window width; crossing a breakpoint drops the manual choice
    /// made below it.
    pub(super) fn sync_viewport(&mut self, window: &Window) {
        let width = f32::from(window.viewport_size().width);
        let before = std::mem::replace(&mut self.sessions.viewport, width);
        if [AUTO_COLLAPSE_BELOW, DRAWER_BELOW]
            .iter()
            .any(|edge| (before < *edge) != (width < *edge))
        {
            self.sessions.narrow_open = false;
            self.sidebar_slide = None;
        }
        super::set_sidebar_width(self.sidebar_column(crate::platform::date_now()));
    }

    /// Width the sidebar takes from the main column.
    fn sidebar_column(&self, now: f64) -> f32 {
        if self.drawer() {
            0.0
        } else {
            self.sidebar_width_at(now)
        }
    }

    /// Leave the drawer after its content opened something behind it.
    pub(super) fn close_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer() && self.sidebar_open() {
            self.toggle_sidebar(window, cx);
        }
    }

    pub(super) fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = crate::platform::date_now();
        let from = self.sidebar_width_at(now);
        if self.sessions.viewport < AUTO_COLLAPSE_BELOW {
            self.sessions.narrow_open = !self.sessions.narrow_open;
        } else {
            self.sessions.open = !self.sessions.open;
        }
        self.sidebar_slide =
            (!super::motion::reduced()).then_some(SidebarSlide { started: now, from });
        if self.sidebar_open() {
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
        let signed_in = self.account.ui.read(cx).signed_in();
        if signed_in && self.settings.section == super::settings::Section::General {
            self.settings.section = super::settings::Section::Account;
        }
        self.account
            .ui
            .update(cx, |ui, cx| ui.set_settings_open(true, cx));
        super::plugin_bridge::ensure_mounted();
        crate::diagnostics::set_settings_open(true);
        self.settings.focus.focus(window);
        self.load_settings(window, cx);
        self.refresh_selected_remote_settings(window, cx);
        cx.notify();
    }

    pub(super) fn left_sidebar(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        self.sync_viewport(window);
        let now = crate::platform::date_now();
        let was_sliding = self.sidebar_slide.is_some();
        if let Some(slide) = &self.sidebar_slide {
            if super::motion::reduced() || slide.elapsed(now) >= motion::SLOW.as_millis() as f32 {
                self.sidebar_slide = None;
            } else {
                window.request_animation_frame();
            }
        }
        let width = self.sidebar_width_at(now);
        super::set_sidebar_width(self.sidebar_column(now));
        if self.drawer() {
            return self.drawer_sidebar(width, window, cx);
        }
        if crate::platform::darwin_frame() && width <= 0.0 {
            return self.leading_seat(window, cx);
        }
        if was_sliding {
            self.sync_composer(window, cx);
        }
        let elapsed = self.sidebar_slide.as_ref().map(|slide| slide.elapsed(now));
        let (wide, opacity) = if self.sidebar_open() {
            let opacity = elapsed.map_or(1.0, |ms| {
                motion::ease_in_out(ms / motion::STANDARD.as_millis() as f32)
            });
            (true, opacity)
        } else if let Some(ms) = elapsed {
            if ms < RAIL_SETTLE_MS {
                (true, 1.0 - motion::ease_in_out(ms / RAIL_SETTLE_MS))
            } else {
                (
                    false,
                    motion::ease_in_out((ms - RAIL_SETTLE_MS) / RAIL_SETTLE_MS),
                )
            }
        } else {
            (false, 1.0)
        };
        crate::diagnostics::set_sidebar_slide(width, wide, opacity);
        let p = cx.theme().palette;
        let wide_enter = wide && self.sidebar_open();
        let content = if wide {
            self.wide_sidebar(if wide_enter { opacity } else { 1.0 }, window, cx)
                .into_any_element()
        } else {
            self.rail(RAIL_ENTER_OFFSET * (1.0 - opacity), cx)
                .into_any_element()
        };
        div()
            .id("left-sidebar")
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .w(px(width))
            .overflow_hidden()
            .bg(p.specific_sidebar_fill)
            .border_r(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l3)
            .font_family(cx.theme().typography.text_family.clone())
            .child(
                div()
                    .flex_none()
                    .w(px(if wide { SIDEBAR_WIDTH } else { RAIL_WIDTH }))
                    .h_full()
                    .opacity(if wide_enter { 1.0 } else { opacity })
                    .child(content),
            )
            .into_any_element()
    }

    /// Inline space the title row of the main column leaves at its start for
    /// controls over the top-left corner: the macOS seat (traffic lights and
    /// two controls, of which the header's own 20px inset covers part), or
    /// the drawer's opener.
    pub(super) fn header_leading_pad(&self, window: &Window) -> f32 {
        if crate::platform::darwin_frame() && !self.drawer() && !self.sidebar_open() {
            let clearance = if window.is_fullscreen() {
                LEADING_CLEARANCE_FULLSCREEN
            } else {
                LEADING_CLEARANCE
            };
            clearance - 20.0
        } else if self.drawer() {
            28.0
        } else {
            0.0
        }
    }

    /// The macOS seat for a hidden sidebar: the sidebar opener and New
    /// session, beside the traffic lights and level with them; in full
    /// screen it takes their place.
    fn leading_seat(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        div()
            .absolute()
            .top(px(11.0))
            .left(px(if window.is_fullscreen() { 12.0 } else { 88.0 }))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                icon_button("sidebar-opener", "panel-left-outline", 16.0, cx)
                    .child(
                        hint("sidebar-opener-hint", cx.t(ns::SIDEBAR, "toggle.open"), Side::Bottom)
                            .keys(super::shortcuts_web::keys("sidebar.left.toggle"))
                            .delay(500),
                    )
                    .on_click(cx.listener(|hero, _, window, cx| hero.toggle_sidebar(window, cx))),
            )
            .child(
                icon_button("new-session-seat", "new-chat-outline", 16.0, cx)
                    .child(
                        hint("new-session-seat-hint", cx.t(ns::SIDEBAR, "session.new.label"), Side::Bottom)
                            .keys(super::shortcuts_web::keys("session.new"))
                            .delay(500),
                    )
                    .on_click(cx.listener(|hero, _, window, cx| hero.open_session(None, window, cx))),
            )
            .into_any_element()
    }

    /// The sidebar over a masked main column, `shown` pixels of it on screen,
    /// and the button that opens it.
    fn drawer_sidebar(&self, shown: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        crate::diagnostics::set_sidebar_slide(shown, true, 1.0);
        if shown <= 0.0 {
            return icon_button("sidebar-opener", "panel-left-outline", 16.0, cx)
                .absolute()
                .top(px(11.0))
                .left(px(12.0))
                .child(
                    hint(
                        "sidebar-opener-hint",
                        cx.t(ns::SIDEBAR, "toggle.open"),
                        Side::Bottom,
                    )
                    .keys(super::shortcuts_web::keys("sidebar.left.toggle"))
                    .delay(500),
                )
                .on_click(cx.listener(|hero, _, window, cx| hero.toggle_sidebar(window, cx)))
                .into_any_element();
        }
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("sidebar-mask")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(p.alias_bg_mask_1)
                    .opacity((shown / SIDEBAR_WIDTH).min(1.0))
                    .on_click(cx.listener(|hero, _, window, cx| {
                        if hero.sidebar_open() {
                            hero.toggle_sidebar(window, cx);
                        }
                    })),
            )
            .child(
                div()
                    .id("left-sidebar")
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(shown - SIDEBAR_WIDTH))
                    .w(px(SIDEBAR_WIDTH))
                    .occlude()
                    .bg(p.specific_sidebar_fill)
                    .font_family(cx.theme().typography.text_family.clone())
                    .child(self.wide_sidebar(1.0, window, cx)),
            )
            .into_any_element()
    }

    fn wide_sidebar(&self, enter_opacity: f32, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let code = theme.typography.code_family.clone();
        let version: SharedString = env!("DSH_BUILD_LABEL").into();
        let darwin = crate::platform::darwin_frame();
        let fullscreen = window.is_fullscreen();
        div()
            .flex()
            .flex_col()
            .size_full()
            .py(px(sb::BLOCK_PADDING))
            .px(px(sb::INLINE_PADDING))
            .text_size(px(sb::FONT_SIZE))
            .text_color(p.alias_label_primary)
            .when(darwin, |sidebar| sidebar.child(self.window_strip(fullscreen, cx)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(sb::LOGO_ROW_GAP))
                    .h(px(sb::LOGO_ROW_HEIGHT))
                    .when(darwin, |row| row.mt(px(-WINDOW_STRIP_TUCK)))
                    .pl(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(5.0))
                            .opacity(enter_opacity)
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
                                            .flex()
                                            .gap(px(0.72))
                                            .pl(px(3.0))
                                            .pr(px(3.72))
                                            .h(px(10.0))
                                            .rounded(px(2.0))
                                            .bg(p.alias_label_primary)
                                            .text_color(p.alias_bg_base)
                                            .font_family(code)
                                            .text_size(px(6.0))
                                            .line_height(px(10.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .children(version.chars().map(|glyph| {
                                                // Text boxes round up to whole pixels; the
                                                // code font advances 0.6em.
                                                div()
                                                    .flex_none()
                                                    .w(px(3.6))
                                                    .whitespace_nowrap()
                                                    .child(SharedString::from(glyph.to_string()))
                                            })),
                                    ),
                            ),
                    )
                    .when(!darwin, |row| row.child(self.sidebar_toggle(cx))),
            )
            .child(self.new_session_button(enter_opacity, cx))
            .child(
                div()
                    .mt(px(NAV_MARGIN_TOP))
                    .px(px(sb::PAINT_INSET))
                    .child(self.panel_list(true, enter_opacity, cx)),
            )
            .child(self.workspace_section(enter_opacity, window, cx))
            .child(
                // A definite width lets the card's copy wrap.
                div()
                    .w_full()
                    .flex_none()
                    .px(px(sb::PAINT_INSET))
                    .pb(px(8.0))
                    .child(self.account.ui.read(cx).render_notices()),
            )
            .child(self.sidebar_footer(cx))
    }

    fn rail(&self, offset: f32, cx: &mut Context<Self>) -> impl IntoElement {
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
                    .left(px(offset))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(sb::RAIL_BUTTON))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|hero, _, window, cx| hero.toggle_sidebar(window, cx)))
                    .child(
                        hint(
                            "sidebar-toggle-hint",
                            cx.t(ns::SIDEBAR, "toggle.open"),
                            Side::Right,
                        )
                        .keys(super::shortcuts_web::keys("sidebar.left.toggle"))
                        .delay(500),
                    )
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
                    .relative()
                    .left(px(offset))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(sb::RAIL_BUTTON))
                    .rounded(px(radius::MD))
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .cursor_pointer()
                    .on_click(
                        cx.listener(|hero, _, window, cx| hero.open_session(None, window, cx)),
                    )
                    .child(
                        hint(
                            "new-session-rail-hint",
                            cx.t(ns::SIDEBAR, "session.new.label"),
                            Side::Right,
                        )
                        .keys(super::shortcuts_web::keys("session.new"))
                        .delay(500),
                    )
                    .child(
                        icon("new-chat-outline")
                            .size(18.0)
                            .color(p.alias_label_primary),
                    ),
            )
            .child(
                div()
                    .id("rail-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .relative()
                            .left(px(offset))
                            .flex()
                            .flex_col()
                            .gap(px(sb::RAIL_GAP))
                            .child(self.panel_list(false, 1.0, cx))
                            .child(
                                icon_button("add-workspace", "project-add-outline", 18.0, cx)
                                    .size(px(sb::RAIL_BUTTON))
                                    .text_color(p.alias_label_primary)
                                    .rounded(px(radius::MD))
                                    .relative()
                                    .child(
                                        hint(
                                            "add-workspace-hint",
                                            cx.t(ns::WORKSPACE, "workspace.add"),
                                            Side::Right,
                                        )
                                        .keys(super::shortcuts_web::keys("workspace.add")),
                                    )
                                    .on_click(cx.listener(|hero, _, window, cx| {
                                        hero.open_add_workspace(window, cx)
                                    })),
                            )
                            .child(
                                icon_button("search-sessions", "search-outline", 18.0, cx)
                                    .size(px(sb::RAIL_BUTTON))
                                    .text_color(p.alias_label_primary)
                                    .rounded(px(radius::MD))
                                    .relative()
                                    .child(
                                        hint(
                                            "search-sessions-hint",
                                            cx.t(ns::WORKSPACE, "search"),
                                            Side::Right,
                                        )
                                        .keys(super::shortcuts_web::keys("session.search")),
                                    )
                                    .on_click(cx.listener(|hero, _, window, cx| {
                                        hero.open_search(window, cx)
                                    })),
                            ),
                    ),
            )
            .child(self.account_launcher(false, cx))
    }

    /// The macOS window's top strip over the sidebar: it holds the sidebar
    /// toggle beside the traffic lights and moves the window when dragged.
    /// In full screen the lights are hidden and the toggle takes their place.
    fn window_strip(&self, fullscreen: bool, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("window-strip")
            .flex()
            .flex_none()
            .items_center()
            .map(|strip| if fullscreen { strip.justify_start() } else { strip.justify_end() })
            .h(px(WINDOW_STRIP_HEIGHT))
            .mt(px(-sb::BLOCK_PADDING))
            .mx(px(-sb::INLINE_PADDING))
            .px(px(12.0))
            .pb(px(2.0))
            .on_mouse_down(gpui::MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            .child(
                div()
                    .relative()
                    .when(!fullscreen, |seat| seat.left(px(4.0)))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.sidebar_toggle(cx)),
            )
    }

    fn sidebar_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        icon_button("sidebar-toggle", "panel-left-outline", 16.0, cx)
            .relative()
            .child(
                hint(
                    "sidebar-toggle-hint",
                    cx.t(ns::SIDEBAR, "toggle.collapse"),
                    Side::Right,
                )
                .keys(super::shortcuts_web::keys("sidebar.left.toggle"))
                .delay(500),
            )
            .on_click(cx.listener(|hero, _, window, cx| hero.toggle_sidebar(window, cx)))
    }

    fn new_session_button(&self, enter_opacity: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .id("new-session")
            .group("new-session")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(sb::LABEL_GAP))
            .mx(px(sb::PAINT_INSET + 1.0))
            .h(px(sb::NEW_SESSION_HEIGHT))
            .px(px(sb::NEW_SESSION_PADDING_X))
            .rounded(px(radius::MD))
            .border(dsh_ui_prelude::components::hairline())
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
            .child(truncated(cx.t(ns::SIDEBAR, "session.new")).opacity(enter_opacity))
            .child(
                shortcut_keys(super::shortcuts_web::keys("session.new"), cx)
                    .absolute()
                    .right(px(sb::NEW_SESSION_PADDING_X))
                    .top_0()
                    .h_full()
                    .font_weight(FontWeight::NORMAL)
                    .invisible()
                    .group_hover("new-session", |s| s.visible()),
            )
    }

    fn workspace_section(&self, enter_opacity: f32, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu_open = matches!(
            self.header_menu,
            Some(
                super::header_menus::HeaderMenu::Session(..)
                    | super::header_menus::HeaderMenu::Workspace(..)
            )
        );
        self.sessions.list.update(cx, |list, cx| {
            list.set_plain_rows(menu_open, cx);
            let row = match &self.header_menu {
                Some(super::header_menus::HeaderMenu::Session(id, _)) => {
                    Some(NavigationId::Session(id.clone()))
                }
                Some(super::header_menus::HeaderMenu::Workspace(id, _)) => {
                    Some(NavigationId::Workspace(id.clone()))
                }
                _ => None,
            };
            list.hold_row(row, cx);
        });
        let p = cx.theme().palette;
        let flat = self.sessions.view.group_by == super::sidebar_view::GroupBy::Flat;
        let fade = |id, content: AnyElement| {
            let container = div().flex().flex_col().flex_1().min_h_0().child(content);
            if super::motion::reduced() {
                crate::diagnostics::set_workspace_list_frame(id, 1.0);
                return container.into_any_element();
            }
            container
                .with_animation(
                    id,
                    Animation::new(motion::STANDARD).with_easing(motion::ease_in_out),
                    move |element, opacity| {
                        crate::diagnostics::set_workspace_list_frame(id, opacity);
                        element.opacity(opacity)
                    },
                )
                .into_any_element()
        };
        // Oracle WorkspaceBrowser: grouped views are empty only without
        // workspace groups; the flat view only without session rows.
        let empty = !self.sessions.failed
            && if flat {
                self.sessions.items.is_empty()
            } else {
                self.workspaces.is_empty()
            };
        let title = cx.t(
            ns::WORKSPACE,
            if flat {
                "section.sessions"
            } else {
                "section.workspaces"
            },
        );
        let actions = vec![
            icon_button("filter-sessions", "sliders-two-outline", 16.0, cx)
                .relative()
                .child(
                    hint(
                        "filter-sessions-hint",
                        cx.t(ns::WORKSPACE, "viewOptions.label"),
                        Side::Bottom,
                    )
                    .delay(500),
                )
                .child({
                    let seat = self.sessions.view_button.clone();
                    gpui::canvas(|_, _, _| (), move |bounds, _, _, _| seat.set(bounds))
                        .absolute()
                        .inset_0()
                })
                .opacity(enter_opacity)
                .when(self.sessions.view_menu, |button| {
                    button.bg(p.alias_interactive_bg_hover)
                })
                .on_click(cx.listener(|hero, event, _, cx| {
                    if !super::press::closed_by(super::sidebar_view::VIEW_MENU, event) {
                        hero.toggle_view_menu(cx);
                    }
                }))
                .into_any_element(),
            icon_button("add-workspace", "project-add-outline", 16.0, cx)
                .relative()
                .child(
                    hint(
                        "add-workspace-hint",
                        cx.t(ns::WORKSPACE, "workspace.add"),
                        Side::Bottom,
                    )
                    .keys(super::shortcuts_web::keys("workspace.add"))
                    .delay(500),
                )
                .on_click(cx.listener(|hero, _, window, cx| hero.open_add_workspace(window, cx)))
                .into_any_element(),
        ];
        let header = self.section_header(title, enter_opacity, actions, window, cx);
        if let Some(results) = self.search_results(cx) {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .mt(px(WORKSPACES_MARGIN_TOP))
                .child(header)
                .child(fade("workspace-search-motion", results));
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .mt(px(WORKSPACES_MARGIN_TOP))
            .child(header)
            .children(self.selection_bar(cx))
            .child(fade(
                if flat {
                    "workspace-flat-motion"
                } else {
                    "workspace-tree-motion"
                },
                if empty {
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
                },
            ))
    }

    fn sidebar_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(self.account_launcher(true, cx))
            .children(
                self.connection_pill(cx)
                    .map(|pill| div().flex_none().pr(px(8.0)).child(pill)),
            )
    }
}
