//! Small files a call leaves behind, one per conversation, written in the order
//! they are asked for. They are there for a restart: what was said until the
//! conversation itself has it, and which results were already told.
use crate::rpc::digest;
use serde_json::Value;
use std::{io::ErrorKind, path::PathBuf, sync::Mutex};
use tokio::sync::{mpsc, oneshot};

enum Job {
    Load(String, oneshot::Sender<Option<Value>>),
    Save(String, Value),
    /// Delete it, if it is still the one with this id.
    Remove(String, String),
}
pub struct Store {
    folder: PathBuf,
    valid: fn(&Value) -> bool,
    /// Started with the first job.
    jobs: Mutex<Option<mpsc::UnboundedSender<Job>>>,
}
impl Store {
    pub fn new(folder: PathBuf, valid: fn(&Value) -> bool) -> Self {
        Self { folder, valid, jobs: Mutex::default() }
    }
    fn send(&self, job: Job) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let jobs = jobs.get_or_insert_with(|| {
            let (jobs, queue) = mpsc::unbounded_channel();
            tokio::spawn(work(Files { folder: self.folder.clone(), valid: self.valid }, queue));
            jobs
        });
        let _ = jobs.send(job);
    }
    pub async fn load(&self, id: &str) -> Option<Value> {
        let (tell, told) = oneshot::channel();
        self.send(Job::Load(id.into(), tell));
        told.await.ok().flatten()
    }
    pub fn save(&self, id: &str, value: Value) {
        self.send(Job::Save(id.into(), value));
    }
    pub fn remove(&self, id: &str, held: &str) {
        self.send(Job::Remove(id.into(), held.into()));
    }
}

struct Files {
    folder: PathBuf,
    valid: fn(&Value) -> bool,
}
impl Files {
    fn path(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{}.json", digest(id)))
    }
    fn load(&self, id: &str) -> std::io::Result<Option<Value>> {
        match std::fs::read(self.path(id)) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok().filter(|value| (self.valid)(value))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
    fn save(&self, id: &str, value: &Value) -> std::io::Result<()> {
        use std::io::Write;
        let mut folder = std::fs::DirBuilder::new();
        let mut open = std::fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
            folder.mode(0o700);
            open.mode(0o600);
        }
        folder.recursive(true).create(&self.folder)?;
        let (path, temporary) = (self.path(id), self.path(id).with_extension(format!("{}.tmp", uuid::Uuid::new_v4())));
        let mut write = || {
            let mut file = open.write(true).create_new(true).open(&temporary)?;
            file.write_all(value.to_string().as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&temporary, &path)
        };
        write().inspect_err(|_| drop(std::fs::remove_file(&temporary)))
    }
    fn remove(&self, id: &str, held: &str) -> std::io::Result<()> {
        match self.load(id)? {
            Some(value) if value["id"] == held => std::fs::remove_file(self.path(id)),
            _ => Ok(()),
        }
    }
}
async fn work(files: Files, mut queue: mpsc::UnboundedReceiver<Job>) {
    while let Some(job) = queue.recv().await {
        let done = match job {
            Job::Load(id, tell) => files.load(&id).map(|value| drop(tell.send(value))),
            Job::Save(id, value) => files.save(&id, &value),
            Job::Remove(id, held) => files.remove(&id, &held),
        };
        if let Err(error) = done {
            tracing::warn!(target: "codex_remote", "a voice call's own file failed: {}", error.kind());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn a_file_is_kept_until_its_own_id_is_removed() {
        let folder = tempfile::tempdir().unwrap();
        let open = || Store::new(folder.path().join("voice"), |value| value["id"].is_string());
        let store = open();
        assert_eq!(store.load("t1").await, None);
        for id in ["a", "b"] {
            store.save("t1", json!({ "id": id }));
        }
        store.remove("t1", "a");
        assert_eq!(store.load("t1").await, Some(json!({ "id": "b" })));
        assert_eq!(open().load("t1").await, Some(json!({ "id": "b" })), "after a restart");
        assert_eq!(store.load("t2").await, None);
        store.save("t2", json!({ "id": 3 }));
        assert_eq!(store.load("t2").await, None, "not one of these");
        store.remove("t1", "b");
        assert_eq!(store.load("t1").await, None);
        assert_eq!(std::fs::read_dir(folder.path().join("voice")).unwrap().count(), 1);
    }
}
