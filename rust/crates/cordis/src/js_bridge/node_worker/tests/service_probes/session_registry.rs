//! Real worker Sessions over the production in-memory SessionData path. Only
//! the data lease and already-checked log boundary are supplied by the fixture.
use super::*;

#[derive(Default)]
struct RegistryHost(std::sync::Mutex<Vec<String>>, std::sync::Mutex<Vec<String>>);

impl RegistryHost {
    /// The chats plugins asked the Host to close.
    fn detached(&self) -> Vec<String> {
        self.1.lock().unwrap().clone()
    }
}

#[async_trait]
impl JsHostServiceHandler for RegistryHost {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        match service {
            "sessionData/assertLive" => Ok(Some(json!(params["generation"] == "1"))),
            "sessionData/checkLog" if params["mode"] == "create" => Ok(Some(json!({
                "header": params["header"], "events": params["events"],
                "inheritedEventCount": params["inheritedEventCount"]
            }))),
            "chats/detach" => {
                self.1.lock().unwrap().push(params["id"].as_str().unwrap().into());
                Ok(Some(Value::Null))
            }
            _ if service.starts_with("session") => {
                self.0.lock().unwrap().push(service.into());
                Err(format!("unexpected native session operation: {service}"))
            }
            _ => Ok(None),
        }
    }
}

fn registry() -> (Fixture, Arc<RegistryHost>) {
    let mut f = Fixture::new();
    let host = Arc::new(RegistryHost::default());
    f.bridge.add_host_service_handler(host.clone());
    f.scope = f.scope.clone().with_service("sessionData", json!({"generation":"1"}));
    f.scope.service_names.extend(["sessions".into(), "agents".into()]);
    (f, host)
}

async fn plugin(f: &Fixture, file: &str, body: &str) -> String {
    let source = format!(r#"
import assert from 'node:assert/strict';
export const inject = ['sessions', 'sessionData', 'agents'];
export async function apply(ctx) {{
  const store = ctx.sessions;
  const data = (id, seed = [], cut) => ctx.sessionData.create(id, {{isSeeded:cut !== undefined}},
    {{seed, inheritedEventCount:cut ?? 0}});
  const prepare = async id => store.prepare(await data(id), {{mode:'create'}});
  {body}
  globalThis.registryChecked = {file:?};
}}
"#);
    let owner = f.activate(file, &source).await;
    assert_eq!(
        f.bridge.eval_expression("globalThis.registryChecked", &f.scope).await.unwrap(),
        EvalValue::Value(json!(file)),
    );
    owner
}

async fn finish(f: &Fixture, host: &RegistryHost) {
    f.bridge.shutdown().await.unwrap();
    assert_eq!(*host.0.lock().unwrap(), Vec::<String>::new());
}

#[tokio::test]
async fn preparation_marks_only_the_owned_boundary() {
    isolated("session_registry::preparation_marks_only_the_owned_boundary", async {
        let (f, host) = registry();
        let owner = plugin(&f, "markers.mjs", r#"
  const turn = {type:'turn/start', data:{turn:1}};
  const end = {type:'session/end-seed', data:{}};
  const inherited = {type:'session/end-seed', data:{inherited:true}};
  // Mode, input, inherited cut (undefined = not seeded), expected new marker.
  const cases = [
    ['create', [], undefined, null],
    ['create', [turn], undefined, end],
    ['create', [end], undefined, null],
    ['create', [], 0, inherited],
    ['create', [turn], 1, inherited],
    ['create', [inherited], 1, inherited],
    ['create', [end], 1, inherited],
    ['create', [turn, inherited], 1, null],
    ['create', [turn, inherited, turn], 1, null],
    ['restore', [], undefined, end],
    ['restore', [turn], undefined, end],
    ['restore', [end], undefined, null],
    ['restore', [], 0, end],
    ['restore', [turn, inherited], 1, null],
    ['restore', [turn, inherited, turn], 1, end],
  ];
  const observed = [];
  for (const name of ['created', 'event', 'disposed']) ctx.on('session/' + name, () => observed.push(name));
  for (const [i, [mode, input, cut, marker]] of cases.entries()) {
    const seed = input.map((row, seq) => ({...row, seq, time:1}));
    const writer = await data('case-' + i, seed, cut);
    const before = writer.snapshotEvents();
    const session = store.prepare(writer, {mode});
    assert.equal(session.header, writer.header);
    assert.equal(session.id, writer.header.id);
    assert.equal(session.readonlyView(), writer.readonlyView());
    assert.equal(session.firstLiveSeq, seed.length);
    assert.equal(session.firstLifecycleSeq, mode === 'create' ? cut ?? seed.length : seed.length);
    assert.equal(session.inheritedEventCount, cut ?? 0);
    assert.equal(session.seq, seed.length + Number(marker !== null), session.id);
    assert.deepEqual(before, seed);
    assert.deepEqual(session.snapshotEvents(0, seed.length), seed);
    if (marker) {
      const {time, ...row} = session.eventAt(seed.length);
      assert.ok(Number.isSafeInteger(time));
      assert.deepEqual(row, {...marker, seq:seed.length});
    }
    assert.deepEqual(session.ownEvents(), await writer.readEvents(cut ?? 0));
    assert.equal(session.isOwnSeq((cut ?? 0) - 1), false);
    assert.equal(session.isOwnSeq(cut ?? 0), session.seq > (cut ?? 0));
    assert.equal(session.isOwnSeq(session.seq), false);
    assert.equal(store.get(session.id), undefined);
    await writer.close();
  }
  assert.deepEqual(store.list(), []);
  assert.deepEqual(observed, []);
"#).await;
        f.dispose(&owner).await;
        finish(&f, &host).await;
    }).await;
}

#[tokio::test]
async fn publication_is_exact_deferred_and_failure_aware() {
    isolated("session_registry::publication_is_exact_deferred_and_failure_aware", async {
        let (f, host) = registry();
        let listener = plugin(&f, "observers.mjs", r#"
  const p = globalThis.lifecycle = {edges:[], veto:new Error('creation veto')};
  ctx.on('session/created', s => {
    p.edges.push(['created', s, store.get(s.id)]);
    if (s.id === 'veto') throw p.veto;
    if (s.id === 'early') p.detach();
    if (s.id === 'normal') {
      assert.throws(() => store.announce(s), /already announced/);
      assert.throws(() => s.append('turn/start', {turn:1}), /before session\/created/);
      return Promise.reject(new Error('too late to veto'));
    }
  });
  ctx.on('session/created', s => p.edges.push(['ready', s, store.get(s.id)]));
  ctx.on('session/event', () => { throw new Error('observer failure'); });
  ctx.on('session/event', (s, e) => {
    if (e.type === 'step/start') p.detach();
    let failure;
    try { s.append('turn/start', {turn:2}); } catch (err) { failure = err.message; }
    p.edges.push([e.type, s, store.get(s.id), s.seq, s.currentBatchPublication === e, failure]);
  });
  ctx.on('session/disposed', () => { throw new Error('disposal observer failure'); });
  ctx.on('session/disposed', s => p.edges.push(['disposed', s, store.get(s.id)]));
"#).await;
        let caller = plugin(&f, "publish.mjs", r#"
  const p = globalThis.lifecycle;
  const record = (s, type, value) => globalThis[Symbol.for('dsh.bridge.appendPluginRecord')]({}, s, type, value);
  const s = await prepare('normal'), other = await prepare('normal');
  const append = () => s.append('turn/start', {turn:1});
  assert.throws(append, /outside a SessionStore/);
  assert.throws(() => store.announce(s), /not live/);
  await assert.rejects(store.flush(s), /not live/);
  const stale = store.enter(other);
  stale(); stale();
  assert.deepEqual(p.edges, []);
  const detach = p.detach = store.enter(s);
  assert.equal(store.get(s.id), s);
  assert.deepEqual(store.list(), [s]);
  assert.throws(() => store.enter(other), /already exists/);
  const same = await data(s.id);
  assert.throws(() => store.prepare(same, {mode:'restore'}), /already exists/);
  assert.equal(same.seq, 0);
  assert.throws(() => store.announce(other), /not live/);
  await assert.rejects(store.flush(other), /not live/);
  assert.throws(append, /before session\/created/);
  assert.throws(() => record(s, 'plugin:fixture/event', {}), /before session\/created/);
  assert.equal(s.seq, 0);
  store.announce(s);
  assert.throws(() => store.announce(s), /already announced/);
  stale();
  assert.equal(store.get(s.id), s);
  assert.equal(await store.flush(s), false);
  const flushed = [], reason = new Error('flush failed');
  ctx.on('session/flush', async session => { await Promise.resolve(); flushed.push(session); });
  assert.equal(await store.flush(s), true);
  assert.equal(flushed.pop(), s);
  ctx.on('session/flush', session => { flushed.push(session); throw reason; });
  await assert.rejects(store.flush(s), err => err === reason);
  assert.deepEqual(flushed, [s, s]);
  assert.throws(() => s.append('turn/start', {turn:NaN}), /non-JSON/);
  const first = append();
  assert.equal(first.seq, 0);
  assert.equal(s.eventAt(0), first);
  assert.ok(Object.isFrozen(first.data));
  assert.throws(() => record(s, 'plugin:Bad', {}), /plugin record type/);
  const payload = {n:1};
  assert.equal(record(s, 'plugin:fixture/event', payload), 1);
  payload.n++;
  assert.equal(s.eventAt(1).data.n, 1);
  assert.equal(s.eventAt(1).ignorable, true);
  const snapshot = s.snapshotEvents();
  const batch = s.append([['step/start',{turn:1,step:1}], ['step/end',{turn:1,step:1}]]);
  assert.deepEqual(batch.map(e => e.seq), [2,3]);
  assert.equal(snapshot.length, 2);
  assert.equal(s.currentBatchPublication, undefined);
  assert.deepEqual(p.edges.map(e => e[0]), ['created','ready','turn/start','plugin:fixture/event','step/start','step/end','disposed']);
  for (const [, session, live] of p.edges.slice(0,-1)) {
    assert.equal(session, s); assert.equal(live, s);
  }
  assert.deepEqual(p.edges.slice(2,6).map(e => e.slice(3,5)), [[1,false],[2,false],[4,true],[4,true]]);
  for (const e of p.edges.slice(2,6)) assert.match(e[5], /reenter/);
  assert.deepEqual(p.edges.at(-1), ['disposed',s,undefined]);
  assert.throws(append, /outside a SessionStore/);
  assert.equal(store.get(s.id), undefined);
  const release = store.enter(other);
  detach();
  assert.equal(store.get(s.id), other);
  await assert.rejects(store.flush(s), /not live/);
  release();
  p.edges.length = 0;
  const veto = await prepare('veto');
  const rollback = store.enter(veto);
  assert.throws(() => store.announce(veto), err => err === p.veto);
  assert.throws(() => store.announce(veto), /already announced/);
  assert.throws(() => veto.append('turn/start', {turn:1}), /before session\/created/);
  assert.equal(store.get('veto'), veto);
  rollback(); rollback();
  assert.deepEqual(p.edges, [['created',veto,veto],['disposed',veto,undefined]]);
  p.edges.length = 0;
  const early = await prepare('early');
  p.detach = store.enter(early);
  store.announce(early);
  assert.deepEqual(p.edges, [['created',early,early],['ready',early,early],['disposed',early,undefined]]);
"#).await;
        f.dispose(&caller).await;
        f.dispose(&listener).await;
        finish(&f, &host).await;
    }).await;
}

#[tokio::test]
async fn replay_borrows_exact_projection_until_disposal() {
    isolated("session_registry::replay_borrows_exact_projection_until_disposal", async {
        let (f, host) = registry();
        let reader = plugin(&f, "reader.mjs", r#"
  const message = {id:'msg', role:'user', source:{kind:'user'}, content:[{type:'text', text:'original'}]};
  const seed = [
    {seq:0, time:1, type:'user/message', data:message, surfaceOp:'append'},
    {seq:1, time:2, type:'image/offload', data:{targets:[{seq:0}]}},
  ];
  const writer = await data('projected', seed);
  globalThis.replay = {writer, definitions:store.messageProjections, calls:[]};
  assert.throws(() => store.prepare(writer, {mode:'restore'}), /requires a message projection/);
  assert.deepEqual(writer.snapshotEvents(), seed);
  assert.equal(store.get('projected'), undefined);
"#).await;
        let provider = plugin(&f, "projector.mjs", r#"
  const p = globalThis.replay;
  p.definition = {
    type:'image/offload',
    project(event, context) {
      const {nodes, baseSeq, messages, events} = context;
      assert.equal(baseSeq, 0);
      assert.deepEqual(nodes, [0]);
      assert.equal(events[0].type, 'user/message');
      if (!event.data.targets.length) throw new Error('empty projection');
      const previous = messages.get(0) ?? events[0].data;
      const text = previous.content[0].text;
      p.calls.push([event.seq, text]);
      return new Map([[0, {...previous, content:[{type:'text', text:text + '!'}]}]]);
    },
  };
  p.withdraw = store.registerMessageProjection(p.definition);
  assert.equal(typeof p.withdraw, 'function');
  assert.throws(() => store.registerMessageProjection({...p.definition}), /already registered/);
"#).await;
        let consumer = plugin(&f, "consumer.mjs", r#"
  const p = globalThis.replay;
  assert.equal(p.definitions, store.messageProjections);
  assert.equal(p.definitions[0], p.definition);
  const s = p.session = store.prepare(p.writer, {mode:'restore'});
  assert.equal(s.seq, 3);
  assert.deepEqual(s.surface.nodes, [0]);
  assert.equal(s.deriveMessages()[0].content[0].text, 'original!');
  assert.equal(s.deriveEventMessage(s.eventAt(0)).id, 'msg');
  assert.equal(s.deriveEventMessage(s.eventAt(1)), null);
  p.detach = store.enter(s);
  store.announce(s);
  assert.throws(() => s.append([
    ['turn/start',{turn:1}], ['image/offload',{targets:[]}],
  ]), /empty projection/);
  assert.equal(s.seq, 3);
  assert.deepEqual(s.surface.nodes, [0]);
  s.append('image/offload', {targets:[{seq:0}]});
  assert.equal(s.deriveMessages()[0].content[0].text, 'original!!');
  assert.equal(s.eventAt(0).data.content[0].text, 'original');
  assert.deepEqual(p.calls, [[1,'original'],[3,'original!']]);
  const independent = p.independent = await prepare('independent');
  p.release = store.enter(independent);
  store.announce(independent);
  const original = s.eventAt(0).data;
  independent.append('user/message', original, {surfaceOp:'append'});
  const surfaceOp = {op:'replace', startSeq:0, endSeq:0};
  assert.throws(() => independent.append('user/message', original, {surfaceOp}), /sourceEventSeqs/);
  assert.deepEqual(independent.surface.nodes, [0]);
  assert.equal(independent.seq, 1);
  independent.append('user/message', {...original, id:'new'}, {surfaceOp, sourceEventSeqs:[0]});
  assert.deepEqual(independent.surface.nodes, [1]);
  assert.equal(independent.surface.replaceGeneration, 1);
"#).await;
        f.dispose(&provider).await;
        let check = plugin(&f, "withdrawn.mjs", r#"
  const p = globalThis.replay, s = p.session;
  assert.equal(p.definitions.length, 0);
  assert.equal(p.independent.deriveMessages()[0].id, 'new');
  p.release();
  assert.throws(() => s.deriveMessages(), /was removed or replaced/);
  assert.throws(() => s.append('turn/start', {turn:1}), /was removed or replaced/);
  assert.equal(s.seq, 4);
  const replacement = {...p.definition};
  const dispose = store.registerMessageProjection(replacement);
  await p.withdraw();
  assert.equal(p.definitions[0], replacement);
  assert.throws(() => s.surface.nodes, /was removed or replaced/);
  p.detach();
  const copy = await data('copy', s.snapshotEvents());
  const restored = store.prepare(copy, {mode:'restore'});
  assert.equal(restored.deriveMessages()[0].content[0].text, 'original!!');
  await dispose(); await dispose();
  assert.equal(p.definitions.length, 0);
  assert.throws(() => restored.deriveEventMessage(restored.eventAt(0)), /was removed or replaced/);
"#).await;
        f.dispose(&check).await;
        f.dispose(&consumer).await;
        f.dispose(&reader).await;
        finish(&f, &host).await;
    }).await;
}

#[tokio::test]
async fn native_mirrors_and_local_sessions_keep_distinct_owners() {
    isolated("session_registry::native_mirrors_and_local_sessions_keep_distinct_owners", async {
        let (f, host) = registry();
        let owner = plugin(&f, "local.mjs", r#"
  const local = await prepare('shared');
  const p = globalThis.ownership = {local, detach:store.enter(local), disposed:[]};
  ctx.on('session/disposed', s => p.disposed.push(s));
  store.announce(local);
  assert.equal(ctx.agents.get('shared'), undefined);
  assert.equal(store.get('shared'), local);
  p.pending = await prepare('native');
"#).await;
        f.bridge.push_event("agents/snapshot", json!([{"id":"native"},{"id":"shared"}])).await;
        let check = plugin(&f, "mirrors.mjs", r#"
  const p = globalThis.ownership;
  const native = p.native = ctx.agents.get('native').session;
  const shared = ctx.agents.get('shared').session;
  assert.equal(store.get('native'), native);
  assert.equal(store.get('shared'), shared);
  assert.notEqual(shared, p.local);
  assert.deepEqual(p.disposed, [p.local]);
  assert.equal(store.list().length, 2);
  assert.ok(store.list().includes(native) && store.list().includes(shared));
  const writer = await data('native');
  assert.throws(() => store.prepare(writer, {mode:'restore'}), /already exists/);
  assert.equal(writer.seq, 0);
  assert.throws(() => store.enter(p.pending), /already exists/);
  assert.throws(() => store.announce(p.pending), /not live/);
  await assert.rejects(store.flush(p.pending), /not live/);
  await assert.rejects(store.flush(p.local), /not live/);
  assert.throws(() => p.local.append('turn/start', {turn:1}), /outside a SessionStore/);
  p.detach();
  assert.equal(store.get('shared'), shared);
"#).await;
        f.bridge.push_event("agents/snapshot", json!([])).await;
        let again = plugin(&f, "reenter.mjs", r#"
  const p = globalThis.ownership;
  assert.deepEqual(store.list(), []);
  const detach = store.enter(p.pending);
  store.announce(p.pending);
  assert.equal(store.get('native'), p.pending);
  assert.equal(ctx.agents.get('native'), undefined);
  assert.notEqual(p.pending, p.native);
  assert.equal(await store.flush(p.pending), false);
  detach();
  const writer = await data('closed');
  const closed = store.prepare(writer, {mode:'create'});
  store.enter(closed);
  store.announce(closed);
  await writer.close();
  assert.throws(() => closed.append('user/message', {role:'user', id:'m', source:{kind:'user'},
    content:[{type:'text', text:'not committed'}]}, {surfaceOp:'append'}), /closed handle/);
  assert.equal(closed.seq, 0);
  assert.deepEqual(closed.surface.nodes, []);
  p.closed = closed;
"#).await;
        f.dispose(&again).await;
        let released = plugin(&f, "released.mjs", r#"
  const p = globalThis.ownership;
  assert.equal(store.get('closed'), undefined);
  assert.equal(p.disposed.filter(s => s === p.closed).length, 1);
"#).await;
        f.dispose(&released).await;
        f.dispose(&check).await;
        f.dispose(&owner).await;
        finish(&f, &host).await;
    }).await;
}

#[tokio::test]
async fn an_entry_is_read_and_detached_as_in_the_original_store() {
    isolated("session_registry::an_entry_is_read_and_detached_as_in_the_original_store", async {
        let (f, host) = registry();
        let first = plugin(&f, "first.mjs", "").await;
        f.bridge.push_event("agents/snapshot", json!([{"id":"native"}])).await;
        let owner = plugin(&f, "entries.mjs", r#"
  const disposed = [];
  ctx.on('session/disposed', s => disposed.push(s.id));
  const own = await prepare('own');
  assert.throws(() => store.liveEntryFor(own), /session "own" is not live in this store/);
  store.enter(own);
  store.announce(own);
  const entry = store.liveEntryFor(own);
  assert.equal(entry.session, own);
  assert.equal(entry.announcement, 'complete');
  store.detachEntered(entry);
  store.detachEntered(entry);
  assert.deepEqual(disposed, ['own']);
  assert.throws(() => store.liveEntryFor(own), /not live/);

  // A chat of the Host: the Host closes it, and here it is gone at once.
  const agent = ctx.agents.get('native');
  const chat = store.liveEntryFor(agent.session);
  assert.deepEqual([chat.id, chat.session === agent.session, chat.announcement], ['native', true, 'complete']);
  ctx.agents.detachEntered({id:'native', agent:{id:'native'}});
  ctx.agents.detachEntered({id:'gone', agent});
  assert.equal(ctx.agents.get('native'), agent);
  const ended = [];
  ctx.on('agent/disposed', ({ agent }) => ended.push(agent.id));
  ctx.agents.detachEntered(ctx.agents.store.get('native'));
  assert.deepEqual([ctx.agents.get('native'), ctx.agents.list().length, ctx.agents.store.has('native'), ended], [undefined, 0, false, ['native']]);
  assert.deepEqual([...store.store.keys()], ['native'], 'its Session is live until it is detached too');
  const closed = store.store.get('native').detach();
  assert.deepEqual([store.get('native'), store.store.get('native'), store.store.size], [undefined, undefined, 0]);
  await closed;
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual([disposed, ended], [['own', 'native'], ['native']], 'each is told once');
  assert.equal(ctx.agents.store.delete('native'), false);
  globalThis.left = {store, agent, chat};
"#).await;
        assert_eq!(host.detached(), ["native"]);
        f.bridge.push_event("agents/snapshot", json!([{"id":"native"}])).await;
        let after = plugin(&f, "ended.mjs", r#"
  const p = globalThis.left;
  assert.throws(() => store.liveEntryFor(p.agent.session), /not live/);
  store.detachEntered(p.chat);
"#).await;
        f.dispose(&after).await;
        f.dispose(&first).await;
        f.dispose(&owner).await;
        finish(&f, &host).await;
    }).await;
}
