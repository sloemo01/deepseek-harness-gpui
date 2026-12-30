//! Plugin jobs in the real registry, through a real Node worker.
use super::*;
use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec, NodeJsBridge};
use dsh_cordis::{Plugin, Runtime};
use dsh_core::{ids::SessionId as CoreSessionId, session_header::SessionHeader};
use dsh_core_agent::{live::LiveAgentRegistry, units::u031b::AgentOptions};
use dsh_core_session::units::u023a::LiveSession;
use jobs_local::{JobId, JobStatus};
use std::time::Duration;

struct Capture(Mutex<Option<Context>>);

#[async_trait]
impl Plugin for Capture {
    fn name(&self) -> &'static str {
        "capture"
    }
    async fn apply(&self, ctx: &Context) -> Result<()> {
        *self.0.lock().unwrap() = Some(ctx.clone());
        Ok(())
    }
}

struct Fixture {
    _runtime: Runtime,
    home: tempfile::TempDir,
    bridge: Arc<NodeJsBridge>,
    jobs: Arc<JobsService>,
    agents: Arc<LiveAgentRegistry>,
    scope: EvalScope,
}

impl Fixture {
    async fn new() -> Self {
        let mut runtime = Runtime::new();
        let capture = Capture(Mutex::new(None));
        runtime.mount(&capture).await.unwrap();
        let ctx = capture.0.lock().unwrap().clone().unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        ctx.provide(JS_BRIDGE_SERVICE_KEY, Arc::new(JsCompatFacade::new(bridge.clone()))).unwrap();
        // As in the app, the registry applies before any agent registry exists.
        let jobs = Arc::new(JobsService::new(Default::default(), None, Some(ctx.weak_services())).unwrap());
        jobs.bind_agents();
        install(&ctx, &jobs).unwrap();
        let agents = Arc::new(LiveAgentRegistry::new());
        ctx.provide("agents", agents.clone()).unwrap();
        let session = LiveSession::new(SessionHeader::new(CoreSessionId::from("chat"), 1), vec![]).unwrap();
        agents.activate(session, AgentOptions::default()).unwrap();
        let home = tempfile::tempdir().unwrap();
        let mount = ctx.get::<JsServiceValue>("jobs.workerBridge").unwrap();
        let mut scope = EvalScope::new().with_cwd(home.path()).with_dsh_home(home.path());
        scope.service_names.push("jobs".into());
        scope.services.insert("jobs.workerBridge".into(), mount.0.clone());
        Self { _runtime: runtime, home, bridge, jobs, agents, scope }
    }

    async fn run(&self, file: &str, body: &str) -> String {
        let path = self.home.path().join(file);
        std::fs::write(&path, format!(
            "import assert from 'node:assert/strict';\nexport const inject = ['jobs'];\nexport async function apply(ctx) {{\n{body}\n}}\n"
        )).unwrap();
        self.bridge
            .activate_plugin(&JsPluginSpec::new(file, path.to_string_lossy()), &self.scope)
            .await
            .unwrap_or_else(|error| panic!("{file}: {error}"))
            .activation_id
    }

    fn only(&self) -> jobs_local::JobView {
        let mut jobs = self.jobs.registry.list(Some(&SessionId::from("chat")));
        assert_eq!(jobs.len(), 1);
        jobs.remove(0)
    }

    async fn settled(&self, id: &JobId) -> jobs_local::JobView {
        self.jobs.registry.wait(id, 5000.0, Some(&SessionId::from("chat"))).await.unwrap()
    }
}

fn text(read: &jobs_local::JobRead) -> String {
    read.chunks.iter().map(|chunk| chunk.text.as_str()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plugin_on_the_root_context_sees_and_starts_jobs() {
    let f = Fixture::new().await;
    let _controller = f.jobs.registry.attach_controller(None, "tool-jobs");
    f.run("root.mjs", r#"
  const root = ctx[Symbol.for('cordis.root')];
  assert.deepEqual(root.get('jobs').list('chat'), []);
  await root.plugin({name: 'shared', inject: ['jobs'], apply(owner) {
    owner.jobs.start({kind:'probe', label:'shared', owner:'chat', run: () => ({done: new Promise(() => {}), cancel() {}})});
    assert.deepEqual(owner.get('jobs').list('chat').map(({label, status}) => [label, status]), [['shared', 'running']]);
  }});
  assert.equal(ctx.jobs.list('chat').length, 1);
"#).await;
    assert_eq!(f.only().label, "shared");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plugin_job_is_one_job_for_everyone() {
    let f = Fixture::new().await;
    let owner = SessionId::from("chat");
    f.run("refused.mjs", r#"
  const start = (owner, run = () => assert.fail('nothing may start')) => ctx.jobs.start({kind:'probe', label:'x', owner, run});
  assert.throws(() => start('chat'), {code:'JOB_CONTROLLER_UNAVAILABLE', name:'JobError'});
  assert.throws(() => start('gone'), {code:'JOB_OWNER_NOT_LIVE'});
  assert.throws(() => start(null), TypeError);
  assert.throws(() => ctx.jobs.get('probe-none'), {code:'JOB_NOT_FOUND'});
"#).await;
    assert!(f.jobs.registry.list(Some(&owner)).is_empty());
    let _controller = f.jobs.registry.attach_controller(None, "tool-jobs");
    f.run("start.mjs", r#"
  const probe = globalThis.probe = { events: [], source: '' };
  ctx.jobs.events.subscribe({owners:'all'}, (event) => probe.events.push(event.type));
  probe.id = ctx.jobs.start({kind:'probe', label:'count', owner:'chat', toolCall:{callId:'c', rootCallId:'r'},
    output: [{channel:'stdout', read: (from) => ({text: probe.source.slice(from), nextOffset: probe.source.length, lossy: false})}],
    run(job) {
      probe.job = job;
      job.append('staged ');
      job.updateProgress('1/2');
      return {done: new Promise(resolve => { probe.finish = resolve; }), cancel(reason) { probe.reason = reason; }};
    }});
  assert.match(probe.id, /^probe-[0-9a-f]{16}$/);
  probe.job.append('é live', {channel:'log'});
  // A read here sees what was written just before it.
  const view = ctx.jobs.get(probe.id, 'chat');
  assert.deepEqual([view.status, view.progress, view.output.total], ['running', '1/2', 14]);
  assert.throws(() => ctx.jobs.get(probe.id, 'other'), {code:'JOB_FOREIGN_SESSION'});
  assert.throws(() => ctx.jobs.remove(probe.id, 'chat'), /still running/);
  probe.source = 'pulled';
"#).await;
    let job = f.only();
    assert_eq!((job.kind.as_str(), job.label.as_str(), job.status), ("probe", "count", JobStatus::Running));
    tokio::time::sleep(Duration::from_millis(600)).await;
    let read = f.jobs.registry.read(&job.id, Some(&owner)).unwrap();
    assert_eq!(text(&read), "staged é livepulled");
    // The model's job_kill reaches the plugin's hook; the plugin reports the end.
    f.jobs.registry.kill(&job.id, Some(&owner), Some("enough".into())).unwrap();
    f.run("finish.mjs", r#"
  const { probe } = globalThis;
  while (probe.reason === undefined) await new Promise(resolve => setTimeout(resolve, 5));
  assert.equal(probe.reason, 'enough');
  assert.equal(ctx.jobs.get(probe.id, 'chat').status, 'stopping');
  const controller = new AbortController();
  const aborted = ctx.jobs.wait(probe.id, 5000, 'chat', controller.signal);
  controller.abort();
  await assert.rejects(aborted, {name:'AbortError'});
  const waited = ctx.jobs.wait(probe.id, 5000, 'chat');
  probe.source += ' last';
  probe.finish({status:'killed', exitCode:3, result:'answer'});
  assert.equal((await waited).status, 'killed');
  probe.job.append('dropped');
  assert.equal(ctx.jobs.kill(probe.id, 'chat'), 'already-finished');
  assert.equal((await ctx.jobs.wait(probe.id, 5000, 'chat')).exitCode, 3);
  while (!probe.events.includes('settled')) await new Promise(resolve => setTimeout(resolve, 5));
  assert.equal(probe.events[0], 'registered');
  assert.ok(probe.events.indexOf('stopping') < probe.events.indexOf('settled'));
"#).await;
    let read = f.jobs.registry.read(&job.id, Some(&owner)).unwrap();
    assert_eq!((text(&read).as_str(), read.result.as_deref()), (" last", Some("answer")));
    assert_eq!(read.job.detail.as_deref(), Some("enough"));
    let agent = f.agents.get(&CoreSessionId::from("chat")).unwrap();
    let log = agent.events();
    let records = log.iter().filter(|event| event.kind.starts_with("job/")).collect::<Vec<_>>();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].data["toolCall"]["rootCallId"], "r");
    f.bridge.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plugin_names_its_job_and_detaches_it() {
    let f = Fixture::new().await;
    let _controller = f.jobs.registry.attach_controller(None, "tool-jobs");
    f.run("start.mjs", r#"
  globalThis.named = ctx.jobs.start({kind:'probe', label:'x', description:' Watch the build ', attached:true, owner:'chat',
    run: () => ({done: new Promise(() => {}), cancel() {}})});
  const view = ctx.jobs.get(globalThis.named, 'chat');
  assert.deepEqual([view.description, view.attached], ['Watch the build', true]);
"#).await;
    assert!(f.only().attached);
    f.run("detach.mjs", r#"
  ctx.jobs.detach(globalThis.named, 'chat');
  assert.equal('attached' in ctx.jobs.get(globalThis.named, 'chat'), false);
"#).await;
    assert!(!f.only().attached);
    f.bridge.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wait_cancelled_before_it_arrives_ends_at_once() {
    let f = Fixture::new().await;
    let _controller = f.jobs.registry.attach_controller(None, "tool-jobs");
    f.run("start.mjs", "  ctx.jobs.start({kind:'probe', label:'x', owner:'chat', run: () => ({done: new Promise(() => {}), cancel() {}})});").await;
    let job = f.only();
    let worker = WorkerJobs {
        jobs: Arc::downgrade(&f.jobs),
        to_worker: mpsc::unbounded_channel().0,
        controllers: Mutex::default(),
        subscriptions: Mutex::default(),
        running: Mutex::default(),
        waits: Mutex::default(),
    };
    worker.handle("cancelWait", &json!({"id": "1-1"})).unwrap().unwrap();
    let wait = |name: &str, ms: u64| json!({"wait": name, "id": job.id.as_str(), "timeoutMs": ms, "caller": "chat"});
    let ended = tokio::time::timeout(Duration::from_secs(20), worker.wait(&wait("1-1", 60_000))).await;
    assert_eq!(ended.expect("the cancel was lost"), Err("wait aborted".into()));
    // Only that one wait is cancelled, and nothing of it stays.
    assert_eq!(worker.wait(&wait("1-1", 20)).await.unwrap()["status"], "running");
    assert!(worker.waits.lock().unwrap().is_empty());
    f.bridge.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_worker_that_ends_fails_its_jobs_and_drops_its_registrations() {
    let f = Fixture::new().await;
    let controller = f.run("controller.mjs", "  ctx.jobs.attachController('mine');").await;
    f.run("refusing.mjs", r#"
  const id = ctx.jobs.start({kind:'probe', label:'stubborn', owner:'chat', run() {
    return {done: new Promise(() => {}), cancel() { throw new Error('producer refused'); }};
  }});
  assert.throws(() => ctx.jobs.kill(id, 'chat'), /producer refused/);
  assert.equal(ctx.jobs.get(id, 'chat').status, 'running');
"#).await;
    let job = f.only();
    f.bridge.dispose_plugin(&controller).await.unwrap();
    let spec = JobSpec { owner: Some(SessionId::from("chat")), ..JobSpec::new("probe", "x", |_| Err("ran".into())) };
    assert_eq!(f.jobs.registry.prepare(&spec).unwrap_err().code, Some(jobs_local::JobErrorCode::ControllerUnavailable));
    f.bridge.shutdown().await.unwrap();
    let job = f.settled(&job.id).await;
    assert_eq!((job.status, job.detail.as_deref()), (JobStatus::Failed, Some("the plugin process ended")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_compositions_plugin_cannot_use_this_registry() {
    let mut f = Fixture::new().await;
    let _controller = f.jobs.registry.attach_controller(None, "tool-jobs");
    f.scope.services.insert("jobs.workerBridge".into(), json!({"generation": "other"}));
    f.run("foreign.mjs", "  assert.throws(() => ctx.jobs.list('chat'));").await;
    f.scope.services.remove("jobs.workerBridge");
    f.run("unmounted.mjs", "  assert.throws(() => ctx.jobs.list('chat'), {code:'JOB_CONTROLLER_UNAVAILABLE'});").await;
    f.bridge.shutdown().await.unwrap();
}
