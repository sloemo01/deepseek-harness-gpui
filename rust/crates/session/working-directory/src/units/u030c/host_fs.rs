//! Host-filesystem [`FsFacade`] adapter for production integration.

use std::path::{Path, PathBuf};

use dsh_fs_fs::FileSystem;
use dsh_fs_fs_local::LocalFileSystem;
use dsh_prelude::async_trait;

use super::cancel::CancellationToken;
use super::error::HarnessError;
use super::facades::{FsFacade, FsFileType, FsInfo, FsTarget};

fn fs_error(error: dsh_fs_fs::FsError) -> HarnessError {
    HarnessError::coded("FsError", error.to_string(), error.code.as_str())
}

/// Local execution-world filesystem facade consumed by [`super::WorkingDirectoryService`].
///
/// Resolution and canonical path identity delegate to the native port of the
/// oracle `fs-local` backend; this facade adds the per-call `cwd` parameter
/// required by the working-directory service contract.
pub struct HostFsFacade;

#[async_trait]
impl FsFacade for HostFsFacade {
    async fn resolve(
        &self,
        path: &str,
        cwd: Option<&str>,
        signal: &CancellationToken,
    ) -> Result<FsTarget, HarnessError> {
        signal.check()?;
        let base = cwd
            .map(PathBuf::from)
            .unwrap_or(std::env::current_dir().map_err(|error| {
                HarnessError::plain(format!("cannot resolve current directory: {error}"))
            })?);
        let local = LocalFileSystem::new(&base, 1).map_err(fs_error)?;
        let target = local.resolve(Path::new(path)).map_err(fs_error)?;
        let key = std::fs::canonicalize(&target.key).unwrap_or(target.key);
        signal.check()?;
        Ok(FsTarget::brand(key.to_string_lossy().into_owned()))
    }

    async fn stat(
        &self,
        target: &FsTarget,
        signal: &CancellationToken,
    ) -> Result<Option<FsInfo>, HarnessError> {
        signal.check()?;
        let path = PathBuf::from(target.identity());
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(None);
            }
            Err(error) => {
                return Err(HarnessError::plain(format!(
                    "cannot stat \"{}\": {error}",
                    path.display()
                )));
            }
        };
        signal.check()?;
        let file_type = if metadata.is_dir() {
            FsFileType::Directory
        } else if metadata.is_file() {
            FsFileType::File
        } else if metadata.file_type().is_symlink() {
            FsFileType::Symlink
        } else {
            FsFileType::Other
        };
        Ok(Some(FsInfo { file_type }))
    }

    fn process_path(&self, target: &FsTarget) -> String {
        target.identity().to_owned()
    }
}
