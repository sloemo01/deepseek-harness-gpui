//! Exercise optional services through separately activated worker consumers.
//! The real service methods and their disposers run in the worker. Dependencies
//! are in-memory only: no language process, relay, profile or MCP connection.
use super::*;

// Node erases types from temporary .mts files, but not parameter properties
// or decorators. Lower only those constructs and replace package imports with
// the same tracked Cordis base as the connectorAccounts fixture.
fn service_base() -> String {
    SERVICE_BASE
        .replace("class TypertRemoteService", "class Service")
        .replace(
            "    ctx.accessor('invocation', {get: () => undefined});",
            "",
        )
}

async fn check(f: &Fixture, name: &str, body: &str) {
    let source = format!(
        "import assert from 'node:assert/strict';\nexport async function apply(ctx) {{\n{body}\n globalThis.calledProbe = {name:?};\n}}"
    );
    let id = f.activate(name, &source).await;
    assert_eq!(
        f.bridge
            .eval_expression("globalThis.calledProbe", &f.scope)
            .await
            .unwrap(),
        EvalValue::Value(json!(name)),
    );
    f.dispose(&id).await;
}

fn lsp_provider() -> String {
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../packages/lsp/lsp/src/index.ts"))
        .replace("import { Context, Service } from '@deepseek-ai/cordis'", &service_base())
        .replace("import { HarnessError } from '@deepseek-ai/dsh-llm'", "class HarnessError extends Error { constructor(message, code, options) { super(message, options); this.code = code; } }")
        .replace("export { LspProviderId } from './brand.ts'", "")
}

#[tokio::test]
async fn lsp_selects_a_live_provider_and_releases_its_routes() {
    isolated("share_accounts::lsp_selects_a_live_provider_and_releases_its_routes", async {
        let f = Fixture::new();
        check(&f, "optional.mjs", "assert.equal(ctx.get('lsp'), undefined);").await;
        let service = f.activate("lsp.mts", &lsp_provider()).await;
        let plugin = f.activate("provider.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['lsp'];
export function apply(ctx) {
  assert.equal(ctx.lsp.ctx, ctx);
  const provider = {
    id: 'fixture', extensionToLanguage: {TS: 'typescript', '.js': 'javascript'},
    async query(request, signal) {
      signal?.throwIfAborted();
      assert.equal(request.workspaceRoot, '/fixture');
      assert.deepEqual(request.position, {line: 0, character: 3});
      return request.operation === 'hover'
        ? {kind: 'hover', hover: {contents: request.languageId}}
        : {kind: 'locations', locations: [], resolvedWorkspaceUri: 'file:///fixture'};
    },
  };
  assert.equal(typeof ctx.lsp.registerProvider(provider), 'function');
  assert.throws(() => ctx.lsp.registerProvider({...provider, id: 'bad', extensionToLanguage: {'x':'a','.X':'b'}}), {code:'LSP_INVALID_PROVIDER'});
  assert.throws(() => ctx.lsp.registerProvider({...provider, id: 'duplicate', extensionToLanguage: {'new':'unused','.TS':'other'}}), {code:'LSP_CONFLICT'});
  assert.throws(() => ctx.lsp.registerProvider({...provider, extensionToLanguage: {'free':'unused'}}), {code:'LSP_CONFLICT'});
}
"#).await;
        check(&f, "query.mjs", r#"
const request = {operation:'hover', filePath:'dir\\example.d.tS', position:{line:0,character:3}, workspaceRoot:'/fixture'};
assert.deepEqual(await ctx.lsp.query(request), {kind:'hover',hover:{contents:'typescript'}});
assert.equal((await ctx.lsp.query({...request,filePath:'x.JS'})).hover.contents,'javascript');
for (const operation of ['goToDefinition','findReferences','goToImplementation']) {
  assert.deepEqual(await ctx.lsp.query({...request,operation}), {kind:'locations',locations:[],resolvedWorkspaceUri:'file:///fixture'});
}
for (const filePath of ['.ts','q.new','q.free','q.x']) {
  await assert.rejects(ctx.lsp.query({...request,filePath}), {code:'LSP_UNAVAILABLE'});
}
const abort = new AbortController();
abort.abort();
await assert.rejects(ctx.lsp.query(request, abort.signal), {name:'AbortError'});
"#).await;
        // The provider deliberately kept no disposer: ctx.effect is owned by
        // the calling plugin, not the registry or a third consumer.
        f.dispose(&plugin).await;
        check(&f, "withdrawn.mjs", r#"
await assert.rejects(ctx.lsp.query({filePath:'fixture.ts'}), {code:'LSP_UNAVAILABLE'});
const stop = ctx.lsp.registerProvider({id:'fixture', extensionToLanguage:{ts:'typescript'}, query:async()=>({kind:'hover',hover:null})});
stop(); stop();
await assert.rejects(ctx.lsp.query({filePath:'fixture.ts'}), {code:'LSP_UNAVAILABLE'});
"#).await;
        f.dispose(&service).await;
        check(&f, "gone.mjs", "assert.equal(ctx.get('lsp'), undefined);").await;
    }).await;
}

fn mcp_provider(f: &Fixture) -> String {
    let locales = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/mcp/mcp-account/src/locales.ts"
    ));
    let accounts = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/mcp/mcp-account/src/account.ts"
    ))
    .replace(
        "import { brandString } from '@deepseek-ai/dsh-brand'",
        "const brandString = value => value",
    )
    .replace(
        "import { assertNever } from '@deepseek-ai/dsh-util-values'",
        "function assertNever() { throw new Error('unexpected fixture status') }",
    )
    .replace("from './locales.ts'", "from './locales.mts'")
    .replace(
        "constructor(private readonly ctx: Context, private readonly server: string) {}",
        "constructor(ctx, server) { this.ctx = ctx; this.server = server }",
    );
    fs::write(f.dir.path().join("locales.mts"), locales).unwrap();
    fs::write(f.dir.path().join("account.mts"), accounts).unwrap();
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../packages/mcp/mcp-account/src/index.ts"
    ))
    .replace(
        "import { Service, type Context } from '@deepseek-ai/cordis'",
        &service_base(),
    )
    .replace("from './account.ts'", "from './account.mts'")
}

#[tokio::test]
async fn mcp_accounts_publish_real_presentations_and_withdraw_with_the_consumer() {
    isolated("share_accounts::mcp_accounts_publish_real_presentations_and_withdraw_with_the_consumer", async {
        let f = Fixture::new();
        check(&f, "optional.mjs", "assert.equal(ctx.get('mcpAccounts'), undefined);").await;
        let manager=f.activate("manager.mjs",r#"
export function apply(ctx) {
  const model = globalThis.managerFixture = {calls:[], state:'closed'};
  ctx.provide('mcpManager', {
    list: () => [{name:'Sample',status:{state:model.state}}],
    async restart(name) { model.calls.push(name); model.state='connected'; },
  });
}
"#).await;
        let registry=f.activate("registry.mts", &accounts_provider()).await;
        let service=f.activate("accounts.mts", &mcp_provider(&f)).await;
        let connector=f.activate("connector.mjs",r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  await ctx.inject(['mcpAccounts'], scope => {
    const registration={server:'Sample',packageName:'@fixture/example',copy:{
      title:'Account',connect:'Connect',activation:{title:'Title',body:'Body'},
      detail:{connected:'Ready'},signOut:{title:'Remove?',body:'Remove fixture'},
      notice:{connected:'Ready',signedOut:'Removed'},
    }};
    scope.effect(() => scope.mcpAccounts.register(registration));
    assert.throws(()=>scope.mcpAccounts.register(registration),/already registered/);
    assert.throws(()=>scope.mcpAccounts.register({...registration,server:'Other'}),/already has an account/);
  });
}
"#).await;
        check(&f,"page.mjs",r#"
const registry=ctx.connectorAccounts;
const control=new AbortController();
const stream=registry.watch(control.signal);
try {
  const {accounts}= (await stream.next()).value;
  assert.equal(accounts.length,1);
  const [entry]=accounts;
  assert.equal(entry.key,'mcp:Sample');
  assert.equal(entry.packageName,'@fixture/example');
  assert.equal(entry.display.phase,'unavailable');
  assert.deepEqual(entry.display.buttons[0].command,{kind:'start',operation:'retry'});
  await assert.rejects(registry.start(entry.key,'not-registered'),/no page operation/);
  const id=await registry.start(entry.key,'retry');
  assert.deepEqual(globalThis.managerFixture.calls,['Sample']);
  const [updated]=(await stream.next()).value.accounts;
  assert.equal(updated.display.phase,'connected');
  assert.equal(updated.display.detail,'Ready');
  assert.equal(updated.display.buttons[1].confirm.title,'Remove?');
  assert.equal(updated.result.id,id);
  assert.equal(updated.result.notice,undefined);
} finally { control.abort(); await stream.return(); }
"#).await;
        f.dispose(&connector).await;
        check(&f,"withdrawn.mjs",r#"
const control=new AbortController();
const stream=ctx.connectorAccounts.watch(control.signal);
try { assert.deepEqual((await stream.next()).value,{accounts:[]}); }
finally { control.abort(); await stream.return(); }
await assert.rejects(ctx.connectorAccounts.start('mcp:Sample','retry'), /not registered/);
assert.deepEqual(globalThis.managerFixture.calls,['Sample']);
"#).await;
        f.dispose(&service).await;
        check(&f,"gone.mjs","assert.equal(ctx.get('mcpAccounts'), undefined);").await;
        f.dispose(&registry).await;
        f.dispose(&manager).await;
    }).await;
}

fn shares_provider(source: &str) -> String {
    // Never mount share-host: it owns HTTP routes, persistence and a tunnel.
    // The constructor receives the exact in-memory operations exercised below.
    let remote = source
        .replace(
            "import { Remote, TypertRemoteService } from '@deepseek-ai/dsh-typert-protocol'",
            SERVICE_BASE,
        )
        .replace(
            "constructor(ctx: Context, private readonly operations: OwnerShareOperations)",
            "constructor(ctx, operations)",
        )
        .replace(
            "super(ctx, 'liveshareShares')",
            "super(ctx, 'liveshareShares'); this.operations = operations",
        )
        .lines()
        .filter(|line| !line.trim_start().starts_with("@Remote("))
        .collect::<Vec<_>>()
        .join("\n");
    remote
        + r#"
export function apply(ctx) {
  const calls=globalThis.shareCalls=[];
  new LiveshareShares(ctx, {
    capabilities() { calls.push('capabilities'); return {capabilities:[]}; },
    async list() { calls.push('list'); return {shares:[]}; },
    async removeSessions(request) { calls.push(['remove', request]); return {shareId: request.shareId, sessionIds:['second']}; },
    async setPrimarySession(request) { calls.push(['primary', request]); return {shareId: request.shareId, sessionIds:['second','initial']}; },
    async reconnect(request) { calls.push(['reconnect', request]); },
    async addSessions(request) {
      calls.push(request);
      if (request.shareId !== 'fixture') throw new Error('fixture not found');
      return {shareId:request.shareId,sessionIds:['initial', ...request.sessionIds]};
    },
  });
}
"#
}

#[tokio::test]
async fn liveshare_shares_are_opt_in_and_delegate_owner_operations() {
    isolated("share_accounts::liveshare_shares_are_opt_in_and_delegate_owner_operations",async {
        let f=Fixture::new();
        check(&f,"absent.mjs","assert.equal(ctx.get('liveshareShares'), undefined);").await;
        let owner=f.activate("shares.mts",&shares_provider(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../packages/experimental/liveshare/src/host/share-remote.ts")))).await;
        check(&f,"consumer.mjs",r#"
const shares=ctx.liveshareShares;
assert.deepEqual(shares.capabilities(), {capabilities:[]});
assert.deepEqual(await shares.list(), {shares:[]});
const request={shareId:'fixture',sessionIds:['extra']};
assert.deepEqual(await shares.addSessions(request),{shareId:'fixture',sessionIds:['initial','extra']});
assert.deepEqual(globalThis.shareCalls,['capabilities','list',request]);
await assert.rejects(shares.addSessions({shareId:'missing',sessionIds:[]}), /fixture not found/);
"#).await;
        f.dispose(&owner).await;
        check(&f,"gone.mjs","assert.equal(ctx.get('liveshareShares'), undefined);").await;
    }).await;
}

// The workspace Remote predates three rc.4 methods. This explicit stage-only
// probe compiles none of the reference tree into the product or default tests.
#[tokio::test]
#[ignore = "requires a trusted offline rc.4 source tree via DSH_RC4_STAGE"]
async fn rc4_share_session_changes_delegate_through_the_worker() {
    isolated_stage("share_accounts::rc4_share_session_changes_delegate_through_the_worker",async {
        let root=std::path::PathBuf::from(std::env::var_os("DSH_RC4_STAGE").unwrap());
        let source=fs::read_to_string(root.join("node_modules/@deepseek-ai/dsh-experimental-liveshare/src/host/share-remote.ts")).unwrap();
        let f=Fixture::new();
        let owner=f.activate("rc4-shares.mts",&shares_provider(&source)).await;
        check(&f,"owner-actions.mjs",r#"
const shares=ctx.liveshareShares;
const primary={shareId:'fixture',sessionId:'second'};
const remove={shareId:'fixture',sessionIds:['initial']};
const reconnect={shareId:'fixture'};
assert.deepEqual(await shares.setPrimarySession(primary),{shareId:'fixture',sessionIds:['second','initial']});
assert.deepEqual(await shares.removeSessions(remove),{shareId:'fixture',sessionIds:['second']});
assert.equal(await shares.reconnect(reconnect),undefined);
assert.deepEqual(globalThis.shareCalls,[['primary',primary],['remove',remove],['reconnect',reconnect]]);
"#).await;
        f.dispose(&owner).await;
        check(&f,"gone.mjs","assert.equal(ctx.get('liveshareShares'), undefined);").await;
    }).await;
}
