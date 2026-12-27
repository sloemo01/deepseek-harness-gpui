//! This host as a phone reaches it through the ChatGPT app: every change goes
//! through the calls DSH's own windows make, and what a conversation does comes
//! from the same stream they follow (index.js:564–635).
use super::*;
use dsh_api_remotes::units::u010b::events::{HostWaterfallError, WaterfallCall};
use dsh_core_agent::{Agent, UserMessage, units::u031b::AgentRuntimeStatus};
use dsh_cordis::{Context as Owner, Plugin, Runtime, SharedNext, SharedWaterfallListener};
use dsh_experimental_codex_remote::{
    assets::Assets,
    bridge::{Bridge, Conversation, Dsh, Event, Hold, Model, Options as BridgeOptions},
    catalog::Selection,
    host::Host,
    voice::Setup,
    relay::{BASE, Failure, Net, Options as RelayOptions, Relay},
    rpc::Fault,
    turns::Asset,
};
use dsh_experimental_codex_subscription::{
    PROVIDER, Subscription, USER_AGENT,
    preferences::{NS, status, update},
};
use dsh_prelude::chrono::DateTime;
use std::{
    collections::VecDeque,
    sync::{Mutex, MutexGuard, OnceLock, Weak},
};
use tokio::sync::watch;
use TokioCancellationToken as CancellationToken;

/// How long a finished agent's last entries may take to reach the phone.
const SETTLE: Duration = Duration::from_secs(5);
/// Conversations kept as they were last read.
const READ: usize = 8;

type Answer = Result<Option<Value>, HostWaterfallError>;

fn locked<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
fn fault(error: RemoteFailure) -> Fault {
    Fault::host(error.code, error.message)
}
fn request<T: DeserializeOwned>(value: Value) -> Result<T, Fault> {
    dsh_prelude::serde_json::from_value(value).map_err(|error| Fault::invalid(error.to_string()))
}
fn millis(time: &str) -> Value {
    DateTime::parse_from_rfc3339(time).map_or(Value::Null, |time| json!(time.timestamp_millis()))
}

/// A conversation whose events the phones see, and how far they have come.
struct Feed {
    seen: watch::Receiver<i64>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Feed {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// DSH as the phones' side of it knows it.
struct Desk {
    backend: Weak<BrowserBackend>,
    subscription: Arc<Subscription>,
    assets: Assets,
    bridge: OnceLock<Bridge>,
    feeds: Mutex<HashMap<String, Feed>>,
    read: Mutex<VecDeque<(String, Arc<Conversation>)>>,
}

/// A conversation's log as the phone needs it.
fn conversation(header: &CoreSessionHeader, events: &[EventEnvelope]) -> Conversation {
    let last = |kind: &str| events.iter().rev().find(|event| event.kind == kind);
    let replaced = events.iter().rev().find(|event| replaces(event.surface_op.as_ref()) || event.kind == "compaction/end");
    Conversation {
        messages: dsh_core_session::units::u023a::surface::derive_message_values(events).unwrap_or_default(),
        created: Some(header.created_at as f64),
        cwd: last("working-directory/change")
            .and_then(|event| event.data["cwd"].as_str().map(str::to_owned))
            .or_else(|| header.cwd.clone()),
        model: last("model/selection").and_then(|event| selection(&event.data)),
        revision: events.len() as u64,
        branch: replaced.map_or_else(String::new, |event| event.seq.get().to_string()),
    }
}
fn selection(value: &Value) -> Option<Selection> {
    Some(Selection {
        provider: value["provider"].as_str()?.into(),
        model: value["model"].as_str()?.into(),
        effort: value["reasoningEffort"].as_str().map(str::to_owned),
    })
}
/// Whether an entry took the place of earlier messages.
fn replaces(op: Option<&Value>) -> bool {
    op.is_some_and(|op| op.get("op").unwrap_or(op).as_str() != Some("append"))
}

impl Desk {
    fn backend(&self) -> Result<Arc<BrowserBackend>, Fault> {
        self.backend.upgrade().ok_or_else(|| Fault::internal("DSH is closing"))
    }
    fn agent(&self, id: &str) -> Option<Arc<Agent>> {
        self.backend.upgrade()?.agent_host.live_registry().get(&CoreSessionId::from(id))
    }
    /// Show one frame of a conversation's stream to the phones that have it open.
    fn show(&self, id: &str, frame: &Value) -> Option<i64> {
        let bridge = self.bridge.get()?;
        if frame["type"] == "assistant-stream" {
            bridge.on_stream(id, &frame["frame"]);
            return None;
        }
        let entry = frame.get("event").filter(|_| frame["type"] == "event")?;
        let parsed: Option<EventEnvelope> = dsh_prelude::serde_json::from_value(entry.clone()).ok();
        bridge.on_event(id, Event {
            kind: entry["type"].as_str().unwrap_or(""),
            data: &entry["data"],
            replaces: replaces(entry.get("surfaceOp").filter(|op| !op.is_null())),
            message: parsed.as_ref().and_then(dsh_core_session::units::u023a::surface::derive_event_message_value),
        });
        entry["seq"].as_i64()
    }
    async fn follow(self: &Arc<Self>, id: &str) -> Result<(), Fault> {
        let backend = self.backend()?;
        if locked(&self.feeds).get(id).is_some_and(|feed| !feed.task.is_finished()) {
            // Its agent may have been put away since.
            backend.agent_host.resolve_agent(id).await.map_err(|error| Fault::host(error.code, error.message))?;
            backend.forward_live_session_events(id);
            return Ok(());
        }
        let follow = json!({
            "address": {"kind": "session", "sessionId": id}, "activate": true, "assistantStream": true, "maxMessages": 1,
        });
        let mut stream = backend.session_follow_stream(request(follow)?).await.map_err(fault)?;
        let cursor = match stream.next().await {
            Some(Ok(Some(frame))) => frame["cursor"].as_i64().unwrap_or(-1),
            Some(Err(error)) => return Err(fault(error)),
            _ => return Err(Fault::no_thread(id)),
        };
        let (place, seen) = watch::channel(cursor);
        let (desk, name) = (Arc::downgrade(self), id.to_owned());
        let task = tokio::spawn(async move {
            while let Some(Ok(frame)) = stream.next().await {
                let (Some(frame), Some(desk)) = (frame, desk.upgrade()) else { continue };
                if let Some(seq) = desk.show(&name, &frame) {
                    place.send_replace(seq);
                }
            }
        });
        // Another phone can have opened it meanwhile; its events count once.
        let mut feeds = locked(&self.feeds);
        if feeds.get(id).is_none_or(|feed| feed.task.is_finished()) {
            feeds.insert(id.into(), Feed { seen, task });
        } else {
            task.abort();
        }
        Ok(())
    }
    /// The values of a subscription call that answered.
    async fn account(&self, method: &str) -> Option<Value> {
        let mut answer = self.subscription.rpc(method, json!({})).await;
        (answer["ok"] == true).then(|| answer["value"].take())
    }
}

/// [`Desk`] behind the trait a bridge takes.
struct Door(Arc<Desk>);

#[async_trait]
impl Dsh for Door {
    async fn call(&self, method: &'static str, value: Value) -> Result<Value, Fault> {
        let backend = self.0.backend()?;
        let answer = match method {
            "session/list" => backend.session_list().await,
            "session/search" => backend.session_search(request(value)?).await,
            "session/create" => match backend.session_create(request(value)?).await {
                // The conversation exists; only its place in a workspace failed.
                Err(error) if error.code == "session/workspace-attach-failed" && error.details.contains_key("sessionId") => {
                    Ok(json!({ "sessionId": error.details["sessionId"] }))
                }
                answer => answer,
            },
            "session/fork" => backend.session_fork(request(value)?).await,
            "session/rename" => backend.session_rename(request(value)?).await,
            "session/prompt" => backend.session_prompt(request(value)?, None).await,
            "session/cancel" => backend.session_cancel(value["sessionId"].as_str().unwrap_or("").into()).await,
            "session/selectModel" => backend.session_select_model(request(value)?).await,
            "session/modelCatalog" => {
                let default = backend.default_model_service.current_model();
                let mut catalog =
                    encode(build_model_catalog(backend.model_registry.as_ref(), &default).await).map_err(fault)?;
                self.0.subscription.enrich(&mut catalog).await;
                Ok(catalog)
            }
            "workspace/archiveSession" => backend.workspace_archive(request(value)?, true).await,
            "workspace/unarchiveSession" => backend.workspace_unarchive(request(value)?).await,
            _ => return Err(Fault::internal(format!("{method} is not available"))),
        };
        answer.map_err(fault)
    }
    async fn open(&self, id: &str) -> Result<(), Fault> {
        self.0.follow(id).await
    }
    async fn read(&self, id: &str) -> Result<Arc<Conversation>, Fault> {
        let backend = self.0.backend()?;
        let live = backend.runtime.materialized_session(&CoreSessionId::from(id)).map(|session| session.len() as u64);
        if let Some((_, held)) = locked(&self.0.read).iter().find(|(name, held)| name == id && Some(held.revision) == live) {
            return Ok(held.clone());
        }
        let (header, events) = backend.read_session(id).await.map_err(fault)?;
        let read = Arc::new(conversation(&header, &events));
        let mut held = locked(&self.0.read);
        held.retain(|(name, _)| name != id);
        held.push_back((id.into(), read.clone()));
        if held.len() > READ {
            held.pop_front();
        }
        Ok(read)
    }
    async fn idle(&self, id: &str) {
        let Some(agent) = self.0.agent(id) else { return };
        agent.when_idle().await;
        let last = agent.event_count().checked_sub(1).and_then(|index| agent.event_at(index)).map_or(-1, |event| event.seq.get() as i64);
        let Some(mut seen) = locked(&self.0.feeds).get(id).map(|feed| feed.seen.clone()) else { return };
        let _ = tokio::time::timeout(SETTLE, seen.wait_for(|seq| *seq >= last)).await;
    }
    async fn compact(&self, id: &str, stop: &CancellationToken) -> Option<Result<bool, Fault>> {
        let backend = self.0.backend().ok()?;
        let agent = backend.agent_host.live_registry().get(&CoreSessionId::from(id))?;
        let preset = backend.command_preset_scope(&agent);
        let (controller, signal) = AbortController::new();
        let target = Arc::new(LiveSlashCommandAgent { agent, preset });
        let run = backend.command_runtime.execute(target, "/compact", &[], &signal);
        tokio::pin!(run);
        let result = tokio::select! {
            result = &mut run => result,
            _ = stop.cancelled() => {
                controller.abort(None);
                run.await
            }
        };
        Some(match result.map(encode) {
            Ok(Ok(value)) if value["kind"] == "error" => {
                Err(Fault::host("session/compaction-failed", value["text"].as_str().unwrap_or("").to_owned()))
            }
            Ok(Ok(value)) => Ok(!value["sourceEventSeq"].is_null()),
            Ok(Err(error)) => Err(fault(error)),
            Err(error) if error.is_abort() => Err(Fault::cancelled()),
            Err(error) => Err(Fault::host("session/compaction-failed", error.message)),
        })
    }
    fn workspaces(&self) -> Vec<Value> {
        let Ok(backend) = self.0.backend() else { return vec![] };
        let baseline = encode(backend.baseline()).unwrap_or_default();
        let spaces = baseline["items"].as_array().cloned().unwrap_or_default();
        let space = |space: Value| {
            let at = |key: &str| space[key].as_str().map_or_else(|| space[key].clone(), millis);
            json!({
                "id": space["workspaceId"], "path": space["path"], "title": space["title"],
                "sessionIds": space["sessionIds"], "createdAt": at("createdAt"), "updatedAt": at("updatedAt"),
            })
        };
        spaces.into_iter().map(space).collect()
    }
    fn archived(&self) -> Vec<String> {
        self.0.backend().map(|backend| backend.baseline().archived_session_ids.iter().map(ToString::to_string).collect()).unwrap_or_default()
    }
    fn permission(&self, id: &str) -> Option<String> {
        let backend = self.0.backend().ok()?;
        let plane = backend.permissions.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        plane.as_ref()?.service().current_for(&CoreSessionId::from(id))
    }
    fn set_permission(&self, id: &str, preset: &str) {
        let Ok(backend) = self.0.backend() else { return };
        let Some(session) = backend.live_permission_session(&CoreSessionId::from(id)) else { return };
        let service = backend
            .permissions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(|plane| plane.service());
        if let Some(service) = service
            && let Err(error) = service.set(session.as_ref(), preset)
        {
            tracing::warn!("codex-subscription: the phone's permission was not set: {error}");
        }
    }
    async fn tokens(&self, id: &str) -> Value {
        let Ok(backend) = self.0.backend() else { return Value::Null };
        let Ok(ask) = request(json!({ "sessionId": id })) else { return Value::Null };
        let mut read = backend.session_projections(ask).await.unwrap_or_default();
        json!({ "tokenUsage": read["values"]["tokenUsage"].take(), "contextPressure": read["values"]["contextPressure"].take() })
    }
    async fn skills(&self, cwd: &str) -> Vec<Value> {
        let Ok(backend) = self.0.backend() else { return vec![] };
        let listed = backend.skills.list(cwd.to_owned()).await;
        let listed = listed.map_err(|error| tracing::debug!("codex-subscription: skills: {error}")).ok();
        match listed.and_then(|listed| encode(listed).ok()) {
            Some(Value::Array(skills)) => skills,
            Some(mut value) => match value["skills"].take() {
                Value::Array(skills) => skills,
                _ => vec![],
            },
            None => vec![],
        }
    }
    async fn picture(&self, id: &str, attachment: &Value) -> Result<(String, Vec<u8>), Fault> {
        let ask = json!({ "sessionId": id, "attachment": attachment });
        let value = self.0.backend()?.session_attachment(request(ask)?).await.map_err(fault)?;
        let data = value["data"].as_str().and_then(|data| base64::Engine::decode(&base64::engine::general_purpose::STANDARD, data).ok());
        let media = value["mediaType"].as_str().or(attachment["mediaType"].as_str()).unwrap_or("image/png");
        Ok((media.into(), data.ok_or_else(|| Fault::internal("the picture could not be read"))?))
    }
    async fn publish(&self, media: &str, data: &[u8]) -> Option<Asset> {
        self.0.assets.publish(media, data).await
    }
    async fn quota(&self) -> Option<Value> {
        self.0.account("usage").await
    }
    async fn profile(&self) -> Option<Value> {
        self.0.account("usage/profile").await
    }
    fn model(&self, provider: &str, model: &str) -> Model {
        (provider == PROVIDER).then(|| self.0.subscription.remote_model(model)).flatten().unwrap_or_default()
    }
    fn speed(&self, id: &str) -> Option<String> {
        self.0.subscription.speed_set(id)
    }
    async fn set_speed(&self, id: &str, mode: &str) -> Result<(), Fault> {
        let patch = json!({ "speedMode": mode });
        let change = |profile: &mut Value| {
            update(profile, Some(id), &patch).then_some(()).ok_or_else(|| failure("settings/rejected", NS))
        };
        self.0.backend()?.settings.write(NS.into(), None, change).await.map(drop).map_err(fault)
    }
    fn hold_speed(&self, id: &str, mode: &str) -> Option<Hold> {
        self.0.subscription.hold_speed(id, mode)
    }
    fn working(&self, id: &str) -> bool {
        self.0.agent(id).is_some_and(|agent| agent.status() == AgentRuntimeStatus::Running)
    }
    fn waiting(&self, id: &str) -> Vec<Value> {
        let held = self.0.agent(id).map(|agent| agent.inbox_state()).unwrap_or_default();
        held.next_step.into_iter().chain(held.next_turn).map(UserMessage::into_value).collect()
    }
    fn note(&self, id: &str, message: Value) -> bool {
        let sent = self.0.agent(id).zip(UserMessage::from_value(message).ok()).map(|(agent, note)| agent.inject(note));
        matches!(sent, Some(Ok(())))
    }
    async fn flush(&self, id: &str) -> bool {
        let (Ok(backend), Some(agent)) = (self.0.backend(), self.0.agent(id)) else { return false };
        matches!(backend.runtime.flush_session(&agent.session()).await, Ok(true))
    }
    async fn hangs_up(&self, text: &str) -> bool {
        self.0.subscription.hangs_up(text).await
    }
}

/// Lets a phone that drives a turn, or the person in a voice call, answer what
/// DSH asks during it. What neither answers goes on to DSH's own window.
struct Asked {
    bridge: Bridge,
    approval: bool,
}
impl SharedWaterfallListener<WaterfallCall, Answer> for Asked {
    fn call(&self, input: WaterfallCall, next: SharedNext<WaterfallCall, Answer>) -> dsh_cordis::BoxFuture<'static, Answer> {
        let (bridge, approval) = (self.bridge.clone(), self.approval);
        Box::pin(async move {
            let agent = input.carrier_agent.as_ref().or(input.request.agent.as_ref());
            let Some(id) = agent.map(|agent| agent.id().to_owned()) else { return next.run().await };
            let stop = CancellationToken::new();
            // Nobody waits for the answer any more once this is dropped.
            let _ends = stop.clone().drop_guard();
            let ask = Value::Object(input.request.fields.clone());
            let screen = if approval { None } else { bridge.asks_on_screen(&id, &ask) };
            let answer = async {
                if approval {
                    bridge.on_approval(&id, &ask, &stop).await.map(|outcome| json!(outcome))
                } else {
                    bridge.on_question(&id, &ask, &stop).await
                }
            };
            let answer = match &input.request.signal {
                Some(signal) => tokio::select! {
                    _ = signal.wait() => None,
                    answer = answer => answer,
                },
                None => answer.await,
            };
            let answer = match answer {
                Some(answer) => Ok(Some(answer)),
                None => next.run().await,
            };
            if let Some(screen) = screen {
                screen.answered(answer.as_ref().ok().and_then(Option::as_ref));
            }
            answer
        })
    }
}

/// Registers [`Asked`] for as long as it stays mounted.
struct Questions {
    plane: Arc<dsh_cordis::EventPlane>,
    bridge: Bridge,
}
#[async_trait]
impl Plugin for Questions {
    fn name(&self) -> &'static str {
        "codex-remote"
    }
    async fn apply(&self, owner: &Owner) -> dsh_prelude::anyhow::Result<()> {
        for (event, approval) in [("approval/request", true), ("user-questions/request", false)] {
            let listener = Asked { bridge: self.bridge.clone(), approval };
            // Before DSH's own window, which would claim the question first.
            self.plane.shared_waterfall::<WaterfallCall, Answer>(event).on(owner, true, listener)?;
        }
        Ok(())
    }
}

/// What the settings ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Wanted {
    phones: bool,
    /// Voice calls made on this computer; a phone's need only the phone.
    voice: bool,
}
/// The phones' side of DSH, and its voice calls. It connects only while the
/// setting asks for it.
pub(super) struct Remote {
    desk: Arc<Desk>,
    bridge: Bridge,
    relay: Arc<Relay>,
    /// Keeps the listeners for questions, once there is somewhere to listen.
    questions: AsyncMutex<Option<Runtime>>,
    /// What is switched on; the lock orders switching.
    switch: AsyncMutex<Wanted>,
}

impl Remote {
    fn new(backend: &Arc<BrowserBackend>, subscription: Arc<Subscription>, root: &Path) -> Result<Arc<Self>, Failure> {
        Self::over(subscription.clone(), backend, subscription, root)
    }
    fn over(
        net: Arc<dyn Net>, backend: &Arc<BrowserBackend>, subscription: Arc<Subscription>, root: &Path,
    ) -> Result<Arc<Self>, Failure> {
        let state = root.join("codex-subscription");
        let desk = Arc::new(Desk {
            backend: Arc::downgrade(backend),
            subscription,
            assets: Assets::new(net.clone(), state.join("remote-images.json")),
            bridge: OnceLock::new(),
            feeds: Mutex::default(),
            read: Mutex::default(),
        });
        let bridge = Bridge::new(BridgeOptions {
            voice: Some(Setup { net: net.clone(), user_agent: USER_AGENT.into(), folder: Some(state.clone()) }),
            dsh: Arc::new(Door(desk.clone())),
            user_agent: USER_AGENT.into(),
            config: Some(state.join("remote-config.json")),
            home: std::env::var("HOME").unwrap_or_default(),
        });
        let _ = desk.bridge.set(bridge.clone());
        let relay = Relay::new(RelayOptions {
            net,
            host: Host::new(Arc::new(bridge.clone())),
            file: state.join("remote-control.json"),
            name: format!("DSH ({})", machine()),
            user_agent: USER_AGENT.into(),
            version: env!("CARGO_PKG_VERSION").into(),
            // Anything but ChatGPT or this machine is refused.
            base: std::env::var("DSH_CODEX_REMOTE_BASE").ok().filter(|base| !base.is_empty()).unwrap_or_else(|| BASE.into()),
        })?;
        Ok(Arc::new(Self {
            desk,
            bridge,
            relay,
            questions: AsyncMutex::default(),
            switch: AsyncMutex::default(),
        }))
    }
    /// Connect or disconnect, as the settings say.
    async fn follow(&self, wanted: Wanted) {
        let mut on = self.switch.lock().await;
        let was = std::mem::replace(&mut *on, wanted);
        if wanted != Wanted::default() {
            self.listen().await;
        } else if let Some(questions) = self.questions.lock().await.take() {
            questions.shutdown().await;
        }
        if was.voice && !wanted.voice
            && let Some(voice) = self.bridge.voice()
        {
            voice.stop_here();
        }
        if wanted.phones && !was.phones {
            self.relay.enable().await;
        } else if was.phones && !wanted.phones {
            self.relay.disable().await;
            self.bridge.clear_uploads();
        }
        if !wanted.phones {
            self.rest();
        }
    }
    /// Stop following conversations that only a phone needed.
    fn rest(&self) {
        let voice = self.bridge.voice();
        locked(&self.desk.feeds).retain(|id, _| voice.is_some_and(|voice| voice.follows(id)));
    }
    async fn listen(&self) {
        let mut questions = self.questions.lock().await;
        let plane = self.desk.backend.upgrade().and_then(|backend| {
            let bus = backend.host_event_bus.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            bus.as_ref()?.plane.clone()
        });
        let (None, Some(plane)) = (&*questions, plane) else { return };
        let mut runtime = Runtime::new();
        match runtime.mount(&Questions { plane, bridge: self.bridge.clone() }).await {
            Ok(_) => *questions = Some(runtime),
            Err(error) => tracing::warn!("codex-subscription: a phone cannot answer questions: {error}"),
        }
    }
    /// What was sent to the last account's phones is not the next one's.
    pub fn account_changed(&self) {
        self.bridge.clear_uploads();
    }
    /// One call of the composer's voice button.
    pub async fn voice(&self, method: &str, payload: &Value, stop: &CancellationToken) -> Value {
        if method == "voice/start" && !self.switch.lock().await.phones {
            self.rest();
        }
        let profile = self.desk.backend.upgrade().map(|backend| profile(&backend.settings)).unwrap_or_default();
        match codex_voice::rpc(&self.bridge, &profile, method, payload, stop).await {
            Ok(value) => json!({ "ok": true, "value": value }),
            Err((code, message)) => json!({ "ok": false, "error": { "code": code, "message": message } }),
        }
    }
    /// One call of the settings card.
    pub async fn rpc(&self, method: &str, payload: &Value) -> Value {
        let text = |key: &str| payload[key].as_str().unwrap_or("");
        let answer = match method {
            "remote/status" => Ok(self.relay.status()),
            "remote/pair" => self.relay.pair().await,
            "remote/pair-status" => self.relay.pairing_status(text("pairingCode")).await,
            "remote/clients" => self.relay.clients().await,
            "remote/revoke" => self.relay.revoke(text("clientId")).await,
            _ => Err(Failure::new("bad-request", "Unknown request")),
        };
        match answer {
            Ok(value) => json!({ "ok": true, "value": value }),
            Err(error) => json!({ "ok": false, "error": { "code": error.code, "message": error.message } }),
        }
    }
}

/// The calls of the settings card, for the owner only.
pub(super) const METHODS: &[&str] =
    &["remote/status", "remote/pair", "remote/pair-status", "remote/clients", "remote/revoke"];

/// This Mac's name, as the phone lists it.
fn machine() -> String {
    let name = std::process::Command::new("/bin/hostname").output().ok().filter(|output| output.status.success());
    let name = name.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    name.filter(|name| !name.is_empty()).unwrap_or_else(|| "this computer".into())
}

fn profile(settings: &SettingsBackend) -> Value {
    settings.state.lock().map(|rows| rows[NS]["value"].clone()).unwrap_or_default()
}
fn wanted(settings: &SettingsBackend) -> Wanted {
    let settings = status(&profile(settings), None);
    Wanted { phones: settings["remoteControl"] == "on", voice: settings["voiceCall"] == "on" }
}

/// Offer remote control, and follow its setting for as long as `backend` lives.
pub(super) fn install(backend: &Arc<BrowserBackend>, root: &Path) {
    let Some(subscription) = backend.codex_subscription.clone() else { return };
    let remote = match Remote::new(backend, subscription, root) {
        Ok(remote) => remote,
        Err(error) => return tracing::warn!("codex-subscription: phone remote control is unavailable: {}", error.message),
    };
    let _ = backend.codex_remote.set(remote.clone());
    let _ = backend.codex_calls.set(remote.bridge.clone());
    let mut changes = backend.settings.changes.subscribe();
    let settings = Arc::downgrade(backend);
    tokio::spawn(async move {
        loop {
            changes.borrow_and_update();
            let on = settings.upgrade().map(|backend| wanted(&backend.settings)).unwrap_or_default();
            remote.follow(on).await;
            if settings.strong_count() == 0 || changes.changed().await.is_err() {
                remote.follow(Wanted::default()).await;
                return remote.bridge.close();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_experimental_codex_remote::{
        host::{Connection, Outgoing, Phone},
        relay,
    };
    use tokio::sync::mpsc;

    /// A phone on this machine, with what it was sent.
    struct Handset {
        line: Connection,
        inbox: mpsc::UnboundedReceiver<Outgoing>,
        heard: Vec<Value>,
        asked: u64,
    }
    impl Handset {
        fn new(host: &Arc<Host>) -> Self {
            let (out, inbox) = mpsc::unbounded_channel();
            Self { line: host.serve(Phone::new("line", Some("phone".into()), out)), inbox, heard: vec![], asked: 0 }
        }
        async fn next(&mut self) -> Value {
            let next = tokio::time::timeout(Duration::from_secs(20), self.inbox.recv());
            next.await.expect("the phone waits for nothing").expect("the line is open").message
        }
        async fn ask(&mut self, method: &str, params: Value) -> Value {
            self.asked += 1;
            let id = json!(self.asked);
            self.line.receive(json!({ "id": id, "method": method, "params": params }));
            loop {
                let message = self.next().await;
                if message["id"] == id && message["method"].is_null() {
                    assert!(message["error"].is_null(), "{method}: {message}");
                    return message["result"].clone();
                }
                self.heard.push(message);
            }
        }
        async fn hear(&mut self, method: &str) -> Value {
            loop {
                if let Some(at) = self.heard.iter().position(|message| message["method"] == method) {
                    return self.heard.remove(at)["params"].take();
                }
                let message = self.next().await;
                self.heard.push(message);
            }
        }
    }

    async fn desk() -> (Arc<BrowserBackend>, Arc<Remote>, PathBuf) {
        desk_over(None).await
    }
    async fn desk_over(net: Option<Arc<dyn Net>>) -> (Arc<BrowserBackend>, Arc<Remote>, PathBuf) {
        let root = std::env::temp_dir().join(format!("dsh-codex-remote-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let backend = BrowserBackend::open(&root).await.unwrap();
        let subscription = Subscription::new(
            backend.credentials.provider.clone(),
            &root,
            |_| json!({}),
            || "en".into(),
        );
        let subscription = Arc::new(subscription.ok().unwrap());
        let net = net.unwrap_or_else(|| subscription.clone());
        let remote = Remote::over(net, &backend, subscription, &root).ok().unwrap();
        (backend, remote, root)
    }

    #[tokio::test]
    async fn a_phone_starts_follows_and_reads_a_conversation() {
        let (backend, remote, root) = desk().await;
        let folder = root.join("project");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.canonicalize().unwrap().display().to_string();
        backend.workspace_create(request(json!({ "path": path })).unwrap()).await.unwrap();
        let host = Host::new(Arc::new(remote.bridge.clone()));
        let mut phone = Handset::new(&host);
        phone.ask("initialize", json!({ "clientInfo": { "name": "test" } })).await;

        let started = phone.ask("thread/start", json!({ "cwd": path })).await;
        let id = started["thread"]["id"].as_str().expect("a conversation").to_owned();
        let turn = phone
            .ask("turn/start", json!({ "threadId": id, "input": [{ "type": "text", "text": "hello from the phone" }] }))
            .await;
        // No model can be reached here, so the turn ends in a failure.
        assert_eq!(phone.hear("turn/started").await["turn"]["id"], turn["turn"]["id"]);
        let ended = phone.hear("turn/completed").await;
        assert_eq!(ended["turn"]["id"], turn["turn"]["id"]);

        phone.ask("thread/name/set", json!({ "threadId": id, "name": "From a phone" })).await;
        // The first words name it until someone does.
        assert_eq!(phone.hear("thread/name/updated").await["threadName"], "hello from the phone");
        assert_eq!(phone.hear("thread/name/updated").await["threadName"], "From a phone");
        let read = phone.ask("thread/read", json!({ "threadId": id, "includeTurns": true })).await;
        assert!(read.to_string().contains("hello from the phone"), "{read}");
        let listed = phone.ask("thread/list", json!({})).await;
        let row = listed["data"].as_array().unwrap().iter().find(|row| row["id"] == id.as_str()).unwrap();
        assert_eq!((row["name"].as_str(), row["cwd"].as_str()), (Some("From a phone"), Some(path.as_str())));

        phone.ask("thread/archive", json!({ "threadId": id })).await;
        assert_eq!(Door(remote.desk.clone()).archived(), [id.clone()]);
        drop(phone);
        remote.follow(Wanted::default()).await;
        let _ = std::fs::remove_dir_all(root);
    }

    /// The voice service, with both ends of the calls it took.
    #[derive(Default)]
    struct Service(Mutex<Vec<(mpsc::UnboundedSender<Value>, mpsc::UnboundedReceiver<Value>)>>);
    #[async_trait]
    impl Net for Service {
        async fn credentials(&self) -> Option<relay::Credentials> {
            Some(relay::Credentials { access: "fixture".into(), account: "account".into() })
        }
        async fn request(&self, request: relay::Request) -> Result<relay::Response, String> {
            assert_eq!(request.url.path(), "/backend-api/wham/realtime/calls");
            let location = Some("/calls/rtc_test_test".into());
            Ok(relay::Response { status: 201, location, body: json!("v=0 theirs"), ..Default::default() })
        }
        async fn connect(&self, _: url::Url, _: Vec<(&'static str, String)>) -> Result<relay::Socket, relay::Refusal> {
            let (give, frames) = mpsc::unbounded_channel::<Value>();
            let (out, sent) = mpsc::unbounded_channel();
            self.0.lock().unwrap().push((give, sent));
            let out = futures::sink::unfold(out, |out, frame| async move {
                if let relay::Frame::Text(text) = frame {
                    let _ = out.send(dsh_prelude::serde_json::from_str(&text).unwrap());
                }
                Ok::<_, String>(out)
            });
            let frames = futures::stream::unfold(frames, |mut frames| async move {
                Some((Ok(relay::Frame::Text(frames.recv().await?.to_string())), frames))
            });
            Ok(relay::Socket { out: Box::pin(out), frames: Box::pin(frames) })
        }
        async fn upload(&self, _: url::Url, _: Vec<(&'static str, String)>, _: Vec<u8>) -> Result<u16, String> {
            unreachable!("nothing is uploaded")
        }
    }
    async fn until(what: &str, check: impl AsyncFn() -> bool) {
        for _ in 0..1000 {
            if check().await {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{what} never happened");
    }

    #[tokio::test]
    async fn a_call_on_this_computer_works_through_its_conversation() {
        let service = Arc::new(Service::default());
        let (backend, remote, root) = desk_over(Some(service.clone())).await;
        let folder = root.join("project");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.canonicalize().unwrap().display().to_string();
        backend.workspace_create(request(json!({ "path": path })).unwrap()).await.unwrap();
        let created = backend.session_create(request(json!({ "cwd": path })).unwrap()).await.unwrap();
        let id = created["sessionId"].as_str().unwrap().to_owned();
        let stop = CancellationToken::new();
        let rpc = async |method: &str, more: Value| {
            let stop = if method == "voice/start" && !stop.is_cancelled() { stop.clone() } else { CancellationToken::new() };
            let mut payload = json!({ "sessionId": id, "sdp": "v=0 mine" });
            payload.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            remote.voice(method, &payload, &stop).await
        };
        let off = rpc("voice/start", json!({})).await;
        assert_eq!((&off["ok"], &off["error"]["code"]), (&json!(false), &json!("unavailable")));
        assert_eq!(rpc("voice/status", json!({ "sessionId": "" })).await["error"]["code"], "invalid-input");
        let switch = async |choice: &str| {
            let patch = json!({ "voiceCall": choice });
            let write = |profile: &mut Value| update(profile, None, &patch).then_some(()).ok_or_else(|| failure("x", NS));
            backend.settings.write(NS.into(), None, write).await.ok().unwrap();
            remote.follow(wanted(&backend.settings)).await;
        };
        switch("on").await;
        assert_eq!(rpc("voice/start", json!({ "sdp": "offer" })).await["error"]["code"], "operation-error");
        assert_eq!(rpc("voice/start", json!({})).await["value"]["answer"], "v=0 theirs");
        let status = async |key: &str| rpc("voice/status", json!({})).await["value"][key].clone();
        // The request that started it is over, and takes nothing with it.
        stop.cancel();
        assert_eq!((status("active").await, status("working").await), (json!(true), json!(false)));

        // Its agent can end it, and only its agent.
        let (registry, calls) = (ToolRegistry::new(), codex_voice::Calls::default());
        let _tool = codex_voice::register(&registry, &calls).unwrap();
        let schema = registry.schemas(None).remove(0).parameters;
        assert_eq!((&schema["type"], &schema["properties"]), (&json!("object"), &json!({})));
        let agent = remote.desk.agent(&id).unwrap();
        assert!(!registry.available("end_voice_call", &agent));
        assert!(calls.set(remote.bridge.clone()).is_ok());
        assert!(registry.available("end_voice_call", &agent));
        assert_eq!(codex_voice::end(&calls, Some("another"))["ended"], false);

        // What is asked aloud becomes a turn, which no model answers here.
        let (give, mut sent) = service.0.lock().unwrap().pop().unwrap();
        let item = json!({ "id": "d1", "type": "delegation", "target": "client", "content": [{ "type": "input_text", "text": "Run the tests" }] });
        give.send(json!({ "type": "delegation.created", "item": item })).unwrap();
        let door = Door(remote.desk.clone());
        let messages = async || door.read(&id).await.ok().unwrap().messages.clone();
        until("the turn", async || messages().await.iter().any(|message| message.to_string().contains("Run the tests"))).await;
        until("its end", async || !door.working(&id) && status("working").await == false).await;
        let mut heard = vec![];
        while let Ok(message) = sent.try_recv() {
            heard.push(message["content"][0]["text"].as_str().unwrap_or("").to_owned());
        }
        for text in ["[STATUS] DSH is working", "no longer running"] {
            assert!(heard.iter().any(|said| said.contains(text)), "{text}: {heard:?}");
        }

        // What was said waits for the next turn, and is on disk.
        let before = messages().await.len();
        give.send(json!({ "type": "turn.done", "turn": { "role": "user", "transcript": "The colour is blue" } })).unwrap();
        until("the words", async || status("lines").await.to_string().contains("The colour is blue")).await;
        assert_eq!(rpc("voice/stop", json!({})).await["ok"], true);
        assert_eq!(status("active").await, false);
        until("the note", async || !door.waiting(&id).is_empty()).await;
        let note = door.waiting(&id).pop().unwrap();
        assert_eq!(note["source"]["kind"], "codex-subscription-voice");
        assert!(note["content"][0]["text"].as_str().unwrap().contains("The colour is blue"), "{note}");
        assert!(door.flush(&id).await);
        assert_eq!((messages().await.len(), door.working(&id)), (before, false), "no turn was started for it");

        // Switching it off ends a call.
        rpc("voice/start", json!({})).await;
        assert!(registry.available("end_voice_call", &agent));
        assert_eq!(codex_voice::end(&calls, Some(&id))["ended"], true);
        assert_eq!((status("active").await, status("closing").await), (json!(true), json!(true)));
        switch("off").await;
        assert!(!registry.available("end_voice_call", &agent));
        assert_eq!(status("active").await, false);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Nobody is signed in here, so being on ends in a wait for an account.
    #[tokio::test]
    async fn the_setting_switches_it() {
        let (backend, remote, root) = desk().await;
        remote.follow(wanted(&backend.settings)).await;
        let state = || async { remote.rpc("remote/status", &json!({})).await["value"]["status"].clone() };
        assert_eq!(state().await, "stopped");

        let mut changes = backend.settings.changes.subscribe();
        for (choice, on) in [("on", true), ("off", false)] {
            let patch = json!({ "remoteControl": choice });
            let write = |profile: &mut Value| {
                dsh_experimental_codex_subscription::preferences::update(profile, None, &patch)
                    .then_some(())
                    .ok_or_else(|| super::super::internal("rejected"))
            };
            backend.settings.write(NS.into(), None, write).await.ok().unwrap();
            assert!(changes.has_changed().unwrap());
            changes.borrow_and_update();
            assert_eq!(wanted(&backend.settings), Wanted { phones: on, voice: false });
            remote.follow(wanted(&backend.settings)).await;
            assert_eq!(state().await == "stopped", !on);
        }
        assert_eq!(remote.rpc("remote/pair", &json!({})).await["ok"], false);
        let _ = std::fs::remove_dir_all(root);
    }
}
