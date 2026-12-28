use super::*;

/// rc.4 reads an included registry at every lookup. A plugin may include it
/// empty and fill it afterwards, or change it while the app runs.
#[test]
fn tools_an_included_registry_gains_later_are_offered() {
    run_worker_module_driver(
        "included-tools",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const tool = (name) => ({ name, description: name, parameters: {}, output: { schema: {}, render: () => [] }, execute: async () => name });
  const registry = (listed, admitted = () => true) => ({
    listed,
    getAll(agent) { return [...listed.values()].filter((entry) => admitted(entry.name, agent)); },
    get(name, agent) { return admitted(name, agent) ? listed.get(name) : undefined; },
  });
  const sent = [];
  hostServiceCall = async (service, params) => { sent.push([service, params.capture?.name ?? params.callbackId]); };
  const tools = makeToolsProjection();
  serviceRegistry.tools = tools;
  const names = (scope) => tools.getAll(scope).map((entry) => entry.name).sort();

  // Before the start is reported, a new tool travels in the report.
  const activation = { commandScope: undefined, toolCaptures: [], commandCaptures: [], disposers: [], active: true };
  const source = registry(new Map());
  const remove = activationContext.run(activation, () => tools.include(source));
  assert.deepEqual(names(), []);
  source.listed.set('help', tool('help'));
  tools.followInclusions();
  assert.deepEqual(activation.toolCaptures.map((capture) => capture.name), ['help']);

  // After it, the Host hears of the change before the model's next step.
  followRegistrations(activation);
  source.listed.set('late', tool('late'));
  source.listed.delete('help');
  const agent = mirrorAgent('chat');
  applyNativeToolCatalog('chat', []);
  assert.deepEqual(await tools.resolveRoute(agent, { provider: 'deepseek' }), []);
  assert.deepEqual(names(agent), ['late']);
  assert.deepEqual(sent.map(([service]) => service), ['registrations/remove', 'registrations/add']);
  assert.equal(sent[1][1], 'late');

  // A replaced definition is the one that answers.
  const second = tool('late');
  source.listed.set('late', second);
  assert.equal(tools.get('late'), second);

  // A list whose new name is taken leaves the other tools as they are.
  tools.register(tool('taken'));
  source.listed.set('taken', tool('taken'));
  assert.deepEqual(names(), ['late', 'taken']);

  remove();
  assert.deepEqual(names(), ['taken']);
  source.listed.set('after', tool('after'));
  assert.deepEqual(names(), ['taken'], 'a removed inclusion is not followed');

  // The same through one agent's own context.
  const own = registry(new Map(), (name, viewer) => viewer?.id === 'chat');
  const removeOwn = tools.includeForAgent(agent, own);
  own.listed.set('private', tool('private'));
  assert.deepEqual([names(agent), names()], [['private', 'taken'], ['taken']]);
  removeOwn();
  assert.deepEqual(names(agent), ['taken']);
  // `process.exit` drops what stderr still holds, so it waits for the last write.
  console.error('included-tools-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "included-tools-passed",
    );
}
