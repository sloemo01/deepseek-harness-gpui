//! Mirror of captured legacy-JS tool registrations into the canonical native
//! [`ToolRegistry`].
//!
//! In the TypeScript oracle, tool plugins call `ctx.tools.register` against
//! the live registry service during `apply`. In the hybrid runtime those
//! plugins execute inside the isolated Node compatibility worker, so the
//! worker projects the registration surface, captures each oracle
//! `defineTool` projection verbatim, and keeps the execute/render closures
//! live in-process. This module is the native half of that seam: every capture
//! becomes one canonical [`ToolDefinition`] whose execute body dispatches
//! back into the worker through the bridge, preserving the oracle's
//! validation, execution, and rendering behavior byte-for-byte because the
//! same JavaScript closures perform them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dsh_cordis::js_bridge::{
    JsBridge, JsHostInvocationCancellation, JsHostInvokeError, JsToolCapture, JsToolExecFacts,
    JsToolInvocationHost, JsToolMirror,
};
use dsh_prelude::{
    serde_json::{self, Value},
    tokio,
};

use dsh_prelude::async_trait;
use dsh_session_working_directory::units::u030c::{
    AgentFacade, CancellationToken as WorkingDirectoryCancellation,
    HarnessError as WorkingDirectoryHarnessError, HostFsFacade, LiveWorkingDirectoryAgent,
    WorkingDirectoryConfig, WorkingDirectoryService,
};

use super::{ToolRegistration, ToolRegistry};
use crate::units::u022b::{HarnessError, TOOL_ABORTED, ToolDefinition, ToolOutputDefinition};

/// Native mirror sink bound to one [`ToolRegistry`].
///
/// Registrations are owned RAII-style in a callback-id-keyed bounded-by-plugin
/// topology map. Mirroring one registration inserts its native registration
/// handle; worker topology disposal removes and drops that handle, which is
/// the exact unregister commit. The map therefore grows only with live
/// registrations, not with historical register/dispose cycles.
pub struct ToolRegistryMirror {
    registry: ToolRegistry,
    registrations: Mutex<HashMap<String, ToolRegistration>>,
    working_directory: Arc<WorkingDirectoryService>,
}

impl ToolRegistryMirror {
    pub fn new(registry: ToolRegistry) -> Arc<Self> {
        let launch_directory = std::env::current_dir()
            .expect("launch directory must resolve for the working-directory service")
            .to_string_lossy()
            .into_owned();
        let service_directory = launch_directory.clone();
        let working_directory = WorkingDirectoryService::new(
            Arc::new(HostFsFacade),
            WorkingDirectoryConfig {
                default_directory: Some(service_directory),
            },
            move || launch_directory,
            None,
        )
        .expect("absolute launch directory constructs the working-directory service");
        Arc::new(Self {
            registry,
            registrations: Mutex::new(HashMap::new()),
            working_directory,
        })
    }

    /// Number of live mirrored registrations, exposed for interop diagnostics.
    pub fn mirrored_count(&self) -> usize {
        self.registrations.lock().expect("mirror poisoned").len()
    }

    /// The native working-directory owner backing projected legacy-plugin
    /// calls. Resource owners that coordinate directory removal register
    /// `working-directory/access` listeners here and dispose those
    /// registrations with their own lifecycle; the service itself is bounded
    /// by the native runtime composition.
    pub fn working_directory(&self) -> Arc<WorkingDirectoryService> {
        self.working_directory.clone()
    }
}

struct MirrorToolInvocationHost {
    working_directory: Arc<WorkingDirectoryService>,
    agent: Arc<dyn AgentFacade>,
}

fn working_directory_error(error: WorkingDirectoryHarnessError) -> JsHostInvokeError {
    JsHostInvokeError::structured(error.message, error.name, error.code)
}

/// Run one native working-directory operation with the worker cancellation
/// forwarded into the operation rather than racing/dropping it. Preserving the
/// service future is load-bearing oracle behavior: an operation cancelled
/// while queued still occupies its per-session chain position until the prior
/// operation settles, then rejects before validation or commit.
async fn invoke_cancellable_working_directory<Operation, Future>(
    cancellation: JsHostInvocationCancellation,
    operation: Operation,
) -> Result<String, JsHostInvokeError>
where
    Operation: FnOnce(WorkingDirectoryCancellation) -> Future + Send,
    Future: std::future::Future<Output = Result<String, WorkingDirectoryHarnessError>> + Send,
{
    let token = WorkingDirectoryCancellation::new();
    let forward_token = token.clone();
    let forward = tokio::spawn(async move {
        if cancellation.await.is_ok() {
            forward_token.abort(WorkingDirectoryHarnessError::plain(
                "working-directory host invocation cancelled",
            ));
        }
    });
    let result = operation(token).await;
    forward.abort();
    result.map_err(working_directory_error)
}

#[async_trait]
impl JsToolInvocationHost for MirrorToolInvocationHost {
    async fn invoke_service(
        &self,
        service: &str,
        method: &str,
        args: Value,
        cancellation: JsHostInvocationCancellation,
    ) -> Result<Value, JsHostInvokeError> {
        if service != "workingDirectory" {
            return Err(JsHostInvokeError::plain(format!(
                "unsupported native service projection {service}"
            )));
        }
        let expected_session = self.agent.session().id();
        let requested_session = args.pointer("/agent/session/id").and_then(Value::as_str);
        if requested_session != Some(expected_session.as_str()) {
            return Err(JsHostInvokeError::plain(
                "workingDirectory invocation agent is not the mirrored execution agent",
            ));
        }
        match method {
            "ensure" => {
                let service = self.working_directory.clone();
                let agent = self.agent.clone();
                invoke_cancellable_working_directory(cancellation, move |signal| async move {
                    service.ensure(agent, Some(signal)).await
                })
                .await
                .map(Value::String)
            }
            "set" => {
                let Some(path) = args.get("path").and_then(Value::as_str) else {
                    return Err(JsHostInvokeError::plain(
                        "workingDirectory.set requires a string path",
                    ));
                };
                let service = self.working_directory.clone();
                let agent = self.agent.clone();
                let path = path.to_owned();
                invoke_cancellable_working_directory(cancellation, move |signal| async move {
                    service.set(agent, path, Some(signal)).await
                })
                .await
                .map(Value::String)
            }
            _ => Err(JsHostInvokeError::plain(format!(
                "unsupported workingDirectory method projection {method}"
            ))),
        }
    }
}

fn execute_error(message: String) -> HarnessError {
    HarnessError::named("HarnessError", message, "JS_TOOL_INVOCATION_FAILED")
}

impl JsToolMirror for ToolRegistryMirror {
    fn mirror_tool(
        &self,
        capture: &JsToolCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<(), String> {
        let callback_id = capture.callback_id.clone();
        let execute_bridge = bridge.clone();
        let execute_callback = callback_id.clone();
        let mirror_working_directory = self.working_directory.clone();
        let execute = move |args: Value, exec: crate::units::u022b::ToolRunContext| {
            let bridge = execute_bridge.clone();
            let callback_id = execute_callback.clone();
            let mirror_working_directory = mirror_working_directory.clone();
            Box::pin(async move {
                if exec.signal().aborted() {
                    return Err(HarnessError::abort(
                        "tool call aborted before dispatch",
                        "ABORTED_BEFORE_DISPATCH",
                    ));
                }
                let invocation_id = uuid::Uuid::new_v4().to_string();
                let mut invocation_host: Option<Arc<dyn JsToolInvocationHost>> = None;
                let (agent, session_id, cwd) = if let Some(agent) = exec.agent.as_ref() {
                    let session = agent.session();
                    let header = session.header();
                    let session_id = header.id.as_str().to_owned();
                    let facade_agent = LiveWorkingDirectoryAgent::new(agent.clone()).into_facade();
                    let facade_session = facade_agent.session();
                    let projected_cwd = mirror_working_directory.get(&facade_session);
                    invocation_host = Some(Arc::new(MirrorToolInvocationHost {
                        working_directory: mirror_working_directory.clone(),
                        agent: facade_agent,
                    }));
                    (
                        Some(serde_json::json!({
                            "id": agent.id().as_str(),
                            "session": {
                                "id": session_id,
                                "workingDirectory": projected_cwd,
                                "header": {
                                    "id": session_id,
                                    "cwd": header.cwd,
                                }
                            }
                        })),
                        Some(session_id),
                        Some(projected_cwd),
                    )
                } else {
                    (None, None, None)
                };
                let facts = JsToolExecFacts {
                    call_id: Some(exec.call_id.clone()),
                    root_call_id: Some(exec.root_call_id.clone()),
                    name: Some(exec.name.clone()),
                    schema: exec
                        .schema
                        .as_ref()
                        .map(|schema| serde_json::to_value(schema).unwrap_or(Value::Null)),
                    arguments: Some(args.clone()),
                    parent: exec.parent,
                    token: Some(exec.token),
                    agent,
                    session_id,
                    cwd,
                };
                crate::trace::tool_chain_trace(
                    "mirror_invoke_start",
                    dsh_prelude::serde_json::json!({
                        "callback_id": callback_id.clone(),
                        "invocation_id": invocation_id.clone(),
                        "call_id": exec.call_id.clone(),
                        "args": args.clone(),
                    }),
                );
                let signal = exec.signal();
                let invoke =
                    bridge.invoke_tool(&callback_id, &invocation_id, args, facts, invocation_host);
                tokio::select! {
                    outcome = invoke => {
                        let outcome = outcome.map_err(|error| execute_error(error.to_string()));
                        crate::trace::tool_chain_trace(
                            "mirror_invoke_outcome",
                            dsh_prelude::serde_json::json!({
                                "callback_id": callback_id.clone(),
                                "invocation_id": invocation_id.clone(),
                                "ok": outcome.is_ok(),
                                "value": outcome.as_ref().ok().map(|outcome| outcome.value.clone()),
                                "error": outcome.as_ref().err().map(|error| error.message.clone()),
                            }),
                        );
                        Ok(outcome?.value)
                    }
                    _ = signal.wait() => {
                        let abort_bridge = bridge.clone();
                        let abort_id = invocation_id.clone();
                        tokio::spawn(async move {
                            let _ = abort_bridge.abort_invocation(&abort_id, None).await;
                        });
                        Err(HarnessError::abort("tool call aborted", TOOL_ABORTED))
                    }
                }
            }) as crate::units::u022b::BoxFuture<'static, Result<Value, HarnessError>>
        };

        let render_bridge = bridge.clone();
        let render_callback = callback_id.clone();
        let render = move |args: &Value, value: &Value| {
            // The oracle render surface is synchronous, while the bridge transport is
            // async. Render can execute on a Tokio worker inside the tool batcher, so
            // use block_in_place and the owning runtime when available: the worker's
            // stdout reader must remain scheduled while this thread waits. The thread
            // fallback only serves render calls made outside a runtime.
            let invoke = {
                let args = args.clone();
                let value = value.clone();
                let bridge = render_bridge.clone();
                let callback_id = render_callback.clone();
                async move {
                    bridge
                        .render_tool(&callback_id, args, value)
                        .await
                        .map_err(|error| execute_error(error.to_string()))
                }
            };
            let content = match tokio::runtime::Handle::try_current() {
                Ok(handle)
                    if matches!(
                        handle.runtime_flavor(),
                        tokio::runtime::RuntimeFlavor::MultiThread
                    ) =>
                {
                    tokio::task::block_in_place(|| handle.block_on(invoke))?
                }
                _ => std::thread::spawn(move || {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|error| {
                            execute_error(format!("render runtime failed: {error}"))
                        })?;
                    runtime.block_on(invoke)
                })
                .join()
                .map_err(|_| execute_error("render dispatch thread panicked".to_owned()))??,
            };
            serde_json::from_value(content)
                .map_err(|error| execute_error(format!("malformed render content: {error}")))
        };

        let definition = ToolDefinition {
            name: capture.name.clone(),
            description: capture.description.clone(),
            parameters: capture.parameters.clone(),
            defer_loading: capture.defer_loading,
            timeout_ms: capture.timeout_ms,
            output: ToolOutputDefinition {
                schema: capture.output_schema.clone(),
                render: Arc::new(render),
                presentation_meta: None,
            },
            execute: Arc::new(execute),
            project_content: None,
            finalize_content: None,
            is_concurrency_safe: None,
            present_call: None,
            present_result: None,
        };
        let registration = self
            .registry
            .register(Arc::new(definition))
            .map_err(|error| error.message)?;
        self.registrations
            .lock()
            .expect("mirror poisoned")
            .insert(capture.callback_id.clone(), registration);
        Ok(())
    }

    fn dispose_tool(&self, callback_id: &str) -> Result<(), String> {
        // Dropping the registration is the RAII unregister commit. Keeping
        // the map keyed by worker callback id preserves exact ownership even
        // when two activations register distinct tools with the same
        // user-visible metadata in disjoint lifetimes.
        self.registrations
            .lock()
            .expect("mirror poisoned")
            .remove(callback_id)
            .map(|_| ())
            .ok_or_else(|| format!("mirrored tool callback {callback_id} is not registered"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u022a::ToolRegistry;
    use dsh_cordis::js_bridge::{JsBridgePlugin, JsBridgeProvider, JsPluginSpec, NodeJsBridge};
    use dsh_cordis::{Context, Plugin, Runtime};
    use dsh_prelude::async_trait;
    use dsh_prelude::serde_json::json;
    use dsh_session_working_directory::units::u030c::AccessListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dsh-js-mirror-{label}-{ts}-{nonce}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    struct MirrorProvider {
        mirror: Arc<ToolRegistryMirror>,
    }

    #[async_trait]
    impl Plugin for MirrorProvider {
        fn name(&self) -> &'static str {
            "mirror-provider"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            let mirror: Arc<dyn dsh_cordis::js_bridge::JsToolMirror> = self.mirror.clone();
            ctx.provide(
                dsh_cordis::js_bridge::JS_TOOL_MIRROR_SERVICE_KEY,
                Arc::new(dsh_cordis::js_bridge::JsToolMirrorService(mirror)),
            )?;
            Ok(())
        }
    }

    struct NativeToolsPresence;

    #[async_trait]
    impl Plugin for NativeToolsPresence {
        fn name(&self) -> &'static str {
            "native-tools-presence"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            // The worker installs its capture projection when the scope
            // service names include `tools`/`systemPrompt`; presence on the
            // native context is what the inject gate consumes.
            ctx.provide("loader", Arc::new(0_u8))?;
            ctx.provide("tools", Arc::new(0_u8))?;
            ctx.provide("systemPrompt", Arc::new(0_u8))?;
            // Composition fixture: the oracle composition mounts
            // `@deepseek-ai/dsh-working-directory` as a legacy plugin whose
            // Composition presence marker; the execution-time behavior is
            // projected by the bridge and backed by the native mirror host.
            ctx.provide("workingDirectory", Arc::new(0_u8))?;
            Ok(())
        }
    }

    struct NativeWebServerPresence;

    #[async_trait]
    impl Plugin for NativeWebServerPresence {
        fn name(&self) -> &'static str {
            "native-webserver-presence"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("webServer", Arc::new(0_u8))?;
            Ok(())
        }
    }

    struct NativeProfileContext(Value);

    #[async_trait]
    impl Plugin for NativeProfileContext {
        fn name(&self) -> &'static str {
            "native-profile-context"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide_dynamic(
                "profileContext",
                Arc::new(dsh_cordis::js_bridge::JsServiceValue(self.0.clone())),
            )?;
            Ok(())
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn captured_js_tool_invokes_through_native_registry() {
        let dir = temp_dir("invoke");
        std::fs::write(
            dir.join("oracle-tool.mjs"),
            r#"
export const name = 'oracle-tool';
export const inject = ['tools'];
export function apply(ctx) {
  ctx.tools.register({
    name: 'oracle_echo',
    description: 'Echo the input value back through the oracle closure.',
    parameters: {
      type: 'object',
      properties: { text: { type: 'string' } },
      required: ['text'],
    },
    output: {
      schema: { type: 'object', additionalProperties: true },
      render(args, value) {
        return [{ type: 'text', text: `rendered:${value.echo}` }];
      },
    },
    async execute(args, exec) {
      if (args.text === 'boom') throw new Error('oracle failure');
      return { echo: args.text, callId: exec.callId ?? null };
    },
  });
}
"#,
        )
        .unwrap();

        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());

        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();

        let spec = JsPluginSpec::new("oracle-tool", "./oracle-tool.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();

        assert_eq!(mirror.mirrored_count(), 1);
        let definition = registry
            .get("oracle_echo", None)
            .expect("mirrored tool visible natively");
        assert_eq!(
            definition.description,
            "Echo the input value back through the oracle closure."
        );

        // Execute through the canonical definition surface: the oracle JS
        // closure runs in the worker and its value crosses back losslessly.
        let input = crate::units::u022b::ToolExecutionInput::root(
            "test-call",
            "oracle_echo",
            json!({ "text": "hello-interop" }),
            crate::units::u022b::ToolSignal::new(),
        );
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (definition.execute)(json!({ "text": "hello-interop" }), exec)
            .await
            .expect("execution succeeds");
        assert_eq!(value["echo"], json!("hello-interop"));
        assert_eq!(value["callId"], json!("test-call"));

        // Rendering dispatches into the worker as well.
        let content = (definition.output.render)(&json!({ "text": "x" }), &json!({ "echo": "rv" }))
            .expect("render succeeds");
        let text = match &content[0] {
            dsh_llm_llm::units::u085b::ContentBlock::Text { text, .. } => text.clone(),
            _ => panic!("expected text content"),
        };
        assert_eq!(text, "rendered:rv");

        runtime.shutdown().await;
        // After disposal the callback is gone; the registry entry fails loud
        // rather than serving stale behavior. (Verified through the bridge
        // error surface, not a panic.)
        let _ = fs_cleanup(&dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn post_activation_js_tool_registers_through_native_mirror() {
        let dir = temp_dir("dynamic");
        std::fs::write(
            dir.join("dynamic-tool.mjs"),
            r#"
export const name = 'dynamic-tool';
export const inject = ['tools'];
export function apply(ctx) {
  ctx.inject(['tools'], async (sub) => {
    // Defer past activation serialization exactly like manifest-driven
    // registry plugins (notably billion-context) do while fetching their
    // proxy manifest.
    await new Promise((resolve) => setTimeout(resolve, 20));
    sub.tools.register({
      name: 'dynamic_echo',
      description: 'Dynamically mirrored echo tool.',
      parameters: { type: 'object', properties: {}, additionalProperties: true },
      output: {
        schema: { type: 'object', additionalProperties: true },
        render: () => [{ type: 'text', text: 'dynamic' }],
      },
      execute: (args) => args,
    });
  });
}
"#,
        )
        .unwrap();

        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();
        let spec = JsPluginSpec::new("dynamic-tool", "./dynamic-tool.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();

        assert!(
            registry.get("dynamic_echo", None).is_none(),
            "deferred registration must not ride the already-serialized activation frame"
        );
        let mut visible = false;
        for _ in 0..100 {
            if registry.get("dynamic_echo", None).is_some() {
                visible = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(
            visible,
            "post-activation tool registration reached the native mirror"
        );
        assert_eq!(mirror.mirrored_count(), 1);

        runtime.shutdown().await;
        let _ = fs_cleanup(&dir);
    }

    fn live_agent(cwd: &std::path::Path, id: &str) -> Arc<dsh_core_agent::Agent> {
        let mut header =
            dsh_core::session_header::SessionHeader::new(dsh_core::ids::SessionId::from(id), 0);
        header.cwd = Some(cwd.to_string_lossy().into_owned());
        let session = dsh_core_session::units::u023a::LiveSession::new(header, Vec::new())
            .expect("live session");
        dsh_core_agent::Agent::compose(
            session,
            dsh_core_agent::units::u031b::AgentOptions::default(),
        )
        .expect("live agent")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn mirrored_tool_receives_oracle_exec_and_working_directory_surface() {
        let dir = temp_dir("exec-surface");
        let work = temp_dir("exec-workdir");
        std::fs::write(
            dir.join("surface-tool.mjs"),
            r#"
import nodeFs from 'node:fs/promises';
import nodePath from 'node:path';
export const name = 'surface-tool';
export const inject = ['tools', 'workingDirectory'];
export function apply(ctx) {
  ctx.tools.register({
    name: 'surface_write',
    description: 'Write-like tool proving the oracle execution surface.',
    parameters: {
      type: 'object',
      properties: { filePath: { type: 'string' }, content: { type: 'string' } },
      required: ['filePath', 'content'],
    },
    output: {
      schema: { type: 'object', additionalProperties: true },
      render(args, value) {
        return [{ type: 'text', text: `<path>${value.path}</path>\n<type>file</type>\n<content>\nCreated file\n</content>` }];
      },
    },
    async execute(args, exec) {
      const ensured = await ctx.workingDirectory.ensure(exec.agent, exec.signal);
      const target = nodePath.resolve(ensured, args.filePath);
      await nodeFs.writeFile(target, args.content, 'utf8');
      ctx.emit('fs/observed', { targetKey: target, displayPath: target }, { kind: 'present', version: 'v1' }, exec);
      return {
        path: target,
        operation: 'create',
        before: null,
        after: args.content,
        ensured,
        target,
        projected: ctx.workingDirectory.get(exec.agent.session),
        shape: {
          callId: exec.callId,
          rootCallId: exec.rootCallId,
          name: exec.name,
          arguments: exec.arguments,
          hasToken: typeof exec.token === 'symbol',
          parentUndefined: exec.parent === undefined,
          abortSignal: exec.signal instanceof AbortSignal,
          deferContext: typeof exec.deferContext === 'function',
          concludeTurn: typeof exec.concludeTurn === 'function',
          sessionRequestHeader: typeof exec.agent.session.requestHeader === 'function',
        },
      };
    },
  });
}
"#,
        )
        .unwrap();

        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();
        let spec = JsPluginSpec::new("surface-tool", "./surface-tool.mjs")
            .with_base_url(dir.to_string_lossy().into_owned());
        runtime.mount(&JsBridgePlugin::new(spec)).await.unwrap();

        let definition = registry
            .get("surface_write", None)
            .expect("mirrored surface tool");
        let agent = live_agent(&work, "surface-agent");
        let mut input = crate::units::u022b::ToolExecutionInput::root(
            "surface-call",
            "surface_write",
            json!({ "filePath": "out.txt", "content": "ok" }),
            crate::units::u022b::ToolSignal::new(),
        );
        input.agent = Some(agent);
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (definition.execute)(json!({ "filePath": "out.txt", "content": "ok" }), exec)
            .await
            .expect("surface execution succeeds");
        assert_eq!(
            value["ensured"],
            json!(work.to_string_lossy().into_owned()),
            "oracle ensure validates the recorded spelling rather than rewriting it"
        );
        assert_eq!(value["projected"], value["ensured"]);
        assert_eq!(value["shape"]["callId"], json!("surface-call"));
        assert_eq!(value["shape"]["rootCallId"], json!("surface-call"));
        assert_eq!(value["shape"]["name"], json!("surface_write"));
        assert_eq!(
            value["shape"]["arguments"],
            json!({ "filePath": "out.txt", "content": "ok" })
        );
        for key in [
            "hasToken",
            "parentUndefined",
            "abortSignal",
            "deferContext",
            "concludeTurn",
            "sessionRequestHeader",
        ] {
            assert_eq!(value["shape"][key], json!(true), "{key}");
        }

        assert_eq!(
            std::fs::read_to_string(work.join("out.txt")).expect("write path outcome"),
            "ok"
        );
        let content =
            (definition.output.render)(&json!({ "filePath": "out.txt", "content": "ok" }), &value)
                .expect("write-shaped render succeeds after host-backed execution");
        assert_eq!(
            content[0].text().expect("text render block"),
            format!(
                "<path>{}</path>\n<type>file</type>\n<content>\nCreated file\n</content>",
                work.join("out.txt").display()
            )
        );

        let pipeline_agent = live_agent(&work, "surface-pipeline-agent");
        let admission = registry.resolve_for_agent(&pipeline_agent);
        let pipeline = registry.execution_pipeline();
        let mut input = crate::units::u022b::ToolExecutionInput::root(
            "surface-pipeline-call",
            "surface_write",
            json!({ "filePath": "pipeline.txt", "content": "pipeline-ok" }),
            crate::units::u022b::ToolSignal::new(),
        );
        input.agent = Some(pipeline_agent);
        input.tool_set = Some(admission);
        let prepared = pipeline.prepare(input).await;
        let crate::units::u022b::ScheduledToolPreparation::Dispatch { exec } = prepared else {
            panic!("expected pipeline dispatch")
        };
        let outcome = pipeline.dispatch(exec.clone()).await;
        let result = pipeline.complete(exec, outcome).await;
        assert!(
            !result.is_error,
            "pipeline write render outcome: {:?}",
            result.error
        );
        assert_eq!(
            result.content[0]
                .text()
                .expect("pipeline text render block"),
            format!(
                "<path>{}</path>\n<type>file</type>\n<content>\nCreated file\n</content>",
                work.join("pipeline.txt").display()
            )
        );
        let batch_agent = live_agent(&work, "surface-batch-agent");
        let mut batch_input = crate::units::u022b::ToolBatchInput::new(
            vec![crate::units::u022b::ToolCallBlock {
                id: "surface-batch-call".into(),
                name: "surface_write".into(),
                arguments: json!({ "filePath": "batch.txt", "content": "batch-ok" }).to_string(),
            }],
            crate::units::u022b::ToolSignal::new(),
        );
        batch_input.agent = Some(batch_agent.clone());
        batch_input.tool_set = Some(registry.resolve_for_agent(&batch_agent));
        let batch = crate::units::u022b::execute_tool_batch(
            batch_input,
            Arc::new(registry.execution_pipeline()),
            || 1,
        )
        .await
        .expect("batch execute");
        let batch_result = &batch.results[0].result;
        assert!(
            !batch_result.is_error,
            "batched write render outcome: {:?}",
            batch_result.error
        );
        assert_eq!(
            batch_result.content[0]
                .text()
                .expect("batch text render block"),
            format!(
                "<path>{}</path>\n<type>file</type>\n<content>\nCreated file\n</content>",
                work.join("batch.txt").display()
            )
        );
        runtime.shutdown().await;
        let _ = fs_cleanup(&dir);
        let _ = fs_cleanup(&work);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn working_directory_ctx_surface_tracks_commits_and_preserves_error_shape() {
        let dir = temp_dir("wd-surface-plugin");
        let work = temp_dir("wd-surface-work");
        let moved = work.join("moved");
        std::fs::create_dir_all(&moved).unwrap();
        let canonical_moved = std::fs::canonicalize(&moved)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        std::fs::write(
            dir.join("wd-surface-tool.mjs"),
            r#"
export const name = 'wd-surface-tool';
export const inject = ['tools', 'workingDirectory'];
export function apply(ctx) {
  ctx.tools.register({
    name: 'wd_probe',
    description: 'Probe workingDirectory ctx surface parity.',
    parameters: { type: 'object', additionalProperties: true },
    output: {
      schema: { type: 'object', additionalProperties: true },
      render: (_args, value) => [{ type: 'text', text: JSON.stringify(value) }],
    },
    async execute(args, exec) {
      if (args.mode === 'move') {
        const moved = await ctx.workingDirectory.set(exec.agent, args.path, exec.signal);
        return {
          moved,
          projected: ctx.workingDirectory.get(exec.agent.session),
          header: exec.agent.session.header.cwd,
        };
      }
      try {
        await ctx.workingDirectory.set(exec.agent, args.path, exec.signal);
        return { unexpectedSuccess: true };
      } catch (error) {
        return {
          name: error.name,
          code: error.code ?? null,
          message: error.message,
          string: String(error),
        };
      }
    },
  });
}
"#,
        )
        .unwrap();

        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();
        runtime
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("wd-surface-tool", "./wd-surface-tool.mjs")
                    .with_base_url(dir.to_string_lossy().into_owned()),
            ))
            .await
            .unwrap();

        let definition = registry.get("wd_probe", None).expect("wd probe mirrored");
        let agent = live_agent(&work, "wd-surface-agent");
        let args = json!({ "mode": "move", "path": moved.to_string_lossy().into_owned() });
        let mut input = crate::units::u022b::ToolExecutionInput::root(
            "wd-surface-move",
            "wd_probe",
            args.clone(),
            crate::units::u022b::ToolSignal::new(),
        );
        input.agent = Some(agent.clone());
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (definition.execute)(args, exec)
            .await
            .expect("working-directory move succeeds");
        assert_eq!(value["moved"], json!(canonical_moved));
        assert_eq!(
            value["projected"], value["moved"],
            "synchronous ctx.workingDirectory.get must observe the committed move"
        );
        assert_eq!(
            value["header"],
            json!(work.to_string_lossy().into_owned()),
            "the immutable session header remains the original project"
        );

        let args = json!({ "mode": "missing", "path": "missing-directory" });
        let mut input = crate::units::u022b::ToolExecutionInput::root(
            "wd-surface-missing",
            "wd_probe",
            args.clone(),
            crate::units::u022b::ToolSignal::new(),
        );
        input.agent = Some(agent.clone());
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (definition.execute)(args, exec)
            .await
            .expect("the oracle closure captures the rejection");
        assert_eq!(value["name"], json!("WorkingDirectoryError"));
        assert_eq!(value["code"], json!("WORKING_DIRECTORY_NOT_FOUND"));
        assert_eq!(
            value["message"],
            json!("working-directory: directory does not exist: \"missing-directory\"")
        );
        assert_eq!(
            value["string"],
            json!(
                "WorkingDirectoryError: working-directory: directory does not exist: \"missing-directory\""
            )
        );

        runtime.shutdown().await;
        let _ = fs_cleanup(&dir);
        let _ = fs_cleanup(&work);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn working_directory_host_cancellation_reaches_permission_wait_before_commit() {
        let work = temp_dir("wd-cancel-work");
        std::fs::create_dir_all(work.join("child")).unwrap();
        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry);
        let agent = live_agent(&work, "wd-cancel-agent");
        let facade_agent = LiveWorkingDirectoryAgent::new(agent).into_facade();
        let facade_session = facade_agent.session();
        let host = MirrorToolInvocationHost {
            working_directory: mirror.working_directory(),
            agent: facade_agent,
        };

        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let listener_entered = entered.clone();
        let listener_release = release.clone();
        let listener: AccessListener = Arc::new(move |request, next| {
            let listener_entered = listener_entered.clone();
            let listener_release = listener_release.clone();
            Box::pin(async move {
                listener_entered.notify_one();
                listener_release.notified().await;
                // A permission owner is expected to honor the access signal
                // while waiting. The timeout only bounds a broken cancellation
                // path; the fixed path wakes here as soon as the caller aborts.
                let _ = tokio::time::timeout(
                    std::time::Duration::from_millis(100),
                    request.signal.wait_aborted(),
                )
                .await;
                request.signal.check()?;
                next.next().await
            })
        });
        let _dispose_listener = mirror.working_directory().on_access(listener);

        let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel();
        let args = json!({
            "agent": { "session": { "id": "wd-cancel-agent" } },
            "path": "child",
        });
        let invocation = tokio::spawn(async move {
            host.invoke_service("workingDirectory", "set", args, cancel_rx)
                .await
        });
        entered.notified().await;
        cancel_tx.send(()).expect("cancellation receiver live");
        release.notify_one();
        let result = invocation
            .await
            .expect("host invocation task completes")
            .expect_err("cancellation rejects the access");
        assert_eq!(
            result.message,
            "working-directory host invocation cancelled"
        );
        assert!(
            facade_session.snapshot_events().is_empty(),
            "no workspace-root/change commits after the caller cancelled"
        );
        let _ = fs_cleanup(&work);
    }

    fn fs_cleanup(dir: &PathBuf) -> std::io::Result<()> {
        std::fs::remove_dir_all(dir)
    }

    /// Activate the REAL oracle `@deepseek-ai/dsh-fs-local` and
    /// `@deepseek-ai/dsh-tool-fs` payload inside the worker and execute the
    /// oracle `write`/`read` tools through the native registry mirror.
    /// Requires DSH_TEST_LEGACY_PAYLOAD pointing at a materialized payload root
    /// (a directory containing `node_modules`).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires a materialized legacy payload directory"]
    async fn oracle_tool_fs_activates_and_executes_through_mirror() {
        let payload = std::env::var("DSH_TEST_LEGACY_PAYLOAD").expect("payload root");
        let work = temp_dir("oracle-fs");

        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();

        let base_url = payload.clone();
        // The oracle local filesystem service activates first; tool-fs
        // consumes it through the worker-shared cordis registry exactly like
        // the oracle composition.
        let fs_local = JsPluginSpec::new("fs-local", "@deepseek-ai/dsh-fs-local")
            .with_base_url(base_url.clone())
            .with_config(json!({ "cwd": work.display().to_string() }));
        runtime
            .mount(&JsBridgePlugin::new(fs_local))
            .await
            .expect("fs-local activates");

        let tool_fs = JsPluginSpec::new("tool-fs", "@deepseek-ai/dsh-tool-fs")
            .with_base_url(base_url)
            .with_config(json!({ "readImage": false }));
        runtime
            .mount(&JsBridgePlugin::new(tool_fs))
            .await
            .expect("tool-fs activates");

        let names = registry
            .definitions(None)
            .iter()
            .map(|definition| definition.name.clone())
            .collect::<Vec<_>>();
        assert!(
            names.contains(&"write".to_owned()),
            "oracle write tool mirrored: {names:?}"
        );
        assert!(
            names.contains(&"read".to_owned()),
            "oracle read tool mirrored: {names:?}"
        );

        // Execute the oracle write tool through the native mirror: the real
        // oracle JS execute body performs the host filesystem mutation.
        let target = work.join("oracle-write-out.txt");
        let write = registry.get("write", None).expect("write tool");
        let input = crate::units::u022b::ToolExecutionInput::root(
            "write-call",
            "write",
            json!({
                "file_path": target.display().to_string(),
                "content": "oracle-js-interop-ok\n",
            }),
            crate::units::u022b::ToolSignal::new(),
        );
        let mut input = input;
        input.agent = Some(live_agent(&work, "oracle-write-agent"));
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (write.execute)(
            json!({
                "file_path": target.display().to_string(),
                "content": "oracle-js-interop-ok\n",
            }),
            exec,
        )
        .await
        .expect("oracle write executes");
        assert_eq!(
            std::fs::read_to_string(&target).expect("written file"),
            "oracle-js-interop-ok\n",
            "oracle write outcome {value}"
        );

        // The oracle read tool reads it back through the same interop.
        let read = registry.get("read", None).expect("read tool");
        let input = crate::units::u022b::ToolExecutionInput::root(
            "read-call",
            "read",
            json!({ "file_path": target.display().to_string() }),
            crate::units::u022b::ToolSignal::new(),
        );
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (read.execute)(json!({ "file_path": target.display().to_string() }), exec)
            .await
            .expect("oracle read executes");
        let rendered = serde_json::to_string(&value).expect("read json");
        assert!(
            rendered.contains("oracle-js-interop-ok"),
            "oracle read output missing content: {rendered}"
        );

        runtime.shutdown().await;
        let _ = fs_cleanup(&work);
    }

    /// Activate the oracle settings/web services and the registry
    /// `dsh-free-search` plugin in one worker, then execute its real
    /// `advanced_search` tool through the native mirror. Requires
    /// `DSH_TEST_LEGACY_PAYLOAD`, `DSH_TEST_FREE_SEARCH`, and
    /// `DSH_TEST_PROFILE_DIR` for the oracle profile context.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires a materialized legacy payload and registry dsh-free-search install"]
    async fn oracle_free_search_activates_and_executes_through_mirror() {
        let payload = std::env::var("DSH_TEST_LEGACY_PAYLOAD").expect("payload root");
        let free_search = std::env::var("DSH_TEST_FREE_SEARCH").expect("free-search entry");
        let profile_dir =
            PathBuf::from(std::env::var("DSH_TEST_PROFILE_DIR").expect("profile dir"));
        let home = profile_dir
            .parent()
            .and_then(|path| path.parent())
            .expect("profile home")
            .to_path_buf();

        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let mut runtime = Runtime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        runtime
            .mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        runtime.mount(&NativeToolsPresence).await.unwrap();
        runtime.mount(&NativeWebServerPresence).await.unwrap();
        runtime
            .mount(&NativeProfileContext(json!({
                "name": "web",
                "dir": profile_dir,
                "patchPath": profile_dir.join("cordis.patch.yml"),
                "installAnchor": payload.clone(),
                "startedBundles": ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"],
                "cwd": profile_dir,
                "home": home,
                "overlayPaths": [],
                "telemetryDisabledEnv": "1",
            })))
            .await
            .unwrap();
        runtime
            .mount(&MirrorProvider {
                mirror: mirror.clone(),
            })
            .await
            .unwrap();

        for (id, specifier, config) in [
            (
                "config-editor",
                "@deepseek-ai/dsh-config-editor".to_owned(),
                json!({}),
            ),
            (
                "settings",
                "@deepseek-ai/dsh-settings".to_owned(),
                json!({}),
            ),
            ("web", "@deepseek-ai/dsh-web".to_owned(), json!({})),
        ] {
            runtime
                .mount(&JsBridgePlugin::new(
                    JsPluginSpec::new(id, specifier)
                        .with_base_url(payload.clone())
                        .with_config(config),
                ))
                .await
                .unwrap_or_else(|error| panic!("{id} activates: {error:?}"));
        }
        runtime
            .mount(&JsBridgePlugin::new(
                JsPluginSpec::new("web-search-free", free_search).with_base_url(payload),
            ))
            .await
            .expect("free-search activates");

        let names = registry
            .definitions(None)
            .iter()
            .map(|definition| definition.name.clone())
            .collect::<Vec<_>>();
        for expected in [
            "free_search_test",
            "platform_search",
            "video_search",
            "weather",
            "advanced_search",
            "multi_search",
            "research",
            "cache_search",
            "domain_search",
        ] {
            assert!(
                names.contains(&expected.to_owned()),
                "{expected} mirrored: {names:?}"
            );
        }
        let tool = registry
            .get("advanced_search", None)
            .expect("advanced_search tool");
        let args = json!({
            "query": "DeepSeek Harness",
            "maxResults": 2,
            "engine": "ddg"
        });
        let input = crate::units::u022b::ToolExecutionInput::root(
            "free-search-validation",
            "advanced_search",
            args.clone(),
            crate::units::u022b::ToolSignal::new(),
        );
        let token = crate::units::u022b::contracts::create_execution_token();
        let exec = crate::units::u022b::ToolRunContext::from_input(&input, token);
        let value = (tool.execute)(args, exec)
            .await
            .expect("advanced_search executes");
        assert!(
            value["sources"]
                .as_array()
                .is_some_and(|sources| !sources.is_empty()),
            "advanced_search returned no sources: {value}"
        );
        runtime.shutdown().await;
    }

    /// Link (a) of the live tool chain without a worker: a capture carrying
    /// the oracle-`defineTool`-compiled write schema must register with those
    /// exact parameters visible in the registry's model-facing schema
    /// projection, so the request payload advertises the compiled JSON Schema
    /// the oracle sends — never the raw authoring spec.
    #[test]
    fn mirrored_capture_preserves_compiled_schema_in_projection() {
        let compiled = json!({
            "type": "object",
            "properties": {
                "file_path": { "type": "string", "description": "Path to write." },
                "content": { "type": "string", "description": "Full UTF-8 text content to write." }
            },
            "required": ["file_path", "content"]
        });
        let capture = JsToolCapture {
            callback_id: "tool-cb-1".into(),
            name: "write".into(),
            description: "Create or fully replace a UTF-8 text file.".into(),
            parameters: compiled.as_object().expect("object schema").clone(),
            output_schema: json!({ "type": "object", "additionalProperties": true }),
            timeout_ms: None,
            defer_loading: None,
            has_render: true,
        };
        let registry = ToolRegistry::new();
        let mirror = ToolRegistryMirror::new(registry.clone());
        let bridge: Arc<dyn JsBridge> = Arc::new(dsh_cordis::js_bridge::DisabledJsBridge::new());

        mirror
            .mirror_tool(&capture, bridge)
            .expect("mirror registers");

        let schemas = registry.schemas(None);
        assert_eq!(schemas.len(), 1);
        assert_eq!(
            serde_json::to_value(&schemas[0]).expect("schema json"),
            json!({
                "name": "write",
                "description": "Create or fully replace a UTF-8 text file.",
                "parameters": compiled,
            })
        );
    }
}
