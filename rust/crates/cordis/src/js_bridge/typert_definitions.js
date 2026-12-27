// Strict definitions, lookups and Contexts of Remote methods. `ctx.typert` is
// the original's own registry, which a row of the profile runs in this worker;
// its loader row registers what packages export as `./typert`. The Host's rows
// register nothing there, so what the original's Agent, Session and file
// packages provide is added here.

const HOST_IDENTITY = '@deepseek-ai/dsh-session/types#SessionId';

// The chat an identity names, resumed by the Host if it is only stored.
async function resolveGatewayAgent(id) {
  if (typeof id !== 'string') return undefined;
  if (!agentMirror.has(id)) await mirrorHydration;
  if (agentMirror.has(id)) return mirrorAgent(id);
  if (serviceOwners.get('sessionController') === 'bridge-projection') {
    const found = await serviceRegistry.sessionController.resolveAgent(id);
    if (found.error === undefined) return found.agent;
    const { code, message, details } = found.error;
    throw typeof code === 'string' && code !== 'gateway/internal' ? remoteErrorOf(code, message, details ?? {}, found.error) : found.error;
  }
  return factsOfNewAgent(id).id === id ? mirrorAgent(id) : undefined;
}

const hostLookup = (parameter, hostTypeSymbol, resolve) => [parameter, {
  parameter, wire: `${parameter === 'agent' ? 'agent' : 'session'}Id`, resource: 'session', hostTypeSymbol, wireTypeSymbol: HOST_IDENTITY, resolve,
}];
const HOST_LOOKUPS = new Map([
  hostLookup('agent', '@deepseek-ai/dsh-agent#Agent', resolveGatewayAgent),
  hostLookup('session', '@deepseek-ai/dsh-session#Session', async (id) => (await resolveGatewayAgent(id))?.session),
  hostLookup('workspaceFileScope', '@deepseek-ai/dsh-api-workspace-files#WorkspaceFileScope', async (id) => {
    const agent = await resolveGatewayAgent(id);
    return agent === undefined ? undefined : { sessionId: id, workspaceRoot: sessionSandboxPolicy(agent.session).workspaceRoot };
  }),
]);
const HOST_CONTEXTS = new Map([['agent', {
  wire: 'agentId', resource: 'session', wireTypeSymbol: HOST_IDENTITY, resolve: async (id) => (await resolveGatewayAgent(id))?.ctx,
}]]);

// Set while a plugin's lookup runs for a method the app has as well: how to
// refuse an identity of the app, which then answers itself.
const appAnswers = new AsyncLocalStorage();
const registriesWithHostLookups = new WeakSet();

// A plugin that puts a registry of its own before the app's asks it for these.
function offerHostLookups(typert) {
  if (typert === undefined || registriesWithHostLookups.has(typert)) return;
  registriesWithHostLookups.add(typert);
  for (const [key, provider] of HOST_LOOKUPS) {
    if (typert.lookups.get(key) !== undefined) continue;
    typert.lookups.register(key, {
      ...provider,
      resolve(id) {
        const refusal = appAnswers.getStore();
        if (refusal !== undefined) throw refusal();
        return provider.resolve(id);
      },
    });
  }
}

/** The registry, while its row runs. */
function liveTypert() {
  if (serviceOwners.get('typert') === 'bridge-projection') return undefined;
  const typert = workerServiceOf(liveRemoteService('typert'));
  return isGatewayObject(typert) && typeof typert.local?.list === 'function' ? typert : undefined;
}

const typertEndpoint = ({ namespace, method }) => `${namespace}/${method}`;
const typertLookup = (key) => liveTypert()?.lookups.get(key) ?? HOST_LOOKUPS.get(key);
const typertHostContext = (key) => liveTypert()?.contexts.getHost(key) ?? HOST_CONTEXTS.get(key);

// The lookup providers a parameter name selects.
function typertLookupsOf(parameter) {
  const known = new Map([...HOST_LOOKUPS].map(([key, provider]) => [key, { ...provider, key }]));
  for (const definition of liveTypert()?.lookups.definitions() ?? []) known.set(definition.key, definition);
  return [...known.values()].filter((definition) => definition.parameter === parameter);
}

// The packages of the app declare methods of rows that run in the Host too.
function offersDefinition({ id, service }) {
  return !id.startsWith('@deepseek-ai/') || pluginProvides(service);
}

function pluginProvides(service) {
  const owner = serviceOwners.get(service);
  return owner !== undefined && owner !== 'bridge-projection' && owner !== 'cordis-core';
}

/**
 * The strict definition of an endpoint. After a restart it is waited for if
 * the run before had it: the loader registers packages without being awaited.
 */
async function strictRemote(endpoint) {
  if (comingDefinitions?.endpoints.has(endpoint)) await comingDefinitions.settled;
  const local = liveTypert()?.local;
  const strict = local?.get(endpoint);
  if (strict !== undefined) return offersDefinition(strict) ? strict : undefined;
  if (local?.hasSeen(endpoint)) {
    throw gatewayError('gateway/definition-unavailable', endpoint, 'its strict definition was withdrawn and SRC fallback is forbidden');
  }
  return undefined;
}

const DEFINITIONS_WAIT_MS = 5000;
let comingDefinitions;

// Hold the first report of a restarted worker until the registry is as full
// as it was, so that the Host does not refuse what is only still coming.
async function awaitDefinitions(endpoints) {
  const local = liveTypert()?.local;
  const missing = new Set((endpoints ?? []).filter((endpoint) => local !== undefined && local.get(endpoint) === undefined));
  if (missing.size === 0) return;
  const settled = Promise.withResolvers();
  const stop = local.subscribe(() => {
    for (const endpoint of missing) if (local.get(endpoint) !== undefined) missing.delete(endpoint);
    if (missing.size === 0) settled.resolve();
  });
  comingDefinitions = { endpoints: new Set(missing), settled: settled.promise };
  const timer = setTimeout(settled.resolve, DEFINITIONS_WAIT_MS);
  await settled.promise;
  clearTimeout(timer);
  comingDefinitions = undefined;
  await stop();
}

/**
 * Cordis' `internal/plugin`: a row's fiber began, ended, or left the profile.
 * The registry's loader follows it to add and withdraw a package.
 */
function emitPluginFiber(fiber) {
  if (fiber === undefined || !lifecycleListeners.has('internal/plugin')) return;
  try {
    workerEvents.emit('internal/plugin', fiber);
  } catch (error) {
    console.error('a listener of internal/plugin failed', error);
  }
}

const announcedHostRows = new WeakSet();

// The declarations of all the app's packages take memory, so the registry's
// loader hears of rows the Host runs only where a plugin may answer for them.
function announceHostRows() {
  if (gatewayRealms() === undefined) return;
  for (const { fiber } of loaderEntries.values()) {
    if (!isStandInFiber(fiber) || fiber.uid === null || announcedHostRows.has(fiber)) continue;
    announcedHostRows.add(fiber);
    emitPluginFiber(fiber);
  }
}
