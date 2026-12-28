//! The `terminalController` row: deployment limits, the execution-environment
//! port, and the Cordis service.
//!
//! The Remote namespace itself is registered by the native Host composition that
//! owns the Typert dispatcher (`apps/web/src/backend.rs` is that owner for both
//! carriers today), because a Cordis activation cannot reach it. What this row
//! contributes is the service the `terminal` namespace is generated from, and
//! the lifetime rule the oracle states in its constructor: disposing the plugin
//! aborts the controller's lifetime and disposes every Session owner.
//!
//! The oracle also ties one owner's lifetime to its Agent context
//! (`agent.ctx.effect(... 'terminal-controller.owner')`). The native Host has no
//! agent-scoped Cordis fiber, so the equivalent step is
//! [`TerminalController::dispose_owner`], which the composition calls when it
//! tears a Session down; the plugin does not guess that boundary.
//!
//! The wire contract this service must keep, verified against
//! `packages/api/terminal-controller/src/index.ts`, the consuming client
//! (`packages/api/terminal-controller/src/client`) and the native carrier
//! (`apps/web/src/backend.rs`): the namespace is `terminal` with `environment`,
//! `shells`, `list`, `create`, `rename`, `close`, the `watch` and `retain`
//! streams, and the `attach` stream with a `TerminalInput` uplink. Every
//! Agent-owning method takes the Session under its wire name `agentId`; `list`,
//! `watch` and `retain` take `sessionId`.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::Result;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Map, Value};

use crate::units::u004b::controller::{
    TerminalController, TerminalControllerConfig, TerminalHostRuntime, TerminalSpawnSpec,
};
use crate::units::u004b::shells::{ShellResolutionError, TerminalShellRuntime};
use crate::units::u004b::signal::CancelToken;
use crate::units::u004b::terminal::BrowserTerminalProcess;
use crate::units::u004b::types::{
    SandboxExecutionPolicy, SessionId, SubprocessTerminalEnvironment, TerminalShell,
};

/// Plugin identity, matching the oracle package name.
pub const PLUGIN_NAME: &str = "api-terminal-controller";
/// Cordis service key of the interactive-terminal owner.
pub const SERVICE_KEY: &str = "terminalController";

/// Largest integer a JavaScript number represents exactly.
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

/// The service type published as `ctx.terminalController`.
pub type TerminalControllerService = TerminalController<HostRuntimePort>;

/// Routes the controller's execution-environment seam to the provider the
/// composition supplies.
///
/// The controller is generic over its runtime to keep PTY allocation, shell
/// discovery and sandbox confinement out of the behavior core; a `dyn` runtime is
/// not `Sized`, so this port is the one indirection that lets the plugin hold it.
pub struct HostRuntimePort(Arc<dyn TerminalHostRuntime>);

impl HostRuntimePort {
    /// Wrap one composition-supplied runtime.
    pub fn new(runtime: Arc<dyn TerminalHostRuntime>) -> Self {
        Self(runtime)
    }
}

#[async_trait]
impl TerminalShellRuntime for HostRuntimePort {
    async fn terminal_environment(
        &self,
        cancellation: &CancelToken,
    ) -> std::result::Result<SubprocessTerminalEnvironment, ShellResolutionError> {
        self.0.terminal_environment(cancellation).await
    }

    async fn resolve_executable(
        &self,
        executable: &str,
        cancellation: &CancelToken,
    ) -> std::result::Result<Option<String>, ShellResolutionError> {
        self.0.resolve_executable(executable, cancellation).await
    }
}

#[async_trait]
impl TerminalHostRuntime for HostRuntimePort {
    fn working_directory(&self, session: &SessionId) -> String {
        self.0.working_directory(session)
    }

    async fn ensure_working_directory(
        &self,
        session: &SessionId,
        cancellation: &CancelToken,
    ) -> std::result::Result<String, String> {
        self.0.ensure_working_directory(session, cancellation).await
    }

    async fn spawn_terminal(
        &self,
        spec: TerminalSpawnSpec,
        cancellation: &CancelToken,
    ) -> std::result::Result<Arc<dyn BrowserTerminalProcess>, String> {
        self.0.spawn_terminal(spec, cancellation).await
    }

    async fn confine(
        &self,
        argv: Vec<String>,
        policy: SandboxExecutionPolicy,
        cancellation: &CancelToken,
    ) -> std::result::Result<Option<Vec<String>>, String> {
        self.0.confine(argv, policy, cancellation).await
    }

    async fn remove_file(&self, path: &str, grace_ms: u64) -> std::result::Result<(), String> {
        self.0.remove_file(path, grace_ms).await
    }
}

/// Read the row's config document, applying the oracle schema's defaults and
/// bounds. Unknown keys are ignored, as Schemastery ignores them.
///
/// # Errors
/// Fails with the first field that is not an in-range integer, string, or shell
/// profile.
pub fn config_from_value(config: &Value) -> Result<TerminalControllerConfig, String> {
    let defaults = TerminalControllerConfig::default();
    let document = match config {
        Value::Null => Map::new(),
        Value::Object(document) => document.clone(),
        _ => return Err("terminal-controller config must be an object".to_owned()),
    };
    let shell = match document.get("shell") {
        None | Some(Value::Null) => None,
        Some(profile) => Some(shell_profile(profile)?),
    };
    let shell_candidates = match document.get("shellCandidates") {
        None | Some(Value::Null) => defaults.shell_candidates.clone(),
        Some(Value::Array(candidates)) => candidates
            .iter()
            .map(|candidate| {
                candidate
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| "shellCandidates must be non-empty strings".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("shellCandidates must be an array of non-empty strings".to_owned()),
    };
    Ok(TerminalControllerConfig {
        shell,
        shell_candidates,
        max_terminals: cap(
            &document,
            "maxTerminals",
            defaults.max_terminals,
            1,
            MAX_SAFE_INTEGER,
        )?,
        max_agent_terminals: cap(
            &document,
            "maxAgentTerminals",
            defaults.max_agent_terminals,
            1,
            MAX_SAFE_INTEGER,
        )?,
        max_cols: cap(&document, "maxCols", defaults.max_cols, 2, MAX_SAFE_INTEGER)?,
        max_rows: cap(&document, "maxRows", defaults.max_rows, 1, MAX_SAFE_INTEGER)?,
        scrollback: cap(
            &document,
            "scrollback",
            defaults.scrollback,
            0,
            MAX_SAFE_INTEGER,
        )?,
        max_buffered_bytes: cap(
            &document,
            "maxBufferedBytes",
            defaults.max_buffered_bytes,
            1024,
            MAX_SAFE_INTEGER,
        )?,
        max_input_bytes: cap(
            &document,
            "maxInputBytes",
            defaults.max_input_bytes,
            1,
            MAX_SAFE_INTEGER,
        )?,
        dispose_grace_ms: integer(
            &document,
            "disposeGraceMs",
            defaults.dispose_grace_ms,
            1,
            MAX_SAFE_INTEGER,
        )?,
        unattended_timeout_ms: integer(
            &document,
            "unattendedTimeoutMs",
            defaults.unattended_timeout_ms,
            0,
            MAX_SAFE_INTEGER,
        )?,
        activity_poll_interval_ms: integer(
            &document,
            "activityPollIntervalMs",
            defaults.activity_poll_interval_ms,
            1,
            MAX_SAFE_INTEGER,
        )?,
        cleanup_retry_ms: integer(
            &document,
            "cleanupRetryMs",
            defaults.cleanup_retry_ms,
            1,
            MAX_SAFE_INTEGER,
        )?,
    })
}

/// One explicit shell profile; `path` and `name` are required, `args` defaults empty.
fn shell_profile(profile: &Value) -> Result<TerminalShell, String> {
    let Value::Object(fields) = profile else {
        return Err("shell must be an object with path and name".to_owned());
    };
    let path = fields
        .get("path")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .ok_or_else(|| "shell.path must be a non-empty string".to_owned())?
        .to_owned();
    let name = fields
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "shell.name must be a non-empty string".to_owned())?
        .to_owned();
    let args = match fields.get("args") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(args)) => args
            .iter()
            .map(|argument| {
                argument
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| "shell.args must be strings".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("shell.args must be an array of strings".to_owned()),
    };
    Ok(TerminalShell { path, args, name })
}

/// One in-range integer config field, or its default when absent.
fn integer(
    document: &Map<String, Value>,
    key: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, String> {
    let Some(value) = document.get(key) else {
        return Ok(default);
    };
    let refusal = || format!("{key} must be an integer between {min} and {max}");
    let number = value.as_f64().ok_or_else(refusal)?;
    let exact = value.as_u64().ok_or_else(refusal)?;
    if number != exact as f64 || exact < min || exact > max {
        return Err(refusal());
    }
    Ok(exact)
}

/// One integer config field bounded by a count, as this platform's `usize`.
fn cap(
    document: &Map<String, Value>,
    key: &str,
    default: usize,
    min: u64,
    max: u64,
) -> Result<usize, String> {
    let value = integer(document, key, default as u64, min, max)?;
    usize::try_from(value).map_err(|_| format!("{key} exceeds this platform's address space"))
}

/// The row's Cordis plugin.
pub struct TerminalControllerPlugin {
    config: TerminalControllerConfig,
    runtime: Arc<dyn TerminalHostRuntime>,
}

impl TerminalControllerPlugin {
    /// Build the row from validated config and the execution-environment port.
    pub fn new(config: TerminalControllerConfig, runtime: Arc<dyn TerminalHostRuntime>) -> Self {
        Self { config, runtime }
    }
}

#[async_trait]
impl Plugin for TerminalControllerPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let controller = TerminalController::new(
            Arc::new(HostRuntimePort::new(Arc::clone(&self.runtime))),
            self.config.clone(),
        );
        ctx.provide(SERVICE_KEY, Arc::clone(&controller))?;
        // The oracle's constructor effect: one aborted lifetime and every Session
        // owner disposed, with aggregate failure reporting.
        ctx.effect(move || async move {
            if let Err(error) = controller.dispose().await {
                dsh_prelude::tracing::error!(
                    "{PLUGIN_NAME}: browser terminal cleanup failed: {error}"
                );
            }
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u004b::types::{SubprocessPlatform, SubprocessTerminalEnvironment};
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use dsh_prelude::tokio::sync::Mutex;
    use std::collections::BTreeMap;

    /// Execution environment that records launches instead of spawning processes.
    #[derive(Default)]
    struct FakeRuntime {
        cwd: String,
        spawned: Mutex<Vec<TerminalSpawnSpec>>,
    }

    impl FakeRuntime {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                cwd: "/workspace".into(),
                spawned: Mutex::new(Vec::new()),
            })
        }
    }

    #[async_trait]
    impl TerminalShellRuntime for FakeRuntime {
        async fn terminal_environment(
            &self,
            _cancellation: &CancelToken,
        ) -> std::result::Result<SubprocessTerminalEnvironment, ShellResolutionError> {
            Ok(SubprocessTerminalEnvironment {
                platform: SubprocessPlatform::Posix,
                default_shell: Some("/bin/sh".into()),
            })
        }

        async fn resolve_executable(
            &self,
            executable: &str,
            _cancellation: &CancelToken,
        ) -> std::result::Result<Option<String>, ShellResolutionError> {
            Ok((executable == "/bin/sh").then(|| "/bin/sh".to_owned()))
        }
    }

    #[async_trait]
    impl TerminalHostRuntime for FakeRuntime {
        fn working_directory(&self, _session: &SessionId) -> String {
            self.cwd.clone()
        }

        async fn ensure_working_directory(
            &self,
            _session: &SessionId,
            _cancellation: &CancelToken,
        ) -> std::result::Result<String, String> {
            Ok(self.cwd.clone())
        }

        async fn spawn_terminal(
            &self,
            spec: TerminalSpawnSpec,
            _cancellation: &CancelToken,
        ) -> std::result::Result<Arc<dyn BrowserTerminalProcess>, String> {
            self.spawned.lock().await.push(spec);
            Err("the test runtime does not allocate a PTY".to_owned())
        }

        async fn confine(
            &self,
            argv: Vec<String>,
            _policy: SandboxExecutionPolicy,
            _cancellation: &CancelToken,
        ) -> std::result::Result<Option<Vec<String>>, String> {
            Ok(Some(argv))
        }

        async fn remove_file(
            &self,
            _path: &str,
            _grace_ms: u64,
        ) -> std::result::Result<(), String> {
            Ok(())
        }
    }

    async fn mounted(runtime: Arc<FakeRuntime>) -> (Runtime, Arc<TerminalControllerService>) {
        let mut running = Runtime::new();
        running
            .mount(&TerminalControllerPlugin::new(
                TerminalControllerConfig::default(),
                runtime,
            ))
            .await
            .unwrap();
        let service = running
            .get::<TerminalControllerService>(SERVICE_KEY)
            .expect("terminalController service");
        (running, service)
    }

    #[tokio::test]
    async fn the_plugin_publishes_the_controller_service() {
        let (running, service) = mounted(FakeRuntime::new()).await;
        let environment = service
            .environment(&"s-1".to_owned(), &CancelToken::new())
            .unwrap();
        assert_eq!(environment.cwd, "/workspace");
        assert_eq!(environment.max_cols, 500);
        assert_eq!(environment.max_rows, 200);
        assert_eq!(environment.scrollback, 1_000);
        assert_eq!(environment.max_input_bytes, 64 * 1024);
        assert_eq!(environment.max_buffered_bytes, 2 * 1024 * 1024);
        drop(running);
    }

    #[tokio::test]
    async fn disposal_aborts_the_lifetime_and_refuses_further_terminals() {
        let (running, service) = mounted(FakeRuntime::new()).await;
        running.shutdown().await;
        let error = service
            .create(
                &"s-1".to_owned(),
                crate::units::u004b::types::TerminalCreateRequest {
                    shell_path: None,
                    id: "terminal-1".into(),
                    cols: 80,
                    rows: 24,
                },
                &CancelToken::new(),
            )
            .await
            .err()
            .expect("the disposed controller refuses new terminals");
        assert!(
            matches!(
                error,
                crate::units::u004b::controller::TerminalControllerError::Cancelled(_)
            ),
            "{error}"
        );
    }

    #[tokio::test]
    async fn the_execution_environment_port_serves_shell_discovery() {
        let (running, service) = mounted(FakeRuntime::new()).await;
        let shells = service.shells(&CancelToken::new()).await.unwrap();
        assert_eq!(shells.len(), 1);
        assert_eq!(shells[0].path, "/bin/sh");
        running.shutdown().await;
    }

    #[test]
    fn config_defaults_match_the_oracle_schema() {
        let config = config_from_value(&Value::Null).unwrap();
        let defaults = TerminalControllerConfig::default();
        assert_eq!(config, defaults);
        assert_eq!(config.max_terminals, 8);
        assert_eq!(config.max_agent_terminals, 4);
        assert_eq!(config.max_cols, 500);
        assert_eq!(config.max_rows, 200);
        assert_eq!(config.scrollback, 1_000);
        assert_eq!(config.max_buffered_bytes, 2 * 1024 * 1024);
        assert_eq!(config.max_input_bytes, 64 * 1024);
        assert_eq!(config.dispose_grace_ms, 1_000);
        assert_eq!(config.unattended_timeout_ms, 7_200_000);
        assert_eq!(config.activity_poll_interval_ms, 30_000);
        assert_eq!(config.cleanup_retry_ms, 60_000);
        assert_eq!(
            config.shell_candidates,
            ["zsh", "bash", "fish", "pwsh", "powershell", "cmd"]
        );
    }

    #[test]
    fn config_reads_the_shell_profile() {
        let config = config_from_value(&json!({
            "shell": {"path": "/bin/zsh", "name": "zsh", "args": ["-l"]},
            "shellCandidates": ["zsh"],
            "maxCols": 120,
            "scrollback": 0,
        }))
        .unwrap();
        let shell = config.shell.expect("shell profile");
        assert_eq!(shell.path, "/bin/zsh");
        assert_eq!(shell.name, "zsh");
        assert_eq!(shell.args, ["-l"]);
        assert_eq!(config.shell_candidates, ["zsh"]);
        assert_eq!(config.max_cols, 120);
        assert_eq!(config.scrollback, 0);
        // An explicit null shell selects the environment default.
        assert!(
            config_from_value(&json!({"shell": null}))
                .unwrap()
                .shell
                .is_none()
        );
    }

    #[test]
    fn config_refuses_values_the_schema_rejects() {
        let cases = [
            (
                json!({"maxTerminals": 0u64}),
                "maxTerminals must be an integer between 1 and 9007199254740991",
            ),
            (
                json!({"maxCols": 1u64}),
                "maxCols must be an integer between 2 and 9007199254740991",
            ),
            (
                json!({"maxBufferedBytes": 1023u64}),
                "maxBufferedBytes must be an integer between 1024 and 9007199254740991",
            ),
            (
                json!({"unattendedTimeoutMs": -1i64}),
                "unattendedTimeoutMs must be an integer between 0 and 9007199254740991",
            ),
            (
                json!({"activityPollIntervalMs": 0u64}),
                "activityPollIntervalMs must be an integer between 1 and 9007199254740991",
            ),
            (
                json!({"cleanupRetryMs": 1.5f64}),
                "cleanupRetryMs must be an integer between 1 and 9007199254740991",
            ),
            (
                json!({"shell": {"path": "", "name": "sh"}}),
                "shell.path must be a non-empty string",
            ),
            (
                json!({"shell": {"path": "/bin/sh"}}),
                "shell.name must be a non-empty string",
            ),
            (
                json!({"shell": {"path": "/bin/sh", "name": "sh", "args": [1]}}),
                "shell.args must be strings",
            ),
            (
                json!({"shellCandidates": [""]}),
                "shellCandidates must be non-empty strings",
            ),
            (
                json!({"shellCandidates": "zsh"}),
                "shellCandidates must be an array of non-empty strings",
            ),
        ];
        for (document, message) in cases {
            let error = config_from_value(&document).unwrap_err();
            assert_eq!(error, message, "{document}");
        }
    }

    #[tokio::test]
    async fn a_launch_reaches_the_execution_environment_port() {
        let runtime = FakeRuntime::new();
        let (running, service) = mounted(Arc::clone(&runtime)).await;
        // The spawn port refuses, so the controller reports an allocation failure
        // after preparing the launch; the recorded spec proves the seam was used.
        let error = service
            .create(
                &"s-1".to_owned(),
                crate::units::u004b::types::TerminalCreateRequest {
                    shell_path: Some("/bin/sh".into()),
                    id: "terminal-1".into(),
                    cols: 80,
                    rows: 24,
                },
                &CancelToken::new(),
            )
            .await
            .err()
            .expect("the test runtime refuses to spawn");
        assert!(
            error.to_string().contains("does not allocate a PTY"),
            "{error}"
        );
        let spawned = runtime.spawned.lock().await;
        assert_eq!(spawned.len(), 1);
        // A discovered shell runs interactively, as the oracle launches it.
        assert_eq!(spawned[0].argv, ["/bin/sh", "-i"]);
        assert_eq!(spawned[0].cwd, "/workspace");
        assert_eq!(spawned[0].cols, 80);
        assert_eq!(spawned[0].rows, 24);
        assert_eq!(spawned[0].terminal_type, "xterm-256color");
        assert_eq!(
            spawned[0].env.get("DSH_SESSION_ID").map(String::as_str),
            Some("s-1")
        );
        assert_eq!(spawned[0].grace_ms, 1_000);
        let _ = BTreeMap::<u8, u8>::new();
        drop(spawned);
        running.shutdown().await;
    }
}
