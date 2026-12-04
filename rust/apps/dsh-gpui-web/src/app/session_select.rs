//! Sidebar selection mode: check several sessions and delete them with one
//! `session/deleteMany` call after a confirmation dialog.

use std::collections::BTreeSet;

use dsh_ui_prelude::{ActiveTheme, Locale, Localize, icon};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use serde::Deserialize;
use serde_json::json;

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

const SELECTED: &[(Locale, &str)] = &[
    (Locale::Zh, "已选择 {count} 个"),
    (Locale::En, "{count} selected"),
    (Locale::Ja, "{count} 件選択中"),
    (Locale::Es, "{count} seleccionadas"),
    (Locale::Fr, "{count} sélectionnée(s)"),
    (Locale::De, "{count} ausgewählt"),
    (Locale::Ru, "Выбрано: {count}"),
    (Locale::Pt, "{count} selecionada(s)"),
];

const SELECT_ALL: &[(Locale, &str)] = &[
    (Locale::Zh, "全选"),
    (Locale::En, "Select all"),
    (Locale::Ja, "すべて選択"),
    (Locale::Es, "Seleccionar todo"),
    (Locale::Fr, "Tout sélectionner"),
    (Locale::De, "Alle auswählen"),
    (Locale::Ru, "Выбрать все"),
    (Locale::Pt, "Selecionar tudo"),
];

const CLEAR_ALL: &[(Locale, &str)] = &[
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
        "{count} 个会话及其子代理的记录将被永久删除，正在运行的任务会停止。工作区中的文件不受影响。此操作无法撤销。",
    ),
    (
        Locale::En,
        "{count} sessions and their subagents will be permanently deleted, and anything still running will stop. Files in the workspace are not affected. This cannot be undone.",
    ),
    (
        Locale::Ja,
        "{count} 件のセッションとそのサブエージェントは完全に削除され、実行中の処理は停止します。ワークスペースのファイルには影響しません。この操作は元に戻せません。",
    ),
    (
        Locale::Es,
        "{count} sesiones y sus subagentes se eliminarán de forma permanente y se detendrá todo lo que esté en ejecución. Los archivos del espacio de trabajo no se verán afectados. Esta acción no se puede deshacer.",
    ),
    (
        Locale::Fr,
        "{count} sessions et leurs sous-agents seront définitivement supprimés, et tout ce qui est en cours s’arrêtera. Les fichiers de l’espace de travail ne sont pas concernés. Cette action est irréversible.",
    ),
    (
        Locale::De,
        "{count} Sitzungen und die zugehörigen Subagenten werden endgültig gelöscht, und alles, was noch läuft, wird beendet. Dateien im Arbeitsbereich sind nicht betroffen. Dies kann nicht rückgängig gemacht werden.",
    ),
    (
        Locale::Ru,
        "Сеансы ({count}) и их субагенты будут удалены навсегда, а всё, что ещё выполняется, остановится. Файлы рабочей области не затрагиваются. Это действие нельзя отменить.",
    ),
    (
        Locale::Pt,
        "{count} sessões e seus subagentes serão excluídos permanentemente, e tudo o que estiver em execução será interrompido. Os arquivos do espaço de trabalho não são afetados. Esta ação não pode ser desfeita.",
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
pub(super) fn delete_sessions_description(count: usize, cx: &gpui::App) -> SharedString {
    counted(DELETE_SESSIONS_DESC, count, cx)
}

/// `session/deleteMany` result.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteManyResult {
    /// Every removed session, subagents included.
    deleted_session_ids: Vec<String>,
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
                        for id in &result.deleted_session_ids {
                            super::panels::store::forget(id);
                        }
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
                hero.refresh_sessions(window, cx);
                hero.publish_sessions(window, cx);
            });
        })
        .detach();
    }

    /// Bar above the session list in selection mode: count, select all,
    /// delete and cancel.
    pub(super) fn selection_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selection = self.sessions.selection.as_ref()?;
        let p = cx.theme().palette;
        let count = selection.len();
        let button = |id: &'static str, label: SharedString, danger: bool, enabled: bool| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .h(px(24.0))
                .px(px(8.0))
                .rounded(px(8.0))
                .text_size(px(12.0))
                .text_color(if danger {
                    p.alias_state_error_primary
                } else {
                    p.alias_label_primary
                })
                .when(!enabled, |button| button.opacity(0.4))
                .when(enabled, |button| {
                    button
                        .cursor_pointer()
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                })
                .child(label)
        };
        let toggle_all_label = if self.all_selected() {
            local_copy(CLEAR_ALL, cx)
        } else {
            local_copy(SELECT_ALL, cx)
        };
        Some(
            div()
                .id("session-selection-bar")
                .flex()
                .items_center()
                .gap(px(2.0))
                .mx(px(8.0))
                .mb(px(4.0))
                .px(px(6.0))
                .h(px(32.0))
                .rounded(px(10.0))
                .bg(p.alias_interactive_bg_hover)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(12.0))
                        .text_color(p.alias_label_secondary)
                        .child(icon("check-circle-outline").size(14.0).color(p.alias_label_secondary))
                        .child(counted(SELECTED, count, cx)),
                )
                .child(
                    button(
                        "session-selection-all",
                        toggle_all_label,
                        false,
                        !self.sessions.selectable.is_empty(),
                    )
                    .on_click(cx.listener(|hero, _, window, cx| hero.toggle_all(window, cx))),
                )
                .child(
                    button("session-selection-delete", local_copy(DELETE, cx), true, count > 0)
                        .on_click(cx.listener(|hero, _, window, cx| {
                            hero.request_delete_selected(window, cx)
                        })),
                )
                .child(
                    button("session-selection-cancel", local_copy(CANCEL, cx), false, true)
                        .on_click(
                            cx.listener(|hero, _, window, cx| hero.exit_selection(window, cx)),
                        ),
                )
                .into_any_element(),
        )
    }
}
