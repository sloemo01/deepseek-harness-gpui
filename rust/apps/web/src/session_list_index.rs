//! Verified Session-list summary index.
//!
//! A list row's log-derived fields (`updatedAt`, `blank`, projection hints)
//! cost a full decode and projection fold of the Session log. This index keeps
//! each computed row beside the exact physical identity of every file it was
//! computed from: the Session's own directory, its parent's and its
//! children's (a parent read can merge child facts), and the running
//! executable, plus the inputs besides fold state that a summary view reads
//! (the `permissions` view derives from the permission composition). The
//! write lease (`session.lock`) counts only by presence and size, since it is
//! never read. A stored row is served only while every one of those
//! identities (`size`, `mtime` ns, `ctime` ns, inode) is unchanged and the
//! summary key set is the same; any difference, absence or unreadable entry
//! falls back to decoding the log. Rows are never served across a rebuild,
//! and the index is off while any summary key is neither in
//! [`LOG_ONLY_SUMMARY_KEYS`] nor has its view inputs in the key.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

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
    "agentTeam",
    "modelSelection",
    "sessionListMetadata",
    "title",
    "tokenUsage",
    "workingDirectory",
];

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
        let covered = |key: &String| {
            LOG_ONLY_SUMMARY_KEYS.contains(&key.as_str())
                || view_inputs.get(key.as_str()).is_some()
        };
        if build.is_null() || !summary_keys.iter().all(covered) {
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

/// Sorted `[name, identity]` of every entry in `dir`, or `null` when the
/// directory cannot be read.
fn directory_identity(dir: &Path) -> Value {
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
        // The write lease is an `flock` target whose bytes are never read; taking
        // it (opening a Session) refreshes its times without changing the log.
        let identity = if name == LEASE_FILENAME {
            json!([metadata.len()])
        } else {
            identity(&metadata)
        };
        entries.push((name, identity));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    json!([dir.to_string_lossy(), entries])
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

fn build_identity() -> &'static Value {
    static BUILD: OnceLock<Value> = OnceLock::new();
    BUILD.get_or_init(|| {
        std::env::current_exe()
            .and_then(|path| Ok((std::fs::metadata(&path)?, path)))
            .map(|(metadata, path)| json!([path.to_string_lossy(), identity(&metadata)]))
            .unwrap_or(Value::Null)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
