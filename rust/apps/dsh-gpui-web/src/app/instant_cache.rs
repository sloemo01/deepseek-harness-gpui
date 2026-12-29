//! Versioned on-disk snapshot of the surfaces that must paint on the first
//! frame: the sidebar's workspaces and their sessions, the model
//! picker's entries and the composer's controls.
//!
//! The snapshot is stale-while-revalidate state, never authority: the Host's
//! `workspace/follow`, `session/list` and `session/modelCatalog` answers
//! replace it. It lives in the profile's `cache` directory, or in a browser in
//! the page's `localStorage` beside the unsent drafts, holds only the fields
//! those surfaces paint (no credentials, no provider error text), and is read
//! once during window construction. A missing, corrupt or foreign-version
//! snapshot is ignored, which leaves the pre-cache behaviour.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, atomic::{AtomicBool, Ordering}},
};

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Bump when a field changes meaning; older files are ignored, not migrated.
pub(crate) const VERSION: u32 = 1;
#[cfg(not(target_arch = "wasm32"))]
const FILE: &str = "instant-ui.snapshot.json";
/// A snapshot is a paint hint; refuse to read an unreasonable one. A page
/// shares its storage with the unsent drafts.
const MAX_BYTES: u64 = if cfg!(target_arch = "wasm32") { 1024 * 1024 } else { 4 * 1024 * 1024 };
/// The newest sessions kept, so that a sidebar opens with its whole list.
pub(crate) const MAX_SESSIONS: usize = if cfg!(target_arch = "wasm32") { 1000 } else { 2000 };
/// Writes within this window collapse into one, newest wins.
#[cfg(not(target_arch = "wasm32"))]
const WRITE_COALESCE: std::time::Duration = std::time::Duration::from_millis(150);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Snapshot {
    pub(crate) version: u32,
    /// In sidebar order; each carries its sessions, newest first.
    pub(crate) workspaces: Vec<CachedWorkspace>,
    /// Sessions outside every workspace.
    pub(crate) loose_sessions: Vec<CachedSession>,
    pub(crate) archived: Vec<String>,
    pub(crate) pinned: Vec<String>,
    pub(crate) models: Option<CachedCatalog>,
    pub(crate) composer: CachedComposer,
    /// The chosen theme, which can differ from the system's.
    pub(crate) theme: Option<String>,
    pub(crate) language: Option<String>,
}

/// What the start page's composer shows besides the model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CachedComposer {
    /// The permission of new sessions.
    pub(crate) permission: Option<String>,
    pub(crate) presets: Vec<CachedPreset>,
    /// The preset of new sessions.
    pub(crate) default_preset: String,
    /// The last `SpeechCatalog`, while dictation is on.
    pub(crate) speech: Option<Value>,
    pub(crate) subscription: Option<super::super::codex::picker::Choices>,
    /// The subscription quota as the composer shows it.
    pub(crate) quota: Option<Value>,
    /// Figures reported by the other plan, without expired windows.
    pub(crate) claude_usage: Option<Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CachedPreset {
    pub(crate) id: String,
    pub(crate) name: Option<String>,
    pub(crate) description: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CachedWorkspace {
    pub(crate) workspace_id: String,
    pub(crate) path: String,
    pub(crate) title: String,
    pub(crate) created_at: String,
    pub(crate) sessions: Vec<CachedSession>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CachedSession {
    pub(crate) session_id: SharedString,
    pub(crate) cwd: Option<String>,
    pub(crate) updated_at: i64,
    pub(crate) title: Option<SharedString>,
    pub(crate) agent_preset: Option<String>,
    pub(crate) running: bool,
}

/// Model picker entries: identity, label and the capabilities the picker
/// paints (description and reasoning efforts). Provider failures are transient
/// and may quote a failing request, so they are never written.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CachedCatalog {
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) reasoning_effort: Option<String>,
    pub(crate) groups: Vec<CachedProvider>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CachedProvider {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) models: Vec<CachedModel>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CachedModel {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) default_effort: Option<String>,
    pub(crate) efforts: Vec<CachedEffort>,
    /// What a subscription model supports.
    pub(crate) codex: Option<super::super::codex::picker::Capabilities>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CachedEffort {
    pub(crate) id: String,
    pub(crate) name: String,
}

/// An existing sidebar row, `(identity, last activity)`, in the order it is
/// painted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RowKey {
    pub(crate) id: String,
    pub(crate) updated_at: i64,
}

impl Snapshot {
    /// Serialize at the current version. The caller already compared content,
    /// so this runs only when the snapshot changed.
    pub(crate) fn encode(&self) -> Option<String> {
        self.encode_within(MAX_BYTES)
    }

    /// The text without the older sessions that make it longer than `limit`.
    fn encode_within(&self, limit: u64) -> Option<String> {
        let mut stamped = self.clone();
        stamped.version = VERSION;
        loop {
            let text = serde_json::to_string(&stamped).ok()?;
            if text.len() as u64 <= limit {
                return Some(text);
            }
            let mut dropped = false;
            let lists = stamped.workspaces.iter_mut().map(|workspace| &mut workspace.sessions);
            for list in lists.chain([&mut stamped.loose_sessions]) {
                dropped |= !list.is_empty();
                list.truncate(list.len() / 2);
            }
            if !dropped {
                return None;
            }
        }
    }

    /// Parse a snapshot written by this version; anything else is ignored.
    pub(crate) fn decode(text: &str) -> Option<Self> {
        serde_json::from_str::<Self>(text)
            .ok()
            .filter(|snapshot| snapshot.version == VERSION)
    }
}

/// Merge a live listing into the order already on screen.
///
/// Rows present in both keep their painted relative order, so a listing that
/// arrives with a different activity order never moves them. Rows only in
/// `live` are inserted newest first, before the first older row; ties break on
/// identity. Rows only in `shown` are dropped because the Host list is the
/// membership authority.
pub(crate) fn reconcile(shown: &[RowKey], live: &[RowKey]) -> Vec<String> {
    let live_by_id: HashMap<&str, &RowKey> =
        live.iter().map(|row| (row.id.as_str(), row)).collect();
    let mut ordered: Vec<RowKey> = shown
        .iter()
        .filter_map(|row| live_by_id.get(row.id.as_str()).map(|row| (*row).clone()))
        .collect();
    let shown: HashSet<&str> = shown.iter().map(|row| row.id.as_str()).collect();
    let mut fresh: Vec<RowKey> = live
        .iter()
        .filter(|row| !shown.contains(row.id.as_str()))
        .cloned()
        .collect();
    fresh.sort_by(|left, right| {
        right
            .updated_at
            .cmp(&left.updated_at)
            .then_with(|| left.id.cmp(&right.id))
    });
    for row in fresh {
        let at = ordered
            .iter()
            .position(|known| {
                known.updated_at < row.updated_at
                    || (known.updated_at == row.updated_at && row.id < known.id)
            })
            .unwrap_or(ordered.len());
        ordered.insert(at, row);
    }
    ordered.into_iter().map(|row| row.id).collect()
}

/// The snapshot read once per process, or `None` when there is nothing usable.
pub(crate) fn load() -> Option<&'static Snapshot> {
    static LOADED: OnceLock<Option<Snapshot>> = OnceLock::new();
    LOADED
        .get_or_init(read)
        .as_ref()
}

/// Where a browser page keeps the snapshot.
#[cfg(target_arch = "wasm32")]
const KEY: &str = "dsh.instant-ui.snapshot";

#[cfg(target_arch = "wasm32")]
fn read() -> Option<Snapshot> {
    let text = crate::platform::local_storage()?.get_item(KEY).ok()??;
    if text.len() as u64 > MAX_BYTES {
        return None;
    }
    Snapshot::decode(&text)
}

/// Keep `snapshot` for the next time the page opens.
#[cfg(target_arch = "wasm32")]
pub(crate) fn schedule_write(snapshot: Arc<Snapshot>) {
    if let Some(text) = snapshot.encode()
        && let Some(storage) = crate::platform::local_storage()
        && let Err(error) = storage.set_item(KEY, &text)
    {
        log::warn!("instant snapshot was not saved: {error:?}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read() -> Option<Snapshot> {
    cache_path().as_deref().and_then(read_at)
}

#[cfg(test)]
fn cache_path() -> Option<PathBuf> {
    None
}

#[cfg(not(any(test, target_arch = "wasm32")))]
fn cache_path() -> Option<PathBuf> {
    Some(profile_dir().join("cache").join(FILE))
}

/// The same profile directory `desktop_runtime::layout` resolves for the
/// window: an explicit project directory wins, else the desktop profile under
/// the harness home.
#[cfg(not(any(test, target_arch = "wasm32")))]
fn profile_dir() -> PathBuf {
    std::env::var_os("DSH_DESKTOP_PROJECT_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dsh_host::desktop_runtime::dsh_home()
                .join("profiles")
                .join("desktop")
        })
}

#[cfg(not(target_arch = "wasm32"))]
fn read_at(path: &Path) -> Option<Snapshot> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > MAX_BYTES {
        return None;
    }
    let text = String::from_utf8(std::fs::read(path).ok()?).ok()?;
    Snapshot::decode(&text)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_at(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temporary, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&temporary, path)
}

#[cfg(not(target_arch = "wasm32"))]
static PENDING: Mutex<Option<Arc<Snapshot>>> = Mutex::new(None);
#[cfg(not(target_arch = "wasm32"))]
static WRITING: AtomicBool = AtomicBool::new(false);

/// Queue `snapshot` for the profile cache. The UI thread only stores the
/// newest one; one coalescing thread encodes and writes off the UI thread.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn schedule_write(snapshot: Arc<Snapshot>) {
    if cache_path().is_none() {
        return;
    }
    *lock_pending() = Some(snapshot);
    if WRITING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        std::thread::sleep(WRITE_COALESCE);
        loop {
            let next = lock_pending().take();
            match next {
                Some(snapshot) => {
                    if let (Some(path), Err(error)) = (cache_path(), write_now(&snapshot)) {
                        log::warn!("instant snapshot was not saved: {error} ({path:?})");
                    }
                }
                None => {
                    WRITING.store(false, Ordering::SeqCst);
                    // A writer that queued after the take above owns the next round.
                    if lock_pending().is_some() && !WRITING.swap(true, Ordering::SeqCst) {
                        continue;
                    }
                    return;
                }
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn write_now(snapshot: &Snapshot) -> std::io::Result<()> {
    let (Some(path), Some(text)) = (cache_path(), snapshot.encode()) else {
        return Ok(());
    };
    write_at(&path, &text)
}

#[cfg(not(target_arch = "wasm32"))]
fn lock_pending() -> std::sync::MutexGuard<'static, Option<Arc<Snapshot>>> {
    PENDING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn tests_never_open_the_profile_snapshot() {
        assert!(cache_path().is_none());
    }

    fn session(id: &str, updated_at: i64) -> CachedSession {
        CachedSession {
            session_id: id.to_owned().into(),
            cwd: Some("/repo".to_owned()),
            updated_at,
            title: Some(format!("Title {id}").into()),
            agent_preset: Some("standard".to_owned()),
            running: false,
        }
    }

    fn sample() -> Snapshot {
        Snapshot {
            version: VERSION,
            workspaces: vec![CachedWorkspace {
                workspace_id: "w1".to_owned(),
                path: "/repo".to_owned(),
                title: "repo".to_owned(),
                created_at: "2026-01-01T00:00:00Z".to_owned(),
                sessions: vec![session("a", 30), session("b", 20)],
            }],
            loose_sessions: vec![session("c", 10)],
            archived: vec!["b".to_owned()],
            pinned: vec!["a".to_owned()],
            models: Some(CachedCatalog {
                provider: "deepseek-account".to_owned(),
                model: "deepseek-chat".to_owned(),
                reasoning_effort: None,
                groups: vec![CachedProvider {
                    id: "deepseek-account".to_owned(),
                    name: "DeepSeek".to_owned(),
                    models: vec![CachedModel {
                        id: "deepseek-chat".to_owned(),
                        name: "DeepSeek Chat".to_owned(),
                        description: Some("chat".to_owned()),
                        default_effort: Some("high".to_owned()),
                        efforts: vec![CachedEffort {
                            id: "high".to_owned(),
                            name: "High".to_owned(),
                        }],
                        codex: None,
                    }],
                }],
            }),
            composer: CachedComposer {
                permission: Some("workspace-write".to_owned()),
                presets: vec![CachedPreset {
                    id: "standard".to_owned(),
                    name: Some("Standard mode".to_owned()),
                    description: None,
                }],
                default_preset: "standard".to_owned(),
                ..CachedComposer::default()
            },
            theme: Some("light".to_owned()),
            language: Some("en".to_owned()),
        }
    }

    fn keys(rows: &[(&str, i64)]) -> Vec<RowKey> {
        rows.iter()
            .map(|(id, updated_at)| RowKey {
                id: (*id).to_owned(),
                updated_at: *updated_at,
            })
            .collect()
    }

    #[test]
    fn snapshot_round_trips_at_the_current_version() {
        let snapshot = sample();
        let text = snapshot.encode().expect("snapshot encodes");
        assert!(text.contains("\"version\":1"));
        assert_eq!(Snapshot::decode(&text), Some(snapshot));
    }

    #[test]
    fn a_snapshot_that_would_not_be_read_loses_its_older_sessions() {
        let mut snapshot = sample();
        snapshot.workspaces[0].sessions = (0..64).map(|at| session(&format!("w{at}"), 1000 - at)).collect();
        snapshot.loose_sessions = (0..8).map(|at| session(&format!("l{at}"), 1000 - at)).collect();
        let whole = snapshot.encode().expect("snapshot encodes");
        assert_eq!(Snapshot::decode(&whole).as_ref(), Some(&snapshot));

        let text = snapshot.encode_within(whole.len() as u64 - 1).expect("a shorter one encodes");
        let read = Snapshot::decode(&text).expect("the snapshot reads");
        assert_eq!(read.workspaces[0].sessions, snapshot.workspaces[0].sessions[..32]);
        assert_eq!(read.loose_sessions, snapshot.loose_sessions[..4]);
        assert_eq!(snapshot.encode_within(10), None);
    }

    #[test]
    fn the_most_sessions_kept_fit_with_long_titles() {
        let mut snapshot = sample();
        snapshot.workspaces[0].sessions = (0..MAX_SESSIONS as i64)
            .map(|at| CachedSession {
                cwd: Some("/Users/someone/projects/a-folder-with-a-long-name/another-one".to_owned()),
                title: Some("A title as long as a sentence can be ".repeat(8).into()),
                ..session(&format!("session-00000000-0000-4000-8000-{at:012}"), at)
            })
            .collect();
        let text = snapshot.encode().expect("snapshot encodes");
        assert_eq!(Snapshot::decode(&text), Some(snapshot));
    }

    #[test]
    fn snapshot_carries_only_paint_fields() {
        let value: serde_json::Value =
            serde_json::from_str(&sample().encode().expect("snapshot encodes")).expect("json");
        let mut top: Vec<&str> = value
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        top.sort_unstable();
        assert_eq!(
            top,
            [
                "archived",
                "composer",
                "language",
                "looseSessions",
                "models",
                "pinned",
                "theme",
                "version",
                "workspaces"
            ]
        );
        let model = &value["models"]["groups"][0]["models"][0];
        let mut fields: Vec<&str> = model
            .as_object()
            .expect("model object")
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        assert_eq!(
            fields,
            ["codex", "defaultEffort", "description", "efforts", "id", "name"]
        );
        assert!(
            !value["models"]
                .as_object()
                .expect("models")
                .contains_key("failures")
        );
    }

    #[test]
    fn a_snapshot_without_composer_controls_still_reads() {
        let mut value: Value =
            serde_json::from_str(&sample().encode().expect("snapshot encodes")).expect("json");
        value.as_object_mut().expect("object").remove("composer");
        let read = Snapshot::decode(&value.to_string()).expect("the snapshot reads");
        assert_eq!(read.composer, CachedComposer::default());
        assert_eq!(read.workspaces, sample().workspaces);
    }

    #[test]
    fn missing_version_is_ignored() {
        assert_eq!(Snapshot::decode(r#"{"workspaces":[]}"#), None);
    }

    #[test]
    fn foreign_version_is_ignored() {
        let mut value: serde_json::Value =
            serde_json::from_str(&sample().encode().expect("snapshot encodes")).expect("json");
        value["version"] = serde_json::json!(VERSION + 1);
        assert_eq!(Snapshot::decode(&value.to_string()), None);
    }

    #[test]
    fn corrupt_snapshot_is_ignored() {
        assert_eq!(Snapshot::decode(""), None);
        assert_eq!(Snapshot::decode("{\"version\":1,\"workspaces\":["), None);
        assert_eq!(Snapshot::decode("\u{0}\u{1}garbage"), None);
    }

    #[test]
    fn snapshot_file_round_trips_and_is_private() {
        let dir = std::env::temp_dir().join(format!(
            "dsh-instant-cache-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|time| time.as_nanos())
                .unwrap_or_default()
        ));
        let path: PathBuf = dir.join("cache").join(FILE);
        let snapshot = sample();
        let text = snapshot.encode().expect("snapshot encodes");
        write_at(&path, &text).expect("snapshot writes");
        assert_eq!(read_at(&path), Some(snapshot));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path)
                .expect("metadata")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&dir).expect("temp dir removed");
    }

    #[test]
    fn oversized_snapshot_is_ignored() {
        let dir = std::env::temp_dir().join(format!(
            "dsh-instant-cache-big-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|time| time.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(FILE);
        std::fs::write(&path, "x".repeat(MAX_BYTES as usize + 1)).expect("oversized write");
        assert_eq!(read_at(&path), None);
        std::fs::remove_dir_all(&dir).expect("temp dir removed");
    }

    #[test]
    fn reconcile_keeps_existing_order_when_live_arrives_out_of_order() {
        let shown = keys(&[("a", 100), ("b", 50), ("c", 10)]);
        let live = keys(&[("c", 30), ("a", 200), ("b", 40)]);
        assert_eq!(reconcile(&shown, &live), vec!["a", "b", "c"]);
    }

    #[test]
    fn reconcile_inserts_new_rows_by_recency() {
        let shown = keys(&[("a", 100), ("b", 40)]);
        let live = keys(&[("b", 40), ("new", 60), ("a", 100), ("old", 5)]);
        assert_eq!(reconcile(&shown, &live), vec!["a", "new", "b", "old"]);
    }

    #[test]
    fn reconcile_drops_rows_the_host_no_longer_lists() {
        let shown = keys(&[("a", 100), ("gone", 70), ("b", 40)]);
        let live = keys(&[("a", 100), ("b", 40)]);
        assert_eq!(reconcile(&shown, &live), vec!["a", "b"]);
    }

    #[test]
    fn reconcile_breaks_timestamp_ties_by_identity() {
        let shown = keys(&[("b", 10)]);
        let live = keys(&[("c", 10), ("b", 10), ("a", 10)]);
        assert_eq!(reconcile(&shown, &live), vec!["a", "b", "c"]);
    }
}
