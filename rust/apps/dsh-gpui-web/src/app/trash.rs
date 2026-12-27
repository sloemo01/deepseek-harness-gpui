//! Session trash: the sidebar launcher's count, the full-page Trash panel with
//! selection, restore and permanent deletion, and the toasts that undo a delete.
//!
//! The Host keeps trashed sessions (`session/trashList`), restores them
//! (`session/restore*`) and removes them for good (`session/purge*`); this
//! module only presents them.

use std::collections::BTreeSet;

use dsh_ui_prelude::components::icon_button;
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::{conversation, radius, sidebar, states};
use dsh_ui_prelude::{ActiveTheme, Locale, Localize, icons::icon, locale::ns, navigation};
use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use serde::Deserialize;
use serde_json::json;

use dsh_client_ui_plugin_manager::units::u151a::style::{page, page_inline_inset};

use super::Hero;
use super::session_menu::{DialogTarget, local_copy};
use super::sessions::SessionSummary;
use crate::transport;

const MS_PER_MINUTE: i64 = 60_000;
const MS_PER_HOUR: i64 = 60 * MS_PER_MINUTE;
const MS_PER_DAY: i64 = 24 * MS_PER_HOUR;

/// Days shown before the Host's configured retention has been read.
const DEFAULT_RETENTION_DAYS: u32 = 30;

/// Defines one locale table in the order the other client tables use.
macro_rules! table {
    ($name:ident, $zh:expr, $en:expr, $ja:expr, $es:expr, $fr:expr, $de:expr, $ru:expr, $pt:expr) => {
        pub(super) const $name: &[(Locale, &str)] = &[
            (Locale::Zh, $zh),
            (Locale::En, $en),
            (Locale::Ja, $ja),
            (Locale::Es, $es),
            (Locale::Fr, $fr),
            (Locale::De, $de),
            (Locale::Ru, $ru),
            (Locale::Pt, $pt),
        ];
    };
}

table!(TRASH, "回收站", "Trash", "ゴミ箱", "Papelera", "Corbeille", "Papierkorb", "Корзина", "Lixeira");
table!(
    PAGE_DESC,
    "已删除的会话将保留 {days} 天，之后永久删除。",
    "Deleted sessions are kept for {days} days, then removed permanently.",
    "削除したセッションは {days} 日間保持され、その後完全に削除されます。",
    "Las sesiones eliminadas se conservan {days} días y después se borran de forma permanente.",
    "Les sessions supprimées sont conservées {days} jours, puis supprimées définitivement.",
    "Gelöschte Sitzungen werden {days} Tage aufbewahrt und danach endgültig entfernt.",
    "Удалённые сеансы хранятся {days} дн., после чего удаляются навсегда.",
    "As sessões excluídas são mantidas por {days} dias e depois removidas permanentemente."
);
table!(
    EMPTY_TITLE,
    "回收站是空的",
    "Trash is empty",
    "ゴミ箱は空です",
    "La papelera está vacía",
    "La corbeille est vide",
    "Der Papierkorb ist leer",
    "Корзина пуста",
    "A lixeira está vazia"
);
table!(
    EMPTY_DESC,
    "已删除的会话会显示在这里。",
    "Deleted sessions appear here.",
    "削除したセッションはここに表示されます。",
    "Las sesiones eliminadas aparecerán aquí.",
    "Les sessions supprimées apparaissent ici.",
    "Gelöschte Sitzungen erscheinen hier.",
    "Удалённые сеансы появятся здесь.",
    "As sessões excluídas aparecem aqui."
);
table!(RESTORE, "恢复", "Restore", "復元", "Restaurar", "Restaurer", "Wiederherstellen", "Восстановить", "Restaurar");
table!(
    DELETE_FOREVER,
    "永久删除",
    "Delete forever",
    "完全に削除",
    "Eliminar para siempre",
    "Supprimer définitivement",
    "Endgültig löschen",
    "Удалить навсегда",
    "Excluir permanentemente"
);
table!(
    RESTORE_ALL,
    "全部恢复",
    "Restore all",
    "すべて復元",
    "Restaurar todo",
    "Tout restaurer",
    "Alle wiederherstellen",
    "Восстановить все",
    "Restaurar tudo"
);
table!(
    EMPTY_TRASH,
    "清空回收站",
    "Empty trash",
    "ゴミ箱を空にする",
    "Vaciar papelera",
    "Vider la corbeille",
    "Papierkorb leeren",
    "Очистить корзину",
    "Esvaziar lixeira"
);
table!(
    DELETED_NOW,
    "刚刚删除",
    "Deleted just now",
    "たった今削除",
    "Eliminada ahora mismo",
    "Supprimée à l’instant",
    "Gerade gelöscht",
    "Удалено только что",
    "Excluída agora mesmo"
);
table!(
    DELETED_MINUTES,
    "删除于 {count} 分钟前",
    "Deleted {count} min ago",
    "{count} 分前に削除",
    "Eliminada hace {count} min",
    "Supprimée il y a {count} min",
    "Vor {count} Min. gelöscht",
    "Удалено {count} мин. назад",
    "Excluída há {count} min"
);
table!(
    DELETED_HOURS,
    "删除于 {count} 小时前",
    "Deleted {count} h ago",
    "{count} 時間前に削除",
    "Eliminada hace {count} h",
    "Supprimée il y a {count} h",
    "Vor {count} Std. gelöscht",
    "Удалено {count} ч назад",
    "Excluída há {count} h"
);
table!(
    DELETED_DAYS,
    "删除于 {count} 天前",
    "Deleted {count} d ago",
    "{count} 日前に削除",
    "Eliminada hace {count} d",
    "Supprimée il y a {count} j",
    "Vor {count} T. gelöscht",
    "Удалено {count} дн. назад",
    "Excluída há {count} d"
);
table!(
    LEFT_SOON,
    "即将删除",
    "Removing soon",
    "まもなく削除",
    "Se eliminará pronto",
    "Suppression imminente",
    "Wird bald entfernt",
    "Скоро будет удалено",
    "Será removida em breve"
);
table!(
    LEFT_ONE,
    "还剩 1 天",
    "1 day left",
    "残り 1 日",
    "Queda 1 día",
    "Il reste 1 jour",
    "Noch 1 Tag",
    "Остался 1 дн.",
    "Resta 1 dia"
);
table!(
    LEFT_MANY,
    "还剩 {count} 天",
    "{count} days left",
    "残り {count} 日",
    "Quedan {count} días",
    "Il reste {count} jours",
    "Noch {count} Tage",
    "Осталось {count} дн.",
    "Restam {count} dias"
);
table!(
    PURGE_ONE_TITLE,
    "永久删除会话",
    "Delete session forever",
    "セッションを完全に削除",
    "Eliminar sesión para siempre",
    "Supprimer la session définitivement",
    "Sitzung endgültig löschen",
    "Удалить сеанс навсегда",
    "Excluir sessão permanentemente"
);
table!(
    PURGE_ONE_DESC,
    "“{name}”及其子代理的记录将被永久删除。工作区中的文件不受影响。此操作无法撤销。",
    "“{name}” and its subagents will be permanently deleted. Files in the workspace are not affected. This cannot be undone.",
    "「{name}」とそのサブエージェントは完全に削除されます。ワークスペースのファイルには影響しません。この操作は元に戻せません。",
    "«{name}» y sus subagentes se eliminarán de forma permanente. Los archivos del espacio de trabajo no se verán afectados. Esta acción no se puede deshacer.",
    "« {name} » et ses sous-agents seront définitivement supprimés. Les fichiers de l’espace de travail ne sont pas concernés. Cette action est irréversible.",
    "„{name}“ und die zugehörigen Subagenten werden endgültig gelöscht. Dateien im Arbeitsbereich sind nicht betroffen. Dies kann nicht rückgängig gemacht werden.",
    "«{name}» и его субагенты будут удалены навсегда. Файлы рабочей области не затрагиваются. Это действие нельзя отменить.",
    "“{name}” e seus subagentes serão excluídos permanentemente. Os arquivos do espaço de trabalho não são afetados. Esta ação não pode ser desfeita."
);
table!(
    PURGE_MANY_TITLE,
    "永久删除 {count} 个会话",
    "Delete {count} sessions forever",
    "{count} 件のセッションを完全に削除",
    "Eliminar {count} sesiones para siempre",
    "Supprimer {count} sessions définitivement",
    "{count} Sitzungen endgültig löschen",
    "Удалить сеансы навсегда ({count})",
    "Excluir {count} sessões permanentemente"
);
table!(
    PURGE_MANY_DESC,
    "{count} 个会话及其子代理的记录将被永久删除。工作区中的文件不受影响。此操作无法撤销。",
    "{count} sessions and their subagents will be permanently deleted. Files in the workspace are not affected. This cannot be undone.",
    "{count} 件のセッションとそのサブエージェントは完全に削除されます。ワークスペースのファイルには影響しません。この操作は元に戻せません。",
    "{count} sesiones y sus subagentes se eliminarán de forma permanente. Los archivos del espacio de trabajo no se verán afectados. Esta acción no se puede deshacer.",
    "{count} sessions et leurs sous-agents seront définitivement supprimés. Les fichiers de l’espace de travail ne sont pas concernés. Cette action est irréversible.",
    "{count} Sitzungen und die zugehörigen Subagenten werden endgültig gelöscht. Dateien im Arbeitsbereich sind nicht betroffen. Dies kann nicht rückgängig gemacht werden.",
    "Сеансы ({count}) и их субагенты будут удалены навсегда. Файлы рабочей области не затрагиваются. Это действие нельзя отменить.",
    "{count} sessões e seus subagentes serão excluídos permanentemente. Os arquivos do espaço de trabalho não são afetados. Esta ação não pode ser desfeita."
);
table!(
    EMPTY_DESC_DIALOG,
    "回收站中的全部 {count} 个会话将被永久删除。工作区中的文件不受影响。此操作无法撤销。",
    "All {count} sessions in the trash will be permanently deleted. Files in the workspace are not affected. This cannot be undone.",
    "ゴミ箱内の {count} 件のセッションがすべて完全に削除されます。ワークスペースのファイルには影響しません。この操作は元に戻せません。",
    "Las {count} sesiones de la papelera se eliminarán de forma permanente. Los archivos del espacio de trabajo no se verán afectados. Esta acción no se puede deshacer.",
    "Les {count} sessions de la corbeille seront définitivement supprimées. Les fichiers de l’espace de travail ne sont pas concernés. Cette action est irréversible.",
    "Alle {count} Sitzungen im Papierkorb werden endgültig gelöscht. Dateien im Arbeitsbereich sind nicht betroffen. Dies kann nicht rückgängig gemacht werden.",
    "Все сеансы в корзине ({count}) будут удалены навсегда. Файлы рабочей области не затрагиваются. Это действие нельзя отменить.",
    "Todas as {count} sessões da lixeira serão excluídas permanentemente. Os arquivos do espaço de trabalho não são afetados. Esta ação não pode ser desfeita."
);
table!(
    RESTORED_ONE,
    "已恢复会话",
    "Session restored",
    "セッションを復元しました",
    "Sesión restaurada",
    "Session restaurée",
    "Sitzung wiederhergestellt",
    "Сеанс восстановлен",
    "Sessão restaurada"
);
table!(
    RESTORED_MANY,
    "已恢复 {count} 个会话",
    "Restored {count} sessions",
    "{count} 件のセッションを復元しました",
    "Se restauraron {count} sesiones",
    "{count} sessions restaurées",
    "{count} Sitzungen wiederhergestellt",
    "Восстановлено сеансов: {count}",
    "{count} sessões restauradas"
);
table!(OPEN, "打开", "Open", "開く", "Abrir", "Ouvrir", "Öffnen", "Открыть", "Abrir");
table!(
    MOVED_ONE,
    "已将会话移至回收站",
    "Moved session to Trash",
    "セッションをゴミ箱に移動しました",
    "Sesión movida a la Papelera",
    "Session déplacée vers la corbeille",
    "Sitzung in den Papierkorb verschoben",
    "Сеанс перемещён в корзину",
    "Sessão movida para a lixeira"
);
table!(
    MOVED_MANY,
    "已将 {count} 个会话移至回收站",
    "Moved {count} sessions to Trash",
    "{count} 件のセッションをゴミ箱に移動しました",
    "Se movieron {count} sesiones a la Papelera",
    "{count} sessions déplacées vers la corbeille",
    "{count} Sitzungen in den Papierkorb verschoben",
    "Сеансов перемещено в корзину: {count}",
    "{count} sessões movidas para a lixeira"
);
table!(UNDO, "撤销", "Undo", "元に戻す", "Deshacer", "Annuler", "Rückgängig", "Отменить", "Desfazer");
table!(
    PURGED_ONE,
    "已永久删除会话",
    "Session deleted forever",
    "セッションを完全に削除しました",
    "Sesión eliminada para siempre",
    "Session supprimée définitivement",
    "Sitzung endgültig gelöscht",
    "Сеанс удалён навсегда",
    "Sessão excluída permanentemente"
);
table!(
    PURGED_MANY,
    "已永久删除 {count} 个会话",
    "Deleted {count} sessions forever",
    "{count} 件のセッションを完全に削除しました",
    "Se eliminaron {count} sesiones para siempre",
    "{count} sessions supprimées définitivement",
    "{count} Sitzungen endgültig gelöscht",
    "Удалено навсегда сеансов: {count}",
    "{count} sessões excluídas permanentemente"
);
table!(
    TRASH_FAILED,
    "无法更新回收站",
    "Could not update the trash",
    "ゴミ箱を更新できませんでした",
    "No se pudo actualizar la papelera",
    "Impossible de mettre à jour la corbeille",
    "Der Papierkorb konnte nicht aktualisiert werden",
    "Не удалось обновить корзину",
    "Não foi possível atualizar a lixeira"
);
table!(
    UNTITLED,
    "未命名会话",
    "Untitled session",
    "無題のセッション",
    "Sesión sin título",
    "Session sans titre",
    "Unbenannte Sitzung",
    "Сеанс без названия",
    "Sessão sem título"
);

/// Text of `table` in the active language with `{count}` replaced.
pub(super) fn counted(
    table: &'static [(Locale, &'static str)],
    count: usize,
    cx: &gpui::App,
) -> SharedString {
    local_copy(table, cx)
        .replace("{count}", &count.to_string())
        .into()
}

/// `session/trashList` row.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrashRowWire {
    session_id: SharedString,
    trashed_at_ms: i64,
    workspace_title: Option<String>,
    workspace_path: Option<String>,
    summary: SessionSummary,
}

/// `session/trashList` result.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrashListWire {
    items: Vec<TrashRowWire>,
    retention_days: u32,
    now_ms: i64,
}

/// One trashed session as the page lists it.
pub(super) struct TrashItem {
    id: SharedString,
    title: Option<SharedString>,
    workspace: String,
    trashed_at_ms: i64,
}

/// Trash contents, the page selection and the focus that routes its keys.
pub(super) struct TrashState {
    items: Vec<TrashItem>,
    retention_days: u32,
    /// Host clock minus browser clock when the list was read, in milliseconds.
    skew_ms: i64,
    selection: BTreeSet<SharedString>,
    /// Row last checked without Shift, the start of a Shift range.
    anchor: Option<usize>,
    loading: bool,
    /// The last read failed, so `items` may be out of date.
    failed: bool,
    stale: bool,
    focus: Option<FocusHandle>,
}

impl Default for TrashState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            retention_days: DEFAULT_RETENTION_DAYS,
            skew_ms: 0,
            selection: BTreeSet::new(),
            anchor: None,
            loading: false,
            failed: false,
            stale: false,
            focus: None,
        }
    }
}

impl TrashState {
    /// Sessions in the trash.
    pub(super) fn len(&self) -> usize {
        self.items.len()
    }

    /// Days the Host keeps a trashed session.
    pub(super) fn retention_days(&self) -> u32 {
        self.retention_days
    }

    /// Browser clock corrected to the Host clock.
    fn now(&self) -> i64 {
        crate::platform::date_now() as i64 + self.skew_ms
    }

    /// Unchecks every row.
    pub(super) fn selection_clear(&mut self) {
        self.selection.clear();
        self.anchor = None;
    }
}

/// Trailing text of the "deleted … · … left" line.
fn age_label(trashed_at_ms: i64, now_ms: i64, cx: &gpui::App) -> SharedString {
    let age = (now_ms - trashed_at_ms).max(0);
    if age < MS_PER_MINUTE {
        local_copy(DELETED_NOW, cx)
    } else if age < MS_PER_HOUR {
        counted(DELETED_MINUTES, (age / MS_PER_MINUTE) as usize, cx)
    } else if age < MS_PER_DAY {
        counted(DELETED_HOURS, (age / MS_PER_HOUR) as usize, cx)
    } else {
        counted(DELETED_DAYS, (age / MS_PER_DAY) as usize, cx)
    }
}

/// Days left before the automatic purge, rounded up.
fn left_label(trashed_at_ms: i64, now_ms: i64, retention_days: u32, cx: &gpui::App) -> SharedString {
    let remaining = trashed_at_ms + i64::from(retention_days) * MS_PER_DAY - now_ms;
    match (remaining + MS_PER_DAY - 1).div_euclid(MS_PER_DAY) {
        days if days <= 0 => local_copy(LEFT_SOON, cx),
        1 => local_copy(LEFT_ONE, cx),
        days => counted(LEFT_MANY, days as usize, cx),
    }
}

/// Result of a restore or purge call.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BulkResult {
    #[serde(default)]
    restored: Vec<String>,
    #[serde(default)]
    deleted: Vec<String>,
    #[serde(default)]
    failed: Vec<serde_json::Value>,
}

impl Hero {
    /// Re-reads the trash; the sidebar count and the page follow it.
    pub(super) fn refresh_trash(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.trash.loading {
            self.trash.stale = true;
            return;
        }
        self.trash.loading = true;
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary_within::<TrashListWire>("session/trashList", json!({}), transport::LIST_BYTES).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.trash.loading = false;
                hero.trash.failed = result.is_err();
                match result {
                    Ok(list) => {
                        hero.trash.retention_days = list.retention_days;
                        hero.trash.skew_ms = list.now_ms - crate::platform::date_now() as i64;
                        hero.trash.items = list
                            .items
                            .into_iter()
                            .map(|row| TrashItem {
                                title: row.summary.title().cloned(),
                                workspace: row
                                    .workspace_title
                                    .filter(|title| !title.is_empty())
                                    .or(row.workspace_path)
                                    .unwrap_or_default(),
                                trashed_at_ms: row.trashed_at_ms,
                                id: row.session_id,
                            })
                            .collect();
                        let items = &hero.trash.items;
                        hero.trash
                            .selection
                            .retain(|id| items.iter().any(|item| &item.id == id));
                        hero.trash.anchor = None;
                    }
                    Err(error) => log::warn!("session/trashList: {error}"),
                }
                if std::mem::take(&mut hero.trash.stale) {
                    hero.refresh_trash(window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Moves focus to the Trash page so its keys reach it.
    pub(super) fn focus_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self
            .trash
            .focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        window.focus(&handle);
    }

    /// Restores `ids` and reports the count; one restored session offers "Open".
    pub(super) fn restore_sessions(
        &mut self,
        ids: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ids.is_empty() {
            return;
        }
        let args = json!({ "request": { "sessionIds": ids } });
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<BulkResult>("session/restoreMany", args).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                match result {
                    Ok(result) => {
                        for failure in &result.failed {
                            log::warn!("session/restoreMany refused: {failure}");
                        }
                        hero.trash_restored(result.restored, window, cx);
                    }
                    Err(error) => {
                        log::warn!("session/restoreMany: {error}");
                        let label = local_copy(TRASH_FAILED, cx);
                        hero.show_warning_toast(label, window, cx);
                    }
                }
                hero.refresh_trash(window, cx);
                hero.refresh_sessions(window, cx);
            });
        })
        .detach();
    }

    /// "Moved N sessions to Trash" with an Undo link that restores them.
    pub(super) fn show_trashed_toast(
        &mut self,
        ids: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = match ids.len() {
            0 => return,
            1 => local_copy(MOVED_ONE, cx),
            count => counted(MOVED_MANY, count, cx),
        };
        self.show_undo_toast(label, ids, window, cx);
    }

    fn trash_restored(&mut self, restored: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        match restored.as_slice() {
            [] => {}
            [id] => {
                let label = local_copy(RESTORED_ONE, cx);
                self.show_open_toast(label, id.clone().into(), window, cx);
            }
            many => {
                let label = counted(RESTORED_MANY, many.len(), cx);
                self.show_success_toast(label, window, cx);
            }
        }
    }

    /// Permanently deletes `ids` and reports the count.
    pub(super) fn purge_sessions(
        &mut self,
        ids: Vec<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_dialog_busy();
        cx.notify();
        let args = json!({
            "request": { "sessionIds": ids.iter().map(SharedString::as_ref).collect::<Vec<_>>() }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<BulkResult>("session/purgeMany", args).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.sessions.rename = None;
                match result {
                    Ok(result) => {
                        for id in &result.deleted {
                            super::panels::store::forget(id);
                            hero.trash.selection.remove(id.as_str());
                        }
                        for failure in &result.failed {
                            log::warn!("session/purgeMany refused: {failure}");
                        }
                        let label = match result.deleted.len() {
                            0 => None,
                            1 => Some(local_copy(PURGED_ONE, cx)),
                            count => Some(counted(PURGED_MANY, count, cx)),
                        };
                        if let Some(label) = label {
                            hero.show_success_toast(label, window, cx);
                        }
                        if !result.failed.is_empty() {
                            let label = local_copy(TRASH_FAILED, cx);
                            hero.show_warning_toast(label, window, cx);
                        }
                    }
                    Err(error) => {
                        log::warn!("session/purgeMany: {error}");
                        let label = local_copy(TRASH_FAILED, cx);
                        hero.show_warning_toast(label, window, cx);
                    }
                }
                hero.refresh_trash(window, cx);
            });
        })
        .detach();
    }

    /// Opens the confirmation for the checked rows, or for every row when
    /// `all` is set.
    fn request_purge(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<SharedString> = if all {
            self.trash.items.iter().map(|item| item.id.clone()).collect()
        } else {
            self.trash.selection.iter().cloned().collect()
        };
        if ids.is_empty() {
            return;
        }
        let name = match ids.as_slice() {
            [id] => self
                .trash
                .items
                .iter()
                .find(|item| &item.id == id)
                .and_then(|item| item.title.clone())
                .unwrap_or_else(|| local_copy(UNTITLED, cx)),
            _ => SharedString::default(),
        };
        self.open_dialog(DialogTarget::PurgeSessions { ids, name, all }, None, window, cx);
    }

    fn restore_selected(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = if all {
            self.trash.items.iter().map(|item| item.id.to_string()).collect()
        } else {
            self.trash.selection.iter().map(ToString::to_string).collect()
        };
        self.trash.selection.clear();
        self.restore_sessions(ids, window, cx);
    }

    /// Checks or unchecks row `ix`; Shift extends from the last plain click.
    fn click_row(&mut self, ix: usize, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.trash.items.get(ix) else {
            return;
        };
        let id = item.id.clone();
        match (shift, self.trash.anchor) {
            (true, Some(anchor)) => {
                let (from, to) = (anchor.min(ix), anchor.max(ix));
                let range: Vec<SharedString> = self.trash.items[from..=to]
                    .iter()
                    .map(|item| item.id.clone())
                    .collect();
                self.trash.selection.extend(range);
            }
            _ => {
                if !self.trash.selection.remove(&id) {
                    self.trash.selection.insert(id);
                }
                self.trash.anchor = Some(ix);
            }
        }
        self.focus_trash(window, cx);
        cx.notify();
    }

    fn toggle_all_trash(&mut self, cx: &mut Context<Self>) {
        let all = !self.trash.items.is_empty()
            && self
                .trash
                .items
                .iter()
                .all(|item| self.trash.selection.contains(&item.id));
        self.trash.selection.clear();
        if !all {
            self.trash
                .selection
                .extend(self.trash.items.iter().map(|item| item.id.clone()));
        }
        cx.notify();
    }

    fn trash_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        match key {
            "escape" if !self.trash.selection.is_empty() => {
                self.trash.selection.clear();
                self.trash.anchor = None;
                cx.notify();
            }
            "delete" | "backspace" if !self.trash.selection.is_empty() => {
                self.request_purge(false, window, cx)
            }
            _ => {}
        }
    }

    /// The Trash panel replacing the conversation body.
    pub(super) fn trash_page(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let days = self.trash.retention_days.to_string();
        let count = self.trash.items.len();
        let selected = self.trash.selection.len();
        let all = count > 0 && selected == count;
        let focus = self.trash.focus.clone();
        // The column and the heading of the Plugins and Automation tasks pages.
        let inset = page_inline_inset(f32::from(window.viewport_size().width));

        let heading = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .pt(px(page::TOP_INSET))
            .pb(px(24.0))
            .child(
                div()
                    .text_size(px(page::TITLE_FONT))
                    .line_height(px(page::TITLE_LINE))
                    .font_weight(FontWeight::MEDIUM)
                    .child(local_copy(TRASH, cx)),
            )
            .child(
                div()
                    .text_size(px(page::INTRO_FONT))
                    .line_height(px(page::INTRO_LINE))
                    .text_color(p.alias_label_secondary)
                    .child(local_copy(PAGE_DESC, cx).replace("{days}", &days)),
            );

        let text_button = |id: &'static str, label: SharedString, danger: bool, enabled: bool| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .h(px(sidebar::ICON_BUTTON))
                .px(px(sidebar::ROW_PADDING))
                .rounded(px(radius::SM))
                .text_size(px(sidebar::FONT_SIZE))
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
        let any = count > 0;
        let actions = if selected > 0 {
            div()
                .flex()
                .items_center()
                .gap(px(sidebar::PAINT_INSET))
                .child(
                    text_button("trash-restore", local_copy(RESTORE, cx), false, true)
                        .on_click(cx.listener(|hero, _, window, cx| {
                            hero.restore_selected(false, window, cx)
                        })),
                )
                .child(
                    text_button("trash-delete-forever", local_copy(DELETE_FOREVER, cx), true, true)
                        .on_click(cx.listener(|hero, _, window, cx| {
                            hero.request_purge(false, window, cx)
                        })),
                )
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(sidebar::PAINT_INSET))
                .child(
                    text_button("trash-restore-all", local_copy(RESTORE_ALL, cx), false, any)
                        .when(any, |button| {
                            button.on_click(cx.listener(|hero, _, window, cx| {
                                hero.restore_selected(true, window, cx)
                            }))
                        }),
                )
                .child(
                    text_button("trash-empty", local_copy(EMPTY_TRASH, cx), true, any).when(
                        any,
                        |button| {
                            button.on_click(cx.listener(|hero, _, window, cx| {
                                hero.request_purge(true, window, cx)
                            }))
                        },
                    ),
                )
        };
        let toggle_label = if all {
            local_copy(super::session_select::CLEAR_ALL, cx)
        } else {
            local_copy(super::session_select::SELECT_ALL, cx)
        };
        let select_all = div()
            .id("trash-select-all")
            .relative()
            .flex()
            .items_center()
            .h(px(sidebar::ICON_BUTTON))
            .px(px(sidebar::PAINT_INSET))
            .gap(px(sidebar::LABEL_GAP))
            .rounded(px(radius::SM))
            .text_size(px(sidebar::FONT_SIZE))
            .text_color(p.alias_label_secondary)
            .when(any, |row| {
                row.cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .child(hint("trash-select-all-hint", toggle_label, Side::Bottom).delay(500))
                    .on_click(cx.listener(|hero, _, _, cx| hero.toggle_all_trash(cx)))
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .size(px(sidebar::ICON_BUTTON - 2.0 * sidebar::BLOCK_PADDING))
                    .items_center()
                    .justify_center()
                    .child(navigation::checkbox(all, cx)),
            )
            .child(if selected == 0 {
                local_copy(super::session_select::SELECT_ALL, cx)
            } else {
                counted(super::session_select::SELECTED, selected, cx)
            });
        let bar = div()
            .id("trash-bar")
            .flex()
            .items_center()
            .justify_between()
            .mb(px(sidebar::BLOCK_PADDING))
            .px(px(sidebar::PAINT_INSET))
            .h(px(sidebar::ICON_BUTTON + 2.0 * sidebar::PAINT_INSET))
            .rounded(px(sidebar::ROW_RADIUS))
            .bg(p.alias_interactive_bg_hover)
            .child(select_all)
            .child(actions);

        let now = self.trash.now();
        let rows = self
            .trash
            .items
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let checked = self.trash.selection.contains(&item.id);
                let id = item.id.clone();
                let restore_id = item.id.to_string();
                let purge_id = item.id.clone();
                let title = item
                    .title
                    .clone()
                    .unwrap_or_else(|| local_copy(UNTITLED, cx));
                let detail = [
                    item.workspace.clone(),
                    age_label(item.trashed_at_ms, now, cx).to_string(),
                    left_label(item.trashed_at_ms, now, self.trash.retention_days, cx).to_string(),
                ]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
                let group: SharedString = format!("trash-row-{id}").into();
                div()
                    .id(SharedString::from(format!("trash-row-{id}")))
                    .group(group.clone())
                    .flex()
                    .items_center()
                    .gap(px(sidebar::ROW_PADDING))
                    .px(px(sidebar::PAINT_INSET + sidebar::INLINE_PADDING))
                    .py(px(sidebar::BLOCK_PADDING))
                    .rounded(px(sidebar::ROW_RADIUS))
                    .cursor_pointer()
                    .when(checked, |row| row.bg(p.alias_interactive_bg_hover))
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(move |hero, event: &gpui::ClickEvent, window, cx| {
                        hero.click_row(ix, event.modifiers().shift, window, cx)
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .size(px(sidebar::ICON_BUTTON - 2.0 * sidebar::BLOCK_PADDING))
                            .items_center()
                            .justify_center()
                            .child(navigation::checkbox(checked, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(sidebar::FONT_SIZE))
                                    .text_color(p.alias_label_primary)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(states::EMPTY_STATE_FONT_SIZE))
                                    .text_color(p.alias_label_tertiary)
                                    .child(detail),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .when(!dsh_ui_prelude::touch::is(), |buttons| {
                                buttons.invisible().group_hover(group, |style| style.visible())
                            })
                            .child(
                                icon_button(
                                    SharedString::from(format!("trash-restore-{id}")),
                                    "unarchive-outline",
                                    14.0,
                                    cx,
                                )
                                .relative()
                                .child(
                                    hint(
                                        SharedString::from(format!("trash-restore-hint-{id}")),
                                        local_copy(RESTORE, cx),
                                        Side::Bottom,
                                    )
                                    .delay(500),
                                )
                                .on_click(cx.listener(move |hero, _, window, cx| {
                                    cx.stop_propagation();
                                    hero.restore_sessions(vec![restore_id.clone()], window, cx)
                                })),
                            )
                            .child(
                                icon_button(
                                    SharedString::from(format!("trash-purge-{id}")),
                                    "trash-outline",
                                    14.0,
                                    cx,
                                )
                                .relative()
                                .text_color(p.alias_state_error_primary)
                                .child(
                                    hint(
                                        SharedString::from(format!("trash-purge-hint-{id}")),
                                        local_copy(DELETE_FOREVER, cx),
                                        Side::Bottom,
                                    )
                                    .delay(500),
                                )
                                .on_click(cx.listener(move |hero, _, window, cx| {
                                    cx.stop_propagation();
                                    hero.trash.selection.clear();
                                    hero.trash.selection.insert(purge_id.clone());
                                    hero.request_purge(false, window, cx)
                                })),
                            ),
                    )
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        let body = if count == 0 {
            // "Empty" only when the Host said so.
            let (title, detail) = if self.trash.loading {
                (cx.t(ns::COMMON, "loading"), None)
            } else if self.trash.failed {
                (cx.t(ns::COMMON, "load.failed"), None)
            } else {
                (local_copy(EMPTY_TITLE, cx), Some(local_copy(EMPTY_DESC, cx)))
            };
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(states::EMPTY_STATE_GAP))
                .mt(px(states::EMPTY_STATE_MARGIN_TOP))
                .px(px(states::EMPTY_STATE_PADDING_X))
                .text_size(px(states::EMPTY_STATE_FONT_SIZE))
                .line_height(px(states::EMPTY_STATE_LINE_HEIGHT))
                .text_color(p.alias_label_tertiary)
                .child(
                    div()
                        .mb(px(states::EMPTY_STATE_ICON_MARGIN_BOTTOM))
                        .child(icon("trash-outline").size(states::EMPTY_STATE_ICON)),
                )
                .child(
                    div()
                        .text_color(p.alias_label_secondary)
                        .child(title),
                )
                .children(detail.map(|detail| div().child(detail)))
                .into_any_element()
        } else {
            div()
                .id("trash-list")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(px(conversation::HERO_STACK_GAP))
                .children(rows)
                .into_any_element()
        };

        let column = div()
            .flex()
            .flex_col()
            .size_full()
            .max_w(px(page::CONTENT_MAX_WIDTH + 2.0 * inset))
            .px(px(inset))
            .child(heading)
            .child(bar)
            .child(body);
        let mut page = div()
            .id("trash-page")
            .flex()
            .justify_center()
            .size_full()
            .child(column)
            .on_key_down(cx.listener(|hero, event: &KeyDownEvent, window, cx| {
                hero.trash_key(event.keystroke.key.as_str(), window, cx)
            }));
        if let Some(focus) = &focus {
            page = page.track_focus(focus);
        }
        page.into_any_element()
    }
}
