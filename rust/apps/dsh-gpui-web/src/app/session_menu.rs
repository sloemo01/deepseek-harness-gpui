//! Sidebar session row actions: pin, archive, read state, rename, and the
//! row `…` menu.
//!
//! Pin and archive go through the Host workspace RPCs; the workspace feed
//! then republishes `pinnedSessionIds` / `archivedSessionIds`, which the
//! sidebar tree reads. Read state follows `sessionStatus/follow`; viewing a
//! session acknowledges its completed turns. The menu mirrors the oracle
//! order: Pin, Rename, Mark as unread, Fork, Copy Session ID, then Archive.

use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::{ActiveTheme, Locale, Localize, icon, locale::ns};
use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, KeyDownEvent, MouseButton, SharedString,
    Subscription, Window, div, prelude::*, px, rgba,
};
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use super::sessions::ReadState;

use super::Hero;
use crate::transport;

async fn copy_session_id(session: &str) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let navigator = window.navigator();
    if let Some(clipboard) = js_sys::Reflect::get(navigator.as_ref(), &"clipboard".into())
        .ok()
        .and_then(|value| value.dyn_into::<web_sys::Clipboard>().ok())
        && JsFuture::from(clipboard.write_text(session)).await.is_ok()
    {
        return true;
    }

    let Some(document) = window.document() else {
        return false;
    };
    let Some(body) = document.body() else {
        return false;
    };
    let Some(textarea) = document
        .create_element("textarea")
        .ok()
        .and_then(|element| element.dyn_into::<web_sys::HtmlTextAreaElement>().ok())
    else {
        return false;
    };
    textarea.set_value(session);
    textarea.set_read_only(true);
    let style = textarea.style();
    let _ = style.set_property("position", "fixed");
    let _ = style.set_property("left", "-9999px");
    let focused = document
        .active_element()
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    if body.append_child(&textarea).is_err() {
        return false;
    }
    textarea.select();
    let copied = js_sys::Reflect::get(document.as_ref(), &"execCommand".into())
        .ok()
        .and_then(|value| value.dyn_into::<js_sys::Function>().ok())
        .and_then(|exec| exec.call1(document.as_ref(), &"copy".into()).ok())
        .and_then(|result| result.as_bool())
        .unwrap_or(false);
    textarea.remove();
    if let Some(focused) = focused {
        let _ = focused.focus();
    }
    copied
}

/// `workspace` `menu.unarchiveSession`, copied from the oracle dictionary
/// because the shared client catalog predates the key.
const UNARCHIVE_SESSION: &[(Locale, &str)] = &[
    (Locale::Zh, "取消归档"),
    (Locale::En, "Unarchive session"),
    (Locale::Ja, "セッションのアーカイブを解除"),
    (Locale::Es, "Desarchivar sesión"),
    (Locale::Fr, "Session de désarchivage"),
    (Locale::De, "Sitzung dearchivieren"),
    (Locale::Ru, "Разархивировать сеанс"),
    (Locale::Pt, "Desarquivar sessão"),
];

pub(super) fn unarchive_label(cx: &gpui::App) -> SharedString {
    let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
    let find = |locale| {
        UNARCHIVE_SESSION
            .iter()
            .find(|(l, _)| *l == locale)
            .map(|(_, t)| *t)
    };
    SharedString::from(
        find(locale)
            .or_else(|| find(Locale::En))
            .unwrap_or_default(),
    )
}

/// Oracle session menu width.
const MENU_WIDTH: f32 = 147.0;

/// What the open sidebar dialog acts on.
#[derive(Clone)]
pub(super) enum DialogTarget {
    RenameSession(SharedString),
    RenameWorkspace(SharedString),
    DeleteWorkspace {
        id: SharedString,
        name: SharedString,
    },
}

/// Open sidebar dialog: rename (with its field) or delete confirmation.
pub(super) struct RenameDialog {
    target: DialogTarget,
    input: Option<Entity<ComposerInput>>,
    /// Field text when the dialog opened; Rename stays disabled until it changes.
    initial: String,
    _submit: Option<Subscription>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum ReadFrame {
    Baseline {
        items: Vec<ReadState>,
    },
    Changed {
        state: ReadState,
    },
    #[serde(other)]
    Other,
}

#[derive(Clone, Copy)]
enum MenuAction {
    Pin(bool),
    Rename,
    MarkUnread(bool),
    Fork,
    CopyId,
    Archive,
}

impl Hero {
    pub(super) fn set_pinned(
        &mut self,
        session: String,
        pinned: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let method = if pinned {
            "workspace/pinSession"
        } else {
            "workspace/unpinSession"
        };
        self.workspace_session_call(method, session, window, cx);
    }

    pub(super) fn archive_session(
        &mut self,
        session: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.session.as_deref() == Some(session.as_str()) {
            self.open_session(None, window, cx);
        }
        self.workspace_session_call("workspace/archiveSession", session.clone(), window, cx);
        self.show_archive_toast(session.into(), window, cx);
    }

    pub(super) fn unarchive_session(
        &mut self,
        session: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace_session_call("workspace/unarchiveSession", session, window, cx);
    }

    /// The workspace feed publishes the resulting pinned/archived sets.
    fn workspace_session_call(
        &mut self,
        method: &'static str,
        session: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |_, _| {
            if let Err(error) =
                transport::call(method, json!({ "request": { "sessionId": session } })).await
            {
                log::warn!("{method}: {error}");
            }
        })
        .detach();
    }

    /// Apply one `sessionStatus/follow` frame and acknowledge the open session.
    pub(super) fn update_reads(
        &mut self,
        value: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match serde_json::from_value::<ReadFrame>(value) {
            Ok(ReadFrame::Baseline { items }) => {
                self.sessions.reads = items
                    .into_iter()
                    .map(|item| (item.session_id.clone(), item))
                    .collect();
            }
            Ok(ReadFrame::Changed { state }) => {
                if self.turn.session.as_deref() != Some(state.session_id.as_str())
                    && self
                        .sessions
                        .reads
                        .get(&state.session_id)
                        .map_or(0, |old| old.completed_turn)
                        != state.completed_turn
                {
                    self.refresh_sessions(window, cx);
                }
                self.sessions.reads.insert(state.session_id.clone(), state);
            }
            Ok(ReadFrame::Other) => return,
            Err(error) => {
                log::warn!("sessionStatus/follow: {error}");
                return;
            }
        }
        self.acknowledge_open_session(window, cx);
        self.publish_sessions(window, cx);
    }

    /// Viewing a session reads its completed turns, keeping a manual mark.
    pub(super) fn acknowledge_open_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.turn.session.clone() else {
            return;
        };
        let Some(read) = self.sessions.reads.get(&id) else {
            return;
        };
        if read.completed_turn > read.read_turn {
            let through = read.completed_turn;
            self.send_read_action(
                id,
                json!({ "type": "acknowledge", "throughTurn": through }),
                window,
                cx,
            );
        }
    }

    pub(super) fn mark_unread(
        &mut self,
        session: String,
        unread: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let through = self
            .sessions
            .reads
            .get(&session)
            .map_or(0, |read| read.completed_turn);
        let action = if unread {
            json!({ "type": "unread" })
        } else {
            json!({ "type": "read", "throughTurn": through })
        };
        self.send_read_action(session, action, window, cx);
    }

    fn send_read_action(
        &mut self,
        session: String,
        action: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |_, _| {
            if let Err(error) = transport::call(
                "sessionStatus/mark",
                json!({ "sessionId": session, "action": action }),
            )
            .await
            {
                log::warn!("sessionStatus/mark: {error}");
            }
        })
        .detach();
    }

    pub(super) fn open_rename(
        &mut self,
        session: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = self
            .sessions
            .title_of(&session)
            .map(|title| title.to_string())
            .unwrap_or_default();
        self.open_dialog(
            DialogTarget::RenameSession(session.into()),
            Some(title),
            window,
            cx,
        );
    }

    pub(super) fn open_dialog(
        &mut self,
        target: DialogTarget,
        initial: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let initial_text = initial.clone().unwrap_or_default();
        let (input, submit) = match initial {
            Some(text) => {
                let input = cx.new(|cx| {
                    let mut draft = Draft::new(&text);
                    draft.select_all();
                    let mut input = ComposerInput::new(draft, "", cx);
                    input.set_can_submit(|draft| !draft.text().trim().is_empty());
                    input
                });
                let submit = cx.subscribe_in(&input, window, |hero, _, event, window, cx| {
                    if let ComposerInputEvent::Submit { .. } = event {
                        hero.confirm_rename(window, cx);
                    }
                });
                window.focus(&input.read(cx).focus_handle(cx));
                (Some(input), Some(submit))
            }
            None => (None, None),
        };
        self.sessions.rename = Some(RenameDialog {
            target,
            input,
            initial: initial_text,
            _submit: submit,
        });
        cx.notify();
    }

    fn close_rename(&mut self, cx: &mut Context<Self>) {
        self.sessions.rename = None;
        cx.notify();
    }

    fn confirm_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let unchanged = self.sessions.rename.as_ref().is_some_and(|dialog| {
            dialog.input.as_ref().is_some_and(|input| {
                input.read(cx).draft().text().trim() == dialog.initial.trim()
            })
        });
        if unchanged {
            return;
        }
        let Some(dialog) = self.sessions.rename.take() else {
            return;
        };
        let text = dialog
            .input
            .as_ref()
            .map(|input| input.read(cx).draft().text().trim().to_owned())
            .unwrap_or_default();
        let (method, args) = match &dialog.target {
            DialogTarget::RenameSession(id) => (
                "session/rename",
                json!({ "request": { "sessionId": id.as_ref(), "title": text } }),
            ),
            DialogTarget::RenameWorkspace(id) => (
                "workspace/rename",
                json!({ "request": { "workspaceId": id.as_ref(), "title": text } }),
            ),
            DialogTarget::DeleteWorkspace { id, .. } => (
                "workspace/delete",
                json!({ "request": { "workspaceId": id.as_ref() } }),
            ),
        };
        if dialog.input.is_some() && text.is_empty() {
            self.sessions.rename = Some(dialog);
            return;
        }
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::call(method, args).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if let Err(error) = result {
                    log::warn!("{method}: {error}");
                }
                hero.refresh_sessions(window, cx);
            });
        })
        .detach();
    }

    /// Oracle sidebar dialog: 380px card, 28px radius.
    pub(super) fn rename_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.sessions.rename.as_ref()?;
        let p = cx.theme().palette;
        let (title_key, confirm_key) = match &dialog.target {
            DialogTarget::RenameSession(_) => ("rename.session.title", (ns::WORKSPACE, "rename")),
            DialogTarget::RenameWorkspace(_) => {
                ("rename.workspace.title", (ns::WORKSPACE, "rename"))
            }
            DialogTarget::DeleteWorkspace { .. } => {
                ("delete.workspace", (ns::WORKSPACE, "delete.workspace"))
            }
        };
        let body = match &dialog.target {
            DialogTarget::DeleteWorkspace { name, .. } => div()
                .text_size(px(14.0))
                .line_height(px(22.0))
                .text_color(p.alias_label_primary)
                .child(cx.t(ns::WORKSPACE, "delete.desc").replace("{name}", name))
                .into_any_element(),
            _ => div()
                .flex()
                .items_center()
                .h(px(44.0))
                .px(px(14.0))
                .rounded(px(16.0))
                .border_1()
                .border_color(p.alias_border_l3)
                .text_size(px(14.0))
                .text_color(p.alias_label_primary)
                .child(div().flex_1().min_w_0().children(dialog.input.clone()))
                .into_any_element(),
        };
        let danger_confirm = matches!(dialog.target, DialogTarget::DeleteWorkspace { .. });
        let unchanged = dialog.input.as_ref().is_some_and(|input| {
            let text = input.read(cx).draft().text();
            text.trim().is_empty() || text.trim() == dialog.initial.trim()
        });
        let button = |id: &'static str, label: SharedString, primary: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(36.0))
                .px(px(14.0))
                .rounded(px(12.0))
                .cursor_pointer()
                .text_size(px(14.0))
                .when(primary && !danger_confirm, |button| {
                    button
                        .bg(p.alias_label_primary)
                        .text_color(p.alias_bg_base)
                        .when(unchanged, |button| button.opacity(0.3).cursor_default())
                })
                .when(!primary || danger_confirm, |button| {
                    button
                        .border_1()
                        .border_color(p.alias_border_l3)
                        .text_color(if primary {
                            p.alias_state_error_primary
                        } else {
                            p.alias_label_primary
                        })
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                })
                .child(label)
        };
        let card = div()
            .id("rename-dialog")
            .flex()
            .flex_col()
            .w(px(380.0))
            .p(px(24.0))
            .gap(px(20.0))
            .rounded(px(28.0))
            .bg(p.alias_bg_layer_2)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|hero, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    hero.close_rename(cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .line_height(px(24.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_primary)
                            .child(cx.t(ns::WORKSPACE, title_key)),
                    )
                    .child(
                        div()
                            .id("rename-close")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .on_click(cx.listener(|hero, _, _, cx| hero.close_rename(cx)))
                            .child(
                                icon("close-outline")
                                    .size(16.0)
                                    .color(p.alias_label_secondary),
                            ),
                    ),
            )
            .child(body)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        button("rename-cancel", cx.t(ns::COMMON, "cancel"), false)
                            .on_click(cx.listener(|hero, _, _, cx| hero.close_rename(cx))),
                    )
                    .child(
                        button("rename-confirm", cx.t(confirm_key.0, confirm_key.1), true)
                            .when(!unchanged, |button| {
                                button.on_click(cx.listener(|hero, _, window, cx| {
                                    hero.confirm_rename(window, cx)
                                }))
                            }),
                    ),
            );
        Some(
            gpui::deferred(
                div()
                    .id("rename-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(0x0000003d))
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, _, _, cx| hero.close_rename(cx)),
                    )
                    .child(super::motion::modal_enter("rename-motion", card)),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn run_menu_action(
        &mut self,
        session: SharedString,
        action: MenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sessions.menu = None;
        let session = session.to_string();
        match action {
            MenuAction::Pin(pinned) => self.set_pinned(session, pinned, window, cx),
            MenuAction::Rename => self.open_rename(session, window, cx),
            MenuAction::MarkUnread(unread) => self.mark_unread(session, unread, window, cx),
            MenuAction::Fork => self.fork_session_id(session, None, window, cx),
            MenuAction::CopyId => cx
                .spawn_in(window, async move |owner, cx| {
                    let copied = copy_session_id(&session).await;
                    let _ = owner.update_in(cx, |hero, window, cx| {
                        if copied {
                            let label = cx.t(ns::WORKSPACE, "toast.sessionIdCopied");
                            hero.show_success_toast(label, window, cx);
                        } else {
                            let label = cx.t(ns::WORKSPACE, "toast.sessionIdCopyFailed");
                            hero.show_warning_toast(label, window, cx);
                        }
                    });
                })
                .detach(),
            MenuAction::Archive => {
                if self.sessions.archived.contains(&session) {
                    self.unarchive_session(session, window, cx);
                } else {
                    self.archive_session(session, window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Workspace group menu: Rename, Show in folder, then Delete workspace.
    pub(super) fn workspace_row_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (workspace, position) = self.sessions.workspace_menu.clone()?;
        let row = self
            .workspaces
            .iter()
            .find(|row| row.workspace_id == workspace.as_ref())?;
        let localized_default = cx.t(ns::COMMON, "workspace.defaultName");
        let name: SharedString = row.display_title(&localized_default).into();
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let item =
            |key: &'static str,
             glyph: &'static str,
             label: SharedString,
             danger: bool,
             run: std::rc::Rc<dyn Fn(&mut Hero, &mut Window, &mut Context<Hero>)>| {
                let owner = owner.clone();
                div()
                    .id(key)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(34.0))
                    .px(px(8.0))
                    .rounded(px(8.0))
                    .when(key == "workspace-menu-reveal", |item| item.opacity(0.4))
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .text_color(if danger {
                        p.alias_state_error_primary
                    } else {
                        p.alias_label_primary
                    })
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(move |_, window, cx| {
                        let run = run.clone();
                        let _ = owner.update(cx, |hero, cx| {
                            hero.sessions.workspace_menu = None;
                            run(hero, window, cx);
                            cx.notify();
                        });
                    })
                    .child(icon(glyph).size(14.0).color(if danger {
                        p.alias_state_error_primary
                    } else {
                        p.alias_label_secondary
                    }))
                    .child(label)
            };
        let rename_id = workspace.clone();
        let rename_title = row.title.clone();
        let delete_id = workspace.clone();
        let delete_name = name.clone();
        let menu = div()
            .flex()
            .flex_col()
            .w(px(155.0))
            .p(px(4.0))
            .rounded(px(12.0))
            .bg(super::more_menu::flattened_menu_fill(&p))
            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(item(
                "workspace-menu-rename",
                "edit-outline",
                cx.t(ns::WORKSPACE, "rename"),
                false,
                std::rc::Rc::new(move |hero, window, cx| {
                    hero.open_dialog(
                        DialogTarget::RenameWorkspace(rename_id.clone()),
                        Some(rename_title.clone()),
                        window,
                        cx,
                    )
                }),
            ))
            .child(item(
                "workspace-menu-reveal",
                "folder-open-outline",
                cx.t("open-in-app", "menu.reveal"),
                false,
                // The browser cannot open a file manager; TS shows this item disabled.
                std::rc::Rc::new(|_, _, _| {}),
            ))
            .child(
                div()
                    .my(px(2.0))
                    .mx(px(8.0))
                    .h(px(1.0))
                    .bg(p.alias_border_l2),
            )
            .child(item(
                "workspace-menu-delete",
                "trash-outline",
                cx.t(ns::WORKSPACE, "delete.workspace"),
                true,
                std::rc::Rc::new(move |hero, window, cx| {
                    hero.open_dialog(
                        DialogTarget::DeleteWorkspace {
                            id: delete_id.clone(),
                            name: delete_name.clone(),
                        },
                        None,
                        window,
                        cx,
                    )
                }),
            ));
        let dismiss = cx.weak_entity();
        Some(
            gpui::deferred(
                div()
                    .id("workspace-menu-scrim")
                    .absolute()
                    .inset_0()
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        let _ = dismiss.update(cx, |hero, cx| {
                            hero.sessions.workspace_menu = None;
                            cx.notify();
                        });
                    })
                    .child(
                        gpui::anchored()
                            .position(gpui::point(position.x - px(12.0), position.y + px(16.0)))
                            .snap_to_window_with_margin(px(8.0))
                            .child(super::motion::menu_enter("session-menu-motion", menu)),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// The open row menu, anchored below its `…` button.
    pub(super) fn session_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (session, position) = self.sessions.menu.clone()?;
        let p = cx.theme().palette;
        let pinned = self.sessions.pinned.contains(session.as_ref());
        let archived = self.sessions.archived.contains(session.as_ref());
        let unread = self
            .sessions
            .reads
            .get(session.as_ref())
            .is_some_and(ReadState::unread);
        let owner = cx.weak_entity();
        let item =
            |key: &'static str, glyph: &'static str, label: SharedString, action: MenuAction| {
                let owner = owner.clone();
                let session = session.clone();
                div()
                    .id(key)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(34.0))
                    .px(px(8.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .text_size(px(13.0))
                    .text_color(p.alias_label_primary)
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(move |_, window, cx| {
                        let session = session.clone();
                        let _ = owner.update(cx, |hero, cx| {
                            hero.run_menu_action(session, action, window, cx)
                        });
                    })
                    .child(icon(glyph).size(14.0).color(p.alias_label_secondary))
                    .child(label)
            };
        let separator = || {
            div()
                .my(px(2.0))
                .mx(px(8.0))
                .h(px(1.0))
                .bg(p.alias_border_l2)
        };
        let menu = div()
            .flex()
            .flex_col()
            .w(px(MENU_WIDTH))
            .p(px(4.0))
            .rounded(px(12.0))
            .bg(super::more_menu::flattened_menu_fill(&p))
            .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(item(
                "session-menu-pin",
                if pinned { "pin-fill" } else { "pin-outline" },
                cx.t(
                    ns::WORKSPACE,
                    if pinned {
                        "menu.unpinSession"
                    } else {
                        "menu.pinSession"
                    },
                ),
                MenuAction::Pin(!pinned),
            ))
            .child(item(
                "session-menu-rename",
                "edit-outline",
                cx.t(ns::WORKSPACE, "rename"),
                MenuAction::Rename,
            ))
            .child(item(
                "session-menu-read",
                if unread {
                    "mail-read-outline"
                } else {
                    "mail-unread-outline"
                },
                cx.t(
                    ns::WORKSPACE,
                    if unread {
                        "menu.markRead"
                    } else {
                        "menu.markUnread"
                    },
                ),
                MenuAction::MarkUnread(!unread),
            ))
            .child(item(
                "session-menu-fork",
                "branch-outline",
                cx.t(ns::WORKSPACE, "menu.fork"),
                MenuAction::Fork,
            ))
            .child(separator())
            .child(item(
                "session-menu-copy",
                "copy-outline",
                cx.t(ns::WORKSPACE, "menu.sessionId"),
                MenuAction::CopyId,
            ))
            .child(separator())
            .child(item(
                "session-menu-archive",
                if archived {
                    "unarchive-outline"
                } else {
                    "archive-outline"
                },
                if archived {
                    unarchive_label(cx)
                } else {
                    cx.t(ns::WORKSPACE, "menu.archiveSession")
                },
                MenuAction::Archive,
            ));
        let dismiss = cx.weak_entity();
        Some(
            gpui::deferred(
                div()
                    .id("session-menu-scrim")
                    .absolute()
                    .inset_0()
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        let _ = dismiss.update(cx, |hero, cx| {
                            hero.sessions.menu = None;
                            cx.notify();
                        });
                    })
                    .child(
                        gpui::anchored()
                            .position(gpui::point(position.x - px(12.0), position.y + px(16.0)))
                            .snap_to_window_with_margin(px(8.0))
                            .child(super::motion::menu_enter("workspace-menu-motion", menu)),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
