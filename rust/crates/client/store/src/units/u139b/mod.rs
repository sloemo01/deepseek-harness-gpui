//! React-free snapshot store engine ported from `packages/client/store`.
//!
//! The TypeScript implementation combines zustand, immer, opt-in whole-value
//! localStorage persistence, and one-notification-per-frame batching. Rust has
//! no DOM storage or immer draft proxy, so this port keeps the externally
//! visible contract explicit: snapshots are immutable values, writes happen
//! through registered actions or `update`, persistence is whole-value JSON
//! through a small key/value adapter, subscriber failures are isolated, and
//! frame-flushed stores coalesce a burst into one notification.

use std::{
    collections::HashMap,
    fmt,
    hash::Hash,
    sync::{
        Arc, Mutex, OnceLock, RwLock,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use dsh_ui_prelude::{
    serde::{Serialize, de::DeserializeOwned},
    serde_json, tracing,
};

/// Minimal observable snapshot source shared by controllers, stores, and render adapters.
pub trait ObservableSnapshot<T>: Send + Sync {
    /// Read the cached snapshot value.
    fn get_snapshot(&self) -> T;
    /// Subscribe to snapshot invalidation. Calling the returned closure
    /// unsubscribes; repeated calls are idempotent.
    fn subscribe(&self, listener: Box<dyn Fn() + Send + Sync>) -> Box<dyn Fn() + Send + Sync>;
}

/// Key/value backing store corresponding to browser `localStorage`.
///
/// Native shells provide file- or settings-backed implementations. Every
/// operation may fail; persistence failures disable that write/read but never
/// mutate or poison the in-memory snapshot.
pub trait KeyValueStorage: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>, StoreError>;
    fn set(&self, key: &str, value: &str) -> Result<(), StoreError>;
    fn remove(&self, key: &str) -> Result<(), StoreError>;
}

/// Structured persistence failure reported by a storage adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreError {
    pub message: String,
}

impl StoreError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for StoreError {}

/// In-memory adapter useful for tests and non-persistent browser-equivalent scopes.
#[derive(Default)]
pub struct MemoryKeyValueStorage {
    values: Mutex<HashMap<String, String>>,
}

impl KeyValueStorage for MemoryKeyValueStorage {
    fn get(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .values
            .lock()
            .expect("memory storage poisoned")
            .get(key)
            .cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.values
            .lock()
            .expect("memory storage poisoned")
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn remove(&self, key: &str) -> Result<(), StoreError> {
        let mut values = self.values.lock().expect("memory storage poisoned");
        values.remove(key);
        compact_hash_map(&mut values);
        Ok(())
    }
}

/// Subscriber flush mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlushMode {
    /// Notify during the mutation, matching zustand's synchronous echo used by controlled inputs.
    #[default]
    Sync,
    /// Coalesce mutations inside one frame-sized interval into one notification.
    Frame,
}

/// Persistence options for whole-value JSON snapshots.
pub struct Persistence {
    /// Storage key. Scope-aware handles suffix this key with the scope identity.
    pub name: String,
    /// Storage adapter; omitted persistence means no durable writes.
    pub storage: Arc<dyn KeyValueStorage>,
}

type ListenerCallback = Arc<dyn Fn() + Send + Sync>;
type ListenerTable = HashMap<usize, ListenerCallback>;
type Listeners = Arc<Mutex<ListenerTable>>;

// Removal churn is transient in the oracle because JavaScript's GC compacts
// Set/Map storage. Rust HashMap removal alone keeps the high-water allocation,
// so cleanup explicitly bounds retained table capacity relative to live entries.
const MAP_COMPACTION_MIN_CAPACITY: usize = 64;
const MAP_COMPACTION_LOAD_FACTOR: usize = 4;

fn compact_hash_map<K, V>(values: &mut HashMap<K, V>)
where
    K: Eq + Hash,
{
    if values.is_empty() {
        *values = HashMap::new();
        return;
    }
    let capacity = values.capacity();
    if capacity < MAP_COMPACTION_MIN_CAPACITY
        || values.len().saturating_mul(MAP_COMPACTION_LOAD_FACTOR) > capacity
    {
        return;
    }
    let entries = std::mem::take(values);
    *values = entries.into_iter().collect();
}

fn remove_listener(listeners: &Listeners, id: usize) {
    let mut listeners = listeners.lock().expect("snapshot listeners poisoned");
    listeners.remove(&id);
    compact_hash_map(&mut listeners);
}

struct FrameFlushState {
    pending: bool,
}

struct FrameFlushJob {
    state: std::sync::Weak<Mutex<FrameFlushState>>,
    listeners: Listeners,
}

/// The crate-owned equivalent of the browser's shared animation-frame queue.
/// One bounded worker serves every frame-flushed store; queued jobs hold stores
/// weakly, so dropped stores do not stay resident behind the scheduler.
fn frame_flush_scheduler() -> &'static mpsc::Sender<FrameFlushJob> {
    static SCHEDULER: OnceLock<mpsc::Sender<FrameFlushJob>> = OnceLock::new();
    SCHEDULER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<FrameFlushJob>();
        thread::Builder::new()
            .name("dsh-store-frame-flush".to_owned())
            .spawn(move || {
                while let Ok(first) = receiver.recv() {
                    thread::sleep(Duration::from_millis(16));
                    let mut jobs = vec![first];
                    while let Ok(job) = receiver.try_recv() {
                        jobs.push(job);
                    }
                    for job in jobs {
                        let Some(state) = job.state.upgrade() else {
                            continue;
                        };
                        state.lock().expect("frame flush state poisoned").pending = false;
                        notify(&job.listeners, "[client-store]");
                    }
                }
            })
            .expect("frame flush scheduler spawn");
        sender
    })
}

fn notify(listeners: &Listeners, label: &str) {
    let callbacks: Vec<ListenerCallback> = listeners
        .lock()
        .expect("snapshot listeners poisoned")
        .values()
        .cloned()
        .collect();
    for listener in callbacks {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| listener()));
        if let Err(error) = result {
            tracing::error!(label, panic = ?error, "snapshot subscriber failed");
        }
    }
}

/// Writable bare snapshot store. Render machinery binds selector hooks outside this crate.
pub struct SnapshotStore<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    state: Arc<RwLock<T>>,
    listeners: Listeners,
    next_listener: Arc<AtomicUsize>,
    flush: FlushMode,
    frame_flush: Arc<Mutex<FrameFlushState>>,
    persist_key: Option<String>,
    storage: Option<Arc<dyn KeyValueStorage>>,
}

impl<T> fmt::Debug for SnapshotStore<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SnapshotStore")
            .field("flush", &self.flush)
            .field("persist_key", &self.persist_key)
            .finish_non_exhaustive()
    }
}

impl<T> SnapshotStore<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    /// Create a snapshot store. `flush` defaults to synchronous in TypeScript;
    /// frame mode coalesces notifications without delaying snapshot visibility.
    pub fn new(init: T, flush: FlushMode, persistence: Option<Persistence>) -> Self {
        let mut initial = init;
        let mut persist_key = None;
        let mut storage = None;
        if let Some(persist) = persistence {
            match persist.storage.get(&persist.name) {
                Ok(Some(raw)) => match serde_json::from_str::<T>(&raw) {
                    Ok(value) => initial = value,
                    Err(error) => tracing::error!(
                        store = persist.name,
                        %error,
                        "snapshot store rehydration failed"
                    ),
                },
                Ok(None) => {}
                Err(error) => tracing::error!(
                    store = persist.name,
                    %error,
                    "snapshot store rehydration failed"
                ),
            }
            persist_key = Some(persist.name);
            storage = Some(persist.storage);
        }
        Self {
            state: Arc::new(RwLock::new(initial)),
            listeners: Arc::new(Mutex::new(HashMap::new())),
            next_listener: Arc::new(AtomicUsize::new(1)),
            flush,
            frame_flush: Arc::new(Mutex::new(FrameFlushState { pending: false })),
            persist_key,
            storage,
        }
    }

    /// Mutate the state through an exclusive write reference.
    pub fn update(&self, mutator: impl FnOnce(&mut T)) {
        {
            let mut state = self.state.write().expect("snapshot state poisoned");
            mutator(&mut state);
        }
        self.persist_current();
        self.invalidated();
    }

    /// Replace the state wholesale.
    pub fn set(&self, next: T) {
        {
            let mut state = self.state.write().expect("snapshot state poisoned");
            *state = next;
        }
        self.persist_current();
        self.invalidated();
    }

    fn persist_current(&self) {
        let (Some(key), Some(storage)) = (&self.persist_key, &self.storage) else {
            return;
        };
        let raw = {
            let state = self.state.read().expect("snapshot state poisoned");
            serde_json::to_string(&*state)
        };
        match raw {
            Ok(raw) => {
                if let Err(error) = storage.set(key, &raw) {
                    tracing::error!(store = key, %error, "snapshot store persistence failed");
                }
            }
            Err(error) => {
                tracing::error!(store = key, %error, "snapshot store serialization failed")
            }
        }
    }

    fn invalidated(&self) {
        match self.flush {
            FlushMode::Sync => notify(&self.listeners, "[client-store]"),
            FlushMode::Frame => {
                {
                    let mut state = self.frame_flush.lock().expect("frame flush state poisoned");
                    if state.pending {
                        return;
                    }
                    state.pending = true;
                }
                // One frame at 60 Hz on the crate-owned shared scheduler. The job is
                // weak-owned, so a dropped store releases its flush state immediately.
                let _ = frame_flush_scheduler().send(FrameFlushJob {
                    state: Arc::downgrade(&self.frame_flush),
                    listeners: Arc::clone(&self.listeners),
                });
            }
        }
    }

    /// Remove this instance's persisted value. Scope teardown deliberately does not call this.
    pub fn clear_persisted(&self) {
        let (Some(key), Some(storage)) = (&self.persist_key, &self.storage) else {
            return;
        };
        if let Err(error) = storage.remove(key) {
            // Storage teardown races have the same non-fatal contract as browser localStorage.
            tracing::error!(store = key, %error, "snapshot store persistence cleanup failed");
        }
    }
}

impl<T> ObservableSnapshot<T> for SnapshotStore<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    fn get_snapshot(&self) -> T {
        self.state.read().expect("snapshot state poisoned").clone()
    }

    fn subscribe(&self, listener: Box<dyn Fn() + Send + Sync>) -> Box<dyn Fn() + Send + Sync> {
        let id = self.next_listener.fetch_add(1, Ordering::Relaxed);
        self.listeners
            .lock()
            .expect("snapshot listeners poisoned")
            .insert(id, Arc::from(listener));
        let listeners = Arc::clone(&self.listeners);
        Box::new(move || remove_listener(&listeners, id))
    }
}

/// JSON-encoded action parameters used by dynamic plugin and bridge boundaries.
pub type ActionParams = Vec<serde_json::Value>;

/// One pure state transform in a store declaration.
pub type StoreAction<T> = Arc<dyn Fn(&mut T, ActionParams) + Send + Sync>;

/// Store declaration: fresh initial state factory, optional persistence key,
/// and the complete write set as named actions.
pub struct StoreSpec<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    pub init: Arc<dyn Fn() -> T + Send + Sync>,
    pub persist: Option<String>,
    pub actions: HashMap<String, StoreAction<T>>,
}

impl<T> fmt::Debug for StoreSpec<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoreSpec")
            .field("persist", &self.persist)
            .field("actions", &self.actions.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// Live engine instance: a bare snapshot source plus the declared write set.
pub struct StoreInstance<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    pub store: Arc<SnapshotStore<T>>,
    actions: HashMap<String, StoreAction<T>>,
}

impl<T> StoreInstance<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    /// Invoke a declared write. Unknown actions fail loudly because they indicate
    /// a registration/version mismatch rather than user input.
    pub fn invoke(&self, action: &str, params: ActionParams) -> Result<(), StoreError> {
        let Some(callback) = self.actions.get(action) else {
            return Err(StoreError::new(format!("unknown store action: {action}")));
        };
        let callback = Arc::clone(callback);
        self.store.update(|draft| callback(draft, params));
        Ok(())
    }

    pub fn clear_persisted(&self) {
        self.store.clear_persisted();
    }
}

impl<T> ObservableSnapshot<T> for StoreInstance<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    fn get_snapshot(&self) -> T {
        self.store.get_snapshot()
    }

    fn subscribe(&self, listener: Box<dyn Fn() + Send + Sync>) -> Box<dyn Fn() + Send + Sync> {
        self.store.subscribe(listener)
    }
}

/// Store handle: declaration plus shared identity and instance factory.
pub struct StoreHandle<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    pub spec: StoreSpec<T>,
    pub storage: Option<Arc<dyn KeyValueStorage>>,
}

/// Construct a store declaration handle.
pub fn define_store<T>(
    spec: StoreSpec<T>,
    storage: Option<Arc<dyn KeyValueStorage>>,
) -> StoreHandle<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    StoreHandle { spec, storage }
}

impl<T> StoreHandle<T>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
{
    /// Create one live instance. A session-scoped instance suffixes the persistence
    /// key exactly like the TypeScript framework (`<persist>.<scopeKey>`).
    pub fn create(&self, scope_key: Option<&str>) -> StoreInstance<T> {
        let persist = self.spec.persist.as_ref().and_then(|base| {
            self.storage.as_ref().map(|storage| Persistence {
                name: match scope_key {
                    Some(scope) => format!("{base}.{scope}"),
                    None => base.clone(),
                },
                storage: Arc::clone(storage),
            })
        });
        StoreInstance {
            store: Arc::new(SnapshotStore::new(
                (self.spec.init)(),
                FlushMode::Sync,
                persist,
            )),
            actions: self.spec.actions.clone(),
        }
    }
}

/// Shallow equality matching zustand/shallow for JSON-shaped values:
/// identical primitives, same array elements, or same top-level object values.
pub fn shallow_equal(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    use serde_json::Value;
    match (a, b) {
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(x, y)| x == y)
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .all(|(key, value)| right.get(key).is_some_and(|other| other == value))
        }
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistence_rehydrates_whole_value() {
        let storage = Arc::new(MemoryKeyValueStorage::default());
        storage.set("settings", "{\"count\":2}").unwrap();
        let store = SnapshotStore::new(
            serde_json::json!({"count": 0}),
            FlushMode::Sync,
            Some(Persistence {
                name: "settings".into(),
                storage,
            }),
        );
        assert_eq!(store.get_snapshot()["count"], 2);
    }

    #[test]
    fn scoped_handles_have_distinct_keys() {
        let storage = Arc::new(MemoryKeyValueStorage::default());
        let spec = StoreSpec {
            init: Arc::new(|| serde_json::json!({"count": 0})),
            persist: Some("panel".into()),
            actions: HashMap::new(),
        };
        let handle = define_store(spec, Some(storage.clone()));
        let a = handle.create(Some("a"));
        a.store.set(serde_json::json!({"count": 1}));
        let b = handle.create(Some("b"));
        assert_eq!(b.get_snapshot()["count"], 0);
        assert!(storage.get("panel.a").unwrap().is_some());
    }

    #[test]
    fn frame_flush_coalesces_and_does_not_pin_store_state() {
        let store = SnapshotStore::new(serde_json::json!({"count": 0}), FlushMode::Frame, None);
        let calls = Arc::new(AtomicUsize::new(0));
        let sink = Arc::clone(&calls);
        let _subscription = store.subscribe(Box::new(move || {
            sink.fetch_add(1, Ordering::Relaxed);
        }));
        store.update(|draft| draft["count"] = serde_json::json!(1));
        store.update(|draft| draft["count"] = serde_json::json!(2));
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        thread::sleep(Duration::from_millis(40));
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        store.update(|draft| draft["count"] = serde_json::json!(3));
        thread::sleep(Duration::from_millis(40));
        assert_eq!(calls.load(Ordering::Relaxed), 2);

        let frame_flush = Arc::downgrade(&store.frame_flush);
        drop(store);
        assert!(frame_flush.upgrade().is_none());
    }

    #[test]
    fn unsubscribing_removes_listeners_and_releases_table_capacity() {
        let store = SnapshotStore::new(serde_json::json!({"count": 0}), FlushMode::Sync, None);
        let mut subscriptions = Vec::new();
        for _ in 0..128 {
            subscriptions.push(store.subscribe(Box::new(|| {})));
        }
        assert!(store.listeners.lock().unwrap().len() == 128);
        for unsubscribe in subscriptions {
            unsubscribe();
        }

        let listeners = store.listeners.lock().unwrap();
        assert!(listeners.is_empty());
        assert_eq!(listeners.capacity(), 0);
    }

    #[test]
    fn dropping_unsubscribe_without_calling_it_preserves_oracle_subscription_lifetime() {
        let store = SnapshotStore::new(serde_json::json!({"count": 0}), FlushMode::Sync, None);
        let calls = Arc::new(AtomicUsize::new(0));
        let sink = Arc::clone(&calls);
        let unsubscribe = store.subscribe(Box::new(move || {
            sink.fetch_add(1, Ordering::Relaxed);
        }));
        drop(unsubscribe);
        store.update(|draft| draft["count"] = serde_json::json!(1));
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn manual_unsubscribe_remains_idempotent_before_drop() {
        let store = SnapshotStore::new(serde_json::json!({"count": 0}), FlushMode::Sync, None);
        let unsubscribe = store.subscribe(Box::new(|| {}));
        unsubscribe();
        assert!(store.listeners.lock().unwrap().is_empty());
        drop(unsubscribe);
        assert!(store.listeners.lock().unwrap().is_empty());
    }

    #[test]
    fn memory_storage_remove_releases_table_capacity() {
        let storage = MemoryKeyValueStorage::default();
        for index in 0..128 {
            storage
                .set(&format!("key-{index}"), &format!("value-{index}"))
                .unwrap();
        }
        for index in 0..128 {
            storage.remove(&format!("key-{index}")).unwrap();
        }

        let values = storage.values.lock().unwrap();
        assert!(values.is_empty());
        assert_eq!(values.capacity(), 0);
    }

    #[test]
    fn shallow_equality_is_top_level() {
        assert!(shallow_equal(
            &serde_json::json!({"a": 1, "b": [1]}),
            &serde_json::json!({"a": 1, "b": [1]})
        ));
        assert!(!shallow_equal(
            &serde_json::json!({"a": 1}),
            &serde_json::json!({"a": 2})
        ));
    }
}
