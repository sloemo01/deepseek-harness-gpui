// Registration and execution have different lifetimes. The host owns admission,
// child identity and publication; only the worker can hold the actual provider,
// parent Agent, cancellation channel and execution handle.
import { randomUUID as subagentUuid } from 'node:crypto';

const workerSubagentProviders = new Map();
const workerSubagentRuns = new Map();
// sessions.enter consults the same reservations while the native host is
// admitting a provider handle and until that exact handle finishes teardown.
const workerSubagentChildIds = new Map();

function requireWorkerChildId(id) {
  if (enteredLocalSessions.has(id) || workerSubagentChildIds.has(id)) {
    throw subagentProviderError('DUPLICATE_CHILD', `subagent session "${id}" is already live`);
  }
}

function subagentProviderError(code, message) {
  return Object.assign(new Error(message), { name: 'SubagentError', code });
}

function registerSubagentProvider(provider) {
  const ctx = this?.ctx;
  if (typeof ctx?.effect !== 'function') {
    throw subagentProviderError('INACTIVE_EFFECT', 'subagent registration requires a calling plugin context');
  }
  const { name, capabilities, inheritsParentContext, agentRouteDefaults, continuable } = provider;
  if (continuable !== true && typeof provider.start !== 'function') {
    throw subagentProviderError('UNSUPPORTED_CAPABILITY', `subagent provider "${name}" must declare continuable or implement start`);
  }
  if (subagentMirror.providers.has(name)) {
    throw subagentProviderError('DUPLICATE_PROVIDER', `a subagent provider named "${name}" is already registered`);
  }
  const fnId = subagentUuid();
  const entry = { provider, fnId };
  const owner = activationContext.getStore();
  const release = () => {
    if (workerSubagentProviders.get(name) !== entry) return;
    workerSubagentProviders.delete(name);
    workerFunctions.delete(fnId);
    subagentMirror.providers.delete(name);
    try {
      hostServiceCallSync('subagents/unregisterProvider', { name, fnId });
    } finally {
      void workerEvents.parallel(null, 'subagent/provider-removed', name)
        .catch(error => console.error('subagent/provider-removed', error));
    }
  };
  const register = () => {
    const reply = hostServiceCallSync('subagents/registerProvider', {
      provider: { name, capabilities, inheritsParentContext, agentRouteDefaults, continuable }, fnId,
    });
    if (!reply?.ok) throw subagentProviderError(reply?.code, reply?.message ?? 'subagent registration failed');
    workerSubagentProviders.set(name, entry);
    subagentMirror.providers.set(name, provider);
    workerFunctions.set(fnId, call => activationContext.run(owner, () => startSubagentExecution(entry, call)));
    return release;
  };
  // Bind rollback before running synchronous added listeners. A failed listener
  // must not leave a hidden registration in either realm.
  let dispose;
  try {
    dispose = ctx.effect(register, 'subagents.registerProvider()');
    workerEvents.emit('subagent/provider-added', provider);
    return dispose;
  } catch (error) {
    // Remove the failed effect from its owner as well as from the registry.
    release();
    dispose?.();
    throw error;
  }
}

async function startSubagentExecution(entry, { op, runId, request }) {
  const { provider } = entry;
  if (op !== 'start' || provider.continuable === true || workerSubagentProviders.get(provider.name) !== entry) {
    throw subagentProviderError('PROVIDER_CHANGED', `subagent provider "${provider.name}" changed during startup; retry the delegation`);
  }
  const parent = agentMirror.get(request.parent.id);
  if (!parent) throw subagentProviderError('UNAUTHORIZED', 'subagent creation requires the exact live parent agent');
  const state = workerSubagentRuns.get(runId);
  if (!state || state.entry !== entry || state.parent !== parent || state.started || workerFunctions.get(runId) !== state.pendingControl) {
    throw new Error('invalid subagent execution identity');
  }
  state.started = true;
  const { controller } = state;
  const { signal } = controller;
  let run, childId, disposal, finishing;
  const dispose = () => disposal ??= Promise.resolve().then(() => run.dispose());
  const forget = () => {
    if (workerSubagentChildIds.get(childId) === runId) workerSubagentChildIds.delete(childId);
    workerFunctions.delete(runId);
    workerSubagentRuns.delete(runId);
  };
  try {
    signal.throwIfAborted();
    run = await provider.start({ ...request, parent, signal });
    // Observe rejection immediately, even if publication is delayed or refused.
    const outcome = Promise.resolve(run.result).then(result => ({ result }), error => ({ error: String(error?.message ?? error) }));
    signal.throwIfAborted();
    childId = run.id;
    if (typeof childId !== 'string' || !childId || typeof run.dispose !== 'function') throw new Error('invalid subagent run');
    requireWorkerChildId(childId);
    workerSubagentChildIds.set(childId, runId);
    const finish = async () => {
      const envelope = await outcome;
      try { await dispose(); }
      catch (error) { envelope.disposeError = String(error?.message ?? error); }
      return envelope;
    };
    const control = async ({ op }) => {
      if (op === 'finish') return finishing ??= finish().finally(forget);
      if (op !== 'abort' && op !== 'rollback') throw new Error('invalid subagent run operation');
      controller.abort();
      try { await dispose(); }
      finally { if (op === 'rollback') forget(); }
    };
    const owner = activationContext.getStore();
    workerFunctions.set(runId, call => activationContext.run(owner, () => control(call)));
    return { id: childId };
  } catch (error) {
    controller.abort();
    if (typeof run?.dispose === 'function') await dispose().catch(() => undefined);
    forget();
    throw error;
  }
}

function assertSubagentOutputSchema(schema) {
  if (schema === undefined) return;
  assertSupportedJsonSchema(schema);
  if (!Object.hasOwn(schema, 'type') || schema.type !== 'object') {
    throw new JsonSchemaError(['schema.type must be "object" (structured output is object-rooted)']);
  }
}

async function startWorkerSubagent(spec) {
  const { parent, signal, ...options } = spec;
  const entry = workerSubagentProviders.get(spec.provider);
  if (!parent || agentMirror.get(parent.id) !== parent) {
    throw subagentProviderError('UNAUTHORIZED', 'subagent creation requires the exact live parent agent');
  }
  if (entry.provider.continuable === true && options.childId !== undefined) requireWorkerChildId(options.childId);
  assertSubagentOutputSchema(options.outputSchema);
  signal.throwIfAborted();
  const runId = subagentUuid();
  const controller = new AbortController();
  const cancel = () => controller.abort(signal.reason);
  signal.addEventListener('abort', cancel, { once: true });
  // A host drain may race admission, before start() has returned a handle.
  // Give it a cancellation address before yielding to the host.
  const pendingControl = async ({ op }) => {
    if (op !== 'abort' && op !== 'rollback') throw new Error('subagent run is not yet published');
    controller.abort();
  };
  workerSubagentRuns.set(runId, { controller, entry, parent, pendingControl });
  if (entry.provider.continuable !== true) workerFunctions.set(runId, pendingControl);
  const rollback = async () => {
    await workerFunctions.get(runId)?.({ op: 'rollback' }).catch(() => undefined);
    workerFunctions.delete(runId);
    workerSubagentRuns.delete(runId);
  };
  let facts;
  try {
    facts = await hostServiceCall('subagents/startProvider', {
      spec: { ...options, parent: { id: parent.id } }, fnId: entry.fnId, runId,
    });
    if (facts?.error != null) throw subagentProviderError(facts.code, facts.error);
    if (typeof facts?.childId !== 'string' || !facts.childId) throw new Error('subagent activation receipt lacks a child id');
  } catch (error) {
    await rollback();
    signal.throwIfAborted();
    throw error;
  } finally {
    // The activation spec owns cancellation only through publication. The
    // provider's distinct signal remains live until the manager cancels it.
    signal.removeEventListener('abort', cancel);
  }
  const { childId, name, messageId } = facts;
  const identity = { childId, runId };
  const settled = hostServiceCall('subagents/providerResult', identity)
    .catch(async error => { await rollback(); throw error; })
    .finally(() => workerSubagentRuns.delete(runId));
  const result = settled.then(envelope => {
    if (envelope.error != null) throw new Error(envelope.error);
    return envelope.result;
  });
  void result.catch(() => undefined);
  let disposal;
  const dispose = () => disposal ??= hostServiceCall('subagents/disposeProviderRun', identity).then(async () => {
    const envelope = await settled;
    if (envelope.disposeError != null) throw new Error(envelope.disposeError);
  });
  if (signal.aborted) {
    await dispose();
    signal.throwIfAborted();
  }
  return { childId, name, ...(messageId === undefined ? {} : { messageId }), result, dispose };
}
