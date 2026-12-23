//! What a phone can do with DSH: list, open, start and steer its
//! conversations, answer its questions and approvals. Every change goes through
//! the calls DSH's own windows make, so a phone can do no more than they can.
mod admission;
mod calls;
mod events;
mod threads;
mod voice;

pub use events::Event;
pub use voice::Screen;
use crate::{
    capabilities::rate_limits,
    catalog::{Catalog, Selection},
    config::PhoneConfig,
    history::Entry,
    host::Phone,
    rpc::Fault,
    turns::{Asset, Turn},
    uploads::Uploads,
    voice::{Setup as VoiceSetup, Voice},
};
use async_trait::async_trait;
use futures::future::{BoxFuture, Shared};
use serde_json::{Value, json};
use std::{
    any::Any,
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::{sync::Notify, time::Instant};
use tokio_util::sync::CancellationToken;

/// How long a question waits for the phone that had it to come back.
const PHONE_RETURNS: Duration = Duration::from_secs(120);
/// A phone that had a conversation open this recently still wants it.
const ADOPT: Duration = Duration::from_secs(600);

/// A conversation as DSH holds it at one moment.
#[derive(Clone, Default)]
pub struct Conversation {
    pub messages: Vec<Value>,
    pub created: Option<f64>,
    /// The folder it works in now.
    pub cwd: Option<String>,
    /// The model its log last names.
    pub model: Option<Selection>,
    /// Another value whenever anything was added.
    pub revision: u64,
    /// Another value whenever earlier messages were replaced.
    pub branch: String,
}
#[derive(Default)]
pub struct Model {
    pub images: bool,
    pub tiers: Vec<Value>,
    /// What replaces it, and when it goes, in milliseconds.
    pub upgrade: Option<(String, Option<i64>)>,
}
/// Keeps a speed for as long as it is held.
pub type Hold = Box<dyn Any + Send>;

/// DSH, as far as a phone needs it.
#[async_trait]
pub trait Dsh: Send + Sync + 'static {
    /// A call DSH's own windows make, such as `session/prompt`, with the same
    /// request and answer.
    async fn call(&self, method: &'static str, request: Value) -> Result<Value, Fault>;
    /// Load a conversation's agent and report what it does from here on.
    async fn open(&self, id: &str) -> Result<(), Fault>;
    /// Read a conversation without loading its agent.
    async fn read(&self, id: &str) -> Result<Arc<Conversation>, Fault>;
    /// Wait until its agent has stopped and everything it did was reported.
    async fn idle(&self, id: &str);
    /// Condense its older history; whether there was anything to condense.
    /// `None` is a conversation that cannot be condensed.
    async fn compact(&self, id: &str, stop: &CancellationToken) -> Option<Result<bool, Fault>>;
    /// `{id, path, title, sessionIds, createdAt, updatedAt}`, in DSH's order.
    fn workspaces(&self) -> Vec<Value>;
    fn archived(&self) -> Vec<String>;
    fn permission(&self, id: &str) -> Option<String>;
    fn set_permission(&self, id: &str, preset: &str);
    /// Its `tokenUsage` and `contextPressure` readings.
    async fn tokens(&self, id: &str) -> Value;
    async fn skills(&self, cwd: &str) -> Vec<Value>;
    /// The media type and bytes of an attachment.
    async fn picture(&self, id: &str, attachment: &Value) -> Result<(String, Vec<u8>), Fault>;
    /// Put a picture where the account's own apps can load it.
    async fn publish(&self, media: &str, data: &[u8]) -> Option<Asset>;
    /// The account's limits, as DSH's quota view reads them.
    async fn quota(&self) -> Option<Value>;
    /// The account's usage profile.
    async fn profile(&self) -> Option<Value>;
    fn model(&self, provider: &str, model: &str) -> Model;
    fn speed(&self, id: &str) -> Option<String>;
    async fn set_speed(&self, id: &str, mode: &str) -> Result<(), Fault>;
    fn hold_speed(&self, id: &str, mode: &str) -> Option<Hold>;
    /// Whether its agent is in a turn.
    fn working(&self, id: &str) -> bool;
    /// The messages that wait for its agent.
    fn waiting(&self, id: &str) -> Vec<Value>;
    /// Leave a message for its next turn without starting one.
    fn note(&self, id: &str, message: Value) -> bool;
    /// Write down everything it holds; whether that was done.
    async fn flush(&self, id: &str) -> bool;
    /// Whether someone who says this in a call wants to end it.
    async fn hangs_up(&self, text: &str) -> bool;
}

/// The newest `N` entries under their keys.
struct Recent<V, const N: usize> {
    map: HashMap<String, V>,
    order: VecDeque<String>,
}
impl<V, const N: usize> Default for Recent<V, N> {
    fn default() -> Self {
        Self { map: HashMap::new(), order: VecDeque::new() }
    }
}
impl<V, const N: usize> Recent<V, N> {
    fn set(&mut self, key: String, value: V) {
        if self.map.insert(key.clone(), value).is_none() {
            self.order.push_back(key);
            if self.order.len() > N
                && let Some(old) = self.order.pop_front()
            {
                self.map.remove(&old);
            }
        }
    }
    fn get(&self, key: &str) -> Option<&V> {
        self.map.get(key)
    }
}

type Job = Shared<BoxFuture<'static, ()>>;
fn job(work: impl Future<Output = ()> + Send + 'static) -> Job {
    use futures::FutureExt;
    let task = tokio::spawn(work);
    async move { drop(task.await) }.boxed().shared()
}

/// A reply the model is still writing.
struct Writing {
    id: String,
    text: String,
}
struct Running {
    turn: Turn,
    /// What the person sent, as the phone shows it; a compaction has none.
    user: Option<Value>,
    /// The messages from before this turn, and whether the sent one has been
    /// found among the later ones.
    prior: HashSet<String>,
    committed: bool,
    cwd: Option<String>,
    queued: Option<Value>,
    ended: Option<Value>,
    finishing: bool,
    writing: Option<Writing>,
    compaction: Option<String>,
    /// How often earlier messages were replaced since it began.
    replaced: u32,
    /// Work its end waits for: pictures being read, and messages being added.
    pictures: Vec<Job>,
    steers: Vec<Job>,
    results: HashMap<String, u32>,
    speed: Option<Hold>,
    stop: CancellationToken,
}
impl Running {
    fn new(turn: Turn, stop: CancellationToken) -> Self {
        Self {
            turn,
            user: None,
            prior: HashSet::new(),
            committed: false,
            cwd: None,
            queued: None,
            ended: None,
            finishing: false,
            writing: None,
            compaction: None,
            replaced: 0,
            pictures: vec![],
            steers: vec![],
            results: HashMap::new(),
            speed: None,
            stop,
        }
    }
    fn accepts_more(&self) -> bool {
        self.user.is_some() && !self.finishing && self.ended.is_none() && !self.stop.is_cancelled()
    }
}
/// A turn on its way to DSH, which holds the conversation until it is running.
#[derive(Clone)]
struct Launch {
    number: u64,
    queued: Option<Value>,
    submitted: bool,
    stop: CancellationToken,
}

#[derive(Default)]
struct State {
    closed: bool,
    /// The connections that have each conversation open.
    watching: HashMap<String, Vec<Phone>>,
    /// Which conversations each phone had open, and when it last opened them.
    opened: HashMap<String, HashMap<String, Instant>>,
    running: HashMap<String, Running>,
    starting: HashMap<String, Launch>,
    launches: u64,
    queues: HashMap<String, Vec<Value>>,
    /// What the phone called the source of a conversation it created.
    sources: Recent<String, 500>,
    /// A phone merges items by id: one it watched arrive keeps the id it was
    /// shown with, under `thread id \0 committed id`.
    shown: Recent<String, 2000>,
    shown_turns: Recent<String, 2000>,
    submissions: Recent<String, 2000>,
    indexes: Recent<(u64, Arc<Vec<Entry>>), 100>,
    /// The first entry of a connection's first page, for pages by number.
    offsets: HashMap<(String, String), (String, String)>,
    /// Conversations made only to name another one.
    titles: HashMap<String, Instant>,
    last_prompt: String,
    searches: HashMap<String, (Vec<String>, Phone)>,
}
fn shown_key(id: &str, item: &str) -> String {
    format!("{id}\0{item}")
}
impl State {
    fn emit(&self, id: &str, method: &str, params: Value) {
        for phone in self.watching.get(id).into_iter().flatten() {
            phone.notify(method, params.clone());
        }
    }
    fn item(&self, id: &str, turn: &str, stage: &str, item: &Value) {
        let now = chrono::Utc::now().timestamp_millis();
        let (method, at) =
            if stage == "started" { ("item/started", "startedAtMs") } else { ("item/completed", "completedAtMs") };
        self.emit(id, method, json!({ "threadId": id, "turnId": turn, "item": item, at: now }));
    }
    fn status(&self, id: &str, flags: Option<&[&str]>) {
        let status = match flags {
            Some(flags) => json!({ "type": "active", "activeFlags": flags }),
            None => json!({ "type": "idle" }),
        };
        self.emit(id, "thread/status/changed", json!({ "threadId": id, "status": status }));
    }
    fn busy(&self, id: &str) -> bool {
        self.running.contains_key(id) || self.starting.contains_key(id)
    }
    fn turn(&mut self, id: &str, turn: &str) -> Option<&mut Running> {
        self.running.get_mut(id).filter(|running| running.turn.id == turn)
    }
    fn watch(&mut self, id: &str, phone: &Phone) {
        if phone.gone() {
            return;
        }
        let phones = self.watching.entry(id.into()).or_default();
        // One phone has one live connection per conversation: an older one of
        // the same phone would only double its updates.
        phones.retain(|held| held != phone && (phone.client().is_none() || held.client() != phone.client()));
        phones.push(phone.clone());
        if let Some(client) = phone.client() {
            self.opened.entry(client.into()).or_default().insert(id.into(), Instant::now());
        }
    }
    /// The phone driving a conversation's running turn.
    fn driver(&self, id: &str) -> Option<(String, Phone)> {
        let running = self.running.get(id)?;
        let phone = self.watching.get(id)?.iter().find(|phone| phone.client().is_some())?;
        Some((running.turn.id.clone(), phone.clone()))
    }
}

pub struct Options {
    pub dsh: Arc<dyn Dsh>,
    /// How DSH names itself to the phone.
    pub user_agent: String,
    /// Where the phone's own defaults are kept.
    pub config: Option<PathBuf>,
    pub home: String,
    /// What live voice needs; without it there is none.
    pub voice: Option<VoiceSetup>,
}
pub struct Core {
    dsh: Arc<dyn Dsh>,
    user_agent: String,
    home: String,
    catalog: Catalog,
    config: PhoneConfig,
    uploads: Uploads,
    state: Mutex<State>,
    arrived: Notify,
    /// Called into only while `state` is not held: it calls back.
    voice: Option<Voice>,
}
/// DSH's side of every connected phone. Clones share it.
#[derive(Clone)]
pub struct Bridge(Arc<Core>);
impl std::ops::Deref for Bridge {
    type Target = Core;
    fn deref(&self) -> &Core {
        &self.0
    }
}

fn thread_id(params: &Value) -> Result<&str, Fault> {
    params["threadId"].as_str().filter(|id| !id.is_empty()).ok_or_else(|| Fault::no_thread(""))
}
/// `base` with the fields of `more` over it.
fn with(mut base: Value, more: Value) -> Value {
    if let (Some(base), Value::Object(more)) = (base.as_object_mut(), more) {
        base.extend(more);
    }
    base
}
const BUSY: &str = "A turn is already running in this conversation";

impl Bridge {
    pub fn new(options: Options) -> Self {
        Self(Arc::new_cyclic(|core| Core {
            voice: options.voice.map(|setup| Voice::new(setup, Arc::new(voice::Worker(core.clone())))),
            catalog: Catalog::new(options.dsh.clone()),
            dsh: options.dsh,
            user_agent: options.user_agent,
            home: options.home,
            config: PhoneConfig::open(options.config),
            uploads: Uploads::default(),
            state: Mutex::default(),
            arrived: Notify::new(),
        }))
    }
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
    fn subscribe(&self, id: &str, phone: Option<&Phone>) {
        if let Some(phone) = phone {
            self.state().watch(id, phone);
            self.arrived.notify_waiters();
        }
    }
    /// Pictures a phone has uploaded belong to the account it paired with.
    pub fn clear_uploads(&self) {
        self.uploads.clear();
    }
    /// Stop for good: nothing more is started for a phone.
    pub fn close(&self) {
        let mut state = self.state();
        state.closed = true;
        state.running.values_mut().for_each(|running| running.speed = None);
        drop(state);
        self.uploads.clear();
        if let Some(voice) = &self.voice {
            voice.stop_all();
        }
    }
    /// A phone that reconnects carries on with what its earlier connection had
    /// open, so a running turn keeps reaching it.
    fn adopt(&self, phone: &Phone) {
        let mut state = self.state();
        let Some(opened) = phone.client().and_then(|client| state.opened.get_mut(client)) else { return };
        opened.retain(|_, at| at.elapsed() <= ADOPT);
        let threads: Vec<String> = opened.keys().cloned().collect();
        for id in threads.iter().filter(|id| state.watching.contains_key(*id)).cloned().collect::<Vec<_>>() {
            state.watch(&id, phone);
        }
        drop(state);
        self.arrived.notify_waiters();
    }
    fn forget(&self, phone: &Phone) {
        let mut state = self.state();
        state.watching.values_mut().for_each(|phones| phones.retain(|held| held != phone));
        state.searches.retain(|_, (_, held)| held != phone);
        state.offsets.retain(|(held, _), _| held != phone.id());
    }
    /// The folders of DSH's workspaces and conversations: the only places a
    /// phone may search or run git.
    async fn folders(&self) -> Vec<String> {
        let list = self.dsh.call("session/list", json!({})).await.unwrap_or(Value::Null);
        let items = list["items"].as_array().into_iter().flatten().map(|item| &item["cwd"]);
        let workspaces = self.dsh.workspaces();
        let folders = workspaces.iter().map(|entry| &entry["path"]).chain(items).filter_map(Value::as_str);
        folders.filter(|folder| !folder.is_empty()).map(str::to_owned).collect()
    }
    /// DSH's token count and context size as the phone's usage ring.
    async fn token_usage(&self, id: &str) -> Option<Value> {
        let values = self.dsh.tokens(id).await;
        let used = values.get("tokenUsage").filter(|used| used.is_object())?;
        let count = |key: &str| used[key].as_i64().unwrap_or(0);
        let breakdown = |total: i64, input: i64, cached: i64, output: i64, written: i64| {
            json!({
                "totalTokens": total, "inputTokens": input, "cachedInputTokens": cached, "cacheWriteInputTokens": written,
                "outputTokens": output, "reasoningOutputTokens": 0,
            })
        };
        let (cached, written, output) = (count("cacheReadTokens"), count("cacheWriteTokens"), count("outputTokens"));
        let input = count("uncachedInputTokens") + cached + written;
        let pressure = values["contextPressure"]["pressureTokens"].as_i64().unwrap_or(0);
        Some(json!({
            "total": breakdown(input + output, input, cached, output, written), "last": breakdown(pressure, pressure, 0, 0, 0),
            "modelContextWindow": values["contextPressure"]["contextWindow"],
        }))
    }
    async fn limits(&self) -> Value {
        rate_limits(self.dsh.quota().await.as_ref())
    }
}

#[cfg(test)]
#[path = "bridge_tests.rs"]
mod tests;
