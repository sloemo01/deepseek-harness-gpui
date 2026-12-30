//! Host `workspaceFiles` Remote implementation for the browser backend.
//!
//! Oracle anchor: `packages/api/workspace-files/src/index.ts`. Read-only file
//! previews, workspace directory listings, workspace-wide name/path search and
//! the filesystem-observation change feed. File reads follow the local
//! filesystem's read access, including paths outside the workspace; directory
//! listings, searches and change observations remain workspace-scoped.
//!
//! Memory decisions: a page is cut from a streaming UTF-8 decode that stops at
//! the first character past the page, so the file is never held whole in
//! memory and one giant line cannot grow memory past `max_bytes`; byte windows
//! are refused rather than shortened above their cap; directory listings and
//! search listings are cut at their entry caps. Each `changes` generation owns
//! its OS watcher by RAII: dropping the generation future drops the watcher
//! and closes every OS handle, and raw event paths drain into a bounded set
//! whose overflow conservatively reports one change instead of growing host
//! memory.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_workspace_files::units::u008b::{
    WorkspaceByteRange, WorkspaceDirectoryEntry, WorkspaceEntryType, WorkspaceFileBytes,
    WorkspaceFileChange, WorkspaceFileSearchRequest, WorkspaceFileSearchResult, WorkspaceFileStat,
    WorkspaceFileText, WorkspaceFileWatchFrame, list_directory, search_listed_files,
};
use serde::Deserialize;
use serde_json::Value;
use tokio::io::AsyncReadExt;

/// Oracle `Config` defaults: caps on one page, one listing, or one search.
#[derive(Debug, Clone)]
pub struct WorkspaceFilesConfig {
    /// Inclusive byte cap on one page's text and on one byte window.
    pub max_bytes: u64,
    /// Inclusive byte cap on a complete-file read.
    pub max_file_bytes: u64,
    /// Default and largest page size in lines.
    pub max_lines: u64,
    /// Cap on returned directory entries.
    pub max_entries: usize,
    /// Cap on returned search matches.
    pub search_max_results: usize,
    /// Cap on files considered from rg output.
    pub search_max_entries: usize,
    /// Search deadline; expiry rejects rather than returning partial results.
    pub search_timeout: Duration,
}

pub const DEFAULT_MAX_ENTRIES: usize = 2000;

impl Default for WorkspaceFilesConfig {
    fn default() -> Self {
        Self {
            max_bytes: 2 * 1024 * 1024,
            max_file_bytes: 32 * 1024 * 1024,
            max_lines: 5000,
            max_entries: DEFAULT_MAX_ENTRIES,
            search_max_results: 512,
            search_max_entries: 100_000,
            search_timeout: Duration::from_secs(30),
        }
    }
}

/// Wire scope object the browser client sends. The workspace root is resolved
/// host-side from the Session identity; the client-sent root is informational
/// only and never grants read authority by itself.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileScopeWire {
    pub session_id: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub workspace_root: Option<String>,
}

fn failure(code: &str, message: impl Into<String>) -> RemoteFailure {
    RemoteFailure::with_details(code, message.into(), serde_json::Map::new())
}

fn failure_at(code: &str, message: impl Into<String>, path: &str) -> RemoteFailure {
    let mut details = serde_json::Map::new();
    details.insert("path".to_owned(), Value::String(path.to_owned()));
    RemoteFailure::with_details(code, message.into(), details)
}

fn bad_request(message: impl Into<String>) -> RemoteFailure {
    failure("gateway/bad-request", message)
}

/// Version token matching `dsh-fs-fs-local`'s metadata-derived shape, so file
/// versions are comparable across Host services in this deployment.
fn version_of(metadata: &std::fs::Metadata) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        format!(
            "{}:{}:{}:{}:{}:{}:{}",
            metadata.dev(),
            metadata.ino(),
            metadata.len(),
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec()
        )
    }
    #[cfg(not(unix))]
    {
        format!(
            "{:?}:{:?}:{}",
            metadata.modified().ok(),
            metadata.created().ok(),
            metadata.len()
        )
    }
}

fn stat_of(absolute: &Path, metadata: &std::fs::Metadata) -> WorkspaceFileStat {
    WorkspaceFileStat {
        absolute_path: absolute.to_string_lossy().into_owned(),
        version: version_of(metadata),
        bytes: Some(metadata.len()),
    }
}

/// Lexically normalize a path without requiring it to exist: resolve `.` and
/// `..` components against the lexical parent, keep the root/prefix shape.
pub(crate) fn lexically_normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolve the requested path the way the oracle resolves through the
/// filesystem backend: absolute paths stand alone (reads may leave the
/// workspace), relative paths join the workspace root, and the result is
/// canonicalized through existing ancestors so symlink containment checks see
/// the real location.
fn resolve_path(workspace_root: &Path, path: &str) -> Result<PathBuf, RemoteFailure> {
    if path.is_empty() {
        return match std::fs::canonicalize(workspace_root) {
            Ok(real) => Ok(real),
            Err(_) => Ok(workspace_root.to_path_buf()),
        };
    }
    if path.contains('\0') {
        return Err(bad_request("path must not contain NUL bytes"));
    }
    let requested = Path::new(path);
    let joined = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        workspace_root.join(requested)
    };
    let normalized = lexically_normalized(&joined);
    // Canonicalize the deepest existing ancestor so a not-yet-existing tail
    // still resolves inside the real workspace tree.
    match std::fs::canonicalize(&normalized) {
        Ok(real) => Ok(real),
        Err(_) => {
            let mut missing: Vec<std::ffi::OsString> = Vec::new();
            let mut ancestor: &Path = normalized.as_path();
            let base = loop {
                match std::fs::canonicalize(ancestor) {
                    Ok(real) => break real,
                    Err(_) => {
                        let Some((name, parent)) = ancestor.file_name().zip(ancestor.parent())
                        else {
                            return Ok(normalized.clone());
                        };
                        missing.push(name.to_os_string());
                        ancestor = parent;
                    }
                }
            };
            let mut real = base;
            for name in missing.into_iter().rev() {
                real.push(name);
            }
            Ok(real)
        }
    }
}

fn contains(root: &Path, target: &Path) -> bool {
    target == root || target.starts_with(root)
}

/// Refuse anything the wire schema admits as a number but a window cannot use.
fn integer_at_least(value: u64, min: u64, name: &str) -> Result<u64, RemoteFailure> {
    if value < min {
        Err(bad_request(format!(
            "{name} must be a safe integer of at least {min}"
        )))
    } else {
        Ok(value)
    }
}

/// Oracle `cutPage` over a streaming UTF-8 decode: lines `offset` through
/// `offset + limit - 1`, stopping at the first character past the page so the
/// rest of the file is never read. Bytes are charged only for the page; the
/// page is refused the moment it exceeds `max_bytes`.
struct PageCutter {
    offset: u64,
    last: u64,
    max_bytes: u64,
    line_number: u64,
    bytes: u64,
    lines: Vec<String>,
    current: String,
    done: bool,
}

struct Page {
    text: String,
    lines: u64,
    eof: bool,
}

impl PageCutter {
    fn new(offset: u64, limit: u64, max_bytes: u64) -> Self {
        Self {
            offset,
            last: offset + limit - 1,
            max_bytes,
            line_number: 1,
            bytes: 0,
            lines: Vec::new(),
            current: String::new(),
            done: false,
        }
    }

    fn admit(&mut self, size: u64, path: &str) -> Result<(), RemoteFailure> {
        self.bytes += size;
        if self.bytes > self.max_bytes {
            return Err(failure_at(
                "workspace-file/too-large",
                format!(
                    "lines {}-{} of \"{path}\" exceed the {} byte cap",
                    self.offset, self.last, self.max_bytes
                ),
                path,
            ));
        }
        Ok(())
    }

    /// Feed one decoded segment. Returns true when the page is complete and
    /// the reader must stop before the next chunk.
    fn feed(&mut self, text: &str, path: &str) -> Result<bool, RemoteFailure> {
        if self.done {
            return Ok(true);
        }
        for ch in text.chars() {
            if self.line_number > self.last {
                self.done = true;
                return Ok(true);
            }
            if ch == '\n' {
                if self.line_number >= self.offset {
                    if !self.lines.is_empty() {
                        self.admit(1, path)?;
                    }
                    self.lines.push(std::mem::take(&mut self.current));
                }
                self.line_number += 1;
                continue;
            }
            if self.line_number >= self.offset {
                let mut buf = [0u8; 4];
                let len = ch.encode_utf8(&mut buf).len() as u64;
                self.admit(len, path)?;
                self.current.push(ch);
            }
        }
        Ok(false)
    }

    fn finish(mut self) -> Page {
        if self.line_number <= self.last && !self.current.is_empty() {
            if !self.lines.is_empty() {
                self.bytes += 1;
            }
            self.lines.push(std::mem::take(&mut self.current));
        }
        Page {
            lines: self.lines.len() as u64,
            text: self.lines.join("\n"),
            eof: true,
        }
    }

    fn page_so_far(&self) -> Page {
        Page {
            lines: self.lines.len() as u64,
            text: self.lines.join("\n"),
            eof: false,
        }
    }
}

/// Stream the file as UTF-8 text, cutting the page incrementally. Invalid
/// UTF-8 anywhere up to the first character past the page is the backend's
/// non-text refusal.
async fn cut_page_file(
    absolute: &Path,
    offset: u64,
    limit: u64,
    max_bytes: u64,
    path: &str,
) -> Result<Page, RemoteFailure> {
    let mut file = tokio::fs::File::open(absolute).await.map_err(|error| {
        failure_at(
            "workspace-file/not-found",
            format!("cannot open \"{path}\": {error}"),
            path,
        )
    })?;
    let mut cutter = PageCutter::new(offset, limit, max_bytes);
    // Bounded incremental decode: at most one chunk plus a 3-byte UTF-8 carry
    // is live besides the capped page itself.
    let mut buffer = vec![0u8; 64 * 1024];
    let mut carry: Vec<u8> = Vec::with_capacity(4);
    loop {
        let read = file.read(&mut buffer).await.map_err(|error| {
            failure_at(
                "workspace-file/not-found",
                format!("cannot read \"{path}\": {error}"),
                path,
            )
        })?;
        if read == 0 {
            if !carry.is_empty() {
                return Err(failure_at(
                    "workspace-file/not-text",
                    format!("\"{path}\" is not UTF-8 text"),
                    path,
                ));
            }
            return Ok(cutter.finish());
        }
        let mut chunk = std::mem::take(&mut carry);
        chunk.extend_from_slice(&buffer[..read]);
        let valid_up_to = match std::str::from_utf8(&chunk) {
            Ok(valid) => {
                if cutter.feed(valid, path)? {
                    return Ok(cutter.page_so_far());
                }
                chunk.len()
            }
            Err(error) => {
                let valid_up_to = error.valid_up_to();
                if valid_up_to > 0 {
                    let valid = std::str::from_utf8(&chunk[..valid_up_to])
                        .expect("valid prefix reported by UTF-8 validation");
                    if cutter.feed(valid, path)? {
                        return Ok(cutter.page_so_far());
                    }
                }
                if error.error_len().is_some() {
                    return Err(failure_at(
                        "workspace-file/not-text",
                        format!("\"{path}\" is not UTF-8 text"),
                        path,
                    ));
                }
                // Incomplete sequence at the chunk tail: carry at most 3 bytes
                // into the next read.
                valid_up_to
            }
        };
        carry = chunk[valid_up_to..].to_vec();
    }
}

pub struct WorkspaceFilesHost {
    config: WorkspaceFilesConfig,
}

impl WorkspaceFilesHost {
    pub fn new(config: WorkspaceFilesConfig) -> Self {
        Self { config }
    }

    fn resolve_page(&self, range: Option<PageRange>) -> Result<(u64, u64), RemoteFailure> {
        let range = range.unwrap_or_default();
        let offset = match range.offset {
            Some(offset) => integer_at_least(offset, 1, "offset")?,
            None => 1,
        };
        let limit = match range.limit {
            Some(limit) => integer_at_least(limit, 1, "limit")?,
            None => self.config.max_lines,
        };
        if limit > self.config.max_lines {
            return Err(bad_request(format!(
                "limit must be at most {}",
                self.config.max_lines
            )));
        }
        Ok((offset, limit))
    }

    /// Shared file gates mirroring oracle `locateFile`: inspect the path
    /// itself, require a regular file, then re-check through one stat.
    pub(crate) fn locate_file(
        workspace_root: &Path,
        path: &str,
    ) -> Result<(PathBuf, std::fs::Metadata), RemoteFailure> {
        let target = resolve_path(workspace_root, path)?;
        let lmetadata = std::fs::symlink_metadata(&target).map_err(|_| {
            failure_at(
                "workspace-file/not-found",
                format!("no entry at \"{path}\""),
                path,
            )
        })?;
        // A final symlink is followed for reads (the oracle gates `list` on
        // the unresolved kind only for directories); the stat below re-checks
        // what lstat saw because the file may have changed kind in between.
        let _ = lmetadata;
        let metadata = std::fs::metadata(&target).map_err(|_| {
            failure_at(
                "workspace-file/not-found",
                format!("no entry at \"{path}\""),
                path,
            )
        })?;
        if !metadata.is_file() {
            let kind = if metadata.is_dir() {
                "directory"
            } else {
                "other"
            };
            return Err(failure_at(
                "workspace-file/not-regular-file",
                format!("\"{path}\" is a {kind}"),
                path,
            ));
        }
        Ok((target, metadata))
    }

    /// Oracle `read`: one page of lines from a UTF-8 file. Files outside the
    /// workspace are allowed; the workspace root only bases relative paths.
    pub async fn read(
        &self,
        workspace_root: PathBuf,
        path: String,
        range: Option<PageRange>,
    ) -> Result<WorkspaceFileText, RemoteFailure> {
        let (offset, limit) = self.resolve_page(range)?;
        let root = workspace_root.clone();
        let probe = path.clone();
        let (target, metadata) =
            tokio::task::spawn_blocking(move || Self::locate_file(&root, &probe))
                .await
                .map_err(|error| {
                    failure(
                        "gateway/internal",
                        format!("filesystem worker failed: {error}"),
                    )
                })??;
        let page = cut_page_file(&target, offset, limit, self.config.max_bytes, &path).await?;
        if page.text.contains('\0') {
            return Err(failure_at(
                "workspace-file/not-text",
                format!("\"{path}\" contains NUL bytes"),
                &path,
            ));
        }
        Ok(WorkspaceFileText {
            stat: stat_of(&target, &metadata),
            offset,
            text: page.text,
            lines: page.lines,
            eof: page.eof,
        })
    }

    /// Oracle `readBytes`: a complete regular file or one byte range without
    /// text decoding.
    pub async fn read_bytes(
        &self,
        workspace_root: PathBuf,
        path: String,
        options: Option<ByteReadOptions>,
    ) -> Result<WorkspaceFileBytes, RemoteFailure> {
        let options = options.unwrap_or_default();
        let resolved_input = match &options.base_file {
            None => path.clone(),
            Some(base_file) => {
                // A base file makes the target relative to the base file's
                // directory; absolute targets are rejected by the oracle.
                let relative = path.replace('\\', "/");
                if relative.is_empty()
                    || relative.starts_with('/')
                    || relative.contains(':')
                    || relative.contains('\0')
                {
                    return Err(bad_request(
                        "path must be relative when baseFile is provided",
                    ));
                }
                let (base_target, _) = {
                    let root = workspace_root.clone();
                    let base = base_file.clone();
                    tokio::task::spawn_blocking(move || Self::locate_file(&root, &base))
                        .await
                        .map_err(|error| {
                            failure(
                                "gateway/internal",
                                format!("filesystem worker failed: {error}"),
                            )
                        })??
                };
                let base_dir = base_target
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| workspace_root.clone());
                base_dir.join(&relative).to_string_lossy().into_owned()
            }
        };
        let window = match options.range {
            Some(range) => {
                let offset = integer_at_least(range.offset.unwrap_or(0), 0, "offset")?;
                let length =
                    integer_at_least(range.length.unwrap_or(self.config.max_bytes), 1, "length")?;
                if length > self.config.max_bytes {
                    return Err(failure_at(
                        "workspace-file/too-large",
                        format!(
                            "{length} bytes of \"{path}\" exceed the {} byte cap",
                            self.config.max_bytes
                        ),
                        &path,
                    ));
                }
                Some((offset, length))
            }
            None => None,
        };
        let root = workspace_root.clone();
        let probe = resolved_input.clone();
        let (target, metadata) =
            tokio::task::spawn_blocking(move || Self::locate_file(&root, &probe))
                .await
                .map_err(|error| {
                    failure(
                        "gateway/internal",
                        format!("filesystem worker failed: {error}"),
                    )
                })??;
        let (offset, data, eof) = match window {
            Some((offset, length)) => {
                use tokio::io::AsyncSeekExt;
                let mut file = tokio::fs::File::open(&target).await.map_err(|error| {
                    failure_at(
                        "workspace-file/not-found",
                        format!("cannot open \"{path}\": {error}"),
                        &path,
                    )
                })?;
                file.seek(std::io::SeekFrom::Start(offset))
                    .await
                    .map_err(|error| {
                        failure_at(
                            "workspace-file/not-found",
                            format!("cannot seek \"{path}\": {error}"),
                            &path,
                        )
                    })?;
                let mut data = Vec::new();
                let mut take = file.take(length);
                take.read_to_end(&mut data).await.map_err(|error| {
                    failure_at(
                        "workspace-file/not-found",
                        format!("cannot read \"{path}\": {error}"),
                        &path,
                    )
                })?;
                let eof = offset + data.len() as u64 >= metadata.len();
                (offset, data, eof)
            }
            None => {
                if metadata.len() > self.config.max_file_bytes {
                    return Err(failure_at(
                        "workspace-file/too-large",
                        format!(
                            "\"{path}\" exceeds the {} byte full-file cap",
                            self.config.max_file_bytes
                        ),
                        &path,
                    ));
                }
                let data = tokio::fs::read(&target).await.map_err(|error| {
                    failure_at(
                        "workspace-file/not-found",
                        format!("cannot read \"{path}\": {error}"),
                        &path,
                    )
                })?;
                (0, data, true)
            }
        };
        Ok(WorkspaceFileBytes {
            stat: stat_of(&target, &metadata),
            offset,
            data,
            eof,
        })
    }

    /// Oracle `stat`: identity, version, and size without content.
    pub async fn stat(
        &self,
        workspace_root: PathBuf,
        path: String,
    ) -> Result<WorkspaceFileStat, RemoteFailure> {
        let probe = path.clone();
        let (target, metadata) =
            tokio::task::spawn_blocking(move || Self::locate_file(&workspace_root, &probe))
                .await
                .map_err(|error| {
                    failure(
                        "gateway/internal",
                        format!("filesystem worker failed: {error}"),
                    )
                })??;
        Ok(stat_of(&target, &metadata))
    }

    /// Oracle `list`: direct children of one workspace directory in stable
    /// name order, bounded by the entry cap. Directory targets are confined
    /// to the workspace.
    pub async fn list(
        &self,
        workspace_root: PathBuf,
        path: String,
    ) -> Result<dsh_api_workspace_files::units::u008b::WorkspaceDirectoryListing, RemoteFailure>
    {
        let root_real = resolve_path(&workspace_root, "")?;
        let target = resolve_path(&workspace_root, &path)?;
        let metadata = std::fs::metadata(&target).map_err(|_| {
            failure_at(
                "workspace-file/not-found",
                format!("no entry at \"{path}\""),
                &path,
            )
        })?;
        if !metadata.is_dir() {
            let kind = if metadata.is_file() { "file" } else { "other" };
            return Err(failure_at(
                "workspace-file/not-directory",
                format!("\"{path}\" is a {kind}"),
                &path,
            ));
        }
        if !contains(&root_real, &target) {
            return Err(failure_at(
                "workspace-file/outside-workspace",
                format!("\"{path}\" is outside the workspace"),
                &path,
            ));
        }
        let max_entries = self.config.max_entries;
        let listing = tokio::task::spawn_blocking(move || {
            let mut entries = Vec::new();
            let read = std::fs::read_dir(&target).map_err(|error| {
                failure_at(
                    "workspace-file/not-found",
                    format!("cannot list \"{path}\": {error}"),
                    &path,
                )
            })?;
            for child in read {
                let child = child.map_err(|error| {
                    failure(
                        "gateway/internal",
                        format!("directory iteration failed: {error}"),
                    )
                })?;
                let child_metadata = std::fs::metadata(child.path()).ok();
                let kind = match &child_metadata {
                    Some(metadata) if metadata.is_file() => WorkspaceEntryType::File,
                    Some(metadata) if metadata.is_dir() => WorkspaceEntryType::Directory,
                    _ => WorkspaceEntryType::Other,
                };
                entries.push(WorkspaceDirectoryEntry {
                    name: child.file_name().to_string_lossy().into_owned(),
                    kind,
                    size: child_metadata.map(|metadata| metadata.len()),
                });
            }
            // Workspace path relative to the root, `/`-joined on every platform.
            let relative = target
                .strip_prefix(&root_real)
                .ok()
                .filter(|value| !value.as_os_str().is_empty())
                .map(|value| {
                    value
                        .components()
                        .map(|component| component.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/")
                })
                .unwrap_or_default();
            Ok::<_, RemoteFailure>(list_directory(&relative, entries, max_entries))
        })
        .await
        .map_err(|error| {
            failure(
                "gateway/internal",
                format!("filesystem worker failed: {error}"),
            )
        })??;
        Ok(listing)
    }

    /// Oracle `search`: file discovery through the packaged ripgrep
    /// subprocess, projected by the shared bounded shallow-first matcher.
    /// With `below` only that folder of the workspace is searched, and paths
    /// are relative to it. A missing packaged binary rejects as `search-failed`, exactly
    /// the oracle's behavior when the subprocess provider cannot execute rg.
    pub async fn search(
        &self,
        workspace_root: PathBuf,
        below: Option<String>,
        request: WorkspaceFileSearchRequest,
    ) -> Result<WorkspaceFileSearchResult, RemoteFailure> {
        let query = request.query.trim().to_owned();
        if query.is_empty() {
            return Err(bad_request("query must not be blank"));
        }
        let root_real = resolve_path(&workspace_root, "")?;
        let metadata = std::fs::metadata(&root_real).map_err(|_| {
            failure_at(
                "workspace-file/not-found",
                format!("no entry at \"{}\"", workspace_root.display()),
                &workspace_root.display().to_string(),
            )
        })?;
        if !metadata.is_dir() {
            return Err(failure_at(
                "workspace-file/not-directory",
                format!("\"{}\" is not a directory", workspace_root.display()),
                &workspace_root.display().to_string(),
            ));
        }
        let searched = match below {
            None => root_real,
            Some(path) => {
                let target = resolve_path(&workspace_root, &path)?;
                let metadata = std::fs::metadata(&target).map_err(|_| {
                    failure_at("workspace-file/not-found", format!("no entry at \"{path}\""), &path)
                })?;
                if !metadata.is_dir() {
                    let kind = if metadata.is_file() { "file" } else { "other" };
                    return Err(failure_at(
                        "workspace-file/not-directory",
                        format!("\"{path}\" is a {kind}"),
                        &path,
                    ));
                }
                if !contains(&root_real, &target) {
                    return Err(failure_at(
                        "workspace-file/outside-workspace",
                        format!("\"{path}\" is outside the workspace"),
                        &path,
                    ));
                }
                target
            }
        };
        let exclusion = |excluded: &str| {
            let literal: String = excluded
                .chars()
                .flat_map(|ch| {
                    if matches!(ch, '\\' | '*' | '?' | '[' | ']' | '{' | '}' | '!') {
                        vec!['\\', ch]
                    } else {
                        vec![ch]
                    }
                })
                .collect();
            format!(
                "--glob=!{}{literal}",
                if excluded.contains('/') { "/" } else { "" }
            )
        };
        let mut argv: Vec<std::ffi::OsString> = vec![
            "--files".into(),
            "--sort=path".into(),
            "--null".into(),
            "--path-separator=/".into(),
        ];
        if request.include_hidden {
            argv.push("--hidden".into());
        }
        if !request.respect_gitignore {
            argv.push("--no-ignore".into());
        }
        for name in dsh_api_workspace_files::units::u008b::VCS_NAMES {
            argv.push(exclusion(name).into());
        }
        for excluded in &request.excluded_paths {
            argv.push(exclusion(excluded).into());
        }
        let max_entries = self.config.search_max_entries;
        let search = async {
            let handle = dsh_util_ripgrep::units::u075b::spawn_ripgrep(
                dsh_util_ripgrep::units::u075b::RipgrepSpawnSpec {
                    argv,
                    cwd: Some(searched),
                },
            )
            .await
            .map_err(|error| {
                failure(
                    "workspace-file/search-failed",
                    format!("Could not launch workspace file search: {error}"),
                )
            })?;
            let mut files = Vec::new();
            let mut overflow = false;
            let run = dsh_util_ripgrep::units::u075b::read_ripgrep_lines(handle, b'\0', |path| {
                if files.len() >= max_entries {
                    overflow = true;
                    return false;
                }
                files.push(path);
                true
            })
            .await
            .map_err(|error| {
                failure(
                    "workspace-file/search-failed",
                    format!("Could not read workspace file search output: {error}"),
                )
            })?;
            let code = run.status.code();
            if !run.stopped && !matches!(code, Some(0 | 1 | 2)) {
                return Err(failure(
                    "workspace-file/search-failed",
                    format!("Workspace file search exited with status {}", run.status),
                ));
            }
            let mut result = search_listed_files(
                files,
                &query,
                &request.excluded_paths,
                self.config.search_max_results,
                max_entries,
            );
            result.incomplete = result.incomplete || run.stopped || overflow || code == Some(2);
            Ok(result)
        };
        match tokio::time::timeout(self.config.search_timeout, search).await {
            Ok(result) => result,
            Err(_) => Err(failure(
                "workspace-file/search-failed",
                "Workspace file search timed out; narrow the workspace or increase search.timeoutMs",
            )),
        }
    }

    /// Oracle `changes`: `ready` once the target watch is active, then current
    /// metadata for live invalidations. Directory targets watch their direct
    /// entries non-recursively; file targets watch the parent and match only
    /// the exact path, preserving recreation behavior for missing files. The
    /// watcher is owned by the returned stream and dropped with it.
    pub fn changes(
        &self,
        workspace_root: PathBuf,
        path: String,
        signal: dsh_api_gateway::units::u001::types::CancelToken,
    ) -> Result<
        std::pin::Pin<
            Box<dyn futures::Stream<Item = Result<Option<Value>, RemoteFailure>> + Send + 'static>,
        >,
        RemoteFailure,
    > {
        use futures::StreamExt;
        let root_real = resolve_path(&workspace_root, "")?;
        let target = resolve_path(&workspace_root, &path)?;
        let directory = std::fs::metadata(&target)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        if directory && !contains(&root_real, &target) {
            return Err(failure_at(
                "workspace-file/outside-workspace",
                format!("\"{path}\" is outside the workspace"),
                &path,
            ));
        }
        let watch_root = if directory {
            target.clone()
        } else {
            target
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| target.clone())
        };
        let (sender, mut receiver) = tokio::sync::mpsc::channel::<()>(1);
        // Capacity one coalesces: one queued wake represents every raw event
        // since the last drain, so host memory never grows with event volume.
        let callback_target = target.clone();
        let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            if let Ok(event) = result {
                let dominated = event.paths.iter().any(|observed| {
                    observed == callback_target.as_path()
                        || (directory && observed.parent() == Some(callback_target.as_path()))
                });
                if dominated {
                    let _ = sender.try_send(());
                }
            }
        })
        .map_err(|error| {
            failure(
                "workspace-file/watch-unsupported",
                format!("filesystem watch unavailable: {error}"),
            )
        })?;
        let mut watcher = watcher;
        notify::Watcher::watch(
            &mut watcher,
            &watch_root,
            notify::RecursiveMode::NonRecursive,
        )
        .map_err(|error| {
            failure(
                "workspace-file/watch-unsupported",
                format!("cannot watch \"{path}\": {error}"),
            )
        })?;
        let absolute = target.to_string_lossy().into_owned();
        let stream = async_stream::stream! {
            // RAII: the watcher lives inside the stream state and its OS handles
            // close when the generation future is dropped or cancelled.
            let _watcher = watcher;
            if signal.is_cancelled() { return; }
            yield serde_json::to_value(WorkspaceFileWatchFrame::Ready)
                .map(Some)
                .map_err(|error| failure("gateway/internal", error.to_string()));
            loop {
                tokio::select! {
                    _ = signal.wait() => return,
                    wake = receiver.recv() => {
                        if wake.is_none() { return; }
                        let frame = match std::fs::metadata(&target) {
                            Ok(metadata) => WorkspaceFileWatchFrame::Change {
                                change: WorkspaceFileChange::Changed {
                                    absolute_path: absolute.clone(),
                                    version: version_of(&metadata),
                                },
                            },
                            Err(_) => WorkspaceFileWatchFrame::Change {
                                change: WorkspaceFileChange::Absent {
                                    absolute_path: absolute.clone(),
                                    absent: true,
                                },
                            },
                        };
                        yield serde_json::to_value(frame)
                            .map(Some)
                            .map_err(|error| failure("gateway/internal", error.to_string()));
                    }
                }
            }
        };
        Ok(stream.boxed())
    }
}

/// Optional line-window payload of `read`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageRange {
    pub offset: Option<u64>,
    pub limit: Option<u64>,
}

/// Optional byte-window payload of `readBytes`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ByteReadOptions {
    pub range: Option<WorkspaceByteRange>,
    pub base_file: Option<String>,
}
