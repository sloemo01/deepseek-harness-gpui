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
    ContentBlock, HarnessError, ToolDefinition, ToolExecutionInput, ToolOutputDefinition, ToolSignal,
};
use dsh_prelude::serde_json::{Value, from_value, json, to_value};
use dsh_prelude::tokio;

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

fn shell(bodies: Bodies) -> ToolDefinition {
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
            Box::pin(async move {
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
    let _shell = tools.register(Arc::new(shell(bodies.clone()))).unwrap();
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

    let call = async |id: &str, args: Value| {
        let mut input = ToolExecutionInput::root(id, "shell", args, ToolSignal::new());
        input.agent = Some(agent.clone());
        let result = tokio::time::timeout(Duration::from_secs(10), tools.execute_input(input)).await;
        let result = to_value(result.unwrap_or_else(|_| panic!("{id} does not return"))).unwrap();
        (result, std::mem::take(&mut *bodies.lock().unwrap()))
    };
    let once = call("once", json!({ "command": "ls" })).await;
    let twice = call("twice", json!({ "again": true })).await;
    let stopped = call("stopped", json!({ "stop": true })).await;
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
}
