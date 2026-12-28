//! Cordis plugin half of `packages/mcp/mcp-resources`: scoped resource providers,
//! the shared model-facing resource tools, and the dynamic prompt section.
//!
//! The TypeScript row publishes the `mcpResources` service, contributes the
//! `mcp-resource-servers` prompt section whenever the prompt service exists, and
//! registers the three shared tools only while a scope has at least one
//! configured server. The native host keeps that lifecycle: the tools appear with
//! the first registration and withdraw with the last one.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use dsh_core_scope::units::u041a::{PRESET_REGISTRATION_SCOPE_SERVICE, ScopeKey};
use std::fmt;
use dsh_core_system_prompt::units::u042a::registry::{
    ContributionText, PromptSection, SystemPrompt,
};
use dsh_core_tools::units::u022a::{ToolRegistration, ToolRegistry};
use dsh_core_tools::units::u022b::{
    BoxFuture, ContentBlock, ExecuteFn, HarnessError, IsConcurrencySafeFn, RenderFn, TOOL_ABORTED,
    ToolDefinition, ToolOutputDefinition, ToolRunContext,
};
use dsh_cordis::{Context, Plugin};
use dsh_fs_fs::units::u113a::tool_facade::{CancellationToken, Tool, ToolContext, ToolError};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};

use crate::units::u108a::{
    McpResourceProvider, McpResourceRequest, McpResourceRuntime, Registration, RequestResource,
    ResourceRegistrationError, ResourceToolsRegistration, SYSTEM_PROMPT_SECTION_INTERPOLATE,
    SYSTEM_PROMPT_SECTION_NAME, SYSTEM_PROMPT_SECTION_RETIREMENT, ToolRegistrationSink,
    register_resource_tools, render_resource_result,
};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "mcp-resources";

/// Tool registry required by the resource consumer.
pub const INJECT: [&str; 1] = ["tools"];

/// Service key the oracle's `super(ctx, 'mcpResources')` publishes.
pub const SERVICE_KEY: &str = "mcpResources";

/// Placement key of the resource-server section in the repository prompt table.
pub const SYSTEM_PROMPT_SECTION_ORDER_NAME: &str = "MCP_SERVERS";

type SharedToolRegistrations = ResourceToolsRegistration<ToolRegistration>;

/// Failure to configure one resource server.
#[derive(Debug)]
pub enum RegisterServerError {
    /// The server name is already registered in this runtime.
    Duplicate(ResourceRegistrationError),
    /// The shared tools could not be registered for this scope.
    Tools(String),
}

impl fmt::Display for RegisterServerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(error) => fmt::Display::fmt(error, formatter),
            Self::Tools(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for RegisterServerError {}

/// The resource service plus the shared tool registrations it owns.
///
/// One service instance serves every configured MCP server the profile mounts, so
/// providers live in the runtime's global layer exactly as the oracle's
/// root-mounted `scopeOf(this.ctx)` registration does.
pub struct McpResourcesService {
    runtime: McpResourceRuntime,
    tools: Arc<ToolRegistry>,
    tool_scope: Option<ScopeKey>,
    shared_tools: Mutex<Vec<SharedToolRegistrations>>,
    live_servers: AtomicUsize,
}

impl McpResourcesService {
    /// The provider registry, for consumers that read visibility directly.
    pub fn runtime(&self) -> &McpResourceRuntime {
        &self.runtime
    }

    /// Number of configured servers currently registered through this service.
    pub fn registration_count(&self) -> usize {
        self.live_servers.load(Ordering::SeqCst)
    }

    /// Register one server and expose resource tools while the runtime has providers.
    ///
    /// # Errors
    /// [`RegisterServerError::Duplicate`] when the name is already registered, and
    /// [`RegisterServerError::Tools`] when the shared tools cannot be registered.
    pub fn register(
        self: &Arc<Self>,
        server: &str,
        provider: Arc<dyn McpResourceProvider>,
    ) -> Result<ScopedServerRegistration, RegisterServerError> {
        let first = self.runtime.server_names(None).is_empty();
        let registration = self
            .runtime
            .register(None, server, provider)
            .map_err(RegisterServerError::Duplicate)?;
        self.live_servers.fetch_add(1, Ordering::SeqCst);
        if first {
            self.mount_tools().map_err(RegisterServerError::Tools)?;
        }
        Ok(ScopedServerRegistration {
            service: Arc::downgrade(self),
            registration: Some(registration),
        })
    }

    /// Register the three shared resource tools for this service's scope.
    fn mount_tools(self: &Arc<Self>) -> Result<(), String> {
        let mut sink = RegistrySink {
            registry: self.tools.clone(),
            scope: self.tool_scope,
        };
        let request = Arc::new(ServiceRequester {
            runtime: self.runtime.clone(),
        });
        let registrations = register_resource_tools(&mut sink, request)?;
        self.shared_tools
            .lock()
            .expect("MCP resource tool handles poisoned")
            .push(registrations);
        Ok(())
    }

    /// Tools disappear with the last server of the scope.
    fn release_if_empty(&self) {
        if !self.runtime.server_names(None).is_empty() {
            return;
        }
        self.shared_tools
            .lock()
            .expect("MCP resource tool handles poisoned")
            .clear();
    }
}

/// RAII handle of one configured server; disposal withdraws exactly that registration.
pub struct ScopedServerRegistration {
    service: Weak<McpResourcesService>,
    registration: Option<Registration>,
}

impl Drop for ScopedServerRegistration {
    fn drop(&mut self) {
        self.registration.take();
        let Some(service) = self.service.upgrade() else {
            return;
        };
        service.live_servers.fetch_sub(1, Ordering::SeqCst);
        service.release_if_empty();
    }
}

/// Caller-aware dispatch the shared tools use, resolved against one scope.
struct ServiceRequester {
    runtime: McpResourceRuntime,
}

#[async_trait]
impl RequestResource for ServiceRequester {
    async fn request(
        &self,
        server: &str,
        request: McpResourceRequest,
        context: &ToolContext,
    ) -> Result<Value, ToolError> {
        let provider = self.runtime.provider(None, server).ok_or_else(|| {
            ToolError::invalid_args(format!(
                "invalid arguments: server: MCP resource server \"{server}\" is unavailable in this agent's scope"
            ))
        })?;
        provider.request(request, context).await
    }
}

/// Adapts one shared resource tool to the canonical tool registration vocabulary.
fn tool_definition(tool: Arc<dyn Tool>) -> ToolDefinition {
    let schema = tool.schema();
    let render_tool = tool.clone();
    let execute_tool = tool;
    ToolDefinition {
        name: schema.name,
        description: schema.description.into(),
        parameters: schema.parameters.into(),
        defer_loading: schema.defer_loading,
        timeout_ms: None,
        output: ToolOutputDefinition {
            schema: render_tool.output_schema(),
            render: Arc::new(move |args: &Value, value: &Value| {
                let server = args.get("server").and_then(Value::as_str).unwrap_or_default();
                Ok(render_resource_result(server, value)
                    .into_iter()
                    .map(to_content_block)
                    .collect())
            }) as Arc<RenderFn>,
            presentation_meta: None,
        },
        execute: Arc::new(move |arguments: Value, run: ToolRunContext| {
            let tool = execute_tool.clone();
            Box::pin(async move {
                let signal = run.signal();
                let context = ToolContext {
                    cwd: std::env::current_dir().unwrap_or_default(),
                    cancellation: CancellationToken::new(),
                };
                dsh_prelude::tokio::select! {
                    biased;
                    () = signal.wait() => Err(HarnessError::abort("tool call aborted", TOOL_ABORTED)),
                    result = tool.execute(arguments, &context) => result
                        .map_err(|error| HarnessError::named(error.name, error.message, error.code)),
                }
            }) as BoxFuture<'static, Result<Value, HarnessError>>
        }) as Arc<ExecuteFn>,
        project_content: None,
        finalize_content: None,
        is_concurrency_safe: Some(Arc::new(|_args: &Value| true) as Arc<IsConcurrencySafeFn>),
        present_call: None,
        present_result: None,
    }
}

fn to_content_block(block: crate::units::u108a::ContentBlock) -> ContentBlock {
    match block {
        crate::units::u108a::ContentBlock::Text { text } => ContentBlock::Text {
            text,
            extra: serde_json::Map::new(),
        },
    }
}

/// Registration sink over the canonical tool registry.
struct RegistrySink {
    registry: Arc<ToolRegistry>,
    scope: Option<ScopeKey>,
}

impl ToolRegistrationSink for RegistrySink {
    type Registration = ToolRegistration;
    type Error = String;

    fn register_tool(&mut self, tool: Arc<dyn Tool>) -> Result<ToolRegistration, String> {
        let definition = Arc::new(tool_definition(tool));
        match self.scope {
            Some(scope) => self.registry.register_scoped(scope, definition),
            None => self.registry.register(definition),
        }
        .map_err(|error| error.to_string())
    }
}

/// The MCP resource row.
pub struct McpResourcesPlugin;

impl McpResourcesPlugin {
    fn section(runtime: McpResourceRuntime, order: i64) -> PromptSection {
        PromptSection {
            name: SYSTEM_PROMPT_SECTION_NAME.into(),
            order,
            text: ContributionText::Dynamic(Arc::new(move |_context| Ok(runtime.prompt(None)))),
            interpolate: Some(SYSTEM_PROMPT_SECTION_INTERPOLATE),
            complete: None,
            replacement: None,
            retirement: Some(SYSTEM_PROMPT_SECTION_RETIREMENT.into()),
        }
    }
}

#[async_trait]
impl Plugin for McpResourcesPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let tools = ctx
            .get::<ToolRegistry>("tools")
            .ok_or_else(|| anyhow!("mcp-resources requires the tools service"))?;
        let tool_scope = ctx
            .get::<ScopeKey>(PRESET_REGISTRATION_SCOPE_SERVICE)
            .as_deref()
            .copied();
        let runtime = McpResourceRuntime::default();
        if let Some(prompt) = ctx.get::<SystemPrompt>("systemPrompt") {
            let order = prompt
                .get_section_order(SYSTEM_PROMPT_SECTION_ORDER_NAME)
                .ok_or_else(|| anyhow!("mcp-resources: unknown prompt section order"))?;
            prompt
                .section(ctx, tool_scope, Self::section(runtime.clone(), order))
                .map_err(|error| anyhow!("{error}"))?;
        }
        let service = Arc::new(McpResourcesService {
            runtime,
            tools,
            tool_scope,
            shared_tools: Mutex::new(Vec::new()),
            live_servers: AtomicUsize::new(0),
        });
        ctx.provide(SERVICE_KEY, service)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    struct Provider(&'static str);

    #[async_trait]
    impl McpResourceProvider for Provider {
        async fn request(
            &self,
            request: McpResourceRequest,
            _context: &ToolContext,
        ) -> Result<Value, ToolError> {
            Ok(json!({"server": self.0, "method": request.method()}))
        }
    }

    struct ToolsSeam(Arc<ToolRegistry>);

    #[async_trait]
    impl Plugin for ToolsSeam {
        fn name(&self) -> &'static str {
            "test-tools-seam"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("tools", self.0.clone())?;
            Ok(())
        }
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    fn names(registry: &ToolRegistry) -> Vec<String> {
        registry
            .definitions(None)
            .into_iter()
            .map(|definition| definition.name.clone())
            .collect()
    }

    #[test]
    fn tools_appear_with_the_first_server_and_withdraw_with_the_last() {
        block_on(async {
            let registry = Arc::new(ToolRegistry::new());
            let mut runtime = Runtime::new();
            runtime.mount(&ToolsSeam(registry.clone())).await.unwrap();
            runtime.mount(&McpResourcesPlugin).await.unwrap();
            let service = runtime
                .get::<McpResourcesService>(SERVICE_KEY)
                .expect("the resource service is published");
            assert!(names(&registry).is_empty(), "no server, no tools");
            assert_eq!(service.runtime().prompt(None), "");

            let first = service.register("alpha", Arc::new(Provider("alpha"))).unwrap();
            assert_eq!(
                names(&registry),
                [
                    "list_mcp_resources",
                    "list_mcp_resource_templates",
                    "read_mcp_resource"
                ]
            );
            let list = registry.get("list_mcp_resources", None).unwrap();
            assert_eq!(list.description, "List resources available from an MCP server.");
            assert!(list.is_concurrency_safe.as_ref().is_some_and(|f| f(&json!({}))));
            assert_eq!(
                service.runtime().prompt(None),
                "## MCP resource servers\n\nUse list_mcp_resources, list_mcp_resource_templates, or read_mcp_resource with one of these names as the server argument: [\"alpha\"]."
            );

            let second = service.register("beta", Arc::new(Provider("beta"))).unwrap();
            assert_eq!(service.registration_count(), 2);
            drop(second);
            assert_eq!(
                names(&registry).len(),
                3,
                "tools stay while another server is registered"
            );
            assert!(service.runtime().prompt(None).contains("[\"alpha\"]"));
            drop(first);
            assert!(names(&registry).is_empty(), "tools withdraw with the last server");
            assert_eq!(service.runtime().prompt(None), "");
            runtime.shutdown().await;
        });
    }

    #[test]
    fn duplicate_server_names_fail_loud() {
        block_on(async {
            let registry = Arc::new(ToolRegistry::new());
            let mut runtime = Runtime::new();
            runtime.mount(&ToolsSeam(registry.clone())).await.unwrap();
            runtime.mount(&McpResourcesPlugin).await.unwrap();
            let service = runtime.get::<McpResourcesService>(SERVICE_KEY).unwrap();
            let _first = service.register("alpha", Arc::new(Provider("alpha"))).unwrap();
            assert_eq!(
                service
                    .register("alpha", Arc::new(Provider("other")))
                    .err()
                    .expect("the duplicate fails")
                    .to_string(),
                "MCP resource server \"alpha\" is already registered in this scope"
            );
            runtime.shutdown().await;
        });
    }

    #[test]
    fn dispatch_resolves_the_server_before_any_network_operation() {
        block_on(async {
            let registry = Arc::new(ToolRegistry::new());
            let mut runtime = Runtime::new();
            runtime.mount(&ToolsSeam(registry.clone())).await.unwrap();
            runtime.mount(&McpResourcesPlugin).await.unwrap();
            let service = runtime.get::<McpResourcesService>(SERVICE_KEY).unwrap();
            let _handle = service.register("alpha", Arc::new(Provider("alpha"))).unwrap();
            let requester = ServiceRequester {
                runtime: service.runtime().clone(),
            };
            let context = ToolContext {
                cwd: std::env::current_dir().unwrap(),
                cancellation: CancellationToken::new(),
            };
            let value = requester
                .request("alpha", McpResourceRequest::List { cursor: None }, &context)
                .await
                .unwrap();
            assert_eq!(value, json!({"server": "alpha", "method": "resources/list"}));
            let error = requester
                .request("missing", McpResourceRequest::List { cursor: None }, &context)
                .await
                .unwrap_err();
            assert_eq!(error.code, "INVALID_ARGS");
            assert_eq!(
                error.message,
                "invalid arguments: server: MCP resource server \"missing\" is unavailable in this agent's scope"
            );
            runtime.shutdown().await;
        });
    }

    #[test]
    fn prompt_section_is_contributed_when_the_prompt_service_exists() {
        block_on(async {
            let tools = Arc::new(ToolRegistry::new());
            let prompt = Arc::new(SystemPrompt::new());
            let mut runtime = Runtime::new();
            runtime.mount(&ToolsSeam(tools.clone())).await.unwrap();
            runtime
                .mount(&dsh_cordis::events::EventPlaneProvider::new(Arc::new(
                    dsh_cordis::events::EventPlane::new(),
                )))
                .await
                .unwrap();
            runtime.mount(&PromptSeam(prompt.clone())).await.unwrap();
            runtime.mount(&McpResourcesPlugin).await.unwrap();
            assert_eq!(
                prompt.get_section_order(SYSTEM_PROMPT_SECTION_ORDER_NAME),
                Some(3100)
            );
            runtime.shutdown().await;
        });
    }

    struct PromptSeam(Arc<SystemPrompt>);

    #[async_trait]
    impl Plugin for PromptSeam {
        fn name(&self) -> &'static str {
            "test-prompt-seam"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("systemPrompt", self.0.clone())?;
            Ok(())
        }
    }

    #[test]
    fn plugin_requires_the_tools_service() {
        block_on(async {
            let mut runtime = Runtime::new();
            let error = runtime
                .mount(&McpResourcesPlugin)
                .await
                .expect_err("mounting without tools fails");
            assert!(format!("{error:#}").contains("mcp-resources requires the tools service"));
        });
    }

    use dsh_cordis::Runtime;
}
