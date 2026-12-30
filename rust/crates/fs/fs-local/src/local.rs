use dsh_fs_fs::{
    DirEntry, EditOutcome, EditRequest, EntryKind, FileSystem, FsError, FsErrorCode, FsInfo,
    FsResult, FsTarget, FsVersion, WriteIntent, WriteOutcome, apply_literal_edit,
    normalize_line_endings,
};
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const BINARY_SAMPLE_BYTES: usize = 8192;

/// Unconfined host filesystem access. Mutations through one provider serialize;
/// version checks do not exclude changes by other processes.
pub struct LocalFileSystem {
    cwd: PathBuf,
    diff_basis_limit: usize,
    mutations: Mutex<()>,
}

impl LocalFileSystem {
    pub fn new(cwd: &Path, diff_basis_limit: usize) -> FsResult<Self> {
        let cwd =
            std::path::absolute(cwd).map_err(|error| FsError::from_io("resolve", cwd, error))?;
        Ok(Self {
            cwd,
            diff_basis_limit,
            mutations: Mutex::new(()),
        })
    }

    fn display_path(&self, path: &Path) -> FsResult<PathBuf> {
        if path.as_os_str().to_string_lossy().trim().is_empty() {
            return Err(FsError::new(
                FsErrorCode::NotFound,
                "file_path must be a non-empty string",
            ));
        }
        let joined = if let Ok(suffix) = path.strip_prefix("~") {
            std::env::home_dir().map_or_else(|| self.cwd.join(path), |home| home.join(suffix))
        } else {
            self.cwd.join(path)
        };
        std::path::absolute(&joined).map_err(|error| FsError::from_io("resolve", &joined, error))
    }

    fn resolve_display(display_path: PathBuf) -> FsResult<FsTarget> {
        let mut missing = Vec::new();
        let mut ancestor = display_path.as_path();
        let key = loop {
            match fs::canonicalize(ancestor) {
                Ok(mut path) => {
                    if !missing.is_empty()
                        && !fs::metadata(&path)
                            .map_err(|error| FsError::from_io("resolve", &display_path, error))?
                            .is_dir()
                    {
                        return Err(invalid_parent(&display_path));
                    }
                    path.extend(missing.into_iter().rev());
                    break path;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    if ancestor.ends_with("..") {
                        return Err(FsError::at(
                            FsErrorCode::NotFound,
                            "resolve",
                            &display_path,
                            "parent traversal crosses a missing directory",
                        ));
                    }
                    let Some((name, parent)) = ancestor.file_name().zip(ancestor.parent()) else {
                        return Err(FsError::from_io("resolve", &display_path, error));
                    };
                    missing.push(name);
                    ancestor = parent;
                }
                Err(error) if error.kind() == io::ErrorKind::NotADirectory => {
                    return Err(invalid_parent(&display_path));
                }
                Err(error) => return Err(FsError::from_io("resolve", &display_path, error)),
            }
        };
        Ok(FsTarget { key, display_path })
    }

    fn lock_mutations(&self) -> FsResult<std::sync::MutexGuard<'_, ()>> {
        self.mutations.lock().map_err(|_| {
            FsError::new(
                FsErrorCode::IoError,
                "local filesystem mutation lock poisoned",
            )
        })
    }
}

impl FileSystem for LocalFileSystem {
    fn resolve(&self, path: &Path) -> FsResult<FsTarget> {
        Self::resolve_display(self.display_path(path)?)
    }

    fn stat(&self, target: &FsTarget) -> FsResult<Option<FsInfo>> {
        Ok(
            probe(fs::metadata(&target.key), "stat", &target.display_path)?
                .map(|metadata| info(&metadata)),
        )
    }

    fn lstat(&self, path: &Path) -> FsResult<Option<FsInfo>> {
        let display = self.display_path(path)?;
        Ok(probe(fs::symlink_metadata(&display), "lstat", &display)?
            .map(|metadata| info(&metadata)))
    }

    fn list_dir(&self, target: &FsTarget) -> FsResult<Vec<DirEntry>> {
        let display = &target.display_path;
        let metadata =
            fs::metadata(&target.key).map_err(|error| FsError::from_io("list", display, error))?;
        if !metadata.is_dir() {
            return Err(FsError::at(
                FsErrorCode::NotDirectory,
                "list",
                display,
                "not a directory",
            ));
        }
        let mut children = Vec::new();
        for entry in
            fs::read_dir(&target.key).map_err(|error| FsError::from_io("list", display, error))?
        {
            let name = entry
                .map_err(|error| FsError::from_io("list", display, error))?
                .file_name();
            let child = Self::resolve_display(display.join(&name))?;
            let child_info = probe(fs::metadata(&child.key), "list", &child.display_path)?
                .map(|metadata| info(&metadata));
            children.push(DirEntry {
                name,
                target: child,
                info: child_info,
            });
        }
        children.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        Ok(children)
    }

    fn read_text(&self, target: &FsTarget) -> FsResult<String> {
        decode(
            target,
            "read",
            read(target, "read", None)?,
            BINARY_SAMPLE_BYTES,
        )
    }

    fn read_bytes(&self, target: &FsTarget, max_bytes: u64) -> FsResult<Vec<u8>> {
        read(target, "read", Some(max_bytes))
    }

    fn write_text(
        &self,
        target: &FsTarget,
        text: &str,
        intent: Option<WriteIntent<'_>>,
    ) -> FsResult<WriteOutcome> {
        let _guard = self.lock_mutations()?;
        let metadata = probe(fs::metadata(&target.key), "write", &target.display_path)?;
        if metadata
            .as_ref()
            .is_some_and(|metadata| !metadata.is_file())
        {
            return Err(not_regular(target, "write"));
        }
        let intent = match intent {
            Some(WriteIntent::ReplaceIfVersion(expected)) => {
                let current = metadata
                    .as_ref()
                    .ok_or_else(|| stale(target, "write", "file no longer exists"))?;
                if &version(current) != expected {
                    return Err(stale(target, "write", "file changed since it was read"));
                }
                Some(WriteIntent::ReplaceIfVersion(expected))
            }
            Some(WriteIntent::CreateIfAbsent) if metadata.is_some() => {
                return Err(not_observed(target));
            }
            intent => intent,
        };
        let before = if metadata.is_some() && text.len() < self.diff_basis_limit {
            self.read_bytes(target, (self.diff_basis_limit - 1) as u64)
                .ok()
                .and_then(|raw| decode(target, "read", raw, usize::MAX).ok())
                .map(|text| normalize_line_endings(&text))
        } else {
            None
        };
        let version = publish(target, text, metadata.as_ref(), intent, "write")?;
        Ok(WriteOutcome {
            created: metadata.is_none(),
            version,
            before,
            after: normalize_line_endings(text),
        })
    }

    fn edit_text(
        &self,
        target: &FsTarget,
        request: EditRequest<'_>,
        expected: Option<&FsVersion>,
    ) -> FsResult<EditOutcome> {
        let _guard = self.lock_mutations()?;
        let metadata = probe(fs::metadata(&target.key), "edit", &target.display_path)?
            .ok_or_else(|| stale(target, "edit", "file changed since it was read"))?;
        if !metadata.is_file() {
            return Err(not_regular(target, "edit"));
        }
        let current = version(&metadata);
        if expected.is_some_and(|expected| expected != &current) {
            return Err(stale(target, "edit", "file changed since it was read"));
        }
        let original = decode(target, "edit", read(target, "edit", None)?, usize::MAX)?;
        let before = normalize_line_endings(&original);
        let after = apply_literal_edit(&before, request, &target.display_path)?;
        let sample_end = original
            .char_indices()
            .nth(4096)
            .map_or(original.len(), |(index, _)| index);
        let sample = &original[..sample_end];
        let crlf = sample.matches("\r\n").count();
        let storage = if crlf > sample.matches('\n').count() - crlf {
            std::borrow::Cow::Owned(after.replace('\n', "\r\n"))
        } else {
            std::borrow::Cow::Borrowed(after.as_str())
        };
        let version = publish(
            target,
            &storage,
            Some(&metadata),
            Some(WriteIntent::ReplaceIfVersion(&current)),
            "edit",
        )?;
        Ok(EditOutcome {
            version,
            before,
            after,
        })
    }
}

fn invalid_parent(path: &Path) -> FsError {
    FsError::at(
        FsErrorCode::NotFound,
        "resolve",
        path,
        "a parent path segment is not a directory",
    )
}

fn probe(result: io::Result<Metadata>, verb: &str, path: &Path) -> FsResult<Option<Metadata>> {
    match result {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(FsError::from_io(verb, path, error)),
    }
}

fn info(metadata: &Metadata) -> FsInfo {
    let kind = if metadata.is_file() {
        EntryKind::File
    } else if metadata.is_dir() {
        EntryKind::Directory
    } else if metadata.is_symlink() {
        EntryKind::Symlink
    } else {
        EntryKind::Other
    };
    FsInfo {
        kind,
        size: metadata.len(),
        version: version(metadata),
    }
}

fn version(metadata: &Metadata) -> FsVersion {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        FsVersion(format!(
            "{}:{}:{}:{}:{}:{}:{}",
            metadata.dev(),
            metadata.ino(),
            metadata.len(),
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec()
        ))
    }
    #[cfg(not(unix))]
    FsVersion(format!(
        "{:?}:{:?}:{}",
        metadata.modified().ok(),
        metadata.created().ok(),
        metadata.len()
    ))
}

fn not_regular(target: &FsTarget, verb: &str) -> FsError {
    FsError::at(
        FsErrorCode::NotRegularFile,
        verb,
        &target.display_path,
        "not a regular file",
    )
}

fn stale(target: &FsTarget, verb: &str, detail: &str) -> FsError {
    FsError::at(
        FsErrorCode::StaleVersion,
        verb,
        &target.display_path,
        detail,
    )
}

fn not_observed(target: &FsTarget) -> FsError {
    FsError::new(
        FsErrorCode::NotObserved,
        format!(
            "cannot overwrite existing \"{}\" without reading it first",
            target.display_path.display()
        ),
    )
}

fn open_read(path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, open};
        Ok(File::from(open(
            path,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )?))
    }
    #[cfg(not(unix))]
    File::open(path)
}

fn read(target: &FsTarget, verb: &str, limit: Option<u64>) -> FsResult<Vec<u8>> {
    let from_io = |error| FsError::from_io(verb, &target.display_path, error);
    let preflight = fs::metadata(&target.key).map_err(from_io)?;
    if !preflight.is_file() {
        return Err(not_regular(target, verb));
    }
    let mut file = open_read(&target.key).map_err(from_io)?;
    let metadata = file.metadata().map_err(from_io)?;
    if !metadata.is_file() {
        return Err(not_regular(target, verb));
    }
    let mut result = Vec::new();
    if let Some(max) = limit {
        if metadata.len() > max {
            return Err(FsError::at(
                FsErrorCode::TooLarge,
                verb,
                &target.display_path,
                &format!("{} bytes exceeds the {max}-byte limit", metadata.len()),
            ));
        }
        file.take(max.saturating_add(1))
            .read_to_end(&mut result)
            .map_err(from_io)?;
        if result.len() as u64 > max {
            return Err(FsError::at(
                FsErrorCode::TooLarge,
                verb,
                &target.display_path,
                &format!("content exceeds the {max}-byte limit"),
            ));
        }
    } else {
        file.read_to_end(&mut result).map_err(from_io)?;
    }
    Ok(result)
}

fn decode(target: &FsTarget, verb: &str, bytes: Vec<u8>, sample: usize) -> FsResult<String> {
    if bytes[..bytes.len().min(sample)].contains(&0) {
        return Err(FsError::at(
            FsErrorCode::NotText,
            verb,
            &target.display_path,
            "binary file",
        ));
    }
    let mut text = String::from_utf8(bytes).map_err(|_| {
        FsError::at(
            FsErrorCode::NotText,
            verb,
            &target.display_path,
            "invalid UTF-8 text",
        )
    })?;
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    Ok(text)
}

/// Oracle `writeIoError`: inside the atomic-write seam every permission
/// refusal is `FS_PERMISSION_DENIED` and every other I/O failure — including
/// `ENOENT` from a concurrently removed parent — is `FS_IO_ERROR` carrying the
/// underlying message. Diagnostics always use the `write` verb because the
/// oracle's `writeFileAtomic` owns them for both writes and edits.
fn write_io_error(display: &Path, error: io::Error) -> FsError {
    if error.kind() == io::ErrorKind::PermissionDenied {
        FsError::at(
            FsErrorCode::PermissionDenied,
            "write",
            display,
            "permission denied",
        )
    } else {
        FsError::at(FsErrorCode::IoError, "write", display, &error.to_string())
    }
}

fn not_observed_at(display: &Path) -> FsError {
    FsError::new(
        FsErrorCode::NotObserved,
        format!(
            "cannot overwrite existing \"{}\" without reading it first",
            display.display()
        ),
    )
}

/// Oracle staging creation: a private sibling directory hardened to `0o700`
/// after creation (creation modes are umask-masked, so the oracle chmods
/// explicitly). `tempfile` cleans the directory up recursively on drop, which
/// is the oracle's failure-path staging removal; residue after a committed
/// write cannot turn the write into a failure.
fn create_staging_dir(parent: &Path) -> io::Result<tempfile::TempDir> {
    let dir = tempfile::tempdir_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}

/// Oracle `throwGuardedCreateFailure`: link errno values vary by platform and
/// filesystem, so any no-clobber publication failure inspects the target
/// entry before choosing a diagnostic. An existing non-file entry is
/// `FS_NOT_REGULAR_FILE`; an existing file (or an `AlreadyExists` errno whose
/// entry vanished before the inspection) is the blind-overwrite refusal
/// `FS_NOT_OBSERVED`; an inspection failure other than absence is
/// `FS_IO_ERROR`; anything else rethrows as the oracle's generic write error.
fn guarded_create_error(display: &Path, key: &Path, error: io::Error) -> FsError {
    match fs::symlink_metadata(key) {
        Ok(existing) => {
            if !existing.is_file() {
                FsError::at(
                    FsErrorCode::NotRegularFile,
                    "write",
                    display,
                    "not a regular file",
                )
            } else {
                not_observed_at(display)
            }
        }
        Err(inspect)
            if matches!(
                inspect.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            if error.kind() == io::ErrorKind::AlreadyExists {
                not_observed_at(display)
            } else {
                write_io_error(display, error)
            }
        }
        Err(inspect) => FsError::at(FsErrorCode::IoError, "write", display, &inspect.to_string()),
    }
}

/// Oracle `writeFileAtomic`: stage the full content in an owner-only private
/// sibling directory (dir `0o700`, file `0o600` while it is written — both
/// chmodded explicitly), fsync, apply the destination
/// mode masked to `0o777` (setuid/setgid/sticky bits never survive an oracle
/// write), then atomically publish by rename, or by no-clobber hard link for
/// a guarded create. The original target is never partially written: a
/// failure before publication leaves it byte-identical and removes the
/// staging tree through `tempfile` RAII. `mode` is `None` for a new file,
/// which gets `0o644` less the process's umask, like a file of any program.
pub(crate) fn write_file_atomic(
    key: &Path,
    display: &Path,
    content: &str,
    #[cfg_attr(not(unix), allow(unused_variables))] mode: Option<u32>,
    create_if_absent: bool,
) -> FsResult<()> {
    let parent = key.parent().ok_or_else(|| {
        FsError::at(
            FsErrorCode::NotRegularFile,
            "write",
            display,
            "not a regular file",
        )
    })?;
    fs::create_dir_all(parent).map_err(|error| write_io_error(display, error))?;
    let staging_dir = create_staging_dir(parent).map_err(|error| write_io_error(display, error))?;
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    if mode.is_none() {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o644));
    }
    let mut staging = builder
        .tempfile_in(staging_dir.path())
        .map_err(|error| write_io_error(display, error))?;
    // The system has applied the umask to a new file; reading it back avoids changing the process's mask.
    #[cfg(unix)]
    let mode = match mode {
        Some(mode) => mode,
        None => {
            use std::os::unix::fs::PermissionsExt;
            let created = staging.as_file().metadata().map_err(|error| write_io_error(display, error))?;
            created.permissions().mode() & 0o644
        }
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staging
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|error| write_io_error(display, error))?;
    }
    staging
        .write_all(content.as_bytes())
        .map_err(|error| write_io_error(display, error))?;
    staging
        .as_file()
        .sync_all()
        .map_err(|error| write_io_error(display, error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staging
            .as_file()
            .set_permissions(fs::Permissions::from_mode(mode & 0o777))
            .map_err(|error| write_io_error(display, error))?;
    }
    if create_if_absent {
        staging
            .persist_noclobber(key)
            .map_err(|error| guarded_create_error(display, key, error.error))?;
    } else {
        staging
            .persist(key)
            .map_err(|error| write_io_error(display, error.error))?;
    }
    Ok(())
}

/// Existing-file mode bits for publication, mirroring the oracle's probe
/// `mode & 0o777` source. The mask itself is applied at chmod time inside
/// [`write_file_atomic`]; extraction here keeps the raw permission bits so
/// the non-unix path stays a no-op.
#[cfg(unix)]
fn mode_bits(metadata: &Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode()
}

fn publish(
    target: &FsTarget,
    text: &str,
    existing: Option<&Metadata>,
    intent: Option<WriteIntent<'_>>,
    verb: &str,
) -> FsResult<FsVersion> {
    if let Some(WriteIntent::ReplaceIfVersion(expected)) = intent {
        let actual =
            probe(fs::metadata(&target.key), verb, &target.display_path)?.ok_or_else(|| {
                stale(
                    target,
                    verb,
                    if verb == "write" {
                        "file no longer exists"
                    } else {
                        "file changed since it was read"
                    },
                )
            })?;
        if &version(&actual) != expected {
            return Err(stale(target, verb, "file changed since it was read"));
        }
    }
    #[cfg(unix)]
    let mode = existing.map(mode_bits);
    #[cfg(not(unix))]
    let mode: Option<u32> = None;
    write_file_atomic(
        &target.key,
        &target.display_path,
        text,
        mode,
        matches!(intent, Some(WriteIntent::CreateIfAbsent)),
    )?;
    // Oracle `versionAfterWrite`: the published version comes from a fresh
    // post-write probe, falling back to the `missing:` sentinel when a
    // concurrent unlink beats the stat.
    let after = probe(fs::metadata(&target.key), "write", &target.display_path)?;
    Ok(after.map_or_else(
        || FsVersion(format!("missing:{}", target.key.display())),
        |metadata| version(&metadata),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_edits_atomically_with_versions_and_crlf_basis() {
        let root = tempfile::tempdir().unwrap();
        let local = LocalFileSystem::new(root.path(), 64).unwrap();
        let target = local.resolve(Path::new("nested/file.txt")).unwrap();
        assert!(local.stat(&target).unwrap().is_none());
        let created = local
            .write_text(&target, "cat\r\ncat\r\n", Some(WriteIntent::CreateIfAbsent))
            .unwrap();
        assert!(created.created);
        assert_eq!(created.after, "cat\ncat\n");
        let error = local
            .write_text(&target, "overwrite", Some(WriteIntent::CreateIfAbsent))
            .unwrap_err();
        assert_eq!(error.code.as_str(), "FS_NOT_OBSERVED");
        assert_eq!(
            local.stat(&target).unwrap().unwrap().version,
            created.version
        );
        let request = EditRequest {
            old: "cat",
            new: "dog",
            replace_all: false,
        };
        assert_eq!(
            local.edit_text(&target, request, None).unwrap_err().code,
            FsErrorCode::AmbiguousEdit
        );
        let result = local
            .edit_text(
                &target,
                EditRequest {
                    replace_all: true,
                    ..request
                },
                Some(&created.version),
            )
            .unwrap();
        assert_eq!(result.before, "cat\ncat\n");
        assert_eq!(result.after, "dog\ndog\n");
        assert_eq!(local.read_text(&target).unwrap(), "dog\r\ndog\r\n");
        assert_eq!(
            local
                .edit_text(&target, request, Some(&created.version))
                .unwrap_err()
                .code,
            FsErrorCode::StaleVersion
        );
        let replaced = local
            .write_text(
                &target,
                "done",
                Some(WriteIntent::ReplaceIfVersion(&result.version)),
            )
            .unwrap();
        assert_eq!(replaced.before.as_deref(), Some("dog\ndog\n"));
        assert!(!replaced.created);
    }

    #[cfg(unix)]
    fn mode_of(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    /// Oracle atomicity/backup semantics: a failed write must leave the target
    /// and directory exactly as they were — no partial target, no staging
    /// residue — and surface the typed permission failure.
    #[cfg(unix)]
    #[test]
    fn failed_write_leaves_no_target_or_staging_residue() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let subdir = root.path().join("locked");
        fs::create_dir(&subdir).unwrap();
        fs::set_permissions(&subdir, fs::Permissions::from_mode(0o555)).unwrap();
        let local = LocalFileSystem::new(root.path(), 64).unwrap();
        let target = local.resolve(Path::new("locked/file.txt")).unwrap();
        let error = local.write_text(&target, "content", None).unwrap_err();
        fs::set_permissions(&subdir, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(error.code, FsErrorCode::PermissionDenied);
        assert!(!target.key.exists(), "no partial target may survive");
        let residue: Vec<_> = fs::read_dir(&subdir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert!(residue.is_empty(), "staging residue leaked: {residue:?}");
    }

    /// Oracle failure atomicity for overwrites: a publication failure never
    /// destroys or truncates the pre-write content.
    #[cfg(unix)]
    #[test]
    fn failed_overwrite_preserves_original_content() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let subdir = root.path().join("locked");
        fs::create_dir(&subdir).unwrap();
        let local = LocalFileSystem::new(root.path(), 64).unwrap();
        let target = local.resolve(Path::new("locked/file.txt")).unwrap();
        local
            .write_text(&target, "original", Some(WriteIntent::CreateIfAbsent))
            .unwrap();
        // Remove write permission from the directory: staging creation fails
        // before publication, and the original must remain byte-identical.
        fs::set_permissions(&subdir, fs::Permissions::from_mode(0o555)).unwrap();
        let error = local.write_text(&target, "replacement", None).unwrap_err();
        let edit_error = local
            .edit_text(
                &target,
                EditRequest {
                    old: "original",
                    new: "replaced",
                    replace_all: false,
                },
                None,
            )
            .unwrap_err();
        fs::set_permissions(&subdir, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(error.code, FsErrorCode::PermissionDenied);
        assert_eq!(edit_error.code, FsErrorCode::PermissionDenied);
        assert_eq!(fs::read_to_string(&target.key).unwrap(), "original");
    }

    /// A new text file has the mode any program's file gets, at most 0o644; an
    /// overwrite preserves the existing mode masked to 0o777 — setuid/sticky
    /// bits do not survive oracle writes.
    #[cfg(unix)]
    #[test]
    fn write_modes_match_oracle_masking() {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let root = tempfile::tempdir().unwrap();
        let local = LocalFileSystem::new(root.path(), 64).unwrap();
        let target = local.resolve(Path::new("file")).unwrap();
        local
            .write_text(&target, "one", Some(WriteIntent::CreateIfAbsent))
            .unwrap();
        // A file made the plain way in the same folder shows what the umask allows.
        let control = root.path().join("control");
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(&control)
            .unwrap();
        assert_eq!(mode_of(&target.key), mode_of(&control), "a new file follows the umask");
        fs::set_permissions(&target.key, fs::Permissions::from_mode(0o640)).unwrap();
        local.write_text(&target, "two", None).unwrap();
        assert_eq!(mode_of(&target.key), 0o640, "overwrite preserves the mode");
        fs::set_permissions(&target.key, fs::Permissions::from_mode(0o4755)).unwrap();
        local.write_text(&target, "three", None).unwrap();
        assert_eq!(
            mode_of(&target.key),
            0o755,
            "oracle masks modes to 0o777: setuid does not survive a write"
        );
    }

    /// Edit writes carry the same mode preservation as full writes.
    #[cfg(unix)]
    #[test]
    fn edit_preserves_mode() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let local = LocalFileSystem::new(root.path(), 64).unwrap();
        let target = local.resolve(Path::new("file")).unwrap();
        local
            .write_text(&target, "alpha", Some(WriteIntent::CreateIfAbsent))
            .unwrap();
        fs::set_permissions(&target.key, fs::Permissions::from_mode(0o754)).unwrap();
        local
            .edit_text(
                &target,
                EditRequest {
                    old: "alpha",
                    new: "beta",
                    replace_all: false,
                },
                None,
            )
            .unwrap();
        assert_eq!(mode_of(&target.key), 0o754);
    }

    /// Oracle symlink semantics: writing through a symlink updates the target
    /// file and never replaces the link itself; the version guard observes the
    /// canonical identity shared by both paths.
    #[cfg(unix)]
    #[test]
    fn write_through_symlink_updates_target_preserving_link() {
        let root = tempfile::tempdir().unwrap();
        let local = LocalFileSystem::new(root.path(), 64).unwrap();
        let real = local.resolve(Path::new("real.txt")).unwrap();
        local
            .write_text(&real, "target", Some(WriteIntent::CreateIfAbsent))
            .unwrap();
        std::os::unix::fs::symlink("real.txt", root.path().join("link.txt")).unwrap();
        let link = local.resolve(Path::new("link.txt")).unwrap();
        assert_eq!(link.key, real.key, "canonical identity is shared");
        local.write_text(&link, "updated", None).unwrap();
        assert_eq!(fs::read_to_string(&real.key).unwrap(), "updated");
        assert!(
            fs::symlink_metadata(root.path().join("link.txt"))
                .unwrap()
                .file_type()
                .is_symlink(),
            "the link entry itself must survive the write"
        );
        // Edits through the link carry the same write-through semantics.
        local
            .edit_text(
                &link,
                EditRequest {
                    old: "updated",
                    new: "edited",
                    replace_all: false,
                },
                None,
            )
            .unwrap();
        assert_eq!(fs::read_to_string(&real.key).unwrap(), "edited");
        assert!(
            fs::symlink_metadata(root.path().join("link.txt"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    /// Oracle `createIfAbsent` publication preserves a concurrent creator's
    /// file: the guarded create rejects and the existing bytes survive.
    #[cfg(unix)]
    #[test]
    fn create_if_absent_never_clobbers() {
        let root = tempfile::tempdir().unwrap();
        let local = LocalFileSystem::new(root.path(), 64).unwrap();
        let target = local.resolve(Path::new("file")).unwrap();
        fs::write(&target.key, "concurrent").unwrap();
        let error = local
            .write_text(&target, "clobber", Some(WriteIntent::CreateIfAbsent))
            .unwrap_err();
        assert_eq!(error.code, FsErrorCode::NotObserved);
        assert_eq!(fs::read_to_string(&target.key).unwrap(), "concurrent");
    }

    /// Oracle staging hardening: the private staging directory is owner-only
    /// `0o700` even under a permissive umask, and it lives beside the target.
    #[cfg(unix)]
    #[test]
    fn staging_dir_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let staging = create_staging_dir(root.path()).unwrap();
        let mode = fs::metadata(staging.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        assert_eq!(staging.path().parent(), Some(root.path()));
    }

    #[test]
    fn lists_metadata_and_distinguishes_nontext_missing_and_oversize() {
        let root = tempfile::tempdir().unwrap();
        let local = LocalFileSystem::new(root.path(), 64).unwrap();
        let directory = local.resolve(Path::new(".")).unwrap();
        let file = local.resolve(Path::new("z")).unwrap();
        assert_eq!(
            local.read_text(&file).unwrap_err().code,
            FsErrorCode::NotFound
        );
        fs::write(&file.key, b"x\0").unwrap();
        let alpha = local.resolve(Path::new("a")).unwrap();
        fs::write(&alpha.key, [0xff]).unwrap();
        assert_eq!(
            local.read_bytes(&file, 1).unwrap_err().code,
            FsErrorCode::TooLarge
        );
        assert_eq!(local.read_bytes(&file, 2).unwrap(), b"x\0");
        assert!(
            local
                .read_text(&file)
                .unwrap_err()
                .to_string()
                .ends_with(": binary file")
        );
        assert!(
            local
                .read_text(&alpha)
                .unwrap_err()
                .to_string()
                .ends_with(": invalid UTF-8 text")
        );
        assert_eq!(
            local.read_text(&directory).unwrap_err().code,
            FsErrorCode::NotRegularFile
        );
        assert_eq!(
            local.list_dir(&file).unwrap_err().code,
            FsErrorCode::NotDirectory
        );
        let entries = local.list_dir(&directory).unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.name.to_str().unwrap())
                .collect::<Vec<_>>(),
            ["a", "z"]
        );
        assert_eq!(entries[1].info.as_ref().unwrap().size, 2);
    }

    #[cfg(unix)]
    #[test]
    fn resolves_missing_paths_through_links_and_keeps_nofollow_metadata() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("real")).unwrap();
        std::os::unix::fs::symlink("real", root.path().join("alias")).unwrap();
        let local = LocalFileSystem::new(root.path(), 64).unwrap();
        let alias = local.resolve(Path::new("alias/missing")).unwrap();
        let real = local.resolve(Path::new("real/missing")).unwrap();
        assert_eq!(alias.key, real.key);
        assert_ne!(alias.display_path, real.display_path);
        assert_eq!(
            local.lstat(Path::new("alias")).unwrap().unwrap().kind,
            EntryKind::Symlink
        );
        assert_eq!(
            local
                .stat(&local.resolve(Path::new("alias")).unwrap())
                .unwrap()
                .unwrap()
                .kind,
            EntryKind::Directory
        );
    }
}
