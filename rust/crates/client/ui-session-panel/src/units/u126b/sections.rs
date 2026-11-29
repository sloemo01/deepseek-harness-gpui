//! Projection of section registrations into the titled roster and the reader's
//! persisted section order (`sections.ts`).

use std::collections::HashSet;
use std::rc::Rc;

use dsh_client_store::cell::SnapshotStore;
use dsh_prelude::serde_json::Value;

/// Id of the built-in Environment section, which always shows first and cannot be moved.
pub const ENVIRONMENT_SECTION_ID: &str = "environment";
/// localStorage key of the section order the reader chose: section ids, first to last.
pub const SECTION_ORDER_STORAGE_KEY: &str = "dsh.sessionPanel.sectionOrder";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionPanelSectionEntry {
    pub id: String,
    pub label: String,
    pub order: i32,
}

/// Project live section registrations in display order. Unlabeled entries are
/// reported and omitted. Sorting is stable for equal `order`, as in the oracle.
pub fn project_sections(
    entries: impl IntoIterator<Item = (String, Option<String>, Option<i32>, Option<String>)>,
    mut report: impl FnMut(String),
) -> Vec<SessionPanelSectionEntry> {
    let mut rows = Vec::new();
    for (id, label, order, registrant) in entries {
        let label = label.unwrap_or_default();
        if label.is_empty() {
            report(format!(
                "ui-session-panel: section \"{id}\" from {} has no label and is not shown",
                registrant.as_deref().unwrap_or("an unknown registrant")
            ));
            continue;
        }
        rows.push(SessionPanelSectionEntry {
            id,
            label,
            order: order.unwrap_or(0),
        });
    }
    rows.sort_by_key(|row| row.order);
    rows
}

/// Put sections in the order the reader chose, after the Environment section,
/// which always comes first. Unknown and repeated preferred ids are ignored;
/// an unnamed section follows the section it followed in registered order, or
/// leads the chosen sections when nothing precedes it there.
pub fn order_sections(
    sections: &[SessionPanelSectionEntry],
    preferred: &[String],
) -> Vec<SessionPanelSectionEntry> {
    let environment = sections
        .iter()
        .find(|section| section.id == ENVIRONMENT_SECTION_ID)
        .cloned();
    let rest = sections
        .iter()
        .filter(|section| section.id != ENVIRONMENT_SECTION_ID)
        .cloned()
        .collect::<Vec<_>>();
    let mut seen = HashSet::new();
    let mut ordered = preferred
        .iter()
        .filter(|id| seen.insert((*id).clone()))
        .filter_map(|id| rest.iter().find(|section| section.id == *id).cloned())
        .collect::<Vec<_>>();
    if ordered.is_empty() {
        let mut out = Vec::new();
        if let Some(environment) = environment {
            out.push(environment);
        }
        out.extend(rest);
        return out;
    }
    let named = ordered
        .iter()
        .map(|section| section.id.clone())
        .collect::<HashSet<_>>();
    let mut anchor: Option<String> = None;
    for section in rest {
        if !named.contains(&section.id) {
            let position = anchor.as_ref().map_or(0, |anchor| {
                ordered
                    .iter()
                    .position(|row| &row.id == anchor)
                    .map_or(0, |index| index + 1)
            });
            ordered.insert(position.min(ordered.len()), section.clone());
        }
        anchor = Some(section.id);
    }
    let mut out = Vec::new();
    if let Some(environment) = environment {
        out.push(environment);
    }
    out.extend(ordered);
    out
}

/// Move one section beside another and return the order of every live section
/// to persist. Environment itself cannot move; a section always lands after it
/// when it is the target, whichever side the gesture reported.
pub fn moved_order(
    live_order: &[String],
    id: &str,
    target: &str,
    placement: &str,
) -> Option<Vec<String>> {
    if id == target
        || id == ENVIRONMENT_SECTION_ID
        || !live_order.iter().any(|section| section == id)
        || !live_order.iter().any(|section| section == target)
    {
        return None;
    }
    let mut rest = live_order
        .iter()
        .filter(|section| section.as_str() != id)
        .cloned()
        .collect::<Vec<_>>();
    let mut index = rest.iter().position(|section| section == target)?;
    if placement == "after" || target == ENVIRONMENT_SECTION_ID {
        index += 1;
    }
    rest.insert(index.min(rest.len()), id.to_owned());
    Some(rest)
}

/// Backwards-compatible wrapper accepting projected entries.
pub fn moved_entry_order(
    sections: &[SessionPanelSectionEntry],
    id: &str,
    target: &str,
    placement: &str,
) -> Option<Vec<String>> {
    let ids = sections
        .iter()
        .map(|section| section.id.clone())
        .collect::<Vec<_>>();
    moved_order(&ids, id, target, placement)
}

/// Decode a stored choice. A non-list counts as no choice; non-string entries
/// are skipped, exactly as `Array.isArray` + the string filter in the oracle.
pub fn preferred_ids(stored: Option<&Value>) -> Vec<String> {
    match stored {
        Some(Value::Array(rows)) => rows
            .iter()
            .filter_map(|row| row.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// Bounded persisted order and roster projection. The registered roster is
/// supplied by the host on each recompute; this source owns only the reader's
/// choice, its canonical JSON persistence, and identity-stable snapshots.
pub struct SectionOrderSource {
    stored: SnapshotStore<Rc<Vec<String>>>,
    persist: Option<Rc<dyn Fn(&str)>>,
}

impl Default for SectionOrderSource {
    fn default() -> Self {
        Self::restore(None, None)
    }
}

impl SectionOrderSource {
    pub fn restore(stored: Option<&Value>, persist: Option<Rc<dyn Fn(&str)>>) -> Self {
        Self {
            stored: SnapshotStore::new(Rc::new(preferred_ids(stored))),
            persist,
        }
    }

    pub fn preferred(&self) -> Rc<Vec<String>> {
        self.stored.get()
    }

    pub fn subscribe(&self, listener: Rc<dyn Fn()>) -> impl FnOnce() {
        self.stored.subscribe(listener)
    }

    /// Project a registered roster in the reader's order.
    pub fn project(
        &self,
        registered: &[SessionPanelSectionEntry],
    ) -> Vec<SessionPanelSectionEntry> {
        order_sections(registered, &self.stored.get())
    }

    /// Move a section beside another and persist the complete live order.
    pub fn move_section(
        &self,
        live: &[SessionPanelSectionEntry],
        id: &str,
        target: &str,
        placement: &str,
    ) -> bool {
        let ids = live
            .iter()
            .map(|section| section.id.clone())
            .collect::<Vec<_>>();
        let Some(next) = moved_order(&ids, id, target, placement) else {
            return false;
        };
        if let Some(persist) = &self.persist {
            persist(&dsh_prelude::serde_json::to_string(&next).unwrap_or_else(|_| "[]".into()));
        }
        self.stored.set(Rc::new(next));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, order: i32) -> SessionPanelSectionEntry {
        SessionPanelSectionEntry {
            id: id.into(),
            label: id.to_uppercase(),
            order,
        }
    }

    fn registered() -> Vec<SessionPanelSectionEntry> {
        vec![
            row("environment", 0),
            row("changes", 100),
            row("subagents", 200),
            row("jobs", 300),
        ]
    }

    fn ids(rows: &[SessionPanelSectionEntry]) -> Vec<&str> {
        rows.iter().map(|row| row.id.as_str()).collect()
    }

    #[test]
    fn projects_by_order_and_reports_untitled() {
        let mut reports = Vec::new();
        let rows = project_sections(
            [
                ("later".into(), Some("Later".into()), Some(100), None),
                ("first".into(), Some("First".into()), Some(0), None),
                ("tie".into(), Some("Tie".into()), Some(100), None),
                (
                    "blank".into(),
                    Some(String::new()),
                    Some(1),
                    Some("acme".into()),
                ),
            ],
            |message| reports.push(message),
        );
        assert_eq!(ids(&rows), vec!["first", "later", "tie"]);
        assert_eq!(reports.len(), 1);
        assert!(reports[0].contains("\"blank\" from acme"));
    }

    #[test]
    fn choice_orders_live_ids_and_places_new_sections_at_registered_anchor() {
        let rows = registered();
        let ordered = order_sections(&rows, &["jobs".into(), "changes".into()]);
        assert_eq!(
            ids(&ordered),
            vec!["environment", "jobs", "changes", "subagents"]
        );
        let ordered = order_sections(&rows, &["subagents".into(), "environment".into()]);
        assert_eq!(
            ids(&ordered),
            vec!["environment", "changes", "subagents", "jobs"]
        );
    }

    #[test]
    fn environment_registered_late_still_leads() {
        let mut rows = vec![row("early", 0)];
        rows.extend(registered());
        assert_eq!(
            ids(&order_sections(&rows, &[])),
            vec!["environment", "early", "changes", "subagents", "jobs"]
        );
    }

    #[test]
    fn moving_to_environment_persists_environment_in_complete_order() {
        let ids = vec![
            "environment".into(),
            "changes".into(),
            "subagents".into(),
            "jobs".into(),
        ];
        assert_eq!(
            moved_order(&ids, "jobs", "environment", "before"),
            Some(vec![
                "environment".into(),
                "jobs".into(),
                "changes".into(),
                "subagents".into()
            ])
        );
        assert_eq!(moved_order(&ids, "environment", "jobs", "after"), None);
        assert_eq!(moved_order(&ids, "jobs", "jobs", "before"), None);
    }

    #[test]
    fn invalid_stored_choice_counts_as_none_and_nonstrings_are_skipped() {
        assert!(preferred_ids(Some(&Value::Object(Default::default()))).is_empty());
        let rows = preferred_ids(Some(&Value::Array(vec![
            Value::String("jobs".into()),
            Value::from(7),
            Value::Null,
            Value::String("subagents".into()),
        ])));
        assert_eq!(rows, ["jobs", "subagents"]);
    }
}
