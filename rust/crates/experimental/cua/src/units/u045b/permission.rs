use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use dsh_prelude::serde::{Deserialize, Serialize};

use crate::units::u045b::{
    CuaApplicationGrant, CuaApplicationId, CuaApplicationState, validate_application_id,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CuaAccessDecision {
    Allow,
    Deny,
    Ask,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CuaSessionDecision {
    pub identity: CuaApplicationGrant,
    pub decision: CuaAccessDecision,
    pub revision: u64,
}

impl CuaSessionDecision {
    fn ask_again(&mut self) {
        if self.decision != CuaAccessDecision::Ask {
            self.decision = CuaAccessDecision::Ask;
            self.revision = self.revision.saturating_add(1);
        }
    }
}

/// One application's grants and revocation generations.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CuaApplicationPermission {
    pub revoked: u64,
    pub always: Option<CuaApplicationGrant>,
    /// Absence in pre-rc.4 stores means there was no persistent refusal.
    #[serde(default, rename = "alwaysDeny", skip_serializing_if = "Option::is_none")]
    pub always_deny: Option<CuaApplicationGrant>,
    pub sessions: BTreeMap<String, CuaSessionDecision>,
}

/// Validated authoritative state; an empty migrated store never reimports legacy grants.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CuaPermissionState {
    /// Acknowledgement of introductory copy only; never an application decision.
    #[serde(default, rename = "firstUseDismissed")]
    pub first_use_dismissed: bool,
    pub migrated: bool,
    pub applications: BTreeMap<CuaApplicationId, CuaApplicationPermission>,
}

impl Default for CuaPermissionState {
    fn default() -> Self {
        Self {
            first_use_dismissed: false,
            migrated: false,
            applications: BTreeMap::new(),
        }
    }
}

impl CuaPermissionState {
    pub fn validate(&self) -> Result<(), String> {
        for (id, app) in &self.applications {
            validate_application_id(id)?;
            if app.always_deny.as_ref().is_some_and(|identity| identity.id != *id) {
                return Err("Invalid saved application refusal".into());
            }
            if app
                .always
                .as_ref()
                .is_some_and(|identity| identity.id != *id)
            {
                return Err("Application identity does not match its stored key".into());
            }
            if app
                .sessions
                .values()
                .any(|session| session.identity.id != *id)
            {
                return Err("Application identity does not match its stored key".into());
            }
        }
        Ok(())
    }
}

/// Errors produced by consent and persistence operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CuaPermissionError {
    pub code: &'static str,
    pub message: String,
}
impl std::fmt::Display for CuaPermissionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for CuaPermissionError {}

fn error(code: &'static str, message: impl Into<String>) -> CuaPermissionError {
    CuaPermissionError {
        code,
        message: message.into(),
    }
}

/// Profile-scoped application consent. When `path` is absent the store is deliberately
/// process-local; when present every mutation is serialized through a mutex and written
/// atomically (`tmp` + rename) before the operation is visible as complete.
#[derive(Clone)]
pub struct CuaPermissionStore {
    inner: Arc<Mutex<CuaPermissionState>>,
    path: Option<PathBuf>,
}

impl CuaPermissionStore {
    pub fn memory(legacy: &[CuaApplicationGrant]) -> Result<Self, CuaPermissionError> {
        let mut state = CuaPermissionState::default();
        import_legacy(&mut state, legacy)?;
        Ok(Self {
            inner: Arc::new(Mutex::new(state)),
            path: None,
        })
    }

    pub fn persistent(
        path: impl AsRef<Path>,
        legacy: &[CuaApplicationGrant],
    ) -> Result<Self, CuaPermissionError> {
        let path = path.as_ref().to_path_buf();
        let mut state = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<CuaPermissionState>(&text).map_err(|e| {
                error(
                    "PERMISSION_STORE_INVALID",
                    format!("Stored application permissions are invalid: {e}"),
                )
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => CuaPermissionState::default(),
            Err(e) => {
                return Err(error(
                    "PERMISSION_STORE_IO",
                    format!("Cannot read application permissions: {e}"),
                ));
            }
        };
        state
            .validate()
            .map_err(|m| error("PERMISSION_STORE_INVALID", m))?;
        if !state.migrated {
            import_legacy(&mut state, legacy)?;
            state.migrated = true;
        }
        // Earlier versions saved a removed permission as a refusal in each chat.
        for app in state.applications.values_mut() {
            for session in app.sessions.values_mut() {
                if session.decision == CuaAccessDecision::Deny {
                    session.ask_again();
                }
            }
        }
        let store = Self {
            inner: Arc::new(Mutex::new(state)),
            path: Some(path),
        };
        store.save(&store.state())?;
        Ok(store)
    }

    pub fn persistent_available(&self) -> bool {
        self.path.is_some()
    }

    /// Any existing application record, including a refusal, signals prior use.
    pub fn first_use_due(&self) -> bool {
        let state = self.inner.lock().expect("cua permission store poisoned");
        !state.first_use_dismissed && state.applications.is_empty()
    }

    /// Serialize with application writes without creating or editing any app.
    /// A failed save leaves durable state alone; the runtime gate stays closed.
    pub fn dismiss_first_use(&self) -> Result<(), CuaPermissionError> {
        let mut state = self.inner.lock().expect("cua permission store poisoned");
        if !state.first_use_dismissed {
            let mut next = state.clone();
            next.first_use_dismissed = true;
            self.save(&next)?;
            *state = next;
        }
        Ok(())
    }

    pub fn state(&self) -> CuaPermissionState {
        self.inner
            .lock()
            .expect("cua permission store poisoned")
            .clone()
    }

    fn save(&self, state: &CuaPermissionState) -> Result<(), CuaPermissionError> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        state
            .validate()
            .map_err(|m| error("PERMISSION_STORE_INVALID", m))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                error(
                    "PERMISSION_STORE_IO",
                    format!("Cannot create permission directory: {e}"),
                )
            })?;
        }
        let text = serde_json::to_string_pretty(&state).map_err(|e| {
            error(
                "PERMISSION_STORE_IO",
                format!("Cannot encode application permissions: {e}"),
            )
        })?;
        let tmp = path.with_extension("tmp");
        write_private(&tmp, &text).map_err(|e| {
            error(
                "PERMISSION_STORE_IO",
                format!("Cannot write application permissions: {e}"),
            )
        })?;
        fs::rename(&tmp, path).map_err(|e| {
            error(
                "PERMISSION_STORE_IO",
                format!("Cannot commit application permissions: {e}"),
            )
        })?;
        Ok(())
    }

    fn mutate(
        &self,
        id: &CuaApplicationId,
        restrictive: bool,
        mutate: impl FnOnce(&mut CuaApplicationPermission) -> Result<(), CuaPermissionError>,
    ) -> Result<(), CuaPermissionError> {
        validate_application_id(id).map_err(|m| error("INVALID_ARGUMENT", m))?;
        // Keep the check, durable write and publication in a single critical
        // section. A failed write must never expose a grant or clear a refusal.
        let mut state = self.inner.lock().expect("cua permission store poisoned");
        let mut next = state.clone();
        mutate(next.applications.entry(id.to_owned()).or_default())?;
        let result = self.save(&next);
        if result.is_ok() || restrictive {
            *state = next;
        }
        result
    }

    /// Project application decisions without requesting native permissions.
    pub fn status(&self) -> CuaApplicationState {
        let state = self.state();
        let mut allowed_apps = Vec::new();
        let mut blocked_apps = Vec::new();
        for app in state.applications.values() {
            if let Some(denied) = &app.always_deny {
                blocked_apps.push(denied.clone());
            } else if let Some(always) = &app.always {
                allowed_apps.push(always.clone());
            } else if let Some(denied) = app
                .sessions
                .values()
                .find(|session| session.decision == CuaAccessDecision::Deny)
            {
                blocked_apps.push(denied.identity.clone());
            }
        }
        CuaApplicationState {
            allowed_apps,
            blocked_apps,
            persistent_available: self.persistent_available(),
        }
    }

    /// Read the live consent generation for one session/application pair.
    pub fn observe(&self, id: &str, session_id: &str) -> (u64, Option<CuaSessionDecision>, bool) {
        let state = self.state();
        let app = state.applications.get(id);
        (
            app.map(|a| a.revoked).unwrap_or(0),
            app.and_then(|a| {
                if let Some(identity) = &a.always_deny {
                    return Some(CuaSessionDecision {
                        identity: identity.clone(),
                        decision: CuaAccessDecision::Deny,
                        revision: a.revoked,
                    });
                }
                a.sessions.get(session_id).cloned()
            }),
            app.is_some_and(|a| a.always.is_some() && a.always_deny.is_none()),
        )
    }

    /// Persist a session or persistent allowance. Revision increments exactly once for
    /// a changed session decision; rewriting the same allowance is generation-stable.
    pub fn allow(
        &self,
        session_id: &str,
        identity: CuaApplicationGrant,
        persistent: bool,
    ) -> Result<(u64, u64), CuaPermissionError> {
        self.allow_if_current(session_id, identity, persistent, None)
    }

    /// A stale approval must not resurrect a revoked application or supersede
    /// a later decision made while the user was reading the prompt.
    pub fn allow_if_current(
        &self,
        session_id: &str,
        identity: CuaApplicationGrant,
        persistent: bool,
        expected: Option<(u64, Option<u64>)>,
    ) -> Result<(u64, u64), CuaPermissionError> {
        validate_application_id(&identity.id).map_err(|m| error("INVALID_ARGUMENT", m))?;
        if persistent && !self.persistent_available() {
            return Err(error(
                "APP_ACCESS_DENIED",
                "Application permissions cannot be saved in this composition",
            ));
        }
        let mut result = (0, 0);
        let id = identity.id.clone();
        self.mutate(&id, false, |app| {
            let previous = app.sessions.get(session_id).cloned();
            if expected.is_some_and(|snapshot| {
                snapshot != (app.revoked, previous.as_ref().map(|decision| decision.revision))
            }) {
                return Err(error("APP_ACCESS_REVOKED", "Application consent changed during approval"));
            }
            if app.always_deny.is_some()
                || previous.as_ref().is_some_and(|d| d.decision == CuaAccessDecision::Deny)
            {
                return Err(error("APP_ACCESS_DENIED", "Application access was denied"));
            }
            let revision = if previous
                .as_ref()
                .is_some_and(|p| p.decision == CuaAccessDecision::Allow)
                && (persistent || app.always.is_some())
            {
                previous.as_ref().map(|p| p.revision).unwrap_or(0)
            } else {
                previous.as_ref().map(|p| p.revision.saturating_add(1)).unwrap_or(1)
            };
            if persistent {
                app.always = Some(identity.clone());
            }
            app.sessions.insert(
                session_id.to_owned(),
                CuaSessionDecision {
                    identity,
                    decision: CuaAccessDecision::Allow,
                    revision,
                },
            );
            result = (app.revoked, revision);
            Ok(())
        })?;
        Ok(result)
    }

    /// Persist refusal. Refusals from any session block future free-text selection until retryApproval.
    pub fn deny(
        &self,
        session_id: &str,
        identity: CuaApplicationGrant,
    ) -> Result<u64, CuaPermissionError> {
        let mut revision = 0;
        let id = identity.id.clone();
        self.mutate(&id, true, |app| {
            let previous = app.sessions.get(session_id);
            revision = previous.map(|p| p.revision.saturating_add(1)).unwrap_or(1);
            app.sessions.insert(
                session_id.to_owned(),
                CuaSessionDecision {
                    identity,
                    decision: CuaAccessDecision::Deny,
                    revision,
                },
            );
            Ok(())
        })?;
        Ok(revision)
    }

    /// Invalidate outstanding grants in every session before publishing a
    /// persistent refusal. Retry must not resurrect any of those grants.
    pub fn deny_always(&self, identity: CuaApplicationGrant) -> Result<(), CuaPermissionError> {
        if !self.persistent_available() {
            return Err(error("APP_PERMISSION_NOT_PERSISTENT", "Application permissions cannot be saved"));
        }
        let id = identity.id.clone();
        self.mutate(&id, true, |app| {
            app.always = None;
            app.always_deny = Some(identity);
            app.revoked = app.revoked.saturating_add(1);
            for session in app.sessions.values_mut() {
                if session.decision == CuaAccessDecision::Allow {
                    session.ask_again();
                }
            }
            Ok(())
        })
    }

    /// Forget every decision about the application, so that the next use asks again.
    /// The revocation generation and the revisions advance: a grant captured earlier
    /// stays invalid.
    pub fn revoke(&self, id: &CuaApplicationId) -> Result<(), CuaPermissionError> {
        // A failed write keeps a saved refusal, and ends an allowance anyway.
        let refused = self.state().applications.get(id).is_some_and(|app| app.always_deny.is_some());
        self.mutate(id, !refused, |app| {
            app.always = None;
            app.always_deny = None;
            app.revoked = app.revoked.saturating_add(1);
            for session in app.sessions.values_mut() {
                session.ask_again();
            }
            Ok(())
        })
    }

    /// Clear refusals without granting access or restoring old handles.
    pub fn retry_approval(&self, id: &CuaApplicationId) -> Result<(), CuaPermissionError> {
        self.mutate(id, false, |app| {
            if app.always_deny.take().is_some() {
                // A conflicting legacy record must not become an allowance
                // simply because the person asked to be prompted again.
                app.always = None;
                app.sessions.values_mut().for_each(CuaSessionDecision::ask_again);
            }
            for session in app.sessions.values_mut() {
                if session.decision == CuaAccessDecision::Deny {
                    session.ask_again();
                }
            }
            Ok(())
        })
    }

    /// Check that a captured grant generation is still valid at the operation that dispatches native work.
    pub fn is_authorized(&self, id: &str, session_id: &str, revoked: u64, revision: u64) -> bool {
        let state = self.state();
        let Some(app) = state.applications.get(id) else {
            return false;
        };
        if app.always_deny.is_some() || app.revoked != revoked
            || app.sessions.get(session_id).is_some_and(|s| s.decision == CuaAccessDecision::Deny)
        {
            return false;
        }
        if app.always.is_some() {
            return true;
        }
        app.sessions.get(session_id).is_some_and(|session| {
            session.decision == CuaAccessDecision::Allow && session.revision == revision
        })
    }
}

/// Write a file that only the user can read.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}

fn import_legacy(
    state: &mut CuaPermissionState,
    legacy: &[CuaApplicationGrant],
) -> Result<(), CuaPermissionError> {
    for grant in legacy {
        validate_application_id(&grant.id).map_err(|m| error("INVALID_ARGUMENT", m))?;
        let app = state.applications.entry(grant.id.clone()).or_default();
        if app.always_deny.is_none() {
            app.always = Some(grant.clone());
        }
    }
    state.migrated = true;
    Ok(())
}

/// Input owned by one program/turn. Explicit downs persist across programs and turns;
/// failure, cancellation, connection closure and disposal release owned input in reverse
/// dispatch order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CuaHeldInputs {
    keys: Vec<String>,
    buttons: Vec<String>,
}

impl CuaHeldInputs {
    pub fn press_key(&mut self, key: impl Into<String>) {
        self.keys.push(key.into());
    }
    pub fn release_key(&mut self, key: &str) -> bool {
        if let Some(index) = self.keys.iter().rposition(|held| held == key) {
            self.keys.remove(index);
            true
        } else {
            false
        }
    }
    pub fn press_button(&mut self, button: impl Into<String>) {
        self.buttons.push(button.into());
    }
    pub fn release_button(&mut self, button: &str) -> bool {
        if let Some(index) = self.buttons.iter().rposition(|held| held == button) {
            self.buttons.remove(index);
            true
        } else {
            false
        }
    }
    /// Reverse-dispatch-order release plan: keys and buttons are interleaved in the
    /// native implementation. This compact representation exposes both groups in the
    /// same reverse priority used by cleanup while preserving each group's order.
    pub fn release_plan(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for key in self.keys.iter().rev() {
            out.push(("key".into(), key.clone()));
        }
        for button in self.buttons.iter().rev() {
            out.push(("mouse".into(), button.clone()));
        }
        out
    }
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.buttons.is_empty()
    }
}

#[cfg(test)]
mod refusal_tests {
    use super::*;

    fn grant() -> CuaApplicationGrant {
        CuaApplicationGrant { id: "d".repeat(64), name: "Mock".into(), executable_path: None }
    }

    #[test]
    fn first_use_is_backward_compatible_and_never_creates_a_grant() {
        let old: CuaPermissionState = serde_json::from_value(serde_json::json!({
            "migrated":true, "applications":{}
        })).unwrap();
        assert!(!old.first_use_dismissed);
        let mut store = CuaPermissionStore::memory(&[]).unwrap();
        assert!(store.first_use_due());
        store.path = Some(PathBuf::from("mock\0store"));
        assert!(store.dismiss_first_use().is_err());
        assert!(store.first_use_due());
        store.path = None;
        store.dismiss_first_use().unwrap();
        assert!(!store.first_use_due());
        assert!(store.state().applications.is_empty());
        assert_eq!(serde_json::to_value(store.state()).unwrap()["firstUseDismissed"], true);
        let used = CuaPermissionStore::memory(&[]).unwrap();
        used.allow("a", grant(), false).unwrap();
        assert!(!used.first_use_due());
        let before = used.state().applications;
        used.dismiss_first_use().unwrap();
        assert_eq!(used.state().applications, before);
    }

    #[test]
    fn old_state_defaults_to_no_refusal_and_a_conflicting_deny_wins() {
        let app = grant();
        let old = serde_json::json!({"revoked":0, "always":app, "sessions":{}});
        let mut record: CuaApplicationPermission = serde_json::from_value(old).unwrap();
        assert!(record.always_deny.is_none());
        record.always_deny = Some(app.clone());
        let store = CuaPermissionStore::memory(&[]).unwrap();
        store.inner.lock().unwrap().applications.insert(app.id.clone(), record);
        assert!(!store.is_authorized(&app.id, "a", 0, 0));
        assert_eq!(store.status().blocked_apps, vec![app.clone()]);
        assert!(store.status().allowed_apps.is_empty());
        assert!(store.allow("a", app.clone(), false).is_err());
        store.retry_approval(&app.id).unwrap();
        assert!(!store.is_authorized(&app.id, "a", 0, 0));
    }

    #[test]
    fn revoking_forgets_every_decision_and_keeps_old_grants_invalid() {
        let app = grant();
        let store = CuaPermissionStore::memory(&[]).unwrap();
        let (revoked, revision) = store.allow("a", app.clone(), false).unwrap();
        store.revoke(&app.id).unwrap();
        let (generation, decision, always) = store.observe(&app.id, "a");
        assert_eq!(decision.map(|known| known.decision), Some(CuaAccessDecision::Ask));
        assert!(!always && generation > revoked);
        assert!(!store.is_authorized(&app.id, "a", revoked, revision));
        assert!(store.status().allowed_apps.is_empty() && store.status().blocked_apps.is_empty());
        store.allow("a", app.clone(), false).unwrap();
        assert!(!store.is_authorized(&app.id, "a", revoked, revision));
    }

    #[test]
    fn a_chat_refusal_left_by_an_earlier_version_asks_again() {
        let folder = std::env::temp_dir().join(format!("dsh-cua-refusal-{}", std::process::id()));
        let path = folder.join("applications.json");
        let app = grant();
        let store = CuaPermissionStore::persistent(&path, &[]).unwrap();
        store.deny("a", app.clone()).unwrap();
        assert_eq!(store.status().blocked_apps.len(), 1);
        let reopened = CuaPermissionStore::persistent(&path, &[]).unwrap();
        assert!(reopened.status().blocked_apps.is_empty());
        assert_eq!(
            reopened.observe(&app.id, "a").1.map(|known| known.decision),
            Some(CuaAccessDecision::Ask)
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_failed_persistence_transaction_never_grants_access() {
        let app = grant();
        let mut store = CuaPermissionStore::memory(&[]).unwrap();
        // Invalid on every supported filesystem. Never touch a real store.
        store.path = Some(PathBuf::from("mock\0store"));
        assert!(store.allow("a", app.clone(), true).is_err());
        assert!(store.state().applications.is_empty());
        assert!(store.deny_always(app.clone()).is_err());
        assert!(store.retry_approval(&app.id).is_err());
        assert!(store.observe(&app.id, "a").1.is_some_and(|d| d.decision == CuaAccessDecision::Deny));
    }
}
