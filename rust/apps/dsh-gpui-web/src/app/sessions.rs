//! Session history in the shared GPUI navigation list.

use dsh_ui_prelude::{
    Localize,
    locale::ns,
    navigation::{
        NavigationEvent, NavigationList, NavigationMode, NavigationRow, SessionActivity, SessionCard,
        SessionRow,
    },
};
use gpui::{App, Context, Entity, SharedString, Window, prelude::*};
use serde::Deserialize;
use serde_json::json;

use super::Hero;
use crate::transport;

const MAX_SESSIONS: usize = 128;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SessionSummary {
    pub(super) session_id: SharedString,
    pub(super) cwd: Option<String>,
    #[serde(default)]
    pub(super) updated_at: i64,
    #[serde(default)]
    running: bool,
    #[serde(default)]
    blank: bool,
    projections: Option<ProjectionHints>,
}

#[derive(Deserialize)]
struct ProjectionHints {
    values: ProjectionValues,
}

#[derive(Deserialize)]
struct ProjectionValues {
    title: Option<SharedString>,
}

#[derive(Deserialize)]
struct SessionList {
    items: Vec<SessionSummary>,
}

pub(super) struct Sessions {
    /// Whether the left sidebar is expanded; collapsed shows the rail.
    pub(super) open: bool,
    loading: bool,
    pub(super) failed: bool,
    /// Workspace groups the user folded in the tree.
    collapsed: std::collections::HashSet<SharedString>,
    pub(super) items: Vec<SessionSummary>,
    pub(super) list: Entity<NavigationList>,
    /// Host workspace-feed sets; archived sessions stay out of the tree.
    pub(super) archived: std::collections::HashSet<String>,
    pub(super) pinned: std::collections::HashSet<String>,
    /// Session whose row `…` menu is open, with its window anchor.
    pub(super) menu: Option<(SharedString, gpui::Point<gpui::Pixels>)>,
    /// Host reading state from `sessionStatus/follow`, by session.
    pub(super) reads: std::collections::HashMap<String, ReadState>,
    pub(super) rename: Option<super::session_menu::RenameDialog>,
}

/// One `sessionStatus/follow` item.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ReadState {
    pub(super) session_id: String,
    pub(super) completed_turn: u64,
    #[serde(default)]
    pub(super) failed: bool,
    pub(super) read_turn: u64,
    #[serde(default)]
    pub(super) manual_unread: bool,
}

impl ReadState {
    /// Oracle completion reminder: a manual mark or an unread completion.
    pub(super) fn unread(&self) -> bool {
        self.manual_unread || self.completed_turn > self.read_turn
    }
}

impl Sessions {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Hero>) -> Self {
        let list = cx.new(|cx| {
            let mut list = NavigationList::new(NavigationMode::Tree, Vec::new(), cx);
            list.set_row_actions(
                Some(dsh_ui_prelude::navigation::RowActionLabels {
                    menu: cx.t(ns::COMMON, "more"),
                    archive: cx.t(ns::WORKSPACE, "menu.archiveSession"),
                    pin: cx.t(ns::WORKSPACE, "menu.pinSession"),
                    unpin: cx.t(ns::WORKSPACE, "menu.unpinSession"),
                }),
                cx,
            );
            list
        });
        cx.subscribe_in(&list, window, |hero, _, event, window, cx| match event {
            NavigationEvent::OpenSession(id) => hero.open_session(Some(id.as_ref()), window, cx),
            NavigationEvent::SetExpanded { workspace, expanded } => {
                if *expanded {
                    hero.sessions.collapsed.remove(workspace);
                } else {
                    hero.sessions.collapsed.insert(workspace.clone());
                }
                hero.publish_sessions(window, cx);
            }
            NavigationEvent::SessionMenu { session, position } => {
                hero.sessions.menu = Some((session.clone(), *position));
                cx.notify();
            }
            NavigationEvent::ArchiveSession(session) => {
                hero.archive_session(session.to_string(), window, cx);
            }
            NavigationEvent::SetPinned { session, pinned } => {
                hero.set_pinned(session.to_string(), *pinned, window, cx);
            }
            _ => {}
        })
        .detach();
        Self {
            open: true,
            loading: false,
            failed: false,
            collapsed: std::collections::HashSet::new(),
            items: Vec::new(),
            list,
            archived: Default::default(),
            pinned: Default::default(),
            menu: None,
            reads: Default::default(),
            rename: None,
        }
    }
}

impl Sessions {
    /// Workspace directory the Host recorded for one listed session.
    pub(super) fn cwd_of(&self, id: &str) -> Option<String> {
        self.items
            .iter()
            .find(|row| row.session_id.as_ref() == id)
            .and_then(|row| row.cwd.clone())
    }

    /// Host projection title for one listed session.
    pub(super) fn title_of(&self, id: &str) -> Option<SharedString> {
        self.items
            .iter()
            .find(|row| row.session_id.as_ref() == id)
            .and_then(|row| row.projections.as_ref())
            .and_then(|hints| hints.values.title.clone())
            .filter(|title| !title.trim().is_empty())
    }
}

impl Hero {
    /// Running wins; then an unread completion, failed when it errored. The
    /// open session reads as seen.
    fn session_activity(&self, row: &SessionSummary) -> SessionActivity {
        if row.running {
            return SessionActivity::Running;
        }
        if self.turn.session.as_deref() == Some(row.session_id.as_ref()) {
            return SessionActivity::Idle;
        }
        match self.sessions.reads.get(row.session_id.as_ref()) {
            Some(read) if read.unread() && read.failed => SessionActivity::Failed,
            Some(read) if read.unread() => SessionActivity::Unread,
            _ => SessionActivity::Idle,
        }
    }

    pub(super) fn refresh_sessions(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.sessions.loading {
            return;
        }
        self.sessions.loading = true;
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<SessionList>("session/list", json!({})).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.sessions.loading = false;
                hero.sessions.failed = result.is_err();
                match result {
                    Ok(mut list) => {
                        list.items.sort_unstable_by(|a, b| {
                            b.updated_at
                                .cmp(&a.updated_at)
                                .then_with(|| a.session_id.as_ref().cmp(b.session_id.as_ref()))
                        });
                        hero.sessions.items.clear();
                        hero.sessions
                            .items
                            .extend(list.items.into_iter().take(MAX_SESSIONS));
                    }
                    Err(error) => log::warn!("{error}"),
                }
                hero.publish_sessions(window, cx);
            });
        })
        .detach();
    }

    /// Publish the oracle tree: each workspace group, then its sessions with a
    /// compact relative time. Sessions outside every workspace follow last.
    pub(super) fn publish_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fallback = cx.t(ns::WORKSPACE, "actions.newSession");
        let localized_default = cx.t(ns::COMMON, "workspace.defaultName");
        let session_row = |row: &SessionSummary, depth: usize, cx: &App| {
            let title = row
                .projections
                .as_ref()
                .and_then(|hints| hints.values.title.as_ref())
                .filter(|title| !title.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| {
                    if row.blank {
                        fallback.clone()
                    } else {
                        row.session_id.clone()
                    }
                });
            NavigationRow::Session {
                id: row.session_id.clone(),
                title,
                depth,
                row: SessionRow {
                    selected: self.turn.session.as_deref() == Some(row.session_id.as_ref()),
                    blank: row.blank,
                    activity: self.session_activity(row),
                    pinned: self.sessions.pinned.contains(row.session_id.as_ref()),
                    trailing: (row.updated_at > 0)
                        .then(|| super::chat::relative_time(row.updated_at, cx)),
                    card: (!row.blank).then(|| SessionCard {
                        path: row.cwd.clone().map(SharedString::from),
                        age: (row.updated_at > 0).then(|| {
                            cx.t(ns::WORKSPACE, "time.ago")
                                .replace("{t}", &super::chat::relative_time(row.updated_at, cx))
                                .into()
                        }),
                        status: Some(cx.t(
                            ns::WORKSPACE,
                            if row.running { "status.running" } else { "status.idle" },
                        )),
                    }),
                    ..SessionRow::default()
                },
            }
        };
        let mut rows = Vec::new();
        let mut sessions = 0;
        for workspace in &self.workspaces {
            let mut members: Vec<_> = self
                .sessions
                .items
                .iter()
                .filter(|row| !self.sessions.archived.contains(row.session_id.as_ref()))
                .filter(|row| row.cwd.as_deref() == Some(workspace.path.as_str()))
                .collect();
            // Pinned sessions lead their group; the sort is stable.
            members.sort_by_key(|row| !self.sessions.pinned.contains(row.session_id.as_ref()));
            let id: SharedString = workspace.workspace_id.clone().into();
            let expanded = !self.sessions.collapsed.contains(&id);
            rows.push(NavigationRow::WorkspaceGroup {
                id: id.clone(),
                title: workspace.display_title(&localized_default).into(),
                depth: 0,
                expanded,
                contains_current: members
                    .iter()
                    .any(|row| self.turn.session.as_deref() == Some(row.session_id.as_ref())),
            });
            if expanded {
                sessions += members.len();
                rows.extend(members.into_iter().map(|row| session_row(row, 1, cx)));
            }
        }
        let loose: Vec<_> = self
            .sessions
            .items
            .iter()
            .filter(|row| !self.sessions.archived.contains(row.session_id.as_ref()))
            .filter(|row| {
                !self
                    .workspaces
                    .iter()
                    .any(|workspace| row.cwd.as_deref() == Some(workspace.path.as_str()))
            })
            .collect();
        sessions += loose.len();
        rows.extend(loose.into_iter().map(|row| session_row(row, 0, cx)));
        crate::diagnostics::set_session_rows(sessions);
        self.sessions
            .list
            .update(cx, |list, cx| list.replace_rows(rows, window, cx));
        cx.notify();
    }
}
