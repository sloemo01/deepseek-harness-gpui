// A connected desktop supplies both the Host intake and the controller's
// singleton resolver. No receipt, file, or cold Agent is created in this realm.
import { randomUUID as uploadUuid } from 'node:crypto';
let fileUploadGeneration = 0n;
let fileUploadSeat;
const fileUploadOwners = new WeakMap();
const runtimeUploadOwner = {};

function assertUploadOwner(owner) {
  // AsyncLocalStorage inherits the caller even in continuations running
  // after runDisposers drained the activation's owned resource set.
  owner.assertActive?.();
  if (owner.active === false || activationContext.getStore()?.active === false) {
    throw Object.assign(new Error('cannot upload from an inactive context'), { code: 'INACTIVE_EFFECT' });
  }
}

function uploadOwner(ctx) {
  const fiber = ctx?.fiber;
  const owner = fiber ?? activationContext.getStore() ?? runtimeUploadOwner;
  assertUploadOwner(owner);
  let state = fileUploadOwners.get(owner);
  if (!state) {
    state = { id: uploadUuid(), releases: new Set(), active: true, owner };
    const unload = () => {
      state.active = false;
      return Promise.allSettled([...state.releases].reverse().map(release => release()));
    };
    if (fiber) ctx.effect(() => unload, 'fileUploads: cancel pending work');
    else if (owner !== runtimeUploadOwner) ownActivationResource(owner, unload);
    fileUploadOwners.set(owner, state);
  }
  assertUploadOwner(state);
  return state;
}

function uploadFailure(error) {
  if (typeof error?.code === 'string' && error.details !== undefined) {
    error.isDSHRemoteError = true;
    error.name = 'RemoteError';
  }
  throw error;
}

function uploadAgent(agent) {
  const agentId = agent?.id;
  const scopeKey = agentFactsById.get(agentId)?.scopeKey;
  if (typeof agentId !== 'string' || !scopeKey || agentMirror.get(agentId) !== agent) return undefined;
  return { agentId, scopeKey };
}

function requireUploadAgent(agent) {
  const identity = uploadAgent(agent);
  if (identity) return identity;
  throw Object.assign(new Error('The receiving Session is no longer attached.'), {
    name: 'RemoteError', isDSHRemoteError: true, code: 'session/not-found', details: { sessionId: agent?.id },
  });
}

function applyFileUploadSeat(marker, disposed = false) {
  const generation = marker?.generation;
  const number = dataGenerationNumber(generation);
  if (!number || number < fileUploadGeneration || (!disposed && number === fileUploadGeneration)) return;
  if (!disposed && marker.agentResolverRegistered !== true) return;
  if (serviceRegistry.fileUploads !== undefined && serviceRegistry.fileUploads !== fileUploadSeat?.service) return;
  fileUploadGeneration = number;
  if (fileUploadSeat) {
    const previous = fileUploadSeat;
    fileUploadSeat = undefined;
    delete serviceRegistry.fileUploads;
    serviceOwners.delete('fileUploads');
    reportedRootServiceNames.delete('fileUploads');
    for (const release of [...previous.releases].reverse()) void release();
  }
  if (disposed) return;
  const seat = { generation, releases: new Set() };
  seat.service = makeFileUploadsProjection(seat);
  fileUploadSeat = seat;
  serviceRegistry.fileUploads = seat.service;
  serviceOwners.set('fileUploads', 'bridge-projection');
  firePendingInjects();
}

function makeFileUploadsProjection(seat) {
  const generation = seat.generation;
  function caller(ctx) {
    if (seat !== fileUploadSeat) throw new Error('file-upload: service is no longer connected');
    return uploadOwner(ctx);
  }
  function track(owner, release) {
    owner.releases.add(release);
    seat.releases.add(release);
    return () => { owner.releases.delete(release); seat.releases.delete(release); };
  }
  function sync(owner, method, params) {
    try { return hostServiceCallSync(`fileUploads/${method}`, { generation, ownerId: owner.id, ...params }); }
    catch (error) { return uploadFailure(error); }
  }
  async function send(ctx, kind, request, signal, agent) {
    signal?.throwIfAborted();
    const owner = caller(ctx);
    const target = kind === 'encoded' ? requireUploadAgent(agent) : undefined;
    const identity = { generation, ownerId: owner.id, uploadId: uploadUuid() };
    const call = (method, data) => hostServiceCall(`fileUploads/${method}`, { ...identity, ...data });
    let reserved = false, stopped = false, completed = false, iterator, cancellation, reason;
    const abort = () => reserved ? call('abort').catch(() => {}) : undefined;
    function cancel() {
      if (stopped || completed) return;
      stopped = true;
      reason = signal?.reason ?? new DOMException('Upload cancelled', 'AbortError');
      cancellation?.(reason);
      return abort();
    }
    // A producer's next() may never settle. Never wait for it on unload.
    // A single long-lived Promise.race loser would retain one reaction per
    // chunk. Replace just the currently pending reject hook instead.
    const wait = task => new Promise((resolve, reject) => {
      cancellation = reject;
      if (stopped) reject(reason);
      Promise.resolve(task).then(resolve, reject);
    });
    const untrack = track(owner, cancel);
    try {
      signal?.addEventListener('abort', cancel, { once: true });
      signal?.throwIfAborted();
      // Reserve capacity before dispatch. A late async frame can only consume
      // this reservation, never recreate it after abort or worker_exit.
      sync(owner, 'start', { uploadId: identity.uploadId });
      reserved = true;
      let result;
      if (kind === 'encoded') {
        result = await wait(call('upload', { ...target, request: { data: request.data, name: request.name } }));
      } else {
        const begin = call('begin', { sessionId: request.sessionId, name: request.name, kind,
          mediaType: kind === 'image' ? request.mediaType : undefined });
        await wait(begin);
        signal?.throwIfAborted();
        if (stopped) throw reason;
        iterator = request.data[Symbol.asyncIterator]();
        for (;;) {
          const item = await wait(iterator.next());
          if (stopped) throw reason;
          if (item.done) { iterator = undefined; break; }
          if (!(item.value instanceof Uint8Array)) throw new TypeError('file-upload: expected a Uint8Array');
          // Only one bounded base64 frame in flight. In particular, honor
          // byteOffset/byteLength when a Buffer is a subview of a larger pool.
          for (let i = 0; i < item.value.byteLength; i += 65536) {
            const part = item.value.subarray(i, i + 65536);
            await wait(call('chunk', { data: Buffer.from(part).toString('base64') }));
            if (stopped) throw reason;
          }
        }
        result = await wait(call('finish'));
      }
      if (stopped) throw reason;
      signal?.throwIfAborted();
      // A successful storage reply is provisional until this synchronous
      // handoff. Cancellation or teardown before it revokes the receipt.
      assertUploadOwner(owner.owner);
      assertUploadOwner(owner);
      if (seat !== fileUploadSeat) throw new Error('file-upload: service is no longer connected');
      sync(owner, 'accept', { uploadId: identity.uploadId });
      completed = true;
      return result;
    } catch (error) {
      if (!stopped) await abort();
      if (stopped) throw reason;
      return uploadFailure(error);
    } finally {
      untrack();
      signal?.removeEventListener('abort', cancel);
      if (iterator) void Promise.resolve().then(() => iterator.return?.()).catch(() => {});
    }
  }
  return {
    __bridgeProjection: 'fileUploads',
    [CORDIS_TRACKER_SYMBOL]: { property: 'ctx' },
    registerAgentResolver() {
      caller(this.ctx);
      // This projection exists only after the native Session controller owns
      // the resolver. A second caller may not replace it, even temporarily.
      throw new Error('file-upload: Agent resolver is already registered');
    },
    upload(agent, request, signal) { return send(this.ctx, 'encoded', request, signal, agent); },
    uploadStream(request) { return send(this.ctx, 'file', request, request.signal); },
    uploadImageStream(request) { return send(this.ctx, 'image', request, request.signal); },
    resolve(agent, receiptId) {
      const target = uploadAgent(agent);
      return target ? sync(caller(this.ctx), 'resolve', { ...target, receiptId }) ?? undefined : undefined;
    },
    bindPrompt(agent, receiptIds, requestId) {
      const owner = caller(this.ctx);
      const target = uploadAgent(agent);
      if (!target) throw Object.assign(new Error('File was not uploaded for this session.'), {
        name: 'RemoteError', isDSHRemoteError: true, code: 'session/attachment-invalid', details: { reason: 'FILE_NOT_STAGED' },
      });
      const { bindingId } = sync(owner, 'bindPrompt', { ...target, receiptIds, requestId });
      let settled = false;
      const settle = commit => {
        if (settled) return;
        if (commit) {
          assertUploadOwner(owner.owner);
          assertUploadOwner(owner);
        }
        sync(owner, 'settle', { bindingId, commit });
        settled = true;
        untrack();
      };
      const untrack = track(owner, () => {
        try { settle(false); } catch { settled = true; untrack(); }
      });
      return { commit() { settle(true); }, [Symbol.dispose]() { settle(false); } };
    },
    retirePrompt(agent, requestId) {
      const target = uploadAgent(agent);
      if (target) sync(caller(this.ctx), 'retirePrompt', { ...target, requestId });
    },
  };
}
