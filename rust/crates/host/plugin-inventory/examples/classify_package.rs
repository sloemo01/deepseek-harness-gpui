//! Print the production tier classification of plugin package directories.
//!
//! `cargo run --release -p dsh-host-plugin-inventory --example classify_package -- <dir>...`
//! prints one JSON object per directory
//! (`{"dir": ..., "level": 1..3, "reasons": [...], "tier": PluginTier}`).
//! The market rescan uses it so offline load-mode evidence comes from the
//! exact classifier the app runs, not a re-implementation.

use std::path::Path;

use dsh_host_plugin_inventory::tier_index::classify_package;
use dsh_host_plugin_inventory::tier_index::level::guessed_level;

fn main() {
    for dir in std::env::args().skip(1) {
        let tier = classify_package(Path::new(&dir));
        let (level, reasons) = guessed_level(&tier);
        let reasons: Vec<_> = reasons.iter().map(|reason| reason.text()).collect();
        let line = serde_json::json!({ "dir": dir, "level": level as u8, "reasons": reasons, "tier": tier });
        println!("{line}");
    }
}
