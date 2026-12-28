//! Host-side publication of browser-synced plugin configuration.
//!
//! The TypeScript implementation reads the values from Cordis Loader fibers.
//! Here the owner of a row's settings hands them over: the plugin worker for
//! the plugins it runs (`cordis/src/js_bridge/page_config.js`), the Host for
//! the rows it runs itself. Values may come before their row does.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::units::u137c::{SyncedConfigValues, WebBootEntry, WebBootGraph};

use super::config_projection::{
    EffectiveConfig, SchemaNode, has_synced_fields, synced_values_from_effective,
};

/// Principal kind used to select owner versus non-owner graph values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Principal {
    pub kind: String,
}

impl Principal {
    pub fn owner() -> Self {
        Self {
            kind: "owner".to_owned(),
        }
    }

    pub fn is_owner(&self) -> bool {
        self.kind == "owner"
    }
}

/// One point-in-time view of a plugin fiber relevant to synced Config.
pub struct PluginConfigSnapshot {
    /// Runtime schema when it has a JSON/tree representation; plugins without
    /// synced fields are cheaply discarded before resolution.
    pub schema: Option<SchemaNode>,
    /// Effective config of an active instance. `None` models the pre-activation
    /// case whose raw config could not yet be resolved.
    pub effective: Option<EffectiveConfig>,
    /// Schema values resolved from an empty config, already through the same
    /// volatile-reference representation. `None` when empty config rejects.
    pub empty_config: Option<EffectiveConfig>,
}

struct PublisherState {
    values: BTreeMap<String, Option<SyncedConfigValues>>,
    defaults: BTreeMap<String, Option<SyncedConfigValues>>,
    rows: BTreeMap<String, String>,
    /// What each Loader entry name's owner handed over last.
    handed: BTreeMap<String, HandedConfig>,
}

#[derive(Clone)]
struct HandedConfig {
    values: Option<SyncedConfigValues>,
    defaults: Option<SyncedConfigValues>,
}

type Listener = Arc<dyn Fn() + Send + Sync>;

/// Synced values per graph row, owned by the client module registry.
pub struct SyncedConfigPublisher {
    state: Mutex<PublisherState>,
    listeners: Arc<Mutex<Vec<Listener>>>,
}

impl Default for SyncedConfigPublisher {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncedConfigPublisher {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(PublisherState {
                values: BTreeMap::new(),
                defaults: BTreeMap::new(),
                rows: BTreeMap::new(),
                handed: BTreeMap::new(),
            }),
            listeners: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Subscribe to value republication. The registry wires this to graph recomposition.
    pub fn subscribe_changed(&self, listener: impl Fn() + Send + Sync + 'static) -> impl FnOnce() {
        let listener: Listener = Arc::new(listener);
        self.listeners
            .lock()
            .expect("synced config publisher poisoned")
            .push(Arc::clone(&listener));
        let listeners = Arc::clone(&self.listeners);
        move || {
            listeners
                .lock()
                .expect("synced config publisher poisoned")
                .retain(|candidate| !Arc::ptr_eq(candidate, &listener));
        }
    }

    /// Attach current synced values to composed rows and drop rows that left the graph.
    pub fn apply(
        &self,
        entries: &[WebBootEntry],
        records: &BTreeMap<String, String>,
    ) -> Vec<WebBootEntry> {
        let mut state = self.state.lock().expect("synced config publisher poisoned");
        state.rows = records.clone();
        let rows = state.rows.clone();
        state.values.retain(|id, _| rows.contains_key(id));
        state.defaults.retain(|id, _| rows.contains_key(id));
        for (id, loader_name) in &rows {
            if let Some(handed) = state.handed.get(loader_name).cloned() {
                state.values.insert(id.clone(), handed.values);
                state.defaults.insert(id.clone(), handed.defaults);
            }
        }
        entries
            .iter()
            .cloned()
            .map(|mut row| {
                row.config = state.values.get(&row.id).cloned().flatten();
                row
            })
            .collect()
    }

    /// Take the settings of one Loader entry from their owner, secrets already
    /// removed. `values` are the configured ones, `defaults` those of an empty
    /// config, which every Peer but the owner gets; `None` for a plugin that
    /// syncs no field.
    ///
    /// Returns whether a row of the graph changed.
    pub fn publish(
        &self,
        loader_name: &str,
        values: Option<SyncedConfigValues>,
        defaults: Option<SyncedConfigValues>,
    ) -> bool {
        let changed = {
            let mut state = self.state.lock().expect("synced config publisher poisoned");
            let ids: Vec<String> =
                state.rows.iter().filter(|(_, name)| *name == loader_name).map(|(id, _)| id.clone()).collect();
            let mut changed = false;
            for id in ids {
                changed |= state.values.get(&id).cloned().flatten() != values
                    || state.defaults.get(&id).cloned().flatten() != defaults;
                state.values.insert(id.clone(), values.clone());
                state.defaults.insert(id, defaults.clone());
            }
            state.handed.insert(loader_name.to_owned(), HandedConfig { values, defaults });
            changed
        };
        if changed {
            self.notify_changed();
        }
        changed
    }

    /// The graph one Peer receives: configured values for the owner, schema defaults otherwise.
    pub fn graph_for(&self, graph: &WebBootGraph, principal: Option<&Principal>) -> WebBootGraph {
        if principal.map_or(true, Principal::is_owner) {
            return graph.clone();
        }
        let state = self.state.lock().expect("synced config publisher poisoned");
        let mut copy = graph.clone();
        copy.entries = copy
            .entries
            .into_iter()
            .map(|mut row| {
                row.config = state.defaults.get(&row.id).cloned().flatten();
                row
            })
            .collect();
        copy
    }

    pub fn values(&self, id: &str) -> Option<SyncedConfigValues> {
        self.state
            .lock()
            .expect("synced config publisher poisoned")
            .values
            .get(id)
            .cloned()
            .flatten()
    }

    pub fn defaults(&self, id: &str) -> Option<SyncedConfigValues> {
        self.state
            .lock()
            .expect("synced config publisher poisoned")
            .defaults
            .get(id)
            .cloned()
            .flatten()
    }

    /// Recompute one row from an explicit fiber snapshot.
    ///
    /// Returns whether the row's published configured values changed. A row
    /// whose value cannot be synced keeps its last published values, matching
    /// the source containment rule.
    pub fn refresh(
        &self,
        id: &str,
        loader_name: &str,
        snapshot: PluginConfigSnapshot,
    ) -> Result<bool, String> {
        let schema = snapshot
            .schema
            .filter(|schema| has_synced_fields(schema).unwrap_or(false));
        let defaults = match (&schema, snapshot.empty_config) {
            (Some(schema), Some(empty)) => self.default_values(schema, &empty, id),
            _ => None,
        };
        let values = match (&schema, snapshot.effective) {
            (Some(schema), Some(effective)) => {
                match synced_values_from_effective(schema, &effective, id) {
                    Ok(values) => values,
                    Err(_) => return Ok(false),
                }
            }
            _ => None,
        };
        let changed = {
            let mut state = self.state.lock().expect("synced config publisher poisoned");
            state.rows.insert(id.to_owned(), loader_name.to_owned());
            state.defaults.insert(id.to_owned(), defaults);
            let old = state.values.get(id).cloned().flatten();
            let changed = old != values;
            if changed {
                state.values.insert(id.to_owned(), values);
            } else if !state.values.contains_key(id) {
                state.values.insert(id.to_owned(), old);
            }
            changed
        };
        if changed {
            self.notify_changed();
        }
        Ok(changed)
    }

    /// Recompute every row currently assigned to one Loader entry name.
    pub fn republish(
        &self,
        loader_name: &str,
        snapshots: impl IntoIterator<Item = (String, PluginConfigSnapshot)>,
    ) -> Result<bool, String> {
        let mut changed = false;
        for (id, snapshot) in snapshots {
            let assigned = self
                .state
                .lock()
                .expect("synced config publisher poisoned")
                .rows
                .get(&id)
                .is_some_and(|name| name == loader_name);
            if assigned && self.refresh(&id, loader_name, snapshot)? {
                changed = true;
            }
        }
        Ok(changed)
    }

    fn default_values(
        &self,
        schema: &SchemaNode,
        empty_config: &EffectiveConfig,
        id: &str,
    ) -> Option<SyncedConfigValues> {
        // Required fields without defaults reject empty config in the source;
        // such rows simply expose no non-owner values.
        synced_values_from_effective(schema, empty_config, id).unwrap_or(None)
    }

    fn notify_changed(&self) {
        for listener in self
            .listeners
            .lock()
            .expect("synced config publisher poisoned")
            .clone()
        {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| listener()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn values(greeting: &str) -> Option<SyncedConfigValues> {
        Some([("greeting".to_owned(), json!(greeting))].into())
    }

    fn row(id: &str) -> WebBootEntry {
        WebBootEntry { id: id.to_owned(), ..WebBootEntry::default() }
    }

    #[test]
    fn values_wait_for_their_row_and_only_the_owner_gets_the_configured_ones() {
        let publisher = SyncedConfigPublisher::new();
        let told = Arc::new(AtomicUsize::new(0));
        let count = told.clone();
        let _leave = publisher.subscribe_changed(move || {
            count.fetch_add(1, Ordering::Relaxed);
        });
        assert!(!publisher.publish("plug", values("mine"), values("hello")), "no row yet");

        let records = [("plug", "plug"), ("other", "other")].map(|(id, name)| (id.to_owned(), name.to_owned())).into();
        let entries = publisher.apply(&[row("plug"), row("other")], &records);
        assert_eq!(entries[0].config, values("mine"));
        assert_eq!(entries[1].config, None);

        let graph = WebBootGraph { rev: String::new(), release: None, entries, batches: Vec::new() };
        let seen = |principal: Option<&str>| {
            let principal = principal.map(|kind| Principal { kind: kind.to_owned() });
            publisher.graph_for(&graph, principal.as_ref()).entries[0].config.clone()
        };
        assert_eq!(seen(None), values("mine"));
        assert_eq!(seen(Some("owner")), values("mine"));
        assert_eq!(seen(Some("guest")), values("hello"));

        assert!(!publisher.publish("plug", values("mine"), values("hello")), "the same again");
        assert_eq!(told.load(Ordering::Relaxed), 0);
        assert!(publisher.publish("plug", values("new"), values("hello")));
        assert_eq!(told.load(Ordering::Relaxed), 1);
        assert_eq!(publisher.apply(&[row("plug")], &records)[0].config, values("new"));
        // The plugin's next version syncs nothing.
        assert!(publisher.publish("plug", None, None));
        assert_eq!(publisher.apply(&[row("plug")], &records)[0].config, None);
    }
}
