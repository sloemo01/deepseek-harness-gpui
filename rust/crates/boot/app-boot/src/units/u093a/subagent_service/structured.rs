//! Structured answers of local children: the `structured_output` tool on one
//! child's scope, the prompt text that demands it, and the closing of the child
//! to further work once a value was accepted.
use super::*;
use dsh_core_system_prompt::units::u042a::render::STRUCTURED_OUTPUT_ORDER;
use dsh_core_system_prompt::units::u042a::{PromptSection, RegistrationDisposer};
use dsh_core_tools::units::u022a::{ToolRegistration, ToolRegistry, validate_json_schema_value};
use dsh_core_tools::units::u022b::{
    HarnessError, ToolDefinition, ToolExecutionResult, ToolGuard, ToolGuardDenial,
    ToolOutputDefinition, ToolResultObserver, ToolRunContext, tool_args_error,
};
use dsh_prelude::futures::future::BoxFuture;
use dsh_subagent_subagent::units::u021a::{
    STRUCTURED_OUTPUT_INSTRUCTION, STRUCTURED_OUTPUT_RECORDED_TEXT, STRUCTURED_OUTPUT_TOOL,
    StructuredAttachment,
};
use std::sync::Weak;

const DESCRIPTION: &str = "Report your final structured result. Call this exactly once, when your answer is complete; the arguments must match this tool's parameter schema exactly.";

/// One child's capture. Dropping it withdraws the tool and the prompt text.
pub(super) struct StructuredRun {
    capture: StructuredAttachment,
    _tool: ToolRegistration,
    section: RegistrationDisposer,
}

impl Drop for StructuredRun {
    fn drop(&mut self) {
        self.section.dispose();
    }
}

impl StructuredRun {
    /// `schema` has passed `assert_object_json_schema`.
    pub(super) fn attach(
        composition: &TurnCompositionServices,
        scope: ScopeKey,
        schema: &Value,
    ) -> Result<Self, String> {
        let capture = StructuredAttachment::new();
        let tool = composition
            .tool_registry
            .register_scoped(scope, definition(schema, capture.clone())?)
            .map_err(|error| error.message)?;
        let section = composition
            .system_prompt
            .section_until_disposed(
                Some(scope),
                PromptSection::static_text(
                    format!("tool:{STRUCTURED_OUTPUT_TOOL}"),
                    STRUCTURED_OUTPUT_ORDER,
                    STRUCTURED_OUTPUT_INSTRUCTION,
                ),
            )
            .map_err(|error| error.to_string())?;
        Ok(Self { capture, _tool: tool, section })
    }

    pub(super) fn captured(&self) -> Option<Value> {
        self.capture.captured()
    }

    pub(super) fn accepts_input(&self) -> bool {
        self.capture.accepts_input()
    }
}

fn definition(schema: &Value, capture: StructuredAttachment) -> Result<Arc<ToolDefinition>, String> {
    let parameters = schema.as_object().cloned().ok_or("output schema must be an object")?;
    let schema = schema.clone();
    Ok(Arc::new(ToolDefinition {
        name: STRUCTURED_OUTPUT_TOOL.into(),
        description: DESCRIPTION.into(),
        parameters,
        defer_loading: None,
        timeout_ms: None,
        output: ToolOutputDefinition {
            schema: json!({
                "type": "object",
                "properties": { "recorded": { "type": "boolean", "const": true } },
                "required": ["recorded"],
                "additionalProperties": false,
            }),
            render: Arc::new(|_, _| {
                Ok(vec![ContentBlock::Text {
                    text: STRUCTURED_OUTPUT_RECORDED_TEXT.into(),
                    extra: Default::default(),
                }])
            }),
            presentation_meta: None,
        },
        execute: Arc::new(move |args, exec: ToolRunContext| {
            let violations = validate_json_schema_value(&schema, &args, "value");
            let outcome = if violations.is_empty() {
                let idle = exec
                    .agent
                    .as_ref()
                    .is_none_or(|agent| !agent.inbox_state().has_pending());
                capture
                    .stage(exec.token, args, idle)
                    .map(|()| {
                        exec.conclude_turn();
                        json!({ "recorded": true })
                    })
                    .map_err(|error| {
                        HarnessError::named("SubagentError", error.message, "STRUCTURED_OUTPUT_PENDING_INPUT")
                    })
            } else {
                Err(tool_args_error(&violations))
            };
            Box::pin(async move { outcome })
        }),
        project_content: None,
        finalize_content: None,
        is_concurrency_safe: None,
        present_call: None,
        present_result: None,
    }))
}

/// Commits captures and closes children for every pipeline of the registry.
struct Policy(Weak<NativeSubagentService>);

impl Policy {
    fn capture(&self, exec: &ToolRunContext) -> Option<StructuredAttachment> {
        let record = self.0.upgrade()?.record_of(exec.agent.as_ref()?)?;
        Some(record.structured.as_ref()?.capture.clone())
    }
}

impl ToolGuard for Policy {
    fn check(&self, exec: &ToolRunContext) -> Option<ToolGuardDenial> {
        let reason = self.capture(exec)?.guard_reason(&exec.name)?;
        Some(ToolGuardDenial { reason, info: None })
    }
}

impl ToolResultObserver for Policy {
    fn observe(
        &self,
        exec: &ToolRunContext,
        result: &ToolExecutionResult,
    ) -> BoxFuture<'static, Result<(), HarnessError>> {
        if let Some(capture) = self.capture(exec) {
            if exec.name == STRUCTURED_OUTPUT_TOOL {
                capture.finish_structured_execution(exec.token, exec.parent, result.is_error);
            } else {
                capture.finish_enclosing_execution(exec.token, result.is_error);
            }
        }
        Box::pin(async { Ok(()) })
    }
}

pub(super) fn install(tools: &ToolRegistry, service: &Arc<NativeSubagentService>) {
    let policy = Arc::new(Policy(Arc::downgrade(service)));
    tools.add_guard(policy.clone());
    tools.add_result_observer(policy);
}

#[cfg(test)]
mod tests {
    use super::super::tests::service_with_model;
    use super::*;
    use dsh_core_agent_loop::{
        Cancellation, Failure, FinishReason, ModelAdapter, ModelRequest, ModelRoute, ModelStream,
        PreparedModel, StreamChunk,
    };
    use dsh_prelude::futures::{StreamExt, stream};
    use dsh_prelude::tokio;

    /// Sends one scripted call per step, then plain text.
    #[derive(Clone)]
    struct Script {
        calls: Arc<Mutex<std::collections::VecDeque<(&'static str, Value)>>>,
        seen: Arc<Mutex<Vec<String>>>,
    }

    struct Prepared(ModelRoute, Script);

    #[async_trait]
    impl ModelAdapter for Script {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(Prepared(route.clone(), self.clone())))
        }
    }

    impl PreparedModel for Prepared {
        fn route(&self) -> &ModelRoute {
            &self.0
        }

        fn stream(
            self: Box<Self>,
            request: ModelRequest,
            _signal: Cancellation,
        ) -> Result<ModelStream, Failure> {
            let messages = request.messages.iter().map(|entry| &entry.message).collect::<Vec<_>>();
            self.1.seen.lock().unwrap().push(format!("{:?} {messages:?}", request.header.tools));
            let call = self.1.calls.lock().unwrap().pop_front();
            let (chunk, reason) = match call {
                Some((name, arguments)) => (
                    StreamChunk::ToolCallDelta {
                        index: 0,
                        id: dsh_prelude::uuid::Uuid::new_v4().to_string().into(),
                        name: Some(name.to_owned()),
                        arguments_delta: arguments.to_string(),
                    },
                    FinishReason::ToolCalls,
                ),
                None => (
                    StreamChunk::TextDelta { index: 0, text: "plain".into() },
                    FinishReason::Stop,
                ),
            };
            let finish = StreamChunk::Finish { reason, replay_state: None };
            Ok(stream::iter([Ok(chunk), Ok(finish)]).boxed())
        }
    }

    fn script(calls: impl IntoIterator<Item = (&'static str, Value)>) -> Script {
        Script { calls: Arc::new(Mutex::new(calls.into_iter().collect())), seen: Arc::default() }
    }

    fn request(delivery: &str) -> Value {
        json!({
            "provider": "spawn", "prompt": "count", "label": "Count", "delivery": delivery,
            "outputSchema": {
                "type": "object", "properties": { "n": { "type": "integer" } },
                "required": ["n"], "additionalProperties": false,
            },
        })
    }

    #[tokio::test]
    async fn the_accepted_call_is_the_answer_and_ends_the_child() {
        let home = tempfile::tempdir().unwrap();
        let model = script([
            (STRUCTURED_OUTPUT_TOOL, json!({ "n": "three" })),
            (STRUCTURED_OUTPUT_TOOL, json!({ "n": 3 })),
        ]);
        let (service, parent) = service_with_model(home.path(), Arc::new(model.clone())).await;
        let before = parent.session().len();
        let receipt = service.start_activation(parent.clone(), request("caller")).await.unwrap();
        let id = receipt["id"].as_str().unwrap();
        let result = service.activation_result(id).await.unwrap();
        assert_eq!(result["structured"], json!({ "n": 3 }), "{result}");
        assert_eq!(result["stopReason"], "completed");
        // The first call was refused in the same turn and the accepted one ended it.
        let seen = model.seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 2);
        assert!(seen.iter().all(|sent| sent.contains(STRUCTURED_OUTPUT_TOOL)
            && sent.contains("only the tool call counts as your result")));
        let refused = service.send_message(parent.clone(), id, json!("more")).await.unwrap_err();
        assert!(refused.contains("has submitted its structured result"), "{refused}");
        // The caller reads the answer itself; the parent's chat only lists the child.
        let added = parent.events().iter().skip(before).map(|e| e.kind.clone()).collect::<Vec<_>>();
        assert_eq!(added, ["subagent/catalog"]);
        let tools = &service.turn_composition.tool_registry;
        assert!(tools.get(STRUCTURED_OUTPUT_TOOL, None).is_none());
        let scope = service.exact_live_by_id(id).unwrap().scope_key();
        assert!(tools.get(STRUCTURED_OUTPUT_TOOL, Some(scope)).is_some());
        service.dispose_member(id).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while tools.get(STRUCTURED_OUTPUT_TOOL, Some(scope)).is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the tool leaves with its child");
    }

    #[tokio::test]
    async fn a_plain_text_answer_is_an_error() {
        let home = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_model(home.path(), Arc::new(script([]))).await;
        let receipt = service.start_activation(parent, request("caller")).await.unwrap();
        let result = service.activation_result(receipt["id"].as_str().unwrap()).await.unwrap();
        assert_eq!(result["stopReason"], "error");
        assert_eq!(result.get("structured"), None);
        assert_eq!(result["output"][0]["text"], "plain");
    }

    #[tokio::test]
    async fn a_schema_that_is_not_an_object_starts_nothing() {
        let home = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_model(home.path(), Arc::new(script([]))).await;
        let mut request = request("caller");
        request["outputSchema"] = json!({ "type": "string" });
        let error = service.start_activation(parent, request).await.unwrap_err();
        assert!(error.contains("schema.type must be \"object\""), "{error}");
        assert!(service.children_snapshot().is_empty());
    }
}
