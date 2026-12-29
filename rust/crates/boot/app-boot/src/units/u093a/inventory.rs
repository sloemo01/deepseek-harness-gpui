//! Explicit composition and compatibility inventory for shipped profiles.
//!
//! The inventory is deliberately data-only and static: lookup adds no heap
//! allocation, network access, package inspection, or background work to boot.
//! Rows enter this list only as an intentional compatibility admission. The
//! tests hold every row a shipped profile composes to the native factory
//! registry or this list. A plugin the user adds is not held to it: it runs
//! from its installed package.

use crate::units::u093a::Composition;
use dsh_vendor_loader::units::u101b::Registry;

/// One exact module name admitted to the legacy JavaScript boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyAdmission {
    pub name: &'static str,
    pub reason: &'static str,
}

/// Exact legacy admissions covering rows present in shipped composition data.
/// Linear lookup over this small static table is allocation-free and bounded.
///
/// The table describes the **default** wiring. A row listed here whose native
/// factory lives in an opt-in port batch (`super::port`) runs from its legacy
/// module while that batch is not bound; a registered factory always wins,
/// because `dsh_vendor_loader::units::u101b::activation::resolve` consults the
/// native registry before the legacy resolver. The overlap is therefore
/// intentional: `register_builtin_factories_without_ports` binds no port-batch
/// row, and every admission must be satisfiable in that wiring. Deleting an
/// entry here without binding the row natively everywhere makes shipped
/// presets fail to compose (the resolver fails closed on a first-party row
/// with neither).
pub const EXPLICIT_LEGACY_ADMISSIONS: &[LegacyAdmission] = &[
    LegacyAdmission {
        name: "@deepseek-ai/dsh-computer-use",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-cua",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    // On macOS `computer_use_factory` always binds this row.
    #[cfg(not(target_os = "macos"))]
    LegacyAdmission {
        name: "@deepseek-ai/dsh-cua-macos",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-cua-macos",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-auto-review",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-client-ui-cot-translation",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-client-ui-forge",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-client-ui-stats",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-forge-github",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-forge-session",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-forge",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-inspector",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-session-inspector",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-tool-worktree",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-translator",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-worktree",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-forge-gitlab",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-session-title-all-prompts-llm",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-skill-badge",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-liveshare",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-session-search",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/cordis-plugin-timer",
        reason: "third-party Cordis timer package; retained at the compatibility boundary until a native timer service exists",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-acp",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-action-cards",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-agent-instructions",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-api-job-controller",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-api-session-controller",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-api-settings-controller",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-api-terminal-controller",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-api-workspace-controller",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-api-workspace-files",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-attachment-local",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-cli-account",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-file-upload",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-hmr",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-locale",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-product-analytics",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-resources",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-shortcuts",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-account-notifications",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-action-cards",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-agent-preset",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-agent-team",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-approval",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-attachment",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-brand-official",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-chat",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-commands",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-connector-account",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-context-menu",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-conversation",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-cordis",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-creation-recommendations",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-deliverables",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-entry-customization",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-file-actions",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-file-drag",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-goal",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-input-trigger",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-jobs",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-layout",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-message-feedback",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-model-selection",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-open-in-app",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-permission-presets",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-plan",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-plugin-manager",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-plugin-recommendations",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-reference",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-renderer",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-schedule",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-secret-mask",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-session",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-session-panel",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-session-status",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-settings",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-settings-account",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-settings-agent-loop",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-settings-general",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-settings-models",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-settings-session-log",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-settings-shell",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-settings-subagent",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-settings-web-search",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-shortcuts",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-sidebar",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-sidebar-browser",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-responsive",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-sidebar-documentpreview",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-sidebar-files",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-sidebar-right",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-sidebar-terminal",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-skill",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-subagent",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-theme",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-tool",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-trajectory",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-user-questions",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-workflow-run",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-workspace",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-command-feedback",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-config-editor",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-cordis-client-runner",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-cordis-host-runner",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-creation-recommendations",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-deepseek-account",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-deepseek-llm-api-extensions",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-deliverable-file-references",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-file-reference-local",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-fs-local",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-fs-observation-policy",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-fs-sandbox",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-harness-dev-context",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-headless",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-headless/startup",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-hmr",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-host-open-in-app",
        reason: "host integration compatibility admission pending its owning migration unit",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-host-plugin-inventory",
        reason: "host integration compatibility admission pending its owning migration unit",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-llm-retry",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-mcp-account",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-mcp-manager",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-mcp-resources",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-message-feedback",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-message-quotes",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-office-kit",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-permission-presets",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-plugin-market",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-plugin-market/tools",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-client-ui-plugin-market",
        reason: "web client module compatibility admission pending native frontend composition",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-plugin-package-inventory-deepseek",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-plugin-recommendations",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-ptc-runtime-node",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-repeat-tool-reminder",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-schedule",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-sdk-jsonrpc-server",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-session-log-export",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-session-projection-cache",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-session-query-sqlite",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-session-reference",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-session-stats",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-session-title",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-session-title-first-prompt-llm",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-settings",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-skill",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-skill-filesystem",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-skill-office",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-storage",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-storage-domain",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-storage-json",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-terminal",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-terminal-bash",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-time-context",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-token-meter",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-ask-user",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-bash-persistent",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-call-timeout-policy",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-cordis/host",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-fs",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-fs-search",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-office",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-present",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-pwsh-persistent",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-speech-to-text",
        reason: "experimental voice input plugin; runs from its JS package through the bridge",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-speech-to-text-sensevoice",
        reason: "experimental voice input plugin; runs from its JS package through the bridge",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-api-speech-to-text",
        reason: "experimental voice input plugin; runs from its JS package through the bridge",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-experimental-client-ui-voice-input",
        reason: "experimental voice input plugin; runs from its JS package through the bridge",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-ralph",
        reason: "experimental ralph loop tool that third-party presets compose; runs from its JS package through the bridge",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-schedule",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-session-control",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-skill",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-subagent",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-subagent-control",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-subagent/model-selection-settings",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-web",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-workflow",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-workspace-dependencies",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-typert-loader",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-typert-registry",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-upstream-skills",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-user-questions",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-web",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-web-deepseek-api",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-web-fetch-http",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-web-search-deepseek",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-workflow-ptc",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-working-directory",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-workspace",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-workspace-changes",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-cua-mcp",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-deepseek-chat-import",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-terminal-panel",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-timeline",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-session-query",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
    LegacyAdmission {
        name: "@deepseek-ai/dsh-tool-terminal",
        reason: "first-party product compatibility admission pending native factory implementation",
    },
];

pub fn legacy_admission(name: &str) -> Option<&'static LegacyAdmission> {
    EXPLICIT_LEGACY_ADMISSIONS
        .iter()
        .find(|admission| admission.name == name)
}

/// How one composed row is expected to resolve before activation starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompositionResolution {
    NativeFactory,
    DeclarativeGroup,
    AdmittedLegacy,
    UnadmittedLegacy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositionInventoryRow {
    pub id: String,
    pub name: String,
    pub resolution: CompositionResolution,
    pub admission_reason: Option<&'static str>,
}

/// Inventory the actual composed tree, including rows later disabled by an
/// expression. The vec is bounded by the patch input and dropped with boot
/// diagnostics; no cache or process-global state is retained.
pub fn inventory_composition(
    composition: &Composition,
    registry: &Registry,
) -> Vec<CompositionInventoryRow> {
    fn rows(
        values: &[dsh_prelude::serde_json::Value],
        registry: &Registry,
        output: &mut Vec<CompositionInventoryRow>,
    ) {
        for value in values {
            let Some(name) = value["name"].as_str() else {
                continue;
            };
            let id = value["id"].as_str().unwrap_or("<anonymous>").to_owned();
            if value["group"].as_bool() == Some(true) {
                output.push(CompositionInventoryRow {
                    id,
                    name: name.to_owned(),
                    resolution: CompositionResolution::DeclarativeGroup,
                    admission_reason: None,
                });
                if let Some(children) = value["config"].as_array() {
                    rows(children, registry, output);
                }
                continue;
            }
            let (resolution, admission_reason) = if registry.has_native(name) {
                (CompositionResolution::NativeFactory, None)
            } else if let Some(admission) = legacy_admission(name) {
                (
                    CompositionResolution::AdmittedLegacy,
                    Some(admission.reason),
                )
            } else {
                (CompositionResolution::UnadmittedLegacy, None)
            };
            output.push(CompositionInventoryRow {
                id,
                name: name.to_owned(),
                resolution,
                admission_reason,
            });
        }
    }
    let mut output = Vec::new();
    rows(&composition.tree.entries, registry, &mut output);
    output
}

/// Activation outcome used by the boot diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootDiffResolution {
    NativeFactory,
    DeclarativeGroup,
    IntentionalLegacy,
    UnexpectedLegacy,
    Inactive,
}

/// One composed row reconciled with its actual activation provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootDiffRow {
    pub id: String,
    pub name: String,
    pub planned: CompositionResolution,
    pub actual: BootDiffResolution,
}

/// Diff the pre-boot inventory against mounted rows. Allocation is linear in
/// the composed row count and retained only as boot diagnostic metadata.
pub fn boot_diff(
    inventory: &[CompositionInventoryRow],
    activations: &[dsh_vendor_loader::units::u101b::ActivationRecord],
) -> Vec<BootDiffRow> {
    inventory
        .iter()
        .map(|row| {
            let actual = match activations
                .iter()
                .find(|activation| activation.id == row.id)
            {
                None => BootDiffResolution::Inactive,
                Some(activation) => match activation.kind {
                    dsh_vendor_loader::units::u101b::ActivationKind::Native => {
                        BootDiffResolution::NativeFactory
                    }
                    dsh_vendor_loader::units::u101b::ActivationKind::Group => {
                        BootDiffResolution::DeclarativeGroup
                    }
                    dsh_vendor_loader::units::u101b::ActivationKind::Legacy { .. } => {
                        if row.resolution == CompositionResolution::AdmittedLegacy {
                            BootDiffResolution::IntentionalLegacy
                        } else {
                            BootDiffResolution::UnexpectedLegacy
                        }
                    }
                },
            };
            BootDiffRow {
                id: row.id.clone(),
                name: row.name.clone(),
                planned: row.resolution,
                actual,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_vendor_loader::units::u101b::{ActivationKind, ActivationRecord};

    #[test]
    fn native_rows_are_not_legacy_admissions() {
        for name in [
            "@deepseek-ai/dsh-llm",
            "@deepseek-ai/dsh-web-app/startup",
            "@deepseek-ai/dsh-sdk-app",
            "@deepseek-ai/dsh-acp-app",
            "@deepseek-ai/dsh-session-persistence-jsonl",
            "@deepseek-ai/dsh-tool-cordis",
            "@deepseek-ai/dsh-agent",
            "@deepseek-ai/dsh-agent-loop",
            "@deepseek-ai/dsh-progress-updates",
        ] {
            assert!(legacy_admission(name).is_none(), "{name}");
        }
    }

    /// The default wiring (ports unbound) must leave every admitted row to the
    /// legacy resolver. If one of them also binds here, the admission is dead
    /// weight and the row's legacy path is no longer exercised.
    #[test]
    fn default_wiring_never_binds_an_admitted_row() {
        let mut registry = Registry::default();
        super::super::register_builtin_factories_without_ports(&mut registry);
        for admission in EXPLICIT_LEGACY_ADMISSIONS {
            assert!(
                !registry.has_native(admission.name),
                "{} is both native and legacy-admitted",
                admission.name
            );
        }
        for name in [
            "@deepseek-ai/dsh-plugin-manager",
            "@deepseek-ai/dsh-plugin-manager/tools",
        ] {
            assert!(legacy_admission(name).is_none(), "{name}");
        }
    }

    /// Binding the opt-in port batches may only shadow an admission with a row
    /// from those batches. Any other overlap would mean a factory outside
    /// `port::register_all` duplicates a compatibility admission.
    #[test]
    fn only_opt_in_port_rows_may_shadow_an_admission() {
        let mut registry = Registry::default();
        super::super::register_builtin_factories(&mut registry);
        let ported = super::super::port::batch_rows();
        for admission in EXPLICIT_LEGACY_ADMISSIONS {
            if registry.has_native(admission.name) {
                assert!(
                    ported.contains(&admission.name),
                    "{} is natively bound outside the port batches yet legacy-admitted",
                    admission.name
                );
            }
        }
    }

    /// Every first-party row a shipped profile composes must resolve in the
    /// default wiring. These rows are the *providers* the presets wait for
    /// (`fs`, `workingDirectory`, `skills`, `web`, `userQuestions`): when one
    /// fails closed its service never exists and every preset reports
    /// "Agent preset <id> is unavailable".
    #[test]
    fn shipped_profile_rows_resolve_in_the_default_wiring() {
        use crate::units::u093a::{ComposeProfile, Platform, compose_profile};

        // Rows the embedding Host binds itself, outside this crate's
        // composition root: `@deepseek-ai/dsh-plugin-manager` and its `/tools`
        // row in `apps/dsh/src/runtime_boot.rs::register_native_factories` and
        // in `apps/web/src/bin/dsh-web.rs`, and the Agent preset registry that
        // `register_presets` installs with its mounter once the profile exists.
        const HOST_BOUND: [&str; 3] = [
            "@deepseek-ai/dsh-plugin-manager",
            "@deepseek-ai/dsh-plugin-manager/tools",
            "@deepseek-ai/dsh-agent-preset-registry",
        ];

        fn unresolved(
            values: &[dsh_prelude::serde_json::Value],
            registry: &Registry,
            missing: &mut Vec<String>,
        ) {
            for value in values {
                let Some(name) = value["name"].as_str() else {
                    continue;
                };
                if value["group"].as_bool() == Some(true) {
                    if let Some(children) = value["config"].as_array() {
                        unresolved(children, registry, missing);
                    }
                    continue;
                }
                if name.starts_with("@deepseek-ai/")
                    && !registry.has_native(name)
                    && legacy_admission(name).is_none()
                    && !HOST_BOUND.contains(&name)
                {
                    missing.push(name.to_owned());
                }
            }
        }

        for profile in ["web", "headless", "sdk", "sdk-minimal", "acp"] {
            let home = std::env::temp_dir().join(format!(
                "dsh-inventory-{}-{}",
                profile,
                std::process::id()
            ));
            let composition = compose_profile(ComposeProfile {
                name: profile,
                home: &home,
                install_directory: &home,
                cwd: &home,
                overlays: &[],
                default_only: false,
                platform: Platform::current(),
                admission: None,
            })
            .expect("compose shipped profile");
            let mut registry = Registry::default();
            super::super::register_builtin_factories_without_ports(&mut registry);
            let mut missing = Vec::new();
            unresolved(&composition.tree.entries, &registry, &mut missing);
            std::fs::remove_dir_all(&home).ok();
            assert!(
                missing.is_empty(),
                "{profile}: rows with neither a native factory nor a legacy admission: {missing:?}"
            );
        }
    }

    /// Every row a shipped preset composes must resolve in the default wiring,
    /// which is what a fresh desktop or Web launch uses. A first-party row with
    /// neither a native factory nor an admission fails closed, so its services
    /// never exist and `session/create` reports the preset as unavailable
    /// instead of loading it.
    #[test]
    fn shipped_preset_rows_resolve_in_the_default_wiring() {
        use dsh_cordis::js_bridge::parse_entry_yaml;
        use dsh_prelude::serde_json::Value;

        // Shipped preset documents. A preset the package adds later (the
        // oracle's creator mode, for example) must join this table so its rows
        // are covered too.
        const PRESETS: [(&str, &str); 3] = [
            (
                "standard",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../../packages/bundle/web-app/presets/standard.patch.yml"
                )),
            ),
            (
                "ptc",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../../packages/bundle/web-app/presets/ptc.patch.yml"
                )),
            ),
            (
                "minimal",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../../packages/bundle/web-app/presets/minimal.patch.yml"
                )),
            ),
        ];
        // Rows the embedding Host binds in `apps/dsh/src/runtime_boot.rs`
        // (`register_native_factories`), outside this crate's composition root.
        const HOST_BOUND: [&str; 2] = [
            "@deepseek-ai/dsh-plugin-manager",
            "@deepseek-ai/dsh-plugin-manager/tools",
        ];

        fn collect(value: &Value, rows: &mut Vec<String>) {
            match value {
                Value::Array(items) => items.iter().for_each(|item| collect(item, rows)),
                Value::Object(object) => {
                    let disabled = object.get("disabled").is_some_and(|value| value == &Value::Bool(true));
                    if let Some(name) = object.get("name").and_then(Value::as_str)
                        && object.contains_key("id")
                        && !disabled
                        && name.starts_with("@deepseek-ai/")
                    {
                        rows.push(name.to_owned());
                    }
                    object.values().for_each(|child| collect(child, rows));
                }
                _ => {}
            }
        }

        let mut registry = Registry::default();
        super::super::register_builtin_factories_without_ports(&mut registry);
        for (preset, document) in PRESETS {
            let parsed = parse_entry_yaml(document)
                .unwrap_or_else(|error| panic!("{preset}: {error}"))
                .unwrap_or_else(|| panic!("{preset}: patch document is empty"));
            let mut rows = Vec::new();
            collect(&parsed, &mut rows);
            assert!(!rows.is_empty(), "{preset}: no rows in its patch document");
            for name in rows {
                assert!(
                    registry.has_native(&name)
                        || legacy_admission(&name).is_some()
                        || HOST_BOUND.contains(&name.as_str()),
                    "{preset}: {name} has neither a native factory nor a legacy admission"
                );
            }
        }
    }

    #[test]
    fn legacy_inventory_is_exact_and_explicit() {
        let admitted = legacy_admission("@deepseek-ai/dsh-acp").expect("admission");
        assert!(admitted.reason.contains("compatibility admission"));
        assert!(legacy_admission("@deepseek-ai/dsh-not-a-product-row").is_none());
        // Third-party presets (StudyMate's learning mode) compose the ralph tool.
        assert!(legacy_admission("@deepseek-ai/dsh-tool-ralph").is_some());
    }

    #[test]
    fn boot_diff_marks_native_intentional_and_unexpected_resolution() {
        let inventory = vec![
            CompositionInventoryRow {
                id: "native".into(),
                name: "native-package".into(),
                resolution: CompositionResolution::NativeFactory,
                admission_reason: None,
            },
            CompositionInventoryRow {
                id: "legacy".into(),
                name: "@deepseek-ai/dsh-acp".into(),
                resolution: CompositionResolution::AdmittedLegacy,
                admission_reason: Some("admitted"),
            },
            CompositionInventoryRow {
                id: "unexpected".into(),
                name: "@deepseek-ai/dsh-unexpected".into(),
                resolution: CompositionResolution::UnadmittedLegacy,
                admission_reason: None,
            },
        ];
        let activations = vec![
            ActivationRecord {
                id: "native".into(),
                name: "native-package".into(),
                kind: ActivationKind::Native,
            },
            ActivationRecord {
                id: "legacy".into(),
                name: "@deepseek-ai/dsh-acp".into(),
                kind: ActivationKind::Legacy {
                    specifier: "acp.js".into(),
                    base_url: None,
                },
            },
            ActivationRecord {
                id: "unexpected".into(),
                name: "@deepseek-ai/dsh-unexpected".into(),
                kind: ActivationKind::Legacy {
                    specifier: "unexpected.js".into(),
                    base_url: None,
                },
            },
        ];
        let diff = boot_diff(&inventory, &activations);
        assert_eq!(
            diff.iter().map(|row| row.actual).collect::<Vec<_>>(),
            vec![
                BootDiffResolution::NativeFactory,
                BootDiffResolution::IntentionalLegacy,
                BootDiffResolution::UnexpectedLegacy,
            ]
        );
    }
}
