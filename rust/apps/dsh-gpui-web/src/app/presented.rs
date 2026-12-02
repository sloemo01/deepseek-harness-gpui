//! Native file actions of presented files: the serving-desktop status line,
//! per-card Open and Reveal, and the file context menu. Ported from the
//! oracle's `PresentedOpenController`, `FileRouteAction` and
//! `OpenTargetButton`; the Host side is `/api/present.host` and
//! `/api/present.open`.

use std::collections::HashMap;
use std::sync::Arc;

use dsh_ui_prelude::{ActiveTheme, Localize, icons::icon, metrics::radius};
use gpui::{
    AnyElement, Context, IntoElement, MouseButton, ParentElement, Pixels, Point, SharedString,
    Styled, Window, div, prelude::*, px,
};
use serde_json::Value;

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

impl PresentedUi {
    pub(super) fn view(&self, url: String) -> FileView {
        FileView {
            phase: self.phase.get(&url).copied(),
            apps: self.apps.get(&url).cloned(),
            url,
        }
    }
}

fn parse_apps(body: &str) -> Option<Vec<App>> {
    let list: Value = serde_json::from_str(body).ok()?;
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
            })
        })
        .collect()
}

impl Hero {
    fn sync_presented(&mut self, cx: &mut Context<Self>) {
        self.turn.sync_lines();
        cx.notify();
    }

    /// Read the serving-desktop metadata once; a retry re-reads after a failure.
    pub(super) fn load_present_host(&mut self, window: &Window, cx: &mut Context<Self>) {
        if matches!(
            self.turn.presented.host,
            HostState::Loading | HostState::Ready { .. }
        ) {
            return;
        }
        self.turn.presented.host = HostState::Loading;
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::http("GET", "/api/present.host").await;
            let _ = owner.update_in(cx, |hero, window, cx| {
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
                    hero.load_all_apps(window, cx);
                }
                hero.sync_presented(cx);
            });
        })
        .detach();
    }

    /// Retry after a failed metadata read.
    pub(super) fn retry_present_host(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.turn.presented.host = HostState::Unknown;
        self.load_present_host(window, cx);
        self.sync_presented(cx);
    }

    fn load_all_apps(&mut self, window: &Window, cx: &mut Context<Self>) {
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
            self.load_apps(url, window, cx);
        }
    }

    /// Query the registered handlers of one file; unavailable routes leave
    /// reveal as the fallback.
    pub(super) fn load_apps(&mut self, url: String, window: &Window, cx: &mut Context<Self>) {
        if matches!(self.turn.presented.apps.get(&url), Some(Apps::Loading)) {
            return;
        }
        self.turn.presented.apps.insert(url.clone(), Apps::Loading);
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::http("GET", &url).await;
            let _ = owner.update_in(cx, |hero, _, cx| {
                let apps = match result {
                    Ok((200, body)) => parse_apps(&body).map_or(Apps::Failed, Apps::Loaded),
                    _ => Apps::Failed,
                };
                hero.turn.presented.apps.insert(url, apps);
                hero.sync_presented(cx);
            });
        })
        .detach();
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

    /// Open the split button's menu, refreshing the handler list first.
    pub(super) fn open_present_menu(
        &mut self,
        menu: MenuState,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.presented.menu.as_ref() == Some(&menu) {
            self.turn.presented.menu = None;
        } else {
            if !menu.context {
                self.load_apps(menu.url.clone(), window, cx);
            }
            self.turn.presented.menu = Some(menu);
        }
        self.sync_presented(cx);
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
            #[derive(serde::Deserialize)]
            struct Bytes {
                data: Vec<u8>,
            }
            let result = transport::unary::<Bytes>(
                "workspaceFiles/readBytes",
                serde_json::json!({"workspaceFileScopeId": session, "path": path, "options": {}}),
            )
            .await;
            let name = path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("download")
                .to_owned();
            let outcome = result.and_then(|bytes| browser_download(&name, &bytes.data));
            let _ = this.update_in(cx, |hero, window, cx| match outcome {
                Ok(()) => hero.show_toast(cx.t("fileActions", "menu.downloadStarted"), window, cx),
                Err(error) => {
                    log::warn!("{error}");
                    hero.show_toast(cx.t("fileActions", "menu.saveFailed"), window, cx);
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
                .h(px(34.0))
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
                        .color(p.alias_label_secondary)
                        .into_any_element(),
                    Lead::App(image) => gpui::img(image)
                        .size(px(16.0))
                        .mx(px(-1.0))
                        .flex_none()
                        .into_any_element(),
                })
                .child(label)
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
                    Box::new(move |hero, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copied.clone()));
                        hero.turn.presented.menu = None;
                        hero.sync_presented(cx);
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
            rows.push(
                div()
                    .h(px(1.0))
                    .mx(px(8.0))
                    .my(px(4.0))
                    .bg(p.alias_border_l2)
                    .into_any_element(),
            );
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
        let anchor = if menu.context {
            menu.point
        } else {
            Point {
                x: menu.point.x,
                y: menu.point.y,
            }
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|hero, _, _, cx| {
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
                            .position(anchor)
                            .snap_to_window_with_margin(px(8.0))
                            .child(
                                super::menu::card(cx)
                                    .min_w(px(204.0))
                                    .rounded(px(radius::MD))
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
    use wasm_bindgen::JsCast;
    let js_error = |error: wasm_bindgen::JsValue| format!("{error:?}");
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(data));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/octet-stream");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
        .map_err(js_error)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js_error)?;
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
