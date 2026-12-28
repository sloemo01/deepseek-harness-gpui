//! Opt-in compatibility probe, not a production service registration. Supply
//! DSH_RC4_STAGE pointing to the trusted rc.4 staging root and run with --ignored.
//! The worker sees only the two service bodies, never the provider package,
//! application profile, a playback device or a real synthesis transport.

use super::*;

// These two rc.4 entry points bundle their pure helper functions (including
// segmenting Markdown). Remove only framework imports, schema declarations and
// the default exports. Fail on a changed module boundary rather than loading
// dependencies from a staged node_modules tree into the worker.
fn service_body(package: &str, imports: &str, exports: &str) -> String {
    let root = std::path::PathBuf::from(std::env::var_os("DSH_RC4_STAGE").unwrap());
    assert!(root.is_absolute());
    let dir = root.join("node_modules/@deepseek-ai").join(package);
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("package.json")).unwrap()).unwrap();
    assert_eq!(manifest["version"], "0.3.0-rc.4");
    let src = fs::read_to_string(dir.join("lib/index.js")).unwrap();
    let body = src
        .strip_prefix(imports)
        .unwrap()
        .trim_end()
        .strip_suffix(exports)
        .unwrap();
    assert!(
        !body
            .lines()
            .any(|line| line.trim_start().starts_with("import "))
    );
    let (before, config) = body.split_once("static Config = z.object({").unwrap();
    let (_, after) = config.split_once("});").unwrap();
    format!("{before}{after}")
}

fn owners() -> String {
    let tts = service_body(
        "dsh-text-to-speech",
        "import { Service } from \"@deepseek-ai/cordis\";\nimport z from \"@deepseek-ai/schemastery\";\n",
        "export { SpeechSynthesisError, TextToSpeech as default };",
    );
    let reader = service_body(
        "dsh-read-aloud",
        concat!(
            "import z from \"@deepseek-ai/schemastery\";\n",
            "import { SpeechSynthesisError } from \"@deepseek-ai/dsh-text-to-speech\";\n",
            "import { Remote, RemoteError, TypertRemoteService } from \"@deepseek-ai/dsh-typert-protocol\";\n",
        ),
        "export { ReadAloudController as default };",
    );
    // Direct Cordis calls; the gateway's decorators and access checks are not
    // under test. Both original classes publish through the worker registry.
    [
        r#"
class Service {
  constructor(ctx, name) { this.ctx = ctx; ctx.reflect.provide(name, this); }
}
const TypertRemoteService = Service;
function Remote(...args) { if (args.length === 1) return () => undefined; }
class RemoteError extends Error {
  constructor(code, message, details) { super(message); this.code = code; this.details = details; }
}
"#,
        &tts,
        &reader,
        r#"
export function apply(ctx) {
  const state = globalThis.speechProbe = { calls: [], updates: [], closed: 0 };
  ctx.provide('settings', { async update(id, patch) {
    state.updates.push({ id, patch });
    state.voice = patch.voice;
    ctx.emit('loader/volatile-update');
  }});
  ctx.provide('sessions', { get() { return undefined; } });
  ctx.provide('sessionPersistence', {
    async stat(id) { if (id === 'fixture') return { eventCount: 1 }; },
    async open(id, mode) {
      if (id !== 'fixture' || mode !== 'read') throw new Error('unexpected storage access');
      return {
        async read(from, count, {signal}) {
          signal.throwIfAborted();
          const message = { id: 'm', content: [{type:'text', text:'Synthetic reply.'}] };
          return {events:[{type:'assistant/message', seq:0, data:{message}}].slice(from, from + count)};
        },
        async [Symbol.asyncDispose]() { state.closed++; },
      };
    },
  });
  new TextToSpeech(ctx, { defaultProvider:'fixture', voice:{ get: () => state.voice } });
  new ReadAloudController(ctx, { segmentSeconds:30, dispatchBelowSeconds:15 });
}
"#,
    ].join("\n")
}

const PROVIDER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['textToSpeech'];
export function apply(ctx) {
  const state = globalThis.speechProbe;
  const provider = {
    info: { id:'fixture', voices:['one','two'], maxCharacters:64, audio:{sampleRate:8000} },
    availability: {
      snapshot: () => ({phase:state.phase ?? 'ready'}),
      subscribe(f) { state.changed = f; return () => { state.changed = undefined; }; },
    },
    async *synthesize(request, signal) {
      signal.throwIfAborted();
      state.calls.push(request);
      yield Uint8Array.of(1);
      yield Uint8Array.of(2, 3, 4, 5);
    },
  };
  const dispose = ctx.textToSpeech.register(provider);
  ctx.effect(() => dispose);
  assert.throws(() => ctx.textToSpeech.register(provider), /already registered/);
}
"#;

const CONSUMER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['textToSpeech', 'readAloud'];
export async function apply(ctx) {
  const state = globalThis.speechProbe;
  const tts = ctx.textToSpeech, reader = ctx.readAloud;
  const lifetime = new AbortController(), signal = lifetime.signal;
  const snapshots = tts.follow(signal), statuses = reader.follow(signal);
  assert.deepEqual((await snapshots.next()).value, tts.snapshot());
  assert.equal((await statuses.next()).value.state, 'ready');
  state.phase = 'unavailable'; state.changed();
  assert.equal((await statuses.next()).value.state, 'sign-in-required');
  state.phase = 'ready'; state.changed();
  const pinned = state.pinned = tts.resolve({ text:'pinned' });
  assert.equal(pinned.voice, 'one');
  assert.throws(() => tts.resolve({text:'a'.repeat(65)}), /at most/);
  await assert.rejects(tts.configure({voice:'missing'}), /offers no voice/);
  await reader.configure({voice:'two'});
  assert.equal(state.updates.length, 1);
  assert.deepEqual(state.updates[0].patch, {voice:'two'});
  assert.equal((await snapshots.next()).value.providers[0].voice, 'two');
  assert.equal((await statuses.next()).value.synthesis.voice, 'two');
  const target = {sessionId:'fixture', messageId:'m'};
  const plan = await reader.plan(target, signal);
  assert.equal(plan.voice, 'two');
  assert.equal(plan.dispatchBelowMs, 15000);
  assert.equal(plan.segments.length, 1);
  const request = {...target, ...plan.segments[0], seq:plan.seq, voice:plan.voice};
  await assert.rejects(reader.synthesize({...request,end:999}, signal).next(), {code:'readAloud/stale-plan'});
  assert.equal(state.calls.length, 0);
  const frames = async stream => {
    const items = [];
    for await (const frame of stream) items.push(frame.pcm);
    assert.deepEqual(items, ['AQIDBA==']); // odd final byte discarded; no playback
  };
  await frames(reader.synthesize(request, signal));
  assert.equal(state.closed, 3);
  await frames(reader.sample({language:'en',voice:'one'}, signal));
  const chunks = tts.synthesize(pinned, signal);
  assert.deepEqual((await chunks.next()).value, Uint8Array.of(1));
  assert.deepEqual(state.calls.map(c => c.voice), ['two','one','one']);
  assert.equal(state.calls[0].text, 'Synthetic reply.');
  assert.equal(state.calls[1].text, 'Hello, this is how read aloud sounds.');
  lifetime.abort();
  await assert.rejects(chunks.next(), {name:'AbortError'});
  assert.equal((await snapshots.next()).done, true);
  assert.equal((await statuses.next()).done, true);
  state.complete = true;
}
"#;

#[tokio::test]
#[ignore = "needs an explicit trusted DSH_RC4_STAGE; no real provider or playback"]
async fn rc4_speech_services_use_only_synthetic_voices() {
    isolated_stage("speech::rc4_speech_services_use_only_synthetic_voices", async {
        let f = Fixture::new();
        let owners = f.activate("speech-owners.mjs", &owners()).await;
        let provider = f.activate("synthetic.mjs", PROVIDER).await;
        let consumer = f.activate("listener.mjs", CONSUMER).await;
        f.dispose(&consumer).await;
        f.dispose(&provider).await;
        let check = f.activate("withdrawn.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  const state = globalThis.speechProbe;
  assert.equal(state.complete, true);
  assert.equal(state.changed, undefined);
  assert.deepEqual(ctx.textToSpeech.snapshot().providers, []);
  assert.throws(() => ctx.textToSpeech.synthesize(state.pinned, new AbortController().signal), /no longer registered/);
  state.withdrawn = true;
}
"#).await;
        assert_eq!(f.bridge.eval_expression("globalThis.speechProbe.withdrawn", &f.scope).await.unwrap(), EvalValue::Value(json!(true)));
        f.dispose(&check).await;
        f.dispose(&owners).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}
