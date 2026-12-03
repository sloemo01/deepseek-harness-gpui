//! "Open in" of a session's menus: the Host's directory applications in a card
//! beside the menu.

use std::{cell::Cell, rc::Rc, time::Duration};

use dsh_ui_prelude::{ActiveTheme, Localize, icon};
use gpui::{AnyElement, Bounds, Context, Pixels, Point, SharedString, div, prelude::*, px};

use super::presented::{App, path_target};
use super::{Hero, menu};

/// How long the card stays after the pointer left it and its row.
const GRACE: Duration = Duration::from_millis(200);
/// Distance between the menu and the card.
const GAP: f32 = 4.0;
/// Least distance between the card and the window's edges.
const MARGIN: f32 = 12.0;
const MIN_WIDTH: f32 = 163.0;

/// The card of the open menu.
#[derive(Default)]
pub(super) struct SessionApps {
    /// The Host's directory applications, the same for every session.
    apps: Option<Vec<App>>,
    open: bool,
    /// Whether the pointer is over the row and over the card.
    inside: [bool; 2],
    /// Counts pointer moves in and out, so that only the last one closes.
    moves: u64,
    row: Rc<Cell<Bounds<Pixels>>>,
    card: Rc<Cell<Bounds<Pixels>>>,
}

/// Index of the row in [`SessionApps::inside`].
const ROW: usize = 0;
/// Index of the card in [`SessionApps::inside`].
const CARD: usize = 1;

impl SessionApps {
    /// Whether the open card covers `at`.
    pub(super) fn contains(&self, at: &Point<Pixels>) -> bool {
        self.open && self.card.get().contains(at)
    }

    pub(super) fn close(&mut self) -> bool {
        self.moves += 1;
        self.inside = [false; 2];
        std::mem::take(&mut self.open)
    }
}

impl Hero {
    /// The applications the Host opens any directory in, once one was read.
    pub(super) fn directory_apps(&self) -> Option<&[App]> {
        self.session_apps.apps.as_deref()
    }

    /// Keep a list just read when it is the Host's catalog.
    pub(super) fn keep_directory_apps(&mut self, apps: &[App]) {
        if apps.iter().any(|app| app.catalog) {
            self.session_apps.apps = Some(apps.to_vec());
        }
    }

    /// Read the directory applications before a menu needs them.
    pub(super) fn prepare_directory_apps(&mut self, cx: &mut Context<Self>) {
        if self.directory_apps().is_some() {
            return;
        }
        if let Some(workspace) = self.workspaces.first() {
            let target = path_target(&workspace.path);
            self.prepare_open_target(target, cx);
        }
    }

    fn hover_session_apps(&mut self, part: usize, inside: bool, cx: &mut Context<Self>) {
        self.session_apps.moves += 1;
        self.session_apps.inside[part] = inside;
        if inside {
            self.session_apps.open = true;
            cx.notify();
            return;
        }
        if self.session_apps.inside.contains(&true) {
            return;
        }
        let moves = self.session_apps.moves;
        cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(GRACE).await;
            let _ = owner.update(cx, |hero, cx| {
                if hero.session_apps.moves == moves && hero.session_apps.close() {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The "Open in" row with its card. `None` without a directory or without
    /// applications on the Host.
    pub(super) fn session_apps_row(
        &self,
        session: &str,
        interactive: bool,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let target = path_target(&self.sessions.cwd_of(session)?);
        let apps = self.directory_apps()?;
        let p = cx.theme().palette;
        let open = self.session_apps.open;
        let card = open.then(|| {
            let height = apps.len() as f32 * 34.0 + 8.0;
            let lowest = window.viewport_size().height - px(MARGIN + height);
            let top = (lowest - self.session_apps.row.get().top()).min(px(0.0));
            let width = self.session_apps.card.get().size.width.max(px(MIN_WIDTH));
            // The row sits 4px inside the menu.
            let beside = px(4.0 + GAP);
            let right = self.session_apps.row.get().right() + beside + width + px(MARGIN)
                <= window.viewport_size().width;
            let seat = self.session_apps.card.clone();
            let rows: Vec<AnyElement> = apps
                .iter()
                .map(|app| {
                    let (target, id) = (target.clone(), app.id.clone());
                    menu::row(
                        SharedString::from(format!("session-app-{}", app.id)),
                        "",
                        app.name.clone().into(),
                        Vec::new(),
                        Some(menu::Tone::Normal),
                        cx,
                    )
                    .pl(px(28.0))
                    .relative()
                    .children(app.icon.clone().map(|image| {
                        gpui::img(image.into_image())
                            .absolute()
                            .left(px(7.0))
                            .top(px(9.0))
                            .size(px(16.0))
                    }))
                    .when(interactive, |row| {
                        row.on_click(cx.listener(move |hero, _, window, cx| {
                            hero.set_header_menu(None);
                            hero.present_action(
                                target.clone(),
                                false,
                                Some(id.clone()),
                                window,
                                cx,
                            );
                            cx.notify();
                        }))
                    })
                    .into_any_element()
                })
                .collect();
            menu::card(cx)
                .id("session-apps")
                .absolute()
                .map(|card| {
                    if right {
                        card.left(gpui::relative(1.0)).ml(beside)
                    } else {
                        card.right(gpui::relative(1.0)).mr(beside)
                    }
                })
                .top(top)
                .min_w(px(MIN_WIDTH))
                .max_w(px(360.0))
                .on_hover(
                    cx.listener(|hero, inside, _, cx| hero.hover_session_apps(CARD, *inside, cx)),
                )
                .children(rows)
                .child(
                    gpui::canvas(move |bounds, _, _| seat.set(bounds), |_, (), _, _| {})
                        .absolute()
                        .inset_0(),
                )
        });
        let seat = self.session_apps.row.clone();
        Some(
            div()
                .relative()
                .child(
                    menu::row(
                        "session-menu-open-in",
                        "right-up-outline",
                        cx.t("open-in-app", "menu.openIn"),
                        Vec::new(),
                        Some(menu::Tone::Normal),
                        cx,
                    )
                    .when(open, |row| row.bg(p.alias_interactive_bg_hover))
                    .child(
                        icon("chevron-right-outline")
                            .size(14.0)
                            .color(p.alias_label_primary),
                    )
                    .when(interactive, |row| {
                        row.on_hover(cx.listener(|hero, inside, _, cx| {
                            hero.hover_session_apps(ROW, *inside, cx);
                        }))
                        .on_click(
                            cx.listener(|hero, _, _, cx| hero.hover_session_apps(ROW, true, cx)),
                        )
                    }),
                )
                .child(
                    gpui::canvas(move |bounds, _, _| seat.set(bounds), |_, (), _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .children(card)
                .into_any_element(),
        )
    }
}
