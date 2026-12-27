//! The settings pages plugins had the last time, so that their rows are there as
//! soon as Settings opens and not once the page the plugins run in has loaded.
use std::cell::RefCell;

use super::PluginSection;

const KEY: &str = "dsh.plugins.sections.v1";
/// How long after its start a page may still add a plugin's settings page.
const LATE_MS: f64 = 10_000.0;

/// Holds for as long as the same versions of the same plugins are enabled.
#[derive(Clone, Default, PartialEq, serde::Deserialize, serde::Serialize)]
struct Known {
    plugins: Vec<String>,
    sections: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
struct Row {
    id: String,
    label: String,
    order: i32,
}

thread_local! {
    static KNOWN: RefCell<Option<Known>> = const { RefCell::new(None) };
}

fn with_known<R>(read: impl FnOnce(&mut Known) -> R) -> R {
    KNOWN.with_borrow_mut(|known| {
        read(known.get_or_insert_with(|| {
            let saved = crate::platform::local_storage().and_then(|storage| storage.get_item(KEY).ok().flatten());
            saved.and_then(|saved| serde_json::from_str(&saved).ok()).unwrap_or_default()
        }))
    })
}

/// What a page of age `page_ms` lists, and what it may still add. `None` is a
/// page that lists nothing yet. `order` is where the page puts a section.
pub(super) fn complete(
    listed: Option<Vec<PluginSection>>,
    page_ms: f64,
    order: impl Fn(&str) -> Option<i32>,
) -> Vec<PluginSection> {
    let plugins = crate::platform::plugin_index::enabled_plugins();
    let answered = listed.is_some();
    with_known(|known| {
        let before = if known.plugins == plugins { known.sections.clone() } else { Vec::new() };
        let sections = joined(listed.unwrap_or_default(), before, answered && page_ms > LATE_MS, order);
        let now = Known { plugins, sections };
        let rows = now.sections.iter().map(|row| PluginSection { id: row.id.clone(), label: row.label.clone() }).collect();
        if answered
            && *known != now
            && let Some(storage) = crate::platform::local_storage()
            && let Ok(text) = serde_json::to_string(&now)
            && let Err(error) = storage.set_item(KEY, &text)
        {
            log::warn!("plugin bridge: the plugins' settings pages were not saved: {error:?}");
        }
        *known = now;
        rows
    })
}

fn joined(listed: Vec<PluginSection>, before: Vec<Row>, all: bool, order: impl Fn(&str) -> Option<i32>) -> Vec<Row> {
    let known = |id: &str| before.iter().find(|row| row.id == id);
    let mut rows: Vec<Row> = listed
        .into_iter()
        .map(|PluginSection { id, label }| {
            let order = order(&id).or_else(|| known(&id).map(|row| row.order)).unwrap_or_default();
            Row { id, label, order }
        })
        .collect();
    if !all {
        let missing: Vec<Row> = before.iter().filter(|row| rows.iter().all(|new| new.id != row.id)).cloned().collect();
        rows.extend(missing);
    }
    rows
}

pub(super) fn order(id: &str) -> Option<i32> {
    with_known(|known| known.sections.iter().find(|row| row.id == id).map(|row| row.order))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_has_just_started_keeps_the_rows_it_may_still_add() {
        let row = |id: &str, label: &str, order| Row { id: id.into(), label: label.into(), order };
        let before = vec![row("a", "A", 5), row("b", "B", 30)];
        let listed = || vec![PluginSection { id: "b".into(), label: "Neu".into() }];
        assert_eq!(joined(Vec::new(), before.clone(), false, |_| None), before);
        assert_eq!(joined(listed(), before.clone(), false, |_| None), [row("b", "Neu", 30), row("a", "A", 5)]);
        assert_eq!(joined(listed(), before, true, |_| Some(7)), [row("b", "Neu", 7)]);
    }
}
