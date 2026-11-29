//! Canonical child-environment scrubbing shared by local spawners.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};

use dsh_subprocess_subprocess::units::u111c::{
    SubprocessTerminalEnvironment, SubprocessTerminalPlatform,
    account_login_shell as canonical_account_login_shell, merge_child_env,
    scrubbed_parent_env as canonical_scrubbed_parent_env,
};

pub const DSH_ENV_PREFIX: &str = "DSH_";

/// Whether a name is credential-shaped (`KEY`, `PASSWORD`, `SECRET`, or
/// `TOKEN`, ASCII case-insensitive). Deliberately supplied explicit entries
/// merge after this scrub and therefore survive.
pub fn sensitive_env_name(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    ["KEY", "PASSWORD", "SECRET", "TOKEN"]
        .iter()
        .any(|needle| upper.contains(needle))
}

/// Scrub one ambient environment: credential-shaped names and every `DSH_*`
/// name are removed case-insensitively. `PATH`, `HOME`, locale, and proxy
/// variables survive.
pub fn scrub_env(parent: impl IntoIterator<Item = (String, String)>) -> BTreeMap<String, String> {
    parent
        .into_iter()
        .filter(|(key, _)| {
            !sensitive_env_name(key) && !key.to_ascii_uppercase().starts_with(DSH_ENV_PREFIX)
        })
        .collect()
}

/// The current process's canonical child base environment.
pub fn scrubbed_parent_env() -> BTreeMap<String, String> {
    scrub_env(std::env::vars())
}

/// Merge explicit target environment entries over the scrubbed parent. On
/// Windows environment names are case-insensitive, so an explicit entry first
/// removes every inherited spelling of that name; POSIX preserves exact names.
pub fn child_env(
    extra: impl IntoIterator<Item = (String, String)>,
    windows: bool,
) -> BTreeMap<String, String> {
    let mut env = scrubbed_parent_env();
    for (key, value) in extra {
        if windows {
            let normalized = key.to_ascii_uppercase();
            env.retain(|inherited, _| inherited.to_ascii_uppercase() != normalized);
        }
        env.insert(key, value);
    }
    env
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.is_empty())
}

/// Apply the oracle's shell-selection facts exactly: POSIX uses a non-empty
/// `SHELL`, then the non-empty login-shell record; Windows uses only a
/// non-empty `ComSpec`.
pub fn terminal_environment_selection(
    platform: SubprocessTerminalPlatform,
    environment_shell: Option<&str>,
    login_shell: Option<&str>,
) -> SubprocessTerminalEnvironment {
    let default_shell = match platform {
        SubprocessTerminalPlatform::Posix => {
            non_empty(environment_shell).or_else(|| non_empty(login_shell))
        }
        SubprocessTerminalPlatform::Windows => non_empty(environment_shell),
    }
    .map(str::to_owned);
    SubprocessTerminalEnvironment {
        platform,
        default_shell,
    }
}

/// Read the account shell through the same passwd record exposed by Node's
/// `os.userInfo().shell` on POSIX.
pub fn account_login_shell() -> Option<String> {
    canonical_account_login_shell()
}

/// Shell-selection facts of this local execution environment.
pub fn local_terminal_environment() -> SubprocessTerminalEnvironment {
    #[cfg(windows)]
    {
        let comspec = std::env::var("ComSpec").ok();
        terminal_environment_selection(
            SubprocessTerminalPlatform::Windows,
            comspec.as_deref(),
            None,
        )
    }
    #[cfg(not(windows))]
    {
        let shell = std::env::var("SHELL").ok();
        let login_shell = account_login_shell();
        terminal_environment_selection(
            SubprocessTerminalPlatform::Posix,
            shell.as_deref(),
            login_shell.as_deref(),
        )
    }
}

/// Build the complete target environment for a local terminal: the canonical
/// credential/`DSH_*`-scrubbed parent base with explicit terminal entries
/// layered after it, matching `childEnv` plus `targetEnvironment` in the oracle.
pub fn terminal_child_environment(
    explicit: impl IntoIterator<Item = (String, String)>,
) -> BTreeMap<OsString, OsString> {
    merge_child_env(
        canonical_scrubbed_parent_env(),
        explicit
            .into_iter()
            .map(|(key, value)| (OsString::from(key), Some(OsString::from(value)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_matches_credentials_and_dsh_case_insensitively() {
        let env = scrub_env([
            ("PATH".into(), "/bin".into()),
            ("DEEPSEEK_API_KEY".into(), "secret".into()),
            ("my_token".into(), "secret".into()),
            ("dsh_home".into(), "x".into()),
            ("NORMAL".into(), "yes".into()),
        ]);
        assert_eq!(
            env.into_iter().collect::<Vec<_>>(),
            vec![
                ("NORMAL".to_owned(), "yes".to_owned()),
                ("PATH".to_owned(), "/bin".to_owned()),
            ]
        );
    }

    #[test]
    fn posix_shell_selection_prefers_environment_then_login_shell() {
        for (environment, login, expected) in [
            (
                Some("/environment/shell"),
                Some("/account/shell"),
                Some("/environment/shell"),
            ),
            (None, Some("/account/shell"), Some("/account/shell")),
            (Some(""), Some("/account/shell"), Some("/account/shell")),
            (None, Some(""), None),
            (None, None, None),
        ] {
            let selected = terminal_environment_selection(
                SubprocessTerminalPlatform::Posix,
                environment,
                login,
            );
            assert_eq!(selected.platform, SubprocessTerminalPlatform::Posix);
            assert_eq!(selected.default_shell.as_deref(), expected);
        }
    }

    #[test]
    fn windows_shell_selection_uses_only_nonempty_comspec() {
        for (comspec, expected) in [
            (
                Some("C:\\Windows\\System32\\cmd.exe"),
                Some("C:\\Windows\\System32\\cmd.exe"),
            ),
            (Some(""), None),
            (None, None),
        ] {
            let selected = terminal_environment_selection(
                SubprocessTerminalPlatform::Windows,
                comspec,
                Some("/account/shell"),
            );
            assert_eq!(selected.platform, SubprocessTerminalPlatform::Windows);
            assert_eq!(selected.default_shell.as_deref(), expected);
        }
    }

    #[test]
    fn terminal_child_environment_scrubs_ambient_but_preserves_explicit_entries() {
        let env = terminal_child_environment([
            ("DSH_SESSION_ID".into(), "session-test".into()),
            ("EXPLICIT_TOKEN".into(), "deliberate".into()),
        ]);
        assert_eq!(
            env.get(OsStr::new("DSH_SESSION_ID"))
                .and_then(|value| value.to_str()),
            Some("session-test")
        );
        assert_eq!(
            env.get(OsStr::new("EXPLICIT_TOKEN"))
                .and_then(|value| value.to_str()),
            Some("deliberate")
        );
        assert!(!env.contains_key(OsStr::new("DEEPSEEK_API_KEY")));
        assert!(!env.contains_key(OsStr::new("NVIDIA_NIM_API_KEY")));
    }
}
