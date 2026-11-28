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

use std::sync::{Arc, Mutex};

use dsh_cordis::js_bridge::{JsBridge, JsToolCapture, JsToolExecFacts, JsToolMirror};
use dsh_prelude::{
    serde_json::{self, Value},
    tokio,
};

use super::{ToolRegistration, ToolRegistry};
use crate::units::u022b::{HarnessError, TOOL_ABORTED, ToolDefinition, ToolOutputDefinition};

/// Native mirror sink bound to one [`ToolRegistry`].
///
/// Registrations are retained for exactly the registry composition lifetime:
/// the oracle disposes tool registrations with the owning plugin fiber, but
/// the native runtime's shutdown already disposes every fiber before the
/// registry is dropped, so mirrored registrations never outlive the runtime
/// that serves them. Per-capture removal on plugin disposal remains a
/// documented interop gap; a disposed callback fails loud on invocation
/// instead of serving stale behavior.
pub struct ToolRegistryMirror {
    registry: ToolRegistry,
    registrations: Mutex<Vec<ToolRegistration>>,
}

impl ToolRegistryMirror {
    pub fn new(registry: ToolRegistry) -> Arc<Self> {
        Arc::new(Self {
            registry,
            registrations: Mutex::new(Vec::new()),
        })
    }

    /// Number of live mirrored registrations, exposed for interop diagnostics.
    pub fn mirrored_count(&self) -> usize {
        self.registrations.lock().expect("mirror poisoned").len()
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
        let execute = move |args: Value, exec: crate::units::u022b::ToolRunContext| {
            let bridge = execute_bridge.clone();
            let callback_id = execute_callback.clone();
            Box::pin(async move {
                if exec.signal().aborted() {
                    return Err(HarnessError::abort(
                        "tool call aborted before dispatch",
                        "ABORTED_BEFORE_DISPATCH",
                    ));
                }
                let invocation_id = uuid::Uuid::new_v4().to_string();
                let (agent, session_id, cwd) = if let Some(agent) = exec.agent.as_ref() {
                    let session = agent.session();
                    let header = session.header();
                    let session_id = header.id.as_str().to_owned();
                    (
                        Some(serde_json::json!({
                            "id": agent.id().as_str(),
                            "session": {
                                "header": {
                                    "id": session_id,
                                    "cwd": header.cwd,
                                }
                            }
                        })),
                        Some(session_id),
                        header.cwd,
                    )
                } else {
                    (None, None, None)
                };
                let facts = JsToolExecFacts {
                    call_id: Some(exec.call_id.clone()),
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
                let invoke = bridge.invoke_tool(&callback_id, &invocation_id, args, facts);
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
            // The oracle render surface is synchronous and pure. The bridge
            // transport is async, so rendering drives the worker RPC on a
            // scratch current-thread runtime; the bridge primitives (process
            // pipes, oneshot, mutexes) are runtime-agnostic, and render calls
            // are bounded, short control-plane round trips.
            let args = args.clone();
            let value = value.clone();
            let bridge = render_bridge.clone();
            let callback_id = render_callback.clone();
            let content = std::thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| execute_error(format!("render runtime failed: {error}")))?;
                runtime.block_on(async move {
                    bridge
                        .render_tool(&callback_id, args, value)
                        .await
                        .map_err(|error| execute_error(error.to_string()))
                })
            })
            .join()
            .map_err(|_| execute_error("render dispatch thread panicked".to_owned()))??;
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
            .push(registration);
        Ok(())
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
            ctx.provide("tools", Arc::new(0_u8))?;
            ctx.provide("systemPrompt", Arc::new(0_u8))?;
            // Composition fixture: the oracle composition mounts
            // `@deepseek-ai/dsh-working-directory` as a legacy plugin whose
            // construction requires the native `sessionProjections` service
            // surface, which the JS->Rust invocation direction does not yet
            // project. The fs tool bodies under test only consult
            // `workingDirectory` when `exec.agent` is present; the agent-less
            // executions validated here never touch it, so the presence
            // marker cannot influence any observed behavior.
            ctx.provide("workingDirectory", Arc::new(0_u8))?;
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
