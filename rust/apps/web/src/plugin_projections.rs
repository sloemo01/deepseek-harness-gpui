//! What pages show of the projections third-party plugins register.
//!
//! The Host folds the shipped projections itself. A plugin's fold is code in
//! the plugin worker (`cordis/src/js_bridge/node_worker.rs`), so its values
//! come from there: with every opening baseline, and as a control frame after
//! each event that changed one.
//!
//! A page keeps the value with the higher sequence and drops what a baseline
//! leaves out. A value therefore never carries a later sequence than the
//! events it was folded from: one that is behind its baseline stays out of it
//! and follows as a frame of its own.
//!
//! Rows of the chat list carry these values as well. A chat that is not open
//! shows the last ones the plugins told, also after a restart of the app.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsh_api_session_controller::units::u003::wire::{
    SessionControlFrame, SessionProjectionBaseline, SessionProjectionChangeValue, SessionProjectionHints,
    SessionProjectionHintsKind, SessionProjectionValues,
};
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsHostServiceHandler};
use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio::sync::broadcast;
use dsh_prelude::{async_trait, tokio, tracing};
use dsh_session_session_projection::units::u038a::SessionProjectionRegistry;

/// How long a chat waits for the plugins' values before it opens without them.
const OPENING_WAIT: Duration = Duration::from_millis(500);
/// Values that come later follow the baseline on another stream; this lets the
/// baseline go first.
const AFTER_BASELINE: Duration = Duration::from_millis(200);
/// How long a chat that closes waits for the plugins' last values.
const CLOSING_WAIT: Duration = Duration::from_secs(5);

/// The projections of one worker. Each worker counts its lists from 1.
#[derive(Default, Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
struct Keys {
    run: String,
    sequence: u64,
    keys: Vec<Key>,
}

#[derive(Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
struct Key {
    key: String,
    /// The plugin counts it up when its values get another meaning.
    version: u64,
    /// Whether rows of the chat list carry it.
    summary: bool,
}

#[derive(Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
struct Changed {
    session_id: String,
    seq: i64,
    changes: Vec<SessionProjectionChangeValue>,
}

/// The values of one chat after its event `seq`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
struct Read {
    seq: i64,
    values: SessionProjectionValues,
}

/// The last values of a chat, each with the version of its key.
#[derive(Default, Deserialize, Serialize)]
#[serde(crate = "dsh_prelude::serde")]
struct Kept {
    seq: i64,
    values: BTreeMap<String, (u64, Value)>,
}

/// The log of a chat that is not open, which the worker cannot read by its id.
pub struct StoredLog {
    pub header: Value,
    pub inherited: u64,
    pub events: Vec<Value>,
}

impl StoredLog {
    fn request(self, id: &str) -> Value {
        let mut chat = serde_json::Map::new();
        chat.insert("id".to_owned(), id.into());
        chat.insert("header".to_owned(), self.header);
        chat.insert("inheritedEventCount".to_owned(), self.inherited.into());
        chat.insert("events".to_owned(), self.events.into());
        Value::Object(chat)
    }
}

pub struct PluginProjections {
    services: dsh_cordis::WeakServices,
    shipped: Arc<SessionProjectionRegistry>,
    frames: broadcast::Sender<SessionControlFrame>,
    keys: Mutex<Keys>,
    kept: Mutex<BTreeMap<String, Kept>>,
    /// The closed chats whose logs the worker folds, one after the other, and
    /// whether another page asked for the same one meanwhile.
    closed: Mutex<HashMap<String, bool>>,
    turn: tokio::sync::Semaphore,
    file: PathBuf,
}

/// The place of a closed chat among those the worker folds.
struct Folding(Arc<PluginProjections>, String);

impl Folding {
    /// `None` if the chat has its place already.
    fn start(plugins: &Arc<PluginProjections>, id: &str) -> Option<Self> {
        let mut closed = plugins.closed.lock().expect("closed chats poisoned");
        if let Some(asked_again) = closed.get_mut(id) {
            *asked_again = true;
            return None;
        }
        closed.insert(id.to_owned(), false);
        Some(Self(plugins.clone(), id.to_owned()))
    }

    fn asked_again(&self) -> bool {
        self.0.closed.lock().expect("closed chats poisoned").get(&self.1) == Some(&true)
    }
}

impl Drop for Folding {
    fn drop(&mut self) {
        self.0.closed.lock().expect("closed chats poisoned").remove(&self.1);
    }
}

struct Listener(std::sync::Weak<PluginProjections>);

#[async_trait]
impl JsHostServiceHandler for Listener {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if !matches!(service, "sessionProjections/keys" | "sessionProjections/changed") {
            return Ok(None);
        }
        let Some(projections) = self.0.upgrade() else { return Ok(Some(Value::Null)) };
        let unreadable = |error| format!("unreadable {service}: {error}");
        if service == "sessionProjections/keys" {
            projections.take_keys(serde_json::from_value(params).map_err(unreadable)?);
        } else {
            let changed: Changed = serde_json::from_value(params).map_err(unreadable)?;
            projections.tell(changed.session_id, changed.seq, changed.changes);
        }
        Ok(Some(Value::Null))
    }
}

impl PluginProjections {
    /// Follow the projections of the profile's plugins; `None` without a worker.
    pub fn follow(
        services: &dsh_cordis::WeakServices,
        shipped: Arc<SessionProjectionRegistry>,
        frames: broadcast::Sender<SessionControlFrame>,
        file: PathBuf,
    ) -> Option<Arc<Self>> {
        let worker = services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)?;
        let kept = std::fs::read(&file).ok().and_then(|saved| serde_json::from_slice(&saved).ok());
        let projections = Arc::new(Self {
            services: services.clone(),
            shipped,
            frames,
            keys: Mutex::default(),
            kept: Mutex::new(kept.unwrap_or_default()),
            closed: Mutex::default(),
            turn: tokio::sync::Semaphore::new(1),
            file,
        });
        worker.bridge().add_host_service_handler(Arc::new(Listener(Arc::downgrade(&projections))));
        // The plugins may have registered before this could listen. A worker
        // that does not run is not started for it.
        let bridge = worker.bridge().clone();
        tokio::spawn(async move { bridge.push_event("sessionProjections/follow", Value::Null).await });
        Some(projections)
    }

    fn take_keys(&self, next: Keys) {
        let mut keys = self.keys.lock().expect("plugin projection keys poisoned");
        if keys.run == next.run && next.sequence <= keys.sequence {
            return;
        }
        *keys = next;
    }

    /// The keys the plugins keep beside the shipped ones, with their versions.
    fn versions(&self, listed: bool) -> BTreeMap<String, u64> {
        let shipped = self.shipped.keys();
        let keys = self.keys.lock().expect("plugin projection keys poisoned");
        let own = keys.keys.iter().filter(|key| !shipped.contains(&key.key) && (key.summary || !listed));
        own.map(|key| (key.key.clone(), key.version)).collect()
    }

    fn keep(&self, id: &str, seq: i64, values: impl IntoIterator<Item = (String, Value)>) {
        let versions = self.versions(false);
        let mut kept = self.kept.lock().expect("kept plugin values poisoned");
        let chat = kept.entry(id.to_owned()).or_default();
        if seq < chat.seq {
            return;
        }
        chat.seq = seq;
        for (key, value) in values {
            if let Some(version) = versions.get(&key) {
                chat.values.insert(key, (*version, value));
            }
        }
    }

    /// Whether plugins keep anything for a chat that the Host does not.
    pub fn any(&self) -> bool {
        let shipped: BTreeSet<String> = self.shipped.keys();
        self.keys.lock().expect("plugin projection keys poisoned").keys.iter().any(|key| !shipped.contains(&key.key))
    }

    /// Send values to every page as one frame.
    fn tell(&self, session_id: String, seq: i64, mut changes: Vec<SessionProjectionChangeValue>) {
        let shipped = self.shipped.keys();
        changes.retain(|change| !shipped.contains(&change.key));
        if seq >= 0 && !changes.is_empty() {
            self.keep(&session_id, seq, changes.iter().map(|change| (change.key.clone(), change.val.clone().into())));
            let _ = self.frames.send(SessionControlFrame::Projection { session_id: session_id.into(), seq, changes });
        }
    }

    fn tell_all(&self, read: Vec<(String, Read)>) {
        for (id, Read { seq, values }) in read {
            let changes = values.into_iter().map(|(key, val)| SessionProjectionChangeValue { key, val: val.into() }).collect();
            self.tell(id, seq, changes);
        }
    }

    /// The values of a chat that is not open, if they are known for this log.
    pub fn join_stored(&self, id: &str, baseline: &mut SessionProjectionBaseline) -> bool {
        let versions = self.versions(false);
        let kept = self.kept.lock().expect("kept plugin values poisoned");
        let Some(chat) = kept.get(id).filter(|chat| chat.seq == baseline.as_of_seq) else { return false };
        let values: SessionProjectionValues = known(chat, &versions).collect();
        let complete = values.len() == versions.len();
        if complete {
            baseline.values.extend(values);
        }
        complete
    }

    /// Add to the row of a chat that is not open what the plugins last told of
    /// it. Such a row gives way to the values the chat opens with.
    pub fn list_kept(&self, id: &str, row: &mut SessionProjectionHints) {
        let versions = self.versions(true);
        let kept = self.kept.lock().expect("kept plugin values poisoned");
        let Some(chat) = kept.get(id) else { return };
        for (key, value) in known(chat, &versions) {
            row.kind = SessionProjectionHintsKind::Cached;
            row.values.insert(key, value);
        }
    }

    /// Add to the row of an open chat what the plugins last told of it. False if
    /// that is not everything they keep for the list, so they have to be asked.
    pub fn list_told(&self, id: &str, row: &mut SessionProjectionHints) -> bool {
        let versions = self.versions(true);
        let kept = self.kept.lock().expect("kept plugin values poisoned");
        let Some(chat) = kept.get(id) else { return versions.is_empty() };
        let values: SessionProjectionValues = known(chat, &versions).collect();
        let complete = values.len() == versions.len();
        if complete && !values.is_empty() {
            // A later value may still be on its way to the page, which takes
            // only what is newer than the row.
            row.as_of_seq = row.as_of_seq.min(chat.seq);
            row.values.extend(values);
        }
        complete
    }

    /// Add to the rows of open chats what the plugins keep for them now.
    pub async fn list_open(self: &Arc<Self>, rows: Vec<(&str, &mut SessionProjectionHints)>) {
        let mut baselines: Vec<_> = rows
            .iter()
            .map(|(_, row)| SessionProjectionBaseline { as_of_seq: row.as_of_seq, values: Default::default() })
            .collect();
        self.join(rows.iter().zip(&mut baselines).map(|((id, _), baseline)| (*id, baseline)).collect()).await;
        let versions = self.versions(true);
        for ((_, row), baseline) in rows.into_iter().zip(baselines) {
            row.values.extend(baseline.values.into_iter().filter(|(key, _)| versions.contains_key(key)));
        }
    }

    /// Write down the values of the chats that still exist.
    pub fn save(&self, exists: impl Fn(&str) -> bool) {
        let mut kept = self.kept.lock().expect("kept plugin values poisoned");
        kept.retain(|id, chat| !chat.values.is_empty() && exists(id));
        let text = serde_json::to_vec(&*kept).unwrap_or_default();
        drop(kept);
        let before = std::fs::read(&self.file).ok();
        if before.as_ref().is_some_and(|saved| *saved == text) || (before.is_none() && text == b"{}") {
            return;
        }
        let partial = self.file.with_extension("partial");
        if let Err(error) = std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, &self.file)) {
            tracing::warn!("the plugins' values of the chat list were not saved: {error}");
        }
    }

    /// Add the plugins' values to the baselines of these chats. A chat comes
    /// with its log when it is not open.
    pub async fn join(self: &Arc<Self>, chats: Vec<(&str, &mut SessionProjectionBaseline)>) {
        if chats.is_empty() || !self.any() {
            return;
        }
        let asked = chats.iter().map(|(id, _)| json!({ "id": id })).collect();
        let this = self.clone();
        let reading = tokio::spawn(async move { this.read(asked).await });
        self.settle(reading, chats).await;
    }

    /// Add what plugins keep for a chat that is not open. They need its whole
    /// log for that, which `log` reads only when the chat's turn has come: many
    /// closed chats at once would otherwise all lie in memory.
    pub async fn join_closed<L>(
        self: &Arc<Self>,
        id: &str,
        log: impl FnOnce() -> L + Send + 'static,
        baseline: &mut SessionProjectionBaseline,
    ) where
        L: Future<Output = Option<StoredLog>> + Send,
    {
        // The page that asked first gets the values, and the others with it.
        let Some(folding) = Folding::start(self, id) else { return };
        let this = self.clone();
        let reading = tokio::spawn(async move {
            let _turn = this.turn.acquire().await;
            let Some(log) = log().await else { return HashMap::new() };
            let read = this.read(vec![log.request(&folding.1)]).await;
            if folding.asked_again() {
                let (this, read) = (this.clone(), read.clone());
                tokio::spawn(async move {
                    tokio::time::sleep(AFTER_BASELINE).await;
                    this.tell_all(read.into_iter().collect());
                });
            }
            read
        });
        self.settle(reading, vec![(id, baseline)]).await;
    }

    /// Take the plugins' last values of open chats that are about to close, so
    /// that their logs need not be folded again for the next page.
    pub async fn keep_closing<'a>(self: &Arc<Self>, ids: impl IntoIterator<Item = &'a str>) {
        if !self.any() {
            return;
        }
        let asked: Vec<Value> = ids.into_iter().map(|id| json!({ "id": id })).collect();
        let this = self.clone();
        let reading = tokio::spawn(async move { this.read(asked).await });
        let _ = tokio::time::timeout(CLOSING_WAIT, reading).await;
    }

    async fn settle(
        self: &Arc<Self>,
        mut reading: tokio::task::JoinHandle<HashMap<String, Read>>,
        chats: Vec<(&str, &mut SessionProjectionBaseline)>,
    ) {
        let mut baselines: HashMap<_, _> = chats.into_iter().map(|(id, baseline)| (id.to_owned(), baseline)).collect();
        let shipped = self.shipped.keys();
        match tokio::time::timeout(OPENING_WAIT, &mut reading).await {
            Ok(read) => {
                let mut behind = Vec::new();
                for (id, read) in read.unwrap_or_default() {
                    match baselines.get_mut(&id) {
                        Some(baseline) if read.seq >= baseline.as_of_seq => join(baseline, read.values, &shipped),
                        _ => behind.push((id, read)),
                    }
                }
                if !behind.is_empty() {
                    let this = self.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(AFTER_BASELINE).await;
                        this.tell_all(behind);
                    });
                }
            }
            Err(_) => {
                tracing::info!(chats = baselines.len(), "the plugins' values follow after the chat opened");
                let this = self.clone();
                tokio::spawn(async move {
                    let read = reading.await.unwrap_or_default();
                    tokio::time::sleep(AFTER_BASELINE).await;
                    this.tell_all(read.into_iter().collect());
                });
            }
        }
    }

    async fn read(&self, chats: Vec<Value>) -> HashMap<String, Read> {
        let Some(worker) = self.services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) else { return HashMap::new() };
        let answer = worker.bridge().call_worker_by_name("sessionProjections/read", Value::Array(chats)).await;
        let read = answer.and_then(|answer| serde_json::from_value(answer).map_err(|error| error.to_string()));
        let read: HashMap<String, Read> = read.unwrap_or_else(|error| {
            tracing::warn!("the plugins' projections cannot be read: {error}");
            HashMap::new()
        });
        for (id, Read { seq, values }) in &read {
            self.keep(id, *seq, values.clone());
        }
        read
    }
}

/// The values whose keys the plugins still keep in the same version.
fn known<'a>(chat: &'a Kept, versions: &'a BTreeMap<String, u64>) -> impl Iterator<Item = (String, Value)> + 'a {
    let same = |(key, (version, _)): &(&String, &(u64, Value))| versions.get(*key) == Some(version);
    chat.values.iter().filter(same).map(|(key, (_, value))| (key.clone(), value.clone()))
}

fn join(baseline: &mut SessionProjectionBaseline, values: SessionProjectionValues, shipped: &BTreeSet<String>) {
    baseline.values.extend(values.into_iter().filter(|(key, _)| !shipped.contains(key)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_cordis::js_bridge::{
        EvalScope, EvalValue, JsActivation, JsBridge, JsBridgeError, JsBridgeProvider, JsDisposeReport,
        JsPluginMetadata, JsPluginSpec,
    };

    /// A worker that answers with these values after a while.
    struct Worker(Mutex<(Duration, Value)>);

    #[async_trait]
    impl JsBridge for Worker {
        fn backend_name(&self) -> &'static str {
            "projections-fixture"
        }
        async fn eval_expression(&self, _: &str, _: &EvalScope) -> Result<EvalValue, JsBridgeError> {
            unreachable!()
        }
        async fn inspect_plugin(&self, _: &str, _: Option<&str>) -> Result<JsPluginMetadata, JsBridgeError> {
            unreachable!()
        }
        async fn activate_plugin(&self, _: &JsPluginSpec, _: &EvalScope) -> Result<JsActivation, JsBridgeError> {
            unreachable!()
        }
        async fn dispose_plugin(&self, _: &str) -> Result<JsDisposeReport, JsBridgeError> {
            unreachable!()
        }
        async fn shutdown(&self) -> Result<(), JsBridgeError> {
            Ok(())
        }
        async fn call_worker_by_name(&self, name: &str, asked: Value) -> Result<Value, String> {
            assert_eq!(name, "sessionProjections/read");
            let (wait, mut answer) = self.0.lock().unwrap().clone();
            if let Some(chats) = answer.as_object_mut() {
                chats.retain(|id, _| asked.as_array().unwrap().iter().any(|chat| chat["id"] == **id));
            }
            tokio::time::sleep(wait).await;
            Ok(answer)
        }
    }

    /// The page's own store: the higher sequence wins, and a baseline takes
    /// away what it leaves out unless that is newer.
    #[derive(Default)]
    struct Page(HashMap<String, (i64, Value)>);

    impl Page {
        fn apply(&mut self, key: &str, seq: i64, value: &Value) {
            if self.0.get(key).is_none_or(|(known, _)| seq > *known) {
                self.0.insert(key.to_owned(), (seq, value.clone()));
            }
        }
        fn open(&mut self, baseline: &SessionProjectionBaseline) {
            for (key, value) in &baseline.values {
                self.apply(key, baseline.as_of_seq, value);
            }
            self.0.retain(|key, (seq, _)| baseline.values.contains_key(key) || *seq > baseline.as_of_seq);
        }
        fn frame(&mut self, frame: SessionControlFrame) {
            let SessionControlFrame::Projection { seq, changes, .. } = frame else { panic!("{frame:?}") };
            for change in changes {
                self.apply(&change.key, seq, &change.val);
            }
        }
        fn shows(&self, key: &str) -> Option<&Value> {
            self.0.get(key).map(|(_, value)| value)
        }
    }

    fn baseline(as_of_seq: i64) -> SessionProjectionBaseline {
        SessionProjectionBaseline { as_of_seq, values: [("title".to_owned(), json!("shipped"))].into() }
    }

    fn no_file() -> PathBuf {
        PathBuf::from("/nonexistent/values.json")
    }

    fn keys(run: &str, sequence: u64, keys: &[&str]) -> Keys {
        let keys = keys.iter().map(|key| Key { key: (*key).to_owned(), version: 1, summary: *key != "unlisted" }).collect();
        Keys { run: run.to_owned(), sequence, keys }
    }

    #[tokio::test(start_paused = true)]
    async fn a_page_ends_with_the_newest_value_however_late_the_worker_is() {
        let worker = Arc::new(Worker(Mutex::new((Duration::ZERO, Value::Null))));
        let answer = |wait: u64, seq: i64, count: u64| {
            let values = json!({ "chat": { "seq": seq, "values": { "count": count } } });
            *worker.0.lock().unwrap() = (Duration::from_millis(wait), values);
        };
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(worker.clone())).await.unwrap();
        let (frames, mut sent) = broadcast::channel(16);
        let plugins =
            PluginProjections::follow(&runtime.weak_services(), SessionProjectionRegistry::new(), frames, no_file())
                .expect("a worker");
        let count = |value: u64| vec![SessionProjectionChangeValue { key: "count".into(), val: json!(value).into() }];

        // Without such a plugin nothing is asked.
        answer(60_000, 0, 0);
        let mut plain = baseline(9);
        plugins.join(vec![("chat", &mut plain)]).await;
        assert_eq!(plain, baseline(9));
        plugins.take_keys(keys("one", 1, &["count"]));

        // In time: the value comes with the chat, and a later event changes it.
        answer(10, 9, 5);
        let (mut page, mut opened) = (Page::default(), baseline(9));
        plugins.join(vec![("chat", &mut opened)]).await;
        page.open(&opened);
        assert_eq!(page.shows("count"), Some(&json!(5)));
        plugins.tell("chat".into(), 10, count(6));
        page.frame(sent.recv().await.unwrap());
        assert_eq!(page.shows("count"), Some(&json!(6)));

        // Behind the chat, or too late: it opens without the value, which
        // follows with its own place in the log. The next change still counts.
        for (wait, seq) in [(10, 12), (2_000, 15)] {
            answer(wait, seq, 7);
            let mut opened = baseline(15);
            plugins.join(vec![("chat", &mut opened)]).await;
            assert_eq!(opened, baseline(15));
            page.open(&opened);
            assert_eq!(page.shows("count"), None);
            page.frame(sent.recv().await.unwrap());
            assert_eq!(page.shows("count"), Some(&json!(7)));
            plugins.tell("chat".into(), seq + 1, count(8));
            page.frame(sent.recv().await.unwrap());
            assert_eq!(page.shows("count"), Some(&json!(8)), "after event {seq}");
        }
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_stored_chat_is_folded_once_for_each_version_of_its_keys() {
        let worker = Arc::new(Worker(Mutex::new((
            Duration::ZERO,
            json!({ "old": { "seq": 4, "values": { "count": 2, "title": "plugin" } } }),
        ))));
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(worker)).await.unwrap();
        let (frames, _sent) = broadcast::channel(16);
        let shipped = SessionProjectionRegistry::new();
        let plugins = PluginProjections::follow(&runtime.weak_services(), shipped, frames, no_file()).expect("a worker");
        plugins.take_keys(keys("one", 2, &["count"]));
        let mut opened = baseline(4);
        assert!(!plugins.join_stored("old", &mut opened), "not read yet");
        let log = || async { Some(StoredLog { header: json!({}), inherited: 0, events: Vec::new() }) };
        plugins.join_closed("old", log, &mut opened).await;
        assert_eq!(opened.values["count"], json!(2));
        assert!(plugins.join_stored("old", &mut baseline(4)));
        assert!(!plugins.join_stored("old", &mut baseline(5)), "the chat went on elsewhere");
        plugins.take_keys(keys("one", 1, &[]));
        assert!(plugins.join_stored("old", &mut baseline(4)), "an older list came late");
        plugins.take_keys(keys("two", 1, &["count", "late"]));
        assert!(!plugins.join_stored("old", &mut baseline(4)), "a new key has no value yet");
        plugins.take_keys(keys("two", 2, &["count"]));
        assert!(plugins.join_stored("old", &mut baseline(4)), "another worker counts the same way");
        let mut changed = keys("three", 1, &["count"]);
        changed.keys[0].version = 2;
        plugins.take_keys(changed);
        assert!(!plugins.join_stored("old", &mut baseline(4)), "a new version counts differently");
        runtime.shutdown().await;
    }

    #[tokio::test(start_paused = true)]
    async fn closed_chats_wait_for_their_turn_without_their_logs() {
        let values = json!({ "seq": 4, "values": { "count": 2 } });
        let answer = json!({ "0": values, "1": values, "2": values });
        let worker = Arc::new(Worker(Mutex::new((Duration::from_secs(60), answer))));
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(worker)).await.unwrap();
        let (frames, mut sent) = broadcast::channel(16);
        let plugins =
            PluginProjections::follow(&runtime.weak_services(), SessionProjectionRegistry::new(), frames, no_file())
                .expect("a worker");
        plugins.take_keys(keys("one", 1, &["count"]));
        let read = Arc::new(Mutex::new(Vec::new()));
        let log = |id: &'static str| {
            let read = read.clone();
            move || async move {
                read.lock().unwrap().push(id);
                Some(StoredLog { header: json!({}), inherited: 0, events: Vec::new() })
            }
        };

        // A slow worker: every page opens without the values, and the logs
        // stay on the disk. A chat asked for twice has one place.
        for id in ["0", "1", "2", "1", "0"] {
            let mut opened = baseline(4);
            plugins.join_closed(id, log(id), &mut opened).await;
            assert_eq!(opened, baseline(4));
        }
        assert_eq!(*read.lock().unwrap(), ["0"]);

        // Each one follows as a frame when its turn is over, for both pages
        // that asked for it.
        for id in ["0", "0", "1", "1", "2"] {
            let SessionControlFrame::Projection { session_id, .. } = sent.recv().await.unwrap() else { panic!() };
            assert_eq!(session_id.as_str(), id);
            assert!(plugins.join_stored(id, &mut baseline(4)));
        }
        assert_eq!(*read.lock().unwrap(), ["0", "1", "2"]);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_chat_that_closes_leaves_its_last_values() {
        let answer = json!({ "done": { "seq": 4, "values": { "count": 2 } } });
        let worker = Arc::new(Worker(Mutex::new((Duration::ZERO, answer))));
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(worker)).await.unwrap();
        let (frames, _sent) = broadcast::channel(16);
        let shipped = SessionProjectionRegistry::new();
        let plugins =
            PluginProjections::follow(&runtime.weak_services(), shipped, frames, no_file()).expect("a worker");
        plugins.take_keys(keys("one", 1, &["count"]));
        plugins.keep_closing(["done"]).await;
        assert!(plugins.join_stored("done", &mut baseline(4)));
        runtime.shutdown().await;
    }

    /// A row of the chat list shows a chat's last values, also after a restart
    /// of the app, and leaves out what the plugin does not want there.
    #[tokio::test]
    async fn the_chat_list_keeps_the_last_values_of_a_chat() {
        let worker = Arc::new(Worker(Mutex::new((
            Duration::ZERO,
            json!({ "open": { "seq": 7, "values": { "count": 9, "unlisted": 9 } } }),
        ))));
        let mut runtime = Runtime::new();
        runtime.mount(&JsBridgeProvider::new(worker)).await.unwrap();
        let folder = tempfile::tempdir().unwrap();
        let start = || {
            let file = folder.path().join("values.json");
            let (frames, _) = broadcast::channel(16);
            let plugins =
                PluginProjections::follow(&runtime.weak_services(), SessionProjectionRegistry::new(), frames, file);
            let plugins = plugins.expect("a worker");
            plugins.take_keys(keys("one", 1, &["count", "unlisted"]));
            plugins
        };
        let row = |seq: i64| SessionProjectionHints {
            kind: SessionProjectionHintsKind::Sequenced,
            as_of_seq: seq,
            values: [("title".to_owned(), json!("shipped"))].into(),
        };
        let change = |key: &str, val: u64| SessionProjectionChangeValue { key: key.into(), val: json!(val).into() };

        let plugins = start();
        plugins.tell("closed".into(), 0, vec![change("count", 1), change("unlisted", 1), change("unknown", 1)]);
        plugins.tell("closed".into(), 3, vec![change("count", 2)]);
        plugins.tell("deleted".into(), 0, vec![change("count", 1)]);
        plugins.save(|id| id == "closed");
        let plugins = start();
        let mut closed = row(5);
        plugins.list_kept("closed", &mut closed);
        assert_eq!(closed.kind, SessionProjectionHintsKind::Cached);
        assert_eq!(closed.values, [("title".to_owned(), json!("shipped")), ("count".to_owned(), json!(2))].into());
        let mut other = row(5);
        plugins.list_kept("deleted", &mut other);
        assert_eq!(other, row(5));

        let mut open = row(7);
        plugins.list_open(vec![("open", &mut open)]).await;
        assert_eq!(open.kind, SessionProjectionHintsKind::Sequenced);
        assert_eq!(open.values, [("title".to_owned(), json!("shipped")), ("count".to_owned(), json!(9))].into());

        // From now on the list knows it without asking them.
        let mut told = row(9);
        assert!(plugins.list_told("open", &mut told));
        assert_eq!((told.as_of_seq, told.values), (7, open.values));
        let mut never = row(9);
        assert!(!plugins.list_told("never", &mut never));
        assert_eq!(never, row(9));
        plugins.take_keys(keys("one", 2, &["count", "unlisted", "added"]));
        let mut incomplete = row(9);
        assert!(!plugins.list_told("open", &mut incomplete));
        assert_eq!(incomplete, row(9));
        runtime.shutdown().await;
    }
}
