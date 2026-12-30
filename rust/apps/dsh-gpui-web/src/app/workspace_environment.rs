//! The session panel's workspace row and additional folders.

mod copy;

use std::collections::HashSet;

use dsh_client_ui_session_panel::units::u126b::rows::{
    abbreviate_home_path, path_parts_of, project_parent,
};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::{ActiveTheme, Localize, icon, locale::ns, metrics::radius, touch};
use gpui::{App, Context, Div, Hsla, KeyDownEvent, MouseButton, SharedString, div, prelude::*, px};

use super::object_menu::{self, Object};
use super::{Hero, Workspace, workspace_dialog};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Folders {
    session: String,
    workspace: String,
    paths: Vec<String>,
}

impl Folders {
    fn for_session(
        workspace: &Workspace,
        session: &str,
        created: Option<&str>,
        current: Option<&str>,
    ) -> Option<Self> {
        if workspace.other_folders.is_empty() {
            return None;
        }
        let main = created.or(current).unwrap_or(&workspace.path);
        let paths = std::iter::once(main.to_owned())
            .chain(
                workspace
                    .other_folders
                    .iter()
                    .filter(|path| path.as_str() != main)
                    .cloned(),
            )
            .collect::<Vec<_>>();
        (paths.len() > 1).then(|| Self {
            session: session.to_owned(),
            workspace: workspace.workspace_id.clone(),
            paths,
        })
    }

    fn same_session(&self, other: &Self) -> bool {
        self.session == other.session && self.workspace == other.workspace
    }
}

#[derive(Debug, Default)]
pub(super) struct FolderPanel {
    shown: Option<Folders>,
    choice: Option<bool>,
    unavailable: HashSet<String>,
    generation: u64,
}

impl FolderPanel {
    pub(super) fn visible(&self) -> bool {
        self.shown.is_some()
    }

    fn request(&mut self, shown: Option<Folders>, focus: bool) -> Option<(u64, Folders)> {
        if !focus && self.shown == shown {
            return None;
        }
        if !self
            .shown
            .as_ref()
            .zip(shown.as_ref())
            .is_some_and(|(old, new)| old.same_session(new))
        {
            self.choice = None;
            self.unavailable.clear();
        }
        self.shown = shown;
        self.generation += 1;
        let shown = self.shown.as_ref()?;
        self.unavailable.retain(|path| shown.paths.contains(path));
        Some((self.generation, shown.clone()))
    }

    fn settle(
        &mut self,
        generation: u64,
        folders: &Folders,
        mut unavailable: HashSet<String>,
    ) -> bool {
        if generation != self.generation || self.shown.as_ref() != Some(folders) {
            return false;
        }
        unavailable.retain(|path| folders.paths.contains(path));
        if self.unavailable == unavailable {
            return false;
        }
        self.unavailable = unavailable;
        true
    }

    fn unavailable(&self, folders: &Folders, path: &str) -> bool {
        self.shown.as_ref() == Some(folders) && self.unavailable.contains(path)
    }

    fn unavailable_others(&self, folders: &Folders) -> usize {
        folders.paths[1..]
            .iter()
            .filter(|path| self.unavailable(folders, path))
            .count()
    }

    fn expanded(&self, folders: &Folders) -> bool {
        self.shown.as_ref() == Some(folders)
            && self
                .choice
                .unwrap_or_else(|| self.unavailable_others(folders) > 0)
    }

    fn toggle(&mut self, folders: &Folders) -> bool {
        if self.shown.as_ref() != Some(folders) {
            return false;
        }
        self.choice = Some(!self.expanded(folders));
        true
    }
}

impl Hero {
    fn shown_workspace_folders(&self) -> Option<(&Workspace, Folders)> {
        let session = self.turn.session.as_deref()?;
        let workspace = self
            .workspaces
            .iter()
            .find(|row| row.session_ids.iter().any(|id| id == session))?;
        if workspace.other_folders.is_empty() {
            return None;
        }
        let created = self.sessions.cwd_of(session);
        let projections = self.turn.projections.borrow();
        let folders = Folders::for_session(
            workspace,
            session,
            created.as_deref(),
            projections.working_directory.as_deref(),
        )?;
        Some((workspace, folders))
    }

    pub(super) fn refresh_workspace_environment(
        &mut self,
        visible: bool,
        focus: bool,
        cx: &mut Context<Self>,
    ) {
        let shown = if visible {
            self.shown_workspace_folders().map(|(_, folders)| folders)
        } else {
            None
        };
        let Some((generation, folders)) = self.workspace_environment.request(shown, focus) else {
            return;
        };
        cx.spawn(async move |owner, cx| {
            let Ok(unavailable) = workspace_dialog::check_folders(&folders.paths).await else {
                return;
            };
            let _ = owner.update(cx, |hero, cx| {
                let still_shown = hero
                    .shown_workspace_folders()
                    .is_some_and(|(_, shown)| shown == folders);
                if still_shown
                    && hero
                        .workspace_environment
                        .settle(generation, &folders, unavailable)
                {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn workspace_environment_rows(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (workspace, folders) = self.shown_workspace_folders()?;
        let mut rows = div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(self.workspace_environment_title(workspace, cx))
            .child(self.workspace_folder_row(&folders, 0, cx));
        if self.workspace_environment.expanded(&folders) {
            for index in 1..folders.paths.len() {
                let last = index + 1 == folders.paths.len();
                let branch = div()
                    .absolute()
                    .left(px(13.0))
                    .top_0()
                    .w(px(7.0))
                    .border_l_1()
                    .border_color(cx.theme().palette.alias_border_l3)
                    .when(last, |line| {
                        line.h(px(14.5)).border_b_1().rounded_bl(px(3.0))
                    })
                    .when(!last, |line| line.bottom_0());
                rows = rows.child(
                    div()
                        .relative()
                        .pl(px(20.0))
                        .child(branch)
                        .child(self.workspace_folder_row(&folders, index, cx)),
                );
            }
        }
        Some(rows)
    }

    fn workspace_environment_title(&self, workspace: &Workspace, cx: &mut Context<Self>) -> Div {
        let p = cx.theme().palette;
        let title = workspace.display_title(&cx.t(ns::COMMON, "workspace.defaultName"));
        let id = workspace.workspace_id.clone();
        let key_id = id.clone();
        let label = workspace_dialog::copy(cx).edit_title;
        panel_row()
            .gap(px(8.0))
            .px(px(6.0))
            .child(icon("cube-outline").size(16.0).color(p.alias_label_primary))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(p.alias_label_primary)
                    .child(
                        hint(
                            "session-workspace-title",
                            format!("{}\n{title}", copy::copy(cx).environment),
                            Side::Left,
                        )
                        .delay(500),
                    )
                    .child(title),
            )
            .child(
                div()
                    .id("session-workspace-edit")
                    .tab_index(0)
                    .flex_none()
                    .size(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .focus(move |s| s.bg(p.alias_interactive_bg_hover))
                    .child(
                        hint("session-workspace-edit-tip", label, Side::Bottom)
                            .align_end()
                            .delay(500),
                    )
                    .child(
                        icon("settings-outline")
                            .size(16.0)
                            .color(p.alias_label_secondary),
                    )
                    .on_click(cx.listener(move |hero, _, window, cx| {
                        hero.open_workspace_dialog(&id, window, cx)
                    }))
                    .on_key_down(cx.listener(move |hero, event: &KeyDownEvent, window, cx| {
                        if key_press(event) {
                            cx.stop_propagation();
                            hero.open_workspace_dialog(&key_id, window, cx);
                        }
                    })),
            )
    }

    fn workspace_folder_row(&self, folders: &Folders, index: usize, cx: &mut Context<Self>) -> Div {
        let p = cx.theme().palette;
        let text = copy::copy(cx);
        let editor = workspace_dialog::copy(cx);
        let main = index == 0;
        let path = &folders.paths[index];
        let missing = self.workspace_environment.unavailable(folders, path);
        let other_count = folders.paths.len() - 1;
        let missing_count = self.workspace_environment.unavailable_others(folders);
        let shown = abbreviate_home_path(path, self.host_home.as_deref());
        let (directory, name) = path_parts_of(&shown);
        let parent = project_parent(&directory);
        let role = match (main, missing) {
            (true, true) => text.main_unavailable,
            (true, false) => editor.main,
            (false, true) => text.unavailable,
            (false, false) => text.folder,
        };
        let list_label = main.then(|| {
            (if missing_count == 0 {
                text.more
            } else {
                text.more_unavailable
            })
            .replace("{name}", &name)
            .replace("{count}", &other_count.to_string())
            .replace("{unavailable}", &missing_count.to_string())
        });
        let label = match list_label {
            Some(list) => format!("{role}\n{shown}\n{list}"),
            None => format!("{role}\n{shown}"),
        };
        let actions = if main {
            text.main_actions.to_owned()
        } else {
            text.folder_actions.replace("{name}", &name)
        };
        let target = Object::Directory(path.clone());
        let group = "session-workspace-folder";
        let content = div()
            .flex()
            .items_baseline()
            .flex_1()
            .min_w_0()
            .justify_start()
            .gap(px(6.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(p.alias_label_primary)
                    .child(name),
            )
            .children(missing.then(|| badge(editor.unavailable, true, cx)))
            .children(main.then(|| badge(format!("+{other_count}"), missing_count > 0, cx)))
            .when(!main && !missing && !parent.is_empty(), |text| {
                text.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(p.alias_label_tertiary)
                        .child(format!("· {parent}")),
                )
            });
        let body = div()
            .id(SharedString::from(format!(
                "session-workspace-folder-{index}"
            )))
            .flex()
            .relative()
            .items_center()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(px(8.0))
            .pl(px(6.0))
            .child(
                hint(
                    format!("session-workspace-folder-tip-{index}"),
                    label,
                    Side::Left,
                )
                .delay(500),
            )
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
            .child(content)
            .when(main, |body| {
                let clicked = folders.clone();
                let keyed = folders.clone();
                body.tab_index(0)
                    .cursor_pointer()
                    .focus(move |s| s.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(move |hero, _, _, cx| toggle(hero, &clicked, cx)))
                    .on_key_down(cx.listener(move |hero, event: &KeyDownEvent, _, cx| {
                        if key_press(event) {
                            cx.stop_propagation();
                            toggle(hero, &keyed, cx);
                        }
                    }))
            });
        panel_row()
            .group(group)
            .pr(px(6.0))
            .gap(px(4.0))
            .hover(move |s| s.bg(p.alias_interactive_bg_hover))
            .on_mouse_down(MouseButton::Right, object_menu::trigger(target.clone()))
            .child(body)
            .child(
                touch::reveal(
                    div()
                        .id(SharedString::from(format!(
                            "session-workspace-more-{index}"
                        )))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(16.0))
                        .cursor_pointer()
                        .hit_slop(touch::slop(16.0), touch::slop(16.0)),
                    group,
                )
                .child(
                    hint(
                        format!("session-workspace-action-tip-{index}"),
                        actions,
                        Side::Bottom,
                    )
                    .align_end()
                    .delay(500),
                )
                .child(
                    icon("ellipsis-outline")
                        .size(16.0)
                        .color(p.alias_label_tertiary),
                )
                .on_click(move |event, _, cx| {
                    object_menu::open_at(
                        target.clone(),
                        event.position() + gpui::point(px(0.0), px(12.0)),
                        cx,
                    );
                }),
            )
    }
}

fn panel_row() -> Div {
    div()
        .relative()
        .flex()
        .items_center()
        .min_w_0()
        .h(px(28.0))
        .text_size(px(13.0))
        .rounded(px(radius::SM))
}

fn badge(label: impl Into<SharedString>, warning: bool, cx: &App) -> Div {
    let p = cx.theme().palette;
    let tint = if warning {
        p.alias_state_warn_primary
    } else {
        p.alias_label_secondary
    };
    let ink = if warning {
        p.alias_state_warn_label
    } else {
        p.alias_label_secondary
    };
    div()
        .flex_none()
        .whitespace_nowrap()
        .h(px(16.0))
        .line_height(px(16.0))
        .text_size(px(11.0))
        .rounded(px(8.0))
        .px(px(5.0))
        .bg(Hsla::from(tint).opacity(0.16))
        .text_color(ink)
        .child(label.into())
}

fn key_press(event: &KeyDownEvent) -> bool {
    !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space")
}

fn toggle(hero: &mut Hero, folders: &Folders, cx: &mut Context<Hero>) {
    if hero.workspace_environment.toggle(folders) {
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn workspace() -> Workspace {
        serde_json::from_value(
            json!({"workspaceId":"w", "path":"/main", "otherFolders":["/extra", "/two"]}),
        )
        .unwrap()
    }

    #[test]
    fn only_the_multi_folder_view_prefers_the_start_folder_to_the_worktree() {
        let mut workspace = workspace();
        let folders =
            Folders::for_session(&workspace, "chat", Some("/main"), Some("/worktree")).unwrap();
        assert_eq!(folders.paths, ["/main", "/extra", "/two"]);
        workspace.other_folders.clear();
        assert!(
            Folders::for_session(&workspace, "chat", Some("/main"), Some("/worktree")).is_none()
        );
    }

    #[test]
    fn the_folder_list_follows_unavailability_until_the_reader_toggles_it() {
        let folders = Folders::for_session(&workspace(), "chat", None, None).unwrap();
        let mut panel = FolderPanel::default();
        let (first, _) = panel.request(Some(folders.clone()), false).unwrap();
        assert!(!panel.expanded(&folders));
        assert!(panel.settle(first, &folders, HashSet::from(["/extra".into()])));
        assert!(panel.expanded(&folders));
        assert!(panel.toggle(&folders));
        assert!(!panel.expanded(&folders));
        assert!(panel.request(Some(folders.clone()), false).is_none());
        let (recheck, _) = panel.request(Some(folders.clone()), true).unwrap();
        assert_ne!(recheck, first);
        assert!(!panel.settle(first, &folders, HashSet::from(["/two".into()])));
        assert!(panel.unavailable(&folders, "/extra"));
        assert!(panel.settle(recheck, &folders, HashSet::new()));
        assert!(!panel.expanded(&folders));
    }

    #[test]
    fn a_check_from_an_older_list_or_chat_does_not_mark_the_open_panel() {
        let folders = Folders::for_session(&workspace(), "first", None, None).unwrap();
        let mut panel = FolderPanel::default();
        let (first, _) = panel.request(Some(folders.clone()), false).unwrap();
        let mut changed = folders.clone();
        changed.paths.pop();
        let (second, _) = panel.request(Some(changed.clone()), false).unwrap();
        assert!(!panel.settle(first, &folders, HashSet::from(["/extra".into()])));
        let mut next = changed.clone();
        next.session = "second".into();
        let (third, _) = panel.request(Some(next.clone()), false).unwrap();
        assert!(!panel.settle(second, &changed, HashSet::from(["/extra".into()])));
        assert!(!panel.expanded(&next));
        let _ = panel.request(None, false);
        assert!(!panel.settle(third, &next, HashSet::from(["/extra".into()])));
    }
}
