//! The workspace name and its ordered folders. The main folder is fixed.

mod copy;

use std::collections::HashSet;

use dsh_client_ui_directory_picker_browse::units::u145b::{DirectoryDialog, Selection};
use dsh_client_ui_primitives::units::u146c::{
    ButtonSize, ButtonVariant, TextInput, TextInputEvent, button, input,
};
use dsh_client_ui_session_panel::units::u126b::rows::{
    abbreviate_home_path, path_parts_of, project_parent,
};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::{ActiveTheme, Elevation, Localize, icon, locale::ns};
use gpui::{
    AnyElement, Context, Entity, EntityId, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    SharedString, Subscription, Window, div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    Hero, Workspace,
    add_workspace::{adding_workspace, pick_native_directory},
    motion,
};
use crate::transport::{self, UnaryFailure};

pub(super) use copy::copy;

const CHECK: &str = "workspace/checkResources";
const UPDATE: &str = "workspace/updateEnvironment";
const CAN_UPDATE: &str = "workspace/canUpdateEnvironment";
const RENAME: &str = "workspace/rename";

#[derive(Debug, PartialEq, Eq)]
struct FolderDraft {
    saved: Vec<String>,
    paths: Vec<String>,
}

impl FolderDraft {
    fn new(paths: Vec<String>) -> Self {
        Self {
            saved: paths.clone(),
            paths,
        }
    }

    fn changed(&self) -> bool {
        self.paths != self.saved
    }

    fn sync(&mut self, paths: Vec<String>) -> bool {
        if self.changed() || self.saved == paths {
            return false;
        }
        *self = Self::new(paths);
        true
    }

    fn add(&mut self, path: String) -> bool {
        if path.is_empty() || self.paths.contains(&path) {
            return false;
        }
        self.paths.push(path);
        true
    }

    fn remove(&mut self, path: &str) -> bool {
        let Some(index) = self
            .paths
            .iter()
            .position(|current| current == path)
            .filter(|index| *index > 0)
        else {
            return false;
        };
        self.paths.remove(index);
        true
    }

    fn update_args(&self, id: &str, editable: bool) -> Option<Value> {
        (editable && self.changed()).then(|| {
            json!({"request": {
                "environmentId": id,
                "resources": resources(&self.paths),
                "previousResources": resources(&self.saved),
            }})
        })
    }
}

fn paths(workspace: &Workspace) -> Vec<String> {
    std::iter::once(workspace.path.clone())
        .chain(workspace.other_folders.iter().cloned())
        .collect()
}

fn resources(paths: &[String]) -> Vec<Value> {
    paths
        .iter()
        .map(|path| json!({ "kind": "dir", "path": path }))
        .collect()
}

fn renamed(value: &str, saved: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty() && value != saved.trim()).then(|| value.to_owned())
}

#[derive(Deserialize)]
struct CheckedResources {
    unavailable: Vec<CheckedResource>,
}

#[derive(Deserialize)]
struct CheckedResource {
    path: String,
}

pub(super) async fn check_folders(paths: &[String]) -> Result<HashSet<String>, String> {
    transport::unary::<CheckedResources>(CHECK, json!({"request": {"resources": resources(paths)}}))
        .await
        .map(|checked| checked.unavailable.into_iter().map(|resource| resource.path).collect())
}

#[derive(Clone, Copy)]
enum Problem {
    Gone,
    Changed,
    InvalidFolders,
    Pick,
    Save,
}

impl Problem {
    fn from_save(error: &UnaryFailure) -> Self {
        if error.is("workspace/environment-resources-invalid") {
            Self::InvalidFolders
        } else if error.is("workspace/environment-changed") {
            Self::Changed
        } else if error.is("workspace/environment-not-found") || error.is("workspace/not-found") {
            Self::Gone
        } else {
            Self::Save
        }
    }
}

enum Picker {
    Native,
    Browse(Entity<DirectoryDialog>, Subscription),
}

pub(super) struct Dialog {
    workspace: String,
    saved_name: String,
    input: Entity<TextInput>,
    _input: Subscription,
    focus: FocusHandle,
    back: Option<FocusHandle>,
    folders: FolderDraft,
    /// The server, not the viewport or user agent, decides this permission.
    editable: Option<bool>,
    picker: Option<Picker>,
    saving: bool,
    gone: bool,
    problem: Option<Problem>,
    check: u64,
    unavailable: HashSet<String>,
    check_failed: bool,
}

impl Dialog {
    fn id(&self) -> EntityId {
        self.input.entity_id()
    }

    fn can_edit_folders(&self) -> bool {
        self.editable == Some(true) && !self.gone && !self.saving && self.picker.is_none()
    }

    fn blocked(&self, cx: &gpui::App) -> bool {
        let input = self.input.read(cx);
        self.saving
            || self.gone
            || self.picker.is_some()
            || input.draft.is_composing()
            || input.value().trim().is_empty()
    }

    fn browse(&self) -> Option<&Entity<DirectoryDialog>> {
        match &self.picker {
            Some(Picker::Browse(picker, _)) => Some(picker),
            _ => None,
        }
    }
}

impl Hero {
    pub(super) fn open_workspace_dialog(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.workspace_baseline_ready
            || self.sessions.rename.is_some()
            || self.adding_workspace
            || adding_workspace()
            || self.workspace_dialog.is_some()
        {
            return;
        }
        let Some(workspace) = self.workspaces.iter().find(|row| row.workspace_id == id) else {
            return;
        };
        let folders = FolderDraft::new(paths(workspace));
        let name = workspace.display_title(&cx.t(ns::COMMON, "workspace.defaultName"));
        let input = cx.new(|cx| {
            let mut input = TextInput::new(&name, 14.0, window, cx);
            input.draft.select_all();
            input
        });
        let shown_name = input.read(cx).value().to_owned();
        let back = window.focused(cx);
        window.focus(&input.read(cx).focus);
        let subscription = cx.subscribe_in(&input, window, |hero, source, event, window, cx| {
            if let Some(dialog) = hero
                .workspace_dialog
                .as_mut()
                .filter(|dialog| dialog.id() == source.entity_id())
            {
                match event {
                    TextInputEvent::Enter => hero.save_workspace_dialog(window, cx),
                    TextInputEvent::Changed => {
                        dialog.problem = None;
                        cx.notify();
                    }
                    _ => {}
                }
            }
        });
        let view_id = input.entity_id();
        self.workspace_dialog = Some(Dialog {
            workspace: id.to_owned(),
            saved_name: shown_name,
            input,
            _input: subscription,
            focus: cx.focus_handle(),
            back,
            folders,
            editable: None,
            picker: None,
            saving: false,
            gone: false,
            problem: None,
            check: 0,
            unavailable: HashSet::new(),
            check_failed: false,
        });
        cx.spawn(async move |owner, cx| {
            let allowed = transport::unary::<bool>(CAN_UPDATE, json!({})).await == Ok(true);
            let _ = owner.update(cx, |hero, cx| {
                if let Some(dialog) = hero
                    .workspace_dialog
                    .as_mut()
                    .filter(|dialog| dialog.id() == view_id)
                {
                    dialog.editable = Some(allowed);
                    cx.notify();
                }
            });
        })
        .detach();
        self.check_edited_workspace_folders(cx);
        cx.notify();
    }

    pub(super) fn sync_workspace_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.workspace_dialog else {
            return;
        };
        let Some(workspace) = self
            .workspaces
            .iter()
            .find(|row| row.workspace_id == dialog.workspace)
        else {
            dialog.gone = true;
            dialog.problem = Some(Problem::Gone);
            dialog
                .input
                .update(cx, |input, cx| input.configure(String::new(), true, cx));
            return;
        };
        if dialog.saving || dialog.gone {
            return;
        }
        if dialog.input.read(cx).value() == dialog.saved_name {
            let shown = workspace.display_title(&cx.t(ns::COMMON, "workspace.defaultName"));
            dialog
                .input
                .update(cx, |input, cx| input.set_value(&shown, cx));
            dialog.saved_name = dialog.input.read(cx).value().to_owned();
        }
        if dialog.folders.sync(paths(workspace)) {
            self.check_edited_workspace_folders(cx);
        }
    }

    pub(super) fn check_edited_workspace_folders(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.workspace_dialog.as_mut().filter(|dialog| !dialog.gone) else {
            return;
        };
        dialog.check += 1;
        let ticket = (dialog.id(), dialog.check);
        let paths = dialog.folders.paths.clone();
        dialog.unavailable.retain(|path| paths.contains(path));
        cx.spawn(async move |owner, cx| {
            let result = check_folders(&paths).await;
            let _ = owner.update(cx, |hero, cx| {
                let Some(dialog) = hero
                    .workspace_dialog
                    .as_mut()
                    .filter(|dialog| (dialog.id(), dialog.check) == ticket && !dialog.gone)
                else {
                    return;
                };
                dialog.check_failed = result.is_err();
                if let Ok(unavailable) = result {
                    dialog.unavailable = unavailable;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close_workspace_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .workspace_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.saving || dialog.picker.is_some())
        {
            return;
        }
        if let Some(dialog) = self.workspace_dialog.take() {
            if let Some(back) = dialog.back {
                window.focus(&back)
            } else {
                window.blur()
            }
            cx.notify();
        }
    }

    fn save_workspace_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self
            .workspace_dialog
            .as_mut()
            .filter(|dialog| !dialog.blocked(cx))
        else {
            return;
        };
        let rename = renamed(dialog.input.read(cx).value(), &dialog.saved_name);
        let update = dialog
            .folders
            .update_args(&dialog.workspace, dialog.can_edit_folders());
        if rename.is_none() && update.is_none() {
            self.close_workspace_dialog(window, cx);
            return;
        }
        dialog.saving = true;
        dialog.problem = None;
        dialog
            .input
            .update(cx, |input, cx| input.configure(String::new(), true, cx));
        window.focus(&dialog.focus);
        let id = dialog.id();
        let workspace = dialog.workspace.clone();
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let mut renamed = None;
            let result = async {
                if let Some(title) = rename {
                    transport::unary_result::<Value>(
                        RENAME,
                        json!({"request": {"workspaceId": workspace, "title": title}}),
                    )
                    .await?;
                    renamed = Some(title);
                }
                if let Some(args) = update {
                    transport::unary_result::<Value>(UPDATE, args).await?;
                }
                Ok::<(), UnaryFailure>(())
            }
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                let Some(dialog) = hero
                    .workspace_dialog
                    .as_mut()
                    .filter(|dialog| dialog.id() == id)
                else {
                    return;
                };
                dialog.saving = false;
                if let Err(error) = result {
                    if let Some(title) = renamed {
                        dialog.saved_name = title;
                    }
                    dialog.problem = Some(Problem::from_save(&error));
                    dialog.input.update(cx, |input, cx| {
                        input.configure(String::new(), dialog.gone, cx)
                    });
                    if !dialog.gone {
                        window.focus(&dialog.input.read(cx).focus);
                    }
                    log::warn!("workspace edit: {error:?}");
                    hero.check_edited_workspace_folders(cx);
                    cx.notify();
                } else {
                    hero.close_workspace_dialog(window, cx);
                }
            });
        })
        .detach();
    }

    fn pick_workspace_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self
            .workspace_dialog
            .as_mut()
            .filter(|dialog| dialog.can_edit_folders())
        else {
            return;
        };
        dialog.picker = Some(Picker::Native);
        dialog.problem = None;
        let id = dialog.id();
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let picked = pick_native_directory().await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                let Some(dialog) = hero
                    .workspace_dialog
                    .as_mut()
                    .filter(|dialog| dialog.id() == id)
                else {
                    return;
                };
                dialog.picker = None;
                if !dialog.gone {
                    match picked {
                        Ok(Some(path)) => {
                            dialog.folders.add(path);
                        }
                        Ok(None) => {}
                        Err(error) if error.is("directory-picker/unavailable") => {
                            hero.browse_workspace_folders(window, cx);
                            return;
                        }
                        Err(error) => {
                            log::warn!("directoryPicker/pick: {error:?}");
                            dialog.problem = Some(Problem::Pick);
                        }
                    }
                    hero.check_edited_workspace_folders(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn browse_workspace_folders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self
            .workspace_dialog
            .as_mut()
            .filter(|dialog| dialog.can_edit_folders())
        else {
            return;
        };
        let picker = Self::browse_directory_dialog(window, cx);
        let selection = cx.subscribe_in(
            &picker,
            window,
            |hero, picker, selection: &Selection, window, cx| {
                let Some(dialog) = hero
                    .workspace_dialog
                    .as_mut()
                    .filter(|dialog| dialog.browse() == Some(&picker))
                else {
                    return;
                };
                dialog.picker = None;
                if let Selection::Open(path) = selection {
                    picker.update(cx, |picker, cx| picker.dismiss(window, cx));
                    if !dialog.gone && dialog.folders.add(path.clone()) {
                        hero.check_edited_workspace_folders(cx);
                    }
                }
                cx.notify();
            },
        );
        dialog.picker = Some(Picker::Browse(picker.clone(), selection));
        picker.update(cx, |picker, cx| {
            picker.set_title(Some(copy(cx).add.into()), cx);
            picker.show(window, cx);
        });
        cx.notify();
    }

    fn dismiss_workspace_folder_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.workspace_dialog else {
            return;
        };
        if dialog.browse().is_some()
            && let Some(Picker::Browse(picker, _subscription)) = dialog.picker.take()
        {
            picker.update(cx, |picker, cx| picker.dismiss(window, cx));
            cx.notify();
        }
    }

    fn remove_workspace_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(dialog) = self
            .workspace_dialog
            .as_mut()
            .filter(|dialog| dialog.can_edit_folders())
        else {
            return;
        };
        if dialog.folders.remove(path) {
            dialog.problem = None;
            self.check_edited_workspace_folders(cx);
            cx.notify();
        }
    }

    pub(super) fn workspace_folder_picker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.workspace_dialog.as_ref()?.browse()?.clone();
        let mask = div()
            .id("edit-workspace-picker-mask")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .px(px(12.0))
            .bg(cx.theme().palette.alias_bg_mask_1)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|hero, _, window, cx| {
                    hero.dismiss_workspace_folder_picker(window, cx);
                }),
            )
            .child(motion::dialog(
                "edit-workspace-picker",
                div()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(picker),
            ));
        Some(
            gpui::deferred(motion::mask("edit-workspace-picker-mask", mask))
                .with_priority(4)
                .into_any_element(),
        )
    }

    pub(super) fn edit_workspace_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.workspace_dialog.as_ref()?;
        super::plugin_bridge::set_modal(true);
        let p = cx.theme().palette;
        let text = copy(cx);
        let editable = dialog.editable == Some(true) && !dialog.gone;
        let controls = dialog.can_edit_folders();
        let blocked = dialog.blocked(cx);
        let busy = dialog.saving || dialog.picker.is_some();
        let mut folders = div()
            .id("edit-workspace-folders")
            .max_h(px(208.0))
            .overflow_y_scroll();
        for (index, path) in dialog.folders.paths.iter().enumerate() {
            folders = folders.child(self.workspace_dialog_folder(dialog, index, path, cx));
        }
        let list = div()
            .rounded(px(14.0))
            .border_1()
            .border_color(p.alias_border_l3)
            .child(folders)
            .when(editable, |list| {
                list.child(
                    div()
                        .id("edit-workspace-add-folder")
                        .h(px(40.0))
                        .px(px(14.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .border_t_1()
                        .border_color(p.alias_border_l3)
                        .text_size(px(13.0))
                        .when(controls, |row| {
                            row.cursor_pointer()
                                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                                .on_click(cx.listener(|hero, _, window, cx| {
                                    hero.pick_workspace_folder(window, cx)
                                }))
                        })
                        .when(!controls, |row| row.opacity(0.45))
                        .child(icon("plus-outline").size(14.0))
                        .child(text.add),
                )
            });
        let note = match dialog.editable {
            Some(true) if !dialog.gone => Some(text.applies),
            Some(false) if !dialog.gone => Some(text.read_only),
            _ => None,
        };
        let problem = dialog.problem.map(|problem| match problem {
            Problem::Gone => text.gone,
            Problem::Changed => text.changed,
            Problem::InvalidFolders => text.invalid,
            Problem::Pick => text.pick_failed,
            Problem::Save => text.save_failed,
        });
        let card = div()
            .id("edit-workspace-dialog")
            .track_focus(&dialog.focus)
            .flex()
            .flex_col()
            .w(px(480.0))
            .max_w_full()
            .max_h_full()
            .overflow_y_scroll()
            .px(px(24.0))
            .py(px(22.0))
            .rounded(px(28.0))
            .bg(p.alias_bg_layer_2)
            .text_color(p.alias_label_primary)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|hero, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape"
                    && !event.is_held
                    && hero
                        .workspace_dialog
                        .as_ref()
                        .is_some_and(|dialog| !dialog.input.read(cx).draft.is_composing())
                {
                    cx.stop_propagation();
                    hero.close_workspace_dialog(window, cx);
                }
            }))
            .child(
                div()
                    .text_size(px(16.0))
                    .line_height(px(24.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text.edit_title),
            )
            .child(
                div()
                    .mt(px(12.0))
                    .mb(px(6.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_secondary)
                    .child(cx.t(ns::WORKSPACE, "field.workspaceName")),
            )
            .child(
                input(dialog.input.clone(), None, window, cx)
                    .h(px(44.0))
                    .px(px(14.0))
                    .rounded(px(16.0)),
            )
            .child(
                div()
                    .mt(px(16.0))
                    .mb(px(6.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_secondary)
                    .child(text.folders),
            )
            .child(list)
            .children(note.map(|note| {
                div()
                    .mt(px(8.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_secondary)
                    .child(note)
            }))
            .children(
                problem
                    .or(dialog.check_failed.then_some(text.check_failed))
                    .map(|problem| {
                        div()
                            .mt(px(8.0))
                            .text_size(px(12.0))
                            .text_color(p.alias_state_error_primary)
                            .child(problem)
                    }),
            )
            .child(
                div()
                    .mt(px(20.0))
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        button(
                            "edit-workspace-cancel",
                            cx.t(ns::COMMON, "cancel"),
                            ButtonVariant::Outline,
                            ButtonSize::Md,
                            None,
                            busy,
                            None,
                            cx,
                        )
                        .when(!busy, |button| {
                            button.on_click(cx.listener(|hero, _, window, cx| {
                                hero.close_workspace_dialog(window, cx);
                            }))
                        }),
                    )
                    .child(
                        button(
                            "edit-workspace-save",
                            cx.t(ns::COMMON, "save"),
                            ButtonVariant::Primary,
                            ButtonSize::Md,
                            None,
                            blocked,
                            None,
                            cx,
                        )
                        .when(!blocked, |button| {
                            button.on_click(cx.listener(|hero, _, window, cx| {
                                hero.save_workspace_dialog(window, cx);
                            }))
                        }),
                    ),
            );
        let mask = div()
            .id("edit-workspace-mask")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(12.0))
            .bg(p.alias_bg_mask_1)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|hero, _, window, cx| hero.close_workspace_dialog(window, cx)),
            )
            .child(motion::dialog("edit-workspace", card));
        Some(
            gpui::deferred(motion::mask("edit-workspace-mask", mask))
                .with_priority(3)
                .into_any_element(),
        )
    }

    fn workspace_dialog_folder(
        &self,
        dialog: &Dialog,
        index: usize,
        path: &str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = cx.theme().palette;
        let text = copy(cx);
        let (parent, name) = path_parts_of(&abbreviate_home_path(path, self.host_home.as_deref()));
        let parent = project_parent(&parent);
        let missing = dialog.unavailable.contains(path);
        let shown = if missing {
            text.unavailable.to_owned()
        } else {
            parent
        };
        let tip = if missing {
            format!("{path}\n{}", text.missing)
        } else {
            path.to_owned()
        };
        let remove = text.remove.replace("{name}", &name);
        let chosen = path.to_owned();
        let can_remove = index > 0 && dialog.can_edit_folders();
        div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(8.0))
            .h(px(40.0))
            .pl(px(14.0))
            .pr(px(6.0))
            .when(index > 0, |row| {
                row.border_t_1().border_color(p.alias_border_l3)
            })
            .child(hint(format!("edit-workspace-path-{index}"), tip, Side::Bottom).delay(500))
            .child(
                icon(if missing {
                    "warning-outline"
                } else {
                    "folder-close"
                })
                .size(16.0)
                .color(if missing {
                    p.alias_state_warn_primary
                } else {
                    p.alias_label_primary
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .items_center()
                    .text_size(px(13.0))
                    .child(div().min_w_0().truncate().child(name))
                    .when(!shown.is_empty(), |row| {
                        row.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(if missing {
                                    p.alias_state_warn_label
                                } else {
                                    p.alias_label_tertiary
                                })
                                .child(if missing {
                                    shown
                                } else {
                                    format!("· {shown}")
                                }),
                        )
                    }),
            )
            .when(index == 0 && dialog.folders.paths.len() > 1, |row| {
                row.child(
                    div()
                        .flex_none()
                        .text_size(px(11.0))
                        .text_color(p.alias_label_secondary)
                        .child(text.main),
                )
            })
            .when(dialog.editable == Some(true) && !dialog.gone, |row| {
                row.child(
                    div()
                        .id(SharedString::from(format!("edit-workspace-remove-{index}")))
                        .flex_none()
                        .size(px(28.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .when(!can_remove, |button| button.opacity(0.35))
                        .when(can_remove, |button| {
                            button
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                                .on_click(cx.listener(move |hero, _, _, cx| {
                                    hero.remove_workspace_folder(&chosen, cx)
                                }))
                        })
                        .child(
                            hint(
                                format!("edit-workspace-remove-hint-{index}"),
                                remove,
                                Side::Bottom,
                            )
                            .delay(500),
                        )
                        .child(
                            icon("close-outline")
                                .size(14.0)
                                .color(p.alias_label_secondary),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> FolderDraft {
        FolderDraft::new(vec!["/main".into(), "/old".into()])
    }

    #[test]
    fn a_workspace_draft_cannot_remove_its_main_folder_or_duplicate_a_picker_selection() {
        let mut draft = draft();
        assert!(!draft.remove("/main"));
        assert!(!draft.add("/main".into()));
        assert!(draft.add("/new".into()));
        assert!(!draft.add("/new".into()));
        assert!(draft.remove("/old"));
        assert_eq!(draft.paths, ["/main", "/new"]);
        assert!(draft.update_args("workspace", false).is_none());
    }

    #[test]
    fn an_edit_names_the_saved_list_it_replaces_even_after_a_feed_update() {
        let mut draft = draft();
        assert!(draft.update_args("workspace", true).is_none());
        assert!(draft.sync(vec!["/main".into(), "/recent".into()]));
        assert!(draft.add("/new".into()));
        assert!(!draft.sync(vec!["/main".into()]));
        let request = draft.update_args("workspace", true).unwrap();
        assert_eq!(request["request"]["environmentId"], "workspace");
        assert_eq!(
            request["request"]["previousResources"][1]["path"],
            "/recent"
        );
        assert_eq!(request["request"]["resources"][2]["path"], "/new");
    }

    #[test]
    fn the_old_follow_frame_still_lists_only_the_main_folder() {
        let row: Workspace =
            serde_json::from_value(json!({"workspaceId": "ws", "path": "/main"})).unwrap();
        assert_eq!(paths(&row), ["/main"]);
        let row: Workspace = serde_json::from_value(json!({
            "workspaceId": "ws", "path": "/main", "otherFolders": ["/two", "/three"],
        }))
        .unwrap();
        assert_eq!(paths(&row), ["/main", "/two", "/three"]);
    }

    #[test]
    fn leaving_the_localized_default_name_unchanged_does_not_rename_it() {
        assert_eq!(renamed("  默认工作区  ", "默认工作区"), None);
        assert_eq!(renamed(" ", "默认工作区"), None);
        assert_eq!(renamed("  示例  ", "默认工作区"), Some("示例".into()));
    }
}
