//! Workspace file listing and search behind the `workspaceFiles` Remote
//! namespace, ported from `packages/api/workspace-files`.
//!
//! The Rust client already computes the oracle's `WorkspaceFileScope` shape on
//! the wire (`{sessionId, workspaceRoot}`), so these methods consume the
//! carried workspace root directly. Directory listings stay confined to the
//! workspace; searches run packaged ripgrep semantics through the system `rg`
//! binary with the oracle's exact argv, caps, and result ordering.

use std::path::{Path, PathBuf};
use std::time::Duration;

use dsh_api_gateway::units::u001::error::RemoteFailure;
use serde_json::{Value, json};

use crate::backend::{bad_request, failure_with_details};

/// Oracle `maxEntries` listing cap.
const MAX_LIST_ENTRIES: usize = 2000;
/// Oracle `search.maxResults` match cap.
const MAX_SEARCH_RESULTS: usize = 512;
/// Oracle `search.maxEntries` listed-file cap.
const MAX_SEARCH_ENTRIES: usize = 100000;
/// Oracle `search.timeoutMs` deadline.
const SEARCH_TIMEOUT: Duration = Duration::from_secs(30);

/// VCS metadata never contributes files or inferred directories.
const VCS_NAMES: &[&str] = &[".git", ".svn", ".hg", ".bzr", ".jj", ".sl"];

fn workspace_failure(code: &str, message: impl Into<String>, path: &str) -> RemoteFailure {
    failure_with_details(code, message, json!({ "path": path }))
}

/// Extract the wire scope's workspace root.
fn workspace_root_of(scope: &Value) -> Result<&str, RemoteFailure> {
    scope
        .get("workspaceRoot")
        .and_then(Value::as_str)
        .filter(|root| !root.is_empty())
        .ok_or_else(|| bad_request("workspaceFileScope.workspaceRoot must be a non-empty string"))
}

/// Canonicalize one absolute path, mapping absence to the oracle's
/// `workspace-file/not-found` rejection.
async fn canonicalize_existing(path: &Path, wire_path: &str) -> Result<PathBuf, RemoteFailure> {
    match tokio::fs::canonicalize(path).await {
        Ok(resolved) => Ok(resolved),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(workspace_failure(
            "workspace-file/not-found",
            format!("no entry at \"{wire_path}\""),
            wire_path,
        )),
        Err(error) => Err(workspace_failure(
            "workspace-file/not-found",
            format!("cannot resolve \"{wire_path}\": {error}"),
            wire_path,
        )),
    }
}

fn entry_kind(metadata: &std::fs::Metadata) -> &'static str {
    if metadata.is_dir() {
        "directory"
    } else if metadata.is_file() {
        "file"
    } else {
        "other"
    }
}

/// `/`-joined workspace-relative path of `target` under `root`; empty for the
/// root itself, mirroring the oracle's `workspacePathOf`.
fn workspace_relative_path(root: &Path, target: &Path) -> String {
    match target.strip_prefix(root) {
        Ok(relative) if relative.as_os_str().is_empty() => String::new(),
        Ok(relative) => relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => String::new(),
    }
}

/// `workspaceFiles/list`: direct children of one workspace-confined directory
/// in stable name order, cut to the oracle entry cap.
pub async fn workspace_files_list(scope: Value, path: String) -> Result<Value, RemoteFailure> {
    let root_wire = workspace_root_of(&scope)?.to_owned();
    let root = canonicalize_existing(Path::new(&root_wire), &root_wire).await?;
    let root_metadata = tokio::fs::metadata(&root).await.map_err(|error| {
        workspace_failure("workspace-file/not-found", error.to_string(), &root_wire)
    })?;
    if !root_metadata.is_dir() {
        return Err(failure_with_details(
            "workspace-file/not-directory",
            format!("\"{root_wire}\" is a {}", entry_kind(&root_metadata)),
            json!({ "path": root_wire, "kind": entry_kind(&root_metadata) }),
        ));
    }
    let uncanonical = if Path::new(&path).is_absolute() {
        PathBuf::from(&path)
    } else {
        root.join(&path)
    };
    // A symlinked final component lists through its destination, matching the
    // oracle; canonicalization performs that resolution before confinement.
    let target = canonicalize_existing(&uncanonical, &path).await?;
    if !target.starts_with(&root) {
        return Err(workspace_failure(
            "workspace-file/outside-workspace",
            format!("\"{path}\" resolves outside the workspace root"),
            &path,
        ));
    }
    let metadata = tokio::fs::metadata(&target)
        .await
        .map_err(|error| workspace_failure("workspace-file/not-found", error.to_string(), &path))?;
    if !metadata.is_dir() {
        return Err(failure_with_details(
            "workspace-file/not-directory",
            format!("\"{path}\" is a {}", entry_kind(&metadata)),
            json!({ "path": path, "kind": entry_kind(&metadata) }),
        ));
    }
    let mut entries = Vec::new();
    let mut read = tokio::fs::read_dir(&target)
        .await
        .map_err(|error| workspace_failure("workspace-file/not-found", error.to_string(), &path))?;
    while let Some(child) = read
        .next_entry()
        .await
        .map_err(|error| crate::backend::internal(error.to_string()))?
    {
        let name = child.file_name().to_string_lossy().into_owned();
        // A symlink reports the type of its destination, falling back to
        // `other` when the destination cannot be stat'ed.
        let (kind, size) = match tokio::fs::metadata(child.path()).await {
            Ok(metadata) => {
                let kind = entry_kind(&metadata);
                let size = metadata.is_file().then_some(metadata.len());
                (kind, size)
            }
            Err(_) => ("other", None),
        };
        let mut entry = serde_json::Map::new();
        entry.insert("name".into(), json!(name));
        entry.insert("type".into(), json!(kind));
        if let Some(size) = size {
            entry.insert("size".into(), json!(size));
        }
        entries.push(Value::Object(entry));
    }
    entries.sort_by(|a, b| {
        a.get("name")
            .and_then(Value::as_str)
            .cmp(&b.get("name").and_then(Value::as_str))
    });
    let truncated = entries.len() > MAX_LIST_ENTRIES;
    entries.truncate(MAX_LIST_ENTRIES);
    Ok(json!({
        "path": workspace_relative_path(&root, &target),
        "entries": entries,
        "truncated": truncated,
    }))
}

/// Quote one exclusion as a literal rg glob component, exactly as the oracle's
/// `exclusion` does: no metacharacter interpretation, root-anchored when the
/// path carries `/`.
fn exclusion(path: &str) -> String {
    let mut literal = String::new();
    for character in path.chars() {
        if matches!(character, '\\' | '*' | '?' | '[' | ']' | '{' | '}' | '!') {
            literal.push('\\');
        }
        literal.push(character);
    }
    let anchor = if path.contains('/') { "/" } else { "" };
    format!("--glob=!{anchor}{literal}")
}

struct SearchMatch {
    path: String,
    kind: &'static str,
}

/// `workspaceFiles/search`: workspace-wide name/path discovery through `rg
/// --files` with the oracle's argv, budgets, and shallow-first ordering.
pub async fn workspace_files_search(scope: Value, request: Value) -> Result<Value, RemoteFailure> {
    let query = request
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    if query.is_empty() {
        return Err(bad_request("query must not be blank"));
    }
    let root_wire = workspace_root_of(&scope)?.to_owned();
    let root = canonicalize_existing(Path::new(&root_wire), &root_wire).await?;
    let metadata = tokio::fs::metadata(&root).await.map_err(|error| {
        workspace_failure("workspace-file/not-found", error.to_string(), &root_wire)
    })?;
    if !metadata.is_dir() {
        return Err(failure_with_details(
            "workspace-file/not-directory",
            format!("\"{root_wire}\" is a {}", entry_kind(&metadata)),
            json!({ "path": root_wire, "kind": entry_kind(&metadata) }),
        ));
    }
    let excluded = request
        .get("excludedPaths")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let include_hidden = request
        .get("includeHidden")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let respect_gitignore = request
        .get("respectGitignore")
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let mut argv: Vec<String> = vec![
        "--files".into(),
        "--sort=path".into(),
        "--null".into(),
        "--path-separator=/".into(),
    ];
    if include_hidden {
        argv.push("--hidden".into());
    }
    if !respect_gitignore {
        argv.push("--no-ignore".into());
    }
    for exclusion_path in VCS_NAMES
        .iter()
        .copied()
        .chain(excluded.iter().map(String::as_str))
    {
        argv.push(exclusion(exclusion_path));
    }

    let mut command = tokio::process::Command::new("rg");
    command
        .args(&argv)
        .current_dir(&root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let child = command.spawn().map_err(|error| {
        failure_with_details(
            "workspace-file/search-failed",
            format!("Could not launch workspace file search: {error}"),
            json!({}),
        )
    })?;
    let output = match tokio::time::timeout(SEARCH_TIMEOUT, child.wait_with_output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(error)) => {
            return Err(failure_with_details(
                "workspace-file/search-failed",
                format!("Could not read workspace file search output: {error}"),
                json!({}),
            ));
        }
        Err(_) => {
            return Err(failure_with_details(
                "workspace-file/search-failed",
                "Workspace file search timed out; narrow the workspace or increase search.timeoutMs",
                json!({}),
            ));
        }
    };
    let exit_code = output.status.code().unwrap_or(-1);
    if !output.status.success() && exit_code != 1 && exit_code != 2 {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let suffix = if stderr.is_empty() {
            String::new()
        } else {
            format!(": {stderr}")
        };
        return Err(failure_with_details(
            "workspace-file/search-failed",
            format!("Workspace file search exited with code {exit_code}{suffix}"),
            json!({}),
        ));
    }

    let needle = query.to_lowercase();
    let by_path = query.contains('/');
    let mut entries: Vec<SearchMatch> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut admit = |path: &str, kind: &'static str| {
        let name = path.rsplit('/').next().unwrap_or(path);
        let haystack = if by_path { path } else { name };
        if haystack.to_lowercase().contains(&needle) && seen.insert(path.to_owned()) {
            entries.push(SearchMatch {
                path: path.to_owned(),
                kind,
            });
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut listed = 0usize;
    let mut stopped = false;
    for path in stdout.split('\0') {
        if path.is_empty() {
            continue;
        }
        if listed == MAX_SEARCH_ENTRIES {
            stopped = true;
            break;
        }
        admit(path, "file");
        let mut end = path.len();
        while let Some(index) = path[..end].rfind('/') {
            admit(&path[..index], "directory");
            end = index;
        }
        listed += 1;
    }
    entries.sort_by(|a, b| {
        let depth = a
            .path
            .matches('/')
            .count()
            .cmp(&b.path.matches('/').count());
        depth.then_with(|| a.path.cmp(&b.path))
    });
    let truncated = entries.len() > MAX_SEARCH_RESULTS;
    entries.truncate(MAX_SEARCH_RESULTS);
    Ok(json!({
        "matches": entries
            .iter()
            .map(|entry| json!({ "path": entry.path, "type": entry.kind }))
            .collect::<Vec<_>>(),
        "truncated": truncated,
        "incomplete": stopped || exit_code == 2,
    }))
}

/// Static inventory of the modules this native browser backend composes,
/// projected through the oracle's `pluginInventory/list` snapshot shape. The
/// Rust web backend is a static composition without a Cordis Loader; each row
/// names one real composed subsystem as active, and `managementAvailable`
/// stays absent because no persistent plugin manager exists in this host.
pub fn plugin_inventory_snapshot() -> Value {
    const COMPOSED: &[&str] = &[
        "@deepseek-ai/dsh-api-workspace-controller",
        "@deepseek-ai/dsh-api-session-controller",
        "@deepseek-ai/dsh-api-settings-controller",
        "@deepseek-ai/dsh-api-terminal-controller",
        "@deepseek-ai/dsh-api-workspace-files",
        "@deepseek-ai/dsh-credentials",
        "@deepseek-ai/dsh-session-persistence-jsonl",
        "@deepseek-ai/dsh-session-projection",
        "@deepseek-ai/dsh-session-title",
        "@deepseek-ai/dsh-interaction-commands",
        "@deepseek-ai/dsh-host-directory-picker",
        "@deepseek-ai/dsh-llm",
        "@deepseek-ai/dsh-tool-bash",
        "@deepseek-ai/dsh-account",
    ];
    json!({
        "entries": COMPOSED
            .iter()
            .map(|module| json!({
                "entryId": module,
                "moduleName": module,
                "enabled": true,
                "fiberPhase": "active",
            }))
            .collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn test_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!("dsh-wf-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create test root");
        root
    }

    fn scope(root: &Path) -> Value {
        json!({"sessionId": "test-session", "workspaceRoot": root.display().to_string()})
    }

    #[tokio::test]
    async fn list_returns_direct_children_in_name_order() {
        let root = test_root();
        std::fs::write(root.join("beta.txt"), "b").expect("write beta");
        std::fs::write(root.join("alpha.txt"), "aa").expect("write alpha");
        std::fs::create_dir_all(root.join("mid")).expect("mkdir");
        let value = workspace_files_list(scope(&root), String::new())
            .await
            .expect("list root");
        assert_eq!(value["path"], json!(""));
        assert_eq!(value["truncated"], json!(false));
        let names = value["entries"]
            .as_array()
            .expect("entries array")
            .iter()
            .map(|entry| entry["name"].as_str().expect("name").to_owned())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["alpha.txt", "beta.txt", "mid"]);
        let alpha = &value["entries"][0];
        assert_eq!(alpha["type"], json!("file"));
        assert_eq!(alpha["size"], json!(2));
        assert_eq!(value["entries"][2]["type"], json!("directory"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn list_rejects_escape_outside_workspace() {
        let root = test_root();
        let error = workspace_files_list(scope(&root), "..".to_owned())
            .await
            .expect_err("escape rejected");
        assert_eq!(error.code, "workspace-file/outside-workspace");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn list_rejects_file_targets_and_absent_paths() {
        let root = test_root();
        std::fs::write(root.join("file.txt"), "x").expect("write");
        let error = workspace_files_list(scope(&root), "file.txt".to_owned())
            .await
            .expect_err("file rejected");
        assert_eq!(error.code, "workspace-file/not-directory");
        let error = workspace_files_list(scope(&root), "missing".to_owned())
            .await
            .expect_err("absent rejected");
        assert_eq!(error.code, "workspace-file/not-found");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn search_matches_names_case_insensitively_with_ancestor_directories() {
        let root = test_root();
        std::fs::create_dir_all(root.join("src/deep")).expect("mkdirs");
        std::fs::write(root.join("src/deep/Needle.rs"), "x").expect("write");
        std::fs::write(root.join("src/other.txt"), "x").expect("write");
        let value = workspace_files_search(
            scope(&root),
            json!({
                "query": "ee",
                "excludedPaths": [],
                "includeHidden": false,
                "respectGitignore": false,
            }),
        )
        .await
        .expect("search");
        let paths = value["matches"]
            .as_array()
            .expect("matches")
            .iter()
            .map(|entry| entry["path"].as_str().expect("path").to_owned())
            .collect::<Vec<_>>();
        assert!(
            paths.contains(&"src/deep/Needle.rs".to_owned()),
            "file matches: {paths:?}"
        );
        assert!(
            paths.contains(&"src/deep".to_owned()),
            "ancestor directory inferred: {paths:?}"
        );
        // Depth-first ordering: the shallower directory precedes the file.
        let directory_index = paths
            .iter()
            .position(|path| path == "src/deep")
            .expect("dir");
        let file_index = paths
            .iter()
            .position(|path| path == "src/deep/Needle.rs")
            .expect("file");
        assert!(directory_index < file_index);
        assert_eq!(value["truncated"], json!(false));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn search_refuses_blank_queries() {
        let root = test_root();
        let error = workspace_files_search(
            scope(&root),
            json!({"query": "  ", "excludedPaths": [], "includeHidden": false, "respectGitignore": true}),
        )
        .await
        .expect_err("blank refused");
        assert_eq!(error.code, "gateway/bad-request");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn search_excludes_literal_paths() {
        let root = test_root();
        std::fs::create_dir_all(root.join("node_modules")).expect("mkdir");
        std::fs::write(root.join("node_modules/needle.txt"), "x").expect("write");
        std::fs::write(root.join("needle.txt"), "x").expect("write");
        let value = workspace_files_search(
            scope(&root),
            json!({
                "query": "needle",
                "excludedPaths": ["node_modules"],
                "includeHidden": false,
                "respectGitignore": false,
            }),
        )
        .await
        .expect("search");
        let paths = value["matches"]
            .as_array()
            .expect("matches")
            .iter()
            .map(|entry| entry["path"].as_str().expect("path").to_owned())
            .collect::<Vec<_>>();
        assert!(paths.contains(&"needle.txt".to_owned()));
        assert!(!paths.iter().any(|path| path.starts_with("node_modules")));
        std::fs::remove_dir_all(&root).ok();
    }
}
