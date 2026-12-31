//! Host-side workspace service facades, access-filtered feed projection, and
//! directory picker/default-directory algorithms.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use dsh_util_native_command::units::u082c::{
    NativeCommandRunner, NativeCommandSignal, TokioNativeCommandRunner, WindowVisibility,
};

use super::types::*;

/// Access decision for one workspace/session resource pair.
pub trait WorkspaceAccess: Send + Sync {
    fn allows_workspace(&self, workspace_id: &str) -> bool;
    fn allows_session(&self, session_id: &str) -> bool;
}

pub struct AllowAllWorkspaceAccess;
impl WorkspaceAccess for AllowAllWorkspaceAccess {
    fn allows_workspace(&self, _: &str) -> bool {
        true
    }
    fn allows_session(&self, _: &str) -> bool {
        true
    }
}

/// Workspace-store facade owned by the workspace entity package.
pub trait WorkspaceStoreFacade: Send + Sync {
    fn baseline(&self) -> WorkspaceBaseline;
    fn create(&self, path: &str) -> Result<WorkspaceCreateValue, String>;
    fn initialize_default(&self, path: &str) -> Result<Option<WorkspaceValue>, String>;
    fn rename(&self, workspace_id: &str, title: &str) -> Result<WorkspaceValue, String>;
    fn delete(&self, workspace_id: &str) -> Result<WorkspaceDeleteValue, String>;
    fn insert_before(
        &self,
        workspace_id: &str,
        before_workspace_id: Option<&str>,
    ) -> Result<WorkspaceOrderValue, String>;
    fn insert_session_before(
        &self,
        workspace_id: &str,
        session_id: &str,
        before_session_id: Option<&str>,
    ) -> Result<WorkspaceValue, String>;
    fn archive_session(
        &self,
        session_id: &str,
        stop_activity: Option<bool>,
    ) -> Result<WorkspaceArchiveValue, String>;
    fn unarchive_session(&self, session_id: &str) -> Result<WorkspaceArchiveValue, String>;
    fn pin_session(&self, session_id: &str) -> Result<WorkspacePinValue, String>;
    fn unpin_session(&self, session_id: &str) -> Result<WorkspacePinValue, String>;
}

/// Filter one complete baseline for a principal. Invisible workspaces vanish;
/// invisible sessions vanish inside visible workspaces. When every visible
/// workspace disappears, the caller emits `replace` rather than incremental
/// removal so hidden removals cannot be inferred.
pub fn filter_baseline(
    baseline: &WorkspaceBaseline,
    access: &dyn WorkspaceAccess,
) -> WorkspaceBaseline {
    WorkspaceBaseline {
        environments: baseline
            .items
            .iter()
            .filter(|workspace| access.allows_workspace(&workspace.workspace_id))
            .map(WorkspaceView::environment)
            .collect(),
        items: baseline
            .items
            .iter()
            .filter(|workspace| access.allows_workspace(&workspace.workspace_id))
            .map(|workspace| {
                let mut workspace = workspace.clone();
                workspace
                    .session_ids
                    .retain(|session| access.allows_session(session));
                workspace
            })
            .collect(),
        archived_session_ids: baseline
            .archived_session_ids
            .iter()
            .filter(|id| access.allows_session(id))
            .cloned()
            .collect(),
        pinned_session_ids: baseline
            .pinned_session_ids
            .iter()
            .filter(|id| access.allows_session(id))
            .cloned()
            .collect(),
    }
}

/// Project one workspace upsert through access. Invisibility is a removal.
pub fn filter_workspace_upsert(
    workspace: &WorkspaceView,
    access: &dyn WorkspaceAccess,
) -> WorkspaceFollowFrame {
    if !access.allows_workspace(&workspace.workspace_id) {
        return WorkspaceFollowFrame::Remove {
            workspace_id: workspace.workspace_id.clone(),
        };
    }
    let mut filtered = workspace.clone();
    filtered
        .session_ids
        .retain(|session| access.allows_session(session));
    WorkspaceFollowFrame::Upsert {
        workspace: Box::new(filtered),
    }
}

/// Filter an order frame to visible workspaces while preserving relative order.
pub fn filter_workspace_order(
    ids: &[WorkspaceId],
    access: &dyn WorkspaceAccess,
) -> Vec<WorkspaceId> {
    ids.iter()
        .filter(|id| access.allows_workspace(id))
        .cloned()
        .collect()
}

/// Leaf directory name of the first-use Workspace under
/// `<Documents>/deepseek-harness`.
pub const DEFAULT_WORKSPACE_DIRECTORY: &str = "default-workspace";

fn host_platform_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "win32"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        std::env::consts::OS
    }
}

fn windows_separator(byte: u8) -> bool {
    byte == b'/' || byte == b'\\'
}

fn windows_fully_qualified(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && windows_separator(bytes[2])
    {
        return true;
    }
    if bytes.len() < 5 || !windows_separator(bytes[0]) || !windows_separator(bytes[1]) {
        return false;
    }
    let mut index = 2;
    let server_start = index;
    while index < bytes.len() && !windows_separator(bytes[index]) {
        index += 1;
    }
    if index == server_start || index == bytes.len() {
        return false;
    }
    while index < bytes.len() && windows_separator(bytes[index]) {
        index += 1;
    }
    index < bytes.len()
}

fn normalize_posix(path: &str) -> String {
    let mut segments = Vec::new();
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            segments.pop();
        } else {
            segments.push(segment);
        }
    }
    if segments.is_empty() {
        "/".into()
    } else {
        format!("/{}", segments.join("/"))
    }
}

fn normalize_windows(path: &str) -> String {
    let path = path.replace('/', "\\");
    let root_len = if path.as_bytes().get(1) == Some(&b':') {
        3
    } else if path.starts_with("\\\\") {
        let mut seen = 0;
        let mut root = 0;
        for (index, byte) in path.as_bytes().iter().enumerate().skip(2) {
            if *byte == b'\\' {
                seen += 1;
                if seen == 2 {
                    root = index + 1;
                    break;
                }
            }
        }
        root.max(2)
    } else {
        0
    };
    let (root, rest) = path.split_at(root_len.min(path.len()));
    let mut segments = Vec::new();
    for segment in rest.split('\\') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            segments.pop();
        } else {
            segments.push(segment);
        }
    }
    if segments.is_empty() {
        root.trim_end_matches('\\').to_owned() + "\\"
    } else {
        format!("{}{}", root, segments.join("\\"))
    }
}

/// Validate a configured or OS-returned Documents path without resolving it
/// against the process cwd. Platform spellings follow Node's `process.platform`.
pub fn validate_documents_directory_on(directory: &str, platform: &str) -> Result<String, String> {
    let qualified = if platform == "win32" {
        windows_fully_qualified(directory)
    } else {
        directory.starts_with('/')
    };
    if !qualified {
        return Err(format!(
            "Documents directory must be fully qualified: '{directory}'"
        ));
    }
    Ok(if platform == "win32" {
        normalize_windows(directory)
    } else {
        normalize_posix(directory)
    })
}

/// Validate a Documents path for the current host platform.
pub fn validate_documents_directory(directory: &str) -> Result<String, String> {
    validate_documents_directory_on(directory, host_platform_name())
}

/// Platform observations replaceable in directory-resolution tests.
#[derive(Default)]
pub struct DocumentsDirectoryInternals {
    pub platform: Option<&'static str>,
    pub home: Option<String>,
    pub run: Option<Arc<dyn NativeCommandRunner>>,
}

fn documents_command(platform: &str) -> Result<(&'static str, Vec<String>), String> {
    match platform {
        "darwin" => Ok((
            "osascript",
            vec![
                "-e".into(),
                "POSIX path of (path to documents folder from user domain without folder creation)"
                    .into(),
            ],
        )),
        "win32" => Ok((
            "powershell.exe",
            vec![
                "-NoLogo".into(),
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-Command".into(),
                "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); [Environment]::GetFolderPath([Environment+SpecialFolder]::MyDocuments, [Environment+SpecialFolderOption]::DoNotVerify)".into(),
            ],
        )),
        "linux" => Ok(("xdg-user-dir", vec!["DOCUMENTS".into()])),
        other => Err(format!(
            "system Documents directory is unavailable on {other}"
        )),
    }
}

fn join_default_workspace(documents: &str, platform: &str) -> String {
    if platform == "win32" {
        format!(
            "{}\\deepseek-harness\\{DEFAULT_WORKSPACE_DIRECTORY}",
            documents.trim_end_matches('\\')
        )
    } else {
        format!(
            "{}/deepseek-harness/{DEFAULT_WORKSPACE_DIRECTORY}",
            documents.trim_end_matches('/')
        )
    }
}

/// Resolve the first-use directory on the Host without creating files.
pub async fn default_workspace_directory_with_internals(
    documents_directory: Option<&str>,
    signal: &NativeCommandSignal,
    lookup_timeout: Duration,
    internals: DocumentsDirectoryInternals,
) -> Result<String, String> {
    signal.throw_if_aborted().map_err(|error| error.message)?;
    let platform = internals.platform.unwrap_or_else(host_platform_name);
    let lookup = async {
        let mut directory = if let Some(directory) = documents_directory {
            directory.to_owned()
        } else {
            let (command, args) = documents_command(platform)?;
            let runner;
            let system;
            if let Some(injected) = internals.run {
                runner = injected;
            } else {
                system = Arc::new(TokioNativeCommandRunner);
                runner = system;
            }
            let output = runner
                .run(command, &args, signal, WindowVisibility::Hidden)
                .await
                .map_err(|error| error.message)?;
            let directory = output.stdout.trim_end_matches(['\r', '\n']).to_owned();
            let home = internals.home.or_else(|| {
                std::env::var_os("HOME").map(|home| home.to_string_lossy().into_owned())
            });
            if directory.is_empty()
                || platform == "linux"
                    && Some(normalize_posix(&directory)) == home.map(|home| normalize_posix(&home))
            {
                return Err("system Documents directory is unavailable".into());
            }
            directory
        };
        directory = validate_documents_directory_on(&directory, platform)?;
        signal.throw_if_aborted().map_err(|error| error.message)?;
        Ok(join_default_workspace(&directory, platform))
    };
    tokio::select! {
        result = lookup => result,
        () = signal.cancelled() => Err(signal.reason().unwrap_or_else(|| "The operation was aborted".into())),
        () = tokio::time::sleep(lookup_timeout) => Err("The operation was aborted due to timeout".into()),
    }
}

/// Resolve the first-use directory using the host platform's Documents lookup.
pub async fn default_workspace_directory(
    documents_directory: Option<&str>,
    signal: &NativeCommandSignal,
    lookup_timeout: Duration,
) -> Result<String, String> {
    default_workspace_directory_with_internals(
        documents_directory,
        signal,
        lookup_timeout,
        DocumentsDirectoryInternals::default(),
    )
    .await
}

fn hidden_name(name: &str) -> bool {
    name.starts_with('.')
}

fn breadcrumbs(path: &Path, home: &str) -> Vec<DirectoryEntry> {
    let mut rows = Vec::new();
    let mut cursor = Some(path);
    while let Some(current) = cursor {
        let raw = current.to_string_lossy().into_owned();
        let name = if raw == home {
            "~".into()
        } else {
            current
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| raw.clone())
        };
        rows.push(DirectoryEntry {
            name,
            path: raw,
            hidden: false,
        });
        cursor = current.parent();
    }
    rows.reverse();
    rows
}

/// List one directory level for the in-page picker: directories only, stable
/// case-insensitive name order, hidden entries included but marked, and any
/// entries above the cap dropped with `truncated`.
pub async fn list_directory_picker(
    path: &Path,
    home: &str,
    max_entries: usize,
) -> Result<DirectoryListing, String> {
    let mut read = tokio::fs::read_dir(path)
        .await
        .map_err(|error| format!("cannot list directory {}: {error}", path.display()))?;
    let mut entries = Vec::new();
    let mut truncated = false;
    while let Some(entry) = read.next_entry().await.map_err(|error| error.to_string())? {
        let file_type = entry.file_type().await.map_err(|error| error.to_string())?;
        if !file_type.is_dir() {
            continue;
        }
        if entries.len() == max_entries {
            truncated = true;
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        entries.push(DirectoryEntry {
            hidden: hidden_name(&name),
            name,
            path: entry.path().to_string_lossy().into_owned(),
        });
    }
    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(DirectoryListing {
        path: path.to_string_lossy().into_owned(),
        home: home.into(),
        crumbs: breadcrumbs(path, home),
        entries,
        truncated,
    })
}

/// Normalize one picker selection. `~` expands only as a complete first path
/// component; later tilde text stays literal.
pub fn normalize_picker_path(input: &str, home: &str, cwd: &Path) -> PathBuf {
    let expanded = if input == "~" {
        home.to_string()
    } else if let Some(rest) = input.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else {
        input.into()
    };
    let path = PathBuf::from(expanded);
    if path.is_absolute() {
        path
    } else {
        cwd.join(path)
    }
}

/// Session activity admission: any live activity blocks archival unless the
/// caller explicitly asked to stop it.
pub fn archive_admission(
    activities: &[SessionActivity],
    stop_activity: Option<bool>,
) -> Result<(), String> {
    if stop_activity == Some(true) || activities.is_empty() {
        return Ok(());
    }
    let mut kinds = HashSet::new();
    for activity in activities {
        kinds.insert(activity.kind.clone());
    }
    Err(format!(
        "session has active work: {}",
        kinds.into_iter().collect::<Vec<_>>().join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn access_filters_nested_sessions() {
        let baseline = WorkspaceBaseline {
            items: vec![WorkspaceView {
                workspace_id: "w".into(),
                default_environment_id: "w".into(),
                path: "/x".into(),
                title: "x".into(),
                session_ids: vec!["a".into(), "b".into()],
                created_at: "1".into(),
                updated_at: "2".into(),
                other_folders: Vec::new(),
            }],
            environments: Vec::new(),
            archived_session_ids: vec!["a".into(), "b".into()],
            pinned_session_ids: vec!["b".into()],
        };
        struct A;
        impl WorkspaceAccess for A {
            fn allows_workspace(&self, _: &str) -> bool {
                true
            }
            fn allows_session(&self, id: &str) -> bool {
                id == "a"
            }
        }
        let filtered = filter_baseline(&baseline, &A);
        assert_eq!(filtered.items[0].session_ids, vec!["a"]);
        assert_eq!(filtered.archived_session_ids, vec!["a"]);
        assert!(filtered.pinned_session_ids.is_empty());
    }

    #[tokio::test]
    async fn default_workspace_uses_documents_product_leaf() {
        let path = default_workspace_directory_with_internals(
            Some("/host/Documents/../Documents/"),
            &NativeCommandSignal::new(),
            Duration::from_secs(1),
            DocumentsDirectoryInternals {
                platform: Some("darwin"),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(path, "/host/Documents/deepseek-harness/default-workspace");
    }

    #[tokio::test]
    async fn default_workspace_rejects_unqualified_and_linux_home_documents() {
        let relative = default_workspace_directory_with_internals(
            Some("Documents"),
            &NativeCommandSignal::new(),
            Duration::from_secs(1),
            DocumentsDirectoryInternals {
                platform: Some("darwin"),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
        assert!(relative.contains("fully qualified"));

        struct HomeRunner;
        #[async_trait::async_trait]
        impl NativeCommandRunner for HomeRunner {
            async fn run(
                &self,
                _: &str,
                _: &[String],
                _: &NativeCommandSignal,
                _: WindowVisibility,
            ) -> Result<
                dsh_util_native_command::units::u082c::CommandOutput,
                dsh_util_native_command::units::u082c::NativeCommandError,
            > {
                Ok(dsh_util_native_command::units::u082c::CommandOutput {
                    stdout: "/home/devin\n".into(),
                    stderr: String::new(),
                })
            }
        }
        let home = default_workspace_directory_with_internals(
            None,
            &NativeCommandSignal::new(),
            Duration::from_secs(1),
            DocumentsDirectoryInternals {
                platform: Some("linux"),
                home: Some("/home/devin".into()),
                run: Some(Arc::new(HomeRunner)),
            },
        )
        .await
        .unwrap_err();
        assert_eq!(home, "system Documents directory is unavailable");

        let explicit = default_workspace_directory_with_internals(
            Some("/home/devin"),
            &NativeCommandSignal::new(),
            Duration::from_secs(1),
            DocumentsDirectoryInternals {
                platform: Some("linux"),
                home: Some("/home/devin".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(explicit, "/home/devin/deepseek-harness/default-workspace");
    }

    #[tokio::test]
    async fn default_workspace_uses_platform_lookup_command_output() {
        struct FakeRunner;
        #[async_trait::async_trait]
        impl NativeCommandRunner for FakeRunner {
            async fn run(
                &self,
                command: &str,
                args: &[String],
                signal: &NativeCommandSignal,
                window: WindowVisibility,
            ) -> Result<
                dsh_util_native_command::units::u082c::CommandOutput,
                dsh_util_native_command::units::u082c::NativeCommandError,
            > {
                assert_eq!(command, "xdg-user-dir");
                assert_eq!(args, &["DOCUMENTS".to_owned()]);
                assert!(!signal.is_aborted());
                assert_eq!(window, WindowVisibility::Hidden);
                Ok(dsh_util_native_command::units::u082c::CommandOutput {
                    stdout: "/home/devin/Documents\n".into(),
                    stderr: String::new(),
                })
            }
        }
        let path = default_workspace_directory_with_internals(
            None,
            &NativeCommandSignal::new(),
            Duration::from_secs(1),
            DocumentsDirectoryInternals {
                platform: Some("linux"),
                home: Some("/home/devin".into()),
                run: Some(Arc::new(FakeRunner)),
            },
        )
        .await
        .unwrap();
        assert_eq!(
            path,
            "/home/devin/Documents/deepseek-harness/default-workspace"
        );
    }

    #[tokio::test]
    async fn default_workspace_honors_cancellation() {
        let signal = NativeCommandSignal::new();
        signal.abort_with_reason("stop");
        let error = default_workspace_directory_with_internals(
            Some("/host/Documents"),
            &signal,
            Duration::from_secs(1),
            DocumentsDirectoryInternals {
                platform: Some("darwin"),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error, "stop");
    }
}
