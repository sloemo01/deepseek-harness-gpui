use std::sync::Arc;
use std::time::Duration;

use dsh_core::events::SESSION_FORMAT_VERSION;
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::{
    ContentBlock, DefineToolOptions, ToolBatchInput, ToolCallBlock, ToolExecutor, ToolSignal,
    define_tool,
};
use dsh_prelude::serde_json::{Value, json};
use dsh_ptc_runtime_ptc_runtime::units::u107b::{
    PtcOutput, PtcRunFailure, PtcRunFailureKind, PtcRunRequest, PtcRunResult, PtcRunSandbox,
    PtcRunSpec, PtcRuntime, PtcRuntimeError, PtcRuntimeTimeout, SandboxEnforcement,
    SandboxExecutionPolicy, SandboxMode,
};

use super::*;
use crate::executor::PtcExecutor;

/// Runs `program` as a JSON list of `{tool, args}` steps called concurrently.
struct ScriptRuntime {
    confinement: Option<PtcRunFailure>,
}

#[async_trait]
impl PtcRuntime for ScriptRuntime {
    fn language(&self) -> &str {
        "typescript"
    }
    fn isolation(&self) -> &str {
        "test"
    }
    fn sandbox_mode(&self) -> Option<SandboxMode> {
        Some(SandboxMode::WorkspaceWrite)
    }
    fn timeout(&self) -> Option<PtcRuntimeTimeout> {
        Some(PtcRuntimeTimeout { default_ms: 60_000.0, max_ms: 600_000.0 })
    }
    fn resolve(&self, request: PtcRunRequest) -> Result<PtcRunSpec, dsh_ptc_runtime_ptc_runtime::units::u107b::PtcRuntimeError> {
        let timeout = request.timeout_ms.or_provider_default(60_000.0);
        let cwd = request.cwd.clone().unwrap_or_else(|| "/tmp".into());
        Ok(PtcRunSpec::resolve(request, cwd, timeout))
    }
    async fn run(&self, spec: PtcRunSpec) -> Result<PtcRunResult, PtcRuntimeError> {
        let sandbox = spec.sandbox_policy.as_ref().map(|policy| PtcRunSandbox {
            mode: policy.mode,
            denied: false,
            enforcement: self.confinement.is_none().then_some(SandboxEnforcement::Full),
        });
        if let Some(failure) = &self.confinement {
            return Ok(PtcRunResult { sandbox, value: None, output: vec![], output_truncated: None, error: Some(failure.clone()) });
        }
        let steps: Vec<Value> = dsh_prelude::serde_json::from_str(&spec.program).expect("program is a step list");
        let functions = &spec.bindings[0].functions;
        let calls = steps.iter().map(|step| {
            let function = functions.get(step["tool"].as_str().unwrap()).expect("bound").clone();
            let args = step["args"].clone();
            async move { function.call(args).await }
        });
        let results = dsh_prelude::futures::future::join_all(calls).await;
        let mut output = Vec::new();
        for result in results {
            output.push(PtcOutput::Text {
                text: match result {
                    Ok(outcome) => format!("{}\n", outcome.program_value().to_json_value().unwrap()),
                    Err(message) => format!("rejected: {message}\n"),
                },
            });
        }
        Ok(PtcRunResult { sandbox, value: None, output, output_truncated: None, error: None })
    }
}

struct TestHost {
    runtime: Arc<dyn PtcRuntime>,
    policy: bool,
}

#[async_trait]
impl PtcHost for TestHost {
    fn runtime(&self) -> Result<Arc<dyn PtcRuntime>, HarnessError> {
        Ok(self.runtime.clone())
    }
    fn sandbox_policy(&self, _: Option<&Arc<Agent>>) -> Result<SandboxExecutionPolicy, HarnessError> {
        if !self.policy {
            return Err(context_unavailable("dsh-tools: confined PTC runtime requires sandboxPolicy"));
        }
        Ok(SandboxExecutionPolicy { mode: SandboxMode::WorkspaceWrite, workspace_root: "/tmp".into(), additional_writable_roots: None, session_id: None })
    }
    async fn approve_escalation(&self, _: &ToolRunContext, _: &str, _: &str, effective: SandboxMode) -> Result<SandboxMode, HarnessError> {
        Ok(effective)
    }
}

fn tool(name: &str, concurrency_safe: bool) -> Arc<ToolDefinition> {
    Arc::new(define_tool(DefineToolOptions {
        name: name.into(),
        description: format!("{name} tool"),
        parameters: json!({"delayMs": {"type": "number"}, "fail": {"type": "boolean"}}),
        output_schema: json!({"type": "object", "additionalProperties": true}),
        render: Arc::new(|_, value| Ok(vec![ContentBlock::text_block(format!("rendered {value}"))])),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: concurrency_safe.then(|| Arc::new(|_: &Value| true) as _),
        execute: Arc::new(|args, _| {
            Box::pin(async move {
                if let Some(ms) = args.get("delayMs").and_then(Value::as_u64) {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                }
                if args.get("fail").and_then(Value::as_bool) == Some(true) {
                    return Err(HarnessError::harness("tool refused", "TOOL_REFUSED"));
                }
                Ok(args)
            })
        }),
        project_content: None,
        finalize_content: None,
        present_call: None,
        present_result: None,
    }).expect("tool definition"))
}

fn agent() -> Arc<Agent> {
    let header = SessionHeader {
        version: SESSION_FORMAT_VERSION,
        id: SessionId::from("ptc-session"),
        created_at: 1_700_000_000_000,
        is_seeded: false,
        cwd: Some("/tmp".into()),
        parent_session: None,
        origin: None,
        delegation_depth: Some(0),
        agent_preset: None,
    };
    Agent::compose(LiveSession::new(header, vec![]).expect("session"), AgentOptions::default()).expect("agent")
}

struct Fixture {
    registry: Arc<ToolRegistry>,
    executor: PtcExecutor,
    agent: Arc<Agent>,
    _registrations: Vec<dsh_core_tools::units::u022a::ToolRegistration>,
}

fn fixture(runtime: ScriptRuntime, policy: bool, config: RunCodeConfig) -> Fixture {
    let registry = Arc::new(ToolRegistry::new());
    let registrations = vec![
        registry.register(tool("echo", true)).unwrap(),
        registry.register(tool("write", false)).unwrap(),
    ];
    let host = Arc::new(TestHost { runtime: Arc::new(runtime), policy });
    let executor = PtcExecutor::new(registry.clone(), host, config).expect("executor");
    Fixture { registry, executor, agent: agent(), _registrations: registrations }
}

async fn call(fixture: &Fixture, name: &str, args: Value) -> dsh_core_tools::units::u022b::ToolExecutionResult {
    let admission = fixture.registry.resolve_for_agent(&fixture.agent);
    let mut input = ToolBatchInput::new(vec![ToolCallBlock::new("call-1".to_owned(), name.to_owned(), args.to_string())], ToolSignal::new());
    input.agent = Some(fixture.agent.clone());
    input.tool_set = Some(admission);
    let mut batch = fixture.executor.execute(input).await.expect("batch settles");
    batch.results.remove(0).result
}

fn events(fixture: &Fixture, kind: &str) -> Vec<Value> {
    fixture.agent.session().events().into_iter().filter(|event| event.kind == kind).map(|event| event.data).collect()
}

fn script(steps: Value) -> Value {
    json!({"code": steps.to_string(), "description": "Run test steps"})
}

#[tokio::test]
async fn nested_calls_log_start_and_settle_events_in_submission_order() {
    let fixture = fixture(ScriptRuntime { confinement: None }, true, RunCodeConfig::default());
    let result = call(&fixture, "run_code", script(json!([
        {"tool": "echo", "args": {"delayMs": 40, "n": 1}},
        {"tool": "echo", "args": {"n": 2}},
        {"tool": "write", "args": {"n": 3}},
        {"tool": "echo", "args": {"fail": true}},
    ]))).await;
    assert!(!result.is_error, "{result:?}");
    let ContentBlock::Text { text, .. } = &result.content[0] else { panic!("text content") };
    assert!(text.contains("rejected: tool refused"), "{text}");

    let starts = events(&fixture, "tool/ptc-dispatch-start");
    let settles = events(&fixture, "tool/ptc-dispatch");
    let ids = |events: &[Value]| events.iter().map(|e| e["subCallId"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let expected: Vec<String> = (1..=4).map(|n| format!("call-1:ptc:{n}")).collect();
    assert_eq!(ids(&starts), expected);
    assert_eq!(ids(&settles), expected, "settle events commit in submission order");
    assert_eq!(starts[0], json!({
        "rootCallId": "call-1", "parentCallId": "call-1", "subCallId": "call-1:ptc:1",
        "name": "echo", "arguments": {"delayMs": 40, "n": 1},
    }));
    assert_eq!(settles[2]["name"], "write");
    assert_eq!(settles[0]["isError"], false);
    assert_eq!(settles[0]["content"][0]["text"], "rendered {\"delayMs\":40,\"n\":1}");
    assert_eq!(settles[3]["isError"], true);
    assert_eq!(settles[3]["error"], json!({"name": "HarnessError", "code": "TOOL_REFUSED"}));
}

#[tokio::test]
async fn only_run_code_is_callable_directly() {
    let fixture = fixture(ScriptRuntime { confinement: None }, true, RunCodeConfig::default());
    let result = call(&fixture, "echo", json!({})).await;
    assert!(result.is_error);
    assert_eq!(
        result.error.unwrap().message,
        "unknown tool \"echo\": only `run_code` is callable directly — call `echo` from inside a `run_code` program instead"
    );
    let described = fixture.executor.describe(&[]);
    assert_eq!(described.known_names, Some(vec!["run_code".to_owned()]));
    assert_eq!(described.schemas.len(), 1);
    assert!(fixture.executor.sections().iter().any(|s| s.name == "tools:sdk"));
}

#[tokio::test]
async fn missing_sandbox_policy_fails_as_a_context_error() {
    let fixture = fixture(ScriptRuntime { confinement: None }, false, RunCodeConfig::default());
    let result = call(&fixture, "run_code", script(json!([]))).await;
    assert!(result.is_error);
    assert_eq!(result.error.unwrap().message, "dsh-tools: confined PTC runtime requires sandboxPolicy");
}

#[tokio::test]
async fn unavailable_sandbox_is_a_code_run_failure_naming_the_policy() {
    let failure = PtcRunFailure { kind: PtcRunFailureKind::SandboxUnavailable, message: "sandbox mode \"workspace-write\" is requested but no sandbox backend is usable on this host".into() };
    let fixture = fixture(ScriptRuntime { confinement: Some(failure) }, true, RunCodeConfig::default());
    let result = call(&fixture, "run_code", script(json!([]))).await;
    assert!(result.is_error);
    let info = result.error.unwrap();
    assert_eq!(info.info.as_ref().unwrap().code, "CODE_RUN_FAILED");
    assert_eq!(
        info.message,
        "code run failed (sandbox-unavailable): sandbox mode \"workspace-write\" is requested but no sandbox backend is usable on this host\nFile sandbox: workspace-write."
    );
}

#[tokio::test]
async fn exceeding_the_per_minute_allowance_aborts_the_program() {
    let config = RunCodeConfig { max_sub_calls_per_minute: 1, max_parallel_sub_calls: 10 };
    let fixture = fixture(ScriptRuntime { confinement: None }, true, config);
    let mut args = script(json!([{"tool": "echo", "args": {"n": 1}}, {"tool": "echo", "args": {"n": 2}}]));
    args["timeoutMs"] = json!(60_000);
    let result = call(&fixture, "run_code", args).await;
    assert!(!result.is_error);
    let ContentBlock::Text { text, .. } = &result.content[0] else { panic!("text content") };
    assert!(text.contains("rejected: run_code exceeded its limit of 1 tool calls (1 per minute of its timeout); call 2 was not dispatched."), "{text}");
    // Aborting for the excess call also abandons calls still queued behind the driver lane.
    assert!(events(&fixture, "tool/ptc-dispatch-start").iter().all(|event| event["subCallId"] != "call-1:ptc:2"), "the excess call is never dispatched");
}

#[tokio::test]
async fn blank_descriptions_and_misplaced_controls_are_argument_errors() {
    let fixture = fixture(ScriptRuntime { confinement: None }, true, RunCodeConfig::default());
    let result = call(&fixture, "run_code", json!({"code": "[]", "description": "  "})).await;
    assert!(result.error.unwrap().message.contains("invalid description: expected a non-empty string"));
    let mut args = script(json!([]));
    args["sandbox_permissions"] = json!("danger-full-access");
    let result = call(&fixture, "run_code", args).await;
    assert!(result.error.unwrap().message.contains("justification"));
}
