//! `PtcExecutor` (`packages/core/tool-executor-ptc/src/index.ts`): the only
//! directly callable tool is the reserved `run_code` transport; every other
//! visible tool is reachable from inside a program.

use std::sync::{Arc, OnceLock};

use dsh_core_agent::Agent;
use dsh_core_scope::units::u041a::ScopeKey;
use dsh_core_tools::units::u022a::{ToolExecutorRegistration, ToolRegistry};
use dsh_core_tools::units::u022b::{
    BoxFuture, HarnessError, RUN_CODE_NAME, ToolBatchError, ToolBatchInput, ToolBatchResult,
    ToolDefinition, ToolExecutionPipeline, ToolExecutionSource, ToolExecutor, ToolModelInput,
    ToolPromptSection, ToolPromptSectionText, ToolRunContext, ToolSchema, execute_tool_batch,
    project_tool_schema, tool_not_found_error,
};
use dsh_prelude::serde_json::{Map, Value};
use dsh_ptc_runtime_ptc_runtime::units::u107b::PtcProgramFormat as RuntimeFormat;

use crate::calls::{PtcCalls, code_reset_failed};
use crate::dispatch_log::PtcDispatchLogHooks;
use crate::run_code::{PtcHost, RunCodeConfig, RunCodeEnvironment, create_run_code_transport};
use crate::units::u035b::{PtcProgramFormat, ToolSdkSchema, omit_sandbox_parameters, render_tools_sdk};

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "ptc-tool-executor";

/// Order of the `tools:ptc-only` section (`PTC_ONLY_ORDER` in the system-prompt crate).
pub const PTC_ONLY_SECTION_ORDER: f64 = 800.0;
/// Order of the `tools:sdk` section (`TOOLS_SDK_ORDER` in the system-prompt crate).
pub const TOOLS_SDK_SECTION_ORDER: f64 = 5000.0;

const PTC_ONLY_INSTRUCTION: &str = "`run_code` is the only tool you can call directly — a tool call naming any other tool fails. Reach every tool the SDK declares below from inside the program.";

/// Resolves `run_code` to the transport and rejects direct calls to anything else.
struct PtcSource {
    base: Arc<dyn ToolExecutionSource>,
    transport: Arc<OnceLock<Arc<ToolDefinition>>>,
}

impl ToolExecutionSource for PtcSource {
    fn get(
        &self,
        name: &str,
        agent: Option<&Agent>,
        tool_set: Option<&dsh_core_tools::units::u022b::ResolvedToolSet>,
    ) -> Option<Arc<ToolDefinition>> {
        if name == RUN_CODE_NAME {
            return self.transport.get().cloned();
        }
        self.base.get(name, agent, tool_set)
    }

    fn reject(&self, name: &str, nested: bool) -> Option<HarnessError> {
        (!nested && name != RUN_CODE_NAME).then(|| {
            tool_not_found_error(
                name,
                Some(&format!(
                    "only `{RUN_CODE_NAME}` is callable directly — call `{name}` from inside a `{RUN_CODE_NAME}` program instead"
                )),
            )
        })
    }
}

/// Runs programs whose nested tool calls use the shared guarded invocation pipeline.
pub struct PtcExecutor {
    pipeline: Arc<ToolExecutionPipeline>,
    transport: Arc<ToolDefinition>,
    sections: Vec<ToolPromptSection>,
    max_parallel: usize,
    host: Arc<dyn PtcHost>,
    calls: Arc<PtcCalls>,
    dispatch_log: Arc<PtcDispatchLogHooks>,
}

impl PtcExecutor {
    /// Compose the executor over `registry`'s visible definitions.
    ///
    /// # Errors
    /// Fails when `config` has a zero limit or the transport definition is invalid.
    pub fn new(
        registry: Arc<ToolRegistry>,
        host: Arc<dyn PtcHost>,
        config: RunCodeConfig,
    ) -> Result<Self, HarnessError> {
        config.validate()?;
        let slot: Arc<OnceLock<Arc<ToolDefinition>>> = Arc::new(OnceLock::new());
        let source_slot = slot.clone();
        let pipeline = Arc::new(registry.execution_pipeline_wrapping(move |base| {
            Arc::new(PtcSource { base, transport: source_slot })
        }));
        let visible = registry.clone();
        let visible_host = host.clone();
        let calls = PtcCalls::new();
        let dispatch_log = Arc::new(PtcDispatchLogHooks::new(registry.scope_graph()));
        let transport = Arc::new(create_run_code_transport(
            RUN_CODE_NAME,
            RunCodeEnvironment {
                host: host.clone(),
                pipeline: pipeline.clone(),
                visible_tools: Arc::new(move |exec: &ToolRunContext| {
                    let mut schemas = visible_schemas(&visible, exec);
                    if confines(visible_host.as_ref()) {
                        for schema in &mut schemas {
                            let mut parameters: Map<String, Value> = schema.parameters.clone().into();
                            if omit_sandbox_parameters(&mut parameters) {
                                schema.parameters = parameters.into();
                            }
                        }
                    }
                    schemas
                }),
                config,
                calls: calls.clone(),
                dispatch_log: dispatch_log.clone(),
                inspections: Default::default(),
            },
        )?);
        let _ = slot.set(transport.clone());
        let sdk_host = host.clone();
        let sections = vec![
            ToolPromptSection {
                name: "tools:ptc-only".into(),
                order: PTC_ONLY_SECTION_ORDER,
                interpolate: Some(false),
                text: ToolPromptSectionText::Static(PTC_ONLY_INSTRUCTION.into()),
            },
            ToolPromptSection {
                name: "tools:sdk".into(),
                order: TOOLS_SDK_SECTION_ORDER,
                interpolate: Some(false),
                text: ToolPromptSectionText::Dynamic(Arc::new(move |tools| {
                    render_sdk(sdk_host.as_ref(), tools)
                })),
            },
        ];
        Ok(Self {
            pipeline,
            transport,
            sections,
            max_parallel: config.max_parallel_sub_calls,
            host,
            calls,
            dispatch_log,
        })
    }

    /// `tools/ptc-dispatch-log` listeners; they shape only the durable `tool/ptc-dispatch` copy.
    pub fn dispatch_log(&self) -> &Arc<PtcDispatchLogHooks> {
        &self.dispatch_log
    }

    /// Call coordination, including the `sandbox/mode` abort.
    pub fn calls(&self) -> &Arc<PtcCalls> {
        &self.calls
    }

    /// Abort every program of `agent`'s Session, clear its retained environment, and
    /// queue a model-visible state-loss notice.
    ///
    /// # Errors
    /// Fails with `CODE_RESET_FAILED` when the runtime does not retain state or when
    /// cleanup or notice admission fails; programs stay blocked until a retry succeeds.
    pub async fn reset(&self, agent: &Arc<Agent>) -> Result<(), HarnessError> {
        let runtime = self.host.runtime()?;
        if !runtime.retains_state() {
            return Err(code_reset_failed("The PTC runtime does not retain an environment"));
        }
        let session_id = agent.session().id().to_string();
        let owner = self.calls.state_owner(&session_id);
        let notify_agent = agent.clone();
        self.calls
            .reset(
                &session_id,
                async move { runtime.release(&owner).await.map_err(|error| error.to_string()) },
                move || {
                    notify_agent
                        .inject_user_message(
                            "Program environment reset; retained variables cleared. Completed tool effects remain.",
                            "ptc-mode",
                        )
                        .map_err(|error| error.to_string())
                },
            )
            .await
            .map_err(|message| {
                code_reset_failed(format!(
                    "Program environment reset failed: {message}. State may not be cleared; retry the host reset before running more code."
                ))
            })
    }

    /// The reserved transport definition the model sees.
    pub fn transport(&self) -> &Arc<ToolDefinition> {
        &self.transport
    }
}

/// A program sees every tool in full, so it needs no list of the rare ones.
fn callable(name: &str) -> bool {
    name != RUN_CODE_NAME && name != dsh_llm_llm::more_tools::NAME
}

/// Definitions a program may call: the call's admitted set, else the agent's visible scope.
fn visible_schemas(registry: &ToolRegistry, exec: &ToolRunContext) -> Vec<ToolSchema> {
    let scope = exec.agent.as_ref().map(|agent| agent.scope_key());
    let mut definitions = exec
        .tool_set
        .as_ref()
        .map(|set| set.definitions_for(scope.as_ref()))
        .unwrap_or_default();
    if definitions.is_empty() {
        definitions = registry.definitions(scope);
    }
    definitions
        .iter()
        .filter(|definition| callable(&definition.name))
        .map(|definition| project_tool_schema(definition, true))
        .collect()
}

/// Whether programs run in the file sandbox, so only the program asks for wider access.
fn confines(host: &dyn PtcHost) -> bool {
    host.runtime().is_ok_and(|runtime| runtime.sandbox_mode().is_some())
}

fn render_sdk(host: &dyn PtcHost, tools: &[Arc<ToolDefinition>]) -> String {
    let confined = confines(host);
    let format = match host.runtime().map(|runtime| runtime.program_format()) {
        Ok(RuntimeFormat::Repl | RuntimeFormat::ScopedRepl) => PtcProgramFormat::Repl,
        Ok(RuntimeFormat::Script) => PtcProgramFormat::Script,
        Ok(RuntimeFormat::FunctionBody) | Err(_) => PtcProgramFormat::FunctionBody,
    };
    let schemas: Vec<ToolSdkSchema> = tools
        .iter()
        .filter(|definition| callable(&definition.name))
        .map(|definition| {
            let schema = project_tool_schema(definition, false);
            let mut parameters: Map<String, Value> = schema.parameters.into();
            if confined {
                omit_sandbox_parameters(&mut parameters);
            }
            ToolSdkSchema {
                name: schema.name,
                description: schema.description.into(),
                parameters: serde_json_object(parameters),
                output: definition.output.schema.clone(),
            }
        })
        .collect();
    render_tools_sdk(&schemas, format)
}

fn serde_json_object(map: dsh_prelude::serde_json::Map<String, dsh_prelude::serde_json::Value>) -> dsh_prelude::serde_json::Value {
    dsh_prelude::serde_json::Value::Object(map)
}

impl ToolExecutor for PtcExecutor {
    fn sections(&self) -> &[ToolPromptSection] {
        &self.sections
    }

    fn describe(&self, _tools: &[Arc<ToolDefinition>]) -> ToolModelInput {
        ToolModelInput {
            schemas: vec![project_tool_schema(&self.transport, false)],
            known_names: Some(vec![RUN_CODE_NAME.to_owned()]),
        }
    }

    fn execute<'a>(
        &'a self,
        input: ToolBatchInput,
    ) -> BoxFuture<'a, Result<ToolBatchResult, ToolBatchError>> {
        Box::pin(async move {
            let max_parallel = self.max_parallel;
            execute_tool_batch(input, self.pipeline.clone(), move || max_parallel).await
        })
    }
}

/// Select PTC execution in the mounting scope; `None` is the deployment default.
///
/// # Errors
/// Fails when the scope already has a live executor or the executor cannot be built.
pub fn apply(
    registry: &Arc<ToolRegistry>,
    scope: Option<ScopeKey>,
    host: Arc<dyn PtcHost>,
    config: RunCodeConfig,
) -> Result<ToolExecutorRegistration, HarnessError> {
    let executor = PtcExecutor::new(registry.clone(), host, config)?;
    registry.set_executor(scope, Arc::new(executor))
}
