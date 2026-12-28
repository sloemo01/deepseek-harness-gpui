// Its row inside the realm. Written as a published plugin does it: what it
// provides inherits from the app's controller and gets its methods anew.
export const inject = ['chats'];
export function apply(ctx) {
  for (const namespace of ['session', 'workspace']) {
    const { native, routes } = ctx.chats[namespace];
    const serviceKey = `${namespace}Controller`;
    const endpoint = Object.create(native);
    Object.defineProperty(endpoint, 'typertRemote', { value: Object.freeze({ service: endpoint, serviceKey, namespace }) });
    for (const method of Object.getOwnPropertyNames(Object.getPrototypeOf(native))) {
      if (method === 'constructor' || typeof native[method] !== 'function') continue;
      Object.defineProperty(endpoint, method, { configurable: true, value(...args) {
        globalThis.caller = this.ctx.invocation.peer.principal.kind;
        const original = (...values) => native[method](...values);
        return routes[method] ? routes[method](original, ...args) : original(...args);
      } });
    }
    ctx.provide(serviceKey, endpoint);
  }
}
