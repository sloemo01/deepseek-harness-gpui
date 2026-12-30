//! Host work a plugin's listener may change, and what the web server's
//! in-process reads answer, through a real worker.
use super::*;

/// The Host's end of a `working-directory/access` chain.
struct Directory;

#[async_trait]
impl JsToolInvocationHost for Directory {
    async fn invoke_service(&self, service: &str, method: &str, _args: Value) -> Result<Value, String> {
        assert_eq!((service, method), ("workingDirectory", "next"));
        Ok(json!({ "error": { "name": "WorkingDirectoryError", "message": "gone", "code": "WORKING_DIRECTORY_INVALID" } }))
    }
}

async fn chat(f: &mut Fixture) -> String {
    f.scope.service_names.extend(["agents".into(), "webServer".into(), "terminalController".into()]);
    let early = f.activate("early.mjs", "export function apply() {}").await;
    f.bridge.push_event("agents/snapshot", json!([{ "id": "chat" }])).await;
    early
}

#[tokio::test]
async fn listeners_change_host_work_as_in_the_original() {
    isolated("host_hooks::listeners_change_host_work_as_in_the_original", async {
        let mut f = Fixture::new();
        let early = chat(&mut f).await;
        let names = [
            "working-directory/access",
            "tools/ptc-dispatch-log",
            "compaction/summary-error",
            "llm-pi-ai/request-headers",
        ];
        assert!(names.iter().all(|name| !f.bridge.listens_to(name)));
        let plugin = f.activate("hooks.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['agents'];
export function apply(ctx) {
  const agent = () => ctx.agents.get('chat');
  ctx.on('working-directory/access', async (access, next) => {
    assert.deepEqual(Object.keys(access).sort(), ['agent', 'path', 'signal']);
    assert.equal(access.agent, agent());
    try { return await next(); } catch (error) { return `${access.path}: ${error.code} ${error.message}`; }
  });
  ctx.on('tools/ptc-dispatch-log', async (entry, next) => {
    assert.equal(entry.agent, agent());
    assert.equal(entry.exec.agent, agent());
    assert.deepEqual([entry.subCallId, entry.name, entry.isError], ['s1', 'bash', false]);
    return [...await next(), { type: 'text', text: 'kept short' }];
  });
  ctx.on('compaction/summary-error', async (failed, next) => {
    assert.equal(failed.session, agent().session);
    assert.deepEqual([failed.sourceEventSeqs, failed.error.code, failed.error.message], [[3, 4], 'BAD_REQUEST', 'refused']);
    assert.equal(await next(), false);
    return true;
  });
  ctx.on('llm-pi-ai/request-headers', (request, headers, next) => {
    assert.ok(Object.isFrozen(request));
    if (request.model === 'throws') throw new Error('no key');
    if (request.model === 'nothing') return undefined;
    assert.equal(headers.get('x-kept'), 'yes');
    const result = next(); result.set('X-Added', request.model); return result;
  });
}
"#).await;
        for name in names {
            for _ in 0..100 {
                if f.bridge.listens_to(name) { break; }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert!(f.bridge.listens_to(name), "{name}");
        }
        let ask = async |name: &str, input: Value, host: Option<Arc<dyn JsToolInvocationHost>>| {
            f.bridge.invoke_waterfall(name, name, input, Value::Null, host).await.unwrap()
        };
        assert_eq!(
            ask(names[0], json!({ "agentId": "chat", "path": "inner" }), Some(Arc::new(Directory))).await,
            "inner: WORKING_DIRECTORY_INVALID gone",
        );
        let dispatch = json!({ "subCallId": "s1", "name": "bash", "isError": false, "content": [{ "type": "text", "text": "all" }] });
        assert_eq!(
            ask(names[1], json!({ "agentId": "chat", "callId": "c1", "name": "run_code", "args": {}, "dispatch": dispatch }), None).await,
            json!([{ "type": "text", "text": "all" }, { "type": "text", "text": "kept short" }]),
        );
        assert_eq!(
            ask(names[2], json!({ "agentId": "chat", "sourceEventSeqs": [3, 4], "error": { "code": "BAD_REQUEST", "message": "refused" } }), None).await,
            true,
        );
        let headers = async |model: &str| {
            ask(names[3], json!({ "request": { "model": model }, "headers": { "x-kept": "yes" } }), None).await
        };
        assert_eq!(headers("m").await, json!({ "headers": { "x-added": "m", "x-kept": "yes" } }));
        assert_eq!(headers("throws").await, json!({ "failed": { "type": false, "message": "no key" } }));
        assert_eq!(headers("nothing").await["failed"]["type"], true);
        f.dispose(&plugin).await;
        f.dispose(&early).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

/// The Host retries requests itself. The changes of a turn are recorded by the
/// plugin alone, before the turn ends.
#[tokio::test]
async fn only_work_the_host_does_is_kept_from_a_shipped_plugin() {
    isolated("host_hooks::only_work_the_host_does_is_kept_from_a_shipped_plugin", async {
        let mut f = Fixture::new();
        let early = chat(&mut f).await;
        for (package, event, heard) in [
            ("dsh-llm-retry", "agent/request-error", false),
            ("dsh-llm-retry", "agent/request-finish", false),
            ("dsh-workspace-changes", "agent/turn-stopping", true),
        ] {
            fs::create_dir_all(f.dir.path().join(package).join("lib")).unwrap();
            let source = format!("export function apply(ctx) {{ ctx.on('{event}', async () => undefined); }}");
            let plugin = f.activate(&format!("{package}/lib/index.mjs"), &source).await;
            assert_eq!(f.bridge.listens_to(event), heard, "{package}");
            f.dispose(&plugin).await;
        }
        f.dispose(&early).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

/// Each finished request is told with its reason. A retry's `beforeResend` runs
/// when the Host asks for it, and a plugin that hears the finished request is
/// not told of the failure a second time.
#[tokio::test]
async fn a_finished_request_is_told_once_and_a_retry_waits_for_the_host() {
    isolated("host_hooks::a_finished_request_is_told_once_and_a_retry_waits_for_the_host", async {
        let mut f = Fixture::new();
        let early = chat(&mut f).await;
        let newer = f.activate("newer.mjs", r#"
export function apply(ctx) {
  const log = globalThis.__finished = [];
  ctx.on('agent/request-finish', async (request, next) => {
    log.push(`finish ${request.reason.kind} ${request.reason.failure?.code ?? ''}`.trim());
    if (request.reason.kind !== 'error') return next();
    return { kind: 'retry', beforeResend: async () => { log.push('before resend'); } };
  });
  ctx.on('agent/request-error', async (_failed, next) => { log.push('told twice'); return next(); });
}
"#).await;
        let older = f.activate("older.mjs", r#"
export function apply(ctx) {
  ctx.on('agent/request-error', async (failed) => {
    globalThis.__finished.push(`error ${failed.failure.code}`);
    return { kind: 'retry' };
  });
}
"#).await;
        let ask = async |name: &str, mut input: Value| {
            input["agentId"] = "chat".into();
            input["sessionEvents"] = json!([]);
            f.bridge.invoke_waterfall(name, name, input, Value::Null, None).await.unwrap()
        };
        let finish = "agent/request-finish";
        let failed = json!({ "kind": "error", "failure": { "code": "SERVER", "message": "busy" } });
        assert!(f.bridge.listens_to(finish));
        assert_eq!(ask(finish, json!({ "reason": { "kind": "stop" } })).await, Value::Null);
        assert_eq!(ask(finish, json!({ "reason": failed })).await, json!({ "kind": "retry", "beforeResend": true }));
        for run in [true, true] {
            ask("agent/request-finish:before-resend", json!({ "run": run })).await;
        }
        let old = ask("agent/request-error", json!({ "failure": { "code": "SERVER", "message": "busy" } })).await;
        assert_eq!(old, json!({ "kind": "retry" }));
        let log = f.bridge.eval_expression("globalThis.__finished", &f.scope).await.unwrap().into_json();
        assert_eq!(log, json!(["finish stop", "finish error SERVER", "before resend", "error SERVER"]));
        for plugin in [newer, older, early] {
            f.dispose(&plugin).await;
        }
        f.bridge.shutdown().await.unwrap();
    }).await;
}

#[tokio::test]
async fn the_web_server_reads_what_plugins_registered() {
    isolated("host_hooks::the_web_server_reads_what_plugins_registered", async {
        let mut f = Fixture::new();
        let early = chat(&mut f).await;
        let plugin = f.activate("web.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['webServer', 'terminalController'];
export async function apply(ctx) {
  const web = ctx.webServer, peer = { peer: 'mine' };
  web.register({ kind: 'exact', path: '/made', resource: async (request, reader) => new Response(`${request.method} ${reader.peer}`, { status: 201 }) });
  web.register({ kind: 'prefix', path: '/closed', auth: 'deny', resource: async () => new Response('no') });
  web.register({ kind: 'exact', path: '/handler', handler: () => {} });
  const read = async (path, method = 'GET') => {
    const response = await web.readResource(new Request(`http://localhost${path}`, { method }), peer);
    return [response.status, response.headers.get('allow'), await response.text()];
  };
  assert.deepEqual(await read('/made?x=1'), [201, null, 'GET mine']);
  assert.deepEqual(await read('/made', 'HEAD'), [201, null, '']);
  assert.deepEqual(await read('/made', 'POST'), [405, 'GET, HEAD', '']);
  assert.deepEqual(await read('/closed/x'), [403, null, '']);
  assert.deepEqual(await read('/handler'), [404, null, '']);
  assert.deepEqual(await read('/none'), [404, null, '']);
  ctx.on('webserver/index-inject', (table, reader) => {
    assert.equal(reader, peer);
    table.push({ kind: 'global', name: 'one', value: '</script>' }, { kind: 'html', placement: 'body', html: '<p>row</p>' });
  });
  web.tapIndex((html) => html.replace('page', 'tapped'));
  const page = web.renderIndex('<html><head lang="x"><title>t</title></head><body>page</body></html>', peer);
  assert.equal(page, '<html><head lang="x"><script>globalThis["one"] = "\\u003c/script>"</script><title>t</title></head><body><p>row</p>'
    + '<script>(globalThis.__DSH_BOOT_READY__ ??= Promise.withResolvers()).resolve()</script>tapped</body></html>');
  // Only a connected client's own call holds a terminal connection.
  await assert.rejects(async () => ctx.terminalController.attach({ terminalId: 't1' }), /requires a Remote invocation/);
}
"#).await;
        f.dispose(&plugin).await;
        f.dispose(&early).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

/// Rows of the profile that come, change or go after the start are told with
/// the row itself, and never the rows of the start. Links a plugin adds are
/// asked for with the address alone.
#[tokio::test]
async fn later_changes_of_the_rows_and_the_start_links_are_heard() {
    isolated("host_hooks::later_changes_of_the_rows_and_the_start_links_are_heard", async {
        let mut f = Fixture::new();
        f.scope.service_names.push("loader".into());
        f.activate("rows.mjs", r#"
export const inject = ['loader'];
export function apply(ctx) {
  const seen = globalThis.__rows = [];
  ctx.on('loader/entry-init', (entry) => { seen.push(['init', entry.id, entry === ctx.loader.resolve(entry.id)]); });
  ctx.on('loader/partial-dispose', (entry, options, active) => { seen.push(['dispose', entry.id, options.name, active]); });
  ctx.on('webserver/entry-url', (base, entries) => {
    entries.push({ label: 'mine', url: `${base}mine`, extra: entries.length }, { label: 'no address' });
  });
}
"#).await;
        let row = |id: &str| json!({ "id": id, "name": format!("./{id}.mjs"), "config": {}, "disabled": false });
        for rows in [vec![row("one")], vec![row("one"), row("two")], vec![row("two")]] {
            f.bridge.push_event("loader/entries", json!({ "entries": rows })).await;
        }
        let seen = f.bridge.eval_expression("globalThis.__rows", &f.scope).await.unwrap().into_json();
        assert_eq!(seen, json!([["init", "two", true], ["dispose", "one", "./one.mjs", false]]));

        let name = "webserver/entry-url";
        assert!(f.bridge.listens_to(name));
        let asked = f.bridge.invoke_waterfall(name, name, json!({ "baseUrl": "http://x/" }), json!([]), None);
        assert_eq!(asked.await.unwrap(), json!([{ "label": "mine", "url": "http://x/mine", "open": false }]));
        f.bridge.shutdown().await.unwrap();
    }).await;
}
