// A prepared Session owns no host agent. Its data, projection functions and
// publication hooks must all stay in this worker. Host mirrors keep their
// existing persistence path; an id alone never authorizes a host flush.
const enteredLocalSessions = new Map();
const localSessionRecords = new WeakMap();
const localSessionAttachments = new WeakMap();
const sessionEntryOrder = new WeakMap();
let nextSessionEntry = 0;

function detachLocalSessionForMirror(id) {
  // The native agent is authoritative. The caller has installed its mirror
  // already, so even a disposal listener cannot reopen the id underneath it.
  sessionEntryOrder.set(agentMirror.get(id).session, ++nextSessionEntry);
  enteredLocalSessions.get(id)?.detach();
}

// Chats a plugin detached, by the scope key of the agent each had. What the
// Host still lists of that agent is not news; one that opens the chat again has
// another key.
const releasedChats = new Map();
// Those of them the Host has not closed yet.
const closingChats = new Set();

// Let go of a chat's Session: gone here at once, as in the original, and closed
// by the Host next. A caller that waits for the result finds its log closed.
function releaseChat({ id }) {
  const agent = agentMirror.get(id);
  releasedChats.set(id, agentFactsById.get(id)?.scopeKey);
  closingChats.add(id);
  dropMirroredAgent(id, agent);
  return hostServiceCall('chats/detach', { id }).catch((error) => {
    releasedChats.delete(id);
    console.error(`the chat "${id}" a plugin detached was not closed`, error);
  }).then(() => { closingChats.delete(id); });
}

// The `store` plugins reach for in the original's registries: the live entries
// by id, as they are at each call.
function liveStore(list, remove) {
  return liveMap(() => new Map(list().map((entry) => [entry.id, entry])), remove);
}

function liveMap(entries, remove) {
  return {
    get size() { return entries().size; },
    get: (id) => entries().get(id),
    has: (id) => entries().has(id),
    keys: () => entries().keys(),
    values: () => entries().values(),
    entries: () => entries().entries(),
    forEach: (visit) => entries().forEach(visit),
    [Symbol.iterator]: () => entries().entries(),
    delete(id) {
      const entry = entries().get(id);
      if (entry !== undefined) remove(entry);
      return entry !== undefined;
    },
  };
}

function sessionCallbacks(entry, name, ...args) {
  return workerEvents.dispatch('emit', [entry.carrier, name, entry.session, ...args]);
}

function notifySessionObservers(callbacks, name, session, ...args) {
  const warn = error => console.warn(`session "${session.id}": ${name} listener failed: ${String(error)}`);
  for (const callback of callbacks) {
    try { Promise.resolve(callback(session, ...args)).catch(warn); }
    catch (error) { warn(error); }
  }
}

function makeSessionRegistry(mirrors) {
  const projections = [];
  const isHostSession = session => mirroredSessions.has(session) && mirrors.get(session.id) === session;
  function requireAvailable(id) {
    // A provider reserves its child id before it can publish a mirror.
    if (enteredLocalSessions.has(id) || mirrors.get(id) !== undefined || workerSubagentChildIds.has(id)) {
      throw new Error(`session "${id}" already exists`);
    }
  }
  function liveEntry(session) {
    const entry = localSessionAttachments.get(session);
    if (!entry || enteredLocalSessions.get(entry.id) !== entry) {
      throw new Error(`session "${session?.id}" is not live in this store`);
    }
    return entry;
  }
  function hostEntry(session) {
    return {
      id: session.id, session, carrier: agentEventReceiver(agentMirror.get(session.id)), announcement: 'complete', appending: false, detachRequested: false,
      detach() {
        return mirrors.get(session.id) === session ? releaseChat(session) : undefined;
      },
    };
  }
  return {
    __bridgeProjection: 'sessions',
    [CORDIS_TRACKER_SYMBOL]: { property: 'ctx' },
    get messageProjections() { return projections; },
    store: liveStore(() => [
      ...mirrors.list().map(hostEntry), ...enteredLocalSessions.values(),
    ], (entry) => { entry.detach(); }),
    registerMessageProjection(projection) {
      return registerSessionMessageProjection(projections, projection, this.ctx);
    },
    prepare(data, { mode }) {
      const id = data.header.id;
      requireAvailable(id);
      if (mode !== 'create' && mode !== 'restore') throw new TypeError('Expected create or restore Session mode');
      if (typeof data.append !== 'function' || data.readonlyView() === data) {
        throw new TypeError(`session "${id}" requires writable data`);
      }
      const session = prepareWorkerSession(data, mode, projections);
      localSessionAttachments.set(session, null);
      return session;
    },
    enter(session) {
      const { id } = session;
      requireAvailable(id);
      if (!localSessionAttachments.has(session)) throw new TypeError(`session "${id}" was not prepared by this store`);
      if (localSessionAttachments.get(session) !== null) throw new Error(`session "${id}" is already attached to a store`);
      const scope = presetScopeOf(this.ctx);
      const baseFilter = session[CORDIS_FILTER_SYMBOL];
      const carrier = {
        [CORDIS_FILTER_SYMBOL](ctx) {
          if (baseFilter && !baseFilter.call(session, ctx)) return false;
          const listenerScope = presetScopeOf(ctx);
          return listenerScope === undefined || listenerScope === scope;
        },
      };
      const owner = activationContext.getStore();
      const entry = { id, session, carrier, announcement: 'pending', appending: false, detachRequested: false, detach };
      function detach() {
        if (enteredLocalSessions.get(id) !== entry) return;
        if (entry.announcement === 'dispatching' || entry.appending) {
          entry.detachRequested = true;
          return;
        }
        owner?.ownedResources?.delete(detach);
        enteredLocalSessions.delete(id);
        localSessionAttachments.set(session, null);
        if (entry.announcement !== 'pending') {
          try {
            notifySessionObservers(sessionCallbacks(entry, 'session/disposed'), 'session/disposed', session);
          } catch (error) { console.warn(`session "${id}": session/disposed dispatch failed: ${String(error)}`); }
        }
      }
      enteredLocalSessions.set(id, entry);
      sessionEntryOrder.set(session, ++nextSessionEntry);
      localSessionAttachments.set(session, entry);
      ownActivationResource(owner, detach);
      return detach;
    },
    announce(session) {
      const entry = liveEntry(session);
      if (entry.announcement !== 'pending') throw new Error(`session "${entry.id}" was already announced`);
      entry.announcement = 'dispatching';
      try {
        // A synchronous veto aborts publication. A returned promise settles
        // too late to veto, but must still have its rejection observed.
        for (const callback of sessionCallbacks(entry, 'session/created')) {
          Promise.resolve(callback(session)).catch(error => {
            console.warn(`session "${entry.id}": session/created listener rejected: ${String(error)}`);
          });
        }
        entry.announcement = 'complete';
      } catch (error) {
        entry.announcement = 'failed';
        throw error;
      } finally {
        if (entry.detachRequested) entry.detach();
      }
    },
    liveEntryFor(session) {
      return isHostSession(session) ? hostEntry(session) : liveEntry(session);
    },
    detachEntered(entry) {
      return entry.detach();
    },
    async flush(session) {
      if (isHostSession(session)) return mirrors.flush(session);
      const entry = liveEntry(session);
      const callbacks = sessionCallbacks(entry, 'session/flush');
      const results = await Promise.allSettled(callbacks.map(async callback => callback(session)));
      const failed = results.find(result => result.status === 'rejected');
      if (failed) throw failed.reason;
      return callbacks.length > 0;
    },
    get(id) { return mirrors.get(id) ?? enteredLocalSessions.get(id)?.session; },
    list() {
      const sessions = mirrors.list();
      if (!enteredLocalSessions.size) return sessions;
      for (const { id, session } of enteredLocalSessions.values()) {
        if (mirrors.get(id) === undefined) sessions.push(session);
      }
      return sessions.sort((a, b) => sessionEntryOrder.get(a) - sessionEntryOrder.get(b));
    },
  };
}

function prepareWorkerSession(data, mode, projections) {
  const { header, inheritedEventCount } = data;
  const log = [...data.snapshotEvents()];
  const firstLiveSeq = log.length;
  const envelope = new Set(['type', 'seq', 'time', 'data', 'surfaceOp', 'sourceEventSeqs', 'ignorable']);
  for (const [index, event] of log.entries()) {
    if (typeof event?.type !== 'string' || event.data === undefined || !Number.isSafeInteger(event.time)
        || (event.ignorable !== undefined && event.ignorable !== true) || Object.keys(event).some(field => !envelope.has(field))) {
      throw new Error(`seed event at index ${index} has an invalid event envelope`);
    }
  }
  const surface = makeSessionSurface(log, projections);
  let currentBatchPublication;
  function writableEntry() {
    const entry = localSessionAttachments.get(session);
    if (!entry) throw new Error(`session "${header.id}" cannot append outside a SessionStore`);
    if (entry.announcement !== 'complete') throw new Error(`session "${header.id}" cannot append before session/created completes`);
    if (entry.appending) throw new Error('session append cannot reenter while another append is being published');
    return entry;
  }
  function snapshot(type, payload, options, subject) {
    if (typeof type !== 'string') throw new TypeError('Expected a Session event type');
    const { surfaceOp, sourceEventSeqs } = options ?? {};
    const detached = walkJsonValue(payload, true);
    if (detached === undefined) throw new Error(`${subject} carries non-JSON-serializable data`);
    const metadata = walkJsonValue({
      ...(surfaceOp === undefined ? {} : { surfaceOp }),
      ...(sourceEventSeqs === undefined ? {} : { sourceEventSeqs }),
    }, true);
    if (!metadata) throw new Error(`${subject} carries non-JSON-serializable surface metadata`);
    return { type, data: detached, ...metadata };
  }
  function publish(snapshots, entry, batch) {
    if (data.seq !== log.length) throw new Error(`session "${header.id}" data changed outside the Session`);
    const events = snapshots.map((input, i) => deepFreezeJson({ ...input, seq: log.length + i, time: Date.now() }));
    if (entry) entry.appending = true;
    try {
      const accept = surface.prepareBatch(events, batch === true);
      const listeners = entry && events.map(event => sessionCallbacks(entry, 'session/event', event));
      // Storage owns its writer and may reject a closed handle. Only expose
      // the new log and fold after it accepts the entire validated batch.
      data.append(events);
      // A worker SessionData may take a detached copy. Publish the exact
      // immutable objects that eventAt and snapshotEvents now expose.
      for (let i = 0; i < events.length; i++) {
        events[i] = data.eventAt(log.length);
        log.push(events[i]);
      }
      accept();
      if (listeners) {
        for (const [i, event] of events.entries()) {
          if (batch) currentBatchPublication = event;
          notifySessionObservers(listeners[i], 'session/event', session, event);
        }
      }
    } finally {
      currentBatchPublication = undefined;
      if (entry) {
        entry.appending = false;
        if (entry.detachRequested) entry.detach();
      }
    }
    return events;
  }
  let messages = [], derivedNodes = 0, generation = 0;
  const session = {
    get id() { return header.id; }, header, inheritedEventCount, firstLiveSeq,
    firstLifecycleSeq: mode === 'create' && header.isSeeded ? inheritedEventCount : firstLiveSeq,
    surface,
    get seq() { return data.seq; },
    get currentBatchPublication() { return currentBatchPublication; },
    eventAt(seq) { return data.eventAt(seq); },
    snapshotEvents(from, to) { return data.snapshotEvents(from, to); },
    readEvents(from, to) { return data.readEvents(from, to); },
    readonlyView() { return data.readonlyView(); },
    ownEvents() { return data.snapshotEvents(inheritedEventCount); },
    isOwnSeq(seq) { return seq >= inheritedEventCount && seq < data.seq; },
    requestContext() { return log.findLast(event => event.type === 'request/context')?.data; },
    requestHeader() { return log.findLast(event => event.type === 'request/header')?.data.header; },
    toolHistory() { return workerSessionToolHistory(log); },
    deriveEventMessage(event) { return surface.deriveEventMessage(event); },
    deriveMessages() {
      const nodes = surface.nodes;
      if (generation !== surface.contentGeneration) {
        generation = surface.contentGeneration;
        messages = [];
        derivedNodes = 0;
      }
      for (const seq of nodes.slice(derivedNodes)) {
        const message = surface.deriveEventMessage(log[seq]);
        if (message) messages.push(message);
      }
      derivedNodes = nodes.length;
      return [...messages];
    },
    append(type, payload, options) {
      writableEntry();
      if (typeof type === 'string') {
        const input = snapshot(type, payload, options, `session event "${type}"`);
        return publish([input], writableEntry(), false)[0];
      }
      if (!Array.isArray(type)) throw new TypeError('Expected a Session event batch');
      if (!type.length) return [];
      const inputs = Array.from(type, (input, i) => {
        if (!input) throw new Error(`session batch has an empty member at index ${i}`);
        const [kind, value, opts] = input;
        return snapshot(kind, value, opts, `session batch member ${i} ("${kind}")`);
      });
      // Reading a payload getter can detach or mutate the Session.
      return publish(inputs, writableEntry(), true);
    },
  };
  const cut = log[inheritedEventCount];
  if (mode === 'create' && header.isSeeded && !(cut?.type === 'session/end-seed' && cut.data.inherited === true)) {
    publish([{ type: 'session/end-seed', data: { inherited: true } }]);
  } else if ((mode === 'restore' || (!header.isSeeded && !data.isEmpty)) && log.at(-1)?.type !== 'session/end-seed') {
    publish([{ type: 'session/end-seed', data: {} }]);
  }
  localSessionRecords.set(session, (type, value) => {
    writableEntry();
    if (typeof type !== 'string' || !/^plugin:[a-z0-9][a-z0-9._-]*(?:\/[a-z0-9][a-z0-9._-]*)*$/u.test(type)) {
      throw new Error(`plugin record type "${type}" must be "plugin:" followed by lowercase slash-separated segments`);
    }
    const input = snapshot(type, value, undefined, `plugin record "${type}"`);
    return publish([{ ...input, ignorable: true }], writableEntry(), false)[0].seq;
  });
  return session;
}

// The live log already holds immutable definitions; unlike the serializable
// state registry this read-side fold need not intern them in a separate pool.
function workerSessionToolHistory(log) {
  let active = [], baseline, declared = new Map(), available = new Set(), updates = [];
  for (const { type, data } of log) {
    if (type === 'request/header') {
      active = data.header.tools ?? [];
      if (!baseline || data.reason === 'series' || data.startsSeries || active.some(tool =>
        declared.has(tool.name) && declared.get(tool.name) !== JSON.stringify(tool))) {
        baseline = active;
        declared = new Map(active.map(tool => [tool.name, JSON.stringify(tool)]));
        available = new Set(declared.keys());
        updates = [];
      }
    } else if (type === 'developer/message') {
      const additions = [];
      for (const block of data.message.content) {
        if (block.type === 'tool-removal') available.delete(block.toolName);
        if (block.type !== 'tool-addition') continue;
        const tool = log[data.headerSeq]?.data.header?.tools?.find(tool => tool.name === block.toolName);
        if (!tool) throw new Error(`tool history: missing definition for ${block.toolName}`);
        additions.push(tool);
        declared.set(tool.name, JSON.stringify(tool));
        available.add(tool.name);
      }
      updates.push({ messageId: data.message.id, additions });
    }
  }
  return deepFreezeJson(active.length !== available.size || active.some(tool => !available.has(tool.name))
    ? { tools: active, updates: [] } : { tools: baseline ?? [], updates });
}
