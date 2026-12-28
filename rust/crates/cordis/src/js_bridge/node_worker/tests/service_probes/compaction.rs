//! The worker owns the JS methods. The in-memory endpoint records frames and
//! controls settlement, without opening a session or running a model.
#![cfg(unix)]
use super::*;
use tokio::sync::Notify;

fn marker(generation: &str) -> Value {
    json!({"nativeCompaction":true,"generation":generation})
}

#[derive(Default)]
struct Frames {
    generation: String,
    reserved: Vec<Value>,
    runs: Vec<Value>,
    cancels: Vec<Value>,
    pending: Option<String>,
    released_on_exit: Option<String>,
}
#[derive(Default)]
struct Endpoint {
    frames: std::sync::Mutex<Frames>,
    started: Notify,
    cancelled: Notify,
    resume: Notify,
    settled: Notify,
}
fn failure(code: &str) -> String {
    json!({"code":code,"message":format!("fixture {code}"),"data":{}}).to_string()
}
#[async_trait]
impl JsHostServiceHandler for Endpoint {
    fn call_sync(&self, service: &str, p: &Value) -> Option<Result<Value, String>> {
        if service == "agentPresets/compaction" {
            // Only this Agent's preset has an engine.
            let generation = self.frames.lock().unwrap().generation.clone();
            return Some(Ok(if p["scopeKey"] == "1" { marker(&generation) } else { Value::Null }));
        }
        let op = service.strip_prefix("compaction/")?;
        let mut state = self.frames.lock().unwrap();
        if op == "current" {
            return Some(Ok(if p["generation"] == state.generation {
                marker(&state.generation)
            } else {
                Value::Null
            }));
        }
        if p["generation"] != state.generation {
            return Some(Err("withdrawn generation".into()));
        }
        match op {
            "reserve" => {
                state.reserved.push(p.clone());
                if p["sourceCommandId"] == "busy" {
                    return Some(Err(failure("busy")));
                }
                Some(Ok(
                    json!({"reservationId":state.reserved.len().to_string()}),
                ))
            }
            "cancel" => {
                state.cancels.push(p.clone());
                self.cancelled.notify_one();
                Some(Ok(Value::Null))
            }
            _ => None,
        }
    }
    async fn call(&self, service: &str, p: Value) -> Result<Option<Value>, String> {
        if service != "compaction/run" {
            return Ok(None);
        }
        let id = p["reservationId"].as_str().ok_or("missing reservation")?;
        let index = id.parse::<usize>().map_err(|_| "bad reservation")?;
        let request = {
            let mut state = self.frames.lock().unwrap();
            state.runs.push(p.clone());
            state
                .reserved
                .get(index.wrapping_sub(1))
                .ok_or("run before reservation")?
                .clone()
        };
        if request["trigger"] == "pressure" {
            return Ok(Some(Value::Null));
        }
        let command = request["sourceCommandId"].as_str();
        match command {
            Some("held") => {
                self.frames.lock().unwrap().pending = Some(id.to_owned());
                self.started.notify_one();
                self.resume.notified().await;
                self.frames.lock().unwrap().pending = None;
                self.settled.notify_one();
                return Err(failure("cancelled"));
            }
            Some("changed") => return Err(failure("changed")),
            Some("empty") => return Ok(Some(Value::Null)),
            _ => (),
        }
        let mut result = json!({"compactionId":"fixture","startSeq":12,"summarySeq":13,"endSeq":14,
          "summary":[{"type":"text","text":"synthetic"}],"shadowedRange":{"start":9,"end":3},"shadowedSeqs":[9,2,3],"shadowedTokenCount":42});
        if let Some(command) = command {
            result["sourceCommandId"] = json!(command);
        }
        Ok(Some(result))
    }
    fn worker_exited(&self) {
        let mut state = self.frames.lock().unwrap();
        if let Some(id) = state.pending.take() {
            state.released_on_exit = Some(id);
            self.resume.notify_one();
        }
    }
}

async fn snapshot(f: &Fixture, scope: &str) {
    f.bridge
        .push_event("agents/snapshot", json!([{"id":"mirror","scopeKey":scope}]))
        .await;
}
async fn setup() -> (Fixture, Arc<Endpoint>, String) {
    let mut f = Fixture::new();
    // A fixture-only CJS constructor shared by the worker and the original
    // command checks instanceof semantics without loading installed packages.
    let package = f
        .dir
        .path()
        .join("node_modules/@deepseek-ai/dsh-compaction");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("index.js"),r#"
exports.ManualCompactionError=class ManualCompactionError extends Error {
  constructor(code,message,options){super(message,options);this.code=code;this.name='ManualCompactionError';}
};
"#).unwrap();
    let endpoint = Arc::new(Endpoint::default());
    endpoint.frames.lock().unwrap().generation = "1".into();
    f.bridge.add_host_service_handler(endpoint.clone());
    f.scope
        .service_names
        .extend(["agents".into(), "compaction".into()]);
    f.scope
        .services
        .insert("compaction.workerBridge".into(), marker("1"));
    let root = f
        .activate(
            "ready.mjs",
            r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.isolate('compaction').get('compaction'),undefined);
  assert.equal(typeof ctx.compaction.compactNow,'function');
}
"#,
        )
        .await;
    snapshot(&f, "1").await;
    (f, endpoint, root)
}
async fn completed(f: &Fixture) {
    assert_eq!(
        f.bridge
            .eval_expression("globalThis.compactionChecked", &f.scope)
            .await
            .unwrap()
            .into_json(),
        json!(true)
    );
}
fn ticket(id: usize) -> Value {
    json!({"generation":"1","reservationId":id.to_string()})
}

#[tokio::test]
async fn entry_points_preserve_trigger_command_and_surface_order() {
    isolated(
        "compaction::entry_points_preserve_trigger_command_and_surface_order",
        async {
            let (f, endpoint, root) = setup().await;
            // Exercise the actual command's success and error paths. The fixture invokes the
            // local function, not a command registry or a user-facing action.
            let source = include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../packages/compaction/command-compact/src/index.ts"
            ));
            let command = &source[source.find("const USAGE =").unwrap()..];
            let command = &command[..command.find("/**\n * Register").unwrap()];
            let consumer = f
                .activate("methods.mts", &format!("{command}\n{METHODS}"))
                .await;
            completed(&f).await;
            let expected = [
                json!({"operation":"compactIfNeeded","trigger":"pressure"}),
                json!({"operation":"compactIfNeeded","trigger":"context-overflow"}),
                json!({"operation":"compactNow","sourceCommandId":"command"}),
                json!({"operation":"compactRegion","start":9,"end":3}),
                json!({"operation":"compactNow","sourceCommandId":"busy"}),
                json!({"operation":"compactNow","sourceCommandId":"changed"}),
                json!({"operation":"compactNow","sourceCommandId":"empty"}),
            ]
            .map(|mut p| {
                p["generation"] = json!("1");
                p["agentId"] = json!("mirror");
                p["scopeKey"] = json!("1");
                p
            });
            {
                let log = endpoint.frames.lock().unwrap();
                assert_eq!(log.reserved, expected);
                assert_eq!(log.runs, [1, 2, 3, 4, 6, 7].map(ticket));
                assert!(log.cancels.is_empty());
            }
            f.dispose(&consumer).await;
            f.dispose(&root).await;
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}

const METHODS: &str = r#"
import assert from 'node:assert/strict';
import {ManualCompactionError} from '@deepseek-ai/dsh-compaction';
export const inject=['compaction','agents'];
export async function apply(ctx) {
  const c=ctx.compaction, a=ctx.agents.get('mirror'), signal=new AbortController().signal;
  assert.ok(a);
  assert.equal(await c.compactIfNeeded(a,'pressure',signal),null);
  const expected={compactionId:'fixture',startSeq:12,summarySeq:13,endSeq:14,
    summary:[{type:'text',text:'synthetic'}],shadowedRange:{start:9,end:3},shadowedSeqs:[9,2,3],shadowedTokenCount:42};
  assert.deepEqual(await c.compactIfNeeded(a,'context-overflow',signal),expected);
  assert.deepEqual(await executeCompact(ctx,{agent:a,signal,commandId:'command',rawInput:''}),
    {kind:'success',text:'Compacted 3 history items (~42 tokens).',sourceEventSeq:13});
  // These are inclusive surface boundaries, not a sorted numeric range.
  assert.deepEqual(await c.compactRegion(9,3,a),expected);
  assert.throws(()=>c.compactNow(a,signal,'busy'),{name:'ManualCompactionError',code:'busy'});
  const changed=await executeCompact(ctx,{agent:a,signal,commandId:'changed',rawInput:''});
  assert.equal(changed.kind,'error');
  assert.match(changed.text,/history selected for compaction changed/);
  assert.deepEqual(await executeCompact(ctx,{agent:a,signal,commandId:'empty',rawInput:''}),
    {kind:'success',text:'No compactable history yet.'});
  const stopped=new AbortController(), reason={cancelled:'before reserve'};
  stopped.abort(reason);
  assert.throws(()=>c.compactNow(a,stopped.signal),e=>e===reason);
  await assert.rejects(c.compactIfNeeded(a,'unsupported',signal),TypeError);
  await assert.rejects(c.compactRegion(1.5,2,a),TypeError);
  globalThis.compactionChecked=true;
}
"#;

const HOLD: &str = r#"
export function apply(ctx) {
  const control=globalThis.compactControl=new AbortController();
  const running=ctx.compaction.compactNow(ctx.agents.get('mirror'),control.signal,'held');
  globalThis.compactFinished=false;
  globalThis.compactOutcome=running.then(()=>null,error=>error).finally(()=>{globalThis.compactFinished=true;});
}
"#;

#[tokio::test]
async fn abort_preserves_reason_only_after_the_host_settles() {
    isolated(
        "compaction::abort_preserves_reason_only_after_the_host_settles",
        async {
            let (f, endpoint, root) = setup().await;
            let owner = f.activate("hold.mjs", HOLD).await;
            endpoint.started.notified().await;
            let abort = f
                .activate(
                    "abort.mjs",
                    r#"
import assert from 'node:assert/strict';
export async function apply() {
  compactControl.abort({cause:'synthetic cancellation'});
  compactControl.abort();
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(compactFinished,false);
}
"#,
                )
                .await;
            {
                let log = endpoint.frames.lock().unwrap();
                assert_eq!(log.runs, [ticket(1)]);
                assert_eq!(log.cancels, [ticket(1)]);
                assert_eq!(log.pending.as_deref(), Some("1"));
            }
            endpoint.resume.notify_one();
            let verify = f
                .activate(
                    "settled.mjs",
                    r#"
import assert from 'node:assert/strict';
export async function apply(){
  assert.equal(await compactOutcome,compactControl.signal.reason);
  assert.equal(compactFinished,true);
  globalThis.compactionChecked=true;
}
"#,
                )
                .await;
            completed(&f).await;
            for id in [verify, abort, owner, root] {
                f.dispose(&id).await;
            }
            assert_eq!(endpoint.frames.lock().unwrap().cancels, [ticket(1)]);
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}

#[tokio::test]
async fn worker_exit_releases_an_unsettled_reservation() {
    isolated(
        "compaction::worker_exit_releases_an_unsettled_reservation",
        async {
            let (f, endpoint, _root) = setup().await;
            let _owner = f.activate("hold.mjs", HOLD).await;
            endpoint.started.notified().await;
            // Terminate only this fixture's private Node child. Bypass graceful
            // disposal, so only the real reader EOF path can release the host.
            f.bridge
                .worker
                .lock()
                .await
                .as_mut()
                .unwrap()
                .child
                .start_kill()
                .unwrap();
            endpoint.settled.notified().await;
            f.bridge
                .worker
                .lock()
                .await
                .as_mut()
                .unwrap()
                .child
                .wait()
                .await
                .unwrap();
            let log = endpoint.frames.lock().unwrap();
            assert_eq!(log.released_on_exit.as_deref(), Some("1"));
            assert_eq!(log.runs, [ticket(1)]);
            assert!(log.pending.is_none() && log.cancels.is_empty());
        },
    )
    .await;
}

#[tokio::test]
async fn withdrawn_generation_and_reused_agent_id_cannot_cross_scopes() {
    isolated("compaction::withdrawn_generation_and_reused_agent_id_cannot_cross_scopes",async {
        let (mut f,endpoint,root)=setup().await;
        let old=f.activate("old.mjs",r#"
import assert from 'node:assert/strict';
export async function apply(ctx){
  globalThis.staleCompaction=ctx.compaction;
  globalThis.readOld=()=>ctx.get('compaction');
  globalThis.oldMirror=ctx.agents.get('mirror');
  assert.ok(oldMirror);
  assert.throws(()=>ctx.compaction.compactNow({...oldMirror},new AbortController().signal),TypeError);
}
"#).await;
        snapshot(&f,"2").await;
        let replaced=f.activate("replaced.mjs",r#"
import assert from 'node:assert/strict';
export async function apply(ctx){
  const current=ctx.agents.get('mirror');
  assert.notEqual(current,oldMirror);
  const signal=new AbortController().signal;
  await assert.rejects(ctx.compaction.compactIfNeeded(oldMirror,'pressure',signal),TypeError);
  await assert.rejects(ctx.compaction.compactRegion(9,3,oldMirror),TypeError);
  assert.throws(()=>ctx.compaction.compactNow(oldMirror,signal),TypeError);
  assert.equal(await ctx.compaction.compactIfNeeded(current,'pressure',signal),null);
}
"#).await;
        endpoint.frames.lock().unwrap().generation="2".into();
        f.scope.services.insert("compaction.workerBridge".into(),marker("2"));
        let fresh=f.activate("fresh.mjs",r#"
import assert from 'node:assert/strict';
export async function apply(ctx){
  const agent=ctx.agents.get('mirror'), signal=new AbortController().signal;
  assert.equal(readOld(),undefined);
  assert.throws(()=>staleCompaction.compactNow(agent,signal),/withdrawn generation/);
  assert.equal(await ctx.compaction.compactIfNeeded(agent,'pressure',signal),null);
}
"#).await;
        f.scope.services.clear();
        let bare=f.activate("bare.mjs",r#"
import assert from 'node:assert/strict';
export function apply(ctx){
  assert.equal(ctx.get('compaction'),undefined);
  ctx.provide('compaction',{compactNow(){return 'local';}});
}
"#).await;
        f.scope.services.insert("compaction.workerBridge".into(),marker("2"));
        let precedence=f.activate("priority.mjs",r#"
import assert from 'node:assert/strict';
export function apply(ctx){
  assert.equal(ctx.compaction.compactNow(),'local');
  globalThis.compactionChecked=true;
}
"#).await;
        completed(&f).await;
        {
            let log=endpoint.frames.lock().unwrap();
            assert_eq!(log.reserved,["1","2"].map(|generation|json!({"generation":generation,"scopeKey":"2","agentId":"mirror","operation":"compactIfNeeded","trigger":"pressure"})));
            assert_eq!(log.runs,[ticket(1),json!({"generation":"2","reservationId":"2"})]);
        }
        for id in [precedence,bare,fresh,replaced,old,root] { f.dispose(&id).await; }
        f.bridge.shutdown().await.unwrap();
    }).await;
}

#[tokio::test]
async fn unloading_owner_cancels_once_then_drains_the_run() {
    isolated(
        "compaction::unloading_owner_cancels_once_then_drains_the_run",
        async {
            let (f, endpoint, root) = setup().await;
            let owner = f.activate("run.mjs", HOLD).await;
            endpoint.started.notified().await;
            let dispose = f.dispose(&owner);
            tokio::pin!(dispose);
            tokio::select! {
                biased;
                _=&mut dispose=>panic!("owner disposed before host settlement"),
                _=endpoint.cancelled.notified()=>(),
            }
            assert_eq!(
                endpoint.frames.lock().unwrap().pending.as_deref(),
                Some("1")
            );
            endpoint.resume.notify_one();
            dispose.await;
            endpoint.settled.notified().await;
            assert_eq!(endpoint.frames.lock().unwrap().cancels, [ticket(1)]);
            f.dispose(&root).await;
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}

/// A plugin that stands outside the preset reaches the preset's engine through
/// `agentPresets.serviceFor`, with all of its calls.
#[tokio::test]
async fn the_engine_of_a_preset_is_reached_from_outside() {
    isolated("compaction::the_engine_of_a_preset_is_reached_from_outside", async {
        let (mut f, endpoint, root) = setup().await;
        f.scope.services.clear();
        f.scope.service_names.push("agentPresets".into());
        // Loaded by its package name, as an installed plugin is.
        let package = f.dir.path().join("node_modules/outside");
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("package.json"), r#"{"name":"outside","type":"module","main":"index.js"}"#).unwrap();
        fs::write(
            package.join("index.js"),
            r#"
import assert from 'node:assert/strict';
import {ManualCompactionError} from '@deepseek-ai/dsh-compaction';
export const inject=['agentPresets','agents'];
export async function apply(ctx) {
  const a=ctx.agents.get('mirror'), signal=new AbortController().signal, presets=ctx.agentPresets;
  assert.equal(ctx.get('compaction'),undefined);
  assert.equal(presets.serviceFor(a,'nothing'),undefined);
  assert.equal(presets.serviceFor({id:'other',ctx:a.ctx},'compaction'),undefined);
  const c=presets.serviceFor(a,'compaction');
  assert.equal(await c.compactIfNeeded(a,'pressure',signal),null);
  assert.equal((await c.compactNow(a,signal,'command')).summarySeq,13);
  assert.equal((await c.compactRegion(9,3,a)).summarySeq,13);
  assert.throws(()=>c.compactNow(a,signal,'busy'),e=>e instanceof ManualCompactionError&&e.code==='busy');
  globalThis.compactionChecked=true;
}
"#,
        )
        .unwrap();
        let spec = JsPluginSpec::new("outside", "outside")
            .with_base_url(f.dir.path().join("cordis.yml").to_string_lossy());
        let outside = f.bridge.activate_plugin(&spec, &f.scope).await.unwrap().activation_id;
        completed(&f).await;
        assert_eq!(endpoint.frames.lock().unwrap().runs, [1, 2, 3].map(ticket));
        snapshot(&f, "2").await;
        let without = f
            .activate(
                "without.mjs",
                r#"
import assert from 'node:assert/strict';
export const inject=['agentPresets','agents'];
export function apply(ctx) {
  assert.equal(ctx.agentPresets.serviceFor(ctx.agents.get('mirror'),'compaction'),undefined);
}
"#,
            )
            .await;
        for id in [without, outside, root] {
            f.dispose(&id).await;
        }
        f.bridge.shutdown().await.unwrap();
    })
    .await;
}
