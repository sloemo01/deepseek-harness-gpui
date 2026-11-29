//! Files navigator state, search rules, tree synthesis and navigator geometry.

use std::collections::{BTreeMap, BTreeSet};

use dsh_ui_prelude::serde::{Deserialize, Serialize};

pub const DEFAULT_NAVIGATOR_WIDTH: f32 = 260.0;
pub const PUSH_FROM: f32 = 560.0;
pub const MIN_NAVIGATOR_WIDTH: f32 = 180.0;
pub const MIN_PREVIEW_WIDTH: f32 = 320.0;
pub const REST_WIDTH: f32 = 120.0;
pub const FILE_KIND: &str = "file";
pub const FILES_KIND: &str = "files";
pub const FILES_ID: &str = "@deepseek-ai/dsh-client-ui-sidebar-files";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    File,
    Directory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceEntry {
    pub path: String,
    pub name: String,
    pub kind: EntryKind,
}

/// Why a typed rule path was refused, re-using the exact oracle port's reasons.
pub type SearchRuleError = crate::units::u162c::RuleInvalidReason;

/// Validate one search exclusion exactly like the oracle: normalization and
/// refusal reasons live in the `search_rules` port this re-exposes.
pub fn validate_search_rule(path: &str) -> Result<(), SearchRuleError> {
    match crate::units::u162c::normalize_rule_path(path) {
        crate::units::u162c::RulePathResult::Ok { .. } => Ok(()),
        crate::units::u162c::RulePathResult::Invalid { reason } => Err(reason),
    }
}

/// Match a segment path against one exclusion. Separators are normalized and
/// leading slash stripping is intentionally case sensitive.
pub fn matches_search_rule(rule: &str, path: &str) -> bool {
    let rule = rule.trim_matches('/').replace('\\', "/");
    let path = path.trim_start_matches('/').replace('\\', "/");
    path == rule
        || path.ends_with(&format!("/{rule}"))
        || path.starts_with(&format!("{rule}/"))
        || path.contains(&format!("/{rule}/"))
}

/// Host-provided search exclusion paths, in the oracle's restore order.
pub fn default_exclude_paths() -> &'static [&'static str] {
    &crate::units::u162c::DEFAULT_EXCLUDED_PATHS[..]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchRange {
    pub start: usize,
    pub length: usize,
}

/// Natural, case-insensitive name order matching the oracle's
/// `Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })`: digit
/// runs compare numerically, so `file2` precedes `file10`.
pub fn natural_name_cmp(left: &str, right: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut lefts = left.chars().peekable();
    let mut rights = right.chars().peekable();
    loop {
        match (lefts.peek().copied(), rights.peek().copied()) {
            (None, None) => break,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(l), Some(r)) if l.is_ascii_digit() && r.is_ascii_digit() => {
                let mut ldigits = String::new();
                while lefts.peek().is_some_and(|c| c.is_ascii_digit()) {
                    ldigits.push(lefts.next().unwrap_or_default());
                }
                let mut rdigits = String::new();
                while rights.peek().is_some_and(|c| c.is_ascii_digit()) {
                    rdigits.push(rights.next().unwrap_or_default());
                }
                let ltrim = ldigits.trim_start_matches('0');
                let rtrim = rdigits.trim_start_matches('0');
                let order = ltrim
                    .len()
                    .cmp(&rtrim.len())
                    .then_with(|| ltrim.cmp(rtrim))
                    .then_with(|| ldigits.len().cmp(&rdigits.len()));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(l), Some(r)) => {
                lefts.next();
                rights.next();
                // Base sensitivity: case differences never order.
                let order = l
                    .to_lowercase()
                    .next()
                    .unwrap_or(l)
                    .cmp(&r.to_lowercase().next().unwrap_or(r));
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
    Ordering::Equal
}

/// Case-insensitive contiguous query highlight ranges over UTF-8 byte offsets.
pub fn match_ranges(text: &str, query: &str) -> Vec<MatchRange> {
    if query.is_empty() {
        return Vec::new();
    }
    let lower = text.to_lowercase();
    let query = query.to_lowercase();
    let mut out = Vec::new();
    let mut cursor = 0;
    while let Some(at) = lower[cursor..].find(&query) {
        let start = cursor + at;
        out.push(MatchRange {
            start,
            length: query.len(),
        });
        cursor = start + query.len().max(1);
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchTreeNode {
    pub path: String,
    pub name: String,
    pub kind: EntryKind,
    pub depth: usize,
    pub match_ranges: Vec<MatchRange>,
    pub children: Vec<SearchTreeNode>,
}

/// Build the compact search tree. Ancestor levels are synthesized even when
/// the result stream only reports files, and a terminal file never nests under
/// another file.
pub fn build_search_tree(root: &str, entries: &[String], query: &str) -> SearchTreeNode {
    let root = root.trim_end_matches('/');
    let mut node = SearchTreeNode {
        path: root.into(),
        name: root.rsplit('/').next().unwrap_or(root).into(),
        kind: EntryKind::Directory,
        depth: 0,
        match_ranges: Vec::new(),
        children: Vec::new(),
    };
    for entry in entries
        .iter()
        .map(|value| value.trim_end_matches('/'))
        .filter(|value| !value.is_empty())
    {
        let relative = entry.strip_prefix(&format!("{root}/")).unwrap_or(entry);
        insert_search_path(&mut node, root, relative, query, 0);
    }
    sort_search_tree(&mut node);
    node
}

fn insert_search_path(
    parent: &mut SearchTreeNode,
    root: &str,
    path: &str,
    query: &str,
    depth: usize,
) {
    let Some((head, tail)) = path.split_once('/') else {
        let full = format!("{root}/{path}");
        if !parent.children.iter().any(|child| child.path == full) {
            parent.children.push(SearchTreeNode {
                path: full,
                name: path.into(),
                kind: EntryKind::File,
                depth: depth + 1,
                match_ranges: match_ranges(path, query),
                children: Vec::new(),
            });
        }
        return;
    };
    let prefix = format!("{root}/{head}");
    let position = parent
        .children
        .iter()
        .position(|child| child.path == prefix)
        .unwrap_or_else(|| {
            parent.children.push(SearchTreeNode {
                path: prefix.clone(),
                name: head.into(),
                kind: EntryKind::Directory,
                depth: depth + 1,
                match_ranges: match_ranges(head, query),
                children: Vec::new(),
            });
            parent.children.len() - 1
        });
    insert_search_path(
        &mut parent.children[position],
        &prefix,
        tail,
        query,
        depth + 1,
    );
}

fn sort_search_tree(node: &mut SearchTreeNode) {
    node.children.sort_by(|a, b| {
        (a.kind == EntryKind::File)
            .cmp(&(b.kind == EntryKind::File))
            .then_with(|| natural_name_cmp(&a.name, &b.name))
    });
    for child in &mut node.children {
        sort_search_tree(child)
    }
}

/// Synchronous flat rows for one expandable workspace directory tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub path: String,
    pub name: String,
    pub kind: EntryKind,
    pub depth: usize,
    pub expanded: bool,
    pub selected: bool,
    pub active: bool,
}

pub fn tree_rows(
    entries: &[WorkspaceEntry],
    expanded: &BTreeSet<String>,
    selected: Option<&str>,
) -> Vec<TreeRow> {
    let mut by_parent: BTreeMap<String, Vec<&WorkspaceEntry>> = BTreeMap::new();
    for entry in entries {
        let parent = entry
            .path
            .rsplit_once('/')
            .map_or("", |(parent, _)| parent)
            .to_owned();
        by_parent.entry(parent).or_default().push(entry);
    }
    for values in by_parent.values_mut() {
        values.sort_by(|a, b| {
            (a.kind == EntryKind::File)
                .cmp(&(b.kind == EntryKind::File))
                .then_with(|| natural_name_cmp(&a.name, &b.name))
        });
    }
    let roots: Vec<_> = by_parent
        .get("")
        .map(|group| group.as_slice())
        .unwrap_or(&[])
        .to_vec();
    let mut out = Vec::new();
    fn visit(
        entry: &WorkspaceEntry,
        depth: usize,
        expanded: &BTreeSet<String>,
        selected: Option<&str>,
        by_parent: &BTreeMap<String, Vec<&WorkspaceEntry>>,
        out: &mut Vec<TreeRow>,
    ) {
        let is_expanded = expanded.contains(&entry.path);
        out.push(TreeRow {
            path: entry.path.clone(),
            name: entry.name.clone(),
            kind: entry.kind,
            depth,
            expanded: is_expanded,
            selected: selected == Some(entry.path.as_str()),
            active: false,
        });
        if entry.kind == EntryKind::Directory && is_expanded {
            if let Some(children) = by_parent.get(&entry.path) {
                for child in children {
                    visit(child, depth + 1, expanded, selected, by_parent, out)
                }
            }
        }
    }
    for root in roots {
        visit(root, 0, expanded, selected, &by_parent, &mut out)
    }
    out
}

/// Sibling identity ordering used by expand-all and restore.
pub fn sibling_paths(entries: &[WorkspaceEntry], parent: &str) -> Vec<String> {
    let mut children: Vec<_> = entries
        .iter()
        .filter(|entry| {
            entry
                .path
                .rsplit_once('/')
                .map_or(false, |(p, _)| p == parent)
        })
        .collect();
    children.sort_by(|a, b| {
        (a.kind == EntryKind::File)
            .cmp(&(b.kind == EntryKind::File))
            .then_with(|| natural_name_cmp(&a.name, &b.name))
    });
    children
        .into_iter()
        .map(|entry| entry.path.clone())
        .collect()
}

/// True when opening `target` requires expanding all ancestors and target itself.
pub fn ancestors_to_expand(path: &str) -> Vec<String> {
    let mut parts: Vec<_> = path.split('/').filter(|part| !part.is_empty()).collect();
    let mut out = Vec::new();
    let mut current = String::new();
    while parts.len() > 1 {
        if let Some(part) = parts.first() {
            if !current.is_empty() {
                current.push('/')
            }
            current.push_str(part);
            out.push(current.clone());
        }
        parts.remove(0);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavigatorGeometry {
    pub navigator_width: f32,
    pub preview_width: f32,
    pub side_by_side: bool,
}

/// Full-window equation: navigator + preview (+ rest when side-by-side) = width.
pub fn navigator_geometry(container_width: f32, navigator_width: f32) -> NavigatorGeometry {
    let side_by_side = container_width >= PUSH_FROM;
    let navigator_width = navigator_width.clamp(
        MIN_NAVIGATOR_WIDTH,
        (container_width - MIN_PREVIEW_WIDTH).max(MIN_NAVIGATOR_WIDTH),
    );
    let rest = if side_by_side { REST_WIDTH } else { 0.0 };
    let preview_width =
        (container_width - navigator_width - rest).max(MIN_PREVIEW_WIDTH.min(container_width));
    NavigatorGeometry {
        navigator_width,
        preview_width,
        side_by_side,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilesResource {
    File(String),
    FilesRoot,
    WorkspaceHome,
}

/// Stable resource parser used by tabs, commands and occurrences.
pub fn parse_files_resource(path: Option<&str>) -> FilesResource {
    match path {
        Some(path) if !path.is_empty() => FilesResource::File(path.into()),
        Some(_) => FilesResource::FilesRoot,
        None => FilesResource::WorkspaceHome,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_name_order_places_file2_before_file10() {
        use std::cmp::Ordering;
        assert_eq!(natural_name_cmp("file2", "file10"), Ordering::Less);
        assert_eq!(natural_name_cmp("File2", "file10"), Ordering::Less);
        assert_eq!(natural_name_cmp("file10", "file2"), Ordering::Greater);
        assert_eq!(natural_name_cmp("a", "A"), Ordering::Equal);
        assert_eq!(natural_name_cmp("readme", "readme"), Ordering::Equal);
        assert_eq!(natural_name_cmp("FILE8", "file8"), Ordering::Equal);
    }

    #[test]
    fn tree_rows_order_directories_first_then_natural_names() {
        let entries = vec![
            WorkspaceEntry {
                path: "file10.txt".into(),
                name: "file10.txt".into(),
                kind: EntryKind::File,
            },
            WorkspaceEntry {
                path: "file2.txt".into(),
                name: "file2.txt".into(),
                kind: EntryKind::File,
            },
            WorkspaceEntry {
                path: "zdir".into(),
                name: "zdir".into(),
                kind: EntryKind::Directory,
            },
            WorkspaceEntry {
                path: "adir".into(),
                name: "adir".into(),
                kind: EntryKind::Directory,
            },
        ];
        let rows = tree_rows(&entries, &std::collections::BTreeSet::new(), None);
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["adir", "zdir", "file2.txt", "file10.txt"]
        );
    }

    #[test]
    fn synthesized_tree_sorts_and_highlights() {
        let tree = build_search_tree(
            "/w",
            &["/w/src/lib.rs".into(), "/w/readme.md".into()],
            "lib",
        );
        assert_eq!(tree.children[0].name, "src");
        assert_eq!(
            tree.children[0].children[0].match_ranges,
            vec![MatchRange {
                start: 0,
                length: 3
            }]
        );
    }

    #[test]
    fn geometry_uses_constants() {
        let wide = navigator_geometry(1000.0, 260.0);
        assert!(wide.side_by_side);
        assert_eq!(wide.preview_width, 620.0);
        assert!(!navigator_geometry(300.0, 260.0).side_by_side);
    }
}
