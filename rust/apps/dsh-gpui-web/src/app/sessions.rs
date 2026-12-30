//! Session history in the shared GPUI navigation list.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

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

#[path = "instant_cache.rs"]
pub(super) mod instant_cache;

use super::model_menu::ModelCatalog;
use super::session_order::{FLAT, SessionOrders, UNGROUPED, by_workspace};
use super::sidebar_view::{ArchiveFilter, GroupBy, OrderBy, ViewOptions};
use super::{Hero, MAX_WORKSPACES, Workspace, shared_preferences};
use crate::transport;
use instant_cache::{CachedComposer, CachedPreset, CachedSession, CachedWorkspace, RowKey, Snapshot};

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

#[derive(Clone, Deserialize)]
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
    #[serde(default)]
    pub(super) format_status: Option<String>,
    /// `subagent` for a session another session's agent started.
    origin: Option<String>,
}

#[derive(Clone, Deserialize)]
struct ProjectionHints {
    values: ProjectionValues,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectionValues {
    title: Option<SharedString>,
    agent_preset: Option<String>,
    /// The other listed values, such as a child's `tokenUsage` and
    /// `subagentTiming`, which the subagent rows read when the child itself
    /// is not attached.
    #[serde(flatten)]
    rest: serde_json::Map<String, serde_json::Value>,
}

impl SessionSummary {
    /// The listed projection values other than title and preset, as an
    /// object.
    pub(super) fn listed_values(&self) -> serde_json::Value {
        serde_json::Value::Object(
            self.projections
                .as_ref()
                .map(|hints| hints.values.rest.clone())
                .unwrap_or_default(),
        )
    }

    pub(super) fn listed_value(&self, name: &str) -> Option<&serde_json::Value> {
        self.projections.as_ref()?.values.rest.get(name)
    }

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

    fn from_cached(cached: &CachedSession) -> Self {
        let title = cached.title.clone();
        Self {
            session_id: cached.session_id.clone(),
            cwd: cached.cwd.clone(),
            updated_at: cached.updated_at,
            // A page can open while its Host works; the Host of this window
            // starts with it.
            running: cached.running && cfg!(target_arch = "wasm32"),
            blank: false,
            format_status: None,
            projections: (title.is_some() || cached.agent_preset.is_some()).then(|| {
                ProjectionHints {
                    values: ProjectionValues {
                        title,
                        agent_preset: cached.agent_preset.clone(),
                        ..ProjectionValues::default()
                    },
                }
            }),
            origin: None,
        }
    }

    fn row_key(&self) -> RowKey {
        RowKey {
            id: self.session_id.to_string(),
            updated_at: self.updated_at,
        }
    }

    /// Fold a live listing row into the row painted from the snapshot. Live
    /// activity wins; a title or preset the Host has not computed again yet
    /// keeps the cached one, and a named session never flips back to blank.
    fn revalidate(self, mut fresh: Self) -> Self {
        fresh.updated_at = fresh.updated_at.max(self.updated_at);
        if fresh.blank && !self.blank {
            fresh.blank = false;
        }
        let title = fresh.title().cloned().or_else(|| self.title().cloned());
        let agent_preset = fresh
            .agent_preset()
            .map(str::to_owned)
            .or_else(|| self.agent_preset().map(str::to_owned));
        let rest = fresh
            .projections
            .take()
            .map(|hints| hints.values.rest)
            .unwrap_or_default();
        fresh.projections = (title.is_some() || agent_preset.is_some() || !rest.is_empty()).then(|| {
            ProjectionHints {
                values: ProjectionValues {
                    title,
                    agent_preset,
                    rest,
                },
            }
        });
        fresh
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
    /// Width the user dragged the expanded sidebar to.
    pub(super) width: f32,
    /// Width of the sidebar that closed last.
    pub(super) closing_width: f32,
    /// The current gesture on the sidebar edge, including while it is folded.
    pub(super) width_drag: Option<super::shell::SidebarDrag>,
    /// Window width the sidebar was last laid out for.
    pub(super) viewport: f32,
    loading: bool,
    /// The list was asked for again while a read was in flight.
    stale: bool,
    /// The launch snapshot was painted once; later publishes are live state.
    snapshot_applied: bool,
    /// Snapshot last handed to the cache writer, so unchanged state is not
    /// serialized twice.
    snapshot_last: Option<Arc<Snapshot>>,
    /// The state changed and is compared with `snapshot_last` in a moment.
    snapshot_due: bool,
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
    pub(super) overflow_pressed: Option<SharedString>,
    pub(super) items: Vec<SessionSummary>,
    /// Sessions other sessions' agents started, shown only in their parent.
    children: Vec<SessionSummary>,
    /// When `items` was read, in epoch milliseconds.
    pub(super) listed_at: i64,
    pub(super) list: Entity<NavigationList>,
    /// Sessions the Host reported removed; the Quote action refuses them
    /// until the Host reports the id added again.
    pub(super) removed: std::collections::HashSet<String>,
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
        // The launch snapshot paints the rows until the Host's list arrives.
        let snapshot = instant_cache::load();
        let items = snapshot.map(cached_rows).unwrap_or_default();
        let archived = snapshot
            .map(|snapshot| snapshot.archived.iter().cloned().collect())
            .unwrap_or_default();
        let pinned = snapshot
            .map(|snapshot| snapshot.pinned.iter().cloned().collect())
            .unwrap_or_default();
        Self {
            open: true,
            narrow_open: false,
            width: super::layout_widths::Widths::saved().sidebar,
            closing_width: super::shell::SIDEBAR_WIDTH,
            width_drag: None,
            viewport: f32::from(window.viewport_size().width),
            loading: false,
            stale: false,
            snapshot_applied: false,
            snapshot_last: snapshot.cloned().map(Arc::new),
            snapshot_due: false,
            baseline_ready: false,
            #[cfg(not(target_arch = "wasm32"))]
            has_live_sidebar_rows: false,
            home: None,
            home_loading: false,
            failed: false,
            expansion: load_expansion(),
            shown: Default::default(),
            overflow_pressed: None,
            items,
            children: Vec::new(),
            listed_at: 0,
            list,
            removed: Default::default(),
            archived,
            pinned,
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

    /// The listed subagents by their ids, for a look at many of them.
    pub(super) fn children_by_id(&self) -> HashMap<&str, &SessionSummary> {
        self.children
            .iter()
            .map(|row| (row.session_id.as_ref(), row))
            .collect()
    }

    /// Whether the listed session `id` has no messages yet.
    pub(super) fn blank(&self, id: &str) -> bool {
        self.items.iter().any(|row| row.session_id.as_ref() == id && row.blank)
    }

    pub(super) fn cwd_of(&self, id: &str) -> Option<String> {
        self.items
            .iter()
            .find(|row| row.session_id.as_ref() == id)
            .or_else(|| self.child(id))
            .and_then(|row| row.cwd.clone())
    }

    /// When a listed session was last used, in ms since the epoch.
    pub(super) fn updated_at(&self, id: &str) -> Option<i64> {
        self.items
            .iter()
            .find(|row| row.session_id.as_ref() == id)
            .map(|row| row.updated_at)
            .filter(|at| *at > 0)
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
            let rest = row
                .projections
                .take()
                .map(|hints| hints.values.rest)
                .unwrap_or_default();
            row.projections = Some(ProjectionHints {
                values: ProjectionValues {
                    title: Some(title),
                    agent_preset,
                    rest,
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
                    format_status: None,
                    origin: None,
                },
            );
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
        self.blank_in(self.selected_workspace.as_deref()?, preset)
    }

    /// The empty Session of one Workspace.
    pub(super) fn blank_in(&self, workspace: &str, preset: &str) -> Option<&str> {
        let workspace = self
            .workspaces
            .iter()
            .find(|row| row.workspace_id == workspace)?;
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
        if name == "status" && let Some((id, running)) = first.as_str().zip(second.as_bool()) {
            self.note_child_running(id, running, window, cx);
        }
        let items = &mut self.sessions.items;
        let mut started = false;
        if name == "added" {
            match serde_json::from_value::<SessionSummary>(first.clone()) {
                Ok(row) if row.origin.as_deref() == Some("subagent") => return,
                Ok(row) => {
                    let session_id = row.session_id.to_string();
                    self.sessions.removed.remove(&session_id);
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
                    self.sessions.removed.insert(first.as_str().unwrap_or_default().to_owned());
                }
                "status" => {
                    let running = second.as_bool().unwrap_or(false);
                    items[ix].running = running;
                    started = running && std::mem::take(&mut items[ix].blank);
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
        if started && let Some(id) = first.as_str() {
            // The first turn of a session reaches this stream and the open
            // conversation in either order, so both move it to the top.
            self.lead_session_order(id);
        }
        self.publish_sessions(window, cx);
    }

    pub(super) fn refresh_sessions(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.sessions.snapshot_applied {
            // The effect loop runs this before the next presented frame.
            cx.defer_in(window, |hero, window, cx| {
                hero.apply_cached_snapshot(window, cx)
            });
        }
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
            let result = transport::unary_within::<SessionList>("session/list", json!({}), transport::LIST_BYTES).await;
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
                                *row = hero.sessions.items[ix].clone();
                            }
                        }
                        // Subagents belong to their parent's panel, not to the
                        // session list, its search or the mention menu.
                        let (children, live): (Vec<_>, Vec<_>) = list
                            .items
                            .into_iter()
                            .partition(|row| row.origin.as_deref() == Some("subagent"));
                        // Rows already on screen keep their order; a listing
                        // that arrives out of order only inserts new rows.
                        let shown: Vec<RowKey> = hero
                            .sessions
                            .items
                            .iter()
                            .map(SessionSummary::row_key)
                            .collect();
                        let live_keys: Vec<RowKey> =
                            live.iter().map(SessionSummary::row_key).collect();
                        let order = instant_cache::reconcile(&shown, &live_keys);
                        let mut known: HashMap<String, SessionSummary> = hero
                            .sessions
                            .items
                            .drain(..)
                            .map(|row| (row.session_id.to_string(), row))
                            .collect();
                        let mut listed: HashMap<String, SessionSummary> = live
                            .into_iter()
                            .map(|row| (row.session_id.to_string(), row))
                            .collect();
                        let mut items = Vec::with_capacity(order.len());
                        for id in order {
                            let Some(fresh) = listed.remove(&id) else {
                                continue;
                            };
                            items.push(match known.remove(&id) {
                                Some(cached) => cached.revalidate(fresh),
                                None => fresh,
                            });
                        }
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

    /// Paint the launch snapshot once: workspaces, their sessions and the
    /// model picker entries. The Host's answers replace each
    /// surface as they arrive; nothing here is authority.
    pub(super) fn apply_cached_snapshot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sessions.snapshot_applied {
            return;
        }
        self.sessions.snapshot_applied = true;
        // A side-chat Hero draws its own transcript, not the workspace tree.
        if self.embedding.is_some() {
            return;
        }
        self.adopt_cached_start();
        if self.sessions.items.is_empty() && self.workspaces.is_empty() {
            return;
        }
        self.publish_sessions(window, cx);
        #[cfg(not(target_arch = "wasm32"))]
        {
            crate::mark("ui.snapshot.ready");
            // dsh-bench times this against the launch, before `host ready`.
            eprintln!("dsh-native: sidebar snapshot painted");
        }
    }

    /// Adopt the workspaces and models of the last launch where the Host has
    /// not answered yet.
    fn adopt_cached_start(&mut self) {
        let Some(snapshot) = instant_cache::load() else {
            return;
        };
        if self.workspaces.is_empty() {
            self.workspaces = snapshot.workspaces.iter().map(cached_workspace).collect();
            if self.selected_workspace.is_none() {
                self.selected_workspace = self
                    .workspaces
                    .first()
                    .map(|workspace| workspace.workspace_id.clone());
            }
        }
        if self.model_catalog.borrow().is_none()
            && let Some(models) = snapshot.models.as_ref()
        {
            self.model_catalog
                .replace(Some(ModelCatalog::from_cached(models).ordered()));
        }
    }

    /// Give a composer painted before the Host is ready the controls it had at
    /// the last launch. The Host's answers replace each of them.
    pub(super) fn adopt_cached_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.adopt_cached_start();
        let Some(snapshot) = instant_cache::load() else {
            return;
        };
        super::settings::adopt_cached(snapshot.theme.as_deref(), snapshot.language.as_deref(), cx);
        let composer = &snapshot.composer;
        self.cached_permission.clone_from(&composer.permission);
        self.presets.options = composer
            .presets
            .iter()
            .map(|preset| super::AgentPresetOption {
                id: preset.id.clone(),
                name: preset.name.clone(),
                description: preset.description.clone(),
            })
            .collect();
        self.default_preset.clone_from(&composer.default_preset);
        self.presets.current.clone_from(&composer.default_preset);
        self.preset_cached = !self.presets.current.is_empty();
        if let Some(choices) = &composer.subscription {
            let (quota, call) = choices.composer();
            let now = (crate::platform::date_now() / 1000.0) as i64;
            self.quota = super::codex::quota::Panel::from_cached(quota, composer.quota.as_ref(), now);
            self.offer_voice(call);
            self.turn.codex_picker.choices = choices.clone();
            self.turn.codex_picker.ready = true;
        }
        if let Some(speech) = &composer.speech {
            self.voice_from_cache(speech, window, cx);
        }
        self.settings.claude_code.usage.restore(composer.claude_usage.as_ref(), super::codex::quota::now());
        self.schedule_claude_usage_expiry(window, cx);
    }

    /// The composer's controls on the start page, for the next launch.
    fn cached_composer(&self) -> CachedComposer {
        let before = self.sessions.snapshot_last.as_ref().map(|snapshot| &snapshot.composer);
        let picker = &self.turn.codex_picker;
        CachedComposer {
            permission: self.shown_permission().cloned().or_else(|| {
                let read = !self.settings.namespaces.is_empty();
                read.then(|| super::permission::DEFAULT.to_owned())
            }),
            presets: self
                .presets
                .options
                .iter()
                .map(|preset| CachedPreset {
                    id: preset.id.clone(),
                    name: preset.name.clone(),
                    description: preset.description.clone(),
                })
                .collect(),
            default_preset: self.default_preset.clone(),
            speech: self.cached_speech(),
            // A chat has choices of its own.
            subscription: if picker.ready && self.turn.session.is_none() {
                Some(picker.choices.clone())
            } else {
                before.and_then(|composer| composer.subscription.clone())
            },
            quota: self.quota.cache(),
            claude_usage: self.settings.claude_code.usage.cache(super::codex::quota::now()),
        }
    }

    /// The repaintable part of the current state, for the next launch.
    fn paint_snapshot(&self) -> Snapshot {
        let cached = |row: &SessionSummary| CachedSession {
            session_id: row.session_id.clone(),
            cwd: row.cwd.clone(),
            updated_at: row.updated_at,
            title: row.title().cloned(),
            agent_preset: row.agent_preset().map(str::to_owned),
            running: row.running,
        };
        let named = self.sessions.items.iter().filter(|row| !row.blank);
        let mut chats = by_workspace(&self.workspaces, named.take(instant_cache::MAX_SESSIONS));
        let workspaces = self
            .workspaces
            .iter()
            .take(MAX_WORKSPACES)
            .map(|workspace| CachedWorkspace {
                workspace_id: workspace.workspace_id.clone(),
                path: workspace.path.clone(),
                title: workspace.title.clone(),
                created_at: workspace.created_at.clone(),
                sessions: chats
                    .remove(workspace.workspace_id.as_str())
                    .unwrap_or_default()
                    .into_iter()
                    .map(cached)
                    .collect(),
            })
            .collect();
        let loose_sessions = chats
            .remove(UNGROUPED)
            .unwrap_or_default()
            .into_iter()
            .map(cached)
            .collect();
        let mut archived: Vec<String> = self.sessions.archived.iter().cloned().collect();
        archived.sort_unstable();
        let mut pinned: Vec<String> = self.sessions.pinned.iter().cloned().collect();
        pinned.sort_unstable();
        let (theme, language) = self.served_looks();
        let before = self.sessions.snapshot_last.as_ref();
        Snapshot {
            version: instant_cache::VERSION,
            workspaces,
            loose_sessions,
            archived,
            pinned,
            models: self
                .model_catalog
                .borrow()
                .as_ref()
                .map(ModelCatalog::cache),
            composer: self.cached_composer(),
            theme: theme.or_else(|| before.and_then(|last| last.theme.clone())),
            language: language.or_else(|| before.and_then(|last| last.language.clone())),
        }
    }

    /// Keep the current state for the next launch. Changes that come together
    /// are compared and written once, a moment later.
    pub(super) fn save_sidebar_snapshot(&mut self, cx: &mut Context<Self>) {
        if self.sessions.snapshot_due || !self.sessions.snapshot_applied || self.embedding.is_some() {
            return;
        }
        self.sessions.snapshot_due = true;
        cx.spawn(async move |hero, cx| {
            cx.background_executor().timer(SNAPSHOT_DELAY).await;
            let _ = hero.update(cx, |hero, _| {
                hero.sessions.snapshot_due = false;
                hero.write_sidebar_snapshot();
            });
        })
        .detach();
    }

    /// Hand the current snapshot to the cache if it changed. A native window
    /// encodes and writes it on another thread.
    fn write_sidebar_snapshot(&mut self) {
        let snapshot = self.paint_snapshot();
        if snapshot.workspaces.is_empty()
            && snapshot.loose_sessions.is_empty()
            && snapshot.models.is_none()
        {
            return;
        }
        if self.sessions.snapshot_last.as_deref() == Some(&snapshot) {
            return;
        }
        let snapshot = Arc::new(snapshot);
        self.sessions.snapshot_last = Some(snapshot.clone());
        instant_cache::schedule_write(snapshot);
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
        let workspaces = self.automation_workspaces();
        // A list cut off at its limit does not tell which Workspaces are gone.
        let loaded = self.workspace_baseline_ready && self.workspaces.len() < super::MAX_WORKSPACES;
        page.update(cx, |page, cx| {
            page.set_workspaces(workspaces, loaded, cx);
            page.set_sessions(titles, cx);
        });
    }

    /// Publish the oracle tree: each workspace group, then its sessions with a
    /// compact relative time. Sessions outside every workspace follow last.
    pub(super) fn publish_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The oracle expands the current session's workspace once, unless the
        // user already chose a state for it.
        let current = self.open_workspace().map(str::to_owned).or_else(|| self.selected_workspace.clone());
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
            let decoration = self.sidebar_forge.decoration(row);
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
                    card: (!blank || decoration.is_some()).then(|| SessionCard {
                        activity: self.session_activity(row),
                        path: row.cwd.as_deref().map(|cwd| {
                            dsh_util_workspace_path::abbreviate_home_path(
                                cwd,
                                self.sessions.home.as_deref(),
                            )
                            .into()
                        }),
                        age: (!blank && row.updated_at > 0).then(|| {
                            let time = super::chat::relative_time(row.updated_at, cx);
                            if time == cx.t(ns::WORKSPACE, "time.now") {
                                return time;
                            }
                            cx.t(ns::WORKSPACE, "time.ago").replace("{t}", &time).into()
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
                    decoration,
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
                Some(_) => self.open_workspace(),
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
            let mut chats = by_workspace(&self.workspaces, self.sessions.items.iter().filter(visible));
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
                let mut members = chats.remove(workspace.workspace_id.as_str()).unwrap_or_default();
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
            let mut loose = chats.remove(UNGROUPED).unwrap_or_default();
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
            self.sessions.has_live_sidebar_rows = self.sessions.baseline_ready
                && !super::fixture::requested()
                && rows.iter().any(|row| {
                    matches!(row, NavigationRow::Session { id, row, .. }
                        if !row.blank && selectable.contains(id))
                });
        }
        self.sidebar_forge.has_rows = rows.iter().any(|row| {
            matches!(row, NavigationRow::Session { id, .. } if !id.starts_with(DRAFT_PREFIX))
        });
        self.sessions.selectable = selectable;
        self.sessions
            .list
            .update(cx, |list, cx| list.replace_rows(rows, window, cx));
        self.save_sidebar_snapshot(cx);
        cx.notify();
    }
}

/// How long a change waits for others before it is kept for the next launch. A
/// page writes on the thread that draws, so it writes less often.
const SNAPSHOT_DELAY: std::time::Duration =
    std::time::Duration::from_millis(if cfg!(target_arch = "wasm32") { 2000 } else { 250 });

/// The snapshot's rows in Host listing order, newest first.
fn cached_rows(snapshot: &Snapshot) -> Vec<SessionSummary> {
    let mut seen = HashSet::new();
    let mut rows: Vec<SessionSummary> = snapshot
        .workspaces
        .iter()
        .flat_map(|workspace| workspace.sessions.iter())
        .chain(snapshot.loose_sessions.iter())
        .filter(|cached| seen.insert(cached.session_id.clone()))
        .map(SessionSummary::from_cached)
        .collect();
    rows.sort_unstable_by(|left, right| {
        right
            .updated_at
            .cmp(&left.updated_at)
            .then_with(|| left.session_id.as_ref().cmp(right.session_id.as_ref()))
    });
    rows
}

fn cached_workspace(cached: &CachedWorkspace) -> Workspace {
    Workspace {
        workspace_id: cached.workspace_id.clone(),
        path: cached.path.clone(),
        title: cached.title.clone(),
        created_at: cached.created_at.clone(),
        updated_at: String::new(),
        session_ids: Vec::new(),
        other_folders: Vec::new(),
    }
}

impl Hero {
    /// Another window opened or closed a workspace.
    pub(super) fn reload_open_workspaces(&mut self) {
        self.sessions.expansion = load_expansion();
    }

    /// Another window sorted, grouped or filtered the sessions.
    pub(super) fn reload_view_options(&mut self) {
        (self.sessions.view, self.sessions.orders) = ViewOptions::load();
    }
}

/// Sessions a workspace shows before the rest is folded.
const SHOWN_SESSIONS: usize = 5;
/// How far down a session that needs attention unfolds its workspace.
const SHOWN_FOR_ATTENTION: usize = 50;

fn load_expansion() -> std::collections::HashMap<SharedString, bool> {
    shared_preferences::get(shared_preferences::OPEN_WORKSPACES)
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
    // Ordered, so that equal states are equal texts.
    let map: std::collections::BTreeMap<&str, bool> = expansion
        .iter()
        .map(|(key, value)| (key.as_ref(), *value))
        .collect();
    if let Ok(text) = serde_json::to_string(&map) {
        shared_preferences::set(shared_preferences::OPEN_WORKSPACES, text);
    }
}

#[cfg(test)]
mod tests {
    use super::instant_cache::{CachedSession, CachedWorkspace, Snapshot};
    use super::*;

    fn cached(id: &str, updated_at: i64) -> CachedSession {
        CachedSession {
            session_id: id.to_owned().into(),
            cwd: Some("/repo".to_owned()),
            updated_at,
            title: Some(format!("Title {id}").into()),
            agent_preset: Some("standard".to_owned()),
            running: false,
        }
    }

    fn live(id: &str, updated_at: i64) -> SessionSummary {
        SessionSummary {
            session_id: SharedString::new(id.to_owned()),
            cwd: Some("/repo".to_owned()),
            updated_at,
            running: false,
            blank: false,
            projections: None,
            format_status: None,
            origin: None,
        }
    }

    #[test]
    fn cached_rows_follow_listing_order_and_deduplicate() {
        let snapshot = Snapshot {
            workspaces: vec![CachedWorkspace {
                workspace_id: "w".to_owned(),
                path: "/repo".to_owned(),
                sessions: vec![cached("b", 20), cached("a", 30)],
                ..CachedWorkspace::default()
            }],
            loose_sessions: vec![cached("c", 10), cached("a", 30)],
            ..Snapshot::default()
        };
        let rows = cached_rows(&snapshot);
        let ids: Vec<&str> = rows.iter().map(|row| row.session_id.as_ref()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
    }

    #[test]
    fn live_row_absorbs_cached_title_and_survives_a_blank_listing() {
        let painted = SessionSummary::from_cached(&cached("a", 30));
        let mut fresh = live("a", 10);
        fresh.blank = true;
        let merged = painted.revalidate(fresh);
        assert_eq!(merged.title().map(SharedString::as_ref), Some("Title a"));
        assert_eq!(merged.agent_preset(), Some("standard"));
        assert!(!merged.blank);
        // A stale listing never moves a row's time backwards.
        assert_eq!(merged.updated_at, 30);
    }

    #[test]
    fn live_row_wins_once_the_host_computes_a_title() {
        let painted = SessionSummary::from_cached(&cached("a", 30));
        let mut fresh = live("a", 40);
        fresh.projections = Some(ProjectionHints {
            values: ProjectionValues {
                title: Some("renamed".into()),
                agent_preset: None,
                ..ProjectionValues::default()
            },
        });
        let merged = painted.revalidate(fresh);
        assert_eq!(merged.title().map(SharedString::as_ref), Some("renamed"));
        assert_eq!(merged.agent_preset(), Some("standard"));
        assert_eq!(merged.updated_at, 40);
    }

    #[test]
    fn cached_workspace_rebuilds_the_sidebar_group() {
        let cached = CachedWorkspace {
            workspace_id: "w".to_owned(),
            path: "/repo".to_owned(),
            title: "repo".to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            sessions: vec![cached("a", 1)],
        };
        let workspace = cached_workspace(&cached);
        assert_eq!(workspace.workspace_id, "w");
        assert_eq!(workspace.path, "/repo");
        assert_eq!(workspace.title, "repo");
        assert_eq!(workspace.created_at, "2026-01-01T00:00:00Z");
        assert!(workspace.session_ids.is_empty());
    }
}
