use super::*;

/// `ctx.tools.getAll()` without an agent lists the host's tools too, even one
/// that a chat is offered only in a certain mode; the chat's own list does not.
#[test]
fn a_list_without_an_agent_holds_the_hosts_tools() {
    run_worker_module_driver(
        "unscoped-tools",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const row = (name) => ({ name, description: `Host ${name}`, parameters: { type: 'object', properties: {} } });
  const asked = [];
  syncHostAvailable = () => true;
  hostServiceCallSync = (service, params) => {
    asked.push([service, params.routingKey]);
    return [row('board'), row('mine'), ...(params.routingKey === 7 ? [row('preset_only')] : [])];
  };
  const tools = makeToolsProjection();
  serviceRegistry.tools = tools;
  tools.register({ name: 'mine', description: 'A plugin tool', parameters: {}, output: { schema: {}, render: () => [] }, execute: async () => 'plugin' });
  const names = (scope) => tools.getAll(scope).map((tool) => tool.name).sort();
  assert.deepEqual(names(), ['board', 'mine']);
  assert.equal(tools.get('mine').description, 'A plugin tool', 'a tool of both sides is the plugin own');
  assert.deepEqual(names(7), ['board', 'mine', 'preset_only']);
  assert.equal(tools.get('board'), tools.get('board'), 'an unchanged tool keeps its identity');
  assert.deepEqual(asked[0], ['tools/unscoped', undefined]);

  const agent = mirrorAgent('chat');
  applyNativeToolCatalog('chat', [row('offered')]);
  asked.length = 0;
  assert.deepEqual(names(agent), ['mine', 'offered']);
  assert.deepEqual(asked, [], 'an agent has its own list');

  // It runs for the agent the caller names.
  const calls = [];
  hostServiceCall = async (service, params) => { calls.push([service, params.agentId, params.name]); return { value: 'ran' }; };
  await assert.rejects(tools.get('board').execute({}, {}), /board requires a calling Agent/);
  assert.equal(await tools.get('board').execute({}, { agent }), 'ran');
  assert.equal(await tools.get('offered', agent).execute({}, {}), 'ran');
  assert.deepEqual(calls, [['tools/executeHost', 'chat', 'board'], ['tools/executeHost', 'chat', 'offered']]);
  console.log('unscoped-tools-passed'); process.exit(0);
} catch (error) { console.error(error?.stack ?? error); process.exit(1); }
"#,
        "unscoped-tools-passed",
    );
}
