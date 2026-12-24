//! Wire reading and row derivation of the Computer Use permission panel
//! (`packages/experimental/cua/src/client/PermissionPanel.tsx`, `controller.ts`).
//!
//! Every conditional in the oracle render tree is a pure function here; the
//! GPUI surface in [`super`] maps these states one to one. The macOS provider
//! reports the application that holds the permissions, which is the chip the
//! panel offers to System Settings, so no path is hardcoded.

use std::collections::BTreeMap;

use serde_json::Value;

/// The program that operates applications, as reported by the Host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Engine {
    pub name: String,
    pub version: String,
}

/// The application the user allows in System Settings, as reported by the Host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LaunchApplication {
    pub name: String,
    pub path: String,
    pub icon: Option<String>,
}

/// Platform-tagged native permission observation (`access-types.ts`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SystemPermissionState {
    Darwin {
        accessibility: bool,
        screen_recording: bool,
        launch_application: Option<LaunchApplication>,
        engine: Option<Engine>,
    },
    Windows {
        session_locked: Option<bool>,
        capture_available: bool,
        elevated: bool,
    },
}

/// One saved application decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ApplicationGrant {
    pub id: String,
    pub name: String,
    pub executable_path: Option<String>,
}

/// Saved grants, refusals, and whether this deployment can persist them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ApplicationState {
    pub allowed_apps: Vec<ApplicationGrant>,
    pub session_grants: Vec<ApplicationGrant>,
    pub blocked_apps: Vec<ApplicationGrant>,
    pub persistent_available: bool,
}

/// One independent observation: last value, in-flight flag, last failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Query<T> {
    pub value: Option<T>,
    pub busy: bool,
    pub error: Option<String>,
}

impl<T> Default for Query<T> {
    fn default() -> Self {
        Self {
            value: None,
            busy: false,
            error: None,
        }
    }
}

impl<T> Query<T> {
    /// Mark a read in flight without dropping the last observation.
    pub(super) fn begin(&mut self) {
        self.busy = true;
    }

    /// Adopt a settled read.
    pub(super) fn settle(&mut self, outcome: Result<T, String>) {
        self.busy = false;
        match outcome {
            Ok(value) => {
                self.value = Some(value);
                self.error = None;
            }
            Err(message) => self.error = Some(message),
        }
    }
}

fn text<'a>(value: &'a Value, field: &str) -> Option<&'a str> {
    value.get(field).and_then(Value::as_str)
}

fn flag(value: &Value, field: &str) -> Option<bool> {
    value.get(field).and_then(Value::as_bool)
}

fn unreadable(what: &str) -> String {
    format!("The Host returned an unreadable {what}.")
}

/// The engine, once a check answered.
pub(super) fn engine(system: &Query<SystemPermissionState>) -> Option<&Engine> {
    match system.value.as_ref()? {
        SystemPermissionState::Darwin { engine, .. } => engine.as_ref(),
        SystemPermissionState::Windows { .. } => None,
    }
}

/// `CuaSystemPermissionState`: the closed `platform` union, both members read
/// with every field the panel uses.
pub(super) fn parse_system_permission(value: &Value) -> Result<SystemPermissionState, String> {
    match text(value, "platform") {
        Some("darwin") => {
            let (Some(accessibility), Some(screen_recording)) =
                (flag(value, "accessibility"), flag(value, "screenRecording"))
            else {
                return Err(unreadable("system permission state"));
            };
            let launch_application = match value.get("launchApplication") {
                None | Some(Value::Null) => None,
                Some(application) => {
                    let (Some(name), Some(path)) =
                        (text(application, "name"), text(application, "path"))
                    else {
                        return Err(unreadable("launch application"));
                    };
                    if name.is_empty() || path.is_empty() {
                        return Err(unreadable("launch application"));
                    }
                    Some(LaunchApplication {
                        name: name.to_owned(),
                        path: path.to_owned(),
                        icon: text(application, "icon").map(str::to_owned),
                    })
                }
            };
            Ok(SystemPermissionState::Darwin {
                accessibility,
                screen_recording,
                launch_application,
                engine: value.get("engine").and_then(|engine| {
                    Some(Engine {
                        name: text(engine, "name")?.to_owned(),
                        version: text(engine, "version")?.to_owned(),
                    })
                }),
            })
        }
        Some("windows") => {
            let session_locked = match value.get("sessionLocked") {
                None => return Err(unreadable("system permission state")),
                Some(Value::Null) => None,
                Some(locked) => Some(locked.as_bool().ok_or_else(|| unreadable("system permission state"))?),
            };
            let (Some(capture_available), Some(elevated)) =
                (flag(value, "captureAvailable"), flag(value, "elevated"))
            else {
                return Err(unreadable("system permission state"));
            };
            Ok(SystemPermissionState::Windows {
                session_locked,
                capture_available,
                elevated,
            })
        }
        _ => Err(unreadable("system permission state")),
    }
}

fn grants(value: Option<&Value>) -> Result<Vec<ApplicationGrant>, String> {
    let rows = value
        .and_then(Value::as_array)
        .ok_or_else(|| unreadable("application access"))?;
    rows.iter()
        .map(|row| {
            let (Some(id), Some(name)) = (text(row, "id"), text(row, "name")) else {
                return Err(unreadable("application access"));
            };
            Ok(ApplicationGrant {
                id: id.to_owned(),
                name: name.to_owned(),
                executable_path: text(row, "executablePath").map(str::to_owned),
            })
        })
        .collect()
}

/// `cuaAccess/applications`.
pub(super) fn parse_applications(value: &Value) -> Result<ApplicationState, String> {
    Ok(ApplicationState {
        allowed_apps: grants(value.get("allowedApps"))?,
        session_grants: value.get("sessionGrants").map(|v| grants(Some(v))).transpose()?.unwrap_or_default(),
        blocked_apps: grants(value.get("blockedApps"))?,
        persistent_available: flag(value, "persistentAvailable")
            .ok_or_else(|| unreadable("application access"))?,
    })
}

/// `cuaAccess/applicationIcons`: native PNG data URLs keyed by executable path.
pub(super) fn parse_icons(value: &Value) -> Result<BTreeMap<String, String>, String> {
    let object = value
        .as_object()
        .ok_or_else(|| unreadable("application icons"))?;
    object
        .iter()
        .map(|(path, icon)| {
            let icon = icon
                .as_str()
                .filter(|icon| icon.starts_with("data:image/png;base64,") && icon.len() <= 65_536)
                .ok_or_else(|| unreadable("application icons"))?;
            Ok((path.clone(), icon.to_owned()))
        })
        .collect()
}

/// `systemReady`: both macOS privileges granted, or an unlocked Windows
/// desktop that supports capture.
pub(super) fn system_ready(system: &SystemPermissionState) -> bool {
    match system {
        SystemPermissionState::Darwin {
            accessibility,
            screen_recording,
            ..
        } => *accessibility && *screen_recording,
        SystemPermissionState::Windows {
            session_locked,
            capture_available,
            ..
        } => *session_locked == Some(false) && *capture_available,
    }
}

/// What the activation guidance (`PermissionSetup`) does for one observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SetupPresentation {
    /// Permissions are in place and no read is in flight: close the entry.
    Dismiss,
    /// Nothing to show yet (first read in flight).
    Hidden,
    /// The modal with its title and body copy keys.
    Open {
        title: &'static str,
        body: &'static str,
    },
}

/// `PermissionSetup`: the modal opens once an observation or a settled failure
/// exists and the permissions are not ready; ready permissions dismiss it.
pub(super) fn setup_presentation(system: &Query<SystemPermissionState>) -> SetupPresentation {
    use super::locales::keys;
    let ready = system.error.is_none() && system.value.as_ref().is_some_and(system_ready);
    if ready {
        return if system.busy {
            SetupPresentation::Hidden
        } else {
            SetupPresentation::Dismiss
        };
    }
    let open = system.value.is_some() || (!system.busy && system.error.is_some());
    if !open {
        return SetupPresentation::Hidden;
    }
    let windows = matches!(system.value, Some(SystemPermissionState::Windows { .. }));
    let title = if windows {
        keys::WINDOWS_SETUP_TITLE
    } else {
        keys::SETUP_TITLE
    };
    let body = if system.error.is_some() {
        keys::SETUP_QUERY_FAILED
    } else {
        match &system.value {
            Some(SystemPermissionState::Windows { session_locked, .. }) => match session_locked {
                None => keys::WINDOWS_SESSION_UNKNOWN,
                Some(true) => keys::WINDOWS_SETUP_BODY,
                Some(false) => keys::WINDOWS_CAPTURE_UNAVAILABLE,
            },
            _ => keys::SETUP_BODY,
        }
    };
    SetupPresentation::Open { title, body }
}

/// `PermissionAction`: request while denied, otherwise open System Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PermissionActionKind {
    Request,
    OpenSettingsGranted,
    OpenSettingsUnknown,
}

pub(super) fn permission_action(granted: Option<bool>) -> PermissionActionKind {
    match granted {
        Some(false) => PermissionActionKind::Request,
        Some(true) => PermissionActionKind::OpenSettingsGranted,
        None => PermissionActionKind::OpenSettingsUnknown,
    }
}

/// A macOS row reports no grant state while the system query failed.
pub(super) fn mac_permission_granted(
    system: &Query<SystemPermissionState>,
    accessibility: bool,
) -> Option<bool> {
    match &system.value {
        Some(SystemPermissionState::Darwin {
            accessibility: granted_accessibility,
            screen_recording,
            ..
        }) if system.error.is_none() => Some(if accessibility {
            *granted_accessibility
        } else {
            *screen_recording
        }),
        _ => None,
    }
}

/// `presents_windows`: a Windows observation, or none with the provider probe
/// confirming the Windows helper.
pub(super) fn presents_windows(
    system: &Query<SystemPermissionState>,
    windows_provider: &Query<bool>,
) -> bool {
    matches!(
        &system.value,
        Some(SystemPermissionState::Windows { .. })
    ) || (system.value.is_none() && windows_provider.value == Some(true))
}

/// The launch-application badge is hidden while the system query failed.
pub(super) fn launch_application(
    system: &Query<SystemPermissionState>,
) -> Option<&LaunchApplication> {
    if system.error.is_some() {
        return None;
    }
    match &system.value {
        Some(SystemPermissionState::Darwin {
            launch_application, ..
        }) => launch_application.as_ref(),
        _ => None,
    }
}

/// Windows desktop copy key.
pub(super) fn windows_desktop_status(session_locked: Option<bool>, uncertain: bool) -> &'static str {
    if uncertain || session_locked.is_none() {
        super::locales::keys::UNKNOWN
    } else if session_locked == Some(false) {
        super::locales::keys::AVAILABLE
    } else {
        super::locales::keys::LOCKED
    }
}

/// Windows capture copy key.
pub(super) fn windows_capture_status(
    session_locked: Option<bool>,
    capture_available: bool,
    uncertain: bool,
) -> &'static str {
    if uncertain || session_locked.is_none() {
        super::locales::keys::UNKNOWN
    } else if session_locked == Some(false) && capture_available {
        super::locales::keys::AVAILABLE
    } else {
        super::locales::keys::UNAVAILABLE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn darwin(accessibility: bool, screen_recording: bool) -> SystemPermissionState {
        SystemPermissionState::Darwin {
            accessibility,
            screen_recording,
            launch_application: None,
            engine: None,
        }
    }

    fn query<T>(value: Option<T>) -> Query<T> {
        Query {
            value,
            busy: false,
            error: None,
        }
    }

    #[test]
    fn system_permission_reads_both_platforms() {
        let darwin = parse_system_permission(&json!({
            "platform": "darwin",
            "accessibility": true,
            "screenRecording": false,
            "helper": {"path": "/h", "name": "h", "pid": 1},
            "parent": {"path": "/p", "name": "p", "pid": 2},
            "launchApplication": {"name": "DSH", "path": "/Applications/DSH.app"},
            "engine": {"name": "Cua Driver", "version": "0.75.4"},
        }))
        .expect("darwin state");
        assert_eq!(
            darwin,
            SystemPermissionState::Darwin {
                accessibility: true,
                screen_recording: false,
                launch_application: Some(LaunchApplication {
                    name: "DSH".into(),
                    path: "/Applications/DSH.app".into(),
                    icon: None,
                }),
                engine: Some(Engine { name: "Cua Driver".into(), version: "0.75.4".into() }),
            }
        );
        let windows = parse_system_permission(&json!({
            "platform": "windows",
            "sessionLocked": null,
            "captureAvailable": true,
            "elevated": false,
            "helper": {},
        }))
        .expect("windows state");
        assert_eq!(
            windows,
            SystemPermissionState::Windows {
                session_locked: None,
                capture_available: true,
                elevated: false,
            }
        );
        assert!(parse_system_permission(&json!({"platform": "linux"})).is_err());
        assert!(parse_system_permission(&json!({"platform": "darwin", "accessibility": true})).is_err());
    }

    #[test]
    fn applications_and_icons_validate_their_records() {
        let state = parse_applications(&json!({
            "allowedApps": [{"id": "a", "name": "Alpha", "executablePath": "/Alpha.app"}],
            "blockedApps": [{"id": "b", "name": "Beta"}],
            "persistentAvailable": true,
        }))
        .expect("application state");
        assert_eq!(state.allowed_apps.len(), 1);
        assert_eq!(state.allowed_apps[0].executable_path.as_deref(), Some("/Alpha.app"));
        assert_eq!(state.blocked_apps[0].executable_path, None);
        assert!(state.persistent_available);
        assert!(parse_applications(&json!({"allowedApps": []})).is_err());

        let icons = parse_icons(&json!({"/Alpha.app": "data:image/png;base64,AA=="}))
            .expect("icon record");
        assert_eq!(icons.len(), 1);
        assert!(parse_icons(&json!({"/Alpha.app": "https://example.test/icon.png"})).is_err());
    }

    #[test]
    fn permission_action_follows_the_grant_state() {
        assert_eq!(permission_action(Some(false)), PermissionActionKind::Request);
        assert_eq!(
            permission_action(Some(true)),
            PermissionActionKind::OpenSettingsGranted
        );
        assert_eq!(
            permission_action(None),
            PermissionActionKind::OpenSettingsUnknown
        );
    }

    #[test]
    fn mac_rows_read_each_grant_and_hide_them_after_failure() {
        let state = query(Some(darwin(true, false)));
        assert_eq!(mac_permission_granted(&state, true), Some(true));
        assert_eq!(mac_permission_granted(&state, false), Some(false));

        let mut failed = state.clone();
        failed.error = Some("boom".into());
        assert_eq!(mac_permission_granted(&failed, true), None);
        assert_eq!(launch_application(&failed), None);

        let windows = query(Some(SystemPermissionState::Windows {
            session_locked: Some(false),
            capture_available: true,
            elevated: false,
        }));
        assert_eq!(mac_permission_granted(&windows, true), None);
    }

    #[test]
    fn windows_presentation_needs_an_observation_or_the_provider() {
        let empty: Query<SystemPermissionState> = query(None);
        let mut provider: Query<bool> = query(None);
        assert!(!presents_windows(&empty, &provider));
        provider.value = Some(true);
        assert!(presents_windows(&empty, &provider));
        assert!(presents_windows(
            &query(Some(SystemPermissionState::Windows {
                session_locked: None,
                capture_available: false,
                elevated: false,
            })),
            &query(None)
        ));
    }

    #[test]
    fn windows_status_copy_selects_each_state() {
        assert_eq!(windows_desktop_status(None, false), "unknown");
        assert_eq!(windows_desktop_status(Some(false), false), "available");
        assert_eq!(windows_desktop_status(Some(true), false), "locked");
        assert_eq!(windows_desktop_status(Some(false), true), "unknown");
        assert_eq!(windows_capture_status(Some(false), true, false), "available");
        assert_eq!(windows_capture_status(Some(false), false, false), "unavailable");
        assert_eq!(windows_capture_status(None, true, false), "unknown");
    }

    #[test]
    fn setup_guidance_follows_the_oracle_permission_setup() {
        use crate::app::cua_authorize::locales::keys;
        let darwin = |accessibility, screen_recording| SystemPermissionState::Darwin {
            accessibility,
            screen_recording,
            launch_application: None,
            engine: None,
        };
        let query = |value, busy, error: Option<&str>| Query {
            value,
            busy,
            error: error.map(str::to_owned),
        };
        // First read in flight: nothing shows.
        assert_eq!(setup_presentation(&query(None, true, None)), SetupPresentation::Hidden);
        // Ready permissions close the entry once the read settled.
        assert_eq!(setup_presentation(&query(Some(darwin(true, true)), false, None)), SetupPresentation::Dismiss);
        assert_eq!(setup_presentation(&query(Some(darwin(true, true)), true, None)), SetupPresentation::Hidden);
        assert_eq!(
            setup_presentation(&query(Some(darwin(true, false)), false, None)),
            SetupPresentation::Open { title: keys::SETUP_TITLE, body: keys::SETUP_BODY }
        );
        assert_eq!(
            setup_presentation(&query(None, false, Some("boom"))),
            SetupPresentation::Open { title: keys::SETUP_TITLE, body: keys::SETUP_QUERY_FAILED }
        );
        let windows = |session_locked, capture_available| SystemPermissionState::Windows {
            session_locked,
            capture_available,
            elevated: false,
        };
        assert_eq!(
            setup_presentation(&query(Some(windows(None, true)), false, None)),
            SetupPresentation::Open { title: keys::WINDOWS_SETUP_TITLE, body: keys::WINDOWS_SESSION_UNKNOWN }
        );
        assert_eq!(
            setup_presentation(&query(Some(windows(Some(true), true)), false, None)),
            SetupPresentation::Open { title: keys::WINDOWS_SETUP_TITLE, body: keys::WINDOWS_SETUP_BODY }
        );
        assert_eq!(
            setup_presentation(&query(Some(windows(Some(false), false)), false, None)),
            SetupPresentation::Open { title: keys::WINDOWS_SETUP_TITLE, body: keys::WINDOWS_CAPTURE_UNAVAILABLE }
        );
        assert_eq!(setup_presentation(&query(Some(windows(Some(false), true)), false, None)), SetupPresentation::Dismiss);
    }
}
