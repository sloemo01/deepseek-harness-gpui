use std::sync::Arc;

use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsHostServiceHandler, JsPluginSpec, JsSessionSuffix, NodeJsBridge};
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::Agent;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_session::units::u023a::LiveSession;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022a::js_mirror::ToolRegistryMirror;
use dsh_core_tools::units::u022b::{ContentBlock, ToolDefinition, ToolExecutionInput, ToolOutputDefinition, ToolSignal};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, from_str, json, to_value};

use super::super::agent_plane_bridge::tests::ONE_WORKER;
use super::super::agent_plane_bridge::{
    install_agent_plane_bridge, install_agent_tool_bridge, install_tool_result_bridge,
};

pub(super) struct Tools(pub(super) ToolRegistry);

#[async_trait]
impl JsHostServiceHandler for Tools {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        super::answer(Some(Arc::new(self.0.clone())), service, params).map(Ok)
    }
}

/// A program tool as rc.4's `PtcToolRegistry` builds one: the plugin selects a
/// root that offers only `run_code`, whose programs call the host's tools
/// through the plugin's own pipeline.
const PLUGIN: &str = r#"
export const name = 'root-probe';
export const inject = ['tools'];
const output = { schema: {}, render: (_args, value) => [{ type: 'text', text: value }] };
export function apply(ctx) {
  const heard = [];
  const facts = (exec) => [exec.name, exec.callId, exec.rootCallId, exec.parent !== undefined];
  ctx.on('tools/pre-execute', (exec, next) => { heard.push(['asked', ...facts(exec)]); return next(); });
  ctx.on('tools/execute', (exec, next) => { heard.push(['runs', ...facts(exec)]); return next(); });
  ctx.on('tools/post-execute', (exec, _result, next) => { heard.push(['ran', ...facts(exec)]); return next(); });
  let refused;
  try { ctx.tools.register({ name: 'run_code', output, execute: async () => '' }); } catch (error) { refused = error.message; }
  let view;
  const nested = (exec, n, args) => ({
    callId: `${exec.callId}:ptc:${n}`, rootCallId: exec.rootCallId, name: 'echo', arguments: args, agent: exec.agent,
    parent: { token: exec.token }, token: Symbol('nested'), signal: exec.signal, deferContext() {},
  });
  const entry = {
    name: 'run_code', description: 'Runs a program', parameters: { type: 'object' }, output,
    async execute(_args, exec) {
      const echo = view.get('echo', exec.agent);
      heard.length = 0;
      const calls = [];
      for (const n of [1, 2]) {
        const call = nested(exec, n, { n });
        const decision = await ctx.waterfall('tools/pre-execute', call, async () => ({ kind: 'allow' }));
        const value = await ctx.waterfall('tools/execute', call, () => echo.execute(call.arguments, call));
        const { content, meta } = { content: echo.output.render(call.arguments, value), meta: echo.output.presentationMeta(call.arguments, value) };
        calls.push([decision.kind, value, content[0].text, meta, echo.isConcurrencySafe(call.arguments)]);
      }
      const failing = nested(exec, 3, { n: 0 });
      await ctx.waterfall('tools/pre-execute', failing, async () => ({ kind: 'allow' }));
      const failed = await ctx.waterfall('tools/execute', failing, async () => {
        try { return await echo.execute(failing.arguments, failing); } catch (error) { return { isError: true, error: { message: error.message } }; }
      });
      const program = heard.splice(0);
      // Nobody asked the listeners about this call, or about these arguments,
      // so the Host does.
      await echo.execute({ n: 4 }, nested(exec, 4, { n: 4 }));
      const changed = nested(exec, 5, { n: 5 });
      await ctx.waterfall('tools/pre-execute', changed, async () => ({ kind: 'allow' }));
      changed.arguments = { n: 4 };
      heard.pop();
      await echo.execute(changed.arguments, changed);
      return JSON.stringify({
        refused, calls, failed, program, unasked: heard.splice(0).filter(([event]) => event === 'asked'),
        sees: view.getAll(exec.agent).map((tool) => tool.name), schema: echo.output.schema,
      });
    },
  };
  ctx.tools.setRoot({
    include(registry) { view = registry; return () => {}; },
    get: (name) => (name === 'run_code' ? entry : undefined),
    getAll: () => [entry],
  });
}
"#;

fn echo() -> ToolDefinition {
    ToolDefinition {
        name: "echo".into(),
        description: "Echoes a number.".into(),
        parameters: json!({ "type": "object" }).as_object().unwrap().clone(),
        defer_loading: None,
        timeout_ms: None,
        output: ToolOutputDefinition {
            schema: json!({ "type": "number" }),
            render: Arc::new(|_, value| Ok(vec![ContentBlock::text_block(format!("shown {value}"))])),
            presentation_meta: Some(Arc::new(|args, _| Ok(json!({ "card": args["n"] })))),
        },
        execute: Arc::new(|args, exec| {
            Box::pin(async move {
                if args["n"] == 0 {
                    return Err(dsh_core_tools::units::u022b::HarnessError::named("EchoError", "nothing to echo", "NO_ECHO"));
                }
                assert_eq!(exec.parent.is_some(), args["n"] != 4);
                Ok(args["n"].clone())
            })
        }),
        project_content: None,
        finalize_content: None,
        is_concurrency_safe: Some(Arc::new(|args| args["n"] == 1)),
        present_call: None,
        present_result: None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plugins_program_tool_is_offered_and_calls_host_tools() {
    let _turn = ONE_WORKER.lock().await;
    let directory = tempfile::tempdir().unwrap();
    let plugin = directory.path().join("index.mjs");
    std::fs::write(&plugin, PLUGIN).unwrap();
    let (subagents, agents, _) =
        super::super::subagent_service::tests::service_with_registry(&directory.path().join("sessions")).await;
    let chat = |id: &str| -> Arc<Agent> {
        let session = LiveSession::new(SessionHeader::new(SessionId::from(id), 1), Vec::new()).unwrap();
        agents.activate(session, AgentOptions::default()).unwrap()
    };
    let (agent, other) = (chat("programs"), chat("elsewhere"));

    let tools = ToolRegistry::new();
    let _echo = tools.register(Arc::new(echo())).unwrap();
    let bridge = Arc::new(NodeJsBridge::default());
    install_agent_plane_bridge(&bridge, agents.clone(), subagents, None, None, None, None);
    install_agent_tool_bridge(&bridge, bridge.clone(), ToolRegistryMirror::new(tools.clone()), None, agents.clone());
    install_tool_result_bridge(&bridge, &tools);
    bridge.add_host_service_handler(Arc::new(Tools(tools.clone())));
    let scope = EvalScope { service_names: vec!["tools".into()], ..EvalScope::default() };
    bridge.activate_plugin(&JsPluginSpec::new("row", plugin.to_string_lossy()), &scope).await.unwrap();

    let names = |agent: &Agent| -> Vec<String> {
        tools.definitions(Some(agent.scope_key())).iter().map(|tool| tool.name.clone()).collect()
    };
    let mut answers = Vec::new();
    // The second step's root must not see the entry the first one offered.
    for step in ["one", "two"] {
        let host_tools: Vec<_> =
            tools.definitions_beneath_roots(Some(agent.scope_key())).iter().map(|tool| tool.schema()).collect();
        let hidden = bridge
            .unavailable_agent_tools("programs", None, json!({ "provider": "none" }), json!(host_tools), JsSessionSuffix::default())
            .await
            .unwrap();
        assert_eq!(hidden, ["echo"]);
        assert_eq!(names(&agent), ["echo", "run_code"]);
        assert_eq!(names(&other), ["echo"]);
        let mut input = ToolExecutionInput::root(step, "run_code", json!({}), ToolSignal::new());
        input.agent = Some(agent.clone());
        let result = to_value(tools.execute_input(input).await).unwrap();
        answers.push(from_str::<Value>(result["value"].as_str().unwrap_or_else(|| panic!("{result}"))).unwrap());
    }
    bridge.shutdown().await.unwrap();

    for (step, answer) in ["one", "two"].into_iter().zip(answers) {
        let heard = |event: &str, n: u8| json!([event, "echo", format!("{step}:ptc:{n}"), step, true]);
        assert!(answer["refused"].as_str().unwrap().contains("reserved for the PTC mode"), "{answer}");
        assert_eq!(answer["sees"], json!(["echo"]));
        assert_eq!(answer["schema"], json!({ "type": "number" }));
        assert_eq!(
            answer["calls"],
            json!([["allow", 1, "shown 1", { "card": 1 }, true], ["allow", 2, "shown 2", { "card": 2 }, false]])
        );
        assert_eq!(
            answer["failed"],
            json!({ "isError": true, "error": { "message": "nothing to echo", "info": { "name": "EchoError", "code": "NO_ECHO" } } })
        );
        // Each nested call once, under the program's call; its result is the
        // plugin pipeline's to announce.
        assert_eq!(
            answer["program"],
            json!([heard("asked", 1), heard("runs", 1), heard("asked", 2), heard("runs", 2), heard("asked", 3), heard("runs", 3)])
        );
        let unasked = |n: u8| json!(["asked", "echo", format!("{step}:ptc:{n}:echo"), format!("{step}:ptc:{n}:echo"), false]);
        assert_eq!(answer["unasked"], json!([unasked(4), unasked(5)]));
    }
}
