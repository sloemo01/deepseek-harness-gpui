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
    if (signal?.aborted) throw aborted();
    if (!capabilities().enabled) throw failed('session search is not available', 'DISABLED');
    let abort;
    const left = new Promise((_, reject) => {
      abort = () => reject(aborted());
      signal?.addEventListener('abort', abort, { once: true });
    });
    try {
      return await Promise.race([hostServiceCall(`sessionSearch/${operation}`, { query, options }), left]);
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
