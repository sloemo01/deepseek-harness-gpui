use super::*;

/// A plugin that ends answers the calls it still had open. The host renders
/// those answers when the plugin's tools are gone already.
#[test]
fn an_answer_given_while_a_plugin_ends_is_rendered() {
    run_worker_module_driver(
        "last-answers",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const tools = makeToolsProjection();
  serviceRegistry.tools = tools;
  let answer;
  const add = (name) => {
    const dispose = tools.register({
      name, description: name, parameters: {},
      output: { schema: {}, render: (_args, value) => [{ type: 'text', text: `rendered ${value}` }] },
      execute: () => new Promise((resolve) => { answer = resolve; }),
    });
    return [[...toolCallbacks.keys()].at(-1), dispose];
  };
  const render = (callbackId) => handleInvoke({ callbackId, kind: 'render', args: {}, value: 'late' });

  const [asked, end] = add('ask');
  const open = handleInvoke({ callbackId: asked, invocationId: 'one', args: {} });
  await new Promise((resolve) => setTimeout(resolve, 0));
  end();
  answer('late');
  assert.equal((await open).value, 'late');
  assert.deepEqual((await render(asked)).content, [{ type: 'text', text: 'rendered late' }]);
  await assert.rejects(handleInvoke({ callbackId: asked, invocationId: 'two', args: {} }), /unknown tool callback/);

  const [unused, remove] = add('unused');
  remove();
  await assert.rejects(render(unused), /unknown tool callback/);
  console.log('last-answers-ok'); process.exit(0);
} catch (error) { console.error(error?.stack ?? error); process.exit(1); }
"#,
        "last-answers-ok",
    );
}

/// The first message of a chat can arrive before the roster that names the chat.
#[test]
fn a_plugin_hears_the_first_message_of_a_chat_it_does_not_know_yet() {
    run_worker_module_driver(
        "first-message",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const asked = [];
  hostServiceCallSync = (service, params) => {
    asked.push([service, params.agentId]);
    return service === 'agents/facts' && params.agentId === 'new' ? { id: 'new' } : null;
  };
  const heard = [];
  workerEvents.on('agent/inbox/inserted', ({ agent, message }) => { heard.push([agent.id, message.id, agent.inbox.nextTurn.length]); });
  const entered = (agentId) => applyAgentInbox({ agentId, nextStep: [], nextTurn: [{ id: 'm1' }], inserted: { id: 'm1' } });
  entered('new');
  entered('gone');
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.deepEqual(heard, [['new', 'm1', 1]]);
  assert.equal(agentMirror.has('gone'), false, 'a chat that is not live is not made up');
  assert.equal(inboxMirror.has('gone'), false, 'the unowned queue must not keep the inserted message');
  assert.deepEqual(asked.filter(([service]) => service === 'agents/facts').map(([, id]) => id), ['new', 'gone']);
  console.log('first-message-ok'); process.exit(0);
} catch (error) { console.error(error?.stack ?? error); process.exit(1); }
"#,
        "first-message-ok",
    );
}

#[test]
fn closing_a_chat_releases_pending_retry_state_and_drops_late_callbacks() {
    run_worker_module_driver(
        "closed-retry",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const id = 'same-chat';
  const make = (scopeKey) => {
    applyAgentFacts({ id, scopeKey });
    return mirrorAgent(id);
  };
  const signal = new AbortController().signal;
  const start = () => finishRequest({ agentId: id }, null, signal);
  let calls = 0;
  const retry = { kind: 'retry', beforeResend: () => { calls += 1; } };
  const remove = registerEventListener('agent/request-finish', () => retry);
  const first = make('one');
  assert.deepEqual(await start(), { kind: 'retry', beforeResend: true });
  modelRequestControllers.set(id, new AbortController());
  dropMirroredAgent(id, first);
  assert.equal(modelRequestControllers.has(id), false);
  make('two');
  await runBeforeResend({ agentId: id, run: true });
  assert.equal(calls, 0, 'a reopened chat must not run the earlier agent’s callback');
  remove();

  let resolve, entered;
  const wait = new Promise((ready) => { entered = ready; });
  const stop = registerEventListener('agent/request-finish', () => new Promise((done) => { resolve = done; entered(); }));
  const second = agentMirror.get(id);
  const stale = start();
  await wait;
  dropMirroredAgent(id, second);
  make('three');
  resolve(retry);
  assert.equal(await stale, null, 'a finishing hook must not make another retry after close');
  await runBeforeResend({ agentId: id, run: true });
  assert.equal(calls, 0);
  stop();
  console.log('closed-retry-ok'); process.exit(0);
} catch (error) { console.error(error?.stack ?? error); process.exit(1); }
"#,
        "closed-retry-ok",
    );
}

/// After a worker restart a reader of `computerUse` can start before its provider.
#[test]
fn a_provider_takes_the_place_of_the_stand_in_a_reader_got_first() {
    run_worker_module_driver(
        "late-provider",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  installBridgeProjections({ services: {}, serviceNames: ['computerUse', 'pluginManager'] });
  assert.equal(serviceOwners.get('computerUse'), 'bridge-projection');
  const registry = { providerName: undefined };
  const withdraw = publishScopedService({}, 'computerUse', registry, 'provider');
  assert.equal(serviceRegistry.computerUse, registry);
  assert.throws(() => publishScopedService({}, 'computerUse', {}, 'second'), /"computerUse" has been registered/);
  assert.throws(() => publishScopedService({}, 'pluginManager', {}, 'provider'), /"pluginManager" has been registered/);
  assert.equal(withdraw(), true);
  assert.equal(serviceRegistry.computerUse, undefined);
  console.log('late-provider-ok'); process.exit(0);
} catch (error) { console.error(error?.stack ?? error); process.exit(1); }
"#,
        "late-provider-ok",
    );
}

/// DSH's own provider runs in the Host, the original's registry in the worker.
#[test]
fn the_registry_names_the_provider_of_the_host() {
    run_worker_module_driver(
        "host-provider",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  let host = 'dsh-cua';
  hostServiceCallSync = (service) => {
    assert.equal(service, 'computerUse/providerName');
    if (host === undefined) throw new Error('unknown host service');
    return host;
  };
  class Registry {
    registration;
    get providerName() { return this.registration; }
    register(name) {
      if (this.registration !== undefined) throw new Error('taken');
      this.registration = name;
      return () => { this.registration = undefined; };
    }
  }
  const registry = new Registry();
  publishScopedService({}, 'computerUse', registry, 'provider');
  assert.equal(registry.providerName, 'dsh-cua');
  assert.throws(() => registry.register('mine'), /"dsh-cua" is already registered/);
  for (const none of [null, undefined]) {
    host = none;
    assert.equal(registry.providerName, undefined);
    const release = registry.register('mine');
    assert.equal(registry.providerName, 'mine');
    assert.throws(() => registry.register('second'), /taken/);
    release();
  }
  console.log('host-provider-ok'); process.exit(0);
} catch (error) { console.error(error?.stack ?? error); process.exit(1); }
"#,
        "host-provider-ok",
    );
}

/// The Host's route answers what the original's module table answers itself.
#[test]
fn a_bundle_request_goes_to_the_route_of_the_host() {
    run_worker_module_driver(
        "fetch-bundle",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const { createServer } = await import('node:http');
  const seen = [];
  const server = createServer((request, response) => {
    seen.push([request.method, request.url, request.headers['if-none-match']]);
    response.writeHead(200, { etag: '"a"' }).end('body');
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  installBridgeProjections({ services: { webStartup: { port: server.address().port } }, serviceNames: ['clientModules'] });
  const { clientModules } = serviceRegistry;
  const ask = (url, headers = {}) => clientModules.fetchBundle(new Request(`http://plugin.invalid${url}`, { headers }));
  const answer = await ask('/plugins/one/client.js?rev=1', { 'if-none-match': '"old"' });
  assert.equal(await answer.text(), 'body');
  assert.equal(answer.headers.get('etag'), '"a"');
  assert.deepEqual(seen, [['GET', '/plugins/one/client.js?rev=1', '"old"']]);
  // Nothing else of the Host is reachable this way.
  for (const other of ['/api/remote', '/pluginsx/a', '/plugins/../api/remote']) assert.equal((await ask(other)).status, 404);
  assert.equal(seen.length, 1);
  console.log('fetch-bundle-ok'); process.exit(0);
} catch (error) { console.error(error?.stack ?? error); process.exit(1); }
"#,
        "fetch-bundle-ok",
    );
}
