//! Session history in the shared GPUI navigation list.

use dsh_ui_prelude::{
    Localize,
    locale::ns,
    navigation::{
        NavigationEvent, NavigationList, NavigationMode, NavigationRow, SessionActivity,
        SessionCard, SessionRow,
    },
};
use gpui::{App, Context, Entity, SharedString, Window, prelude::*};
use serde::Deserialize;
use serde_json::json;

use super::Hero;
use super::session_order::{FLAT, SessionOrders, UNGROUPED};
use super::sidebar_view::{ArchiveFilter, GroupBy, OrderBy, ViewOptions};
use crate::transport;

const MAX_SESSIONS: usize = 128;
/// Row id prefix of the hero's not-yet-created session.
const DRAFT_PREFIX: &str = "draft:";

fn spinner_clock() -> Option<f64> {
    if crate::platform::reduced_motion() {
        return None;
    }
    crate::platform::now_ms()
}

#[cfg(not(target_arch = "wasm32"))]
fn open_launch_trace_session(hero: &mut Hero, window: &mut Window, cx: &mut Context<Hero>) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static OPENED: AtomicBool = AtomicBool::new(false);
    if OPENED.swap(true, Ordering::Relaxed) {
        return;
    }
    let Ok(id) = std::env::var("DSH_NATIVE_OPEN_SESSION") else {
        return;
    };
    if !id.is_empty() {
        hero.open_session(Some(&id), window, cx);
    }
}

#[cfg(target_arch = "wasm32")]
fn open_launch_trace_session(_: &mut Hero, _: &mut Window, _: &mut Context<Hero>) {}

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
    pub(super) blank: bool,
    projections: Option<ProjectionHints>,
    /// `subagent` for a session another session's agent started.
    origin: Option<String>,
}

#[derive(Deserialize)]
struct ProjectionHints {
    values: ProjectionValues,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectionValues {
    title: Option<SharedString>,
    agent_preset: Option<String>,
}

impl SessionSummary {
    pub(super) fn title(&self) -> Option<&SharedString> {
        self.projections
            .as_ref()
            .and_then(|hints| hints.values.title.as_ref())
            .filter(|title| !title.is_empty())
    }

    pub(super) fn running(&self) -> bool {
        self.running
    }

    fn agent_preset(&self) -> Option<&str> {
        self.projections
            .as_ref()
            .and_then(|hints| hints.values.agent_preset.as_deref())
    }
}

#[derive(Deserialize)]
struct SessionList {
    items: Vec<SessionSummary>,
}

pub(super) struct Sessions {
    /// Whether the left sidebar is expanded in a wide window.
    pub(super) open: bool,
    /// Whether the user expanded the sidebar in a window too narrow for it.
    pub(super) narrow_open: bool,
    /// Window width the sidebar was last laid out for.
    pub(super) viewport: f32,
    loading: bool,
    /// The list was asked for again while a read was in flight.
    stale: bool,
    pub(super) baseline_ready: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) has_live_sidebar_rows: bool,
    /// Host account home, from the directory picker listing; abbreviates hover paths to `~`.
    home: Option<String>,
    /// A home read is in flight.
    home_loading: bool,
    pub(super) failed: bool,
    /// Per-workspace group expansion, persisted like the oracle's
    /// `groupExpansion`; a group without an entry is collapsed unless it
    /// contains other workspaces.
    expansion: std::collections::HashMap<SharedString, bool>,
    /// Sessions shown per workspace, past [`SHOWN_SESSIONS`]. It only grows until
    /// the workspace is folded or "Show less" is pressed.
    shown: std::collections::HashMap<SharedString, usize>,
    /// The workspace whose overflow row was pressed since the last listing.
    overflow_pressed: Option<SharedString>,
    pub(super) items: Vec<SessionSummary>,
    /// Sessions other sessions' agents started, shown only in their parent.
    children: Vec<SessionSummary>,
    /// When `items` was read, in epoch milliseconds.
    pub(super) listed_at: i64,
    pub(super) list: Entity<NavigationList>,
    /// Host workspace-feed sets; archived sessions stay out of the tree.
    pub(super) archived: std::collections::HashSet<String>,
    pub(super) pinned: std::collections::HashSet<String>,
    /// Host reading state from `sessionStatus/follow`, by session.
    pub(super) reads: std::collections::HashMap<String, ReadState>,
    pub(super) rename: Option<super::session_menu::RenameDialog>,
    pub(super) view: ViewOptions,
    /// Saved session orders, empty unless the view is ordered manually.
    pub(super) orders: SessionOrders,
    pub(super) view_menu: bool,
    /// Window bounds of the View options button, which the menu opens under.
    pub(super) view_button: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
    /// Checked sessions while selection mode is on; `None` outside it.
    pub(super) selection: Option<std::collections::BTreeSet<SharedString>>,
    /// Non-blank sessions the current view lists, which selection mode can check.
    pub(super) selectable: Vec<SharedString>,
    pub(super) search: Option<super::sidebar_view::SessionSearch>,
}

/// `YYYY-MM-DD HH:MM` in local time, as the oracle hover card prints it.
fn created_label(iso: &str) -> Option<String> {
    if iso.is_empty() {
        return None;
    }
    let date = crate::platform::local_datetime(iso)?;
    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        date.year(),
        date.month(),
        date.day(),
        date.hour(),
        date.minute()
    ))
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
            list.set_spinner_clock(spinner_clock);
            list.set_reduced_motion(super::motion::reduced);
            list.set_row_actions(
                Some(dsh_ui_prelude::navigation::RowActionLabels {
                    menu: cx.t(ns::COMMON, "more"),
                    new_session_keys: || super::shortcuts_web::keys("session.new"),
                    archive: cx.t(ns::WORKSPACE, "actions.archive"),
                    unarchive: cx.t(ns::WORKSPACE, "actions.unarchive"),
                    pin: cx.t(ns::WORKSPACE, "actions.pin"),
                    unpin: cx.t(ns::WORKSPACE, "actions.unpin"),
                    new_session: cx.t(ns::WORKSPACE, "actions.newSession"),
                }),
                cx,
            );
            list
        });
        cx.subscribe_in(&list, window, |hero, list, event, window, cx| match event {
            NavigationEvent::OpenSession(id) | NavigationEvent::ArchivedSessionRequested(id)
                if hero.sessions.selection.is_some() =>
            {
                hero.toggle_selected(id, window, cx)
            }
            NavigationEvent::OpenSession(id) | NavigationEvent::ArchivedSessionRequested(id) => {
                if !id.starts_with(DRAFT_PREFIX) {
                    hero.open_session(Some(id.as_ref()), window, cx)
                }
            }
            NavigationEvent::SetExpanded {
                workspace,
                expanded,
            } => {
                if !expanded {
                    hero.forget_shown_sessions(workspace);
                }
                hero.sessions.expansion.insert(workspace.clone(), *expanded);
                save_expansion(&hero.sessions.expansion);
                hero.publish_sessions(window, cx);
            }
            NavigationEvent::ToggleOverflow(workspace) => {
                hero.sessions.overflow_pressed = Some(workspace.clone());
                list.update(cx, |list, _| list.settle_next());
                hero.publish_sessions(window, cx);
            }
            NavigationEvent::SessionMenu { session, position } => {
                hero.open_row_menu(
                    super::header_menus::HeaderMenu::Session(session.clone(), *position),
                    window,
                );
                cx.notify();
            }
            NavigationEvent::ArchiveSession(session) => {
                if hero.sessions.archived.contains(session.as_ref()) {
                    hero.unarchive_session(session.to_string(), window, cx);
                } else {
                    hero.archive_session(session.to_string(), window, cx);
                }
            }
            NavigationEvent::SetPinned { session, pinned } => {
                hero.set_pinned(session.to_string(), *pinned, window, cx);
            }
            NavigationEvent::WorkspaceMenu {
                workspace,
                position,
            } => {
                hero.load_present_host(cx);
                hero.open_row_menu(
                    super::header_menus::HeaderMenu::Workspace(workspace.clone(), *position),
                    window,
                );
                cx.notify();
            }
            NavigationEvent::RenameSession(session) => {
                hero.open_rename(session.to_string(), window, cx);
            }
            NavigationEvent::MoveSession {
                workspace,
                session,
                target,
                after,
            } => hero.move_session(
                workspace.as_ref().map(|id| id.as_ref()),
                session,
                target,
                *after,
                window,
                cx,
            ),
            NavigationEvent::MoveWorkspace {
                workspace,
                target,
                after,
            } => hero.move_workspace(workspace, target, *after, cx),
            NavigationEvent::NewSessionIn(workspace) => {
                hero.selected_workspace = Some(workspace.to_string());
                hero.open_session(None, window, cx);
                hero.sync_composer(window, cx);
            }
            _ => {}
        })
        .detach();
        let (view, orders) = ViewOptions::load();
        Self {
            open: true,
            narrow_open: false,
            viewport: f32::from(window.viewport_size().width),
            loading: false,
            stale: false,
            baseline_ready: false,
            #[cfg(not(target_arch = "wasm32"))]
            has_live_sidebar_rows: false,
            home: None,
            home_loading: false,
            failed: false,
            expansion: load_expansion(),
            shown: Default::default(),
            overflow_pressed: None,
            items: Vec::new(),
            children: Vec::new(),
            listed_at: 0,
            list,
            archived: Default::default(),
            pinned: Default::default(),
            reads: Default::default(),
            rename: None,
            view,
            orders,
            view_menu: false,
            view_button: Default::default(),
            selection: None,
            selectable: Vec::new(),
            search: None,
        }
    }
}

impl Sessions {
    /// Workspace directory the Host recorded for one listed session.
    pub(super) fn child(&self, id: &str) -> Option<&SessionSummary> {
        self.children
            .iter()
            .find(|row| row.session_id.as_ref() == id)
    }

    pub(super) fn cwd_of(&self, id: &str) -> Option<String> {
        self.items
            .iter()
            .find(|row| row.session_id.as_ref() == id)
            .or_else(|| self.child(id))
            .and_then(|row| row.cwd.clone())
    }

    /// Host projection title for one listed session.
    pub(super) fn title_of(&self, id: &str) -> Option<SharedString> {
        self.items
            .iter()
            .find(|row| row.session_id.as_ref() == id)
            .and_then(SessionSummary::title)
            .cloned()
    }
}

impl Hero {
    pub(super) fn note_sidebar_title(
        &mut self,
        title: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.turn.session.as_deref() else {
            return;
        };
        if let Some(row) = self
            .sessions
            .items
            .iter_mut()
            .find(|row| row.session_id.as_ref() == id)
        {
            let agent_preset = row.agent_preset().map(str::to_owned);
            row.projections = Some(ProjectionHints {
                values: ProjectionValues {
                    title: Some(title),
                    agent_preset,
                },
            });
            self.publish_sessions(window, cx);
        }
    }

    pub(super) fn note_sidebar_turn(
        &mut self,
        time: i64,
        running: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.turn.session.as_deref() else {
            return;
        };
        if self.subagents.address_of(id).is_some() {
            return;
        }
        let id = id.to_owned();
        let mut started = true;
        if let Some(row) = self
            .sessions
            .items
            .iter_mut()
            .find(|row| row.session_id.as_ref() == id)
        {
            started = std::mem::take(&mut row.blank);
            row.running = running;
            row.updated_at = row.updated_at.max(time);
        } else {
            self.sessions.items.insert(
                0,
                SessionSummary {
                    session_id: id.clone().into(),
                    cwd: self
                        .workspaces
                        .iter()
                        .find(|workspace| {
                            Some(workspace.workspace_id.as_str())
                                == self.selected_workspace.as_deref()
                        })
                        .map(|workspace| workspace.path.clone()),
                    updated_at: time,
                    running,
                    blank: false,
                    projections: None,
                    origin: None,
                },
            );
            self.sessions.items.truncate(MAX_SESSIONS);
        }
        self.sessions
            .items
            .sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        if started {
            self.lead_session_order(&id);
        }
        self.publish_sessions(window, cx);
    }

    /// An unused session in the selected workspace that a new one can reuse,
    /// skipping those listing a different `preset`.
    pub(super) fn reusable_blank(&self, preset: &str) -> Option<&str> {
        let selected = self.selected_workspace.as_deref()?;
        let workspace = self
            .workspaces
            .iter()
            .find(|workspace| workspace.workspace_id == selected)?;
        self.sessions
            .items
            .iter()
            .find(|row| {
                row.blank
                    && row.cwd.as_deref() == Some(workspace.path.as_str())
                    && !self.sessions.archived.contains(row.session_id.as_ref())
                    && (preset.is_empty()
                        || row.agent_preset().is_none_or(|listed| listed == preset))
            })
            .map(|row| row.session_id.as_ref())
    }

    /// Running wins; then an unread completion, failed when it errored. The
    /// open session reads as seen.
    fn session_activity(&self, row: &SessionSummary) -> SessionActivity {
        if self.session_pending(row.session_id.as_ref()).is_some() {
            return SessionActivity::Waiting;
        }
        if (self.turn.session.as_deref() == Some(row.session_id.as_ref())
            && self.turn.activity.is_running())
            || row.running
        {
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

    fn session_pending(&self, session: &str) -> Option<(&'static str, &'static str)> {
        if self.approval_pending_for(session) {
            return Some(("status.waitingApproval", "status.compact.approval"));
        }
        self.questions.pending_review(session).map(|review| {
            if review {
                ("status.planReview", "status.compact.planReview")
            } else {
                ("status.waitingAnswer", "status.compact.answer")
            }
        })
    }

    /// Apply one `api-session/*` host event to the listed rows.
    pub(super) fn session_event(
        &mut self,
        frame: &serde_json::Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = frame["event"]
            .as_str()
            .and_then(|name| name.strip_prefix("api-session/"))
        else {
            return;
        };
        let (first, second) = (&frame["args"][0], &frame["args"][1]);
        let items = &mut self.sessions.items;
        if name == "added" {
            match serde_json::from_value::<SessionSummary>(first.clone()) {
                Ok(row) if row.origin.as_deref() == Some("subagent") => return,
                Ok(row) => {
                    items.retain(|known| known.session_id != row.session_id);
                    items.push(row);
                }
                Err(error) => {
                    log::warn!("{name}: {error}");
                    return;
                }
            }
        } else {
            let Some(ix) = items
                .iter()
                .position(|row| Some(row.session_id.as_ref()) == first.as_str())
            else {
                return;
            };
            match name {
                "removed" => {
                    items.remove(ix);
                }
                "status" => {
                    items[ix].running = second.as_bool().unwrap_or(false);
                    items[ix].blank &= !items[ix].running;
                    // A background session may have been named since its row was read.
                    if self.turn.session.as_deref() != first.as_str() {
                        self.refresh_sessions(window, cx);
                    }
                }
                "activity" => {
                    items[ix].updated_at = items[ix]
                        .updated_at
                        .max(second.as_i64().unwrap_or_default());
                }
                _ => return,
            }
        }
        self.sessions.items.sort_unstable_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.session_id.as_ref().cmp(b.session_id.as_ref()))
        });
        self.publish_sessions(window, cx);
    }

    pub(super) fn refresh_sessions(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.sessions.loading {
            self.sessions.stale = true;
            return;
        }
        self.sessions.loading = true;
        self.refresh_trash(window, cx);
        if self.sessions.home.is_none() && !self.sessions.home_loading {
            self.sessions.home_loading = true;
            cx.spawn_in(window, async move |owner, cx| {
                #[derive(serde::Deserialize)]
                struct Home {
                    home: String,
                }
                let result =
                    transport::unary::<Home>("directoryPicker/list", json!({ "path": null })).await;
                let _ = owner.update_in(cx, |hero, window, cx| {
                    hero.sessions.home_loading = false;
                    if let Ok(found) = result {
                        hero.sessions.home = Some(found.home);
                        hero.publish_sessions(window, cx);
                    }
                });
            })
            .detach();
        }
        cx.spawn_in(window, async move |owner, cx| {
            let asked = crate::platform::date_now() as i64;
            let result = transport::unary::<SessionList>("session/list", json!({})).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.sessions.loading = false;
                hero.sessions.failed = result.is_err();
                match result {
                    Ok(mut list) => {
                        hero.sessions.baseline_ready = true;
                        // A list asked for before a turn began still calls its
                        // Session blank; the followed row is newer.
                        for row in &mut list.items {
                            if row.blank
                                && let Some(ix) = hero.sessions.items.iter().position(|known| {
                                    !known.blank && known.session_id == row.session_id
                                })
                            {
                                *row = hero.sessions.items.swap_remove(ix);
                            }
                        }
                        list.items.sort_unstable_by(|a, b| {
                            b.updated_at
                                .cmp(&a.updated_at)
                                .then_with(|| a.session_id.as_ref().cmp(b.session_id.as_ref()))
                        });
                        // Subagents belong to their parent's panel, not to the
                        // session list, its search or the mention menu.
                        let (children, mut items): (Vec<_>, Vec<_>) = list
                            .items
                            .into_iter()
                            .partition(|row| row.origin.as_deref() == Some("subagent"));
                        items.truncate(MAX_SESSIONS);
                        hero.sessions.items = items;
                        hero.sessions.children = children;
                        hero.sessions.listed_at = asked;
                        hero.publish_subagents(cx);
                        if super::fixture::requested() {
                            let cwd = hero
                                .workspaces
                                .first()
                                .map(|workspace| workspace.path.clone());
                            hero.sessions
                                .items
                                .push(super::fixture::session_summary(cwd));
                        }
                    }
                    Err(error) => log::warn!("{error}"),
                }
                hero.publish_sessions(window, cx);
                open_launch_trace_session(hero, window, cx);
                hero.maybe_initialize_default_workspace(window, cx);
                hero.reconcile_startup_composer(window, cx);
                if std::mem::take(&mut hero.sessions.stale) {
                    hero.refresh_sessions(window, cx);
                }
            });
        })
        .detach();
    }

    /// Back to the first sessions of a folded workspace and of those inside it.
    fn forget_shown_sessions(&mut self, workspace: &str) {
        let path = self
            .workspaces
            .iter()
            .find(|candidate| candidate.workspace_id == workspace)
            .map(|candidate| format!("{}/", candidate.path));
        self.sessions.shown.remove(workspace);
        let Some(path) = path else { return };
        for inner in &self.workspaces {
            if inner.path.starts_with(&path) {
                self.sessions.shown.remove(inner.workspace_id.as_str());
            }
        }
    }

    /// Give the automation page the sessions its tasks can open.
    pub(super) fn publish_automation_sessions(&self, cx: &mut Context<Self>) {
        let Some(page) = &self.pages.automation else {
            return;
        };
        let titles = self
            .sessions
            .items
            .iter()
            .map(|row| {
                let title = row
                    .title()
                    .cloned()
                    .unwrap_or_else(|| cx.t(ns::WORKSPACE, "session.untitled"));
                (row.session_id.to_string(), title.to_string())
            })
            .collect();
        page.update(cx, |page, cx| page.set_sessions(titles, cx));
    }

    /// Publish the oracle tree: each workspace group, then its sessions with a
    /// compact relative time. Sessions outside every workspace follow last.
    pub(super) fn publish_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The oracle expands the current session's workspace once, unless the
        // user already chose a state for it.
        let current_cwd = self.turn.session.as_deref().and_then(|id| {
            self.sessions
                .items
                .iter()
                .find(|row| row.session_id.as_ref() == id)
                .and_then(|row| row.cwd.clone())
        });
        let current = self
            .workspaces
            .iter()
            .find(|workspace| current_cwd.as_deref() == Some(workspace.path.as_str()))
            .map(|workspace| workspace.workspace_id.clone())
            .or_else(|| self.selected_workspace.clone());
        if let Some(id) = current {
            let id: SharedString = id.into();
            if !self.sessions.expansion.contains_key(&id) {
                self.sessions.expansion.insert(id, true);
                save_expansion(&self.sessions.expansion);
            }
        }
        self.publish_automation_sessions(cx);
        let localized_default = cx.t(ns::COMMON, "workspace.defaultName");
        let mut shown = std::mem::take(&mut self.sessions.shown);
        let pressed = self.sessions.overflow_pressed.take();
        let session_row = |row: &SessionSummary, depth: usize, cx: &App| {
            let pending = self.session_pending(row.session_id.as_ref());
            let blank = row.blank && pending.is_none();
            let title = if blank {
                cx.t(ns::WORKSPACE, "session.new")
            } else {
                row.title()
                    .cloned()
                    .unwrap_or_else(|| cx.t(ns::WORKSPACE, "session.untitled"))
            };
            NavigationRow::Session {
                id: row.session_id.clone(),
                title,
                depth,
                row: SessionRow {
                    selected: self.pages.active.is_none()
                        && self.turn.session.as_deref() == Some(row.session_id.as_ref()),
                    blank,
                    activity: self.session_activity(row),
                    pinned: self.sessions.pinned.contains(row.session_id.as_ref()),
                    trailing: pending
                        .map(|(_, compact)| cx.t(ns::WORKSPACE, compact))
                        .or_else(|| {
                            (row.updated_at > 0)
                                .then(|| super::chat::relative_time(row.updated_at, cx))
                        }),
                    card: (!blank).then(|| SessionCard {
                        activity: self.session_activity(row),
                        path: row.cwd.as_deref().map(|cwd| {
                            dsh_util_workspace_path::abbreviate_home_path(
                                cwd,
                                self.sessions.home.as_deref(),
                            )
                            .into()
                        }),
                        age: (row.updated_at > 0).then(|| {
                            cx.t(ns::WORKSPACE, "time.ago")
                                .replace("{t}", &super::chat::relative_time(row.updated_at, cx))
                                .into()
                        }),
                        status: Some(cx.t(
                            ns::WORKSPACE,
                            if let Some((label, _)) = pending {
                                label
                            } else if row.running {
                                "status.running"
                            } else {
                                "status.idle"
                            },
                        )),
                    }),
                    checked: self
                        .sessions
                        .selection
                        .as_ref()
                        .filter(|_| !blank)
                        .map(|selection| selection.contains(&row.session_id)),
                    ..SessionRow::default()
                },
            }
        };
        let view = self.sessions.view;
        let archived =
            |row: &SessionSummary| self.sessions.archived.contains(row.session_id.as_ref());
        let current_blank = |row: &SessionSummary| {
            row.blank && self.turn.session.as_deref() == Some(row.session_id.as_ref())
        };
        // Of the unused sessions, only the open one is listed.
        let visible = |row: &&SessionSummary| {
            (!row.blank || current_blank(row))
                && match view.archived_filter {
                    ArchiveFilter::Hide => !archived(row),
                    ArchiveFilter::All => true,
                    ArchiveFilter::Only => archived(row),
                }
        };
        // The open unused session leads, then pinned ones. The Host list is
        // already newest first, so only a manual order is applied here.
        let pinned_first = |members: &mut Vec<&SessionSummary>, account: &str| {
            if view.order_by == OrderBy::Manual {
                let order = self.session_order(account);
                members
                    .sort_by_key(|row| order.iter().position(|id| id == row.session_id.as_ref()));
            }
            members.sort_by_key(|row| {
                (
                    !current_blank(row),
                    !self.sessions.pinned.contains(row.session_id.as_ref()),
                )
            });
        };
        let mut rows = Vec::new();
        let mut sessions = 0;
        if view.group_by == GroupBy::Flat {
            let mut members: Vec<_> = self.sessions.items.iter().filter(visible).collect();
            pinned_first(&mut members, FLAT);
            sessions = members.len();
            rows.extend(members.into_iter().map(|row| {
                let mut nav = session_row(row, 0, cx);
                if let NavigationRow::Session { row: nav_row, .. } = &mut nav {
                    nav_row.archived = archived(row);
                }
                nav
            }));
        } else {
            let parent = self.workspace_parents();
            // Workspaces around the open one look current even when folded.
            let mut around = Vec::new();
            let mut inner = match self.turn.session.as_deref() {
                Some(_) => self
                    .workspaces
                    .iter()
                    .find(|workspace| current_cwd.as_deref() == Some(workspace.path.as_str()))
                    .map(|workspace| workspace.workspace_id.as_str()),
                None => self.selected_workspace.as_deref(),
            };
            while let Some(outer) = inner.and_then(|id| parent.get(id).copied().flatten()) {
                around.push(outer);
                inner = Some(outer);
            }
            let children = |of: Option<&str>| -> Vec<&super::Workspace> {
                self.workspaces
                    .iter()
                    .filter(|workspace| parent[workspace.workspace_id.as_str()] == of)
                    .collect()
            };
            // The rows of one group: the open unused session, then as many
            // others as the group shows, then the row that changes how many.
            let mut group_rows =
                |id: &SharedString, members: &[&SessionSummary], depth: usize, cx: &App| {
                    let listed = || members.iter().filter(|row| !row.blank);
                    let total = listed().count();
                    let required = listed()
                        .enumerate()
                        .filter(|(index, row)| {
                            *index < SHOWN_FOR_ATTENTION
                                && (self.session_activity(row) != SessionActivity::Idle
                                    || self.session_pending(row.session_id.as_ref()).is_some()
                                    || self.turn.session.as_deref()
                                        == Some(row.session_id.as_ref()))
                        })
                        .last()
                        .map_or(0, |(index, _)| index + 1);
                    let baseline = required.max(SHOWN_SESSIONS);
                    let count = shown.entry(id.clone()).or_insert(SHOWN_SESSIONS);
                    *count = (*count).max(required);
                    if pressed.as_ref() == Some(id) {
                        let hidden = total.saturating_sub(*count);
                        *count = match hidden {
                            0 => baseline,
                            1..=SHOWN_SESSIONS => usize::MAX,
                            _ => *count + SHOWN_SESSIONS,
                        };
                    }
                    let limit = *count;
                    let mut index = 0;
                    let mut rows: Vec<_> = members
                        .iter()
                        .filter(|row| {
                            index += usize::from(!row.blank);
                            row.blank || index <= limit
                        })
                        .map(|row| {
                            let mut nav = session_row(row, depth + 1, cx);
                            if let NavigationRow::Session { row: nav_row, .. } = &mut nav {
                                nav_row.archived = archived(row);
                            }
                            nav
                        })
                        .collect();
                    if total > baseline {
                        let hidden = total.saturating_sub(limit);
                        rows.push(NavigationRow::Overflow {
                            id: id.clone(),
                            title: if hidden == 0 {
                                cx.t(ns::WORKSPACE, "sessions.collapse")
                            } else {
                                cx.t_with(
                                    ns::WORKSPACE,
                                    "sessions.expand",
                                    &[("n", &hidden.to_string())],
                                )
                            },
                            depth,
                        });
                    }
                    rows
                };
            enum Step<'a> {
                Group(&'a super::Workspace, usize),
                Rows(Vec<NavigationRow>),
            }
            let mut stack: Vec<Step> = children(None)
                .into_iter()
                .rev()
                .map(|workspace| Step::Group(workspace, 0))
                .collect();
            while let Some(step) = stack.pop() {
                let (workspace, depth) = match step {
                    Step::Group(workspace, depth) => (workspace, depth),
                    Step::Rows(group) => {
                        rows.extend(group);
                        continue;
                    }
                };
                let mut members: Vec<_> = self
                    .sessions
                    .items
                    .iter()
                    .filter(visible)
                    .filter(|row| row.cwd.as_deref() == Some(workspace.path.as_str()))
                    .collect();
                if view.archived_filter == ArchiveFilter::Only && members.is_empty() {
                    continue;
                }
                pinned_first(&mut members, &workspace.workspace_id);
                let id: SharedString = workspace.workspace_id.clone().into();
                let expanded = self
                    .sessions
                    .expansion
                    .get(&id)
                    .copied()
                    .unwrap_or_else(|| {
                        parent
                            .values()
                            .any(|parent| *parent == Some(workspace.workspace_id.as_str()))
                    });
                rows.push(NavigationRow::WorkspaceGroup {
                    id: id.clone(),
                    title: workspace.display_title(&localized_default).into(),
                    depth,
                    expanded,
                    card: Some(SessionCard {
                        path: Some(
                            dsh_util_workspace_path::abbreviate_home_path(
                                &workspace.path,
                                self.sessions.home.as_deref(),
                            )
                            .into(),
                        ),
                        age: created_label(&workspace.created_at).map(|time| {
                            cx.t(ns::WORKSPACE, "hover.created")
                                .replace("{time}", &time)
                                .into()
                        }),
                        status: None,
                        activity: Default::default(),
                    }),
                    contains_current: around.contains(&workspace.workspace_id.as_str())
                        || expanded
                            && match self.turn.session.as_deref() {
                                Some(open) => {
                                    members.iter().any(|row| row.session_id.as_ref() == open)
                                }
                                None => {
                                    self.selected_workspace.as_deref()
                                        == Some(workspace.workspace_id.as_str())
                                }
                            },
                });
                if !expanded {
                    continue;
                }
                let mut group = Vec::new();
                // The oracle lists the hero's pending session first in its
                // workspace, selected, until the first prompt creates it.
                if self.turn.session.is_none()
                    && self.selected_workspace.as_deref() == Some(workspace.workspace_id.as_str())
                {
                    group.push(NavigationRow::Session {
                        id: format!("{DRAFT_PREFIX}{}", workspace.workspace_id).into(),
                        title: cx.t(ns::SIDEBAR, "session.new"),
                        depth: depth + 1,
                        row: SessionRow {
                            selected: self.pages.active.is_none(),
                            blank: true,
                            ..SessionRow::default()
                        },
                    });
                }
                sessions += members.len();
                group.extend(group_rows(&id, &members, depth, cx));
                stack.push(Step::Rows(group));
                stack.extend(
                    children(Some(workspace.workspace_id.as_str()))
                        .into_iter()
                        .rev()
                        .map(|kid| Step::Group(kid, depth + 1)),
                );
            }
            let mut loose: Vec<_> = self
                .sessions
                .items
                .iter()
                .filter(visible)
                .filter(|row| {
                    !self
                        .workspaces
                        .iter()
                        .any(|workspace| row.cwd.as_deref() == Some(workspace.path.as_str()))
                })
                .collect();
            if !loose.is_empty() {
                pinned_first(&mut loose, UNGROUPED);
                let id = SharedString::default();
                let open = loose
                    .iter()
                    .any(|row| self.turn.session.as_deref() == Some(row.session_id.as_ref()));
                let expanded = self.sessions.expansion.get(&id).copied().unwrap_or(open);
                rows.push(NavigationRow::WorkspaceGroup {
                    id: id.clone(),
                    title: cx.t(ns::WORKSPACE, "group.ungrouped"),
                    depth: 0,
                    expanded,
                    card: None,
                    contains_current: expanded && open,
                });
                if expanded {
                    sessions += loose.len();
                    rows.extend(group_rows(&id, &loose, 0, cx));
                }
            }
        }
        let selectable: Vec<SharedString> = self
            .sessions
            .items
            .iter()
            .filter(visible)
            .filter(|row| !row.blank)
            .map(|row| row.session_id.clone())
            .collect();
        self.sessions.shown = shown;
        if let Some(selection) = &mut self.sessions.selection {
            selection.retain(|id| selectable.contains(id));
        }
        crate::diagnostics::set_session_rows(sessions);
        crate::diagnostics::set_card_count("sidebarPending", rows.iter().filter(|row|
            matches!(row, NavigationRow::Session { row, .. } if !row.blank && row.activity == SessionActivity::Waiting)
        ).count());
        #[cfg(not(target_arch = "wasm32"))]
        if crate::launch_trace::enabled() {
            self.sessions.has_live_sidebar_rows = !super::fixture::requested()
                && rows.iter().any(|row| {
                    matches!(row, NavigationRow::Session { id, row, .. }
                        if !row.blank && selectable.contains(id))
                });
        }
        self.sessions.selectable = selectable;
        self.sessions
            .list
            .update(cx, |list, cx| list.replace_rows(rows, window, cx));
        cx.notify();
    }
}

/// Sessions a workspace shows before the rest is folded.
const SHOWN_SESSIONS: usize = 5;
/// How far down a session that needs attention unfolds its workspace.
const SHOWN_FOR_ATTENTION: usize = 50;

const EXPANSION_KEY: &str = "dsh-gpui.workspace.groupExpansion";

fn load_expansion() -> std::collections::HashMap<SharedString, bool> {
    crate::platform::local_storage()
        .and_then(|storage| storage.get_item(EXPANSION_KEY).ok().flatten())
        .and_then(|text| {
            serde_json::from_str::<std::collections::HashMap<String, bool>>(&text).ok()
        })
        .map(|map| {
            map.into_iter()
                .map(|(key, value)| (key.into(), value))
                .collect()
        })
        .unwrap_or_default()
}

fn save_expansion(expansion: &std::collections::HashMap<SharedString, bool>) {
    let map: std::collections::HashMap<&str, bool> = expansion
        .iter()
        .map(|(key, value)| (key.as_ref(), *value))
        .collect();
    let stored = crate::platform::local_storage()
        .zip(serde_json::to_string(&map).ok());
    if let Some((storage, text)) = stored
        && let Err(error) = storage.set_item(EXPANSION_KEY, &text)
    {
        log::warn!("workspace expansion was not saved: {error:?}");
    }
}
