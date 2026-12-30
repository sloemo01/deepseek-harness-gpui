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
  const at = (op, id) => calls.findIndex((call) => call[0] === op && call[1] === id);
  assert.ok(at('commit', 'kept') >= 0 && at('commit', 'kept') < at('agentLoop/setUp', 'lease of kept'), 'the Host hears of it last');

  // Through a plugin's own.
  const owned = [];
  const owner = { effect(run) { const end = run(); owned.push(end); return () => end(); } };
  const mine = await create('mine', owner);
  assert.equal(owned.length, 1);
  await owned[0]();
  assert.deepEqual(calls.filter(([op]) => op === 'agentLoop/dispose'), [['agentLoop/dispose', 'lease of mine']]);
  assert.deepEqual([seen(mine.agent), seen(kept.agent)], [[], ['of-kept']]);
  assert.ok(at('agentLoop/stop', 'lease of mine') < at('agents/whenIdle', 'mine'), 'its turn is stopped');
  assert.ok(at('agents/whenIdle', 'mine') < at('agentLoop/dispose', 'lease of mine'), 'and ends before the agent does');
  assert.deepEqual([agents.get('mine'), agents.list().map((agent) => agent.id)], [undefined, ['kept']]);
  applyAgentSnapshot([{ id: 'kept', scopeKey: 'kept', options: {} }, { id: 'mine', scopeKey: 'mine', options: {} }]);
  assert.equal(agents.get('mine'), undefined, 'a list the Host made before does not bring it back');
  await mine.dispose();
  await kept.dispose();
  await kept.dispose();
  assert.equal(calls.filter(([op]) => op === 'agentLoop/dispose').length, 2, 'each ends once');

  // A setup that fails leaves no agent behind.
  await assert.rejects(create('failed', owner, () => { throw new Error('no'); }), /^Error: no$/);
  assert.ok(calls.some(([op, id]) => op === 'agentLoop/dispose' && id === 'lease of failed'));
  assert.equal(at('agentLoop/setUp', 'lease of failed'), -1);
  assert.equal(agents.get('failed'), undefined);

  // Who says what of a subagent: a plugin of one it creates, DSH of its own.
  const notes = [];
  serviceRegistry.systemPrompt = { contextForAgent: (agent, note) => { notes.push([agent.id, note.name]); return () => {}; } };
  const answer = hostServiceCall;
  hostServiceCall = async (op, params) => {
    const answered = await answer(op, params);
    if (op === 'agentLoop/create') answered.agent.isSubagent = true;
    return answered;
  };
  const child = await create('child', undefined);
  assert.deepEqual(notes, []);
  await child.dispose();
  applyAgentFacts({ id: 'started', scopeKey: 'started', options: {}, isSubagent: true });
  mirrorAgent('started');
  assert.deepEqual(notes, [['started', 'subagent:delegation']]);
  // `process.exit` drops what stderr still holds, so it waits for the last write.
  console.error('agent-setup-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "agent-setup-passed",
    );
}

/// 0.4.0 lets a plugin start an empty chat without naming it or saying a mode,
/// and go on with a stopped one.
#[test]
fn a_plugin_starts_an_empty_chat_and_wakes_a_stopped_one() {
    run_worker_module_driver(
        "agent-start-wake",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const created = [], woken = [];
  hostServiceCall = async (op, params) => {
    if (op !== 'agentLoop/create') return null;
    created.push([params.id, params.new]);
    return { lease: params.id, agent: { id: params.id, scopeKey: params.id, header: params.header, options: {} } };
  };
  hostServiceCallSync = (op, params) => {
    if (op === 'agents/wake') woken.push(params.agentId);
    return op === 'agents/facts' ? { id: params.agentId, scopeKey: params.agentId, options: {} } : null;
  };
  announceAgent = async () => {}; catchUpMirror = async () => {};
  const data = (id) => ({ header: { id }, inheritedEventCount: 0, isEmpty: true, flush: async () => {}, close: async () => {} });
  serviceRegistry.sessionData = { create: async (id) => data(id), open: async (id) => data(id) };
  const agents = makeAgentsProjection();
  serviceRegistry.agents = agents;
  const { agent } = await agents.create({});
  assert.match(agent.id, /^session-[0-9a-f-]{36}$/);
  await agents.create({ sessionId: 'named' });
  await agents.createFromData(data('no-mode'), {});
  await agents.createFromData(data('old-form'), { mode: 'restore' });
  assert.deepEqual(created, [[agent.id, true], ['named', true], ['no-mode', true], ['old-form', false]]);
  assert.equal(agent.wake(), undefined);
  assert.deepEqual(woken, [agent.id]);
  console.error('agent-start-wake-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "agent-start-wake-passed",
    );
}
