// What the app's packages declare for the page, with codecs as generated ones behave.
const any = { mode: 'strict', typeSymbol: 'demo#Any', create: () => ({ parse: (value) => value }) };
const json = (name, more) => ({ name, wire: name, source: 'json', codec: any, ...more });
const invocation = (service, namespace, method, parameters, more) => ({
  id: `@deepseek-ai/api#${namespace}/${method}`, service, namespace, method,
  invocation: { kind: 'direct' }, parameters, result: any, ...more,
});
const session = (...parts) => invocation('sessionController', 'session', ...parts);
const sessionId = { mode: 'strict', typeSymbol: '@deepseek-ai/dsh-session/types#SessionId', create: any.create };
const agent = { name: 'agent', wire: 'agentId', source: 'lookup', lookup: 'agent', codec: sessionId };
const signal = { cancellation: { parameter: 'signal' } };

export const TYPERT = {
  package: '@deepseek-ai/api', face: 'host', schemas: [], model: { services: [], events: [], objects: [] },
  invocations: [
    session('list', [json('_request')], signal),
    session('rename', [json('request')]),
    session('missing', [json('request')]),
    session('control', [], { mode: 'stream', ...signal }),
    invocation('workspaceController', 'workspace', 'rename', [json('request')]),
    invocation('commands', 'commands', 'list', [agent]),
    invocation('goals', 'goals', 'get', [agent]),
    invocation('skillLibrary', 'skills', 'list', [json('request')]),
  ],
};
export const inject = ['typert'];
export function apply(ctx) { ctx.typert.register(TYPERT); }
