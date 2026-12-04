//! Removal of attachment objects that no Session log references.
//!
//! Objects are content addressed, so a fork and a repeated upload share one
//! object. Only a caller that has read every Session log can say an object is
//! unreferenced; this module takes that set and deletes the rest.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Prefix of an attachment identity in a Session log.
const ID_PREFIX: &str = "sha256:";

/// Result of one sweep.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SweepReport {
    /// Objects removed.
    pub removed: usize,
    /// Unreferenced objects kept because they are younger than the grace period.
    pub kept_recent: usize,
}

/// Collect every `sha256:<64 hex digits>` attachment identity in `text` into `out`.
pub fn collect_referenced(text: &str, out: &mut HashSet<String>) {
    let mut rest = text;
    while let Some(at) = rest.find(ID_PREFIX) {
        let tail = &rest[at + ID_PREFIX.len()..];
        let digest = tail.get(..64).filter(|digest| {
            digest
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        });
        if let Some(digest) = digest {
            out.insert(digest.to_owned());
        }
        rest = tail;
    }
}

/// Delete the objects below `root` (`objects`, `file-objects`, `files`) whose
/// digest is not in `referenced` and whose last change is at least `grace`
/// before `now`. The grace period keeps an upload that no log mentions yet.
/// Derived caches (`request-images`) and the `tmp` staging directory stay.
///
/// # Errors
/// Returns the first filesystem error other than a missing path.
pub fn sweep_unreferenced(
    root: &Path,
    referenced: &HashSet<String>,
    grace: Duration,
    now: SystemTime,
) -> io::Result<SweepReport> {
    let mut report = SweepReport::default();
    for family in ["objects", "file-objects", "files"] {
        let family_dir = root.join(family);
        let shards = match fs::read_dir(&family_dir) {
            Ok(shards) => shards,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for shard in shards {
            let shard = shard?.path();
            if !shard.is_dir() {
                continue;
            }
            for entry in fs::read_dir(&shard)? {
                let entry = entry?;
                let name = entry.file_name();
                let Some(digest) = name.to_str() else { continue };
                if referenced.contains(digest) {
                    continue;
                }
                let modified = entry.metadata()?.modified()?;
                if now.duration_since(modified).unwrap_or_default() < grace {
                    report.kept_recent += 1;
                    continue;
                }
                let path = entry.path();
                let removal = if path.is_dir() {
                    fs::remove_dir_all(&path)
                } else {
                    fs::remove_file(&path)
                };
                match removal {
                    Ok(()) => report.removed += 1,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
            // An emptied shard directory is removed; a concurrent publish
            // that recreates it simply makes this a no-op.
            let _ = fs::remove_dir(&shard);
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest(seed: char) -> String {
        std::iter::repeat_n(seed, 64).collect()
    }

    fn object(root: &Path, family: &str, digest: &str) -> std::path::PathBuf {
        let path = root.join(family).join(&digest[..2]).join(digest);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"bytes").unwrap();
        path
    }

    #[test]
    fn collects_identities_from_serialized_events() {
        let mut found = HashSet::new();
        let line = format!(
            r#"{{"attachmentId":"sha256:{}","x":"sha256:short","y":"sha256:{}"}}"#,
            digest('a'),
            digest('B')
        );
        collect_referenced(&line, &mut found);
        assert_eq!(found, HashSet::from([digest('a')]));
    }

    #[test]
    fn removes_orphans_keeps_referenced_and_recent_objects() {
        let root = std::env::temp_dir().join(format!("dsh-sweep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let shared = object(&root, "objects", &digest('a'));
        let orphan = object(&root, "objects", &digest('b'));
        let file_orphan = object(&root, "file-objects", &digest('c'));
        let referenced = HashSet::from([digest('a')]);
        let later = SystemTime::now() + Duration::from_secs(7200);

        // A fresh object is kept even though nothing references it.
        let kept = sweep_unreferenced(&root, &referenced, Duration::from_secs(3600), SystemTime::now())
            .unwrap();
        assert_eq!(kept, SweepReport { removed: 0, kept_recent: 2 });
        assert!(orphan.exists());

        let swept = sweep_unreferenced(&root, &referenced, Duration::from_secs(3600), later).unwrap();
        assert_eq!(swept, SweepReport { removed: 2, kept_recent: 0 });
        assert!(shared.exists() && !orphan.exists() && !file_orphan.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
