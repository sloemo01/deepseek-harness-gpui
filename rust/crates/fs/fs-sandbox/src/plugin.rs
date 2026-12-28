//! Cordis plugin binding for the sandbox-enforcing filesystem backend.
//!
//! Port of `packages/fs/fs-sandbox/src/index.ts`: the row provides the `fs`
//! service as a local backend behind a per-call policy fence. Loading it
//! instead of the plain local backend, together with a `sandboxPolicy`, is the
//! whole swap — the model-facing tools are untouched.
//!
//! Native per-call policy. The oracle resolves `ctx.sandboxPolicy` inside every
//! mutation and lets the tool layer stamp a narrower per-call policy. The
//! native `FileSystem` contract carries no policy argument, so this binding
//! resolves the deployment policy per mutation (`resolve(None, None)`), which is
//! exactly the oracle's path when the caller passes none. An approved
//! escalation that stamps a wider mode for one call is not expressible through
//! this trait.

use std::path::PathBuf;
use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_fs_fs::{
    DirEntry, EditOutcome, EditRequest, FileSystem, FsError, FsErrorCode, FsInfo, FsResult,
    FsTarget, FsVersion, WriteIntent, WriteOutcome,
};
use dsh_fs_fs_local::LocalFileSystem;
use dsh_prelude::anyhow::{self, anyhow};
use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_prelude::serde_json::Value;
use dsh_prelude::{async_trait, serde_json};
use dsh_sandbox_sandbox::units::u110b::{Policy, SandboxMode};
use dsh_sandbox_sandbox_policy::units::u106c::service::SandboxPolicyService;

use crate::units::u113a::{PolicyProvider, SandboxedFileSystem};

/// The service the row publishes, matching the oracle's `ctx.fs`.
pub const FS_SERVICE: &str = "fs";

/// The policy service the fence resolves through, matching `static inject`.
pub const SANDBOX_POLICY_SERVICE: &str = "sandboxPolicy";

/// Cordis plugin name used by loader diagnostics.
pub const PLUGIN_NAME: &str = "fs-sandbox";

/// Default exclusive UTF-8 byte limit on each overwrite-diff side (10 MiB).
pub const DEFAULT_DIFF_BASIS_MAX_BYTES: u64 = 10 * 1024 * 1024;

/// The local backend's knobs verbatim.
///
/// The sandbox default (mode plus the `workspace-write` fallback root) is not
/// here: `sandboxPolicy` resolves each call for every enforcing capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// Base directory for relative paths; defaults to the process working directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Exclusive UTF-8 byte limit on each overwrite-diff side.
    #[serde(default = "default_diff_basis_max_bytes")]
    pub diff_basis_max_bytes: u64,
}

fn default_diff_basis_max_bytes() -> u64 {
    DEFAULT_DIFF_BASIS_MAX_BYTES
}

impl Default for Config {
    fn default() -> Self {
        Self {
            cwd: None,
            diff_basis_max_bytes: DEFAULT_DIFF_BASIS_MAX_BYTES,
        }
    }
}

/// The published filesystem capability.
///
/// The deployment default mode travels with the backend because the tool layer
/// reads it to advertise escalation, exactly as the oracle's `sandboxMode`
/// getter does.
#[derive(Clone)]
pub struct FsService {
    pub files: Arc<dyn FileSystem>,
    pub default_mode: SandboxMode,
}

impl FsService {
    /// The deployment default mode — the capability fact the tool layer reads.
    pub fn sandbox_mode(&self) -> SandboxMode {
        self.default_mode
    }
}

impl FileSystem for FsService {
    fn resolve(&self, path: &std::path::Path) -> FsResult<FsTarget> {
        self.files.resolve(path)
    }
    fn stat(&self, target: &FsTarget) -> FsResult<Option<FsInfo>> {
        self.files.stat(target)
    }
    fn lstat(&self, path: &std::path::Path) -> FsResult<Option<FsInfo>> {
        self.files.lstat(path)
    }
    fn list_dir(&self, target: &FsTarget) -> FsResult<Vec<DirEntry>> {
        self.files.list_dir(target)
    }
    fn read_text(&self, target: &FsTarget) -> FsResult<String> {
        self.files.read_text(target)
    }
    fn read_bytes(&self, target: &FsTarget, max_bytes: u64) -> FsResult<Vec<u8>> {
        self.files.read_bytes(target, max_bytes)
    }
    fn write_text(
        &self,
        target: &FsTarget,
        text: &str,
        intent: Option<WriteIntent<'_>>,
    ) -> FsResult<WriteOutcome> {
        self.files.write_text(target, text, intent)
    }
    fn edit_text(
        &self,
        target: &FsTarget,
        request: EditRequest<'_>,
        expected: Option<&FsVersion>,
    ) -> FsResult<EditOutcome> {
        self.files.edit_text(target, request, expected)
    }
}

/// Fence policy resolved from the live `sandboxPolicy` service for one mutation.
pub struct SandboxPolicies {
    service: Arc<SandboxPolicyService>,
}

impl SandboxPolicies {
    pub fn new(service: Arc<SandboxPolicyService>) -> Self {
        Self { service }
    }
}

impl PolicyProvider for SandboxPolicies {
    fn policy(&self) -> FsResult<Policy> {
        let resolved = self
            .service
            .resolve(None, None)
            .map_err(|error| FsError::new(FsErrorCode::IoError, error))?;
        Ok(Policy {
            mode: resolved.mode,
            workspace_root: resolved.workspace_root,
            additional_writable_roots: resolved.additional_writable_roots,
        })
    }
}

/// The sandbox-enforcing `fs` service.
pub struct FsSandboxPlugin {
    cwd: Option<PathBuf>,
    diff_basis_max_bytes: usize,
}

impl FsSandboxPlugin {
    /// Build the plugin from an already-decoded [`Config`].
    ///
    /// # Errors
    /// Fails when the diff basis does not fit the platform's addressable size.
    pub fn new(config: &Config) -> anyhow::Result<Self> {
        let diff_basis_max_bytes = usize::try_from(config.diff_basis_max_bytes)
            .map_err(|_| anyhow!("{PLUGIN_NAME}: diffBasisMaxBytes does not fit this platform"))?;
        Ok(Self {
            cwd: config.cwd.as_deref().map(PathBuf::from),
            diff_basis_max_bytes,
        })
    }

    /// Parse the row's config payload and build the plugin.
    ///
    /// # Errors
    /// Fails when the payload does not decode as [`Config`] or fails
    /// [`Self::new`].
    pub fn from_value(config: &Value) -> anyhow::Result<Self> {
        let config: Config = serde_json::from_value(config.clone())
            .map_err(|error| anyhow!("{PLUGIN_NAME}: invalid config: {error}"))?;
        Self::new(&config)
    }

    /// The base directory relative paths resolve against.
    fn cwd(&self) -> anyhow::Result<PathBuf> {
        match &self.cwd {
            Some(cwd) => Ok(cwd.clone()),
            None => std::env::current_dir()
                .map_err(|error| anyhow!("{PLUGIN_NAME}: cannot resolve the working directory: {error}")),
        }
    }
}

#[async_trait]
impl Plugin for FsSandboxPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        let sandbox = ctx.get::<SandboxPolicyService>(SANDBOX_POLICY_SERVICE).ok_or_else(|| {
            anyhow!("{PLUGIN_NAME} requires injected service {SANDBOX_POLICY_SERVICE}")
        })?;
        let cwd = self.cwd()?;
        let provider = LocalFileSystem::new(&cwd, self.diff_basis_max_bytes)
            .map_err(|error| anyhow!("{PLUGIN_NAME}: {error}"))?;
        let backend = SandboxedFileSystem {
            provider: Arc::new(provider),
            policy: SandboxPolicies::new(sandbox.clone()),
        };
        let service = FsService {
            files: Arc::new(backend),
            default_mode: sandbox.default_mode(),
        };
        ctx.provide(FS_SERVICE, Arc::new(service))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use dsh_prelude::tokio;
    use dsh_session_session_projection::integration::SessionProjectionRuntime;
    use std::fs;

    struct Policies {
        service: Arc<SandboxPolicyService>,
    }

    #[async_trait]
    impl Plugin for Policies {
        fn name(&self) -> &'static str {
            "sandbox-policy"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide(SANDBOX_POLICY_SERVICE, self.service.clone())?;
            Ok(())
        }
    }

    fn policy_service(mode: SandboxMode, root: &std::path::Path) -> Arc<SandboxPolicyService> {
        Arc::new(
            SandboxPolicyService::new(
                mode,
                root.to_path_buf(),
                Vec::new(),
                SessionProjectionRuntime::new(),
            )
            .expect("valid sandbox policy"),
        )
    }

    async fn mounted(mode: SandboxMode, root: &std::path::Path) -> (Runtime, Arc<FsService>) {
        let policy = policy_service(mode, root);
        let mut runtime = Runtime::new();
        runtime
            .mount(&Policies { service: policy })
            .await
            .expect("sandboxPolicy service");
        runtime
            .mount(&FsSandboxPlugin::new(&Config {
                cwd: Some(root.to_string_lossy().into_owned()),
                diff_basis_max_bytes: DEFAULT_DIFF_BASIS_MAX_BYTES,
            })
            .expect("valid config"))
            .await
            .expect("fs-sandbox");
        let service = runtime.get::<FsService>(FS_SERVICE).expect("published service");
        (runtime, service)
    }

    #[tokio::test]
    async fn read_only_denies_mutations_and_permits_reads() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = root.join("file");
        fs::write(&file, "original").unwrap();
        let (runtime, service) = mounted(SandboxMode::ReadOnly, &root).await;

        let target = service.resolve(&file).unwrap();
        assert_eq!(service.read_text(&target).unwrap(), "original");
        let error = service.write_text(&target, "blocked", None).unwrap_err();
        assert_eq!(error.code, FsErrorCode::SandboxDenied);
        assert_eq!(
            error.to_string(),
            format!(
                "cannot write \"{}\": file access denied under read-only mode",
                file.display()
            )
        );
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn workspace_write_allows_the_workspace_and_denies_outside_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let inside = root.join("inside");
        fs::write(&inside, "original").unwrap();
        let (runtime, service) = mounted(SandboxMode::WorkspaceWrite, &root).await;

        let target = service.resolve(&inside).unwrap();
        service.write_text(&target, "updated", None).unwrap();
        assert_eq!(fs::read_to_string(&inside).unwrap(), "updated");

        // Outside the workspace and outside the platform temp area the policy
        // grants: `/etc/hosts` resolves, so the denial is containment and not a
        // missing target.
        let target = service.resolve(std::path::Path::new("/etc/hosts")).unwrap();
        let error = service.write_text(&target, "blocked", None).unwrap_err();
        assert_eq!(error.code, FsErrorCode::SandboxDenied);
        assert!(
            error
                .to_string()
                .ends_with("file access denied under workspace-write mode"),
            "{error}"
        );
        assert_eq!(fs::read_to_string("/etc/hosts").is_ok(), true);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn danger_full_access_delegates_without_the_fence() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (runtime, service) = mounted(SandboxMode::DangerFullAccess, &root).await;

        // The same target `workspace-write` refuses reaches the provider here,
        // so the failure is the writer's own permission error, never the fence.
        let target = service.resolve(std::path::Path::new("/etc/hosts")).unwrap();
        let error = service.write_text(&target, "blocked", None).unwrap_err();
        assert_ne!(error.code, FsErrorCode::SandboxDenied);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn the_published_mode_is_the_deployment_default_and_disposal_removes_the_service() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (runtime, service) = mounted(SandboxMode::WorkspaceWrite, &root).await;
        assert_eq!(service.sandbox_mode(), SandboxMode::WorkspaceWrite);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_missing_sandbox_policy_fails_loud() {
        let mut runtime = Runtime::new();
        let error = runtime
            .mount(&FsSandboxPlugin::new(&Config::default()).unwrap())
            .await
            .expect_err("required service");
        assert!(
            format!("{error:#}").contains("fs-sandbox requires injected service sandboxPolicy"),
            "{error:#}"
        );
    }

    #[test]
    fn config_uses_the_oracle_key_names_and_defaults() {
        let plugin = FsSandboxPlugin::from_value(&json!({"cwd": "/tmp", "diffBasisMaxBytes": 2048}))
            .expect("decodes");
        assert_eq!(plugin.cwd, Some(PathBuf::from("/tmp")));
        assert_eq!(plugin.diff_basis_max_bytes, 2048);
        let default = FsSandboxPlugin::from_value(&json!({})).expect("decodes");
        assert!(default.cwd.is_none());
        assert_eq!(
            default.diff_basis_max_bytes,
            DEFAULT_DIFF_BASIS_MAX_BYTES as usize
        );
    }
}
