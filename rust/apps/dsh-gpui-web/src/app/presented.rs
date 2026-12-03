//! Native file actions: the serving-desktop status line, Open and Reveal of
//! presented and previewed files, and the file context menu. Ported from the
//! oracle's `PresentedOpenController`, `FileRouteAction` and
//! `OpenInAppPathController`. Presented files go through `/api/present.host`
//! and `/api/present.open`, previewed ones through the `session` Remote.

use std::collections::HashMap;
use std::sync::Arc;

use dsh_ui_prelude::{ActiveTheme, Localize, icons::icon, metrics::radius};
use gpui::{
    AnyElement, Context, IntoElement, MouseButton, ParentElement, Pixels, Point, SharedString,
    Styled, Window, div, prelude::*, px,
};
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

/// Serving-desktop metadata, or its read state.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) enum HostState {
    #[default]
    Unknown,
    Loading,
    Error,
    Ready {
        available: bool,
        /// `finder`, `explorer` or `directory`.
        file_manager: String,
    },
}

impl HostState {
    /// Whether a read answered or failed.
    pub(super) fn settled(&self) -> bool {
        matches!(self, Self::Error | Self::Ready { .. })
    }

    pub(super) fn usable(&self) -> bool {
        matches!(
            self,
            Self::Ready {
                available: true,
                ..
            }
        )
    }
}

/// Status published on a card while or after a native gesture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Phase {
    Opening,
    Revealing,
    Error,
    RevealError,
    NativeUnavailable,
}

impl Phase {
    /// Dictionary key under `deliverables`; the directory file manager reads
    /// differently while revealing.
    pub(super) fn key(self, directory: bool) -> &'static str {
        match (self, directory) {
            (Self::Revealing, true) => "presented.directoryOpening",
            (Self::RevealError, true) => "presented.directoryError",
            (Self::Opening, _) => "presented.opening",
            (Self::Revealing, _) => "presented.revealing",
            (Self::Error, _) => "presented.error",
            (Self::RevealError, _) => "presented.revealError",
            (Self::NativeUnavailable, _) => "presented.nativeUnavailable",
        }
    }

    pub(super) fn is_error(self) -> bool {
        matches!(
            self,
            Self::Error | Self::RevealError | Self::NativeUnavailable
        )
    }
}

/// One registered handler of a file.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct App {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) default: bool,
    /// The handler's own icon from its desktop entry or bundle.
    pub(super) icon: Option<AppIcon>,
    /// A directory application of the Host's catalog, opened by its id.
    pub(super) catalog: bool,
}

/// A decoded handler icon, compared by identity.
#[derive(Clone, Debug)]
pub(super) struct AppIcon(Arc<gpui::Image>);

impl AppIcon {
    pub(super) fn into_image(self) -> Arc<gpui::Image> {
        self.0
    }
}

impl PartialEq for AppIcon {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Decodes a `data:image/png|svg+xml;base64,...` URL.
fn decode_icon(url: &str) -> Option<AppIcon> {
    let (head, data) = url.strip_prefix("data:")?.split_once(',')?;
    let format = match head.split(';').next()? {
        "image/png" => gpui::ImageFormat::Png,
        "image/svg+xml" => gpui::ImageFormat::Svg,
        _ => return None,
    };
    if !head.ends_with(";base64") {
        return None;
    }

    let binary = web_sys::window()?.atob(data).ok()?;
    let bytes: Vec<u8> = binary.chars().map(|byte| byte as u8).collect();
    Some(AppIcon(Arc::new(gpui::Image::from_bytes(format, bytes))))
}

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Apps {
    Loading,
    Loaded(Vec<App>),
    Failed,
}

/// The leading mark of one menu row.
enum Lead {
    Glyph(&'static str),
    App(Arc<gpui::Image>),
}

/// Open menu: the split button's chevron menu or the card context menu.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct MenuState {
    pub(super) url: String,
    pub(super) path: String,
    pub(super) point: Point<Pixels>,
    pub(super) context: bool,
}

/// Native-action state shared by every presented card.
#[derive(Default)]
pub(super) struct PresentedUi {
    pub(super) host: HostState,
    pub(super) phase: HashMap<String, Phase>,
    pub(super) apps: HashMap<String, Apps>,
    pub(super) menu: Option<MenuState>,
}

/// What one card renders from [`PresentedUi`].
#[derive(Clone, PartialEq, Debug)]
pub(super) struct FileView {
    pub(super) url: String,
    pub(super) phase: Option<Phase>,
    pub(super) apps: Option<Apps>,
}

/// Document route carrying one file's Session event coordinates.
pub(super) fn file_url(session: &str, seq: i64, index: usize) -> String {
    format!("/api/present.open?sessionId={session}&seq={seq}&index={index}")
}

const PATH_TARGET: &str = "path:";

/// Key of a Host path among the targets that `file_url` also names.
pub(super) fn path_target(path: &str) -> String {
    format!("{PATH_TARGET}{path}")
}

impl PresentedUi {
    pub(super) fn view(&self, url: String) -> FileView {
        FileView {
            phase: self.phase.get(&url).copied(),
            apps: self.apps.get(&url).cloned(),
            url,
        }
    }
}

fn parse_apps(list: &Value) -> Option<Vec<App>> {
    list.as_array()?
        .iter()
        .map(|entry| {
            Some(App {
                id: entry.get("id")?.as_str()?.to_owned(),
                name: entry.get("name")?.as_str()?.to_owned(),
                default: entry.get("default").and_then(Value::as_bool) == Some(true),
                icon: entry
                    .get("icon")
                    .and_then(Value::as_str)
                    .and_then(decode_icon),
                catalog: entry.get("catalog").and_then(Value::as_bool) == Some(true),
            })
        })
        .collect()
}

/// Where the last chosen directory application is kept, shared with the
/// original client.
const CHOICE: &str = "dsh.open-in-app.choice";

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Names the catalog's applications and makes the last chosen one the default.
/// Entries this client cannot name are dropped.
fn name_directory_apps(apps: Vec<App>, cx: &gpui::App) -> Vec<App> {
    if !apps.iter().any(|app| app.catalog) {
        return apps;
    }
    let choice = storage()
        .and_then(|storage| storage.get_item(CHOICE).ok().flatten())
        .and_then(|value| serde_json::from_str::<String>(&value).ok())
        .filter(|choice| apps.iter().any(|app| app.id == *choice));
    apps.into_iter()
        .filter_map(|mut app| {
            let key = format!("app.{}", app.id);
            app.name = cx.t("open-in-app", &key).to_string();
            if app.name == key {
                return None;
            }
            if let Some(choice) = &choice {
                app.default = app.id == *choice;
            }
            Some(app)
        })
        .collect()
}

impl Hero {
    fn sync_presented(&mut self, cx: &mut Context<Self>) {
        self.turn.sync_lines();
        cx.notify();
    }

    /// Read the serving-desktop metadata once; a retry re-reads after a failure.
    pub(super) fn load_present_host(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.turn.presented.host,
            HostState::Loading | HostState::Ready { .. }
        ) {
            return;
        }
        self.turn.presented.host = HostState::Loading;
        cx.spawn(async move |owner, cx| {
            let result = transport::http("GET", "/api/present.host").await;
            let _ = owner.update(cx, |hero, cx| {
                let host = match result {
                    Ok((200, body)) => serde_json::from_str::<Value>(&body)
                        .ok()
                        .and_then(|value| {
                            Some(HostState::Ready {
                                available: value.get("available")?.as_bool()?,
                                file_manager: value
                                    .get("fileManager")
                                    .and_then(Value::as_str)
                                    .unwrap_or("directory")
                                    .to_owned(),
                            })
                        })
                        .unwrap_or(HostState::Error),
                    _ => HostState::Error,
                };
                let usable = host.usable();
                hero.turn.presented.host = host;
                if usable {
                    hero.load_all_apps(cx);
                    hero.prepare_directory_apps(cx);
                    if let Some(menu) = hero.turn.presented.menu.clone() {
                        hero.load_apps(menu.url, cx);
                    }
                }
                hero.sync_presented(cx);
            });
        })
        .detach();
    }

    /// Retry after a failed metadata read.
    pub(super) fn retry_present_host(&mut self, cx: &mut Context<Self>) {
        self.turn.presented.host = HostState::Unknown;
        self.load_present_host(cx);
        self.sync_presented(cx);
    }

    fn load_all_apps(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let urls: Vec<String> = self
            .turn
            .activity
            .all_presented()
            .map(|file| file_url(&session, file.seq, file.index))
            .collect();
        for url in urls {
            self.load_apps(url, cx);
        }
    }

    /// Query the registered handlers of one file; unavailable routes leave
    /// reveal as the fallback.
    pub(super) fn load_apps(&mut self, url: String, cx: &mut Context<Self>) {
        // A refresh keeps the known list on screen.
        let known = self.turn.presented.apps.entry(url.clone());
        match &known {
            std::collections::hash_map::Entry::Occupied(entry) if *entry.get() == Apps::Loading => {
                return;
            }
            _ => drop(known.or_insert(Apps::Loading)),
        }
        cx.spawn(async move |owner, cx| {
            let list = match url.strip_prefix(PATH_TARGET) {
                Some(path) => transport::unary::<Value>(
                    "session/workspacePathApplications",
                    json!({"request": {"path": path}}),
                )
                .await
                .ok(),
                None => match transport::http("GET", &url).await {
                    Ok((200, body)) => serde_json::from_str(&body).ok(),
                    _ => None,
                },
            };
            let apps = list
                .as_ref()
                .and_then(parse_apps)
                .map_or(Apps::Failed, Apps::Loaded);
            let _ = owner.update(cx, |hero, cx| {
                let apps = match apps {
                    Apps::Loaded(list) => {
                        let list = name_directory_apps(list, cx);
                        hero.keep_directory_apps(&list);
                        Apps::Loaded(list)
                    }
                    other => other,
                };
                hero.turn.presented.apps.insert(url, apps);
                hero.sync_presented(cx);
            });
        })
        .detach();
    }

    /// Read what the button of a previewed file needs, once.
    pub(super) fn prepare_open_target(&mut self, target: String, cx: &mut Context<Self>) {
        self.load_present_host(cx);
        if self.turn.presented.host.usable() && !self.turn.presented.apps.contains_key(&target) {
            self.load_apps(target, cx);
        }
    }

    /// Run one native gesture; a repeat while the same file is busy is dropped.
    pub(super) fn present_action(
        &mut self,
        url: String,
        reveal: bool,
        application: Option<String>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.turn.presented.phase.get(&url),
            Some(Phase::Opening | Phase::Revealing)
        ) {
            return;
        }
        self.turn.presented.menu = None;
        self.turn.presented.phase.insert(
            url.clone(),
            if reveal {
                Phase::Revealing
            } else {
                Phase::Opening
            },
        );
        self.sync_presented(cx);
        if let Some(path) = url.strip_prefix(PATH_TARGET) {
            let mut request = json!({"path": path});
            let mut chosen = None;
            if reveal {
                request["action"] = json!("reveal");
            } else if let Some(application) = application {
                request["application"] = json!(application);
                chosen = self
                    .directory_apps()
                    .is_some_and(|apps| apps.iter().any(|app| app.id == application))
                    .then_some(application);
            }
            cx.spawn_in(window, async move |owner, cx| {
                let result =
                    transport::call("session/openWorkspacePath", json!({"request": request})).await;
                let _ = owner.update_in(cx, |hero, window, cx| {
                    hero.turn.presented.phase.remove(&url);
                    if let (Ok(_), Some(chosen)) = (&result, chosen) {
                        hero.choose_directory_app(&chosen);
                    }
                    if let Err(error) = result {
                        log::warn!("{error}");
                        let key = if reveal {
                            "path.revealError"
                        } else {
                            "path.openError"
                        };
                        hero.show_warning_toast(cx.t("open-in-app", key), window, cx);
                    }
                    hero.sync_presented(cx);
                });
            })
            .detach();
            return;
        }
        let target = if reveal {
            format!("{url}&action=reveal")
        } else if let Some(application) = &application {
            let encoded: String = js_sys::encode_uri_component(application).into();
            format!("{url}&application={encoded}")
        } else {
            url.clone()
        };
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::http("POST", &target).await;
            let _ = owner.update_in(cx, |hero, _, cx| {
                let failure = if reveal {
                    Phase::RevealError
                } else {
                    Phase::Error
                };
                match result {
                    Ok((204, _)) => {
                        hero.turn.presented.phase.remove(&url);
                    }
                    Ok((422, _)) => {
                        hero.turn
                            .presented
                            .phase
                            .insert(url, Phase::NativeUnavailable);
                    }
                    _ => {
                        hero.turn.presented.phase.insert(url, failure);
                    }
                }
                hero.sync_presented(cx);
            });
        })
        .detach();
    }

    /// Keeps the application a directory was last opened in as the default of
    /// every directory.
    fn choose_directory_app(&mut self, id: &str) {
        if let Some(storage) = storage() {
            let _ = storage.set_item(CHOICE, &json!(id).to_string());
        }
        for apps in self.turn.presented.apps.values_mut() {
            if let Apps::Loaded(apps) = apps
                && apps.iter().any(|app| app.catalog)
            {
                for app in apps {
                    app.default = app.id == id;
                }
            }
        }
    }

    /// Open the split button's menu, refreshing the handler list first.
    pub(super) fn open_present_menu(&mut self, menu: MenuState, cx: &mut Context<Self>) {
        if !menu.context || self.turn.presented.host.usable() {
            self.load_apps(menu.url.clone(), cx);
        }
        self.turn.presented.menu = Some(menu);
        self.sync_presented(cx);
    }

    /// Returns whether a file menu was open.
    pub(super) fn close_present_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.turn.presented.menu.take().is_some();
        if open {
            self.sync_presented(cx);
        }
        open
    }

    /// Download the file's original bytes through the browser, like the
    /// oracle's `file-actions.file` Download item.
    fn download_file(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        self.turn.presented.menu = None;
        self.sync_presented(cx);
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::read_file_bytes(&session, &path).await;
            let name = path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("download")
                .to_owned();
            let outcome = result.and_then(|bytes| browser_download(&name, &bytes));
            let _ = this.update_in(cx, |hero, window, cx| match outcome {
                Ok(()) => {
                    hero.show_success_toast(cx.t("fileActions", "menu.downloadStarted"), window, cx)
                }
                Err(error) => {
                    log::warn!("{error}");
                    hero.show_warning_toast(cx.t("fileActions", "menu.saveFailed"), window, cx);
                }
            });
        })
        .detach();
    }

    /// The open file menu, drawn at the pointer or under the chevron.
    pub(super) fn presented_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::diagnostics::float_menu_row_bounds(None);
        let menu = self.turn.presented.menu.clone()?;
        let p = cx.theme().palette;
        let host = self.turn.presented.host.clone();
        let usable = host.usable();
        let manager = match &host {
            HostState::Ready { file_manager, .. } => file_manager.clone(),
            _ => "directory".to_owned(),
        };
        let apps = match self.turn.presented.apps.get(&menu.url) {
            Some(Apps::Loaded(apps)) => apps.clone(),
            _ => Vec::new(),
        };
        let failed = matches!(self.turn.presented.apps.get(&menu.url), Some(Apps::Failed));
        let preferred = apps
            .iter()
            .find(|app| app.default)
            .or_else(|| apps.first())
            .cloned();
        let row_height = if menu.context { 34.0 } else { 30.0 };
        let row = |id: SharedString,
                   glyph: Lead,
                   label: SharedString,
                   enabled: bool,
                   run: Box<dyn Fn(&mut Hero, &mut Window, &mut Context<Hero>)>,
                   cx: &mut Context<Hero>| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(row_height))
                .px(px(8.0))
                .rounded(px(radius::MD))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_primary)
                .when(enabled, |row| {
                    row.cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(move |hero, _, window, cx| run(hero, window, cx)))
                })
                .when(!enabled, |row| row.opacity(0.4))
                .child(match glyph {
                    Lead::Glyph(name) => icon(name)
                        .size(14.0)
                        .color(p.alias_menu_icon)
                        .into_any_element(),
                    Lead::App(image) if menu.context => gpui::img(image)
                        .size(px(16.0))
                        .mx(px(-1.0))
                        .flex_none()
                        .into_any_element(),
                    Lead::App(image) => gpui::img(image)
                        .size(px(14.0))
                        .flex_none()
                        .into_any_element(),
                })
                .child(div().flex_none().whitespace_nowrap().child(label))
        };
        let url = menu.url.clone();
        let path = menu.path.clone();
        let mut rows: Vec<AnyElement> = Vec::new();
        if menu.context {
            let preview_path = path.clone();
            let float_path = path.clone();
            rows.push(
                row(
                    SharedString::from("present-sidebar"),
                    Lead::Glyph("panel-left-outline"),
                    cx.t("open-in-app", "menu.openInSidebar"),
                    true,
                    Box::new(move |hero, window, cx| {
                        hero.turn.presented.menu = None;
                        hero.open_workspace_path(preview_path.clone(), window, cx);
                    }),
                    cx,
                )
                .into_any_element(),
            );
            rows.push(
                row(
                    SharedString::from("present-float"),
                    Lead::Glyph("right-up-outline"),
                    cx.t("open-in-app", "menu.openInFloat"),
                    true,
                    Box::new(move |hero, window, cx| {
                        hero.turn.presented.menu = None;
                        hero.sync_presented(cx);
                        hero.open_floating_panel(float_path.clone(), window, cx);
                    }),
                    cx,
                )
                .relative()
                .child(
                    gpui::canvas(
                        |_, _, _| (),
                        |bounds, (), _, _| crate::diagnostics::float_menu_row_bounds(Some(bounds)),
                    )
                    .absolute()
                    .inset_0(),
                )
                .into_any_element(),
            );
            let reveal_url = url.clone();
            rows.push(
                row(
                    SharedString::from("present-reveal"),
                    Lead::Glyph("folder-open-outline"),
                    cx.t(
                        "open-in-app",
                        if manager == "finder" {
                            "menu.finder"
                        } else {
                            "menu.reveal"
                        },
                    ),
                    usable,
                    Box::new(move |hero, window, cx| {
                        hero.present_action(reveal_url.clone(), true, None, window, cx)
                    }),
                    cx,
                )
                .into_any_element(),
            );
            let open_url = url.clone();
            let open_with = preferred.as_ref().map(|app| app.id.clone());
            rows.push(
                row(
                    SharedString::from("present-default"),
                    preferred
                        .as_ref()
                        .and_then(|app| app.icon.clone())
                        .map_or(Lead::Glyph("right-up-outline"), |icon| {
                            Lead::App(icon.into_image())
                        }),
                    preferred.as_ref().map_or_else(
                        || cx.t("open-in-app", "menu.defaultApp"),
                        |app| cx.t_with("open-in-app", "open.title", &[("app", app.name.as_str())]),
                    ),
                    usable,
                    Box::new(move |hero, window, cx| {
                        hero.present_action(open_url.clone(), false, open_with.clone(), window, cx)
                    }),
                    cx,
                )
                .into_any_element(),
            );
            let downloaded = path.clone();
            let copied = path.clone();
            rows.push(
                row(
                    SharedString::from("present-copy"),
                    Lead::Glyph("copy-outline"),
                    cx.t("open-in-app", "menu.copyPath"),
                    true,
                    Box::new(move |hero, window, cx| {
                        hero.turn.presented.menu = None;
                        hero.sync_presented(cx);
                        hero.copy_with_notice(hero.host_path(&copied), window, cx);
                    }),
                    cx,
                )
                .into_any_element(),
            );
            rows.push(
                row(
                    SharedString::from("present-download"),
                    Lead::Glyph("download-outline"),
                    cx.t("fileActions", "menu.download"),
                    true,
                    Box::new(move |hero, window, cx| {
                        hero.download_file(downloaded.clone(), window, cx)
                    }),
                    cx,
                )
                .into_any_element(),
            );
            rows.push(super::menu::separator(cx).into_any_element());
            let referenced = path.clone();
            rows.push(
                row(
                    SharedString::from("present-add-to-chat"),
                    Lead::Glyph("plus-outline"),
                    cx.t("reference", "menu.addToChat"),
                    self.turn.session.is_some(),
                    Box::new(move |hero, window, cx| {
                        hero.turn.presented.menu = None;
                        hero.sync_presented(cx);
                        hero.add_file_to_chat(&referenced, window, cx);
                    }),
                    cx,
                )
                .into_any_element(),
            );
        } else {
            for (ix, app) in apps.iter().enumerate() {
                let open_url = url.clone();
                let id = app.id.clone();
                let label = if preferred.as_ref().is_some_and(|best| best.id == app.id) {
                    cx.t_with(
                        "open-in-app",
                        "path.appDefault",
                        &[("app", app.name.as_str())],
                    )
                } else {
                    app.name.clone().into()
                };
                rows.push(
                    row(
                        SharedString::from(format!("present-app-{ix}")),
                        app.icon
                            .clone()
                            .map_or(Lead::Glyph("right-up-outline"), |icon| {
                                Lead::App(icon.into_image())
                            }),
                        label,
                        true,
                        Box::new(move |hero, window, cx| {
                            hero.present_action(
                                open_url.clone(),
                                false,
                                Some(id.clone()),
                                window,
                                cx,
                            )
                        }),
                        cx,
                    )
                    .into_any_element(),
                );
            }
            if failed {
                rows.push(
                    row(
                        SharedString::from("present-apps-error"),
                        Lead::Glyph("right-up-outline"),
                        cx.t("open-in-app", "path.appsError"),
                        false,
                        Box::new(|_, _, _| {}),
                        cx,
                    )
                    .into_any_element(),
                );
            }
            if !apps.iter().any(|app| app.catalog) {
                rows.push(
                    div()
                        .my(px(3.0))
                        .h(dsh_ui_prelude::components::hairline())
                        .bg(p.alias_border_l2)
                        .into_any_element(),
                );
                let reveal_url = url.clone();
                rows.push(
                    row(
                        SharedString::from("present-reveal"),
                        Lead::Glyph("folder-open-outline"),
                        if preferred.is_none() {
                            cx.t_with(
                                "open-in-app",
                                "path.appDefault",
                                &[("app", cx.t("open-in-app", "path.reveal").as_ref())],
                            )
                        } else {
                            cx.t("open-in-app", "path.reveal")
                        },
                        true,
                        Box::new(move |hero, window, cx| {
                            hero.present_action(reveal_url.clone(), true, None, window, cx)
                        }),
                        cx,
                    )
                    .into_any_element(),
                );
            }
        }
        let context = menu.context;
        Some(
            div()
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |hero, event: &gpui::MouseDownEvent, _, cx| {
                        if !context {
                            super::press::dismissed(super::open_target::MENU, event.position);
                        }
                        hero.turn.presented.menu = None;
                        hero.sync_presented(cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|hero, _, _, cx| {
                        hero.turn.presented.menu = None;
                        hero.sync_presented(cx);
                    }),
                )
                .child(
                    gpui::deferred(
                        gpui::anchored()
                            .position(menu.point)
                            .when(!context, |seat| seat.anchor(gpui::Corner::TopRight))
                            .snap_to_window_with_margin(px(if context { 8.0 } else { 12.0 }))
                            .child(
                                super::menu::surface(cx)
                                    .when(context, |card| card.rounded(px(radius::MD)))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .children(rows),
                            ),
                    )
                    .with_priority(3),
                )
                .into_any_element(),
        )
    }
}

/// Hands `data` to the browser as a file download named `name`.
fn browser_download(name: &str, data: &[u8]) -> Result<(), String> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(data));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/octet-stream");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
        .map_err(|error| format!("{error:?}"))?;
    save_blob(name, &blob)
}

/// Hands `blob` to the browser as a file download named `name`.
pub(super) fn save_blob(name: &str, blob: &web_sys::Blob) -> Result<(), String> {
    use wasm_bindgen::JsCast;
    let js_error = |error: wasm_bindgen::JsValue| format!("{error:?}");
    let url = web_sys::Url::create_object_url_with_blob(blob).map_err(js_error)?;
    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("browser document is unavailable")?;
    let anchor = document
        .create_element("a")
        .map_err(js_error)?
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|_| "anchor element is unavailable".to_owned())?;
    anchor.set_href(&url);
    anchor.set_download(name);
    anchor.click();
    web_sys::Url::revoke_object_url(&url).map_err(js_error)
}
