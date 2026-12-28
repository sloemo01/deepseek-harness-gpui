//! Optional rc.4 compatibility probes, not production service registration.
//! Run explicitly with DSH_RC4_STAGE pointing to the package staging root.
//! Execute only the pinned read/decision/exclusion methods. In particular no
//! plugin loader, domain open, cache write, resume, host facts or transport.
use super::*;
use sha2::{Digest, Sha256};

fn slices(package: &str, source: &str, ranges: &[(usize, usize)], digest: &str) -> String {
    let root =
        std::path::PathBuf::from(std::env::var_os("DSH_RC4_STAGE").expect("set DSH_RC4_STAGE"));
    assert!(root.is_absolute());
    let path = root
        .join("node_modules/@deepseek-ai")
        .join(package)
        .join("src")
        .join(source);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let lines = text.lines().collect::<Vec<_>>();
    let mut body = String::new();
    for &(first, last) in ranges {
        for line in &lines[first - 1..last] {
            body.push_str(line);
            body.push('\n');
        }
    }
    assert_eq!(
        format!("{:x}", Sha256::digest(body.as_bytes())),
        digest,
        "{package} changed: review selection before executing any excerpt"
    );
    body
}

fn providers() -> String {
    let offset = slices(
        "dsh-session",
        "types.ts",
        &[(57, 62)],
        "b4bf86903b6b9fb55fefff4e9d378c5fbd2507304e22db81d5453d51a79eb8cb",
    );
    let cache = slices(
        "dsh-session-projection-cache",
        "index.ts",
        &[
            (155, 159),
            (169, 171),
            (189, 197),
            (326, 330),
            (334, 341),
            (344, 353),
            (364, 367),
            (375, 378),
            (388, 395),
            (398, 405),
        ],
        "f7c2ae05e6841cd64ea0ba0552bbbd1e7c708b56ffe89f6d7b2d96af8cbca608",
    );
    let decision = slices(
        "dsh-session-auto-resume",
        "index.ts",
        &[
            (176, 195),
            (205, 225),
            (275, 285),
            (383, 394),
            (397, 400),
            (407, 418),
            (425, 427),
            (433, 447),
            (449, 455),
        ],
        "b12fe3b1126401ef96776873444f3659f723a092f86d7f05d97aa57b5aa2e070",
    );
    let exclusions = slices(
        "dsh-session-log-deepseek",
        "index.ts",
        &[(237, 252), (326, 333)],
        "e0aa21cbe90a0e91a011cff99c8c3e2146d46c84a850a63e9e7b4d6b49210962",
    );
    let (reads, identities) = cache.split_once("function lifecycleIdentityOf").unwrap();
    let (prepare, register) = exclusions.split_once("  registerExclusion(").unwrap();
    PROVIDERS
        .replace("// OFFSET", &offset)
        .replace("// CHECKPOINT_READS", reads)
        .replace(
            "// IDENTITIES",
            &format!("function lifecycleIdentityOf{identities}"),
        )
        .replace("// DECISIONS", &decision)
        .replace("// ELIGIBILITY", prepare)
        .replace("// EXCLUSIONS", &format!("  registerExclusion({register}"))
}

const PROVIDERS: &str = r#"
import assert from 'node:assert/strict';
const brandNumber = n => n, brandString = s => s;
// OFFSET
// IDENTITIES
class ReadCache {
  // CHECKPOINT_READS
}
class Decisions {
  // DECISIONS
}
class Exclusions {
  [Symbol.for('cordis.tracker')] = {property:'ctx'};
  exclusions = new Set();
  constructor(ctx, config) {
    this.ctx = ctx;
    const customEndpoints = new Set();
    // ELIGIBILITY
        // Stop at the first instruction after eligibility, before reading
        // even a synthetic log. No producer or accept callback is installed.
        throw new Error('fixture: reached log-read boundary');
      }
    });
  }
  // EXCLUSIONS
}
export function apply(ctx) {
  const header = {version:4, id:'a', createdAt:10, cwd:'/synthetic', isSeeded:true};
  const rows = {count:{ver:2,seq:3,val:4}};
  const record = {identity:{formatVersion:4,createdAt:10,cwd:'/synthetic',isSeeded:true,inheritedEventCount:2},rows};
  const cache = new ReadCache();
  cache.table = {get: id => id === 'a' ? record : undefined};
  const failed = {sessionId:'old',status:'failed'};
  const pending = {sessionId:'pending',status:'awaiting-decision'};
  const earlier = new Map([['prior',{startedAt:2,items:[failed]}]]);
  const tables = {running:new Map([['pending',{awaitingDecision:true}]]), runs:new Map(earlier)};
  const decisions = Object.assign(new Decisions(), {
    domain:{table:name => tables[name]}, config:{concurrency:1}, runId:'test', startedAt:3,
    stopping:false, queue:[], workers:new Set(), writes:Promise.resolve(), listeners:new Set(), earlier,
    items:new Map([[failed.sessionId,failed],[pending.sessionId,pending]]),
    view:{previousRun:'unsettled',selectionLimit:10},
    resume(){assert.fail('resume must never be entered');},
  });
  decisions.publish();
  const state = globalThis.sessionProbe = {header,record,rows,tables,decisions,calls:[],enabled:true};
  const log = new Exclusions({
    sessions:{get:id=>id==='a'?{id}:undefined},
    deepseekLlmApiExtensions:{register(field, extension){
      assert.equal(field,'dsh_session_log'); state.prepare = extension.prepare;
    }}
  },{enabled:{get:()=>state.enabled}});
  ctx.reflect.provide('sessionProjectionCache',cache);
  ctx.reflect.provide('sessionAutoResume',decisions);
  ctx.reflect.provide('sessionLogDeepSeek',log);
}
"#;

const CONSUMER: &str = r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const p=globalThis.sessionProbe;
  const {header,record,rows}=p;
  const cache=ctx.sessionProjectionCache;
  const data={header,inheritedEventCount:2};
  assert.deepEqual(cache.checkpointRowsFor(data),rows);
  assert.equal(cache.checkpointRowsFor({...data,inheritedEventCount:1}),undefined);
  assert.deepEqual(cache.checkpointRowsForHeader(header),rows);
  for(const change of [{id:'other'},{cwd:'/other'},{createdAt:11},{isSeeded:false}]) {
    const other={...header,...change};
    assert.equal(cache.checkpointRowsFor({header:other,inheritedEventCount:other.isSeeded?2:0}),undefined);
    assert.equal(cache.checkpointRowsForHeader(other,{acceptLowerFormatVersion:true}),undefined);
  }
  assert.throws(()=>cache.checkpointRowsFor({header:{...header,isSeeded:false},inheritedEventCount:1}),/unseeded/);
  for(const version of [3,undefined,5]) {
    record.identity.formatVersion=version;
    assert.equal(cache.checkpointRowsFor(data),undefined);
    assert.equal(cache.checkpointRowsForHeader(header),undefined);
    assert.deepEqual(cache.checkpointRowsForHeader(header,{acceptLowerFormatVersion:true}),version===5?undefined:rows);
  }
  const stop=new AbortController();
  const service=ctx.sessionAutoResume;
  const stream=service.watch(stop.signal);
  const initial=(await stream.next()).value;
  assert.deepEqual(initial.items.map(i=>i.sessionId),['old','pending']);
  assert.equal(initial.earlierRuns[0].runId,'prior');
  const changed=stream.next();
  service.decide({resume:[],dismiss:['old','pending','missing'],acknowledge:['prior']});
  const next=(await changed).value;
  assert.deepEqual(next.items,[]);assert.deepEqual(next.earlierRuns,[]);
  await p.decisions.writes;
  assert.equal(p.tables.running.size,0);assert.equal(p.tables.runs.size,0);
  assert.equal(p.decisions.workers.size,0);assert.equal(p.decisions.queue.length,0);
  const waiting=stream.next();stop.abort();assert.equal((await waiting).done,true);
  assert.equal(p.decisions.listeners.size,0);
  const log=ctx.sessionLogDeepSeek;
  const request=p.request={hostname:'api.deepseek.com.',sessionId:'a',purpose:'fixture'};
  const release=log.registerExclusion(info=>{p.calls.push(info);return true;});
  assert.equal(typeof release,'function');
  p.enabled=false;assert.equal(await p.prepare(request),undefined);p.enabled=true;
  assert.equal(await p.prepare({...request,hostname:'notdeepseek.com'}),undefined);
  assert.equal(await p.prepare({...request,sessionId:'missing'}),undefined);
  assert.deepEqual(p.calls,[]);
  assert.equal(await p.prepare(request),undefined);
  assert.deepEqual(p.calls,[{sessionId:'a',purpose:'fixture'}]);
  await release();
  await assert.rejects(p.prepare(request),/fixture: reached log-read boundary/);
  const throwing=log.registerExclusion(()=>{throw new Error('fixture exclusion refused');});
  await assert.rejects(p.prepare(request),/fixture exclusion refused/);await throwing();
  log.registerExclusion(()=>true);
  assert.equal(await p.prepare(request),undefined);
  p.checked=true;
}
"#;

const AFTER_RELEASE: &str = r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const p=globalThis.sessionProbe;
  assert.equal(p.checked,true);
  await assert.rejects(p.prepare(p.request),/fixture: reached log-read boundary/);
  p.released=true;
}
"#;

#[tokio::test]
#[ignore = "requires explicit DSH_RC4_STAGE containing the reviewed rc.4 sources"]
async fn session_providers_are_callable_without_real_storage() {
    isolated_stage(
        "session_services::session_providers_are_callable_without_real_storage",
        async {
            let source = providers();
            let f = Fixture::new();
            let provider = f.activate("providers.mts", &source).await;
            let consumer = f.activate("consumer.mjs", CONSUMER).await;
            f.dispose(&consumer).await;
            let after = f.activate("after.mjs", AFTER_RELEASE).await;
            assert_eq!(
                f.bridge
                    .eval_expression("globalThis.sessionProbe.released", &f.scope)
                    .await
                    .unwrap(),
                EvalValue::Value(json!(true))
            );
            f.dispose(&after).await;
            f.dispose(&provider).await;
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}
