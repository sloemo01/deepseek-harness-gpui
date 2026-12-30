//! The composed `sandboxPolicy` service: deployment defaults plus per-session
//! resolution. This is the oracle `SandboxPolicyService` of
//! `packages/sandbox/sandbox-policy`, migrated here from the app-boot
//! composition root so consumers outside the boot crate (such as the headless
//! runner, which reads the public `additionalWritableRoots` fact exactly like
//! the oracle) can name its type.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use dsh_core_agent::Agent;
use dsh_core_session::units::u023a::LiveSession;
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::serde_json::{self, Value};
pub use dsh_sandbox_sandbox::units::u110b::SandboxMode;
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::ProjectionDefinition;

/// The session-projection key of the sandbox-mode fold this service registers.
pub const SANDBOX_MODE_PROJECTION_KEY: &str = "sandboxMode";

/// Whether a path is usable as an execution-world grant: absolute and free of
/// NUL bytes.
pub fn is_execution_world_path(path: &Path) -> bool {
    path.is_absolute() && !path.as_os_str().as_encoded_bytes().contains(&0)
}

/// Fully resolved per-call policy shared by the enforcing shell backends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedSandboxPolicy {
    pub mode: SandboxMode,
    pub workspace_root: PathBuf,
    pub additional_writable_roots: Vec<PathBuf>,
    pub session_id: Option<String>,
}

impl ComposedSandboxPolicy {
    /// What the model is told about this policy. It does not say which
    /// capabilities are mounted.
    pub fn render_context(&self) -> String {
        match self.mode {
            SandboxMode::ReadOnly => "Current DSH file policy: read-only. Any available operation enforced by the DSH file sandbox cannot modify files in the standing mode. Do not refuse a required modification from this policy alone: try an available tool normally and follow any denial and escalation guidance it returns.".into(),
            SandboxMode::WorkspaceWrite => {
                let extra = if self.additional_writable_roots.is_empty() {
                    String::new()
                } else {
                    let rendered = self
                        .additional_writable_roots
                        .iter()
                        .map(|root| root.to_string_lossy())
                        .collect::<Vec<_>>();
                    format!(
                        " Additional writable directories: {}. On Windows, these additional grants apply to file tools only, not sandboxed processes.",
                        serde_json::to_string(&rendered).unwrap_or_else(|_| "[]".into())
                    )
                };
                format!(
                    "Current DSH file policy: workspace-write. Any available operation enforced by the DSH file sandbox may modify files under the session workspace: {}.{extra} Some platform temporary areas may also be writable.",
                    serde_json::to_string(&self.workspace_root.to_string_lossy()).unwrap_or_else(|_| "\"\"".into())
                )
            }
            SandboxMode::DangerFullAccess => "Current DSH file policy: danger-full-access. The DSH file sandbox does not restrict file modifications by available operations.".into(),
        }
    }
}

#[derive(Default)]
struct WritableRootState {
    next: AtomicU64,
    by_session: Mutex<HashMap<String, BTreeMap<u64, PathBuf>>>,
}

/// RAII registration of one session-scoped additional writable root.
///
/// Dropping the registration removes exactly this grant. Existing operations
/// keep the policy snapshot they were launched with, matching the oracle.
pub struct WritableRootRegistration {
    state: Arc<WritableRootState>,
    session_id: String,
    id: u64,
    active: bool,
}

impl Drop for WritableRootRegistration {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        let mut sessions = self
            .state
            .by_session
            .lock()
            .expect("sandbox writable roots poisoned");
        if let Some(entries) = sessions.get_mut(&self.session_id) {
            entries.remove(&self.id);
            if entries.is_empty() {
                sessions.remove(&self.session_id);
            }
        }
    }
}

/// Approved modes of running programs, by the program call's execution token
/// (unique in this process), each with the Session it was approved in.
type ExecutionModes = Arc<Mutex<HashMap<u64, (String, SandboxMode)>>>;

/// The calls a running program makes use its approved mode while this lives.
pub struct ExecutionModeRegistration {
    modes: ExecutionModes,
    token: u64,
}

impl Drop for ExecutionModeRegistration {
    fn drop(&mut self) {
        self.modes.lock().expect("sandbox execution modes poisoned").remove(&self.token);
    }
}

/// The folders a session may write to because its workspace lists them.
pub type SessionRootsSource = Arc<dyn Fn(&LiveSession) -> Vec<PathBuf> + Send + Sync>;

/// The `sandboxPolicy` service: deployment defaults plus per-session resolution.
pub struct SandboxPolicyService {
    default_mode: SandboxMode,
    workspace_root: PathBuf,
    additional_writable_roots: Vec<PathBuf>,
    projections: Arc<SessionProjectionRuntime>,
    writable_roots: Arc<WritableRootState>,
    execution_modes: ExecutionModes,
    session_roots: OnceLock<SessionRootsSource>,
}

impl SandboxPolicyService {
    pub fn new(
        default_mode: SandboxMode,
        workspace_root: PathBuf,
        additional_writable_roots: Vec<PathBuf>,
        projections: Arc<SessionProjectionRuntime>,
    ) -> Result<Self> {
        if !is_execution_world_path(&workspace_root) {
            return Err(anyhow!(
                "sandbox-policy: workspace root must be an absolute execution-world path without NUL bytes"
            ));
        }
        for root in &additional_writable_roots {
            if !is_execution_world_path(root) {
                return Err(anyhow!(
                    "sandbox-policy: writable directories must be absolute execution-world paths without NUL bytes"
                ));
            }
        }
        Ok(Self {
            default_mode,
            workspace_root,
            additional_writable_roots,
            projections,
            writable_roots: Arc::default(),
            execution_modes: Arc::default(),
            session_roots: OnceLock::new(),
        })
    }

    /// Lend an approved mode to the calls made by the call `token` of `session`.
    pub fn register_execution_mode(
        &self,
        session: &LiveSession,
        token: u64,
        mode: SandboxMode,
    ) -> ExecutionModeRegistration {
        self.execution_modes
            .lock()
            .expect("sandbox execution modes poisoned")
            .insert(token, (session.id().to_string(), mode));
        ExecutionModeRegistration { modes: self.execution_modes.clone(), token }
    }

    /// The mode a call of `agent` made by the call `parent` inherits from it.
    pub fn inherited_mode(&self, agent: Option<&Arc<Agent>>, parent: Option<u64>) -> Option<SandboxMode> {
        let (agent, parent) = (agent?, parent?);
        let (session, mode) = self
            .execution_modes
            .lock()
            .expect("sandbox execution modes poisoned")
            .get(&parent)
            .cloned()?;
        (session == agent.session().id().to_string()).then_some(mode)
    }

    pub fn default_mode(&self) -> SandboxMode {
        self.default_mode
    }

    /// The frozen extra writable directories shared by every resolved policy —
    /// the oracle service's public readonly `additionalWritableRoots`.
    pub fn additional_writable_roots(&self) -> &[PathBuf] {
        &self.additional_writable_roots
    }

    /// Set once by the application, which knows the workspaces. It is asked at
    /// every resolution, so a removed folder is gone at the next call.
    pub fn set_session_roots_source(&self, source: SessionRootsSource) {
        let _ = self.session_roots.set(source);
    }

    fn session_roots(&self, agent: Option<&Arc<Agent>>) -> Vec<PathBuf> {
        match (self.session_roots.get(), agent) {
            (Some(source), Some(agent)) => source(&agent.session()),
            _ => Vec::new(),
        }
    }

    /// Register one runtime-only writable root grant for future calls of one session.
    pub fn register_writable_root(
        &self,
        session: &LiveSession,
        directory: PathBuf,
    ) -> Result<WritableRootRegistration, String> {
        if !is_execution_world_path(&directory) {
            return Err(
                "sandbox-policy: writable directories must be absolute execution-world paths without NUL bytes"
                    .into(),
            );
        }
        let session_id = session.id().to_string();
        let id = self.writable_roots.next.fetch_add(1, Ordering::SeqCst) + 1;
        self.writable_roots
            .by_session
            .lock()
            .expect("sandbox writable roots poisoned")
            .entry(session_id.clone())
            .or_default()
            .insert(id, directory);
        Ok(WritableRootRegistration {
            state: self.writable_roots.clone(),
            session_id,
            id,
            active: true,
        })
    }

    /// Read one session's mode override without applying the deployment default.
    pub fn override_of(&self, session: &LiveSession) -> Option<SandboxMode> {
        self.projected_mode(session)
    }

    fn projected_mode(&self, session: &LiveSession) -> Option<SandboxMode> {
        if self.projections.facade_of(&session.id()).is_none() {
            self.projections.attach_retained(session);
        }
        let facade = self.projections.facade_of(&session.id())?;
        let state = self
            .projections
            .registry()
            .state_of(SANDBOX_MODE_PROJECTION_KEY, facade.as_ref())?;
        SandboxMode::from_str(state.as_str()?).ok()
    }

    /// Resolve the complete policy for one operation boundary.
    ///
    /// An approved explicit mode outranks the session projection, which outranks
    /// the deployment default. Additional roots are snapshotted into the result.
    pub fn resolve(
        &self,
        agent: Option<&Arc<Agent>>,
        approved_mode: Option<SandboxMode>,
    ) -> Result<ComposedSandboxPolicy, String> {
        self.resolve_with_session_roots(agent, approved_mode).map(|(policy, _)| policy)
    }

    /// Resolve one policy and return its workspace's extra directories separately for the prompt.
    pub fn resolve_with_session_roots(
        &self,
        agent: Option<&Arc<Agent>>,
        approved_mode: Option<SandboxMode>,
    ) -> Result<(ComposedSandboxPolicy, Vec<PathBuf>), String> {
        let session = agent.map(|agent| agent.session());
        let mut roots = self.additional_writable_roots.clone();
        if let Some(session) = &session {
            if let Some(entries) = self
                .writable_roots
                .by_session
                .lock()
                .expect("sandbox writable roots poisoned")
                .get(&session.id().to_string())
            {
                roots.extend(entries.values().cloned());
            }
        }
        let session_roots = self.session_roots(agent);
        roots.extend(session_roots.iter().cloned());
        let mut unique_roots = Vec::with_capacity(roots.len());
        for root in roots {
            if !unique_roots.contains(&root) {
                unique_roots.push(root);
            }
        }
        let roots = unique_roots;
        let workspace_root = if let Some(session) = &session {
            match session.working_directory().as_deref() {
                Some(cwd) => {
                    let path = PathBuf::from(cwd);
                    if !is_execution_world_path(&path) {
                        return Err(format!(
                            "sandbox workspace root: the Session working directory must be an absolute execution-world path without NUL bytes: {cwd}"
                        ));
                    }
                    path
                }
                None => self.workspace_root.clone(),
            }
        } else {
            self.workspace_root.clone()
        };
        let session_mode = session
            .as_ref()
            .and_then(|session| self.projected_mode(session));
        Ok((
            ComposedSandboxPolicy {
                mode: approved_mode.or(session_mode).unwrap_or(self.default_mode),
                workspace_root,
                additional_writable_roots: roots,
                session_id: session.map(|session| session.id().to_string()),
            },
            session_roots,
        ))
    }
}

/// The sandbox-mode projection unit the policy plugin registers before
/// publishing the service.
pub fn sandbox_mode_projection_definition() -> ProjectionDefinition {
    ProjectionDefinition {
        decode: None,
        fold: None,
        key: SANDBOX_MODE_PROJECTION_KEY.into(),
        init: Box::new(|_, _| Value::Null),
        apply: Box::new(|state, event| {
            if event.kind != "sandbox/mode" {
                return state.clone();
            }
            match event.data.get("mode").and_then(Value::as_str) {
                Some("read-only" | "workspace-write" | "danger-full-access") => {
                    event.data.get("mode").cloned().unwrap_or(Value::Null)
                }
                _ => state.clone(),
            }
        }),
        wire: None,
        state_version: 1,
    }
}
