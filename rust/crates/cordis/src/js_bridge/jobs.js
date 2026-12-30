// `ctx.jobs`: a front for the host's one job registry. Only the producer hooks
// of jobs started here stay in this worker; a blocking host call must never
// call back into JS, so the host asks for a cancellation with a push.
const jobMounts = new WeakMap();
// Job id -> { cancel, flush, cancelled } until the job settles.
const producedJobs = new Map();
const jobSubscriptions = new Map();

function installJobControllerBridge(scope, nativeView) {
  const generation = scope?.services?.['jobs.workerBridge']?.generation;
  if (typeof generation === 'string' && generation.length > 0
      && !Object.hasOwn(scope?.isolationRealms ?? {}, 'jobs')
      && !Object.hasOwn(scope?.isolationRealms ?? {}, 'jobs.workerBridge')) {
    jobMounts.set(nativeView, generation);
  }
}

// Never borrow another activation's mount, including on a bare service read.
function jobGeneration(ctx) {
  const generation = jobMounts.get(ctx?.[nativeViewServices]);
  if (!generation) {
    throw Object.assign(new Error('missing jobs controller bridge'), { name: 'JobError', code: 'JOB_CONTROLLER_UNAVAILABLE' });
  }
  return generation;
}

function jobCall(generation, op, params) {
  // The registry must hold what producers wrote before this call.
  for (const job of producedJobs.values()) job.flush();
  try {
    return hostServiceCallSync(`jobs/${op}`, { generation, ...params });
  } catch (error) {
    throw jobError(error);
  }
}

function jobError(error) {
  if (typeof error?.code === 'string' && error.code.startsWith('JOB_')) error.name = 'JobError';
  return error;
}

function jobText(value, what) {
  if (typeof value !== 'string' || value.length === 0) throw new TypeError(`invalid job ${what}: expected a non-empty string`);
  return value;
}

function jobOwner(value) {
  return value === undefined ? null : jobText(value, 'owner');
}

// The calling plugin's fiber owns a registration, as in the original.
function jobEffect(ctx, label, register) {
  const fiber = ctx?.fiber;
  if (!fiber?.ctx || typeof ctx.effect !== 'function' || fiber.ctx.effect !== ctx.effect
      || fiber.ctx[nativeViewServices] !== ctx[nativeViewServices] || fiber.ctx.fiber !== fiber) {
    throw Object.assign(new Error('a job registration requires its calling plugin context'), { code: 'INACTIVE_EFFECT' });
  }
  fiber.assertActive();
  const scope = presetScopeOf(fiber.ctx)?.key ?? null;
  if (scope !== null && !Number.isSafeInteger(scope)) throw new TypeError('invalid job scope');
  const generation = jobGeneration(ctx);
  return ctx.effect(() => register(generation, scope), label);
}

function startJob(generation, spec) {
  const run = spec.run;
  if (typeof run !== 'function') throw new TypeError('jobs.start spec.run must be a function');
  const facts = {
    kind: jobText(spec.kind, 'kind'),
    label: jobText(spec.label, 'label'),
    owner: jobOwner(spec.owner),
    outputLimitBytes: spec.outputLimitBytes ?? null,
    toolCall: spec.toolCall ?? null,
    description: spec.description ?? null,
    attached: spec.attached === true,
  };
  const sources = [...spec.output ?? []].map((source) => ({ source, cursor: 0 }));
  const { id, pollMs } = jobCall(generation, 'prepare', facts);
  let chunks = [];
  let progress;
  let registered = false;
  let queued = false;
  const staged = () => {
    const write = { chunks, progress: progress ?? null };
    chunks = [];
    progress = undefined;
    return write;
  };
  const flush = () => {
    if (!registered || (chunks.length === 0 && progress === undefined)) return;
    hostServiceCallSync('jobs/write', { generation, id, ...staged() });
  };
  const changed = () => {
    if (!registered || queued) return;
    queued = true;
    queueMicrotask(() => { queued = false; flush(); });
  };
  const live = (what) => {
    if (!registered || producedJobs.has(id)) return true;
    writeErr(`dsh: jobs: ${what} settled job ${id} dropped`);
    return false;
  };
  const hooks = run.call(spec, {
    id,
    append(text, options) {
      if (text.length === 0 || !live('append to')) return;
      chunks.push({
        text,
        ...(options?.channel === undefined ? {} : { channel: options.channel }),
        ...(options?.gapBefore === true ? { gapBefore: true } : {}),
      });
      changed();
    },
    updateProgress(line) {
      if (!live('progress update on')) return;
      progress = line;
      changed();
    },
  });
  if (typeof hooks?.cancel !== 'function' || typeof hooks.done?.then !== 'function') {
    throw new TypeError('jobs.start spec.run must return hooks with cancel() and a done promise');
  }
  try {
    jobCall(generation, 'start', {
      id, ...facts, ...staged(), sources: sources.map(({ source }) => source.channel ?? null),
    });
  } catch (error) {
    hooks.cancel();
    throw error;
  }
  registered = true;
  const drain = () => {
    const reads = [];
    sources.forEach((state, index) => {
      if (state.failed) return;
      try {
        const read = state.source.read(state.cursor);
        state.cursor = read.nextOffset;
        if (read.text.length > 0 || read.lossy || read.spillPath !== state.spillPath) reads.push({ source: index, ...read });
        state.spillPath = read.spillPath;
      } catch (error) {
        state.failed = true;
        writeErr(`dsh: jobs: output source for ${id} failed; its stream stops here: ${error}`);
      }
    });
    if (reads.length > 0) hostServiceCallSync('jobs/write', { generation, id, reads });
  };
  let poll;
  if (sources.length > 0) {
    drain();
    poll = setInterval(drain, pollMs);
  }
  producedJobs.set(id, { cancel: hooks.cancel.bind(hooks), flush });
  const settle = (result) => {
    clearInterval(poll);
    if (sources.length > 0) drain();
    flush();
    producedJobs.delete(id);
    hostServiceCallSync('jobs/settle', { generation, id, ...result });
  };
  hooks.done.then((outcome) => settle({ outcome }), (error) => settle({ error: String(error) }))
    .catch((error) => writeErr(`dsh: jobs: settling ${id} failed: ${error}`));
  return id;
}

function makeJobsProjection() {
  const waits = { next: 1 };
  return {
    [CORDIS_TRACKER_SYMBOL]: { property: 'ctx' },
    __bridgeProjection: 'jobs',
    get events() {
      const { ctx } = this;
      return {
        subscribe(filter, listener) {
          if (typeof listener !== 'function') throw new TypeError('jobs.events.subscribe expects a listener');
          return jobEffect(ctx, 'jobs.events.subscribe()', (generation, scope) => {
            const id = jobCall(generation, 'subscribe', { scope, filter });
            jobSubscriptions.set(id, listener);
            return () => {
              jobSubscriptions.delete(id);
              jobCall(generation, 'unsubscribe', { id });
            };
          });
        },
      };
    },
    attachController(name) {
      if (typeof name !== 'string') throw new TypeError('jobs.attachController expects a name');
      return jobEffect(this?.ctx, 'jobs.attachController()', (generation, scope) => {
        const id = jobCall(generation, 'attachController', { scope, name });
        return () => { jobCall(generation, 'detachController', { id }); };
      });
    },
    start(spec) {
      return startJob(jobGeneration(this.ctx), spec);
    },
    list(caller) {
      return jobCall(jobGeneration(this.ctx), 'list', { caller });
    },
    get(id, caller) {
      return jobCall(jobGeneration(this.ctx), 'get', { id, caller });
    },
    read(id, caller) {
      return jobCall(jobGeneration(this.ctx), 'read', { id, caller });
    },
    readAt(id, from, caller) {
      if (!Number.isSafeInteger(from) || from < 0) {
        throw new Error(`invalid output read offset: expected a non-negative safe integer, got ${JSON.stringify(from)}`);
      }
      return jobCall(jobGeneration(this.ctx), 'readAt', { id, from, caller });
    },
    kill(id, caller, reason) {
      const generation = jobGeneration(this.ctx);
      const { status } = jobCall(generation, 'get', { id, caller });
      if (status === 'running' || status === 'stopping') producedJobs.get(id)?.cancel(reason);
      return jobCall(generation, 'kill', { id, caller, reason: reason ?? null });
    },
    async wait(id, timeoutMs, caller, signal) {
      const generation = jobGeneration(this.ctx);
      const view = jobCall(generation, 'get', { id, caller });
      if (!Number.isFinite(timeoutMs) || timeoutMs <= 0) {
        throw new Error(`invalid wait timeout: expected a positive number of milliseconds, got ${JSON.stringify(timeoutMs)}`);
      }
      if (view.status !== 'running' && view.status !== 'stopping') return view;
      const aborted = () => Object.assign(new Error('wait aborted'), { name: 'AbortError' });
      if (signal?.aborted) throw aborted();
      const wait = `${process.pid}-${waits.next++}`;
      const onAbort = () => jobCall(generation, 'cancelWait', { id: wait });
      signal?.addEventListener('abort', onAbort, { once: true });
      try {
        return await hostServiceCall('jobs/wait', { generation, id, wait, timeoutMs, caller });
      } catch (error) {
        throw signal?.aborted ? aborted() : jobError(error);
      } finally {
        signal?.removeEventListener('abort', onAbort);
      }
    },
    detach(id, caller) {
      jobCall(jobGeneration(this.ctx), 'detach', { id, caller });
    },
    remove(id, caller) {
      jobCall(jobGeneration(this.ctx), 'remove', { id, caller });
    },
  };
}

function applyJobPush(name, args) {
  if (name === 'jobs/cancel') {
    try {
      producedJobs.get(args.id)?.cancel(args.reason ?? undefined);
    } catch (error) {
      writeErr(`dsh: jobs: cancelling ${args.id} failed: ${error}`);
    }
    return;
  }
  try {
    jobSubscriptions.get(args.subscription)?.(args.event);
  } catch (error) {
    writeErr(`dsh: jobs: event listener failed: ${error}`);
  }
}
