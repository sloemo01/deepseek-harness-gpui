//! The on-demand loader's service map, encoded as data.
//!
//! One table drives both sides of the lazy decision: the host reads it to
//! decide whether a row may start asleep, and the worker's runtime guard
//! reads it to classify apply-time violations. Encoding it once here keeps
//! the two sides from drifting apart — a service whose lazy-safety changes
//! changes for host and worker in the same commit.
//!
//! Lazy-safety is a property of a *capture*, not of a service in the
//! abstract: `tools.register` is replayable only when the captured
//! definition carries nothing synchronous a stand-in cannot answer. The
//! table therefore separates the registration surface (which service) from
//! the capture shape that decides replayability.

use serde::Serialize;

/// Whether a captured registration can be served by a data stand-in while
/// the owning plugin is asleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LazyReplay {
    /// The capture is pure data: replaying it reproduces oracle behavior for
    /// every access that does not execute live plugin code.
    Replayable,
    /// The capture is replayable for reads, but executing it (tool execute,
    /// command run, render) must wake the owner first.
    ReplayableWakeOnUse,
    /// The capture cannot be served asleep at all: synchronous members the
    /// stand-in cannot answer (`when`), per-request evaluation (dynamic
    /// prompt sections), or non-string descriptions. Owning plugin stays
    /// resident.
    ResidentOnly,
}

/// One row of the service map: a registration surface, its default replay
/// class, and the capture conditions that demote it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceMapRow {
    /// Registration surface, named as the plugin sees it (`tools.register`).
    pub surface: &'static str,
    /// Replay class when no demoting condition applies.
    pub default: LazyReplay,
    /// Capture fields whose presence demotes the capture to `ResidentOnly`.
    /// Evaluated by the guard against the recorded capture payload.
    pub resident_when_capture_has: &'static [&'static str],
}

/// The service map. Order matters only for documentation; lookups key by
/// `surface`.
pub const SERVICE_MAP: &[ServiceMapRow] = &[
    ServiceMapRow {
        surface: "tools.register",
        // A tool executes live code by definition; list/schema/description
        // reads are served from the recording.
        default: LazyReplay::ReplayableWakeOnUse,
        // `when` is synchronous and a wake is async; a non-string description
        // is captured as '' and loses content. Both pin the plugin resident.
        resident_when_capture_has: &["hasWhen", "nonStringDescription"],
    },
    ServiceMapRow {
        surface: "commands.register",
        default: LazyReplay::ReplayableWakeOnUse,
        resident_when_capture_has: &[],
    },
    ServiceMapRow {
        surface: "systemPrompt.section",
        // staticText sections are pure data. A section without staticText is
        // evaluated on every model request and cannot sleep.
        default: LazyReplay::Replayable,
        resident_when_capture_has: &["dynamicText"],
    },
    ServiceMapRow {
        surface: "sessionController.read",
        // Reads during apply can change the registration set next boot under
        // the same recording key (advisor: hash read values or stay
        // resident). Until read values enter the key, resident.
        default: LazyReplay::ResidentOnly,
        resident_when_capture_has: &[],
    },
];

/// Apply-time effects that always promote the plugin to resident, regardless
/// of captures. The worker's guard reports these by name; keeping the list
/// here means the host never has to guess which verdict names exist.
pub const RESIDENT_EFFECTS: &[&str] = &[
    "ctx.on",
    "ctx.once",
    "ctx.provide",
    "ctx.inject",
    "ctx.plugin",
    "ctx.accessor",
    "ctx.mixin",
    "interceptor.register",
    "node.timer",
    "node.socket",
    "node.server",
    "node.fsWatch",
    "node.childProcess",
    "node.worker",
    "process.listener",
    "globalThis.write",
];

/// The lazy-safety class of one capture, given its surface and payload.
pub fn classify(surface: &str, capture_has: impl Fn(&str) -> bool) -> Option<LazyReplay> {
    let row = SERVICE_MAP.iter().find(|row| row.surface == surface)?;
    if row
        .resident_when_capture_has
        .iter()
        .any(|field| capture_has(field))
    {
        return Some(LazyReplay::ResidentOnly);
    }
    Some(row.default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_surface_classifies_by_default() {
        for row in SERVICE_MAP {
            assert_eq!(classify(row.surface, |_| false), Some(row.default));
        }
    }

    #[test]
    fn demoting_capture_fields_pin_resident() {
        assert_eq!(
            classify("tools.register", |field| field == "hasWhen"),
            Some(LazyReplay::ResidentOnly)
        );
        assert_eq!(
            classify("systemPrompt.section", |field| field == "dynamicText"),
            Some(LazyReplay::ResidentOnly)
        );
        // A tool without the demoting fields keeps its wake-on-use class.
        assert_eq!(
            classify("tools.register", |_| false),
            Some(LazyReplay::ReplayableWakeOnUse)
        );
    }

    #[test]
    fn unknown_surfaces_do_not_classify() {
        assert_eq!(classify("unknown.surface", |_| false), None);
    }

    #[test]
    fn resident_effect_names_are_unique() {
        let mut sorted = RESIDENT_EFFECTS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), RESIDENT_EFFECTS.len());
    }

    #[test]
    fn map_serializes_to_data() {
        let json = serde_json::to_string(SERVICE_MAP).unwrap();
        assert!(json.contains("tools.register"));
        assert!(json.contains("replayableWakeOnUse"));
    }
}
