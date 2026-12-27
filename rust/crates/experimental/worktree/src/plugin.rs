//! Cordis face of `@deepseek-ai/dsh-experimental-worktree`.
//!
//! The oracle plugin is a Service published as `worktrees`. It owns the row's
//! config validation, the Session lifecycle around every Git operation, the
//! `plugin:worktree/*` records that make `exit` possible, and quiescent unload.
//! The Git, path and process behavior lives in [`crate::units::u079b`].

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::{Map, Value},
};

use crate::units::u079b::{
    CREATED_RECORD, CreateWorktreePhase, CreateWorktreeRequest, CreatedWorktree, ENTERED_RECORD,
    EnterWorktreeRequest, EnteredWorktree, RestoreWorktreeRequest, RestoredWorktree,
    WorktreeCleanup, WorktreeConfig, WorktreeError, WorktreeErrorCode, WorktreeProjectionState,
    WorktreeResult, WorktreeService,
};

/// Cordis service key published by the oracle service class.
pub const WORKTREE_SERVICE_KEY: &str = "worktrees";

/// Plugin name used in activation diagnostics.
pub const PLUGIN_NAME: &str = "worktree";

/// Session directory and log operations the plugin cannot answer itself.
///
/// The oracle reads them from `workingDirectory`, the Session projections and
/// the Session log; a host supplies the same facts through this port.
pub trait WorktreeSession: Send + Sync {
    /// The Session's current working directory, created on first use.
    fn ensure_directory(&self, session_id: &str) -> Result<PathBuf, String>;
    /// Publish a directory as the Session's working directory; returns the
    /// canonical path in the execution world.
    fn set_directory(&self, session_id: &str, path: &Path) -> Result<String, String>;
    /// Folded `worktree` projection records of the Session, including its
    /// fork-inherited prefix.
    fn state(&self, session_id: &str) -> Result<WorktreeProjectionState, String>;
    /// Append one `plugin:worktree/*` record to the Session log.
    fn append(&self, session_id: &str, kind: &str, data: Value) -> Result<(), String>;
}

/// Parse one composed row's config, applying the oracle schema's defaults.
pub fn config_from_value(value: &Value) -> Result<WorktreeConfig> {
    let mut config = WorktreeConfig::default();
    let object: Map<String, Value> = match value {
        Value::Null => Map::new(),
        Value::Object(object) => object.clone(),
        other => return Err(anyhow!("worktree config must be an object, got {other}")),
    };
    if let Some(value) = object.get("retainOnArchive") {
        config.retain_on_archive = value
            .as_bool()
            .ok_or_else(|| anyhow!("worktree config retainOnArchive must be a boolean"))?;
    }
    if let Some(value) = object.get("directory") {
        config.directory = string_field(value, "directory")?;
    }
    if let Some(value) = object.get("namePrefix") {
        config.name_prefix = string_field(value, "namePrefix")?;
    }
    if let Some(value) = object.get("gitCommand") {
        config.git_command = string_field(value, "gitCommand")?;
    }
    if let Some(value) = object.get("timeoutMs") {
        config.timeout_ms = positive_field(value, "timeoutMs")?;
    }
    if let Some(value) = object.get("graceMs") {
        config.grace_ms = positive_field(value, "graceMs")?;
    }
    if let Some(value) = object.get("maxOutputBytes") {
        config.max_output_bytes = positive_field(value, "maxOutputBytes")? as usize;
    }
    config.validate().map_err(|error| anyhow!(error))?;
    Ok(config)
}

fn string_field(value: &Value, key: &str) -> Result<String> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("worktree config {key} must be a string"))
}

fn positive_field(value: &Value, key: &str) -> Result<u64> {
    value.as_u64().ok_or_else(|| {
        anyhow!("worktree config {key} must be a positive integer no greater than 2147483647")
    })
}

fn lifecycle_error() -> WorktreeError {
    WorktreeError::new(
        "worktree service disposed",
        WorktreeErrorCode::WorktreeUnavailable,
    )
}

/// Publishes [`WorktreeService`] as the `worktrees` service.
pub struct WorktreePlugin {
    config: WorktreeConfig,
    session: Option<Arc<dyn WorktreeSession>>,
}

impl WorktreePlugin {
    /// Build from already parsed configuration.
    pub fn new(config: WorktreeConfig) -> Result<Self> {
        config.validate().map_err(|error| anyhow!(error))?;
        Ok(Self {
            config,
            session: None,
        })
    }

    /// Build from one composed row's config value.
    pub fn parse(config: Value) -> Result<Self> {
        Self::new(config_from_value(&config)?)
    }

    /// Attach the host's Session directory, log and projection facts.
    pub fn with_session(mut self, session: Arc<dyn WorktreeSession>) -> Self {
        self.session = Some(session);
        self
    }

    /// The parsed configuration this row will mount.
    pub fn config(&self) -> &WorktreeConfig {
        &self.config
    }
}

#[async_trait]
impl Plugin for WorktreePlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let service = Arc::new(Worktrees::new(self.config.clone(), self.session.clone())?);
        let lifetime = Arc::clone(&service);
        ctx.provide(WORKTREE_SERVICE_KEY, service)?;
        ctx.effect(move || async move {
            lifetime.dispose();
        })?;
        Ok(())
    }
}

/// The mounted `worktrees` service.
pub struct Worktrees {
    git: WorktreeService,
    session: Option<Arc<dyn WorktreeSession>>,
    disposed: AtomicBool,
}

impl Worktrees {
    /// Build from validated configuration.
    pub fn new(config: WorktreeConfig, session: Option<Arc<dyn WorktreeSession>>) -> Result<Self> {
        Ok(Self {
            git: WorktreeService::new(config).map_err(|error| anyhow!(error))?,
            session,
            disposed: AtomicBool::new(false),
        })
    }

    /// Mark the service unavailable; every later operation rejects with
    /// `WORKTREE_UNAVAILABLE`, matching the oracle's aborted lifetime.
    pub fn dispose(&self) {
        self.disposed.store(true, Ordering::SeqCst);
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::SeqCst)
    }

    fn live(&self) -> WorktreeResult<()> {
        if self.is_disposed() {
            return Err(lifecycle_error());
        }
        Ok(())
    }

    fn session(&self) -> WorktreeResult<&Arc<dyn WorktreeSession>> {
        self.session.as_ref().ok_or_else(|| {
            WorktreeError::new(
                "worktree requires the host Session directory and log",
                WorktreeErrorCode::WorktreeUnavailable,
            )
        })
    }

    /// Create a fresh branch and checkout, then move the Session into it.
    pub async fn create(
        &self,
        session_id: &str,
        request: CreateWorktreeRequest,
        mut on_phase: impl FnMut(CreateWorktreePhase),
    ) -> WorktreeResult<CreatedWorktree> {
        self.live()?;
        let session = self.session()?.clone();
        let cwd = session.ensure_directory(session_id).map_err(host_error)?;
        let created = self
            .git
            .create(&cwd, session_id, request, &mut on_phase)
            .await?;
        let canonical = session
            .set_directory(session_id, Path::new(&created.path))
            .map_err(host_error)?;
        let created = CreatedWorktree {
            path: canonical,
            ..created
        };
        session
            .append(
                session_id,
                CREATED_RECORD,
                serde_json::to_value(&created).expect("record serializes"),
            )
            .map_err(host_error)?;
        Ok(created)
    }

    /// Move the Session into an existing registered checkout of its pool.
    pub async fn enter(
        &self,
        session_id: &str,
        request: EnterWorktreeRequest,
    ) -> WorktreeResult<EnteredWorktree> {
        self.live()?;
        let session = self.session()?.clone();
        let cwd = session.ensure_directory(session_id).map_err(host_error)?;
        let entered = self.git.enter(&cwd, request).await?;
        let canonical = session
            .set_directory(session_id, Path::new(&entered.path))
            .map_err(host_error)?;
        let entered = EnteredWorktree {
            path: canonical,
            ..entered
        };
        session
            .append(
                session_id,
                ENTERED_RECORD,
                serde_json::to_value(&entered).expect("record serializes"),
            )
            .map_err(host_error)?;
        Ok(entered)
    }

    /// Check a removed checkout out again at its recorded directory.
    pub async fn restore(
        &self,
        request: RestoreWorktreeRequest,
        mut on_phase: impl FnMut(CreateWorktreePhase),
    ) -> WorktreeResult<RestoredWorktree> {
        self.live()?;
        self.git.restore(request, &mut on_phase).await
    }

    /// Return the Session from the recorded worktree containing its directory.
    pub async fn exit(
        &self,
        session_id: &str,
    ) -> WorktreeResult<crate::units::u079b::LeftWorktree> {
        self.live()?;
        let session = self.session()?;
        let cwd = session.ensure_directory(session_id).map_err(host_error)?;
        let state = session.state(session_id).map_err(host_error)?;
        let left = state.left_of(&cwd).ok_or_else(|| {
            WorktreeError::new(
                format!(
                    "cannot exit a worktree: no recorded worktree contains the working directory {}",
                    json_string(&cwd.to_string_lossy())
                ),
                WorktreeErrorCode::WorktreeNotEntered,
            )
        })?;
        session
            .set_directory(session_id, Path::new(left.repository_root()))
            .map_err(host_error)?;
        Ok(left)
    }

    /// Archive cleanup of a Session's created checkout.
    ///
    /// Reclamation needs the Workspace archive events and the Session corpus; a
    /// host that wires neither reports no attempt, exactly as the oracle's
    /// absent reclamation does.
    pub async fn cleanup_of(
        &self,
        _session_id: &str,
        _revision: Option<u64>,
    ) -> WorktreeResult<Option<WorktreeCleanup>> {
        self.live()?;
        Ok(None)
    }
}

fn host_error(message: String) -> WorktreeError {
    WorktreeError::new(message, WorktreeErrorCode::WorktreeUnavailable)
}

/// `JSON.stringify` of a string, for exact oracle message interpolation.
fn json_string(value: &str) -> String {
    serde_json::to_string(value).expect("string serialization is infallible")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u079b::{WorktreeCreation, within};
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use std::sync::Mutex;

    #[test]
    fn defaults_match_the_oracle_schema() {
        let config = config_from_value(&Value::Null).expect("defaults");
        assert!(!config.retain_on_archive);
        assert_eq!(config.directory, ".agents/worktrees");
        assert_eq!(config.name_prefix, "dsh-");
        assert_eq!(config.git_command, "git");
        assert_eq!(config.timeout_ms, 300_000);
        assert_eq!(config.grace_ms, 3_000);
        assert_eq!(config.max_output_bytes, 65_536);
    }

    #[test]
    fn the_config_rejects_a_traversing_pool_and_nonpositive_limits() {
        assert!(
            config_from_value(&json!({ "directory": "../outside" }))
                .expect_err("traversal rejected")
                .to_string()
                .contains("relative directory")
        );
        assert!(config_from_value(&json!({ "namePrefix": "-x" })).is_err());
        assert!(config_from_value(&json!({ "gitCommand": "  " })).is_err());
        assert!(config_from_value(&json!({ "timeoutMs": 0 })).is_err());
        assert!(config_from_value(&json!({ "graceMs": 2_147_483_648_u64 })).is_err());
        assert!(config_from_value(&json!({ "maxOutputBytes": 0 })).is_err());
    }

    #[test]
    fn camel_case_fields_override_defaults() {
        let config = config_from_value(&json!({
            "retainOnArchive": true,
            "directory": ".worktrees",
            "namePrefix": "wt-",
            "timeoutMs": 10,
        }))
        .expect("config parses");
        assert!(config.retain_on_archive);
        assert_eq!(config.directory, ".worktrees");
        assert_eq!(config.name_prefix, "wt-");
        assert_eq!(config.timeout_ms, 10);
    }

    #[test]
    fn the_plugin_publishes_the_worktrees_service() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let mut runtime = Runtime::new();
                runtime
                    .mount(&WorktreePlugin::parse(json!({})).unwrap())
                    .await
                    .unwrap();
                let service = runtime
                    .get::<Worktrees>(WORKTREE_SERVICE_KEY)
                    .expect("worktrees service is published");
                assert!(!service.is_disposed());
                runtime.shutdown().await;
            });
    }

    #[test]
    fn unloading_marks_the_service_unavailable() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let mut runtime = Runtime::new();
                runtime
                    .mount(&WorktreePlugin::parse(json!({})).unwrap())
                    .await
                    .unwrap();
                let service = runtime
                    .get::<Worktrees>(WORKTREE_SERVICE_KEY)
                    .expect("worktrees service is published");
                runtime.shutdown().await;
                let error = service
                    .cleanup_of("session", None)
                    .await
                    .expect_err("disposed");
                assert_eq!(error.code, WorktreeErrorCode::WorktreeUnavailable);
                assert_eq!(error.message, "worktree service disposed");
            });
    }

    /// A host Session whose records live in memory; tests never touch a real
    /// repository because every path decision is taken from these values.
    #[derive(Default)]
    struct FakeSession {
        cwd: Mutex<PathBuf>,
        published: Mutex<Vec<String>>,
        records: Mutex<Vec<(String, Value)>>,
        inherited: u64,
        seq: std::sync::atomic::AtomicU64,
    }

    impl FakeSession {
        fn with_cwd(cwd: &str) -> Arc<Self> {
            let session = FakeSession::default();
            *session.cwd.lock().unwrap() = PathBuf::from(cwd);
            Arc::new(session)
        }
    }

    impl WorktreeSession for FakeSession {
        fn ensure_directory(&self, _session_id: &str) -> Result<PathBuf, String> {
            Ok(self.cwd.lock().unwrap().clone())
        }

        fn set_directory(&self, _session_id: &str, path: &Path) -> Result<String, String> {
            *self.cwd.lock().unwrap() = path.to_path_buf();
            let text = path.to_string_lossy().into_owned();
            self.published.lock().unwrap().push(text.clone());
            Ok(text)
        }

        fn state(&self, _session_id: &str) -> Result<WorktreeProjectionState, String> {
            let mut state = WorktreeProjectionState {
                inherited_event_count: self.inherited,
                ..WorktreeProjectionState::default()
            };
            for (kind, data) in self.records.lock().unwrap().iter() {
                let seq = self.seq.fetch_add(1, Ordering::SeqCst) + self.inherited;
                state.apply(kind, seq, data);
            }
            Ok(state)
        }

        fn append(&self, _session_id: &str, kind: &str, data: Value) -> Result<(), String> {
            self.seq.fetch_add(1, Ordering::SeqCst);
            self.records.lock().unwrap().push((kind.to_owned(), data));
            Ok(())
        }
    }

    fn created(path: &str) -> Value {
        json!({
            "path": path,
            "branch": "dsh-x",
            "baseCommit": "0123456789012345678901234567890123456789",
            "repositoryRoot": "/repo",
        })
    }

    #[test]
    fn a_creation_inside_the_fork_prefix_is_not_owned() {
        let mut state = WorktreeProjectionState {
            inherited_event_count: 4,
            ..WorktreeProjectionState::default()
        };
        state.apply(CREATED_RECORD, 2, &created("/repo/.agents/worktrees/dsh-x"));
        state.apply(CREATED_RECORD, 9, &created("/repo/.agents/worktrees/dsh-y"));
        assert_eq!(
            state.created,
            vec![
                WorktreeCreation {
                    worktree: serde_json::from_value(created("/repo/.agents/worktrees/dsh-x"))
                        .unwrap(),
                    owned: false,
                },
                WorktreeCreation {
                    worktree: serde_json::from_value(created("/repo/.agents/worktrees/dsh-y"))
                        .unwrap(),
                    owned: true,
                },
            ]
        );
    }

    #[test]
    fn an_entered_directory_replaces_the_earlier_entry() {
        let mut state = WorktreeProjectionState::default();
        state.apply(
            ENTERED_RECORD,
            1,
            &json!({"path": "/repo/.agents/worktrees/a", "repositoryRoot": "/repo"}),
        );
        state.apply(
            ENTERED_RECORD,
            2,
            &json!({"path": "/repo/.agents/worktrees/a", "branch": "b", "repositoryRoot": "/repo"}),
        );
        assert_eq!(state.entered.len(), 1);
        assert_eq!(state.entered[0].branch.as_deref(), Some("b"));
    }

    #[test]
    fn a_malformed_record_is_skipped() {
        let mut state = WorktreeProjectionState::default();
        state.apply(CREATED_RECORD, 0, &json!({"path": ""}));
        state.apply(ENTERED_RECORD, 0, &json!({"path": 1}));
        assert!(state.created.is_empty());
        assert!(state.entered.is_empty());
    }

    #[test]
    fn exit_leaves_the_longest_recorded_directory_and_prefers_the_creation() {
        let mut state = WorktreeProjectionState::default();
        state.apply(
            ENTERED_RECORD,
            1,
            &json!({"path": "/repo/.agents/worktrees/a", "repositoryRoot": "/repo"}),
        );
        state.apply(CREATED_RECORD, 2, &created("/repo/.agents/worktrees/a/sub"));
        let left = state
            .left_of(Path::new("/repo/.agents/worktrees/a/sub/file"))
            .expect("a recorded worktree contains the directory");
        assert_eq!(left.path(), "/repo/.agents/worktrees/a/sub");
        assert_eq!(left.repository_root(), "/repo");
        assert_eq!(left.branch(), Some("dsh-x"));
        assert!(state.left_of(Path::new("/elsewhere")).is_none());
    }

    #[test]
    fn a_sibling_prefix_does_not_contain_the_directory() {
        assert!(within("/a/b", "/a/b"));
        assert!(within("/a/b", "/a/b/c"));
        assert!(!within("/a/b", "/a/bc"));
    }

    #[test]
    fn exit_without_a_recorded_worktree_is_not_entered() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let service = Worktrees::new(
                    WorktreeConfig::default(),
                    Some(FakeSession::with_cwd("/repo") as Arc<dyn WorktreeSession>),
                )
                .expect("service builds");
                let error = service.exit("session").await.expect_err("nothing entered");
                assert_eq!(error.code, WorktreeErrorCode::WorktreeNotEntered);
                assert!(error.message.contains("\"/repo\""), "{}", error.message);
            });
    }

    #[test]
    fn exit_returns_the_session_to_the_source_checkout() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let session = FakeSession::with_cwd("/repo/.agents/worktrees/a/sub");
                session
                    .append(
                        "session",
                        ENTERED_RECORD,
                        json!({
                            "path": "/repo/.agents/worktrees/a/sub",
                            "repositoryRoot": "/repo",
                        }),
                    )
                    .unwrap();
                let service = Worktrees::new(
                    WorktreeConfig::default(),
                    Some(session.clone() as Arc<dyn WorktreeSession>),
                )
                .expect("service builds");
                let left = service.exit("session").await.expect("exits");
                assert_eq!(left.repository_root(), "/repo");
                assert_eq!(
                    session.published.lock().unwrap().as_slice(),
                    ["/repo".to_owned()]
                );
            });
    }

    #[test]
    fn a_wired_session_too_is_required_for_directory_operations() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let service =
                    Worktrees::new(WorktreeConfig::default(), None).expect("service builds");
                let error = service.exit("session").await.expect_err("no session port");
                assert_eq!(error.code, WorktreeErrorCode::WorktreeUnavailable);
                assert_eq!(
                    error.message,
                    "worktree requires the host Session directory and log"
                );
            });
    }

    /// Run one Git command in a temp repository; the tests never touch a user checkout.
    fn git(directory: &Path, args: &[&str]) -> std::process::Output {
        std::process::Command::new("git")
            .args(args)
            .current_dir(directory)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .output()
            .expect("git runs")
    }

    fn git_ok(directory: &Path, args: &[&str]) {
        let output = git(directory, args);
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn temp_repository() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "dsh-b15-worktree-{}",
            dsh_prelude::uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("temp repository");
        git_ok(&root, &["init", "--quiet"]);
        git_ok(&root, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        std::fs::write(root.join("tracked.txt"), "one\n").expect("write tracked file");
        git_ok(&root, &["add", "tracked.txt"]);
        git_ok(
            &root,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.test",
                "commit",
                "--quiet",
                "-m",
                "initial",
            ],
        );
        root
    }

    #[test]
    fn a_real_repository_round_trip_creates_enters_and_exits() {
        if git(Path::new("."), &["--version"]).status.success() == false {
            return;
        }
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let repository = temp_repository();
                let session = FakeSession::with_cwd(&repository.to_string_lossy());
                let service = Worktrees::new(
                    WorktreeConfig::default(),
                    Some(session.clone() as Arc<dyn WorktreeSession>),
                )
                .expect("service builds");

                let mut phases = Vec::new();
                let created = service
                    .create(
                        "session",
                        CreateWorktreeRequest {
                            name: Some("b15-checkout".into()),
                            from: None,
                            fetch: None,
                        },
                        |phase| phases.push(phase),
                    )
                    .await
                    .expect("creates a checkout");
                assert_eq!(created.branch, "b15-checkout");
                assert_eq!(created.base_commit.len(), 40);
                assert_eq!(
                    phases,
                    vec![CreateWorktreePhase::Prepare, CreateWorktreePhase::Checkout]
                );
                assert!(Path::new(&created.path).is_dir());
                assert_eq!(
                    std::fs::read_to_string(Path::new(&created.path).join("tracked.txt"))
                        .expect("checked out"),
                    "one\n"
                );
                assert_eq!(
                    session.published.lock().unwrap().last().unwrap(),
                    &created.path
                );
                let records = session.records.lock().unwrap().clone();
                assert_eq!(records[0].0, CREATED_RECORD);
                assert_eq!(
                    records[0].1,
                    json!({
                        "path": created.path,
                        "branch": "b15-checkout",
                        "baseCommit": created.base_commit,
                        "repositoryRoot": created.repository_root,
                    })
                );

                let left = service.exit("session").await.expect("exits");
                assert_eq!(left.path(), created.path);
                assert_eq!(
                    session.published.lock().unwrap().last().unwrap(),
                    &created.repository_root
                );

                let entered = service
                    .enter(
                        "session",
                        EnterWorktreeRequest {
                            name: "b15-checkout".into(),
                        },
                    )
                    .await
                    .expect("enters the checkout");
                assert_eq!(entered.path, created.path);
                assert_eq!(entered.branch.as_deref(), Some("b15-checkout"));
                assert_eq!(session.records.lock().unwrap()[1].0, ENTERED_RECORD);

                let left = service.exit("session").await.expect("exits again");
                assert_eq!(left.path(), created.path);

                git_ok(
                    Path::new(&created.repository_root),
                    &["worktree", "remove", "--", &created.path],
                );
                let restored = service
                    .restore(
                        RestoreWorktreeRequest {
                            path: created.path.clone(),
                            branch: created.branch.clone(),
                            base_commit: created.base_commit.clone(),
                            repository_root: created.repository_root.clone(),
                        },
                        |_| {},
                    )
                    .await
                    .expect("restores the checkout");
                assert!(!restored.branch_recreated);
                assert!(Path::new(&restored.path).join("tracked.txt").is_file());

                let _ = std::fs::remove_dir_all(&repository);
            });
    }

    #[test]
    fn an_invalid_request_is_rejected_before_any_git_command() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let service = Worktrees::new(
                    WorktreeConfig::default(),
                    Some(FakeSession::with_cwd("/nonexistent") as Arc<dyn WorktreeSession>),
                )
                .expect("service builds");
                let error = service
                    .create(
                        "session",
                        CreateWorktreeRequest {
                            name: Some("../escape".into()),
                            from: None,
                            fetch: None,
                        },
                        |_| {},
                    )
                    .await
                    .expect_err("traversing name rejected");
                assert_eq!(error.code, WorktreeErrorCode::WorktreeInvalidArgument);
                assert_eq!(
                    error.message,
                    "worktree name must be a relative Git branch name"
                );

                let error = service
                    .create(
                        "session",
                        CreateWorktreeRequest {
                            name: None,
                            from: Some("main".into()),
                            fetch: Some(true),
                        },
                        |_| {},
                    )
                    .await
                    .expect_err("fetch needs a remote-tracking branch");
                assert_eq!(error.code, WorktreeErrorCode::WorktreeInvalidArgument);
                assert!(error.message.contains("refs/remotes/"), "{}", error.message);
            });
    }

    #[test]
    fn reclamation_without_the_workspace_providers_reports_no_attempt() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let service = Worktrees::new(
                    WorktreeConfig::default(),
                    Some(FakeSession::with_cwd("/repo") as Arc<dyn WorktreeSession>),
                )
                .expect("service builds");
                assert!(service.cleanup_of("session", None).await.unwrap().is_none());
                assert!(
                    service
                        .cleanup_of("session", Some(3))
                        .await
                        .unwrap()
                        .is_none()
                );
            });
    }
}
