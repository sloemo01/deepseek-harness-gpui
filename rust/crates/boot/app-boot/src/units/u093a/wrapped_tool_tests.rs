use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec, JsSessionSuffix, JsToolMirror, NodeJsBridge};
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022a::js_mirror::ToolRegistryMirror;
use dsh_core_tools::units::u022b::{
    ContentBlock, HarnessError, ToolDefinition, ToolExecutionInput, ToolExecutionMode, ToolOutputDefinition, ToolSignal,
};
use dsh_prelude::serde_json::{Value, from_value, json, to_value};
use dsh_prelude::tokio::{self, sync::Notify};

use super::super::agent_plane_bridge::tests::{ONE_WORKER, capture};
use super::super::agent_plane_bridge::{
    install_agent_plane_bridge, install_agent_tool_bridge, install_tool_result_bridge,
};
use super::root_tools_tests::Tools;

/// Runs `shell` itself, as ds-bot does, with a time limit and a signal of its
/// own. The arguments also carry what its listeners have heard.
const PLUGIN: &str = r#"
export const name = 'wrapper-probe';
export const inject = ['tools'];
export function apply(ctx) {
  const heard = [];
  ctx.on('tools/pre-execute', (exec, next) => { heard.push(['asked', exec.callId]); return next(); });
  ctx.on('tools/execute', async (exec, next) => {
    heard.push(['runs', exec.callId]);
    const shell = ctx.tools.get('shell', exec.agent);
    const controller = new AbortController();
    const run = (extra) => shell.execute({ ...exec.arguments, ...extra, heard: heard.splice(0) }, { ...exec, signal: controller.signal });
    if (exec.arguments.leave) {
      const left = run({});
      left.then((value) => heard.push(['late', value]), (error) => heard.push(['late', error.message]));
      await new Promise((resolve) => setTimeout(resolve, 20));
      return { isError: false, value: 'left', content: [] };
    }
    if (exec.arguments.stop) setTimeout(() => controller.abort(new Error('enough')), 20);
    let value;
    try { value = await run({ timeoutMs: 5 }); } catch (error) {
      return { isError: true, error: { message: error.message }, content: [{ type: 'text', text: error.message }] };
    }
    if (exec.arguments.again) value = await run({});
    return { isError: false, value, content: [] };
  });
  ctx.on('tools/post-execute', (exec, _result, next) => { heard.push(['ran', exec.callId]); return next(); });
}
"#;

type Bodies = Arc<Mutex<Vec<(String, Value)>>>;

fn shell(bodies: Bodies, gate: Arc<Notify>) -> ToolDefinition {
    ToolDefinition {
        name: "shell".into(),
        description: "Runs a command.".into(),
        parameters: json!({ "type": "object" }).as_object().unwrap().clone(),
        defer_loading: None,
        timeout_ms: None,
        output: ToolOutputDefinition {
            schema: json!({ "type": "string" }),
            render: Arc::new(|args, value| Ok(vec![ContentBlock::text_block(format!("{args} gave {value}"))])),
            presentation_meta: None,
        },
        execute: Arc::new(move |args, exec| {
            bodies.lock().unwrap().push((exec.call_id.clone(), args.clone()));
            let gate = gate.clone();
            Box::pin(async move {
                if args["leave"] == true {
                    let signal = exec.signal();
                    tokio::select! {
                        () = signal.wait() => return Err(HarnessError::named("Error", "stopped with the call", "STOPPED")),
                        () = gate.notified() => return Ok(json!("done late")),
                    }
                }
                if args["stop"] == true {
                    exec.signal().wait().await;
                    return Err(HarnessError::named("Error", "stopped by the plugin", "STOPPED"));
                }
                Ok(json!("done"))
            })
        }),
        project_content: None,
        finalize_content: None,
        is_concurrency_safe: None,
        present_call: None,
        present_result: None,
    }
}

/// The body of a call belongs to the call: a listener that runs the tool
/// itself does not start a second call, which would ask it again without end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_listener_that_runs_the_tool_itself_gets_the_body_of_its_call() {
    let _turn = ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let plugin = directory.path().join("index.mjs");
    std::fs::write(&plugin, PLUGIN).unwrap();
    let (subagents, agents, _) =
        super::super::subagent_service::tests::service_with_registry(&directory.path().join("sessions")).await;
    let session = LiveSession::new(SessionHeader::new(SessionId::from("chat"), 1), Vec::new()).unwrap();
    let agent = agents.activate(session, AgentOptions::default()).unwrap();

    let bodies = Bodies::default();
    let tools = ToolRegistry::new();
    let gate = Arc::new(Notify::new());
    let _shell = tools.register(Arc::new(shell(bodies.clone(), gate.clone()))).unwrap();
    let bridge = Arc::new(NodeJsBridge::default());
    install_agent_plane_bridge(&bridge, agents.clone(), subagents, None, None, None, None);
    let mirror = ToolRegistryMirror::new(tools.clone());
    // Plugins hear of tool calls once a plugin's tool is registered.
    let _other = mirror.mirror_tool(&from_value(capture("other")).unwrap(), bridge.clone()).unwrap();
    install_agent_tool_bridge(&bridge, bridge.clone(), mirror, None, agents.clone());
    install_tool_result_bridge(&bridge, &tools);
    bridge.add_host_service_handler(Arc::new(Tools(tools.clone())));
    let scope = EvalScope { service_names: vec!["tools".into()], ..EvalScope::default() };
    bridge.activate_plugin(&JsPluginSpec::new("row", plugin.to_string_lossy()), &scope).await.unwrap();
    let offered: Vec<_> = tools.definitions(Some(agent.scope_key())).iter().map(|tool| tool.schema()).collect();
    bridge
        .unavailable_agent_tools("chat", None, json!({ "provider": "none" }), json!(offered), JsSessionSuffix::default())
        .await
        .unwrap();

    let turn = ToolSignal::new();
    let call = async |id: &str, args: Value| {
        let mut input = ToolExecutionInput::root(id, "shell", args, turn.clone());
        input.agent = Some(agent.clone());
        let result = tokio::time::timeout(Duration::from_secs(10), tools.execute_input(input)).await;
        let result = to_value(result.unwrap_or_else(|_| panic!("{id} does not return"))).unwrap();
        (result, std::mem::take(&mut *bodies.lock().unwrap()))
    };
    let once = call("once", json!({ "command": "ls" })).await;
    let twice = call("twice", json!({ "again": true })).await;
    let stopped = call("stopped", json!({ "stop": true })).await;
    // Neither the end of the call nor that of its turn ends what a listener
    // left running under a signal of its own.
    let left = call("left", json!({ "leave": true })).await;
    let idle_while_left = bridge.suspend_if_idle(&|_| Ok(())).await;
    turn.abort(HarnessError::abort("the turn ends", "ABORTED"));
    tokio::time::sleep(Duration::from_millis(50)).await;
    gate.notify_one();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let turn = ToolSignal::new();
    let mut input = ToolExecutionInput::root("after", "shell", json!({}), turn);
    input.agent = Some(agent.clone());
    tools.execute_input(input).await;
    let after = std::mem::take(&mut *bodies.lock().unwrap());
    bridge.shutdown().await.unwrap();

    let (result, ran) = once;
    assert_eq!(result["value"], "done", "{result}");
    assert_eq!(result["content"][0]["text"], r#"{"command":"ls"} gave "done""#);
    let heard = json!([["asked", "once"], ["runs", "once"]]);
    assert_eq!(ran, [("once".to_owned(), json!({ "command": "ls", "timeoutMs": 5, "heard": heard }))]);

    let (result, ran) = twice;
    assert_eq!(result["value"], "done", "{result}");
    let heard = json!([["ran", "once"], ["asked", "twice"], ["runs", "twice"]]);
    assert_eq!(
        ran,
        [
            ("twice".to_owned(), json!({ "again": true, "timeoutMs": 5, "heard": heard })),
            ("twice:shell".to_owned(), json!({ "again": true, "heard": [] })),
        ]
    );

    let (result, ran) = stopped;
    assert_eq!(result["isError"], true, "{result}");
    assert_eq!(result["error"]["message"], "enough", "{result}");
    assert_eq!(ran.len(), 1, "{ran:?}");

    let (result, ran) = left;
    assert_eq!(result["value"], "left", "{result}");
    assert_eq!(ran.len(), 1, "{ran:?}");
    assert!(idle_while_left.is_err(), "the worker still waits for the body");
    let heard = after[0].1["heard"].as_array().unwrap();
    assert!(heard.contains(&json!(["late", "done late"])), "{heard:?}");
}

/// Refuses calls and registers nothing else.
const GUARD: &str = r#"
export const name = 'guard-probe';
export const inject = ['tools', 'agents'];
export function apply(ctx) {
  const heard = [];
  ctx.tools.guard((exec) => {
    heard.push([exec.callId, exec.name, exec.agent?.id]);
    const { command } = exec.arguments;
    if (command === 'rm') return 'not this one';
    if (command === 'dd') return { reason: 'nor this one', info: { name: 'GuardError', code: 'GUARDED' } };
    if (command === 'throw') throw new Error('the guard failed');
    if (command === 'heard') return JSON.stringify(heard.splice(0));
  });
  const release = ctx.tools.guard((exec) => (exec.arguments.command === 'once' ? 'refused once' : undefined));
  ctx.tools.guard((exec) => { if (exec.arguments.command === 'release') release(); });
  ctx.agents.get('chat').ctx.tools.guard((exec) => (exec.arguments.command === 'chat' ? 'not in this chat' : undefined));
}
"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_guard_of_a_plugin_without_tools_refuses_any_tool() {
    let _turn = ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let plugin = directory.path().join("index.mjs");
    std::fs::write(&plugin, GUARD).unwrap();
    let (subagents, agents, _) =
        super::super::subagent_service::tests::service_with_registry(&directory.path().join("sessions")).await;
    let open = |id: &str| {
        let session = LiveSession::new(SessionHeader::new(SessionId::from(id), 1), Vec::new()).unwrap();
        agents.activate(session, AgentOptions::default()).unwrap()
    };
    let (chat, other) = (open("chat"), open("other"));
    let bodies = Bodies::default();
    let tools = ToolRegistry::new();
    let _shell = tools.register(Arc::new(shell(bodies.clone(), Arc::default()))).unwrap();
    let bridge = Arc::new(NodeJsBridge::default());
    install_agent_plane_bridge(&bridge, agents.clone(), subagents, None, None, None, None);
    install_agent_tool_bridge(&bridge, bridge.clone(), ToolRegistryMirror::new(tools.clone()), None, agents.clone());
    let call = async |agent: &Arc<dsh_core_agent::Agent>, id: &str, command: &str| {
        let mut input = ToolExecutionInput::root(id, "shell", json!({ "command": command }), ToolSignal::new());
        input.agent = Some(agent.clone());
        let result = tokio::time::timeout(Duration::from_secs(10), tools.execute_input(input)).await;
        let result = to_value(result.unwrap_or_else(|_| panic!("{id} does not return"))).unwrap();
        (result, std::mem::take(&mut *bodies.lock().unwrap()).len())
    };
    let (result, ran) = call(&chat, "before", "rm").await;
    assert_eq!((&result["value"], ran), (&json!("done"), 1), "no plugin runs yet");

    let scope = EvalScope { service_names: vec!["tools".into(), "agents".into()], ..EvalScope::default() };
    bridge.activate_plugin(&JsPluginSpec::new("row", plugin.to_string_lossy()), &scope).await.unwrap();
    let mut answers = Vec::new();
    for (agent, id, command) in [
        (&chat, "fine", "ls"),
        (&chat, "text", "rm"),
        (&chat, "coded", "dd"),
        (&chat, "broken", "throw"),
        (&chat, "scoped", "chat"),
        (&other, "elsewhere", "chat"),
        (&chat, "once", "once"),
        (&chat, "release", "release"),
        (&chat, "again", "once"),
        (&other, "heard", "heard"),
    ] {
        let (result, ran) = call(agent, id, command).await;
        answers.push((id, result, ran));
    }
    bridge.shutdown().await.unwrap();

    let message = |id: &str| {
        let (_, result, ran) = answers.iter().find(|answer| answer.0 == id).unwrap();
        if result["isError"] == true {
            assert_eq!(*ran, 0, "{id} ran");
            assert_eq!(result["content"][0]["text"], format!("Error: {}", result["error"]["message"].as_str().unwrap()));
        } else {
            assert_eq!(*ran, 1, "{id}: {result}");
        }
        result["error"]["message"].as_str().unwrap_or("ran").to_owned()
    };
    for (id, expected) in [
        ("fine", "ran"),
        ("text", "not this one"),
        ("coded", "nor this one"),
        ("broken", "the guard failed"),
        ("scoped", "not in this chat"),
        ("elsewhere", "ran"),
        ("once", "refused once"),
        ("release", "ran"),
        ("again", "ran"),
    ] {
        assert_eq!(message(id), expected, "{id}");
    }
    assert_eq!(answers[2].1["error"]["info"], json!({ "name": "GuardError", "code": "GUARDED" }));
    let heard: Vec<(String, String, String)> = dsh_prelude::serde_json::from_str(&message("heard")).unwrap();
    assert_eq!(heard.len(), 10, "each call is asked about once: {heard:?}");
    assert_eq!(heard[0], ("fine".into(), "shell".into(), "chat".into()));
}

/// One tool per member a definition may bring besides its body.
const MEMBERS: &str = r#"
export const name = 'member-probe';
export const inject = ['tools'];
export function apply(ctx) {
  const text = (text) => [{ type: 'text', text }];
  const add = (name, more) => ctx.tools.register({
    name, description: name, parameters: { type: 'object' },
    output: { schema: { type: 'string' }, render: (_args, value) => text(`said ${value}`) },
    execute: async () => 'done', ...more,
  });
  const noted = { id: 'noted', role: 'user', content: text('noted'), source: { kind: 'probe' } };
  add('plain', {});
  add('ends', { execute: async (_args, exec) => { exec.concludeTurn(); return 'done'; } });
  add('defers', { execute: async (_args, exec) => { exec.deferContext(noted); return 'done'; } });
  add('defers-fails', { execute: async (_args, exec) => { exec.deferContext(noted); throw new Error('failed'); } });
  add('slow', { timeoutMs: 50, execute: (_args, exec) => new Promise((resolve) => exec.signal.addEventListener('abort', () => resolve('stopped'))) });
  add('projects', { projectContent: (exec, result) => text(`${exec.name} of ${exec.agent.id}: ${result.value}`) });
  add('leaves', { projectContent: () => undefined, finalizeContent: () => undefined });
  add('finalizes', { finalizeContent: (_exec, result) => text(`${result.content[0].text}, finally`) });
  add('finalizes-failure', { execute: async () => { throw new Error('failed'); }, finalizeContent: (_exec, result) => text(`${result.isError} ${result.error.message}`) });
  add('render-fails', { output: { schema: { type: 'string' }, render: () => { throw new Error('no words'); } } });
  add('asks', { isConcurrencySafe: (args) => { if (args.fail) throw new Error('unsure'); return args.safe; } });
}
"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_a_plugin_tool_says_about_its_calls_applies() {
    let _turn = ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let plugin = directory.path().join("index.mjs");
    std::fs::write(&plugin, MEMBERS).unwrap();
    let (subagents, agents, _) =
        super::super::subagent_service::tests::service_with_registry(&directory.path().join("sessions")).await;
    let session = LiveSession::new(SessionHeader::new(SessionId::from("chat"), 1), Vec::new()).unwrap();
    let agent = agents.activate(session, AgentOptions::default()).unwrap();
    let tools = ToolRegistry::new();
    let bridge = Arc::new(NodeJsBridge::default());
    let mirror = ToolRegistryMirror::new(tools.clone());
    install_agent_plane_bridge(&bridge, agents.clone(), subagents, None, None, None, None);
    install_tool_result_bridge(&bridge, &tools);
    install_agent_tool_bridge(&bridge, bridge.clone(), mirror.clone(), None, agents.clone());
    let scope = EvalScope { service_names: vec!["tools".into()], ..EvalScope::default() };
    let activation = bridge.activate_plugin(&JsPluginSpec::new("row", plugin.to_string_lossy()), &scope).await.unwrap();
    let mirrored: Vec<_> =
        activation.tool_captures.iter().map(|capture| mirror.mirror_tool(capture, bridge.clone()).unwrap()).collect();
    let input = |name: &str, args: Value| {
        let mut input = ToolExecutionInput::root(name, name, args, ToolSignal::new());
        input.agent = Some(agent.clone());
        input
    };
    let mut results = std::collections::HashMap::new();
    for name in [
        "plain", "ends", "defers", "defers-fails", "slow", "projects", "leaves", "finalizes", "finalizes-failure",
        "render-fails",
    ] {
        let result = tokio::time::timeout(Duration::from_secs(10), tools.execute_input(input(name, json!({})))).await;
        results.insert(name, to_value(result.unwrap_or_else(|_| panic!("{name} does not return"))).unwrap());
    }
    let safe = |args: Value| tools.execution_pipeline().execution_mode(&input("asks", args)) == ToolExecutionMode::Parallel;
    let modes = [json!({ "safe": true }), json!({ "safe": false }), json!({ "safe": 1 }), json!({ "fail": true })].map(safe);
    drop(mirrored);
    bridge.shutdown().await.unwrap();

    for (name, text) in [
        ("plain", "said done"),
        ("ends", "said done"),
        ("defers", "said done"),
        ("defers-fails", "Error: failed"),
        ("slow", "Error: tool call timed out after 50ms"),
        ("projects", "projects of chat: done"),
        ("leaves", "said done"),
        ("finalizes", "said done, finally"),
        ("finalizes-failure", "true failed"),
        ("render-fails", "Error: tool \"render-fails\" returned invalid output: output.render failed: no words"),
    ] {
        let result = &results[name];
        assert_eq!(result["content"][0]["text"], text, "{name}");
        assert_eq!(result["concludesTurn"] == true, name == "ends", "{name}");
        let deferred = result["additionalContexts"].as_array().map_or(0, Vec::len);
        assert_eq!(deferred, usize::from(name.starts_with("defers")), "{name}");
    }
    assert_eq!(results["slow"]["error"]["info"]["code"], "TOOL_TIMEOUT");
    assert_eq!(modes, [true, false, false, false]);
}
