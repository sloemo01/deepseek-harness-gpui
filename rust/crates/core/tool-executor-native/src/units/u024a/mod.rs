//! Native tool executor plugin for the mounting Agent, preset, or deployment scope.
//!
//! Ported from `packages/core/tool-executor-native/src/index.ts`. The executor
//! owns no scheduling machinery of its own: it is exactly the oracle
//! composition of the canonical staged [`ToolExecutionPipeline`] with
//! [`execute_tool_batch`], selected through the registry's `set_executor`
//! seam by [`apply`].

use std::sync::Arc;

use dsh_core_scope::units::u041a::ScopeKey;
use dsh_core_tools::units::u022a::{ToolExecutorRegistration, ToolRegistry};
use dsh_core_tools::units::u022b::{
    BoxFuture, HarnessError, ToolBatchError, ToolBatchInput, ToolBatchResult, ToolDefinition,
    ToolExecutor, ToolExecutionPipeline, ToolModelInput, execute_tool_batch, project_tool_schema,
};

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "native-tool-executor";

/// Default maximum parallel tool calls per batch when no override is configured.
pub const DEFAULT_MAX_PARALLEL_TOOL_CALLS: usize = 10;

type MaxParallel = Arc<dyn Fn() -> usize + Send + Sync>;

/// Executes visible capabilities directly and owns their complete batch
/// settlement, exactly the oracle `NativeToolExecutor`: a thin composition
/// over the canonical pipeline and batch scheduler.
pub struct NativeToolExecutor {
    pipeline: Arc<ToolExecutionPipeline>,
    max_parallel: MaxParallel,
}

impl NativeToolExecutor {
    /// Compose the native executor over the registry's canonical execution
    /// pipeline, as the oracle composes `new ToolExecutionPipeline(ctx)` over
    /// `ctx.tools`. `max_parallel` reads the executor's current validated
    /// limit when a batch carries no override.
    pub fn new(pipeline: Arc<ToolExecutionPipeline>, max_parallel: MaxParallel) -> Self {
        Self {
            pipeline,
            max_parallel,
        }
    }

    /// Compose over the registry's live execution source with the oracle
    /// default concurrency limit of 10.
    pub fn with_registry(registry: &ToolRegistry) -> Self {
        Self::new(
            Arc::new(registry.execution_pipeline()),
            Arc::new(|| DEFAULT_MAX_PARALLEL_TOOL_CALLS),
        )
    }
}

impl ToolExecutor for NativeToolExecutor {
    fn describe(&self, tools: &[Arc<ToolDefinition>]) -> ToolModelInput {
        ToolModelInput {
            schemas: tools
                .iter()
                .map(|definition| project_tool_schema(definition, false))
                .collect(),
            known_names: None,
        }
    }

    fn execute<'a>(
        &'a self,
        input: ToolBatchInput,
    ) -> BoxFuture<'a, Result<ToolBatchResult, ToolBatchError>> {
        Box::pin(async move {
            let max_parallel = self.max_parallel.clone();
            execute_tool_batch(input, self.pipeline.clone(), move || max_parallel()).await
        })
    }
}

/// Select native execution in the mounting scope, exactly as the oracle
/// `apply(ctx)` selects `new NativeToolExecutor(ctx)` through
/// `ctx.tools.setExecutor(...)`. An unscoped (`None`) selection is the
/// deployment default. The returned registration retires the executor on
/// drop without falling through to a different executor.
pub fn apply(
    registry: &ToolRegistry,
    scope: Option<ScopeKey>,
) -> Result<ToolExecutorRegistration, HarnessError> {
    registry.set_executor(scope, Arc::new(NativeToolExecutor::with_registry(registry)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core_tools::units::u022b::{
        ContentBlock, DefineToolOptions, ToolSignal, define_tool,
    };
    use dsh_prelude::serde_json::json;

    fn echo_registry() -> (ToolRegistry, dsh_core_tools::units::u022a::ToolRegistration) {
        let registry = ToolRegistry::new();
        let definition = define_tool(DefineToolOptions {
            name: "echo".into(),
            description: "Echo text".into(),
            parameters: json!({
                "text": { "type": "string", "required": true }
            }),
            output_schema: json!({ "type": "string" }),
            render: Arc::new(|_args, value| {
                Ok(vec![ContentBlock::Text {
                    extra: Default::default(),
                    text: value.as_str().expect("validated string").to_owned(),
                }])
            }),
            presentation_meta: None,
            defer_loading: None,
            timeout_ms: None,
            is_concurrency_safe: Some(Arc::new(|_| true)),
            execute: Arc::new(|args, _exec| {
                Box::pin(async move { Ok(args.get("text").cloned().expect("validated text")) })
            }),
            project_content: None,
            finalize_content: None,
            present_call: None,
            present_result: None,
        })
        .expect("echo definition");
        let registration = registry
            .register(Arc::new(definition))
            .expect("register echo");
        (registry, registration)
    }

    #[test]
    fn describe_projects_visible_definitions_without_callbacks() {
        let (registry, _echo) = echo_registry();
        let executor = NativeToolExecutor::with_registry(&registry);
        let input = executor.describe(&registry.definitions(None));
        assert_eq!(input.schemas.len(), 1);
        assert_eq!(input.schemas[0].name, "echo");
    }

    #[dsh_prelude::tokio::test]
    async fn apply_selects_native_execution_and_settles_batches_in_model_order() {
        let (registry, _echo) = echo_registry();
        let registration = apply(&registry, None).expect("apply native executor");
        let input = ToolBatchInput::new(
            vec![
                dsh_core_tools::units::u022b::ToolCallBlock::new("c1", "echo", "{\"text\":\"a\"}"),
                dsh_core_tools::units::u022b::ToolCallBlock::new("c2", "echo", "{\"text\":\"b\"}"),
            ],
            ToolSignal::new(),
        );
        let result = registry.execute_batch(input).await.expect("batch settles");
        let ids: Vec<&str> = result
            .results
            .iter()
            .map(|result| result.call_id.as_str())
            .collect();
        assert_eq!(ids, vec!["c1", "c2"]);
        drop(registration);
    }

    #[dsh_prelude::tokio::test]
    async fn retired_executor_selection_becomes_unavailable_without_falling_through() {
        let (registry, _echo) = echo_registry();
        let mut registration = apply(&registry, None).expect("apply native executor");
        registration.dispose();
        let error = match registry.select_executor(None) {
            Ok(_) => panic!("retired selection is unavailable"),
            Err(error) => error,
        };
        assert_eq!(
            error.code.as_deref(),
            Some(dsh_core_tools::units::u022b::TOOL_EXECUTOR_UNAVAILABLE)
        );
    }

    #[test]
    fn only_one_executor_may_register_in_each_scope() {
        let (registry, _echo) = echo_registry();
        let _first = apply(&registry, None).expect("first executor");
        let error = apply(&registry, None).expect_err("second executor rejected");
        assert_eq!(
            error.message,
            "Only one tool executor may be registered in each scope"
        );
    }
}
