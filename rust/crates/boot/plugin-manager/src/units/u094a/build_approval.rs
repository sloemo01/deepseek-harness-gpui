//! pnpm `allowBuilds` policy extraction and approval edits.

use dsh_prelude::yaml_rust2::scanner::{Scanner, Token, TokenType};
use regex::Regex;
use std::fs;
use std::path::Path;

/// What pnpm itself writes for a build script nobody decided on.
pub const UNDECIDED_BUILD: &str = "set this to true or false";
/// What this app wrote for one before.
const FORMER_UNDECIDED_BUILD: &str = "ignored-builds";

/// Whether a git dependency key carries credentials in its URL.
pub fn carries_credential(name: &str) -> bool {
    Regex::new(r"(?i)(?:git\+)?https?://[^/\s]+@")
        .unwrap()
        .is_match(name)
}

/// Read exact keys pnpm reported as ignored build scripts or refused git prepares.
pub fn blocked_build_names(output: &str) -> Vec<String> {
    let ignored = Regex::new(r"Ignored build scripts: ([^\n]+)")
        .unwrap()
        .captures(output)
        .and_then(|captures| captures.get(1).map(|m| m.as_str().to_owned()))
        .unwrap_or_default();
    // The key pnpm suggests; one for a subdirectory can hold spaces.
    let git = Regex::new(r"(?m)ERR_PNPM_GIT_DEP_PREPARE_NOT_ALLOWED(?s:.*?)^allowBuilds:\r?\n[ \t]+([^\r\n]+?): true\r?$")
        .unwrap()
        .captures(output)
        .and_then(|captures| captures.get(1).map(|m| m.as_str().to_owned()));
    ignored
        .split(',')
        .map(str::trim)
        .chain(git.as_deref().into_iter())
        .filter(|name| !name.is_empty() && !name.contains(['*', '?']) && !carries_credential(name))
        .map(str::to_owned)
        .collect()
}

/// Split one `allowBuilds` line into its key and value. A quoted key may
/// itself contain `:` (`"pkg@file:../x"`, `"github:owner/repo"`), so the
/// separator is the first `:` after the closing quote, or for a plain key the
/// first `:` followed by whitespace or the end of the line.
fn split_entry(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let (key, rest) = match line.chars().next()? {
        quote @ ('"' | '\'') => {
            let mut end = None;
            let mut escaped = false;
            for (index, character) in line.char_indices().skip(1) {
                if escaped {
                    escaped = false;
                } else if character == '\\' && quote == '"' {
                    escaped = true;
                } else if character == quote {
                    end = Some(index);
                    break;
                }
            }
            let end = end?;
            let key = if quote == '"' {
                serde_json::from_str::<String>(&line[..=end])
                    .unwrap_or_else(|_| line[1..end].to_owned())
            } else {
                line[1..end].to_owned()
            };
            (key, line[end + 1..].trim_start())
        }
        _ => {
            let bytes = line.as_bytes();
            let at = (0..bytes.len()).find(|&i| {
                bytes[i] == b':' && bytes.get(i + 1).is_none_or(|b| b.is_ascii_whitespace())
            })?;
            (line[..at].to_owned(), &line[at..])
        }
    };
    let value = rest.strip_prefix(':')?.trim().to_owned();
    Some((key, value))
}

fn policy_path(dir: &Path) -> std::path::PathBuf {
    dir.join("pnpm-workspace.yaml")
}

fn pending_entries(entries: &[(String, String)]) -> Vec<String> {
    entries.iter().filter(|(key, value)| {
        !key.is_empty() && !key.contains(['*', '?'])
            && [UNDECIDED_BUILD, FORMER_UNDECIDED_BUILD].contains(&value.trim_matches(['\'', '"']))
    }).map(|(key, _)| key.clone()).collect()
}

fn read_policy(dir: &Path) -> Result<Option<String>, String> {
    let text = match fs::read_to_string(policy_path(dir)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    // References elsewhere in the document can affect the policy through YAML merges.
    let mut tokens = Scanner::new(text.chars());
    if tokens.by_ref().any(|Token(_, token)| matches!(token, TokenType::Anchor(_) | TokenType::Alias(_))) {
        return Err("allowBuilds must not contain YAML anchors or aliases".into());
    }
    if let Some(error) = tokens.get_error() {
        return Err(error.to_string());
    }
    Ok(Some(text))
}

pub fn read_pending_builds(dir: &Path) -> Result<Vec<String>, String> {
    Ok(pending_entries(&current_entries(read_policy(dir)?.as_deref().unwrap_or_default())))
}

fn policy_block(text: &str) -> Option<std::ops::Range<usize>> {
    let start = text.match_indices("allowBuilds:").find_map(|(start, _)| {
        (start == 0 || text.as_bytes()[start - 1] == b'\n').then_some(start)
    })?;
    let mut lines = text[start..].split_inclusive('\n');
    let mut end = start + lines.next().map_or(0, str::len);
    for line in lines {
        let trimmed = line.trim();
        if !line.starts_with([' ', '\t']) && !trimmed.is_empty() && !trimmed.starts_with('#') {
            break;
        }
        end += line.len();
    }
    Some(start..end)
}

fn write_policy(dir: &Path, original: Option<String>, entries: &[(String, String)]) -> Result<(), String> {
    let mut text = original.unwrap_or_else(|| {
        "packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n".into()
    });
    if let Some(block) = policy_block(&text) {
        let comments: String = text[block.clone()].split_inclusive('\n').skip(1)
            .filter(|line| line.trim().starts_with('#')).collect();
        text.replace_range(block, &comments);
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    if !entries.is_empty() {
        text.push_str("allowBuilds:\n");
        for (key, value) in entries {
            text.push_str(&format!(
                "  {}: {}\n",
                serde_json::to_string(key).unwrap_or_else(|_| format!("'{key}'")),
                value
            ));
        }
    }
    let path = policy_path(dir);
    let temp = path.with_extension("tmp");
    fs::write(&temp, text).map_err(|e| e.to_string())?;
    fs::rename(temp, path).map_err(|e| e.to_string())
}

fn current_entries(text: &str) -> Vec<(String, String)> {
    policy_block(text).map_or_else(Vec::new, |block| text[block].lines().skip(1).filter_map(split_entry).collect())
}

/// Record blocked build names and return every exact key awaiting a decision.
pub fn record_pending_builds(dir: &Path, output: &str) -> Result<Vec<String>, String> {
    let original = read_policy(dir)?;
    let text = original.as_deref().unwrap_or_default();
    let mut entries = current_entries(text);
    let known: Vec<String> = entries.iter().map(|(key, _)| key.clone()).collect();
    let mut pending = pending_entries(&entries);
    let mut added = false;
    for name in blocked_build_names(output) {
        if !known.contains(&name) {
            entries.push((name.clone(), format!("'{UNDECIDED_BUILD}'")));
            pending.push(name);
            added = true;
        }
    }
    // A run that blocked nothing leaves the profile files exactly as they were.
    if added {
        write_policy(dir, original, &entries)?;
    }
    Ok(pending)
}

/// Persist approval for names that are still pending; no partial approvals are written.
pub fn approve_builds(dir: &Path, names: &[String]) -> Result<(), String> {
    let original = read_policy(dir)?;
    let text = original.as_deref().unwrap_or_default();
    let mut entries = current_entries(text);
    let pending = pending_entries(&entries);
    if names.iter().any(|name| !pending.contains(name)) {
        return Err("stale-approval".into());
    }
    if names.is_empty() {
        return Ok(());
    }
    for (key, value) in &mut entries {
        if names.contains(key) {
            *value = "true".into();
        }
    }
    write_policy(dir, original, &entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approves_builds_with_ampersands_in_comments_and_quoted_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = policy_path(dir.path());
        let key = "package@git+file:///repo#commit&path:plugin folder";
        fs::write(
            &path,
            format!("# allowBuilds: builds & tests\nallowBuilds:\n  \"{key}\": '{UNDECIDED_BUILD}'\n"),
        )
        .unwrap();
        approve_builds(dir.path(), &[key.into()]).unwrap();
        let text = fs::read_to_string(path).unwrap();
        assert!(text.starts_with("# allowBuilds: builds & tests\n"));
        assert!(text.contains(&format!("\"{key}\": true")));
    }

    #[test]
    fn comments_cannot_be_reported_or_written_as_build_decisions() {
        let dir = tempfile::tempdir().unwrap();
        let path = policy_path(dir.path());
        let old = format!("allowBuilds:\n  # note: '{UNDECIDED_BUILD}'\n# other comment: keep\n  existing: '{UNDECIDED_BUILD}'\n");
        fs::write(&path, &old).unwrap();
        assert_eq!(read_pending_builds(dir.path()).unwrap(), ["existing"]);
        assert!(approve_builds(dir.path(), &["# note".into()]).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), old);
        approve_builds(dir.path(), &["existing".into()]).unwrap();
        let text = fs::read_to_string(path).unwrap();
        assert!(text.contains(&format!("  # note: '{UNDECIDED_BUILD}'\n# other comment: keep\n")));
        assert_eq!(current_entries(&text), vec![("existing".to_owned(), "true".to_owned())]);
    }

    #[test]
    fn does_not_rewrite_build_policies_that_use_yaml_references() {
        let dir = tempfile::tempdir().unwrap();
        let path = policy_path(dir.path());
        let original = format!("defaults: &shared\n  existing: true\nallowBuilds:\n  <<: *shared\n  other: '{UNDECIDED_BUILD}'\n");
        fs::write(&path, &original).unwrap();
        assert!(approve_builds(dir.path(), &["other".into()]).is_err());
        assert!(record_pending_builds(dir.path(), "Ignored build scripts: script").is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), original);
    }

    #[test]
    fn keys_containing_colons_round_trip_through_the_policy_file() {
        let dir = tempfile::tempdir().unwrap();
        let output =
            "Ignored build scripts: scr-demo@file:../pk/x.tgz, github:owner/repo, esbuild.";
        let first = record_pending_builds(dir.path(), output).unwrap();
        let again = record_pending_builds(dir.path(), "").unwrap();
        assert_eq!(first, again);
        assert!(
            first.contains(&"scr-demo@file:../pk/x.tgz".to_owned()),
            "{first:?}"
        );
        assert!(first.contains(&"github:owner/repo".to_owned()), "{first:?}");
        approve_builds(dir.path(), &["github:owner/repo".to_owned()]).unwrap();
        let text = std::fs::read_to_string(dir.path().join("pnpm-workspace.yaml")).unwrap();
        assert!(text.contains("\"github:owner/repo\": true"), "{text}");
        assert!(
            text.contains("\"scr-demo@file:../pk/x.tgz\": 'set this to true or false'"),
            "{text}"
        );
    }

    #[test]
    fn a_policy_between_other_settings_leaves_them_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pnpm-workspace.yaml");
        let before = "packages:\n  - .\nallowBuilds:\n  esbuild: true\n  sharp: set this to true or false\nnodeLinker: hoisted\nautoInstallPeers: false\n";
        fs::write(&path, before).unwrap();
        assert_eq!(record_pending_builds(dir.path(), "nothing blocked").unwrap(), ["sharp"]);
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        record_pending_builds(dir.path(), "Ignored build scripts: other").unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("nodeLinker: hoisted\nautoInstallPeers: false\n"), "{text}");
        assert!(text.contains("\"esbuild\": true"), "{text}");
        assert_eq!(read_pending_builds(dir.path()).unwrap(), ["sharp", "other"]);
    }

    #[test]
    fn the_key_pnpm_suggests_for_a_git_package_is_recorded() {
        for (key, end) in [
            ("@scope/chat@git+https://example.com/chat.git#244b67419a80", "\n"),
            ("@scope/chat@git+https://example.com/chat.git#244b67419a80", "\r\n"),
            ("@scope/chat@git+file:///repo#244b67419a80&path:plugin folder", "\n"),
        ] {
            let output = [
                "[ERR_PNPM_GIT_DEP_PREPARE_NOT_ALLOWED] Failed to prepare git-hosted package",
                "",
                "Add the package to \"allowBuilds\". For example:",
                "allowBuilds:",
                &format!("  {key}: true"),
                "",
            ]
            .join(end);
            assert_eq!(blocked_build_names(&output), [key]);
        }
    }

    #[test]
    fn extracts_blocked_names_without_wildcards_or_credentials() {
        let names = blocked_build_names(
            "Ignored build scripts: esbuild, @x/y*, git+https://user@host/repo",
        );
        assert_eq!(names, ["esbuild"]);
    }
}
