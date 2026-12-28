//! Optional services are published by a deployment, not by naming them in a
//! scope. Exercise real provider entrypoints; never launch a helper or a GPU.
use super::*;

const ABSENT: &str = r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  for (const name of ['sharedTexture', 'ssh', 'sidechat']) {
    assert.equal(ctx.get(name), undefined, name);
  }
}
"#;

// Use the same transport boundary as packages/ssh/ssh/tests/connection-disposal.spec.ts.
// No imports from child_process, fs, net or TLS reach the generated provider.
// Node strips the repository class's erasable TypeScript. Supply a parsed
// fixture configuration instead of importing Schemastery/Zod, and bind the
// class through the worker's own scoped registry. Keep start, request,
// connectStream (including the forward lifecycle) and disposal verbatim.
fn ssh_provider() -> String {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/ssh/ssh/src/index.ts"
    ));
    let class = source
        .find("export class SshConnection extends Service {")
        .unwrap();
    let schema = source.find("  static Config:").unwrap();
    let fields = source.find("  readonly ready:").unwrap();
    let platform = source.find("    if (process.platform").unwrap();
    let start = source.find("    this.ready = this.start()").unwrap();
    let provider = [
        SSH_TRANSPORT,
        &source[class..schema],
        &source[fields..platform],
        "    this.config = config\n",
        &source[start..],
    ]
    .concat();
    assert!(!provider.contains("import("));
    assert_eq!(
        provider
            .lines()
            .filter(|s| s.starts_with("import "))
            .count(),
        3
    );
    provider
}

const SSH_TRANSPORT: &str = r#"
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { PassThrough } from 'node:stream';
class Service {
  static init = Symbol.for('cordis.init');
  constructor(ctx, name) {
    this.ctx = ctx;
    Object.defineProperty(this, Symbol.for('cordis.tracker'), {value: {property: 'ctx'}});
    ctx.reflect.provide(name, this);
  }
}
const trace = globalThis.connectionTrace = {calls: [], controls: [], removed: [], stops: 0};
const mkdtemp = async () => '/virtual/master';
const join = (...parts) => parts.join('/');
const rm = async path => { trace.removed.push(path); };
function spawn() {
  const child = new EventEmitter();
  child.stderr = new PassThrough();
  child.stdin = new PassThrough();
  child.stdout = new PassThrough();
  let stopped = false;
  child.kill = () => {
    if (stopped) return;
    stopped = true;
    trace.stops++;
    queueMicrotask(() => child.emit('close'));
  };
  return child;
}
function execFile(_, args, options, callback) {
  options.signal.throwIfAborted();
  const child = new EventEmitter();
  trace.controls.push(args[args.indexOf('-O') + 1]);
  queueMicrotask(() => { callback(null); child.emit('close'); });
  return child;
}
function createConnection() {
  const stream = new PassThrough();
  queueMicrotask(() => stream.emit('connect'));
  return stream;
}
async function authenticateStream(stream, capability, _, signal) {
  signal.throwIfAborted();
  assert.equal(capability, 'fixture');
  return stream.pause();
}
const SSH_PROTOCOL_VERSION = 3;
const helloSchema = { parse(value) { assert.equal(value.protocol, 3); return value; } };
const z = { null: () => ({parse(value) { assert.equal(value, null); return value; }}) };
class SshRpcPeer extends EventEmitter {
  async request(method, params, result, signal) {
    signal?.throwIfAborted();
    trace.calls.push(method);
    if (method === 'hello') return result.parse({protocol: params.protocol, workspace: params.workspace,
      hash: 'a'.repeat(64), kind: 'executable', root: '/virtual/helper', executable: '/virtual/program'});
    if (method === 'close' || method === 'heartbeat') return result.parse(null);
    assert.equal(method, 'inspect');
    trace.signal = signal;
    return result.parse(params);
  }
  close() { trace.peerClosed = true; }
}
"#;

#[tokio::test]
async fn ssh_provider_lives_only_for_the_configured_scope() {
    isolated(
        "optional_hosts::ssh_provider_lives_only_for_the_configured_scope",
        async {
            let f = Fixture::new();
            let before = f.activate("absent.mjs", ABSENT).await;
            f.dispose(&before).await;
            let path = f.dir.path().join("connection.mts");
            fs::write(&path, ssh_provider()).unwrap();
            let spec = JsPluginSpec::new("connection", path.to_string_lossy()).with_config(json!({
                "host": "fixture", "helper": "/virtual/program", "helperHash": "a".repeat(64),
                "launch": { "kind": "executable" }, "workspace": "/virtual/workspace",
                "requestTimeoutMs": 10000, "maxFrameBytes": 4096, "maxPending": 8, "leaseMs": 30000
            }));
            let provider = f
                .bridge
                .activate_plugin(&spec, &f.scope)
                .await
                .unwrap()
                .activation_id;
            let consumer = f
                .activate(
                    "ssh-consumer.mjs",
                    r#"
import assert from 'node:assert/strict';
export const inject = ['ssh'];
export async function apply(ctx) {
  const ssh = ctx.ssh, trace = globalThis.connectionTrace;
  assert.equal(ctx.isolate('ssh').get('ssh'), undefined);
  assert.equal((await ssh.ready).workspace, '/virtual/workspace');
  assert.equal(ssh.ptcLaunch.executable, '/virtual/program');
  const schema = { parse(value) { assert.equal(typeof value.n, 'number'); return value.n; } };
  assert.equal(await ssh.request('inspect', {n: 7}, schema), 7);
  assert.ok(trace.signal instanceof AbortSignal);
  const control = new AbortController();
  assert.equal(await ssh.request('inspect', {n: 8}, schema, control.signal, true), 8);
  assert.equal(trace.signal, control.signal);
  control.abort(new Error('cancelled'));
  await assert.rejects(ssh.request('inspect', {}, schema, control.signal), /cancelled/);
  await assert.rejects(ssh.connectStream({path:'/elsewhere'}), /invalid stream path/);
  assert.deepEqual(trace.controls, []);
  const stream = await ssh.connectStream({path:'/virtual/helper/channel', capability:'fixture'});
  assert.ok(stream.isPaused());
  stream.write('frame');
  assert.equal(stream.read().toString(), 'frame');
  assert.deepEqual(trace.controls, ['forward']);
  trace.stream = stream;
  trace.ssh = ssh;
}
"#,
                )
                .await;
            f.dispose(&consumer).await;
            f.dispose(&provider).await;
            let check = f
                .activate(
                    "ssh-disposed.mjs",
                    r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  const t = globalThis.connectionTrace;
  assert.equal(ctx.get('ssh'), undefined);
  assert.equal(t.stream.destroyed, true);
  assert.equal(t.peerClosed, true);
  assert.equal(t.stops, 1);
  assert.ok(t.removed.includes('/virtual/master'));
  await assert.rejects(t.ssh.request('inspect', {}, {}), /closed/);
  await t.ssh.dispose();
  assert.deepEqual(t.calls.filter(op => op !== 'heartbeat'), ['hello','inspect','inspect','close']);
}
"#,
                )
                .await;
            f.dispose(&check).await;
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}

// The rc.4 package provides the shell's *client* bridge. It has no concrete
// Host claim implementation; this is not a GPU or native-sink transport test.
#[tokio::test]
#[ignore = "requires DSH_RC4_STAGE pointing to the local rc.4 package stage"]
async fn shared_texture_client_requires_a_shell_and_releases_its_listener() {
    isolated_stage(
        "optional_hosts::shared_texture_client_requires_a_shell_and_releases_its_listener",
        async {
            let stage = std::path::PathBuf::from(std::env::var_os("DSH_RC4_STAGE").unwrap());
            let source = fs::read_to_string(
                stage.join("node_modules/@deepseek-ai/dsh-shared-texture/src/client/index.ts"),
            )
            .unwrap();
            // Skip type-only imports and ambient declarations, not the entrypoint.
            let entry = &source[source.find("export function apply(").unwrap()..];
            let f = Fixture::new();
            let no_shell = f.activate("headless.mts", entry).await;
            let before = f.activate("headless-check.mjs", ABSENT).await;
            f.dispose(&before).await;
            f.dispose(&no_shell).await;
            let shell = f
                .activate(
                    "shell.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  const state = globalThis.textureState = {received: 0, released: 0};
  globalThis.dshDesktop = {textures: {onFrame(listener) {
    assert.equal(state.listener, undefined);
    state.listener = listener;
    return () => { state.listener = undefined; };
  }}};
  ctx.effect(() => () => { delete globalThis.dshDesktop; });
}
"#,
                )
                .await;
            let provider = f.activate("texture.mts", entry).await;
            let consumer = f
                .activate(
                    "texture-consumer.mjs",
                    r#"
import assert from 'node:assert/strict';
export const inject = ['sharedTexture'];
export function apply(ctx) {
  const state = globalThis.textureState;
  const frame = Object.freeze({width: 4});
  ctx.effect(() => ctx.sharedTexture.onFrame(lease => {
    assert.equal(lease.frame, frame);
    assert.equal(lease.metadata.page, 3);
    state.received++;
    lease.release();
  }));
  state.listener({frame, metadata: {page: 3}, release() { state.released++; }});
}
"#,
                )
                .await;
            f.dispose(&consumer).await;
            f.dispose(&provider).await;
            let check = f
                .activate(
                    "released.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  const state = globalThis.textureState;
  assert.equal(state.listener, undefined);
  assert.equal(state.received, 1);
  assert.equal(state.released, 1);
  assert.equal(ctx.get('sharedTexture'), undefined);
}
"#,
                )
                .await;
            f.dispose(&check).await;
            f.dispose(&shell).await;
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}
