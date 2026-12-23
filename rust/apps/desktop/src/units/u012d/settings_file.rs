//! Internal exact settings-file seam used by `update-settings`.
//!
//! The owning migration unit for `settings-file.ts` is outside this lane. This
//! implementation is intentionally private to `u012d` and covers the behavior
//! consumed here: independent field validation, missing-file defaults, unknown
//! field preservation, private modes, atomic replacement, cross-process writer
//! serialization, and write-effect classification. Integration can replace it
//! with the cross-unit owner without changing the public update-settings API.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use dsh_prelude::serde_json::{Map, Value, json};

use super::types::{
    DesktopSettingsField, DesktopSettingsFileError, DesktopSettingsInvalidReason,
    DesktopSettingsProblem, DesktopSettingsRead, DesktopSettingsWriteEffect,
    DesktopSettingsWriteOperation, DesktopUpdateChannel, DesktopUpdatePreferenceField,
};

const LOCK_RETRY_INITIAL_MS: u64 = 20;
const LOCK_RETRY_MAX_MS: u64 = 200;
const DEFAULT_LOCK_WAIT_MS: u64 = 2_000;
const WINDOWS_RENAME_RETRY_INITIAL_MS: u64 = 20;
const WINDOWS_RENAME_RETRY_MAX_MS: u64 = 200;
const WINDOWS_RENAME_RETRY_LIMIT: usize = 8;

pub fn desktop_settings_path(user_data: &Path) -> PathBuf {
    user_data.join("desktop").join("settings.json")
}

pub struct DesktopSettingsFile {
    pub path: PathBuf,
}

impl DesktopSettingsFile {
    pub fn new(user_data: &Path) -> Self {
        Self {
            path: desktop_settings_path(user_data),
        }
    }

    pub fn read(&self) -> DesktopSettingsRead {
        let raw = match fs::read_to_string(&self.path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return DesktopSettingsRead::Missing;
            }
            Err(error) => {
                return DesktopSettingsRead::Error(Box::new(DesktopSettingsFileError::with_cause(
                    DesktopSettingsProblem::Read,
                    self.path.clone(),
                    error,
                )));
            }
        };
        let value: Value = match dsh_prelude::serde_json::from_str(&raw) {
            Ok(value) => value,
            Err(_) => {
                return DesktopSettingsRead::Error(Box::new(DesktopSettingsFileError::new(
                    DesktopSettingsProblem::Invalid {
                        reason: DesktopSettingsInvalidReason::Json,
                        field: None,
                    },
                    self.path.clone(),
                )));
            }
        };
        self.inspect(value)
    }

    fn inspect(&self, value: Value) -> DesktopSettingsRead {
        if !value.is_object() {
            return DesktopSettingsRead::Error(Box::new(DesktopSettingsFileError::new(
                DesktopSettingsProblem::Invalid {
                    reason: DesktopSettingsInvalidReason::Structure,
                    field: None,
                },
                self.path.clone(),
            )));
        }
        // The oracle's zod `looseObject({}).optional()` accepts an absent
        // `updates` key but rejects an explicit `null`, because JSON has no
        // `undefined`.
        if let Some(updates) = value.get("updates") {
            if !updates.is_object() {
                return DesktopSettingsRead::Error(Box::new(DesktopSettingsFileError::new(
                    DesktopSettingsProblem::Invalid {
                        reason: DesktopSettingsInvalidReason::Structure,
                        field: None,
                    },
                    self.path.clone(),
                )));
            }
        }
        let updates = value
            .get("updates")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let invalid = |field| {
            DesktopSettingsFileError::new(
                DesktopSettingsProblem::Invalid {
                    reason: DesktopSettingsInvalidReason::Field,
                    field: Some(field),
                },
                self.path.clone(),
            )
        };
        // Explicit invalid values, `null` included, never count as absent.
        let allow_test_auth_popup_window = match updates.get("allowTestAuthPopupWindow") {
            None => DesktopSettingsField::Absent,
            Some(Value::Bool(value)) => DesktopSettingsField::Valid(*value),
            Some(_) => DesktopSettingsField::Invalid(Box::new(invalid(
                DesktopUpdatePreferenceField::AllowTestAuthPopupWindow,
            ))),
        };
        let channel = match updates.get("channel") {
            None => DesktopSettingsField::Absent,
            Some(Value::String(value)) => match DesktopUpdateChannel::parse(value) {
                Some(channel) => DesktopSettingsField::Valid(channel),
                None => DesktopSettingsField::Invalid(Box::new(invalid(
                    DesktopUpdatePreferenceField::Channel,
                ))),
            },
            Some(_) => DesktopSettingsField::Invalid(Box::new(invalid(
                DesktopUpdatePreferenceField::Channel,
            ))),
        };
        DesktopSettingsRead::Ready {
            document: value,
            allow_test_auth_popup_window,
            channel,
        }
    }

    /// Patch the channel under the cross-process writer lock, preserving
    /// unknown and unrelated invalid fields. The document is re-read after
    /// acquiring the lock so a contending writer's commit is never
    /// overwritten from a stale snapshot.
    pub fn save_channel(
        &self,
        channel: DesktopUpdateChannel,
    ) -> Result<(), DesktopSettingsFileError> {
        let mut effect = DesktopSettingsWriteEffect::Unchanged;
        let write_error = |error: io::Error, effect| {
            DesktopSettingsFileError::with_cause(
                DesktopSettingsProblem::Write {
                    operation: DesktopSettingsWriteOperation::Save,
                    effect,
                },
                self.path.clone(),
                error,
            )
        };
        if let Some(parent) = self.path.parent() {
            // The oracle's `mkdir { recursive: true, mode: 0o700 }` stamps the
            // mode only on directories it creates; a pre-existing parent
            // keeps its mode.
            let parent_exists = fs::symlink_metadata(parent).is_ok();
            fs::create_dir_all(parent).map_err(|error| write_error(error, effect))?;
            #[cfg(unix)]
            if !parent_exists {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
            }
            #[cfg(not(unix))]
            let _ = parent_exists;
        }
        let lock_path = PathBuf::from(format!("{}.lock", self.path.display()));
        acquire_lock(&lock_path, Duration::from_millis(DEFAULT_LOCK_WAIT_MS))
            .map_err(|error| write_error(error, effect))?;
        let outcome = self.save_channel_locked(channel, &mut effect);
        // The oracle releases the lock in a `finally` with `force: true`: an
        // already-removed lock is not an error, but any other release failure
        // supersedes the operation result so a committed write whose lock
        // leaked is never reported as a clean save.
        match fs::remove_file(&lock_path) {
            Ok(()) => outcome,
            Err(error) if error.kind() == io::ErrorKind::NotFound => outcome,
            Err(error) => Err(write_error(error, effect)),
        }
    }

    fn save_channel_locked(
        &self,
        channel: DesktopUpdateChannel,
        effect: &mut DesktopSettingsWriteEffect,
    ) -> Result<(), DesktopSettingsFileError> {
        let write_error = |error: io::Error, effect| {
            DesktopSettingsFileError::with_cause(
                DesktopSettingsProblem::Write {
                    operation: DesktopSettingsWriteOperation::Save,
                    effect,
                },
                self.path.clone(),
                error,
            )
        };
        let current = self.read();
        if let DesktopSettingsRead::Error(error) = current {
            return Err(*error);
        }
        let mut document = match current {
            DesktopSettingsRead::Ready { document, .. } => {
                document.as_object().cloned().unwrap_or_default()
            }
            DesktopSettingsRead::Missing => Map::new(),
            DesktopSettingsRead::Error(_) => unreachable!(),
        };
        let mut updates = document
            .get("updates")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        updates.insert("channel".into(), json!(channel));
        document.insert("updates".into(), Value::Object(updates));
        let raw = format!(
            "{}\n",
            dsh_prelude::serde_json::to_string_pretty(&Value::Object(document)).unwrap_or_default()
        );
        *effect = DesktopSettingsWriteEffect::Unknown;
        write_file_atomic_blocking(&self.path, raw.as_bytes(), 0o600)
            .map_err(|error| write_error(error, *effect))?;
        *effect = DesktopSettingsWriteEffect::Written;
        Ok(())
    }
}

/// Replace `filename` with `content` in one atomic step. The fresh temp inode
/// carries `mode` stamped at open — replacing a wider-permission file narrows
/// it without a chmod race — and readers observe either the old or the new
/// complete content. On failure the temp file is removed and the error
/// rethrown. Crash durability (fsync) is out of scope, matching the oracle.
fn write_file_atomic_blocking(filename: &Path, content: &[u8], mode: u32) -> io::Result<()> {
    let suffix = dsh_prelude::uuid::Uuid::new_v4().simple().to_string();
    let temp = PathBuf::from(format!("{}.{}.tmp", filename.display(), &suffix[..12]));
    let result = write_exclusive(&temp, content, mode)
        .and_then(|()| rename_atomic_temp_blocking(&temp, filename));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn write_exclusive(path: &Path, content: &[u8], mode: u32) -> io::Result<()> {
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(mode);
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
    }
    let mut file = options.open(path)?;
    file.write_all(content)?;
    file.flush()?;
    Ok(())
}

fn transient_windows_rename_error(error: &io::Error) -> bool {
    if !cfg!(windows) {
        return false;
    }
    matches!(error.kind(), io::ErrorKind::PermissionDenied)
        || matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Replace the target after bounded retries for transient Windows interference.
fn rename_atomic_temp_blocking(temp: &Path, filename: &Path) -> io::Result<()> {
    let mut delay = WINDOWS_RENAME_RETRY_INITIAL_MS;
    for retries in 0.. {
        match fs::rename(temp, filename) {
            Ok(()) => return Ok(()),
            Err(error) => {
                if !transient_windows_rename_error(&error) || retries >= WINDOWS_RENAME_RETRY_LIMIT
                {
                    return Err(error);
                }
            }
        }
        sleep(Duration::from_millis(delay));
        delay = (delay * 2).min(WINDOWS_RENAME_RETRY_MAX_MS);
    }
    unreachable!()
}

/// Whether the holder a `<pid>\n` record names is proven gone.
fn holder_exited(record: &str) -> bool {
    if !record.ends_with('\n')
        || !record[..record.len().saturating_sub(1)]
            .chars()
            .all(|c| c.is_ascii_digit())
    {
        return false;
    }
    let Ok(pid) = record.trim().parse::<u32>() else {
        return false;
    };
    if pid == 0 || pid > 0x7fff_ffff || pid == std::process::id() {
        return false;
    }
    #[cfg(unix)]
    {
        let result = unsafe { libc::kill(pid as libc::pid_t, 0) };
        if result == 0 {
            return false;
        }
        return io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
    }
    #[cfg(not(unix))]
    {
        // Conservative portability behavior: never take over a lock whose
        // holder cannot be proven absent on this platform.
        let _ = pid;
        false
    }
}

fn is_lock_contention(error: &io::Error, lock_path: &Path) -> bool {
    if error.kind() == io::ErrorKind::AlreadyExists {
        return true;
    }
    if error.kind() != io::ErrorKind::PermissionDenied {
        return false;
    }
    fs::symlink_metadata(lock_path).is_ok()
}

/// Remove the lock when its recorded holder exited. Equal-record contenders
/// serialize through a claim file named by that record; the claimant
/// re-reads the lock under the claim and removes it only when it still holds
/// the dead record.
fn take_over_exited_lock(lock_path: &Path) -> io::Result<bool> {
    let Ok(record) = fs::read_to_string(lock_path) else {
        return Ok(false);
    };
    if !holder_exited(&record) {
        return Ok(false);
    }
    let digest = sha256_hex(&record);
    let claim = PathBuf::from(format!(
        "{}.takeover-{}",
        lock_path.display(),
        &digest[..16]
    ));
    match write_exclusive(
        &claim,
        format!("{}\n", std::process::id()).as_bytes(),
        0o600,
    ) {
        Ok(()) => {}
        Err(error)
            if error.kind() == io::ErrorKind::AlreadyExists
                || error.kind() == io::ErrorKind::PermissionDenied =>
        {
            return Ok(false);
        }
        Err(error) => return Err(error),
    }
    let result = take_over_under_claim(lock_path, &record);
    let _ = fs::remove_file(&claim);
    result
}

fn take_over_under_claim(lock_path: &Path, record: &str) -> io::Result<bool> {
    if fs::read_to_string(lock_path).ok().as_deref() != Some(record) || !holder_exited(record) {
        return Ok(false);
    }
    match fs::remove_file(lock_path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(_) => Ok(false),
    }
}

fn sha256_hex(text: &str) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(text.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Acquire the cross-process writer lock at `lock_path`, backing off
/// exponentially until `wait` expires. A lock whose recorded process no
/// longer exists is taken over; any other lock is waited for.
fn acquire_lock(lock_path: &Path, wait: Duration) -> io::Result<()> {
    let deadline = Instant::now() + wait;
    let mut delay = LOCK_RETRY_INITIAL_MS;
    let mut retried_unconfirmed_permission_error = false;
    loop {
        match write_exclusive(
            lock_path,
            format!("{}\n", std::process::id()).as_bytes(),
            0o600,
        ) {
            Ok(()) => return Ok(()),
            Err(error) => {
                if !is_lock_contention(&error, lock_path) {
                    if !cfg!(windows)
                        || error.kind() != io::ErrorKind::PermissionDenied
                        || retried_unconfirmed_permission_error
                    {
                        return Err(error);
                    }
                    retried_unconfirmed_permission_error = true;
                } else if take_over_exited_lock(lock_path)? {
                    continue;
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "atomic-write: timed out waiting for the writer lock at {}",
                    lock_path.display()
                ),
            ));
        }
        sleep(Duration::from_millis(delay));
        delay = (delay * 2).min(LOCK_RETRY_MAX_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_fields_are_independent_and_unknown_fields_survive() {
        let root = std::env::temp_dir().join(format!(
            "dsh-settings-test-{}-{}",
            std::process::id(),
            dsh_prelude::uuid::Uuid::new_v4()
        ));
        let file = DesktopSettingsFile::new(&root);
        fs::create_dir_all(file.path.parent().unwrap()).unwrap();
        fs::write(
            &file.path,
            r#"{"other":1,"updates":{"channel":"bad","future":2}}"#,
        )
        .unwrap();
        let DesktopSettingsRead::Ready { channel, .. } = file.read() else {
            panic!("ready")
        };
        assert!(matches!(channel, DesktopSettingsField::Invalid(_)));
        file.save_channel(DesktopUpdateChannel::Stable).unwrap();
        let saved: Value =
            dsh_prelude::serde_json::from_str(&fs::read_to_string(&file.path).unwrap()).unwrap();
        assert_eq!(saved["other"], 1);
        assert_eq!(saved["updates"]["future"], 2);
        assert_eq!(saved["updates"]["channel"], "stable");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn explicit_null_fields_and_updates_are_invalid_never_absent() {
        let root = std::env::temp_dir().join(format!(
            "dsh-settings-test-{}-{}",
            std::process::id(),
            dsh_prelude::uuid::Uuid::new_v4()
        ));
        let file = DesktopSettingsFile::new(&root);
        fs::create_dir_all(file.path.parent().unwrap()).unwrap();

        // `updates: null` is a structure failure in the oracle: zod's
        // `optional` accepts absence, never an explicit null.
        fs::write(&file.path, r#"{"updates":null}"#).unwrap();
        assert!(matches!(
            file.read(),
            DesktopSettingsRead::Error(ref error) if matches!(
                error.problem,
                DesktopSettingsProblem::Invalid {
                    reason: DesktopSettingsInvalidReason::Structure,
                    field: None,
                }
            )
        ));

        // Explicit null fields are invalid, never absent.
        fs::write(
            &file.path,
            r#"{"updates":{"channel":null,"allowTestAuthPopupWindow":null}}"#,
        )
        .unwrap();
        let DesktopSettingsRead::Ready {
            channel,
            allow_test_auth_popup_window,
            ..
        } = file.read()
        else {
            panic!("ready")
        };
        assert!(matches!(channel, DesktopSettingsField::Invalid(_)));
        assert!(matches!(
            allow_test_auth_popup_window,
            DesktopSettingsField::Invalid(_)
        ));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn malformed_and_truncated_documents_are_never_replaced() {
        let root = std::env::temp_dir().join(format!(
            "dsh-settings-test-{}-{}",
            std::process::id(),
            dsh_prelude::uuid::Uuid::new_v4()
        ));
        let file = DesktopSettingsFile::new(&root);
        fs::create_dir_all(file.path.parent().unwrap()).unwrap();
        for raw in [
            "{truncated-write",
            "null",
            "[]",
            r#"{"updates":[]}"#,
            r#"{"updates":true}"#,
        ] {
            fs::write(&file.path, raw).unwrap();
            let error = file.save_channel(DesktopUpdateChannel::Stable).unwrap_err();
            assert!(matches!(
                error.problem,
                DesktopSettingsProblem::Invalid { .. }
            ));
            assert_eq!(fs::read_to_string(&file.path).unwrap(), raw);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn contending_writers_serialize_through_the_lock_without_losing_fields() {
        let root = std::env::temp_dir().join(format!(
            "dsh-settings-test-{}-{}",
            std::process::id(),
            dsh_prelude::uuid::Uuid::new_v4()
        ));
        let file = DesktopSettingsFile::new(&root);
        fs::create_dir_all(file.path.parent().unwrap()).unwrap();
        fs::write(&file.path, r#"{"updates":{"channel":"nightly"}}"#).unwrap();
        let lock_path = PathBuf::from(format!("{}.lock", file.path.display()));
        acquire_lock(&lock_path, Duration::from_millis(DEFAULT_LOCK_WAIT_MS)).unwrap();
        let writer = {
            let file = DesktopSettingsFile {
                path: file.path.clone(),
            };
            std::thread::spawn(move || file.save_channel(DesktopUpdateChannel::Stable))
        };
        sleep(Duration::from_millis(100));
        assert!(!writer.is_finished());
        // A contender that commits after the lock releases is re-read, not
        // overwritten from a stale snapshot.
        fs::write(
            &file.path,
            r#"{"updates":{"channel":"nightly","future":3},"other":4}"#,
        )
        .unwrap();
        fs::remove_file(&lock_path).unwrap();
        writer.join().unwrap().unwrap();
        let saved: Value =
            dsh_prelude::serde_json::from_str(&fs::read_to_string(&file.path).unwrap()).unwrap();
        assert_eq!(saved["updates"]["channel"], "stable");
        assert_eq!(saved["updates"]["future"], 3);
        assert_eq!(saved["other"], 4);
        assert!(!lock_path.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn replacement_carries_owner_only_permissions_without_a_chmod_race() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!(
            "dsh-settings-test-{}-{}",
            std::process::id(),
            dsh_prelude::uuid::Uuid::new_v4()
        ));
        let file = DesktopSettingsFile::new(&root);
        fs::create_dir_all(file.path.parent().unwrap()).unwrap();
        fs::write(&file.path, "{}").unwrap();
        fs::set_permissions(&file.path, fs::Permissions::from_mode(0o644)).unwrap();
        file.save_channel(DesktopUpdateChannel::Stable).unwrap();
        assert_eq!(
            fs::metadata(&file.path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // No temp or lock residue survives a completed save.
        let residue: Vec<_> = fs::read_dir(file.path.parent().unwrap())
            .unwrap()
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().to_string_lossy().into_owned();
                (name != "settings.json").then_some(name)
            })
            .collect();
        assert_eq!(residue, Vec::<String>::new());
        let _ = fs::remove_dir_all(&root);
    }
}
