//! Flatten held catalogs for the Session panel without opening or reading descendants.
use super::copy::SubagentCopy;
use super::model::*;
use std::collections::HashSet;

/// Pre-order traversal; a repeated ID belongs to its first reachable parent.
fn visit<'a>(
    catalogs: &'a Catalogs,
    root: &'a str,
    migrating: impl Fn(&str) -> bool,
    mut emit: impl FnMut(&'a str, &'a CatalogRow, usize),
) {
    let Some(catalog) = catalogs.get(root) else {
        return;
    };
    let mut seen = HashSet::from([root]);
    let mut stack = vec![(root, catalog.entries.iter())];
    while let Some((parent, entries)) = stack.last_mut() {
        let Some(entry) = entries.next() else {
            stack.pop();
            continue;
        };
        let parent = *parent;
        if !seen.insert(entry.id.as_str()) {
            continue;
        }
        emit(parent, entry, stack.len() - 1);
        if !entry.mode.is_external()
            && !migrating(&entry.id)
            && let Some(child) = catalogs.get(&entry.id)
            && child.state != ProjectionState::MigrationRequired
            && !child.entries.is_empty()
        {
            stack.push((entry.id.as_str(), child.entries.iter()));
        }
    }
}

pub fn running_count(catalogs: &Catalogs, root: &str, migrating: impl Fn(&str) -> bool) -> usize {
    let mut count = 0;
    visit(catalogs, root, migrating, |_, entry, _| {
        if !entry.mode.is_external() && entry.activity == Activity::Running {
            count += 1;
        }
    });
    count
}

pub(super) fn labels(
    entry: &CatalogRow,
    summary: Option<&SessionSummary>,
) -> (String, Option<String>) {
    let description = entry
        .label
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| summary?.title.as_deref())
        .filter(|s| !s.is_empty());
    let name = entry_name(entry);
    match description {
        Some(title) => (title.to_owned(), Some(name)),
        None => (name, None),
    }
}

#[derive(Debug)]
pub(super) struct ActivityRow {
    pub entry: CatalogRow,
    pub parent: String,
    pub description: Vec<String>,
}

pub(super) fn activities(
    catalogs: &Catalogs,
    summaries: &Summaries,
    root: &str,
    copy: SubagentCopy,
) -> Vec<ActivityRow> {
    let mut ancestors = Vec::<String>::new();
    let mut rows = Vec::new();
    visit(
        catalogs,
        root,
        |id| {
            summaries.get(id).and_then(|s| s.format_status) == Some(FormatStatus::MigrationRequired)
        },
        |parent, entry, depth| {
            ancestors.truncate(depth);
            let (primary, secondary) = labels(entry, summaries.get(&entry.id));
            let mut description = Vec::new();
            if let Some(name) = secondary {
                description.push(copy.text("hover.name", &[("name", name)]));
            }
            if !ancestors.is_empty() {
                description.push(copy.text("hover.from", &[("path", ancestors.join(" / "))]));
            }
            ancestors.push(match (&entry.mode, &entry.name) {
                (SubagentMode::Continuable, Some(name)) => name.clone(),
                _ => primary,
            });
            let mut entry = entry.clone();
            if entry.mode.is_external() {
                entry.activity = Activity::Inactive;
            }
            rows.push(ActivityRow {
                entry,
                parent: parent.into(),
                description,
            });
        },
    );
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use SubagentMode::*;
    use dsh_ui_prelude::Locale;

    fn row(id: &str, mode: SubagentMode, name: Option<&str>, label: Option<&str>) -> CatalogRow {
        CatalogRow {
            id: id.into(),
            mode,
            name: name.map(str::to_owned),
            label: label.map(str::to_owned),
            created_at: 1,
            activity: Activity::Running,
        }
    }
    fn catalog(entries: Vec<CatalogRow>) -> SubagentCatalogSnapshot {
        SubagentCatalogSnapshot {
            entries,
            state: ProjectionState::Ready,
            error: None,
        }
    }

    #[test]
    fn first_path_wins_and_navigation_uses_immediate_parent() {
        let catalogs = Catalogs::from([
            (
                "root".into(),
                catalog(vec![
                    row("a", Continuable, Some("team"), Some("Review")),
                    row("leaf", OneShot, None, None),
                    row("tail", Unknown, None, None),
                ]),
            ),
            (
                "a".into(),
                catalog(vec![row("b", OneShot, None, Some("Read"))]),
            ),
            (
                "b".into(),
                catalog(vec![
                    row("root", OneShot, None, None),
                    row("leaf", Continuable, Some("worker"), None),
                ]),
            ),
        ]);
        let summaries = Summaries::from([(
            "leaf".into(),
            SessionSummary {
                title: Some("Check".into()),
                ..Default::default()
            },
        )]);
        let rows = activities(&catalogs, &summaries, "root", SubagentCopy::new(Locale::En));
        assert_eq!(
            rows.iter().map(|r| r.entry.id.as_str()).collect::<Vec<_>>(),
            ["a", "b", "leaf", "tail"]
        );
        assert_eq!(rows[0].description, ["Name: team"]);
        assert_eq!(rows[2].parent, "b");
        assert_eq!(rows[2].description, ["Name: worker", "From: team / Read"]);
        assert!(rows[3].description.is_empty());
        assert_eq!(running_count(&catalogs, "root", |_| false), 4);
    }

    #[test]
    fn external_and_migration_are_leaves_even_with_held_descendants() {
        let mut catalogs = Catalogs::from([(
            "root".into(),
            catalog(vec![
                row("ext", External, None, None),
                row("old", OneShot, None, None),
                row("raw", Unknown, None, None),
            ]),
        )]);
        for id in ["ext", "old", "raw"] {
            catalogs.insert(id.into(), catalog(vec![row("hidden", OneShot, None, None)]));
        }
        catalogs.get_mut("raw").unwrap().state = ProjectionState::MigrationRequired;
        let summaries = Summaries::from([(
            "old".into(),
            SessionSummary {
                format_status: Some(FormatStatus::MigrationRequired),
                ..Default::default()
            },
        )]);
        let rows = activities(&catalogs, &summaries, "root", SubagentCopy::new(Locale::En));
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].entry.activity, Activity::Inactive);
        assert_eq!(running_count(&catalogs, "root", |id| id == "old"), 2);
    }

    #[test]
    fn translated_hover_copy_matches_both_tables() {
        for locale in [
            Locale::Zh,
            Locale::En,
            Locale::Ja,
            Locale::Es,
            Locale::Fr,
            Locale::De,
            Locale::Ru,
            Locale::Pt,
        ] {
            for phrase in ["hover.name", "hover.from"] {
                assert!(super::super::locales::KEYS.contains(&phrase));
                assert_eq!(
                    Some(SubagentCopy::new(locale).template(phrase)),
                    super::super::locales::lookup(locale, phrase)
                );
            }
        }
    }
}
