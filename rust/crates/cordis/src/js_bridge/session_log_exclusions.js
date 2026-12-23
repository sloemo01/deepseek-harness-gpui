// rc.4 SessionLogDeepSeekService.registerExclusion. Only eligibility predicates
// live here. The native contributor owns delivery and receives no JS callbacks.
let sessionLogDomain;
let lastSessionLogGeneration = 0n;

function sessionLogExclusionCount() {
  return sessionLogDomain?.rules.size ?? 0;
}

function retireSessionLogDomain() {
  const current = sessionLogDomain;
  if (!current) return;
  sessionLogDomain = undefined;
  current.rules.clear();
  if (serviceRegistry.sessionLogDeepSeek === current.service) {
    delete serviceRegistry.sessionLogDeepSeek;
    serviceOwners.delete('sessionLogDeepSeek');
    reportedRootServiceNames.delete('sessionLogDeepSeek');
  }
}

function disposeSessionLogDeepSeek(marker) {
  const generation = marker?.generation;
  const id = dataGenerationNumber(generation);
  if (!id || id < lastSessionLogGeneration) return;
  // A delayed snapshot must not resurrect a generation after its withdrawal.
  lastSessionLogGeneration = id;
  retireSessionLogDomain();
}

function syncSessionLogDeepSeek(marker) {
  const generation = marker?.generation;
  const id = dataGenerationNumber(generation);
  if (!id || id <= lastSessionLogGeneration) return;
  if (serviceRegistry.sessionLogDeepSeek !== undefined &&
      serviceRegistry.sessionLogDeepSeek !== sessionLogDomain?.service) return;
  retireSessionLogDomain();
  lastSessionLogGeneration = id;
  const domain = { generation, rules: new Set(), revision: 0, service: undefined, failed: false };
  const live = () => sessionLogDomain === domain && serviceRegistry.sessionLogDeepSeek === domain.service;
  function changed() {
    // Synchronous publication closes the window in which a caller could have
    // a registration handle while the Host still sees zero rules. This host
    // method only records a count and never waits on the worker.
    domain.revision++;
    try {
      if (hostServiceCallSync('sessionLogDeepSeek/rules', { generation, count: domain.rules.size }) === true) return;
    } catch {
      // Never include transport details or a caller's data in a diagnostic.
    }
    domain.failed = true;
    throw new Error('sessionLogDeepSeek: exclusion registration unavailable');
  }
  function registerExclusion(exclude) {
    if (typeof exclude !== 'function') throw new TypeError('expected an exclusion predicate');
    if (!live() || domain.failed) throw new Error('sessionLogDeepSeek: inactive provider');
    // Register distinct entries even if the function object is reused. The
    // tracked context owns removal on explicit disposal or plugin unload.
    const entry = { exclude };
    return this.ctx.effect(() => {
      domain.rules.add(entry);
      try { changed(); } catch (error) {
        domain.rules.delete(entry);
        throw error;
      }
      return () => {
        if (!live() || !domain.rules.delete(entry)) return;
        changed();
      };
    }, 'sessionLogDeepSeek.registerExclusion()');
  }
  // A frozen data property cannot be wrapped by the calling-fiber proxy.
  // Keep the surface immutable while allowing the proxy to bind the method.
  domain.service = Object.freeze({
    __bridgeProjection: 'sessionLogDeepSeek',
    [CORDIS_TRACKER_SYMBOL]: { property: 'ctx' },
    get registerExclusion() { return registerExclusion; },
  });
  sessionLogDomain = domain;
  serviceRegistry.sessionLogDeepSeek = domain.service;
  serviceOwners.set('sessionLogDeepSeek', 'bridge-projection');
  firePendingInjects();
}

// Reserved Host hook, not a public event chain. No generic listener can
// replace a conservative decision with an allow. Never pass input through.
function checkSessionLogExclusions(input) {
  const domain = sessionLogDomain;
  if (!domain || domain.service !== serviceRegistry.sessionLogDeepSeek ||
      !input || typeof input !== 'object' || Array.isArray(input) ||
      input.generation !== domain.generation || typeof input.sessionId !== 'string' ||
      input.sessionId.length === 0 || (input.purpose !== undefined && typeof input.purpose !== 'string') ||
      Object.keys(input).some(name => !['generation', 'sessionId', 'purpose'].includes(name))) return null;
  const { generation, rules, revision } = domain;
  const deny = () => ({ generation, excluded: true });
  if (domain.failed) return deny();
  const facts = Object.freeze({
    sessionId: input.sessionId,
    ...(input.purpose === undefined ? {} : { purpose: input.purpose }),
  });
  for (const { exclude } of rules) {
    try {
      const result = exclude(facts);
      if (result !== false) {
        // This protocol is synchronous. A Promise must never mean allow, and
        // its rejection must not terminate the worker. Don't await thenables.
        if (result && typeof result === 'object') {
          try { Promise.prototype.then.call(result, undefined, () => {}); } catch {}
        }
        return deny();
      }
    } catch { return deny(); }
    // Changes during a check invalidate its answer, even if the count is equal.
    if (domain !== sessionLogDomain || domain.failed || revision !== domain.revision) return deny();
  }
  return { generation, excluded: false };
}
