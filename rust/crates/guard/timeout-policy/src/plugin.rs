//! Cordis plugin binding for the cooperative tool-call timeout policy.
//!
//! Port of `packages/guard/timeout-policy/src/index.ts` `apply()`: the row owns
//! no configuration. It installs one `tools/execute` listener on the live tool
//! registry the activation sees, and withdraws it when the activation ends, so
//! a disposed row stops wrapping dispatches. Everything the listener decides is
//! the unit's ([`crate::units::u042a`]); this module only binds it.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::ExecuteListener;
use dsh_prelude::anyhow::{self, anyhow};
use dsh_prelude::async_trait;

use crate::units::u042a::TimeoutExecuteListener;
use crate::units::u042a::{INJECT, PLUGIN_NAME};

/// The one service the row injects, matching `export const inject = ['tools']`.
pub const TOOLS_SERVICE: &str = INJECT[0];

/// Zero-configuration enforcer bound to the live `tools` registry.
pub struct TimeoutEnforcerPlugin;

impl TimeoutEnforcerPlugin {
    pub const fn new() -> Self {
        Self
    }
}

impl Default for TimeoutEnforcerPlugin {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Plugin for TimeoutEnforcerPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        let registry = ctx
            .get::<ToolRegistry>(TOOLS_SERVICE)
            .ok_or_else(|| anyhow!("{PLUGIN_NAME} requires injected service {TOOLS_SERVICE}"))?;
        let listener: Arc<ExecuteListener> = Arc::new(TimeoutExecuteListener::new(registry.clone()));
        registry.add_execute_listener(listener.clone());
        ctx.effect(move || async move {
            registry.remove_execute_listener(&listener);
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core_tools::units::u022b::{
        ContentBlock, DefineToolOptions, ToolDefinition, ToolExecutionInput, ToolExecutionResult,
        ToolSignal, define_tool,
    };
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::{Value, json};
    use std::sync::Mutex;

    /// Publishes the registry as the `tools` service, as the host composition does.
    struct ToolsProvider {
        registry: Arc<ToolRegistry>,
    }

    #[async_trait]
    impl Plugin for ToolsProvider {
        fn name(&self) -> &'static str {
            "tools-provider"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide(TOOLS_SERVICE, self.registry.clone())?;
            Ok(())
        }
    }

    fn tool(
        name: &str,
        timeout_ms: Option<f64>,
        execute: impl Fn(ToolRunContextAlias) -> BoxFutureAlias + Send + Sync + 'static,
    ) -> Arc<ToolDefinition> {
        Arc::new(
            define_tool(DefineToolOptions {
                name: name.into(),
                description: name.into(),
                parameters: json!({}),
                output_schema: json!({"type": "object", "additionalProperties": true}),
                render: Arc::new(|_, _| Ok(vec![ContentBlock::text_block("ok")])),
                presentation_meta: None,
                defer_loading: None,
                timeout_ms,
                is_concurrency_safe: None,
                execute: Arc::new(move |_args: Value, exec| execute(exec)),
                project_content: None,
                finalize_content: None,
                present_call: None,
                present_result: None,
            })
            .expect("valid tool definition"),
        )
    }

    type ToolRunContextAlias = dsh_core_tools::units::u022b::ToolRunContext;
    type BoxFutureAlias =
        dsh_core_tools::units::u022b::BoxFuture<'static, Result<Value, dsh_core_tools::units::u022b::HarnessError>>;

    async fn execute(registry: &ToolRegistry, name: &str, signal: ToolSignal) -> ToolExecutionResult {
        registry
            .execute_input(ToolExecutionInput::root("call-1", name, json!({}), signal))
            .await
    }

    #[tokio::test]
    async fn wraps_the_live_registry_and_shutdown_withdraws_the_wrapper() {
        let registry = Arc::new(ToolRegistry::new());
        let seen: Arc<Mutex<Option<ToolSignal>>> = Arc::default();
        let captured = seen.clone();
        let _kept = registry
            .register(tool("fast", Some(10_000.0), move |exec| {
                *captured.lock().unwrap() = Some(exec.signal());
                Box::pin(async { Ok(json!({"ok": true})) })
            }))
            .expect("registered");

        let mut runtime = Runtime::new();
        runtime
            .mount(&ToolsProvider {
                registry: registry.clone(),
            })
            .await
            .expect("tools service");
        runtime
            .mount(&TimeoutEnforcerPlugin::new())
            .await
            .expect("timeout policy");

        let upstream = ToolSignal::new();
        let result = execute(&registry, "fast", upstream.clone()).await;
        assert!(!result.is_error);
        let derives = seen.lock().unwrap().clone().expect("tool body ran");
        assert!(
            !derives.same_as(&upstream),
            "dispatch sees the derived deadline signal"
        );

        runtime.shutdown().await;
        let result = execute(&registry, "fast", upstream.clone()).await;
        assert!(!result.is_error);
        let caller = seen.lock().unwrap().clone().expect("tool body ran");
        assert!(
            caller.same_as(&upstream),
            "after disposal the caller signal reaches dispatch untouched"
        );
    }

    #[tokio::test]
    async fn a_declared_deadline_replaces_a_cooperative_result_with_tool_timeout() {
        let registry = Arc::new(ToolRegistry::new());
        let _kept = registry
            .register(tool("slow", Some(20.0), |exec| {
                Box::pin(async move {
                    exec.signal().wait().await;
                    Ok(json!({"stopped": true}))
                })
            }))
            .expect("registered");

        let mut runtime = Runtime::new();
        runtime
            .mount(&ToolsProvider {
                registry: registry.clone(),
            })
            .await
            .expect("tools service");
        runtime
            .mount(&TimeoutEnforcerPlugin::new())
            .await
            .expect("timeout policy");

        let result = execute(&registry, "slow", ToolSignal::new()).await;
        let value = dsh_prelude::serde_json::to_value(&result).expect("serializes");
        assert_eq!(value["isError"], json!(true));
        assert_eq!(
            value["error"]["info"]["code"],
            json!(crate::units::u042a::TOOL_TIMEOUT)
        );
        assert_eq!(
            value["error"]["message"],
            json!("tool call timed out after 20ms")
        );
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn an_unbudgeted_tool_is_delegated_unchanged() {
        let registry = Arc::new(ToolRegistry::new());
        let seen: Arc<Mutex<Option<ToolSignal>>> = Arc::default();
        let captured = seen.clone();
        let _kept = registry
            .register(tool("probe", None, move |exec| {
                *captured.lock().unwrap() = Some(exec.signal());
                Box::pin(async { Ok(json!({"ok": true})) })
            }))
            .expect("registered");

        let mut runtime = Runtime::new();
        runtime
            .mount(&ToolsProvider {
                registry: registry.clone(),
            })
            .await
            .expect("tools service");
        runtime
            .mount(&TimeoutEnforcerPlugin::new())
            .await
            .expect("timeout policy");

        let upstream = ToolSignal::new();
        assert!(!execute(&registry, "probe", upstream.clone()).await.is_error);
        let caller = seen.lock().unwrap().clone().expect("tool body ran");
        assert!(caller.same_as(&upstream));
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_missing_tools_service_fails_loud() {
        let mut runtime = Runtime::new();
        let error = runtime
            .mount(&TimeoutEnforcerPlugin::new())
            .await
            .expect_err("the row needs the injected registry");
        assert!(
            format!("{error:#}").contains("timeout-policy requires injected service tools"),
            "{error:#}"
        );
    }
}
