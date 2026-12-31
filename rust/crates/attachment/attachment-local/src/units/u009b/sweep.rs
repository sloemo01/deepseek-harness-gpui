//! Removal of attachment objects that no Session log references.
//!
//! Objects are content addressed, so a fork and a repeated upload share one
//! object. Only a caller that has read every Session log can say an object is
//! unreferenced; this module deletes the ones that caller names.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Directories of `<home>/attachments/v1` that hold stored objects. Derived
/// caches (`request-images`) and the `tmp` staging directory are not among them.
const FAMILIES: [&str; 3] = ["objects", "file-objects", "files"];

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

/// [`collect_referenced`] for one line of stored JSON. A line that spells
/// printable characters as `\u00XX` is read as JSON first, because such a
/// spelling could hide an identity.
pub fn collect_referenced_in_line(line: &str, out: &mut HashSet<String>) {
    let escaped = line
        .match_indices("\\u00")
        .any(|(at, mark)| matches!(line.as_bytes().get(at + mark.len()), Some(b'2'..=b'7')));
    if escaped
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(line)
    {
        return collect_referenced(&value.to_string(), out);
    }
    collect_referenced(line, out);
}

/// The digests of the objects below `root` that are old enough for
/// [`sweep_unreferenced`] to remove them.
///
/// # Errors
/// Returns the first filesystem error other than a missing path.
pub fn removable(root: &Path, grace: Duration, now: SystemTime) -> io::Result<HashSet<String>> {
    let mut found = HashSet::new();
    let missing = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
    for family in FAMILIES {
        let shards = match fs::read_dir(root.join(family)) {
            Ok(shards) => shards,
            Err(error) if missing(&error) => continue,
            Err(error) => return Err(error),
        };
        for shard in shards {
            let shard = shard?.path();
            if !shard.is_dir() {
                continue;
            }
            for entry in fs::read_dir(&shard)? {
                let entry = entry?;
                let modified = match entry.metadata().and_then(|data| data.modified()) {
                    Ok(modified) => modified,
                    Err(error) if missing(&error) => continue,
                    Err(error) => return Err(error),
                };
                if now.duration_since(modified).unwrap_or_default() >= grace
                    && let Some(digest) = entry.file_name().to_str()
                {
                    found.insert(digest.to_owned());
                }
            }
        }
    }
    Ok(found)
}

/// Delete the objects below `root` (`objects`, `file-objects`, `files`) whose
/// digest is in `unreferenced` and whose last change is at least `grace`
/// before `now`. The grace period keeps an upload that no log mentions yet.
/// Derived caches (`request-images`) and the `tmp` staging directory stay.
///
/// # Errors
/// Returns the first filesystem error other than a missing path.
pub fn sweep_unreferenced(
    root: &Path,
    unreferenced: &HashSet<String>,
    grace: Duration,
    now: SystemTime,
) -> io::Result<SweepReport> {
    let mut report = SweepReport::default();
    for family in FAMILIES {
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
                if !unreferenced.contains(digest) {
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

/// Move the objects below the versioned root `from` to the same names below
/// `to`, and return how many moved. An object already stored there is the same
/// content, so its copy at `from` is removed. Call it before a store opens at
/// `to`; both roots must be on one volume.
///
/// # Errors
/// Returns the first filesystem error other than a missing `from`. Objects not
/// reached stay where they were, and a later call moves them.
pub fn move_objects(from: &Path, to: &Path) -> io::Result<usize> {
    let mut moved = 0;
    for family in FAMILIES {
        let shards = match fs::read_dir(from.join(family)) {
            Ok(shards) => shards,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for shard in shards {
            let shard = shard?;
            if !shard.file_type()?.is_dir() {
                continue;
            }
            let target = to.join(family).join(shard.file_name());
            create_private_dir(&target)?;
            for entry in fs::read_dir(shard.path())? {
                let entry = entry?;
                let target = target.join(entry.file_name());
                if target.exists() {
                    if entry.file_type()?.is_file() {
                        fs::remove_file(entry.path())?;
                    }
                } else {
                    fs::rename(entry.path(), target)?;
                    moved += 1;
                }
            }
        }
    }
    Ok(moved)
}

fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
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
    fn an_escaped_identity_in_a_stored_line_is_found() {
        let mut found = HashSet::new();
        collect_referenced_in_line(&format!(r#"{{"id":"sha256\u003a{}"}}"#, digest('a')), &mut found);
        collect_referenced_in_line(&format!(r#"{{"a":"\u001b[0m","id":"sha256:{}"}}"#, digest('b')), &mut found);
        // Not JSON, and an escaped backslash before the same letters.
        collect_referenced_in_line(&format!(r#"C:\\u0041 sha256:{}"#, digest('c')), &mut found);
        assert_eq!(found, HashSet::from([digest('a'), digest('b'), digest('c')]));
    }

    #[test]
    fn only_objects_past_the_grace_period_are_removable() {
        let root = std::env::temp_dir().join(format!("dsh-sweep-removable-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        assert!(removable(&root, Duration::ZERO, SystemTime::now()).unwrap().is_empty());
        object(&root, "objects", &digest('a'));
        object(&root, "files", &digest('b'));
        let later = SystemTime::now() + Duration::from_secs(60);
        assert_eq!(removable(&root, Duration::from_secs(30), later).unwrap(), HashSet::from([digest('a'), digest('b')]));
        assert!(removable(&root, Duration::from_secs(90), later).unwrap().is_empty());
        fs::remove_dir_all(&root).unwrap();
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
    fn objects_move_to_another_home_once() {
        let home = std::env::temp_dir().join(format!("dsh-move-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let (from, to) = (home.join("from"), home.join("to"));
        assert_eq!(move_objects(&from, &to).unwrap(), 0, "nothing stored yet");
        let image = object(&from, "objects", &digest('a'));
        let file = object(&from, "file-objects", &digest('b'));
        object(&from, "objects", &digest('c'));
        let stored = object(&to, "objects", &digest('c'));
        assert_eq!(move_objects(&from, &to).unwrap(), 2);
        for old in [image, file] {
            assert!(!old.exists());
            assert_eq!(fs::read(to.join(old.strip_prefix(&from).unwrap())).unwrap(), b"bytes");
        }
        assert!(stored.exists());
        assert_eq!(move_objects(&from, &to).unwrap(), 0);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn removes_only_the_named_objects_and_keeps_recent_ones() {
        let root = std::env::temp_dir().join(format!("dsh-sweep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let shared = object(&root, "objects", &digest('a'));
        let orphan = object(&root, "objects", &digest('b'));
        let file_orphan = object(&root, "file-objects", &digest('c'));
        let unknown = object(&root, "objects", &digest('d'));
        let unreferenced = HashSet::from([digest('b'), digest('c')]);
        let later = SystemTime::now() + Duration::from_secs(7200);

        // A fresh object is kept even though nothing references it.
        let kept = sweep_unreferenced(&root, &unreferenced, Duration::from_secs(3600), SystemTime::now())
            .unwrap();
        assert_eq!(kept, SweepReport { removed: 0, kept_recent: 2 });
        assert!(orphan.exists());

        let swept = sweep_unreferenced(&root, &unreferenced, Duration::from_secs(3600), later).unwrap();
        assert_eq!(swept, SweepReport { removed: 2, kept_recent: 0 });
        assert!(shared.exists() && !orphan.exists() && !file_orphan.exists());
        assert!(unknown.exists(), "nobody called it unreferenced");
        let _ = fs::remove_dir_all(&root);
    }
}
