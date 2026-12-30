use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsh_core::events::SESSION_FORMAT_VERSION;
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput};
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
use crate::dispatch_log::PtcDispatchLogOutput;
use crate::executor::PtcExecutor;
use dsh_core_tools::units::u022b::{BoxFuture, Next, WaterfallListener};

/// Runs `program` as a JSON list of `{tool, args}` steps called concurrently.
#[derive(Default)]
struct ScriptRuntime {
    confinement: Option<PtcRunFailure>,
    /// Append an image between two text blocks after the step results.
    emit_image: bool,
    /// Wait for the run's abort signal instead of executing steps.
    hang: bool,
    /// Settle the run as an exception after emitting its output.
    fail_after_output: bool,
    retains: bool,
    released: Arc<std::sync::atomic::AtomicUsize>,
}

fn image_json() -> Value {
    json!({"attachmentId": "sha256:shot", "mediaType": "image/png", "bytes": 64, "width": 8, "height": 4})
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
    fn retains_state(&self) -> bool {
        self.retains
    }
    async fn release(&self, _: &dsh_ptc_runtime_ptc_runtime::units::u107b::PtcStateOwner) -> Result<(), dsh_ptc_runtime_ptc_runtime::units::u107b::PtcRuntimeLifecycleError> {
        self.released.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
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
        if self.hang {
            let signal = spec.signal.clone().expect("run signal");
            while !signal.is_aborted() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let error = Some(PtcRunFailure { kind: PtcRunFailureKind::Abort, message: signal.reason().unwrap_or_default() });
            return Ok(PtcRunResult { sandbox, value: None, output: vec![], output_truncated: None, error });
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
                    Ok(outcome) => match outcome.program_value().to_json_value() {
                        Some(json) => format!("{json}\n"),
                        None => format!("{:?}\n", outcome.program_value()),
                    },
                    Err(message) => format!("rejected: {message}\n"),
                },
            });
        }
        if self.emit_image {
            output.insert(0, PtcOutput::Text { text: "before\n".into() });
            output.push(PtcOutput::Image { attachment: dsh_prelude::serde_json::from_value(image_json()).unwrap() });
            output.push(PtcOutput::Text { text: "after".into() });
        }
        let error = self.confinement_after_output();
        Ok(PtcRunResult { sandbox, value: None, output, output_truncated: None, error })
    }
}

struct TestHost {
    runtime: Arc<dyn PtcRuntime>,
    policy: bool,
    image_path: Option<String>,
    /// Modes lent to a program's calls and still held.
    lent: Arc<Mutex<Vec<SandboxMode>>>,
}

struct Lent(Arc<Mutex<Vec<SandboxMode>>>);

impl Drop for Lent {
    fn drop(&mut self) {
        self.0.lock().unwrap().pop();
    }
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
    fn readable_image_path(&self, _: &dsh_llm_llm::units::u085b::ImageAttachmentRef) -> Option<String> {
        self.image_path.clone()
    }
    async fn approve_escalation(&self, _: &ToolRunContext, requested: &str, _: &str, effective: SandboxMode) -> Result<SandboxMode, HarnessError> {
        Ok(if requested == "danger-full-access" { SandboxMode::DangerFullAccess } else { effective })
    }
    fn lend_execution_mode(&self, _: &ToolRunContext, mode: SandboxMode) -> Box<dyn Send> {
        self.lent.lock().unwrap().push(mode);
        Box::new(Lent(self.lent.clone()))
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

/// Returns one image: the value references it and the rendered content carries it.
fn image_tool(name: &str, concurrency_safe: bool) -> Arc<ToolDefinition> {
    Arc::new(define_tool(DefineToolOptions {
        name: name.into(),
        description: format!("{name} tool"),
        parameters: json!({}),
        output_schema: json!({"type": "object", "additionalProperties": true}),
        render: Arc::new(|_, _| {
            Ok(vec![ContentBlock::Image {
                attachment: dsh_prelude::serde_json::from_value(image_json()).unwrap(),
                offloaded: None,
                extra: Default::default(),
            }])
        }),
        presentation_meta: None,
        defer_loading: None,
        timeout_ms: None,
        is_concurrency_safe: concurrency_safe.then(|| Arc::new(|_: &Value| true) as _),
        execute: Arc::new(|_, _| {
            Box::pin(async move { Ok(json!({"shot": {"type": "image", "attachment": image_json()}})) })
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
    fixture_with_images(runtime, policy, config, None)
}

fn fixture_with_images(runtime: ScriptRuntime, policy: bool, config: RunCodeConfig, image_path: Option<&str>) -> Fixture {
    let registry = Arc::new(ToolRegistry::new());
    let mut registrations = vec![
        registry.register(tool("echo", true)).unwrap(),
        registry.register(tool("write", false)).unwrap(),
    ];
    registrations.push(registry.register(image_tool("shot", true)).unwrap());
    registrations.push(registry.register(image_tool("read_image", false)).unwrap());
    let host = Arc::new(TestHost { runtime: Arc::new(runtime), policy, image_path: image_path.map(str::to_owned), lent: Default::default() });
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
    fixture.agent.session().events().into_iter().filter(|event| event.kind == kind).map(|event| event.data.into()).collect()
}

fn script(steps: Value) -> Value {
    json!({"code": steps.to_string(), "description": "Run test steps"})
}

#[tokio::test]
async fn nested_calls_log_start_and_settle_events_in_submission_order() {
    let fixture = fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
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
    let fixture = fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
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
    let fixture = fixture(ScriptRuntime::default(), false, RunCodeConfig::default());
    let result = call(&fixture, "run_code", script(json!([]))).await;
    assert!(result.is_error);
    assert_eq!(result.error.unwrap().message, "dsh-tools: confined PTC runtime requires sandboxPolicy");
}

#[tokio::test]
async fn unavailable_sandbox_is_a_code_run_failure_naming_the_policy() {
    let failure = PtcRunFailure { kind: PtcRunFailureKind::SandboxUnavailable, message: "sandbox mode \"workspace-write\" is requested but no sandbox backend is usable on this host".into() };
    let fixture = fixture(ScriptRuntime { confinement: Some(failure), ..Default::default() }, true, RunCodeConfig::default());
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
    let fixture = fixture(ScriptRuntime::default(), true, config);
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
    let fixture = fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
    let result = call(&fixture, "run_code", json!({"code": "[]", "description": "  "})).await;
    assert!(result.error.unwrap().message.contains("invalid description: expected a non-empty string"));
    let mut args = script(json!([]));
    args["sandbox_permissions"] = json!("danger-full-access");
    let result = call(&fixture, "run_code", args).await;
    assert!(result.error.unwrap().message.contains("justification"));
}

impl ScriptRuntime {
    fn confinement_after_output(&self) -> Option<PtcRunFailure> {
        self.fail_after_output.then(|| PtcRunFailure { kind: PtcRunFailureKind::Exception, message: "boom".into() })
    }
}

fn texts(content: &[ContentBlock]) -> Vec<String> {
    content
        .iter()
        .map(|block| match block {
            ContentBlock::Text { text, .. } => format!("text:{text}"),
            ContentBlock::Image { .. } => "image".to_owned(),
            _ => "other".to_owned(),
        })
        .collect()
}

#[tokio::test]
async fn selected_program_images_render_between_surrounding_text() {
    let runtime = ScriptRuntime { emit_image: true, ..Default::default() };
    let fixture = fixture(runtime, true, RunCodeConfig::default());
    let result = call(&fixture, "run_code", script(json!([]))).await;
    assert!(!result.is_error, "{result:?}");
    assert_eq!(texts(&result.content), ["text:before\n", "image", "text:after"]);
}

#[tokio::test]
async fn failed_program_keeps_its_diagnostic_and_selected_images() {
    let runtime = ScriptRuntime { emit_image: true, fail_after_output: true, ..Default::default() };
    let fixture = fixture(runtime, true, RunCodeConfig::default());
    let result = call(&fixture, "run_code", script(json!([]))).await;
    assert!(result.is_error);
    let message = result.error.as_ref().unwrap().message.clone();
    assert_eq!(message, "code run failed (exception): boom\nFile sandbox: workspace-write; enforcement: full.");
    assert!(!message.contains("Captured output"), "captured text accompanies the images instead");
    assert_eq!(texts(&result.content)[1..], ["text:before\n", "image", "text:after"]);
}

#[tokio::test]
async fn result_images_reach_the_program_when_readable() {
    let fixture = fixture_with_images(ScriptRuntime::default(), true, RunCodeConfig::default(), Some("/images/shot.png"));
    let result = call(&fixture, "run_code", script(json!([{"tool": "shot", "args": {}}]))).await;
    assert!(!result.is_error, "{result:?}");
    let ContentBlock::Text { text, .. } = &result.content[0] else { panic!("text content") };
    assert!(text.contains("/images/shot.png"), "{text}");
    assert!(result.additional_contexts.is_empty(), "program-held images stay out of model context");
}

#[tokio::test]
async fn unreadable_result_images_stay_in_model_context() {
    let fixture = fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
    let result = call(&fixture, "run_code", script(json!([{"tool": "shot", "args": {}}]))).await;
    assert!(!result.is_error, "{result:?}");
    let ContentBlock::Text { text, .. } = &result.content[0] else { panic!("text content") };
    assert!(text.contains("\"attachmentId\":\"sha256:shot\""), "program still receives the JSON reference: {text}");
    assert_eq!(result.additional_contexts.len(), 1);
}

#[tokio::test]
async fn read_image_returns_the_image_itself_or_names_the_missing_storage() {
    let readable = fixture_with_images(ScriptRuntime::default(), true, RunCodeConfig::default(), Some("/images/shot.png"));
    let result = call(&readable, "run_code", script(json!([{"tool": "read_image", "args": {}}]))).await;
    let ContentBlock::Text { text, .. } = &result.content[0] else { panic!("text content") };
    assert!(text.starts_with("Image(PtcImage"), "{text}");
    assert!(text.contains("/images/shot.png"), "{text}");

    let unreadable = fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
    let result = call(&unreadable, "run_code", script(json!([{"tool": "read_image", "args": {}}]))).await;
    let ContentBlock::Text { text, .. } = &result.content[0] else { panic!("text content") };
    assert!(text.contains("rejected: Image storage must expose a readable path in the program filesystem"), "{text}");
}

struct Replace(Vec<ContentBlock>);

impl WaterfallListener<PtcDispatchLog, PtcDispatchLogOutput> for Replace {
    fn call<'a>(&'a self, _: &'a PtcDispatchLog, _: Next<'a, PtcDispatchLogOutput>) -> BoxFuture<'a, PtcDispatchLogOutput> {
        Box::pin(async move { Ok(self.0.clone()) })
    }
}

struct Fails;

impl WaterfallListener<PtcDispatchLog, PtcDispatchLogOutput> for Fails {
    fn call<'a>(&'a self, _: &'a PtcDispatchLog, _: Next<'a, PtcDispatchLogOutput>) -> BoxFuture<'a, PtcDispatchLogOutput> {
        Box::pin(async move { Err(HarnessError::harness("listener broke", "LISTENER")) })
    }
}

/// Appends a marker after whatever the rest of the chain returned.
struct Marks;

impl WaterfallListener<PtcDispatchLog, PtcDispatchLogOutput> for Marks {
    fn call<'a>(&'a self, dispatch: &'a PtcDispatchLog, next: Next<'a, PtcDispatchLogOutput>) -> BoxFuture<'a, PtcDispatchLogOutput> {
        Box::pin(async move {
            let mut content = next.run().await?;
            content.push(ContentBlock::text_block(format!("seen {}", dispatch.name)));
            Ok(content)
        })
    }
}

fn settle_content(fixture: &Fixture) -> Vec<Value> {
    events(fixture, "tool/ptc-dispatch")[0]["content"].as_array().unwrap().clone()
}

#[tokio::test]
async fn dispatch_log_listeners_reshape_only_the_durable_copy() {
    let fixture = fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
    let hooks = fixture.executor.dispatch_log().clone();
    let replacement = Arc::new(Replace(vec![ContentBlock::text_block("[spilled]")]));
    let registration = hooks.register(None, replacement, false);
    let result = call(&fixture, "run_code", script(json!([{"tool": "echo", "args": {"n": 1}}]))).await;
    let ContentBlock::Text { text, .. } = &result.content[0] else { panic!("text content") };
    assert_eq!(text, "{\"n\":1}\n", "the program still receives the complete value");
    assert_eq!(settle_content(&fixture), [json!({"type": "text", "text": "[spilled]"})]);
    drop(registration);

    let second = fixture_after_registration_removed().await;
    assert_eq!(second[0]["text"], "rendered {\"n\":1}", "a dropped registration stops shaping");
}

async fn fixture_after_registration_removed() -> Vec<Value> {
    let fixture = fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
    let registration = fixture.executor.dispatch_log().register(None, Arc::new(Replace(vec![])), false);
    drop(registration);
    call(&fixture, "run_code", script(json!([{"tool": "echo", "args": {"n": 1}}]))).await;
    settle_content(&fixture)
}

#[tokio::test]
async fn failing_dispatch_log_listener_logs_the_original_content() {
    let fixture = fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
    let _registration = fixture.executor.dispatch_log().register(None, Arc::new(Fails), false);
    let result = call(&fixture, "run_code", script(json!([{"tool": "echo", "args": {"n": 1}}]))).await;
    assert!(!result.is_error);
    assert_eq!(settle_content(&fixture)[0]["text"], "rendered {\"n\":1}");
}

#[tokio::test]
async fn dispatch_log_waterfall_runs_in_registration_order_and_prepend_goes_first() {
    let fixture = fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
    let hooks = fixture.executor.dispatch_log().clone();
    let _inner = hooks.register(None, Arc::new(Replace(vec![ContentBlock::text_block("base")])), false);
    let _outer = hooks.register(None, Arc::new(Marks), true);
    call(&fixture, "run_code", script(json!([{"tool": "echo", "args": {}}]))).await;
    let content = settle_content(&fixture);
    assert_eq!(content[0]["text"], "base");
    assert_eq!(content[1]["text"], "seen echo");
}

/// A listener with nothing to do now is as good as none, so the content is not even copied for it.
#[tokio::test]
async fn a_conditional_dispatch_log_listener_counts_only_while_it_is_wanted() {
    let wanted = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let fixture = fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
    let hooks = fixture.executor.dispatch_log().clone();
    let asked = wanted.clone();
    let registration = hooks.register_while(Arc::new(Marks), move || asked.load(std::sync::atomic::Ordering::Relaxed));
    assert!(!hooks.has_listeners());
    call(&fixture, "run_code", script(json!([{"tool": "echo", "args": {}}]))).await;
    assert_eq!(settle_content(&fixture).len(), 1);
    wanted.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(hooks.has_listeners());
    call(&fixture, "run_code", script(json!([{"tool": "echo", "args": {}}]))).await;
    let logged = events(&fixture, "tool/ptc-dispatch");
    assert_eq!(logged.last().unwrap()["content"][1]["text"], "seen echo");
    drop(registration);
    assert!(!hooks.has_listeners());
}

async fn start_hanging_call(fixture: &Arc<Fixture>) -> tokio::task::JoinHandle<dsh_core_tools::units::u022b::ToolExecutionResult> {
    let running = fixture.clone();
    let handle = tokio::spawn(async move { call(&running, "run_code", script(json!([]))).await });
    for _ in 0..200 {
        if !fixture.executor.calls().is_idle() {
            return handle;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the program never started");
}

#[tokio::test]
async fn a_sandbox_mode_change_aborts_the_running_program() {
    let fixture = Arc::new(fixture(ScriptRuntime { hang: true, ..Default::default() }, true, RunCodeConfig::default()));
    let running = start_hanging_call(&fixture).await;
    // The standing mode is workspace-write; an unchanged mode event must not abort.
    fixture.agent.session().append(SessionEventInput { kind: "sandbox/mode".into(), data: json!({"mode": "workspace-write"}), surface_op: None, source_event_seqs: None, ignorable: None, time: None }).unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert!(!running.is_finished());
    fixture.agent.session().append(SessionEventInput { kind: "sandbox/mode".into(), data: json!({"mode": "read-only"}), surface_op: None, source_event_seqs: None, ignorable: None, time: None }).unwrap();
    let result = tokio::time::timeout(Duration::from_secs(5), running).await.expect("aborted").unwrap();
    assert!(result.is_error);
    assert_eq!(
        result.error.unwrap().message,
        "code run failed (abort): sandbox mode changed\nFile sandbox: workspace-write; enforcement: full."
    );
}

#[tokio::test]
async fn reset_aborts_programs_releases_state_and_requires_a_retaining_runtime() {
    let released = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let runtime = ScriptRuntime { hang: true, retains: true, released: released.clone(), ..Default::default() };
    let fixture = Arc::new(fixture(runtime, true, RunCodeConfig::default()));
    let running = start_hanging_call(&fixture).await;
    fixture.executor.reset(&fixture.agent).await.expect("reset succeeds");
    assert_eq!(released.load(std::sync::atomic::Ordering::SeqCst), 1);
    let result = tokio::time::timeout(Duration::from_secs(5), running).await.expect("aborted").unwrap();
    assert!(result.is_error);
    assert!(result.error.unwrap().message.contains("PTC environment reset"));

    let plain = self::fixture(ScriptRuntime::default(), true, RunCodeConfig::default());
    let error = plain.executor.reset(&plain.agent).await.unwrap_err();
    assert_eq!(error.code.as_deref(), Some("CODE_RESET_FAILED"));
    assert_eq!(error.message, "The PTC runtime does not retain an environment");
}

#[tokio::test]
async fn disposing_the_agent_releases_the_retained_environment_once() {
    let released = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let runtime = ScriptRuntime { retains: true, released: released.clone(), ..Default::default() };
    let fixture = fixture(runtime, true, RunCodeConfig::default());
    for _ in 0..2 {
        let result = call(&fixture, "run_code", script(json!([{"tool": "echo", "args": {"n": 1}}]))).await;
        assert!(!result.is_error, "{result:?}");
    }
    assert_eq!(released.load(std::sync::atomic::Ordering::SeqCst), 0, "state stays retained between programs");
    fixture.agent.dispose();
    tokio::time::timeout(Duration::from_secs(5), async {
        while released.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("release runs after disposal");
    fixture.agent.dispose();
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(released.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_non_retaining_runtime_registers_no_disposal_release() {
    let released = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let runtime = ScriptRuntime { released: released.clone(), ..Default::default() };
    let fixture = fixture(runtime, true, RunCodeConfig::default());
    call(&fixture, "run_code", script(json!([{"tool": "echo", "args": {"n": 1}}]))).await;
    fixture.agent.dispose();
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(released.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// An approved program lends its mode to its calls and takes it back when it
/// ends, also when it failed. A program without approval lends nothing.
#[tokio::test]
async fn an_approved_mode_is_lent_only_while_the_program_runs() {
    let registry = Arc::new(ToolRegistry::new());
    let lent: Arc<Mutex<Vec<SandboxMode>>> = Default::default();
    let seen: Arc<Mutex<Vec<Vec<SandboxMode>>>> = Default::default();
    let (held, record) = (lent.clone(), seen.clone());
    let mut probe = (*tool("probe", false)).clone();
    probe.execute = Arc::new(move |args, _| {
        record.lock().unwrap().push(held.lock().unwrap().clone());
        Box::pin(async move { Ok(args) })
    });
    let _probe = registry.register(Arc::new(probe)).unwrap();
    let host = Arc::new(TestHost { runtime: Arc::new(ScriptRuntime::default()), policy: true, image_path: None, lent: lent.clone() });
    let executor = PtcExecutor::new(registry.clone(), host, RunCodeConfig::default()).expect("executor");
    let fixture = Fixture { registry, executor, agent: agent(), _registrations: Vec::new() };

    let mut approved = script(json!([{"tool": "probe", "args": {}}]));
    approved["sandbox_permissions"] = json!("danger-full-access");
    approved["justification"] = json!("write outside the folder");
    let result = call(&fixture, "run_code", approved.clone()).await;
    assert!(!result.is_error, "{result:?}");
    assert!(lent.lock().unwrap().is_empty());
    let result = call(&fixture, "run_code", script(json!([{"tool": "probe", "args": {}}]))).await;
    assert!(!result.is_error, "{result:?}");
    assert_eq!(*seen.lock().unwrap(), [vec![SandboxMode::DangerFullAccess], vec![]]);

    let failure = PtcRunFailure { kind: PtcRunFailureKind::SandboxUnavailable, message: "no sandbox".into() };
    let runtime = ScriptRuntime { confinement: Some(failure), ..Default::default() };
    let host = Arc::new(TestHost { runtime: Arc::new(runtime), policy: true, image_path: None, lent: lent.clone() });
    let executor = PtcExecutor::new(fixture.registry.clone(), host, RunCodeConfig::default()).expect("executor");
    let failing = Fixture { registry: fixture.registry.clone(), executor, agent: agent(), _registrations: Vec::new() };
    let failed = call(&failing, "run_code", approved).await;
    assert!(failed.is_error);
    assert!(lent.lock().unwrap().is_empty());
}
