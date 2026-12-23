//! Oracle-faithful SQLite/JSONL routing service for legacy Session adoption.

use async_trait::async_trait;
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_session_session_persistence::{
    SessionAccess, SessionHandle, SessionPersistence, SessionPersistenceCreateOptions,
    SessionPersistenceError, SessionPersistenceSnapshot,
};
use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::lease::OwnedWriteLease;
use super::sqlite::SqliteStore;
use crate::{decode_routing_marker, verify_routing_marker};

fn sha256_hex(raw: &str) -> String {
    let digest = Sha256::digest(raw.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn absent(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
}

fn closed_error() -> SessionPersistenceError {
    SessionPersistenceError::storage("SESSION_STORAGE_CLOSED", "Session migration is closing")
}

/// Public Session persistence service over SQLite Segments. Unrouted JSONL
/// histories are imported under their original write lease on first open;
/// already-routed Sessions open directly from SQLite.
#[derive(Clone)]
pub struct LegacyMigratingSqlitePersistence {
    sqlite: SqliteStore,
    jsonl: JsonlSessionPersistence,
    directory: PathBuf,
    database: PathBuf,
    migration_lock: Arc<tokio::sync::Mutex<()>>,
    closing: Arc<AtomicBool>,
}

impl std::fmt::Debug for LegacyMigratingSqlitePersistence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LegacyMigratingSqlitePersistence")
            .field("directory", &self.directory)
            .field("database", &self.database)
            .finish_non_exhaustive()
    }
}

impl LegacyMigratingSqlitePersistence {
    pub fn new(
        sqlite: SqliteStore,
        jsonl: JsonlSessionPersistence,
        legacy_root: impl Into<PathBuf>,
    ) -> Self {
        let legacy_root = legacy_root.into();
        let directory = legacy_root.join(".segments");
        let database = directory.join("sessions.sqlite");
        Self {
            sqlite,
            jsonl,
            directory,
            database,
            migration_lock: Arc::new(tokio::sync::Mutex::new(())),
            closing: Arc::new(AtomicBool::new(false)),
        }
    }

    pub async fn start(&self) -> Result<(), SessionPersistenceError> {
        self.sqlite.start().await
    }

    pub async fn close_migration(&self) {
        self.closing.store(true, Ordering::SeqCst);
        drop(self.migration_lock.lock().await);
    }

    fn marker_path(&self, id: &SessionId) -> PathBuf {
        self.directory
            .join(format!("{}.json", sha256_hex(id.as_str())))
    }

    fn read_marker(&self, path: &Path, id: &SessionId) -> Result<(), SessionPersistenceError> {
        let raw = std::fs::read_to_string(path)?;
        let marker = decode_routing_marker(&raw)?;
        verify_routing_marker(&marker, id, &self.database)
    }

    /// Decode backend selection. An absent marker falls back to the database
    /// row so an interrupted publication can be repaired by the migration path.
    pub async fn selected(
        &self,
        id: &SessionId,
    ) -> Result<Option<SessionPersistenceSnapshot>, SessionPersistenceError> {
        let marker_path = self.marker_path(id);
        match std::fs::metadata(&marker_path) {
            Ok(_) => self.read_marker(&marker_path, id)?,
            Err(error) if absent(&error) => {
                self.sqlite.assert_routing_database().await?;
                return self.sqlite.stat(id).await;
            }
            Err(error) => return Err(error.into()),
        }
        self.sqlite.assert_routing_database().await?;
        let snapshot = self.sqlite.stat(id).await?;
        if snapshot.is_none() {
            if !self.sqlite.has_database().await? {
                return Err(SessionPersistenceError::storage(
                    "SESSION_STORAGE_MISSING",
                    "Recorded Segment database is missing; restore it before opening the Session",
                ));
            }
            return Err(SessionPersistenceError::NotFound {
                session_id: id.clone(),
            });
        }
        Ok(snapshot)
    }

    async fn migrate_open(
        &self,
        id: &SessionId,
        access: SessionAccess,
    ) -> Result<Box<dyn SessionHandle>, SessionPersistenceError> {
        let _serialized = self.migration_lock.lock().await;
        if self.closing.load(Ordering::SeqCst) {
            return Err(closed_error());
        }
        let metadata = match self.jsonl.stat(id).await? {
            Some(metadata) => metadata,
            None => {
                if self.selected(id).await?.is_some() {
                    return self
                        .sqlite
                        .open(id, access)
                        .await
                        .map(|handle| Box::new(handle) as Box<dyn SessionHandle>);
                }
                drop(self.jsonl.prepare(id).await?);
                return Err(SessionPersistenceError::corruption(
                    "Legacy Session has no readable metadata",
                ));
            }
        };

        let acquired: OwnedWriteLease = loop {
            if self.closing.load(Ordering::SeqCst) {
                return Err(closed_error());
            }
            if self.selected(id).await?.is_some() {
                return self
                    .sqlite
                    .open(id, access)
                    .await
                    .map(|handle| Box::new(handle) as Box<dyn SessionHandle>);
            }
            match self.sqlite.acquire_session_lease(&metadata.header).await {
                Ok(acquired) => break acquired,
                Err(SessionPersistenceError::AlreadyOwned { .. })
                    if access == SessionAccess::Read =>
                {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(error) => return Err(error),
            }
        };

        let mut lease = Some(acquired);
        if self.selected(id).await?.is_none() {
            let prepared = self.jsonl.prepare(id).await?;
            let sqlite = self.sqlite.clone();
            prepared
                .commit(move |snapshot| async move {
                    sqlite
                        .import_legacy(
                            &snapshot.header,
                            snapshot.inherited_event_count,
                            &snapshot.events,
                        )
                        .await
                })
                .await?;
        }

        let ownership = if access == SessionAccess::Write {
            lease.take()
        } else {
            None
        };
        let opened = self.sqlite.open_with_ownership(id, access, ownership).await;
        match opened {
            Ok(handle) => {
                if let Some(lease) = lease.take() {
                    lease.release().await?;
                }
                Ok(Box::new(handle))
            }
            Err(error) => {
                if let Some(lease) = lease.take()
                    && let Err(release_error) = lease.release().await
                {
                    return Err(SessionPersistenceError::storage(
                        "SESSION_STORAGE_FAILED",
                        format!(
                            "Session migration and ownership cleanup failed: {error}; {release_error}"
                        ),
                    ));
                }
                Err(error)
            }
        }
    }
}

#[async_trait]
impl SessionPersistence for LegacyMigratingSqlitePersistence {
    async fn create(
        &self,
        header: SessionHeader,
        options: SessionPersistenceCreateOptions,
    ) -> Result<Box<dyn SessionHandle>, SessionPersistenceError> {
        self.start().await?;
        self.sqlite.assert_routing_database().await?;
        if self.jsonl.has_stored_jsonl(&header.id).await? {
            return Err(SessionPersistenceError::AlreadyExists {
                session_id: header.id,
            });
        }
        Ok(Box::new(self.sqlite.create(header, options).await?))
    }

    async fn open(
        &self,
        id: &SessionId,
        access: SessionAccess,
    ) -> Result<Box<dyn SessionHandle>, SessionPersistenceError> {
        self.start().await?;
        if self.selected(id).await?.is_some() {
            Ok(Box::new(self.sqlite.open(id, access).await?))
        } else {
            self.migrate_open(id, access).await
        }
    }

    async fn flush(&self) -> Result<(), SessionPersistenceError> {
        self.sqlite.flush().await
    }

    async fn stat(
        &self,
        id: &SessionId,
    ) -> Result<Option<SessionPersistenceSnapshot>, SessionPersistenceError> {
        match self.selected(id).await? {
            Some(snapshot) => Ok(Some(snapshot)),
            None => self.jsonl.stat(id).await,
        }
    }

    async fn list(&self) -> Result<Vec<SessionPersistenceSnapshot>, SessionPersistenceError> {
        self.sqlite.assert_routing_database().await?;
        let scan = self.sqlite.scan().await?;
        let entries = self.jsonl.list().await?;
        let known: std::collections::HashSet<String> = scan
            .entries
            .iter()
            .map(|entry| entry.header.id.as_str().to_owned())
            .chain(scan.omitted.iter().map(|id| id.as_str().to_owned()))
            .collect();
        let routed_names: std::collections::HashSet<String> = scan
            .entries
            .iter()
            .map(|entry| entry.header.id.clone())
            .chain(scan.omitted.iter().cloned())
            .map(|id| {
                self.marker_path(&id)
                    .file_name()
                    .expect("routing marker has file name")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        if let Ok(names) = std::fs::read_dir(&self.directory) {
            for entry in names {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.ends_with(".json") && !routed_names.contains(&name) {
                    return Err(SessionPersistenceError::storage(
                        "SESSION_STORAGE_MISSING",
                        "Recorded Segment Session is missing; restore its database before listing Sessions",
                    ));
                }
            }
        } else if let Err(error) = std::fs::metadata(&self.directory) {
            if !absent(&error) {
                return Err(error.into());
            }
        }
        let mut merged: Vec<SessionPersistenceSnapshot> = entries
            .into_iter()
            .filter(|entry| !known.contains(entry.header.id.as_str()))
            .collect();
        merged.extend(scan.entries);
        Ok(merged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FrameCompression;
    use crate::units::u027c::lease::{acquire_session_write_lease, session_dir};
    use crate::units::u027c::sqlite::{SqliteStoreOptions, publish_routing_marker};
    use dsh_core::events::EventEnvelope;
    use dsh_core::ids::SessionSeq;
    use dsh_session_session_persistence_jsonl::JsonlCompression;
    use dsh_session_session_persistence_jsonl::units::u020b::Config as JsonlConfig;
    use serde_json::json;
    use uuid::Uuid;

    fn event(seq: u64) -> EventEnvelope {
        EventEnvelope {
            kind: "turn/start".into(),
            seq: SessionSeq::try_from(seq).unwrap(),
            time: 100 + seq as i64,
            data: json!({"turn": seq}).into(),
            ignorable: None,
            surface_op: None,
            source_event_seqs: None,
        }
    }

    fn jsonl(root: &Path) -> JsonlSessionPersistence {
        JsonlSessionPersistence::new(JsonlConfig {
            root: root.to_string_lossy().into_owned(),
            compression: Some(JsonlCompression::None),
            list_concurrency: None,
        })
        .unwrap()
    }

    fn service(root: &Path) -> LegacyMigratingSqlitePersistence {
        let directory = root.join(".segments");
        let database = directory.join("sessions.sqlite");
        let publish_directory = directory.clone();
        let publish_database = database.clone();
        let lease_root = root.to_path_buf();
        let sqlite = SqliteStore::new(SqliteStoreOptions {
            path: database,
            legacy_root: root.to_path_buf(),
            compression: FrameCompression::None,
            frame_events: 2,
            publish: Arc::new(move |id| {
                let directory = publish_directory.clone();
                let database = publish_database.clone();
                Box::pin(async move { publish_routing_marker(&directory, &database, id) })
            }),
            acquire_creation_lease: Arc::new(move |header| {
                let root = lease_root.clone();
                Box::pin(async move {
                    let dir = session_dir(&root, header.cwd.as_deref(), &header.id)?;
                    acquire_session_write_lease(&dir, &header.id).await
                })
            }),
            report: Arc::new(|_, _| {}),
        });
        LegacyMigratingSqlitePersistence::new(sqlite, jsonl(root), root)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn imports_legacy_jsonl_once_and_merges_listing() {
        let root = std::env::temp_dir().join(format!(
            "dsh-sqlite-legacy-{}-{}",
            std::process::id(),
            Uuid::new_v4()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let jsonl = jsonl(&root);
        let header = SessionHeader::new(SessionId::from("legacy"), 100);
        let legacy = jsonl
            .create(header.clone(), SessionPersistenceCreateOptions::default())
            .await
            .unwrap();
        legacy.append(&[event(0)]).await.unwrap();
        legacy.close().await.unwrap();

        let service = service(&root);
        service.start().await.unwrap();
        assert!(matches!(
            service
                .create(header.clone(), SessionPersistenceCreateOptions::default())
                .await,
            Err(SessionPersistenceError::AlreadyExists { .. })
        ));
        assert_eq!(service.list().await.unwrap().len(), 1);

        let migrated = service
            .open(&header.id, SessionAccess::Write)
            .await
            .unwrap();
        assert!(service.marker_path(&header.id).exists());
        migrated.append(&[event(1)]).await.unwrap();
        migrated.close().await.unwrap();

        let reopened = service.open(&header.id, SessionAccess::Read).await.unwrap();
        let read = reopened.read(0, None).await.unwrap();
        assert_eq!(read.events.len(), 2);
        assert_eq!(read.events[1].seq.get(), 1);
        let entries = service.list().await.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].header.id, header.id);
        assert_eq!(entries[0].event_count, Some(2));

        let sqlite_only = SessionHeader::new(SessionId::from("sqlite-only"), 200);
        let created = service
            .create(
                sqlite_only.clone(),
                SessionPersistenceCreateOptions::default(),
            )
            .await
            .unwrap();
        created.append(&[event(0)]).await.unwrap();
        created.close().await.unwrap();
        let mut ids: Vec<String> = service
            .list()
            .await
            .unwrap()
            .into_iter()
            .map(|entry| entry.header.id.as_str().to_owned())
            .collect();
        ids.sort();
        assert_eq!(ids, vec!["legacy".to_owned(), "sqlite-only".to_owned()]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
