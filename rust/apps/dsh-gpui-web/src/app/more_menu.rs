//! The sidebar's two More menus: the panel list's More launcher (oracle
//! `PanelMoreMenu` filled by `ui-entry-customization` `EntryMenuContent`) and
//! the footer account launcher (oracle `ui-settings-account` `AccountMenu`).

use std::rc::Rc;

use dsh_ui_prelude::{
    ActiveTheme, Localize,
    components::truncated,
    hint::{Side, hint},
    icons::icon,
    metrics::{radius, sidebar as sb},
};
use gpui::{
    AnyElement, App, Context, IntoElement, MouseButton, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px,
};

use super::Hero;
use super::pages::{self, Panel};

/// Press-guard ids of the sidebar launcher menus.
const NAV_MENU: &str = "nav-menu";
const ACCOUNT_MENU: &str = "account-menu";
/// Oracle `.moreMenu` width.
const NAV_MENU_WIDTH: f32 = 288.0;
/// Oracle account menu width (`Menu` default list width).
const ACCOUNT_MENU_WIDTH: f32 = 125.0;
/// Measured oracle footer-menu row pitch and left inset.
const ACCOUNT_ITEM_HEIGHT: f32 = 40.0;
const ACCOUNT_ITEM_INSET: f32 = 11.0;
/// Oracle gap between a launcher and its menu.
const MENU_GAP: f32 = 4.0;
/// Oracle `MenuItemButton` row height.
const ITEM_HEIGHT: f32 = 34.0;
/// Oracle prompt the Creator draft starts from for the left sidebar region.
const CREATOR_PRESET: &str = "cordis";

type Select = Rc<dyn Fn(&mut Hero, &mut Window, &mut Context<Hero>)>;

/// One menu row as the oracle `MenuItemButton` draws it.
fn item(
    id: impl Into<SharedString>,
    glyph: &'static str,
    glyph_size: f32,
    label: SharedString,
    trailing: Option<AnyElement>,
    select: Select,
    cx: &mut Context<Hero>,
) -> impl IntoElement {
    item_sized(
        id,
        glyph,
        glyph_size,
        label,
        trailing,
        select,
        ITEM_HEIGHT,
        8.0,
        cx,
    )
}

/// A menu row with an explicit height and horizontal inset (the footer account menu).
#[allow(clippy::too_many_arguments)]
fn item_sized(
    id: impl Into<SharedString>,
    glyph: &'static str,
    glyph_size: f32,
    label: SharedString,
    trailing: Option<AnyElement>,
    select: Select,
    height: f32,
    inset: f32,
    cx: &mut Context<Hero>,
) -> impl IntoElement {
    let p = cx.theme().palette;
    let id: SharedString = id.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(height))
        .px(px(inset))
        .rounded(px(radius::MD))
        .cursor_pointer()
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(p.alias_label_primary)
        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
        .on_click(cx.listener(move |hero, _, window, cx| select(hero, window, cx)))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(glyph_size))
                .text_color(p.alias_label_secondary)
                .child(icon(glyph).size(glyph_size)),
        )
        .child(div().flex_1().min_w_0().child(truncated(label)))
        .children(trailing)
}

fn separator(cx: &App) -> impl IntoElement {
    div()
        .h(px(0.5))
        .my(px(3.0))
        .mx(px(8.0))
        .bg(cx.theme().palette.alias_border_l2)
}

/// Opaque menu fill for surfaces that do not use the backdrop filter.
pub(super) fn flattened_menu_fill(p: &dsh_ui_prelude::Palette) -> gpui::Hsla {
    let fill = p.menu_surface_fill;
    let base = p.alias_bg_base;
    let mix = |top: f32, bottom: f32| top * fill.a + bottom * (1.0 - fill.a);
    gpui::Rgba {
        r: mix(fill.r, base.r),
        g: mix(fill.g, base.g),
        b: mix(fill.b, base.b),
        a: 1.0,
    }
    .into()
}

fn surface(width: f32, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .w(px(width))
        .p(px(4.0))
        .rounded(px(radius::LG))
        .bg(flattened_menu_fill(&p))
        .shadow(cx.theme().elevation_soft(p.alias_border_l3))
        .text_color(p.alias_label_primary)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

impl Hero {
    /// The panel list's More launcher row with its menu.
    pub(super) fn more_launcher(
        &self,
        wide: bool,
        enter_opacity: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = cx.theme().palette;
        let open = self.pages.nav_menu;
        div()
            .relative()
            .child(
                div()
                    .id("nav-more")
                    .flex()
                    .items_center()
                    .gap(px(sb::LABEL_GAP))
                    .when(wide, |row| row.h(px(32.0)).px(px(9.0)))
                    .when(!wide, |row| {
                        row.relative()
                            .size(px(sb::RAIL_BUTTON))
                            .justify_center()
                            .child(
                                hint("nav-more-hint", Self::more_label(cx), Side::Right).delay(500),
                            )
                    })
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .line_height(px(22.0))
                    .when(open, |row| row.bg(p.alias_interactive_bg_hover))
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|hero, event, _, cx| {
                        if !super::press::closed_by(NAV_MENU, event) {
                            hero.toggle_nav_menu(cx);
                        }
                    }))
                    .child(
                        icon("apps-add-outline")
                            .size(if wide { 16.0 } else { 18.0 })
                            .color(p.alias_label_primary),
                    )
                    .when(wide, |row| {
                        row.child(truncated(Self::more_label(cx)).opacity(enter_opacity))
                    }),
            )
            .when(open, |launcher| {
                launcher.child(
                    div()
                        .absolute()
                        .top(px(if wide { 32.0 + MENU_GAP } else { 0.0 }))
                        .left(px(if wide {
                            4.0
                        } else {
                            sb::RAIL_BUTTON + MENU_GAP
                        }))
                        .child(
                            gpui::deferred(
                                gpui::anchored()
                                    .snap_to_window_with_margin(px(8.0))
                                    .child(self.nav_menu(cx)),
                            )
                            .with_priority(2),
                        ),
                )
            })
    }

    fn toggle_nav_menu(&mut self, cx: &mut Context<Self>) {
        self.pages.nav_menu = !self.pages.nav_menu;
        self.pages.account_menu = false;
        if !self.pages.nav_menu {
            pages::set_nav_menu_rows(0);
        }
        cx.notify();
    }

    fn nav_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let unpinned: Vec<Panel> = Panel::ALL
            .into_iter()
            .filter(|panel| !self.pages.pinned(*panel))
            .collect();
        pages::set_nav_menu_rows(unpinned.len() + 2);
        let mut menu = surface(NAV_MENU_WIDTH, cx).on_mouse_down_out(cx.listener(
            |hero, event: &gpui::MouseDownEvent, _, cx| {
                super::press::dismissed(NAV_MENU, event.position);
                hero.close_nav_menu(cx);
            },
        ));
        for panel in &unpinned {
            let panel = *panel;
            let active = self.pages.active == Some(panel);
            let label = panel.label(cx);
            let pin_label = cx.t_with("entryCustomization", "pin", &[("name", &label)]);
            let pin = div()
                .id(SharedString::from(format!("pin-{}", panel.id())))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .rounded(px(radius::SM))
                .text_color(p.alias_label_tertiary)
                .hover(move |s| {
                    s.text_color(p.alias_label_primary)
                        .bg(p.alias_interactive_bg_hover)
                })
                .on_click(cx.listener(move |hero, _, _, cx| {
                    cx.stop_propagation();
                    hero.pages.nav_menu = false;
                    pages::set_nav_menu_rows(0);
                    hero.set_panel_pinned(panel, true, cx);
                }))
                .child(icon("pin-outline").size(14.0))
                .into_any_element();
            let _ = pin_label;
            let trailing = div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .when(active, |row| {
                    row.child(
                        icon("check-outline")
                            .size(16.0)
                            .color(p.alias_label_primary),
                    )
                })
                .child(pin)
                .into_any_element();
            menu = menu.child(item(
                format!("more-{}", panel.id()),
                panel.glyph(),
                16.0,
                label,
                Some(trailing),
                Rc::new(move |hero, window, cx| hero.open_panel(panel, window, cx)),
                cx,
            ));
        }
        if !unpinned.is_empty() {
            menu = menu.child(separator(cx));
        }
        menu.child(item(
            "browse-plugins",
            "plugin-pinwheel-outline",
            16.0,
            cx.t("entryCustomization", "install"),
            None,
            Rc::new(|hero, window, cx| hero.open_panel(Panel::Plugins, window, cx)),
            cx,
        ))
        .child(item(
            "create-plugin",
            "plus-outline",
            16.0,
            cx.t("entryCustomization", "create"),
            None,
            Rc::new(|hero, window, cx| hero.create_plugin("createPrompt.sidebar", window, cx)),
            cx,
        ))
    }

    /// The Start page's More tools menu: the sidebar's plugin rows for the right region.
    pub(super) fn guide_tools_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        surface(380.0, cx)
            .on_mouse_down_out(cx.listener(|hero, event: &gpui::MouseDownEvent, _, cx| {
                super::press::dismissed(super::panels::TOOLS_MENU, event.position);
                hero.close_guide_menu(cx);
            }))
            .child(item(
                "guide-browse-plugins",
                "plugin-pinwheel-outline",
                14.0,
                cx.t("entryCustomization", "install"),
                None,
                Rc::new(|hero, window, cx| {
                    hero.close_guide_menu(cx);
                    hero.open_panel(Panel::Plugins, window, cx);
                }),
                cx,
            ))
            .child(item(
                "guide-create-plugin",
                "plus-outline",
                14.0,
                cx.t("entryCustomization", "create"),
                None,
                Rc::new(|hero, window, cx| {
                    hero.close_guide_menu(cx);
                    hero.create_plugin("createPrompt.rightbar", window, cx);
                }),
                cx,
            ))
    }

    /// Start a Creator draft with a region's prompt without sending it.
    pub(super) fn create_plugin(
        &mut self,
        prompt_key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        pages::set_nav_menu_rows(0);
        let prompt = cx.t("entryCustomization", prompt_key);
        self.start_session_with_prompt(&prompt, Some(CREATOR_PRESET), window, cx);
    }

    /// The footer launcher: signed out it reads "More" with an ellipsis.
    pub(super) fn account_launcher(&self, wide: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let open = self.pages.account_menu;
        div()
            .relative()
            .flex_none()
            .child(
                div()
                    .id(if wide { "sidebar-more" } else { "more-rail" })
                    .track_focus(&self.settings.opener)
                    .flex()
                    .items_center()
                    .when(!wide, |button| {
                        button.justify_center().size(px(sb::RAIL_BUTTON))
                    })
                    .when(wide, |row| {
                        row.gap(px(8.0))
                            .h(px(32.0))
                            .mx(px(sb::PAINT_INSET))
                            .mb(px(4.0))
                            .px(px(9.0))
                    })
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .line_height(px(20.0))
                    .when(open, |row| row.bg(p.alias_interactive_bg_hover))
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|hero, event, _, cx| {
                        if !super::press::closed_by(ACCOUNT_MENU, event) {
                            hero.toggle_account_menu(cx);
                        }
                    }))
                    .child(
                        icon("ellipsis-outline")
                            .medium()
                            .size(if wide { 14.0 } else { 18.0 })
                            .color(p.alias_label_secondary),
                    )
                    .when(wide, |row| row.child(cx.t("settings.account", "more"))),
            )
            .when(open, |launcher| {
                launcher.child(
                    div()
                        .absolute()
                        .top(px(-MENU_GAP))
                        .left(px(if wide { sb::PAINT_INSET } else { 0.0 }))
                        .child(
                            gpui::deferred(
                                gpui::anchored()
                                    .anchor(gpui::Corner::BottomLeft)
                                    .snap_to_window_with_margin(px(8.0))
                                    .child(self.account_menu(cx)),
                            )
                            .with_priority(2),
                        ),
                )
            })
    }

    fn toggle_account_menu(&mut self, cx: &mut Context<Self>) {
        self.pages.account_menu = !self.pages.account_menu;
        self.pages.nav_menu = false;
        if !self.pages.account_menu {
            pages::set_account_menu_rows(0);
        }
        cx.notify();
    }

    fn close_nav_menu(&mut self, cx: &mut Context<Self>) {
        self.pages.nav_menu = false;
        pages::set_nav_menu_rows(0);
        cx.notify();
    }

    /// Close whichever sidebar launcher menu is open; whether one was.
    pub(super) fn dismiss_launcher_menu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.pages.nav_menu {
            self.close_nav_menu(cx);
        } else if self.pages.account_menu {
            self.close_account_menu(cx);
        } else {
            return false;
        }
        true
    }

    fn close_account_menu(&mut self, cx: &mut Context<Self>) {
        self.pages.account_menu = false;
        pages::set_account_menu_rows(0);
        cx.notify();
    }

    fn account_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        pages::set_account_menu_rows(3);
        surface(ACCOUNT_MENU_WIDTH, cx)
            .border_1()
            .border_color(cx.theme().palette.alias_border_l3)
            .on_mouse_down_out(cx.listener(|hero, event: &gpui::MouseDownEvent, _, cx| {
                super::press::dismissed(ACCOUNT_MENU, event.position);
                hero.close_account_menu(cx);
            }))
            .child(item_sized(
                "account-settings",
                "settings-outline",
                14.0,
                cx.t("settings.account", "settings"),
                None,
                Rc::new(|hero, window, cx| {
                    hero.close_account_menu(cx);
                    hero.open_settings(window, cx);
                }),
                ACCOUNT_ITEM_HEIGHT,
                ACCOUNT_ITEM_INSET,
                cx,
            ))
            .child(item_sized(
                "account-contact",
                "paper-plane-outline",
                14.0,
                cx.t("settings.account", "contactUs"),
                None,
                Rc::new(|hero, _, cx| {
                    hero.close_account_menu(cx);
                    open_contact_form();
                }),
                ACCOUNT_ITEM_HEIGHT,
                ACCOUNT_ITEM_INSET,
                cx,
            ))
            .child(item_sized(
                "account-signin",
                "user-outline",
                14.0,
                cx.t("settings.account", "signIn"),
                None,
                Rc::new(|hero, _, cx| {
                    hero.close_account_menu(cx);
                    hero.open_sign_in(cx);
                }),
                ACCOUNT_ITEM_HEIGHT,
                ACCOUNT_ITEM_INSET,
                cx,
            ))
    }
}

/// Oracle `ContactConfig.contactFormUrl` default.
const CONTACT_FORM_URL: &str = "https://trtgsjkv6r.feishu.cn/share/base/form/shrcnlCoGElW7MQznGy9r3YYXcg?hide_uid=1&hide_device_info=1&hide_harness_version=1";

/// Open the feedback questionnaire with the oracle's hidden context fields.
fn open_contact_form() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Ok(url) = web_sys::Url::new(CONTACT_FORM_URL) else {
        return;
    };
    let ratio = window.device_pixel_ratio();
    let screen = window.screen().ok();
    let width = screen.as_ref().and_then(|s| s.width().ok()).unwrap_or(0) as f64 * ratio;
    let height = screen.as_ref().and_then(|s| s.height().ok()).unwrap_or(0) as f64 * ratio;
    let mut device = window.navigator().user_agent().unwrap_or_default();
    if width > 0.0 && height > 0.0 {
        device.push_str(&format!(
            "; screen_resolution={}x{}",
            width.round(),
            height.round()
        ));
    }
    let params = url.search_params();
    for (name, value) in [
        ("uid", String::new()),
        ("source", String::new()),
        ("harness_version", env!("DSH_PACKAGE_VERSION").to_owned()),
        ("device_info", device),
    ] {
        params.set(&format!("hide_{name}"), "1");
        params.delete(&format!("prefill_{name}"));
        if !value.is_empty() {
            params.set(&format!("prefill_{name}"), &value);
        }
    }
    let _ =
        window.open_with_url_and_target_and_features(&url.href(), "_blank", "noopener,noreferrer");
}
