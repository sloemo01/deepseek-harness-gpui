// `ctx.workspaceRegistry`: the application keeps the Workspaces. The bundled
// registry answers from the application's list and changes that list, so
// both show the same Workspaces. On a Host that
// keeps none, the registry works on its own as it was written.
const routedWorkspaceRegistries = new WeakSet();

function routeWorkspacesThroughHost(registry) {
  if (registry === null || typeof registry !== 'object' || routedWorkspaceRegistries.has(registry)
      || registry.constructor?.name !== 'WorkspaceRegistry' || typeof registry.enqueueOperation !== 'function') return;
  routedWorkspaceRegistries.add(registry);
  const own = Object.getPrototypeOf(registry);
  const ownValue = (name) => Reflect.get(own, name, registry);
  // One read serves the synchronous code that asked, as `currentMirrors` does.
  let current;
  const read = () => {
    if (current === undefined) {
      current = { state: hostRowsSync('workspaceRegistry/state', {}) };
      queueMicrotask(() => { current = undefined; });
    }
    return current.state;
  };
  const change = async (method, request) => {
    try {
      return await remoteInvoke('workspace', method, { request });
    } finally {
      current = undefined;
    }
  };
  // Answered while the application still starts, unlike its Remotes.
  const call = async (operation, params) => {
    try {
      return await hostServiceCall(`workspaceRegistry/${operation}`, params);
    } finally {
      current = undefined;
    }
  };
  // A Workspace keeps its object while it exists, and the last row afterwards.
  const entities = new Map();
  const entityOf = (row) => {
    let entity = entities.get(row.id);
    if (entity === undefined) {
      entity = makeEntity(row.id, row);
      entities.set(row.id, entity);
    }
    return entity;
  };
  const rows = (state) => {
    const ids = new Set(state.workspaces.map((row) => row.id));
    for (const id of entities.keys()) if (!ids.has(id)) entities.delete(id);
    return state.workspaces;
  };
  const makeEntity = (id, first) => {
    let last = first;
    const row = () => {
      last = read()?.workspaces.find((candidate) => candidate.id === id) ?? last;
      return last;
    };
    const known = () => {
      const found = read()?.workspaces.find((candidate) => candidate.id === id);
      if (found === undefined) throw new Error(`workspace '${id}' no longer exists`);
      return found;
    };
    return {
      id,
      get path() { return row().path; },
      get title() { return row().title; },
      get createdAt() { return row().createdAt; },
      get updatedAt() { return row().updatedAt; },
      get sessionIds() { return [...row().sessionIds]; },
      getSessionHeaders() {
        return hostRowsSync('workspaceRegistry/sessionHeaders', { id }) ?? [];
      },
      async setTitle(title) {
        known();
        await call('setTitle', { id, title });
      },
      // The application accounts a Session it starts to the Workspace of its
      // directory; one that a plugin created waits for this call.
      async attachSession(sessionId) {
        if (known().sessionIds.includes(sessionId)) return;
        await call('attachSession', { id, sessionId });
      },
      async detachSession(sessionId) {
        if (known().sessionIds.includes(sessionId)) {
          throw new Error(`cannot detach session '${sessionId}' from workspace '${row().path}': DSH keeps a session with the workspace of its directory`);
        }
      },
      async insertSessionBefore(sessionId, beforeSessionId) {
        await change('insertSessionBefore', {
          workspaceId: id, sessionId, ...(beforeSessionId === undefined ? {} : { beforeSessionId }),
        });
      },
      async status() {
        try {
          return (await fs.promises.stat(row().path)).isDirectory() ? 'ok' : 'missing-dir';
        } catch {
          return 'missing-dir';
        }
      },
    };
  };
  const route = (name, length, answer) => Object.defineProperty(registry, name, {
    configurable: true,
    writable: true,
    value: withShape(function routed(...args) {
      const state = read();
      return state === undefined ? Reflect.apply(ownValue(name), this, args) : answer(state, ...args);
    }, name, length),
  });
  const found = async (id) => {
    const row = rows(read()).find((candidate) => candidate.id === id);
    return row === undefined ? undefined : entityOf(row);
  };
  route('list', 0, (state) => rows(state).map(entityOf));
  route('get', 1, (state, id) => {
    const row = rows(state).find((candidate) => candidate.id === id);
    return row === undefined ? undefined : entityOf(row);
  });
  for (const name of ['archivedSessionIds', 'pinnedSessionIds']) {
    Object.defineProperty(registry, name, {
      configurable: true,
      get: () => read()?.[name] ?? ownValue(name),
    });
  }
  route('create', 2, async (_, path, title) => await found(await call('create', { path, title })));
  route('resolveByPath', 1, async (state, path) => {
    const canonical = await fs.promises.realpath(path);
    const row = rows(state).find((candidate) => candidate.path === canonical);
    return row === undefined ? undefined : entityOf(row);
  });
  route('initializeDefault', 1, async () => {
    const value = await remoteInvoke('workspace', 'initializeDefault', {});
    current = undefined;
    return value?.workspace == null ? undefined : await found(value.workspace.workspaceId);
  });
  route('delete', 1, async (state, id) => {
    if (!state.workspaces.some((row) => row.id === id)) return false;
    return (await change('delete', { workspaceId: id })).deleted;
  });
  route('insertBefore', 2, async (_, id, beforeId) => (await change('insertBefore', {
    workspaceId: id, ...(beforeId === undefined ? {} : { beforeWorkspaceId: beforeId }),
  })).workspaceIds);
  route('archiveSession', 1, async (state, sessionId, options = {}) => {
    if (state.archivedSessionIds.includes(sessionId)) return;
    await change('archiveSession', { sessionId, stopActivity: options.stopActivity === true });
  });
  route('archiveAllSessions', 1, async (state, workspaceId) => {
    if (!state.workspaces.some((row) => row.id === workspaceId)) return undefined;
    return (await change('archiveAllSessions', { workspaceId })).newlyArchivedSessionIds;
  });
  route('unarchiveSession', 1, async (state, sessionId) => {
    if (state.archivedSessionIds.includes(sessionId)) await change('unarchiveSession', { sessionId });
  });
  route('pinSession', 1, async (_, sessionId) => { await change('pinSession', { sessionId }); });
  route('unpinSession', 1, async (_, sessionId) => { await change('unpinSession', { sessionId }); });
}
