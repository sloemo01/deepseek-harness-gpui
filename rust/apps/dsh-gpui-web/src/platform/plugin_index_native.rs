//! The validated zero-copy plugin tier index loaded before Frame 1. Bytes are
//! immutable while installed; lookup borrows the archived representation
//! directly instead of deserializing plugin metadata into native objects.

use std::sync::RwLock;

use dsh_host_plugin_inventory::tier_index::{self, ArchivedTierIndex};

static INDEX: RwLock<Option<rkyv::util::AlignedVec>> = RwLock::new(None);

/// Install or replace the launch index after validating its archived layout.
pub(crate) fn install(bytes: rkyv::util::AlignedVec) -> Result<(), rkyv::rancor::Error> {
    tier_index::access_archived(bytes.as_slice())?;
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

pub(crate) fn plugin_count() -> usize {
    with_archived(|index| index.plugins.len()).unwrap_or_default()
}
