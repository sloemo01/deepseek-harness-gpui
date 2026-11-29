//! Files sidebar controller: tab identity, expansion, selection and geometry.

use std::collections::{BTreeMap, BTreeSet};

use super::model::{
    DEFAULT_NAVIGATOR_WIDTH, FilesResource, WorkspaceEntry, parse_files_resource, tree_rows,
};

/// What the host knows about one directory's listing besides its entries,
/// mirroring the oracle's `TreeDirectoryState`: a loading line until the first
/// listing settles, then the latest failure line, and whether entries are
/// missing from the listing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirectoryListingState {
    pub loading: bool,
    pub failure: Option<String>,
    pub truncated: bool,
}

impl DirectoryListingState {
    pub fn is_empty(&self) -> bool {
        !self.loading && self.failure.is_none() && !self.truncated
    }
}

/// Which filters a settled empty search applied, so the result area can name
/// why entries were left out, mirroring the oracle's empty-hint composition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOmissions {
    pub hidden: bool,
    pub excluded: bool,
    pub ignored: bool,
}

impl SearchOmissions {
    /// The hint key the oracle shows for this combination, or none when the
    /// search left nothing out.
    pub fn hint_key(&self) -> Option<&'static str> {
        let hidden = self.hidden;
        let excluded = self.excluded;
        let ignored = self.ignored;
        if hidden && excluded {
            Some(if ignored {
                "search.emptyHint.all"
            } else {
                "search.emptyHint.both"
            })
        } else if hidden {
            Some(if ignored {
                "search.emptyHint.hiddenIgnored"
            } else {
                "search.emptyHint.hidden"
            })
        } else if excluded {
            Some(if ignored {
                "search.emptyHint.excludedIgnored"
            } else {
                "search.emptyHint.excluded"
            })
        } else if ignored {
            Some("search.emptyHint.ignored")
        } else {
            None
        }
    }
}

/// Pane state shared between the native tree, search field, context commands
/// and persistence checkpoints.
#[derive(Clone, Debug, PartialEq)]
pub struct FilesPaneState {
    pub open: bool,
    pub width: f32,
    pub expanded: BTreeSet<String>,
    pub selected: Option<String>,
    pub active: Option<String>,
    pub query: String,
    pub search_visible: bool,
    pub show_hidden: bool,
    pub truncated: bool,
    pub root_loading: bool,
    /// Per-directory listing notes keyed by entry path, host supplied.
    pub directory_states: BTreeMap<String, DirectoryListingState>,
    /// A search is under way; the status row keeps its spinner.
    pub search_pending: bool,
    /// Why the last search failed, already localized; the result area shows it
    /// with a retry control.
    pub search_failure: Option<String>,
    /// The search passed its file limit or some directories could not be read.
    pub search_incomplete: bool,
    /// Which filters an empty result owes its emptiness to.
    pub search_omissions: SearchOmissions,
}

impl Default for FilesPaneState {
    fn default() -> Self {
        Self {
            open: true,
            width: DEFAULT_NAVIGATOR_WIDTH,
            expanded: BTreeSet::new(),
            selected: None,
            active: None,
            query: String::new(),
            search_visible: false,
            show_hidden: false,
            truncated: false,
            root_loading: false,
            directory_states: BTreeMap::new(),
            search_pending: false,
            search_failure: None,
            search_incomplete: false,
            search_omissions: SearchOmissions::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilesTabIdentity {
    pub id: String,
    pub resource: FilesResource,
    pub pinned: bool,
    pub occurrence: u64,
}

/// Deep identity behavior: same input yields the same occurrence while explicit
/// content can isolate identity for pinned duplicate tabs.
pub fn files_tab_id(resource_path: Option<&str>, content_key: Option<&str>) -> String {
    match parse_files_resource(resource_path) {
        FilesResource::File(path) => format!("files:{path}:{}", content_key.unwrap_or("")),
        FilesResource::FilesRoot => "files:".into(),
        FilesResource::WorkspaceHome => "files".into(),
    }
}

/// Stateful controller whose methods mirror the service-facing behavior. Host
/// directory watching and asynchronous search providers are intentionally
/// capability seams: their results are fed in as `WorkspaceEntry` values.
pub struct FilesController {
    entries: Vec<WorkspaceEntry>,
    state: FilesPaneState,
}

impl FilesController {
    pub fn new(entries: Vec<WorkspaceEntry>) -> Self {
        Self {
            entries,
            state: FilesPaneState::default(),
        }
    }

    pub fn state(&self) -> &FilesPaneState {
        &self.state
    }
    pub fn entries(&self) -> &[WorkspaceEntry] {
        &self.entries
    }
    pub fn replace_entries(&mut self, entries: Vec<WorkspaceEntry>) {
        let valid: BTreeSet<_> = entries.iter().map(|entry| entry.path.clone()).collect();
        self.entries = entries;
        self.state.expanded.retain(|path| valid.contains(path));
        if self
            .state
            .selected
            .as_ref()
            .is_some_and(|path| !valid.contains(path))
        {
            self.state.selected = None;
        }
    }

    pub fn toggle(&mut self, path: &str) {
        if !self.state.expanded.remove(path) {
            self.state.expanded.insert(path.into());
        }
    }
    pub fn expand(&mut self, path: &str) {
        self.state.expanded.insert(path.into());
    }
    pub fn collapse(&mut self, path: &str) {
        self.state.expanded.remove(path);
        let prefix = format!("{path}/");
        self.state
            .expanded
            .retain(|item| !item.starts_with(&prefix));
    }
    pub fn select(&mut self, path: &str) {
        self.state.selected = Some(path.into());
        for ancestor in super::model::ancestors_to_expand(path) {
            self.state.expanded.insert(ancestor);
        }
    }
    pub fn clear_selection(&mut self) {
        self.state.selected = None;
    }
    pub fn resize(&mut self, width: f32) {
        self.state.width = width.max(super::model::MIN_NAVIGATOR_WIDTH);
    }
    pub fn set_open(&mut self, open: bool) {
        self.state.open = open;
    }
    pub fn set_search_visible(&mut self, visible: bool) {
        self.state.search_visible = visible;
    }

    pub fn set_root_loading(&mut self, loading: bool) {
        self.state.root_loading = loading;
    }

    pub fn set_truncated(&mut self, truncated: bool) {
        self.state.truncated = truncated;
    }

    /// Supply one directory's listing state; an empty state removes the entry.
    pub fn set_directory_state(&mut self, path: &str, state: DirectoryListingState) {
        if state.is_empty() {
            self.state.directory_states.remove(path);
        } else {
            self.state.directory_states.insert(path.into(), state);
        }
    }

    pub fn clear_directory_states(&mut self) {
        self.state.directory_states.clear();
    }

    pub fn set_search_pending(&mut self, pending: bool) {
        self.state.search_pending = pending;
    }

    /// Record the localized failure line of a search the host could not run;
    /// `None` clears it, which a successful or restarted search does.
    pub fn set_search_failure(&mut self, failure: Option<String>) {
        self.state.search_failure = failure;
    }

    pub fn set_search_incomplete(&mut self, incomplete: bool) {
        self.state.search_incomplete = incomplete;
    }

    pub fn set_search_omissions(&mut self, omissions: SearchOmissions) {
        self.state.search_omissions = omissions;
    }

    pub fn toggle_show_hidden(&mut self) {
        self.state.show_hidden = !self.state.show_hidden;
    }

    pub fn set_query(&mut self, query: &str) {
        self.state.query = query.into();
        self.state.search_visible = !query.is_empty();
    }

    /// Whether entries exist but every one of them is left out because hidden
    /// entries are not shown, so the tree says so instead of that it is empty.
    pub fn hidden_only(&self) -> bool {
        !self.state.show_hidden
            && !self.entries.is_empty()
            && self.entries.iter().all(|entry| {
                entry
                    .path
                    .split('/')
                    .any(|segment| segment.starts_with('.'))
            })
    }

    pub fn rows(&self) -> Vec<super::model::TreeRow> {
        let visible: Vec<WorkspaceEntry> = if self.state.show_hidden {
            self.entries.clone()
        } else {
            self.entries
                .iter()
                .filter(|entry| {
                    !entry
                        .path
                        .split('/')
                        .any(|segment| segment.starts_with('.'))
                })
                .cloned()
                .collect()
        };
        tree_rows(
            &visible,
            &self.state.expanded,
            self.state.selected.as_deref(),
        )
    }

    pub fn visible_files(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|entry| entry.kind == super::model::EntryKind::File)
            .map(|entry| entry.path.clone())
            .collect()
    }
}

/// Next occurrence used by Close and opening an already-open file.
pub fn next_occurrence(open_tabs: &[(String, u64)], id: &str, current: u64) -> Option<u64> {
    let occurrences: Vec<u64> = open_tabs
        .iter()
        .filter(|(tab_id, _)| tab_id == id)
        .map(|(_, occurrence)| *occurrence)
        .collect();
    if occurrences.len() <= 1 {
        return None;
    }
    occurrences
        .iter()
        .copied()
        .find(|value| *value != current)
        .or(Some(occurrences[0]))
}

/// Dirty files use their configured title, clean files use their basename.
pub fn file_tab_title(path: &str, dirty: bool, dirty_title: &str) -> String {
    if dirty {
        return dirty_title.into();
    }
    path.rsplit('/').next().unwrap_or(path).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_expands_reveal_and_prunes_missing_entries() {
        let entries = vec![
            WorkspaceEntry {
                path: "src".into(),
                name: "src".into(),
                kind: super::super::model::EntryKind::Directory,
            },
            WorkspaceEntry {
                path: "src/lib.rs".into(),
                name: "lib.rs".into(),
                kind: super::super::model::EntryKind::File,
            },
        ];
        let mut controller = FilesController::new(entries);
        controller.select("src/lib.rs");
        assert!(controller.state().expanded.contains("src"));
        controller.replace_entries(Vec::new());
        assert!(controller.state().expanded.is_empty());
        assert_eq!(controller.state().selected, None);
    }

    #[test]
    fn root_loading_replaces_the_steady_empty_note() {
        let mut controller = FilesController::new(Vec::new());
        assert!(!controller.state().root_loading);
        controller.set_root_loading(true);
        assert!(controller.state().root_loading);
        controller.set_root_loading(false);
        assert!(!controller.state().root_loading);
    }

    #[test]
    fn hidden_entries_follow_the_oracle_default_and_toggle() {
        let entries = vec![
            WorkspaceEntry {
                path: ".hidden".into(),
                name: ".hidden".into(),
                kind: super::super::model::EntryKind::File,
            },
            WorkspaceEntry {
                path: "visible.txt".into(),
                name: "visible.txt".into(),
                kind: super::super::model::EntryKind::File,
            },
        ];
        let mut controller = FilesController::new(entries);
        assert_eq!(
            controller
                .rows()
                .iter()
                .map(|row| row.path.as_str())
                .collect::<Vec<_>>(),
            ["visible.txt"]
        );
        controller.toggle_show_hidden();
        assert_eq!(
            controller
                .rows()
                .iter()
                .map(|row| row.path.as_str())
                .collect::<Vec<_>>(),
            [".hidden", "visible.txt"]
        );
    }

    #[test]
    fn truncation_state_is_host_supplied() {
        let mut controller = FilesController::new(Vec::new());
        assert!(!controller.state().truncated);
        controller.set_truncated(true);
        assert!(controller.state().truncated);
    }

    #[test]
    fn hidden_only_detects_fully_hidden_listings() {
        let hidden = vec![WorkspaceEntry {
            path: ".git".into(),
            name: ".git".into(),
            kind: super::super::model::EntryKind::Directory,
        }];
        let mut controller = FilesController::new(hidden);
        assert!(controller.hidden_only());
        controller.toggle_show_hidden();
        assert!(!controller.hidden_only());
        let mixed = vec![
            WorkspaceEntry {
                path: ".git".into(),
                name: ".git".into(),
                kind: super::super::model::EntryKind::Directory,
            },
            WorkspaceEntry {
                path: "src".into(),
                name: "src".into(),
                kind: super::super::model::EntryKind::Directory,
            },
        ];
        assert!(!FilesController::new(mixed).hidden_only());
    }

    #[test]
    fn omission_hints_compose_like_the_oracle() {
        assert_eq!(SearchOmissions::default().hint_key(), None);
        assert_eq!(
            SearchOmissions {
                hidden: true,
                excluded: false,
                ignored: false,
            }
            .hint_key(),
            Some("search.emptyHint.hidden")
        );
        assert_eq!(
            SearchOmissions {
                hidden: true,
                excluded: true,
                ignored: true,
            }
            .hint_key(),
            Some("search.emptyHint.all")
        );
        assert_eq!(
            SearchOmissions {
                hidden: false,
                excluded: false,
                ignored: true,
            }
            .hint_key(),
            Some("search.emptyHint.ignored")
        );
    }

    #[test]
    fn directory_states_are_host_supplied_and_cleared_when_empty() {
        let mut controller = FilesController::new(Vec::new());
        controller.set_directory_state(
            "src",
            DirectoryListingState {
                loading: true,
                failure: None,
                truncated: false,
            },
        );
        assert!(controller.state().directory_states.contains_key("src"));
        controller.set_directory_state("src", DirectoryListingState::default());
        assert!(!controller.state().directory_states.contains_key("src"));
    }

    #[test]
    fn occurrence_cycle_uses_other_tab() {
        assert_eq!(
            next_occurrence(&[("x".into(), 1), ("x".into(), 2)], "x", 1),
            Some(2)
        );
        assert_eq!(next_occurrence(&[("x".into(), 1)], "x", 1), None);
    }
}
