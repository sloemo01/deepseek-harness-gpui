//! Migration unit `u099c`: browser-surface bundle startup and runtime policy.

pub mod public_url;
pub mod runtime;
pub mod startup;

pub use public_url::{PublicUrl, parse_config_public_url, parse_public_url};
pub use runtime::{
    DSH_WEB_URL, DSH_WEB_URL_DESCRIPTION, PLUGIN_NAME as WEB_APP_PLUGIN_NAME, StartupAnnouncement,
    WebAppConfig, WebEntryUrl, WebRuntimeVariableRegistration, WebServerFacts, advertised_url,
    bind_url_host, browser_entry, browser_handoff_warning, is_loopback_host, launched_through_ssh,
    opening_browser_line, plan_startup_announcement, printed_entry_lines,
    runtime_variable_registration, should_handoff_browser, validate_web_mount,
};
pub use startup::{
    PLUGIN_NAME as WEB_STARTUP_PLUGIN_NAME, Tls, TlsConfig, WEB_STARTUP_SERVICE, WebStartup,
    WebStartupError, WebStartupValues, is_wildcard_host, parse_web_args, register_web_startup,
    startup_values, web_help,
};

pub const NAME: &str = "@deepseek-ai/dsh-web-app";

pub const PATCHES: &[(&str, &str)] = &[
    (
        "cordis.patch.yml",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/oracle/cordis.patch.yml"
        )),
    ),
    (
        "cua.patch.yml",
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/oracle/cua.patch.yml")),
    ),
    (
        "presets/standard.patch.yml",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/oracle/presets/standard.patch.yml"
        )),
    ),
    (
        "presets/chat.patch.yml",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/oracle/presets/chat.patch.yml"
        )),
    ),
    (
        "presets/ptc.patch.yml",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/oracle/presets/ptc.patch.yml"
        )),
    ),
    (
        "presets/minimal.patch.yml",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/oracle/presets/minimal.patch.yml"
        )),
    ),
    (
        "presets/cordis.patch.yml",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/oracle/presets/cordis.patch.yml"
        )),
    ),
];

#[cfg(test)]
mod tests {
    use super::PATCHES;

    /// rc.4 offers `apply_patch` wherever it offers `edit`: its presets leave
    /// `tool-fs` to that default, and only the minimal one turns `edit` off.
    #[test]
    fn presets_leave_apply_patch_beside_edit() {
        for (name, text) in PATCHES {
            assert!(!text.contains("applyPatch"), "{name}");
            assert_eq!(text.contains("edit: false"), *name == "presets/minimal.patch.yml", "{name}");
        }
    }
}
