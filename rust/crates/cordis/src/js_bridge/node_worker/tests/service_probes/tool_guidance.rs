//! The prompt sections tools bring along (`ToolDefinition.guidance`).

use super::*;

const ROW: &str = r#"
export const inject = ['tools'];
const tool = (name, guidance) => ({
  name, description: name, parameters: { type: 'object' }, guidance,
  execute: () => name, output: { schema: {}, render: () => [] },
});
const shared = { section: 'tool:pair', order: 'TOOL_SCHEDULE', text: (names) => `Pair: ${names.join(' and ')}.` };
export function apply(ctx) {
  ctx.tools.register(tool('pair_b', shared));
  ctx.tools.register(tool('pair_a', shared));
  ctx.tools.register(tool('single', { order: 'TOOL_READ', text: 'Use {{single}}.', retirement: 'Single is gone.' }));
  ctx.tools.register(tool('silent'));
}
"#;

fn texts(sections: &[Value]) -> Vec<(&str, &str)> {
    sections
        .iter()
        .map(|section| (section["name"].as_str().unwrap(), section["text"].as_str().unwrap()))
        .collect()
}

/// A tool registered in a preset brings its section to that preset's chats,
/// not to a chat without the tool, and unloading the plugin retires what the
/// chat's log holds.
#[tokio::test]
async fn a_preset_tool_brings_its_section_to_that_presets_chats() {
    let directory = probe_dir("tool-guidance");
    fs::write(directory.join("row.mjs"), ROW).unwrap();
    let bridge = NodeJsBridge::default();
    bridge.add_host_service_handler(Arc::new(IdleMirrorHandler {
        calls: std::sync::Mutex::default(),
        replies: std::sync::Mutex::default(),
    }));
    let mut scope = EvalScope::new();
    scope.service_names.extend(["agents".into(), "tools".into()]);
    scope.services.insert("agentPresetRoutingScope".into(), json!(7));
    let activation = bridge
        .activate_plugin(
            &JsPluginSpec::new("row", "./row.mjs").with_base_url(directory.to_string_lossy().into_owned()),
            &scope,
        )
        .await
        .unwrap();
    let guidance = |name: &str| {
        let tool = activation.tool_captures.iter().find(|tool| tool.name == name).unwrap();
        tool.guidance.clone()
    };
    assert_eq!(guidance("single").unwrap().text.as_deref(), Some("Use {{single}}."));
    assert_eq!(guidance("pair_a").unwrap().text, None);
    assert_eq!(guidance("silent"), None);

    let committed = json!({
        "id": "event-0", "seq": 0, "time": 0, "type": "system/message", "surfaceOp": "append",
        "data": { "message": { "id": "m", "role": "system", "content": [{ "type": "text", "text": "Use {{single}}." }],
            "source": { "kind": "system-prompt", "sections": [
                { "state": "active", "name": "tool:single", "order": 1100, "contentIndex": 0 }] } } },
    });
    let step = async |routing_key: u64, events: &[Value]| {
        let mut invocation = pre_step_invocation(events, bridge.worker_generation());
        invocation.agent_id = format!("agent-{routing_key}");
        invocation.routing_key = Some(routing_key);
        bridge
            .invoke_agent_pre_step(invocation, Arc::new(NoopInvocationHost))
            .await
            .unwrap()
            .prompt_sections
    };
    assert_eq!(
        texts(&step(7, &[]).await),
        [("tool:single", "Use {{single}}."), ("tool:pair", "Pair: pair_a and pair_b.")]
    );
    assert_eq!(texts(&step(8, &[]).await), []);

    bridge.dispose_plugin(&activation.activation_id).await.unwrap();
    let retired = step(7, std::slice::from_ref(&committed)).await;
    assert_eq!(texts(&retired), [("tool:single", "Single is gone.")]);
    assert_eq!(retired[0]["retire"], true);
    assert_eq!(retired[0]["order"], 1100);
    bridge.shutdown().await.unwrap();
    fs::remove_dir_all(directory).unwrap();
}

/// The section follows its own registration: a tool the chat may not use, an
/// override and another registry's tool do not show it; an asleep plugin's
/// stand-in does.
#[test]
fn a_tool_section_follows_the_tool_the_chat_sees() {
    run_worker_module_driver(
        "tool-guidance",
        r#"
const check = (actual, expected, what) => {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) throw new Error(`${what}: ${JSON.stringify(actual)}`);
};
hostServiceCall = async () => null;
serviceRegistry.tools = makeToolsProjection();
const tools = serviceRegistry.tools;
const tool = (name, text, more) => ({
  name, execute: () => name, output: { schema: {}, render: () => [] }, guidance: { order: 'TOOL_READ', text, ...more },
});
const shown = async (scope, session) => (await serviceRegistry.systemPrompt.assemble({ scope, session })).sections
  .filter(({ text }) => text !== '').map(({ name, text }) => `${name}=${text}`);
applyAgentSnapshot([{ id: 'a', scopeKey: '1' }, { id: 'b', scopeKey: '2' }]);
const a = mirrorAgent('a');
const b = mirrorAgent('b');

const removeRead = tools.register(tool('read', () => 'root'));
check([await shown(a), await shown(b)], [['tool:read=root'], ['tool:read=root']], 'a function text reaches every chat');
const lift = tools.restrict({ deny: ['read'] }, b);
check([await shown(a), await shown(b)], [['tool:read=root'], []], 'a restricted chat gets no text');
lift();

const removeOwn = a.ctx.tools.register(tool('read', 'own'));
check([await shown(a), await shown(b)], [['tool:read=own'], ['tool:read=root']], 'an agent registration wins');
removeOwn();
const removePlain = a.ctx.tools.register({ ...tool('read'), guidance: undefined });
check(await shown(a), [], 'a tool shadowed by another definition shows no text');
removePlain();
check(await shown(a), ['tool:read=root'], 'disposal reveals the earlier section');

const included = tool('included', 'included');
const removeIncluded = tools.include({ getAll: () => [included], get: () => included });
await tools.resolveRoute(a, {}, undefined, undefined);
check([await shown(a), tools.has('included', a)], [['tool:read=root'], true], 'guidance belongs to ctx.tools.register');
removeIncluded();

let refused = false;
try { tools.register(tool('odd', 'odd', { order: 'NO_SUCH_ORDER' })); } catch { refused = true; }
check([refused, tools.has('odd'), await shown(a)], [true, false, ['tool:read=root']], 'an unknown order registers nothing');

const session = { events: [{ type: 'system/message', data: { message: { source: { sections: [
  { state: 'active', name: 'tool:read' }] } } } }] };
check(await shown(a, session), ['tool:read=root'], 'committed');
removeRead();
check(await shown(a, session), ['tool:read=The earlier instructions from tool:read no longer apply.'], 'retired');
check(await shown(b, { events: [] }), [], 'nothing to retire');
session.events.push({ type: 'system/message', data: { message: { source: { sections: [
  { state: 'retired', name: 'tool:read' }] } } } });
check(await shown(a, session), [], 'retired once');

handleRegisterAsleep({ ownerId: 'row', tools: [{
  callbackId: 'x', name: 'nap', description: '', parameters: {}, outputSchema: {}, hasRender: true,
  guidance: { section: null, order: 'TOOL_READ', text: 'nap text', retirement: null },
}] });
check(await shown(a), ['tool:nap=nap text'], 'an asleep plugin keeps its text');
handleUnregisterAsleep({ ownerId: 'row' });
check(await shown(a), [], 'and loses it with its stand-in');
console.error('tool-guidance-passed');
process.exit(0);
"#,
        "tool-guidance-passed",
    );
}
