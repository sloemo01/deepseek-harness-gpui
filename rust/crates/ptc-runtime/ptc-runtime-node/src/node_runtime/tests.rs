use super::*;
use dsh_ptc_runtime_ptc_runtime::units::u107b::{
    JavaScriptObjectMap, PtcBindingNamespace, PtcAbortController, PtcImage,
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
    functions.insert(
        "window",
        PtcBindingFunction::new(|args| async move {
            let shot = PtcBindingValue::Image(PtcImage::new("/shots/one.jpg", attachment("sha256:one")));
            if args.get("bare").is_some() {
                return Ok(shot.into());
            }
            let mut block = JavaScriptObjectMap::new();
            block.insert("type", PtcBindingValue::from(json!("text")));
            block.insert("text", PtcBindingValue::from(json!("t".repeat(20_000))));
            let mut state = JavaScriptObjectMap::new();
            state.insert("content", PtcBindingValue::Array(vec![shot, PtcBindingValue::Object(block)]));
            state.insert("application", PtcBindingValue::from(json!("Chrome")));
            Ok(PtcBindingValue::Object(state).into())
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

fn attachment(id: &str) -> ImageAttachmentRef {
    serde_json::from_value(json!({
        "attachmentId": id, "mediaType": "image/jpeg", "bytes": 135_345, "width": 1280, "height": 770,
    }))
    .expect("attachment reference")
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
async fn line_and_paragraph_separators_reach_and_leave_a_program() {
    let program = "return await tools.echo({ text: 'a\u{2028}b\u{2029}c' })";
    let result = tokio::time::timeout(Duration::from_secs(20), run(program, SandboxMode::DangerFullAccess));
    let result = result.await.expect("the program got its lines whole");
    assert_eq!(result.error, None);
    assert_eq!(result.value, Some(json!({ "text": "a\u{2028}b\u{2029}c" })));
}

#[tokio::test]
async fn a_result_holding_a_picture_keeps_its_text_and_shows_the_picture() {
    // Computer use answers a window read with a picture beside the window's text.
    let result = run(
        "const r = await tools.window({}); inspect('before'); inspect(r); inspect(r.application); return r.content[0].path",
        SandboxMode::DangerFullAccess,
    )
    .await;
    assert_eq!(result.error, None);
    assert_eq!(result.value, Some(json!("/shots/one.jpg")));
    let [PtcOutput::Text { text: before }, PtcOutput::Text { text: state }, PtcOutput::Image { attachment: shown }, PtcOutput::Text { text: after }] =
        result.output.as_slice()
    else {
        panic!("unexpected output order: {:?}", result.output.len());
    };
    assert_eq!(before, "before\n");
    assert!(state.contains(&"t".repeat(20_000)), "the window's text was cut");
    assert_eq!(shown, &attachment("sha256:one"));
    assert_eq!(after, "Chrome\n");
}

#[tokio::test]
async fn a_picture_is_shown_only_when_the_program_inspects_it() {
    let result = run(
        "const shot = await tools.window({ bare: true }); console.log(shot.width, Object.isFrozen(shot)); inspect('a', shot, 'b')",
        SandboxMode::DangerFullAccess,
    )
    .await;
    assert_eq!(result.error, None);
    assert_eq!(logs(&result), "1280 true\na\nb\n");
    let shown = |result: &PtcRunResult| result.output.iter().filter(|block| matches!(block, PtcOutput::Image { .. })).count();
    assert_eq!(shown(&result), 1);
    let silent = run("const r = await tools.window({}); return r.application", SandboxMode::DangerFullAccess).await;
    assert_eq!((silent.value.clone(), shown(&silent)), (Some(json!("Chrome")), 0));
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
async fn the_last_message_of_a_program_arrives_whole() {
    // Larger than a pipe holds, so the worker cannot hand it over in one write.
    let result = run("return 'x'.repeat(400_000)", SandboxMode::DangerFullAccess).await;
    assert_eq!(result.error, None);
    assert_eq!(result.value.unwrap().as_str().unwrap().len(), 400_000);
    let result = run("throw new Error('y'.repeat(400_000))", SandboxMode::DangerFullAccess).await;
    let failure = result.error.expect("program failed");
    assert_eq!(failure.kind, PtcRunFailureKind::Exception);
    assert!(failure.message.len() > 400_000);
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

/// A program that has stopped reading still times out: the answers it asked
/// for fill the pipe while it computes.
#[tokio::test]
async fn a_program_that_stops_reading_still_times_out() {
    let runtime = runtime();
    let mut request = request(
        "await Promise.all(Array.from({ length: 40 }, async (_, i) => { await tools.window({}); if (i === 0) for (;;) {} }))",
        SandboxMode::DangerFullAccess,
    );
    request.timeout_ms = PtcTimeoutMs::Budget(1_500.0);
    let spec = runtime.resolve(request).expect("resolves");
    let result = tokio::time::timeout(std::time::Duration::from_secs(20), runtime.run(spec))
        .await
        .expect("the run ends")
        .expect("run settles");
    assert_eq!(result.error.expect("times out").kind, PtcRunFailureKind::Timeout);
}

/// What a program starts ends with it.
#[cfg(unix)]
#[tokio::test]
async fn processes_a_program_leaves_behind_are_stopped() {
    let result = run(
        "const cp = await import('node:child_process'); const c = cp.spawn('sleep', ['300'], { stdio: 'ignore' }); c.unref(); return c.pid",
        SandboxMode::DangerFullAccess,
    )
    .await;
    assert_eq!(result.error, None);
    let pid = result.value.and_then(|value| value.as_i64()).expect("a process id");
    let pid = rustix::process::Pid::from_raw(pid as i32).expect("a process id");
    for _ in 0..50 {
        if rustix::process::test_kill_process(pid).is_err() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("the process outlived its program");
}
