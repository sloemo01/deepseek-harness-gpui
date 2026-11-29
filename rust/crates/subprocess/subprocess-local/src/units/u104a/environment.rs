//! Canonical child-environment scrubbing shared by local spawners.

use std::collections::BTreeMap;
use std::ffi::OsString;

pub const DSH_ENV_PREFIX: &str = "DSH_";

/// Whether a name is credential-shaped (`KEY`, `PASSWORD`, `SECRET`, or
/// `TOKEN`, Unicode case-insensitive). Deliberately supplied explicit entries
/// merge after this scrub and therefore survive.
pub fn sensitive_env_name(key: &str) -> bool {
    dsh_subprocess_subprocess::units::u111c::sensitive_env_name(key)
}

/// Scrub one ambient environment: credential-shaped names and every `DSH_*`
/// name are removed case-insensitively. `PATH`, `HOME`, locale, and proxy
/// variables survive.
pub fn scrub_env(parent: impl IntoIterator<Item = (String, String)>) -> BTreeMap<String, String> {
    parent
        .into_iter()
        .filter(|(key, _)| {
            !sensitive_env_name(key) && !key.to_uppercase().starts_with(DSH_ENV_PREFIX)
        })
        .collect()
}

/// The current process's canonical child base environment, including the
/// active proxy overlay owned by the subprocess crate.
pub fn scrubbed_parent_env() -> BTreeMap<String, String> {
    dsh_subprocess_subprocess::units::u111c::scrubbed_parent_env()
        .into_iter()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

/// Merge explicit target environment entries over the scrubbed parent. On
/// Windows environment names are case-insensitive, so an explicit entry first
/// removes every inherited spelling of that name; POSIX preserves exact names.
pub fn child_env(
    extra: impl IntoIterator<Item = (String, String)>,
    _windows: bool,
) -> BTreeMap<String, String> {
    // Delegate the ambient scrub, proxy overlay, and platform key folding to
    // the canonical subprocess implementation; this adapter only narrows the
    // migration crate's stringly terminal boundary.
    let merged = dsh_subprocess_subprocess::units::u111c::merge_child_env(
        scrubbed_parent_env()
            .into_iter()
            .map(|(key, value)| (OsString::from(key), OsString::from(value)))
            .collect(),
        extra
            .into_iter()
            .map(|(key, value)| (OsString::from(key), Some(OsString::from(value)))),
    );
    merged
        .into_iter()
        .map(|(key, value)| {
            (
                key.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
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
}
