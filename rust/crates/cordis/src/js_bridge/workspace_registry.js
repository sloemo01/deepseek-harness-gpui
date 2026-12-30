// `ctx.workspaceRegistry`: the application keeps the Workspaces. The bundled
// registry answers from the application's list and changes that list, so
// both show the same Workspaces. On a Host that
// keeps none, the registry works on its own as it was written.
const routedWorkspaceRegistries = new WeakSet();
// On a state a plugin read: that state, also in the edited copy it stores.
const READ_WORKSPACE_STATE = Symbol('dsh.readWorkspaceState');

function routeWorkspacesThroughHost(registry) {
  if (registry === null || typeof registry !== 'object' || routedWorkspaceRegistries.has(registry)
      || registry.constructor?.name !== 'WorkspaceRegistry' || typeof registry.enqueueOperation !== 'function') return;
  routedWorkspaceRegistries.add(registry);
  const own = Object.getPrototypeOf(registry);
  const ownValue = (name) => Reflect.get(own, name, registry);
  // One read serves the synchronous code that asked, as `currentMirrors` does.
  let current;
  let stored;
  const forget = () => { current = undefined; stored = undefined; };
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
      forget();
    }
  };
  // Answered while the application still starts, unlike its Remotes.
  const call = async (operation, params) => {
    try {
      return await hostServiceCall(`workspaceRegistry/${operation}`, params);
    } finally {
      forget();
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
      // One environment with one folder per Workspace, under the same id.
      get defaultEnvironmentId() { return id; },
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
        if (known().sessionIds.includes(sessionId)) await call('detachSession', { id, sessionId });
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
    forget();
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

  // A chat is deleted for good by the application, with its subagents and side
  // conversations.
  Object.defineProperty(registry, 'deleteSession', {
    configurable: true,
    writable: true,
    value: withShape(async function deleteSession(sessionId) {
      let answer;
      try {
        answer = await hostServiceCall('chats/delete', { id: sessionId });
      } finally {
        forget();
      }
      if (answer.error !== undefined) {
        throw Object.assign(new Error(answer.error.message), { name: answer.error.name, sessionId });
      }
      return answer.sessionIds;
    }, 'deleteSession', 1),
  });

  const nameEnvironments = addNewerWorkspaceNames(registry, { read, rows, entityOf, change });
  nameEnvironments();

  // Plugins that extend the registry also use what it stores. The bundled
  // registry reads and fills a storage of its own while it starts; from then
  // on these are the application's state and records.
  const start = Symbol.for('cordis.init');
  const ownStart = registry[start];
  let started = typeof ownStart !== 'function';
  if (!started) {
    Object.defineProperty(registry, start, {
      configurable: true,
      writable: true,
      async value() {
        try {
          return await Reflect.apply(ownStart, this, []);
        } finally {
          started = true;
          nameEnvironments();
        }
      },
    });
  }
  const readStored = () => {
    if (stored === undefined) {
      stored = { value: hostRowsSync('workspaceRegistry/stored', {}) };
      queueMicrotask(() => { stored = undefined; });
    }
    return stored.value;
  };
  const routeStored = (name, length, answer) => Object.defineProperty(registry, name, {
    configurable: true,
    writable: true,
    value: withShape(function routed(...args) {
      const value = started ? readStored() : undefined;
      return value === undefined ? Reflect.apply(ownValue(name), this, args) : answer(value, ...args);
    }, name, length),
  });
  const recordOf = (id) => {
    const { records } = readStored();
    return Object.hasOwn(records, id) ? records[id] : undefined;
  };
  const table = {
    get: recordOf,
    entries: () => Object.entries(readStored().records).values(),
    keys: () => Object.keys(readStored().records).values(),
    get size() { return Object.keys(readStored().records).length; },
    async put(id, record) {
      if (recordOf(id) === undefined) throw new Error('a Workspace is added with create()');
      await table.update(id, () => record);
    },
    async update(id, edit) {
      stored = undefined;
      const before = recordOf(id);
      if (before === undefined) throw new Error(`domain 'workspace' table 'workspaces' has no record '${id}' to update`);
      const record = edit(structuredClone(before));
      await call('editRecord', { id, before, after: record });
      return record;
    },
    async delete(id) {
      return recordOf(id) !== undefined && (await change('delete', { workspaceId: id })).deleted;
    },
    async deleteMany(ids) {
      let deleted = 0;
      for (const id of new Set(ids)) if (await table.delete(id)) deleted += 1;
      return deleted;
    },
  };
  routeStored('requireTable', 0, () => table);
  routeStored('requireState', 0, ({ state }) => ({ ...state, [READ_WORKSPACE_STATE]: state }));
  routeStored('setState', 1, async ({ state }, next) => {
    await call('editState', { before: next[READ_WORKSPACE_STATE] ?? state, after: next });
  });
}

// The workspace names of 0.4.0. A registry of that version keeps environments of
// its own and reads them while it starts, so the returned function puts the
// application's in their place afterwards.
function addNewerWorkspaceNames(registry, { read, rows, entityOf, change }) {
  const environmentError = (message, code) => Object.assign(new Error(message), { code });
  const rowOf = (id) => read()?.workspaces.find((candidate) => candidate.id === id);
  const get = (id) => {
    const row = rowOf(id);
    return row === undefined ? undefined
      : {
        id,
        resources: [row.path, ...(row.otherFolders ?? [])].map((path) => ({ kind: 'dir', path })),
        createdAt: row.createdAt,
        updatedAt: row.updatedAt,
      };
  };
  const require = (id) => {
    const found = get(id);
    if (found === undefined) throw environmentError(`no environment has the id '${id}'`, 'ENVIRONMENT_UNKNOWN');
    return found;
  };
  const isDirectory = async (file) => {
    try {
      return (await fs.promises.stat(file)).isDirectory();
    } catch {
      return false;
    }
  };
  const environments = {
    get,
    require,
    mainDirectory: (id) => require(id).resources[0].path,
    async setResources(id, resources) {
      require(id);
      try {
        await change('updateEnvironment', { environmentId: id, resources });
      } catch (error) {
        throw environmentError(error.message, 'ENVIRONMENT_RESOURCES_INVALID');
      }
      return require(id);
    },
    async unavailable(resources) {
      const found = [];
      for (const resource of resources) if (!await isDirectory(resource.path)) found.push(resource);
      return found;
    },
  };
  const add = (name, value) => Object.defineProperty(registry, name, { configurable: true, writable: true, value });
  const own = Object.getPrototypeOf(registry);
  add('findByMainDirectory', async (file) => {
    const state = read();
    if (state === undefined) return await own.findByMainDirectory?.call(registry, file) ?? [];
    const canonical = await fs.promises.realpath(file);
    return rows(state).filter((row) => row.path === canonical).map(entityOf);
  });
  add('resolveBySession', (sessionId) => {
    const state = read();
    if (state === undefined) return own.resolveBySession?.call(registry, sessionId);
    const row = rows(state).find((candidate) => candidate.sessionIds.includes(sessionId));
    return row === undefined ? undefined : entityOf(row);
  });
  return () => {
    const kept = registry.environments;
    if (kept === environments) return;
    Object.defineProperty(registry, 'environments', {
      configurable: true,
      get: () => (kept !== undefined && read() === undefined ? kept : environments),
      set: (value) => { Object.defineProperty(registry, 'environments', { configurable: true, writable: true, value }); },
    });
  };
}
