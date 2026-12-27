//! Migration unit `u008b` for `packages/api/workspace-files`.
//!
//! Implements the `workspaceFiles` wire vocabulary, bounded streaming text
//! pages and byte windows, workspace-relative directory/search semantics,
//! and the `fs/observed` projection behind `changes`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dsh_prelude::serde::{Deserialize, Serialize};

mod feed;
pub use feed::{WorkspaceChangeFeed, WorkspaceWatch, WorkspaceWatchGuard};

/// One failure of the `workspaceFiles` service.
///
/// `code` is the wire code the oracle throws; `details` renders exactly the
/// detail keys that code carries, so the Remote boundary never invents or drops
/// one. `path`, `limit` and `kind` are the values those details are built from.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
#[error("{detail}")]
pub struct WorkspaceFileError {
    pub code: &'static str,
    pub detail: String,
    pub path: String,
    pub limit: Option<u64>,
    pub kind: Option<&'static str>,
}
impl WorkspaceFileError {
    pub fn new(code: &'static str, detail: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
            path: path.into(),
            limit: None,
            kind: None,
        }
    }
    pub fn too_large(path: impl Into<String>, limit: u64, offset: u64, last: u64) -> Self {
        let path = path.into();
        Self {
            code: "workspace-file/too-large",
            detail: format!("lines {offset}-{last} of \"{path}\" exceed the {limit} byte cap"),
            path,
            limit: Some(limit),
            kind: None,
        }
    }
    /// The failure with the detail keys its wire code declares.
    ///
    /// Gateway codes carry none; the file-domain codes carry the path, and the
    /// two kind-bearing refusals add the kind the caller reported.
    pub fn details(&self) -> dsh_prelude::serde_json::Map<String, dsh_prelude::serde_json::Value> {
        use dsh_prelude::serde_json::{Map, Value, json};
        let mut details = Map::new();
        if self.code.starts_with("gateway/") {
            return details;
        }
        details.insert("path".to_owned(), Value::String(self.path.clone()));
        if let Some(limit) = self.limit {
            details.insert("limit".to_owned(), json!(limit));
        }
        if let Some(kind) = self.kind {
            details.insert("kind".to_owned(), Value::String(kind.to_owned()));
        }
        details
    }

    /// `workspace-file/not-found`: no entry exists at that path.
    pub fn not_found(path: impl Into<String>) -> Self {
        let path = path.into();
        Self::new("workspace-file/not-found", format!("no entry at \"{path}\""), path)
    }

    /// `workspace-file/not-regular-file`: the path exists but has no text to read.
    pub fn not_regular_file(path: impl Into<String>, kind: &'static str) -> Self {
        let path = path.into();
        Self {
            code: "workspace-file/not-regular-file",
            detail: format!("\"{path}\" is a {kind}"),
            path,
            limit: None,
            kind: Some(kind),
        }
    }

    /// `workspace-file/not-directory`: the path has no children to list.
    pub fn not_directory(path: impl Into<String>, kind: &'static str) -> Self {
        let path = path.into();
        Self {
            code: "workspace-file/not-directory",
            detail: format!("\"{path}\" is a {kind}"),
            path,
            limit: None,
            kind: Some(kind),
        }
    }

    /// `workspace-file/outside-workspace`: a directory target escaped the root.
    pub fn outside_workspace(path: impl Into<String>) -> Self {
        let path = path.into();
        Self::new(
            "workspace-file/outside-workspace",
            format!("\"{path}\" is outside the workspace"),
            path,
        )
    }

    /// `workspace-file/not-text`: the bytes are not a decodable page.
    pub fn not_text(path: impl Into<String>, reason: &str) -> Self {
        let path = path.into();
        Self::new("workspace-file/not-text", format!("\"{path}\" {reason}"), path)
    }

    /// `workspace-file/watch-unsupported`: the provider cannot watch this target.
    pub fn watch_unsupported(path: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new("workspace-file/watch-unsupported", detail, path)
    }

    /// `workspace-file/search-failed`: the search could not run or timed out.
    pub fn search_failed(detail: impl Into<String>) -> Self {
        Self::new("workspace-file/search-failed", detail, "")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileStat {
    pub absolute_path: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceFileRange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileText {
    #[serde(flatten)]
    pub stat: WorkspaceFileStat,
    pub offset: u64,
    pub text: String,
    pub lines: u64,
    pub eof: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceByteRange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceByteReadOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<WorkspaceByteRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileBytes {
    #[serde(flatten)]
    pub stat: WorkspaceFileStat,
    pub offset: u64,
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
    pub eof: bool,
}

/// Header-derived file resolution context for one Session identity, mirroring
/// the oracle `WorkspaceFileScope` host type. `workspaceRoot` is the root the
/// Session's file listings are confined to; it is never parsed by the wire
/// vocabulary itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileScope {
    pub session_id: String,
    pub workspace_root: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceEntryType {
    File,
    Directory,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDirectoryEntry {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: WorkspaceEntryType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDirectoryListing {
    pub path: String,
    pub entries: Vec<WorkspaceDirectoryEntry>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileSearchRequest {
    pub query: String,
    #[serde(default)]
    pub excluded_paths: Vec<String>,
    #[serde(default)]
    pub include_hidden: bool,
    #[serde(default = "default_true")]
    pub respect_gitignore: bool,
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceFileSearchMatch {
    pub path: String,
    #[serde(rename = "type")]
    pub kind: WorkspaceEntryType,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceFileSearchResult {
    pub matches: Vec<WorkspaceFileSearchMatch>,
    pub truncated: bool,
    pub incomplete: bool,
}

/// Oracle wire shape: a present target carries its stat version; an absent
/// target carries `absent: true`. Untagged keeps the wire flat exactly like
/// the TypeScript union.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum WorkspaceFileChange {
    Changed {
        absolute_path: String,
        version: String,
    },
    Absent {
        absolute_path: String,
        absent: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum WorkspaceFileWatchFrame {
    Ready,
    Change { change: WorkspaceFileChange },
}

pub fn integer_at_least(value: u64, min: u64, name: &str) -> Result<u64, WorkspaceFileError> {
    if value < min {
        Err(WorkspaceFileError::new(
            "gateway/bad-request",
            format!("{name} must be a safe integer of at least {min}"),
            "",
        ))
    } else {
        Ok(value)
    }
}

/// Cut lines `offset..offset+limit-1` from decoded text, stopping at the first
/// character past the page.
///
/// Lines before the page are counted, not kept, and the page is refused the
/// moment its bytes exceed `max_bytes`, so one giant line cannot grow memory
/// past the cap either. `lines` is `0` for a page past the last line and for an
/// empty file; `eof` reports whether the page reached the file's last line.
pub fn cut_page_text(
    input: &str,
    offset: u64,
    limit: u64,
    max_bytes: u64,
    path: &str,
) -> Result<(String, u64, bool), WorkspaceFileError> {
    integer_at_least(offset, 1, "offset")?;
    integer_at_least(limit, 1, "limit")?;
    let last = offset + limit - 1;
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut bytes = 0u64;
    let mut line_number = 1u64;
    let mut admit = |size: u64, offset: u64| -> Result<(), WorkspaceFileError> {
        bytes += size;
        if bytes > max_bytes {
            return Err(WorkspaceFileError::too_large(path, max_bytes, offset, last));
        }
        Ok(())
    };
    for character in input.chars() {
        if line_number > last {
            return Ok((lines.join("\n"), lines.len() as u64, false));
        }
        if character == '\n' {
            if line_number >= offset {
                if !lines.is_empty() {
                    admit(1, offset)?;
                }
                lines.push(std::mem::take(&mut current));
            }
            line_number += 1;
            continue;
        }
        if line_number >= offset {
            let mut buffer = [0u8; 4];
            admit(character.encode_utf8(&mut buffer).len() as u64, offset)?;
            current.push(character);
        }
    }
    // Only an in-page line can be pending here: earlier lines were never kept,
    // and a character past the page returned above.
    if !current.is_empty() {
        if !lines.is_empty() {
            admit(1, offset)?;
        }
        lines.push(current);
    }
    Ok((lines.join("\n"), lines.len() as u64, true))
}

/// Apply the page defaults and caps at the service, so no request carries them
/// implicitly. `limit` above the configured maximum is refused, never shortened.
pub fn resolve_page(
    range: &WorkspaceFileRange,
    max_lines: u64,
) -> Result<(u64, u64), WorkspaceFileError> {
    let offset = match range.offset {
        Some(offset) => integer_at_least(offset, 1, "offset")?,
        None => 1,
    };
    let limit = match range.limit {
        Some(limit) => integer_at_least(limit, 1, "limit")?,
        None => max_lines,
    };
    if limit > max_lines {
        return Err(WorkspaceFileError::new(
            "gateway/bad-request",
            format!("limit must be at most {max_lines}"),
            "",
        ));
    }
    Ok((offset, limit))
}

/// Apply the byte-window defaults and cap; a window above the cap is refused,
/// not shortened, because a silent cut reads as the whole window.
pub fn resolve_window(
    range: &WorkspaceByteRange,
    max_bytes: u64,
    path: &str,
) -> Result<(u64, u64), WorkspaceFileError> {
    let offset = match range.offset {
        Some(offset) => integer_at_least(offset, 0, "offset")?,
        None => 0,
    };
    let length = match range.length {
        Some(length) => integer_at_least(length, 1, "length")?,
        None => max_bytes,
    };
    if offset.checked_add(length).is_none() {
        return Err(WorkspaceFileError::new(
            "gateway/bad-request",
            "offset plus length must stay a safe integer",
            "",
        ));
    }
    if length > max_bytes {
        return Err(WorkspaceFileError {
            code: "workspace-file/too-large",
            detail: format!("{length} bytes of \"{path}\" exceed the {max_bytes} byte cap"),
            path: path.to_owned(),
            limit: Some(max_bytes),
            kind: None,
        });
    }
    Ok((offset, length))
}

/// The frame one observed invalidation publishes: the current version when the
/// target exists, absence when it does not, and the reader's failure unchanged.
pub fn change_frame(
    version: Result<Option<String>, WorkspaceFileError>,
    absolute_path: String,
) -> Result<WorkspaceFileWatchFrame, WorkspaceFileError> {
    match version? {
        Some(version) => Ok(WorkspaceFileWatchFrame::Change {
            change: WorkspaceFileChange::Changed {
                absolute_path,
                version,
            },
        }),
        None => Ok(WorkspaceFileWatchFrame::Change {
            change: WorkspaceFileChange::Absent {
                absolute_path,
                absent: true,
            },
        }),
    }
}

pub fn page_is_binary(text: &str) -> bool {
    text.contains('\0')
}

/// Read one raw byte window. A request for more than the cap is refused rather
/// than shortened; a complete read uses `max_file_bytes`.
pub fn cut_file_bytes(
    bytes: &[u8],
    range: Option<WorkspaceByteRange>,
    max_bytes: u64,
    max_file_bytes: u64,
    path: &str,
) -> Result<(u64, Vec<u8>, bool), WorkspaceFileError> {
    let (offset, length) = match range {
        Some(range) => (range.offset.unwrap_or(0), range.length.unwrap_or(max_bytes)),
        None => (0, max_file_bytes),
    };
    if length > max_bytes && range.is_some() {
        return Err(WorkspaceFileError::new(
            "workspace-file/too-large",
            format!("{length} bytes of \"{path}\" exceed the {max_bytes} byte cap"),
            path,
        ));
    }
    if range.is_none() && bytes.len() as u64 > max_file_bytes {
        return Err(WorkspaceFileError::new(
            "workspace-file/too-large",
            format!("\"{path}\" exceeds the {max_file_bytes} byte full-file cap"),
            path,
        ));
    }
    let start = usize::try_from(offset)
        .unwrap_or(usize::MAX)
        .min(bytes.len());
    let end = start
        .saturating_add(usize::try_from(length).unwrap_or(usize::MAX))
        .min(bytes.len());
    Ok((offset, bytes[start..end].to_vec(), end >= bytes.len()))
}

/// Workspace path of target relative to root using canonical `/` URI-style
/// paths; empty for the root itself.
pub fn workspace_path_of(root_url: &str, target_url: &str) -> String {
    fn strip(value: &str) -> &str {
        value
            .strip_prefix("file://")
            .unwrap_or(value)
            .trim_end_matches('/')
    }
    let root = strip(root_url);
    let target = strip(target_url);
    if target == root {
        return String::new();
    }
    target
        .strip_prefix(&format!("{root}/"))
        .unwrap_or(target)
        .replace('%', "%")
}

/// Resolve a workspace-relative path lexically and reject escape outside root.
pub fn resolve_workspace_child(
    root: &Path,
    workspace_path: &str,
) -> Result<PathBuf, WorkspaceFileError> {
    let mut out = root.to_path_buf();
    for part in workspace_path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains('\\') || part.contains('\0') {
            return Err(WorkspaceFileError::new(
                "workspace-file/outside-workspace",
                format!("\"{workspace_path}\" is outside the workspace"),
                workspace_path,
            ));
        }
        out.push(part);
    }
    Ok(out)
}

pub const VCS_NAMES: &[&str] = &[".git", ".svn", ".hg", ".bzr", ".jj", ".sl"];

/// Pure search projection over a bounded listed-file set. Directories are
/// inferred ancestors; matching uses lowercase names unless the query has `/`.
pub fn search_listed_files(
    files: impl IntoIterator<Item = String>,
    query: &str,
    excluded_paths: &[String],
    max_results: usize,
    max_entries: usize,
) -> WorkspaceFileSearchResult {
    let needle = query.trim().to_lowercase();
    let by_path = query.contains('/');
    let mut entries = BTreeMap::<String, WorkspaceEntryType>::new();
    let mut listed = 0usize;
    let mut incomplete = false;
    'files: for path in files {
        if listed == max_entries {
            incomplete = true;
            break;
        }
        listed += 1;
        let normalized = path.replace('\\', "/").trim_matches('/').to_string();
        if normalized.is_empty() {
            continue;
        }
        let mut parts: Vec<&str> = normalized.split('/').collect();
        if parts.iter().any(|part| VCS_NAMES.contains(part)) {
            continue;
        }
        for excluded in excluded_paths {
            if excluded.contains('/') {
                if normalized == *excluded || normalized.starts_with(&format!("{excluded}/")) {
                    continue 'files;
                }
            } else if parts.iter().any(|part| part == excluded) {
                continue 'files;
            }
        }
        let mut insert_match = |path: String, kind: WorkspaceEntryType| {
            let name = path.rsplit('/').next().unwrap_or(&path);
            if (if by_path {
                path.to_lowercase()
            } else {
                name.to_lowercase()
            })
            .contains(&needle)
            {
                entries.insert(path, kind);
            }
        };
        insert_match(normalized.clone(), WorkspaceEntryType::File);
        while parts.len() > 1 {
            parts.pop();
            insert_match(parts.join("/"), WorkspaceEntryType::Directory);
        }
    }
    let mut matches: Vec<_> = entries
        .into_iter()
        .map(|(path, kind)| WorkspaceFileSearchMatch { path, kind })
        .collect();
    matches.sort_by(|a, b| {
        let depth = a
            .path
            .matches('/')
            .count()
            .cmp(&b.path.matches('/').count());
        depth.then_with(|| a.path.cmp(&b.path))
    });
    let truncated = matches.len() > max_results;
    matches.truncate(max_results);
    WorkspaceFileSearchResult {
        matches,
        truncated,
        incomplete,
    }
}

/// Directory listing projection: backend-stable name order cut to the cap.
pub fn list_directory(
    path: &str,
    mut entries: Vec<WorkspaceDirectoryEntry>,
    max_entries: usize,
) -> WorkspaceDirectoryListing {
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    let truncated = entries.len() > max_entries;
    entries.truncate(max_entries);
    WorkspaceDirectoryListing {
        path: path.into(),
        entries,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_offsets_are_one_based() {
        let (text, lines, eof) = cut_page_text("a\nb\nc", 2, 1, 100, "x").unwrap();
        assert_eq!((text.as_str(), lines, eof), ("b", 1, false));
    }
    #[test]
    fn pages_count_lines_the_way_the_oracle_does() {
        // An empty file has no lines; a page past the last line is empty and not EOF.
        assert_eq!(cut_page_text("", 1, 5, 100, "x").unwrap(), (String::new(), 0, true));
        // A final newline terminates the last line instead of starting an empty one.
        assert_eq!(
            cut_page_text("a\nb\n", 1, 5, 100, "x").unwrap(),
            ("a\nb".to_owned(), 2, true)
        );
        // A blank line between two lines is a line.
        assert_eq!(
            cut_page_text("a\n\nb", 1, 5, 100, "x").unwrap(),
            ("a\n\nb".to_owned(), 3, true)
        );
        // The window is inclusive of its last line and reports whether it reached the file's.
        assert_eq!(
            cut_page_text("a\nb\nc", 1, 2, 100, "x").unwrap(),
            ("a\nb".to_owned(), 2, false)
        );
        assert_eq!(
            cut_page_text("a\nb\nc", 3, 5, 100, "x").unwrap(),
            ("c".to_owned(), 1, true)
        );
        // A page wholly past the last line holds nothing and reached EOF: only a
        // cut that stopped at a character past the page reports false.
        assert_eq!(
            cut_page_text("a\nb", 4, 5, 100, "x").unwrap(),
            (String::new(), 0, true)
        );
    }

    #[test]
    fn a_page_above_the_byte_cap_is_refused_with_the_oracle_text() {
        let error = cut_page_text("abcdef", 1, 1, 3, "a.txt").unwrap_err();
        assert_eq!(error.code, "workspace-file/too-large");
        assert_eq!(error.detail, "lines 1-1 of \"a.txt\" exceed the 3 byte cap");
        assert_eq!(error.limit, Some(3));
        // The separator between kept lines is charged to the page as well.
        let error = cut_page_text("ab\ncd", 1, 2, 4, "a.txt").unwrap_err();
        assert_eq!(error.detail, "lines 1-2 of \"a.txt\" exceed the 4 byte cap");
    }

    #[test]
    fn the_page_defaults_and_caps_are_applied_at_the_service() {
        assert_eq!(
            resolve_page(&WorkspaceFileRange { offset: None, limit: None }, 5_000).unwrap(),
            (1, 5_000)
        );
        assert_eq!(
            resolve_page(&WorkspaceFileRange { offset: Some(7), limit: Some(2) }, 5_000).unwrap(),
            (7, 2)
        );
        let error = resolve_page(&WorkspaceFileRange { offset: Some(0), limit: None }, 10)
            .unwrap_err();
        assert_eq!(error.code, "gateway/bad-request");
        assert_eq!(error.detail, "offset must be a safe integer of at least 1");
        let error = resolve_page(&WorkspaceFileRange { offset: None, limit: Some(11) }, 10)
            .unwrap_err();
        assert_eq!(error.detail, "limit must be at most 10");
    }

    #[test]
    fn byte_windows_default_and_refuse_above_the_cap() {
        assert_eq!(
            resolve_window(&WorkspaceByteRange { offset: None, length: None }, 16, "a.bin").unwrap(),
            (0, 16)
        );
        assert_eq!(
            resolve_window(&WorkspaceByteRange { offset: Some(4), length: Some(2) }, 16, "a.bin")
                .unwrap(),
            (4, 2)
        );
        let error =
            resolve_window(&WorkspaceByteRange { offset: None, length: Some(17) }, 16, "a.bin")
                .unwrap_err();
        assert_eq!(error.code, "workspace-file/too-large");
        assert_eq!(error.detail, "17 bytes of \"a.bin\" exceed the 16 byte cap");
        assert_eq!(error.limit, Some(16));
        let error = resolve_window(
            &WorkspaceByteRange { offset: Some(u64::MAX), length: Some(2) },
            16,
            "a.bin",
        )
        .unwrap_err();
        assert_eq!(error.detail, "offset plus length must stay a safe integer");
    }

    #[test]
    fn gateway_refusals_carry_no_details() {
        let error = integer_at_least(0, 1, "offset").unwrap_err();
        assert_eq!(error.detail, "offset must be a safe integer of at least 1");
        assert!(error.details().is_empty());
        assert_eq!(WorkspaceFileError::not_found("a").detail, "no entry at \"a\"");
        assert_eq!(
            WorkspaceFileError::not_directory("a", "file").details()["kind"],
            "file"
        );
        assert_eq!(
            WorkspaceFileError::outside_workspace("a").detail,
            "\"a\" is outside the workspace"
        );
    }

    #[test]
    fn search_infers_directories_shallow_first() {
        let result = search_listed_files(vec!["src/deep/file.rs".into()], "src", &[], 10, 10);
        assert_eq!(result.matches[0].path, "src");
    }

    #[test]
    fn failure_messages_match_oracle_text() {
        // Oracle packages/api/workspace-files/src/index.ts exact messages.
        let window = cut_file_bytes(
            b"x",
            Some(WorkspaceByteRange {
                offset: Some(0),
                length: Some(11),
            }),
            10,
            100,
            "a.txt",
        )
        .unwrap_err();
        assert_eq!(window.code, "workspace-file/too-large");
        assert_eq!(
            window.detail,
            "11 bytes of \"a.txt\" exceed the 10 byte cap"
        );
        let full = cut_file_bytes(&vec![0u8; 101], None, 10, 100, "a.txt").unwrap_err();
        assert_eq!(full.detail, "\"a.txt\" exceeds the 100 byte full-file cap");
        let escape = resolve_workspace_child(Path::new("/w"), "../x").unwrap_err();
        assert_eq!(escape.code, "workspace-file/outside-workspace");
        assert_eq!(escape.detail, "\"../x\" is outside the workspace");
    }
}
