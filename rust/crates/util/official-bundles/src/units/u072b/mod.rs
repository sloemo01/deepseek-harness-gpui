//! Installation-owned official bundle lists, protected packages, ordering, and
//! offline on-demand discovery metadata.

use std::collections::{HashMap, HashSet};

use dsh_util_package_manifest::units::u079b::LocalizedText;

/// Installation-owned defaults used when a shipped profile is first opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileTemplate {
    /// Ordered bundle layer list.
    pub bundles: &'static [&'static str],
}

/// Offline discovery metadata; installation state and requested versions belong to the running host.
#[derive(Debug, Clone, PartialEq)]
pub struct OfficialBundleCatalogEntry {
    /// Exact npm package name accepted by the existing bundle installer.
    pub package_name: &'static str,
    /// Package-owned Host platform declaration, available before installation.
    pub platforms: Option<&'static [&'static str]>,
    /// Package-owned localized title, description, and self-contained icon.
    pub title: HashMap<&'static str, &'static str>,
    pub description: HashMap<&'static str, &'static str>,
    pub icon: &'static str,
}

/// The shipped profile templates auto-initialized on first use, by name.
pub fn profile_templates() -> HashMap<&'static str, ProfileTemplate> {
    HashMap::from([
        (
            "acp",
            ProfileTemplate {
                bundles: &["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-acp-app"],
            },
        ),
        (
            "web",
            ProfileTemplate {
                bundles: &["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"],
            },
        ),
        (
            "headless",
            ProfileTemplate {
                bundles: &["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-headless"],
            },
        ),
        (
            "sdk",
            ProfileTemplate {
                bundles: &["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-sdk-app"],
            },
        ),
        (
            "sdk-preset",
            ProfileTemplate {
                bundles: &[
                    "@deepseek-ai/dsh-base",
                    "@deepseek-ai/dsh-sdk-app",
                    "@deepseek-ai/dsh-sdk-preset",
                ],
            },
        ),
        (
            "sdk-minimal",
            ProfileTemplate {
                bundles: &["@deepseek-ai/dsh-sdk-minimal"],
            },
        ),
        (
            "cua-mcp",
            ProfileTemplate {
                bundles: &["@deepseek-ai/dsh-cua-mcp"],
            },
        ),
    ])
}

/// Installation-owned bundle tuples written by an earlier release.
pub const INSTALLATION_OWNED_PROFILE_TUPLES: &[(&str, &[&str])] = &[(
    "headless",
    &[
        "@deepseek-ai/dsh-base",
        "@deepseek-ai/dsh-web-app",
        "@deepseek-ai/dsh-headless",
    ],
)];

/// Bundles an earlier release shipped and the installation no longer carries.
pub const RETIRED_BUNDLES: &[&str] = &[
    "@deepseek-ai/dsh-experimental-schedule-bundle",
    "@deepseek-ai/dsh-experimental-agent-team-profile",
    "@deepseek-ai/dsh-personalized-recommendations",
];

/// The bundle list a `dsh plugin` init uses for a name with no shipped template.
pub const DEFAULT_PROFILE_BUNDLES: &[&str] = &["@deepseek-ai/dsh-base"];

/// Bundles shipped for a person to switch on.
pub const OPTIONAL_BUNDLES: &[&str] = &[
    "@deepseek-ai/dsh-cua-mcp",
    "@deepseek-ai/dsh-timeline",
    "@deepseek-ai/dsh-experimental-session-search",
    "@deepseek-ai/dsh-experimental-ralph-bundle",
    "@deepseek-ai/dsh-experimental-terminal-bundle",
    "@deepseek-ai/dsh-experimental-badge-skill-bundle",
    "@deepseek-ai/dsh-office-frame-forwarding-bundle",
    "@deepseek-ai/dsh-experimental-session-titles-bundle",
    "@deepseek-ai/dsh-experimental-voice-input-bundle",
    "@deepseek-ai/dsh-read-aloud-bundle",
    "@deepseek-ai/dsh-experimental-cot-translation-bundle",
    "@deepseek-ai/dsh-experimental-auto-review",
    "@deepseek-ai/dsh-experimental-inspector-profile",
    "@deepseek-ai/dsh-experimental-liveshare",
    "@deepseek-ai/dsh-experimental-plugin-market-bundle",
    "@deepseek-ai/dsh-experimental-tool-worktree",
    "@deepseek-ai/dsh-experimental-forge-bundle",
    "@deepseek-ai/dsh-deepseek-chat-import",
    "@deepseek-ai/dsh-session-auto-resume",
    "@deepseek-ai/dsh-client-ui-connectors",
];

/// Public DSH release members available through the ordinary on-demand bundle installer.
pub const ON_DEMAND_BUNDLES: &[&str] = &[
    "@deepseek-ai/dsh-subagent-claude-code",
    "@deepseek-ai/dsh-subagent-codex",
];

/// Plugin packages the plugin manager refuses to disable or remove.
pub const PROTECTED_PLUGINS: &[&str] = &[
    "@deepseek-ai/dsh-plugin-manager",
    "@deepseek-ai/cordis-plugin-loader",
    "@deepseek-ai/cordis-plugin-include",
    "@deepseek-ai/dsh-api-gateway",
    "@deepseek-ai/dsh-host-webserver",
    "@deepseek-ai/dsh-client-modules",
    "@deepseek-ai/dsh-client-ui-plugin-manager",
    "@deepseek-ai/dsh-host-plugin-inventory",
    "@deepseek-ai/dsh-typert-registry",
    "@deepseek-ai/dsh-api-remotes",
    "@deepseek-ai/dsh-api-remote-access",
    "@deepseek-ai/cordis-plugin-timer",
    "@deepseek-ai/dsh-client-connection",
    "@deepseek-ai/dsh-host-frontend-static",
    "@deepseek-ai/dsh-tools",
    "@deepseek-ai/dsh-hmr",
];

/// Built-in profile bundles and special-purpose bundles with no plugin manager page.
pub const HIDDEN_BUNDLES: &[&str] = &[
    "@deepseek-ai/dsh-base",
    "@deepseek-ai/dsh-web-app",
    "@deepseek-ai/dsh-desktop-host",
    "@deepseek-ai/dsh-headless",
    "@deepseek-ai/dsh-sdk-app",
    "@deepseek-ai/dsh-sdk-preset",
    "@deepseek-ai/dsh-acp-app",
    "@deepseek-ai/dsh-sdk-minimal",
    "@deepseek-ai/dsh-experimental-tool-worktree",
    "@deepseek-ai/dsh-cua-mcp",
    // Folders on another machine: switched on by hand in the profile.
    "@deepseek-ai/dsh-client-ui-exec-host",
];

/// Bundles the plugin manager lists only in the desktop application. Such a
/// bundle goes here and into [`OPTIONAL_BUNDLES`].
pub const DESKTOP_ONLY_BUNDLES: &[&str] = &[];

/// Optional bundles the plugin manager main and More lists rank first.
pub const EXTENSION_BUNDLES: &[&str] = &[
    "@deepseek-ai/dsh-experimental-voice-input-bundle",
    "@deepseek-ai/dsh-read-aloud-bundle",
    "@deepseek-ai/dsh-experimental-plugin-market-bundle",
    "@deepseek-ai/dsh-experimental-auto-review",
];

/// Optional bundles excluded from the main list until enabled; More ranks them last in this order.
pub const MORE_BUNDLES: &[&str] = &[
    "@deepseek-ai/dsh-experimental-inspector-profile",
    "@deepseek-ai/dsh-cua-bundle",
    "@deepseek-ai/dsh-timeline",
    "@deepseek-ai/dsh-experimental-terminal-bundle",
    "@deepseek-ai/dsh-experimental-cot-translation-bundle",
    "@deepseek-ai/dsh-experimental-session-search",
    "@deepseek-ai/dsh-experimental-session-titles-bundle",
    "@deepseek-ai/dsh-experimental-badge-skill-bundle",
    "@deepseek-ai/dsh-office-frame-forwarding-bundle",
    "@deepseek-ai/dsh-experimental-ralph-bundle",
    "@deepseek-ai/dsh-deepseek-chat-import",
    "@deepseek-ai/dsh-session-auto-resume",
    "@deepseek-ai/dsh-subagent-codex",
    "@deepseek-ai/dsh-subagent-claude-code",
];

/// Official bundles the plugin manager marks with the Experimental badge.
pub const EXPERIMENTAL_BUNDLES: &[&str] = &[
    "@deepseek-ai/dsh-cua-bundle",
    "@deepseek-ai/dsh-cua-mcp",
    "@deepseek-ai/dsh-timeline",
    "@deepseek-ai/dsh-experimental-terminal-bundle",
    "@deepseek-ai/dsh-experimental-voice-input-bundle",
    "@deepseek-ai/dsh-read-aloud-bundle",
    "@deepseek-ai/dsh-experimental-auto-review",
    "@deepseek-ai/dsh-experimental-inspector-profile",
    "@deepseek-ai/dsh-experimental-forge-bundle",
    "@deepseek-ai/dsh-experimental-tool-worktree",
    "@deepseek-ai/dsh-experimental-cot-translation-bundle",
    "@deepseek-ai/dsh-experimental-session-search",
    "@deepseek-ai/dsh-experimental-session-titles-bundle",
    "@deepseek-ai/dsh-experimental-badge-skill-bundle",
    "@deepseek-ai/dsh-office-frame-forwarding-bundle",
    "@deepseek-ai/dsh-experimental-ralph-bundle",
    "@deepseek-ai/dsh-experimental-plugin-market-bundle",
    "@deepseek-ai/dsh-experimental-liveshare",
    "@deepseek-ai/dsh-deepseek-chat-import",
    "@deepseek-ai/dsh-session-auto-resume",
    "@deepseek-ai/dsh-client-ui-connectors",
];

/// Whether the plugin manager has an entry for a bundle. A hidden bundle never
/// has one; a desktop-only bundle has one only in the desktop application; a
/// bundle that is not listed by default has one while it is on or installed.
pub fn listed_in_plugins(
    name: &str,
    official: bool,
    installed: bool,
    enabled: bool,
    failed: bool,
    listed_by_default: Option<bool>,
    desktop: bool,
) -> bool {
    if HIDDEN_BUNDLES.contains(&name) || (!desktop && DESKTOP_ONLY_BUNDLES.contains(&name)) {
        return false;
    }
    if listed_by_default == Some(false) && !enabled && !installed {
        return false;
    }
    official || installed || failed
}

pub fn protected_plugin_set() -> HashSet<&'static str> {
    PROTECTED_PLUGINS.iter().copied().collect()
}

pub fn hidden_bundle_set() -> HashSet<&'static str> {
    HIDDEN_BUNDLES.iter().copied().collect()
}

pub fn experimental_bundle_set() -> HashSet<&'static str> {
    EXPERIMENTAL_BUNDLES.iter().copied().collect()
}

const SUBAGENT_ICON: &str = "data:image/svg+xml;base64,PHN2ZyB3aWR0aD0iMzYiIGhlaWdodD0iMzYiIHZpZXdCb3g9IjAgMCAzNiAzNiIgZmlsbD0ibm9uZSIgeG1sbnM9Imh0dHA6Ly93d3cudzMub3JnLzIwMDAvc3ZnIj48cmVjdCB4PSIxNC45ODkzIiB5PSIxNS4xODc3IiB3aWR0aD0iMTIuMjM2NSIgaGVpZ2h0PSIxMi4yMzY1IiByeD0iMiIgZmlsbD0idXJsKCNkc2hfcGx1Z2luX2FydF9SMGEpIiBmaWxsLW9wYWNpdHk9IjAuOCI+PC9yZWN0PjxyZWN0IHg9IjguODcxMDkiIHk9IjkuMDY5NyIgd2lkdGg9IjEyLjIzNjUiIGhlaWdodD0iMTIuMjM2NSIgcng9IjIiIGZpbGw9InVybCgjZHNoX3BsdWdpbl9hcnRfUjBiKSIgZmlsbC1vcGFjaXR5PSIwLjgiPjwvcmVjdD48ZGVmcz48bGluZWFyR3JhZGllbnQgaWQ9ImRzaF9wbHVnaW5fYXJ0X1IwYSIgeDE9IjIxLjEwNzUiIHkxPSIxNS4xODc3IiB4Mj0iMjEuMTA3NSIgeTI9IjI3LjQyNDMiIGdyYWRpZW50VW5pdHM9InVzZXJTcGFjZU9uVXNlIj48c3RvcCBzdG9wLWNvbG9yPSIjNDVFN0E0Ij48L3N0b3A+PHN0b3Agb2Zmc2V0PSIxIiBzdG9wLWNvbG9yPSIjMDU5MDlEIj48L3N0b3A+PC9saW5lYXJHcmFkaWVudD48bGluZWFyR3JhZGllbnQgaWQ9ImRzaF9wbHVnaW5fYXJ0X1IwYiIgeDE9IjE0Ljk4OTQiIHkxPSI5LjA2OTciIHgyPSIxNC45ODk0IiB5Mj0iMjEuMzA2MyIgZ3JhZGllbnRVbml0cz0idXNlclNwYWNlT25Vc2UiPjxzdG9wIHN0b3AtY29sb3I9IiM2OUI5RkYiPjwvc3RvcD48c3RvcCBvZmZzZXQ9IjEiIHN0b3AtY29sb3I9IiMzMjRERTIiPjwvc3RvcD48L2xpbmVhckdyYWRpZW50PjwvZGVmcz48L3N2Zz4K";

/// Official on-demand entries, independent of installed packages and registry
/// availability. Locale maps mirror the oracle `catalog.generated.ts` offline
/// metadata verbatim across all eight shipped locales.
pub fn official_on_demand_catalog() -> Vec<OfficialBundleCatalogEntry> {
    vec![
        OfficialBundleCatalogEntry {
            package_name: "@deepseek-ai/dsh-subagent-claude-code",
            platforms: None,
            title: HashMap::from([
                ("de", "Claude Code-Subagent"),
                ("en", "Claude Code subagent"),
                ("es", "Subagente Claude Code"),
                ("fr", "Sous-agent Claude Code"),
                ("ja", "Claude Code サブエージェント"),
                ("pt", "Claude Code subagente"),
                ("ru", "Субагент Claude Code"),
                ("zh", "Claude Code 子智能体"),
            ]),
            description: HashMap::from([
                (
                    "de",
                    "Delegieren Sie eine Aufgabe an Claude Code, indem Sie dessen native Authentifizierung und Einstellungen verwenden.",
                ),
                (
                    "en",
                    "Delegate one task to Claude Code using its native authentication and settings.",
                ),
                (
                    "es",
                    "Delegue una tarea a Claude Code utilizando su autenticación y configuración nativas.",
                ),
                (
                    "fr",
                    "Déléguez une tâche à Claude Code à l’aide de son authentification et de ses paramètres natifs.",
                ),
                (
                    "ja",
                    "Claude Code のネイティブの認証と設定を使用して、単独のタスクを委派します。",
                ),
                (
                    "pt",
                    "Delegue uma tarefa a Claude Code usando sua autenticação e configurações nativas.",
                ),
                (
                    "ru",
                    "Делегируйте одну задачу Claude Code, используя его встроенную аутентификацию и настройки.",
                ),
                ("zh", "使用 Claude Code 原生认证和设置委派单个任务。"),
            ]),
            icon: SUBAGENT_ICON,
        },
        OfficialBundleCatalogEntry {
            package_name: "@deepseek-ai/dsh-subagent-codex",
            platforms: None,
            title: HashMap::from([
                ("de", "Codex-Subagent"),
                ("en", "Codex subagent"),
                ("es", "Subagente Codex"),
                ("fr", "Sous-agent Codex"),
                ("ja", "Codex サブエージェント"),
                ("pt", "Codex subagente"),
                ("ru", "Субагент Codex"),
                ("zh", "Codex 子智能体"),
            ]),
            description: HashMap::from([
                (
                    "de",
                    "Delegieren Sie eine Aufgabe an Codex, indem Sie dessen native Authentifizierung und Einstellungen verwenden.",
                ),
                (
                    "en",
                    "Delegate one task to Codex using its native authentication and settings.",
                ),
                (
                    "es",
                    "Delegue una tarea a Codex utilizando su autenticación y configuración nativas.",
                ),
                (
                    "fr",
                    "Déléguez une tâche à Codex à l’aide de son authentification et de ses paramètres natifs.",
                ),
                (
                    "ja",
                    "Codex のネイティブの認証と設定を使用して、単独のタスクを委派します。",
                ),
                (
                    "pt",
                    "Delegue uma tarefa a Codex usando sua autenticação e configurações nativas.",
                ),
                (
                    "ru",
                    "Делегируйте одну задачу Codex, используя его встроенную аутентификацию и настройки.",
                ),
                ("zh", "使用 Codex 原生认证和设置委派单个任务。"),
            ]),
            icon: SUBAGENT_ICON,
        },
    ]
}

/// Convert embedded catalog copy into the shared localized-text representation.
pub fn localized_text(map: &HashMap<&'static str, &'static str>) -> LocalizedText {
    LocalizedText::Translations(
        map.iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_lists_have_expected_membership_and_order() {
        assert_eq!(DEFAULT_PROFILE_BUNDLES, &["@deepseek-ai/dsh-base"]);
        assert!(RETIRED_BUNDLES.contains(&"@deepseek-ai/dsh-personalized-recommendations"));
        assert_eq!(
            EXTENSION_BUNDLES[0],
            "@deepseek-ai/dsh-experimental-voice-input-bundle"
        );
        assert!(protected_plugin_set().contains("@deepseek-ai/dsh-plugin-manager"));
        assert!(hidden_bundle_set().contains("@deepseek-ai/dsh-base"));
        assert!(experimental_bundle_set().contains("@deepseek-ai/dsh-timeline"));
        assert_eq!(
            profile_templates()["sdk-minimal"].bundles,
            &["@deepseek-ai/dsh-sdk-minimal"]
        );
    }

    #[test]
    fn a_hidden_or_unlisted_bundle_has_no_entry() {
        let listed = |name: &str, on: bool, by_default: Option<bool>| {
            listed_in_plugins(name, true, false, on, false, by_default, true)
        };
        for hidden in [
            "@deepseek-ai/dsh-desktop-host",
            "@deepseek-ai/dsh-sdk-preset",
            "@deepseek-ai/dsh-client-ui-exec-host",
        ] {
            assert!(!listed(hidden, true, None), "{hidden}");
        }
        assert!(listed("@deepseek-ai/dsh-timeline", false, None));
        assert!(!listed("@acme/later", false, Some(false)));
        assert!(listed("@acme/later", true, Some(false)));
        assert!(!listed_in_plugins("@acme/gone", false, false, false, false, None, true));
        assert!(listed_in_plugins("@acme/broken", false, false, false, true, None, false));
    }

    #[test]
    fn bundles_dsh_keeps_are_never_retired() {
        for kept in [
            "@deepseek-ai/dsh-experimental-ralph-bundle",
            "@deepseek-ai/dsh-deepseek-chat-import",
        ] {
            assert!(!RETIRED_BUNDLES.contains(&kept), "{kept}");
            assert!(OPTIONAL_BUNDLES.contains(&kept), "{kept}");
        }
        let templates = profile_templates();
        assert_eq!(templates["cua-mcp"].bundles, &["@deepseek-ai/dsh-cua-mcp"]);
        assert_eq!(templates["sdk-preset"].bundles.len(), 3);
    }

    #[test]
    fn the_office_preview_is_an_optional_experimental_bundle_listed_in_more() {
        let name = "@deepseek-ai/dsh-office-frame-forwarding-bundle";
        for list in [OPTIONAL_BUNDLES, MORE_BUNDLES, EXPERIMENTAL_BUNDLES] {
            assert!(list.contains(&name));
        }
        assert!(!hidden_bundle_set().contains(name));
    }

    #[test]
    fn catalog_contains_both_on_demand_agents() {
        let catalog = official_on_demand_catalog();
        assert_eq!(catalog.len(), 2);
        assert_eq!(
            catalog[0].package_name,
            "@deepseek-ai/dsh-subagent-claude-code"
        );
        assert!(catalog[0].icon.starts_with("data:image/svg+xml;base64,"));
        assert_eq!(
            localized_text(&catalog[0].title).resolve("zh"),
            Some("Claude Code 子智能体")
        );
    }
}
