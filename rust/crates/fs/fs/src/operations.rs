use dsh_sandbox_sandbox::units::u110b::{SandboxExecutionPolicy, SandboxMode};
use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsErrorCode {
    NotFound,
    NotDirectory,
    NotText,
    NotRegularFile,
    TooLarge,
    PermissionDenied,
    SandboxDenied,
    IoError,
    StaleVersion,
    NotObserved,
    AmbiguousEdit,
    EditNotFound,
}

impl FsErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "FS_NOT_FOUND",
            Self::NotDirectory => "FS_NOT_DIRECTORY",
            Self::NotText => "FS_NOT_TEXT",
            Self::NotRegularFile => "FS_NOT_REGULAR_FILE",
            Self::TooLarge => "FS_TOO_LARGE",
            Self::PermissionDenied => "FS_PERMISSION_DENIED",
            Self::SandboxDenied => "FS_SANDBOX_DENIED",
            Self::IoError => "FS_IO_ERROR",
            Self::StaleVersion => "FS_STALE_VERSION",
            Self::NotObserved => "FS_NOT_OBSERVED",
            Self::AmbiguousEdit => "FS_AMBIGUOUS_EDIT",
            Self::EditNotFound => "FS_EDIT_NOT_FOUND",
        }
    }
}

#[derive(Debug)]
pub struct FsError {
    pub code: FsErrorCode,
    message: String,
    source: Option<io::Error>,
}

impl FsError {
    pub fn new(code: FsErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            source: None,
        }
    }

    pub fn at(code: FsErrorCode, verb: &str, path: &Path, detail: &str) -> Self {
        Self::new(
            code,
            format!("cannot {verb} \"{}\": {detail}", path.display()),
        )
    }

    pub fn from_io(verb: &str, path: &Path, source: io::Error) -> Self {
        let (code, detail) = match source.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => {
                (FsErrorCode::NotFound, "not found".into())
            }
            io::ErrorKind::PermissionDenied => {
                (FsErrorCode::PermissionDenied, "permission denied".into())
            }
            io::ErrorKind::IsADirectory => {
                (FsErrorCode::NotRegularFile, "not a regular file".into())
            }
            _ => (FsErrorCode::IoError, source.to_string()),
        };
        let mut error = Self::at(code, verb, path, &detail);
        error.source = Some(source);
        error
    }
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for FsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source.as_ref().map(|error| error as &dyn Error)
    }
}

pub type FsResult<T> = Result<T, FsError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsTarget {
    pub key: PathBuf,
    pub display_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsVersion(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Directory,
    Symlink,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsInfo {
    pub kind: EntryKind,
    pub size: u64,
    pub version: FsVersion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: OsString,
    pub target: FsTarget,
    pub info: Option<FsInfo>,
}

#[derive(Debug, Clone, Copy)]
pub enum WriteIntent<'a> {
    CreateIfAbsent,
    ReplaceIfVersion(&'a FsVersion),
}

#[derive(Debug, PartialEq, Eq)]
pub struct WriteOutcome {
    pub created: bool,
    pub version: FsVersion,
    pub before: Option<String>,
    pub after: String,
}

#[derive(Debug, Clone, Copy)]
pub struct EditRequest<'a> {
    pub old: &'a str,
    pub new: &'a str,
    pub replace_all: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct EditOutcome {
    pub version: FsVersion,
    pub before: String,
    pub after: String,
}

pub trait FileSystem: Send + Sync {
    fn resolve(&self, path: &Path) -> FsResult<FsTarget>;
    fn stat(&self, target: &FsTarget) -> FsResult<Option<FsInfo>>;
    fn lstat(&self, path: &Path) -> FsResult<Option<FsInfo>>;
    fn list_dir(&self, target: &FsTarget) -> FsResult<Vec<DirEntry>>;
    fn read_text(&self, target: &FsTarget) -> FsResult<String>;
    fn read_bytes(&self, target: &FsTarget, max_bytes: u64) -> FsResult<Vec<u8>>;

    /// The deployment default mode when this backend confines mutations.
    /// Reads never consult it; the value is the capability fact mutating tools
    /// use to advertise the closed escalation vocabulary. `None` means the
    /// backend is not a filesystem sandbox at all.
    fn sandbox_mode(&self) -> Option<SandboxMode> {
        None
    }

    /// Check whether one target may be mutated under a policy without
    /// performing that mutation, returning the freshly confined target
    /// identity the caller must use. Unconfined providers return the input
    /// identity unchanged. This is the enforcement seam for delete/move-style
    /// mutations whose host primitive is not a write.
    fn check_write_access(
        &self,
        target: &FsTarget,
        sandbox_policy: Option<&SandboxExecutionPolicy>,
    ) -> FsResult<FsTarget> {
        let _ = sandbox_policy;
        Ok(target.clone())
    }

    fn write_text(
        &self,
        target: &FsTarget,
        text: &str,
        intent: Option<WriteIntent<'_>>,
    ) -> FsResult<WriteOutcome>;

    /// Write under an explicit per-call policy. The default preserves the
    /// original unconfined-provider behavior; confining providers override it
    /// and must treat a missing policy as their deployment fallback. The
    /// policy is a borrowed snapshot owned by the caller, so no per-call roots
    /// or mode state are retained by the backend after the operation returns.
    fn write_text_with_policy(
        &self,
        target: &FsTarget,
        text: &str,
        intent: Option<WriteIntent<'_>>,
        sandbox_policy: Option<&SandboxExecutionPolicy>,
    ) -> FsResult<WriteOutcome> {
        let _ = sandbox_policy;
        self.write_text(target, text, intent)
    }

    fn edit_text(
        &self,
        target: &FsTarget,
        request: EditRequest<'_>,
        expected: Option<&FsVersion>,
    ) -> FsResult<EditOutcome>;

    /// Edit under an explicit per-call policy; see [`FileSystem::write_text_with_policy`].
    fn edit_text_with_policy(
        &self,
        target: &FsTarget,
        request: EditRequest<'_>,
        expected: Option<&FsVersion>,
        sandbox_policy: Option<&SandboxExecutionPolicy>,
    ) -> FsResult<EditOutcome> {
        let _ = sandbox_policy;
        self.edit_text(target, request, expected)
    }
}

pub fn apply_literal_edit(
    content: &str,
    request: EditRequest<'_>,
    path: &Path,
) -> FsResult<String> {
    let old = normalize_line_endings(request.old);
    if old.is_empty() {
        return Err(FsError::new(
            FsErrorCode::EditNotFound,
            "old_string must be a non-empty string",
        ));
    }
    let matches = content.matches(&old).count();
    if matches == 0 {
        return Err(FsError::new(
            FsErrorCode::EditNotFound,
            format!("old_string was not found in \"{}\"", path.display()),
        ));
    }
    if matches > 1 && !request.replace_all {
        return Err(FsError::new(
            FsErrorCode::AmbiguousEdit,
            format!(
                "old_string matched {matches} times in \"{}\"; provide a more specific old_string or set replace_all to true",
                path.display(),
            ),
        ));
    }
    Ok(content.replace(&old, &normalize_line_endings(request.new)))
}

pub fn normalize_line_endings(text: &str) -> String {
    text.replace("\r\n", "\n")
}
