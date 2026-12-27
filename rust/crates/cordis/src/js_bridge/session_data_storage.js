// Persisted SessionData for the worker. Validation, interruption recovery and
// fork seeding belong to the same native Session implementation as storage.
// Only a writable result retains a persistence handle; cache reads are optional.
function makeSessionDataStorage({ service, fields, assertLive, persistence, cache, generation }) {
  function failure(message, code, name = 'HarnessError') {
    return Object.assign(new Error(message), { name, code });
  }

  // A JS persistence provider has no native lease table to drain. Own each
  // handed-off writer until caller close, activation teardown or withdrawal,
  // whichever happens first. Do not wait for a replacement generation.
  const writers = new Set();
  let drained;
  function dispose() {
    return drained ??= Promise.allSettled(Array.from(writers, close => close()));
  }
  function requireDomain(id, owner) {
    // A provider may resolve after the consumer's resource sweep. The domain
    // can still be live; never hand a fresh writer to an expired activation.
    if (drained || owner?.active === false) {
      throw failure(`session "${id}" data needs a live "sessionData" service`, 'SESSION_DATA_SERVICE_UNAVAILABLE');
    }
  }

  function headerOf(id, meta = {}) {
    const header = { version: 4, id, createdAt: meta.createdAt ?? Date.now(), isSeeded: meta.isSeeded ?? false };
    for (const field of ['cwd', 'parentSession', 'origin', 'delegationDepth', 'agentPreset']) {
      if (meta[field] !== undefined) header[field] = meta[field];
    }
    return header;
  }

  // The generic bridge deliberately truncates plugin object graphs. A log
  // cannot be allowed to pass validation after any such silent replacement.
  function exact(value) {
    const snapshot = jsonSnapshotOf(value);
    if (snapshot === undefined || JSON.stringify(sanitizeJson(snapshot)) !== JSON.stringify(snapshot)) {
      throw new TypeError('Session data cannot be represented losslessly on the worker bridge');
    }
    return snapshot;
  }

  async function checkLog(params, signal) {
    throwIfAborted(signal);
    const checked = await hostServiceCall('sessionData/checkLog', exact({ generation, ...params }));
    throwIfAborted(signal);
    if (!checked || checked.header?.id !== params.id || !Array.isArray(checked.events)
        || !Number.isSafeInteger(checked.inheritedEventCount) || checked.inheritedEventCount < 0) {
      throw new Error('Invalid Session validation response');
    }
    return checked;
  }

  async function release(handle) {
    try { await handle?.close(); } catch { /* Keep the operation error primary. */ }
  }

  function requireHandle(handle, id, mode) {
    if (!handle || handle.id !== id || handle.header?.id !== id || handle.access !== mode || typeof handle.close !== 'function'
        || typeof handle.read !== 'function' || (mode === 'write' && typeof handle.append !== 'function')) {
      throw new TypeError(`session "${id}" has no usable ${mode} handle`);
    }
  }

  function bind(log, writable, handle, storedCount, owner, persistedEventCount) {
    requireDomain(log.header.id, owner);
    const header = deepFreezeJson(log.header);
    const { id } = header;
    const events = log.events.map(deepFreezeJson);
    let snapshot, readonly, closing;
    let queue = Promise.resolve();
    function serial(operation) {
      const result = queue.then(operation);
      queue = result.catch(() => {});
      return result;
    }
    function closed(operation) {
      return Object.assign(new Error(`session "${id}": ${operation} on a closed handle`), {
        name: 'SessionHandleClosedError', sessionId: id,
      });
    }
    const reads = {
      header,
      inheritedEventCount: log.inheritedEventCount,
      ...(persistedEventCount === undefined ? {} : { persistedEventCount }),
      get seq() { return events.length; },
      get isEmpty() { return events.length === 0; },
      eventAt(seq) { return events[seq]; },
      snapshotEvents(from = 0, to = events.length) {
        if (from === 0 && to === events.length) return snapshot ??= Object.freeze(events.slice());
        return Object.freeze(events.slice(from, to));
      },
      async readEvents(from, to) { return reads.snapshotEvents(from, to); },
      getState(field) { return service.getState(data, field); },
      getStates(selection) { return service.getStates(data, selection); },
      fork(childId, options) { return fork(reads, childId, options); },
    };
    const data = Object.freeze(Object.defineProperties({
      readonlyView() { return writable ? readonly ??= Object.freeze(reads) : data; },
      append(batch) {
        if (!writable) throw failure(`session "${id}" data is read-only`, 'SESSION_DATA_READONLY');
        if (closing) throw closed('append');
        // The public contract takes *committed* events. Detach a plugin's
        // payload and check the entire batch before changing the mirror.
        const rows = exact(batch);
        if (!Array.isArray(rows) || rows.some((event, i) => event?.seq !== events.length + i
            || typeof event.type !== 'string' || !Number.isSafeInteger(event.time) || event.data === undefined)) {
          throw new TypeError(`session "${id}" has invalid or noncontiguous appended events`);
        }
        for (const event of rows) events.push(deepFreezeJson(event));
        snapshot = undefined;
      },
      flush() {
        if (closing) return Promise.reject(closed('flush'));
        if (!handle) return Promise.resolve();
        return serial(async () => {
          if (storedCount === events.length) return;
          const prefix = reads.snapshotEvents();
          await assertLive(id);
          await checkLog({ mode: 'create', id, header, events: prefix, inheritedEventCount: log.inheritedEventCount });
          await assertLive(id);
          await handle.append(exact(prefix.slice(storedCount)));
          storedCount = prefix.length;
        });
      },
      close() {
        if (!writable) return Promise.resolve();
        // A failed flush never prevents releasing the writer. No flush on
        // close: only the caller knows which buffered suffix is committed.
        return closing ??= serial(async () => {
          try { if (handle) await handle.close(); }
          finally {
            writers.delete(data.close);
            owner?.ownedResources?.delete(data.close);
          }
        });
      },
    }, Object.getOwnPropertyDescriptors(reads)));
    if (handle) {
      writers.add(data.close);
      ownActivationResource(owner, data.close);
    }
    return data;
  }

  async function restore(data, signal) {
    try {
      const source = cache?.();
      if (typeof source?.checkpointRowsFor !== 'function') return;
      const rows = await source.checkpointRowsFor(data);
      throwIfAborted(signal);
      if (rows !== undefined) fields.restoreFromCheckpoint(data, rows);
    } catch (error) {
      throwIfAborted(signal);
      if (error?.name === 'AbortError') throw error;
      // A missing, unreadable, or undecodable checkpoint is a cache miss.
    }
  }

  async function open(id, { mode, signal } = {}) {
    const owner = activationContext.getStore();
    await assertLive(id);
    requireDomain(id, owner);
    throwIfAborted(signal);
    if (mode !== 'read' && mode !== 'write') throw new TypeError('Expected read or write Session access');
    const store = persistence();
    if (store === undefined) throw Object.assign(new Error(`session "${id}" not found`), {
      name: 'SessionPersistenceNotFoundError', sessionId: id,
    });
    const opts = signal === undefined ? {} : { signal };
    let handle = await store.open(id, mode, opts);
    try {
      requireHandle(handle, id, mode);
      requireDomain(id, owner);
      await assertLive(id);
      requireDomain(id, owner);
      throwIfAborted(signal);
      const read = await handle.read(0, undefined, mode === 'read' && !signal ? undefined : opts);
      throwIfAborted(signal);
      if (!Array.isArray(read?.events)) throw failure(`session "${id}" has no event log`, 'SESSION_DATA_CORRUPT');
      // Providers may recycle read buffers or clear mutable header objects on
      // close. Detach first, without freezing any provider-owned object.
      const input = exact({ mode, id, header: handle.header, inheritedEventCount: handle.inheritedEventCount,
        events: read.events, eventState: read.eventState });
      if (mode === 'read') {
        const reader = handle;
        handle = undefined;
        await reader.close();
      }
      await assertLive(id);
      requireDomain(id, owner);
      const count = input.events.length;
      const log = await checkLog(input, signal);
      if (mode === 'read') {
        const data = bind(log, false, undefined, count, owner, count);
        await restore(data, signal);
        await assertLive(id);
        requireDomain(id, owner);
        throwIfAborted(signal);
        return data;
      }
      if (log.events.length > count) {
        await assertLive(id);
        throwIfAborted(signal);
        requireDomain(id, owner);
        await handle.append(exact(log.events.slice(count)));
      }
      throwIfAborted(signal);
      await assertLive(id);
      throwIfAborted(signal);
      return bind(log, true, handle, log.events.length, owner);
    } catch (error) {
      await release(handle);
      throw error;
    }
  }

  async function start(header, options, mode, owner, at) {
    const { id } = header;
    const { signal, seed, inheritedEventCount } = options;
    const parentSource = options.parentSource === undefined ? undefined : {
      sessionId: options.parentSource.sessionId, endSeq: options.parentSource.endSeq,
    };
    const log = await checkLog({ mode, id, header, events: seed, inheritedEventCount, parentSource, at }, signal);
    await assertLive(id);
    throwIfAborted(signal);
    const store = persistence();
    requireDomain(id, owner);
    if (store === undefined) return bind(log, true, undefined, 0, owner);
    const creation = exact({
      inheritedEventCount: log.inheritedEventCount,
      ...(parentSource === undefined ? {} : { parentSource: { ...parentSource, events: log.events } }),
    });
    if (signal !== undefined) creation.signal = signal;
    const handle = await store.create(deepFreezeJson(log.header), creation);
    try {
      requireHandle(handle, id, 'write');
      requireDomain(id, owner);
      await assertLive(id);
      throwIfAborted(signal);
      return bind(log, true, handle, parentSource === undefined ? 0 : log.events.length, owner);
    } catch (error) {
      await release(handle);
      throw error;
    }
  }

  async function create(headerOrId, metaOrOptions = {}, options = {}) {
    const owner = activationContext.getStore();
    const byId = typeof headerOrId === 'string';
    await assertLive(byId ? headerOrId : headerOrId.id);
    return byId ? start(headerOf(headerOrId, metaOrOptions), options, 'create', owner)
      : start(headerOrId, metaOrOptions, 'create', owner);
  }

  async function fork(view, childId, { at, meta } = {}) {
    const owner = activationContext.getStore();
    const events = view.snapshotEvents();
    if (!Number.isSafeInteger(at) || at < 0 || events[at]?.seq !== at) {
      const reason = at >= events.length
        ? `does not exist in session "${view.header.id}" (last seq: ${events.at(-1)?.seq ?? 'none'})`
        : `does not match a contiguous event seq in session "${view.header.id}"`;
      throw failure(`fork boundary ${at} ${reason}`, 'INVALID_BOUNDARY', 'SessionForkError');
    }
    await assertLive(childId);
    const header = headerOf(childId, { cwd: view.header.cwd, ...meta, isSeeded: true });
    return start(header, {
      seed: events, inheritedEventCount: at + 1,
      parentSource: { sessionId: view.header.id, endSeq: Math.min(at + 1, view.persistedEventCount ?? at + 1) },
    }, 'fork', owner, at);
  }
  return { open, create, fork, dispose };
}
