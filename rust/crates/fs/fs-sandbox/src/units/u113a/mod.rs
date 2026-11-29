use dsh_fs_fs::{
    DirEntry, EditOutcome, EditRequest, FileSystem, FsError, FsErrorCode, FsInfo, FsResult,
    FsTarget, FsVersion, WriteIntent, WriteOutcome,
};
use dsh_sandbox_sandbox::units::u110b::{
    Policy, SandboxExecutionPolicy, SandboxMode, writable_roots,
};
use std::path::Path;
use std::sync::Arc;

pub struct SandboxedFileSystem {
    pub provider: Arc<dyn FileSystem>,
    pub policy: Policy,
}

impl SandboxedFileSystem {
    fn fallback_policy(&self) -> SandboxExecutionPolicy {
        self.policy.as_execution_policy()
    }

    /// Enforce one borrowed per-call policy and return the exact freshly
    /// resolved identity the mutation must use. No canonicalized root or
    /// policy state is cached here: root resolution is bounded to the entries
    /// already present in the caller-owned snapshot, and each mutation performs
    /// its own containment check so a concurrently swapped symlink cannot
    /// reuse an earlier grant.
    fn checked_target_with_policy(
        &self,
        target: &FsTarget,
        sandbox_policy: Option<&SandboxExecutionPolicy>,
    ) -> FsResult<FsTarget> {
        let fallback;
        let policy = match sandbox_policy {
            Some(policy) => policy,
            None => {
                fallback = self.fallback_policy();
                &fallback
            }
        };
        let denied = || {
            FsError::at(
                FsErrorCode::SandboxDenied,
                "write",
                &target.display_path,
                &format!("file access denied under {} mode", policy.mode.as_str()),
            )
        };
        match policy.mode {
            SandboxMode::DangerFullAccess => Ok(target.clone()),
            SandboxMode::ReadOnly => Err(denied()),
            SandboxMode::WorkspaceWrite => {
                let fresh = self.provider.resolve(&target.display_path)?;
                let roots = writable_roots(policy)
                    .map_err(|error| FsError::new(FsErrorCode::SandboxDenied, error.to_string()))?;
                if roots.iter().any(|root| fresh.key.starts_with(root)) {
                    Ok(fresh)
                } else {
                    Err(denied())
                }
            }
        }
    }

    #[cfg(test)]
    fn checked_target(&self, target: &FsTarget) -> FsResult<FsTarget> {
        self.checked_target_with_policy(target, None)
    }
}

impl FileSystem for SandboxedFileSystem {
    fn resolve(&self, path: &Path) -> FsResult<FsTarget> {
        self.provider.resolve(path)
    }
    fn stat(&self, target: &FsTarget) -> FsResult<Option<FsInfo>> {
        self.provider.stat(target)
    }
    fn lstat(&self, path: &Path) -> FsResult<Option<FsInfo>> {
        self.provider.lstat(path)
    }
    fn list_dir(&self, target: &FsTarget) -> FsResult<Vec<DirEntry>> {
        self.provider.list_dir(target)
    }
    fn read_text(&self, target: &FsTarget) -> FsResult<String> {
        self.provider.read_text(target)
    }
    fn read_bytes(&self, target: &FsTarget, max_bytes: u64) -> FsResult<Vec<u8>> {
        self.provider.read_bytes(target, max_bytes)
    }

    fn sandbox_mode(&self) -> Option<SandboxMode> {
        Some(self.policy.mode)
    }

    fn check_write_access(
        &self,
        target: &FsTarget,
        sandbox_policy: Option<&SandboxExecutionPolicy>,
    ) -> FsResult<FsTarget> {
        self.checked_target_with_policy(target, sandbox_policy)
    }

    fn write_text(
        &self,
        target: &FsTarget,
        text: &str,
        intent: Option<WriteIntent<'_>>,
    ) -> FsResult<WriteOutcome> {
        self.write_text_with_policy(target, text, intent, None)
    }

    fn write_text_with_policy(
        &self,
        target: &FsTarget,
        text: &str,
        intent: Option<WriteIntent<'_>>,
        sandbox_policy: Option<&SandboxExecutionPolicy>,
    ) -> FsResult<WriteOutcome> {
        self.provider.write_text(
            &self.checked_target_with_policy(target, sandbox_policy)?,
            text,
            intent,
        )
    }

    fn edit_text(
        &self,
        target: &FsTarget,
        request: EditRequest<'_>,
        expected: Option<&FsVersion>,
    ) -> FsResult<EditOutcome> {
        self.edit_text_with_policy(target, request, expected, None)
    }

    fn edit_text_with_policy(
        &self,
        target: &FsTarget,
        request: EditRequest<'_>,
        expected: Option<&FsVersion>,
        sandbox_policy: Option<&SandboxExecutionPolicy>,
    ) -> FsResult<EditOutcome> {
        self.provider.edit_text(
            &self.checked_target_with_policy(target, sandbox_policy)?,
            request,
            expected,
        )
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use dsh_fs_fs_local::LocalFileSystem;
    use std::fs;

    #[test]
    fn denies_read_only_writes_and_rechecks_swapped_symlinks() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let workspace = root.join("workspace");
        fs::create_dir(&workspace).unwrap();
        let file = workspace.join("file");
        fs::write(&file, "original").unwrap();
        let mut sandbox = SandboxedFileSystem {
            provider: Arc::new(LocalFileSystem::new(&root, 128).unwrap()),
            policy: Policy {
                mode: SandboxMode::ReadOnly,
                workspace_root: workspace,
                additional_writable_roots: Vec::new(),
            },
        };
        let target = sandbox.resolve(&file).unwrap();
        assert_eq!(sandbox.read_text(&target).unwrap(), "original");
        assert_eq!(
            sandbox
                .write_text(&target, "blocked", None)
                .unwrap_err()
                .code,
            FsErrorCode::SandboxDenied
        );
        sandbox.policy.mode = SandboxMode::WorkspaceWrite;
        sandbox.write_text(&target, "updated", None).unwrap();
        let outside = Path::new("/etc/hosts");
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(outside, &file).unwrap();
        assert_eq!(
            sandbox.checked_target(&target).unwrap_err().code,
            FsErrorCode::SandboxDenied
        );
    }

    #[test]
    fn explicit_policy_is_per_call_and_full_access_does_not_widen_the_fallback() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let workspace = root.join("workspace");
        fs::create_dir(&workspace).unwrap();
        let target_path = root.join("outside.txt");
        let sandbox = SandboxedFileSystem {
            provider: Arc::new(LocalFileSystem::new(&root, 128).unwrap()),
            policy: Policy {
                mode: SandboxMode::ReadOnly,
                workspace_root: workspace.clone(),
                additional_writable_roots: Vec::new(),
            },
        };
        let target = sandbox.resolve(&target_path).unwrap();
        assert_eq!(
            sandbox
                .write_text_with_policy(&target, "blocked", None, None)
                .unwrap_err()
                .code,
            FsErrorCode::SandboxDenied
        );
        let full_access = SandboxExecutionPolicy {
            mode: SandboxMode::DangerFullAccess,
            workspace_root: workspace.to_string_lossy().into_owned(),
            additional_writable_roots: None,
            session_id: Some("session-1".into()),
        };
        sandbox
            .write_text_with_policy(&target, "granted once", None, Some(&full_access))
            .unwrap();
        assert_eq!(fs::read_to_string(&target_path).unwrap(), "granted once");
        assert_eq!(
            sandbox
                .edit_text_with_policy(
                    &target,
                    EditRequest {
                        old: "granted",
                        new: "blocked",
                        replace_all: false,
                    },
                    None,
                    None,
                )
                .unwrap_err()
                .code,
            FsErrorCode::SandboxDenied
        );
        assert_eq!(sandbox.sandbox_mode(), Some(SandboxMode::ReadOnly));
    }
}
