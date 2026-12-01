use super::*;
use dsh_ptc_runtime_ptc_runtime::units::u107b::{
    JavaScriptObjectMap, PtcBindingNamespace, PtcAbortController,
};

fn runtime() -> NodePtcRuntime {
    NodePtcRuntime::new(
        NodeRuntimeConfig::default(),
        Arc::new(LocalSandboxProvider::for_host(None)),
    )
}

fn request(program: &str, mode: SandboxMode) -> PtcRunRequest {
    let cwd = std::env::temp_dir().to_string_lossy().into_owned();
    let mut functions = JavaScriptObjectMap::new();
    functions.insert(
        "echo",
        PtcBindingFunction::new(|args| async move {
            if args.get("fail").is_some() {
                return Err("echo refused".to_owned());
            }
            Ok(args.into())
        }),
    );
    PtcRunRequest {
        program: program.into(),
        discard_completion: None,
        state_owner: None,
        bindings: vec![PtcBindingNamespace {
            global: "tools".into(),
            functions,
            error_class: None,
        }],
        cwd: Some(cwd.clone()),
        timeout_ms: PtcTimeoutMs::ProviderDefault,
        sandbox_policy: Some(standing_policy(mode, &cwd)),
        signal: None,
    }
}

async fn run(program: &str, mode: SandboxMode) -> PtcRunResult {
    let runtime = runtime();
    let spec = runtime.resolve(request(program, mode)).expect("resolves");
    runtime.run(spec).await.expect("run settles")
}

fn logs(result: &PtcRunResult) -> String {
    result
        .output
        .iter()
        .map(|block| match block {
            PtcOutput::Text { text } => text.as_str(),
            PtcOutput::Image { .. } => "",
        })
        .collect()
}

#[tokio::test]
async fn runs_a_program_that_calls_host_tools_and_captures_output() {
    let result = run(
        "const a: number = 1; const r = await tools.echo({ a }); inspect(r.a + 1); console.log('done'); return r",
        SandboxMode::DangerFullAccess,
    )
    .await;
    assert_eq!(result.error, None);
    assert_eq!(logs(&result), "2\ndone\n");
    assert_eq!(result.value, Some(json!({"a": 1})));
}

#[tokio::test]
async fn host_rejections_become_tool_call_errors_and_program_exceptions_fail_the_run() {
    let result = run(
        "try { await tools.echo({ fail: true }) } catch (e) { inspect(e.name, e.toolName, e.message) } throw new Error('boom')",
        SandboxMode::DangerFullAccess,
    )
    .await;
    let failure = result.error.clone().expect("program failed");
    assert_eq!(failure.kind, PtcRunFailureKind::Exception);
    assert!(failure.message.contains("boom"));
    assert_eq!(logs(&result), "ToolCallError echo echo refused\n");
}

#[tokio::test]
async fn deadlines_and_abort_signals_stop_the_worker() {
    let runtime = runtime();
    let mut slow = request("await new Promise(() => setInterval(() => {}, 1000))", SandboxMode::DangerFullAccess);
    slow.timeout_ms = PtcTimeoutMs::Budget(150.0);
    let result = runtime.run(runtime.resolve(slow).unwrap()).await.unwrap();
    assert_eq!(result.error.unwrap().kind, PtcRunFailureKind::Timeout);

    let controller = PtcAbortController::new();
    let mut aborted = request("await new Promise(() => setInterval(() => {}, 1000))", SandboxMode::DangerFullAccess);
    aborted.signal = Some(controller.signal());
    let spec = runtime.resolve(aborted).unwrap();
    controller.abort();
    let result = runtime.run(spec).await.unwrap();
    assert_eq!(result.error.unwrap().kind, PtcRunFailureKind::Abort);
}

#[tokio::test]
async fn confined_modes_either_enforce_or_fail_as_sandbox_unavailable() {
    let result = run("return 1", SandboxMode::ReadOnly).await;
    let report = result.sandbox.expect("confined runs report their policy");
    assert_eq!(report.mode, SandboxMode::ReadOnly);
    match result.error {
        None => assert!(report.enforcement.is_some()),
        Some(failure) => {
            assert_eq!(failure.kind, PtcRunFailureKind::SandboxUnavailable);
            assert!(failure.message.starts_with("sandbox mode \"read-only\" is requested but no sandbox backend is usable"));
        }
    }
}

#[test]
fn resolve_requires_a_policy_and_caps_the_timeout() {
    let runtime = runtime();
    let mut missing = request("return 1", SandboxMode::ReadOnly);
    missing.sandbox_policy = None;
    assert_eq!(runtime.resolve(missing).unwrap_err().code(), PtcRuntimeErrorCode::InvalidArgument);
    let mut huge = request("return 1", SandboxMode::ReadOnly);
    huge.timeout_ms = PtcTimeoutMs::Budget(1e12);
    assert_eq!(runtime.resolve(huge).unwrap().timeout_ms, Some(600_000.0));
}
