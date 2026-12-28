use super::*;
use dsh_cordis::js_bridge::{
    EvalScope, JsBridge, JsCommandCapture, JsCommandMirror, JsPluginSpec, NodeJsBridge,
};
use dsh_cordis::{Context, Plugin, Runtime};
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::Agent;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_session::units::u023a::LiveSession;
use dsh_interaction_commands::units::u007c::js_mirror::CommandRuntimeMirror;
use dsh_interaction_commands::units::u007c::{
    CommandDefinition, CommandDefinitionId, CommandHandler, CommandInputDescriptor, CommandResult,
};

struct Services(Arc<CommandRuntime>, Arc<LiveAgentRegistry>, Mutex<Option<Context>>);

#[async_trait]
impl Plugin for Services {
    fn name(&self) -> &'static str {
        "services"
    }

    async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
        ctx.provide("commands", self.0.clone())?;
        ctx.provide("agents", self.1.clone())?;
        *self.2.lock().unwrap() = Some(ctx.clone());
        Ok(())
    }
}

/// Answers with what it was given; `/wait` ends only when it is stopped.
struct Echo(&'static str);

#[async_trait]
impl CommandHandler for Echo {
    async fn invoke(
        &self,
        run: CommandInvocation,
    ) -> Result<CommandResult, Box<dyn std::error::Error + Send + Sync>> {
        match run.raw_input.as_str() {
            " wait" => std::future::pending().await,
            " fail" => Err("the handler failed".into()),
            input => Ok(CommandResult::Success {
                text: Some(format!("{} {} {}{input}", self.0, run.command_id.as_str(), run.agent.scope_key().as_str())),
                source_event_seq: Some(4),
            }),
        }
    }
}

fn command(name: &str, answer: &'static str) -> CommandDefinition {
    CommandDefinition {
        definition_id: Some(CommandDefinitionId::new(format!("host-{name}"))),
        name: name.into(),
        description: format!("Run {answer}"),
        input: Some(CommandInputDescriptor { hint: "<text>".into(), attachments: None }),
        record_input: (name == "permission").then_some(false),
        handler: Arc::new(Echo(answer)),
    }
}

const PLUGIN: &str = r#"
import { writeFileSync } from 'node:fs';
import assert from 'node:assert/strict';
export const name = 'reader';
export const inject = ['commands'];
export async function apply(ctx, config) {
  ctx.commands.register({ name: 'mine', description: 'From a plugin', handler: () => ({ kind: 'success' }) });
  const agent = (id, routingKey) => ({ id, sessionId: id, routingKey });
  const names = (who) => ctx.commands.list(who).map((row) => row.name);
  const inPreset = agent('chat', 7);
  const found = ctx.commands.find(inPreset, 'permission');
  const attempt = async (rawInput, signal, who = inPreset) => {
    try { return await found.handler({ commandId: 'cmd-1', agent: who, rawInput, attachments: [], signal }); }
    catch (error) { return error.message; }
  };
  const stop = new AbortController();
  const waiting = attempt(' wait', stop.signal);
  setTimeout(() => stop.abort(new Error('stopped by the plugin')), 50);
  writeFileSync(config.report, JSON.stringify({
    none: names(undefined), preset: names(inPreset), other: names(agent('elsewhere', 8)),
    row: ctx.commands.list(inPreset).find((row) => row.name === 'compact'),
    frozen: Object.isFrozen(ctx.commands.list(inPreset)) && Object.isFrozen(found),
    same: ctx.commands.find(inPreset, 'permission') === found,
    keys: Object.keys(found), recordInput: found.recordInput,
    shadowed: (await ctx.commands.find(inPreset, 'goal').handler({ commandId: 'c', agent: inPreset, rawInput: '', attachments: [] })).text,
    global: (await ctx.commands.find(agent('chat', 8), 'goal').handler({ commandId: 'c', agent: inPreset, rawInput: '', attachments: [] })).text,
    missing: ctx.commands.find(inPreset, 'absent') === undefined,
    ran: await attempt(' x y'), failed: await attempt(' fail'), stopped: await waiting,
    dead: await attempt('', undefined, agent('gone', 7)),
  }));
}
"#;

/// The original lists every command of an agent, whoever registered it, and
/// `find` returns a definition whose handler runs.
#[tokio::test]
async fn a_plugin_lists_and_runs_the_hosts_commands() {
    let commands = Arc::new(CommandRuntime::new());
    let preset = ScopeKey::preset(7);
    let _kept = [
        commands.register(command("permission", "permission"), None).unwrap(),
        commands.register(command("goal", "global goal"), None).unwrap(),
        commands.register(command("goal", "preset goal"), Some(preset.clone())).unwrap(),
        commands.register(command("compact", "compact"), Some(preset)).unwrap(),
        commands.register(command("private", "private"), Some(ScopeKey::new("chat"))).unwrap(),
    ];
    let session = LiveSession::new(SessionHeader::new(SessionId::from("chat"), 0), vec![]).unwrap();
    let agents = Arc::new(LiveAgentRegistry::default());
    agents.register(Agent::compose(session, AgentOptions::default()).unwrap()).unwrap();

    let node = Arc::new(NodeJsBridge::default());
    let services = Services(commands.clone(), agents, Mutex::default());
    let mut runtime = Runtime::new();
    runtime.mount(&services).await.unwrap();
    let ctx = services.2.lock().unwrap().clone().unwrap();
    node.add_host_service_handler(Arc::new(CommandsBridgeHandler::new(ctx.weak_services())));
    // The host holds a copy of the plugin's own command, which it also lists.
    let _mirrored = CommandRuntimeMirror::new(commands.clone())
        .mirror_command(
            &JsCommandCapture {
                callback_id: "command-cb-1".into(),
                agent_id: None,
                routing_key: None,
                definition_id: None,
                name: "mine".into(),
                description: "The host's copy".into(),
                input: None,
                record_input: None,
            },
            node.clone(),
        )
        .unwrap();
    assert!(commands.list(None).iter().any(|row| row.name == "mine"));

    let home = std::env::temp_dir().join(format!("commands-bridge-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let (file, report) = (home.join("reader.mjs"), home.join("report.json"));
    std::fs::write(&file, PLUGIN).unwrap();
    let mut scope = EvalScope::new().with_cwd(&home).with_dsh_home(&home);
    scope.service_names = vec!["commands".into()];
    let mut spec = JsPluginSpec::new("reader", file.to_string_lossy());
    spec.config = json!({ "report": report });
    node.activate_plugin(&spec, &scope).await.unwrap();
    let seen: Value = dsh_prelude::serde_json::from_slice(&std::fs::read(&report).unwrap()).unwrap();
    node.shutdown().await.unwrap();
    std::fs::remove_dir_all(&home).unwrap();

    assert_eq!(seen["none"], json!(["goal", "mine", "permission"]));
    assert_eq!(seen["preset"], json!(["compact", "goal", "mine", "permission", "private"]));
    assert_eq!(seen["other"], json!(["goal", "mine", "permission"]));
    assert_eq!(seen["row"], json!({
        "definitionId": "host-compact", "name": "compact", "description": "Run compact", "input": { "hint": "<text>" },
    }));
    assert_eq!([&seen["frozen"], &seen["same"], &seen["missing"]], [true, true, true]);
    assert_eq!(seen["recordInput"], false);
    assert_eq!(seen["keys"], json!(["definitionId", "name", "description", "input", "recordInput", "handler"]));
    assert_eq!(seen["shadowed"], "preset goal c chat");
    assert_eq!(seen["global"], "global goal c chat");
    assert_eq!(seen["ran"], json!({ "kind": "success", "text": "permission cmd-1 chat x y", "sourceEventSeq": 4 }));
    assert_eq!(seen["failed"], "the handler failed");
    assert_eq!(seen["stopped"], "stopped by the plugin");
    assert_eq!(seen["dead"], "command \"permission\" needs a live agent");
}
