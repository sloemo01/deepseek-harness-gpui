// Host work whose original event lets listeners change the outcome. The Host
// asks only while a plugin listens, and stays the end of every chain.

// The mirrored agent with the whole log the Host has now.
async function hookAgent(agentId) {
  ensureMirrorHydration();
  if (!agentMirror.has(agentId)) await mirrorHydration;
  await catchUpMirror(agentId);
  return mirrorAgent(agentId);
}

// `next()` checks and commits the directory in the Host, so a listener may
// refuse it before, or read the move in the log after.
async function accessWorkingDirectory({ agentId, path }, _fallback, signal) {
  const agent = await hookAgent(agentId);
  return workerEvents.waterfall(null, 'working-directory/access', { agent, path, signal }, async () => {
    const { directory, error } = await hostInvoke('workingDirectory', 'next', {});
    if (error !== undefined) {
      const { WorkingDirectoryError } = error.code === undefined ? {} : (await importPackageFromPlugins('@deepseek-ai/dsh-working-directory')) ?? {};
      throw WorkingDirectoryError === undefined
        ? Object.assign(new Error(error.message), error)
        : new WorkingDirectoryError(error.message, error.code);
    }
    await catchUpMirror(agentId);
    return directory;
  });
}

// Only the logged copy of a program's tool result changes.
async function shapeDispatchLog({ dispatch, ...input }, _fallback, signal) {
  const exec = hookExecution(input, signal);
  const entry = { exec, ...exec.agent === undefined ? {} : { agent: exec.agent }, ...dispatch };
  return workerEvents.waterfall(hookReceiver(exec), 'tools/ptc-dispatch-log', entry, () => Promise.resolve(dispatch.content));
}

// What `llm/stream` listeners threw, for a later listener that is told of it.
// The Host passes the key along with the facts it works with.
const thrownErrors = new Map();
let nextThrownError = 1;

function noteThrown(error) {
  const thrown = `thrown-${nextThrownError++}`;
  thrownErrors.set(thrown, error);
  if (thrownErrors.size > 32) thrownErrors.delete(thrownErrors.keys().next().value);
  return { thrown, failure: llmFailureOf(error) };
}

// The original's `normalizeLlmFailure`: an error's own facts count if they
// agree with its code, and of other codes only those of a Harness error.
function llmFailureOf(error) {
  const own = (name) => {
    try {
      return Object.getOwnPropertyDescriptor(error, name)?.value;
    } catch {
      return undefined;
    }
  };
  try {
    const { message, code, status, providerRetryAfterMs, requestId, traceId, offloadImages } = (error instanceof Error && own('failure')) || {};
    const named = (value) => typeof value === 'string' && value.length > 0;
    if (named(message) && named(code) && code === own('code')
      && (status === undefined || (Number.isInteger(status) && status >= 100 && status <= 599))
      && (providerRetryAfterMs === undefined || (Number.isFinite(providerRetryAfterMs) && providerRetryAfterMs > 0))
      && (requestId === undefined || named(requestId))
      && (offloadImages === undefined || (Number.isSafeInteger(offloadImages) && offloadImages > 0))) {
      return JSON.parse(JSON.stringify({ message, code, status, providerRetryAfterMs, requestId, traceId, offloadImages }));
    }
  } catch { /* a getter of a foreign error */ }
  let message;
  try {
    message = error instanceof Error ? error.message : String(error);
  } catch { /* the text below stands in */ }
  return {
    message: typeof message === 'string' && message.length > 0 ? message : 'LLM adapter failed',
    code: harnessIdentity(error)?.[1] || 'UNKNOWN',
  };
}

// A listener answers true once it changed the summary's input in the log.
async function recoverSummary({ sourceEventSeqs, error, ...input }, _fallback, signal) {
  const { agent } = hookAgentPayload(input, signal);
  const { message, code, thrown, ...facts } = error;
  const { LlmError } = code === undefined ? {} : (await importPackageFromPlugins('@deepseek-ai/dsh-llm')) ?? {};
  const failure = thrownErrors.has(thrown) ? thrownErrors.get(thrown) : LlmError === undefined || message === ''
    ? Object.assign(new Error(message), code === undefined ? {} : { code, failure: error })
    : new LlmError(message, code, facts);
  const payload = { session: agent.session, sourceEventSeqs, error: failure, signal };
  return await workerEvents.waterfall(null, 'compaction/summary-error', payload, () => false) === true;
}

// What a listener threw goes back as facts: only the Host knows which text of
// it the person may see.
function prepareRequestHeaders({ request, headers }) {
  const prepared = new Headers(headers);
  try {
    const result = workerEvents.waterfall(null, 'llm-pi-ai/request-headers', Object.freeze(request), prepared, () => prepared);
    if (!(result instanceof Headers)) throw new TypeError('the listener returned no Headers');
    return { headers: Object.fromEntries(result) };
  } catch (error) {
    return { failed: { type: error instanceof TypeError, message: error instanceof Error ? error.message : null } };
  }
}

// A rule sees each record before it leaves the Mac. What throws keeps its own
// record back; no listener at all means that one was lost on the way here.
function applyTelemetryRules({ records }) {
  if (!lifecycleListeners.get('session-telemetry/record')?.some((hook) => hook.activation !== undefined)) return { gone: true };
  return { answers: records.map((record) => {
    try {
      const result = workerEvents.waterfall(null, 'session-telemetry/record', record, () => record);
      if (typeof result?.then === 'function') result.then(undefined, () => undefined);
      return { record: JSON.parse(JSON.stringify(result ?? null)) };
    } catch (error) {
      return { failed: error instanceof Error ? error.message : String(error) };
    }
  }) };
}

// Links a plugin adds to those the app prints at its start. The app's own
// links, which carry the login token, are not shown to it.
function collectEntryUrls({ baseUrl }) {
  const entries = [];
  workerEvents.emit('webserver/entry-url', baseUrl, entries);
  return entries.filter((entry) => typeof entry?.label === 'string' && typeof entry.url === 'string')
    .map(({ label, url, open }) => ({ label, url, open: open === true }));
}
