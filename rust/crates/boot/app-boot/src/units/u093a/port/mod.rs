//! Native factories for the merged port batches.
//!
//! `Registry::register_default` keeps the first factory registered for a
//! package, so a ported row with a real factory binds here by package name.
//! The stub loop over `DESKTOP_NATIVE_SERVED_ROWS` covers only rows the host
//! serves outside the plugin runtime; listing a ported row there would discard
//! its factory.
//!
//! Each batch's registration binds the rows whose composition facts are present
//! and leaves the rest on the legacy module, so a composition that does not own
//! a subsystem still mounts the rows it can. [`register_all`] returns how many
//! rows the wiring bound.

pub mod b1;
pub mod b10;
pub mod b11;
pub mod b12;
pub mod b13;
pub mod b14;
pub mod b15;
pub mod b16;
pub mod b17;
pub mod b2;
pub mod b3;
pub mod b4;
pub mod b5;
pub mod b6;
pub mod b7;
pub mod b8;
pub mod b9;

use dsh_experimental_timeline::units::u053b::OutputLanguage;

use super::Registry;

pub use b12::B12Wiring;
pub use b7::B7Wiring;
pub use b15::B15Wiring;
pub use b2::BatchOptions as B2Wiring;
pub use b5::B5Wiring;
pub use b6::B6Wiring;

/// Composition facts the ported rows cannot read from their own config.
#[derive(Default)]
pub struct PortWiring {
    /// Storage, settings and projection-cache adapters (batch `b1`).
    pub b1: b1::B1Wiring,
    /// The installation root the checkout prompt surfaces describe (batch `b2`).
    pub b2: B2Wiring,
    /// The profile bundle catalog and the action-card kind registry (batch `b5`).
    pub b5: B5Wiring,
    /// The Session-log and Connection-Fetch ports of the export row (batch `b7`).
    pub b7: B7Wiring,
    /// The title host and the cross-lane seams of the client-UI rows (batch `b12`).
    pub b12: B12Wiring,
    /// The translator, worktree and Auto-review ports (batch `b15`).
    pub b15: B15Wiring,
    /// The terminal execution runtime and the workspace filesystem host (batch `b6`).
    pub b6: B6Wiring,
    /// Timeline display language; `None` keeps the row's own default.
    pub timeline_ui_language: Option<OutputLanguage>,
}

/// One ported row whose service still has a legacy consumer the worker cannot
/// reach natively.
///
/// A ported row replaces its legacy module's service with a native one. The
/// plugin worker reads a native service only through a projection in
/// `cordis/js_bridge`; without one it refuses with `service "X" is native-only
/// in this build; member "Y" is not bridged`, and the consumer's `apply` fails,
/// taking its whole Agent preset with it. Until every consumer is native or
/// bridged, the row keeps its legacy module even with the batches enabled.
#[derive(Debug, Clone, Copy)]
pub struct LegacyConsumerBlock {
    /// The ported row that must not bind.
    pub row: &'static str,
    /// The native-only service its binding introduces.
    pub service: &'static str,
    /// The member the legacy consumer calls on that service.
    pub member: &'static str,
    /// The legacy rows that call it, measured from the ports-enabled boot.
    pub consumers: &'static [&'static str],
}

/// Measured on `dsh web` with `DSH_NATIVE_PORTS=1`: each entry produced
/// `native-only` failures that stopped Agent preset activation, so its row must
/// stay on the legacy path until the projection exists.
pub const LEGACY_CONSUMER_BLOCKS: &[LegacyConsumerBlock] = &[
    LegacyConsumerBlock {
        row: "@deepseek-ai/dsh-fs-sandbox",
        service: "fs",
        member: "sandboxMode",
        consumers: &["@deepseek-ai/dsh-tool-fs"],
    },
    LegacyConsumerBlock {
        row: "@deepseek-ai/dsh-skill",
        service: "skills",
        member: "registerProvider",
        consumers: &[
            "@deepseek-ai/dsh-skill-filesystem",
            "@deepseek-ai/dsh-creation-recommendations",
        ],
    },
    LegacyConsumerBlock {
        row: "@deepseek-ai/dsh-storage-domain",
        service: "storageDomain",
        member: "open",
        consumers: &[
            "@deepseek-ai/dsh-session-projection-cache",
            "@deepseek-ai/dsh-schedule",
        ],
    },
    LegacyConsumerBlock {
        row: "@deepseek-ai/dsh-web",
        service: "web",
        member: "registerSearchProvider",
        consumers: &["@deepseek-ai/dsh-web-deepseek-api"],
    },
    LegacyConsumerBlock {
        row: "@deepseek-ai/dsh-workspace",
        service: "workspaceRegistry",
        member: "list",
        consumers: &["@deepseek-ai/dsh-api-workspace-controller"],
    },
    LegacyConsumerBlock {
        row: "@deepseek-ai/dsh-session-title",
        service: "sessionTitle",
        member: "register",
        consumers: &["@deepseek-ai/dsh-session-title-first-prompt-llm"],
    },
    // `shell` is provided by this row's terminal factory; the permission card
    // reads its sandbox mode from the worker.
    LegacyConsumerBlock {
        row: "@deepseek-ai/dsh-terminal",
        service: "shell",
        member: "sandboxMode",
        consumers: &["@deepseek-ai/dsh-permission-presets"],
    },
];

/// Bind every row whose composition facts are present and whose services every
/// legacy consumer can still reach, and return the count.
///
/// `b17` is declared but not registered: both of its rows wait for
/// `forgeWorktreeProjections` and `terminalPanelHost`, which no composition
/// provides yet, so binding them would remove the only implementation.
pub fn register_all(registry: &mut Registry, wiring: PortWiring) -> usize {
    // Blocked rows are refused before any batch offers them: a row that binds
    // loses the legacy module its consumers still read.
    registry.block_rows(LEGACY_CONSUMER_BLOCKS.iter().map(|block| block.row.to_owned()));
    b1::register_b1_factories(registry, wiring.b1);
    b2::register_b2_factories(registry, &wiring.b2);
    b3::register_port_b3_factories(registry);
    b4::register(registry);
    b5::register_b5_factories(registry, wiring.b5);
    b6::register_b6_factories(registry, wiring.b6);
    b7::register_b7_factories(registry, wiring.b7);
    b10::register_b10_factories(registry);
    b11::register(registry);
    b12::register_b12_factories(registry, &wiring.b12);
    b13::register(registry);
    b14::register(registry);
    b15::register_b15_factories(registry, wiring.b15);
    b8::register_b8_factories(registry);
    b9::register(registry);
    match wiring.timeline_ui_language {
        Some(ui_language) => b16::register_with_ui_language(registry, ui_language),
        None => b16::register(registry),
    };
    // A batch reports what it offered; a blocked or already-registered row is
    // not what this composition bound, so count the registry itself.
    batch_rows()
        .into_iter()
        .filter(|row| registry.has_native(row))
        .count()
}

/// Rows every batch above owns, bound or not, for inventory assertions.
pub fn batch_rows() -> Vec<&'static str> {
    let mut rows = Vec::new();
    rows.extend(b1::B1_ROWS);
    rows.extend(b2::ROW_PACKAGES);
    rows.extend(b3::ROW_PACKAGES);
    rows.extend(b4::ROWS);
    rows.extend(b5::B5_ROWS);
    rows.extend(b6::B6_ROWS);
    rows.extend(b7::B7_ROWS);
    rows.extend(b10::ROW_PACKAGES);
    rows.extend(b11::ROWS);
    rows.extend(b12::B12_ROWS);
    rows.extend(b13::ROWS);
    rows.extend(b14::ROWS);
    rows.extend(b15::B15_ROWS);
    rows.extend(b17::ROWS);
    rows.extend(b8::B8_ROWS);
    rows.extend(b9::ROW_PACKAGES);
    rows.extend(b16::ROWS);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows the default wiring leaves to their legacy modules: each needs a
    /// composition fact (a profile, store tree, bundle catalog, terminal
    /// runtime, resolver ports, the title host, the forge-panel and terminal
    /// panel services), the host serves it outside the plugin runtime
    /// (`session-stats`), or the row is still partial (`deepseek-account`,
    /// `creation-recommendations`, the three b10 held-back rows).
    const UNBOUND_BY_DEFAULT: [&str; 24] = [
        "@deepseek-ai/dsh-settings",
        "@deepseek-ai/dsh-config-editor",
        "@deepseek-ai/dsh-session-projection-cache",
        "@deepseek-ai/dsh-session-stats",
        "@deepseek-ai/dsh-session-title-first-prompt-llm",
        "@deepseek-ai/dsh-harness-dev-context",
        "@deepseek-ai/dsh-plugin-recommendations",
        "@deepseek-ai/dsh-creation-recommendations",
        "@deepseek-ai/dsh-api-terminal-controller",
        "@deepseek-ai/dsh-api-workspace-files",
        "@deepseek-ai/dsh-deepseek-account",
        "@deepseek-ai/dsh-session-reference",
        // b10: no `_reconcile` driver, no async-local conversation initiator,
        // no `McpClientHost`.
        "@deepseek-ai/dsh-session-query-sqlite",
        "@deepseek-ai/dsh-web-deepseek-api",
        "@deepseek-ai/dsh-mcp-manager",
        // b12: no typert remote carrier, no auxiliary title host.
        "@deepseek-ai/dsh-experimental-client-ui-cot-translation",
        "@deepseek-ai/dsh-session-title-all-prompts-llm",
        // b15: Auto review must never advertise the preset without a reviewer.
        "@deepseek-ai/dsh-experimental-auto-review",
        // b14: the macOS CUA provider needs a `CuaHost`.
        "@deepseek-ai/dsh-cua-macos",
        // b7: the export row needs two host ports, the controller row is served
        // by the desktop stub, and the schedule row is blocked by its audit.
        "@deepseek-ai/dsh-session-log-export",
        "@deepseek-ai/dsh-api-workspace-controller",
        "@deepseek-ai/dsh-schedule",
        // b17: `forgeWorktreeProjections` and `terminalPanelHost` do not exist.
        "@deepseek-ai/dsh-experimental-client-ui-forge",
        "@deepseek-ai/dsh-terminal-panel",
    ];

    /// Every row the default wiring must leave on its legacy module: the ones
    /// whose composition facts are absent, plus the ones a legacy consumer
    /// still reads natively.
    fn unbound_by_default() -> Vec<&'static str> {
        UNBOUND_BY_DEFAULT
            .iter()
            .copied()
            .chain(LEGACY_CONSUMER_BLOCKS.iter().map(|block| block.row))
            .collect()
    }

    #[test]
    fn the_default_wiring_binds_every_row_whose_facts_are_absent() {
        let mut registry = Registry::default();
        let bound = register_all(&mut registry, PortWiring::default());
        let unbound = unbound_by_default();
        assert_eq!(unbound.len(), UNBOUND_BY_DEFAULT.len() + LEGACY_CONSUMER_BLOCKS.len());
        assert_eq!(bound, batch_rows().len() - unbound.len());
        assert_eq!(registry.native_factory_count(), bound);
        for row in batch_rows() {
            assert_eq!(registry.has_native(row), !unbound.contains(&row), "{row}");
        }
    }

    /// A provider may be native only when every consumer of its services is
    /// native or bridged. Each entry names the measured pairing, so binding the
    /// row again fails here before it can break a preset at runtime, and a
    /// consumer that stops being an admitted legacy row fails too: that would
    /// mean it bound natively and the pairing no longer holds.
    #[test]
    fn a_blocked_row_and_its_legacy_consumers_stay_on_the_legacy_path() {
        let rows = batch_rows();
        for block in LEGACY_CONSUMER_BLOCKS {
            assert!(
                rows.contains(&block.row),
                "{} is not a ported row; the block would bind nothing",
                block.row
            );
            assert!(
                !block.consumers.is_empty(),
                "{} names no consumer, so nothing justifies keeping it legacy",
                block.row
            );
            for consumer in block.consumers {
                assert!(
                    super::super::legacy_admission(consumer).is_some(),
                    "{consumer} reads {}::{} from the worker; it must stay an admitted legacy row \
                     until a projection exists for that member",
                    block.service,
                    block.member
                );
            }
        }
        let mut registry = Registry::default();
        register_all(&mut registry, PortWiring::default());
        for block in LEGACY_CONSUMER_BLOCKS {
            assert!(
                !registry.has_native(block.row),
                "{} is blocked but still bound natively",
                block.row
            );
            assert!(registry.is_blocked(block.row), "{} is not blocked", block.row);
        }
    }

    #[test]
    fn a_second_wiring_pass_keeps_the_first_factories() {
        let mut registry = Registry::default();
        let bound = register_all(&mut registry, PortWiring::default());
        assert_eq!(register_all(&mut registry, PortWiring::default()), bound);
        assert_eq!(registry.native_factory_count(), bound);
    }
}
