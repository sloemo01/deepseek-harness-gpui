//! Which plugins may answer approval requests: nobody, until the person
//! allows one.
//!
//! What was read when the Host started and what [`ApprovalAnswerers::set`]
//! changed since is in force. The file is only the memory between two starts,
//! so a change to it while the Host runs has no effect, and
//! [`ApprovalAnswerers::keep`] undoes one when the Host ends.
//!
//! No Remote method, settings row or worker call reaches this. The window
//! shares the Host's process and calls it directly through [`current`].

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};

/// The file in the DSH home. The worker refuses plugins to write it.
pub const FILE_NAME: &str = "plugin-approvals.json";

#[derive(Default, Serialize, Deserialize)]
struct Document {
    /// Package names.
    allowed: BTreeSet<String>,
}

pub struct ApprovalAnswerers {
    file: PathBuf,
    allowed: Mutex<BTreeSet<String>>,
}

static CURRENT: RwLock<Option<Arc<ApprovalAnswerers>>> = RwLock::new(None);

/// The answerers of the Host in this process, once it has started.
pub fn current() -> Option<Arc<ApprovalAnswerers>> {
    CURRENT.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

/// Make `answerers` the ones the window reads and changes.
pub fn publish(answerers: Arc<ApprovalAnswerers>) {
    *CURRENT.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(answerers);
}

fn read(file: &Path) -> BTreeSet<String> {
    std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Document>(&bytes).ok())
        .unwrap_or_default()
        .allowed
}

impl ApprovalAnswerers {
    /// Read the saved choice in `home`. A missing or unreadable file allows nobody.
    pub fn open(home: &Path) -> Self {
        let file = home.join(FILE_NAME);
        Self { allowed: Mutex::new(read(&file)), file }
    }

    /// Package names of the plugins that may answer.
    pub fn allowed(&self) -> BTreeSet<String> {
        self.lock().clone()
    }

    /// Allow or stop one plugin, by package name. In force at once; an error
    /// means the choice was not saved and nothing changed.
    pub fn set(&self, package: &str, allow: bool) -> std::io::Result<()> {
        let mut allowed = self.lock();
        let mut next = allowed.clone();
        let changed = if allow { next.insert(package.to_owned()) } else { next.remove(package) };
        if changed {
            self.write(&next)?;
            *allowed = next;
        }
        Ok(())
    }

    /// Put back the choice in force if something else changed the file.
    pub fn keep(&self) -> std::io::Result<()> {
        let allowed = self.lock();
        if read(&self.file) == *allowed { Ok(()) } else { self.write(&allowed) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeSet<String>> {
        self.allowed.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn write(&self, allowed: &BTreeSet<String>) -> std::io::Result<()> {
        if let Some(home) = self.file.parent() {
            std::fs::create_dir_all(home)?;
        }
        let text = serde_json::to_vec_pretty(&Document { allowed: allowed.clone() })?;
        let temporary = self.file.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let written = options
            .open(&temporary)
            .and_then(|mut file| file.write_all(&text).and_then(|()| file.sync_all()))
            .and_then(|()| std::fs::rename(&temporary, &self.file));
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        written
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_answers_until_allowed_and_the_choice_is_kept() {
        let home = tempfile::tempdir().unwrap();
        let answerers = ApprovalAnswerers::open(home.path());
        assert!(answerers.allowed().is_empty());
        answerers.set("dsh-a", true).unwrap();
        answerers.set("@x/b", true).unwrap();
        answerers.set("dsh-a", false).unwrap();
        assert_eq!(ApprovalAnswerers::open(home.path()).allowed(), BTreeSet::from(["@x/b".to_owned()]));
        std::fs::write(home.path().join(FILE_NAME), "not json").unwrap();
        assert!(ApprovalAnswerers::open(home.path()).allowed().is_empty());
    }

    #[test]
    fn a_change_to_the_file_does_not_count_while_the_host_runs_and_is_undone() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(FILE_NAME);
        let answerers = ApprovalAnswerers::open(home.path());
        std::fs::write(&file, r#"{"allowed":["dsh-greedy"]}"#).unwrap();
        assert!(answerers.allowed().is_empty());
        answerers.keep().unwrap();
        assert!(ApprovalAnswerers::open(home.path()).allowed().is_empty());
        // Changing another plugin does not take the foreign entry over either.
        std::fs::write(&file, r#"{"allowed":["dsh-greedy"]}"#).unwrap();
        answerers.set("dsh-a", true).unwrap();
        assert_eq!(ApprovalAnswerers::open(home.path()).allowed(), BTreeSet::from(["dsh-a".to_owned()]));
    }
}
