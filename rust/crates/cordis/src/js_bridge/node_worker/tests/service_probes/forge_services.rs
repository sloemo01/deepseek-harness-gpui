//! The optional Forge bundle supplies services, not serialized service facts.
//! Run the repository Host classes in separate fibers with a synthetic provider,
//! in-memory binding projection and no checkout, CLI, Git or network access.
use super::*;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../packages/experimental/",
            $path
        ))
    };
}

#[path = "startup.rs"]
mod startup;

// Reproduce only the external Cordis constructor protocol and the schema
// defaults used in these three modules. The worker owns service isolation,
// effect attribution and disposal; the probe never supplies the methods.
const BASE: &str = r#"
class Service {
  static init = Symbol.for('cordis.init');
  constructor(ctx, name) {
    this.ctx = ctx;
    this.name = name;
    Object.defineProperty(this, Symbol.for('cordis.tracker'), {value:{property:'ctx'}});
    ctx.reflect.provide(name, this);
  }
}
const TypertRemoteService = Service;
const MAX_TIMER_DELAY_MS = 2147483647;
const field = () => ({default: value => value});
const z = {number: field, string: field, array: field,
  object: defaults => ({'~standard': {validate: input => ({value: {...defaults, ...input}})}})};
"#;

fn host(source: &str, collaborators: &str) -> String {
    // Strip only the import/type preamble and the RPC decorators (not part
    // of direct service calls). Node strips erasable types in temporary .mts.
    let class = &source[source.find("export class ").unwrap()..];
    let body = class
        .lines()
        .filter(|line| !line.starts_with("  @Remote"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("{BASE}\n{collaborators}\n{body}\n")
}

const SESSION: &str = r#"
const compileRules = () => ({version: 1});
const forgeChangeRequestsProjection = () => ({id: 'bindings'});
const observeReferences = () => {};
"#;

fn panel() -> String {
    let registry = source!("client-ui-forge/src/lenses.ts");
    let registry = &registry[registry.find("export class LensWithdrawn").unwrap()..];
    let registry = registry
        .split_once("export interface LensSubject")
        .unwrap()
        .0;
    let collaborators = r#"
const branchNameProblem = () => null;
class FileLayers {}
class PatchCache {}
class ReviewCache {}
class LensCache {}
class ViewerLists { sourcesChanged() {} async dispose() {} }
const forgeWorktreeProjection = {id: 'worktree'};
class WorktreeCreations { dispose = async () => {}; }
"#;
    host(
        source!("client-ui-forge/src/index.ts"),
        &format!("{registry}\n{collaborators}"),
    )
}

const PROJECTIONS: &str = r#"
export function apply(ctx) {
  for (const name of ['sessions','workingDirectory','fs','subprocess','sandbox','sandboxPolicy','agents']) {
    ctx.provide(name, Object.freeze({}));
  }
  ctx.provide('sessionProjections', {
    async register(definition) {
      if (definition.id === 'worktree') return {};
      if (definition.id !== 'bindings') throw Error('unexpected projection');
      return {stateOf: session => ({bindings: session.bindings})};
    },
  });
}
"#;

const PLUGIN: &str = r#"
export const inject = ['forge','forgePanel'];
export function apply(ctx) {
  ctx.forge.register({
    forge:'probe', label:'Probe', changeRequestNoun:'request', hosts:['fixture.invalid'],
    changeRequestFromUrl: url => url === 'https://fixture.invalid/a/b/7'
      ? {repository:{forge:'probe',host:'fixture.invalid',owner:'a',name:'b'},number:7} : undefined,
  });
  ctx.forgePanel.registerLens({id:'example', version:'v1', classify(){throw Error('no diff reads');}});
}
"#;

const READER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['forge','forgeSession','forgePanel'];
export async function apply(ctx) {
  assert.deepEqual(ctx.forge.describe('probe'), {forge:'probe', label:'Probe', changeRequestNoun:'request'});
  const url = 'https://fixture.invalid/a/b/7';
  const session = {bindings:[{url, origin:'manual'}, {url:'dismissed', dismissed:true}]};
  const entries = ctx.forgeSession.changeRequests(session);
  assert.equal(entries.length, 1);
  assert.equal(entries[0].url, url);
  assert.equal(entries[0].ref.number, 7);
  assert.equal(entries[0].update, null);
  const stream = ctx.forgePanel.extensions(new AbortController().signal);
  try {
    const frame = (await stream.next()).value;
    assert.deepEqual(frame.lenses, [{id:'example', version:'v1'}]);
    assert.equal(frame.maxAnnotationsPerFile, 100);
  } finally { await stream.return(); }
}
"#;

const WITHDRAWN: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['forge','forgePanel'];
export async function apply(ctx) {
  assert.equal(ctx.forge.describe('probe'), undefined);
  for await (const frame of ctx.forgePanel.extensions(new AbortController().signal)) {
    assert.deepEqual(frame.lenses, []);
    return;
  }
  assert.fail('panel stopped when only its contributor left');
}
"#;

#[tokio::test]
async fn live_forge_services() {
    isolated("forge_services::live_forge_services", async {
        let f = Fixture::new();
        let dependencies = f.activate("projections.mjs", PROJECTIONS).await;
        let forge = f
            .activate(
                "forge.mts",
                &host(
                    source!("forge/src/index.ts"),
                    "const changeRequestKey = ref => JSON.stringify(ref);",
                ),
            )
            .await;
        let session = f
            .activate(
                "forge-session.mts",
                &host(source!("forge-session/src/index.ts"), SESSION),
            )
            .await;
        let panel = f.activate("panel.mts", &panel()).await;
        let contributor = f.activate("provider.mjs", PLUGIN).await;
        let reader = f.activate("reader.mjs", READER).await;
        f.dispose(&reader).await;
        f.dispose(&contributor).await;
        let withdrawn = f.activate("withdrawn.mjs", WITHDRAWN).await;
        for id in [withdrawn, panel, session, forge, dependencies] {
            f.dispose(&id).await;
        }
    })
    .await;
}

// An old provider and one in the 0.4.0 form, which can also swap itself.
const BOTH_PROVIDERS: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['forge'];
export async function apply(ctx) {
  const state = globalThis.forgeForms = {};
  const repository = (forge) => ({forge, host:`${forge}.invalid`, owner:'a', name:'b'});
  const base = (forge) => ({forge, label:forge, changeRequestNoun:'request', hosts:[`${forge}.invalid`],
    repositoryFromRemote: () => undefined, changeRequestFromUrl: () => undefined, changeRequestUrl: () => 'url',
    readiness: async () => ({ready:true})});
  class Old {
    constructor() { Object.assign(this, base('old')); this.answer = {text:'old'}; }
    async readReview() { return this.answer; }
    async findByHead() { return []; }
    async fetch() { return new Map(); }
  }
  const grouped = (text, answer = {text}) => ({...base('new'),
    status: {fetch: async () => new Map()},
    actions: {text, async markReady() { return {code:'failed', message:this.text}; },
      reviewers: {requestReviews: async () => undefined, reviewerCandidates: async () => [answer]}},
    code: {diff: async () => answer, history: {commits: async () => answer, compare: async () => answer}},
    review: {answer, async read() { return this.answer; }},
    viewer: {hosts:['new.invalid'], filters:[], maxItems:1, list: async () => answer, count: async () => answer},
    findByHead: async () => ({code:'unavailable', message:'no answer'}),
  });
  ctx.forge.register(new Old());
  state.handle = ctx.forge.register(grouped('first'));
  state.grouped = grouped;
  state.repository = repository;
}
"#;

const BOTH_CALLERS: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['forge'];
export async function apply(ctx) {
  const { forge } = ctx;
  const { handle, grouped, repository } = globalThis.forgeForms;
  const signal = new AbortController().signal;
  const ref = (name) => ({repository: repository(name), number: 1});
  assert.deepEqual(await forge.readReview(ref('old'), 'sha', signal), {text:'old'});
  assert.deepEqual(await forge.review.read(ref('old'), 'sha', signal), {text:'old'});
  const check = async (text) => {
    const answer = {text};
    assert.deepEqual(await forge.readReview(ref('new'), 'sha', signal), answer);
    assert.deepEqual(await forge.review.read(ref('new'), 'sha', signal), answer);
    assert.deepEqual(await forge.actions.markReady(ref('new'), signal), {code:'failed', message:text});
    assert.deepEqual(await forge.reviewerCandidates(ref('new'), '', signal), [answer]);
    assert.deepEqual(await forge.code.commits(ref('new'), signal), answer);
    assert.deepEqual(await forge.viewer.list('new', {host:'new.invalid'}, signal), answer);
    assert.equal(forge.viewer.sources().length, 1);
  };
  await check('first');
  await assert.rejects(forge.findByHead(repository('new'), 'topic', signal), /no answer/);
  assert.throws(() => handle.replace({...grouped('taken'), hosts:['OLD.invalid']}), /already served/);
  await check('first');
  handle.replace(grouped('second'));
  await check('second');
  await handle();
  assert.equal(forge.describe('new'), undefined);
  assert.throws(() => handle.replace(grouped('third')), /withdrawn/);
}
"#;

#[tokio::test]
async fn a_grouped_forge_provider_serves_old_and_new_callers() {
    isolated(
        "forge_services::a_grouped_forge_provider_serves_old_and_new_callers",
        async {
            let f = Fixture::new();
            // The application knows the forge package by its name.
            let package = "@deepseek-ai/dsh-experimental-forge";
            fs::create_dir_all(f.dir.path().join(package)).unwrap();
            let source = host(
                source!("forge/src/index.ts"),
                "const changeRequestKey = ref => JSON.stringify(ref);",
            );
            let forge = f.activate(&format!("{package}/index.mts"), &source).await;
            let providers = f.activate("providers.mjs", BOTH_PROVIDERS).await;
            let callers = f.activate("callers.mjs", BOTH_CALLERS).await;
            for id in [callers, providers, forge] {
                f.dispose(&id).await;
            }
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}
