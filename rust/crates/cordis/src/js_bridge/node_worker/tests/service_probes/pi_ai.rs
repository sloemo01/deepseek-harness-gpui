//! Oracle-only proof: exercise the actual rc.4 registry and its calling fibers.
//! This does NOT install a native ledger or prove native adapter refresh. Live
//! remounts need generation-safe ownership and paired route/directory rollback.
//! A production loader must also exclude sensitive row config from its bulk
//! entry-config response. This fixture supplies no config and makes no such pull.
use super::*;
use sha2::{Digest, Sha256};

// Read only the reviewed registry slice. Never import the adapter, its catalog,
// settings or discovery code. Match the published file before executing JS.
fn registry() -> String {
    use std::io::{BufRead, BufReader};
    let root = std::path::PathBuf::from(std::env::var_os("DSH_RC4_STAGE").unwrap());
    let path = root.join("node_modules/@deepseek-ai/dsh-llm-pi-ai/lib/index.js");
    let mut source = String::new();
    for line in BufReader::new(fs::File::open(path).unwrap())
        .lines()
        .skip(3216)
        .take(147)
    {
        source.push_str(&line.unwrap());
        source.push('\n');
    }
    assert_eq!(
        format!("{:x}", Sha256::digest(source.as_bytes())),
        "4d1c31bc8b26ef2336e05ba572e397bf2f81c0297344e449bf18cf682b5fb261",
        "review changed rc.4 registry before running it"
    );
    [r#"
import assert from 'node:assert/strict';
class Service {
  constructor(ctx, name) {
    Object.defineProperty(this, 'ctx', { value: ctx, configurable: true });
    Object.defineProperty(this, Symbol.for('cordis.tracker'), { value: {property:'ctx'} });
    ctx.reflect.provide(name, this);
  }
}
// Only synthetic display labels are accepted. This is a fixture boundary,
// not a substitute for host-side resolution of real provider configurations.
function resolveProfiles(input, mode) {
  assert.equal(mode, 'deferred');
  const [[route, metadata]] = Object.entries(input);
  if (!['offline-a', 'offline-b'].includes(route) ||
      Object.keys(metadata).length !== 1 ||
      !['First', 'Updated', 'Overlay', 'Hidden', 'Conflict'].includes(metadata.displayName)) {
    throw new Error('fixture metadata only');
  }
  return new Map([[route, metadata]]);
}
"#, &source, r#"
export function apply(ctx) {
  const fixture = globalThis.piProbe = {
    // The worker's include sentinel has no options or parent; the rc.4
    // position walk expects an undefined terminal entry. Keep actual row
    // order and the caller's fiber/effect owner, fixing only this test edge.
    row(caller) {
      const entry = caller.fiber.entry;
      entry.parent = { ...entry.parent, ctx: {fiber: {}} };
    },
    published: [],
  };
  fixture.row(ctx);
  new PiAiProviderRegistry(ctx, rows => {
    const {profiles, rows: owners} = routesInEffect(new Map(), rows);
    const next = [...profiles].map(([route, profile]) => [route, profile.displayName, owners.get(route)]);
    if (next.some(([, name]) => name === 'Conflict')) throw new Error('synthetic directory conflict');
    fixture.published = next;
  });
}
"#].concat()
}

// A registration or handle operation must not ask a host service for anything,
// including loader data. Count both channels without retaining any payloads.
#[derive(Default)]
struct NoCalls(AtomicUsize);

#[async_trait]
impl JsHostServiceHandler for NoCalls {
    fn call_sync(&self, _: &str, _: &Value) -> Option<Result<Value, String>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Some(Err("unexpected blocking host call".into()))
    }
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err("unexpected host call".into())
    }
}

async fn activate(f: &Fixture, file: &str, source: &str) -> String {
    let path = f.dir.path().join(file);
    fs::write(&path, source).unwrap();
    let spec = JsPluginSpec::new(file, path.to_string_lossy());
    let report = f.bridge.activate_plugin(&spec, &f.scope).await.unwrap();
    assert!(report.llm_adapter_captures.is_empty());
    assert!(report.llm_directory_captures.is_empty());
    assert!(report.logs.is_empty());
    let wire = serde_json::to_string(&report).unwrap();
    assert!(!wire.contains("fixture-private-canary") && !wire.contains("offline-a"));
    report.activation_id
}

async fn dispose(f: &Fixture, id: &str) {
    let report = f.bridge.dispose_plugin(id).await.unwrap();
    assert!(report.errors.is_empty() && report.logs.is_empty());
}

#[tokio::test]
#[ignore = "requires the reviewed offline rc.4 registrar via DSH_RC4_STAGE"]
async fn rc4_provider_handles_replace_rollback_and_withdraw() {
    isolated_stage("pi_ai::rc4_provider_handles_replace_rollback_and_withdraw", async {
        let f = Fixture::new();
        let calls = Arc::new(NoCalls::default());
        f.bridge.add_host_service_handler(calls.clone());
        let owner = activate(&f, "registry.mjs", &registry()).await;
        let first = activate(&f, "first.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['piAiProviders'];
export function apply(ctx) {
  const p = globalThis.piProbe;
  p.row(ctx);
  const service = ctx.piAiProviders;
  const initial = {displayName:'First'};
  p.first = service.register('offline-a', initial);
  initial.displayName = 'Mutation';
  assert.deepEqual(p.published, [['offline-a', 'First', 'first.mjs']]);
  p.first.replace({displayName:'Updated'});
  assert.throws(() => p.first.replace({displayName:'Conflict'}), /directory conflict/);
  assert.throws(() => service.register('offline-b', {displayName:'Conflict'}), /directory conflict/);
  assert.throws(() => p.first.replace({displayName:'First', forbidden:'fixture-private-canary'}), /metadata only/);
  // A subsequent publication proves the losing candidate was actually undone.
  const second = service.register('offline-b', {displayName:'First'});
  assert.deepEqual(p.published, [['offline-a','Updated','first.mjs'], ['offline-b','First','first.mjs']]);
  second(); second();
  assert.throws(() => second.replace({displayName:'Updated'}), /withdrawn/);
  assert.deepEqual(p.published, [['offline-a','Updated','first.mjs']]);
}
"#).await;
        let overlay = activate(&f, "overlay.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['piAiProviders'];
export function apply(ctx) {
  const p = globalThis.piProbe;
  p.row(ctx);
  p.overlay = ctx.piAiProviders.register('offline-a', {displayName:'Overlay'});
  p.first.replace({displayName:'Hidden'});
  assert.deepEqual(p.published, [['offline-a','Overlay','overlay.mjs']]);
}
"#).await;
        dispose(&f, &overlay).await;
        let restored = activate(&f, "restored.mjs", r#"
import assert from 'node:assert/strict';
export function apply() {
  const p = globalThis.piProbe;
  assert.throws(() => p.overlay.replace({displayName:'First'}), /withdrawn/);
  assert.deepEqual(p.published, [['offline-a','Hidden','first.mjs']]);
}
"#).await;
        dispose(&f, &first).await;
        let empty = activate(&f, "empty.mjs", r#"
import assert from 'node:assert/strict';
export function apply() {
  const p = globalThis.piProbe;
  assert.deepEqual(p.published, []);
  assert.throws(() => p.first.replace({displayName:'First'}), /withdrawn/);
}
"#).await;
        for id in [&empty, &restored, &owner] {
            dispose(&f, id).await;
        }
        f.bridge.shutdown().await.unwrap();
        assert_eq!(calls.0.load(Ordering::SeqCst), 0);
    }).await;
}
