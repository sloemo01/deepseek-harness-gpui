//! Host-desktop file actions behind `/api/present.host`, `/api/present.open` and
//! the `session/*WorkspacePath*` Remote methods, ported from the oracle's
//! `ui-deliverables/src/present-open.ts` and `SessionController`.

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_util_native_command::units::u082c::{
    NativeCommandSignal, NativeFileManager, PathOpenerInternals, can_open_native_path,
    native_file_applications, native_file_manager, open_native_associated_path,
    open_native_file_application, reveal_native_path,
};
use serde_json::{Value, json};

use crate::backend::bad_request;

/// Native file action selected by an explicit gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    Open,
    Reveal,
}

/// The name of this computer, as Node's `os.hostname()` gives it.
fn host_name() -> String {
    #[cfg(unix)]
    {
        let mut name = [0u8; 256];
        // SAFETY: the buffer is writable for the length passed.
        let read = unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len()) };
        let end = name.iter().position(|byte| *byte == 0).unwrap_or(name.len());
        if read == 0 && end > 0 {
            return String::from_utf8_lossy(&name[..end]).into_owned();
        }
    }
    std::env::var("COMPUTERNAME").ok().filter(|name| !name.is_empty()).unwrap_or_else(|| "localhost".to_owned())
}

/// `workspaceDesktop()`: host name, whether a native desktop is reachable, and
/// the file-manager behavior.
pub fn desktop() -> Value {
    let internals = PathOpenerInternals::default();
    let manager = native_file_manager(&internals);
    json!({
        "name": host_name(),
        "available": manager.is_some() && can_open_native_path(&internals),
        "fileManager": manager.map(|manager| match manager {
            NativeFileManager::Finder => "finder",
            NativeFileManager::Explorer => "explorer",
            NativeFileManager::Directory => "directory",
        }),
    })
}

/// Whether native handoff is available on this host.
pub fn available() -> bool {
    desktop()["available"] == json!(true)
}

/// The absolute, normalized form of a caller's Host path.
///
/// Fails with `gateway/bad-request` when the path is empty or cannot be resolved.
pub fn verified_path(path: &str) -> Result<String, RemoteFailure> {
    if path.is_empty() {
        return Err(bad_request("A non-empty file path is required"));
    }
    std::path::absolute(path)
        .ok()
        .and_then(|path| {
            crate::workspace_files::lexically_normalized(&path)
                .to_str()
                .map(str::to_owned)
        })
        .ok_or_else(|| bad_request("Path has no verified Host path"))
}

/// Oracle `verifyDesktopPath`: like [`verified_path`], and the path must name
/// its file directly. One that reaches it through a link is refused.
pub fn host_path(path: &str) -> Result<String, RemoteFailure> {
    let path = verified_path(path)?;
    let target = std::path::Path::new(&path);
    let real = target.ancestors().find_map(|ancestor| {
        let real = std::fs::canonicalize(ancestor).ok()?;
        Some(match target.strip_prefix(ancestor) {
            Ok(rest) if !rest.as_os_str().is_empty() => real.join(rest),
            _ => real,
        })
    });
    match real {
        Some(real) if real == target => Ok(path),
        _ => Err(bad_request("Path has no verified Host path")),
    }
}

/// `/api/changes.open` for one file of a change summary: the applications for
/// it if `list`, else it is opened or revealed. A refusal has its HTTP status.
pub async fn changed_file(
    cwd: &str,
    file: &str,
    list: bool,
    action: FileAction,
    application: Option<&str>,
) -> Result<Option<Value>, (u16, &'static str)> {
    let located = crate::workspace_files::WorkspaceFilesHost::locate_file(std::path::Path::new(cwd), file);
    let (path, _) = located.map_err(|_| (404, "Changed file unavailable."))?;
    let path = host_path(&path.to_string_lossy()).map_err(|_| (422, "Path has no verified Host path."))?;
    let done = if list {
        applications(&path).await.map(Some)
    } else {
        open(&path, action, application).await.map(|()| None)
    };
    done.map_err(|_| (500, "Changed file unavailable."))
}

/// Open or reveal one verified Host path.
pub async fn open(
    path: &str,
    action: FileAction,
    application: Option<&str>,
) -> Result<(), String> {
    let internals = PathOpenerInternals::default();
    let signal = NativeCommandSignal::new();
    let result = match (action, application) {
        (FileAction::Reveal, _) => reveal_native_path(path, &signal, &internals).await,
        (FileAction::Open, Some(application)) if std::path::Path::new(path).is_dir() => {
            return crate::directory_apps::open(path, application).await;
        }
        (FileAction::Open, Some(application)) => {
            open_native_file_application(path, application, &signal, &internals).await
        }
        (FileAction::Open, None) => open_native_associated_path(path, &signal, &internals).await,
    };
    result.map_err(|error| error.to_string())
}

/// Registered handlers of a file, or the installed catalog entries for a
/// directory.
pub async fn applications(path: &str) -> Result<Value, String> {
    if !available() {
        return Ok(json!([]));
    }
    if std::path::Path::new(path).is_dir() {
        return Ok(crate::directory_apps::applications().await);
    }
    let internals = PathOpenerInternals::default();
    let signal = NativeCommandSignal::new();
    native_file_applications(path, &signal, &internals)
        .await
        .map_err(|error| error.to_string())
        .and_then(|list| serde_json::to_value(list).map_err(|error| error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::{host_path, verified_path};

    #[test]
    fn a_path_through_a_link_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("file.txt"), "text").unwrap();
        std::os::unix::fs::symlink(root.join("file.txt"), root.join("link.txt")).unwrap();
        std::os::unix::fs::symlink(&root, root.join("folder")).unwrap();
        let ask = |name: &str| host_path(root.join(name).to_str().unwrap());
        assert_eq!(ask("file.txt").as_deref().ok(), root.join("file.txt").to_str());
        assert_eq!(ask("missing/file.txt").as_deref().ok(), root.join("missing/file.txt").to_str());
        for name in ["link.txt", "folder/file.txt", "folder/missing.txt"] {
            assert_eq!(ask(name).map_err(|error| error.code), Err("gateway/bad-request".to_owned()), "{name}");
        }
    }

    #[test]
    fn host_paths_are_absolute_and_normalized() {
        assert_eq!(
            verified_path("/work/./notes/../plan.md").as_deref().ok(),
            Some("/work/plan.md")
        );
        assert_eq!(
            verified_path("").map_err(|error| error.code.to_string()),
            Err("gateway/bad-request".to_owned())
        );
    }
}
