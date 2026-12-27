//! The workspace Files page: the directory tree, the workspace search and the
//! search's exclusion settings.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use dsh_client_ui_primitives::units::u129a::FileTypeIcon;
use dsh_client_ui_primitives::units::u146c::{TextInput, TextInputEvent};
use dsh_client_ui_sidebar_files::units::u162a::{match_ranges, natural_name_cmp};
use dsh_client_ui_sidebar_files::units::u162c::{
    AddRuleResult, ExclusionRule, RuleInvalidReason, WorkspaceSearchPreferences, add_rule,
    changed_search_preferences, default_rules, default_search_preferences, enabled_paths,
    is_default_rules, is_hidden_entry, read_search_preferences, remove_rule, set_rule_enabled,
};
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, InputModality, Localize, icon};
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, FontWeight, HighlightStyle,
    KeyDownEvent, MouseButton, ScrollHandle, SharedString, Stateful, StyledText, Subscription,
    Window, div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::object_menu::{self, Object};
use super::shared_preferences;
use crate::transport::{self, Mux};

const NS: &str = "sidebarFiles";
const FILTERS: &str = "files-panel-filters";
const INDENT: f32 = 22.0;
/// Rows drawn at once.
const MAX_ROWS: usize = 2000;
/// Pause after a keystroke before the Host searches.
const SEARCH_PAUSE: Duration = Duration::from_millis(150);
/// Pause that gathers the changes of one burst into one read.
const REFRESH_PAUSE: Duration = Duration::from_millis(200);

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub(super) enum EntryKind {
    File,
    Directory,
    #[serde(other)]
    Other,
}

#[derive(Deserialize, Clone)]
struct Entry {
    name: String,
    #[serde(rename = "type")]
    kind: EntryKind,
}

#[derive(Deserialize)]
struct Listing {
    entries: Vec<Entry>,
    truncated: bool,
}

#[derive(Deserialize)]
struct Match {
    path: String,
    #[serde(rename = "type")]
    kind: EntryKind,
}

#[derive(Deserialize)]
struct Answer {
    matches: Vec<Match>,
    truncated: bool,
    incomplete: bool,
}

/// Children by directory path; the root's path is empty.
type Levels = BTreeMap<String, Level>;

enum Level {
    Loading,
    Ready {
        entries: Vec<Entry>,
        truncated: bool,
    },
    Failed,
}

struct Found {
    query: String,
    count: usize,
    levels: Levels,
    collapsed: BTreeSet<String>,
    truncated: bool,
    incomplete: bool,
    /// Why an empty result may still hide matches.
    hint: Option<&'static str>,
}

#[derive(Default)]
struct Search {
    revision: u64,
    pending: bool,
    result: Option<Result<Found, SharedString>>,
}

enum Row {
    Entry {
        path: String,
        name: String,
        kind: EntryKind,
        depth: usize,
        expanded: bool,
    },
    Note {
        text: SharedString,
        depth: usize,
    },
}

pub(super) enum FilesEvent {
    Open {
        path: String,
        name: SharedString,
    },
    /// Escape with nothing left to close inside the panel beside a preview.
    Close,
}

pub(super) struct FilesPanel {
    session: Option<String>,
    root: String,
    levels: Levels,
    expanded: BTreeSet<String>,
    query: Entity<TextInput>,
    rule: Entity<TextInput>,
    pub(super) search_open: bool,
    search: Search,
    preferences: WorkspaceSearchPreferences,
    /// Exclusion rules being edited, while the settings are open.
    draft: Option<Vec<ExclusionRule>>,
    invalid: Option<RuleInvalidReason>,
    /// Drawn as a card beside a preview, with its search bar always shown.
    beside: bool,
    /// The previewed file, marked in the tree.
    current: Option<String>,
    /// Whether the tree has still to scroll to the previewed file.
    reveal: bool,
    /// The row the keyboard is on while the tree has the focus.
    cursor: Option<String>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The open directories, observed on the Host.
    watch: Option<(BTreeSet<String>, Mux)>,
    refresh_queued: bool,
    _inputs: [Subscription; 2],
}

impl EventEmitter<FilesEvent> for FilesPanel {}

fn stored_preferences() -> Map<String, Value> {
    shared_preferences::get(shared_preferences::FILE_SEARCH)
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

fn sort(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        (a.kind != EntryKind::Directory)
            .cmp(&(b.kind != EntryKind::Directory))
            .then_with(|| natural_name_cmp(&a.name, &b.name))
    });
}

/// The matches under the directories that hold them.
fn result_levels(root: &str, matches: Vec<Match>) -> Levels {
    let mut children: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
    children.entry(String::new()).or_default();
    let prefix = format!("{}/", root.trim_end_matches('/'));
    for found in matches {
        let path = found.path.strip_prefix(&prefix).unwrap_or(&found.path);
        let mut parent = String::new();
        let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        for (ix, part) in parts.iter().enumerate() {
            let kind = if ix + 1 == parts.len() {
                found.kind
            } else {
                EntryKind::Directory
            };
            let level = children.entry(parent.clone()).or_default();
            if !level.iter().any(|entry| entry.name == *part) {
                level.push(Entry {
                    name: (*part).to_owned(),
                    kind,
                });
            }
            parent = join(&parent, part);
        }
    }
    children
        .into_iter()
        .map(|(path, mut entries)| {
            sort(&mut entries);
            (
                path,
                Level::Ready {
                    entries,
                    truncated: false,
                },
            )
        })
        .collect()
}

fn empty_hint(hidden: bool, excluded: bool, ignored: bool) -> Option<&'static str> {
    Some(match (hidden, excluded, ignored) {
        (true, true, true) => "search.emptyHint.all",
        (true, true, false) => "search.emptyHint.both",
        (true, false, true) => "search.emptyHint.hiddenIgnored",
        (true, false, false) => "search.emptyHint.hidden",
        (false, true, true) => "search.emptyHint.excludedIgnored",
        (false, true, false) => "search.emptyHint.excluded",
        (false, false, true) => "search.emptyHint.ignored",
        (false, false, false) => return None,
    })
}

fn small_tool(
    id: &'static str,
    glyph: &'static str,
    tip: SharedString,
    on: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 8.0)), px(dsh_ui_prelude::touch::pick(0.0, 6.0)))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .when(on, |tool| tool.bg(p.alias_interactive_bg_hover))
        .hover(move |tool| tool.bg(p.alias_interactive_bg_hover))
        .child(icon(glyph).size(14.0).color(if on {
            p.alias_label_primary
        } else {
            p.alias_label_secondary
        }))
        .child(hint(id, tip, Side::Bottom).delay(500).live())
}

impl FilesPanel {
    pub(super) fn new(beside: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let size = cx.theme().typography.secondary_size();
        let dimmed = cx.theme().palette.alias_label_dimmed;
        let input = |window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut input = TextInput::new("", size, window, cx);
                input.placeholder_color = Some(dimmed);
                input
            })
        };
        let query = input(window, cx);
        let rule = input(window, cx);
        let inputs = [
            cx.subscribe_in(&query, window, |panel, _, event, window, cx| match event {
                TextInputEvent::Changed => panel.search(true, window, cx),
                _ => cx.notify(),
            }),
            cx.subscribe(&rule, |panel, rule, event, cx| match event {
                TextInputEvent::Enter => {
                    let Some(draft) = &panel.draft else { return };
                    let text = rule.read(cx).value().to_owned();
                    match add_rule(draft, &text) {
                        AddRuleResult::Ok { rules } => {
                            panel.draft = Some(rules);
                            panel.invalid = None;
                            rule.update(cx, |rule, cx| rule.set_value("", cx));
                        }
                        AddRuleResult::Invalid { reason } => panel.invalid = Some(reason),
                    }
                    cx.notify();
                }
                TextInputEvent::Changed => {
                    panel.invalid = None;
                    cx.notify();
                }
                _ => cx.notify(),
            }),
        ];
        Self {
            session: None,
            root: String::new(),
            levels: Levels::new(),
            expanded: BTreeSet::new(),
            query,
            rule,
            search_open: beside,
            search: Search::default(),
            preferences: default_search_preferences(),
            draft: None,
            invalid: None,
            beside,
            current: None,
            reveal: false,
            cursor: None,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            watch: None,
            refresh_queued: false,
            _inputs: inputs,
        }
    }

    /// Whether the panel shows `root` as `session` reads it.
    pub(super) fn shows(&self, session: Option<&str>, root: &str) -> bool {
        self.session.as_deref() == session && self.root == root
    }

    /// Show another workspace. Its tree starts over when the root differs.
    pub(super) fn show(
        &mut self,
        session: Option<String>,
        root: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let moved = self.root != root;
        self.session = session;
        if moved {
            self.root = root;
            self.levels.clear();
            self.expanded.clear();
            self.cursor = None;
            self.reveal = self.current.is_some();
            self.search = Search {
                revision: self.search.revision + 1,
                ..Search::default()
            };
            self.query.update(cx, |query, cx| query.set_value("", cx));
            self.draft = None;
            self.preferences = stored_preferences()
                .get(self.root.trim_end_matches('/'))
                .map_or_else(default_search_preferences, read_search_preferences);
        }
        self.watch = None;
        self.open_parents();
        self.refresh(window, cx);
        self.observe(window, cx);
    }

    /// Mark the previewed file and open the directories above it.
    pub(super) fn set_current(&mut self, path: &str, window: &Window, cx: &mut Context<Self>) {
        if self.current.as_deref() == Some(path) {
            return;
        }
        self.current = Some(path.to_owned());
        self.reveal = true;
        for parent in self.open_parents() {
            self.list(parent, window, cx);
        }
        self.observe(window, cx);
        cx.notify();
    }

    pub(super) fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Expands the directories above the previewed file and returns the ones
    /// that were closed.
    fn open_parents(&mut self) -> Vec<String> {
        let Some(path) = self.current.clone().filter(|path| !path.starts_with('/')) else {
            return Vec::new();
        };
        path.match_indices('/')
            .map(|(end, _)| path[..end].to_owned())
            .filter(|parent| self.expanded.insert(parent.clone()))
            .collect()
    }

    /// Read and observe the directories again: a watch ends with the connection
    /// it came over.
    pub(super) fn follow_again(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.watch.take().is_some() {
            self.refresh(window, cx);
            self.observe(window, cx);
        }
    }

    /// Stop observing the directories until the panel is shown again.
    pub(super) fn park(&mut self) {
        self.watch = None;
        self.session = None;
    }

    /// Observe the root and every open directory, and read them again after a
    /// change.
    fn observe(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            self.watch = None;
            return;
        };
        let mut open = self.expanded.clone();
        open.insert(String::new());
        if self.watch.as_ref().is_some_and(|(paths, _)| *paths == open) {
            return;
        }
        let endpoints: Vec<_> = open
            .iter()
            .map(|path| {
                (
                    "workspaceFiles/changes",
                    json!({"workspaceFileScopeId": session, "path": path}),
                )
            })
            .collect();
        let panel = cx.weak_entity();
        let target = window.to_async(cx);
        let watch = Mux::open(
            &endpoints,
            move |_, frame| {
                if frame.get("change").is_some() {
                    let _ = target.clone().update(|window, cx| {
                        let _ = panel.update(cx, |panel, cx| panel.refresh_soon(window, cx));
                    });
                }
            },
            // Without a watch the tree still reloads by hand.
            |error| log::warn!("{error}"),
        );
        self.watch = watch.ok().map(|watch| (open, watch));
    }

    fn refresh_soon(&mut self, window: &Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.refresh_queued, true) {
            return;
        }
        cx.spawn_in(window, async move |panel, cx| {
            cx.background_executor().timer(REFRESH_PAUSE).await;
            let _ = panel.update_in(cx, |panel, window, cx| {
                panel.refresh_queued = false;
                panel.refresh(window, cx);
            });
        })
        .detach();
    }

    /// Read the root and every open directory again, then repeat the search.
    pub(super) fn refresh(&mut self, window: &Window, cx: &mut Context<Self>) {
        let open: Vec<String> = std::iter::once(String::new())
            .chain(self.expanded.iter().cloned())
            .collect();
        for path in open {
            self.list(path, window, cx);
        }
        if self.search.result.is_some() {
            self.search(false, window, cx);
        }
    }

    fn list(&mut self, path: String, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        // A listing on screen stays until the next one arrives.
        if !matches!(self.levels.get(&path), Some(Level::Ready { .. })) {
            self.levels.insert(path.clone(), Level::Loading);
        }
        let root = self.root.clone();
        cx.notify();
        cx.spawn_in(window, async move |panel, cx| {
            let result = transport::unary::<Listing>(
                "workspaceFiles/list",
                json!({"workspaceFileScopeId": session, "path": path}),
            )
            .await;
            let _ = panel.update(cx, |panel, cx| {
                if panel.root != root {
                    return;
                }
                let level = match result {
                    Ok(mut listing) => {
                        sort(&mut listing.entries);
                        Level::Ready {
                            entries: listing.entries,
                            truncated: listing.truncated,
                        }
                    }
                    Err(error) => {
                        log::warn!("list {path}: {error}");
                        Level::Failed
                    }
                };
                panel.levels.insert(path, level);
                cx.notify();
            });
        })
        .detach();
    }

    fn search(&mut self, typed: bool, window: &Window, cx: &mut Context<Self>) {
        self.search.revision += 1;
        let revision = self.search.revision;
        let query = self.query.read(cx).value().trim().to_owned();
        let Some(session) = self.session.clone().filter(|_| !query.is_empty()) else {
            self.search.pending = false;
            self.search.result = None;
            cx.notify();
            return;
        };
        self.search.pending = true;
        cx.notify();
        let root = self.root.clone();
        let preferences = self.preferences.clone();
        let excluded = enabled_paths(&preferences.rules);
        cx.spawn_in(window, async move |panel, cx| {
            if typed {
                cx.background_executor().timer(SEARCH_PAUSE).await;
                let current = panel.update(cx, |panel, _| panel.search.revision == revision);
                if !current.unwrap_or(false) {
                    return;
                }
            }
            let result = transport::unary::<Answer>(
                "workspaceFiles/search",
                json!({
                    "workspaceFileScopeId": session,
                    "request": {
                        "query": query,
                        "excludedPaths": excluded,
                        "includeHidden": preferences.show_hidden,
                        "respectGitignore": preferences.respect_gitignore,
                    },
                }),
            )
            .await;
            let _ = panel.update(cx, |panel, cx| {
                if panel.search.revision != revision {
                    return;
                }
                panel.search.pending = false;
                // The same search again, after a file changed, keeps its folds.
                let collapsed = match panel.search.result.take() {
                    Some(Ok(shown)) if shown.query == query => shown.collapsed,
                    _ => BTreeSet::new(),
                };
                panel.search.result = Some(match result {
                    Ok(answer) => Ok(Found {
                        query,
                        count: answer.matches.len(),
                        levels: result_levels(&root, answer.matches),
                        collapsed,
                        truncated: answer.truncated,
                        incomplete: answer.incomplete,
                        hint: empty_hint(
                            !preferences.show_hidden,
                            !excluded.is_empty(),
                            preferences.respect_gitignore,
                        ),
                    }),
                    Err(error) => Err(error.to_string().into()),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn save_preferences(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mut stored = stored_preferences();
        let key = self.root.trim_end_matches('/').to_owned();
        match changed_search_preferences(&self.preferences)
            .and_then(|changed| serde_json::to_value(changed).ok())
        {
            Some(changed) => stored.insert(key, changed),
            None => stored.remove(&key),
        };
        shared_preferences::set(shared_preferences::FILE_SEARCH, Value::Object(stored).to_string());
        self.search(false, window, cx);
    }

    /// Show the search bar and put the caret in it, or hide it.
    pub(super) fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = !self.search_open;
        self.draft = None;
        if self.search_open {
            let focus = self.query.read(cx).focus.clone();
            window.focus(&focus);
        }
        cx.notify();
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |query, cx| query.set_value("", cx));
        let focus = self.query.read(cx).focus.clone();
        window.focus(&focus);
        self.search(false, window, cx);
    }

    fn close_settings(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(rules) = self.draft.take() else {
            return;
        };
        self.invalid = None;
        self.rule.update(cx, |rule, cx| rule.set_value("", cx));
        if rules != self.preferences.rules {
            self.preferences.rules = rules;
            self.save_preferences(window, cx);
        }
        cx.notify();
    }

    fn toggle(&mut self, path: String, window: &Window, cx: &mut Context<Self>) {
        if let Some(Ok(found)) = &mut self.search.result {
            if !found.collapsed.remove(&path) {
                found.collapsed.insert(path);
            }
        } else if !self.expanded.remove(&path) {
            self.expanded.insert(path.clone());
            self.list(path, window, cx);
        }
        self.observe(window, cx);
        cx.notify();
    }

    fn press(
        &mut self,
        path: String,
        name: String,
        kind: EntryKind,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        match kind {
            EntryKind::Directory => self.toggle(path, window, cx),
            EntryKind::File => cx.emit(FilesEvent::Open {
                path,
                name: name.into(),
            }),
            EntryKind::Other => {}
        }
    }

    /// Move the keyboard between the search field and the rows, or press the
    /// row it is on. Returns whether the key was used.
    fn row_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let in_tree = self.focus.is_focused(window);
        let in_field = self.query.read(cx).focus.is_focused(window);
        if !in_tree && !in_field {
            return false;
        }
        let rows = self.rows(cx);
        let at = rows.iter().position(
            |row| matches!(row, Row::Entry { path, .. } if Some(path) == self.cursor.as_ref()),
        );
        let usable = |row: &Row| {
            !matches!(
                row,
                Row::Note { .. }
                    | Row::Entry {
                        kind: EntryKind::Other,
                        ..
                    }
            )
        };
        let next = match key {
            "down" if in_field => rows.iter().position(usable),
            "down" => rows
                .iter()
                .enumerate()
                .skip(at.map_or(0, |at| at + 1))
                .find(|(_, row)| usable(row))
                .map(|(ix, _)| ix),
            "up" if in_tree => {
                let next = rows[..at.unwrap_or(0)].iter().rposition(usable);
                if next.is_none() && self.search_open {
                    self.cursor = None;
                    let focus = self.query.read(cx).focus.clone();
                    window.focus(&focus);
                    cx.notify();
                    return true;
                }
                next
            }
            "enter" | "space" if in_tree => {
                let Some(Row::Entry {
                    path, name, kind, ..
                }) = at.and_then(|at| rows.into_iter().nth(at))
                else {
                    return false;
                };
                self.press(path, name, kind, window, cx);
                return true;
            }
            _ => return false,
        };
        if let Some(ix) = next
            && let Some(Row::Entry { path, .. }) = rows.get(ix)
        {
            self.cursor = Some(path.clone());
            self.scroll.scroll_to_item(ix);
            window.focus(&self.focus);
            cx.notify();
        }
        true
    }

    fn rows(&self, cx: &App) -> Vec<Row> {
        let mut rows = Vec::new();
        match &self.search.result {
            Some(Ok(found)) => self.push_level(
                &found.levels,
                &|path| !found.collapsed.contains(path),
                "",
                0,
                &mut rows,
                cx,
            ),
            Some(Err(_)) => {}
            None => self.push_level(
                &self.levels,
                &|path| self.expanded.contains(path),
                "",
                0,
                &mut rows,
                cx,
            ),
        }
        rows
    }

    fn push_level(
        &self,
        levels: &Levels,
        open: &dyn Fn(&str) -> bool,
        path: &str,
        depth: usize,
        rows: &mut Vec<Row>,
        cx: &App,
    ) {
        let mut note = |key: &str, rows: &mut Vec<Row>| {
            rows.push(Row::Note {
                text: cx.t(NS, key),
                depth,
            });
        };
        let (entries, truncated) = match levels.get(path) {
            None | Some(Level::Loading) => return note("loading", rows),
            Some(Level::Failed) => {
                return rows.push(Row::Note {
                    text: cx.t("common", "load.failed"),
                    depth,
                });
            }
            Some(Level::Ready { entries, truncated }) => (entries, *truncated),
        };
        let searching = self.search.result.is_some();
        let mut shown = 0;
        for entry in entries {
            if !self.preferences.show_hidden && !searching && is_hidden_entry(&entry.name) {
                continue;
            }
            shown += 1;
            if rows.len() >= MAX_ROWS {
                return note("truncated", rows);
            }
            let path = join(path, &entry.name);
            let expanded = entry.kind == EntryKind::Directory && open(&path);
            rows.push(Row::Entry {
                path: path.clone(),
                name: entry.name.clone(),
                kind: entry.kind,
                depth,
                expanded,
            });
            if expanded {
                self.push_level(levels, open, &path, depth + 1, rows, cx);
            }
        }
        if shown == 0 && !searching {
            note(
                if entries.is_empty() {
                    "empty"
                } else {
                    "emptyHidden"
                },
                rows,
            );
        }
        if truncated {
            note("truncated", rows);
        }
    }

    fn search_bar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let placeholder = cx.t(NS, "search.placeholder").to_string();
        if self.query.read(cx).placeholder != placeholder {
            self.query
                .update(cx, |query, cx| query.configure(placeholder, false, cx));
        }
        let query = self.query.read(cx);
        let focused = query.focus.is_focused(window);
        let filled = !query.value().is_empty();
        let hidden = self.preferences.show_hidden;
        div()
            .flex_none()
            .h(px(42.0))
            .px(px(8.0))
            .pt(px(8.0))
            .pb(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(dsh_ui_prelude::touch::pick(2.0, 16.0)))
                    .h_full()
                    .px(px(2.0))
                    .bg(p.alias_bg_layer_1)
                    .border(hairline())
                    .border_color(if focused {
                        p.alias_state_business_primary
                    } else {
                        p.alias_border_l4
                    })
                    .rounded(px(radius::MD))
                    .child(
                        small_tool(
                            "files-search-settings",
                            "search-outline",
                            cx.t(NS, "search.settings"),
                            self.draft.is_some(),
                            cx,
                        )
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                            // The panel's own outside press would close it first.
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(|panel, event, window, cx| {
                            if super::press::closed_by(FILTERS, event) {
                                return;
                            }
                            if panel.draft.is_some() {
                                panel.close_settings(window, cx);
                            } else {
                                panel.draft = Some(panel.preferences.rules.clone());
                                let focus = panel.rule.read(cx).focus.clone();
                                window.focus(&focus);
                                cx.notify();
                            }
                        })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(4.0))
                            .child(self.query.clone()),
                    )
                    .child(
                        small_tool(
                            "files-show-hidden",
                            if hidden {
                                "eye-outline"
                            } else {
                                "eye-off-outline"
                            },
                            cx.t(NS, "search.showHidden"),
                            hidden,
                            cx,
                        )
                        .on_click(cx.listener(|panel, _, window, cx| {
                            panel.preferences.show_hidden = !panel.preferences.show_hidden;
                            panel.save_preferences(window, cx);
                        })),
                    )
                    .when(filled, |field| {
                        field.child(
                            small_tool(
                                "files-search-clear",
                                "close-outline",
                                cx.t(NS, "search.clear"),
                                false,
                                cx,
                            )
                            .on_click(
                                cx.listener(|panel, _, window, cx| panel.clear_search(window, cx)),
                            ),
                        )
                    }),
            )
            .into_any_element()
    }

    fn status(&self, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        let count = match &self.search.result {
            Some(Ok(found)) => Some(found.count.to_string()),
            _ => None,
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .min_h(px(18.0))
            .px(px(18.0))
            .pt(px(2.0))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_tertiary)
            .when_some(count, |status, count| {
                status.child(cx.t_with(NS, "search.results", &[("count", &count)]))
            })
            .when(self.search.pending, |status| {
                status.child(super::tool_cards::spinner(
                    "files-search-spinner".to_owned(),
                    12.0,
                    p.alias_state_business_primary.into(),
                ))
            })
            .into_any_element()
    }

    fn row(
        &self,
        row: Row,
        query: Option<&str>,
        keyboard: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let (path, name, kind, depth, expanded) = match row {
            Row::Note { text, depth } => {
                return div()
                    .pl(px(10.0 + INDENT * depth as f32))
                    .pr(px(10.0))
                    .py(px(3.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .child(text)
                    .into_any_element();
            }
            Row::Entry {
                path,
                name,
                kind,
                depth,
                expanded,
            } => (path, name, kind, depth, expanded),
        };
        let glyph = match kind {
            EntryKind::Directory => icon(if expanded {
                "folder-open"
            } else {
                "folder-close"
            })
            .size(16.0)
            .color(p.alias_label_tertiary)
            .into_any_element(),
            _ => FileTypeIcon::path(name.clone())
                .size(16.0)
                .render(cx)
                .into_any_element(),
        };
        let label = match query {
            Some(query) => {
                let marks: Vec<_> = match_ranges(&name, query)
                    .into_iter()
                    // Lower-casing can change the length of other scripts.
                    .filter(|range| name.get(range.start..range.start + range.length).is_some())
                    .map(|range| {
                        (
                            range.start..range.start + range.length,
                            HighlightStyle {
                                color: Some(p.alias_state_business_primary.into()),
                                ..Default::default()
                            },
                        )
                    })
                    .collect();
                truncated(StyledText::new(name.clone()).with_highlights(marks))
            }
            None => truncated(name.clone()),
        };
        let hidden = is_hidden_entry(&name);
        let object = match kind {
            EntryKind::Directory => Some(Object::Directory(path.clone())),
            EntryKind::File => Some(Object::File(path.clone())),
            EntryKind::Other => None,
        };
        let pressed = path.clone();
        let current = self.current.as_ref() == Some(&path);
        let ring =
            (keyboard && self.cursor.as_ref() == Some(&path)).then(|| cx.theme().focus_ring());
        let rest = if current {
            p.alias_interactive_bg_active
        } else {
            p.alias_interactive_bg_hover
        };
        let row = div()
            .id(SharedString::from(format!("file-row-{path}")))
            .relative()
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), _, _| {
                        crate::diagnostics::set_file_target(Some(&path), bounds);
                    },
                )
                .absolute()
                .inset_0(),
            )
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .py(px(5.0))
            .px(px(10.0))
            .rounded(px(radius::MD))
            .when(hidden, |row| row.text_color(p.alias_label_secondary))
            .map(|row| match kind {
                EntryKind::Other => row.text_color(p.alias_label_tertiary),
                _ => row.cursor_pointer().hover(move |row| row.bg(rest)),
            })
            .when(current, |row| row.bg(rest))
            .when_some(ring, |row, ring| row.shadow(vec![ring]))
            .on_click(cx.listener(move |panel, _, window, cx| {
                panel.cursor = Some(pressed.clone());
                window.focus(&panel.focus);
                panel.press(pressed.clone(), name.clone(), kind, window, cx);
            }))
            .when_some(object, |row, object| {
                row.on_mouse_down(MouseButton::Right, object_menu::trigger(object))
            })
            .child(glyph)
            .child(label);
        div()
            .flex_none()
            .pl(px(INDENT * depth as f32))
            .child(row)
            .into_any_element()
    }

    /// What follows the results: why there are none, or what is missing.
    fn result_notes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = cx.theme().palette;
        let note = || {
            div()
                .px(px(10.0))
                .py(px(3.0))
                .text_size(px(12.0))
                .text_color(p.alias_label_tertiary)
        };
        match &self.search.result {
            None => Vec::new(),
            Some(Err(message)) => vec![
                note()
                    .child(cx.t_with(NS, "search.failed", &[("message", message)]))
                    .into_any_element(),
                div()
                    .flex()
                    .pl(px(10.0))
                    .pt(px(6.0))
                    .child(
                        div()
                            .id("files-search-retry")
                            .flex()
                            .items_center()
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(radius::SM))
                            .border(hairline())
                            .border_color(p.alias_border_l3)
                            .text_size(px(12.0))
                            .cursor_pointer()
                            .hover(move |button| button.bg(p.alias_interactive_bg_hover))
                            .on_click(cx.listener(|panel, _, window, cx| {
                                panel.search(false, window, cx);
                            }))
                            .child(cx.t(NS, "search.retry")),
                    )
                    .into_any_element(),
            ],
            Some(Ok(found)) => {
                let mut notes = Vec::new();
                if found.count == 0 {
                    notes.push(
                        note()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .child(cx.t(NS, "search.empty"))
                            .when_some(found.hint, |line, key| {
                                line.child(
                                    div()
                                        .id("files-search-hint")
                                        .relative()
                                        .flex()
                                        .flex_none()
                                        .items_center()
                                        .justify_center()
                                        .size(px(20.0))
                                        .hit_slop(dsh_ui_prelude::touch::slop(20.0), dsh_ui_prelude::touch::slop(20.0))
                                        .my(px(-2.0))
                                        .rounded(px(radius::SM))
                                        .hover(move |info| info.bg(p.alias_interactive_bg_hover))
                                        .child(
                                            icon("info-outline")
                                                .size(11.0)
                                                .color(p.alias_label_caption),
                                        )
                                        .child(
                                            hint("files-search-hint", cx.t(NS, key), Side::Bottom)
                                                .delay(300)
                                                .max_width(300.0)
                                                .live(),
                                        ),
                                )
                            })
                            .into_any_element(),
                    );
                }
                if found.truncated {
                    let count = found.count.to_string();
                    notes.push(
                        note()
                            .child(cx.t_with(NS, "search.truncated", &[("count", &count)]))
                            .into_any_element(),
                    );
                }
                if found.incomplete {
                    notes.push(
                        note()
                            .child(cx.t(NS, "search.incomplete"))
                            .into_any_element(),
                    );
                }
                notes
            }
        }
    }

    fn checkbox(checked: bool, cx: &App) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(14.0))
            .mx(px(1.0))
            .rounded(px(2.5))
            .border_1()
            .map(|mark| {
                if checked {
                    mark.bg(p.alias_state_business_primary)
                        .border_color(p.alias_state_business_primary)
                        .child(
                            icon("check-outline")
                                .medium()
                                .size(11.0)
                                .color(p.alias_label_on_color),
                        )
                } else {
                    mark.bg(p.alias_bg_base).border_color(p.alias_label_caption)
                }
            })
    }

    fn settings(
        &self,
        rules: &[ExclusionRule],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let placeholder = cx.t(NS, "settings.add").to_string();
        if self.rule.read(cx).placeholder != placeholder {
            self.rule
                .update(cx, |rule, cx| rule.configure(placeholder, false, cx));
        }
        let adding = self.rule.read(cx).focus.is_focused(window);
        let gitignore = self.preferences.respect_gitignore;
        let invalid = self.invalid.map(|reason| match reason {
            RuleInvalidReason::Empty => "settings.invalid.empty",
            RuleInvalidReason::Nul => "settings.invalid.nul",
            RuleInvalidReason::Absolute => "settings.invalid.absolute",
            RuleInvalidReason::Parent => "settings.invalid.parent",
            RuleInvalidReason::Glob => "settings.invalid.glob",
        });
        let line = || {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .min_h(px(32.0))
                .pl(px(2.0))
        };
        div()
            .id("files-settings")
            .absolute()
            .top(px(42.0))
            .right(px(8.0))
            .bottom(px(8.0))
            .left(px(8.0))
            .flex()
            .flex_col()
            .pt(px(6.0))
            .pb(px(6.0))
            .pr(px(4.0))
            .pl(px(10.0))
            .rounded(px(radius::LG))
            .bg(p.alias_bg_base)
            .shadow(cx.theme().elevation_prominent(p.alias_border_l4))
            .occlude()
            .on_mouse_down_out(cx.listener(|panel, event: &gpui::MouseDownEvent, window, cx| {
                super::press::dismissed(FILTERS, event.position);
                panel.close_settings(window, cx);
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(dsh_ui_prelude::touch::pick(2.0, 12.0)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::MEDIUM)
                            .child(cx.t(NS, "settings.title")),
                    )
                    .when(!is_default_rules(rules), |header| {
                        header.child(
                            small_tool(
                                "files-settings-restore",
                                "refresh-outline",
                                cx.t(NS, "settings.restore"),
                                false,
                                cx,
                            )
                            .size(px(28.0))
                            .on_click(cx.listener(
                                |panel, _, _, cx| {
                                    panel.draft = Some(default_rules());
                                    cx.notify();
                                },
                            )),
                        )
                    })
                    .child(
                        small_tool(
                            "files-settings-close",
                            "close-outline",
                            cx.t(NS, "settings.close"),
                            false,
                            cx,
                        )
                        .size(px(28.0))
                        .on_click(
                            cx.listener(|panel, _, window, cx| panel.close_settings(window, cx)),
                        ),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .mb(px(4.0))
                    .pr(px(6.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .child(cx.t(NS, "settings.description")),
            )
            .child(
                line()
                    .id("files-respect-gitignore")
                    .border_t(hairline())
                    .border_color(p.alias_border_l3)
                    .cursor_pointer()
                    .on_click(cx.listener(move |panel, _, window, cx| {
                        panel.preferences.respect_gitignore = !gitignore;
                        panel.save_preferences(window, cx);
                    }))
                    .child(Self::checkbox(gitignore, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .py(px(6.0))
                            .child(cx.t(NS, "settings.respectGitignore")),
                    ),
            )
            .child(
                line()
                    .pr(px(6.0))
                    .border_t(hairline())
                    .border_color(if adding {
                        p.alias_state_business_primary
                    } else {
                        p.alias_border_l3
                    })
                    .child(
                        icon("plus-outline")
                            .size(14.0)
                            .color(p.alias_label_tertiary),
                    )
                    .child(div().flex_1().min_w_0().child(self.rule.clone())),
            )
            .when_some(invalid, |panel, key| {
                panel.child(
                    div()
                        .flex_none()
                        .mb(px(4.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_state_error_primary)
                        .child(cx.t(NS, key)),
                )
            })
            .child(
                div()
                    .id("files-settings-rules")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rules.iter().map(|rule| {
                        let (toggled, removed) = (rule.path.clone(), rule.path.clone());
                        let enabled = rule.enabled;
                        let remove = SharedString::from(format!("files-rule-remove-{}", rule.path));
                        line()
                            .border_t(hairline())
                            .border_color(p.alias_border_l3)
                            .child(
                                div()
                                    .id(SharedString::from(format!("files-rule-{}", rule.path)))
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap(px(6.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |panel, _, _, cx| {
                                        if let Some(draft) = &mut panel.draft {
                                            *draft = set_rule_enabled(draft, &toggled, !enabled);
                                        }
                                        cx.notify();
                                    }))
                                    .child(Self::checkbox(enabled, cx))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .py(px(6.0))
                                            .when(!enabled, |name| {
                                                name.text_color(p.alias_label_tertiary)
                                            })
                                            .child(rule.path.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .id(remove.clone())
                                    .relative()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .size(px(28.0))
                                    .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 6.0)), px(dsh_ui_prelude::touch::pick(0.0, 4.0)))
                                    .rounded(px(radius::SM))
                                    .cursor_pointer()
                                    .hover(move |tool| tool.bg(p.alias_interactive_bg_hover))
                                    .on_click(cx.listener(move |panel, _, _, cx| {
                                        if let Some(draft) = &mut panel.draft {
                                            *draft = remove_rule(draft, &removed);
                                        }
                                        cx.notify();
                                    }))
                                    .child(
                                        icon("trash-outline")
                                            .size(14.0)
                                            .color(p.alias_label_secondary),
                                    )
                                    .child(
                                        hint(
                                            remove,
                                            cx.t_with(
                                                NS,
                                                "settings.remove",
                                                &[("path", rule.path.as_str())],
                                            ),
                                            Side::Bottom,
                                        )
                                        .delay(500)
                                        .live(),
                                    ),
                            )
                    })),
            )
            .into_any_element()
    }
}

impl Render for FilesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let size = cx.theme().typography.secondary_size();
        let query = match &self.search.result {
            Some(Ok(found)) => Some(found.query.clone()),
            _ => None,
        };
        let rows = if self.session.is_some() {
            self.rows(cx)
        } else {
            vec![Row::Note {
                text: cx.t(NS, "noWorkspace"),
                depth: 0,
            }]
        };
        crate::diagnostics::set_file_rows(rows.len());
        if self.reveal
            && self.search.result.is_none()
            && let Some(ix) = rows.iter().position(
                |row| matches!(row, Row::Entry { path, .. } if Some(path) == self.current.as_ref()),
            )
        {
            self.reveal = false;
            let scroll = self.scroll.clone();
            window.on_next_frame(move |window, _| {
                scroll.scroll_to_item(ix);
                window.refresh();
            });
        }
        let keyboard =
            self.focus.is_focused(window) && InputModality::current(cx) == InputModality::Keyboard;
        let rows: Vec<_> = rows
            .into_iter()
            .map(|row| self.row(row, query.as_deref(), keyboard, cx))
            .collect();
        let searching = self.search.pending || self.search.result.is_some();
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .text_size(px(size))
            .line_height(px(size * 1.5))
            .text_color(p.alias_label_primary)
            .on_key_down(cx.listener(|panel, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if key != "escape" {
                    if !event.keystroke.modifiers.modified() && panel.row_key(key, window, cx) {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    return;
                }
                if panel.draft.is_some() {
                    let focus = panel.query.read(cx).focus.clone();
                    window.focus(&focus);
                    panel.close_settings(window, cx);
                } else if !panel.query.read(cx).value().is_empty() {
                    panel.clear_search(window, cx);
                } else if panel.beside {
                    cx.emit(FilesEvent::Close);
                } else {
                    return;
                }
                cx.stop_propagation();
            }))
            .when(self.search_open, |panel| {
                panel.child(self.search_bar(window, cx))
            })
            .when(searching, |panel| panel.child(self.status(cx)))
            .child(
                div()
                    .id("files-tree")
                    .track_focus(&self.focus)
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(8.0))
                    .children(rows)
                    .children(self.result_notes(cx)),
            )
            .when_some(
                self.draft.clone().filter(|_| self.search_open),
                |panel, rules| panel.child(self.settings(&rules, window, cx)),
            )
    }
}
