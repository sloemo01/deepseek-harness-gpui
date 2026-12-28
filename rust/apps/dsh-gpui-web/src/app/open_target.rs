//! The split "open on this computer" button (oracle `OpenTargetButton`) of
//! delivered files and of the file preview.

use std::cell::Cell;
use std::rc::Rc;

use dsh_ui_prelude::{ActiveTheme, Localize, hint::Side, hint::hint, icon, metrics::radius};
use gpui::{
    AnyElement, App, Bounds, Context, Pixels, SharedString, WeakEntity, div, prelude::*, px,
};

use super::Hero;
use super::presented::{Apps, MenuState, Phase, path_target};
use super::press;

pub(super) const MENU: &str = "open-target";

/// One target and how its button is drawn.
pub(super) struct OpenTarget<'a> {
    /// Element key, unique among the buttons on screen.
    pub(super) key: String,
    /// `presented::file_url` or `presented::path_target`.
    pub(super) target: &'a str,
    pub(super) path: &'a str,
    pub(super) apps: Option<&'a Apps>,
    pub(super) busy: bool,
    /// The labeled button of a file without a preview.
    pub(super) large: bool,
}

/// The default action beside a chevron that lists the registered applications.
/// A file opens in its default application, else in the first one registered;
/// without any it is shown in the file manager.
pub(super) fn open_target(button: OpenTarget, hero: WeakEntity<Hero>, cx: &App) -> AnyElement {
    let OpenTarget {
        key,
        target,
        path,
        apps,
        busy,
        large,
    } = button;
    let p = cx.theme().palette;
    let loading = matches!(apps, Some(Apps::Loading) | None);
    let list: &[super::presented::App] = match apps {
        Some(Apps::Loaded(list)) => list,
        _ => &[],
    };
    let preferred = list.iter().find(|app| app.default).or_else(|| list.first());
    let reveal = preferred.is_none() && !loading;
    let has_menu = loading || matches!(apps, Some(Apps::Failed)) || !list.is_empty();
    let disabled = busy || loading;
    let label = match preferred {
        Some(app) => cx.t_with("open-in-app", "open.title", &[("app", app.name.as_str())]),
        None => cx.t("open-in-app", "path.reveal"),
    };
    // The desktop resolves its own default; only a stand-in is named.
    let application = preferred
        .filter(|app| app.catalog || !app.default)
        .map(|app| app.id.clone());
    let glyph_size = if large { 18.0 } else { 13.0 };
    let glyph = match preferred.and_then(|app| app.icon.clone()) {
        Some(image) => gpui::img(image.into_image())
            .size(px(glyph_size))
            .flex_none()
            .into_any_element(),
        None if loading => div()
            .flex_none()
            .size(px(glyph_size))
            .rounded(px(radius::XS))
            .bg(p.alias_interactive_bg_hover)
            .into_any_element(),
        None => icon(if reveal {
            "folder-open-outline"
        } else {
            "right-up-outline"
        })
        .size(glyph_size)
        .color(p.alias_label_primary)
        .into_any_element(),
    };
    let hover = p.alias_interactive_bg_hover;
    let stroke = if large {
        p.alias_border_l2
    } else {
        p.alias_border_l4
    };
    let corner = px(if large { radius::MD } else { radius::SM });
    let hairline = dsh_ui_prelude::components::hairline();
    let seat: Rc<Cell<Bounds<Pixels>>> = Rc::default();
    let measured = seat.clone();
    let main_target = target.to_owned();
    let main_hero = hero.clone();
    let menu_target = target.to_owned();
    let menu_path = path.to_owned();
    div()
        .relative()
        .flex()
        .flex_none()
        .h(px(if large { 36.0 } else { 24.0 }))
        .whitespace_nowrap()
        .text_color(p.alias_label_primary)
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .id(SharedString::from(format!("{key}-open")))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .min_w(px(24.0))
                .rounded_l(corner)
                .when(!has_menu, |main| main.rounded_r(corner))
                .map(|main| {
                    if large {
                        main.gap(px(6.0))
                            .px(px(14.0))
                            .text_size(px(14.0))
                            .line_height(px(16.0))
                    } else {
                        main.px(px(5.0))
                    }
                })
                .when(!disabled, |main| {
                    main.cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .on_click(move |_, window, cx| {
                            // The file card around the button opens the file
                            // on a click of its own.
                            cx.stop_propagation();
                            let target = main_target.clone();
                            let application = application.clone();
                            let _ = main_hero.update(cx, |hero, cx| {
                                hero.present_action(target, reveal, application, window, cx)
                            });
                        })
                })
                .child(glyph)
                .when(large, |main| {
                    main.child(if reveal {
                        cx.t("open-in-app", "path.reveal")
                    } else {
                        cx.t("open-in-app", "path.open")
                    })
                })
                .child(
                    hint(
                        SharedString::from(format!("{key}-tip")),
                        label,
                        Side::Bottom,
                    )
                    .delay(500),
                ),
        )
        .when(has_menu, |split| {
            split.child(
                div()
                    .id(SharedString::from(format!("{key}-more")))
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_w(px(24.0))
                    .when(large, |more| more.px(px(10.0)))
                    .border_l(hairline)
                    .border_color(stroke)
                    .rounded_r(corner)
                    .when(!disabled, |more| {
                        more.cursor_pointer()
                            .hover(move |style| style.bg(hover))
                            .on_click(move |event, _, cx| {
                                cx.stop_propagation();
                                if press::closed_by(MENU, event) {
                                    return;
                                }
                                let seat = seat.get();
                                let menu = MenuState {
                                    url: menu_target.clone(),
                                    path: menu_path.clone(),
                                    point: seat.bottom_right() + gpui::point(px(0.0), px(4.0)),
                                    context: false,
                                };
                                let _ =
                                    hero.update(cx, |hero, cx| hero.open_present_menu(menu, cx));
                            })
                    })
                    .child(
                        icon("chevron-down-outline")
                            .size(if large { 14.0 } else { 10.0 })
                            .color(p.alias_label_secondary),
                    ),
            )
        })
        // Drawn last so a hovered half does not cover the frame.
        .child(
            gpui::canvas(move |bounds, _, _| measured.set(bounds), |_, (), _, _| {})
                .absolute()
                .inset_0(),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(corner)
                .border(hairline)
                .border_color(stroke),
        )
        .into_any_element()
}

impl Hero {
    /// The button for a previewed file; `None` without a desktop on the Host.
    pub(super) fn preview_open_target(
        &self,
        path: &str,
        large: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let presented = &self.turn.presented;
        let target = path_target(&self.host_path(path));
        let apps = presented.apps.get(&target);
        if !presented.host.settled() || (presented.host.usable() && apps.is_none()) {
            let target = target.clone();
            let hero = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = hero.update(cx, |hero, cx| hero.prepare_open_target(target, cx));
            });
        }
        presented.host.usable().then(|| {
            open_target(
                OpenTarget {
                    key: format!("file-{}-{path}", if large { "empty" } else { "tool" }),
                    target: &target,
                    path,
                    apps,
                    busy: matches!(
                        presented.phase.get(&target),
                        Some(Phase::Opening | Phase::Revealing)
                    ),
                    large,
                },
                cx.weak_entity(),
                cx,
            )
        })
    }
}
