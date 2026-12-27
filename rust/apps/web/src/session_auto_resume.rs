//! Session auto-resume (0.3.0-rc.3 `@deepseek-ai/dsh-session-auto-resume`, host half).
//!
//! While the bundle is on, a Host-wide storage domain marks every ordinary Session whose
//! latest Turn opened; a Turn cancelled by Agent disposal stays marked, so a graceful shutdown
//! and a crash both leave their Sessions marked. The domain also records whether the previous
//! process settled: it ran for `settleMs` after its start and after its latest restoration
//! start. At startup the service applies `policy` to the marked Sessions after a settled run, or
//! `unsettledPolicy` after one that stopped sooner, as a crash loop does. Restoration loads each
//! Session and continues it only when its latest Turn was interrupted. Browsers follow progress
//! and submit decisions through the `sessionAutoResume` Remote namespace.
//!
//! The oracle reads "interrupted" from a host-only Session projection. In this host the
//! `turn/end` with reason `interrupted` is appended while a Session is restored and never reaches
//! live observers, so restoration folds the restored Session's events instead.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use futures::Stream;
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot, watch};

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_session_controller::units::u002::commands::CommandAgentResolver;
use dsh_api_session_controller::units::u002::live::LiveAgentHost;
use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId as CoreSessionId;
use dsh_core_agent::units::u031b::AgentRuntimeStatus;
use dsh_core_agent::{Agent, AgentLifecycleEdge, UserMessage};
use dsh_session_session_persistence::SessionPersistenceRuntime;
use dsh_storage_storage::units::u034c::{BackendRegistration, Storage};
use dsh_storage_storage_domain::units::u032c::{
    Config as StorageDomainConfig, Domain, DomainFacility, DomainGlobalSpec, DomainSpec, define_domain, domain_table,
};
use dsh_storage_storage_json::units::u029b::{Config as JsonStorageConfig, JsonStorageBackend};

/// The optional bundle and its loader row.
pub(crate) const BUNDLE: &str = "@deepseek-ai/dsh-session-auto-resume";
const ROW_ID: &str = "session-auto-resume";

/// Model-visible continuation request delivered to every resumed Session (oracle `CONTINUATION_TEXT`).
pub(crate) const CONTINUATION_TEXT: &str = "The Harness was restarted while you were working in this session. The user wants you to continue the previous work. Review the conversation, check the outcome of any interrupted tool calls before repeating them, and continue from where you stopped. Subagents that were running were interrupted too and will not reply on their own; continue them or delegate again if you still need their results.";

/// Code of a resumed item whose continuation message persistence did not acknowledge.
pub(crate) const UNFLUSHED_CODE: &str = "SESSION_AUTO_RESUME_UNFLUSHED";

/// What startup does with an interrupted Session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Policy {
    Resume,
    Ask,
    Off,
}

/// Oracle `Config` with its schema defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Config {
    pub policy: Policy,
    pub unsettled_policy: Policy,
    pub settle_ms: u64,
    pub concurrency: usize,
    pub selection_limit: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            policy: Policy::Resume,
            unsettled_policy: Policy::Ask,
            settle_ms: 60_000,
            concurrency: 2,
            selection_limit: 10,
        }
    }
}

impl Config {
    /// Validate a row `config`; omitted fields take their defaults and wrong types fail loud.
    pub(crate) fn from_row(config: &serde_json::Map<String, Value>) -> Result<Self, String> {
        let mut resolved = Self::default();
        let policy = |key: &str| -> Result<Option<Policy>, String> {
            config
                .get(key)
                .map(|value| {
                    serde_json::from_value(value.clone()).map_err(|_| format!("{key} must be resume, ask or off"))
                })
                .transpose()
        };
        let natural = |key: &str, min: u64| -> Result<Option<u64>, String> {
            config
                .get(key)
                .map(|value| {
                    value
                        .as_u64()
                        .filter(|n| *n >= min)
                        .ok_or_else(|| format!("{key} must be an integer of at least {min}"))
                })
                .transpose()
        };
        if let Some(value) = policy("policy")? {
            resolved.policy = value;
        }
        if let Some(value) = policy("unsettledPolicy")? {
            resolved.unsettled_policy = value;
        }
        if let Some(value) = natural("settleMs", 0)? {
            resolved.settle_ms = value;
        }
        if let Some(value) = natural("concurrency", 1)? {
            resolved.concurrency = value as usize;
        }
        if let Some(value) = natural("selectionLimit", 0)? {
            resolved.selection_limit = value as usize;
        }
        Ok(resolved)
    }

    /// The row's config in the profile at `profile_dir`, or the defaults when it has none.
    pub(crate) fn of_profile(profile_dir: &Path) -> Result<Self, String> {
        let rows = crate::plugin_inventory::composed_rows(profile_dir)?;
        let entries = dsh_vendor_include::units::u102a::flatten(&rows);
        let Some(entry) = entries.get(ROW_ID) else { return Ok(Self::default()) };
        let row = &entry.options;
        if row["name"] != BUNDLE_ROW_PACKAGE {
            return Ok(Self::default());
        }
        Self::from_row(&row["config"].as_object().cloned().unwrap_or_default())
    }
}

/// The package name of the bundle's only Host row.
const BUNDLE_ROW_PACKAGE: &str = BUNDLE;

/// Oracle `SessionAutoResumeStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Status {
    AwaitingDecision,
    Queued,
    Resuming,
    Resumed,
    Failed,
}

/// Oracle `SessionAutoResumeItem` (and, with a settled status, `SessionAutoResumeReportItem`).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Item {
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

/// Oracle `RunReport`: one Host run's settled outcomes.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RunReport {
    started_at: f64,
    items: Vec<Item>,
}

/// Oracle `RunningMarker`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Marker {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    awaiting_decision: bool,
}

impl Marker {
    fn titled(title: Option<String>) -> Self {
        Self { title, awaiting_decision: false }
    }
}

/// Oracle `SessionAutoResumeDecision`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Decision {
    pub resume: Vec<String>,
    pub dismiss: Vec<String>,
    #[serde(default)]
    pub acknowledge: Option<Vec<String>>,
}

/// Oracle `SessionAutoResumePreviousRun`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum PreviousRun {
    Settled,
    Unsettled,
}

fn validate<T: serde::de::DeserializeOwned + Serialize>(value: &Value) -> Result<Value, String> {
    let parsed: T = serde_json::from_value(value.clone()).map_err(|error| error.to_string())?;
    serde_json::to_value(parsed).map_err(|error| error.to_string())
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SettledState {
    settled: bool,
}

/// Oracle `autoResumeDomain`.
pub(crate) fn domain_spec() -> DomainSpec {
    define_domain(DomainSpec {
        name: "session_auto_resume".into(),
        version: 1,
        layout: None,
        compatible_versions: Vec::new(),
        invalid_records: None,
        global: Some(DomainGlobalSpec {
            schema: Arc::new(validate::<SettledState>),
            initial: json!({ "settled": true }),
        }),
        tables: HashMap::from([
            ("running".to_owned(), domain_table(validate::<Marker>)),
            ("runs".to_owned(), domain_table(validate::<RunReport>)),
        ]),
    })
    .expect("session auto-resume domain declaration is statically valid")
}

/// Whether a Session's latest Turn never ended, ended `interrupted`, or was cancelled by Agent
/// disposal (oracle `wasInterrupted` over `turnProjection`).
pub(crate) fn was_interrupted(events: &[EventEnvelope]) -> bool {
    for event in events.iter().rev() {
        match event.kind.as_str() {
            "turn/start" => return true,
            "turn/end" => return ends_interrupted(event),
            _ => {}
        }
    }
    false
}

fn ends_interrupted(event: &EventEnvelope) -> bool {
    match event.data.pointer("/reason/kind").and_then(Value::as_str) {
        Some("interrupted") => true,
        Some("aborted") => disposed(event),
        _ => false,
    }
}

fn disposed(event: &EventEnvelope) -> bool {
    event.data.pointer("/reason/kind").and_then(Value::as_str) == Some("aborted")
        && event.data.pointer("/reason/reason/kind").and_then(Value::as_str) == Some("disposed")
}

fn latest_title(events: &[EventEnvelope]) -> Option<String> {
    events
        .iter()
        .rev()
        .find(|event| event.kind == "session/title")
        .and_then(|event| event.data.get("title").and_then(Value::as_str).map(str::to_owned))
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as f64)
        .unwrap_or(0.0)
}

type Write = Box<dyn FnOnce(Domain) -> BoxFuture<'static, Result<(), String>> + Send>;

/// One queued storage write and where its outcome goes.
struct Job {
    write: Write,
    done: Option<oneshot::Sender<bool>>,
}

/// In-memory state the oracle keeps on the service instance.
struct State {
    items: Vec<Item>,
    queue: VecDeque<String>,
    workers: usize,
    /// Resuming Sessions in which a Turn this service did not start has opened.
    continued: HashSet<String>,
    earlier: Vec<(String, RunReport)>,
    previous_run: PreviousRun,
    /// Latest logged title per live Session, so a marker write needs no log fold.
    titles: HashMap<String, Option<String>>,
    settle_timer: Option<tokio::task::JoinHandle<()>>,
    stopping: bool,
}

impl State {
    fn item(&self, session: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.session_id == session)
    }

    fn status(&self, session: &str) -> Option<Status> {
        self.item(session).map(|item| item.status)
    }

    fn remove(&mut self, session: &str) {
        self.items.retain(|item| item.session_id != session);
    }

    fn set(&mut self, item: Item) {
        match self.items.iter_mut().find(|current| current.session_id == item.session_id) {
            Some(current) => *current = item,
            None => self.items.push(item),
        }
    }
}

/// Host service behind the `sessionAutoResume` Remote namespace.
pub(crate) struct SessionAutoResume {
    config: Config,
    agent_host: LiveAgentHost,
    persistence: SessionPersistenceRuntime,
    state: Mutex<State>,
    writes: mpsc::UnboundedSender<Job>,
    view: watch::Sender<Value>,
    run_id: String,
    started_at: f64,
    _registration: BackendRegistration,
}

impl SessionAutoResume {
    /// Open the domain under `state_root`, observe live Sessions, scan the markers and start
    /// restoring. Returns `None` when the profile does not select the bundle.
    pub(crate) async fn open(
        profile_dir: &Path,
        state_root: &Path,
        agent_host: LiveAgentHost,
        persistence: SessionPersistenceRuntime,
    ) -> Result<Option<Arc<Self>>, String> {
        if !crate::plugin_inventory::bundle_enabled(profile_dir, BUNDLE) {
            return Ok(None);
        }
        let config = Config::of_profile(profile_dir)?;
        Self::open_with(config, state_root, agent_host, persistence).await.map(Some)
    }

    /// Open the domain under `state_root` and start with `config`, whatever the profile selects.
    pub(crate) async fn open_with(
        config: Config,
        state_root: &Path,
        agent_host: LiveAgentHost,
        persistence: SessionPersistenceRuntime,
    ) -> Result<Arc<Self>, String> {
        let storage = Storage::default();
        let registration = storage
            .backend
            .register(
                "json",
                Arc::new(JsonStorageBackend::new(JsonStorageConfig { root: state_root.join("storages") })),
            )
            .map_err(|error| error.to_string())?;
        let facility =
            DomainFacility::new(storage, StorageDomainConfig { backend: "json".to_owned(), routes: HashMap::new() });
        let domain = facility.open(domain_spec()).await.map_err(|error| error.to_string())?;
        Self::start(config, domain, registration, agent_host, persistence).await
    }

    async fn start(
        config: Config,
        domain: Domain,
        registration: BackendRegistration,
        agent_host: LiveAgentHost,
        persistence: SessionPersistenceRuntime,
    ) -> Result<Arc<Self>, String> {
        let global = domain.global().map_err(|error| error.to_string())?;
        let previous_run = match global.get().map_err(|error| error.to_string())?.get("settled") {
            Some(Value::Bool(false)) => PreviousRun::Unsettled,
            _ => PreviousRun::Settled,
        };
        // Written before any restoration, so a process that stops before the settle timer fires
        // leaves the next startup an unsettled run. A failure fails the start.
        global.set(json!({ "settled": false })).await.map_err(|error| error.to_string())?;
        let earlier = domain
            .table("runs")
            .map_err(|error| error.to_string())?
            .entries()
            .map_err(|error| error.to_string())?
            .into_iter()
            .filter_map(|(id, value)| serde_json::from_value::<RunReport>(value).ok().map(|report| (id, report)))
            .collect::<Vec<_>>();
        let markers = domain
            .table("running")
            .map_err(|error| error.to_string())?
            .entries()
            .map_err(|error| error.to_string())?
            .into_iter()
            .filter_map(|(id, value)| serde_json::from_value::<Marker>(value).ok().map(|marker| (id, marker)))
            .collect::<Vec<_>>();
        let (writes, mut jobs) = mpsc::unbounded_channel::<Job>();
        let writer_domain = domain.clone();
        tokio::spawn(async move {
            // One writer applies writes in submission order, like the oracle's promise chain.
            while let Some(job) = jobs.recv().await {
                let stored = match (job.write)(writer_domain.clone()).await {
                    Ok(()) => true,
                    Err(error) => {
                        // A lost marker write can only cost one resumption or repeat one question.
                        tracing::warn!("session-auto-resume: storage write failed: {error}");
                        false
                    }
                };
                if let Some(done) = job.done {
                    let _ = done.send(stored);
                }
            }
            let _ = writer_domain.close().await;
        });
        let started_at = now_ms();
        let service = Arc::new(Self {
            config,
            agent_host,
            persistence,
            state: Mutex::new(State {
                items: Vec::new(),
                queue: VecDeque::new(),
                workers: 0,
                continued: HashSet::new(),
                earlier,
                previous_run,
                titles: HashMap::new(),
                settle_timer: None,
                stopping: false,
            }),
            writes,
            view: watch::channel(Value::Null).0,
            run_id: format!("{}-{}", started_at as u64, &uuid::Uuid::new_v4().simple().to_string()[..6]),
            started_at,
            _registration: registration,
        });
        service.observe_agents();
        // The first arming writes nothing: startup already stored the unsettled state.
        let _ = service.arm_settle();
        service.scan(markers);
        service.publish();
        service.pump();
        Ok(service)
    }

    /// Follow every ordinary live Session's committed events (oracle `ctx.on('session/event')`).
    fn observe_agents(self: &Arc<Self>) {
        let registry = self.agent_host.live_registry();
        for agent in registry.list() {
            self.observe_agent(&agent);
        }
        let weak = Arc::downgrade(self);
        registry.observe_lifecycle(move |agent, edge| {
            if edge == AgentLifecycleEdge::Created
                && let Some(service) = weak.upgrade()
            {
                service.observe_agent(agent);
            }
        });
    }

    fn observe_agent(self: &Arc<Self>, agent: &Arc<Agent>) {
        let session = agent.session();
        if session.header().origin.is_some() {
            return;
        }
        let id = agent.id().as_str().to_owned();
        let title = latest_title(&session.events());
        self.lock().titles.insert(id.clone(), title);
        let weak: Weak<Self> = Arc::downgrade(self);
        session.observe(Arc::new(move |event: &EventEnvelope| {
            if let Some(service) = weak.upgrade() {
                service.on_event(&id, event);
            }
        }));
    }

    fn on_event(self: &Arc<Self>, session: &str, event: &EventEnvelope) {
        match event.kind.as_str() {
            "turn/start" => {
                let title = {
                    let mut state = self.lock();
                    // A Session continued by someone else no longer needs this service.
                    match state.status(session) {
                        Some(Status::AwaitingDecision | Status::Queued) => {
                            state.remove(session);
                            drop(state);
                            self.publish();
                            state = self.lock();
                        }
                        Some(Status::Resuming) => {
                            state.continued.insert(session.to_owned());
                        }
                        _ => {}
                    }
                    state.titles.get(session).cloned().flatten()
                };
                self.mark(session, move |_| Some(Marker::titled(title)));
            }
            "turn/end" => {
                if !disposed(event) {
                    self.mark(session, |_| None);
                }
            }
            "session/title" => {
                let title = event.data.get("title").and_then(Value::as_str).map(str::to_owned);
                self.lock().titles.insert(session.to_owned(), title.clone());
                self.mark(session, move |current| current.map(|current| Marker { title, ..current }));
            }
            _ => {}
        }
    }

    /// Apply the startup policy to every marked Session from its marker alone.
    fn scan(self: &Arc<Self>, markers: Vec<(String, Marker)>) {
        let registry = self.agent_host.live_registry();
        let selected = {
            let state = self.lock();
            if state.previous_run == PreviousRun::Settled { self.config.policy } else { self.config.unsettled_policy }
        };
        for (session, marker) in markers {
            // A Session still running in this process, as after a plugin reload, keeps its marker.
            if registry
                .get(&CoreSessionId::from(session.as_str()))
                .is_some_and(|agent| agent.status() == AgentRuntimeStatus::Running)
            {
                continue;
            }
            let policy = if marker.awaiting_decision && selected == Policy::Resume { Policy::Ask } else { selected };
            if policy == Policy::Off {
                self.mark(&session, |_| None);
                continue;
            }
            let mut state = self.lock();
            state.set(Item {
                session_id: session.clone(),
                title: marker.title.clone(),
                status: if policy == Policy::Ask { Status::AwaitingDecision } else { Status::Queued },
                error: None,
                error_code: None,
            });
            if policy == Policy::Resume {
                state.queue.push_back(session);
            } else {
                drop(state);
                self.mark(&session, |current| current.map(|current| Marker { awaiting_decision: true, ..current }));
            }
        }
    }

    /// Apply one user decision (oracle `decide`); ids in any other state are ignored.
    pub(crate) fn decide(self: &Arc<Self>, decision: Decision) {
        for run in decision.acknowledge.unwrap_or_default() {
            let removed = {
                let mut state = self.lock();
                let before = state.earlier.len();
                state.earlier.retain(|(id, _)| *id != run);
                state.earlier.len() != before
            };
            if removed {
                self.write(move |domain| {
                    Box::pin(async move {
                        domain
                            .table("runs")
                            .map_err(|e| e.to_string())?
                            .delete(&run)
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok(())
                    })
                });
            }
        }
        for session in decision.resume {
            let mut state = self.lock();
            let Some(item) = state.item(&session).filter(|item| item.status == Status::AwaitingDecision).cloned()
            else {
                continue;
            };
            state.set(Item { status: Status::Queued, ..item });
            state.queue.push_back(session.clone());
            drop(state);
            self.mark(&session, |current| Some(Marker::titled(current.and_then(|current| current.title))));
        }
        for session in decision.dismiss {
            let status = self.lock().status(&session);
            match status {
                Some(Status::AwaitingDecision) => self.forget(&session),
                Some(Status::Resumed | Status::Failed) => self.lock().remove(&session),
                _ => {}
            }
        }
        self.save_report();
        self.publish();
        self.pump();
    }

    /// Dispatcher closures may still hold an Arc after the backend stopped.
    pub(crate) fn is_running(&self) -> bool {
        !self.lock().stopping
    }

    /// Whole-view frames: one on open, then one after each change, until the service stops.
    pub(crate) fn watch(&self) -> impl Stream<Item = Value> + Send + 'static {
        let mut changes = self.view.subscribe();
        async_stream::stream! {
            loop {
                let frame = changes.borrow_and_update().clone();
                // Startup publishes a view before handing the owner out. Null
                // is reserved for the terminal notification from close().
                if frame.is_null() {
                    return;
                }
                yield frame;
                if changes.changed().await.is_err() {
                    return;
                }
            }
        }
    }

    /// Stop restoring and writing; workers deliver nothing more and the domain closes.
    pub(crate) fn close(&self) {
        let mut state = self.lock();
        state.stopping = true;
        self.view.send_replace(Value::Null);
        if let Some(timer) = state.settle_timer.take() {
            timer.abort();
        }
    }

    fn pump(self: &Arc<Self>) {
        loop {
            let session = {
                let mut state = self.lock();
                if state.stopping || state.workers >= self.config.concurrency {
                    return;
                }
                let Some(session) = state.queue.pop_front() else { return };
                state.workers += 1;
                session
            };
            let service = self.clone();
            tokio::spawn(async move {
                service.resume(&session).await;
                service.lock().workers -= 1;
                service.pump();
            });
        }
    }

    async fn resume(self: &Arc<Self>, session: &str) {
        // A Turn that started while the Session waited in the queue removed its item.
        if self.lock().status(session) != Some(Status::Queued) {
            return;
        }
        self.update(session, Status::Resuming, None, None);
        let outcome = self.restore(session).await;
        self.lock().continued.remove(session);
        match outcome {
            Ok(Outcome::Skipped) => {
                self.lock().remove(session);
                self.publish();
            }
            Ok(Outcome::Finished) => {
                self.forget(session);
                self.publish();
            }
            Ok(Outcome::Unarmed) => {
                // The marker stays for the next start.
                self.update(session, Status::Failed, Some("the restoration start could not be stored".into()), None);
            }
            Ok(Outcome::Delivered) => self.update(session, Status::Resumed, None, None),
            Ok(Outcome::Unsaved) => {
                let error = format!(
                    "session persistence did not acknowledge the continuation message of session \"{session}\""
                );
                tracing::warn!("session-auto-resume: {error}; the message may be missing from the stored log");
                self.update(session, Status::Resumed, Some(error), Some(UNFLUSHED_CODE.into()));
            }
            Err(failure) if failure.code == "session/not-found" => {
                // A marker can outlive its Session; there is nothing to continue or report.
                tracing::debug!("session-auto-resume: session \"{session}\" no longer exists; its marker is forgotten");
                self.forget(session);
                self.publish();
            }
            Err(failure) => {
                // The failure stays visible in the recovery card and its report; it is not retried.
                tracing::warn!("session-auto-resume: resuming session \"{session}\" failed: {}", failure.message);
                if failure.code != "session/writer-held" {
                    self.mark(session, |_| None);
                }
                let code = (!failure.code.is_empty() && failure.code != "internal").then_some(failure.code);
                self.update(session, Status::Failed, Some(failure.message), code);
            }
        }
    }

    async fn restore(self: &Arc<Self>, session: &str) -> Result<Outcome, RemoteFailure> {
        self.agent_host.resolve_agent(session).await.map_err(|error| RemoteFailure::new(error.code, error.message))?;
        let Some(agent) = self.agent_host.live_registry().get(&CoreSessionId::from(session)) else {
            return Err(RemoteFailure::new("internal", format!("restored session \"{session}\" is not live")));
        };
        // Stopping keeps the marker for the next start; a Turn someone else started already
        // continues the Session.
        let superseded = |service: &Self| {
            let state = service.lock();
            state.stopping || state.continued.contains(session) || agent.status() == AgentRuntimeStatus::Running
        };
        if superseded(self) {
            return Ok(Outcome::Skipped);
        }
        // A stale marker, whose deletion at the end of a settled Turn never happened.
        if !was_interrupted(&agent.session().events()) {
            return Ok(Outcome::Finished);
        }
        // A continuation that crashes the Host must leave the next start unsettled, so it is sent
        // only once that state is stored.
        let armed = self.arm_settle().await;
        if superseded(self) {
            return Ok(Outcome::Skipped);
        }
        if !armed {
            return Ok(Outcome::Unarmed);
        }
        let message = UserMessage::from_value(json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "role": "user",
            "content": [{ "type": "text", "text": CONTINUATION_TEXT }],
            "source": { "kind": "session-auto-resume" },
        }))
        .expect("continuation messages always carry string identities");
        agent.followup(message).map_err(|error| RemoteFailure::new("internal", error.to_string()))?;
        match self.persistence.flush_session(&agent.session()).await {
            Ok(true) => Ok(Outcome::Delivered),
            Ok(false) => Ok(Outcome::Unsaved),
            Err(error) => {
                // The queued message already started its Turn, so a failed flush is not a failed restoration.
                tracing::warn!("session-auto-resume: flushing session \"{session}\" failed: {error}");
                Ok(Outcome::Unsaved)
            }
        }
    }

    /// Restart the settle interval; a process that stops before it fires leaves an unsettled run.
    /// Resolves to whether the unsettled state is stored.
    fn arm_settle(self: &Arc<Self>) -> impl std::future::Future<Output = bool> + Send + 'static {
        let rearm = {
            let mut state = self.lock();
            let previous = state.settle_timer.take();
            if let Some(timer) = &previous {
                timer.abort();
            }
            let weak = Arc::downgrade(self);
            let delay = Duration::from_millis(self.config.settle_ms);
            state.settle_timer = Some(tokio::spawn(async move {
                tokio::time::sleep(delay).await;
                if let Some(service) = weak.upgrade() {
                    service.write(|domain| {
                        Box::pin(async move {
                            domain
                                .global()
                                .map_err(|e| e.to_string())?
                                .set(json!({ "settled": true }))
                                .await
                                .map_err(|e| e.to_string())
                        })
                    });
                }
            }));
            previous.is_some()
        };
        let stored = rearm.then(|| {
            self.store(|domain| {
                Box::pin(async move {
                    let global = domain.global().map_err(|e| e.to_string())?;
                    if global.get().map_err(|e| e.to_string())?.get("settled") == Some(&Value::Bool(true)) {
                        global.set(json!({ "settled": false })).await.map_err(|e| e.to_string())?;
                    }
                    Ok(())
                })
            })
        });
        async move {
            match stored {
                Some(stored) => stored.await.unwrap_or(false),
                None => true,
            }
        }
    }

    /// Change the status of an item `resume` owns.
    fn update(self: &Arc<Self>, session: &str, status: Status, error: Option<String>, error_code: Option<String>) {
        {
            let mut state = self.lock();
            let title = state.item(session).and_then(|item| item.title.clone());
            state.set(Item { session_id: session.to_owned(), title, status, error, error_code });
        }
        if matches!(status, Status::Resumed | Status::Failed) {
            self.save_report();
        }
        self.publish();
    }

    /// Store this run's settled items, or delete the report once none remain.
    fn save_report(self: &Arc<Self>) {
        let items = self
            .lock()
            .items
            .iter()
            .filter(|item| matches!(item.status, Status::Resumed | Status::Failed))
            .cloned()
            .collect::<Vec<_>>();
        let run_id = self.run_id.clone();
        let report = serde_json::to_value(RunReport { started_at: self.started_at, items: items.clone() })
            .expect("run reports serialize");
        self.write(move |domain| {
            Box::pin(async move {
                let table = domain.table("runs").map_err(|e| e.to_string())?;
                if !items.is_empty() {
                    table.put(&run_id, report).await.map_err(|e| e.to_string())?;
                } else if table.get(&run_id).map_err(|e| e.to_string())?.is_some() {
                    table.delete(&run_id).await.map_err(|e| e.to_string())?;
                }
                Ok(())
            })
        });
    }

    /// Drop a candidate from the view and its marker from storage.
    fn forget(self: &Arc<Self>, session: &str) {
        self.lock().remove(session);
        self.mark(session, |_| None);
    }

    /// Store a Session's next marker, or delete it when `next` returns `None`; an unchanged marker
    /// is not written.
    fn mark(self: &Arc<Self>, session: &str, next: impl FnOnce(Option<Marker>) -> Option<Marker> + Send + 'static) {
        let session = session.to_owned();
        self.write(move |domain| {
            Box::pin(async move {
                let table = domain.table("running").map_err(|e| e.to_string())?;
                let current = table
                    .get(&session)
                    .map_err(|e| e.to_string())?
                    .and_then(|value| serde_json::from_value::<Marker>(value).ok());
                match next(current.clone()) {
                    None => {
                        if current.is_some() {
                            table.delete(&session).await.map_err(|e| e.to_string())?;
                        }
                    }
                    Some(marker) if current.as_ref() != Some(&marker) => {
                        let value = serde_json::to_value(marker).map_err(|e| e.to_string())?;
                        table.put(&session, value).await.map_err(|e| e.to_string())?;
                    }
                    Some(_) => {}
                }
                Ok(())
            })
        });
    }

    fn write(&self, write: impl FnOnce(Domain) -> BoxFuture<'static, Result<(), String>> + Send + 'static) {
        if self.lock().stopping {
            return;
        }
        let _ = self.writes.send(Job { write: Box::new(write), done: None });
    }

    /// Queue a write like [`Self::write`] and learn whether it was stored.
    fn store(
        &self,
        write: impl FnOnce(Domain) -> BoxFuture<'static, Result<(), String>> + Send + 'static,
    ) -> oneshot::Receiver<bool> {
        let (done, stored) = oneshot::channel();
        if self.lock().stopping {
            let _ = done.send(false);
            return stored;
        }
        if let Err(error) = self.writes.send(Job { write: Box::new(write), done: Some(done) })
            && let Some(done) = error.0.done
        {
            let _ = done.send(false);
        }
        stored
    }

    /// Replace the published view (oracle `publish`).
    fn publish(&self) {
        let state = self.lock();
        if state.stopping {
            return;
        }
        let view = json!({
            "previousRun": state.previous_run,
            "selectionLimit": self.config.selection_limit,
            "items": state.items,
            "earlierRuns": state.earlier.iter().map(|(id, report)| json!({
                "runId": id,
                "startedAt": report.started_at,
                "items": report.items,
            })).collect::<Vec<_>>(),
        });
        self.view.send_replace(view);
    }

    /// The stored markers, read after every write queued before this call.
    #[cfg(test)]
    pub(crate) async fn stored_markers(&self) -> Vec<(String, Value)> {
        let (send, read) = oneshot::channel();
        let _ = self
            .store(move |domain| {
                Box::pin(async move {
                    let entries =
                        domain.table("running").map_err(|e| e.to_string())?.entries().map_err(|e| e.to_string())?;
                    let _ = send.send(entries);
                    Ok(())
                })
            })
            .await;
        let mut markers = read.await.unwrap_or_default();
        markers.sort_by(|a, b| a.0.cmp(&b.0));
        markers
    }

    /// The latest published view.
    #[cfg(test)]
    pub(crate) fn current_view(&self) -> Value {
        self.view.borrow().clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("session auto-resume state poisoned")
    }
}

enum Outcome {
    Skipped,
    Finished,
    Unarmed,
    Delivered,
    Unsaved,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, data: Value) -> EventEnvelope {
        serde_json::from_value(json!({ "type": kind, "seq": 1, "time": 0, "data": data })).unwrap()
    }

    #[test]
    fn the_latest_turn_decides_whether_a_session_was_interrupted() {
        let start = event("turn/start", json!({}));
        let completed = event("turn/end", json!({ "reason": { "kind": "completed" } }));
        let interrupted = event("turn/end", json!({ "reason": { "kind": "interrupted" } }));
        let disposed = event("turn/end", json!({ "reason": { "kind": "aborted", "reason": { "kind": "disposed" } } }));
        let user = event("turn/end", json!({ "reason": { "kind": "aborted", "reason": { "kind": "user" } } }));
        assert!(!was_interrupted(&[]));
        assert!(was_interrupted(&[completed.clone(), start.clone()]));
        assert!(!was_interrupted(&[start.clone(), completed]));
        assert!(was_interrupted(&[start.clone(), interrupted]));
        assert!(was_interrupted(&[start.clone(), disposed]));
        assert!(!was_interrupted(&[start, user]));
    }

    #[test]
    fn config_takes_defaults_and_rejects_wrong_values() {
        assert_eq!(Config::from_row(&serde_json::Map::new()).unwrap(), Config::default());
        let row =
            json!({ "policy": "ask", "unsettledPolicy": "off", "settleMs": 5, "concurrency": 3, "selectionLimit": 0 });
        let config = Config::from_row(row.as_object().unwrap()).unwrap();
        assert_eq!(config.policy, Policy::Ask);
        assert_eq!(config.unsettled_policy, Policy::Off);
        assert_eq!((config.settle_ms, config.concurrency, config.selection_limit), (5, 3, 0));
        assert!(Config::from_row(json!({ "concurrency": 0 }).as_object().unwrap()).is_err());
        assert!(Config::from_row(json!({ "policy": "always" }).as_object().unwrap()).is_err());
    }

    #[test]
    fn stored_records_keep_the_oracle_fields() {
        let spec = domain_spec();
        let running = &spec.tables["running"].value_schema;
        assert_eq!(
            running(&json!({ "title": "A", "awaitingDecision": true })).unwrap(),
            json!({ "title": "A", "awaitingDecision": true })
        );
        assert_eq!(running(&json!({})).unwrap(), json!({}));
        assert!(running(&json!({ "awaitingDecision": false, "other": 1 })).is_err());
        let runs = &spec.tables["runs"].value_schema;
        let report = json!({ "startedAt": 1.0, "items": [{ "sessionId": "s", "status": "failed", "error": "x", "errorCode": "c" }] });
        assert_eq!(runs(&report).unwrap(), report);
        let global = &spec.global.as_ref().unwrap().schema;
        assert!(global(&json!({ "settled": false })).is_ok());
        assert!(global(&json!(null)).is_err());
    }
}
