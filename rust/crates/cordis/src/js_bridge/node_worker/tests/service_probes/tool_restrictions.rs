//! What `tools.restrict` takes from a scope, and which names it accepts.

use super::*;

/// The answers rc.4's `ToolsService` gives for the same registrations.
#[test]
fn a_restriction_hides_what_a_scope_inherits() {
    run_worker_module_driver(
        "tool-restrictions",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  hostServiceCall = async () => null;
  const tool = (name) => ({ name, description: name, parameters: {}, output: { schema: {}, render: () => [] }, execute: async () => name });
  const tools = makeToolsProjection();
  serviceRegistry.tools = tools;
  applyAgentSnapshot([{ id: 'chat', scopeKey: '1', routingKey: 7, nativeTools: [{ name: 'host' }] }]);
  const agent = mirrorAgent('chat');
  const mode = { commandScope: 7, disposers: [], toolCaptures: [], active: true };
  const inMode = (run) => activationContext.run(mode, run);
  tools.register(tool('global'));
  inMode(() => tools.register(tool('preset')));
  agent.ctx.tools.register(tool('own'));
  const sorted = (names) => [...names].sort().join(' ');
  const chat = () => sorted(tools.getAll(agent).map((entry) => entry.name));
  const preset = () => sorted(inMode(() => tools.getAll()).map((entry) => entry.name));
  const during = (undo) => { const seen = [chat(), preset()]; undo(); return seen; };
  const all = ['global host own preset', 'global preset'];
  assert.deepEqual([chat(), preset()], all);

  const own = agent.ctx.tools;
  assert.deepEqual(during(own.restrict({ allow: ['global'] })), ['global own', all[1]]);
  assert.deepEqual(during(own.restrict({ allow: [] })), ['own', all[1]]);
  assert.deepEqual(during(own.restrict({ deny: ['own', 'not yet'] })), all);
  assert.deepEqual(during(own.restrict({ deny: new Set(['host']) })), ['global own preset', all[1]]);
  assert.deepEqual(during(inMode(() => tools.restrict({ allow: ['global'] }))), ['global own', 'global preset']);
  assert.deepEqual(during(inMode(() => tools.restrict({ deny: ['preset'] }))), ['global host own', all[1]], 'its chats inherit it');
  assert.deepEqual([chat(), preset()], all);

  const known = 'known inherited tools: global, host, preset';
  const refused = (run, message) => { assert.throws(run, { message }); assert.deepEqual([chat(), preset()], all); };
  refused(() => own.restrict({ allow: ['probe'] }), `tools.restrict() names unknown inherited tool "probe"; ${known}`);
  refused(() => own.restrict({ allow: ['a', 'global', 'own'] }), `tools.restrict() names unknown inherited tools "a", "own"; ${known}`);
  refused(() => inMode(() => tools.restrict({ allow: ['preset'] })), 'tools.restrict() names unknown inherited tool "preset"; known inherited tools: global');
  refused(() => own.restrict({}), /^tools\.restrict\(\{\}\) is a no-op/);
  refused(() => own.restrict({ deny: ['run_code'] }), /reserved PTC program entry "run_code"/);
  refused(() => tools.restrict({ deny: ['global'] }), /requires a scoped context/);

  // A plugin narrows in two passes: the names it waits for stay known, and a
  // tool the Host has yet to list is hidden from the step too.
  const first = own.restrict({ allow: ['global'] });
  tools.register(tool('late'));
  assert.equal(chat(), 'global own');
  assert.deepEqual([sorted(own.names(agent).restrictable), sorted(own.names(agent).known)], ['global host late preset', 'global host late own preset']);
  assert.equal(sorted(await tools.resolveRoute(agent, { provider: 'any' }, undefined, [{ name: 'host' }, { name: 'global' }])), 'host late preset');
  own.restrict({ allow: ['global', 'late'] });
  first();
  assert.equal(chat(), 'global late own');
  // `process.exit` drops what stderr still holds, so it waits for the last write.
  console.error('tool-restrictions-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "tool-restrictions-passed",
    );
}
