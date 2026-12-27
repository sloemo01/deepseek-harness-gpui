//! Right-click menus of the objects a conversation or the sidebar shows:
//! files, folders, web links and images.

use std::rc::Rc;

use dsh_ui_prelude::Localize;
use gpui::{
    AnyElement, App, Context, Global, MouseButton, MouseDownEvent, Pixels, Point, SharedString,
    WeakEntity, Window, div, prelude::*, px,
};

use super::{Hero, menu, presented};

const NS: &str = "open-in-app";
/// Space between the pointer and a menu it opened.
pub(super) const CLEARANCE: f32 = 4.0;

/// What a right press landed on.
#[derive(Clone)]
pub(super) enum Object {
    File(String),
    Directory(String),
    LocalChanges(String),
    Url(String),
    Image(ImageObject),
    /// A tab of the right sidebar, by pane and position.
    Tab {
        pane: usize,
        index: usize,
    },
}

#[derive(Clone)]
pub(super) struct ImageObject {
    pub(super) blob: crate::platform::Blob,
    pub(super) name: String,
    /// The image's own file on the Host; an attachment has none.
    pub(super) path: Option<String>,
}

/// The open folder, link or image menu. File menus live in [`presented`].
#[derive(Clone)]
pub(super) struct ObjectMenu {
    object: Object,
    point: Point<Pixels>,
    occurrence: u64,
}

struct Owner(WeakEntity<Hero>);

impl Global for Owner {}

/// Lets [`trigger`] reach the shell.
pub(super) fn install(cx: &mut Context<Hero>) {
    let owner = cx.weak_entity();
    cx.set_global(Owner(owner));
}

/// Open the menu of `object` at the pointer.
pub(super) fn open(object: Object, event: &MouseDownEvent, cx: &mut App) {
    open_at(object, event.position, cx);
}

/// Open the menu of `object` below `position`.
pub(super) fn open_at(object: Object, position: Point<Pixels>, cx: &mut App) {
    let Some(owner) = cx.try_global::<Owner>().map(|owner| owner.0.clone()) else {
        return;
    };
    cx.stop_propagation();
    let point = position + gpui::point(px(0.0), px(CLEARANCE));
    let _ = owner.update(cx, |hero, cx| hero.open_object_menu(object, point, cx));
}

/// Right-press handler that opens the menu of `object`.
pub(super) fn trigger(object: Object) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    move |event, _, cx| open(object.clone(), event, cx)
}

type Action = Rc<dyn Fn(&mut Hero, &mut Window, &mut Context<Hero>)>;

impl Hero {
    pub(super) fn stale_local_menu(&self, session: Option<&str>, cx: &App) -> bool {
        let Some(Object::LocalChanges(id)) = self.object_menu.as_ref().map(|m| &m.object) else { return false };
        session != Some(id.as_str()) || !self.session_forge.as_ref().is_some_and(|panel| {
            panel.read(cx).state.as_ref().is_some_and(super::forge_panel::model::has_local_row)
        })
    }

    fn open_object_menu(&mut self, object: Object, point: Point<Pixels>, cx: &mut Context<Self>) {
        if !matches!(object, Object::LocalChanges(_)) {
            self.load_present_host(cx);
        }
        if let Object::File(path) = object {
            self.object_menu = None;
            let url = presented::path_target(&self.host_path(&path));
            self.prepare_open_target(url.clone(), cx);
            self.open_present_menu(
                presented::MenuState {
                    url,
                    path,
                    point,
                    context: true,
                },
                cx,
            );
            return;
        }
        self.close_present_menu(cx);
        self.object_menu = Some(ObjectMenu {
            object,
            point,
            occurrence: self.object_menu_occurrence,
        });
        self.object_menu_occurrence += 1;
        cx.notify();
    }

    /// Returns whether a folder, link or image menu was open.
    pub(super) fn close_object_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.object_menu.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    /// Name of the desktop's file manager action.
    pub(super) fn reveal_label(&self, cx: &App) -> SharedString {
        let finder = matches!(
            &self.turn.presented.host,
            presented::HostState::Ready { file_manager, .. } if file_manager == "finder"
        );
        cx.t(NS, if finder { "menu.finder" } else { "menu.reveal" })
    }

    pub(super) fn copy_with_notice(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.show_success_toast(cx.t(NS, "menu.copied"), window, cx);
    }

    fn tab_menu_rows(
        &self,
        pane: usize,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        const TABS: &str = "sidebarRight";
        let tabs = self.menu_tabs(pane, index)?;
        let mut rows = vec![
            menu::row(
                "tab-close",
                "close-outline",
                cx.t(TABS, "menu.close"),
                super::shortcuts_web::keys("page.close"),
                tabs.close.then_some(menu::Tone::Normal),
                cx,
            )
            .when(tabs.close, |row| {
                row.on_click(cx.listener(move |hero, _, window, cx| {
                    hero.close_object_menu(cx);
                    hero.close_tabs(pane, index..index + 1, None, window, cx);
                }))
            })
            .into_any_element(),
        ];
        let mut many =
            |id: &'static str, key: &str, range: std::ops::Range<usize>, kept, enabled: bool| {
                rows.push(
                    menu::indented_row(id, cx.t(TABS, key), enabled, cx)
                        .when(enabled, |row| {
                            row.on_click(cx.listener(move |hero, _, window, cx| {
                                hero.close_object_menu(cx);
                                hero.close_tabs(pane, range.clone(), kept, window, cx);
                            }))
                        })
                        .into_any_element(),
                );
            };
        many(
            "tab-close-others",
            "menu.closeOthers",
            0..tabs.count,
            Some(index),
            tabs.count > 1,
        );
        if index + 1 < tabs.count {
            many(
                "tab-close-right",
                "menu.closeRight",
                index + 1..tabs.count,
                None,
                true,
            );
        }
        Some(rows)
    }

    pub(super) fn object_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.object_menu.clone()?;
        let item = |id: &'static str,
                    glyph: &'static str,
                    label: SharedString,
                    enabled: bool,
                    run: Action,
                    cx: &mut Context<Self>| {
            menu::row(
                id,
                glyph,
                label,
                Vec::new(),
                enabled.then_some(menu::Tone::Normal),
                cx,
            )
            .debug_selector(move || id.to_string())
            .when(enabled, |row| {
                row.on_click(cx.listener(move |hero, _, window, cx| {
                    hero.close_object_menu(cx);
                    run(hero, window, cx);
                }))
            })
            .into_any_element()
        };
        // A phone would not see what the file manager shows on the Mac.
        let reveals = !dsh_ui_prelude::touch::is();
        let rows = match open.object.clone() {
            Object::File(_) => return None,
            Object::LocalChanges(session) => {
                let panel = self.session_forge.as_ref().filter(|panel| {
                    self.turn.session.as_ref() == Some(&session) && panel.read(cx).session == session
                })?;
                let state = panel.read(cx).state.as_ref()?;
                let create = super::forge_panel::model::can_create(state);
                let copy = super::forge_panel::copy(cx);
                let mut rows = Vec::new();
                for (id, label, prompt) in [
                    ("forge-view-local", copy.t("change.viewChanges"), false),
                    ("forge-create-local", copy.t("changes.local.create"), true),
                ] {
                    if prompt && !create { continue; }
                    let owner = panel.downgrade();
                    rows.push(item(id, "", label, true, Rc::new(move |_, _, cx| {
                        let _ = owner.update(cx, |panel, cx| panel.local_action(prompt, cx));
                    }), cx));
                }
                rows
            }
            Object::Directory(path) => {
                let path = self.host_path(&path);
                let target = presented::path_target(&path);
                let mut rows = vec![
                    item(
                        "object-copy-directory",
                        "copy-outline",
                        cx.t(NS, "menu.copyDirectoryPath"),
                        true,
                        Rc::new(move |hero, window, cx| {
                            hero.copy_with_notice(path.clone(), window, cx);
                        }),
                        cx,
                    ),
                ];
                if reveals {
                    rows.insert(0, item(
                        "object-reveal",
                        "folder-open-outline",
                        self.reveal_label(cx),
                        self.turn.presented.host.usable(),
                        Rc::new(move |hero, window, cx| {
                            hero.present_action(target.clone(), true, None, window, cx);
                        }),
                        cx,
                    ));
                }
                rows
            }
            Object::Url(url) => {
                let (sidebar, external) = (url.clone(), url.clone());
                vec![
                    item(
                        "object-url-sidebar",
                        "panel-left-outline",
                        cx.t(NS, "menu.openInSidebar"),
                        self.turn.session.is_some(),
                        Rc::new(move |hero, window, cx| {
                            hero.open_browser_at(Some(&sidebar), window, cx);
                        }),
                        cx,
                    ),
                    item(
                        "object-url-external",
                        "",
                        cx.t(NS, "menu.external"),
                        true,
                        Rc::new(move |_, _, _| super::account::open_url(&external)),
                        cx,
                    ),
                    item(
                        "object-url-copy",
                        "copy-outline",
                        cx.t(NS, "menu.copyLink"),
                        true,
                        Rc::new(move |hero, window, cx| {
                            hero.copy_with_notice(url.clone(), window, cx);
                        }),
                        cx,
                    ),
                ]
            }
            Object::Image(image) => {
                let copied = image.blob.clone();
                let file = image
                    .path
                    .as_ref()
                    .map(|path| presented::path_target(&self.host_path(path)));
                let mut rows = vec![
                    item(
                        "object-image-copy",
                        "copy-outline",
                        cx.t("fileActions", "menu.copyImage"),
                        true,
                        Rc::new(move |_, window, cx| {
                            let copying = crate::platform::copy_image(copied.clone());
                            cx.spawn_in(window, async move |hero, cx| {
                                let result = copying.await;
                                let _ = hero.update_in(cx, |hero, window, cx| match result {
                                    Ok(()) => hero.show_success_toast(
                                        cx.t("fileActions", "menu.copied"),
                                        window,
                                        cx,
                                    ),
                                    Err(error) => {
                                        log::warn!("copy image: {error:?}");
                                        hero.show_warning_toast(
                                            cx.t("fileActions", "menu.copyFailed"),
                                            window,
                                            cx,
                                        );
                                    }
                                });
                            })
                            .detach();
                        }),
                        cx,
                    ),
                    item(
                        "object-image-download",
                        "download-outline",
                        cx.t("fileActions", "menu.download"),
                        true,
                        Rc::new(move |hero, window, cx| {
                            match presented::save_blob(&image.name, &image.blob) {
                                Ok(()) => hero.show_success_toast(
                                    cx.t("fileActions", "menu.downloadStarted"),
                                    window,
                                    cx,
                                ),
                                Err(error) => {
                                    log::warn!("download image: {error}");
                                    hero.show_warning_toast(
                                        cx.t("fileActions", "menu.saveFailed"),
                                        window,
                                        cx,
                                    );
                                }
                            }
                        }),
                        cx,
                    ),
                ];
                if reveals {
                    rows.push(item(
                        "object-image-reveal",
                        "folder-open-outline",
                        self.reveal_label(cx),
                        file.is_some() && self.turn.presented.host.usable(),
                        Rc::new(move |hero, window, cx| {
                            if let Some(file) = file.clone() {
                                hero.present_action(file, true, None, window, cx);
                            }
                        }),
                        cx,
                    ));
                }
                rows
            }
            Object::Tab { pane, index } => self.tab_menu_rows(pane, index, cx)?,
        };
        let close =
            |hero: &mut Self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                match hero.object_menu.as_ref().map(|menu| &menu.object) {
                    Some(Object::LocalChanges(_)) => super::press::dismissed("forge-local-more", event.position),
                    Some(Object::Directory(_)) => super::press::dismissed("forge-checkout-more", event.position),
                    _ => {}
                }
                hero.close_object_menu(cx);
            };
        Some(
            div()
                .absolute()
                .inset_0()
                .child(
                    gpui::deferred(
                        gpui::anchored()
                            .position(open.point)
                            .snap_to_window_with_margin(px(8.0))
                            .child(super::motion::menu(
                                format!("object-menu-{}", open.occurrence),
                                menu::surface(cx)
                                    .on_mouse_down_out(cx.listener(close))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .children(rows),
                            )),
                    )
                    // Over the image viewer.
                    .with_priority(4),
                )
                .into_any_element(),
        )
    }
}
