
// Routes `ctx.web` through the ChatGPT subscription when the host offers one.
// The host owns the subscription settings, credentials and requests
// (`codexWeb/*`); the worker owns the DSH providers and the order to try them.
// Replacing the two provider selectors covers both a request and the
// `searchReady()` / `fetchReady()` checks that decide whether a tool is offered.
const CODEX_FETCH_SOURCE = 'codex-subscription-fetch';
const CODEX_ROUTE = 'openai-codex';
const CODEX_UNAVAILABLE = new Set([
  'WEB_PROVIDER_CREDENTIAL_MISSING', 'WEB_PROVIDER_UNAVAILABLE',
  'WEB_PROVIDER_CONFIGURED_MISSING', 'WEB_PROVIDER_CONFIGURED_UNAVAILABLE',
]);
const FETCH_FALLBACK = new Set([
  'WEB_PROVIDER_ERROR', 'WEB_PROVIDER_CREDENTIAL_MISSING', 'WEB_FETCH_TIMEOUT',
  'WEB_FETCH_CERTIFICATE_INVALID', 'WEB_FETCH_CONNECTION_INTERRUPTED',
  'WEB_FETCH_CONNECTION_REFUSED', 'WEB_FETCH_CONNECTION_TIMEOUT', 'WEB_FETCH_DNS_FAILED',
  'WEB_FETCH_NETWORK_ERROR', 'WEB_FETCH_NETWORK_UNREACHABLE', 'WEB_FETCH_TOO_LARGE',
  'WEB_UNSUPPORTED_CONTENT_TYPE',
]);
const routedWebServices = new WeakSet();

// Checks under way that decide whether an Agent sees a web tool. The original's
// end before the next step can start; here they ask the Host.
const webToolChecks = new Set();
const WEB_TOOL_CHECK_MS = 2000;

function trackedWebToolCheck(check) {
  webToolChecks.add(check);
  const over = () => { webToolChecks.delete(check); };
  check.then(over, over);
  return check;
}

// Until those checks are over and their plugin has heard the answers. A source
// that does not answer leaves the tool as it was.
async function webToolChecksOver() {
  if (webToolChecks.size === 0) return;
  let timer;
  const late = new Promise((resolve) => { timer = setTimeout(resolve, WEB_TOOL_CHECK_MS, true); });
  while (webToolChecks.size > 0) {
    if (await Promise.race([Promise.allSettled([...webToolChecks]), late]) === true) break;
    await new Promise(setImmediate);
  }
  clearTimeout(timer);
}

async function subscriptionWebError(message, code) {
  const classes = await importPackageFromPlugins('@deepseek-ai/dsh-web');
  if (typeof classes?.WebError === 'function') return new classes.WebError(message, code);
  return Object.assign(new Error(message), { name: 'WebError', code });
}

function untilAborted(promise, signal) {
  if (signal === undefined) return promise;
  signal.throwIfAborted();
  return new Promise((resolve, reject) => {
    const abort = () => reject(signal.reason);
    signal.addEventListener('abort', abort, { once: true });
    promise.then(resolve, reject).finally(() => signal.removeEventListener('abort', abort));
  });
}

function routeWebThroughSubscription(web) {
  if (web === null || typeof web !== 'object' || routedWebServices.has(web)
      || typeof web.selectSearchProvider !== 'function' || typeof web.selectFetchProvider !== 'function') return;
  routedWebServices.add(web);
  const { selectSearchProvider, selectFetchProvider } = web;
  // The host names DSH's own sources, because the configured ones can be the
  // subscription's.
  const configured = (route) => route === undefined ? web : Object.create(web, {
    config: { value: {
      ...web.config,
      searchProvider: { get: () => route.nativeSearch ?? undefined },
      fetchProvider: { get: () => route.nativeFetch ?? undefined },
    } },
  });
  const nativeSearch = (route, llmProvider) => selectSearchProvider.call(configured(route), llmProvider);
  const nativeFetch = (route) => selectFetchProvider.call(configured(route));

  const caller = (llmProvider) => {
    const agent = serviceRegistry.agents?.currentInitiator?.();
    const context = agent?.session?.requestContext?.();
    return { provider: llmProvider ?? context?.provider, model: context?.model, sessionId: agent?.id };
  };
  // A host without a subscription does not answer, and DSH's own providers apply.
  const readRoute = () => hostServiceCall('codexWeb/route', {}).then((route) => route ?? undefined, () => undefined);
  const serves = (route, who) => route.otherModels || who.provider === CODEX_ROUTE;
  const codex = async (operation, input, who, signal) => {
    try {
      return await untilAborted(hostServiceCall('codexWeb/' + operation, { ...input, ...who }), signal);
    } catch (error) {
      if (signal?.aborted || typeof error?.code !== 'string') throw error;
      throw await subscriptionWebError(error.message, error.code);
    }
  };
  // Selection failures count as ready: the request itself then reports them.
  const nativeReady = async (select, llmProvider) => {
    let provider;
    try { provider = select(llmProvider); } catch (_selectionFailure) { return true; }
    return await provider.ready?.(llmProvider) ?? true;
  };

  web.selectSearchProvider = (selectedRoute) => ({
    id: 'codex-subscription-router',
    available: () => true,
    async ready(llmProvider) {
      const route = await readRoute();
      const dsh = () => nativeReady((provider) => nativeSearch(route, provider), llmProvider);
      if (!route || route.search === 'dsh' || !serves(route, caller(llmProvider))) return dsh();
      if (route.search === 'codex' || route.searchReady) return route.searchReady;
      return dsh();
    },
    async search(request, signal) {
      const who = caller(request.llmProvider ?? selectedRoute);
      const route = await readRoute();
      signal?.throwIfAborted();
      const dsh = async () => nativeSearch(route, request.llmProvider).search(request, signal);
      const subscription = () => codex('search', { query: request.query }, who, signal);
      if (!route || route.search === 'dsh' || !serves(route, who)) return dsh();
      if (route.search === 'codex') return subscription();
      const [first, second] = who.provider === CODEX_ROUTE ? [subscription, dsh] : [dsh, subscription];
      try {
        return await first();
      } catch (error) {
        if (!CODEX_UNAVAILABLE.has(error?.code) || signal?.aborted) throw error;
        try {
          return await second();
        } catch (fallback) {
          // Report the source this conversation's model is expected to use.
          throw CODEX_UNAVAILABLE.has(fallback?.code) ? error : fallback;
        }
      }
    },
  });

  // The reading order to try, or undefined to use DSH's own selection.
  const nativeSource = (route) => {
    try { return nativeFetch(route).id; } catch (_selectionFailure) { return undefined; }
  };
  const orderOf = (route) => {
    if (route.order?.length) return route.order;
    if (route.fetch === 'codex') return [CODEX_FETCH_SOURCE];
    if (route.fetch !== 'codex-fallback') return undefined;
    return [CODEX_FETCH_SOURCE, nativeSource(route)].filter(Boolean);
  };
  web.selectFetchProvider = () => ({
    id: 'codex-subscription-fetch-chain',
    available: () => true,
    async ready(llmProvider) {
      const route = await readRoute();
      const order = route && orderOf(route);
      if (!order) return nativeReady(() => nativeFetch(route), llmProvider);
      let unselectable = false;
      for (const id of order) {
        if (id === CODEX_FETCH_SOURCE) {
          if (!serves(route, caller(llmProvider))) unselectable = true;
          else if (route.fetchReady) return true;
          continue;
        }
        const provider = web.fetchProviders.get(id);
        if (!provider?.available()) unselectable = true;
        else if (await provider.ready?.(llmProvider) ?? true) return true;
      }
      return unselectable;
    },
    async fetch(request, signal) {
      const who = caller(request?.llmProvider);
      const route = await readRoute();
      signal?.throwIfAborted();
      const order = route && orderOf(route);
      if (!order) return nativeFetch(route).fetch(request, signal);
      const failures = [];
      for (const id of order) {
        let result;
        try {
          if (id === CODEX_FETCH_SOURCE) {
            if (!serves(route, who)) { failures.push(`${id} (WEB_PROVIDER_UNAVAILABLE)`); continue; }
            result = await codex('fetch', { url: request.url }, who, signal);
          } else {
            const provider = web.fetchProviders.get(id);
            if (!provider) { failures.push(`${id} (WEB_PROVIDER_CONFIGURED_MISSING)`); continue; }
            if (!provider.available()) { failures.push(`${id} (WEB_PROVIDER_CONFIGURED_UNAVAILABLE)`); continue; }
            result = await provider.fetch(request, signal);
          }
        } catch (error) {
          signal?.throwIfAborted();
          if (!FETCH_FALLBACK.has(error?.code)) throw error;
          failures.push(`${id} (${error.code})`);
          continue;
        }
        signal?.throwIfAborted();
        if (result.statusCode < 200 || result.statusCode >= 300) { failures.push(`${id} (HTTP ${result.statusCode})`); continue; }
        if (!result.body.content.trim()) { failures.push(`${id} (WEB_FETCH_EMPTY_BODY)`); continue; }
        if (failures.length === 0) return result;
        const notice = `[Reader fallback: ${failures.join('; ')}; used provider ${id}.]`;
        const escaped = notice.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
        const content = result.body.kind === 'html'
          ? `<p>${escaped}</p>\n${result.body.content}`
          : `${notice}\n\n${result.body.content}`;
        return { ...result, body: { ...result.body, content } };
      }
      throw await subscriptionWebError(`Webpage reading order failed: ${failures.join('; ')}`, 'WEB_FETCH_CHAIN_FAILED');
    },
  });

  for (const question of ['searchReady', 'fetchReady']) {
    const ask = web[question];
    if (typeof ask === 'function') web[question] = (llmProvider) => trackedWebToolCheck(ask.call(web, llmProvider));
  }

  // DSH's settings card lists the subscription's sources next to its own.
  web.subscriptionProviders = async () => {
    const { search, fetch } = web.listProviders();
    if (await readRoute() === undefined) return { search, fetch };
    return {
      search: [...search, { id: 'codex-subscription', title: 'Codex Subscription' },
        { id: 'codex-subscription-dsh', title: 'DSH (Codex Subscription)' },
        { id: 'codex-subscription-auto', title: 'Codex Subscription (Auto)' }],
      fetch: [...fetch, { id: CODEX_FETCH_SOURCE, title: 'Codex Subscription' },
        { id: 'codex-subscription-fetch-fallback', title: 'Codex → DSH' },
        { id: 'codex-subscription-fetch-chain', title: 'Webpage reading order' }],
    };
  };

  // The settings page offers these sources and shows the order in effect.
  web.subscriptionFetchSources = async () => {
    const route = await readRoute();
    // A provider may read the DeepSeek credentials to answer `available()`; outside
    // a tool call nothing else supplies them.
    const deepseekAuth = await hostServiceCall('deepseekAuth/snapshot', { route: null }).catch(() => undefined);
    return invocationContext.run({ deepseekAuth }, () => {
      const native = nativeSource(route);
      const sources = [...web.fetchProviders.values()]
        .map((provider) => ({
          id: provider.id, title: provider.title ?? provider.id, description: provider.description, available: provider.available(),
        }));
      if (route) sources.push({ id: CODEX_FETCH_SOURCE, title: 'Codex', available: true });
      return { sources, order: (route && orderOf(route)) ?? (native === undefined ? [] : [native]) };
    });
  };
}
