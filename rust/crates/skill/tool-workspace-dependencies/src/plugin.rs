//! Cordis face of `@deepseek-ai/dsh-tool-workspace-dependencies`.
//!
//! The oracle registers one read-only tool, `load_workspace_dependencies`, and
//! runs payload preparation on the first call. Nothing is copied, linked or
//! changed at load time; disposal waits for filesystem work already started
//! without observing its failure, exactly as the `ctx.effect` cleanup does.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::{
    ContentBlock, DefineToolOptions, GenericCallView, HarnessError, ToolCallKind, ToolCallView,
    ToolDefinition, ToolRunContext, define_tool,
};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};

use crate::units::u033c::{
    Config, TOOL_DESCRIPTION, TOOL_NAME, WorkspaceDependenciesTool, WorkspaceDependencyError,
    output_schema, parameters_schema, render_output_value,
};

/// Cordis plugin identity, matching `name` in the oracle.
pub const PLUGIN_NAME: &str = "tool-workspace-dependencies";

/// Registry the tool registers into, matching `inject` in the oracle.
pub const INJECT: [&str; 1] = ["tools"];

/// Service key of the tool registry.
pub const TOOLS_SERVICE_KEY: &str = "tools";

/// Call-presentation title, matching `presentCall` in the oracle.
pub const PRESENT_CALL_TITLE: &str = "Load workspace dependencies";

/// The tool's error name, matching the `WorkspaceDependencyError` class the
/// oracle throws from `execute`.
pub const ERROR_NAME: &str = "WorkspaceDependencyError";

fn harness_error(error: WorkspaceDependencyError) -> HarnessError {
    HarnessError::named(ERROR_NAME, error.message, error.code.as_str())
}

/// Build the model-facing `load_workspace_dependencies` definition over the
/// plugin's own tool handle, so one instance owns the cached preparation the
/// disposal effect waits for.
pub fn workspace_dependencies_tool_definition(
    tool: Arc<WorkspaceDependenciesTool>,
) -> Result<ToolDefinition, HarnessError> {
    let executed = tool.clone();
    define_tool(DefineToolOptions {
        name: TOOL_NAME.to_owned(),
        description: TOOL_DESCRIPTION.to_owned(),
        parameters: parameters_schema(),
        output_schema: output_schema(),
        render: Arc::new(|_args, value| Ok(vec![ContentBlock::text_block(render_output_value(value))])),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: None,
        execute: Arc::new(move |_args: Value, _exec: ToolRunContext| {
            let tool = executed.clone();
            Box::pin(async move {
                let dependencies = tool.execute().await.map_err(harness_error)?;
                dsh_prelude::serde_json::to_value(dependencies)
                    .map_err(|error| HarnessError::named(ERROR_NAME, error.to_string(), "WORKSPACE_DEPENDENCY_PREPARATION_FAILED"))
            })
        }),
        project_content: None,
        finalize_content: None,
        present_call: Some(Arc::new(|_args| {
            Some(ToolCallView::Generic(GenericCallView {
                title: PRESENT_CALL_TITLE.to_owned(),
                kind: Some(ToolCallKind::Read),
                ..GenericCallView::default()
            }))
        })),
        present_result: None,
    })
}

/// Mounts `load_workspace_dependencies` for one payload location.
pub struct WorkspaceDependenciesPlugin {
    tool: Arc<WorkspaceDependenciesTool>,
}

impl WorkspaceDependenciesPlugin {
    /// Construct the row, rejecting relative payload paths at load time as the
    /// oracle's `apply` does.
    pub fn new(config: Config) -> Result<Self, String> {
        Ok(Self {
            tool: Arc::new(WorkspaceDependenciesTool::new(config)?),
        })
    }

    /// The tool handle this row owns.
    pub fn tool(&self) -> Arc<WorkspaceDependenciesTool> {
        self.tool.clone()
    }
}

#[async_trait]
impl Plugin for WorkspaceDependenciesPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let tools = ctx
            .get::<ToolRegistry>(TOOLS_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{PLUGIN_NAME} requires the `tools` service"))?;
        let definition = workspace_dependencies_tool_definition(self.tool.clone())
            .map_err(|error| anyhow!("{}", error.message))?;
        let registration = tools
            .register_in_context(ctx, Arc::new(definition))
            .map_err(|error| anyhow!("{}", error.message))?;
        // Disposal only waits for filesystem work to settle; its failure stays
        // with the call that observed it.
        let tool = self.tool.clone();
        ctx.effect(move || async move {
            drop(registration);
            tool.settle().await;
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u033c::{
        PYTHON_DISTRIBUTIONS_DESCRIPTION, PRESENT_CALL_CARD, PRESENT_CALL_KIND, render_output,
    };
    use dsh_core_tools::units::u022b::project_tool_schema;
    use dsh_prelude::serde_json::json;
    use std::path::PathBuf;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future)
    }

    fn absolute(name: &str) -> PathBuf {
        std::env::temp_dir().join(name)
    }

    fn config() -> Config {
        Config {
            source: absolute("payload").to_string_lossy().into_owned(),
            root: None,
        }
    }

    fn definition() -> Result<ToolDefinition, HarnessError> {
        workspace_dependencies_tool_definition(Arc::new(
            WorkspaceDependenciesTool::new(config()).expect("absolute payload"),
        ))
    }

    #[test]
    fn the_definition_pins_the_registered_tool_contract() {
        let definition = definition().unwrap();
        assert_eq!(definition.name, "load_workspace_dependencies");
        assert_eq!(
            definition.description,
            "Get absolute paths to bundled Python and library directories, plus bundled Python \
             distribution versions. Node.js and pnpm paths are included when the payload provides \
             them. Python includes numpy, pandas, python-docx, python-pptx, openpyxl, Pillow, lxml, \
             and XlsxWriter. Use these libraries for Office files unless the user or workspace \
             instructions select another environment. When Node.js and pnpm paths are returned, run \
             pnpm with that Node executable and pnpm script path. This does not change PATH or \
             package-manager settings."
        );
        // `parameters: {}` compiles to an implicit open object with no
        // properties, not to an absent schema.
        assert_eq!(
            definition.parameters,
            json!({"type": "object", "properties": {}})
                .as_object()
                .cloned()
                .unwrap()
        );
        let schema = definition.schema();
        assert_eq!(
            schema.parameters,
            json!({"type": "object", "properties": {}})
                .as_object()
                .cloned()
                .unwrap()
                .into()
        );
        let output = definition.output.schema;
        assert_eq!(output["type"], "object");
        assert_eq!(output["additionalProperties"], false);
        let mut required: Vec<&str> = output["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry.as_str().unwrap())
            .collect();
        required.sort_unstable();
        assert_eq!(required, ["python", "pythonDistributions", "pythonPackages"]);
        assert_eq!(output["properties"]["python"]["type"], "string");
        assert_eq!(output["properties"]["node"]["type"], "string");
        assert_eq!(output["properties"]["pnpm"]["type"], "string");
        assert_eq!(output["properties"]["pythonPackages"]["type"], "string");
        assert_eq!(output["properties"]["nodePackages"]["type"], "string");
        assert_eq!(
            output["properties"]["pythonDistributions"]["description"],
            PYTHON_DISTRIBUTIONS_DESCRIPTION
        );
        assert_eq!(
            output["properties"]["pythonDistributions"]["additionalProperties"],
            true
        );
    }

    #[test]
    fn the_definition_presents_the_call_as_a_read_card() {
        let definition = definition().unwrap();
        let present = definition.present_call.expect("presentCall is registered");
        assert_eq!(
            dsh_prelude::serde_json::to_value(present(&json!({}))).unwrap(),
            json!({"card": PRESENT_CALL_CARD, "title": PRESENT_CALL_TITLE, "kind": PRESENT_CALL_KIND})
        );
    }

    #[test]
    fn the_renderer_emits_two_space_json_in_declaration_order() {
        let definition = definition().unwrap();
        let value = json!({
            "python": "/runtime/dependencies/python/bin/python3",
            "node": "/runtime/dependencies/node/bin/node",
            "pnpm": "/runtime/dependencies/pnpm/bin/pnpm.mjs",
            "pythonPackages": "/runtime/dependencies/python/lib/python3.12/site-packages",
            "nodePackages": "/runtime/dependencies/node/node_modules",
            "pythonDistributions": {"numpy": "2.3.1"},
        });
        let blocks = (definition.output.render)(&json!({}), &value).unwrap();
        assert_eq!(
            blocks,
            vec![ContentBlock::text_block(
                "{\n  \"python\": \"/runtime/dependencies/python/bin/python3\",\n  \"node\": \
                 \"/runtime/dependencies/node/bin/node\",\n  \"pnpm\": \
                 \"/runtime/dependencies/pnpm/bin/pnpm.mjs\",\n  \"pythonPackages\": \
                 \"/runtime/dependencies/python/lib/python3.12/site-packages\",\n  \
                 \"nodePackages\": \"/runtime/dependencies/node/node_modules\",\n  \
                 \"pythonDistributions\": {\n    \"numpy\": \"2.3.1\"\n  }\n}"
            )]
        );
    }

    #[test]
    fn the_renderer_omits_absent_optional_fields_and_empty_distributions() {
        let definition = definition().unwrap();
        let blocks = (definition.output.render)(
            &json!({}),
            &json!({
                "python": "/p/python3",
                "pythonPackages": "/p/site-packages",
                "pythonDistributions": {},
            }),
        )
        .unwrap();
        assert_eq!(
            blocks,
            vec![ContentBlock::text_block(
                "{\n  \"python\": \"/p/python3\",\n  \"pythonPackages\": \"/p/site-packages\",\n  \
                 \"pythonDistributions\": {}\n}"
            )]
        );
    }

    #[test]
    fn a_relative_payload_source_fails_at_load() {
        let relative = Config {
            source: "payload".to_owned(),
            root: None,
        };
        assert_eq!(
            WorkspaceDependenciesPlugin::new(relative).err(),
            Some("workspace dependencies: source and root must be absolute paths".to_owned())
        );
        assert!(definition().is_ok());
    }

    #[test]
    fn mounting_registers_the_tool_and_disposal_removes_it() {
        let mut runtime = dsh_cordis::Runtime::new();
        block_on(async {
            runtime.mount(&ToolsProvider).await.unwrap();
            runtime
                .mount(&WorkspaceDependenciesPlugin::new(config()).unwrap())
                .await
                .unwrap();
            let tools = runtime.get::<ToolRegistry>(TOOLS_SERVICE_KEY).unwrap();
            let registered = tools.get(TOOL_NAME, None).expect("tool registered");
            assert_eq!(registered.name, TOOL_NAME);
            assert_eq!(
                project_tool_schema(&registered, false).description,
                TOOL_DESCRIPTION
            );
            runtime.shutdown().await;
            assert!(tools.get(TOOL_NAME, None).is_none());
        });
    }

    struct ToolsProvider;

    #[async_trait]
    impl Plugin for ToolsProvider {
        fn name(&self) -> &'static str {
            "tools-provider"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(TOOLS_SERVICE_KEY, Arc::new(ToolRegistry::new()))?;
            Ok(())
        }
    }

    #[test]
    fn a_missing_tools_service_fails_loudly() {
        let mut runtime = dsh_cordis::Runtime::new();
        let failure = block_on(runtime.mount(&WorkspaceDependenciesPlugin::new(config()).unwrap()))
            .unwrap_err();
        assert!(
            format!("{failure:#}").contains("requires the `tools` service"),
            "{failure:#}"
        );
    }

    #[test]
    fn a_typed_failure_keeps_the_oracle_error_name_and_code() {
        let failure = harness_error(crate::units::u033c::WorkspaceDependencyError::new(
            "primary runtime: runtime.json is missing",
            crate::units::u033c::WorkspaceDependencyErrorCode::InvalidPayload,
            None,
            None,
        ));
        assert_eq!(failure.name.as_deref(), Some(ERROR_NAME));
        assert_eq!(
            failure.code.as_deref(),
            Some("WORKSPACE_DEPENDENCY_INVALID_PAYLOAD")
        );
        assert_eq!(failure.message, "primary runtime: runtime.json is missing");
    }

    #[test]
    fn typed_rendering_matches_the_declaration_order_renderer() {
        let dependencies = crate::units::u033c::WorkspaceDependencies {
            python: "/p/python3".to_owned(),
            node: None,
            pnpm: None,
            python_packages: "/p/site-packages".to_owned(),
            node_packages: None,
            python_distributions: [("openpyxl".to_owned(), "3.1.5".to_owned())]
                .into_iter()
                .collect(),
        };
        let rendered = render_output(&dependencies);
        assert!(rendered.starts_with("{\n  \"python\": \"/p/python3\","), "{rendered}");
        assert!(
            rendered.contains("\n  \"pythonDistributions\": {\n    \"openpyxl\": \"3.1.5\"\n  }"),
            "{rendered}"
        );
        assert!(!rendered.contains("node"), "{rendered}");
    }
}
