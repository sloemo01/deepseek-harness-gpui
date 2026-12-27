//! Optional oracle test: execute pinned rc.4 method bodies, not whole packages.
//! No bundle composition, host discovery, transport provider or daemon is loaded.
use super::*;
use crate::js_bridge::{JsRemoteCall, JsRemoteParameter, JsRemoteReply, JsRemoteRequest};
use std::path::PathBuf;

use sha2::{Digest, Sha256};

// The stage does not carry a complete transitive JS dependency tree. Pin just
// the audited methods and supply inert service bases, error shapes and maps.
// Nothing from the package (including initialization code) is imported.
fn methods(package: &str, ranges: &[(usize, usize)], expected: &str) -> String {
    let root =
        PathBuf::from(std::env::var_os("DSH_RC4_STAGE").expect("explicit offline rc.4 stage"));
    assert!(root.is_absolute());
    let dir = root.join("node_modules/@deepseek-ai").join(package);
    let manifest: Value =
        serde_json::from_slice(&fs::read(dir.join("package.json")).unwrap()).unwrap();
    assert_eq!(manifest["name"], format!("@deepseek-ai/{package}"));
    assert_eq!(manifest["version"], "0.3.0-rc.4");
    let source = fs::read_to_string(dir.join("lib/index.js")).unwrap();
    let lines = source.lines().collect::<Vec<_>>();
    let mut body = String::new();
    for &(first, last) in ranges {
        for line in &lines[first - 1..last] {
            body.push_str(line);
            body.push('\n');
        }
    }
    assert_eq!(
        format!("{:x}", Sha256::digest(body.as_bytes())),
        expected,
        "{package}: review changed provider methods before executing them"
    );
    body
}

fn registry_source() -> String {
    let registry = methods(
        "dsh-exec-host",
        &[(1326, 1389), (1453, 1466), (1812, 1814)],
        "38ccedc4b4f77c378a0f8a59d733e44ec210174cf896eacb96c3b99bea730f77",
    );
    let (body, error) = registry.split_once("function unreachable").unwrap();
    [
        r#"
const asError = error => error;
class ExecHostError extends Error {
  constructor(message, code, options) { super(message, options); this.code = code; }
}
export default class ExecHostRegistry {
  registrations = new Map();
  connections = new Map();
  copyConnections = new Map();
  constructor(ctx) {
    this.ctx = ctx;
    Object.defineProperty(this, Symbol.for('cordis.tracker'), {value:{property:'ctx'}});
    ctx.reflect.provide('execHosts', this);
  }
  connected() { globalThis.execAudit.opens++; throw new Error('connection forbidden'); }
"#,
        body,
        "}\nfunction unreachable",
        error,
    ]
    .concat()
}

fn option_source() -> String {
    let body = methods(
        "dsh-client-ui-exec-host",
        &[(239, 358)],
        "55a4fb6a6666b5aa291a14287a8311fc933581fa4561a76421d18f3bafc32942",
    );
    [
        SERVICE_BASE,
        r#"
class RemoteError extends Error {
  constructor(code, message, details) {
    super(message); this.code = code; this.details = details; this.isDSHRemoteError = true;
  }
}
export default class ExecHostOptionService extends TypertRemoteService {
  constructor(ctx) { super(ctx, 'execHostOption'); this.host = ctx; }
  filesOf() { globalThis.execAudit.opens++; throw new Error('filesystem forbidden'); }
"#,
        &body,
        "}\n",
    ]
    .concat()
}

async fn call(
    f: &Fixture,
    method: &str,
    args: Vec<Value>,
    parameters: Vec<JsRemoteParameter>,
) -> JsRemoteReply {
    f.bridge
        .invoke_remote(JsRemoteRequest::Call(JsRemoteCall {
            service_key: "execHostOption".into(),
            namespace: "execHostOption".into(),
            method: method.into(),
            args,
            parameters,
            cancellation: true,
            invocation_id: format!("disconnected-{method}"),
        }))
        .await
        .unwrap()
}

fn refused(reply: JsRemoteReply, expected: &str, payload: Value) {
    let JsRemoteReply::Failure { code, details, .. } = reply else {
        panic!("expected a typed refusal from execHostOption, got {reply:?}");
    };
    assert_eq!(code, expected);
    assert_eq!(Value::Object(details), payload);
}

// A separate listener outlives both the registration and the consumer.
const OBSERVER: &str = r#"
export function apply(ctx) {
  const audit = globalThis.execAudit = {opens: 0, changes: 0, writes: 0};
  ctx.on('exec-hosts/change', () => { audit.changes++; });
}
"#;

const REGISTRAR: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['execHosts'];
export function apply(ctx) {
  const registry = ctx.execHosts;
  assert.deepEqual(registry.list(), []);
  const info = {handle: 'fixture/opaque', displayName: 'Disconnected'};
  const audit = globalThis.execAudit;
  const transport = { async open() { audit.opens++; throw new Error('transport forbidden'); } };
  const withdraw = registry.register(info, transport);
  assert.equal(audit.changes, 1);
  assert.throws(() => registry.register(info, transport), /already registered/);
  assert.deepEqual(registry.get(info.handle), info);
  assert.deepEqual(registry.list(), [info]);
  ctx.effect(() => () => {
    withdraw(); withdraw();
    assert.deepEqual(registry.list(), []);
    assert.throws(() => registry.get(info.handle), {code:'EXEC_HOST_UNREACHABLE'});
  });
}
"#;

const CONSUMER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['execHosts', 'execHostOption', 'tools'];
export async function apply(ctx) {
  const registry = ctx.execHosts, option = ctx.execHostOption;
  const audit = globalThis.execAudit;
  const session = {id:'fixture-session', append() { audit.writes++; throw new Error('write forbidden'); }};
  const handle = 'fixture/opaque';
  assert.deepEqual(registry.list(), [{handle, displayName:'Disconnected'}]);
  assert.equal(typeof ctx.tools.register, 'function');
  assert.equal(ctx.tools.setHosts, undefined);
  assert.equal(ctx.get('toolExecHosts'), undefined);
  assert.equal(option.typertRemote.namespace, 'execHostOption');
  const reason = new Error('cancelled before dispatch');
  const signal = AbortSignal.abort(reason);
  for (const pending of [
    () => registry.capabilities(handle, {signal}),
    () => option.state(session, signal),
    () => option.setSelection(session, handle, '/fixture', signal),
    () => option.clearSelection(session, signal),
  ]) await assert.rejects(pending, error => error === reason);
  const live = new AbortController().signal;
  assert.deepEqual(await option.state(session, live), {hosts:[], selection:null});
  await assert.rejects(option.setSelection(session, handle, '/fixture', live),
    {code:'execHostOption/unavailable', details:{host:handle}});
  await assert.rejects(option.clearSelection(session, live),
    {code:'execHostOption/unavailable', details:{host:null}});
  assert.deepEqual(audit, {opens:0, changes:1, writes:0});
}
"#;

#[tokio::test]
#[ignore = "requires DSH_RC4_STAGE pointing to a trusted offline rc.4 stage"]
async fn original_execution_services_remain_disconnected() {
    use JsRemoteParameter::{Json, Optional, Session};
    isolated_stage(
        "exec_hosts::original_execution_services_remain_disconnected",
        async {
            let mut f = Fixture::new();
            f.scope.service_names.push("tools".into());
            let registry = f.activate("registry.mjs", &registry_source()).await;
            let option = f.activate("option.mjs", &option_source()).await;
            let observer = f.activate("execution-observer.mjs", OBSERVER).await;
            let owner = f.activate("execution-registration.mjs", REGISTRAR).await;
            let consumer = f.activate("execution-consumer.mjs", CONSUMER).await;
            let session = json!("fixture-session");
            let handle = json!("fixture/opaque");
            let state = JsRemoteReply::Ok {
                value: json!({"hosts":[], "selection":null}),
            };
            assert_eq!(
                call(&f, "state", vec![session.clone()], vec![Session]).await,
                state
            );
            refused(
                call(
                    &f,
                    "listDirectories",
                    vec![json!("absent"), Value::Null],
                    vec![Json, Optional],
                )
                .await,
                "execHostOption/unknown-host",
                json!({"handle":"absent"}),
            );
            refused(
                call(
                    &f,
                    "setSelection",
                    vec![session.clone(), handle.clone(), json!("/fixture")],
                    vec![Session, Json, Json],
                )
                .await,
                "execHostOption/unavailable",
                json!({"host":handle}),
            );
            refused(
                call(&f, "clearSelection", vec![session.clone()], vec![Session]).await,
                "execHostOption/unavailable",
                json!({"host":null}),
            );
            assert_eq!(
                call(&f, "state", vec![session.clone()], vec![Session]).await,
                state
            );
            f.dispose(&consumer).await;
            f.dispose(&owner).await;
            assert_eq!(
                f.bridge
                    .eval_expression("globalThis.execAudit", &f.scope)
                    .await
                    .unwrap(),
                EvalValue::Value(json!({"changes":2, "opens":0,"writes":0}))
            );
            refused(
                call(
                    &f,
                    "listDirectories",
                    vec![handle.clone(), Value::Null],
                    vec![Json, Optional],
                )
                .await,
                "execHostOption/unknown-host",
                json!({"handle":handle}),
            );
            f.dispose(&observer).await;
            f.dispose(&registry).await;
            refused(
                call(
                    &f,
                    "listDirectories",
                    vec![handle.clone(), Value::Null],
                    vec![Json, Optional],
                )
                .await,
                "execHostOption/unavailable",
                json!({"host":handle}),
            );
            f.dispose(&option).await;
            assert!(
                matches!(call(&f, "state", vec![session], vec![Session]).await,
            JsRemoteReply::Unavailable { reason, .. } if reason == "service")
            );
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}
