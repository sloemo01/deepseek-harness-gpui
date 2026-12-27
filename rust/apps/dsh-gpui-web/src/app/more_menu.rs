//! The sidebar's two More menus: the panel list's More launcher (oracle
//! `PanelMoreMenu` filled by `ui-entry-customization` `EntryMenuContent`) and
//! the footer account launcher (oracle `ui-settings-account` `AccountMenu`).

use dsh_ui_prelude::menu_style::{self, MenuStyle};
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
use super::menu;
use super::pages::{self, Panel};

/// Press-guard ids of the sidebar launcher menus.
const NAV_MENU: &str = "nav-menu";
const ACCOUNT_MENU: &str = "account-menu";
/// Oracle `.moreMenu` width.
const NAV_MENU_WIDTH: f32 = 288.0;
/// Gap between a launcher and its menu.
const MENU_GAP: f32 = menu_style::ANCHOR;
/// Oracle prompt the Creator draft starts from for the left sidebar region.
pub(super) const CREATOR_PRESET: &str = "cordis";

type Select = Rc<dyn Fn(&mut Hero, &mut Window, &mut Context<Hero>)>;

fn item(
    id: impl Into<SharedString>,
    glyph: &'static str,
    label: SharedString,
    keys: Vec<String>,
    select: Select,
    cx: &mut Context<Hero>,
) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    menu::row(id, glyph, label, keys, Some(menu::Tone::Normal), cx)
        .on_click(cx.listener(move |hero, _, window, cx| select(hero, window, cx)))
}

/// A footer account menu row, taller and larger than other menus' rows.
fn account_item(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    keys: Vec<String>,
    select: Select,
    cx: &mut Context<Hero>,
) -> gpui::Stateful<gpui::Div> {
    item(id, glyph, label, keys, select, cx)
        .menu_row_large()
}

fn surface(width: f32, cx: &App) -> gpui::Div {
    menu::card(cx)
        .w(px(width))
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
        // As tall as the panel rows above it.
        let height = dsh_ui_prelude::touch::row(32.0);
        div()
            .relative()
            .child(
                div()
                    .id("nav-more")
                    .flex()
                    .items_center()
                    .gap(px(sb::LABEL_GAP))
                    .when(wide, |row| row.h(px(height)).px(px(9.0)))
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
                        .top(px(if wide { height + MENU_GAP } else { 0.0 }))
                        .left(px(if wide {
                            1.0
                        } else {
                            sb::RAIL_BUTTON + MENU_GAP
                        }))
                        .child(
                            gpui::deferred(
                                gpui::anchored()
                                    .snap_to_window_with_margin(px(8.0))
                                    .child(super::motion::menu("nav-menu", self.nav_menu(cx))),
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
        // The panels a pointer unpins on their own rows are here for a finger.
        let finger = dsh_ui_prelude::touch::is();
        let unpinned: Vec<Panel> = Panel::ALL
            .into_iter()
            .filter(|panel| !self.pages.pinned(*panel) || finger && !panel.fixed())
            .filter(|panel| self.panel_offered(*panel))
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
            let pinned = self.pages.pinned(panel);
            let label = panel.label(cx);
            let pin_label = cx.t_with("entryCustomization", "pin", &[("name", &label)]);
            let pin = div()
                .id(SharedString::from(format!("pin-{}", panel.id())))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .hit_slop(dsh_ui_prelude::touch::slop(24.0), px(dsh_ui_prelude::touch::pick(0.0, 8.0)))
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
                    hero.set_panel_pinned(panel, !pinned, cx);
                }))
                .child(icon(if pinned { "pin-fill" } else { "pin-outline" }).size(14.0))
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
            menu = menu.child(
                menu::marked_row(
                    SharedString::from(format!("more-{}", panel.id())),
                    Some(panel.mark(14.0, p.alias_menu_icon)),
                    label,
                    Vec::new(),
                    Some(menu::Tone::Normal),
                    cx,
                )
                .on_click(cx.listener(move |hero, _, window, cx| hero.open_panel(panel, window, cx)))
                .child(trailing),
            );
        }
        if !unpinned.is_empty() {
            menu = menu.child(menu::separator(cx));
        }
        menu.child(item(
            "browse-plugins",
            "plugin-pinwheel-outline",
            cx.t("entryCustomization", "install"),
            Vec::new(),
            Rc::new(|hero, window, cx| hero.open_panel(Panel::Plugins, window, cx)),
            cx,
        ))
        .child(item(
            "create-plugin",
            "plus-outline",
            cx.t("entryCustomization", "create"),
            Vec::new(),
            Rc::new(|hero, window, cx| hero.create_plugin("createPrompt.sidebar", window, cx)),
            cx,
        ))
    }

    /// The Start page's More tools menu: the sidebar's plugin rows for the right region.
    pub(super) fn guide_tools_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        surface(dsh_ui_prelude::touch::pick(380.0, NAV_MENU_WIDTH), cx)
            .on_mouse_down_out(cx.listener(|hero, event: &gpui::MouseDownEvent, _, cx| {
                super::press::dismissed(super::panels::TOOLS_MENU, event.position);
                hero.close_guide_menu(cx);
            }))
            .child(item(
                "guide-browse-plugins",
                "plugin-pinwheel-outline",
                cx.t("entryCustomization", "install"),
                Vec::new(),
                Rc::new(|hero, window, cx| {
                    hero.close_guide_menu(cx);
                    hero.open_panel(Panel::Plugins, window, cx);
                }),
                cx,
            ))
            .child(item(
                "guide-create-plugin",
                "plus-outline",
                cx.t("entryCustomization", "create"),
                Vec::new(),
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
    pub(super) fn account_launcher(&self, wide: bool, cx: &mut Context<Self>) -> AnyElement {
        if self.account.ui.read(cx).signed_in() {
            return div()
                .when(wide, |launcher| launcher.flex_1().min_w_0())
                .child(self.account.launchers[usize::from(!wide)].clone())
                .into_any_element();
        }
        let p = cx.theme().palette;
        let open = self.pages.account_menu;
        div()
            .relative()
            .when(wide, |launcher| launcher.flex_1())
            .when(!wide, |launcher| launcher.flex_none())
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
                                    .child(super::motion::menu("account-menu", self.account_menu(cx))),
                            )
                            .with_priority(2),
                        ),
                )
            })
            .into_any_element()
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
        let browser = cfg!(not(target_arch = "wasm32"));
        pages::set_account_menu_rows(3 + 2 * usize::from(browser));
        menu::card(cx)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|hero, event: &gpui::MouseDownEvent, _, cx| {
                super::press::dismissed(ACCOUNT_MENU, event.position);
                hero.close_account_menu(cx);
            }))
            .child(account_item(
                "account-settings",
                "settings-outline",
                cx.t("settings.account", "settings"),
                super::shortcuts_web::keys("settings.open"),
                Rc::new(|hero, window, cx| {
                    hero.close_account_menu(cx);
                    hero.open_settings(window, cx);
                }),
                cx,
            ))
            .when(browser, |menu| {
                menu.child(account_item(
                    "account-browser",
                    "globe-outline",
                    cx.t("settings.account", "openInBrowser"),
                    Vec::new(),
                    Rc::new(|hero, window, cx| {
                        hero.close_account_menu(cx);
                        hero.open_in_browser(window, cx);
                    }),
                    cx,
                ))
                .child(account_item(
                    "account-phone",
                    "remote-connection-outline",
                    cx.t("settings.account", "useOnPhone"),
                    Vec::new(),
                    Rc::new(|hero, window, cx| {
                        hero.close_account_menu(cx);
                        hero.open_phone_dialog(window, cx);
                    }),
                    cx,
                ))
            })
            .child(account_item(
                "account-contact",
                "paper-plane-outline",
                cx.t("settings.account", "contactUs"),
                Vec::new(),
                Rc::new(|hero, _, cx| {
                    hero.close_account_menu(cx);
                    open_contact_form();
                }),
                cx,
            ))
            .child(account_item(
                "account-signin",
                "user-outline",
                cx.t("settings.account", "signIn"),
                Vec::new(),
                Rc::new(|hero, _, cx| {
                    hero.close_account_menu(cx);
                    hero.open_sign_in(cx);
                }),
                cx,
            ))
    }
}

/// Oracle `ContactConfig.contactFormUrl` default.
const CONTACT_FORM_URL: &str = "https://trtgsjkv6r.feishu.cn/share/base/form/shrcnlCoGElW7MQznGy9r3YYXcg?hide_uid=1&hide_device_info=1&hide_harness_version=1";

/// Open the feedback questionnaire.
pub(super) fn open_contact_form() {
    crate::platform::open_contact_form(CONTACT_FORM_URL, env!("DSH_PACKAGE_VERSION"));
}
