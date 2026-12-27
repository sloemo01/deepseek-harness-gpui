// The plugin's own registry for the Gateway: it hands on what the app's has, and
// names other services and another lookup for the commands and skills of a chat.
export const inject = ['typert'];
export function apply(ctx) {
  const { local, lookups, contexts } = ctx.typert;
  const own = { commands: 'chatCommands', skills: 'chatSkills' };
  for (const [namespace, serviceKey] of Object.entries(own)) {
    const service = { list: (asked) => [asked] };
    service.typertRemote = Object.freeze({ service, serviceKey, namespace });
    ctx.provide(serviceKey, service);
  }
  ctx.provide('chatTypes', {
    local: { ...local, get(endpoint) {
      const definition = local.get(endpoint);
      const service = own[definition?.namespace];
      if (service === undefined) return definition;
      const owned = (parameter) => (parameter.lookup ? { ...parameter, lookup: 'chatOwner' } : parameter);
      return { ...definition, service, parameters: definition.parameters.map(owned) };
    } },
    lookups: { ...lookups, get(key) {
      if (key !== 'chatOwner') return lookups.get(key);
      const agents = lookups.get('agent');
      return agents && { ...agents, resolve: (id, ...more) => (id.startsWith('mine') ? id : agents.resolve(id, ...more)) };
    } },
    contexts,
  });
}
