// The native compaction provider owns policy, maintenance locks, durability,
// and the automatic listeners. A worker view only delegates explicit calls.
function installCompactionView(view, descriptor, moduleUrl) {
  const generation = descriptor?.generation;
  if (descriptor?.nativeCompaction !== true || !dataGenerationNumber(generation)) return;
  let projection;
  Object.defineProperty(view, 'compaction', {
    get() {
      // A journaled EvalScope can outlive its provider. Resolve the exact
      // mount, never the latest root service or another preset's engine.
      const current = hostServiceCallSync('compaction/current', { generation });
      if (current?.nativeCompaction !== true || current.generation !== generation) return undefined;
      return projection ??= makeCompactionProjection(generation, moduleUrl);
    },
  });
}

// The engine of an Agent's preset for a plugin outside it, whose own context
// has none.
function presetCompaction(ctx, agent) {
  const scopeKey = agentFactsById.get(agent.id)?.scopeKey;
  const marker = scopeKey === undefined ? undefined : hostServiceCallSync('agentPresets/compaction', { scopeKey });
  if (marker?.nativeCompaction !== true || !dataGenerationNumber(marker.generation)) return undefined;
  const caller = activationContext.getStore()?.moduleUrl?.();
  return traceServiceForCaller(ctx, makeCompactionProjection(marker.generation, caller));
}

function makeCompactionProjection(generation, moduleUrl) {
  function failure(error) {
    if (!['busy', 'cancelled', 'changed', 'summary', 'commit', 'persistence'].includes(error?.code)) return error;
    // command-compact checks instanceof, including the synchronous busy
    // branch. Resolve the class from the calling plugin's package tree.
    let ManualError;
    if (moduleUrl?.startsWith('file:')) {
      try { ManualError = createRequire(moduleUrl)('@deepseek-ai/dsh-compaction').ManualCompactionError; }
      catch { /* The native-only profile need not ship the JS package. */ }
    }
    if (typeof ManualError === 'function') return new ManualError(error.code, error.message, { cause: error });
    error.name = 'ManualCompactionError';
    return error;
  }

  function invoke(ctx, agent, signal, operation, params) {
    signal?.throwIfAborted();
    ctx?.fiber?.assertActive?.();
    if (activationContext.getStore()?.active === false) {
      throw Object.assign(new Error('inactive compaction owner'), { code: 'INACTIVE_EFFECT' });
    }
    const agentId = agent?.id;
    const scopeKey = agentFactsById.get(agentId)?.scopeKey;
    if (typeof agentId !== 'string' || agentMirror.get(agentId) !== agent || typeof scopeKey !== 'string' || !scopeKey) {
      throw new TypeError(`compaction.${operation} requires the exact live Agent`);
    }
    // No await before admission. In particular compactNow must have claimed
    // idle maintenance before a synchronous caller can enqueue another turn.
    let reservation;
    try {
      reservation = hostServiceCallSync('compaction/reserve', { generation, agentId, scopeKey, operation, ...params });
    } catch (error) { throw failure(error); }
    const ticket = { generation, reservationId: reservation.reservationId };
    let cancelled = false, settled = false, release, hostRun;
    function cancel() {
      if (settled || cancelled) return;
      cancelled = true;
      // Signal only. The synchronous channel must never await host work.
      try { hostServiceCallSync('compaction/cancel', ticket); }
      catch { /* A withdrawn handler already retired its reservations. */ }
    }
    try {
      release = ctx.effect(() => () => {
        if (settled) return;
        cancel();
        return hostRun?.then(() => {}, () => {});
      }, `compaction.${operation}`);
      signal?.addEventListener('abort', cancel, { once: true });
      signal?.throwIfAborted();
      hostRun = hostServiceCall('compaction/run', ticket);
    } catch (error) {
      cancel();
      signal?.removeEventListener('abort', cancel);
      void release?.();
      throw error;
    }
    return (async () => {
      try {
        // No race against a local Promise: the native transaction must close
        // its markers and settle the durability checkpoint before returning.
        let result;
        try { result = await hostRun; }
        catch (error) {
          signal?.throwIfAborted();
          throw failure(error);
        }
        signal?.throwIfAborted();
        if (cancelled) throw new DOMException('Compaction owner disposed', 'AbortError');
        return result;
      } finally {
        settled = true;
        signal?.removeEventListener('abort', cancel);
        await release();
      }
    })();
  }

  return {
    __bridgeProjection: 'compaction',
    [CORDIS_TRACKER_SYMBOL]: { property: 'ctx' },
    async compactIfNeeded(agent, trigger, signal) {
      if (trigger !== 'pressure' && trigger !== 'context-overflow') throw new TypeError('invalid compaction trigger');
      return invoke(this.ctx, agent, signal, 'compactIfNeeded', { trigger });
    },
    compactNow(agent, signal, sourceCommandId) {
      if (sourceCommandId !== undefined && typeof sourceCommandId !== 'string') throw new TypeError('invalid compaction command id');
      return invoke(this.ctx, agent, signal, 'compactNow', { sourceCommandId });
    },
    async compactRegion(start, end, agent, signal) {
      // Sequence IDs need not be monotone on the current visible surface.
      if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end)) throw new TypeError('invalid compaction range');
      return invoke(this.ctx, agent, signal, 'compactRegion', { start, end });
    },
  };
}
