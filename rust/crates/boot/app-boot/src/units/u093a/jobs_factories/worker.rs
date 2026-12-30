//! The plugin worker's side of `ctx.jobs`.
//!
//! Plugins use this process's one job registry. A job a plugin starts keeps
//! its `cancel` and `done` hooks in the worker: cancellation crosses as a
//! `jobs/cancel` push, output and settlement come back as service calls.

use super::{JobsService, jid, jobs_local, sid};
use dsh_cordis::Context;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsHostServiceHandler, JsServiceValue};
use dsh_jobs_jobs_local::units::u039c::{
    EventSubscription, JobAppendOptions, JobError, JobEventFilter, JobHandle, JobHooks, JobOutcome,
    JobOutputSource, JobSourceRead, JobSpec, JobToolCall, ScopeKey, SessionId,
};
use dsh_prelude::{
    anyhow::Result,
    async_trait,
    serde::de::DeserializeOwned,
    serde_json::{self, Value, json},
    tokio::{self, sync::{mpsc, oneshot}},
    uuid::Uuid,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

type Answer = Result<Value, String>;

/// One pull source the worker reads; the registry's pump takes what arrived.
#[derive(Default)]
struct Fed {
    text: String,
    next_offset: u64,
    lossy: bool,
    spill_path: Option<String>,
}

struct Running {
    handle: JobHandle,
    done: oneshot::Sender<Result<JobOutcome, String>>,
    /// Set once the worker cancelled the job itself, before asking for the kill.
    cancelled: Arc<AtomicBool>,
    sources: Vec<Arc<Mutex<Fed>>>,
}

struct WorkerJobs {
    jobs: Weak<JobsService>,
    to_worker: mpsc::UnboundedSender<(&'static str, Value)>,
    controllers: Mutex<HashMap<String, jobs_local::ControllerRegistration>>,
    subscriptions: Mutex<HashMap<String, EventSubscription>>,
    running: Mutex<HashMap<String, Running>>,
    /// Open waits; `None` is one cancelled before it arrived, which happens as the two take different routes.
    waits: Mutex<HashMap<String, Option<oneshot::Sender<()>>>>,
}

fn refused(error: JobError) -> String {
    match error.code {
        Some(code) => json!({"code": code.as_str(), "message": error.message}).to_string(),
        None => error.message,
    }
}

fn field<T: DeserializeOwned>(params: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(params[name].clone()).map_err(|error| format!("invalid job {name}: {error}"))
}

fn id_of(params: &Value) -> Result<String, String> {
    field(params, "id")
}

/// `null` names the unscoped registration; an absent field is an error.
fn scope_of(params: &Value) -> Result<Option<ScopeKey>, String> {
    match params.get("scope") {
        Some(Value::Null) => Ok(None),
        Some(value) => value.as_u64().map(|id| Some(ScopeKey::from_raw(id))).ok_or("invalid job scope".into()),
        None => Err("invalid job scope".into()),
    }
}

impl WorkerJobs {
    /// Forget everything the ended worker registered and fail its open jobs.
    fn reset(&self) {
        for registration in std::mem::take(&mut *self.controllers.lock().unwrap()).into_values() {
            registration.dispose();
        }
        for subscription in std::mem::take(&mut *self.subscriptions.lock().unwrap()).into_values() {
            subscription.dispose();
        }
        self.waits.lock().unwrap().clear();
        for job in std::mem::take(&mut *self.running.lock().unwrap()).into_values() {
            let _ = job.done.send(Err("the plugin process ended".into()));
        }
    }

    /// Admission checks of `start`, run before the plugin starts any work.
    fn prepare(&self, jobs: &JobsService, p: &Value) -> Answer {
        let owner = field::<Option<String>>(p, "owner")?;
        jobs.ready(owner.as_deref());
        let spec = JobSpec::new(field::<String>(p, "kind")?, field::<String>(p, "label")?, |_| Err(String::new()));
        let spec = JobSpec { owner: sid(owner.as_deref()), output_limit_bytes: field(p, "outputLimitBytes")?, ..spec };
        let id = jobs.registry.prepare(&spec).map_err(refused)?;
        Ok(json!({"id": id, "pollMs": jobs.registry.pump_poll_ms()}))
    }

    fn start(&self, jobs: &JobsService, p: &Value) -> Answer {
        let id = id_of(p)?;
        let owner = field::<Option<String>>(p, "owner")?;
        let sources = field::<Vec<Option<jobs_local::JobChannel>>>(p, "sources")?
            .into_iter()
            .map(|channel| (channel, Arc::<Mutex<Fed>>::default()))
            .collect::<Vec<_>>();
        let (done, finished) = oneshot::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let handle = Arc::new(Mutex::new(None));
        let staged = p.clone();
        let hooks = {
            let (id, push, cancelled, handle) = (id.clone(), self.to_worker.clone(), cancelled.clone(), handle.clone());
            move |job: JobHandle| {
                write(&job, &staged)?;
                *handle.lock().unwrap() = Some(job);
                Ok(JobHooks::new(
                    move |reason| {
                        if !cancelled.load(Ordering::SeqCst) {
                            let _ = push.send(("jobs/cancel", json!({"id": id, "reason": reason})));
                        }
                        Ok(())
                    },
                    async move { finished.await.unwrap_or_else(|_| Err("the plugin process ended".into())) },
                ))
            }
        };
        let mut spec = JobSpec::new(field::<String>(p, "kind")?, field::<String>(p, "label")?, hooks);
        spec.id = Some(jid(&id));
        spec.owner = sid(owner.as_deref());
        spec.output_limit_bytes = field(p, "outputLimitBytes")?;
        spec.tool_call = field::<Option<JobToolCall>>(p, "toolCall")?;
        spec.description = field(p, "description")?;
        spec.attached = field::<Option<bool>>(p, "attached")?.unwrap_or(false);
        spec.output = sources
            .iter()
            .map(|(channel, fed)| {
                let fed = fed.clone();
                JobOutputSource::new(*channel, move |_| {
                    let mut fed = fed.lock().unwrap();
                    Ok(JobSourceRead {
                        text: std::mem::take(&mut fed.text),
                        next_offset: fed.next_offset,
                        lossy: std::mem::take(&mut fed.lossy),
                        spill_path: fed.spill_path.clone(),
                    })
                })
            })
            .collect();
        jobs.start(spec).map_err(refused)?;
        let handle = handle.lock().unwrap().take().expect("a started job has its handle");
        let sources = sources.into_iter().map(|(_, fed)| fed).collect();
        self.running.lock().unwrap().insert(id, Running { handle, done, cancelled, sources });
        Ok(Value::Null)
    }

    fn write(&self, p: &Value) -> Answer {
        if let Some(job) = self.running.lock().unwrap().get(&id_of(p)?) {
            write(&job.handle, p)?;
            for read in p["reads"].as_array().into_iter().flatten() {
                let Some(fed) = read["source"].as_u64().and_then(|at| job.sources.get(at as usize)) else { continue };
                let read: JobSourceRead = serde_json::from_value(read.clone()).map_err(|error| error.to_string())?;
                let mut fed = fed.lock().unwrap();
                fed.text.push_str(&read.text);
                fed.next_offset = read.next_offset;
                fed.lossy |= read.lossy;
                fed.spill_path = read.spill_path;
            }
        }
        Ok(Value::Null)
    }

    fn settle(&self, p: &Value) -> Answer {
        if let Some(job) = self.running.lock().unwrap().remove(&id_of(p)?) {
            let outcome = match p["error"].as_str() {
                Some(error) => Err(error.to_owned()),
                None => field::<JobOutcome>(p, "outcome"),
            };
            let _ = job.done.send(outcome);
        }
        Ok(Value::Null)
    }

    fn subscribe(&self, jobs: &JobsService, p: &Value) -> Answer {
        let filter = match (&p["filter"]["owner"], p["filter"]["owners"].as_str()) {
            (Value::String(owner), _) => JobEventFilter::Owner(SessionId::from(owner.as_str())),
            (_, Some("all")) => JobEventFilter::OwnersAll,
            (_, Some("scope")) => JobEventFilter::OwnersScope,
            _ => return Err("invalid job event filter".into()),
        };
        let id = Uuid::new_v4().to_string();
        let (to, push) = (id.clone(), self.to_worker.clone());
        let subscription = jobs.registry.subscribe(scope_of(p)?, filter, Arc::new(move |event| {
            let _ = push.send(("jobs/event", json!({"subscription": to, "event": event})));
        }));
        self.subscriptions.lock().unwrap().insert(id.clone(), subscription);
        Ok(json!(id))
    }

    fn handle(&self, op: &str, p: &Value) -> Option<Answer> {
        let Some(jobs) = self.jobs.upgrade() else {
            return Some(Err("jobs service disposed".into()));
        };
        let registry = &jobs.registry;
        let answer = |value| serde_json::to_value(value).map_err(|error| error.to_string());
        let caller = || sid(p["caller"].as_str());
        Some((|| match op {
            "attachController" => {
                let id = Uuid::new_v4().to_string();
                let registration = registry.attach_controller(scope_of(p)?, field::<String>(p, "name")?);
                self.controllers.lock().unwrap().insert(id.clone(), registration);
                Ok(json!(id))
            }
            "detachController" => {
                if let Some(registration) = self.controllers.lock().unwrap().remove(&id_of(p)?) {
                    registration.dispose();
                }
                Ok(Value::Null)
            }
            "subscribe" => self.subscribe(&jobs, p),
            "unsubscribe" => {
                if let Some(subscription) = self.subscriptions.lock().unwrap().remove(&id_of(p)?) {
                    subscription.dispose();
                }
                Ok(Value::Null)
            }
            "prepare" => self.prepare(&jobs, p),
            "start" => self.start(&jobs, p),
            "write" => self.write(p),
            "settle" => self.settle(p),
            "list" => answer(json!(registry.list(caller().as_ref()))),
            "get" => registry.get(&jid(&id_of(p)?), caller().as_ref()).map(|view| json!(view)).map_err(refused),
            "read" => registry.read(&jid(&id_of(p)?), caller().as_ref()).map(|read| json!(read)).map_err(refused),
            "readAt" => registry
                .read_at(&jid(&id_of(p)?), field(p, "from")?, caller().as_ref())
                .map(|read| json!(read))
                .map_err(refused),
            "kill" => {
                let id = id_of(p)?;
                if let Some(job) = self.running.lock().unwrap().get(&id) {
                    job.cancelled.store(true, Ordering::SeqCst);
                }
                let outcome = registry.kill(&jid(&id), caller().as_ref(), field(p, "reason")?).map_err(refused)?;
                Ok(json!(match outcome {
                    jobs_local::KillResult::Requested => "requested",
                    jobs_local::KillResult::AlreadyFinished => "already-finished",
                }))
            }
            "detach" => registry.detach(&jid(&id_of(p)?), caller().as_ref()).map(|()| Value::Null).map_err(refused),
            "remove" => registry.remove(&jid(&id_of(p)?), caller().as_ref()).map(|()| Value::Null).map_err(refused),
            "cancelWait" => {
                let wait = id_of(p)?;
                let mut waits = self.waits.lock().unwrap();
                if waits.remove(&wait).is_none() {
                    waits.insert(wait, None);
                }
                Ok(Value::Null)
            }
            _ => Err("unknown jobs operation".into()),
        })())
    }

    /// Dropping the sender, by `cancelWait` or a worker exit, ends the wait.
    async fn wait(&self, p: &Value) -> Answer {
        let jobs = self.jobs.upgrade().ok_or("jobs service disposed")?;
        let wait = field::<String>(p, "wait")?;
        let (keep, cancelled) = oneshot::channel();
        {
            let mut waits = self.waits.lock().unwrap();
            if waits.remove(&wait).is_some() {
                return Err("wait aborted".into());
            }
            waits.insert(wait.clone(), Some(keep));
        }
        let id = jid(&id_of(p)?);
        let view = jobs
            .registry
            .wait_with_cancellation(&id, field(p, "timeoutMs")?, sid(p["caller"].as_str()).as_ref(), cancelled)
            .await;
        self.waits.lock().unwrap().remove(&wait);
        view.map(|view| json!(view)).map_err(refused)
    }
}

/// Apply the appends and the progress line of one worker write.
fn write(job: &JobHandle, p: &Value) -> Result<(), String> {
    for chunk in p["chunks"].as_array().into_iter().flatten() {
        let options: JobAppendOptions = serde_json::from_value(chunk.clone()).map_err(|error| error.to_string())?;
        job.append(field::<String>(chunk, "text")?, Some(options));
    }
    if let Some(line) = p["progress"].as_str() {
        job.update_progress(line);
    }
    Ok(())
}

// A service call can hold the last reference across service teardown.
impl Drop for WorkerJobs {
    fn drop(&mut self) {
        self.reset();
    }
}

struct Handler {
    /// Names the composition's registry; a worker view of another one is refused.
    generation: String,
    owner: Weak<WorkerJobs>,
}

impl Handler {
    fn operation<'a>(&self, service: &'a str, p: &Value) -> Option<&'a str> {
        service.strip_prefix("jobs/").filter(|_| p["generation"].as_str() == Some(&self.generation))
    }
}

#[async_trait]
impl JsHostServiceHandler for Handler {
    async fn call(&self, service: &str, p: Value) -> Result<Option<Value>, String> {
        if self.operation(service, &p) != Some("wait") {
            return Ok(None);
        }
        let owner = self.owner.upgrade().ok_or("jobs service disposed")?;
        owner.wait(&p).await.map(Some)
    }

    fn call_sync(&self, service: &str, p: &Value) -> Option<Answer> {
        let op = self.operation(service, p)?;
        match self.owner.upgrade() {
            Some(owner) => owner.handle(op, p),
            None => Some(Err("jobs service disposed".into())),
        }
    }

    fn worker_exited(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.reset();
        }
    }

    fn worker_suspended(&self) {
        self.worker_exited();
    }
}

pub(super) fn install(ctx: &Context, jobs: &Arc<JobsService>) -> Result<()> {
    let Some(facade) = ctx.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) else {
        return Ok(());
    };
    let (to_worker, mut pushes) = mpsc::unbounded_channel();
    let owner = Arc::new(WorkerJobs {
        jobs: Arc::downgrade(jobs),
        to_worker,
        controllers: Mutex::default(),
        subscriptions: Mutex::default(),
        running: Mutex::default(),
        waits: Mutex::default(),
    });
    let bridge = facade.bridge().clone();
    // One task keeps the events of a job in order.
    tokio::spawn(async move {
        while let Some((name, args)) = pushes.recv().await {
            bridge.push_event(name, args).await;
        }
    });
    let generation = Uuid::new_v4().to_string();
    ctx.provide("jobs.workerBridge", Arc::new(JsServiceValue(json!({"generation": generation}))))?;
    facade
        .bridge()
        .add_host_service_handler(Arc::new(Handler { generation, owner: Arc::downgrade(&owner) }));
    ctx.effect(move || async move { owner.reset() })?;
    Ok(())
}

#[cfg(test)]
mod tests;
