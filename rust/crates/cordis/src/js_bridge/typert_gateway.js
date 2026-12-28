// The `typertGateway` service for plugins (packages/api/gateway/src/index.ts).
//
// The Host's dispatcher owns the app's Remote methods. A Remote Service a
// plugin provides lives here and is dispatched here, by its strict definition
// or, without one, by its `@Remote` markers. An endpoint the Host claims stays
// with the Host; the original refuses a second definition of one. The one
// exception are stand-ins, below.
const REMOTE_METHOD_MARKERS = '@deepseek-ai/dsh-typert-protocol/remote-methods';
const GATEWAY_EVENTS = '$events';
const GATEWAY_DONE = Object.freeze({ value: undefined, done: true });
const NEVER_ABORTED = new AbortController().signal;

// What `ctx.invocation` reads while a Remote method runs. The original puts it
// on a Context derived for the call; here it follows the call.
const remoteInvocations = new AsyncLocalStorage();
const builtinInvocationAccessor = { type: 'accessor', get: () => remoteInvocations.getStore() };

const openGatewayStreams = new Set();
let nextGatewayCall = 1;

function gatewayError(code, endpoint, message, { field, cause } = {}) {
  const details = field === undefined ? { endpoint } : { endpoint, field };
  const error = remoteErrorOf(code, `typert gateway: ${endpoint}: ${message}`, details, cause);
  return Object.assign(error, { name: 'TypertGatewayError', endpoint, field });
}

const isRemoteFailure = (error) => error?.isDSHRemoteError === true && typeof error.code === 'string';

function remoteCancelled(endpoint, cause) {
  return remoteErrorOf('gateway/cancelled', `Remote invocation "${endpoint}" was aborted`, {}, cause);
}

const streamAbortFailure = (endpoint, reason) => (isRemoteFailure(reason) ? reason : remoteCancelled(endpoint, reason));

// A Host failure as the original throws it: the Gateway's own faults carry
// their endpoint and field, and a failure without a Remote code is a plain Error.
function hostGatewayError(error) {
  if (!isRemoteFailure(error)) return error;
  if (error.code === 'gateway/internal') return new Error(error.message);
  const { endpoint, field } = error.details ?? {};
  if (typeof endpoint === 'string' && error.message.startsWith(`typert gateway: ${endpoint}: `)) {
    Object.assign(error, { name: 'TypertGatewayError', endpoint, field });
  }
  error.details ??= {};
  return error;
}

function assertGatewayPeerLive(peer, endpoint) {
  if (peer.signal.aborted) throw gatewayError('gateway/peer-disposed', endpoint, 'the calling Peer has been disposed');
}

const isGatewayObject = (value) => (typeof value === 'object' && value !== null) || typeof value === 'function';

function isPlainRecord(value) {
  if (!isGatewayObject(value) || Array.isArray(value)) return false;
  const prototype = Object.getPrototypeOf(value);
  return prototype === null || prototype === Object.prototype;
}

function assertJsonSafe(value, ancestors = new Set()) {
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return;
  if (typeof value === 'number') {
    if (Number.isFinite(value)) return;
    throw new TypeError('non-finite number is not JSON-safe');
  }
  if (!isGatewayObject(value)) throw new TypeError(`${typeof value} is not JSON-safe`);
  if (ancestors.has(value)) throw new TypeError('cyclic value is not JSON-safe');
  ancestors.add(value);
  if (Array.isArray(value)) {
    if (Object.getOwnPropertySymbols(value).length > 0 || Object.keys(value).length !== value.length) {
      throw new TypeError('sparse or decorated array is not JSON-safe');
    }
    for (const item of value) assertJsonSafe(item, ancestors);
  } else {
    if (!isPlainRecord(value)) throw new TypeError('non-plain object is not JSON-safe');
    for (const key of Reflect.ownKeys(value)) {
      const property = Object.getOwnPropertyDescriptor(value, key);
      if (typeof key === 'symbol' || !property.enumerable || !('value' in property)) {
        throw new TypeError('non-data property is not JSON-safe');
      }
      assertJsonSafe(property.value, ancestors);
    }
  }
  ancestors.delete(value);
}

function checkedWireField(value, endpoint, field, check = assertJsonSafe) {
  try {
    check(value);
    return value;
  } catch (cause) {
    throw gatewayError('gateway/input-invalid', endpoint, `wire field ${JSON.stringify(field)} failed boundary validation`, { cause, field });
  }
}

// ---------------------------------------------------------------------------
// Remote methods of plugins.

const SRC_JSON = Object.freeze({ mode: 'src-json' });

// One wire value as its method receives it. A strict codec drops the fields
// its type does not declare.
function decodeWireField(codec, value, endpoint, field) {
  if (codec.mode !== 'strict') return checkedWireField(value, endpoint, field);
  let decoded;
  checkedWireField(value, endpoint, field, () => {
    decoded = codec.create().parse(value);
    if (decoded !== undefined) assertJsonSafe(decoded);
  });
  return decoded;
}

function readRemoteMarkers(service) {
  const prototype = Object.getPrototypeOf(service);
  const markers = prototype === null ? undefined : Object.getOwnPropertyDescriptor(prototype, REMOTE_METHOD_MARKERS)?.value;
  if (markers === undefined) return [];
  if (markers?.version !== 1 || !Array.isArray(markers.methods)) {
    throw new TypeError(`typert-protocol: unsupported Remote method descriptor version ${String(markers?.version)}`);
  }
  return markers.methods;
}

function remoteParameterNames(service, method, endpoint) {
  let implementation;
  for (let owner = Object.getPrototypeOf(service); owner !== null; owner = Object.getPrototypeOf(owner)) {
    const property = Object.getOwnPropertyDescriptor(owner, method);
    if (property === undefined) continue;
    implementation = property.value;
    break;
  }
  if (typeof implementation !== 'function') {
    throw gatewayError('gateway/method-unavailable', endpoint, `Remote marker has no prototype method ${JSON.stringify(method)}`);
  }
  const source = Function.prototype.toString.call(implementation);
  const open = source.indexOf('(');
  const list = source.slice(open + 1, source.indexOf(')', open + 1)).trim();
  const names = list.length === 0 ? [] : list.split(',').map((part) => part.trim());
  if (names.some((name) => !/^[$A-Z_a-z][$\w]*$/u.test(name)) || new Set(names).size !== names.length) {
    throw gatewayError('gateway/signature-invalid', endpoint,
      `SRC method ${JSON.stringify(method)} must use unique identifier parameters without destructuring, defaults, or rest`);
  }
  return names;
}

// The definition of a method known by its `@Remote` marker alone: parameter
// names come from its source, and every value passes as plain JSON.
function describeMarkedRemote(service, serviceKey, namespace, marker, method, endpoint) {
  const invalid = (message, field) => gatewayError('gateway/signature-invalid', endpoint, message, { field });
  const names = remoteParameterNames(service, marker.method, endpoint);
  const signalAt = names.indexOf('signal');
  if (signalAt >= 0 && signalAt !== names.length - 1) {
    throw invalid('SRC cancellation parameter signal must be the final parameter', 'signal');
  }
  const wires = new Set();
  const parameters = (signalAt >= 0 ? names.slice(0, -1) : names).map((name) => {
    const providers = typertLookupsOf(name);
    if (providers.length > 1) throw invalid(`parameter ${JSON.stringify(name)} matches multiple lookup providers`, name);
    const [provider] = providers;
    const wire = provider?.wire ?? name;
    if (wires.has(wire)) throw invalid(`multiple parameters use wire field ${JSON.stringify(wire)}`, wire);
    wires.add(wire);
    return provider === undefined
      ? { name, wire, source: 'json', codec: SRC_JSON }
      : { name, wire, source: 'lookup', lookup: provider.key, codec: SRC_JSON };
  });
  let invocation = { kind: 'direct' };
  if (marker.invocation?.kind === 'context') {
    const { context } = marker.invocation;
    const provider = typertHostContext(context);
    if (provider === undefined) {
      throw gatewayError('gateway/context-unavailable', endpoint, `Context provider ${JSON.stringify(context)} is unavailable`);
    }
    if (wires.has(provider.wire)) throw invalid(`Context identity conflicts with wire field ${JSON.stringify(provider.wire)}`, provider.wire);
    invocation = { kind: 'context', context, wire: provider.wire, codec: SRC_JSON };
  }
  return {
    service: serviceKey, namespace, method, implementation: marker.method, mode: marker.mode, invocation, parameters,
    cancellation: signalAt >= 0 ? { parameter: 'signal' } : undefined, result: SRC_JSON,
  };
}

function workerServiceOf(value) {
  let service = value;
  // What a plugin made with `Object.create(service)` inherits the mark, but is an object of its own.
  for (let inner; isGatewayObject(service) && isGatewayObject(inner = Reflect.get(service, CORDIS_ORIGINAL))
    && Object.getPrototypeOf(service) === Object.getPrototypeOf(inner); service = inner);
  return service;
}

function readRemoteBinding(service, serviceKey, endpoint, namespace) {
  const binding = Reflect.get(service, 'typertRemote');
  if (binding === undefined) return undefined;
  if (!isGatewayObject(binding) || workerServiceOf(binding.service) !== service || binding.serviceKey !== serviceKey
      || typeof binding.namespace !== 'string' || (namespace !== undefined && binding.namespace !== namespace)) {
    throw gatewayError('gateway/binding-invalid', endpoint, `Service ${JSON.stringify(serviceKey)} has an inconsistent typertRemote binding`);
  }
  return binding;
}

function* workerRemoteServices() {
  for (const [serviceKey, owner] of serviceOwners) {
    if (owner === 'bridge-projection' || owner === 'cordis-core') continue;
    const service = workerServiceOf(liveRemoteService(serviceKey));
    if (isGatewayObject(service)) yield [serviceKey, service];
  }
}

function findMarkedRemote(namespace, method, endpoint) {
  const found = [];
  for (const [serviceKey, service] of workerRemoteServices()) {
    if (readRemoteBinding(service, serviceKey, endpoint)?.namespace !== namespace) continue;
    const marker = readRemoteMarkers(service).find((candidate) => (candidate.exportName ?? candidate.method) === method);
    if (marker !== undefined) found.push(describeMarkedRemote(service, serviceKey, namespace, marker, method, endpoint));
  }
  if (found.length > 1) {
    throw gatewayError('gateway/ambiguous-endpoint', endpoint,
      `multiple active Services export this endpoint: ${found.map(({ service }) => service).sort().join(', ')}`);
  }
  return found[0];
}

// A strict definition comes before the markers, and one that was withdrawn
// keeps its endpoint from falling back to them.
async function findWorkerRemote(namespace, method, endpoint) {
  return await strictRemote(endpoint) ?? findMarkedRemote(namespace, method, endpoint);
}

// A plugin's patch can move the Gateway's row into realms of its own. In the
// original the page's calls then reach what plugins provide there, in place of
// the app's service of that name.
const GATEWAY_PACKAGE = '@deepseek-ai/dsh-api-gateway';
const APP_ANSWERS = 'gateway/invocation-unavailable';

function realmsOfRow(name) {
  for (const entry of loaderEntries.values()) {
    if (entry.options.name === name && !entry.disabled) return rowRealms.get(entry);
  }
  return undefined;
}

function gatewayRealms() {
  return realmsOfRow(GATEWAY_PACKAGE);
}

function gatewayRealmService(serviceKey, realms) {
  const record = Object.hasOwn(realms, serviceKey) ? scopedServiceRegistry.get(realms[serviceKey])?.get(serviceKey) : undefined;
  return activations.get(record?.owner)?.active === false ? undefined : record;
}

/** The method of a plugin that answers `endpoint` in place of the app. */
function standInRemote(endpoint, realms = gatewayRealms()) {
  const changes = changesStandIn(endpoint);
  if (changes !== undefined || realms === undefined) return changes;
  const app = liveTypert();
  const typert = workerServiceOf(gatewayRealmService('typert', realms)?.value) ?? app;
  if (typert !== app) offerHostLookups(app);
  const definition = typert?.local?.get(endpoint);
  if (definition === undefined) return undefined;
  const { service } = definition;
  let record = gatewayRealmService(service, realms);
  // A registry of the plugin's own can name another service, which is in no realm.
  if (!Object.hasOwn(realms, service) && service !== app?.local.get(endpoint)?.service && pluginProvides(service)) {
    record = { value: liveRemoteService(service), owner: serviceOwners.get(service) };
  }
  // What the service does not have stays with the app.
  if (typeof record?.value?.[definition.implementation ?? definition.method] !== 'function') return undefined;
  return { ...definition, standIn: record.value, owner: record.owner, lookups: typert.lookups };
}

// rc.4 serves the file changes of a turn from the row `ui-deliverables`; DSH's
// own window reads them through two endpoints, which rc.4 has no definition of.
const CHANGES_PACKAGE = '@deepseek-ai/dsh-client-ui-deliverables';
const CHANGES_ENDPOINTS = { 'workspaceChanges/summary': ['sessionId', 'seq'], 'workspaceChanges/diff': ['sessionId', 'seq', 'index'] };

function changesStandIn(endpoint) {
  const realms = Object.hasOwn(CHANGES_ENDPOINTS, endpoint) ? realmsOfRow(CHANGES_PACKAGE) : undefined;
  const record = realms && gatewayRealmService('workspaceChanges', realms);
  const [service, method] = endpoint.split('/');
  if (typeof record?.value?.[method] !== 'function') return undefined;
  const standIn = {
    // For a chat of the app a plugin has nothing, or fails: it hands on to a
    // service that the worker may not have.
    async [method](...args) {
      const found = await Promise.resolve().then(() => record.value[method](...args)).catch(() => undefined);
      if (found === undefined) throw gatewayError(APP_ANSWERS, endpoint, 'the app answers for its own');
      return found;
    },
  };
  standIn.typertRemote = { service: standIn, serviceKey: service, namespace: service };
  const codec = { mode: 'src-json' };
  return {
    service, namespace: service, method, invocation: { kind: 'direct' }, result: codec,
    ...(method === 'diff' ? { cancellation: { parameter: 'signal' } } : {}),
    parameters: CHANGES_ENDPOINTS[endpoint].map((name) => ({ name, wire: name, source: 'json', codec })), standIn, owner: record.owner,
  };
}

function standInEndpoints() {
  const realms = gatewayRealms();
  const endpoints = realms === undefined ? [] : (liveTypert()?.local.list() ?? []).map(typertEndpoint);
  return [...endpoints, ...Object.keys(CHANGES_ENDPOINTS)].flatMap((endpoint) => {
    const found = standInRemote(endpoint, realms);
    return found === undefined ? [] : [[endpoint, found.owner]];
  });
}

function reportStandIns() {
  if (gatewayRealms() !== undefined || realmsOfRow(CHANGES_PACKAGE) !== undefined) reportRemoteEndpoints();
}

// The original reads such a Service through a Context made for the call.
function readThroughCall(service, invocation) {
  const property = service[CORDIS_TRACKER_SYMBOL]?.property ?? (service[CORDIS_ORIGINAL] === undefined ? undefined : 'ctx');
  if (property === undefined) return service;
  const ctx = getWorkerRootContext().extend({ invocation });
  return new Proxy(service, { get: (target, prop, receiver) => (prop === property ? ctx : Reflect.get(target, prop, receiver)) });
}

// What the Host may pass on from the app's page: every endpoint a plugin
// offers now, with the activation that offers it. `strict` are those the Host
// remembers after they are withdrawn, `standIns` those of the app itself.
function workerRemoteEndpoints() {
  const definitions = (liveTypert()?.local.list() ?? []).filter(offersDefinition);
  const live = new Map(definitions.map((definition) => [typertEndpoint(definition), serviceOwners.get(definition.service) ?? '']));
  const strict = [...live.keys()];
  for (const [serviceKey, service] of workerRemoteServices()) {
    const namespace = service.typertRemote?.namespace;
    if (typeof namespace !== 'string') continue;
    try {
      for (const marker of readRemoteMarkers(service)) live.set(`${namespace}/${marker.exportName ?? marker.method}`, serviceOwners.get(serviceKey));
    } catch { /* markers of another version offer nothing */ }
  }
  const standIns = standInEndpoints();
  return {
    live: Object.fromEntries([...live].sort()),
    strict: strict.sort(),
    ...(standIns.length > 0 ? { standIns: Object.fromEntries(standIns.sort()) } : {}),
  };
}

let reportedRemoteEndpoints = '{"live":{},"strict":[]}';
let remoteEndpointsQueued = false;
let followedTypert;

// Like `reportListenedEvents`: a worker that is stopping or being rebuilt
// reports nothing, so the Host keeps the answer and wakes the worker.
function reportRemoteEndpoints(restarted = false) {
  // The Host still holds the report of the run before this one.
  if (restarted) reportedRemoteEndpoints = undefined;
  if (remoteEndpointsQueued) return;
  remoteEndpointsQueued = true;
  queueMicrotask(() => {
    remoteEndpointsQueued = false;
    if (workerShutdownPromise !== undefined || mirrorHydrationDeferred || comingDefinitions !== undefined) return;
    const typert = liveTypert();
    if (typert !== followedTypert) {
      followedTypert = typert;
      typert?.local.subscribe(() => reportRemoteEndpoints());
    }
    const next = JSON.stringify(workerRemoteEndpoints());
    if (next === reportedRemoteEndpoints) return;
    reportedRemoteEndpoints = next;
    writeRaw(`{"remoteEndpoints":${next}}\n`);
  });
}

async function hostClaimsEndpoint(endpoint) {
  try {
    return await hostServiceCall('typertGateway/claims', { endpoint }) === true;
  } catch (error) {
    if (error?.message === 'unknown worker service call typertGateway/claims') return false;
    throw error;
  }
}

// The plugin method behind an endpoint, or undefined when the Host answers.
async function workerRemoteFor(namespace, method, endpoint) {
  let found;
  let failure;
  try {
    found = await findWorkerRemote(namespace, method, endpoint);
  } catch (error) {
    failure = error;
  }
  if (found === undefined && failure === undefined) return undefined;
  if (await hostClaimsEndpoint(endpoint)) return undefined;
  if (failure !== undefined) throw failure;
  return found;
}

// Client items as the method reads them: checked one by one, ended by the
// client, by the method or by the end of the call.
class GatewayUplink {
  #source;
  #codec;
  #endpoint;
  #signal;
  #fail;
  #closed = false;
  #waiting = new Set();
  #onAbort = () => {
    for (const read of this.#waiting) read.reject(streamAbortFailure(this.#endpoint, this.#signal.reason));
  };

  constructor(uplink, endpoint, signal, fail, codec) {
    this.#source = uplink[Symbol.asyncIterator]();
    this.#codec = codec;
    this.#endpoint = endpoint;
    this.#signal = signal;
    this.#fail = fail;
    signal.addEventListener('abort', this.#onAbort, { once: true });
  }

  [Symbol.asyncIterator]() { return this; }

  async next() {
    if (this.#signal.aborted) throw streamAbortFailure(this.#endpoint, this.#signal.reason);
    if (this.#closed) return GATEWAY_DONE;
    const read = Promise.withResolvers();
    read.promise.catch(() => undefined);
    this.#waiting.add(read);
    let next;
    try {
      next = await Promise.race([this.#source.next(), read.promise]);
    } finally {
      this.#waiting.delete(read);
    }
    if (next.done === true) {
      this.#finish();
      return GATEWAY_DONE;
    }
    let { value } = next;
    try {
      if (value !== undefined || this.#codec.mode === 'strict') value = decodeWireField(this.#codec, value, this.#endpoint, 'uplink');
    } catch (error) {
      this.#fail(error);
      throw error;
    }
    return { value, done: false };
  }

  async return() {
    if (!this.#closed) {
      this.#finish();
      void Promise.resolve().then(() => this.#source.return?.()).catch(() => undefined);
    }
    return GATEWAY_DONE;
  }

  #finish() {
    this.#closed = true;
    this.#signal.removeEventListener('abort', this.#onAbort);
    for (const read of this.#waiting) read.resolve(GATEWAY_DONE);
  }
}

// An uplink nobody reads is returned, so that it stops producing.
function releaseUplink(uplink) {
  if (uplink === undefined) return;
  void Promise.resolve().then(() => uplink[Symbol.asyncIterator]().return?.()).catch(() => undefined);
}

function makeInvocation(facts, endpoint, uplink, fail, codec = SRC_JSON) {
  let reader;
  let taken = false;
  const invocation = {
    ...facts,
    uplink() {
      if (taken) throw new Error(`typert gateway: ${endpoint}: invocation.uplink() is available once per call`);
      taken = true;
      reader = new GatewayUplink(uplink ?? (async function* () {})(), endpoint, facts.signal, fail, codec);
      return reader;
    },
  };
  const close = async () => {
    if (reader !== undefined) await reader.return();
    else if (!taken) releaseUplink(uplink);
    taken = true;
  };
  return { invocation, close };
}

// The Host only passes on calls of the owner to a Service in this process.
let hostCallPeer;
function hostPeer() {
  if (hostCallPeer === undefined || hostCallPeer.signal.aborted) {
    hostCallPeer = makeConnectionPeer(undefined, { principal: { kind: 'owner' } });
  }
  return hostCallPeer;
}

function hostInvocation(call, signal) {
  return makeInvocation({
    request: { namespace: call.namespace, method: call.method, args: undefined },
    service: call.serviceKey, peer: hostPeer(), signal, uplinkWindow: undefined,
  }, remoteEndpoint(call), undefined, () => {}).invocation;
}

function assertRemoteArguments(target, args, endpoint) {
  if (!isPlainRecord(args)) throw gatewayError('gateway/arguments-invalid', endpoint, 'args must be a plain object');
  const expected = new Set(target.parameters.map(({ wire }) => wire));
  if (target.invocation.kind === 'context') expected.add(target.invocation.wire);
  const optional = new Set(target.parameters
    .filter(({ source, acceptsUndefined, codec }) => source === 'json' && (acceptsUndefined === true || codec.mode === 'src-json'))
    .map(({ wire }) => wire));
  const missing = [...expected].filter((name) => !Object.hasOwn(args, name) && !optional.has(name));
  const extra = Reflect.ownKeys(args).filter((name) => !expected.has(name));
  if (missing.length === 0 && extra.length === 0) return;
  const quoted = (names) => names.map((name) => JSON.stringify(String(name))).join(', ');
  const clauses = [missing.length > 0 && `missing ${quoted(missing)}`, extra.length > 0 && `unexpected ${quoted(extra)}`];
  throw gatewayError('gateway/arguments-invalid', endpoint, `args fields do not match the descriptor: ${clauses.filter(Boolean).join('; ')}`);
}

// What a provider makes of an identity on the wire. `kind` is `lookup` for a
// parameter and `context` for the Context a method runs on.
async function resolveRemoteIdentity(kind, key, { wire, codec }, value, endpoint, lookups) {
  const provider = kind === 'lookup' ? lookups?.get(key) ?? typertLookup(key) : typertHostContext(key);
  const label = `${kind === 'lookup' ? 'lookup' : 'Context'} provider ${JSON.stringify(key)}`;
  const failed = (code, message, cause) => gatewayError(code, endpoint, `${label} ${message}`, { field: wire, cause });
  if (provider === undefined) {
    if (kind === 'lookup') throw failed('gateway/lookup-unavailable', 'is unavailable');
    throw gatewayError('gateway/context-unavailable', endpoint, `${label} is unavailable`);
  }
  if (provider.wire !== wire || (codec.mode === 'strict' && provider.wireTypeSymbol !== codec.typeSymbol)) {
    throw failed('gateway/provider-mismatch', 'does not match its strict definition');
  }
  const identity = decodeWireField(codec, value, endpoint, wire);
  let resolved;
  try {
    resolved = await provider.resolve(identity);
  } catch (error) {
    throw isRemoteFailure(error) ? error : failed(`gateway/${kind}-failed`, 'failed', error);
  }
  if (resolved === undefined) throw failed(`gateway/${kind}-not-found`, 'did not resolve the requested identity');
  return resolved;
}

// DSH's own window writes two calls shorter than declared, and the app takes them.
function declaredArguments(endpoint, args) {
  const names = Object.keys(args).join();
  if (endpoint === 'session/list' && names === '') return { _request: args };
  if (endpoint === 'skills/list' && names === 'sessionId') return { request: args };
  return args;
}

async function prepareWorkerRemote(target, request, endpoint, control) {
  const { peer } = request;
  const { service: serviceKey, invocation: receiver } = target;
  const args = target.standIn === undefined ? request.args : declaredArguments(endpoint, request.args);
  assertRemoteArguments(target, args, endpoint);
  const wired = new Map();
  for (const { wire, source, codec } of target.parameters) {
    if (Object.hasOwn(args, wire)) wired.set(wire, source === 'json' ? decodeWireField(codec, args[wire], endpoint, wire) : args[wire]);
  }
  if (peer.principal.kind !== 'owner') {
    const decision = makeRemoteAccessProjection().decide({ principal: peer.principal, action: endpoint, resources: [], args });
    if (decision.kind === 'deny') {
      throw remoteErrorOf('remote-access/denied', `remote access: ${endpoint}: access denied (${decision.reason})`,
        { action: endpoint, reason: decision.reason });
    }
  }
  const scope = receiver.kind === 'context'
    ? await resolveRemoteIdentity('context', receiver.context, receiver, args[receiver.wire], endpoint) : undefined;
  // A method on a chat's Context reads that Context as `this.ctx`.
  const service = scope?.get?.(serviceKey) ?? workerServiceOf(target.standIn ?? liveRemoteService(serviceKey));
  if (!isGatewayObject(service)) {
    throw gatewayError('gateway/service-unavailable', endpoint, `active Service ${JSON.stringify(serviceKey)} is unavailable`);
  }
  if (readRemoteBinding(workerServiceOf(service), serviceKey, endpoint, target.namespace) === undefined) {
    throw gatewayError('gateway/binding-invalid', endpoint, `Service ${JSON.stringify(serviceKey)} has no visible typertRemote binding`);
  }
  const values = await Promise.all(target.parameters.map(async (parameter) => {
    const { wire, source, lookup } = parameter;
    if (source === 'json' || !wired.has(wire)) return wired.get(wire);
    const resolve = () => resolveRemoteIdentity('lookup', lookup, parameter, wired.get(wire), endpoint, target.lookups);
    return target.standIn === undefined ? resolve() : appAnswers.run(() => gatewayError(APP_ANSWERS, endpoint, 'the app answers for its own'), resolve);
  }));
  const signal = request.uplink === undefined && target.mode === undefined
    ? request.signal ?? NEVER_ABORTED
    : AbortSignal.any([request.signal, control.signal, target.mode === 'stream' ? peer.signal : undefined]
      .filter((source) => source instanceof AbortSignal));
  if (target.cancellation !== undefined) values.push(signal);
  const member = target.implementation ?? target.method;
  const method = service[member];
  if (typeof method !== 'function') {
    throw gatewayError('gateway/method-unavailable', endpoint,
      `active Service ${JSON.stringify(serviceKey)} has no callable method ${JSON.stringify(member)}`);
  }
  const { invocation, close } = makeInvocation({
    request: { namespace: request.namespace, method: request.method, args },
    service: serviceKey, peer, signal, uplinkWindow: request.uplinkWindow,
  }, endpoint, request.uplink, (error) => { control.abort(error); }, target.uplink?.codec);
  const run = (step) => remoteInvocations.run(invocation, step);
  const self = target.standIn === undefined ? service : readThroughCall(service, invocation);
  return { signal, close, run, start: () => run(() => Reflect.apply(method, self, values)) };
}

async function invokeWorkerRemote(target, request, endpoint) {
  const call = await prepareWorkerRemote(target, request, endpoint, new AbortController());
  if (target.mode !== undefined) {
    await call.close();
    throw gatewayError('gateway/signature-invalid', endpoint, 'stream Remote methods must be opened through the stream carrier');
  }
  try {
    return await call.start();
  } catch (error) {
    if (call.signal.aborted) throw remoteCancelled(endpoint, error);
    throw error;
  } finally {
    await call.close();
  }
}

async function streamWorkerRemote(ctx, target, request, endpoint) {
  const control = new AbortController();
  const call = await prepareWorkerRemote(target, request, endpoint, control);
  let source;
  try {
    if (target.mode === undefined) {
      throw gatewayError('gateway/signature-invalid', endpoint, 'unary Remote methods cannot be opened through the stream carrier');
    }
    source = call.start();
    if (!isGatewayObject(source) || (typeof source[Symbol.asyncIterator] !== 'function' && typeof source[Symbol.iterator] !== 'function')) {
      throw gatewayError('gateway/result-invalid', endpoint, 'stream Remote method did not return Iterable or AsyncIterable', { field: 'result' });
    }
  } catch (error) {
    await call.close();
    if (call.signal.aborted) throw remoteCancelled(endpoint, error);
    throw error;
  }
  const iterator = call.run(() => (source[Symbol.asyncIterator] ?? source[Symbol.iterator]).call(source));
  let reading = false;
  return gatewayStream(ctx, endpoint, [call.signal], {
    async pull() {
      reading = true;
      try {
        return await call.run(() => iterator.next());
      } finally {
        reading = false;
      }
    },
    async release() {
      // A generator queues return() behind its pending next().
      if (reading) control.abort();
      await call.close();
      await call.run(() => iterator.return?.());
    },
  });
}

// ---------------------------------------------------------------------------
// One open stream of a plugin. It ends with its reader, with `signals` or with
// the plugin that opened it, whichever is first, and then lets its source go.

function gatewayStream(ctx, endpoint, signals, source) {
  let failure;
  let waiting;
  let closing;
  let detach;
  let turn = Promise.resolve();
  const entry = {};
  const close = () => {
    if (closing !== undefined) return closing;
    openGatewayStreams.delete(entry);
    for (const signal of signals) signal.removeEventListener?.('abort', onAbort);
    waiting?.resolve(GATEWAY_DONE);
    closing = Promise.resolve().then(() => source.release());
    closing.catch(() => undefined);
    void detach?.();
    return closing;
  };
  const fail = (error) => {
    if (closing !== undefined) return;
    if (waiting === undefined) failure = { error };
    else waiting.reject(error);
    void close();
  };
  const onAbort = () => { fail(streamAbortFailure(endpoint, signals.find((signal) => signal.aborted)?.reason)); };
  const step = async () => {
    if (failure !== undefined) {
      const { error } = failure;
      failure = undefined;
      throw error;
    }
    if (closing !== undefined) return GATEWAY_DONE;
    waiting = Promise.withResolvers();
    waiting.promise.catch(() => undefined);
    let next;
    try {
      next = await Promise.race([source.pull(), waiting.promise]);
    } catch (error) {
      void close();
      throw error;
    } finally {
      waiting = undefined;
    }
    if (next.done !== true) return { value: next.value, done: false };
    await close();
    return GATEWAY_DONE;
  };
  const stream = {
    next() {
      const result = turn.then(step);
      turn = result.catch(() => undefined);
      return result;
    },
    async return(value) {
      failure = undefined;
      await close();
      return { value, done: true };
    },
    async throw(error) {
      failure = undefined;
      await close();
      throw error;
    },
    [Symbol.asyncIterator]() { return stream; },
    async [Symbol.asyncDispose]() { await close(); },
  };
  openGatewayStreams.add(entry);
  for (const signal of signals) signal.addEventListener?.('abort', onAbort, { once: true });
  if (signals.some((signal) => signal.aborted)) {
    onAbort();
    return stream;
  }
  if (typeof ctx?.effect === 'function') {
    try {
      detach = ctx.effect(() => () => { void close(); }, 'typertGateway.stream()');
    } catch (error) {
      void close();
      throw error;
    }
  }
  source.start?.(fail);
  return stream;
}

// ---------------------------------------------------------------------------
// Calls the Host answers.

function hostPeerFacts(peer) {
  const { principal } = peer;
  return { id: String(peer.id), kind: principal.kind, principalId: principal.id, interactions: peer.interactions };
}

// As text, so that no value is reshaped on the way.
async function hostArguments(args, endpoint) {
  if (!isPlainRecord(args)) {
    if (await hostClaimsEndpoint(endpoint)) throw gatewayError('gateway/arguments-invalid', endpoint, 'args must be a plain object');
    return '{}';
  }
  for (const [name, value] of Object.entries(args)) checkedWireField(value, endpoint, name, JSON.stringify);
  return JSON.stringify(args);
}

// Run one Host operation that `signals` can cancel.
async function cancellableHostCall(operation, params, signals) {
  const callId = `gateway-call-${nextGatewayCall++}`;
  const stop = () => { hostServiceCall('typertGateway/cancel', { callId }).catch(() => undefined); };
  for (const signal of signals) signal.addEventListener?.('abort', stop, { once: true });
  try {
    return await hostServiceCall(operation, { ...params, callId, aborted: signals.some((signal) => signal.aborted) });
  } catch (error) {
    throw hostGatewayError(error);
  } finally {
    for (const signal of signals) signal.removeEventListener?.('abort', stop);
  }
}

async function invokeHostRemote(request, endpoint) {
  const { namespace, method, peer, signal } = request;
  const args = await hostArguments(request.args, endpoint);
  const reply = await cancellableHostCall('typertGateway/invoke',
    { namespace, method, args, peer: hostPeerFacts(peer) }, signal === undefined ? [] : [signal]);
  for (const { path, data } of reply.attachments ?? []) {
    const owner = path.slice(0, -1).reduce((value, key) => value[key], reply.value);
    owner[path.at(-1)] = new Uint8Array(Buffer.from(data, 'base64'));
  }
  return reply.value;
}

// The frames of one Host stream, and the way to end it.
function hostFrames(open) {
  let opening;
  let streamId;
  let frames = [];
  let ended = false;
  let released = false;
  const closeHost = () => hostServiceCall('remote/stream/close', { streamId }).then(() => undefined, () => undefined);
  return {
    get streamId() { return streamId; },
    get released() { return released; },
    open() {
      opening ??= open().then((opened) => {
        streamId = opened.streamId;
        if (released) void closeHost();
      });
      return opening;
    },
    async pull() {
      await this.open();
      for (;;) {
        const frame = frames.shift();
        if (frame?.error !== undefined) throw hostGatewayError(nativeServiceError(frame.error));
        if (frame !== undefined) return { value: frame.value, done: false };
        if (ended || released) return GATEWAY_DONE;
        const batch = await hostServiceCall('remote/stream/next', { streamId });
        frames = batch.error === undefined ? batch.frames ?? [] : [...batch.frames ?? [], { error: batch.error }];
        ended = batch.done === true;
      }
    },
    async release() {
      released = true;
      if (streamId !== undefined) await closeHost();
    },
  };
}

// Hand client items to the Host, the next one once the method took the last.
async function pumpUplink(uplink, endpoint, host, fail) {
  const iterator = uplink[Symbol.asyncIterator]();
  try {
    while (!host.released) {
      const next = await iterator.next();
      if (host.released) break;
      const { streamId } = host;
      if (next.done === true) {
        await hostServiceCall('typertGateway/uplink/end', { streamId });
        return;
      }
      const item = next.value === undefined ? {} : { item: JSON.stringify(checkedWireField(next.value, endpoint, 'uplink')) };
      if (await hostServiceCall('typertGateway/uplink/push', { streamId, ...item }) !== true) break;
    }
  } catch (error) {
    fail(error);
  }
  void Promise.resolve().then(() => iterator.return?.()).catch(() => undefined);
}

async function streamHostRemote(ctx, request, endpoint) {
  const { namespace, method, peer, signal, uplink, uplinkWindow } = request;
  const args = await hostArguments(request.args, endpoint);
  const signals = signal === undefined ? [peer.signal] : [signal, peer.signal];
  const host = hostFrames(() => cancellableHostCall('typertGateway/stream/open',
    { namespace, method, args, peer: hostPeerFacts(peer), uplink: uplink !== undefined, uplinkWindow }, signals));
  await host.open();
  return gatewayStream(ctx, endpoint, signals, {
    start(fail) { if (uplink !== undefined) void pumpUplink(uplink, endpoint, host, fail); },
    pull: () => host.pull(),
    release: () => host.release(),
  });
}

// The Host's forwarded events. A plugin sees the notifications. A request that
// waits for the person stays with the app, because a plugin answers approvals
// only once the person allowed it to, so no `waterfall` frame arrives.
function openGatewayEvents(ctx, payload, peer, signal) {
  const signals = signal === undefined ? [peer.signal] : [signal, peer.signal];
  const host = hostFrames(async () => {
    if (!isPlainRecord(payload) || Reflect.ownKeys(payload).length !== 1 || !isPlainRecord(payload.args)
        || Reflect.ownKeys(payload.args).length !== 0) {
      throw gatewayError('gateway/arguments-invalid', GATEWAY_EVENTS, 'forwarded Remote event stream requires an empty args object');
    }
    return cancellableHostCall('typertGateway/events/open', { peer: hostPeerFacts(peer) }, signals);
  });
  return gatewayStream(ctx, GATEWAY_EVENTS, signals, host);
}

// ---------------------------------------------------------------------------

// A guest's call goes to the Host, which knows what a guest may do.
async function throughStandIn({ peer }, endpoint, ask, otherwise) {
  const target = peer.principal.kind === 'owner' ? standInRemote(endpoint) : undefined;
  if (target === undefined) return otherwise();
  try {
    return await ask(target);
  } catch (error) {
    if (error?.code !== APP_ANSWERS || error.endpoint !== endpoint) throw error;
    return otherwise();
  }
}

async function invokeGateway(request) {
  const endpoint = `${request.namespace}/${request.method}`;
  assertGatewayPeerLive(request.peer, endpoint);
  return throughStandIn(request, endpoint, (target) => invokeWorkerRemote(target, request, endpoint), async () => {
    const target = await workerRemoteFor(request.namespace, request.method, endpoint);
    return target === undefined ? invokeHostRemote(request, endpoint) : invokeWorkerRemote(target, request, endpoint);
  });
}

async function streamGateway(ctx, request) {
  const endpoint = `${request.namespace}/${request.method}`;
  assertGatewayPeerLive(request.peer, endpoint);
  return throughStandIn(request, endpoint, (target) => streamWorkerRemote(ctx, target, request, endpoint), async () => {
    const target = await workerRemoteFor(request.namespace, request.method, endpoint);
    return target === undefined ? streamHostRemote(ctx, request, endpoint) : streamWorkerRemote(ctx, target, request, endpoint);
  });
}

async function openGatewayWire(ctx, endpoint, payload, uplink, peer, signal) {
  if (endpoint === GATEWAY_EVENTS) {
    releaseUplink(uplink);
    assertGatewayPeerLive(peer, endpoint);
    if (peer.interactions !== 'answer') {
      throw gatewayError('gateway/interactions-forbidden', endpoint, 'forwarded Remote events require interactions=answer');
    }
    return openGatewayEvents(ctx, payload, peer, signal);
  }
  assertGatewayPeerLive(peer, endpoint);
  const segments = endpoint.split('/');
  if (segments.length !== 2 || segments.includes('')) throw new Error(`invalid Remote endpoint ${JSON.stringify(endpoint)}`);
  if (!isPlainRecord(payload) || Reflect.ownKeys(payload).length !== 1 || !isPlainRecord(payload.args)) {
    throw new Error('Remote payload must contain exactly one plain-object args field');
  }
  return streamGateway(ctx, { namespace: segments[0], method: segments[1], args: payload.args, signal, peer, uplink });
}

function gatewayFailure(error) {
  if (isRemoteFailure(error)) return { code: error.code, message: error.message, details: error.details };
  return { code: 'gateway/internal', message: error instanceof Error ? error.message : String(error), details: {} };
}

// ---------------------------------------------------------------------------
// Calls of the app's page that the Host passes on. Values cross as JSON text,
// so that they read as if the plugin had written the response itself.

// Bytes leave the JSON for attachments, each with a null in its place.
function extractResultBytes(input, writeBytes) {
  const at = [];
  const ancestors = new Set();
  const child = (value, key) => {
    if (typeof value !== 'object' || value === null) return value;
    at.push(key);
    const extracted = extract(value, String(key));
    at.pop();
    return extracted;
  };
  const extract = (source, key) => {
    let value = source;
    if (typeof source === 'object' && source !== null && !(source instanceof Uint8Array) && typeof source.toJSON === 'function') value = source.toJSON(key);
    if (value instanceof Uint8Array) return writeBytes(value, at);
    if (typeof value !== 'object' || value === null) return value;
    if (value instanceof Number || value instanceof String || value instanceof Boolean) return value.valueOf();
    if (ancestors.has(value)) throw new TypeError('gateway: circular RPC result');
    ancestors.add(value);
    let copy;
    if (Array.isArray(value)) {
      copy = Array.from(value, child);
    } else {
      copy = Object.create(null);
      for (const name of Object.keys(value)) {
        const item = value[name];
        if (name !== 'toJSON' || typeof item !== 'function') copy[name] = child(item, name);
      }
    }
    ancestors.delete(value);
    return copy;
  };
  return extract(input, 'value');
}

function encodeRemoteResult(value, codec) {
  const attachments = [];
  const writeBytes = (bytes, at) => {
    attachments.push({ path: [...at], data: Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString('base64') });
    return null;
  };
  const encoded = codec.mode === 'strict' ? codec.encode?.(value, writeBytes) ?? value : extractResultBytes(value, writeBytes);
  return { json: JSON.stringify(encoded), attachments };
}

// Client items of one page stream, handed over as the method takes them.
function pushedUplink() {
  const items = [];
  const readers = [];
  let ended = false;
  let closed = false;
  const settle = () => {
    while (readers.length > 0 && (items.length > 0 || ended || closed)) {
      const next = items.shift();
      next?.taken(true);
      readers.shift()(next === undefined ? GATEWAY_DONE : { value: next.value, done: false });
    }
  };
  return {
    push: (value) => new Promise((taken) => {
      if (closed || ended) return taken(false);
      items.push({ value, taken });
      return settle();
    }),
    end() { ended = true; settle(); },
    source: {
      [Symbol.asyncIterator]() { return this; },
      next: () => new Promise((resolve) => { readers.push(resolve); settle(); }),
      async return() {
        closed = true;
        for (const { taken } of items.splice(0)) taken(false);
        settle();
        return GATEWAY_DONE;
      },
    },
  };
}

const pageStreams = new Map();
let nextPageStream = 1;

async function pageRemote({ endpoint, args }, more) {
  const [namespace, method] = endpoint.split('/');
  const target = standInRemote(endpoint) ?? await findWorkerRemote(namespace, method, endpoint);
  if (target === undefined) {
    throw gatewayError(APP_ANSWERS, endpoint, 'no active Remote method exports this endpoint');
  }
  return [target, { namespace, method, args: JSON.parse(args), peer: hostPeer(), ...more }, endpoint];
}

const PAGE_OPERATIONS = {
  async call(params) {
    const controller = new AbortController();
    activeInvocations.set(params.callId, controller);
    try {
      const [target, request, endpoint] = await pageRemote(params, { signal: controller.signal });
      return encodeRemoteResult(await invokeWorkerRemote(target, request, endpoint), target.result);
    } finally {
      activeInvocations.delete(params.callId);
    }
  },
  async open(params) {
    const controller = new AbortController();
    activeInvocations.set(params.callId, controller);
    try {
      const uplink = pushedUplink();
      const [target, request, endpoint] = await pageRemote(params,
        { signal: controller.signal, uplink: uplink.source, uplinkWindow: params.uplinkWindow ?? undefined });
      const stream = await streamWorkerRemote(undefined, target, request, endpoint);
      const streamId = `page-stream-${nextPageStream++}`;
      pageStreams.set(streamId, { stream, uplink, controller });
      return { streamId };
    } finally {
      activeInvocations.delete(params.callId);
    }
  },
  async next({ streamId }) {
    const open = pageStreams.get(streamId);
    if (open === undefined) return { done: true };
    try {
      const next = await open.stream.next();
      if (next.done !== true) {
        try {
          return { json: JSON.stringify(next.value) };
        } catch (cause) {
          void open.stream.return();
          throw new Error('api gateway: Remote stream item is not JSON serializable', { cause });
        }
      }
    } catch (error) {
      pageStreams.delete(streamId);
      throw error;
    }
    pageStreams.delete(streamId);
    return { done: true };
  },
  async close({ streamId }) {
    const open = pageStreams.get(streamId);
    pageStreams.delete(streamId);
    open?.controller.abort(new Error('Remote stream cancelled'));
    await open?.stream.return();
    return {};
  },
  // Answered once the method took the item: `done` says it reads no more.
  async push({ streamId, item }) {
    const taken = await pageStreams.get(streamId)?.uplink.push(item === undefined ? undefined : JSON.parse(item));
    return { done: taken !== true };
  },
  async end({ streamId }) {
    pageStreams.get(streamId)?.uplink.end();
    return {};
  },
};

async function handlePageRemote({ page, ...params }) {
  try {
    return await PAGE_OPERATIONS[page](params);
  } catch (error) {
    const { code, message, details } = gatewayFailure(error);
    const facts = sanitizeJson(details);
    return { error: { code, message: String(message), details: isPlainRecord(facts) ? facts : {} } };
  }
}

function makeTypertGatewayProjection() {
  const wires = new WeakMap();
  const wireStreamFor = (ctx) => ({
    open: (endpoint, payload, uplink, peer, signal) => openGatewayWire(ctx, endpoint, payload, uplink, peer, signal),
    failure: (error) => gatewayFailure(error),
  });
  const unowned = wireStreamFor(undefined);
  return {
    __bridgeProjection: 'typertGateway',
    [CORDIS_TRACKER_SYMBOL]: { property: 'ctx' },
    async invoke(request) { return invokeGateway(request); },
    async stream(request) { return streamGateway(this?.ctx, request); },
    get wireStream() {
      const ctx = this?.ctx;
      if (!isGatewayObject(ctx)) return unowned;
      if (!wires.has(ctx)) wires.set(ctx, wireStreamFor(ctx));
      return wires.get(ctx);
    },
    hasLiveClient() { return hostRowsSync('typertGateway/live', {}) === true; },
    getPendingRemoteEvents() { return hostRowsSync('typertGateway/pending', {}) ?? []; },
    // The Host registered its one source before any plugin started.
    registerRemoteEvents(source, host) {
      void source;
      void host;
      throw new Error('typert gateway: forwarded Remote event source is already registered');
    },
  };
}
