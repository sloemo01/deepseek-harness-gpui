// The Host's half of `deepseekLlmApiExtensions`: it asks for the fields of each
// DeepSeek request, and tells when the provider took them. The registry and its
// providers are plugins of this worker.
const LLM_EXTENSION_LIMIT_MS = 10_000;
const preparedLlmExtensions = new Map();

async function prepareLlmExtensions({ id, hostname, sessionId, purpose }, _fallback, signal) {
  const registry = serviceRegistry.deepseekLlmApiExtensions;
  if (typeof registry?.prepare !== 'function') return { fields: {} };
  // Providers look the chat up by its id.
  if (sessionId !== undefined && !agentMirror.has(sessionId)) {
    ensureMirrorHydration();
    await mirrorHydration;
  }
  let body;
  const prepared = await registry.prepare({
    hostname,
    ...(sessionId === undefined ? {} : { sessionId }),
    ...(purpose === undefined ? {} : { purpose }),
    signal: AbortSignal.any([signal, AbortSignal.timeout(LLM_EXTENSION_LIMIT_MS)]),
    // The whole conversation: fetched only for a provider that reads it.
    get body() { return body ??= Object.freeze(hostServiceCallSync('deepseekLlmApiExtensions/body', { id })); },
  });
  // A value JSON cannot hold drops every field, as in rc.4, and is not accepted.
  const fields = JSON.parse(JSON.stringify(prepared.fields));
  preparedLlmExtensions.set(id, prepared);
  // Requests the provider refused never come back.
  if (preparedLlmExtensions.size > 64) preparedLlmExtensions.delete(preparedLlmExtensions.keys().next().value);
  return { fields };
}

async function acceptLlmExtensions({ id }) {
  const prepared = preparedLlmExtensions.get(id);
  preparedLlmExtensions.delete(id);
  await prepared?.accept();
  return null;
}
