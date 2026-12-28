//! The validated zero-copy plugin tier index. Startup only records its path;
//! loading is deferred until native content has settled. Bytes are immutable
//! while installed; lookup borrows the archived representation
//! directly instead of deserializing plugin metadata into native objects.

use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

use dsh_host_plugin_inventory::tier_index::{self, ArchivedTierIndex};

static INDEX: RwLock<Option<rkyv::util::AlignedVec>> = RwLock::new(None);
#[cfg(not(target_arch = "wasm32"))]
static PROFILE_DIR: RwLock<Option<std::path::PathBuf>> = RwLock::new(None);
static CODE_BLOCKS_WANTED: AtomicBool = AtomicBool::new(false);

/// Remember where the launch index lives without touching the disk.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn configure(profile_dir: std::path::PathBuf) {
    *PROFILE_DIR.write().expect("plugin tier index path lock") = Some(profile_dir);
}

/// Read, validate, and install the index off the UI thread. Returns whether it
/// differs from the one before.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn reload(background: &gpui::BackgroundExecutor) -> bool {
    background.spawn(async { load_configured() }).await
}

#[cfg(not(target_arch = "wasm32"))]
fn load_configured() -> bool {
    let profile_dir = PROFILE_DIR.read().expect("plugin tier index path lock").clone();
    let Some(profile_dir) = profile_dir else { return false };
    match tier_index::read_binary(&profile_dir) {
        Ok(Some(bytes)) => return replace(bytes),
        Ok(None) => log::debug!("plugin tier index is absent"),
        Err(error) => log::warn!("plugin tier index cannot load: {error}"),
    }
    false
}

/// The same from the Host, which has the file.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn reload(_: &gpui::BackgroundExecutor) -> bool {
    const LARGEST: u32 = 64 * 1024 * 1024;
    match crate::transport::http_bytes("GET", "/api/plugin-manager/index", LARGEST).await {
        Ok((200, _, bytes)) => {
            let mut aligned = rkyv::util::AlignedVec::with_capacity(bytes.len());
            aligned.extend_from_slice(&bytes);
            return replace(aligned);
        }
        Ok((404, ..)) => log::debug!("plugin tier index is absent"),
        Ok((status, ..)) => log::warn!("plugin tier index cannot load: status {status}"),
        Err(error) => log::warn!("plugin tier index cannot load: {error}"),
    }
    false
}

/// Install `bytes` unless they are the installed ones.
fn replace(bytes: rkyv::util::AlignedVec) -> bool {
    let installed = INDEX.read().expect("plugin tier index lock");
    let same = installed.as_ref().is_some_and(|before| before.as_slice() == bytes.as_slice());
    drop(installed);
    if same {
        return false;
    }
    if let Err(error) = install(bytes) {
        log::warn!("plugin tier index is invalid: {error}");
        return false;
    }
    true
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
    let patches = with_archived(|index| {
        index.plugins.iter().any(|(name, plugin)| {
            plugin.enabled && !name.starts_with("@deepseek-ai/") && wants_code_blocks(plugin)
        })
    });
    CODE_BLOCKS_WANTED.store(patches.unwrap_or_default(), Ordering::Relaxed);
    Ok(())
}

/// An index of a plugin called `mine` that draws in `slots`; none without slots.
#[cfg(test)]
pub(crate) fn pretend(slots: &[&str]) {
    if slots.is_empty() {
        *INDEX.write().expect("plugin tier index lock") = None;
        return;
    }
    let mut indexes = tier_index::TierIndexes::default();
    for slot in slots {
        indexes.slot_id.insert((*slot).to_owned(), vec!["mine".to_owned()]);
    }
    let index = tier_index::TierIndex {
        schema_version: tier_index::SCHEMA_VERSION,
        generated_at: String::new(),
        cordis_lock_hash: String::new(),
        plugins: Default::default(),
        indexes,
        summary: Default::default(),
    };
    install(rkyv::to_bytes::<rkyv::rancor::Error>(&index).expect("write the index")).expect("a valid index");
}

/// Whether an enabled plugin from elsewhere looks for the code blocks of replies.
pub(crate) fn code_blocks_wanted() -> bool {
    CODE_BLOCKS_WANTED.load(Ordering::Relaxed)
}

fn wants_code_blocks(plugin: &tier_index::ArchivedPluginTier) -> bool {
    plugin.dom_anchors.as_slice().iter().any(|anchor| anchor.as_str() == tier_index::CODE_BLOCK_ANCHOR)
}

fn queries_page(plugin: &tier_index::ArchivedPluginTier) -> bool {
    let queries = |signals: &[tier_index::ArchivedSignal]| {
        signals.iter().any(|signal| matches!(signal, tier_index::ArchivedSignal::HostDom))
    };
    queries(plugin.page_signals.as_slice())
        || plugin.slot_routes.as_slice().iter().any(|route| queries(route.signals.as_slice()))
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

/// The same, or an enabled plugin from elsewhere contributes something whose
/// place its code does not spell out.
pub(crate) fn slot_may_have_packages(slot: &str) -> bool {
    with_archived(|index| {
        index.indexes.slot_id.contains_key(slot)
            || index.plugins.iter().any(|(name, plugin)| {
                plugin.enabled
                    && !name.starts_with("@deepseek-ai/")
                    && plugin
                        .client_evidence
                        .as_slice()
                        .iter()
                        .any(|evidence| matches!(evidence, tier_index::ArchivedClientEvidence::UnplacedContribution))
            })
    })
    .unwrap_or_default()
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

/// The plugin `name` and the packages it brings, by name.
pub(crate) fn with_parts<'a>(
    index: &'a ArchivedTierIndex,
    name: &'a str,
) -> impl Iterator<Item = (&'a str, &'a tier_index::ArchivedPluginTier)> {
    let brought = move |plugin: &tier_index::ArchivedPluginTier| plugin.part_of.iter().any(|of| of.as_str() == name);
    index
        .plugins
        .iter()
        .map(|(package, plugin)| (package.as_str(), plugin))
        .filter(move |(package, plugin)| *package == name || brought(plugin))
}

/// Browser mechanisms the archived install-time scan found for `name`.
pub(crate) fn package_mechanisms(name: &str) -> (bool, bool) {
    with_archived(|index| {
        with_parts(index, name).fold((false, false), |(queries, injects), (_, plugin)| {
            // What one that wants code blocks looks for is there.
            (queries || queries_page(plugin) && !wants_code_blocks(plugin), injects || plugin.has_index_inject)
        })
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

/// The enabled plugins from elsewhere as `name@version`, in the index's order,
/// without the packages they bring.
pub(crate) fn enabled_plugins() -> Vec<String> {
    with_archived(|index| {
        let mut plugins: Vec<String> = index
            .plugins
            .iter()
            .filter(|(name, plugin)| {
                plugin.enabled && plugin.part_of.is_empty() && !name.starts_with("@deepseek-ai/")
            })
            .map(|(name, plugin)| format!("{name}@{}", plugin.version.as_ref().map_or("", |version| version.as_str())))
            .collect();
        plugins.sort();
        plugins
    })
    .unwrap_or_default()
}

pub(crate) fn plugin_count() -> usize {
    with_archived(|index| index.plugins.len()).unwrap_or_default()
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
