// The model's search tool tells a refused search from a broken one by the error
// class of the package it brings.
async function asPackageSearchError(error) {
  const caller = activationContext.getStore()?.moduleUrl?.();
  if (!caller?.startsWith('file:') || !String(error?.code).startsWith('SESSION_SEARCH_')) return error;
  let SessionSearchError;
  try {
    const file = createRequire(caller).resolve('@deepseek-ai/dsh-session-search');
    ({ SessionSearchError } = await import(pathToFileURL(file).href));
  } catch {
    // A plugin from before that package.
    return error;
  }
  if (typeof SessionSearchError !== 'function' || error instanceof SessionSearchError) return error;
  return new SessionSearchError(error.message, error.code, { cause: error });
}

// `ctx.sessionSearch` of 0.4.0: the Host searches the stored chats.
function makeSessionSearchProjection() {
  const failed = (message, code) => Object.assign(new Error(message), { name: 'SessionSearchError', code: `SESSION_SEARCH_${code}` });
  const capabilities = () => {
    try {
      return hostServiceCallSync('sessionSearch/capabilities', {});
    } catch {
      // This Host keeps no chats, or has not opened them yet.
      return { enabled: false, indexedFields: [], maxLimit: 100 };
    }
  };
  const ask = async (operation, query, { signal, ...options } = {}) => {
    const aborted = () => failed('the session search was aborted', 'ABORTED');
    if (signal?.aborted) throw await asPackageSearchError(aborted());
    if (!capabilities().enabled) throw await asPackageSearchError(failed('session search is not available', 'DISABLED'));
    let abort;
    const left = new Promise((_, reject) => {
      abort = () => reject(aborted());
      signal?.addEventListener('abort', abort, { once: true });
    });
    try {
      return await Promise.race([hostServiceCall(`sessionSearch/${operation}`, { query, options }), left]);
    } catch (error) {
      throw await asPackageSearchError(error);
    } finally {
      signal?.removeEventListener('abort', abort);
    }
  };
  return {
    __bridgeProjection: 'sessionSearch',
    capabilities,
    async *stream(query, options) {
      const { items, ...done } = await ask('search', query, options);
      if (items.length > 0) yield { type: 'matches', items };
      yield { type: 'done', ...done };
    },
    search: (query, options) => ask('search', query, options),
    searchSession: (query, options) => ask('searchSession', query, options),
  };
}
