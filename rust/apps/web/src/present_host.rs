//! Host-desktop file actions behind `/api/present.host` and `/api/present.open`,
//! ported from the oracle's `ui-deliverables/src/present-open.ts` and
//! `SessionController.workspaceDesktop`.

use dsh_util_native_command::units::u082c::{
    NativeCommandSignal, NativeFileManager, PathOpenerInternals, can_open_native_path,
    native_file_applications, native_file_manager, open_native_associated_path,
    open_native_file_application, reveal_native_path,
};
use serde_json::{Value, json};

/// Native file action selected by an explicit gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    Open,
    Reveal,
}

fn host_name() -> String {
    ["HOSTNAME", "COMPUTERNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        })
        .unwrap_or_else(|| "localhost".to_owned())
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
        (FileAction::Open, Some(application)) => {
            open_native_file_application(path, application, &signal, &internals).await
        }
        (FileAction::Open, None) => open_native_associated_path(path, &signal, &internals).await,
    };
    result.map_err(|error| error.to_string())
}

/// Registered handlers for one verified Host path.
pub async fn applications(path: &str) -> Result<Value, String> {
    if !available() {
        return Ok(json!([]));
    }
    let internals = PathOpenerInternals::default();
    let signal = NativeCommandSignal::new();
    native_file_applications(path, &signal, &internals)
        .await
        .map_err(|error| error.to_string())
        .and_then(|list| serde_json::to_value(list).map_err(|error| error.to_string()))
}
