//! The `tool-worktree` plugin: `enter_worktree` and `exit_worktree`.
//!
//! Port of `packages/experimental/tool-worktree/src/index.ts` `apply()`: register
//! both tools against `ctx.tools`, resolving `ctx.worktrees` for the bodies.
//!
//! The worktree runtime is a separate optional row
//! (`@deepseek-ai/dsh-experimental-worktree`, `dsh-experimental-worktree`), so
//! this crate owns only the tool half. The composition provides the runtime as a
//! [`WorktreesService`]; without it the row fails to apply, exactly as Cordis
//! refuses to apply a plugin whose `inject` entry is missing.

use std::any::Any;
use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::contracts::{
    ContentBlock, HarnessError, ToolDefinition, ToolRunContext, ToolSignal,
};
use dsh_core_tools::units::u022b::presentation::ToolCallView;
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Map, Value};

use crate::units::u068c as worktree;

/// Cordis plugin identity (`export const name`).
pub const NAME: &str = worktree::PLUGIN_NAME;

/// Services the row requires (`export const inject`), in source order.
pub const INJECT: [&str; 2] = worktree::INJECT;

/// Service key of the tool registry the row injects.
pub const TOOLS_SERVICE_KEY: &str = "tools";

/// Service key of the worktree runtime the row injects.
pub const WORKTREES_SERVICE_KEY: &str = "worktrees";

/// The worktree runtime as the composition provides it.
///
/// The runtime crate owns Git, directory creation, and Session directory
/// movement; the tool half only needs the three operations. Wrapping the trait
/// object in a concrete type keeps it resolvable through the typed service map.
#[derive(Clone)]
pub struct WorktreesService(pub Arc<dyn worktree::WorktreeService>);

/// Adapts the tool call's cancellation to the runtime's narrow signal.
struct CallSignal(ToolSignal);

impl worktree::CancellationSignal for CallSignal {
    fn is_aborted(&self) -> bool {
        self.0.aborted()
    }
}

fn failure(error: worktree::WorktreeToolError) -> HarnessError {
    let identity = error.identity();
    HarnessError {
        message: error.message(),
        code: identity.as_ref().map(|identity| identity.code.clone()),
        name: identity.map(|identity| identity.name),
        reason: None,
    }
}

/// `JSON.stringify(value)`: the model-visible text of both tools.
fn render_json(value: &Value) -> Result<Vec<ContentBlock>, HarnessError> {
    let text = dsh_prelude::serde_json::to_string(value).map_err(|error| HarnessError {
        message: error.to_string(),
        code: None,
        name: Some("Error".into()),
        reason: None,
    })?;
    Ok(vec![ContentBlock::Text {
        text,
        extra: Map::new(),
    }])
}

/// Project one unit tool onto the native registry definition.
fn define(tool: worktree::WorktreeTool) -> ToolDefinition {
    let metadata = tool.metadata();
    let parameters = metadata
        .parameters
        .as_object()
        .cloned()
        .expect("compiled parameter schema is an object");
    let tool = Arc::new(tool);
    let execute = Arc::clone(&tool);
    let present_call = Arc::clone(&tool);
    ToolDefinition {
        name: metadata.name.to_owned(),
        description: metadata.description.to_owned(),
        parameters,
        defer_loading: None,
        timeout_ms: None,
        output: dsh_core_tools::units::u022b::contracts::ToolOutputDefinition {
            schema: metadata.output_schema,
            render: Arc::new(|_args, value| render_json(value)),
            presentation_meta: None,
        },
        execute: Arc::new(move |args: Value, exec: ToolRunContext| {
            let tool = Arc::clone(&execute);
            Box::pin(async move {
                let signal = exec.signal();
                let cell = CallSignal(signal);
                let agent: Option<worktree::AgentRef<'_>> =
                    exec.agent.as_ref().map(|agent| agent.as_ref() as &(dyn Any + Send + Sync));
                let context = worktree::ToolExecutionContext {
                    agent,
                    signal: Some(&cell),
                };
                tool.execute_json(&args, &context).await.map_err(failure)
            })
        }),
        project_content: None,
        finalize_content: None,
        is_concurrency_safe: None,
        present_call: Some(Arc::new(move |args: &Value| {
            present_call.present_call(args).and_then(replay_view)
        })),
        present_result: None,
    }
}

/// Replay-safe presentation: the unit emits the exact `defineTool` card object.
fn replay_view(value: Value) -> Option<ToolCallView> {
    dsh_prelude::serde_json::from_value(value).ok()
}

/// The row's plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct ToolWorktreePlugin;

#[async_trait]
impl Plugin for ToolWorktreePlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let tools = ctx
            .get::<ToolRegistry>(TOOLS_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{NAME}: missing required service {TOOLS_SERVICE_KEY}"))?;
        let runtime = ctx
            .get::<WorktreesService>(WORKTREES_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{NAME}: missing required service {WORKTREES_SERVICE_KEY}"))?;
        let mut registrar = RegistryRegistrar { registry: tools };
        let handles = worktree::apply(&mut registrar, runtime.0.clone());
        for definition in handles {
            let registration = Arc::new(std::sync::Mutex::new(definition));
            ctx.effect(move || async move {
                if let Ok(mut registration) = registration.lock() {
                    registration.dispose();
                }
            })?;
        }
        Ok(())
    }
}

/// [`worktree::ToolRegistrar`] over the native tool registry.
struct RegistryRegistrar {
    registry: Arc<ToolRegistry>,
}

impl worktree::ToolRegistrar for RegistryRegistrar {
    type Handle = dsh_core_tools::units::u022a::ToolRegistration;

    fn register(&mut self, tool: worktree::WorktreeTool) -> Self::Handle {
        self.registry
            .register(Arc::new(define(tool)))
            .expect("worktree tool registration")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::units::u068c::{
        CreatedWorktree, EnterWorktreeRequest, EnteredWorktree, ExitedWorktree, RuntimeFailure,
        SignalRef, ToolCreateWorktreeRequest, WorktreeService,
    };
    use dsh_core_tools::units::u022b::contracts::{ToolExecutionInput, ToolExecutionResult};
    use dsh_prelude::serde_json::json;

    /// Offline worktree runtime: records requests, never touches Git.
    #[derive(Default)]
    struct FakeRuntime {
        created: std::sync::Mutex<Vec<ToolCreateWorktreeRequest>>,
        entered: std::sync::Mutex<Vec<String>>,
        exited: std::sync::Mutex<usize>,
        missing: bool,
    }

    #[async_trait]
    impl WorktreeService for FakeRuntime {
        async fn enter(
            &self,
            _agent: worktree::AgentRef<'_>,
            request: &EnterWorktreeRequest,
            _signal: Option<SignalRef<'_>>,
        ) -> std::result::Result<EnteredWorktree, RuntimeFailure> {
            if self.missing {
                return Err(RuntimeFailure::worktree(
                    worktree::WorktreeErrorCode::NotFound,
                    format!("no worktree named {}", request.name),
                ));
            }
            self.entered
                .lock()
                .expect("entered")
                .push(request.name.clone());
            Ok(EnteredWorktree {
                path: format!("/repo/.worktrees/{}", request.name),
                branch: Some(request.name.clone()),
                repository_root: "/repo".into(),
            })
        }

        async fn create(
            &self,
            _agent: worktree::AgentRef<'_>,
            request: &ToolCreateWorktreeRequest,
            _signal: Option<SignalRef<'_>>,
        ) -> std::result::Result<CreatedWorktree, RuntimeFailure> {
            self.created
                .lock()
                .expect("created")
                .push(request.clone());
            Ok(CreatedWorktree {
                path: "/repo/.worktrees/created".into(),
                branch: "created".into(),
                base_commit: "abc123".into(),
                repository_root: "/repo".into(),
            })
        }

        async fn exit(
            &self,
            _agent: worktree::AgentRef<'_>,
            _signal: Option<SignalRef<'_>>,
        ) -> std::result::Result<ExitedWorktree, RuntimeFailure> {
            *self.exited.lock().expect("exited") += 1;
            Ok(ExitedWorktree::Entered(EnteredWorktree {
                path: "/repo".into(),
                branch: Some("main".into()),
                repository_root: "/repo".into(),
            }))
        }
    }

    struct Services {
        tools: Arc<ToolRegistry>,
        runtime: Arc<dyn WorktreeService>,
        provide_runtime: bool,
    }

    #[async_trait]
    impl Plugin for Services {
        fn name(&self) -> &'static str {
            "tool-worktree-services"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(TOOLS_SERVICE_KEY, Arc::clone(&self.tools))?;
            if self.provide_runtime {
                ctx.provide(
                    WORKTREES_SERVICE_KEY,
                    Arc::new(WorktreesService(Arc::clone(&self.runtime))),
                )?;
            }
            Ok(())
        }
    }

    struct Harness {
        runtime: dsh_cordis::Runtime,
        tools: Arc<ToolRegistry>,
    }

    async fn mounted(runtime: Arc<dyn WorktreeService>) -> Harness {
        let tools = Arc::new(ToolRegistry::new());
        let mut cordis = dsh_cordis::Runtime::new();
        cordis
            .mount(&Services {
                tools: Arc::clone(&tools),
                runtime,
                provide_runtime: true,
            })
            .await
            .unwrap();
        cordis.mount(&ToolWorktreePlugin).await.unwrap();
        Harness {
            runtime: cordis,
            tools,
        }
    }

    async fn call(harness: &Harness, name: &str, arguments: Value) -> ToolExecutionResult {
        harness
            .tools
            .execute_input(ToolExecutionInput::root(
                "call-1",
                name,
                arguments,
                ToolSignal::new(),
            ))
            .await
    }

    #[test]
    fn the_row_metadata_matches_the_source_exports() {
        assert_eq!(NAME, "tool-worktree");
        assert_eq!(INJECT, ["tools", "worktrees"]);
    }

    #[tokio::test]
    async fn apply_registers_both_tools_with_their_compiled_schemas() {
        let harness = mounted(Arc::new(FakeRuntime::default())).await;
        let enter = harness.tools.get("enter_worktree", None).expect("enter");
        let exit = harness.tools.get("exit_worktree", None).expect("exit");
        assert_eq!(enter.description, worktree::ENTER_WORKTREE_DESCRIPTION);
        assert_eq!(exit.description, worktree::EXIT_WORKTREE_DESCRIPTION);
        assert_eq!(
            enter.parameters,
            worktree::enter_parameters_schema()
                .as_object()
                .cloned()
                .unwrap()
        );
        assert_eq!(
            exit.parameters,
            worktree::exit_parameters_schema()
                .as_object()
                .cloned()
                .unwrap()
        );
        assert_eq!(
            enter.output.schema,
            worktree::enter_worktree_metadata().output_schema
        );
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_missing_worktrees_runtime_fails_loudly() {
        let tools = Arc::new(ToolRegistry::new());
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&Services {
                tools,
                runtime: Arc::new(FakeRuntime::default()),
                provide_runtime: false,
            })
            .await
            .unwrap();
        let error = runtime.mount(&ToolWorktreePlugin).await.unwrap_err();
        assert!(
            format!("{error:#}")
                .contains("tool-worktree: missing required service worktrees"),
            "{error:#}"
        );
    }

    #[tokio::test]
    async fn a_missing_tool_registry_fails_loudly() {
        let error = dsh_cordis::Runtime::new()
            .mount(&ToolWorktreePlugin)
            .await
            .unwrap_err();
        assert!(
            format!("{error:#}").contains("tool-worktree: missing required service tools"),
            "{error:#}"
        );
    }

    #[tokio::test]
    async fn an_agentless_call_reports_the_source_context_error() {
        let harness = mounted(Arc::new(FakeRuntime::default())).await;
        for (name, message) in [
            ("enter_worktree", worktree::ENTER_CONTEXT_UNAVAILABLE_MESSAGE),
            ("exit_worktree", worktree::EXIT_CONTEXT_UNAVAILABLE_MESSAGE),
        ] {
            let result = call(&harness, name, json!({})).await;
            let error = result.error.expect("agent-less calls fail");
            assert_eq!(error.message, message, "{name}");
            let info = error.info.expect("coded failure");
            assert_eq!(info.name, worktree::TOOL_CONTEXT_UNAVAILABLE_NAME);
            assert_eq!(info.code, worktree::TOOL_CONTEXT_UNAVAILABLE_CODE);
        }
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn agent_less_calls_never_reach_the_runtime() {
        let runtime = Arc::new(FakeRuntime::default());
        let harness = mounted(Arc::clone(&runtime) as Arc<dyn WorktreeService>).await;
        let _ = call(&harness, "enter_worktree", json!({"name": "x"})).await;
        let _ = call(&harness, "exit_worktree", json!({})).await;
        assert!(runtime.created.lock().expect("created").is_empty());
        assert!(runtime.entered.lock().expect("entered").is_empty());
        assert_eq!(*runtime.exited.lock().expect("exited"), 0);
        harness.runtime.shutdown().await;
    }

    /// One live Agent over an in-memory session; no worker, no model.
    fn test_agent() -> Arc<dsh_core_agent::Agent> {
        use dsh_core::session_header::SessionHeader;
        use dsh_core_agent::units::u031b::AgentOptions;
        use dsh_core_session::units::u023a::LiveSession;
        let header =
            SessionHeader::new(dsh_core::ids::SessionId::from("tool-worktree"), 1_700_000_000_000);
        let session = LiveSession::new(header, Vec::new()).expect("in-memory session");
        dsh_core_agent::Agent::compose(session, AgentOptions::default()).expect("agent composes")
    }

    async fn call_as_agent(
        harness: &Harness,
        name: &str,
        arguments: Value,
    ) -> ToolExecutionResult {
        let mut input = ToolExecutionInput::root("call-1", name, arguments, ToolSignal::new());
        input.agent = Some(test_agent());
        harness.tools.execute_input(input).await
    }

    #[tokio::test]
    async fn an_existing_worktree_is_entered_without_creation() {
        let runtime = Arc::new(FakeRuntime::default());
        let harness = mounted(Arc::clone(&runtime) as Arc<dyn WorktreeService>).await;
        let result = call_as_agent(&harness, "enter_worktree", json!({"name": "x"})).await;
        assert!(
            result.error.is_none(),
            "entering an existing worktree succeeds: {:?}",
            result.error
        );
        assert_eq!(
            result.value.unwrap(),
            json!({
                "path": "/repo/.worktrees/x",
                "branch": "x",
                "repositoryRoot": "/repo",
                "created": false,
            })
        );
        assert_eq!(
            runtime.entered.lock().expect("entered").as_slice(),
            ["x".to_owned()]
        );
        assert!(runtime.created.lock().expect("created").is_empty());
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_missing_worktree_falls_back_to_local_creation() {
        let runtime = Arc::new(FakeRuntime {
            missing: true,
            ..FakeRuntime::default()
        });
        let harness = mounted(Arc::clone(&runtime) as Arc<dyn WorktreeService>).await;
        let result = call_as_agent(&harness, "enter_worktree", json!({"name": "x"})).await;
        assert!(result.error.is_none(), "{:?}", result.error);
        assert_eq!(
            result.value.unwrap(),
            json!({
                "path": "/repo/.worktrees/created",
                "branch": "created",
                "baseCommit": "abc123",
                "repositoryRoot": "/repo",
                "created": true,
            })
        );
        let created = runtime.created.lock().expect("created");
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].name.as_deref(), Some("x"));
        assert_eq!(created[0].from, None, "the tool never forwards `from` on entry");
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn exit_reports_the_worktree_the_session_left() {
        let runtime = Arc::new(FakeRuntime::default());
        let harness = mounted(Arc::clone(&runtime) as Arc<dyn WorktreeService>).await;
        let result = call_as_agent(&harness, "exit_worktree", json!({})).await;
        assert!(result.error.is_none(), "{:?}", result.error);
        assert_eq!(
            result.value.unwrap(),
            json!({"path": "/repo", "branch": "main", "repositoryRoot": "/repo"})
        );
        assert_eq!(*runtime.exited.lock().expect("exited"), 1);
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn rendering_is_compact_json_in_schema_field_order() {
        let harness = mounted(Arc::new(FakeRuntime::default())).await;
        let enter = harness.tools.get("enter_worktree", None).expect("enter");
        let value = json!({
            "path": "/repo/.worktrees/x",
            "branch": "x",
            "baseCommit": "abc123",
            "repositoryRoot": "/repo",
            "created": true,
        });
        let blocks = (enter.output.render)(&json!({}), &value).unwrap();
        match &blocks[0] {
            ContentBlock::Text { text, .. } => {
                assert_eq!(
                    text,
                    r#"{"path":"/repo/.worktrees/x","branch":"x","baseCommit":"abc123","repositoryRoot":"/repo","created":true}"#
                );
            }
            other => panic!("expected one text block, got {other:?}"),
        }
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn invalid_arguments_report_the_source_diagnostics() {
        let harness = mounted(Arc::new(FakeRuntime::default())).await;
        let result = call(&harness, "enter_worktree", json!({"name": 7})).await;
        let error = result.error.expect("a non-string name fails");
        let info = error.info.expect("coded failure");
        assert_eq!(info.code, worktree::TOOL_ARGS_ERROR_CODE);
        assert_eq!(info.name, worktree::TOOL_ARGS_ERROR_NAME);
        harness.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn presentation_cards_are_replay_safe() {
        let harness = mounted(Arc::new(FakeRuntime::default())).await;
        let enter = harness.tools.get("enter_worktree", None).expect("enter");
        let view = (enter.present_call.as_ref().unwrap())(&json!({"name": "x"}))
            .expect("generic card");
        let value = dsh_prelude::serde_json::to_value(&view).unwrap();
        assert_eq!(value["card"], "generic");
        assert_eq!(value["title"], "enter_worktree");
        assert_eq!(value["rawInput"], json!({"name": "x"}));
        harness.runtime.shutdown().await;
    }
}
