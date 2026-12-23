use super::*;

/// rc.4 hands `setup` the new agent's own context, whoever creates the agent,
/// and ends the agent with the plugin that created it.
#[test]
fn setup_gets_the_agents_own_context() {
    run_worker_module_driver(
        "agent-setup",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const calls = [];
  hostServiceCall = async (op, params) => {
    calls.push([op, params.lease ?? params.agentId ?? params.id]);
    if (op === 'agentLoop/create') return { lease: `lease of ${params.id}`, agent: { id: params.id, scopeKey: params.id, header: params.header, options: {} } };
    if (op === 'agents/facts') return { id: params.agentId, scopeKey: params.agentId, options: {} };
    return null;
  };
  const data = (id) => ({ header: { id }, inheritedEventCount: 0, isEmpty: true, flush: async () => {}, close: async () => {} });
  const agents = makeAgentsProjection();
  serviceRegistry.agents = agents;
  serviceRegistry.tools = makeToolsProjection();
  const tool = (name) => ({ name, description: name, parameters: {}, output: { schema: {}, render: () => [] }, execute: async () => name });
  const create = (id, ctx, extra) => Reflect.apply(agents.createFromData, { ...agents, ctx }, [data(id), {
    mode: 'create',
    setup: async (agentCtx, agent) => {
      assert.equal(agentCtx, agent.ctx);
      agentCtx.tools.register(tool(`of-${id}`));
      const child = agentCtx.plugin({ apply() {} });
      await (serviceRegistry.agentPresets ??= makeAgentPresetsProjection()).mount(child.ctx, 'default');
      await extra?.();
      return { commit() { calls.push(['commit', id]); } };
    },
  }]);
  const seen = (agent) => serviceRegistry.tools.getAll(agent).map((entry) => entry.name);

  // Through the root context, as a plugin does whose chats outlive its reload.
  const kept = await create('kept', undefined);
  assert.deepEqual(seen(kept.agent), ['of-kept']);
  assert.deepEqual(seen(undefined), [], 'the tool is that agent\'s alone');
  assert.ok(calls.some(([op, id]) => op === 'agentPresets/mount'));
  assert.ok(calls.some(([op, id]) => op === 'commit' && id === 'kept'));

  // Through a plugin's own.
  const owned = [];
  const owner = { effect(run) { const end = run(); owned.push(end); return () => end(); } };
  const mine = await create('mine', owner);
  assert.equal(owned.length, 1);
  await owned[0]();
  assert.deepEqual(calls.filter(([op]) => op === 'agentLoop/dispose'), [['agentLoop/dispose', 'lease of mine']]);
  assert.deepEqual([seen(mine.agent), seen(kept.agent)], [[], ['of-kept']]);
  await mine.dispose();
  await kept.dispose();
  await kept.dispose();
  assert.equal(calls.filter(([op]) => op === 'agentLoop/dispose').length, 2, 'each ends once');

  // A setup that fails leaves no agent behind.
  await assert.rejects(create('failed', owner, () => { throw new Error('no'); }), /^Error: no$/);
  assert.ok(calls.some(([op, id]) => op === 'agentLoop/dispose' && id === 'lease of failed'));
  // `process.exit` drops what stderr still holds.
  console.error('agent-setup-passed'); setTimeout(() => process.exit(0), 50);
} catch (error) { console.error(error?.stack ?? error); setTimeout(() => process.exit(1), 50); }
"#,
        "agent-setup-passed",
    );
}
