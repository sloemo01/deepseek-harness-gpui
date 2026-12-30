//! Folders a workspace has beside its main folder, the `path` of its record.
//!
//! They live in a file of their own, so a workspace with one folder stays
//! stored as before, and a DSH without this feature keeps every workspace.

use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_prelude::serde_json;
use dsh_prelude::tokio::fs;
use dsh_prelude::tracing;
use dsh_prelude::uuid::Uuid;

use super::{WorkspaceId, WorkspaceRegistry};

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
struct FoldersFile {
    version: u32,
    workspaces: BTreeMap<WorkspaceId, Vec<String>>,
}

#[derive(Default)]
pub(super) struct OtherFolders {
    file: OnceLock<PathBuf>,
    by_workspace: RwLock<BTreeMap<WorkspaceId, Vec<String>>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceFoldersError {
    UnknownWorkspace,
    Invalid(String),
    Storage(String),
}

/// Whether `path` is a directory and still names it directly. A folder that
/// was replaced by a link must not lead the sandbox elsewhere.
pub fn folder_available(path: &str) -> bool {
    Path::new(path).is_absolute()
        && std::fs::canonicalize(path).is_ok_and(|real| real == Path::new(path) && real.is_dir())
}

fn parse(bytes: &[u8]) -> Option<FoldersFile> {
    serde_json::from_slice::<FoldersFile>(bytes)
        .ok()
        .filter(|file| file.version == VERSION)
}

/// Writes `bytes` under another name and renames that onto `path`.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension(format!("tmp-{}", Uuid::new_v4().simple()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| std::fs::rename(&temporary, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Stores the new content, keeping what was there before next to it.
fn save(path: &Path, workspaces: &BTreeMap<WorkspaceId, Vec<String>>) -> io::Result<()> {
    match std::fs::read(path) {
        Ok(old)
            if serde_json::from_slice::<serde_json::Value>(&old).ok()
                .and_then(|value| value["version"].as_u64())
                .is_some_and(|version| version > u64::from(VERSION)) =>
        {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "workspace folders were saved by a newer version"));
        }
        Ok(old) if parse(&old).is_none() => replace(
            &beside(path, &format!(".unreadable-{}", Uuid::new_v4().simple())),
            &old,
        )?,
        Ok(old) => replace(&beside(path, ".bak"), &old)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let file = FoldersFile {
        version: VERSION,
        workspaces: workspaces.clone(),
    };
    replace(path, &serde_json::to_vec_pretty(&file)?)?;
    if let Some(parent) = path.parent()
        && let Ok(directory) = std::fs::File::open(parent)
    {
        let _ = directory.sync_all();
    }
    Ok(())
}

impl OtherFolders {
    pub(super) fn get(&self, id: &WorkspaceId) -> Vec<String> {
        self.by_workspace
            .read()
            .expect("workspace folders lock poisoned")
            .get(id)
            .cloned()
            .unwrap_or_default()
    }

    /// Call under the registry's operation lock.
    fn put(&self, id: &WorkspaceId, folders: Vec<String>) -> io::Result<()> {
        let mut next = self
            .by_workspace
            .read()
            .expect("workspace folders lock poisoned")
            .clone();
        if folders.is_empty() {
            if next.remove(id).is_none() {
                return Ok(());
            }
        } else {
            if next.get(id) == Some(&folders) {
                return Ok(());
            }
            next.insert(id.clone(), folders);
        }
        if let Some(file) = self.file.get() {
            save(file, &next)?;
        }
        *self
            .by_workspace
            .write()
            .expect("workspace folders lock poisoned") = next;
        Ok(())
    }

    pub(super) fn forget(&self, id: &WorkspaceId) {
        if let Err(error) = self.put(id, Vec::new()) {
            tracing::warn!("cannot drop the folders of workspace '{}': {}", id, error);
        }
    }
}

impl WorkspaceRegistry {
    /// Reads the other folders from `file` once and stores changes there.
    /// An unreadable file grants no folders.
    pub fn keep_other_folders_in(&self, file: PathBuf) {
        let folders = &self.inner.folders;
        if folders.file.set(file.clone()).is_err() {
            return;
        }
        match std::fs::read(&file) {
            Ok(bytes) => match parse(&bytes) {
                Some(stored) => {
                    *folders
                        .by_workspace
                        .write()
                        .expect("workspace folders lock poisoned") = stored.workspaces;
                }
                None => tracing::warn!("unreadable workspace folders file '{}'", file.display()),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!("cannot read '{}': {}", file.display(), error),
        }
    }

    /// The folders of a workspace after its main folder, in their order.
    pub fn other_folders(&self, id: &WorkspaceId) -> Vec<String> {
        self.inner.folders.get(id)
    }

    /// Replaces the folders after the main one. A folder that is new must be
    /// a directory; one that is stored stays even while it is missing.
    pub async fn set_other_folders(
        &self,
        id: &WorkspaceId,
        folders: Vec<String>,
    ) -> Result<(), WorkspaceFoldersError> {
        let _guard = self.inner.operation.lock().await;
        let main = self
            .get(id)
            .ok_or(WorkspaceFoldersError::UnknownWorkspace)?
            .path();
        let stored = self.other_folders(id);
        let mut next: Vec<String> = Vec::new();
        for folder in folders {
            let folder = if stored.contains(&folder) {
                folder
            } else {
                let invalid = || WorkspaceFoldersError::Invalid(format!(
                    "environment directory '{folder}' does not resolve to a directory"
                ));
                if !Path::new(&folder).is_absolute() {
                    return Err(invalid());
                }
                let real = fs::canonicalize(&folder).await.map_err(|_| invalid())?;
                if !fs::metadata(&real).await.is_ok_and(|metadata| metadata.is_dir()) {
                    return Err(WorkspaceFoldersError::Invalid(format!(
                        "environment directory '{folder}' is not a directory"
                    )));
                }
                real.into_os_string().into_string().map_err(|_| invalid())?
            };
            if Path::new(&folder) == Path::new(&main) || next.contains(&folder) {
                return Err(WorkspaceFoldersError::Invalid(format!(
                    "environment directory '{folder}' is listed twice"
                )));
            }
            next.push(folder);
        }
        self.inner
            .folders
            .put(id, next)
            .map_err(|error| WorkspaceFoldersError::Storage(error.to_string()))
    }

    /// The other folders a session may write to now: those of the workspace
    /// that lists one of `sessions` (a chat, then the chats it works for).
    /// Only folders that exist, and none inside another listed folder.
    pub fn writable_folders_of(&self, sessions: &[String]) -> Vec<PathBuf> {
        let by_workspace = self
            .inner
            .folders
            .by_workspace
            .read()
            .expect("workspace folders lock poisoned")
            .clone();
        if by_workspace.is_empty() {
            return Vec::new();
        }
        let found = sessions.iter().find_map(|session| {
            let records = self
                .inner
                .records
                .read()
                .expect("workspace records lock poisoned");
            by_workspace.iter().find_map(|(id, folders)| {
                let record = records.get(id)?;
                record
                    .session_ids
                    .iter()
                    .any(|member| {
                        member.as_str() == session
                            && self.inner.candidate_matches(member, &record.path)
                    })
                    .then(|| (record.path.clone(), folders.clone()))
            })
        });
        let Some((main, folders)) = found else {
            return Vec::new();
        };
        let present: Vec<&String> = folders
            .iter()
            .filter(|folder| folder_available(folder))
            .collect();
        present
            .iter()
            .filter(|folder| {
                let inside = |outer: &str| Path::new(folder.as_str()).starts_with(outer);
                !inside(&main)
                    && !present
                        .iter()
                        .any(|outer| *outer != **folder && inside(outer))
            })
            .map(|folder| PathBuf::from(folder.as_str()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::{MemorySessionCatalog, SessionHeader, WorkspaceRegistry};
    use super::*;

    fn directory(root: &Path, name: &str) -> String {
        let path = root.join(name);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::canonicalize(path)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    fn scratch() -> PathBuf {
        let root = std::env::temp_dir().join(format!("dsh-folders-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::canonicalize(root).unwrap()
    }

    async fn registry(main: &str, file: &Path) -> (WorkspaceRegistry, WorkspaceId) {
        let catalog = Arc::new(MemorySessionCatalog::new(vec![SessionHeader::new(
            "chat",
            1,
            Some(main.to_owned()),
        )]));
        let registry = WorkspaceRegistry::new(catalog);
        registry.keep_other_folders_in(file.to_owned());
        registry.start().await.unwrap();
        let workspace = registry.create(main, None).await.unwrap();
        workspace.attach_session("chat").await.unwrap();
        (registry, workspace.id)
    }

    fn stored(file: &Path) -> BTreeMap<WorkspaceId, Vec<String>> {
        parse(&std::fs::read(file).unwrap()).unwrap().workspaces
    }

    fn run(test: impl std::future::Future<Output = ()>) {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(test);
    }

    #[test]
    fn a_chat_writes_to_the_folders_its_workspace_lists_and_no_longer_once_removed() {
        run(async {
            let root = scratch();
            let (main, other) = (directory(&root, "main"), directory(&root, "other"));
            let nested = directory(&root, "other/nested");
            let file = root.join("folders.json");
            let (registry, id) = registry(&main, &file).await;
            let chat = vec!["chat".to_owned()];
            assert!(registry.writable_folders_of(&chat).is_empty());
            assert!(!file.exists(), "nothing is written for one folder");

            registry
                .set_other_folders(&id, vec![other.clone(), nested.clone()])
                .await
                .unwrap();
            assert_eq!(registry.other_folders(&id), [other.clone(), nested]);
            assert_eq!(registry.writable_folders_of(&chat), [PathBuf::from(&other)]);
            assert!(
                registry
                    .writable_folders_of(&["stranger".to_owned()])
                    .is_empty()
            );

            registry.set_other_folders(&id, Vec::new()).await.unwrap();
            assert!(registry.writable_folders_of(&chat).is_empty());
            assert!(stored(&file).is_empty());
        });
    }

    #[test]
    fn a_missing_or_replaced_folder_stays_listed_and_gives_no_rights() {
        run(async {
            let root = scratch();
            let (main, other) = (directory(&root, "main"), directory(&root, "other"));
            let (next, secret) = (directory(&root, "next"), directory(&root, "secret"));
            let (registry, id) = registry(&main, &root.join("folders.json")).await;
            registry
                .set_other_folders(&id, vec![other.clone()])
                .await
                .unwrap();

            std::fs::remove_dir(&other).unwrap();
            let chat = vec!["chat".to_owned()];
            assert!(registry.writable_folders_of(&chat).is_empty());
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&secret, &other).unwrap();
                assert!(registry.writable_folders_of(&chat).is_empty());
            }
            registry
                .set_other_folders(&id, vec![other.clone(), next.clone()])
                .await
                .unwrap();
            assert_eq!(registry.writable_folders_of(&chat), [PathBuf::from(next)]);

            for (folders, message) in [
                (vec![main.clone()], "is listed twice"),
                (vec![secret.clone(), secret], "is listed twice"),
                (
                    vec![format!("{main}/none")],
                    "does not resolve to a directory",
                ),
            ] {
                let error = registry.set_other_folders(&id, folders).await.unwrap_err();
                assert!(
                    matches!(&error, WorkspaceFoldersError::Invalid(text) if text.ends_with(message)),
                    "{error:?}"
                );
            }
        });
    }

    #[test]
    fn folders_survive_a_restart_and_a_stopped_write_leaves_the_old_state() {
        run(async {
            let root = scratch();
            let (main, one, two) = (
                directory(&root, "main"),
                directory(&root, "one"),
                directory(&root, "two"),
            );
            let file = root.join("folders.json");
            let (first, id) = registry(&main, &file).await;
            first
                .set_other_folders(&id, vec![one.clone()])
                .await
                .unwrap();
            first
                .set_other_folders(&id, vec![one.clone(), two])
                .await
                .unwrap();
            assert_eq!(stored(&beside(&file, ".bak"))[&id], [one.clone()]);

            // A stop before the rename leaves only a part file beside the old one.
            std::fs::write(file.with_extension("tmp-stopped"), b"{\"vers").unwrap();
            let second = WorkspaceRegistry::new(Arc::new(MemorySessionCatalog::new(Vec::new())));
            second.keep_other_folders_in(file);
            assert_eq!(second.other_folders(&id).len(), 2);
        });
    }

    #[test]
    fn an_unreadable_file_gives_no_rights_and_is_kept() {
        run(async {
            let root = scratch();
            let (main, other) = (directory(&root, "main"), directory(&root, "other"));
            let file = root.join("folders.json");
            std::fs::write(&file, b"not json").unwrap();
            let (registry, id) = registry(&main, &file).await;
            assert!(registry.other_folders(&id).is_empty());
            assert_eq!(std::fs::read(&file).unwrap(), b"not json");

            registry.set_other_folders(&id, vec![other]).await.unwrap();
            let kept = std::fs::read_dir(&root)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| path.to_string_lossy().contains(".unreadable-"))
                .unwrap();
            assert_eq!(std::fs::read(kept).unwrap(), b"not json");
        });
    }

    #[test]
    fn an_older_app_cannot_replace_a_newer_folders_file() {
        run(async {
            let root = scratch();
            let (main, other) = (directory(&root, "main"), directory(&root, "other"));
            let file = root.join("folders.json");
            let newer = br#"{"version":2,"workspaces":{}}"#;
            std::fs::write(&file, newer).unwrap();
            let (registry, id) = registry(&main, &file).await;
            assert!(matches!(registry.set_other_folders(&id, vec![other]).await, Err(WorkspaceFoldersError::Storage(_))));
            assert!(registry.writable_folders_of(&["chat".to_owned()]).is_empty());
            assert_eq!(std::fs::read(&file).unwrap(), newer);
        });
    }
}
