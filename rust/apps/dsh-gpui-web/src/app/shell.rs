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
    Animation, AnimationExt, AnyElement, App, Context, FontWeight, IntoElement, ParentElement,
    PathBuilder, SharedString, Styled, Window, canvas, div, point, prelude::*, px,
};

use dsh_ui_prelude::navigation::NavigationId;

/// Height of the band the macOS traffic lights take at the window's top.
pub(super) const FRAME_TOP_CLEARANCE: f32 = 48.0;
/// Horizontal clearance the macOS traffic lights need at the window's
/// top-left. Header content must start past it whenever no sidebar column
/// covers the band.
pub(super) const TRAFFIC_LIGHTS_INSET: f32 = 78.0;
/// Space around the floating sidebar pill on the macOS frame.
pub(super) const PILL_GUTTER: f32 = 8.0;
/// Corner radius of the floating sidebar pill.
pub(super) const PILL_RADIUS: f32 = 16.0;

/// The top inset of the floating sidebar pills, or `None` off the macOS
/// frame where the sidebars are plain columns.
pub(super) fn pill_frame(window: &Window) -> Option<f32> {
    crate::platform::darwin_frame()
        .then(|| if window.is_fullscreen() { PILL_GUTTER } else { FRAME_TOP_CLEARANCE })
}

/// Top clearance every overlay surface keeps on the macOS frame: the 48px
/// traffic-light strip plus a 20px margin. Zero in full screen, where the
/// system hides the lights, and zero off the frame.
pub(super) fn overlay_top_inset(window: &Window) -> f32 {
    if crate::platform::darwin_frame() && !window.is_fullscreen() {
        FRAME_TOP_CLEARANCE + 20.0
    } else {
        0.0
    }
}

/// The band above a sidebar pill: dragging it moves the window and a double
/// click zooms it, as on a title bar.
pub(super) fn window_drag_band(height: f32) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(height))
        .on_mouse_down(gpui::MouseButton::Left, |event, window, _| {
            if event.click_count == 2 {
                window.titlebar_double_click();
            } else {
                window.start_window_move();
            }
        })
}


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
const SIDEBAR_BLUR: f32 = 40.0;
const SIDEBAR_BLUR_SATURATION: f32 = 1.5;

fn sidebar_fill(cx: &App) -> gpui::Hsla {
    let fill = cx.theme().palette.alias_bg_base;
    let alpha = if super::motion::reduced() {
        1.0
    } else if cx.theme().appearance.is_dark() {
        0.76
    } else {
        0.80
    };
    gpui::Hsla::from(fill).alpha(alpha)
}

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
        } else if self.drawer() {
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
        } else if crate::platform::darwin_frame() {
            self.sidebar_width_at(now) + 2.0 * PILL_GUTTER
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

    pub(super) fn left_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
            self.rail(RAIL_ENTER_OFFSET * (1.0 - opacity), window, cx)
                .into_any_element()
        };
        let inner = div()
            .flex_none()
            .w(px(if wide { SIDEBAR_WIDTH } else { RAIL_WIDTH }))
            .h_full()
            .opacity(if wide_enter { 1.0 } else { opacity })
            .child(content);
        let font = cx.theme().typography.text_family.clone();
        let sliding = self.sidebar_slide.is_some();
        let fill = sidebar_fill(cx);
        let Some(top) = pill_frame(window) else {
            window.set_background_effect_rect(None, px(0.0));
            return div()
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
                .font_family(font)
                .child(inner)
                .into_any_element();
        };
        let viewport_height = f32::from(window.viewport_size().height);
        window.set_background_effect_rect(
            Some(gpui::bounds(
                gpui::point(px(PILL_GUTTER), px(top)),
                gpui::size(
                    px(width),
                    px((viewport_height - top - PILL_GUTTER).max(0.0)),
                ),
            )),
            px(PILL_RADIUS),
        );
        // Paint the shell background everywhere except the pill's rounded
        // rectangle; opaque pixels beneath the pill would hide vibrancy.
        let background = p.alias_bg_base;
        let margins = canvas(
            move |_, _, _| (),
            move |bounds, (), window, _| {
                let outer_x = f32::from(bounds.origin.x);
                let outer_y = f32::from(bounds.origin.y);
                let outer_w = f32::from(bounds.size.width);
                let outer_h = f32::from(bounds.size.height);
                let inset = 0.5;
                let inner_x = outer_x + PILL_GUTTER + inset;
                let inner_y = outer_y + top + inset;
                let inner_w = (width - 2.0 * inset).max(0.0);
                let inner_h = (viewport_height - top - PILL_GUTTER - 2.0 * inset).max(0.0);
                if outer_w <= 0.0 || outer_h <= 0.0 || inner_w <= 0.0 || inner_h <= 0.0 {
                    return;
                }
                let right = outer_x + outer_w;
                let bottom = outer_y + outer_h;
                let inner_right = inner_x + inner_w;
                let inner_bottom = inner_y + inner_h;
                let radius = (PILL_RADIUS - inset).min(inner_w / 2.0).min(inner_h / 2.0);
                let curve = radius * 0.5522847498;
                let mut surround = PathBuilder::fill();
                surround.move_to(point(px(outer_x), px(outer_y)));
                surround.line_to(point(px(right), px(outer_y)));
                surround.line_to(point(px(right), px(bottom)));
                surround.line_to(point(px(outer_x), px(bottom)));
                surround.close();
                surround.move_to(point(px(inner_x + radius), px(inner_y)));
                surround.line_to(point(px(inner_right - radius), px(inner_y)));
                surround.cubic_bezier_to(
                    point(px(inner_right), px(inner_y + radius)),
                    point(px(inner_right - curve), px(inner_y)),
                    point(px(inner_right), px(inner_y + radius - curve)),
                );
                surround.line_to(point(px(inner_right), px(inner_bottom - radius)));
                surround.cubic_bezier_to(
                    point(px(inner_right - radius), px(inner_bottom)),
                    point(px(inner_right), px(inner_bottom - radius + curve)),
                    point(px(inner_right - radius + curve), px(inner_bottom)),
                );
                surround.line_to(point(px(inner_x + radius), px(inner_bottom)));
                surround.cubic_bezier_to(
                    point(px(inner_x), px(inner_bottom - radius)),
                    point(px(inner_x + radius - curve), px(inner_bottom)),
                    point(px(inner_x), px(inner_bottom - radius + curve)),
                );
                surround.line_to(point(px(inner_x), px(inner_y + radius)));
                surround.cubic_bezier_to(
                    point(px(inner_x + radius), px(inner_y)),
                    point(px(inner_x), px(inner_y + radius - curve)),
                    point(px(inner_x + radius - curve), px(inner_y)),
                );
                surround.close();
                if let Ok(surround) = surround.build() {
                    window.paint_path(surround, background);
                }
            },
        )
        .absolute()
        .inset_0();
        // On the macOS frame the sidebar floats as a rounded pill below the
        // traffic lights; the band above it moves the window.
        div()
            .absolute()
            .top_0()
            .left_0()
            .bottom_0()
            .h_full()
            .w(px(width + 2.0 * PILL_GUTTER))
            .pt(px(top))
            .px(px(PILL_GUTTER))
            .pb(px(PILL_GUTTER))
            .child(margins)
            .child(window_drag_band(top))
            .child(
                div()
                    .id("left-sidebar")
                    .relative()
                    .flex()
                    .flex_col()
                    .h_full()
                    .w(px(width))
                    .overflow_hidden()
                    .rounded(px(PILL_RADIUS))
                    .occlude()
                    .when(!sliding && super::uses_shell_background(cx), |sidebar| {
                        sidebar.backdrop_filter(px(SIDEBAR_BLUR), SIDEBAR_BLUR_SATURATION)
                    })
                    .bg(fill)
                    .border(dsh_ui_prelude::components::hairline())
                    .border_color(p.alias_border_l3)
                    .font_family(font)
                    .child(inner),
            )
            .into_any_element()
    }

    /// The sidebar over a masked main column, `shown` pixels of it on screen,
    /// and the button that opens it.
    fn drawer_sidebar(&self, shown: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        window.set_background_effect_rect(None, px(0.0));
        let p = cx.theme().palette;
        crate::diagnostics::set_sidebar_slide(shown, true, 1.0);
        if shown <= 0.0 {
            // On the macOS frame the opener must clear the traffic lights,
            // which the hidden sidebar no longer covers.
            let opener_left = if crate::platform::darwin_frame() && !window.is_fullscreen() {
                TRAFFIC_LIGHTS_INSET
            } else {
                12.0
            };
            return icon_button("sidebar-opener", "panel-left-outline", 16.0, cx)
                .absolute()
                .top(px(11.0))
                .left(px(opener_left))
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
                // The slide-over panel is the same floating rounded pill the
                // docked layout uses, sliding in over the mask. `shown` runs
                // 0..SIDEBAR_WIDTH; the pill is fully off screen at zero and
                // rests one gutter in from the window's left edge when open.
                {
                    let pill_span = SIDEBAR_WIDTH + 2.0 * PILL_GUTTER;
                    let slide_left = shown * (pill_span / SIDEBAR_WIDTH) - pill_span;
                    let top = if crate::platform::darwin_frame() && !window.is_fullscreen() {
                        FRAME_TOP_CLEARANCE
                    } else {
                        PILL_GUTTER
                    };
                    div()
                        .absolute()
                        .top(px(top))
                        .bottom_0()
                        .left(px(slide_left))
                        .w(px(pill_span))
                        .px(px(PILL_GUTTER))
                        .pb(px(PILL_GUTTER))
                        .child(
                            div()
                                .id("left-sidebar")
                                .size_full()
                                .overflow_hidden()
                                .rounded(px(PILL_RADIUS))
                                .occlude()
                                .when(self.sidebar_slide.is_none(), |sidebar| {
                                    sidebar.backdrop_filter(px(SIDEBAR_BLUR), SIDEBAR_BLUR_SATURATION)
                                })
                                .bg(sidebar_fill(cx))
                                .border(dsh_ui_prelude::components::hairline())
                                .border_color(p.alias_border_l3)
                                .font_family(cx.theme().typography.text_family.clone())
                                .child(self.wide_sidebar(1.0, window, cx)),
                        )
                },
            )
            .into_any_element()
    }

    fn wide_sidebar(&self, enter_opacity: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let code = theme.typography.code_family.clone();
        let version: SharedString = env!("DSH_BUILD_LABEL").into();
        // A plugin's sidebar.brand.name entry replaces the local-build name,
        // as wide as its content measures.
        let brand_name = super::plugin_bridge::has_slot("sidebar.brand.name").then(|| {
            super::plugin_bridge::measure("sidebar-brand-name").map_or(80.0, |(width, _)| width.max(1.0))
        });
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
                            .opacity(enter_opacity)
                            .child(FishLogo::new(sb::BRAND_MARK))
                            .when_some(brand_name, |identity, width| {
                                identity.child(div().flex_none().w(px(width)).h(px(sb::BRAND_MARK)).child(
                                    super::plugin_bridge::surface(
                                        "sidebar-brand-name".to_owned(),
                                        serde_json::json!({ "kind": "slot", "slot": "sidebar.brand.name" }).to_string(),
                                    ),
                                ))
                            })
                            .when(brand_name.is_none(), |identity| identity.child(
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
                            )),
                    )
                    .child(self.sidebar_toggle(cx)),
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
            .children(self.sidebar_footer_actions(true))
            .child(self.sidebar_footer(cx))
    }

    fn rail(&self, offset: f32, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        // Inside the macOS pill the rail's inset matches its sides.
        let top = if crate::platform::darwin_frame() {
            sb::RAIL_PADDING_X
        } else {
            sb::RAIL_PADDING_TOP
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .size_full()
            .gap(px(sb::RAIL_GAP))
            .pt(px(top))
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
            .children(self.sidebar_footer_actions(false))
            .child(self.account_launcher(false, cx))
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

    fn workspace_section(&self, enter_opacity: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        // Before both baselines arrive the list is unknown, not empty.
        let empty = !self.sessions.failed
            && self.sessions.baseline_ready
            && self.workspace_baseline_ready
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
                    #[cfg(not(target_arch = "wasm32"))]
                    if self.sessions.baseline_ready
                        && self.workspace_baseline_ready
                        && self.sessions.has_live_sidebar_rows
                        && self.sidebar_open()
                    {
                        crate::launch_trace::observe_shell_frame(window);
                    }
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

    /// Optional third-party actions above the sidebar foot, full-width as in
    /// the original client.
    fn sidebar_footer_actions(&self, wide: bool) -> Option<AnyElement> {
        if !super::plugin_bridge::has_slot("sidebar.footer.action") {
            return None;
        }
        // Wide and rail never coexist; reusing one surface keeps one plugin
        // instance (and one popover owner) across sidebar width transitions.
        let id = "sidebar-footer-actions";
        let height = super::plugin_bridge::measure(id)
            .map_or(32.0, |(_, height)| height.max(1.0));
        Some(
            div()
                .flex_none()
                .when(wide, |seat| seat.w_full())
                // Oracle collapsed `.footerActions` is auto-width and centered,
                // letting its content use the full 56px rail rather than the
                // 36px width left inside the rail's horizontal padding.
                .when(!wide, |seat| seat.w(px(RAIL_WIDTH)))
                .h(px(height))
                .child(super::plugin_bridge::surface(
                    id.to_owned(),
                    serde_json::json!({
                        "kind": "slot",
                        "slot": "sidebar.footer.action",
                        "owner": { "wide": wide },
                    })
                    .to_string(),
                ))
                .into_any_element(),
        )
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
