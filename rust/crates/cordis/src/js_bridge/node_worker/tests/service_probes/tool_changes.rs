//! Who is told of a changed tool, and when.

use super::*;

/// rc.4 tells of a change to the tools inside the call that makes it, once,
/// and undoes what a listener refuses.
#[test]
fn a_changed_tool_is_told_inside_the_call() {
    run_worker_module_driver(
        "tool-changes",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  hostServiceCall = async () => null;
  const tool = (name) => ({ name, description: name, parameters: {}, output: { schema: {}, render: () => [] }, execute: async () => name });
  const tools = makeToolsProjection();
  serviceRegistry.tools = tools;
  applyAgentSnapshot([{ id: 'chat', scopeKey: '1' }]);
  const agent = mirrorAgent('chat');
  let heard = 0;
  workerEvents.on('tools/change', () => { heard += 1; });
  const told = () => { const count = heard; heard = 0; return count; };
  const names = () => tools.getAll(agent).map((entry) => entry.name).sort();
  const registry = (...listed) => ({
    getAll: () => listed, get: (name) => listed.find((entry) => entry.name === name), include: () => () => {},
  });

  const changes = {
    'a tool': () => tools.register(tool('global')),
    'an agent\'s tool': () => agent.ctx.tools.register(tool('own')),
    'an included registry': () => tools.include(registry(tool('first'), tool('second'))),
    'one an agent includes': () => tools.includeForAgent(agent, registry(tool('third'), tool('fourth'))),
    'a filter': () => tools.restrict({ deny: ['global'] }, agent),
  };
  for (const [what, make] of Object.entries(changes)) {
    const before = names();
    const undo = make();
    assert.equal(told(), 1, `${what} is told once`);
    undo();
    assert.equal(told(), 1, `the end of ${what} is told once`);
    undo();
    assert.equal(told(), 0, `${what} ends once`);
    assert.deepEqual(names(), before);
  }

  // A listener that throws refuses the change; the others still hear of it.
  const stop = workerEvents.on('tools/change', () => { throw new Error('refused'); }, { prepend: true });
  for (const [what, make] of Object.entries(changes)) {
    const before = names();
    assert.throws(make, (error) => error instanceof AggregateError
      && error.message === 'one or more listeners of event "tools/change" failed' && error.errors[0].message === 'refused', what);
    assert.equal(told(), 2, `${what} is told, and that it is undone`);
    assert.deepEqual(names(), before, what);
  }
  const root = registry(tool('root'));
  assert.throws(() => tools.setRoot(root), AggregateError);
  assert.equal(told(), 2, 'a refused root is told, and that it is undone');
  assert.deepEqual(names(), []);
  stop();
  tools.register(tool('global'));
  assert.deepEqual([told(), names()], [1, ['global']]);

  // One that rejects is logged.
  const rejects = workerEvents.on('tools/change', async () => { throw new Error('late'); });
  tools.register(tool('stays'));
  assert.deepEqual([told(), names()], [1, ['global', 'stays']]);
  rejects();

  const unselect = tools.setRoot(root);
  assert.deepEqual([told(), names()], [1, ['root']]);
  assert.deepEqual(tools.registrations.getAll(agent).map((entry) => entry.name).sort(), ['global', 'stays'], 'whatever the root');
  assert.equal(tools.registrations.get('root', agent), undefined);
  unselect();
  assert.equal(told(), 1, 'the end of a root is told once');
  // `process.exit` drops what stderr still holds, so it waits for the last write.
  console.error('tool-changes-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "tool-changes-passed",
    );
}
