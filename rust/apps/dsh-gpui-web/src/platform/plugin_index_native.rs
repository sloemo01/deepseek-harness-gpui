//! The validated zero-copy plugin tier index. Startup only records its path;
//! loading is deferred until native content has settled. Bytes are immutable
//! while installed; lookup borrows the archived representation
//! directly instead of deserializing plugin metadata into native objects.

use std::sync::RwLock;

use dsh_host_plugin_inventory::tier_index::{self, ArchivedTierIndex};

static INDEX: RwLock<Option<rkyv::util::AlignedVec>> = RwLock::new(None);
static PROFILE_DIR: RwLock<Option<std::path::PathBuf>> = RwLock::new(None);

/// Remember where the launch index lives without touching the disk.
pub(crate) fn configure(profile_dir: std::path::PathBuf) {
    *PROFILE_DIR.write().expect("plugin tier index path lock") = Some(profile_dir);
}

/// Read, validate, and install the configured index. Call off the UI thread.
pub(crate) fn load_configured() {
    let profile_dir = PROFILE_DIR.read().expect("plugin tier index path lock").clone();
    let Some(profile_dir) = profile_dir else { return };
    match tier_index::read_binary(&profile_dir) {
        Ok(Some(bytes)) => {
            if let Err(error) = install(bytes) {
                log::warn!("plugin tier index is invalid: {error}");
            }
        }
        Ok(None) => log::debug!("plugin tier index is absent"),
        Err(error) => log::warn!("plugin tier index cannot load: {error}"),
    }
}

/// Install or replace the launch index after validating its archived layout.
pub(crate) fn install(bytes: rkyv::util::AlignedVec) -> Result<(), rkyv::rancor::Error> {
    let schema = tier_index::access_archived(bytes.as_slice())?.schema_version.to_native();
    if schema != tier_index::SCHEMA_VERSION {
        // An index of an older layout waits for the plugin manager's refresh.
        log::info!("plugin tier index has schema {schema}; ignored until refreshed");
        return Ok(());
    }
    *INDEX.write().expect("plugin tier index lock") = Some(bytes);
    Ok(())
}

/// Borrow the validated archived index. Validation happened in `install`, so
/// lookups do not pay the archive verifier again.
pub(crate) fn with_archived<R>(read: impl FnOnce(&ArchivedTierIndex) -> R) -> Option<R> {
    let bytes = INDEX.read().expect("plugin tier index lock");
    let bytes = bytes.as_ref()?;
    // SAFETY: `install` accepts only archives that passed `access_archived`;
    // the byte vector is immutable while the read lock is held.
    let archived = unsafe { rkyv::access_unchecked::<ArchivedTierIndex>(bytes.as_slice()) };
    Some(read(archived))
}

/// Whether a validated index is installed; an absent index means conservative startup behavior.
pub(crate) fn installed() -> bool {
    INDEX.read().expect("plugin tier index lock").is_some()
}

/// Packages that can own opening-screen pixels or effects.
pub(crate) fn opening_screen_packages() -> Vec<String> {
    with_archived(|index| {
        index
            .indexes
            .surface_visibility
            .get("opening_screen")
            .map(|owners| {
                owners
                    .as_slice()
                    .iter()
                    .map(|owner| owner.as_str().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

/// Whether an enabled plugin was classified into `slot` at install time.
pub(crate) fn slot_has_packages(slot: &str) -> bool {
    with_archived(|index| index.indexes.slot_id.contains_key(slot)).unwrap_or_default()
}

/// Where a slot's contributions must render.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Cascade {
    /// No enabled package owns the slot, or every owner can use a native/JSC seat.
    #[default]
    NativeJsc,
    /// At least one owner needs browser behavior, so the slot cascades into the shared client surface.
    EmbeddedWeb,
}

/// The most demanding route any enabled package needs for `slot`.
pub(crate) fn slot_cascade(slot: &str) -> Cascade {
    with_archived(|index| {
        let mut cascade = Cascade::NativeJsc;
        let Some(owners) = index.indexes.slot_id.get(slot) else {
            return cascade;
        };
        for owner in owners.as_slice() {
            let Some(plugin) = index.plugins.get(owner.as_str()) else {
                continue;
            };
            if plugin
                .slot_routes
                .as_slice()
                .iter()
                .filter(|route| route.slot.as_str() == slot)
                .any(|route| matches!(route.route, tier_index::ArchivedRoute::Webview))
            {
                cascade = Cascade::EmbeddedWeb;
            }
        }
        cascade
    })
    .unwrap_or_default()
}

/// Browser mechanisms the archived install-time scan found for `name`.
pub(crate) fn package_mechanisms(name: &str) -> (bool, bool) {
    with_archived(|index| {
        let Some(plugin) = index.plugins.get(name) else {
            return (false, false);
        };
        let host_dom = plugin
            .page_signals
            .as_slice()
            .iter()
            .any(|signal| matches!(signal, tier_index::ArchivedSignal::HostDom))
            || plugin.slot_routes.as_slice().iter().any(|route| {
                route
                    .signals
                    .as_slice()
                    .iter()
                    .any(|signal| matches!(signal, tier_index::ArchivedSignal::HostDom))
            });
        (host_dom, plugin.has_index_inject)
    })
    .unwrap_or_default()
}

/// Market client halves the slim runtime need not activate at boot, per the
/// install-time scan: `inert` never, `settings` (every slot is
/// `settings.section`, the only slot the settings page's section read draws)
/// when that read first runs, `idle` once the runtime has painted. Empty without an index, and with
/// `DSH_CLIENT_DEFER=off`, which keeps every half eager.
#[derive(Debug, Default)]
pub(crate) struct ClientDeferral {
    pub inert: Vec<String>,
    pub settings: Vec<String>,
    pub idle: Vec<String>,
}

impl ClientDeferral {
    pub(crate) fn is_empty(&self) -> bool {
        self.inert.is_empty() && self.settings.is_empty() && self.idle.is_empty()
    }

    /// The runtime page fragment carrying the lists; empty when nothing is held.
    pub(crate) fn fragment(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let parts: Vec<String> = [("inert", &self.inert), ("settings", &self.settings), ("idle", &self.idle)]
            .into_iter()
            .filter(|(_, ids)| !ids.is_empty())
            .map(|(key, ids)| format!("{key}={}", ids.join(",")))
            .collect();
        format!("#{}", parts.join("&"))
    }
}

/// The slot the runtime's `sections()` read serves; its first call wakes the settings stage.
const SETTINGS_SECTION_SLOT: &str = "settings.section";

pub(crate) fn client_deferral() -> ClientDeferral {
    if std::env::var("DSH_CLIENT_DEFER").is_ok_and(|value| value == "off") {
        return ClientDeferral::default();
    }
    with_archived(|index| {
        let mut deferral = ClientDeferral::default();
        for (name, plugin) in index.plugins.iter() {
            let name = name.as_str();
            // Bundled rows are the slim graph's own business; npm names never
            // carry the fragment's separators, but skip any that would.
            if !plugin.enabled || name.starts_with("@deepseek-ai/") || name.contains([',', '&', '#', '=', '%', '+']) {
                continue;
            }
            match plugin.client_load_mode {
                tier_index::ArchivedClientLoadMode::Inert => deferral.inert.push(name.to_owned()),
                tier_index::ArchivedClientLoadMode::DeferredCandidate => {
                    let settings_only = !plugin.slot_routes.is_empty()
                        && plugin
                            .slot_routes
                            .as_slice()
                            .iter()
                            .all(|route| route.slot.as_str() == SETTINGS_SECTION_SLOT);
                    if settings_only {
                        deferral.settings.push(name.to_owned());
                    } else {
                        deferral.idle.push(name.to_owned());
                    }
                }
                _ => {}
            }
        }
        deferral
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod deferral_tests {
    use super::ClientDeferral;

    #[test]
    fn the_fragment_lists_only_held_kinds() {
        assert_eq!(ClientDeferral::default().fragment(), "");
        let deferral = ClientDeferral {
            inert: vec!["a".into(), "@s/b".into()],
            settings: Vec::new(),
            idle: vec!["c".into()],
        };
        assert_eq!(deferral.fragment(), "#inert=a,@s/b&idle=c");
    }
}

pub(crate) fn plugin_count() -> usize {
    with_archived(|index| index.plugins.len()).unwrap_or_default()
}

/// Names of the distinct shell regions enabled plugins rewrite, sorted.
pub(crate) fn mutated_regions() -> Vec<String> {
    with_archived(|index| {
        let mut regions = std::collections::BTreeSet::new();
        for plugin in index.plugins.values().filter(|plugin| plugin.enabled) {
            for region in plugin.mutated_regions.as_slice() {
                if let Ok(region) = rkyv::deserialize::<tier_index::ShellRegion, rkyv::rancor::Error>(region) {
                    regions.insert(format!("{region:?}").to_ascii_lowercase());
                }
            }
        }
        regions.into_iter().collect()
    })
    .unwrap_or_default()
}

/// Distinct shell regions (sidebar, rightbar, header, conversation, composer)
/// that enabled plugins rewrite in the Web client's DOM, per the install-time scan.
#[allow(dead_code)]
pub(crate) fn mutated_region_count() -> usize {
    with_archived(|index| {
        let mut regions = std::collections::BTreeSet::new();
        for plugin in index.plugins.values().filter(|plugin| plugin.enabled) {
            for region in plugin.mutated_regions.as_slice() {
                if let Ok(region) = rkyv::deserialize::<tier_index::ShellRegion, rkyv::rancor::Error>(region) {
                    regions.insert(region);
                }
            }
        }
        regions.len()
    })
    .unwrap_or_default()
}
