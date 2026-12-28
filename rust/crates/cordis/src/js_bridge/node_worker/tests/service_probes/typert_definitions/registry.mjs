// A double of the original's `dsh-typert-registry`: what the gateway reads and
// what a plugin needs to add to it. The ignored probes run the original.
class Registry {
  definitions = new Map();
  seen = new Set();
  packages = new Set();
  listeners = new Set();
  providers = new Map();
  known = new Map();

  constructor(ctx) {
    this.ctx = ctx;
    Object.defineProperty(this, Symbol.for('cordis.tracker'), { value: { property: 'ctx' } });
    ctx.provide('typert', this);
  }

  get local() {
    const { ctx, definitions, seen, listeners } = this;
    return {
      get: (endpoint) => definitions.get(endpoint),
      hasSeen: (endpoint) => seen.has(endpoint),
      list: () => [...definitions.values()],
      subscribe: (listener) => ctx.effect(() => { listeners.add(listener); return () => { listeners.delete(listener); }; }),
    };
  }

  get lookups() {
    const { ctx, providers, known } = this;
    return {
      register(key, provider) {
        known.set(key, { ...provider, key });
        return ctx.effect(() => { providers.set(key, provider); return () => { providers.delete(key); }; });
      },
      get: (key) => providers.get(key),
      definitions: () => [...known.values()],
    };
  }

  get contexts() { return { getHost: () => undefined }; }

  register({ package: name, invocations }) {
    const { ctx, packages, definitions, seen, listeners } = this;
    if (packages.has(name)) throw new Error(`typert: package face "${name}#host" is already registered`);
    const entries = invocations.map((invocation) => [`${invocation.namespace}/${invocation.method}`, invocation]);
    const taken = entries.find(([endpoint]) => definitions.has(endpoint));
    if (taken !== undefined) throw new Error(`typert: local endpoint "${taken[0]}" is already registered`);
    const changed = () => { for (const [key] of entries) for (const listener of listeners) listener({ kind: 'local', key }); };
    return ctx.effect(() => {
      packages.add(name);
      for (const [endpoint, invocation] of entries) { definitions.set(endpoint, invocation); seen.add(endpoint); }
      changed();
      return () => {
        packages.delete(name);
        for (const [endpoint] of entries) definitions.delete(endpoint);
        changed();
      };
    });
  }
}

export function apply(ctx) { new Registry(ctx); }
