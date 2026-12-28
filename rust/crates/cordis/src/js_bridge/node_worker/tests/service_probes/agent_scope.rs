use super::*;

/// rc.4 tags each agent's context with the agent itself, below its preset. A
/// plugin that registers the same skill for every agent it hears of keeps them
/// apart that way, and logs through the same context.
#[test]
fn a_registration_for_one_agent_stays_with_that_agent() {
    run_worker_module_driver(
        "agent-scope",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  // The parts of `@deepseek-ai/dsh-scope` and of the skill registry that count here.
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'agent-scope-'));
  const home = path.join(root, 'node_modules/@deepseek-ai/dsh-scope');
  fs.mkdirSync(home, { recursive: true });
  fs.writeFileSync(path.join(home, 'package.json'), '{"name":"@deepseek-ai/dsh-scope","type":"module","main":"index.js"}');
  fs.writeFileSync(path.join(home, 'index.js'), `
const kScope = Symbol('dsh.scope');
const parents = new WeakMap();
export function bindScopeParent(key, parent) {
  if (parents.has(key)) throw new Error('already bound to a parent');
  parents.set(key, parent);
  return { rebind(next) { parents.set(key, next); } };
}
export function createScope(ctx, key) {
  const fiber = ctx.plugin(function scope() {});
  return { ctx: fiber.ctx.extend({ [kScope]: key }) };
}
export const scopeOf = (ctx) => ctx[kScope];
export const scopeChainOf = (key) => { const chain = []; for (let at = key; at !== undefined; at = parents.get(at)) chain.push(at); return chain; };
`);
  const { scopeOf, scopeChainOf } = await import(pathToFileURL(path.join(home, 'index.js')).href);
  const layers = new Map();
  const skills = {
    register(skill) {
      const key = scopeOf(this.ctx);
      const layer = layers.get(key) ?? new Set();
      if (layer.has(skill)) { this.ctx.logger.warn(`skill ${skill} twice`); return false; }
      layers.set(key, layer.add(skill));
      return true;
    },
    list({ scope } = {}) { return [...scopeChainOf(scope), undefined].flatMap((key) => [...layers.get(key) ?? []]).sort(); },
  };
  Object.defineProperty(skills, 'ctx', { value: undefined, writable: true });
  Object.defineProperty(skills, Symbol.for('cordis.tracker'), { value: { property: 'ctx' } });
  serviceRegistry.skills = skills;
  layers.set(undefined, new Set(['everywhere']));

  // One agent is there before the package is known, the other comes later.
  const activation = { disposers: [] };
  applyAgentSnapshot([{ id: 'first', scopeKey: '1', routingKey: 7 }, { id: 'second', scopeKey: '2', routingKey: 7 }]);
  const first = mirrorAgent('first');
  await learnScopePackage(pathToFileURL(path.join(root, 'plugin.mjs')).href);
  const preset = retainPresetScope(7, activation);
  layers.set(preset.oracleKey, new Set(['preset']));
  const second = mirrorAgent('second');
  for (const agent of [first, second]) assert.equal(agent.ctx.get('skills').register('own'), true, agent.id);
  assert.equal(first.ctx.skills.register('own'), false, 'the second time it is a duplicate, told in the log');
  second.ctx.plugin({ apply(ctx) { ctx.skills.register('nested'); } });

  const caller = { [presetScopeContext]: preset };
  const seen = (scope) => serviceForCaller(caller, 'skills', skills).list({ scope });
  assert.deepEqual(seen(first), ['everywhere', 'own', 'preset']);
  assert.deepEqual(seen(second), ['everywhere', 'nested', 'own', 'preset']);
  assert.deepEqual(seen(undefined), ['everywhere', 'preset']);
  assert.deepEqual(skills.list({ scope: first }), ['everywhere', 'own', 'preset'], 'also without a preset around the caller');

  // A blank chat that changes its preset takes its own registrations along.
  const other = retainPresetScope(8, activation);
  layers.set(other.oracleKey, new Set(['other']));
  applyAgentFacts({ id: 'first', scopeKey: '1', routingKey: 8 });
  assert.deepEqual(seen(first), ['everywhere', 'other', 'own']);
  assert.deepEqual(seen(second), ['everywhere', 'nested', 'own', 'preset']);
  fs.rmSync(root, { recursive: true });
  // `process.exit` drops what stderr still holds, so it waits for the last write.
  console.error('agent-scope-passed'); process.stderr.write('\n', () => process.exit(0));
} catch (error) { console.error(error?.stack ?? error); process.stderr.write('\n', () => process.exit(1)); }
"#,
        "agent-scope-passed",
    );
}
