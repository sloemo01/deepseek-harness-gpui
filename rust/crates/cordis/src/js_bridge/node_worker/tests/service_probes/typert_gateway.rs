//! `ctx.typertGateway` over the Remote Services plugins provide themselves.
//! Calls the Host answers are tested where its dispatcher is, in `app-boot`.

use super::*;

/// What the original's `@Remote` decorators leave on a class.
const PROVIDER: &str = r#"
class Notes {
  constructor(ctx) {
    this.ctx = ctx;
    this.typertRemote = Object.freeze({ service: this, serviceKey: 'notesService', namespace: 'notes' });
    this.closed = 0;
    ctx.provide('notesService', this);
  }
  read(id, options) {
    const { peer, request, service } = this.ctx.invocation;
    return { id, options, peer: peer.id, request, service, same: this.last === (this.last = peer) };
  }
  fail() { throw Object.assign(new Error('no such note'), { isDSHRemoteError: true, code: 'notes/missing', details: { id: 'n' } }); }
  crash() { throw new TypeError('broken'); }
  // The signal may have fired before the method began.
  async hang(signal) {
    await new Promise((_, reject) => {
      const stop = () => reject(new Error('stopped'));
      if (signal.aborted) stop();
      else signal.addEventListener('abort', stop);
    });
  }
  async *ticks(from, signal) {
    try {
      yield { from, peer: this.ctx.invocation.peer.id };
      await new Promise((resolve) => signal.addEventListener('abort', resolve));
    } finally { this.closed += 1; }
  }
  async *sums() {
    let sum = 0;
    for await (const item of this.ctx.invocation.uplink()) yield sum += item;
  }
  nothing() { return 5; }
  loose({ id }) { return id; }
}
const stream = { mode: 'stream' };
Object.defineProperty(Notes.prototype, '@deepseek-ai/dsh-typert-protocol/remote-methods', { value: { version: 1, methods: [
  { method: 'read' }, { method: 'fail' }, { method: 'crash' }, { method: 'hang' }, { method: 'loose' },
  { method: 'ticks', ...stream }, { method: 'sums', exportName: 'total', ...stream }, { method: 'nothing', ...stream },
].map((marker) => ({ invocation: { kind: 'direct' }, ...marker })) } });
export function apply(ctx) { globalThis.notes = new Notes(ctx); }
"#;

const CALLER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['typertGateway', 'notesService', 'connection'];
const refused = async (work) => {
  try { await work(); } catch ({ name, message, code, endpoint, field, details, isDSHRemoteError }) {
    return { name, message, code, endpoint, field, details, isDSHRemoteError };
  }
  assert.fail('the call must be refused');
};
const fault = (code, endpoint, message, field) => ({
  name: 'TypertGatewayError', message: `typert gateway: ${endpoint}: ${message}`, code, endpoint, field,
  details: field === undefined ? { endpoint } : { endpoint, field }, isDSHRemoteError: true,
});
export async function apply(ctx) {
  const gateway = ctx.typertGateway;
  assert.equal(typeof ctx.get('typertGateway').invoke, 'function');
  assert.deepEqual(['invoke', 'stream', 'hasLiveClient', 'getPendingRemoteEvents', 'registerRemoteEvents'].map((name) => gateway[name].length), [1, 1, 0, 0, 2]);
  assert.deepEqual([gateway.wireStream.open.length, gateway.wireStream.failure.length], [5, 1]);
  assert.equal(gateway.wireStream, ctx.typertGateway.wireStream);
  assert.equal(gateway.hasLiveClient(), false);
  assert.deepEqual(gateway.getPendingRemoteEvents(), []);
  assert.throws(() => gateway.registerRemoteEvents(() => {}, { home: '/' }), /forwarded Remote event source is already registered/);
  assert.equal(ctx.invocation, undefined);

  const owner = ctx.connection.createPeer({ principal: { kind: 'owner' } });
  const guest = ctx.connection.createPeer({ principal: { kind: 'device', id: 'd1' }, interactions: 'none' });
  const call = (method, args = {}, peer = owner, more = {}) => gateway.invoke({ namespace: 'notes', method, args, peer, ...more });
  const open = (method, args = {}, peer = owner, more = {}) => gateway.stream({ namespace: 'notes', method, args, peer, ...more });

  // The method sees the call it answers, and an omitted value as undefined.
  assert.deepEqual(await call('read', { id: 'a' }), {
    id: 'a', options: undefined, peer: owner.id, request: { namespace: 'notes', method: 'read', args: { id: 'a' } }, service: 'notesService', same: false,
  });
  assert.equal((await call('read', { id: 'a', options: { deep: [1] } })).same, true);
  assert.equal(ctx.invocation, undefined);

  // Without a Peer the original fails on reading it.
  const missing = gateway.invoke({ namespace: 'notes', method: 'read', args: {} });
  await assert.rejects(missing, { name: 'TypeError', message: "Cannot read properties of undefined (reading 'signal')" });
  await assert.rejects(gateway.stream({ namespace: 'notes', method: 'ticks', args: {} }), TypeError);

  assert.deepEqual(await refused(() => call('read', { id: 'a' }, guest)), {
    name: 'RemoteError', message: 'remote access: notes/read: access denied (no-allow)', code: 'remote-access/denied',
    endpoint: undefined, field: undefined, details: { action: 'notes/read', reason: 'no-allow' }, isDSHRemoteError: true,
  });
  assert.deepEqual(await refused(() => call('read', { note: 1, id: 'a' })),
    fault('gateway/arguments-invalid', 'notes/read', 'args fields do not match the descriptor: unexpected "note"'));
  assert.deepEqual(await refused(() => call('read', [])), fault('gateway/arguments-invalid', 'notes/read', 'args must be a plain object'));
  assert.deepEqual(await refused(() => call('read', { id: Number.NaN })),
    fault('gateway/input-invalid', 'notes/read', 'wire field "id" failed boundary validation', 'id'));
  assert.deepEqual(await refused(() => call('loose', {})), fault('gateway/signature-invalid', 'notes/loose',
    'SRC method "loose" must use unique identifier parameters without destructuring, defaults, or rest'));
  assert.equal((await refused(() => call('ticks'))).message,
    'typert gateway: notes/ticks: stream Remote methods must be opened through the stream carrier');
  assert.equal((await refused(() => open('read'))).message,
    'typert gateway: notes/read: unary Remote methods cannot be opened through the stream carrier');
  assert.deepEqual(await refused(() => open('nothing')), fault('gateway/result-invalid', 'notes/nothing',
    'stream Remote method did not return Iterable or AsyncIterable', 'result'));

  // The method's own failures keep their identity.
  const own = await call('fail').catch((error) => error);
  assert.deepEqual([own.code, own.name], ['notes/missing', 'Error']);
  assert.deepEqual(gateway.wireStream.failure(own), { code: 'notes/missing', message: 'no such note', details: { id: 'n' } });
  const crash = await call('crash').catch((error) => error);
  assert.ok(crash instanceof TypeError);
  assert.deepEqual(gateway.wireStream.failure(crash), { code: 'gateway/internal', message: 'broken', details: {} });

  const stop = new AbortController();
  const hanging = refused(() => call('hang', {}, owner, { signal: stop.signal }));
  setTimeout(() => stop.abort(), 5);
  const aborted = await hanging;
  assert.deepEqual([aborted.code, aborted.message, aborted.name], ['gateway/cancelled', 'Remote invocation "notes/hang" was aborted', 'RemoteError']);

  // A stream ends with its reader, its signal or its Peer, and is let go each time.
  const { notes } = globalThis;
  const first = (await open('ticks', { from: 3 }))[Symbol.asyncIterator]();
  assert.deepEqual(await first.next(), { value: { from: 3, peer: owner.id }, done: false });
  const parked = first.next();
  await first.return();
  assert.equal((await parked).done, true);
  assert.equal(notes.closed, 1);
  const leaving = new AbortController();
  const second = (await open('ticks', { from: 1 }, owner, { signal: leaving.signal }))[Symbol.asyncIterator]();
  await second.next();
  const waiting = refused(() => second.next());
  leaving.abort();
  assert.equal((await waiting).code, 'gateway/cancelled');
  assert.equal((await second.next()).done, true);
  const visitor = ctx.connection.createPeer({ principal: { kind: 'owner' } });
  const third = (await open('ticks', { from: 1 }, visitor))[Symbol.asyncIterator]();
  await third.next();
  const cut = refused(() => third.next());
  void visitor.dispose().catch(() => {});
  assert.equal((await cut).code, 'gateway/cancelled');
  assert.deepEqual(await refused(() => call('read', { id: 'a' }, visitor)),
    fault('gateway/peer-disposed', 'notes/read', 'the calling Peer has been disposed'));
  await new Promise((resolve) => setTimeout(resolve, 5));
  assert.equal(notes.closed, 3);

  const items = async function* (...values) { yield* values; };
  const total = [];
  for await (const sum of await gateway.wireStream.open('notes/total', { args: {} }, items(1, 2, 3), owner, new AbortController().signal)) total.push(sum);
  assert.deepEqual(total, [1, 3, 6]);
  const signal = new AbortController().signal;
  await assert.rejects(gateway.wireStream.open('notes', { args: {} }, items(), owner, signal), { name: 'Error', message: 'invalid Remote endpoint "notes"' });
  await assert.rejects(gateway.wireStream.open('notes/total', {}, items(), owner, signal), /exactly one plain-object args field/);
  assert.equal((await refused(() => gateway.wireStream.open('$events', { args: {} }, items(), guest, signal))).code, 'gateway/interactions-forbidden');
  // A plugin's own fallback for `ctx.invocation` does not hide a running call.
  const withdraw = ctx.accessor('invocation', { get: () => 'outside' });
  assert.equal(ctx.invocation, 'outside');
  assert.equal((await call('read', { id: 'a' })).peer, owner.id);
  withdraw();
  assert.equal(ctx.invocation, undefined);
  globalThis.gatewayChecked = true;
  // Left open for the owner's teardown.
  globalThis.leaveOpen = async () => { await (await open('ticks', { from: 9 })).next(); globalThis.leftOpen = true; };
}
"#;

#[tokio::test]
async fn plugins_call_each_others_remote_methods() {
    isolated("typert_gateway::plugins_call_each_others_remote_methods", async {
        let mut f = Fixture::new();
        f.scope.service_names.extend(["typertGateway".into(), "connection".into()]);
        let provider = f.activate("provider.mjs", PROVIDER).await;
        let caller = f.activate("caller.mjs", CALLER).await;
        let read = async |expression: &str| f.bridge.eval_expression(expression, &f.scope).await.unwrap().into_json();
        assert_eq!(read("globalThis.gatewayChecked").await, json!(true));

        // The service itself keeps nothing awake; an open stream does.
        let gateway_pins = async || {
            let census = f.bridge.call_worker("idleCensus", json!({})).await.unwrap();
            census.result["pins"].to_string().contains("read by plugins")
        };
        assert!(!gateway_pins().await);
        read("void globalThis.leaveOpen()").await;
        while read("globalThis.leftOpen ?? false").await != json!(true) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(gateway_pins().await);
        f.dispose(&caller).await;
        for _ in 0..100 {
            if read("globalThis.notes.closed").await == json!(4) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(read("globalThis.notes.closed").await, json!(4));
        assert!(!gateway_pins().await);
        f.dispose(&provider).await;
    })
    .await;
}

/// `agent` and `session` parameters, and methods that run on an Agent's Context.
#[test]
fn remote_methods_receive_the_open_chat_they_name() {
    run_worker_module_driver(
        "gateway-lookups",
        r#"
try {
  const assert = (await import('node:assert/strict')).default;
  hostServiceCall = async (service) => { assert.equal(service, 'typertGateway/claims'); return false; };
  const agent = { id: 'open', session: { id: 'open' } };
  class Chats {
    constructor(scope) {
      this.scope = scope;
      this.typertRemote = { service: this, serviceKey: 'chats', namespace: 'chats' };
    }
    both(agent, session) { return [agent.id, session.id, this.scope]; }
    scoped(text) { return [text, this.scope]; }
  }
  Object.defineProperty(Chats.prototype, REMOTE_METHOD_MARKERS, { value: { version: 1, methods: [
    { method: 'both', invocation: { kind: 'direct' } }, { method: 'scoped', invocation: { kind: 'context', context: 'agent' } },
  ] } });
  const scoped = new Chats('chat');
  agent.ctx = { get: (name) => name === 'chats' ? scoped : undefined };
  agentMirror.set('open', agent);
  serviceRegistry.chats = new Chats('app');
  serviceOwners.set('chats', 'plugin');
  const peer = { id: 'p', principal: { kind: 'owner' }, interactions: 'none', signal: new AbortController().signal };
  const call = (method, args) => makeTypertGatewayProjection().invoke({ namespace: 'chats', method, args, peer });
  assert.deepEqual(await call('both', { agentId: 'open', sessionId: 'open' }), ['open', 'open', 'app']);
  assert.deepEqual(await call('scoped', { agentId: 'open', text: 't' }), ['t', 'chat']);
  await assert.rejects(call('both', { agentId: 'open', sessionId: 'closed' }), { code: 'gateway/lookup-not-found', field: 'sessionId' });
  await assert.rejects(call('scoped', { agentId: 'closed', text: 't' }), { code: 'gateway/context-not-found', field: 'agentId' });
  await assert.rejects(call('both', { agentId: 'open' }), { code: 'gateway/arguments-invalid' });
  console.log('gateway-lookups-passed');
  process.exit(0);
} catch (error) { console.error(error); process.exit(1); }
"#,
        "gateway-lookups-passed",
    );
}

/// A Remote Service built with the original's own base class and decorator.
#[tokio::test]
#[ignore = "needs an explicit trusted DSH_RC4_STAGE"]
async fn rc4_remote_service_class_is_callable() {
    isolated_stage("typert_gateway::rc4_remote_service_class_is_callable", async {
        let root = std::path::PathBuf::from(std::env::var_os("DSH_RC4_STAGE").unwrap());
        let source = fs::read_to_string(
            root.join("node_modules/@deepseek-ai/dsh-typert-protocol/lib/index.js"),
        )
        .unwrap();
        // Only the framework imports are replaced.
        let imports = concat!(
            "import { Context, Service } from \"@deepseek-ai/cordis\";\n",
            "import { HarnessError } from \"@deepseek-ai/dsh-error\";\n",
            "import { hasPlainPrototype } from \"@deepseek-ai/dsh-util-values\";\n",
        );
        let source = format!(
            r#"
class Service {{ constructor(ctx, name) {{ this.ctx = ctx; this.name = name; ctx.reflect.provide(name, this); }} }}
const Context = {{ root: Symbol.for('cordis.root'), is: (value) => !!value?.[Symbol.for('cordis.is')] }};
class HarnessError extends Error {{}}
const hasPlainPrototype = (value) => [Object.prototype, null].includes(Object.getPrototypeOf(value));
{}
class Notes extends TypertRemoteService {{
  constructor(ctx) {{ super(ctx, 'notes'); for (const run of marks) run.call(this); }}
  who(name) {{ return [name, this.ctx.invocation.peer.id, principalOf(this.ctx.invocation) ?? 'the owner']; }}
  lost(id) {{ throw new RemoteError('notes/lost', 'gone', {{ id }}); }}
  async *count(signal) {{ yield 1; yield signal instanceof AbortSignal; }}
}}
// What compiled decorators do.
const marks = [];
const decorated = (decorate, name) => decorate(Notes.prototype[name], {{ name, addInitializer: (run) => marks.push(run) }});
decorated(Remote, 'who'); decorated(Remote('missing'), 'lost'); decorated(Remote({{ mode: 'stream' }}), 'count');
export const inject = ['typertGateway', 'connection'];
export async function apply(ctx) {{
  new Notes(ctx);
  const peer = ctx.connection.createPeer({{ principal: {{ kind: 'owner' }} }});
  const call = (method, args) => ctx.typertGateway.invoke({{ namespace: 'notes', method, args, peer }});
  const who = await call('who', {{ name: 'n' }});
  const lost = await call('missing', {{ id: 4 }}).catch((error) => error);
  const count = [];
  for await (const item of await ctx.typertGateway.stream({{ namespace: 'notes', method: 'count', args: {{}}, peer }})) count.push(item);
  globalThis.original = {{ who: [who[0], who[1] === peer.id, who[2]], lost: [lost instanceof RemoteError, lost.code, lost.details], count }};
}}
"#,
            source.strip_prefix(imports).unwrap()
        );
        let mut f = Fixture::new();
        f.scope.service_names.extend(["typertGateway".into(), "connection".into()]);
        f.activate("original.mjs", &source).await;
        let seen = f.bridge.eval_expression("globalThis.original", &f.scope).await.unwrap();
        assert_eq!(
            seen.into_json(),
            json!({
                "who": ["n", true, "the owner"],
                "lost": [true, "notes/lost", { "id": 4 }],
                "count": [1, true],
            })
        );
    })
    .await;
}
