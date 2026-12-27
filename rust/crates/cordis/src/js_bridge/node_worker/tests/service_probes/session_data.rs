//! Exercise real mirrored Sessions and the worker's sessionData projection.
//! Only the native lease, checked-log replies and persistence I/O are fixtures.
//! No provider or reducer implementation is injected in place of the projection.

use super::*;

async fn check(f: &Fixture, name: &str, body: &str) {
    let source = format!(
        "import assert from 'node:assert/strict';\nexport async function apply(ctx) {{\n{body}\n globalThis.checked = {name:?};\n}}"
    );
    let id = f.activate(name, &source).await;
    assert_eq!(
        f.bridge
            .eval_expression("globalThis.checked", &f.scope)
            .await
            .unwrap(),
        EvalValue::Value(json!(name)),
    );
    f.dispose(&id).await;
}

fn start(turn: u64) -> Value {
    json!({"type":"turn/start", "seq":0, "time":1, "data":{"turn":turn}})
}

async fn deliver(f: &Fixture, events: Value) {
    f.bridge.push_event("host/event", json!({
        "name":"session/event", "agentId":"mirror", "sessionCwd":"/fixture", "sessionEvents":events
    })).await;
}

#[tokio::test]
async fn mirror_views_follow_commits_not_reused_ids() {
    isolated(
        "session_data::mirror_views_follow_commits_not_reused_ids",
        async {
            let mut f = Fixture::new();
            let host = Arc::new(Storage::default());
            f.bridge.add_host_service_handler(host.clone());
            project(&mut f, &host, 1);
            let listener = f
                .activate(
                    "listen.mjs",
                    r#"
export async function apply(ctx) {
  globalThis.frames = [];
  globalThis.folds = 0;
  const handle = await ctx.sessionData.register({
    key:'mirrorTurn', init:() => 0,
    apply(n, e) { globalThis.folds++; return n + e.data.turn; },
  });
  ctx.on('session/event', session => {
    const view = session.readonlyView();
    frames.push({session, view, seq: view.seq, snapshot: view.snapshotEvents(),
      value: handle.stateOf(session), state: view.getState('mirrorTurn').value});
  });
}
"#,
                )
                .await;
            deliver(&f, json!([start(1)])).await;
            let suffix = json!([{"kind":"step/start","seq":1,"time":2,"data":{"turn":1,"step":1}}]);
            deliver(&f, suffix.clone()).await;
            deliver(&f, suffix).await;
            f.bridge.push_event("agents/snapshot", json!([])).await;
            deliver(&f, json!([start(9)])).await;
            check(
                &f,
                "views.mjs",
                r#"
  assert.equal(frames.length, 3);
  const [first, second, current] = frames;
  assert.deepEqual(frames.map(f => f.seq), [1, 2, 1]);
  assert.deepEqual(frames.map(f => f.value), [1, 2, 9]);
  assert.deepEqual(frames.map(f => f.state), [1, 2, 9]);
  assert.equal(globalThis.folds, 3);
  const view = first.view;
  assert.equal(view, second.view);
  assert.equal(view, first.session.readonlyView());
  assert.equal(view.seq, 2);
  assert.equal(view.header.id, 'mirror');
  assert.equal(view.header.cwd, '/fixture');
  assert.ok(Object.isFrozen(view.header));
  for (const method of ['append', 'flush', 'close']) assert.equal(view[method], undefined);
  assert.equal(first.snapshot.length, 1);
  assert.ok(Object.isFrozen(first.snapshot));
  assert.throws(() => { first.snapshot[0].data.turn = 4; }, TypeError);
  assert.equal(view.eventAt(0).data.turn, 1);
  assert.equal(view.eventAt(2), undefined);
  assert.equal((await view.readEvents(1, 2))[0].type, 'step/start');
  assert.notEqual(current.view, view);
  assert.equal(current.view.eventAt(0).data.turn, 9);
  assert.equal(current.view.eventAt(1), undefined);
"#,
            )
            .await;
            f.dispose(&listener).await;
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}

#[derive(Default)]
struct Storage {
    generation: AtomicUsize,
    requests: std::sync::Mutex<Vec<(String, Value)>>,
}

impl Storage {
    fn requests(&self, op: &str) -> Vec<Value> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| name == op)
            .map(|(_, args)| args.clone())
            .collect()
    }
}

#[async_trait]
impl JsHostServiceHandler for Storage {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if !["sessionData/", "sessionPersistence/", "sessionProjections/"].iter().any(|own| service.starts_with(own)) {
            return Ok(None);
        }
        self.requests
            .lock()
            .unwrap()
            .push((service.into(), params.clone()));
        let generation = self.generation.load(Ordering::SeqCst).to_string();
        let id = params["id"]
            .as_str()
            .or_else(|| params["header"]["id"].as_str());
        let answer = match service {
            "sessionData/assertLive" => {
                if params["generation"] != generation.as_str() && id != Some("expired") {
                    return Err(json!({"code":"SESSION_DATA_SERVICE_UNAVAILABLE","message":"stale provider"}).to_string());
                }
                json!(params["generation"] == generation.as_str() && id.is_some())
            }
            "sessionData/checkLog" => {
                // These replies model the native validator's wire contract, not
                // the validator itself. Check the exact inputs at the boundary.
                if params["generation"] != generation.as_str() || id.is_none() {
                    return Err("unexpected checkLog lease".into());
                }
                let mut events = params["events"].as_array().cloned().unwrap_or_default();
                let mut inherited = params["inheritedEventCount"].as_u64().unwrap_or(0);
                match params["mode"].as_str() {
                    Some("create") => {}
                    Some("read" | "write") if events == [start(1)] => {
                        events.push(json!({"type":"turn/end","seq":1,"time":2,"data":{"turn":1,"reason":{"kind":"interrupted"}}}));
                    }
                    Some("fork") if params["at"] == 0 && events.first() == Some(&start(1)) => {
                        inherited = 1;
                        events.truncate(1);
                        events.push(json!({"type":"session/end-seed","seq":1,"time":1,"data":{"inherited":true}}));
                        events.push(json!({"type":"turn/end","seq":2,"time":1,"data":{"turn":1,"reason":{"kind":"forked"}}}));
                    }
                    _ => return Err("unexpected checked-log input".into()),
                }
                json!({"header":params["header"], "events":events, "inheritedEventCount":inherited})
            }
            "sessionPersistence/open" | "sessionPersistence/create" => {
                if params["sessionDataGeneration"] != generation.as_str() {
                    return Err("persistence call did not carry the live lease".into());
                }
                let id = id.ok_or("missing session ID")?;
                let access = params["access"].as_str().unwrap_or("write");
                let header = if service == "sessionPersistence/create" {
                    params["header"].clone()
                } else {
                    json!({"id":id,"version":4,"createdAt":1,"isSeeded":false,"cwd":"/fixture"})
                };
                json!({"id":id,"header":header,"inheritedEventCount":0,"access":access,"handleId":format!("{id}:{access}")})
            }
            "sessionPersistence/handle/read" if params["offset"] == 0 => {
                json!({"events":[start(1)],"eventState":"detached"})
            }
            "sessionPersistence/handle/append" | "sessionPersistence/handle/close" => Value::Null,
            "sessionProjections/keys" => Value::Null,
            _ => return Err(format!("unexpected fixture operation {service}")),
        };
        Ok(Some(answer))
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        (service == "sessionProjections/view").then(|| Ok(json!({ "host": params })))
    }
}

fn project(f: &mut Fixture, host: &Storage, generation: usize) {
    host.generation.store(generation, Ordering::SeqCst);
    f.scope = f
        .scope
        .clone()
        .with_service("sessionData", json!({"generation":generation.to_string()}));
}

#[tokio::test]
async fn state_cells_follow_the_owning_registration() {
    isolated("session_data::state_cells_follow_the_owning_registration", async {
        let mut f = Fixture::new();
        let host = Arc::new(Storage::default());
        f.bridge.add_host_service_handler(host.clone());
        let early = f.activate("early.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.get('sessionData'), undefined);
  globalThis.late = ctx.inject(['sessionData'], scope => {
    globalThis.ready = scope.sessionData.register({key: 'count', init: () => 0, apply: n => n + 1});
  });
}
"#).await;
        project(&mut f, &host, 1);
        f.bridge.push_event("sessionData/provided", json!({"generation":"1"})).await;
        check(&f, "state.mjs", r#"
  await globalThis.late;
  const svc = ctx.sessionData;
  assert.equal(ctx.isolate('sessionData').get('sessionData'), undefined);
  assert.equal(typeof ready, 'function');
  assert.equal(typeof ready.then, 'function');
  const handle = await ready;
  const data = globalThis.data = await svc.create('state', {cwd: '/fixture'});
  const view = data.readonlyView();
  assert.equal(view, data.readonlyView());
  assert.equal(view.append, undefined);
  assert.equal(view.isEmpty, true);
  assert.equal(view.getStates().asOfSeq, -1);
  assert.equal(svc.getStatesFromCache(data.header), undefined);
  assert.equal(svc.getState(view, 'missing'), undefined);
  const def = {key:'count', init:() => 100, apply:n => n + 10};
  const schema = {parse: n => n};
  for (const extra of [{stateVersion:1}, {stateSchema:schema}, {stateVersion:-1,stateSchema:schema}]) {
    assert.throws(() => svc.register({...def, ...extra}), {code:'SESSION_STATE_INVALID_PERSISTED_FORM'});
  }
  assert.throws(() => svc.register({...def,stateVersion:1,stateSchema:schema}), {code:'SESSION_STATE_VERSION_CONFLICT'});
  const second = await svc.register(def);
  const failure = new Error('bad event');
  const broken = await svc.register({key:'broken', init:() => 0, apply(n, event) {
    if (event.seq === 1) throw failure;
    return n + 1;
  }});
  globalThis.reader = handle.readerFor(view);
  data.append([Object.freeze({type:'turn/start',seq:0,time:1,data:Object.freeze({turn:1})})]);
  assert.equal(second.stateOf(data), 1);
  assert.equal(reader(), 1);
  assert.deepEqual(Object.keys(svc.getStates(data, new Set(['count'])).states), ['count']);
  const other = await svc.create('state', {}, {seed: [data.eventAt(0)]});
  other.append([{type:'step/start',seq:1,time:2,data:{turn:1,step:1}},
                {type:'step/end',seq:2,time:3,data:{turn:1,step:1}}]);
  const snapshot = other.getStates();
  assert.equal(snapshot.error, failure);
  assert.equal(snapshot.asOfSeq, 2);
  assert.equal(snapshot.states.count, 3);
  assert.equal(snapshot.states.broken, 1);
  assert.equal(snapshot.meta.broken.seq, 0);
  assert.equal(snapshot.meta.broken.error, true);
  assert.throws(() => broken.stateOf(other), e => e === failure);
  assert.equal(broken.stateOf(data), 1);
  await other.close();
  await second.dispose();
  assert.equal(data.getState('count').meta.registered, true);
"#).await;
        f.dispose(&early).await;
        check(&f, "released.mjs", r#"
  const d = globalThis.data;
  d.append([Object.freeze({type:'step/start',seq:1,time:2,data:Object.freeze({turn:1,step:1})})]);
  const frozen = d.getState('count');
  assert.equal(frozen.meta.registered, false);
  assert.equal(frozen.meta.seq, 0);
  assert.equal(frozen.value, 1);
  const next = await ctx.sessionData.register({key:'count', init:() => 100, apply:n => n + 10});
  assert.equal(next.stateOf(d), 120);
  assert.equal(reader(), 2);
  await ready();
  assert.equal(d.getState('count').value, 120);
  assert.equal(d.getState('count').meta.registered, true);
  await d.close();
"#).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

#[tokio::test]
async fn storage_operations_keep_their_original_generation() {
    isolated("session_data::storage_operations_keep_their_original_generation", async {
        let mut f = Fixture::new();
        let host = Arc::new(Storage::default());
        f.bridge.add_host_service_handler(host.clone());
        f.scope.service_names.push("sessionPersistence".into());
        project(&mut f, &host, 1);
        let owner = f.activate("storage.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['sessionData'];
export async function apply(ctx) {
  const svc = globalThis.first = ctx.sessionData;
  const seed = [{type:'turn/start',seq:0,time:1,data:{turn:1}}];
  const d = await svc.create('new', {cwd:'/fixture'}, {seed});
  seed[0].data.turn = 88;
  const view = d.readonlyView();
  const before = view.snapshotEvents();
  assert.equal(view.eventAt(0).data.turn, 1);
  assert.equal(await view.readEvents(), before);
  assert.ok(Object.isFrozen(view.header) && Object.isFrozen(before[0].data));
  assert.equal(view.append, undefined);
  assert.equal(view.flush, undefined);
  await Promise.all([d.flush(), d.flush()]);
  d.append([Object.freeze({type:'step/start',seq:1,time:2,data:Object.freeze({turn:1,step:1})})]);
  assert.equal(view.seq, 2);
  assert.equal(before.length, 1);
  assert.notEqual(view.snapshotEvents(), before);
  await Promise.all([d.flush(), d.close(), d.close()]);
  // A peer mounted after sessionData: only its checkpoint rows are fixtures.
  const rows = {cached:{ver:1, seq:0, val:40}, incompatible:{ver:1, seq:0, val:99}};
  let restoreCeiling;
  ctx.provide('sessionProjectionCache', {
    checkpointRowsForHeader(header) { return header.id === 'stored' ? rows : undefined; },
    checkpointRowsFor(data) {
      restoreCeiling = data.persistedEventCount;
      return rows;
    },
  });
  const definition = {stateVersion:1, stateSchema:{parse:x => x}, init:() => 0, apply:n => n + 1};
  await svc.register({...definition, key:'cached'});
  await svc.register({...definition, key:'incompatible', apply:n => {
    if (n === 99) throw new Error('bad checkpoint');
    return n + 1;
  }});
  const read = globalThis.readOnly = await svc.open('stored', {mode:'read'});
  const projected = svc.getStatesFromCache(read.header, ['cached']);
  assert.equal(projected.asOfSeq, 0);
  assert.deepEqual(Object.entries(projected.states), [['cached', 40]]);
  assert.equal(restoreCeiling, 1);
  assert.equal(read.getState('cached').value, 41);
  assert.equal(read.getState('incompatible').value, 2);
  assert.equal(read.persistedEventCount, 1);
  assert.equal(read.seq, 2);
  assert.equal(read.readonlyView(), read);
  assert.equal(read.eventAt(1).type, 'turn/end');
  assert.throws(() => read.append([]), {code:'SESSION_DATA_READONLY'});
  const fork = await read.fork('child', {at:0});
  assert.equal(fork.inheritedEventCount, 1);
  assert.equal(fork.header.cwd, '/fixture');
  assert.equal(fork.eventAt(1).type, 'session/end-seed');
  await fork.flush();
  await fork.close();
  globalThis.previous = await svc.register({key:'retired', init:() => 0, apply:n => n + 1});
  assert.equal(read.getState('retired').value, 2);
  const writer = globalThis.unread = await svc.open('stored', {mode:'write'});
  assert.equal(writer.seq, 2);
  await writer.flush();
  await writer.close();
  globalThis.storageComplete = true;
}
"#).await;
        let appends = host.requests("sessionPersistence/handle/append");
        let sent: Vec<_> = appends.iter().map(|p| (p["handleId"].as_str().unwrap(), p["events"].as_array().unwrap().len(), p["events"][0]["type"].as_str().unwrap())).collect();
        assert_eq!(sent, [("new:write",1,"turn/start"),("new:write",1,"step/start"),("stored:write",1,"turn/end")]);
        let closes = host.requests("sessionPersistence/handle/close");
        assert_eq!(closes.iter().map(|p| p["handleId"].as_str().unwrap()).collect::<Vec<_>>(),
            ["new:write", "stored:read", "child:write", "stored:write"]);
        let creates = host.requests("sessionPersistence/create");
        assert_eq!(creates.len(), 2);
        let parent = &creates[1]["parentSource"];
        assert_eq!(parent["sessionId"], "stored");
        assert_eq!(parent["endSeq"], 1);
        assert_eq!(parent["events"][1]["type"], "session/end-seed");
        let baseline = host.requests("sessionData/checkLog").len();
        // The host can revoke the lease before the worker sees its push.
        host.generation.store(2, Ordering::SeqCst);
        check(&f,"stale.mjs",r#"
  assert.equal(globalThis.storageComplete, true);
  await assert.rejects(first.create('expired'), {code:'SESSION_DATA_SERVICE_UNAVAILABLE'});
  await assert.rejects(first.open('stored', {mode:'read'}), {code:'SESSION_DATA_SERVICE_UNAVAILABLE'});
"#).await;
        assert_eq!(host.requests("sessionData/checkLog").len(), baseline);
        assert!(host.requests("sessionData/assertLive").iter().any(|p| p["id"] == "expired" && p["generation"] == "1"));
        f.bridge.push_event("sessionData/disposed", json!({"generation":"1"})).await;
        project(&mut f, &host, 2);
        f.bridge.push_event("sessionData/provided", json!({"generation":"2"})).await;
        f.bridge.push_event("sessionData/disposed", json!({"generation":"1"})).await;
        check(&f, "reloaded.mjs", r#"
  assert.equal(readOnly.eventAt(0).data.turn, 1);
  assert.equal(readOnly.getState('retired').meta.registered, false);
  await previous.dispose();
  await previous.dispose();
  assert.equal(readOnly.getState('retired').value, 2);
  assert.equal(unread.getState('retired'), undefined);
  await assert.rejects(readOnly.fork('late-child', {at:0}), {code:'SESSION_DATA_SERVICE_UNAVAILABLE'});
  await assert.rejects(first.create('late-create'), {code:'SESSION_DATA_SERVICE_UNAVAILABLE'});
  const fresh = await ctx.sessionData.create('fresh');
  assert.equal(fresh.isEmpty, true);
  await fresh.close();
"#).await;
        let creates = host.requests("sessionPersistence/create");
        assert_eq!(creates.len(), 3);
        assert_eq!(creates[2]["header"]["id"], "fresh");
        assert_eq!(creates[2]["sessionDataGeneration"], "2");
        assert_eq!(host.requests("sessionPersistence/open").len(), 2);
        f.dispose(&owner).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

/// A provider generation is not a Session generation. A live view keeps
/// reading its Session, but a replacement registry must not take it over.
#[tokio::test]
async fn reload_does_not_adopt_an_existing_session() {
    isolated("session_data::reload_does_not_adopt_an_existing_session", async {
        let mut f = Fixture::new();
        let host = Arc::new(Storage::default());
        f.bridge.add_host_service_handler(host.clone());
        project(&mut f, &host, 1);
        let original = f.activate("original.mjs", r#"
export async function apply(ctx) {
  globalThis.historyProbe = {frames: [], oldCalls: 0, newCalls: 0};
  const p = historyProbe;
  await ctx.sessionData.register({key:'epoch', init:() => 0, apply(n) {p.oldCalls++; return n+1;}});
  ctx.on('session/event', session => {
    const view = session.readonlyView();
    p.frames.push({session, view, cell:view.getState('epoch')});
  });
}
"#).await;
        deliver(&f, json!([start(1)])).await;
        f.bridge.push_event("sessionData/disposed", json!({"generation":"1"})).await;
        project(&mut f, &host, 2);
        f.bridge.push_event("sessionData/provided", json!({"generation":"2"})).await;
        let replacement = f.activate("replacement.mjs", r#"
export async function apply(ctx) {
  await ctx.sessionData.register({key:'epoch', init:() => 100, apply(n) {historyProbe.newCalls++; return n+10;}});
}
"#).await;
        deliver(&f, json!([{"type":"step/start","time":2,"seq":1,"data":{"turn":1,"step":1}}])).await;
        check(&f, "retained.mjs", r#"
  const [old, after] = historyProbe.frames;
  assert.equal(old.session, after.session);
  assert.equal(old.view, after.view);
  assert.equal(old.view.seq, 2);
  assert.equal(old.view.eventAt(1).type, 'step/start');
  assert.equal(old.cell.meta.registered, true);
  assert.equal(after.cell.meta.registered, false);
  assert.equal(after.cell.meta.seq, 0);
  assert.equal(after.cell.value, 1);
  assert.equal(historyProbe.oldCalls, 1);
  assert.equal(historyProbe.newCalls, 0);
  await assert.rejects(old.view.fork('stale-child', {at:0}), {code:'SESSION_DATA_SERVICE_UNAVAILABLE'});
"#).await;
        assert!(host.requests("sessionData/checkLog").is_empty());
        f.bridge.push_event("agents/snapshot", json!([])).await;
        deliver(&f, json!([start(9)])).await;
        check(&f, "recreated.mjs", r#"
  const {frames, oldCalls, newCalls} = historyProbe;
  assert.equal(frames.length, 3);
  const old = frames[0], fresh = frames[2];
  assert.notEqual(fresh.session, old.session);
  assert.notEqual(fresh.view, old.view);
  assert.equal(fresh.view.header.id, old.view.header.id);
  assert.equal(fresh.view.eventAt(0).data.turn, 9);
  assert.equal(fresh.cell.meta.registered, true);
  assert.equal(fresh.cell.value, 110);
  assert.equal(old.view.getState('epoch').value, 1);
  assert.deepEqual([oldCalls, newCalls], [1, 1]);
"#).await;
        f.dispose(&replacement).await;
        f.dispose(&original).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

/// Suspend independent operations at exact dependency boundaries. The next
/// activation releases them only after the provider or the caller is gone.
/// Neither scenario uses sleeps, mock sessionData methods, or real storage.
#[tokio::test]
async fn disposal_during_acquisition_and_repair_releases_handles() {
    isolated(
        "session_data::disposal_during_acquisition_and_repair_releases_handles",
        async {
            for withdraw_caller in [false, true] {
                gated_handoffs(withdraw_caller).await;
            }
        },
    )
    .await;
}

async fn gated_handoffs(withdraw_caller: bool) {
    let mut f = Fixture::new();
    let host = Arc::new(Storage::default());
    f.bridge.add_host_service_handler(host.clone());
    project(&mut f, &host, 1);
    let peers = f
        .activate(
            "gated-peers.mjs",
            r#"
export function apply(ctx) {
  const p = globalThis.gateProbe = { reads:[], writes:[], closes:[], gates:new Map() };
  for (const id of ['create', 'acquire', 'read', 'checkpoint', 'repair']) {
    p.gates.set(id, {entered:Promise.withResolvers(), release:Promise.withResolvers()});
  }
  async function wait(id) {
    const gate = p.gates.get(id);
    gate.entered.resolve();
    await gate.release.promise;
  }
  function handle(id, access) {
    return {id, access, inheritedEventCount:0, header:{id,version:4,createdAt:1,isSeeded:false},
      async read() {
        p.reads.push(id);
        if (id === 'read') await wait(id);
        return {events:[{type:'turn/start',seq:0,time:1,data:{turn:1}}],eventState:'detached'};
      },
      async append(events) {
        p.writes.push([id, events.map(e => e.type)]);
        if (id === 'repair') await wait(id);
      },
      async close() {
        p.closes.push(id);
        if (id === 'create') throw new Error('secondary cleanup failure');
      },
    };
  }
  ctx.provide('sessionPersistence', {
    async create(header) {
      if (header.id === 'create') await wait(header.id);
      return handle(header.id,'write');
    },
    async open(id, access) {
      if (id === 'acquire') await wait(id);
      return handle(id,access);
    },
  });
  ctx.provide('sessionProjectionCache', {
    async checkpointRowsFor(data) { await wait(data.header.id); return {}; },
  });
}
"#,
        )
        .await;
    let caller = f.activate("operations.mjs", r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const p = gateProbe;
  const svc = ctx.sessionData;
  p.held = await svc.create('held');
  const work = [svc.create('create'), svc.open('acquire',{mode:'write'}),
    svc.open('read',{mode:'write'}), svc.open('checkpoint',{mode:'read'}), svc.open('repair',{mode:'write'})];
  p.results = Promise.allSettled(work);
  await Promise.race([
    Promise.all([...p.gates.values()].map(g => g.entered.promise)),
    Promise.race(work).then(() => assert.fail('operation returned before its dependency')),
  ]);
  assert.deepEqual(p.closes, ['checkpoint']);
}
"#).await;
    if withdraw_caller {
        f.dispose(&caller).await;
    } else {
        f.bridge
            .push_event("sessionData/disposed", json!({"generation":"1"}))
            .await;
        project(&mut f, &host, 2);
        f.bridge
            .push_event("sessionData/provided", json!({"generation":"2"}))
            .await;
    }
    check(
        &f,
        "settle.mjs",
        r#"
  const p = gateProbe;
  for (const gate of p.gates.values()) gate.release.resolve();
  const results = await p.results;
  for (const result of results) {
    assert.equal(result.status, 'rejected');
    assert.equal(result.reason.code, 'SESSION_DATA_SERVICE_UNAVAILABLE');
  }
  assert.deepEqual(p.reads.sort(), ['checkpoint', 'read', 'repair']);
  assert.deepEqual(p.writes, [['repair', ['turn/end']]]);
  assert.ok(p.closes.includes('held'), 'teardown must close a writer the plugin retained');
  await p.held.close();
  assert.deepEqual(p.closes.sort(), ['acquire','checkpoint','create','held','read','repair']);
"#,
    )
    .await;
    let checked = host.requests("sessionData/checkLog");
    assert!(
        !checked
            .iter()
            .any(|p| p["id"] == "read" || p["id"] == "acquire")
    );
    if !withdraw_caller {
        f.dispose(&caller).await;
    }
    f.dispose(&peers).await;
    f.bridge.shutdown().await.unwrap();
}

#[tokio::test]
async fn out_of_order_generations_cannot_replace_or_resurrect_a_provider() {
    isolated("session_data::out_of_order_generations_cannot_replace_or_resurrect_a_provider", async {
        let mut f = Fixture::new();
        let host = Arc::new(Storage::default());
        f.bridge.add_host_service_handler(host.clone());
        project(&mut f, &host, 1);
        let owner = f.activate("first.mjs", "export function apply(ctx) { globalThis.originalData = ctx.sessionData; }").await;
        // Keep the old scope snapshot for the following consumer. A stale
        // scope, like a delayed push, must not roll the worker back.
        host.generation.store(10, Ordering::SeqCst);
        for (op, generation) in [("provided", "10"), ("provided", "9"), ("disposed", "9"), ("disposed", "11"), ("provided", "11")] {
            f.bridge.push_event(&format!("sessionData/{op}"), json!({"generation":generation})).await;
        }
        check(&f, "ten.mjs", r#"
  await assert.rejects(originalData.create('superseded'), {code:'SESSION_DATA_SERVICE_UNAVAILABLE'});
  const data = await ctx.sessionData.create('ten');
  assert.equal(data.header.id, 'ten');
  await data.close();
"#).await;
        f.scope.service_names.clear();
        f.scope.services.clear();
        for (op, generation) in [("disposed", "10"), ("disposed", "11"), ("provided", "11"), ("provided", "10")] {
            f.bridge.push_event(&format!("sessionData/{op}"), json!({"generation":generation})).await;
        }
        check(&f, "withdrawn.mjs", "assert.equal(ctx.get('sessionData'), undefined);").await;
        host.generation.store(12, Ordering::SeqCst);
        f.bridge.push_event("sessionData/provided", json!({"generation":"12"})).await;
        check(&f, "twelve.mjs", r#"
  const data = await ctx.sessionData.create('twelve');
  assert.equal(data.header.id, 'twelve');
  await data.close();
"#).await;
        let checked = host.requests("sessionData/checkLog");
        assert_eq!(checked.iter().map(|p| p["generation"].as_str().unwrap()).collect::<Vec<_>>(), ["10", "12"]);
        f.dispose(&owner).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

/// The projections of packages that run in the Host: a plugin reads them, with
/// the values of the original, and pages get them from the Host alone.
#[tokio::test]
async fn a_plugin_reads_the_projections_the_host_folds() {
    isolated("session_data::a_plugin_reads_the_projections_the_host_folds", async {
        let mut f = Fixture::new();
        let host = Arc::new(Storage::default());
        f.bridge.add_host_service_handler(host.clone());
        project(&mut f, &host, 1);
        f.scope.service_names.push("sessionProjections".into());
        let watch = f.activate("watch.mjs", "export function apply(ctx) {
  globalThis.told = {};
  ctx.on('session/event', (session) => { globalThis.live = session; });
  ctx.sessionProjections.onChanged((_session, key) => { told[key] = (told[key] ?? 0) + 1; });
}").await;
        let text = |text: &str| json!([{ "type": "text", "text": text }]);
        deliver(&f, json!([
            start(1),
            { "type": "user/message", "seq": 1, "time": 2, "surfaceOp": "append", "data": { "id": "u1", "source": { "kind": "user" }, "content": text("fix  the bug") } },
            { "type": "step/start", "seq": 2, "time": 10, "data": { "turn": 1, "step": 1 } },
            { "type": "todo/write", "seq": 3, "time": 11, "data": { "todos": [{ "content": "look", "status": "in_progress" }] } },
            { "type": "assistant/message", "seq": 4, "time": 60, "surfaceOp": "append", "data": { "turn": 1, "step": 1, "usage": { "outputTokens": 7 },
                "stream": [{ "type": "text-chunks", "time0": 30, "dt": [], "texts": ["done"] }],
                "message": { "id": "m1", "content": text("done"), "source": { "provider": "p", "model": "m" } } } },
            { "type": "step/end", "seq": 5, "time": 61, "data": { "turn": 1, "step": 1 } },
            { "type": "turn/end", "seq": 6, "time": 62, "data": { "turn": 1, "reason": { "kind": "completed" } } },
            { "type": "model/selection", "seq": 7, "time": 63, "data": { "provider": "p", "model": "other" } },
            { "type": "sandbox/mode", "seq": 8, "time": 64, "data": { "mode": "read-only" } },
            { "type": "agent-preset/selected", "seq": 9, "time": 65, "data": { "agentPreset": "chat" } },
        ])).await;
        check(&f, "folded.mjs", r#"
  const { sessionProjections: registry } = ctx;
  const { asOfSeq, values, meta } = registry.snapshot(live);
  const todos = [{ content: 'look', status: 'in_progress' }];
  const limits = { host: { key: 'imageLimits', row: { ver: 1, seq: 0, val: null } } };
  const knobs = { preset: null, sandbox: 'read-only', approval: null, seeded: false };
  assert.equal(asOfSeq, 9);
  assert.deepEqual(values, {
    agentPreset: 'chat', agentPresetSelectable: true, agentTeam: { enabled: false, tasks: [] }, conversationContinuation: null, goal: null,
    imageLimits: limits, inbox: { 'next-turn': [], 'next-step': [] },
    modelSelection: { lastUsed: null, next: { provider: 'p', model: 'other' } },
    permissions: { host: { key: 'permissions', row: { ver: 2, seq: 0, val: knobs } } }, plan: { active: false, pending: false },
    sessionStats: { turns: 1, steps: 1, llmMs: 50, toolMs: 0, ttftMs: 20, ttftSteps: 1, decodeMs: 30, decodeTokens: 7 },
    subagent: null, subagentCatalog: [], subagentTiming: { settledMs: 0 }, todos,
    turnOutline: [{ turn: 1, seq: 0, prompt: 'fix the bug', response: 'done' }],
  });
  assert.equal(Object.keys(meta).length, 23);
  assert.deepEqual([meta.goal.stateVersion, meta.inbox.stateVersion, meta.goal.seq], [6, 3, 9]);
  assert.deepEqual(registry.stateOf(live, 'turnBoundary'), { openTurnStartSeq: null, lastStepStartSeq: 2, lastStepBoundary: { kind: 'end', seq: 5 }, lastTurn: 1 });
  assert.equal(registry.stateOf(live, 'sandboxMode'), 'read-only');
  assert.deepEqual(live.readonlyView().getStates().states.messageFeedback, { owner: 'mirror', items: [], targets: ['m1'] });
  assert.deepEqual([...registry.summaryKeys()].sort(), Object.keys(values).filter(key => !['imageLimits', 'sessionStats', 'todos', 'turnOutline'].includes(key)));
  // All with the first event, then each that changed.
  assert.deepEqual([told.goal, told.agentPreset, told.modelSelection, told.permissions, told.imageLimits], [1, 2, 2, 2, 1]);
  // What a plugin does to a value stays with it.
  values.todos.push('mine');
  assert.deepEqual(registry.snapshot(live, ['todos']).values, { todos });
  // As in the original, one who registers a shipped key shares it or is refused.
  const goal = { key: 'goal', stateVersion: 6, stateSchema: { parse: value => value }, init: () => 'mine', apply: state => state, wire: { viewSchema: { parse: value => value }, view: state => state } };
  const shared = registry.register(goal);
  await shared;
  assert.equal(registry.snapshot(live).values.goal, null);
  await shared.dispose?.() ?? shared();
  await assert.rejects(async () => { await registry.register({ ...goal, stateVersion: 5 }); }, /already registered at stateVersion 6/);
  assert.equal(registry.snapshot(live).values.goal, null);
"#).await;
        assert_eq!(host.requests("sessionProjections/keys"), Vec::<Value>::new());
        f.dispose(&watch).await;
        f.bridge.shutdown().await.unwrap();
    })
    .await;
}
