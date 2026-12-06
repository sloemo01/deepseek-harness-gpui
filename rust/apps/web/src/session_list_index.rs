//! Verified Session-list summary index.
//!
//! A list row's log-derived fields (`updatedAt`, `blank`, projection hints)
//! cost a full decode and projection fold of the Session log. This index keeps
//! each computed row beside the exact physical identity of every file it was
//! computed from: the Session's own directory, its parent's and its
//! children's (a parent read can merge child facts), and the running
//! executable. A stored row is served only while every one of those
//! identities (`size`, `mtime` ns, `ctime` ns, inode) is unchanged and the
//! summary key set is the same; any difference, absence or unreadable entry
//! falls back to decoding the log. Rows are never served across a rebuild.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use serde_json::{Value, json};

const VERSION: u64 = 1;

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
    /// summary keys and the identity of every file in `dirs`; `None` when the
    /// executable's identity is unknown, so no row can outlive a rebuild.
    pub(crate) fn key(&self, summary_keys: &[String], dirs: &[PathBuf]) -> Option<Value> {
        let build = build_identity();
        if build.is_null() {
            return None;
        }
        Some(json!({
            "version": VERSION,
            "build": build,
            "summaryKeys": summary_keys,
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
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let Some(path) = self.entry(session_id) else {
            return;
        };
        if std::fs::create_dir_all(&self.root).is_err() {
            return;
        }
        let tmp = self.root.join(format!(
            ".{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let Ok(bytes) = serde_json::to_vec(&json!({ "key": key, "row": row })) else {
            return;
        };
        if std::fs::write(&tmp, bytes).is_err() || std::fs::rename(&tmp, &path).is_err() {
            // Best effort: the row is recomputed from the log next time.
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
        entries.push((entry.file_name().to_string_lossy().into_owned(), identity(&metadata)));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    json!([dir.to_string_lossy(), entries])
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
