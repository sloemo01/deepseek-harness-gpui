//! The `working-directory` plugin: the Session directory owner and its context.
//!
//! Port of `packages/session/working-directory/src/index.ts`. `apply` mounts
//! one `WorkingDirectoryService` under `workingDirectory` and registers the
//! required `working-directory:current` runtime context, exactly as the
//! oracle's Service class does in its constructor and `[Service.init]`.
//!
//! The `workingDirectory` projection (state version 3) is registered by the
//! host's projection runtime from this crate's own fold, so the service reads
//! the committed directory from the Session log and never registers a second
//! copy of the same key.

use std::sync::Arc;

use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_core::ids::SessionId;
use dsh_core_agent::LiveAgentRegistry;
use dsh_core_system_prompt::units::u042a::{ContributionText, PromptContext, SystemPrompt};
use dsh_prelude::anyhow::{self, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};

use crate::units::u030c::{
    HostFsFacade, LiveWorkingDirectoryAgent, WORKING_DIRECTORY_CONTEXT_NAME,
    WorkingDirectoryConfig, WorkingDirectoryService,
};

/// Cordis plugin identity.
pub const NAME: &str = "working-directory";

/// Services the mounted row consumes or contributes to.
pub const INJECT: [&str; 3] = ["fs", "sessionProjections", "systemPrompt"];

/// Owner-table key for the centrally allocated context placement.
pub const ORDER_KEY: &str = "WORKING_DIRECTORY";

/// Parse one composed row's config: `defaultDirectory` is an optional string
/// whose absoluteness the service validates before it accepts any Session.
///
/// # Errors
/// Fails on a non-object config or a non-string `defaultDirectory`.
pub fn parse_config(config: Value) -> anyhow::Result<WorkingDirectoryConfig> {
    let config = if config.is_null() {
        Value::Object(Default::default())
    } else {
        config
    };
    let object = config
        .as_object()
        .ok_or_else(|| anyhow!("expected object but got {}", js_display(&config)))?;
    let default_directory = match object.get("defaultDirectory") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.clone()),
        Some(value) => {
            return Err(anyhow!(
                "$.defaultDirectory expected string but got {}",
                js_display(value)
            ));
        }
    };
    Ok(WorkingDirectoryConfig { default_directory })
}

fn js_display(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        Value::Array(_) => "[array]".to_owned(),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// The row's plugin: one service instance per composed row.
pub struct WorkingDirectoryPlugin {
    config: WorkingDirectoryConfig,
}

impl WorkingDirectoryPlugin {
    /// Build from already parsed configuration.
    pub fn new(config: WorkingDirectoryConfig) -> Self {
        Self { config }
    }

    /// Build from one composed row's config value.
    ///
    /// # Errors
    /// See [`parse_config`].
    pub fn parse(config: Value) -> anyhow::Result<Self> {
        Ok(Self::new(parse_config(config)?))
    }
}

#[async_trait]
impl Plugin for WorkingDirectoryPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        let prompt = ctx
            .get::<SystemPrompt>("systemPrompt")
            .ok_or_else(|| anyhow!("{NAME}: missing required service systemPrompt"))?;
        let order = prompt
            .get_context_order(ORDER_KEY)
            .ok_or_else(|| anyhow!("unknown prompt context order key \"{ORDER_KEY}\""))?;
        let service = WorkingDirectoryService::new(
            Arc::new(HostFsFacade),
            self.config.clone(),
            launch_directory,
            None,
        )
        .map_err(|error| anyhow!(error.to_string()))?;
        ctx.provide("workingDirectory", Arc::clone(&service))?;

        // The oracle's text provider reads the assembling Agent's Session; the
        // native assembly carries the scope the Agent owns instead.
        let services: WeakServices = ctx.weak_services();
        let context_service = Arc::clone(&service);
        prompt
            .context(
                ctx,
                None,
                PromptContext {
                    name: WORKING_DIRECTORY_CONTEXT_NAME.to_owned(),
                    order,
                    text: ContributionText::Dynamic(Arc::new(move |assembly| {
                        let Some(scope) = assembly.scope else {
                            return Ok(String::new());
                        };
                        let Some(agents) = services.get::<LiveAgentRegistry>("agents") else {
                            return Ok(String::new());
                        };
                        let Some(agent) = agents.get_by_scope(scope) else {
                            return Ok(String::new());
                        };
                        let session = LiveWorkingDirectoryAgent::new(agent)
                            .into_facade()
                            .session();
                        Ok(context_service.context_text(&session))
                    })),
                    interpolate: Some(false),
                    required: Some(true),
                },
            )
            .map_err(|error| anyhow!("{error}"))?;

        ctx.effect(move || async move {
            service.dispose().await;
        })?;
        Ok(())
    }
}

/// Answers the plugin worker's `ensure` and `set`, for any live agent and at
/// any time, like the service methods they project. The row can start before
/// the worker bridge, so both services are looked up at each call.
pub struct WorkingDirectoryWorkerHandler(pub WeakServices);

#[async_trait]
impl JsHostServiceHandler for WorkingDirectoryWorkerHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method @ ("ensure" | "set")) = service.strip_prefix("workingDirectory/") else {
            return Ok(None);
        };
        let directories = self
            .0
            .get::<WorkingDirectoryService>("workingDirectory")
            .ok_or("working-directory service disposed")?;
        let agent = params["agentId"]
            .as_str()
            .and_then(|id| self.0.get::<LiveAgentRegistry>("agents")?.get(&SessionId::from(id)))
            .filter(|agent| {
                params["scopeKey"].as_str().is_none_or(|scope| scope == agent.scope_key().id().to_string())
            })
            .ok_or("the agent is no longer live")?;
        let agent = LiveWorkingDirectoryAgent::new(agent).into_facade();
        let directory = match method {
            "ensure" => directories.ensure(agent, None).await,
            _ => {
                let path = params["path"].as_str().ok_or("workingDirectory.set requires a string path")?;
                directories.set(agent, path, None).await
            }
        };
        directory.map(|path| Some(Value::String(path))).map_err(|error| {
            if error.code.is_empty() {
                return error.message;
            }
            json!({"code": error.code, "message": error.message}).to_string()
        })
    }
}

static LAUNCH_DIRECTORY: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Name the folder of a Session without one. The original's desktop backend
/// runs in the folder of its profile; this process also is the app's window and
/// keeps the folder it was started in, `/` from the Finder.
pub fn set_launch_directory(directory: &std::path::Path) {
    if directory.is_absolute() {
        let _ = LAUNCH_DIRECTORY.set(directory.to_path_buf());
    }
}

/// The original's `process.cwd()`: the folder of a Session without one.
pub fn launch_directory() -> String {
    LAUNCH_DIRECTORY
        .get()
        .cloned()
        .or_else(|| std::env::current_dir().ok())
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec, NodeJsBridge};
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::ids::SessionId as CoreSessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_scope::units::u041a::ScopeKey;
    use dsh_core_session::units::u023a::LiveSession;

    struct PromptProvider(Arc<SystemPrompt>);

    #[async_trait]
    impl Plugin for PromptProvider {
        fn name(&self) -> &'static str {
            "systemPrompt"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("systemPrompt", Arc::clone(&self.0))?;
            Ok(())
        }
    }

    struct AgentsProvider(LiveAgentRegistry);

    #[async_trait]
    impl Plugin for AgentsProvider {
        fn name(&self) -> &'static str {
            "agents"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("agents", Arc::new(self.0.clone()))?;
            Ok(())
        }
    }

    fn header(cwd: Option<&str>) -> SessionHeader {
        SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: CoreSessionId::from("working-directory-session"),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: cwd.map(str::to_owned),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        }
    }

    #[tokio::test]
    async fn mounts_the_service_and_registers_the_required_context() {
        let prompt = Arc::new(SystemPrompt::new());
        let agents = LiveAgentRegistry::new();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&PromptProvider(Arc::clone(&prompt)))
            .await
            .unwrap();
        runtime
            .mount(&AgentsProvider(agents.clone()))
            .await
            .unwrap();
        runtime
            .mount(&WorkingDirectoryPlugin::parse(json!({"defaultDirectory": "/tmp"})).unwrap())
            .await
            .unwrap();

        let service = runtime
            .get::<WorkingDirectoryService>("workingDirectory")
            .expect("workingDirectory is provided");
        assert_eq!(service.default_directory(), "/tmp");
        let assembly = prompt.assemble(None).unwrap();
        assert_eq!(assembly.contexts.len(), 1);
        assert_eq!(assembly.contexts[0].name, WORKING_DIRECTORY_CONTEXT_NAME);
        assert!(prompt.get_context_order(ORDER_KEY).is_some());
        assert_eq!(assembly.contexts[0].interpolate, Some(false));
        // Unscoped assembly has no Agent, so the oracle's provider yields ''.
        assert_eq!(assembly.contexts[0].text, "");

        runtime.shutdown().await;
        assert!(prompt.assemble(None).unwrap().contexts.is_empty());
    }

    #[tokio::test]
    async fn scoped_assembly_reports_the_agents_committed_directory() {
        let prompt = Arc::new(SystemPrompt::new());
        let agents = LiveAgentRegistry::new();
        let scope = ScopeKey::from_routing_id(7);
        let agent = agents
            .activate_with_scope(
                LiveSession::new(header(Some("/tmp")), vec![]).unwrap(),
                AgentOptions::default(),
                scope,
            )
            .unwrap();
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&PromptProvider(Arc::clone(&prompt)))
            .await
            .unwrap();
        runtime
            .mount(&AgentsProvider(agents.clone()))
            .await
            .unwrap();
        runtime
            .mount(&WorkingDirectoryPlugin::parse(json!({})).unwrap())
            .await
            .unwrap();
        let assembly = prompt.assemble(Some(scope)).unwrap();
        assert_eq!(
            assembly.contexts[0].text,
            "Current working directory: \"/tmp\"."
        );
        assert!(agent.session().header().cwd.is_some());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_relative_default_directory_fails_the_load() {
        let prompt = Arc::new(SystemPrompt::new());
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&PromptProvider(Arc::clone(&prompt)))
            .await
            .unwrap();
        let error = runtime
            .mount(
                &WorkingDirectoryPlugin::parse(json!({"defaultDirectory": "relative/dir"}))
                    .unwrap(),
            )
            .await
            .err()
            .expect("relative default");
        assert!(
            format!("{error:#}").contains("working-directory: defaultDirectory must be absolute"),
            "{error:#}"
        );
        assert!(prompt.assemble(None).unwrap().contexts.is_empty());
    }

    #[test]
    fn config_parses_the_deployment_default() {
        assert_eq!(parse_config(json!({})).unwrap().default_directory, None);
        assert_eq!(parse_config(Value::Null).unwrap().default_directory, None);
        assert_eq!(
            parse_config(json!({"defaultDirectory": "/work"}))
                .unwrap()
                .default_directory
                .as_deref(),
            Some("/work")
        );
        assert_eq!(
            parse_config(json!({"defaultDirectory": 1}))
                .err()
                .unwrap()
                .to_string(),
            "$.defaultDirectory expected string but got 1"
        );
        assert_eq!(INJECT, ["fs", "sessionProjections", "systemPrompt"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_plugin_reads_and_moves_the_directory_outside_a_tool_call() {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("dsh-working-directory-worker-{}", std::process::id()));
        std::fs::create_dir_all(root.join("next")).unwrap();
        let agents = LiveAgentRegistry::new();
        let agent = agents
            .activate(LiveSession::new(header(root.to_str()), vec![]).unwrap(), AgentOptions::default())
            .unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        let mut runtime = dsh_cordis::Runtime::new();
        bridge.add_host_service_handler(Arc::new(WorkingDirectoryWorkerHandler(runtime.weak_services())));
        runtime.mount(&PromptProvider(Arc::new(SystemPrompt::new()))).await.unwrap();
        runtime.mount(&AgentsProvider(agents)).await.unwrap();
        runtime.mount(&WorkingDirectoryPlugin::parse(json!({})).unwrap()).await.unwrap();

        std::fs::write(
            root.join("mover.mjs"),
            r#"
import assert from 'node:assert/strict';
export const inject = ['workingDirectory'];
export async function apply(ctx) {
  const agent = { id: 'working-directory-session' };
  const root = await ctx.workingDirectory.ensure(agent);
  assert.equal(root, import.meta.dirname);
  assert.equal(await ctx.workingDirectory.set(agent, 'next'), `${root}/next`);
  assert.equal(await ctx.workingDirectory.ensure(agent), `${root}/next`);
  await assert.rejects(ctx.workingDirectory.set(agent, 'missing'), { code: 'WORKING_DIRECTORY_NOT_FOUND' });
  await assert.rejects(ctx.workingDirectory.ensure({ id: 'gone' }), /no longer live/);
  await assert.rejects(ctx.workingDirectory.ensure(agent, AbortSignal.abort()), { name: 'AbortError' });
  // The log's last move wins over the fact of an earlier tool call.
  const session = { workingDirectory: '/old', header: { cwd: '/first' }, events: [] };
  assert.equal(ctx.workingDirectory.get(session), '/old');
  session.events.push({ type: 'workspace-root/change', data: { cwd: '/moved' } });
  assert.equal(ctx.workingDirectory.get(session), '/moved');
}
"#,
        )
        .unwrap();
        let mut scope = EvalScope::new().with_cwd(&root).with_dsh_home(&root);
        scope.service_names.push("workingDirectory".into());
        bridge
            .activate_plugin(&JsPluginSpec::new("mover", root.join("mover.mjs").to_string_lossy()), &scope)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        let moved = LiveWorkingDirectoryAgent::new(agent).into_facade().session();
        let service = runtime.get::<WorkingDirectoryService>("workingDirectory").unwrap();
        assert_eq!(service.get(&moved), root.join("next").to_string_lossy());
        bridge.shutdown().await.unwrap();
        runtime.shutdown().await;
        std::fs::remove_dir_all(root).unwrap();
    }
}
