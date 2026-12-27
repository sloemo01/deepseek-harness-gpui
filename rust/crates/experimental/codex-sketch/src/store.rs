//! Saved drafts and what is kept of unsaved boards (sketch-drafts.js). Both
//! share one limit on disk; a write that would pass it changes nothing.
use super::{
    document::Document,
    state::{Draft, Error, Kind},
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_STORAGE: usize = 32 * 1024 * 1024;
const MAX_ROWS: usize = 20;

#[derive(Serialize, Deserialize)]
pub(crate) struct Row {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub updated: u64,
    pub doc: Document,
}
#[derive(Default, Serialize, Deserialize)]
struct Index {
    drafts: Vec<Draft>,
    /// Unsaved boards, by session.
    recovery: Vec<Draft>,
}

#[derive(Clone, Copy, PartialEq)]
enum Of {
    Drafts,
    Recovery,
}
impl Index {
    fn rows(&mut self, of: Of) -> &mut Vec<Draft> {
        match of {
            Of::Drafts => &mut self.drafts,
            Of::Recovery => &mut self.recovery,
        }
    }
}

pub struct Store {
    root: PathBuf,
    lock: Mutex<()>,
}

/// A file name for any id.
fn file_name(id: &str) -> String {
    let mut out = String::new();
    for byte in id.bytes() {
        match byte {
            b'a'..=b'z' | b'0'..=b'9' | b'-' => out.push(byte as char),
            _ => out.push_str(&format!("_{byte:02x}")),
        }
    }
    out.truncate(200);
    out + ".json"
}
fn write(path: &Path, text: &str) -> Result<(), Error> {
    let part = path.with_extension("part");
    std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, path)).map_err(failed)
}
fn failed(error: std::io::Error) -> Error {
    Error::from(format!("Draft storage failed: {error}"))
}
fn remove(path: &Path) -> Result<(), Error> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(failed(error)),
        _ => Ok(()),
    }
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root, lock: Mutex::default() }
    }
    fn path(&self, of: Of, id: &str) -> PathBuf {
        self.root.join(if of == Of::Drafts { "drafts" } else { "recovery" }).join(file_name(id))
    }
    fn index(&self) -> Index {
        let kept = std::fs::read_to_string(self.root.join("index.json")).ok();
        kept.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_else(|| {
            let mut index = Index::default();
            for (of, name) in [(Of::Drafts, "drafts"), (Of::Recovery, "recovery")] {
                let files = std::fs::read_dir(self.root.join(name)).into_iter().flatten().flatten();
                let rows = files.filter_map(|file| {
                    let text = std::fs::read_to_string(file.path()).ok()?;
                    let row: Row = serde_json::from_str(&text).ok()?;
                    Some(Draft { id: row.id, name: row.name, updated: row.updated, size: text.len() })
                });
                index.rows(of).extend(rows);
            }
            index
        })
    }
    fn write_index(&self, index: &Index) -> Result<(), Error> {
        write(&self.root.join("index.json"), &serde_json::to_string(index).map_err(|e| Error::from(e.to_string()))?)
    }
    fn put(&self, of: Of, row: &Row, recovery: Option<&str>) -> Result<(), Error> {
        let _lock = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut index = self.index();
        let text = serde_json::to_string(row).map_err(|e| Error::from(e.to_string()))?;
        if let Some(session) = recovery {
            index.recovery.retain(|other| other.id != session);
        }
        index.rows(of).retain(|other| other.id != row.id);
        if index.rows(of).len() >= MAX_ROWS {
            return Err(Error {
                kind: Kind::DraftLimit,
                message: "The 20-draft limit is reached. Export first, or remove an unwanted draft before saving.".into(),
            });
        }
        let used: usize = index.drafts.iter().chain(&index.recovery).map(|row| row.size).sum();
        if used + text.len() > MAX_STORAGE {
            return Err(Error {
                kind: Kind::StorageLimit,
                message: "Draft storage is full. Export first, or remove an unwanted draft before saving.".into(),
            });
        }
        for folder in ["drafts", "recovery"] {
            std::fs::create_dir_all(self.root.join(folder)).map_err(failed)?;
        }
        write(&self.path(of, &row.id), &text)?;
        let (id, name) = (row.id.clone(), row.name.clone());
        index.rows(of).push(Draft { id, name, updated: row.updated, size: text.len() });
        self.write_index(&index)?;
        recovery.map_or(Ok(()), |session| remove(&self.path(Of::Recovery, session)))
    }
    fn read(&self, of: Of, id: &str) -> Result<Option<Row>, Error> {
        let _lock = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let text = match std::fs::read_to_string(self.path(of, id)) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failed(error)),
        };
        let row: Row = serde_json::from_str(&text).map_err(|error| Error::from(format!("Draft is damaged: {error}")))?;
        if row.doc.layers.is_empty() || row.doc.width == 0 || row.doc.height == 0 {
            return Err("Draft is damaged".to_owned().into());
        }
        Ok(Some(row))
    }
    fn clear(&self, of: Of, id: &str) -> Result<(), Error> {
        let _lock = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut index = self.index();
        let before = index.rows(of).len();
        index.rows(of).retain(|row| row.id != id);
        if index.rows(of).len() != before {
            self.write_index(&index)?;
        }
        remove(&self.path(of, id))
    }

    /// The saved drafts, the newest first.
    pub fn list(&self) -> Vec<Draft> {
        let _lock = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut drafts = self.index().drafts;
        drafts.sort_by_key(|draft| std::cmp::Reverse(draft.updated));
        drafts
    }
    pub fn delete(&self, id: &str) -> Result<(), Error> {
        self.clear(Of::Drafts, id)
    }
    /// Saves a draft, and drops what was kept of the session's unsaved board.
    pub(crate) fn save(&self, row: &Row, session: &str) -> Result<(), Error> {
        self.put(Of::Drafts, row, Some(session))
    }
    pub(crate) fn get(&self, id: &str) -> Result<Option<Row>, Error> {
        self.read(Of::Drafts, id)
    }
    pub(crate) fn checkpoint(&self, row: &Row) -> Result<(), Error> {
        self.put(Of::Recovery, row, None)
    }
    pub(crate) fn recover(&self, session: &str) -> Result<Option<Row>, Error> {
        self.read(Of::Recovery, session)
    }
    pub(crate) fn clear_recovery(&self, session: &str) -> Result<(), Error> {
        self.clear(Of::Recovery, session)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A folder of its own for one test, removed when it ends.
    pub(crate) struct Folder(pub PathBuf);
    impl Folder {
        pub(crate) fn new() -> Self {
            Self(std::env::temp_dir().join(format!("dsh-sketch-{}", uuid::Uuid::new_v4())))
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn row(id: &str, updated: u64, width: u32) -> Row {
        Row { id: id.into(), name: format!("Draft {id}"), updated, doc: Document { width, ..Document::default() } }
    }

    #[test]
    fn a_full_store_keeps_its_drafts_and_the_unsaved_board() {
        let folder = Folder::new();
        let store = Store::new(folder.0.clone());
        for i in 0..20 {
            store.save(&row(&i.to_string(), i, 100 + i as u32), "other").unwrap();
        }
        store.checkpoint(&row("A/session", 21, 7)).unwrap();
        assert_eq!(store.save(&row("overflow", 22, 1), "A/session").unwrap_err().kind, Kind::DraftLimit);
        assert_eq!(store.recover("A/session").unwrap().unwrap().doc.width, 7);
        store.save(&row("0", 23, 9), "A/session").unwrap();
        assert!(store.recover("A/session").unwrap().is_none());
        let list = store.list();
        assert_eq!((list.len(), list[0].id.as_str(), store.get("0").unwrap().unwrap().doc.width), (20, "0", 9));
        // Without its index, the list is read from the drafts.
        std::fs::remove_file(folder.0.join("index.json")).unwrap();
        assert_eq!(store.list(), list);
        store.delete("0").unwrap();
        assert!(store.get("0").unwrap().is_none() && store.list().len() == 19);
    }

    #[test]
    fn a_draft_too_large_to_keep_changes_nothing() {
        let folder = Folder::new();
        let store = Store::new(folder.0.clone());
        store.save(&row("a", 1, 5), "s").unwrap();
        let mut large = row("a", 2, 6);
        large.name = "x".repeat(MAX_STORAGE);
        assert_eq!(store.save(&large, "s").unwrap_err().kind, Kind::StorageLimit);
        assert_eq!(store.get("a").unwrap().unwrap().doc.width, 5);
    }
}
