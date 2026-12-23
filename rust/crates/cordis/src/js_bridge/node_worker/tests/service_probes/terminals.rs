//! The optional registry is a real worker service, not a browser RPC. Only
//! register a synthetic backend: no shell, PTY, OS signal or subprocess API.
use super::*;
use sha2::{Digest, Sha256};

// Supply Cordis registration, the string brand and the error base, not any
// registry methods. Service contributions belong to the calling fiber.
const BASE: &str = r#"
class Service {
  constructor(ctx, name) {
    this.ctx = ctx;
    this.name = name;
    Object.defineProperty(this, Symbol.for('cordis.tracker'), {value:{property:'ctx', associate:name}});
    ctx.reflect.provide(name, this);
  }
}
class HarnessError extends Error {
  constructor(message, code, options) { super(message, options); this.code = code; }
}
const brandString = value => value;
"#;

// Node strips type-only syntax in .mts. The repository copy predates the
// optional control field; the pinned rc.4 probe below checks that addition.
fn repository_registry() -> String {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/terminal/terminal/src/index.ts"
    ));
    let errors = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/terminal/terminal/src/error.ts"
    ));
    let errors = errors.split_once("import { HarnessError } from '@deepseek-ai/dsh-error'").unwrap().1
        .replace("readonly spawnError: unknown,", "spawnError: unknown,")
        .replace("readonly cleanupError: unknown,", "cleanupError: unknown,")
        .replace("this.name = 'TerminalBackendCleanupError'", "this.spawnError = spawnError; this.cleanupError = cleanupError; this.name = 'TerminalBackendCleanupError'");
    let registry = &source[source
        .find("export class TerminalSessionService extends Service")
        .unwrap()..];
    [BASE, &errors, registry].concat()
}

fn staged_registry() -> String {
    let dir = std::path::PathBuf::from(std::env::var_os("DSH_RC4_STAGE").unwrap())
        .join("node_modules/@deepseek-ai/dsh-terminal");
    let source = fs::read_to_string(dir.join("lib/index.js")).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(source.as_bytes())),
        "3e9585ded01bad8830d61fb999138c083032db6d8547bc822edc8d214d7bce8c",
        "review the changed registry before executing it"
    );
    // The three imports are Cordis, the error base and the identity brand.
    [BASE, source.splitn(4, '\n').nth(3).unwrap()].concat()
}

const BACKEND: &str = r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  const t = ctx.terminals;
  const state = globalThis.ptyAudit = {closed:[], holder:t, control:'agent'};
  assert.equal(t.ctx,ctx);
  assert.deepEqual(t.listBackends(), []);
  const backend = {
    type:'fixture',
    async spawn({owner, sessionId, name, signal}) {
      assert.equal(ctx.agents.get(owner.id),owner);
      if (name === 'pending') {
        state.pendingSignal = signal;
        return new Promise((_, reject) => signal.addEventListener('abort', () => reject(signal.reason), {once:true}));
      }
      const status = () => ({kind:'running'});
      return {
        motd:'fixture ready', status,
        get control() { return state.control; },
        startSend({text, submit}) {
          assert.equal(submit,true);
          const result = Promise.withResolvers();
          let active = true;
          return {
            done:result.promise, readOutput:() => ({delta:text,truncated:false}),
            cancel() {
              if (!active) return false;
              active=false;
              result.resolve({viewport:text,waitReason:'inferred_idle',sessionStatus:status(),truncated:false});
              return true;
            },
          };
        },
        read:({offset}) => ({text:'sample',totalLines:1,lineBegin:offset,lineEnd:1,truncated:false}),
        async signal(value) { assert.equal(value,'SIGINT'); return {delivered:true,targetPgid:7}; },
        async close(reason) { state.closed.push([sessionId,reason]); },
      };
    },
  };
  t.registerBackend(backend);
  assert.throws(() => t.registerBackend(backend), {code:'DUPLICATE_BACKEND'});
  const remove = t.registerBackend({...backend,type:'temporary'});
  assert.deepEqual(t.listBackends(),['fixture','temporary']);
  remove(); remove();
}
"#;

const CONSUMER: &str = r#"
import assert from 'node:assert/strict';
export async function apply(ctx, config) {
  const t = ctx.get('terminals'), audit = globalThis.ptyAudit;
  const a = audit.owner = ctx.agents.get('owner'), b = ctx.agents.get('other');
  assert.equal(a.id,'owner'); assert.equal(b.id,'other');
  assert.deepEqual(t.listBackends(),['fixture']);
  const request = {type:'fixture',name:'same'};
  await assert.rejects(t.spawn({id:a.id}, request), {code:'OWNER_NOT_LIVE'});
  await assert.rejects(t.spawn(a,{type:'absent'}), {code:'NO_BACKEND'});
  const first = await t.spawn(a, request), id = audit.first = first.sessionId;
  assert.equal(first.motd,'fixture ready');
  assert.equal(t.hasOwnerActivity(a),true);
  assert.equal(t.hasOwnerActivity(b),false);
  if (audit.rc4) {
    assert.equal(first.control,'agent');
    audit.control='user'; assert.equal(t.list(a)[0].control,'user'); audit.control='agent';
  }
  await assert.rejects(t.spawn(a,request), {code:'DUPLICATE_NAME'});
  assert.throws(() => t.read(b,id), {code:'FOREIGN_SESSION'});
  const {sessionId:second} = await t.spawn(b,request);
  assert.deepEqual(t.list(b).map(r => r.sessionId),[second]);
  assert.equal(t.read(a,id,{offset:0}).text,'sample');
  assert.deepEqual(await t.signal(a,id,'SIGINT'), {delivered:true,targetPgid:7});
  const send = t.startSend(a,id,{text:'synthetic',submit:true});
  assert.throws(() => t.startSend(a,id,{}), {code:'SEND_ACTIVE'});
  assert.deepEqual(send.readOutput(),{delta:'synthetic',truncated:false});
  assert.equal(send.cancel(),true); assert.equal(send.cancel(),false);
  assert.equal((await send.done).viewport,'synthetic');
  assert.deepEqual(await Promise.all([t.kill(b,second),t.kill(b,second)]), [true,false]);
  assert.equal(t.hasOwnerActivity(b),false);
  assert.deepEqual(audit.closed,[[second,'model request']]);
  audit.remaining = (await t.spawn(b,request)).sessionId;
  const pending = {type:'fixture',name:'pending'};
  audit.rejected = assert.rejects(t.spawn(a,pending), {code:'OWNER_NOT_LIVE'});
  assert.equal(audit.pendingSignal.aborted,false);
  await assert.rejects(t.spawn(a,pending), {code:'DUPLICATE_NAME'});
  assert.deepEqual(t.list(a).map(r => r.sessionId),[id]);
}
"#;

async fn exercise(file: &str, source: String, rc4: bool) {
    let mut f = Fixture::new();
    f.scope.service_names.push("agents".into());
    f.scope
        .isolation_realms
        .insert("terminals".into(), "optional-persistent-terminals".into());
    let provider = f.activate(file, &source).await;
    let backend = f.activate("memory.mjs", BACKEND).await;
    f.bridge
        .push_event("agents/snapshot", json!([{"id":"owner"},{"id":"other"}]))
        .await;
    let consumer = f
        .activate(
            "consumer.mjs",
            &format!("globalThis.ptyAudit.rc4 = {rc4};\n{CONSUMER}"),
        )
        .await;
    f.scope
        .isolation_realms
        .insert("terminals".into(), "elsewhere".into());
    let outside = f
        .activate(
            "outside.mjs",
            r#"
import assert from 'node:assert/strict';
export function apply(ctx) { assert.equal(ctx.get('terminals'),undefined); }
"#,
        )
        .await;
    f.scope
        .isolation_realms
        .insert("terminals".into(), "optional-persistent-terminals".into());
    f.bridge
        .push_event("agents/snapshot", json!([{"id":"other"}]))
        .await;
    let retired = f
        .activate(
            "retired.mjs",
            r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const a = globalThis.ptyAudit;
  assert.equal(ctx.agents.get('owner'),undefined);
  assert.equal(a.pendingSignal.aborted,true);
  await a.rejected;
  assert.deepEqual(a.closed.slice(1),[[a.first,'PTY owner disposed']]);
  assert.equal(ctx.terminals.hasOwnerActivity(a.owner),false);
  assert.equal(ctx.terminals.hasOwnerActivity(ctx.agents.get('other')),true);
  await assert.rejects(ctx.terminals.spawn(a.owner,{type:'fixture'}), {code:'OWNER_NOT_LIVE'});
}
"#,
        )
        .await;
    for id in [&retired, &outside, &consumer, &backend] {
        f.dispose(id).await;
    }
    let detached = f
        .activate(
            "detached.mjs",
            r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.deepEqual(ctx.terminals.listBackends(),[]);
  assert.equal(ctx.terminals.list(ctx.agents.get('other')).length,1);
}
"#,
        )
        .await;
    f.dispose(&detached).await;
    f.dispose(&provider).await;
    let gone = f.activate("gone.mjs",r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const a=globalThis.ptyAudit;
  assert.equal(ctx.get('terminals'),undefined);
  assert.deepEqual(a.closed.slice(2),[[a.remaining,'PTY service disposed']]);
  await assert.rejects(a.holder.spawn(ctx.agents.get('other'),{type:'fixture'}),{code:'SERVICE_DISPOSING'});
}
"#).await;
    f.dispose(&gone).await;
    f.bridge.shutdown().await.unwrap();
}

#[tokio::test]
async fn scoped_registry_retires_pending_and_live_sessions() {
    isolated(
        "terminals::scoped_registry_retires_pending_and_live_sessions",
        async {
            exercise("registry.mts", repository_registry(), false).await;
        },
    )
    .await;
}

#[tokio::test]
#[ignore = "requires explicit trusted offline rc.4 stage at DSH_RC4_STAGE"]
async fn rc4_registry_snapshots_current_control() {
    isolated_stage("terminals::rc4_registry_snapshots_current_control", async {
        exercise("registry.mjs", staged_registry(), true).await;
    })
    .await;
}
