//! Sidebar session row actions: pin, archive, read state, rename, and the
//! row `…` menu.
//!
//! Pin and archive go through the Host workspace RPCs; the workspace feed
//! then republishes `pinnedSessionIds` / `archivedSessionIds`, which the
//! sidebar tree reads. Read state follows `sessionStatus/follow`; viewing a
//! session acknowledges its completed turns. The menu mirrors the oracle
//! order: Pin, Rename, Mark as unread, Fork, Copy Session ID, Open in, then Archive.

use dsh_ui_prelude::composer::{ComposerInput, ComposerInputEvent, Draft};
use dsh_ui_prelude::{ActiveTheme, Locale, Localize, icon, locale::ns};
use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, KeyDownEvent, MouseButton, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::sessions::ReadState;

use super::{Hero, menu};
use crate::transport;

/// Copy `text`, and tell whether that worked. The copying starts with the
/// call: a browser allows it only while a click is handled.
pub(super) fn copy_text(text: &str) -> impl Future<Output = bool> + use<> {
    #[cfg(not(target_arch = "wasm32"))]
    let copied = std::future::ready(crate::platform::copy_text(text));
    #[cfg(target_arch = "wasm32")]
    let copied = {
        let copied = gpui_platform::web::copy_text(text);
        async move { copied.await.unwrap_or(false) }
    };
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

/// Copy for permanent deletion, which the oracle does not offer.
pub(super) const DELETE_SESSION: &[(Locale, &str)] = &[
    (Locale::Zh, "删除会话"),
    (Locale::En, "Delete session"),
    (Locale::Ja, "セッションを削除"),
    (Locale::Es, "Eliminar sesión"),
    (Locale::Fr, "Supprimer la session"),
    (Locale::De, "Sitzung löschen"),
    (Locale::Ru, "Удалить сеанс"),
    (Locale::Pt, "Excluir sessão"),
];

const DELETE_SESSION_DESC: &[(Locale, &str)] = &[
    (
        Locale::Zh,
        "“{name}”将移至回收站，{days} 天内可以恢复，之后将被永久删除。正在运行的任务会停止。工作区中的文件不受影响。",
    ),
    (
        Locale::En,
        "“{name}” moves to Trash and anything still running will stop. You can restore it for {days} days, then it is deleted permanently. Files in the workspace are not affected.",
    ),
    (
        Locale::Ja,
        "「{name}」はゴミ箱に移動し、実行中の処理は停止します。{days} 日間は復元でき、その後は完全に削除されます。ワークスペースのファイルには影響しません。",
    ),
    (
        Locale::Es,
        "«{name}» se moverá a la Papelera y se detendrá todo lo que esté en ejecución. Podrás restaurarla durante {days} días; después se eliminará de forma permanente. Los archivos del espacio de trabajo no se verán afectados.",
    ),
    (
        Locale::Fr,
        "« {name} » sera déplacée vers la corbeille et tout ce qui est en cours s’arrêtera. Vous pouvez la restaurer pendant {days} jours, puis elle sera supprimée définitivement. Les fichiers de l’espace de travail ne sont pas concernés.",
    ),
    (
        Locale::De,
        "„{name}“ wird in den Papierkorb verschoben und alles, was noch läuft, wird beendet. Du kannst die Sitzung {days} Tage lang wiederherstellen, danach wird sie endgültig gelöscht. Dateien im Arbeitsbereich sind nicht betroffen.",
    ),
    (
        Locale::Ru,
        "«{name}» будет перемещён в корзину, а всё, что ещё выполняется, остановится. Его можно восстановить в течение {days} дн., после чего он будет удалён навсегда. Файлы рабочей области не затрагиваются.",
    ),
    (
        Locale::Pt,
        "“{name}” será movida para a lixeira e tudo o que estiver em execução será interrompido. Você pode restaurá-la por {days} dias; depois ela será excluída permanentemente. Os arquivos do espaço de trabalho não são afetados.",
    ),
];

const DELETE_SESSION_FAILED: &[(Locale, &str)] = &[
    (Locale::Zh, "无法删除会话"),
    (Locale::En, "Could not delete the session"),
    (Locale::Ja, "セッションを削除できませんでした"),
    (Locale::Es, "No se pudo eliminar la sesión"),
    (Locale::Fr, "Impossible de supprimer la session"),
    (Locale::De, "Die Sitzung konnte nicht gelöscht werden"),
    (Locale::Ru, "Не удалось удалить сеанс"),
    (Locale::Pt, "Não foi possível excluir a sessão"),
];

pub(super) fn unarchive_label(cx: &gpui::App) -> SharedString {
    local_copy(UNARCHIVE_SESSION, cx)
}

/// `table`'s text in the active language, or in English when it has none.
pub(super) fn local_copy(table: &'static [(Locale, &'static str)], cx: &gpui::App) -> SharedString {
    let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
    let find = |locale| table.iter().find(|(l, _)| *l == locale).map(|(_, t)| *t);
    SharedString::from(
        find(locale)
            .or_else(|| find(Locale::En))
            .unwrap_or_default(),
    )
}

/// Membership comes from workspace/follow, never the filtered sidebar rows.
fn can_archive_members(members: &[String], archived: &std::collections::HashSet<String>) -> bool {
    members.iter().any(|id| !archived.contains(id))
}

fn workspace_archive_request(workspace: &str) -> (&'static str, Value) {
    ("workspace/archiveAllSessions", json!({ "request": { "workspaceId": workspace } }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceArchiveReply {
    newly_archived_session_ids: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum WorkspaceArchiveOutcome {
    Archived { ids: Vec<String>, clear_main: bool },
    Active(usize),
    Failed,
}

fn workspace_archive_outcome(
    result: Result<Option<WorkspaceArchiveReply>, transport::UnaryFailure>,
    current: Option<&str>,
) -> WorkspaceArchiveOutcome {
    match result {
        Ok(Some(reply)) => {
            let ids = reply.newly_archived_session_ids;
            let clear_main = current.is_some_and(|session| ids.iter().any(|id| id == session));
            WorkspaceArchiveOutcome::Archived { ids, clear_main }
        }
        Err(transport::UnaryFailure::Remote(error))
            if error.get("code").and_then(Value::as_str) == Some("workspace/sessions-active") =>
        {
            error.pointer("/details/sessions").and_then(Value::as_array)
                .map_or(WorkspaceArchiveOutcome::Failed, |sessions| {
                    WorkspaceArchiveOutcome::Active(sessions.len())
                })
        }
        _ => WorkspaceArchiveOutcome::Failed,
    }
}

/// What the open sidebar dialog acts on.
#[derive(Clone)]
pub(super) enum DialogTarget {
    RenameSession(SharedString),
    RenameWorkspace(SharedString),
    DeleteWorkspace {
        id: SharedString,
        name: SharedString,
    },
    DeleteSession {
        id: SharedString,
        name: SharedString,
    },
    /// Two or more sessions checked in selection mode.
    DeleteSessions(Vec<SharedString>),
    /// Permanent deletion from the Trash page: the checked sessions, or every
    /// trashed one when `all`. `name` is the title when there is one session.
    PurgeSessions {
        ids: Vec<SharedString>,
        name: SharedString,
        all: bool,
    },
    /// The Host refused to archive a session that still has work running.
    StopAndArchive {
        id: SharedString,
        name: SharedString,
        activity: Vec<RunningWork>,
    },
}

/// One kind of work the Host named in its refusal.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(super) struct RunningWork {
    kind: String,
    #[serde(default)]
    items: Vec<RunningItem>,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
struct RunningItem {
    id: String,
    label: Option<String>,
}

/// The work that keeps a session from being archived, when that is why the
/// Host refused.
fn active_session_refusal(error: &transport::UnaryFailure) -> Option<Vec<RunningWork>> {
    let transport::UnaryFailure::Remote(error) = error else {
        return None;
    };
    if error.get("code").and_then(Value::as_str) != Some("workspace/session-active") {
        return None;
    }
    Some(
        error
            .pointer("/details/activity")
            .and_then(|activity| serde_json::from_value(activity.clone()).ok())
            .unwrap_or_default(),
    )
}

/// The oracle `activityLine`: a family's count and its items' names. A family
/// this dictionary does not know gets the generic line.
fn running_work_line(work: &RunningWork, cx: &gpui::App) -> SharedString {
    let names = work
        .items
        .iter()
        .map(|item| item.label.as_deref().unwrap_or(&item.id))
        .collect::<Vec<_>>()
        .join(&cx.t(ns::WORKSPACE, "archive.confirm.listSeparator"));
    let count = work.items.len().to_string();
    let one = work.items.len() == 1;
    let key = match (work.kind.as_str(), one) {
        ("turn", _) => return cx.t(ns::WORKSPACE, "archive.confirm.turn"),
        ("subagent", true) => "archive.confirm.subagents.one",
        ("subagent", false) => "archive.confirm.subagents.other",
        ("job", true) => "archive.confirm.jobs.one",
        ("job", false) => "archive.confirm.jobs.other",
        ("schedule", true) => "archive.confirm.schedules.one",
        ("schedule", false) => "archive.confirm.schedules.other",
        (_, true) => "archive.confirm.other.one",
        (_, false) => "archive.confirm.other.other",
    };
    cx.t_with(ns::WORKSPACE, key, &[("n", &count), ("names", &names), ("kind", &work.kind)])
}

impl DialogTarget {
    fn deletes(&self) -> bool {
        matches!(
            self,
            Self::DeleteWorkspace { .. }
                | Self::DeleteSession { .. }
                | Self::DeleteSessions(_)
                | Self::PurgeSessions { .. }
                | Self::StopAndArchive { .. }
        )
    }
}

/// Open sidebar dialog: rename (with its field) or delete confirmation.
pub(super) struct RenameDialog {
    target: DialogTarget,
    input: Option<Entity<ComposerInput>>,
    /// Field text when the dialog opened.
    initial: String,
    /// The Host is working on it; the dialog stays open until it answers.
    busy: bool,
    /// Why the Host refused, with the field text it was asked for.
    error: Option<(String, SharedString)>,
    /// Holds focus when there is no field, so Escape reaches the dialog.
    focus: gpui::FocusHandle,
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
    Delete,
}

impl Hero {
    pub(super) fn set_pinned(
        &mut self,
        session: String,
        pinned: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if pinned {
            self.lead_session_order(&session);
        }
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
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary_result::<Value>(
                "workspace/archiveSession",
                json!({ "request": { "sessionId": session } }),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| match result {
                Ok(_) => hero.session_archived(session, false, window, cx),
                Err(error) => {
                    let Some(activity) = active_session_refusal(&error) else {
                        log::warn!("workspace/archiveSession: {error:?}");
                        return;
                    };
                    let name = hero.sessions.title_of(&session).unwrap_or_else(|| session.clone().into());
                    let id = session.into();
                    hero.open_dialog(DialogTarget::StopAndArchive { id, name, activity }, None, window, cx);
                }
            });
        })
        .detach();
    }

    /// Archive the checked sessions one after the other. One that still has work
    /// running stays, and the notice says so.
    pub(super) fn archive_sessions(
        &mut self,
        ids: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |owner, cx| {
            let (mut archived, mut active) = (Vec::new(), 0);
            for id in ids {
                match transport::unary_result::<Value>(
                    "workspace/archiveSession",
                    json!({ "request": { "sessionId": id } }),
                )
                .await
                {
                    Ok(_) => archived.push(id),
                    Err(error) if active_session_refusal(&error).is_some() => active += 1,
                    Err(error) => log::warn!("workspace/archiveSession: {error:?}"),
                }
            }
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.turn.session.as_ref().is_some_and(|open| archived.iter().any(|id| id == open)) {
                    hero.open_session(None, window, cx);
                }
                hero.show_archived_sessions(archived.len(), active, window, cx);
                for id in archived {
                    hero.follow_archive_cleanup(id, false, window, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn show_active_sessions(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let key = if n == 1 { "toast.workspaceSessionsActive.one" } else { "toast.workspaceSessionsActive.other" };
        let text = cx.t_with(ns::WORKSPACE, key, &[("n", &n.to_string())]);
        self.show_held_warning_toast(text, false, 6_000, window, cx);
    }

    /// An archived session leaves the main view and can be brought back from
    /// the notice. `stopped` says its work was stopped first.
    fn session_archived(
        &mut self,
        session: String,
        stopped: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.session.as_deref() == Some(session.as_str()) {
            self.open_session(None, window, cx);
        }
        self.show_archive_toast(session.clone().into(), stopped, window, cx);
        self.follow_archive_cleanup(session, true, window, cx);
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
    pub(super) fn workspace_session_call(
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

    /// Viewing a session in the main chat reads its completed turns, keeping
    /// a manual mark; a side chat leaves them unread.
    pub(super) fn acknowledge_open_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.embedded() {
            return;
        }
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
        let focus = cx.focus_handle();
        if input.is_none() {
            window.focus(&focus);
        }
        self.sessions.rename = Some(RenameDialog {
            target,
            input,
            initial: initial_text,
            busy: false,
            error: None,
            focus,
            _submit: submit,
        });
        cx.notify();
    }

    fn close_rename(&mut self, cx: &mut Context<Self>) {
        if self
            .sessions
            .rename
            .as_ref()
            .is_some_and(|dialog| dialog.busy)
        {
            return;
        }
        self.sessions.rename = None;
        cx.notify();
    }

    /// Marks the open dialog busy while the Host works on it.
    pub(super) fn set_dialog_busy(&mut self) {
        if let Some(dialog) = &mut self.sessions.rename {
            dialog.busy = true;
            dialog.error = None;
        }
    }

    /// Whether the open dialog cannot be confirmed now.
    fn rename_blocked(&self, cx: &gpui::App) -> bool {
        let Some(dialog) = &self.sessions.rename else {
            return true;
        };
        let Some(input) = &dialog.input else {
            return dialog.busy;
        };
        let text = input.read(cx).draft().text().trim().to_owned();
        let unchanged = matches!(dialog.target, DialogTarget::RenameWorkspace(_))
            && text == dialog.initial.trim();
        dialog.busy || text.is_empty() || unchanged
    }

    fn confirm_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rename_blocked(cx) {
            return;
        }
        if let Some(DialogTarget::DeleteSessions(ids)) =
            self.sessions.rename.as_ref().map(|dialog| &dialog.target)
        {
            let ids = ids.clone();
            return self.confirm_delete_sessions(ids, window, cx);
        }
        if let Some(DialogTarget::PurgeSessions { ids, .. }) =
            self.sessions.rename.as_ref().map(|dialog| &dialog.target)
        {
            let ids = ids.clone();
            return self.purge_sessions(ids, window, cx);
        }
        let Some(dialog) = &mut self.sessions.rename else {
            return;
        };
        dialog.busy = true;
        dialog.error = None;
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
            DialogTarget::DeleteSession { id, .. } => (
                "session/delete",
                json!({ "request": { "sessionId": id.as_ref() } }),
            ),
            DialogTarget::StopAndArchive { id, .. } => (
                "workspace/archiveSession",
                json!({ "request": { "sessionId": id.as_ref(), "stopActivity": true } }),
            ),
            DialogTarget::DeleteSessions(_) | DialogTarget::PurgeSessions { .. } => return,
        };
        let archived_session = match &dialog.target {
            DialogTarget::StopAndArchive { id, .. } => Some(id.to_string()),
            _ => None,
        };
        let deleted_session = match &dialog.target {
            DialogTarget::DeleteSession { id, .. } => Some(id.clone()),
            _ => None,
        };
        if let Some(id) = &deleted_session
            && self.turn.session.as_deref() == Some(id.as_ref())
        {
            self.open_session(None, window, cx);
        }
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::call(method, args).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                let refusal = result
                    .as_ref()
                    .err()
                    .filter(|_| deleted_session.is_none())
                    .map(|error| SharedString::from(error.to_string()));
                match (&mut hero.sessions.rename, refusal) {
                    (Some(dialog), Some(refusal)) => {
                        dialog.busy = false;
                        dialog.error = Some((text, refusal));
                    }
                    _ => hero.sessions.rename = None,
                }
                if let Err(error) = result {
                    log::warn!("{method}: {error}");
                    if deleted_session.is_some() {
                        let label = local_copy(DELETE_SESSION_FAILED, cx);
                        hero.show_warning_toast(label, window, cx);
                    }
                } else if let Some(id) = &deleted_session {
                    hero.show_trashed_toast(vec![id.to_string()], window, cx);
                } else if let Some(id) = archived_session {
                    hero.session_archived(id, true, window, cx);
                }
                hero.refresh_trash(window, cx);
                hero.refresh_sessions(window, cx);
            });
        })
        .detach();
    }

    /// Oracle sidebar dialog: 380px card, 28px radius.
    pub(super) fn rename_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.sessions.rename.as_ref()?;
        let p = cx.theme().palette;
        let copy = |key| cx.t(ns::WORKSPACE, key);
        let (title, confirm) = match &dialog.target {
            DialogTarget::RenameSession(_) => (copy("rename.session.title"), copy("rename")),
            DialogTarget::RenameWorkspace(_) => (copy("rename.workspace.title"), copy("rename")),
            DialogTarget::DeleteWorkspace { .. } => (copy("delete.workspace"), cx.t(ns::COMMON, "delete")),
            DialogTarget::DeleteSession { .. } => {
                let label = local_copy(DELETE_SESSION, cx);
                (label.clone(), label)
            }
            DialogTarget::DeleteSessions(ids) => {
                let label = super::session_select::delete_sessions_label(ids.len(), cx);
                (label.clone(), label)
            }
            DialogTarget::PurgeSessions { all: true, .. } => {
                let label = local_copy(super::trash::EMPTY_TRASH, cx);
                (label.clone(), label)
            }
            DialogTarget::PurgeSessions { ids, .. } if ids.len() == 1 => {
                (local_copy(super::trash::PURGE_ONE_TITLE, cx), local_copy(super::trash::DELETE_FOREVER, cx))
            }
            DialogTarget::PurgeSessions { ids, .. } => (
                super::trash::counted(super::trash::PURGE_MANY_TITLE, ids.len(), cx),
                local_copy(super::trash::DELETE_FOREVER, cx),
            ),
            DialogTarget::StopAndArchive { .. } => {
                (copy("archive.confirm.title"), copy("archive.confirm.action"))
            }
        };
        let description = match &dialog.target {
            DialogTarget::DeleteWorkspace { name, .. } => {
                Some(copy("delete.desc").replace("{name}", name))
            }
            DialogTarget::DeleteSession { name, .. } => Some(
                local_copy(DELETE_SESSION_DESC, cx)
                    .replace("{name}", name)
                    .replace("{days}", &self.trash.retention_days().to_string()),
            ),
            DialogTarget::DeleteSessions(ids) => Some(
                super::session_select::delete_sessions_description(
                    ids.len(),
                    self.trash.retention_days(),
                    cx,
                )
                .to_string(),
            ),
            DialogTarget::PurgeSessions { all: true, ids, .. } if ids.len() > 1 => {
                Some(super::trash::counted(super::trash::EMPTY_DESC_DIALOG, ids.len(), cx).to_string())
            }
            DialogTarget::PurgeSessions { ids, name, .. } if ids.len() == 1 => {
                Some(local_copy(super::trash::PURGE_ONE_DESC, cx).replace("{name}", name))
            }
            DialogTarget::PurgeSessions { ids, .. } => {
                Some(super::trash::counted(super::trash::PURGE_MANY_DESC, ids.len(), cx).to_string())
            }
            DialogTarget::StopAndArchive { name, .. } => {
                Some(cx.t_with(ns::WORKSPACE, "archive.confirm.desc", &[("title", name)]).to_string())
            }
            _ => None,
        };
        let has_description = description.is_some();
        let body = match description {
            Some(description) => div()
                .text_size(px(14.0))
                .line_height(px(22.0))
                .text_color(p.alias_label_primary)
                .child(description)
                .into_any_element(),
            None => div()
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
        let danger_confirm = dialog.target.deletes();
        // Stopping a running session deletes nothing.
        let warns = danger_confirm && !matches!(dialog.target, DialogTarget::StopAndArchive { .. });
        let blocked = self.rename_blocked(cx);
        let busy = dialog.busy;
        let typed = dialog
            .input
            .as_ref()
            .map(|input| input.read(cx).draft().text().trim().to_owned())
            .unwrap_or_default();
        let refusal = dialog
            .error
            .as_ref()
            .filter(|(asked, _)| *asked == typed)
            .map(|(_, refusal)| refusal.clone());
        let error = refusal.map(|text| {
            div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_state_error_primary)
                .child(text)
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
                        .when(blocked, |button| {
                            let fill = gpui::Hsla::from(p.alias_label_primary);
                            button.bg(fill.opacity(0.4)).cursor_default()
                        })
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
                        .when(busy, |button| button.opacity(0.3).cursor_default())
                        .when(!busy, |button| {
                            button.hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        })
                })
                .child(label)
        };
        let running = match &dialog.target {
            DialogTarget::StopAndArchive { activity, .. } => Some(
                div()
                    .id("archive-activity")
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .px(px(24.0))
                    .mt(px(12.0))
                    .max_h(px(240.0))
                    .overflow_y_scroll()
                    .child(div().text_size(px(13.0)).line_height(px(20.0)).text_color(p.alias_label_primary).children(
                        activity.iter().map(|work| {
                            div()
                                .flex()
                                .gap(px(8.0))
                                .child(div().flex_none().w(px(10.0)).text_center().child("•"))
                                .child(div().flex_1().min_w_0().child(running_work_line(work, cx)))
                        }),
                    ))
                    .children(busy.then(|| {
                        div()
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_label_secondary)
                            .child(copy("archive.confirm.pending"))
                    })),
            ),
            _ => None,
        };
        let card = div()
            .id("rename-dialog")
            .track_focus(&dialog.focus)
            .flex()
            .flex_col()
            .w(px(380.0))
            .max_w_full()
            .pt(px(22.0))
            .pb(px(24.0))
            .rounded(px(28.0))
            .bg(p.alias_bg_layer_2)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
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
                    .px(px(24.0))
                    .pb(px(12.0))
                    .child(
                        div()
                            // Chrome seats these glyphs one pixel lower than
                            // the 24px line box places them here.
                            .relative()
                            .top(px(1.0))
                            .text_size(px(16.0))
                            .line_height(px(24.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_primary)
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_start()
                            .gap(px(8.0))
                            .when(warns, |row| {
                                row.child(
                                    div()
                                        .debug_selector(|| "dialog-warning".into())
                                        .flex_none()
                                        .mt(px(3.0))
                                        .child(icon("warning-outline").size(18.0).color(p.alias_state_warn_primary)),
                                )
                            })
                            .child(div().min_w_0().child(title)),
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
            .child(div().px(px(24.0)).mt(px(if has_description { 0.0 } else { 8.0 })).child(body))
            .children(running)
            .children(error.map(|error| div().px(px(24.0)).mt(px(8.0)).child(error)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .px(px(24.0))
                    .mt(px(if has_description { 40.0 } else { 20.0 }))
                    .child(
                        button("rename-cancel", cx.t(ns::COMMON, "cancel"), false)
                            .on_click(cx.listener(|hero, _, _, cx| hero.close_rename(cx))),
                    )
                    .child(
                        button("rename-confirm", confirm, true).when(!blocked, |button| {
                            button.on_click(
                                cx.listener(|hero, _, window, cx| hero.confirm_rename(window, cx)),
                            )
                        }),
                    ),
            );
        Some(
            gpui::deferred(
                super::motion::mask("rename-mask", div()
                    .id("rename-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(cx.theme().palette.alias_bg_mask_1)
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|hero, _, _, cx| hero.close_rename(cx)),
                    )
                    .child(super::motion::dialog("rename", card))),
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
        self.close_row_menu();
        let session = session.to_string();
        match action {
            MenuAction::Pin(pinned) => self.set_pinned(session, pinned, window, cx),
            MenuAction::Rename => self.open_rename(session, window, cx),
            MenuAction::MarkUnread(unread) => self.mark_unread(session, unread, window, cx),
            MenuAction::Fork => self.fork_session_id(session, None, window, cx),
            MenuAction::CopyId => {
                let copied = copy_text(&session);
                cx.spawn_in(window, async move |owner, cx| {
                    let copied = copied.await;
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
                .detach()
            }
            MenuAction::Archive => {
                if self.sessions.archived.contains(&session) {
                    self.unarchive_session(session, window, cx);
                } else {
                    self.archive_session(session, window, cx);
                }
            }
            MenuAction::Delete => {
                let name = self
                    .sessions
                    .title_of(&session)
                    .unwrap_or_else(|| cx.t(ns::WORKSPACE, "session.untitled"));
                self.open_dialog(
                    DialogTarget::DeleteSession {
                        id: session.into(),
                        name,
                    },
                    None,
                    window,
                    cx,
                );
            }
        }
        cx.notify();
    }

    /// The owner client waits for authoritative workspace membership. Recheck
    /// on click: a workspace may disappear while its context menu is open.
    fn archive_workspace_sessions(
        &mut self,
        workspace: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.workspace_baseline_ready || self.host_error.is_some()
            || !self.workspaces.iter().any(|row| {
                row.workspace_id == workspace && can_archive_members(&row.session_ids, &self.sessions.archived)
            })
        {
            return;
        }
        let (method, args) = workspace_archive_request(workspace);
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary_result(method, args).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                // Do not close a different conversation opened during the RPC.
                match workspace_archive_outcome(result, hero.turn.session.as_deref()) {
                    WorkspaceArchiveOutcome::Archived { ids, clear_main } => {
                        if clear_main {
                            hero.open_session(None, window, cx);
                        }
                        hero.show_workspace_archive_toast(ids.len(), window, cx);
                        for id in ids {
                            hero.follow_archive_cleanup(id, false, window, cx);
                        }
                    }
                    WorkspaceArchiveOutcome::Active(n) => hero.show_active_sessions(n, window, cx),
                    WorkspaceArchiveOutcome::Failed => {
                        let text = cx.t(ns::WORKSPACE, "toast.workspaceSessionsArchiveFailed");
                        hero.show_warning_toast(text, window, cx);
                    }
                }
            });
        }).detach();
    }

    /// Workspace group menu: Rename, Show in folder, Archive all, then Delete.
    pub(super) fn workspace_menu_content(
        &self,
        workspace: SharedString,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let row = self
            .workspaces
            .iter()
            .find(|row| row.workspace_id == workspace.as_ref())?;
        let localized_default = cx.t(ns::COMMON, "workspace.defaultName");
        let name: SharedString = row.display_title(&localized_default).into();
        let owner = cx.weak_entity();
        let item =
            |key: &'static str,
             glyph: &'static str,
             label: SharedString,
             tone: Option<menu::Tone>,
             run: std::rc::Rc<dyn Fn(&mut Hero, &mut Window, &mut Context<Hero>)>| {
                let owner = owner.clone();
                menu::row(key, glyph, label, Vec::new(), tone, cx).when(
                    tone.is_some(),
                    |row| {
                        row.on_click(move |_, window, cx| {
                            let run = run.clone();
                            let _ = owner.update(cx, |hero, cx| {
                                hero.close_row_menu();
                                run(hero, window, cx);
                                cx.notify();
                            });
                        })
                    },
                )
            };
        let rename_id = workspace.clone();
        let rename_title = row.title.clone();
        let edit_id = workspace.clone();
        let delete_id = workspace.clone();
        let delete_name = name.clone();
        let folder = super::presented::path_target(&row.path);
        let menu = menu::surface(cx)
            .child(item(
                "workspace-menu-rename",
                "edit-outline",
                cx.t(ns::WORKSPACE, "rename"),
                Some(menu::Tone::Normal),
                std::rc::Rc::new(move |hero, window, cx| {
                    hero.open_dialog(
                        DialogTarget::RenameWorkspace(rename_id.clone()),
                        Some(rename_title.clone()),
                        window,
                        cx,
                    )
                }),
            ))
            .when(self.workspace_baseline_ready && self.host_error.is_none(), |menu| {
                menu.child(item(
                    "workspace-menu-edit",
                    "settings-outline",
                    super::workspace_dialog::copy(cx).edit_menu.into(),
                    Some(menu::Tone::Normal),
                    std::rc::Rc::new(move |hero, window, cx| {
                        hero.open_workspace_dialog(edit_id.as_ref(), window, cx);
                    }),
                ))
            })
            .when(!dsh_ui_prelude::touch::is(), |menu| {
                menu.child(item(
                    "workspace-menu-reveal",
                    "folder-open-outline",
                    self.reveal_label(cx),
                    self.turn
                        .presented
                        .host
                        .usable()
                        .then_some(menu::Tone::Normal),
                    std::rc::Rc::new(move |hero, window, cx| {
                        hero.present_action(folder.clone(), true, None, window, cx);
                    }),
                ))
            })
            .when(self.workspace_baseline_ready && self.host_error.is_none(), |menu| {
                menu.child(item(
                    "workspace-menu-archive-all",
                    "archive-outline",
                    cx.t(ns::WORKSPACE, "menu.archiveAllSessions"),
                    can_archive_members(&row.session_ids, &self.sessions.archived)
                        .then_some(menu::Tone::Normal),
                    std::rc::Rc::new(move |hero, window, cx| {
                        hero.archive_workspace_sessions(workspace.as_ref(), window, cx);
                    }),
                ))
            })
            .child(menu::separator(cx))
            .child(item(
                "workspace-menu-delete",
                "trash-outline",
                cx.t(ns::WORKSPACE, "delete.workspace"),
                Some(menu::Tone::Danger),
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
        Some(menu)
    }

    /// The open row menu, anchored below its `…` button.
    pub(super) fn session_menu_content(
        &self,
        session: SharedString,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let pinned = self.sessions.pinned.contains(session.as_ref());
        let archived = self.sessions.archived.contains(session.as_ref());
        let unread = self
            .sessions
            .reads
            .get(session.as_ref())
            .is_some_and(ReadState::unread);
        let owner = cx.weak_entity();
        let apps = self.session_apps_row(&session, window, cx);
        let item = |key: &'static str,
                    glyph: &'static str,
                    label: SharedString,
                    command: Option<&'static str>,
                    action: MenuAction| {
            let owner = owner.clone();
            let session = session.clone();
            let keys = command.map_or_else(Vec::new, super::shortcuts_web::keys);
            let tone = match action {
                MenuAction::Delete => menu::Tone::Danger,
                _ => menu::Tone::Normal,
            };
            menu::row(key, glyph, label, keys, Some(tone), cx).map(|row| {
                let entered = owner.clone();
                row.on_hover(move |inside, _, cx| {
                    if *inside {
                        let _ = entered.update(cx, |hero, cx| {
                            if hero.session_apps.close() {
                                cx.notify();
                            }
                        });
                    }
                })
                .on_click(move |_, window, cx| {
                    let session = session.clone();
                    let _ = owner.update(cx, |hero, cx| {
                        hero.run_menu_action(session, action, window, cx)
                    });
                })
            })
        };
        menu::surface(cx)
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
                None,
                MenuAction::Pin(!pinned),
            ))
            .child(item(
                "session-menu-rename",
                "edit-outline",
                cx.t(ns::WORKSPACE, "rename"),
                Some("session.rename"),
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
                Some("session.toggleRead"),
                MenuAction::MarkUnread(!unread),
            ))
            .child(item(
                "session-menu-fork",
                "branch-outline",
                cx.t(ns::WORKSPACE, "menu.fork"),
                Some("session.fork"),
                MenuAction::Fork,
            ))
            .child(menu::separator(cx))
            .child(item(
                "session-menu-copy",
                "copy-outline",
                cx.t(ns::WORKSPACE, "menu.sessionId"),
                None,
                MenuAction::CopyId,
            ))
            .children(apps)
            .child(menu::separator(cx))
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
                Some("session.archive"),
                MenuAction::Archive,
            ))
            .child(item(
                "session-menu-delete",
                "trash-outline",
                local_copy(DELETE_SESSION, cx),
                None,
                MenuAction::Delete,
            ))
    }
}

#[cfg(test)]
mod workspace_archive_tests {
    use super::*;

    #[test]
    fn archive_action_uses_all_members_and_disables_empty_or_archived_groups() {
        assert_eq!(workspace_archive_request("one"), (
            "workspace/archiveAllSessions", json!({ "request": { "workspaceId": "one" } })
        ));
        let archived = std::collections::HashSet::from(["old".to_owned()]);
        assert!(!can_archive_members(&[], &archived));
        assert!(!can_archive_members(&["old".into()], &archived));
        assert!(can_archive_members(&["old".into(), "filtered-out".into()], &archived));
    }

    #[test]
    fn archive_success_only_affects_newly_archived_sessions() {
        for (current, clear_main) in [(Some("new"), true), (Some("old"), false), (None, false)] {
            let reply = serde_json::from_value(json!({
                "archivedSessionIds": ["old", "new"], "newlyArchivedSessionIds": ["new"]
            })).unwrap();
            assert_eq!(workspace_archive_outcome(Ok(Some(reply)), current),
                WorkspaceArchiveOutcome::Archived { ids: vec!["new".into()], clear_main });
        }
    }

    #[test]
    fn a_refused_archive_names_the_running_work() {
        let refusal = transport::UnaryFailure::Remote(json!({
            "code": "workspace/session-active",
            "details": { "sessionId": "s", "activity": [
                { "kind": "turn" },
                { "kind": "job", "items": [{ "id": "j1", "label": "npm test" }, { "id": "j2" }] },
            ] },
        }));
        let work = active_session_refusal(&refusal).unwrap();
        assert_eq!((work[0].kind.as_str(), work[0].items.len()), ("turn", 0));
        assert_eq!(work[1].items[0].label.as_deref(), Some("npm test"));
        assert_eq!(work[1].items[1], RunningItem { id: "j2".into(), label: None });
        let other = transport::UnaryFailure::Remote(json!({ "code": "session/not-found" }));
        assert_eq!(active_session_refusal(&other), None);
        assert_eq!(active_session_refusal(&transport::UnaryFailure::Transport("gone".into())), None);
    }

    #[test]
    fn active_members_refuse_the_whole_archive_and_other_errors_stay_generic() {
        let remote = |error| workspace_archive_outcome(
            Err(transport::UnaryFailure::Remote(error)), Some("current"),
        );
        assert_eq!(remote(json!({
            "code": "workspace/sessions-active",
            "details": {"sessions": [{"sessionId": "current"}, {"sessionId": "other"}]}
        })), WorkspaceArchiveOutcome::Active(2));
        assert_eq!(remote(json!({"code": "workspace/sessions-active"})), WorkspaceArchiveOutcome::Failed);
        assert_eq!(remote(json!({"code": "denied"})), WorkspaceArchiveOutcome::Failed);
        assert_eq!(workspace_archive_outcome(Ok(None), None), WorkspaceArchiveOutcome::Failed);
    }
}

#[cfg(test)]
mod delete_dialog_tests {
    use super::*;

    #[gpui::test]
    fn a_delete_question_has_a_warning_sign_and_a_rename_has_none(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(gpui::size(px(1280.0), px(860.0)));
        for (target, initial, warns) in [
            (DialogTarget::RenameWorkspace("w".into()), Some("App".to_owned()), false),
            (DialogTarget::DeleteWorkspace { id: "w".into(), name: "App".into() }, None, true),
        ] {
            cx.update(|window, cx| hero.update(cx, |hero, cx| hero.open_dialog(target, initial, window, cx)));
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("dialog-warning").is_some(), warns);
        }
    }

    #[gpui::test]
    fn a_workspace_may_take_the_name_of_another(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.update(|window, cx| {
            hero.update(cx, |hero, cx| {
                hero.workspaces = vec![serde_json::from_value(
                    json!({ "workspaceId": "b", "title": "App", "path": "/b" }),
                )
                .unwrap()];
                hero.open_dialog(
                    DialogTarget::RenameWorkspace("a".into()),
                    Some("Site".into()),
                    window,
                    cx,
                );
            });
        });
        cx.run_until_parked();
        cx.simulate_input("App");
        assert!(!hero.read_with(cx, |hero, cx| hero.rename_blocked(cx)));
    }
}
