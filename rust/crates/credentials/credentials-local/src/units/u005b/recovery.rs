//! A credentials document that cannot be used: why, and setting it aside.
//! Nothing here carries content of the file, not even the name of an entry.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{
    CREDENTIALS_FILENAME, DOCUMENT_VERSION, FileLock, LocalResult, assert_owner_only, error,
    read_document, render_flat_layout_migration, resolve_dsh_home,
};

const ADVICE: &str = "Fix the file, or rename it to start with no saved credentials; sign-ins and API keys \
    then need to be set up again.";

/// Why a credentials document is refused. `line` and `column` count from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialsIssue {
    /// The text is not YAML.
    Syntax { line: usize, column: usize },
    /// `version` names a layout this build does not read.
    Version,
    /// The pre-release layout in a form that cannot be rewritten by itself.
    Unversioned { entries: usize },
    /// An entry under `refs` or `records` is not valid.
    Entry { section: &'static str },
    /// The content is not a credentials document.
    Content,
}

impl CredentialsIssue {
    /// The text for logs and error reports.
    pub(super) fn message(self, filename: &str) -> String {
        let detail = match self {
            Self::Syntax { line, column } => {
                format!(
                    "invalid document at {filename}: YAML scan error at line {line}, column {column}"
                )
            }
            Self::Version => format!(
                "{filename} declares a version this build does not recognize; this build reads version {DOCUMENT_VERSION}"
            ),
            Self::Unversioned { entries } => format!(
                "{filename} uses the pre-release flat layout. Add `version: {DOCUMENT_VERSION}` and nest the existing {entries} {} under `refs:`. No values need to change.",
                if entries == 1 { "entry" } else { "entries" },
            ),
            Self::Entry { section } => {
                format!("invalid document at {filename}: an entry under \"{section}\" is not valid")
            }
            Self::Content => format!(
                "invalid document at {filename}: the content is not in the credentials file format"
            ),
        };
        format!("credentials-local: {detail}\n{ADVICE}")
    }
}

/// The managed credentials file of this process's harness home.
pub fn default_credentials_path() -> PathBuf {
    resolve_dsh_home(None).join(CREDENTIALS_FILENAME)
}

/// Why opening `filename` would refuse its content; `None` for a usable or
/// absent file, and for one that cannot be read or has unsafe permissions,
/// which setting it aside would not be the answer to.
pub async fn inspect_credentials_document(filename: &Path) -> Option<CredentialsIssue> {
    assert_owner_only(filename).await.ok()?;
    let text = match tokio::fs::read_to_string(filename).await {
        Ok(text) => text,
        Err(failure) if failure.kind() == std::io::ErrorKind::InvalidData => {
            return Some(CredentialsIssue::Content);
        }
        Err(_) => return None,
    };
    let text = render_flat_layout_migration(&text).unwrap_or(text);
    read_document(&text).err()
}

/// Rename an unusable document to `<name>.bak-<milliseconds>` beside it, so the
/// next start begins with no saved credentials. A document that is usable by now
/// is left alone and gives `None`.
pub async fn reset_credentials_document(filename: &Path) -> LocalResult<Option<PathBuf>> {
    let _lock = FileLock::acquire(filename).await?;
    if inspect_credentials_document(filename).await.is_none() {
        return Ok(None);
    }
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    let backup = free_backup_path(filename, time)?;
    tokio::fs::rename(filename, &backup).await?;
    // The next start tells the person once; without the note it starts all the same.
    let _ = tokio::fs::write(reset_note_path(filename), b"").await;
    Ok(Some(backup))
}

/// Whether a reset happened since this was last asked.
pub async fn take_reset_note(filename: &Path) -> bool {
    tokio::fs::remove_file(reset_note_path(filename))
        .await
        .is_ok()
}

fn reset_note_path(filename: &Path) -> PathBuf {
    with_suffix(filename, ".reset-note")
}

fn with_suffix(filename: &Path, suffix: &str) -> PathBuf {
    let mut path = filename.as_os_str().to_owned();
    path.push(suffix);
    PathBuf::from(path)
}

/// A rename replaces an existing file, so the name must be unused.
fn free_backup_path(filename: &Path, time: u128) -> LocalResult<PathBuf> {
    let first = with_suffix(filename, &format!(".bak-{time}"));
    let numbered = (1..1000).map(|count| with_suffix(filename, &format!(".bak-{time}-{count}")));
    std::iter::once(first)
        .chain(numbered)
        .find(|path| matches!(path.symlink_metadata(), Err(failure) if failure.kind() == std::io::ErrorKind::NotFound))
        .ok_or_else(|| error("credentials-local: no unused backup name"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u005b::{Config, LocalCredentialProvider};

    const MARKER: &str = "made-up-marker-7Q";

    struct Home(PathBuf);

    impl Home {
        fn with(name: &str, text: &str) -> Self {
            let directory =
                std::env::temp_dir().join(format!("dsh-credentials-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&directory);
            std::fs::create_dir_all(&directory).unwrap();
            let home = Self(directory);
            std::fs::write(home.file(), text).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(home.file(), std::fs::Permissions::from_mode(0o600))
                    .unwrap();
            }
            home
        }

        fn file(&self) -> PathBuf {
            self.0.join(CREDENTIALS_FILENAME)
        }

        fn config(&self) -> Config {
            Config {
                path: Some(self.file().to_string_lossy().into_owned()),
                ..Config::default()
            }
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn every_refused_document_names_its_reason_and_none_of_its_content() {
        let cases = [
            (
                "tab",
                format!("version: 1\nrefs:\n\t{MARKER}: {MARKER}\n"),
                None,
            ),
            (
                "version",
                format!("version: {MARKER}\n"),
                Some(CredentialsIssue::Version),
            ),
            (
                "number",
                "version: 99\n".to_owned(),
                Some(CredentialsIssue::Version),
            ),
            (
                "list",
                format!("- {MARKER}\n"),
                Some(CredentialsIssue::Content),
            ),
            (
                "kind",
                format!("version: 1\nrecords:\n  llm/{MARKER}:\n    kind: {MARKER}\n"),
                Some(CredentialsIssue::Entry { section: "records" }),
            ),
            (
                "value",
                format!("version: 1\nrefs:\n  {MARKER}: 5\n"),
                Some(CredentialsIssue::Entry { section: "refs" }),
            ),
        ];
        for (name, text, expected) in cases {
            let home = Home::with(name, &text);
            let issue = inspect_credentials_document(&home.file()).await;
            match expected {
                Some(expected) => assert!(issue == Some(expected), "{name}"),
                None => assert!(
                    matches!(issue, Some(CredentialsIssue::Syntax { line: 3, .. })),
                    "{name}"
                ),
            }
            let failure = LocalCredentialProvider::open(home.config())
                .await
                .err()
                .expect(name);
            assert!(
                !failure.to_string().contains(MARKER),
                "{name}: the message quotes the file"
            );
            assert!(
                !format!("{failure:?} {issue:?}").contains(MARKER),
                "{name}: debug text quotes the file"
            );
        }
    }

    #[tokio::test]
    async fn a_reset_renames_the_refused_file_and_the_store_starts_empty() {
        let text = format!("version: 99\nrefs:\n  A: {MARKER}\n");
        let home = Home::with("reset", &text);
        let backup = reset_credentials_document(&home.file())
            .await
            .unwrap()
            .expect("renamed");
        assert!(!home.file().exists());
        let name = backup.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(".credentials.yaml.bak-"), "{name}");
        assert!(
            std::fs::read(&backup).unwrap() == text.as_bytes(),
            "the backup differs"
        );
        assert!(LocalCredentialProvider::open(home.config()).await.is_ok());
        assert!(take_reset_note(&home.file()).await);
        assert!(!take_reset_note(&home.file()).await);
    }

    #[tokio::test]
    async fn a_usable_file_is_not_renamed_and_a_taken_backup_name_is_not_replaced() {
        let home = Home::with("usable", "version: 1\nrefs:\n  A: made-up\n");
        assert!(
            reset_credentials_document(&home.file())
                .await
                .unwrap()
                .is_none()
        );
        assert!(home.file().exists());
        std::fs::write(with_suffix(&home.file(), ".bak-5"), "older").unwrap();
        let next = free_backup_path(&home.file(), 5).unwrap();
        assert!(next.to_string_lossy().ends_with(".bak-5-1"));
    }
}
