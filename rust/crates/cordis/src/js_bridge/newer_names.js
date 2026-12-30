// Names that plugins for 0.4.0 call and the bundled packages don't have yet.

// `ctx.reflect.namespace(name)`: `ctx[name][key]` reads the service `name:key`.
function namespaceAccessor(prefix) {
  return {
    get(receiver) {
      return new Proxy({}, { get: (_, key) => (typeof key === 'string' ? receiver.get(`${prefix}:${key}`) : undefined) });
    },
  };
}

// 0.4.0 can move a chat's work to another machine: `set` takes it as a fourth
// argument and `setHost` alone. A service without them runs on this machine
// only, so it refuses a machine instead of dropping it.
function refuseOtherMachines(service) {
  if (service === null || typeof service !== 'object' || typeof service.set !== 'function'
      || typeof service.setHost === 'function') return;
  const refused = () => Object.assign(
    new Error('this app cannot move the work of a chat to or from another machine'),
    { name: 'WorkingDirectoryError', code: 'WORKING_DIRECTORY_INVALID' },
  );
  const set = service.set;
  Object.defineProperty(service, 'set', {
    configurable: true,
    writable: true,
    value: withShape(function (agent, path, signal, host) {
      if (host !== undefined && host !== null) return Promise.reject(refused());
      return Reflect.apply(set, this, [agent, path, signal]);
    }, 'set', 3),
  });
  Object.defineProperty(service, 'setHost', {
    configurable: true,
    writable: true,
    value: async function setHost(agent, host) {
      // Back to this machine is where the chat already is.
      if ((host ?? null) !== null || this.host?.(agent.session) !== undefined) throw refused();
    },
  });
}
