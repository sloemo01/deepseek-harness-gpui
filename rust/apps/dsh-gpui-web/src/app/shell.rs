//! Left sidebar shell from the oracle `Sidebar` and `WorkspaceBrowser` views.

use dsh_ui_prelude::{
    ActiveTheme, FishLogo, Localize,
    components::{icon_button, truncated},
    hint::{Side, hint, shortcut_keys},
    icons::icon,
    locale::ns,
    metrics::{motion, radius, sidebar as sb},
    touch,
};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, FontWeight, IntoElement, ParentElement,
    SharedString, Styled, Window, canvas, div, point, prelude::*, px,
};

use dsh_client_ui_brand_official::units::u144a::official_brand_name;
use dsh_client_ui_core::layout::shell::{CENTER_MIN, RIGHTBAR_MIN, SIDEBAR_DEFAULT, SIDEBAR_MAX, SIDEBAR_MIN};
use dsh_ui_prelude::navigation::{NavigationId, sidebar_tint};

/// Height of the band the macOS traffic lights take at the window's top.
pub(super) const FRAME_TOP_CLEARANCE: f32 = 48.0;
/// Oracle `.leadingSeat`: where the buttons beside the macOS traffic lights
/// start, and where they start in full screen, which hides the lights.
const LEADING: f32 = 88.0;
const LEADING_FULLSCREEN: f32 = 12.0;
/// Inset of the buttons from the window's top, level with the lights.
const LEADING_TOP: f32 = 11.0;
/// Gap between the buttons and after them.
const LEADING_GAP: f32 = 8.0;
/// Where the traffic lights end, a little past the compact sidebar.
const LIGHTS_END: f32 = 78.0;
/// Space around the floating sidebar pill on the macOS frame.
pub(super) const PILL_GUTTER: f32 = 8.0;
/// Corner radius of the floating sidebar pill.
pub(super) const PILL_RADIUS: f32 = 16.0;

/// Whether the sidebars float as rounded pills, as on the macOS frame and in a
/// browser. Elsewhere they are plain columns.
fn floats() -> bool {
    crate::platform::darwin_frame() || cfg!(target_arch = "wasm32")
}

/// Whether a window too narrow for a sidebar holds the sidebar's buttons in its
/// top-left corner.
pub(super) fn leads() -> bool {
    floats()
}

/// Whether the top-left corner is free of traffic lights: in full screen, and
/// in a browser always.
fn unlit(window: &Window) -> bool {
    window.is_fullscreen() || !crate::platform::darwin_frame()
}

/// Oracle `--dsh-frame-leading-clearance`: the width at the window's top-left
/// that the traffic lights and the buttons beside them take in a window too
/// narrow for a sidebar.
fn leading_clearance(fullscreen: bool) -> f32 {
    // The original has two buttons here; the third opens the search box.
    leading_button(fullscreen, 3.0).0
}

/// Where the leading button in `place` starts and how wide it is. A finger's
/// larger button grows around the same glyph, and the buttons sit edge to edge.
fn leading_button(fullscreen: bool, place: f32) -> (f32, f32) {
    let size = crate::platform::touch_size(sb::ICON_BUTTON);
    let gap = if crate::platform::touch_device() { 0.0 } else { LEADING_GAP };
    let grown = (size - sb::ICON_BUTTON) / 2.0;
    (leading_start(fullscreen) - grown + place * (size + gap), size)
}

fn leading_start(fullscreen: bool) -> f32 {
    if fullscreen { LEADING_FULLSCREEN } else { LEADING }
}

/// Top inset of the dock whose left edge is at `left` and that has slid in by
/// the fraction `shown`: below the strip of the lights, and of the buttons in a
/// `drawer` window, where it would reach them.
pub(super) fn dock_top(left: f32, shown: f32, drawer: bool, fullscreen: bool) -> f32 {
    if !floats() {
        return PILL_GUTTER;
    }
    let fullscreen = fullscreen || !crate::platform::darwin_frame();
    const EASE: f32 = 60.0;
    let taken = match (drawer, fullscreen) {
        (true, _) => leading_clearance(fullscreen),
        (false, false) => LIGHTS_END,
        (false, true) => return PILL_GUTTER,
    };
    let under = ((taken + EASE - left) / EASE).clamp(0.0, 1.0);
    PILL_GUTTER + (FRAME_TOP_CLEARANCE - PILL_GUTTER) * under * shown.clamp(0.0, 1.0)
}

/// The top inset of the floating sidebar pills, or `None` where the sidebars are
/// plain columns. Without traffic lights the pills reach up to the gutter.
pub(super) fn pill_frame(window: &Window) -> Option<f32> {
    let lights = crate::platform::darwin_frame() && !window.is_fullscreen();
    floats().then_some(if lights { FRAME_TOP_CLEARANCE } else { PILL_GUTTER })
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

/// A column in the sidebar that ends in the chat list. It takes the space left
/// and the list scrolls in it; under a finger the whole sidebar scrolls instead.
fn list_box() -> gpui::Div {
    let column = div().flex().flex_col();
    if touch::is() { column.flex_none() } else { column.flex_1().min_h_0() }
}

/// Width of the expanded sidebar before anyone drags its edge.
pub(super) const SIDEBAR_WIDTH: f32 = SIDEBAR_DEFAULT;
/// Collapsed rail width: `RAIL_BUTTON` plus both rail paddings.
pub(super) const RAIL_WIDTH: f32 = sb::RAIL_BUTTON + 2.0 * sb::RAIL_PADDING_X;
const SIDEBAR_FOLD_AT: f32 = (RAIL_WIDTH + SIDEBAR_MIN) / 2.0;
const SIDEBAR_UNFOLD_AT: f32 = SIDEBAR_FOLD_AT + 24.0;
/// Oracle gap between the New Session button and the first navigation row.
const NAV_MARGIN_TOP: f32 = 18.0;
const TOUCH_NAV_MARGIN_TOP: f32 = 8.0;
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

pub(super) fn sidebar_fill(cx: &App) -> gpui::Hsla {
    if !crate::platform::darwin_frame() {
        // Nothing but the page lies behind the pill.
        return sidebar_tint(cx).into();
    }
    let dark = cx.theme().appearance.is_dark();
    let fill = if dark { cx.theme().palette.alias_bg_base } else { sidebar_tint(cx) };
    gpui::Hsla::from(fill).alpha(match (super::motion::reduced(), dark) {
        (true, _) => 1.0,
        (_, true) => 0.76,
        // Enough to stay light over a dark desktop picture.
        (_, false) => 0.92,
    })
}

pub(super) struct SidebarSlide {
    started: f64,
    from: f32,
}

#[derive(Clone, Copy)]
pub(super) struct SidebarDrag {
    pointer: f32,
    base: f32,
    saved: f32,
}

impl SidebarSlide {
    fn elapsed(&self, now: f64) -> f32 {
        (now - self.started).max(0.0) as f32
    }

    fn width(&self, now: f64, target: f32) -> f32 {
        let progress = self.elapsed(now) / motion::SLOW.as_millis() as f32;
        self.from + (target - self.from) * slide_ease(progress)
    }
}

/// How the sidebar and the right panel slide: at once and at a finger's speed
/// where one sets them off, else as in the original.
pub(super) fn slide_ease(progress: f32) -> f32 {
    if touch::is() {
        1.0 - (1.0 - progress.clamp(0.0, 1.0)).powi(3)
    } else {
        motion::ease_in_out(progress)
    }
}

/// Width of the expanded sidebar whose edge was dragged to `wanted`. `room` is
/// what an open dock leaves for it: the dock would lose its column below that.
fn expanded_width(wanted: f32, room: Option<f32>) -> f32 {
    wanted
        .min(room.unwrap_or(SIDEBAR_MAX))
        .round()
        .clamp(SIDEBAR_MIN, SIDEBAR_MAX)
}

impl Hero {
    /// Width of the expanded sidebar's content: while it closes, the width it
    /// had, so that nothing in it wraps anew.
    pub(super) fn expanded_sidebar(&self) -> f32 {
        if self.drawer() {
            return SIDEBAR_WIDTH;
        }
        if !self.sidebar_open() {
            return self.sessions.closing_width;
        }
        let docked = self.panels.is_open() && !self.dock_covers_main();
        let room = docked.then(|| self.sessions.viewport - 2.0 * PILL_GUTTER - CENTER_MIN - RIGHTBAR_MIN);
        expanded_width(self.sessions.width, room)
    }

    /// Let the sidebar ease to the width it has after `change`.
    pub(super) fn ease_sidebar<R>(&mut self, change: impl FnOnce(&mut Self) -> R) -> R {
        let now = crate::platform::date_now();
        let (from, target) = (self.sidebar_width_at(now), self.sidebar_target_width());
        let result = change(self);
        if self.sidebar_target_width() != target {
            self.sidebar_slide = (!super::motion::reduced()).then_some(SidebarSlide { started: now, from });
        }
        result
    }

    /// Width at the main column's top-left that the traffic lights and the
    /// buttons beside them take. Zero beside a sidebar: the lights end within
    /// the padding of a header beside the compact one.
    pub(super) fn leading_inset(&self, window: &Window) -> f32 {
        if leads() && self.drawer() {
            leading_clearance(unlit(window))
        } else {
            0.0
        }
    }

    /// Top padding of a page without a header of its own, which starts below
    /// the strip of the window's buttons where no sidebar holds them.
    pub(super) fn page_top(&self) -> f32 {
        if self.drawer() { FRAME_TOP_CLEARANCE } else { 0.0 }
    }

    /// Current sidebar width that the main column must leave free.
    pub(super) fn sidebar_width(&self) -> f32 {
        self.sidebar_column(crate::platform::date_now())
    }

    pub(super) fn sidebar_width_at(&self, now: f64) -> f32 {
        if let Some(shown) = self.swiped(super::swipe::Side::Left) {
            return self.expanded_sidebar() * shown;
        }
        let target = self.sidebar_target_width();
        self.sidebar_slide
            .as_ref()
            .map_or(target, |slide| slide.width(now, target))
    }

    fn sidebar_target_width(&self) -> f32 {
        if self.sidebar_open() {
            self.expanded_sidebar()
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
            self.sessions.width_drag = None;
            self.sidebar_slide = None;
        }
        super::set_sidebar_width(self.sidebar_column(crate::platform::date_now()));
    }

    /// Width the sidebar takes from the main column.
    fn sidebar_column(&self, now: f64) -> f32 {
        if self.drawer() {
            0.0
        } else if floats() {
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

    /// Have the sidebar slide on to where it belongs.
    pub(super) fn slide_sidebar_from(&mut self, now: f64) {
        let from = self.sidebar_width_at(now);
        self.sidebar_slide = (!super::motion::reduced()).then_some(SidebarSlide { started: now, from });
    }

    pub(super) fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sessions.width_drag = None;
        self.flip_sidebar(window, cx, |hero| {
            // Closing with the button forgets the dragged width, except in a narrow window.
            if hero.sidebar_open() && hero.sessions.viewport >= AUTO_COLLAPSE_BELOW {
                hero.sessions.width = SIDEBAR_DEFAULT;
                hero.save_widths();
            }
        });
        super::set_sidebar_width(self.sidebar_width());
        window.only_moves(|window| {
            self.sync_composer(window, cx);
            cx.notify();
        });
    }

    fn flip_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>, width: impl FnOnce(&mut Self)) {
        let now = crate::platform::date_now();
        let from = self.sidebar_width_at(now);
        let open = !self.sidebar_open();
        if !open {
            self.sessions.closing_width = self.expanded_sidebar();
        }
        width(self);
        if self.sessions.viewport < AUTO_COLLAPSE_BELOW {
            self.sessions.narrow_open = open;
        } else {
            self.sessions.open = open;
        }
        self.sidebar_slide =
            (!super::motion::reduced()).then_some(SidebarSlide { started: now, from });
        if open {
            self.refresh_sessions(window, cx);
        }
    }

    /// Whether an enabled package contributes a Settings page, per the
    /// install-time slot index the startup path also reads.
    fn plugin_settings_pages() -> bool {
        crate::platform::plugin_index::slot_has_packages("settings.section")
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
        self.show_settings_tab(cx);
        self.account
            .ui
            .update(cx, |ui, cx| ui.set_settings_open(true, cx));
        // The Settings dialog mounts the plugin runtime only for a profile an
        // enabled package gives a Settings page; the other mount trigger is a
        // surface the shell itself draws.
        if Self::plugin_settings_pages() {
            super::plugin_bridge::ensure_mounted();
        }
        crate::diagnostics::set_settings_open(true);
        self.settings.focus.focus(window);
        self.load_settings(window, cx);
        self.refresh_selected_remote_settings(window, cx);
        cx.notify();
    }

    pub(super) fn left_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let forge_drawn = std::mem::take(&mut self.sidebar_forge.drawn);
        self.sync_viewport(window);
        let now = crate::platform::date_now();
        let was_sliding = self.sidebar_slide.is_some();
        if let Some(slide) = &self.sidebar_slide {
            if super::motion::reduced() || slide.elapsed(now) >= motion::SLOW.as_millis() as f32 {
                self.sidebar_slide = None;
            } else {
                window.request_motion_frame();
            }
        }
        let width = self.sidebar_width_at(now);
        super::set_sidebar_width(self.sidebar_column(now));
        if self.drawer() {
            return self.drawer_sidebar(width, forge_drawn, window, cx);
        }
        if was_sliding {
            self.sync_composer(window, cx);
        }
        let expanded = self.expanded_sidebar();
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
        let enter = if wide_enter || !wide { opacity } else { 1.0 };
        let stamp = super::stamp((wide, wide_enter, expanded.to_bits(), enter.to_bits(), opacity.to_bits()));
        let marks = window.fresh_marks();
        let content = if window.keeps("left-sidebar", stamp) {
            self.sidebar_forge.drawn = forge_drawn;
            None
        } else if wide {
            Some(self.wide_sidebar(enter, window, cx).into_any_element())
        } else {
            Some(self.rail(RAIL_ENTER_OFFSET * (1.0 - opacity), window, cx).into_any_element())
        };
        let fresh = window.fresh_marks() != marks;
        let inner = div()
            .flex_none()
            .w(px(if wide { expanded } else { RAIL_WIDTH }))
            .h_full()
            .opacity(if wide_enter { 1.0 } else { opacity })
            .child(gpui::kept("left-sidebar", stamp, content).fresh(fresh));
        let font = cx.theme().typography.text_family.clone();
        let sliding = self.sidebar_slide.is_some();
        let fill = sidebar_fill(cx);
        let column = self.sidebar_column(now);
        let drag_events = (!touch::is()).then(|| self.sidebar_drag_events(cx));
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
                .bg(sidebar_tint(cx))
                .border_r(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l3)
                .font_family(font)
                .child(inner)
                .children(self.sidebar_edge(column - 8.0, 0.0, cx))
                .children(drag_events)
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
                let radius = (PILL_RADIUS - inset).min(inner_w / 2.0).min(inner_h / 2.0);
                // One quad, not a path: a full-window path keeps the
                // renderer's multisampled path target window-sized. Equal
                // border widths make the quad's inner edge its outer
                // rectangle inset by the border, so a border of `reach` with
                // corner radius `radius + reach` leaves exactly the pill's
                // rounded rectangle unpainted; the content mask trims the
                // overhang to these bounds.
                let gaps = [
                    inner_x - outer_x,
                    inner_y - outer_y,
                    outer_x + outer_w - (inner_x + inner_w),
                    outer_y + outer_h - (inner_y + inner_h),
                ];
                let reach = surround_reach(radius, gaps);
                let ring = gpui::Bounds::new(
                    point(px(inner_x - reach), px(inner_y - reach)),
                    gpui::size(px(inner_w + 2.0 * reach), px(inner_h + 2.0 * reach)),
                );
                window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                    window.paint_quad(gpui::quad(
                        ring,
                        px(radius + reach),
                        gpui::transparent_black(),
                        px(reach),
                        background,
                        gpui::BorderStyle::Solid,
                    ));
                });
            },
        )
        .absolute()
        .inset_0();
        // The band above the floating pill moves the window.
        div()
            .absolute()
            .top_0()
            .left_0()
            .bottom_0()
            .h_full()
            .w(px(column))
            .child(margins)
            .child(window_drag_band(top))
            .child(
                div()
                    .id("left-sidebar")
                    .absolute()
                    .top(px(top))
                    .bottom(px(PILL_GUTTER))
                    .left(px(PILL_GUTTER))
                    .flex()
                    .flex_col()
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
            .children(self.sidebar_edge(column - PILL_GUTTER, top, cx))
            .children(drag_events)
            .into_any_element()
    }

    /// What stays of a sidebar that is out of sight: a plugin's buttons at its
    /// foot, which the original keeps mounted.
    fn hidden_sidebar(&self) -> AnyElement {
        div()
            .absolute()
            .top_0()
            .left(px(-2.0 * RAIL_WIDTH))
            .w(px(RAIL_WIDTH))
            .children(self.sidebar_footer_actions(false))
            .into_any_element()
    }

    /// An invisible strip at the trailing edge, outside the compact rail's buttons.
    fn sidebar_edge(&self, left: f32, top: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        if touch::is() || self.sidebar_slide.is_some() {
            return None;
        }
        Some(
            div()
                .id("sidebar-edge")
                .absolute()
                .top(px(top))
                .bottom_0()
                .left(px(left))
                .w(px(8.0))
                .cursor_col_resize()
                .occlude()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|hero, event: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        let base = if hero.sidebar_open() { hero.expanded_sidebar() } else { RAIL_WIDTH };
                        hero.sessions.width_drag = Some(SidebarDrag {
                            pointer: f32::from(event.position.x),
                            base,
                            saved: hero.sessions.width,
                        });
                    }),
                )
                .into_any_element(),
        )
    }

    /// The shell follows the pointer even when a slide replaces the handle.
    fn sidebar_drag_events(&self, cx: &mut Context<Self>) -> AnyElement {
        let hero = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let move_hero = hero.clone();
                window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        let _ = move_hero.update(cx, |hero, cx| hero.move_sidebar_edge(event, window, cx));
                    }
                });
                let up_hero = hero.clone();
                window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture && event.button == gpui::MouseButton::Left {
                        let _ = up_hero.update(cx, |hero, cx| hero.end_sidebar_drag(cx));
                    }
                });
            },
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    fn end_sidebar_drag(&mut self, cx: &mut Context<Self>) {
        if self.sessions.width_drag.take().is_some() {
            self.save_widths();
            cx.notify();
        }
    }

    fn move_sidebar_edge(&mut self, event: &gpui::MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.sessions.width_drag else { return };
        // A web view can receive the release instead of the shell.
        if event.pressed_button != Some(gpui::MouseButton::Left) {
            self.end_sidebar_drag(cx);
            return;
        }
        let wanted = drag.base + f32::from(event.position.x) - drag.pointer;
        let width = expanded_width(wanted, None);
        if self.sidebar_open() {
            if wanted < SIDEBAR_FOLD_AT {
                self.flip_sidebar(window, cx, |hero| hero.sessions.width = drag.saved);
            } else if self.sessions.width != width {
                self.sessions.width = width;
            } else {
                return;
            }
        } else if wanted > SIDEBAR_UNFOLD_AT {
            self.flip_sidebar(window, cx, |hero| hero.sessions.width = width);
        } else {
            return;
        }
        super::set_sidebar_width(self.sidebar_width());
        window.only_drags(|window| {
            self.sync_right_width(window);
            self.sync_composer(window, cx);
            cx.notify();
        });
    }

    /// The sidebar's toggle and the new-session and search buttons to the right
    /// of the traffic lights, in a window too narrow for a sidebar. A sidebar
    /// with a column of its own, wide or compact, has them inside.
    pub(super) fn leading_controls(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !leads() || !self.drawer() {
            return None;
        }
        let fullscreen = unlit(window);
        let place = |button: gpui::Stateful<gpui::Div>, place: f32| {
            let (left, size) = leading_button(fullscreen, place);
            button
                .absolute()
                .top(px(LEADING_TOP - (size - sb::ICON_BUTTON) / 2.0))
                .left(px(left))
                .size(px(size))
                .occlude()
        };
        let toggle = self.sidebar_toggle(cx);
        let new_session = icon_button("new-session-leading", "new-chat-outline", 16.0, cx)
            .child(
                hint("new-session-leading-hint", cx.t(ns::SIDEBAR, "session.new.label"), Side::Bottom)
                    .keys(super::shortcuts_web::keys("session.new"))
                    .delay(500),
            )
            .on_click(cx.listener(|hero, _, window, cx| hero.open_session(None, window, cx)));
        let search = icon_button("search-leading", "search-outline", 16.0, cx)
            .child(
                hint("search-leading-hint", cx.t(ns::WORKSPACE, "search"), Side::Bottom)
                    .keys(super::shortcuts_web::keys("session.search"))
                    .delay(500),
            )
            .on_click(cx.listener(|hero, _, window, cx| hero.open_search(window, cx)));
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(leading_clearance(fullscreen)))
                .h(px(FRAME_TOP_CLEARANCE))
                // The strip moves the window like the band above a sidebar.
                .child(window_drag_band(FRAME_TOP_CLEARANCE))
                .child(place(toggle, 0.0))
                .child(place(new_session, 1.0))
                .child(place(search, 2.0))
                .into_any_element(),
        )
    }

    /// Takes every event of a swipe's finger. An event names the place where
    /// the finger went down, and what the finger moves can leave that place.
    pub(super) fn follow_swipe(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.drawer() {
            return None;
        }
        let hero = cx.weak_entity();
        let listen = move |_, (), window: &mut Window, _: &mut App| {
            window.on_mouse_event(move |event: &gpui::ScrollWheelEvent, phase, window, cx| {
                if !phase.capture() {
                    return;
                }
                let _ = hero.update(cx, |hero, cx| {
                    if hero.swipe.is_none() {
                        return;
                    }
                    if matches!(event.touch_phase, gpui::TouchPhase::Ended) {
                        hero.end_swipe(window, cx);
                    } else {
                        hero.swipe(event, window, cx);
                        cx.stop_propagation();
                    }
                });
            });
        };
        Some(gpui::canvas(|_, _, _| (), listen).absolute().size_0().into_any_element())
    }

    /// The sidebar over a masked main column, `shown` pixels of it on screen,
    /// and the button that opens it.
    fn drawer_sidebar(
        &mut self,
        shown: f32,
        forge_drawn: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        window.set_background_effect_rect(None, px(0.0));
        let p = cx.theme().palette;
        crate::diagnostics::set_sidebar_slide(shown, true, 1.0);
        if shown <= 0.0 {
            // The opener is one of the leading buttons.
            if leads() {
                return self.hidden_sidebar();
            }
            return icon_button("sidebar-opener", "panel-left-outline", 16.0, cx)
                .absolute()
                .top(px(11.0))
                .left(px(LEADING_FULLSCREEN))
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
        let pill_span = SIDEBAR_WIDTH + 2.0 * PILL_GUTTER;
        let slide_left = shown * (pill_span / SIDEBAR_WIDTH) - pill_span;
        let top = if crate::platform::darwin_frame() && !window.is_fullscreen() {
            FRAME_TOP_CLEARANCE
        } else {
            PILL_GUTTER
        };
        let masked = (shown / SIDEBAR_WIDTH).min(1.0);
        let height = f32::from(window.viewport_size().height) - top - PILL_GUTTER;
        super::plugin_bridge::set_drawer(Some(super::plugin_bridge::Drawer {
            area: gpui::Bounds::new(gpui::point(px(slide_left + PILL_GUTTER), px(top)), gpui::size(px(SIDEBAR_WIDTH), px(height))),
            radius: PILL_RADIUS,
            light: 1.0 - gpui::Hsla::from(p.alias_bg_mask_1).a * masked,
        }));
        let stamp = super::stamp("drawer");
        let marks = window.fresh_marks();
        let content = if window.keeps("left-sidebar", stamp) {
            self.sidebar_forge.drawn = forge_drawn;
            None
        } else {
            Some(self.wide_sidebar(1.0, window, cx).into_any_element())
        };
        let fresh = window.fresh_marks() != marks;
        let content = gpui::kept("left-sidebar", stamp, content).fresh(fresh);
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
                    .opacity(masked)
                    .on_scroll_wheel(cx.listener(Self::swipe))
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
                            .on_scroll_wheel(cx.listener(Self::swipe))
                            .when(self.sidebar_slide.is_none() && self.swipe.is_none(), |sidebar| {
                                sidebar.backdrop_filter(px(SIDEBAR_BLUR), SIDEBAR_BLUR_SATURATION)
                            })
                            .bg(sidebar_fill(cx))
                            .border(dsh_ui_prelude::components::hairline())
                            .border_color(p.alias_border_l3)
                            .font_family(cx.theme().typography.text_family.clone())
                            .child(content),
                    ),
            )
            .into_any_element()
    }

    fn wide_sidebar(&mut self, enter_opacity: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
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
                            .overflow_hidden()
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
                            .when(brand_name.is_none(), |identity| {
                                identity.child(
                                    div()
                                        .id("sidebar-brand")
                                        .relative()
                                        .flex_none()
                                        .child(official_brand_name())
                                        .child(hint("sidebar-version", version, Side::Bottom).delay(500)),
                                )
                            }),
                    )
                    .child(self.sidebar_toggle(cx).relative()),
            )
            .child(div().flex().items_center().child(self.new_session_button(enter_opacity, cx)))
            .map(|sidebar| {
                let pages = div()
                    .mt(px(if touch::is() { TOUCH_NAV_MARGIN_TOP } else { NAV_MARGIN_TOP }))
                    .px(px(sb::PAINT_INSET))
                    .child(self.panel_list(true, enter_opacity, cx));
                let chats = self.workspace_section(enter_opacity, window, cx);
                if !touch::is() {
                    return sidebar.child(pages).child(chats);
                }
                // A swipe that starts on a page's row scrolls as well.
                let all = div().id("sidebar-scroll").flex().flex_col().flex_1().min_h_0().overflow_y_scroll();
                sidebar.child(all.child(pages.flex_none()).child(chats))
            })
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
            .child(super::cordis_panel::seat(true, self.turn.session.clone(), cx))
            .child(self.sidebar_footer(cx))
    }

    fn rail(&self, offset: f32, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        // Inside the pill the rail's inset matches its sides.
        let top = if floats() {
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
                    // The logo turns into the sidebar's icon under the pointer.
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
                            .child(icon("panel-left-outline").size(18.0).color(p.alias_label_primary)),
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
            .child(super::cordis_panel::seat(false, self.turn.session.clone(), cx))
            .child(self.account_launcher(false, cx))
    }

    fn sidebar_toggle(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let (label, side) = if self.sidebar_open() {
            ("toggle.collapse", Side::Right)
        } else {
            ("toggle.open", Side::Bottom)
        };
        icon_button("sidebar-toggle", "panel-left-outline", 16.0, cx)
            .child(
                hint("sidebar-toggle-hint", cx.t(ns::SIDEBAR, label), side)
                .keys(super::shortcuts_web::keys("sidebar.left.toggle"))
                .delay(500),
            )
            .on_click(cx.listener(|hero, _, window, cx| hero.toggle_sidebar(window, cx)))
    }

    /// The New-session button fills its row.
    fn new_session_button(&self, enter_opacity: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .id("new-session")
            .group("new-session")
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_center()
            .gap(px(sb::LABEL_GAP))
            .ml(px(sb::PAINT_INSET + 1.0))
            .mr(px(sb::PAINT_INSET + 1.0))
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

    fn workspace_section(&mut self, enter_opacity: f32, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            let container = list_box().child(content);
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
            return list_box()
                .mt(px(WORKSPACES_MARGIN_TOP))
                .child(header)
                .child(fade("workspace-search-motion", results));
        }
        list_box()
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
                    self.sidebar_forge.drawn = true;
                    #[cfg(not(target_arch = "wasm32"))]
                    if self.sessions.baseline_ready
                        && self.workspace_baseline_ready
                        && self.sessions.has_live_sidebar_rows
                        && self.sidebar_open()
                    {
                        crate::launch_trace::observe_shell_frame(window);
                    }
                    list_box()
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

/// The border width that lets one rounded quad around the pill cover every
/// point of its canvas: the outer corner arc, centred `radius + reach` in from
/// the ring's corner, must reach the canvas corner `gaps` away from the pill
/// on each side.
fn surround_reach(radius: f32, gaps: [f32; 4]) -> f32 {
    let widest = gaps.iter().fold(0.0_f32, |widest, gap| widest.max(*gap));
    (radius + widest) * std::f32::consts::SQRT_2 + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dragged_width_keeps_its_limits_and_leaves_a_dock_its_column() {
        assert_eq!(expanded_width(100.0, None), 264.0);
        assert_eq!(expanded_width(333.4, None), 333.0);
        assert_eq!(expanded_width(900.0, None), 420.0);
        assert_eq!(expanded_width(420.0, Some(350.0)), 350.0);
        assert_eq!(expanded_width(280.0, Some(90.0)), 264.0);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_dock_stays_below_the_window_buttons_it_reaches() {
        assert_eq!(dock_top(296.0, 1.0, false, false), PILL_GUTTER);
        assert_eq!(dock_top(72.0, 1.0, false, false), FRAME_TOP_CLEARANCE, "beside the compact sidebar");
        assert_eq!(dock_top(72.0, 1.0, false, true), PILL_GUTTER, "full screen hides the lights");
        assert_eq!(dock_top(0.0, 1.0, true, false), FRAME_TOP_CLEARANCE);
        assert_eq!(dock_top(0.0, 1.0, true, true), FRAME_TOP_CLEARANCE, "the buttons stay in full screen");
        assert_eq!(dock_top(0.0, 0.5, true, false), 28.0);
        assert_eq!(dock_top(0.0, 0.0, true, false), PILL_GUTTER);
    }

    #[gpui::test]
    #[cfg(target_os = "macos")]
    fn dragging_the_edge_resizes_the_sidebar_until_it_closes(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(gpui::size(px(1400.0), px(800.0)));
        cx.run_until_parked();
        let width = |cx: &mut gpui::VisualTestContext| hero.read_with(cx, |hero, _| hero.sidebar_width());
        let none = gpui::Modifiers::default();
        let left = gpui::MouseButton::Left;
        let drag = |cx: &mut gpui::VisualTestContext, from: f32, to: f32| {
            cx.simulate_mouse_down(point(px(from), px(400.0)), left, none);
            cx.simulate_mouse_move(point(px(to), px(400.0)), left, none);
            cx.simulate_mouse_up(point(px(to), px(400.0)), left, none);
            cx.run_until_parked();
        };
        assert_eq!(width(cx), 296.0);
        drag(cx, 292.0, 352.0);
        assert_eq!(width(cx), 356.0);
        // Nothing is dragged any more once the button is up.
        cx.simulate_mouse_move(point(px(300.0), px(400.0)), None, none);
        assert_eq!(width(cx), 356.0);
        drag(cx, 352.0, 900.0);
        assert_eq!(width(cx), 436.0);
        let toggle = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                hero.update(cx, |hero, cx| {
                    hero.toggle_sidebar(window, cx);
                    hero.sidebar_slide = None;
                })
            });
            cx.run_until_parked();
        };
        toggle(cx);
        let inset = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| hero.read(cx).leading_inset(window));
        assert_eq!(width(cx), RAIL_WIDTH + 2.0 * PILL_GUTTER, "the compact sidebar stays");
        assert_eq!(inset(cx), 0.0, "and holds the buttons");
        // A window without room for it hides it whole.
        cx.simulate_resize(gpui::size(px(700.0), px(800.0)));
        cx.run_until_parked();
        assert_eq!(width(cx), 0.0);
        assert_eq!(inset(cx), 196.0);
        cx.simulate_resize(gpui::size(px(900.0), px(800.0)));
        cx.run_until_parked();
        assert_eq!(width(cx), RAIL_WIDTH + 2.0 * PILL_GUTTER);
        cx.simulate_resize(gpui::size(px(1400.0), px(800.0)));
        cx.run_until_parked();
        toggle(cx);
        assert_eq!(width(cx), 296.0, "closing forgets the dragged width");
        // A dock that opens takes back what its column needs.
        cx.simulate_resize(gpui::size(px(1100.0), px(800.0)));
        cx.run_until_parked();
        drag(cx, 292.0, 900.0);
        cx.update(|window, cx| {
            hero.update(cx, |hero, cx| {
                hero.toggle_right(window, cx);
                hero.sidebar_slide = None;
            })
        });
        cx.run_until_parked();
        assert_eq!(width(cx), 400.0);
    }

    #[cfg(target_os = "macos")]
    fn drag_fixture(cx: &mut gpui::TestAppContext, width: f32) -> (gpui::Entity<Hero>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(gpui::size(px(width), px(800.0)));
        cx.run_until_parked();
        (hero, cx)
    }

    #[gpui::test]
    #[cfg(target_os = "macos")]
    fn a_sidebar_drag_folds_reverses_and_keeps_its_final_width(cx: &mut gpui::TestAppContext) {
        let (hero, cx) = drag_fixture(cx, 1400.0);
        let left = gpui::MouseButton::Left;
        let mods = gpui::Modifiers::default();
        let pos = |x| point(px(x), px(400.0));
        let state = |cx: &mut gpui::VisualTestContext| {
            hero.read_with(cx, |hero, _| (hero.sidebar_open(), hero.sessions.width))
        };
        cx.simulate_mouse_down(pos(292.0), left, mods);
        cx.simulate_mouse_move(pos(352.0), left, mods);
        cx.simulate_mouse_up(pos(352.0), left, mods);
        cx.run_until_parked();
        assert_eq!(state(cx), (true, 340.0));

        let fold = (RAIL_WIDTH + SIDEBAR_MIN) / 2.0;
        let at = |wanted| pos(352.0 + wanted - 340.0);
        cx.simulate_mouse_down(pos(352.0), left, mods);
        cx.simulate_mouse_move(at(fold + 1.0), left, mods);
        assert_eq!(state(cx), (true, SIDEBAR_MIN));
        cx.simulate_mouse_move(at(fold - 1.0), left, mods);
        assert_eq!(state(cx), (false, 340.0), "folds and saves the pre-drag width");
        cx.run_until_parked();
        cx.simulate_mouse_move(at(fold + 23.0), left, mods);
        assert_eq!(state(cx), (false, 340.0), "does not flicker around the threshold");
        cx.simulate_mouse_move(at(fold + 25.0), left, mods);
        assert_eq!(state(cx), (true, SIDEBAR_MIN), "the same drag can reopen the sidebar");
        cx.simulate_mouse_move(at(310.0), left, mods);
        cx.simulate_mouse_up(at(310.0), left, mods);
        assert_eq!(state(cx), (true, 310.0));
        assert!(hero.read_with(cx, |hero, _| hero.sessions.width_drag.is_none()));
    }

    #[gpui::test]
    #[cfg(target_os = "macos")]
    fn a_sidebar_drag_without_an_up_keeps_the_previous_width(cx: &mut gpui::TestAppContext) {
        let (hero, cx) = drag_fixture(cx, 1400.0);
        let left = gpui::MouseButton::Left;
        let mods = gpui::Modifiers::default();
        let pos = |x| point(px(x), px(400.0));
        cx.simulate_mouse_down(pos(292.0), left, mods);
        cx.simulate_mouse_move(pos(120.0), left, mods);
        cx.run_until_parked();
        cx.simulate_mouse_move(pos(200.0), None, mods);
        cx.simulate_mouse_move(pos(320.0), left, mods);
        hero.read_with(cx, |hero, _| {
            assert!(!hero.sidebar_open());
            assert!(hero.sessions.width_drag.is_none());
            assert_eq!(hero.sessions.width, SIDEBAR_DEFAULT);
        });
        hero.update_in(cx, |hero, window, cx| hero.toggle_sidebar(window, cx));
        hero.read_with(cx, |hero, _| {
            assert!(hero.sidebar_open());
            assert_eq!(hero.expanded_sidebar(), SIDEBAR_DEFAULT);
        });
    }

    #[gpui::test]
    #[cfg(target_os = "macos")]
    fn a_compact_sidebar_drag_changes_only_the_narrow_sidebar(cx: &mut gpui::TestAppContext) {
        let (hero, cx) = drag_fixture(cx, 900.0);
        let left = gpui::MouseButton::Left;
        let mods = gpui::Modifiers::default();
        let start = RAIL_WIDTH + 2.0 * PILL_GUTTER - 4.0;
        let pos = |wanted| point(px(start + wanted - RAIL_WIDTH), px(400.0));
        let unfold = (RAIL_WIDTH + SIDEBAR_MIN) / 2.0 + 24.0;
        assert!(!hero.read_with(cx, |hero, _| hero.sidebar_open()));
        cx.simulate_mouse_down(pos(RAIL_WIDTH), left, mods);
        cx.simulate_mouse_move(pos(unfold - 1.0), left, mods);
        assert!(!hero.read_with(cx, |hero, _| hero.sidebar_open()));
        cx.simulate_mouse_move(pos(unfold + 1.0), left, mods);
        assert!(hero.read_with(cx, |hero, _| hero.sessions.narrow_open));
        cx.simulate_mouse_move(pos(315.0), left, mods);
        cx.simulate_mouse_up(pos(315.0), left, mods);
        assert_eq!(hero.read_with(cx, |hero, _| hero.expanded_sidebar()), 315.0);

        cx.simulate_resize(gpui::size(px(700.0), px(800.0)));
        cx.run_until_parked();
        cx.simulate_mouse_down(pos(RAIL_WIDTH), left, mods);
        cx.simulate_mouse_move(pos(350.0), left, mods);
        cx.simulate_mouse_up(pos(350.0), left, mods);
        hero.read_with(cx, |hero, _| {
            assert!(hero.sessions.open, "the wide sidebar's choice is unchanged");
            assert!(!hero.sessions.narrow_open, "a drawer has no drag handle");
            assert_eq!(hero.sessions.width, 315.0);
        });
    }
}
