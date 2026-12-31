//! Durable set of trashed sessions with the time each one was trashed.
//!
//! The set lives in `<state root>/session-trash.json`, next to the workspace
//! registry. Trashing only records an id: the session log, its workspace
//! membership and its workspace order stay untouched, so restoring one is a
//! set removal. Permanent deletion is the backend's `session/purge`.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

const MS_PER_DAY: i64 = 86_400_000;

/// Largest retention accepted by [`validate_retention_days`]: ten years.
pub const MAX_RETENTION_DAYS: u32 = 3650;

/// Retention applied when the deployment does not configure one.
pub const DEFAULT_RETENTION_DAYS: u32 = 30;

/// One trashed session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashEntry {
    pub session_id: String,
    /// Unix milliseconds at which the session moved to the trash.
    pub trashed_at_ms: i64,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrashFile {
    #[serde(default)]
    trashed: Vec<TrashEntry>,
    /// Digests of attachments that a purged session named or an unsent
    /// message held, until the cleanup has looked at them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    attachments: Vec<String>,
}

/// Validate the trash retention in days (`1..=`[`MAX_RETENTION_DAYS`]).
///
/// # Errors
/// Returns a message naming the field when `days` is out of range.
pub fn validate_retention_days(days: u32) -> Result<u32, String> {
    if (1..=MAX_RETENTION_DAYS).contains(&days) {
        Ok(days)
    } else {
        Err(format!(
            "trashRetentionDays must be between 1 and {MAX_RETENTION_DAYS}, got {days}"
        ))
    }
}

/// Read the retention from `DSH_TRASH_RETENTION_DAYS`; unset means
/// [`DEFAULT_RETENTION_DAYS`].
///
/// # Errors
/// Returns a message when the variable is not an integer in range.
pub fn retention_days_from_env() -> Result<u32, String> {
    match std::env::var("DSH_TRASH_RETENTION_DAYS") {
        Err(_) => Ok(DEFAULT_RETENTION_DAYS),
        Ok(text) => text
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("DSH_TRASH_RETENTION_DAYS must be an integer, got {text:?}"))
            .and_then(validate_retention_days),
    }
}

/// Read the attachment cleanup grace period from
/// `DSH_ATTACHMENT_SWEEP_GRACE_SECONDS`; unset means 24 hours.
///
/// # Errors
/// Returns a message when the variable is not a non-negative integer.
pub fn sweep_grace_from_env() -> Result<std::time::Duration, String> {
    match std::env::var("DSH_ATTACHMENT_SWEEP_GRACE_SECONDS") {
        Err(_) => Ok(std::time::Duration::from_secs(24 * 60 * 60)),
        Ok(text) => text
            .trim()
            .parse::<u64>()
            .map(std::time::Duration::from_secs)
            .map_err(|_| {
                format!("DSH_ATTACHMENT_SWEEP_GRACE_SECONDS must be an integer, got {text:?}")
            }),
    }
}

/// Settings namespace that holds the saved trash and attachment cleanup values.
pub const SETTINGS_NAMESPACE: &str = "session-trash";

/// Longest attachment cleanup grace period [`validate_settings`] accepts: one year.
pub const MAX_SWEEP_GRACE_SECONDS: u64 = 365 * 24 * 60 * 60;

/// Validate a saved `session-trash` namespace value.
///
/// The value is an object that may hold `retentionDays` (an integer in
/// `1..=`[`MAX_RETENTION_DAYS`]) and `attachmentSweepGraceSeconds` (an integer
/// in `0..=`[`MAX_SWEEP_GRACE_SECONDS`]); absent fields fall back to the
/// environment variables or the defaults. Other fields are rejected.
///
/// # Errors
/// Returns a message naming the offending field.
pub fn validate_settings(value: &serde_json::Value) -> Result<(), String> {
    let object = value
        .as_object()
        .ok_or_else(|| format!("settings namespace \"{SETTINGS_NAMESPACE}\" must be an object"))?;
    for (key, field) in object {
        match key.as_str() {
            "retentionDays" => {
                let days = field
                    .as_u64()
                    .and_then(|days| u32::try_from(days).ok())
                    .ok_or_else(|| format!("retentionDays must be an integer, got {field}"))?;
                validate_retention_days(days).map_err(|_| {
                    format!("retentionDays must be between 1 and {MAX_RETENTION_DAYS}, got {days}")
                })?;
            }
            "attachmentSweepGraceSeconds" => {
                let seconds = field.as_u64().filter(|seconds| *seconds <= MAX_SWEEP_GRACE_SECONDS);
                if seconds.is_none() {
                    return Err(format!(
                        "attachmentSweepGraceSeconds must be an integer between 0 and {MAX_SWEEP_GRACE_SECONDS}, got {field}"
                    ));
                }
            }
            other => {
                return Err(format!(
                    "unknown field \"{other}\" in settings namespace \"{SETTINGS_NAMESPACE}\""
                ));
            }
        }
    }
    Ok(())
}

/// Retention days saved in a validated `session-trash` value, if any.
pub fn saved_retention_days(value: &serde_json::Value) -> Option<u32> {
    value
        .get("retentionDays")?
        .as_u64()
        .and_then(|days| u32::try_from(days).ok())
}

/// Attachment cleanup grace period saved in a validated `session-trash` value, if any.
pub fn saved_sweep_grace(value: &serde_json::Value) -> Option<std::time::Duration> {
    value
        .get("attachmentSweepGraceSeconds")?
        .as_u64()
        .map(std::time::Duration::from_secs)
}

/// File-backed trashed-session set; every mutation is written before it returns.
pub struct TrashStore {
    path: PathBuf,
    file: Mutex<TrashFile>,
}

impl TrashStore {
    /// Open the store at `path`; a missing file is an empty trash.
    ///
    /// # Errors
    /// Returns the read or JSON error of an existing but unreadable file.
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice::<TrashFile>(&bytes)
                .map_err(|error| format!("invalid {}: {error}", path.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => TrashFile::default(),
            Err(error) => return Err(format!("reading {}: {error}", path.display())),
        };
        Ok(Self {
            path: path.to_owned(),
            file: Mutex::new(file),
        })
    }

    fn persist(&self, file: &TrashFile) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(file).map_err(|error| error.to_string())?;
        let temporary = self.path.with_extension("json.tmp");
        let mut handle = std::fs::File::create(&temporary).map_err(|error| error.to_string())?;
        handle.write_all(&bytes).map_err(|error| error.to_string())?;
        handle.sync_all().map_err(|error| error.to_string())?;
        drop(handle);
        std::fs::rename(&temporary, &self.path).map_err(|error| error.to_string())
    }

    /// Entries, most recently trashed first.
    #[must_use]
    pub fn list(&self) -> Vec<TrashEntry> {
        let mut entries = self.file.lock().expect("trash mutex poisoned").trashed.clone();
        entries.sort_by(|left, right| right.trashed_at_ms.cmp(&left.trashed_at_ms));
        entries
    }

    /// Ids of every trashed session.
    #[must_use]
    pub fn ids(&self) -> HashSet<String> {
        self.file
            .lock()
            .expect("trash mutex poisoned")
            .trashed
            .iter()
            .map(|entry| entry.session_id.clone())
            .collect()
    }

    /// Whether `session_id` is trashed.
    #[must_use]
    pub fn contains(&self, session_id: &str) -> bool {
        self.file
            .lock()
            .expect("trash mutex poisoned")
            .trashed
            .iter()
            .any(|entry| entry.session_id == session_id)
    }

    /// Trash `ids` at `now_ms`. An id already trashed keeps its original time.
    ///
    /// # Errors
    /// Returns the write error; memory is unchanged then.
    pub fn insert(&self, ids: &[String], now_ms: i64) -> Result<(), String> {
        let mut file = self.file.lock().expect("trash mutex poisoned");
        let mut next = file.clone();
        for id in ids {
            if !next.trashed.iter().any(|entry| &entry.session_id == id) {
                next.trashed.push(TrashEntry {
                    session_id: id.clone(),
                    trashed_at_ms: now_ms,
                });
            }
        }
        self.persist(&next)?;
        *file = next;
        Ok(())
    }

    /// Remember `digests` as attachments that may be unused now.
    ///
    /// # Errors
    /// Returns the write error; memory is unchanged then.
    pub fn let_go(&self, digests: &HashSet<String>) -> Result<(), String> {
        let mut file = self.file.lock().expect("trash mutex poisoned");
        let mut next = file.clone();
        next.attachments.extend(digests.iter().filter(|digest| !file.attachments.contains(digest)).cloned());
        if next.attachments.len() == file.attachments.len() {
            return Ok(());
        }
        self.persist(&next)?;
        *file = next;
        Ok(())
    }

    /// The attachments given to [`Self::let_go`] and not yet [settled](Self::settle).
    #[must_use]
    pub fn unsettled(&self) -> HashSet<String> {
        self.file.lock().expect("trash mutex poisoned").attachments.iter().cloned().collect()
    }

    /// Forget `digests`: they were removed, or a log names them.
    ///
    /// # Errors
    /// Returns the write error; memory is unchanged then.
    pub fn settle(&self, digests: &HashSet<String>) -> Result<(), String> {
        let mut file = self.file.lock().expect("trash mutex poisoned");
        let mut next = file.clone();
        next.attachments.retain(|digest| !digests.contains(digest));
        if next.attachments.len() == file.attachments.len() {
            return Ok(());
        }
        self.persist(&next)?;
        *file = next;
        Ok(())
    }

    /// Remove `ids` from the trash and return the ones that were in it.
    ///
    /// # Errors
    /// Returns the write error; memory is unchanged then.
    pub fn remove(&self, ids: &[String]) -> Result<Vec<String>, String> {
        let mut file = self.file.lock().expect("trash mutex poisoned");
        let removed = file
            .trashed
            .iter()
            .filter(|entry| ids.contains(&entry.session_id))
            .map(|entry| entry.session_id.clone())
            .collect::<Vec<_>>();
        if removed.is_empty() {
            return Ok(removed);
        }
        let mut next = file.clone();
        next.trashed.retain(|entry| !ids.contains(&entry.session_id));
        self.persist(&next)?;
        *file = next;
        Ok(removed)
    }

    /// Ids trashed at least `retention_days` days before `now_ms`.
    #[must_use]
    pub fn expired(&self, now_ms: i64, retention_days: u32) -> Vec<String> {
        let limit = i64::from(retention_days) * MS_PER_DAY;
        self.file
            .lock()
            .expect("trash mutex poisoned")
            .trashed
            .iter()
            .filter(|entry| now_ms - entry.trashed_at_ms >= limit)
            .map(|entry| entry.session_id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> (PathBuf, TrashStore) {
        let dir = std::env::temp_dir().join(format!("dsh-trash-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session-trash.json");
        let _ = std::fs::remove_file(&path);
        let store = TrashStore::open(&path).unwrap();
        (path, store)
    }

    #[test]
    fn attachments_stay_unsettled_across_a_restart() {
        let (path, trash) = store("attachments");
        let set = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<HashSet<_>>();
        trash.insert(&["a".into()], 1_000).unwrap();
        trash.let_go(&set(&["1", "2"])).unwrap();
        trash.let_go(&set(&["2", "3"])).unwrap();
        trash.remove(&["a".into()]).unwrap();
        let trash = TrashStore::open(&path).unwrap();
        assert_eq!(trash.unsettled(), set(&["1", "2", "3"]));
        trash.settle(&set(&["1", "3", "9"])).unwrap();
        assert_eq!(TrashStore::open(&path).unwrap().unsettled(), set(&["2"]));
    }

    #[test]
    fn insert_remove_and_reopen() {
        let (path, trash) = store("roundtrip");
        trash.insert(&["a".into()], 1_000).unwrap();
        trash.insert(&["b".into()], 1_500).unwrap();
        trash.insert(&["a".into(), "c".into()], 2_000).unwrap();
        let listed = trash.list();
        assert_eq!(
            listed.iter().map(|e| e.session_id.as_str()).collect::<Vec<_>>(),
            ["c", "b", "a"]
        );
        assert_eq!(listed[2].trashed_at_ms, 1_000, "repeat keeps first time");
        assert_eq!(trash.remove(&["b".into(), "zz".into()]).unwrap(), ["b"]);
        let reopened = TrashStore::open(&path).unwrap();
        assert!(reopened.contains("a") && reopened.contains("c") && !reopened.contains("b"));
    }

    #[test]
    fn expiry_uses_injected_clock() {
        let (_, trash) = store("expiry");
        trash.insert(&["old".into()], 0).unwrap();
        trash.insert(&["new".into()], 10 * MS_PER_DAY).unwrap();
        assert!(trash.expired(29 * MS_PER_DAY, 30).is_empty());
        assert_eq!(trash.expired(30 * MS_PER_DAY, 30), ["old"]);
        assert_eq!(trash.expired(41 * MS_PER_DAY, 30).len(), 2);
    }

    #[test]
    fn saved_settings_are_validated() {
        use serde_json::json;
        assert!(validate_settings(&json!({})).is_ok());
        assert!(validate_settings(&json!({"retentionDays": 7, "attachmentSweepGraceSeconds": 0})).is_ok());
        for bad in [
            json!({"retentionDays": 0}),
            json!({"retentionDays": 3651}),
            json!({"retentionDays": "7"}),
            json!({"retentionDays": 1.5}),
            json!({"attachmentSweepGraceSeconds": -1}),
            json!({"attachmentSweepGraceSeconds": MAX_SWEEP_GRACE_SECONDS + 1}),
            json!({"unknown": 1}),
            json!([]),
        ] {
            assert!(validate_settings(&bad).is_err(), "{bad} should be rejected");
        }
        let saved = json!({"retentionDays": 7, "attachmentSweepGraceSeconds": 90});
        assert_eq!(saved_retention_days(&saved), Some(7));
        assert_eq!(saved_sweep_grace(&saved), Some(std::time::Duration::from_secs(90)));
        assert_eq!(saved_retention_days(&json!({})), None);
    }

    #[test]
    fn retention_is_validated() {
        assert!(validate_retention_days(0).is_err());
        assert!(validate_retention_days(MAX_RETENTION_DAYS + 1).is_err());
        assert_eq!(validate_retention_days(30), Ok(30));
    }
}
