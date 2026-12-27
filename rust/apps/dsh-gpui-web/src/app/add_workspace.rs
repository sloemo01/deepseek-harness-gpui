//! Add workspace through the shared directory-picker dialog.
//!
//! Add workspace first asks the Host for the native folder chooser; when the
//! Host serves the browse picker instead, the dialog asks for listings with `directoryPicker/list`, creates folders
//! with `directoryPicker/createDirectory`, and Open registers the chosen
//! folder with `workspace/create` and selects it for the next session.

use dsh_client_ui_directory_picker_browse::units::u145b::{
    Creation, DirectoryDialog, Entry, Listing, Request, Selection, failure_text,
};
use dsh_ui_prelude::ActiveTheme as _;
use dsh_ui_prelude::locale::Catalog;
use gpui::{AnyElement, Context, Entity, MouseButton, Window, div, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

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

fn entry(wire: WireEntry) -> Entry {
    Entry {
        name: wire.name,
        path: wire.path,
        hidden: wire.hidden,
    }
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
        let locale = cx.global::<Catalog>().locale();
        let dialog = cx.new(|cx| DirectoryDialog::new(locale, cx));
        cx.subscribe_in(&dialog, window, |hero, _, request: &Request, window, cx| {
            hero.list_directory_for_picker(request.ticket, request.path.clone(), window, cx);
        })
        .detach();
        cx.subscribe_in(
            &dialog,
            window,
            |hero, dialog, selection: &Selection, window, cx| match selection {
                Selection::Cancel => {
                    hero.adding_workspace = false;
                    cx.notify();
                }
                Selection::Open(path) => {
                    hero.create_workspace(path.clone(), dialog.clone(), window, cx)
                }
            },
        )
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
        cx.spawn_in(window, async move |owner, cx| {
            let picked =
                transport::unary_optional::<String>("directoryPicker/pick", json!({})).await;
            let _ = owner.update_in(cx, |hero, window, cx| match picked {
                Ok(Some(path)) => {
                    let dialog = hero.directory.clone();
                    hero.create_workspace(path, dialog, window, cx);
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

    fn list_directory_for_picker(
        &mut self,
        ticket: dsh_client_ui_directory_picker_browse::units::u145b::Ticket,
        path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = self.directory.clone();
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        dialog.update(cx, |dialog, cx| dialog.set_busy(true, cx));
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<CreatedWorkspace>(
                "workspace/create",
                json!({ "request": { "path": path } }),
            )
            .await;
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
                        hero.show_warning_toast(error.into(), window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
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
