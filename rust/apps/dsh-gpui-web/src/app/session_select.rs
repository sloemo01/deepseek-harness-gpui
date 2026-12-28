//! Sidebar selection mode: check several sessions and delete them with one
//! `session/deleteMany` call after a confirmation dialog.

use std::collections::BTreeSet;

use dsh_ui_prelude::components::icon_button;
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::{ActiveTheme, Locale, Localize, navigation};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use serde::Deserialize;
use serde_json::json;

use dsh_ui_prelude::metrics::{radius, sidebar};

use super::Hero;
use super::session_menu::{DialogTarget, local_copy};
use crate::transport::{self, UnaryFailure};

const SELECT: &[(Locale, &str)] = &[
    (Locale::Zh, "选择会话"),
    (Locale::En, "Select sessions"),
    (Locale::Ja, "セッションを選択"),
    (Locale::Es, "Seleccionar sesiones"),
    (Locale::Fr, "Sélectionner des sessions"),
    (Locale::De, "Sitzungen auswählen"),
    (Locale::Ru, "Выбрать сеансы"),
    (Locale::Pt, "Selecionar sessões"),
];

pub(super) const SELECTED: &[(Locale, &str)] = &[
    (Locale::Zh, "已选择 {count} 个"),
    (Locale::En, "{count} selected"),
    (Locale::Ja, "{count} 件選択中"),
    (Locale::Es, "{count} seleccionadas"),
    (Locale::Fr, "{count} sélectionnée(s)"),
    (Locale::De, "{count} ausgewählt"),
    (Locale::Ru, "Выбрано: {count}"),
    (Locale::Pt, "{count} selecionada(s)"),
];

pub(super) const SELECT_ALL: &[(Locale, &str)] = &[
    (Locale::Zh, "全选"),
    (Locale::En, "Select all"),
    (Locale::Ja, "すべて選択"),
    (Locale::Es, "Seleccionar todo"),
    (Locale::Fr, "Tout sélectionner"),
    (Locale::De, "Alle auswählen"),
    (Locale::Ru, "Выбрать все"),
    (Locale::Pt, "Selecionar tudo"),
];

pub(super) const CLEAR_ALL: &[(Locale, &str)] = &[
    (Locale::Zh, "取消全选"),
    (Locale::En, "Clear all"),
    (Locale::Ja, "すべて解除"),
    (Locale::Es, "Quitar todo"),
    (Locale::Fr, "Tout désélectionner"),
    (Locale::De, "Alle abwählen"),
    (Locale::Ru, "Снять все"),
    (Locale::Pt, "Limpar tudo"),
];

const DELETE: &[(Locale, &str)] = &[
    (Locale::Zh, "删除"),
    (Locale::En, "Delete"),
    (Locale::Ja, "削除"),
    (Locale::Es, "Eliminar"),
    (Locale::Fr, "Supprimer"),
    (Locale::De, "Löschen"),
    (Locale::Ru, "Удалить"),
    (Locale::Pt, "Excluir"),
];

const CANCEL: &[(Locale, &str)] = &[
    (Locale::Zh, "取消"),
    (Locale::En, "Cancel"),
    (Locale::Ja, "キャンセル"),
    (Locale::Es, "Cancelar"),
    (Locale::Fr, "Annuler"),
    (Locale::De, "Abbrechen"),
    (Locale::Ru, "Отмена"),
    (Locale::Pt, "Cancelar"),
];

const DELETE_SESSIONS: &[(Locale, &str)] = &[
    (Locale::Zh, "删除 {count} 个会话"),
    (Locale::En, "Delete {count} sessions"),
    (Locale::Ja, "{count} 件のセッションを削除"),
    (Locale::Es, "Eliminar {count} sesiones"),
    (Locale::Fr, "Supprimer {count} sessions"),
    (Locale::De, "{count} Sitzungen löschen"),
    (Locale::Ru, "Удалить сеансы ({count})"),
    (Locale::Pt, "Excluir {count} sessões"),
];

const DELETE_SESSIONS_DESC: &[(Locale, &str)] = &[
    (
        Locale::Zh,
        "{count} 个会话将移至回收站，正在运行的任务会停止。{days} 天内可以恢复，之后将被永久删除。工作区中的文件不受影响。",
    ),
    (
        Locale::En,
        "{count} sessions move to Trash and anything still running will stop. You can restore them for {days} days, then they are deleted permanently. Files in the workspace are not affected.",
    ),
    (
        Locale::Ja,
        "{count} 件のセッションはゴミ箱に移動し、実行中の処理は停止します。{days} 日間は復元でき、その後は完全に削除されます。ワークスペースのファイルには影響しません。",
    ),
    (
        Locale::Es,
        "{count} sesiones se moverán a la Papelera y se detendrá todo lo que esté en ejecución. Podrás restaurarlas durante {days} días; después se eliminarán de forma permanente. Los archivos del espacio de trabajo no se verán afectados.",
    ),
    (
        Locale::Fr,
        "{count} sessions seront déplacées vers la corbeille et tout ce qui est en cours s’arrêtera. Vous pouvez les restaurer pendant {days} jours, puis elles seront supprimées définitivement. Les fichiers de l’espace de travail ne sont pas concernés.",
    ),
    (
        Locale::De,
        "{count} Sitzungen werden in den Papierkorb verschoben und alles, was noch läuft, wird beendet. Du kannst sie {days} Tage lang wiederherstellen, danach werden sie endgültig gelöscht. Dateien im Arbeitsbereich sind nicht betroffen.",
    ),
    (
        Locale::Ru,
        "Сеансы ({count}) будут перемещены в корзину, а всё, что ещё выполняется, остановится. Их можно восстановить в течение {days} дн., после чего они будут удалены навсегда. Файлы рабочей области не затрагиваются.",
    ),
    (
        Locale::Pt,
        "{count} sessões serão movidas para a lixeira e tudo o que estiver em execução será interrompido. Você pode restaurá-las por {days} dias; depois elas serão excluídas permanentemente. Os arquivos do espaço de trabalho não são afetados.",
    ),
];

const DELETE_SESSIONS_FAILED: &[(Locale, &str)] = &[
    (Locale::Zh, "有 {count} 个会话无法删除"),
    (Locale::En, "Could not delete {count} of the sessions"),
    (Locale::Ja, "{count} 件のセッションを削除できませんでした"),
    (Locale::Es, "No se pudieron eliminar {count} de las sesiones"),
    (Locale::Fr, "Impossible de supprimer {count} des sessions"),
    (Locale::De, "{count} der Sitzungen konnten nicht gelöscht werden"),
    (Locale::Ru, "Не удалось удалить сеансы: {count}"),
    (Locale::Pt, "Não foi possível excluir {count} das sessões"),
];

/// Toast after archiving or restoring several sessions.
const ARCHIVED_SESSIONS: &[(Locale, &str)] = &[
    (Locale::Zh, "已归档 {count} 个会话"),
    (Locale::En, "Archived {count} sessions"),
    (Locale::Ja, "{count} 件のセッションをアーカイブしました"),
    (Locale::Es, "{count} sesiones archivadas"),
    (Locale::Fr, "{count} sessions archivées"),
    (Locale::De, "{count} Sitzungen archiviert"),
    (Locale::Ru, "Архивировано сессий: {count}"),
    (Locale::Pt, "{count} sessões arquivadas"),
];

const UNARCHIVED_SESSIONS: &[(Locale, &str)] = &[
    (Locale::Zh, "已恢复 {count} 个会话"),
    (Locale::En, "Restored {count} sessions"),
    (Locale::Ja, "{count} 件のセッションを復元しました"),
    (Locale::Es, "{count} sesiones restauradas"),
    (Locale::Fr, "{count} sessions restaurées"),
    (Locale::De, "{count} Sitzungen wiederhergestellt"),
    (Locale::Ru, "Восстановлено сессий: {count}"),
    (Locale::Pt, "{count} sessões restauradas"),
];

/// Toast after archiving exactly one session in selection mode.
const ARCHIVED_ONE_SESSION: &[(Locale, &str)] = &[
    (Locale::Zh, "已归档 1 个会话"),
    (Locale::En, "Archived 1 session"),
    (Locale::Ja, "1 件のセッションをアーカイブしました"),
    (Locale::Es, "1 sesión archivada"),
    (Locale::Fr, "1 session archivée"),
    (Locale::De, "1 Sitzung archiviert"),
    (Locale::Ru, "Архивировано сессий: 1"),
    (Locale::Pt, "1 sessão arquivada"),
];

/// Toast after restoring exactly one archived session in selection mode.
const UNARCHIVED_ONE_SESSION: &[(Locale, &str)] = &[
    (Locale::Zh, "已恢复 1 个会话"),
    (Locale::En, "Restored 1 session"),
    (Locale::Ja, "1 件のセッションを復元しました"),
    (Locale::Es, "1 sesión restaurada"),
    (Locale::Fr, "1 session restaurée"),
    (Locale::De, "1 Sitzung wiederhergestellt"),
    (Locale::Ru, "Восстановлено сессий: 1"),
    (Locale::Pt, "1 sessão restaurada"),
];

fn counted(table: &'static [(Locale, &'static str)], count: usize, cx: &gpui::App) -> SharedString {
    local_copy(table, cx)
        .replace("{count}", &count.to_string())
        .into()
}

/// The view-options entry that starts selection mode.
pub(super) fn select_label(cx: &gpui::App) -> SharedString {
    local_copy(SELECT, cx)
}

/// Title and confirm label of the dialog for `count` sessions.
pub(super) fn delete_sessions_label(count: usize, cx: &gpui::App) -> SharedString {
    counted(DELETE_SESSIONS, count, cx)
}

/// Body of the dialog for `count` sessions.
pub(super) fn delete_sessions_description(count: usize, days: u32, cx: &gpui::App) -> SharedString {
    counted(DELETE_SESSIONS_DESC, count, cx)
        .replace("{days}", &days.to_string())
        .into()
}

/// `session/deleteMany` result.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteManyResult {
    /// The requested sessions now in the Trash.
    deleted: Vec<String>,
    failed: Vec<serde_json::Value>,
}

impl Hero {
    /// Starts selection mode with nothing checked.
    pub(super) fn enter_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sessions.selection = Some(BTreeSet::new());
        self.publish_sessions(window, cx);
    }

    /// Leaves selection mode and forgets the checked sessions.
    pub(super) fn exit_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sessions.selection.take().is_some() {
            self.publish_sessions(window, cx);
        }
    }

    /// Checks or unchecks `id` when it is a listed session.
    pub(super) fn toggle_selected(
        &mut self,
        id: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.sessions.selectable.contains(id) {
            return;
        }
        let Some(selection) = &mut self.sessions.selection else {
            return;
        };
        if !selection.remove(id) {
            selection.insert(id.clone());
        }
        self.publish_sessions(window, cx);
    }

    fn all_selected(&self) -> bool {
        self.sessions.selection.as_ref().is_some_and(|selection| {
            !self.sessions.selectable.is_empty()
                && self.sessions.selectable.iter().all(|id| selection.contains(id))
        })
    }

    /// Checks every listed session, or clears the selection when all are checked.
    fn toggle_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.all_selected();
        let Some(selection) = &mut self.sessions.selection else {
            return;
        };
        if all {
            selection.clear();
        } else {
            selection.extend(self.sessions.selectable.iter().cloned());
        }
        self.publish_sessions(window, cx);
    }

    /// Archives the checked sessions, or restores them when every checked
    /// session is already archived, then leaves selection mode.
    fn archive_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .sessions
            .selection
            .iter()
            .flatten()
            .map(|id| id.to_string())
            .collect();
        if ids.is_empty() {
            return;
        }
        let restore = ids.iter().all(|id| self.sessions.archived.contains(id));
        self.exit_selection(window, cx);
        if !restore {
            let ids = ids.into_iter().filter(|id| !self.sessions.archived.contains(id)).collect();
            return self.archive_sessions(ids, window, cx);
        }
        cx.spawn_in(window, async move |owner, cx| {
            let mut restored = 0;
            for id in ids {
                let request = json!({ "request": { "sessionId": id } });
                match transport::call("workspace/unarchiveSession", request).await {
                    Ok(()) => restored += 1,
                    Err(error) => log::warn!("workspace/unarchiveSession: {error}"),
                }
            }
            let _ = owner.update_in(cx, |hero, window, cx| {
                if restored > 0 {
                    let table = if restored == 1 { UNARCHIVED_ONE_SESSION } else { UNARCHIVED_SESSIONS };
                    hero.show_success_toast(counted(table, restored, cx), window, cx);
                }
            });
        })
        .detach();
    }

    /// Says how many went, or how many still have work running and stayed.
    pub(super) fn show_archived_sessions(
        &mut self,
        archived: usize,
        active: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if active > 0 {
            return self.show_active_sessions(active, window, cx);
        }
        if archived > 0 {
            let table = if archived == 1 { ARCHIVED_ONE_SESSION } else { ARCHIVED_SESSIONS };
            self.show_success_toast(counted(table, archived, cx), window, cx);
        }
    }

    /// Opens the delete confirmation for the checked sessions.
    fn request_delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<SharedString> = self
            .sessions
            .selection
            .iter()
            .flatten()
            .cloned()
            .collect();
        let target = match ids.as_slice() {
            [] => return,
            [id] => {
                let name = self
                    .sessions
                    .items
                    .iter()
                    .find(|row| &row.session_id == id)
                    .and_then(|row| row.title().cloned())
                    .unwrap_or_else(|| {
                        cx.t(dsh_ui_prelude::locale::ns::WORKSPACE, "session.untitled")
                    });
                DialogTarget::DeleteSession {
                    id: id.clone(),
                    name,
                }
            }
            _ => DialogTarget::DeleteSessions(ids),
        };
        self.open_dialog(target, None, window, cx);
    }

    /// Deletes `ids` in one call, closes the open one among them, and reports
    /// the ones the Host could not delete with the warning toast.
    pub(super) fn confirm_delete_sessions(
        &mut self,
        ids: Vec<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_dialog_busy();
        if self
            .turn
            .session
            .as_deref()
            .is_some_and(|open| ids.iter().any(|id| id.as_ref() == open))
        {
            self.open_session(None, window, cx);
        }
        cx.notify();
        let args = json!({
            "request": { "sessionIds": ids.iter().map(SharedString::as_ref).collect::<Vec<_>>() }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result =
                transport::unary_result::<DeleteManyResult>("session/deleteMany", args).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.sessions.rename = None;
                let failed = match result {
                    Ok(None) => 0,
                    Ok(Some(result)) => {
                        for failure in &result.failed {
                            log::warn!("session/deleteMany refused: {failure}");
                        }
                        hero.show_trashed_toast(result.deleted, window, cx);
                        result.failed.len()
                    }
                    Err(error) => {
                        match error {
                            UnaryFailure::Remote(error) => {
                                log::warn!("session/deleteMany: {error}")
                            }
                            UnaryFailure::Transport(message) => {
                                log::warn!("session/deleteMany: {message}")
                            }
                        }
                        ids.len()
                    }
                };
                if failed > 0 {
                    let label = counted(DELETE_SESSIONS_FAILED, failed, cx);
                    hero.show_warning_toast(label, window, cx);
                }
                hero.sessions.selection = None;
                hero.refresh_trash(window, cx);
                hero.refresh_sessions(window, cx);
                hero.publish_sessions(window, cx);
            });
        })
        .detach();
    }

    /// Bar above the session list in selection mode: a select-all checkbox
    /// with the count, delete, and a close button that leaves the mode.
    pub(super) fn selection_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selection = self.sessions.selection.as_ref()?;
        let p = cx.theme().palette;
        let count = selection.len();
        let any_selectable = !self.sessions.selectable.is_empty();
        let toggle_all_label = if self.all_selected() {
            local_copy(CLEAR_ALL, cx)
        } else {
            local_copy(SELECT_ALL, cx)
        };
        let select_all = div()
            .id("session-selection-all")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(px(sidebar::ICON_BUTTON))
            .px(px(sidebar::PAINT_INSET))
            .gap(px(sidebar::LABEL_GAP))
            .rounded(px(radius::SM))
            .text_xs()
            .text_color(p.alias_label_secondary)
            .when(any_selectable, |row| {
                row.cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .relative()
                    .child(hint("session-selection-all-hint", toggle_all_label, Side::Bottom).delay(500))
                    .on_click(cx.listener(|hero, _, window, cx| hero.toggle_all(window, cx)))
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .size(px(sidebar::ICON_BUTTON - 2.0 * sidebar::BLOCK_PADDING))
                    .items_center()
                    .justify_center()
                    .child(navigation::checkbox(self.all_selected(), cx)),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(counted(SELECTED, count, cx)),
            );
        let delete = div()
            .id("session-selection-delete")
            .flex()
            .flex_none()
            .items_center()
            .h(px(sidebar::ICON_BUTTON))
            .px(px(sidebar::INLINE_PADDING))
            .rounded(px(radius::SM))
            .text_xs()
            .text_color(p.alias_state_error_primary)
            .when(count == 0, |button| button.opacity(0.4))
            .when(count > 0, |button| {
                button
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|hero, _, window, cx| hero.request_delete_selected(window, cx)))
            })
            .child(local_copy(DELETE, cx));
        let restore = count > 0
            && selection
                .iter()
                .all(|id| self.sessions.archived.contains(id.as_ref()));
        let archive_label = if restore {
            super::session_menu::unarchive_label(cx)
        } else {
            cx.t(dsh_ui_prelude::locale::ns::WORKSPACE, "menu.archiveSession")
        };
        let archive = icon_button(
            "session-selection-archive",
            if restore { "unarchive-outline" } else { "archive-outline" },
            14.0,
            cx,
        )
        .relative()
        .child(hint("session-selection-archive-hint", archive_label, Side::Bottom).delay(500))
        .when(count == 0, |button| button.opacity(0.4))
        .when(count > 0, |button| {
            button.on_click(cx.listener(|hero, _, window, cx| hero.archive_selected(window, cx)))
        });
        let cancel_label = local_copy(CANCEL, cx);
        let close = icon_button("session-selection-cancel", "close-outline", 14.0, cx)
            .relative()
            .child(hint("session-selection-cancel-hint", cancel_label, Side::Bottom).delay(500))
            .on_click(cx.listener(|hero, _, window, cx| hero.exit_selection(window, cx)));
        Some(
            div()
                .id("session-selection-bar")
                .flex()
                .items_center()
                .gap(px(sidebar::PAINT_INSET))
                .mx(px(sidebar::INLINE_PADDING))
                .mb(px(sidebar::BLOCK_PADDING))
                .px(px(sidebar::PAINT_INSET))
                .h(px(sidebar::ICON_BUTTON + 2.0 * sidebar::PAINT_INSET))
                .rounded(px(sidebar::ROW_RADIUS))
                .bg(p.alias_interactive_bg_hover)
                .child(select_all)
                .child(archive)
                .child(delete)
                .child(close)
                .into_any_element(),
        )
    }
}
