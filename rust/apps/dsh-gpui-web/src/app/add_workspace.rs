//! Add workspace through the shared directory-picker dialog.
//!
//! Add workspace first asks the Host for the native folder chooser; when the
//! Host serves the browse picker instead, the dialog asks for listings with `directoryPicker/list`, creates folders
//! with `directoryPicker/createDirectory`, and Open registers the chosen
//! folder with `workspace/create` and selects it for the next session.

use dsh_client_ui_directory_picker_browse::units::u145b::{
    Creation, DirectoryDialog, Entry, Listing, Request, Selection, failure_text,
};
use dsh_ui_prelude::locale::{Catalog, ns};
use dsh_ui_prelude::{ActiveTheme as _, Localize as _, icon};
use gpui::{
    AnyElement, Context, Entity, FocusHandle, FontWeight, KeyDownEvent, MouseButton, SharedString, Window, div,
    prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

thread_local! {
    /// A folder is being chosen or adopted, so a plugin's is refused meanwhile.
    static ADDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[derive(Deserialize)]
struct WireEntry {
    name: String,
    path: String,
    #[serde(default)]
    hidden: bool,
}

#[derive(Deserialize)]
struct WireListing {
    path: String,
    home: String,
    #[serde(default)]
    crumbs: Vec<WireEntry>,
    #[serde(default)]
    entries: Vec<WireEntry>,
    #[serde(default)]
    truncated: bool,
}

/// Why a chosen folder could not become a workspace.
pub(super) struct FolderError {
    message: SharedString,
    /// The folder came from the system's chooser, which can be opened again.
    retry: bool,
    focus: FocusHandle,
    back: Option<FocusHandle>,
}

fn entry(wire: WireEntry) -> Entry {
    Entry {
        name: wire.name,
        path: wire.path,
        hidden: wire.hidden,
    }
}

pub(super) async fn pick_native_directory() -> Result<Option<String>, transport::UnaryFailure> {
    transport::unary_result("directoryPicker/pick", json!({})).await
}

pub(super) fn adding_workspace() -> bool {
    ADDING.get()
}

/// `workspace/create` result: the registered workspace under `workspace`.
#[derive(Deserialize)]
struct CreatedWorkspace {
    workspace: CreatedWorkspaceView,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreatedWorkspaceView {
    workspace_id: String,
}

impl Hero {
    pub(super) fn directory_dialog(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<DirectoryDialog> {
        let dialog = Self::browse_directory_dialog(window, cx);
        cx.subscribe_in(
            &dialog,
            window,
            |hero, dialog, selection: &Selection, window, cx| match selection {
                Selection::Cancel => {
                    hero.adding_workspace = false;
                    cx.notify();
                }
                Selection::Open(path) => {
                    hero.create_workspace(path.clone(), dialog.clone(), false, false, window, cx)
                }
            },
        )
        .detach();
        dialog
    }

    /// A browse picker with directory listings and creation; its caller owns the selection.
    pub(super) fn browse_directory_dialog(window: &mut Window, cx: &mut Context<Self>) -> Entity<DirectoryDialog> {
        let locale = cx.global::<Catalog>().locale();
        let dialog = cx.new(|cx| DirectoryDialog::new(locale, cx));
        cx.subscribe_in(&dialog, window, |hero, dialog, request: &Request, window, cx| {
            hero.list_directory_for_picker(dialog.clone(), request.ticket, request.path.clone(), window, cx);
        })
        .detach();
        cx.subscribe_in(
            &dialog,
            window,
            |hero, dialog, creation: &Creation, window, cx| {
                hero.create_directory(creation, dialog.clone(), window, cx);
            },
        )
        .detach();
        dialog
    }

    /// Oracle `ui-directory-picker-native`: ask the Host for the OS folder
    /// chooser (Finder on macOS); a Host composed with the browse picker
    /// answers `directory-picker/unavailable`, which opens the in-page dialog.
    pub(super) fn open_add_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace_dialog.is_some() {
            return;
        }
        ADDING.set(true);
        cx.spawn_in(window, async move |owner, cx| {
            let picked = pick_native_directory().await.map_err(|error| error.message("directoryPicker/pick"));
            ADDING.set(false);
            let _ = owner.update_in(cx, |hero, window, cx| match picked {
                Ok(Some(path)) => {
                    let dialog = hero.directory.clone();
                    hero.create_workspace(path, dialog, true, false, window, cx);
                }
                Ok(None) => {}
                Err(error) => {
                    if !error.contains("unavailable") && !error.contains("capability") {
                        log::warn!("directoryPicker/pick: {error}");
                    }
                    hero.adding_workspace = true;
                    hero.directory
                        .update(cx, |dialog, cx| dialog.show(window, cx));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The folder a plugin's button beside "Add workspace" names. Its button
    /// hears whether it became a workspace.
    pub(super) fn add_workspace_for_plugins(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.adding_workspace || ADDING.get() || self.workspace_dialog.is_some() {
            super::plugin_bridge::workspace_added(false);
            return;
        }
        let dialog = self.directory.clone();
        self.create_workspace(path, dialog, false, true, window, cx);
    }

    fn list_directory_for_picker(
        &mut self,
        dialog: Entity<DirectoryDialog>,
        ticket: dsh_client_ui_directory_picker_browse::units::u145b::Ticket,
        path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |_, cx| {
            let result =
                transport::unary::<WireListing>("directoryPicker/list", json!({ "path": path }))
                    .await
                    .map(|wire| Listing {
                        path: wire.path,
                        home: wire.home,
                        crumbs: wire.crumbs.into_iter().map(entry).collect(),
                        entries: wire.entries.into_iter().map(entry).collect(),
                        truncated: wire.truncated,
                    })
                    .map_err(|error| {
                        // The oracle shows the Host's message without the RPC method prefix.
                        let message = error
                            .strip_prefix("directoryPicker/list: ")
                            .unwrap_or(&error)
                            .to_owned();
                        failure_text(&Value::String(message))
                    });
            let _ = dialog.update(cx, |dialog, cx| dialog.settle(ticket, result, cx));
        })
        .detach();
    }

    fn create_directory(
        &mut self,
        creation: &Creation,
        dialog: Entity<DirectoryDialog>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ticket = creation.ticket;
        let args = json!({ "path": creation.parent, "name": creation.name });
        cx.spawn_in(window, async move |_, cx| {
            let result = transport::unary::<String>("directoryPicker/createDirectory", args)
                .await
                .map_err(|error| {
                    let message = error
                        .strip_prefix("directoryPicker/createDirectory: ")
                        .unwrap_or(&error)
                        .to_owned();
                    failure_text(&Value::String(message))
                });
            let _ = dialog.update(cx, |dialog, cx| dialog.settle_created(ticket, result, cx));
        })
        .detach();
    }

    fn create_workspace(
        &mut self,
        path: String,
        dialog: Entity<DirectoryDialog>,
        chooser: bool,
        for_plugin: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        ADDING.set(true);
        dialog.update(cx, |dialog, cx| dialog.set_busy(true, cx));
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<CreatedWorkspace>(
                "workspace/create",
                json!({ "request": { "path": path } }),
            )
            .await;
            ADDING.set(false);
            if for_plugin {
                super::plugin_bridge::workspace_added(result.is_ok());
            }
            let _ = owner.update_in(cx, |hero, window, cx| {
                dialog.update(cx, |dialog, cx| dialog.set_busy(false, cx));
                match result {
                    Ok(created) => {
                        hero.selected_workspace = Some(created.workspace.workspace_id);
                        hero.adding_workspace = false;
                        dialog.update(cx, |dialog, cx| dialog.dismiss(window, cx));
                        hero.open_session(None, window, cx);
                        hero.sync_composer(window, cx);
                    }
                    Err(error) => {
                        log::warn!("workspace/create: {error}");
                        let message = error.strip_prefix("workspace/create: ").unwrap_or(&error);
                        hero.refuse_folder(message.to_owned().into(), chooser, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refuse_folder(&mut self, message: SharedString, retry: bool, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        let back = window.focused(cx);
        window.focus(&focus);
        self.folder_error = Some(FolderError { message, retry, focus, back });
        cx.notify();
    }

    fn close_folder_error(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(error) = self.folder_error.take() {
            match error.back {
                Some(back) => window.focus(&back),
                None => window.blur(),
            }
        }
        cx.notify();
    }

    fn choose_folder_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_folder_error(window, cx);
        self.open_add_workspace(window, cx);
    }

    pub(super) fn folder_error_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let error = self.folder_error.as_ref()?;
        let p = cx.theme().palette;
        let retry = error.retry;
        let button = |id: &'static str, label: SharedString, primary: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(36.0))
                .px(px(14.0))
                .rounded(px(12.0))
                .border_1()
                .cursor_pointer()
                .text_size(px(14.0))
                .map(|button| {
                    if primary {
                        button
                            .border_color(p.alias_label_primary)
                            .bg(p.alias_label_primary)
                            .text_color(p.alias_bg_base)
                    } else {
                        button
                            .border_color(p.alias_border_l3)
                            .text_color(p.alias_label_primary)
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    }
                })
                .child(label)
        };
        let card = div()
            .id("folder-error")
            .track_focus(&error.focus)
            .flex()
            .flex_col()
            .w(px(380.0))
            .max_w_full()
            .px(px(24.0))
            .pt(px(22.0))
            .pb(px(24.0))
            .rounded(px(28.0))
            .bg(p.alias_bg_layer_2)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(move |hero, event: &KeyDownEvent, window, cx| {
                // Enter is the dialog's main button.
                match event.keystroke.key.as_str() {
                    "enter" if retry => hero.choose_folder_again(window, cx),
                    "enter" | "escape" => hero.close_folder_error(window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pb(px(12.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .line_height(px(24.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_primary)
                            .child(cx.t(ns::WORKSPACE, "folderError.title")),
                    )
                    .child(
                        div()
                            .id("folder-error-close")
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(28.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .on_click(cx.listener(|hero, _, window, cx| hero.close_folder_error(window, cx)))
                            .child(icon("close-outline").size(16.0).color(p.alias_label_secondary)),
                    ),
            )
            .child(
                // A long path wraps, and a very long message scrolls.
                div()
                    .id("folder-error-message")
                    .max_h(px(240.0))
                    .overflow_y_scroll()
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .text_color(p.alias_label_primary)
                    .child(error.message.clone()),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .mt(px(40.0))
                    .child(
                        button("folder-error-cancel", cx.t(ns::COMMON, "cancel"), false)
                            .on_click(cx.listener(|hero, _, window, cx| hero.close_folder_error(window, cx))),
                    )
                    .when(retry, |row| {
                        row.child(
                            button("folder-error-retry", cx.t(ns::WORKSPACE, "folderError.retry"), true)
                                .on_click(cx.listener(|hero, _, window, cx| hero.choose_folder_again(window, cx))),
                        )
                    }),
            );
        Some(
            gpui::deferred(
                super::motion::mask("folder-error-mask", div()
                    .id("folder-error-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(p.alias_bg_mask_1)
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, _, window, cx| hero.close_folder_error(window, cx)),
                    )
                    .child(super::motion::dialog("folder-error", card))),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }

    /// The picker over the oracle modal mask.
    pub(super) fn add_workspace_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.adding_workspace {
            return None;
        }
        let dialog = self.directory.clone();
        Some(
            gpui::deferred(
                super::motion::mask("add-workspace-mask", div()
                    .id("add-workspace-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(cx.theme().palette.alias_bg_mask_1)
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, _, window, cx| {
                            hero.adding_workspace = false;
                            hero.directory
                                .update(cx, |dialog, cx| dialog.dismiss(window, cx));
                            cx.notify();
                        }),
                    )
                    .child(super::motion::dialog(
                        "add-workspace",
                        div()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(dialog),
                    ))),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn a_refused_folder_says_why_until_it_is_closed(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(gpui::size(px(1280.0), px(860.0)));
        cx.update(|window, cx| {
            hero.update(cx, |hero, cx| hero.refuse_folder("not a folder".into(), true, window, cx))
        });
        cx.run_until_parked();
        assert!(hero.read_with(cx, |hero, _| hero.folder_error.is_some() && hero.overlay_open()));
        cx.simulate_keystrokes("escape");
        assert!(hero.read_with(cx, |hero, _| hero.folder_error.is_none()));
    }
}
