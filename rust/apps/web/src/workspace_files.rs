//! Oracle-faithful `workspaceFiles/list` filesystem mechanics for the browser Host.
//!
//! The endpoint speaks workspace paths, never process paths: relative input is
//! anchored at the Session scope's workspace root, absolute input must still be
//! inside that root after canonicalization, and the returned `path` is the
//! canonical `/`-joined workspace-relative spelling (empty for the root). The
//! scan streams directory entries and retains only the capped prefix in stable
//! name order, so memory is bounded by `maxEntries` rather than directory size;
//! there is no cache or cross-call mutable state.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_workspace_files::units::u008b::{
    WorkspaceDirectoryEntry, WorkspaceDirectoryListing, WorkspaceEntryType, WorkspaceFileScope,
};

/// Oracle default `maxEntries` for one workspace directory listing.
pub const DEFAULT_MAX_ENTRIES: usize = 2_000;

fn details(
    entries: impl IntoIterator<Item = (String, serde_json::Value)>,
) -> serde_json::Map<String, serde_json::Value> {
    entries.into_iter().collect()
}

fn remote_failure(
    code: &str,
    message: impl Into<String>,
    details: serde_json::Map<String, serde_json::Value>,
) -> RemoteFailure {
    RemoteFailure::with_details(code, message.into(), details)
}

fn bad_request(message: impl Into<String>) -> RemoteFailure {
    remote_failure("gateway/bad-request", message, serde_json::Map::new())
}

fn internal(message: impl Into<String>) -> RemoteFailure {
    remote_failure("gateway/internal", message, serde_json::Map::new())
}

fn not_found(path: &str) -> RemoteFailure {
    remote_failure(
        "workspace-file/not-found",
        format!("no entry at \"{path}\""),
        details([("path".to_owned(), serde_json::json!(path))]),
    )
}

fn not_directory(path: &str, kind: &str, resolves: bool) -> RemoteFailure {
    let message = if resolves {
        format!("\"{path}\" does not resolve to a directory")
    } else {
        format!("\"{path}\" is a {kind}")
    };
    remote_failure(
        "workspace-file/not-directory",
        message,
        details([
            ("path".to_owned(), serde_json::json!(path)),
            ("kind".to_owned(), serde_json::json!(kind)),
        ]),
    )
}

fn outside_workspace(path: &str) -> RemoteFailure {
    remote_failure(
        "workspace-file/outside-workspace",
        format!("\"{path}\" is outside the workspace"),
        details([("path".to_owned(), serde_json::json!(path))]),
    )
}

fn io_internal(verb: &str, path: &Path, error: io::Error) -> RemoteFailure {
    internal(format!(
        "cannot {verb} workspace directory \"{}\": {error}",
        path.display()
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PathKind {
    File,
    Directory,
    Symlink,
    Other,
}

impl PathKind {
    fn wire_name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Directory => "directory",
            Self::Symlink => "symlink",
            Self::Other => "other",
        }
    }
}

fn path_kind(metadata: &fs::Metadata) -> PathKind {
    let kind = metadata.file_type();
    if kind.is_file() {
        PathKind::File
    } else if kind.is_dir() {
        PathKind::Directory
    } else if kind.is_symlink() {
        PathKind::Symlink
    } else {
        PathKind::Other
    }
}

/// Oracle `expandHomePrefix`: `~` and `~/` expand on every platform; `~\` is a
/// Windows spelling only. Later tilde segments and `~user` remain literal.
fn expand_home_prefix(path: &str) -> String {
    let windows_prefix = cfg!(windows) && path.starts_with("~\\");
    if path == "~" || path.starts_with("~/") || windows_prefix {
        if let Some(home) = std::env::var_os("HOME") {
            return format!("{}{}", PathBuf::from(home).display(), &path[1..]);
        }
    }
    path.to_owned()
}

fn requested_path(workspace_root: &Path, path: &str) -> PathBuf {
    let expanded = expand_home_prefix(path);
    let requested = Path::new(&expanded);
    if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        workspace_root.join(requested)
    }
}

/// Canonicalize an existing path. A dangling final symlink has no canonical
/// target, so preserve the oracle target-identity rule by canonicalizing its
/// parent and reattaching the final link name; containment then remains inside
/// the workspace while the following stat reports the dangling link absent.
fn canonical_target(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(canonical) => Ok(canonical),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let metadata = fs::symlink_metadata(path)?;
            if !metadata.file_type().is_symlink() {
                return Err(error);
            }
            let parent = path
                .parent()
                .ok_or_else(|| io::Error::new(error.kind(), "symlink path has no parent"))?;
            let name = path
                .file_name()
                .ok_or_else(|| io::Error::new(error.kind(), "symlink path has no name"))?;
            Ok(fs::canonicalize(parent)?.join(name))
        }
        Err(error) => Err(error),
    }
}

fn workspace_relative_path(root: &Path, target: &Path) -> String {
    if target == root {
        return String::new();
    }
    let relative = target.strip_prefix(root).unwrap_or(target);
    relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn child_entry(path: &Path, name: &OsString) -> Result<WorkspaceDirectoryEntry, RemoteFailure> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => Some(metadata),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            None
        }
        Err(error) => return Err(io_internal("inspect", path, error)),
    };
    let (kind, size) = match metadata {
        Some(metadata) if metadata.is_file() => (WorkspaceEntryType::File, Some(metadata.len())),
        Some(metadata) if metadata.is_dir() => (WorkspaceEntryType::Directory, None),
        _ => (WorkspaceEntryType::Other, None),
    };
    Ok(WorkspaceDirectoryEntry {
        name: name.to_string_lossy().into_owned(),
        kind,
        size,
    })
}

/// Stream one directory and retain only the lexicographically first
/// `max_entries` children. The oracle backend first produces a stable complete
/// ordering and the service slices it; keeping a bounded ordered prefix here is
/// observationally identical while bounding per-call memory.
fn scan_directory(
    target: &Path,
    max_entries: usize,
) -> Result<(Vec<WorkspaceDirectoryEntry>, bool), RemoteFailure> {
    let children = fs::read_dir(target).map_err(|error| io_internal("list", target, error))?;
    let mut selected = BTreeMap::<OsString, WorkspaceDirectoryEntry>::new();
    let mut truncated = false;
    for child in children {
        let child = child.map_err(|error| io_internal("list", target, error))?;
        let name = child.file_name();
        let entry = child_entry(&child.path(), &name)?;
        selected.insert(name, entry);
        if selected.len() > max_entries {
            selected.pop_last();
            truncated = true;
        }
    }
    Ok((selected.into_values().collect(), truncated))
}

fn list_blocking(
    scope: WorkspaceFileScope,
    path: String,
    max_entries: usize,
) -> Result<WorkspaceDirectoryListing, RemoteFailure> {
    if path.is_empty() {
        return Err(bad_request("path is required"));
    }
    let workspace_root = PathBuf::from(&scope.workspace_root);
    let requested = requested_path(&workspace_root, &path);
    let entry_metadata = match fs::symlink_metadata(&requested) {
        Ok(metadata) => metadata,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Err(not_found(&path));
        }
        Err(error) => return Err(io_internal("inspect", &requested, error)),
    };
    let entry_kind = path_kind(&entry_metadata);
    if entry_kind != PathKind::Directory && entry_kind != PathKind::Symlink {
        return Err(not_directory(&path, entry_kind.wire_name(), false));
    }

    let canonical_root = canonical_target(&workspace_root)
        .map_err(|error| io_internal("resolve", &workspace_root, error))?;
    let canonical_target =
        canonical_target(&requested).map_err(|error| io_internal("resolve", &requested, error))?;
    if !canonical_target.starts_with(&canonical_root) {
        return Err(outside_workspace(&path));
    }
    if entry_kind == PathKind::Symlink {
        let target_metadata = match fs::metadata(&canonical_target) {
            Ok(metadata) => Some(metadata),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                None
            }
            Err(error) => return Err(io_internal("inspect", &requested, error)),
        };
        if !target_metadata.is_some_and(|metadata| metadata.is_dir()) {
            return Err(not_directory(&path, "symlink", true));
        }
    }

    let (entries, truncated) = scan_directory(&canonical_target, max_entries)?;
    Ok(WorkspaceDirectoryListing {
        path: workspace_relative_path(&canonical_root, &canonical_target),
        entries,
        truncated,
    })
}

/// List direct children of one directory inside a Session workspace. Blocking
/// filesystem work stays off the async executor; cancellation is checked by
/// the caller before enqueueing and again before returning because a blocking
/// scan cannot be safely interrupted once the kernel has started it.
pub async fn list_workspace_directory(
    scope: &WorkspaceFileScope,
    path: &str,
    max_entries: usize,
) -> Result<WorkspaceDirectoryListing, RemoteFailure> {
    let scope = scope.clone();
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || list_blocking(scope, path, max_entries))
        .await
        .map_err(|error| internal(format!("workspace file listing task failed: {error}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(root: &Path) -> WorkspaceFileScope {
        WorkspaceFileScope {
            session_id: "session-test".to_owned(),
            workspace_root: root.display().to_string(),
        }
    }

    fn names(listing: &WorkspaceDirectoryListing) -> Vec<&str> {
        listing
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect()
    }

    #[tokio::test]
    async fn lists_root_empty_workspace_path_with_types_sizes_and_bound() {
        let root = std::env::temp_dir().join(format!(
            "dsh-workspace-files-unit-{}",
            uuid::Uuid::new_v4().as_simple()
        ));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("notes.txt"), "hello").unwrap();
        std::fs::write(root.join(".hidden"), "").unwrap();

        let listing = list_workspace_directory(&scope(&root), ".", 2)
            .await
            .expect("list root");
        assert_eq!(listing.path, "");
        assert!(listing.truncated);
        assert_eq!(names(&listing), [".hidden", "notes.txt"]);
        assert_eq!(listing.entries[0].kind, WorkspaceEntryType::File);
        assert_eq!(listing.entries[0].size, Some(0));

        let nested = list_workspace_directory(&scope(&root), "src", 2000)
            .await
            .expect("list nested");
        assert_eq!(nested.path, "src");
        assert!(nested.entries.is_empty());
        let absolute = list_workspace_directory(&scope(&root), &root.display().to_string(), 2000)
            .await
            .expect("list absolute root");
        assert_eq!(absolute.path, "");
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn rejects_traversal_files_and_missing_paths_with_oracle_codes() {
        let root = std::env::temp_dir().join(format!(
            "dsh-workspace-files-gates-{}",
            uuid::Uuid::new_v4().as_simple()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("notes.txt"), "hello").unwrap();
        let scope = scope(&root);

        let traversal = list_workspace_directory(&scope, "..", 2000)
            .await
            .expect_err("traversal rejected");
        assert_eq!(traversal.code, "workspace-file/outside-workspace");
        let file = list_workspace_directory(&scope, "notes.txt", 2000)
            .await
            .expect_err("file rejected");
        assert_eq!(file.code, "workspace-file/not-directory");
        assert_eq!(file.details["kind"], serde_json::json!("file"));
        let missing = list_workspace_directory(&scope, "nope", 2000)
            .await
            .expect_err("missing rejected");
        assert_eq!(missing.code, "workspace-file/not-found");
        let empty = list_workspace_directory(&scope, "", 2000)
            .await
            .expect_err("empty rejected");
        assert_eq!(empty.code, "gateway/bad-request");
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symlink_children_report_destinations_and_links_stay_confined() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!(
            "dsh-workspace-files-links-{}",
            uuid::Uuid::new_v4().as_simple()
        ));
        let outside = std::env::temp_dir().join(format!(
            "dsh-workspace-files-outside-{}",
            uuid::Uuid::new_v4().as_simple()
        ));
        std::fs::create_dir_all(root.join("real-dir")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(root.join("real.txt"), "x").unwrap();
        std::fs::write(root.join("real-dir").join("child.txt"), "x").unwrap();
        symlink(root.join("real.txt"), root.join("to-file")).unwrap();
        symlink(root.join("real-dir"), root.join("to-dir")).unwrap();
        symlink(root.join("missing"), root.join("dangling")).unwrap();
        symlink(&outside, root.join("escape")).unwrap();

        let scope = scope(&root);
        let listing = list_workspace_directory(&scope, ".", 2000)
            .await
            .expect("list links");
        let by_name = listing
            .entries
            .iter()
            .map(|entry| (entry.name.as_str(), (entry.kind, entry.size)))
            .collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(by_name["to-file"], (WorkspaceEntryType::File, Some(1)));
        assert_eq!(by_name["to-dir"], (WorkspaceEntryType::Directory, None));
        assert_eq!(by_name["dangling"], (WorkspaceEntryType::Other, None));

        let linked = list_workspace_directory(&scope, "to-dir", 2000)
            .await
            .expect("list linked directory");
        assert_eq!(linked.path, "real-dir");
        assert_eq!(names(&linked), ["child.txt"]);
        let escape = list_workspace_directory(&scope, "escape", 2000)
            .await
            .expect_err("escape rejected");
        assert_eq!(escape.code, "workspace-file/outside-workspace");
        let dangling = list_workspace_directory(&scope, "dangling", 2000)
            .await
            .expect_err("dangling directory link rejected");
        assert_eq!(dangling.code, "workspace-file/not-directory");
        assert_eq!(dangling.details["kind"], serde_json::json!("symlink"));
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(outside);
    }
}
