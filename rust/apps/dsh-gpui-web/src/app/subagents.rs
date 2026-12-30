//! The agents a session started: the Session panel list, the running dot, the
//! header breadcrumb, and opening a child's own conversation.
//!
//! A parent's log lists its children and each child's log carries its timing,
//! so the list is one `session/projections` read per session. Children that
//! are running are read again until they settle.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_subagent::units::u156a::{
    ActiveTurnTiming, CatalogActions, CatalogTreeView, CatalogEntry, Catalogs, FormatStatus, ProjectionSnapshot, ProjectionState,
    ProjectionValues, ReadOnlyReason, SessionOrigin, SessionSummary, Statuses, SubagentAddress,
    SubagentCatalogSnapshot, SubagentCopy, SubagentHeaderLineageView, SubagentMode,
    SubagentReadOnlyComposerView, SubagentTiming, SubagentsSectionView, Summaries,
    SummaryProjections, TokenUsage,
    derive_catalogs, select_read_only_subagent,
};
use dsh_ui_prelude::locale::Catalog;
use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, SharedString, Window, div, px};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Hero;
use crate::transport;

/// Epoch ms when this app process first built its state; turns opened
/// earlier were stopped by the quit that preceded it.
pub(super) fn launched_at() -> i64 {
    static LAUNCHED_AT: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *LAUNCHED_AT.get_or_init(|| crate::platform::date_now() as i64)
}

/// How often running children are read again.
const POLL: Duration = Duration::from_millis(1500);
/// How long the views wait for further answers, so that a level of many
/// children rebuilds them once and not once for each child.
const GATHER: Duration = Duration::from_millis(30);
/// Sessions read at the same time. Each read holds a connection to the Host;
/// a browser allows as many to one server.
const READS_AT_ONCE: usize = 6;

/// How long answers wait before the views are rebuilt: long enough that
/// rebuilding takes at most a tenth of the time.
fn gather_for(rebuild: Duration) -> Duration {
    GATHER.max(rebuild * 9)
}

/// Session reads in the order they were asked for.
#[derive(Default)]
struct Reads {
    /// Session id, and whether its children are read after it.
    waiting: VecDeque<(String, bool)>,
    running: usize,
}

impl Reads {
    /// The read to start now, which counts as running until [`Self::finish`].
    fn start_next(&mut self) -> Option<(String, bool)> {
        if self.running >= READS_AT_ONCE {
            return None;
        }
        let next = self.waiting.pop_front()?;
        self.running += 1;
        Some(next)
    }

    fn finish(&mut self) {
        self.running -= 1;
    }
}

#[derive(Default)]
pub(super) struct Subagents {
    /// Bumped when another conversation tree opens, so late reads are dropped.
    tree: u64,
    session: Option<String>,
    projections: BTreeMap<String, ProjectionSnapshot>,
    /// Held usage/timing plus the activity timestamp from the same projection.
    values: HashMap<String, (SummaryProjections, Option<i64>)>,
    /// Titles of children, which the session list has only from its next read.
    titles: HashMap<String, String>,
    /// Sessions whose read waits or is in flight.
    reading: HashSet<String>,
    reads: Reads,
    /// Sessions to read again and whether to refresh their children too.
    again: HashMap<String, bool>,
    /// Turn transitions received after the last Host baseline for this tree.
    live_status: HashMap<String, bool>,
    polling: bool,
    /// Whether answers wait to be shown.
    gathering: bool,
    /// How long the last rebuild took, which grows with the number of children.
    rebuild: Duration,
    pub(super) catalogs: Rc<Catalogs>,
    summaries: Rc<Summaries>,
    section: Option<(String, Entity<SubagentsSectionView>)>,
    /// The header pill's list: the same tree the breadcrumb switcher shows,
    /// rooted at the open session.
    pub(super) pill: Option<(String, Entity<CatalogTreeView>)>,
    crumbs: Vec<(String, Entity<SubagentHeaderLineageView>)>,
    read_only: Option<Entity<SubagentReadOnlyComposerView>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireEntry {
    id: String,
    #[serde(default)]
    created_at: i64,
    mode: String,
    label: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireTiming {
    #[serde(default)]
    settled_ms: i64,
    active: Option<WireActive>,
    last_turn_completed: Option<bool>,
    last_turn_ended_at: Option<i64>,
}

#[derive(Deserialize)]
struct WireActive {
    since: i64,
    through: i64,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct WireUsage {
    uncached_input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    cache_write_tokens: u64,
}

/// The projection values this feature reads from any session.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireValues {
    subagent_catalog: Option<Vec<WireEntry>>,
    subagent_timing: Option<WireTiming>,
    token_usage: Option<WireUsage>,
    title: Option<String>,
}

pub(super) fn mode_of(tag: &str) -> SubagentMode {
    match tag {
        "one-shot" => SubagentMode::OneShot,
        "external" => SubagentMode::External,
        "continuable" => SubagentMode::Continuable,
        _ => SubagentMode::Unknown,
    }
}

pub(super) fn mode_tag(mode: SubagentMode) -> &'static str {
    match mode {
        SubagentMode::OneShot => "one-shot",
        SubagentMode::External => "external",
        SubagentMode::Continuable => "continuable",
        SubagentMode::Unknown => "unknown",
    }
}

impl Subagents {
    /// The address a child is opened by, from its parent's list.
    pub(super) fn address_of(&self, id: &str) -> Option<SubagentAddress> {
        self.projections.iter().find_map(|(parent, snapshot)| {
            let entries = snapshot.values.subagent_catalog.as_ref()?;
            let entry = entries.iter().find(|entry| entry.id == id)?;
            Some(SubagentAddress {
                parent_session_id: parent.clone(),
                child_session_id: entry.id.clone(),
                mode: entry.mode,
            })
        })
    }

    /// Remember how a child is opened before its parent's list was read.
    pub(super) fn know(&mut self, address: &SubagentAddress) {
        if self.address_of(&address.child_session_id).is_some() {
            return;
        }
        self.projections
            .entry(address.parent_session_id.clone())
            .or_default()
            .values
            .subagent_catalog
            .get_or_insert_default()
            .push(CatalogEntry {
                id: address.child_session_id.clone(),
                created_at: 0,
                mode: address.mode,
                label: None,
                name: None,
            });
    }

    /// The wire address of a session, whether a child or not.
    pub(super) fn wire_address(&self, id: &str) -> Value {
        match self.address_of(id) {
            Some(address) => json!({
                "kind": "subagent",
                "parentSessionId": address.parent_session_id,
                "childSessionId": address.child_session_id,
                "mode": mode_tag(address.mode),
            }),
            None => json!({ "kind": "session", "sessionId": id }),
        }
    }

    /// The creation label of a child, or its name.
    pub(super) fn title_of(&self, id: &str) -> Option<SharedString> {
        let entry = self
            .projections
            .values()
            .filter_map(|snapshot| snapshot.values.subagent_catalog.as_ref())
            .flatten()
            .find(|entry| entry.id == id)?;
        entry
            .label
            .clone()
            .filter(|label| !label.is_empty())
            .or_else(|| entry.name.clone())
            .map(Into::into)
    }

    /// The conversation a child belongs to, through any number of parents.
    pub(super) fn root_of(&self, id: &str) -> Option<String> {
        self.ancestry(id).into_iter().next()
    }

    /// The chain from the root conversation to `id`; empty when `id` is a root.
    pub(super) fn ancestry(&self, id: &str) -> Vec<String> {
        let mut chain = Vec::new();
        let mut cursor = id.to_owned();
        while let Some(address) = self.address_of(&cursor) {
            if chain.contains(&cursor) {
                break;
            }
            chain.push(std::mem::replace(&mut cursor, address.parent_session_id));
        }
        if !chain.is_empty() {
            chain.push(cursor);
            chain.reverse();
        }
        chain
    }

    /// Known parent hops needed to open a descendant from another pane.
    pub(super) fn addresses_to(&self, id: &str) -> Vec<SubagentAddress> {
        self.ancestry(id).into_iter().skip(1).filter_map(|child| self.address_of(&child)).collect()
    }

    /// Forget the previous conversation's children unless `id` is one of its
    /// members.
    pub(super) fn enter(&mut self, id: Option<&str>) {
        let known = id.is_some_and(|id| {
            self.projections.contains_key(id) || self.address_of(id).is_some()
        });
        let other_tree = self.session.as_deref().zip(id).is_some_and(|(previous, next)| {
            let root = |session: &str| self.root_of(session).unwrap_or_else(|| session.to_owned());
            root(previous) != root(next)
        });
        if !known || other_tree {
            // A link from outside this tree may already have supplied the new address.
            let addresses: Vec<_> = id.into_iter().flat_map(|id| self.ancestry(id))
                .filter_map(|id| self.address_of(&id)).collect();
            *self = Self {
                tree: self.tree + 1,
                ..Self::default()
            };
            for address in addresses {
                self.know(&address);
            }
        }
        self.session = id.map(str::to_owned);
    }

    fn is_open(&self, id: &str) -> bool {
        self.values
            .get(id)
            .and_then(|(values, _)| values.subagent_timing)
            .is_some_and(|timing| timing.active.is_some())
    }

    fn queue_read(&mut self, id: &str, children: bool) -> bool {
        if self.reading.insert(id.to_owned()) {
            self.reads.waiting.push_back((id.to_owned(), children));
            true
        } else {
            *self.again.entry(id.to_owned()).or_default() |= children;
            false
        }
    }

    pub(super) fn reset_live_status(&mut self) {
        self.live_status.clear();
    }

    fn adopt(&mut self, id: &str, values: WireValues) {
        let ended = values.subagent_timing.as_ref().and_then(|t| t.last_turn_ended_at);
        let projected = SummaryProjections {
            token_usage: values.token_usage.map(|usage| TokenUsage {
                uncached_input_tokens: usage.uncached_input_tokens,
                output_tokens: usage.output_tokens,
                cache_read_tokens: usage.cache_read_tokens,
                cache_write_tokens: usage.cache_write_tokens,
            }),
            subagent_timing: values.subagent_timing.map(|timing| SubagentTiming {
                settled_ms: timing.settled_ms,
                active: timing.active.map(|active| ActiveTurnTiming {
                    since: active.since,
                    through: active.through,
                }),
                last_turn_completed: timing.last_turn_completed,
            }),
        };
        self.values.insert(id.to_owned(), (projected, ended));
        if let Some(title) = values.title {
            self.titles.insert(id.to_owned(), title);
        }
        let entries = match values.subagent_catalog {
            Some(entries) => Some(entries.into_iter().map(|entry| CatalogEntry {
                id: entry.id,
                created_at: entry.created_at,
                mode: mode_of(&entry.mode),
                label: entry.label,
                name: entry.name,
            }).collect()),
            // A missing catalog face is not an authoritative empty list.
            None => self.projections.get_mut(id).and_then(|known| known.values.subagent_catalog.take()),
        };
        self.projections.insert(
            id.to_owned(),
            ProjectionSnapshot {
                state: ProjectionState::Ready,
                error: None,
                values: ProjectionValues {
                    subagent_catalog: entries,
                },
            },
        );
    }

    /// The catalog of one Session's direct children, as the header lists it.
    pub(super) fn catalog(&self, id: &str) -> Option<&SubagentCatalogSnapshot> {
        self.catalogs.get(id)
    }

    /// The Session-list row of one child.
    pub(super) fn summary_of(&self, id: &str) -> Option<&SessionSummary> {
        self.summaries.get(id)
    }

    fn children_of(&self, id: &str) -> Vec<String> {
        self.projections
            .get(id)
            .and_then(|snapshot| snapshot.values.subagent_catalog.as_ref())
            .into_iter()
            .flatten()
            .filter(|entry| !entry.mode.is_external())
            .map(|entry| entry.id.clone())
            .collect()
    }
}

impl Hero {
    /// Take the children of the open session from its projection read.
    pub(super) fn adopt_subagents(
        &mut self,
        id: &str,
        values: Value,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        match serde_json::from_value(values) {
            Ok(values) => self.subagents.adopt(id, values),
            Err(error) => {
                log::warn!("subagents: {error}");
                return;
            }
        }
        self.after_read(window, cx);
        self.read_children(id, window, cx);
        // The breadcrumb lists the siblings of an open child.
        if let Some(address) = self.subagents.address_of(id) {
            self.read_level(&address.parent_session_id, true, window, cx);
        }
    }

    fn read_children(&mut self, id: &str, window: &Window, cx: &mut Context<Self>) {
        for child in self.subagents.children_of(id) {
            self.read_level(&child, false, window, cx);
        }
    }

    fn read_level(&mut self, id: &str, children: bool, window: &Window, cx: &mut Context<Self>) {
        if self.subagents.queue_read(id, children) {
            self.start_reads(window, cx);
        }
    }

    fn start_reads(&mut self, window: &Window, cx: &mut Context<Self>) {
        while let Some((id, children)) = self.subagents.reads.start_next() {
            self.start_read(id, children, window, cx);
        }
    }

    fn start_read(&mut self, id: String, children: bool, window: &Window, cx: &mut Context<Self>) {
        let tree = self.subagents.tree;
        cx.spawn_in(window, async move |owner, cx| {
            #[derive(Deserialize)]
            struct Read {
                #[serde(default)]
                values: WireValues,
            }
            // `null` stands for a child without a log. Its row reads the
            // listed values.
            let result = transport::unary_optional::<Read>(
                "session/projections",
                json!({ "request": { "sessionId": id } }),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.subagents.tree != tree {
                    return;
                }
                hero.subagents.reading.remove(&id);
                hero.subagents.reads.finish();
                match result {
                    Ok(Some(read)) => hero.subagents.adopt(&id, read.values),
                    Ok(None) => {
                        let listed = hero
                            .sessions
                            .child(&id)
                            .map(|row| row.listed_values())
                            .and_then(|values| serde_json::from_value(values).ok())
                            .unwrap_or_default();
                        hero.subagents.adopt(&id, listed);
                    }
                    Err(error) => {
                        let snapshot = hero.subagents.projections.entry(id.clone()).or_default();
                        snapshot.state = ProjectionState::Error;
                        snapshot.error = Some(error);
                    }
                }
                hero.after_read(window, cx);
                if children {
                    hero.read_children(&id, window, cx);
                }
                if let Some(children) = hero.subagents.again.remove(&id) {
                    hero.read_level(&id, children, window, cx);
                }
                hero.start_reads(window, cx);
            });
        })
        .detach();
    }

    /// Read the children of `parent`, which name them.
    pub(super) fn read_subagents(
        &mut self,
        parent: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.read_level(parent, false, window, cx);
    }

    pub(super) fn note_child_running(&mut self, id: &str, running: bool, window: &Window, cx: &mut Context<Self>) {
        if self.subagents.address_of(id).is_some()
            && self.subagents.live_status.insert(id.to_owned(), running) != Some(running)
        {
            self.after_read(window, cx);
            self.read_level(id, false, window, cx);
        }
    }

    fn after_read(&mut self, window: &Window, cx: &mut Context<Self>) {
        // The first answer of a conversation shows at once.
        if self.subagents.catalogs.is_empty() {
            self.show_read(window, cx);
            return;
        }
        if std::mem::replace(&mut self.subagents.gathering, true) {
            return;
        }
        let tree = self.subagents.tree;
        let wait = gather_for(self.subagents.rebuild);
        cx.spawn_in(window, async move |owner, cx| {
            cx.background_executor().timer(wait).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.subagents.tree == tree {
                    hero.subagents.gathering = false;
                    hero.show_read(window, cx);
                }
            });
        })
        .detach();
    }

    fn show_read(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.publish_subagents(cx);
        if self.subagents.polling || self.running_children().is_empty() {
            return;
        }
        self.subagents.polling = true;
        let tree = self.subagents.tree;
        cx.spawn_in(window, async move |owner, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let more = owner.update_in(cx, |hero, window, cx| {
                    if hero.subagents.tree != tree {
                        return false;
                    }
                    let running = hero.running_children();
                    for id in &running {
                        // One that still waits for its answer needs no second read.
                        if !hero.subagents.reading.contains(id) {
                            hero.read_level(id, false, window, cx);
                        }
                    }
                    hero.subagents.polling = !running.is_empty();
                    hero.subagents.polling
                });
                if !matches!(more, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn running_children(&self) -> Vec<String> {
        self.subagents
            .catalogs
            .values()
            .flat_map(|catalog| &catalog.entries)
            .filter(|entry| self.subagents.summaries.get(&entry.id).is_some_and(|row| row.running))
            .map(|entry| entry.id.clone())
            .collect()
    }

    /// Rebuild what the views read from projections and session rows.
    pub(super) fn publish_subagents(&mut self, cx: &mut Context<Self>) {
        let begun = gpui::Instant::now();
        let mut summaries = Summaries::new();
        let listed = self.sessions.children_by_id();
        for (parent, snapshot) in &self.subagents.projections {
            for entry in snapshot.values.subagent_catalog.iter().flatten() {
                let row = listed.get(entry.id.as_str()).copied();
                let (values, ended) = self
                    .subagents
                    .values
                    .get(&entry.id)
                    .copied()
                    .unwrap_or_default();
                // A log cut off by a stopped server keeps an open turn, so an
                // open turn counts only when the server says the child runs
                // or the turn is newer than that answer.
                let since = values
                    .subagent_timing
                    .and_then(|timing| timing.active)
                    .map_or(0, |active| active.since);
                // A child the session list does not carry (one stored in the
                // Harness home) has no server answer; its open turn counts only
                // if it began after this launch, since quitting stops every turn.
                let running = self.subagents.live_status.get(&entry.id).copied().unwrap_or_else(|| {
                    self.subagents.is_open(&entry.id) && match row {
                        Some(row) => row.running() || since > self.sessions.listed_at,
                        None => since >= launched_at(),
                    }
                });
                // A turn cut off by the previous quit has no closing event, so
                // its last event understates how long it ran; it ran until the
                // app quit.
                let mut values = values;
                if !running && since > 0 && since < launched_at() {
                    if let (Some(quit), Some(timing)) =
                        (crate::platform::previous_quit_at(), values.subagent_timing.as_mut())
                        && let Some(active) = timing.active.as_mut()
                        && quit > active.through
                    {
                        active.through = quit;
                    }
                }
                summaries.insert(
                    entry.id.clone(),
                    SessionSummary {
                        id: entry.id.clone(),
                        title: row
                            .and_then(|row| row.title())
                            .map(ToString::to_string)
                            .or_else(|| self.subagents.titles.get(&entry.id).cloned()),
                        updated_at: ended.unwrap_or_else(|| row.map_or(0, |row| row.updated_at)),
                        running,
                        format_status: (row.and_then(|row| row.format_status.as_deref())
                            == Some("migration-required"))
                            .then_some(FormatStatus::MigrationRequired),
                        parent_id: Some(parent.clone()),
                        origin: Some(SessionOrigin::Subagent),
                        projection_values: values,
                    },
                );
            }
        }
        let state = &mut self.subagents;
        state.catalogs = Rc::new(derive_catalogs(&state.projections, &summaries, &Statuses::new()));
        state.summaries = Rc::new(summaries);
        if let Some((_, view)) = &state.section {
            view.update(cx, |view, cx| {
                view.set_shared_data(state.catalogs.clone(), state.summaries.clone(), cx)
            });
        }
        if let Some((_, tree)) = &state.pill {
            tree.update(cx, |tree, cx| {
                tree.set_shared_data(state.catalogs.clone(), state.summaries.clone(), None, None, cx)
            });
        }
        for (id, view) in &state.crumbs {
            let address = state.address_of(id);
            view.update(cx, |view, cx| {
                view.set_shared_data(
                    address.as_ref(),
                    &state.projections,
                    state.catalogs.clone(),
                    state.summaries.clone(),
                    cx,
                )
            });
        }
        state.rebuild = begun.elapsed();
        cx.notify();
    }

    fn subagent_actions(cx: &mut Context<Self>) -> CatalogActions {
        let owner = cx.weak_entity();
        let open = {
            let owner = owner.clone();
            Rc::new(move |address: SubagentAddress, window: &mut Window, cx: &mut App| {
                let owner = owner.clone();
                // The row is inside a view the opened conversation replaces.
                window.defer(cx, move |window, cx| {
                    let _ = owner.update(cx, |hero, cx| {
                        hero.subagents.know(&address);
                        hero.open_session(Some(&address.child_session_id), window, cx);
                    });
                });
            })
        };
        let aside = {
            let owner = owner.clone();
            Rc::new(move |address: SubagentAddress, window: &mut Window, cx: &mut App| {
                let owner = owner.clone();
                window.defer(cx, move |window, cx| {
                    let _ = owner.update(cx, |hero, cx| {
                        let session = address.child_session_id.clone();
                        hero.open_aside(session, Some(address), None, window, cx);
                    });
                });
            })
        };
        CatalogActions {
            open_child: open,
            open_child_aside: aside,
            prepare_level: Rc::new(move |id, window, cx| {
                let owner = owner.clone();
                window.defer(cx, move |window, cx| {
                    let _ = owner.update(cx, |hero, cx| hero.read_level(&id, true, window, cx));
                });
            }),
            on_opened: Rc::new(|_, _| {}),
        }
    }

    /// Keep the list and breadcrumb views matched to the open session.
    pub(super) fn sync_subagents(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            self.subagents.section = None;
            self.subagents.pill = None;
            self.subagents.crumbs.clear();
            self.subagents.read_only = None;
            return;
        };
        let copy = SubagentCopy::new(cx.global::<Catalog>().locale());
        let chain = self.subagents.ancestry(&session);
        let section_current = self
            .subagents
            .section
            .as_ref()
            .is_some_and(|(id, _)| *id == session);
        let crumbs_current = self
            .subagents
            .crumbs
            .iter()
            .map(|(id, _)| id)
            .eq(chain.iter().skip(1));
        if section_current && crumbs_current {
            return;
        }
        let actions = Self::subagent_actions(cx);
        if !section_current {
            let view = cx.new(|cx| {
                let mut view =
                    SubagentsSectionView::new(session.clone(), copy, actions.clone(), None, cx);
                view.set_reduced_motion(super::motion::reduced(), cx);
                view
            });
            self.subagents.section = Some((session.clone(), view));
            let owner = cx.weak_entity();
            let pill_actions = CatalogActions {
                on_opened: Rc::new(move |window, cx| {
                    let owner = owner.clone();
                    window.defer(cx, move |_, cx| {
                        let _ = owner.update(cx, |hero, cx| hero.close_activity_popover(cx));
                    });
                }),
                ..actions.clone()
            };
            let tree = cx.new(|cx| {
                let mut tree = CatalogTreeView::new(session.clone(), None, false, copy, pill_actions);
                tree.set_reduced_motion(super::motion::reduced(), cx);
                tree
            });
            self.subagents.pill = Some((session.clone(), tree));
        }
        self.subagents.crumbs = chain
            .iter()
            .skip(1)
            .map(|id| {
                let title = self.subagents.title_of(id).unwrap_or_else(|| id.clone().into());
                let open_title = (*id != session).then(|| {
                    let owner = cx.weak_entity();
                    let id = id.clone();
                    Rc::new(move |window: &mut Window, cx: &mut App| {
                        let owner = owner.clone();
                        let id = id.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = owner
                                .update(cx, |hero, cx| hero.open_session(Some(&id), window, cx));
                        });
                    }) as Rc<dyn Fn(&mut Window, &mut App)>
                });
                let view = cx.new(|_| {
                    SubagentHeaderLineageView::new(
                        id.clone(),
                        title.to_string(),
                        open_title,
                        copy,
                        actions.clone(),
                    )
                });
                (id.clone(), view)
            })
            .collect();
        self.subagents.read_only = self
            .subagents
            .address_of(&session)
            .and_then(|address| select_read_only_subagent(Some(address.mode)))
            .map(|reason: ReadOnlyReason| {
                cx.new(|_| SubagentReadOnlyComposerView::new(reason, copy))
            });
        self.publish_subagents(cx);
    }

    /// The header breadcrumb of an open child; `None` for a root conversation.
    pub(super) fn subagent_crumbs(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let session = self.turn.session.as_deref()?;
        let root = self.subagents.root_of(session)?;
        let title = self
            .sessions
            .title_of(&root)
            .unwrap_or_else(|| root.clone().into());
        let open_root = {
            let root = root.clone();
            let owner = cx.weak_entity();
            move |window: &mut Window, cx: &mut App| {
                let root = root.clone();
                let _ = owner.update(cx, |hero, cx| {
                    hero.open_session(Some(&root), window, cx);
                });
            }
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .min_w_0()
                .child(super::activity_bar::lineage::ancestor_title(
                    title, open_root, cx,
                ))
                .children(self.subagents.crumbs.iter().map(|(_, view)| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .min_w_0()
                        .child(super::activity_bar::lineage::separator(cx))
                        .child(view.clone())
                }))
                .into_any_element(),
        )
    }

    /// What replaces the composer for a child that takes no messages.
    pub(super) fn subagent_read_only(&self) -> Option<Entity<SubagentReadOnlyComposerView>> {
        self.subagents.read_only.clone()
    }

    /// The Session panel's flat list of reachable descendants, and what its
    /// title row says of them.
    pub(super) fn subagents_section(&self, cx: &App) -> Option<(String, AnyElement)> {
        let (session, view) = self.subagents.section.as_ref()?;
        let catalog = self.subagents.catalogs.get(session)?;
        if catalog.entries.is_empty() && catalog.state != ProjectionState::Error {
            return None;
        }
        let progress = view.read(cx).activity_progress().to_owned();
        Some((progress, view.clone().into_any_element()))
    }
}

#[cfg(test)]
mod activity_tests {
    use super::*;

    #[test]
    fn rebuilding_a_large_list_takes_a_tenth_of_the_time_at_most() {
        assert_eq!(gather_for(Duration::ZERO), GATHER);
        assert_eq!(gather_for(Duration::from_millis(1)), GATHER);
        assert_eq!(gather_for(Duration::from_millis(20)), Duration::from_millis(180));
    }

    #[test]
    fn a_new_child_has_its_title_before_the_session_list_does() {
        let mut state = Subagents::default();
        state.adopt("child", serde_json::from_value(json!({"title": "Count the files"})).unwrap());
        assert_eq!(state.titles["child"], "Count the files");
        state.adopt("child", serde_json::from_value(json!({"title": null})).unwrap());
        assert_eq!(state.titles["child"], "Count the files");
    }

    #[test]
    fn another_trees_child_does_not_keep_the_previous_catalog() {
        let mut state = Subagents::default();
        state.enter(Some("first"));
        state.adopt("first", serde_json::from_value(json!({
            "subagentCatalog": [{"id": "old-child", "mode": "continuable"}]
        })).unwrap());
        state.adopt("old-child", serde_json::from_value(json!({"title": "A long-running first tree"})).unwrap());
        state.enter(Some("old-child"));
        let generation = state.tree;
        assert!(state.values.contains_key("old-child"));

        let next = SubagentAddress {
            parent_session_id: "other-root".into(),
            child_session_id: "new-child".into(),
            mode: SubagentMode::Continuable,
        };
        state.know(&next);
        state.enter(Some("new-child"));
        assert_eq!(state.tree, generation + 1);
        assert_eq!(state.address_of("new-child"), Some(next));
        assert!(state.address_of("old-child").is_none());
        assert!(state.values.is_empty() && state.titles.is_empty());
        assert!(!state.projections.contains_key("first"));
    }

    #[test]
    fn a_large_level_is_read_a_few_sessions_at_a_time_and_in_order() {
        let mut reads = Reads::default();
        for index in 0..250 {
            reads.waiting.push_back((index.to_string(), false));
        }
        let first: Vec<_> = std::iter::from_fn(|| reads.start_next()).map(|(id, _)| id).collect();
        assert_eq!(first, (0..READS_AT_ONCE).map(|index| index.to_string()).collect::<Vec<_>>());

        reads.finish();
        assert_eq!(reads.start_next(), Some((READS_AT_ONCE.to_string(), false)));
        assert_eq!(reads.start_next(), None);

        let mut read = READS_AT_ONCE + 1;
        while reads.running > 0 {
            reads.finish();
            read += usize::from(reads.start_next().is_some());
        }
        assert_eq!(read, 250);
    }

    #[test]
    fn nested_navigation_and_last_turn_time_follow_held_projections() {
        let mut state = Subagents::default();
        for (parent, child) in [("root", "a"), ("a", "b")] {
            state.adopt(parent, serde_json::from_value(json!({
                "subagentCatalog": [{"id": child, "mode": "continuable"}]
            })).unwrap());
        }
        assert_eq!(state.wire_address("b"), json!({
            "kind": "subagent", "parentSessionId": "a", "childSessionId": "b", "mode": "continuable"
        }));
        state.adopt("b", serde_json::from_value(json!({
            "subagentTiming": {"lastTurnEndedAt": 431, "lastTurnCompleted": true}
        })).unwrap());
        assert_eq!(state.values["b"].1, Some(431));
        state.adopt("b", WireValues::default());
        assert_eq!(state.values["b"].1, None);
    }

    #[test]
    fn a_missing_parent_catalog_does_not_erase_the_address_of_an_open_child() {
        let mut state = Subagents::default();
        let address = SubagentAddress {
            parent_session_id: "parent".into(),
            child_session_id: "child".into(),
            mode: SubagentMode::OneShot,
        };
        state.know(&address);
        state.adopt("parent", WireValues::default());
        assert_eq!(state.address_of("child"), Some(address));
        assert_eq!(state.ancestry("child"), ["parent", "child"]);
        state.adopt("parent", WireValues { subagent_catalog: Some(Vec::new()), ..Default::default() });
        assert_eq!(state.address_of("child"), None);
    }

    #[test]
    fn reading_a_parent_for_the_breadcrumb_keeps_the_request_for_its_children() {
        let mut state = Subagents::default();
        assert!(state.queue_read("parent", false));
        assert_eq!(state.reads.start_next(), Some(("parent".into(), false)));
        assert!(!state.queue_read("parent", true));
        assert!(!state.queue_read("parent", false));
        assert_eq!(state.again.remove("parent"), Some(true));
    }

    #[gpui::test]
    fn a_child_start_and_stop_reach_two_readers_with_older_catalogs(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
        let (first, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        let readers = first.update_in(cx, |_, window, cx| {
            let side = super::super::side_chat::Embedding::fixture(first.downgrade(), "parent".into());
            [first.clone(), cx.new(|cx| Hero::build(Some(side), None, window, cx))]
        });
        let child = SubagentAddress {
            parent_session_id: "parent".into(),
            child_session_id: "child".into(),
            mode: SubagentMode::Continuable,
        };
        for reader in readers {
            reader.update_in(cx, |hero, window, cx| {
                hero.subagents.know(&child);
                hero.publish_subagents(cx);
                assert!(hero.running_children().is_empty());
                let status = |running| json!({"type": "emit", "event": "api-session/status", "args": ["child", running]});
                hero.session_event(&status(true), window, cx);
                hero.publish_subagents(cx);
                assert_eq!(hero.running_children(), ["child"]);
                hero.session_event(&status(false), window, cx);
                hero.publish_subagents(cx);
                assert!(hero.running_children().is_empty());
            });
        }
    }
}
