//! Verified Session-list summary index.
//!
//! A list row's log-derived fields (`updatedAt`, `blank`, projection hints)
//! cost a full decode and projection fold of the Session log. This index keeps
//! each computed row beside the exact physical identity of every file it was
//! computed from: the Session's own directory, its parent's and its
//! children's while its log is in an older format (migrating a parent merges
//! child facts), and the running executable, plus the inputs besides fold state that a summary view reads
//! (the `permissions` view derives from the permission composition). The
//! write lease (`session.lock`) is not part of the log identity. A stored row
//! is served only while every identity (`size`, `mtime` ns, `ctime` ns, inode) is unchanged and the
//! summary key set is the same; any difference, absence or unreadable entry
//! falls back to decoding the log. Rows are never served across a rebuild,
//! and the index is off while any summary key is neither in
//! [`LOG_ONLY_SUMMARY_KEYS`] nor has its view inputs in the key.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use dsh_session_session_persistence::ClosedLog;
use dsh_session_session_persistence_jsonl::units::u020c::lease::LEASE_FILENAME;
use serde_json::{Value, json};

const VERSION: u64 = 3;

/// The composition record beside the rows. An encoded segment writes `~`
/// only before four hex digits, so no row entry can share this name.
const PROFILE_FILENAME: &str = "~profile.json";

/// Summary keys whose wire view reads only its fold state (the Session's
/// events and header), audited per unit.
pub(crate) const LOG_ONLY_SUMMARY_KEYS: &[&str] = &[
    "agentPreset",
    "agentPresetSelectable",
    "agentTeam",
    "conversationContinuation",
    "forgeChangeRequests",
    "forgeWorktree",
    "goal",
    "inbox",
    "modelSelection",
    "plan",
    "sessionListMetadata",
    "sessionWorktree",
    "subagent",
    "subagentCatalog",
    "subagentTiming",
    "title",
    "tokenUsage",
    "userQuestions",
    "workingDirectory",
];

/// The summary keys that turn the index off: neither in
/// [`LOG_ONLY_SUMMARY_KEYS`] nor among `view_inputs`.
pub(crate) fn uncovered_keys(summary_keys: &[String], view_inputs: &Value) -> Vec<String> {
    let covered = |key: &str| {
        LOG_ONLY_SUMMARY_KEYS.contains(&key) || view_inputs.get(key).is_some()
    };
    summary_keys.iter().filter(|key| !covered(key)).cloned().collect()
}

/// The index directory below one backend state root.
pub(crate) struct SessionListIndex {
    root: PathBuf,
}

impl SessionListIndex {
    pub(crate) fn new(state_root: &Path) -> Self {
        Self {
            root: state_root.join("session-list-index"),
        }
    }

    /// The validity key of one row: index version, executable identity,
    /// summary keys, the non-state inputs summary views read (`view_inputs`)
    /// and the identity of every file in `dirs`; `None` when the
    /// executable's identity is unknown, so no row can outlive a rebuild.
    pub(crate) fn key(
        &self,
        summary_keys: &[String],
        view_inputs: &Value,
        dirs: &[PathBuf],
    ) -> Option<Value> {
        let build = build_identity();
        if build.is_null() || !uncovered_keys(summary_keys, view_inputs).is_empty() {
            return None;
        }
        Some(json!({
            "version": VERSION,
            "build": build,
            "summaryKeys": summary_keys,
            "viewInputs": view_inputs,
            "files": dirs.iter().map(|dir| directory_identity(dir)).collect::<Vec<_>>(),
        }))
    }

    /// Build a row key only if it contains the log observed under the writer's lease.
    pub(crate) fn key_for_closed_log(
        &self,
        summary_keys: &[String],
        view_inputs: &Value,
        log: &ClosedLog,
    ) -> Option<Value> {
        let dir = log.path.parent()?.to_path_buf();
        let name = log.path.file_name()?.to_str()?;
        let key = self.key(summary_keys, view_inputs, &[dir])?;
        let stamp = identity(&log.metadata);
        let same = key["files"][0][1].as_array()?.iter()
            .any(|entry| entry[0].as_str() == Some(name) && entry[1] == stamp);
        same.then_some(key)
    }

    /// The stored row of `session_id` when it was computed under `key`.
    pub(crate) fn read(&self, session_id: &str, key: &Value) -> Option<Value> {
        let bytes = std::fs::read(self.entry(session_id)?).ok()?;
        let mut entry: Value = serde_json::from_slice(&bytes).ok()?;
        if entry.get("key") != Some(key) {
            return None;
        }
        entry.get_mut("row").map(Value::take)
    }

    /// Store `row` for `session_id` under `key`, atomically replacing any
    /// earlier entry. Failure only costs a later decode.
    pub(crate) fn write(&self, session_id: &str, key: &Value, row: Value) {
        let Some(path) = self.entry(session_id) else {
            return;
        };
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        self.write_file(name, &json!({ "key": key, "row": row }));
    }

    /// The summary keys and view inputs recorded for the composition with
    /// `fingerprint`, as [`Self::key`] takes them.
    pub(crate) fn profile(&self, fingerprint: &str) -> Option<(Vec<String>, Value)> {
        let bytes = std::fs::read(self.root.join(PROFILE_FILENAME)).ok()?;
        let record: Value = serde_json::from_slice(&bytes).ok()?;
        if record.get("version") != Some(&json!(VERSION))
            || record.get("fingerprint").and_then(Value::as_str) != Some(fingerprint)
        {
            return None;
        }
        let keys = serde_json::from_value(record.get("summaryKeys")?.clone()).ok()?;
        Some((keys, record.get("viewInputs")?.clone()))
    }

    /// Record the summary keys and view inputs a booted composition with
    /// `fingerprint` produced. Returns `false` when a record under the same
    /// fingerprint held different values: the fingerprint then misses an input
    /// those values depend on, and the record is replaced.
    pub(crate) fn record_profile(
        &self,
        fingerprint: &str,
        summary_keys: &[String],
        view_inputs: &Value,
    ) -> bool {
        let consistent = match self.profile(fingerprint) {
            Some((keys, inputs)) => keys == summary_keys && &inputs == view_inputs,
            None => true,
        };
        let record = json!({
            "version": VERSION,
            "fingerprint": fingerprint,
            "summaryKeys": summary_keys,
            "viewInputs": view_inputs,
        });
        self.write_file(PROFILE_FILENAME, &record);
        consistent
    }

    fn write_file(&self, name: &str, value: &Value) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        if std::fs::create_dir_all(&self.root).is_err() {
            return;
        }
        let tmp = self.root.join(format!(
            ".{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let Ok(bytes) = serde_json::to_vec(value) else {
            return;
        };
        if std::fs::write(&tmp, bytes).is_err() || std::fs::rename(&tmp, self.root.join(name)).is_err() {
            // Best effort: a missing entry only costs a later decode.
            let _ = std::fs::remove_file(&tmp);
        }
    }

    fn entry(&self, session_id: &str) -> Option<PathBuf> {
        let segment = dsh_session_session_persistence_jsonl::encode_segment(session_id).ok()?;
        Some(self.root.join(format!("{segment}.json")))
    }
}

fn identity(metadata: &std::fs::Metadata) -> Value {
    use std::os::unix::fs::MetadataExt as _;
    json!([
        metadata.len(),
        metadata.mtime() as i128 * 1_000_000_000 + metadata.mtime_nsec() as i128,
        metadata.ctime() as i128 * 1_000_000_000 + metadata.ctime_nsec() as i128,
        metadata.ino(),
    ])
}

/// Whether `dir` holds a Session log in the current format. Reading such a log
/// opens no other Session's files.
pub(crate) fn holds_current_log(dir: &Path) -> bool {
    current_log_bytes(dir).is_some()
}

/// The size on disk of the Session log in the current format in `dir`.
pub(crate) fn current_log_bytes(dir: &Path) -> Option<u64> {
    let name = format!("session.v{}.jsonl", dsh_core::events::SESSION_FORMAT_VERSION);
    let bytes = |name: &str| std::fs::metadata(dir.join(name)).ok().map(|file| file.len());
    bytes(&format!("{name}.zstd")).or_else(|| bytes(&name))
}

/// Sorted `[name, identity]` of every entry in `dir`, or `null` when the
/// directory cannot be read.
pub(crate) fn directory_identity(dir: &Path) -> Value {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Value::Null;
    };
    let mut entries = Vec::new();
    for entry in read {
        let Ok(entry) = entry else {
            return Value::Null;
        };
        let Ok(metadata) = entry.metadata() else {
            return Value::Null;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        // The write lease is an `flock` target whose bytes are never read.
        // Its presence says whether a Session is open, not which log-derived
        // row the log contains, so opening or closing a Session must not
        // invalidate an otherwise verified row.
        if name == LEASE_FILENAME {
            continue;
        }
        entries.push((name, identity(&metadata)));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    json!([dir.to_string_lossy(), entries])
}

/// [`directory_identity`] as one short text, for holding one per Session, and
/// `None` where that is `null`. Parsed, the same takes several times the memory.
pub(crate) fn directory_stamp(dir: &Path) -> Option<Box<str>> {
    let identity = directory_identity(dir);
    (!identity.is_null()).then(|| identity.to_string().into_boxed_str())
}

/// A SHA-256 over the running executable's identity and `inputs`, the
/// values a profile's composition is computed from; `None` when the
/// executable's identity is unknown. Only the digest is ever stored, so
/// secrets among the inputs (configured keys, the launch environment) never
/// reach the index.
pub fn composition_fingerprint(inputs: &Value) -> Option<String> {
    use sha2::Digest as _;
    let build = build_identity();
    if build.is_null() {
        return None;
    }
    let bytes = serde_json::to_vec(&json!({ "version": VERSION, "build": build, "inputs": inputs })).ok()?;
    Some(
        sha2::Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    )
}

#[cfg(target_os = "macos")]
fn parse_macho_uuid(bytes: &[u8]) -> Option<[u8; 16]> {
    use std::convert::TryInto as _;

    let magic = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?);
    let (header_len, command_offset) = match magic {
        0xfeedfacf => (32usize, 16usize),
        0xfeedface => (28usize, 16usize),
        _ => return None,
    };
    let command_count = u32::from_le_bytes(
        bytes
            .get(command_offset..command_offset + 4)?
            .try_into()
            .ok()?,
    ) as usize;
    let commands_len = u32::from_le_bytes(
        bytes
            .get(command_offset + 4..command_offset + 8)?
            .try_into()
            .ok()?,
    ) as usize;
    if commands_len > 1024 * 1024 || bytes.len() < header_len + commands_len {
        return None;
    }
    let mut offset = header_len;
    for _ in 0..command_count {
        let command = u32::from_le_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?);
        let len = u32::from_le_bytes(bytes.get(offset + 4..offset + 8)?.try_into().ok()?) as usize;
        if len < 8 || offset + len > header_len + commands_len {
            return None;
        }
        if command == 0x1b && len == 24 {
            return bytes.get(offset + 8..offset + 24)?.try_into().ok();
        }
        offset += len;
    }
    None
}

#[cfg(target_os = "macos")]
fn macho_uuid(path: &Path) -> Option<String> {
    use std::io::{Read as _, Seek as _, SeekFrom};

    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0u8; 32];
    file.read_exact(&mut header).ok()?;
    let magic = u32::from_le_bytes(header.get(..4)?.try_into().ok()?);
    let header_len = match magic {
        0xfeedfacf => 32usize,
        0xfeedface => 28usize,
        _ => return None,
    };
    let commands_len = u32::from_le_bytes(header.get(20..24)?.try_into().ok()?) as usize;
    if commands_len > 1024 * 1024 {
        return None;
    }
    let mut bytes = vec![0u8; header_len + commands_len];
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    let uuid = parse_macho_uuid(&bytes)?;
    Some(
        uuid.iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>(),
    )
}

fn executable_identity(path: &Path) -> Value {
    #[cfg(target_os = "macos")]
    if let Some(uuid) = macho_uuid(path) {
        // `LC_UUID` is embedded in the executable, so replacing the app with
        // a byte-identical clone does not invalidate verified rows.
        return json!(["macho-uuid", uuid]);
    }
    std::fs::metadata(path)
        .map(|metadata| json!([path.to_string_lossy(), identity(&metadata)]))
        .unwrap_or(Value::Null)
}

fn build_identity() -> &'static Value {
    static BUILD: OnceLock<Value> = OnceLock::new();
    BUILD.get_or_init(|| {
        std::env::current_exe()
            .map(|path| executable_identity(&path))
            .unwrap_or(Value::Null)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_stamp_is_short_and_changes_with_the_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("session.jsonl"), "one").unwrap();
        let first = directory_stamp(dir.path()).unwrap();
        assert_eq!(directory_stamp(dir.path()).unwrap(), first);
        assert!(first.len() < dir.path().to_string_lossy().len() + 120);
        std::fs::write(dir.path().join("session.jsonl"), "one two").unwrap();
        assert_ne!(directory_stamp(dir.path()).unwrap(), first);
        assert_eq!(directory_stamp(&dir.path().join("missing")), None);
    }

    #[test]
    fn a_composition_record_is_served_only_for_its_fingerprint_and_reports_contradictions() {
        let root = tempfile::tempdir().unwrap();
        let index = SessionListIndex::new(root.path());
        let keys = vec!["title".to_owned()];
        let inputs = json!({});
        assert_eq!(index.profile("a"), None);
        assert!(index.record_profile("a", &keys, &inputs));
        assert_eq!(index.profile("a"), Some((keys.clone(), inputs.clone())));
        assert_eq!(index.profile("b"), None);
        // The same fingerprint recording the same values is consistent.
        assert!(index.record_profile("a", &keys, &inputs));
        // Different values under one fingerprint are a contradiction; the
        // newer values replace the record.
        let changed = json!({ "permissions": "other" });
        assert!(!index.record_profile("a", &keys, &changed));
        assert_eq!(index.profile("a"), Some((keys, changed)));
    }

    #[test]
    fn only_a_current_log_is_read_without_related_sessions() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!holds_current_log(dir.path()));
        std::fs::write(dir.path().join("session.v3.jsonl.zstd"), b"log").unwrap();
        assert!(!holds_current_log(dir.path()));
        std::fs::write(dir.path().join("session.v4.jsonl.zstd"), b"log").unwrap();
        assert!(holds_current_log(dir.path()));
        assert_eq!(current_log_bytes(dir.path()), Some(3));
    }

    #[test]
    fn a_write_lease_does_not_change_a_row_key() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("session.v4.jsonl.zstd"), b"log").unwrap();
        let without_lease = directory_identity(dir.path());
        std::fs::write(dir.path().join(LEASE_FILENAME), b"").unwrap();
        assert_eq!(without_lease, directory_identity(dir.path()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macho_identity_survives_a_byte_identical_rename() {
        let exe = std::env::current_exe().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let clone = dir.path().join("clone");
        std::fs::hard_link(&exe, &clone).unwrap();
        let identity = executable_identity(&exe);
        assert_eq!(identity, executable_identity(&clone));
        assert_eq!(identity[0], json!("macho-uuid"));
    }
}
