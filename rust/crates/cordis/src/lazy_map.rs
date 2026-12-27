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

/// The three-tier asleep classification of one plugin, decided from the
/// runtime guard's violation list. Oracle-verified event families: a plugin
/// whose whole footprint beyond registrations is listeners on session-scoped
/// events may wake just before the first session event instead of at boot,
/// with its listener slots reserved at its boot position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GuardTier {
    /// Registrations only: no listeners or resources during apply. Wakes on
    /// first use.
    Asleep,
    /// Only session-scoped listeners during apply. Wakes before the first
    /// session event; boot reserves its listener slots.
    SessionLazy,
    /// Anything else: resources, provides, non-session listeners, unknown
    /// custom events. Boots awake — allow-list semantics keep unknowns here.
    Resident,
}

/// Session-scoped event families, matched as prefixes so sub-events
/// (`session/created`, `agent/terminated`) classify with their family.
const SESSION_SCOPED_PREFIXES: &[&str] = &[
    "session/",
    "agent/",
    "subagent/",
    "workflow/",
    "compaction/",
    // Tool execution only happens inside sessions, so the execute family —
    // including its pre/post hook spellings — is session-scoped.
    "tools/execute",
    // LLM streams exist only inside sessions.
    "llm/stream",
];

/// Exact session-scoped event names outside the prefix families.
const SESSION_SCOPED_EXACT: &[&str] = &[
    "system-prompt/assemble",
    "approval/request",
    "command/executed",
];

/// Whether one event name is session-scoped per the oracle-verified list.
fn session_scoped_event(event: &str) -> bool {
    if SESSION_SCOPED_PREFIXES
        .iter()
        .any(|prefix| event.starts_with(prefix))
        || SESSION_SCOPED_EXACT.contains(&event)
    {
        return true;
    }
    // fs/*-intent events are the filesystem-mutating intents, always raised
    // inside sessions.
    event.starts_with("fs/") && event.ends_with("-intent")
}

/// Classify one plugin from its guard violations. Empty violations mean the
/// footprint was registrations only. Listener violations carry their event
/// name (`ctx.on:session/created`); every listener must be session-scoped
/// for the session-lazy tier, and anything that is not a listener violation
/// at all is resident outright.
pub fn tier_of_violations(violations: &[String]) -> GuardTier {
    if violations.is_empty() {
        return GuardTier::Asleep;
    }
    let mut session_lazy = true;
    for violation in violations {
        let event = violation
            .strip_prefix("ctx.on:")
            .or_else(|| violation.strip_prefix("ctx.once:"));
        match event {
            Some(event) if session_scoped_event(event) => {}
            _ => {
                session_lazy = false;
                break;
            }
        }
    }
    if session_lazy {
        GuardTier::SessionLazy
    } else {
        GuardTier::Resident
    }
}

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
    fn tiers_classify_per_advisor_table() {
        let none: Vec<String> = vec![];
        assert_eq!(tier_of_violations(&none), GuardTier::Asleep);
        assert_eq!(
            tier_of_violations(&["ctx.on:session/created".to_owned()]),
            GuardTier::SessionLazy
        );
        assert_eq!(
            tier_of_violations(&[
                "ctx.on:session/created".to_owned(),
                "ctx.once:agent/terminated".to_owned(),
                "ctx.on:tools/execute".to_owned(),
                "ctx.on:fs/write-intent".to_owned(),
            ]),
            GuardTier::SessionLazy
        );
        // One non-session listener pins resident.
        assert_eq!(
            tier_of_violations(&[
                "ctx.on:session/created".to_owned(),
                "ctx.on:settings/document-updated".to_owned(),
            ]),
            GuardTier::Resident
        );
        // Resources and provides are resident outright.
        assert_eq!(
            tier_of_violations(&["node.timer".to_owned()]),
            GuardTier::Resident
        );
        assert_eq!(
            tier_of_violations(&["ctx.provide".to_owned()]),
            GuardTier::Resident
        );
        // Unknown custom events stay resident (allow-list semantics).
        assert_eq!(
            tier_of_violations(&["ctx.on:my-plugin/custom".to_owned()]),
            GuardTier::Resident
        );
        // Bare legacy violations without an event name are resident.
        assert_eq!(
            tier_of_violations(&["ctx.on".to_owned()]),
            GuardTier::Resident
        );
    }

    #[test]
    fn map_serializes_to_data() {
        let json = serde_json::to_string(SERVICE_MAP).unwrap();
        assert!(json.contains("tools.register"));
        assert!(json.contains("replayableWakeOnUse"));
    }
}
