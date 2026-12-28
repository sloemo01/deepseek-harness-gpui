//! Scoped plugin activation and teardown, based on `vendor/cordis/src/fiber.ts`.

use dsh_prelude::{async_trait, futures::FutureExt, tokio::sync::watch};
use std::{
    any::Any,
    borrow::Cow,
    collections::HashMap,
    future::Future,
    panic::AssertUnwindSafe,
    pin::Pin,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
};

pub mod events;
pub mod js_bridge;
pub mod lazy_map;
mod waterfall;
pub use events::{
    EVENT_PLANE_SERVICE_KEY, Event, EventDisposer, EventError, EventListener, EventPlane,
    EventPlaneProvider, SharedNext, SharedWaterfall, SharedWaterfallDisposer,
    SharedWaterfallListener,
};
pub use waterfall::{Next, Waterfall, WaterfallListener};

/// Service key of the [`HostSettled`] signal a loader realm publishes.
pub const HOST_SETTLED_SERVICE_KEY: &str = "cordis.hostSettled";

/// Signal that a loader realm has activated every row that does not wait for
/// a settled host, so services from later groups are visible. Settles once
/// and stays settled.
#[derive(Clone)]
pub struct HostSettled(std::sync::Arc<dsh_prelude::tokio::sync::watch::Sender<bool>>);

impl Default for HostSettled {
    fn default() -> Self {
        Self(std::sync::Arc::new(dsh_prelude::tokio::sync::watch::Sender::new(false)))
    }
}

impl HostSettled {
    /// Mark the realm settled and wake every waiter.
    pub fn settle(&self) {
        self.0.send_replace(true);
    }

    /// Whether the realm has settled.
    ///
    /// @returns true once [`HostSettled::settle`] ran.
    pub fn is_settled(&self) -> bool {
        *self.0.borrow()
    }

    /// Wait until the realm settles; returns at once when it already has.
    pub async fn wait(&self) {
        let mut receiver = self.0.subscribe();
        let _ = receiver.wait_for(|settled| *settled).await;
    }
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type BoxedEffect = Box<dyn FnOnce() -> BoxFuture<'static, ()> + Send>;

#[derive(Default)]
pub struct EffectBag {
    disposers: Vec<BoxedEffect>,
}

impl EffectBag {
    pub fn push<F, Fut>(&mut self, dispose: F)
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        self.disposers.push(Box::new(move || Box::pin(dispose())));
    }

    /// Await nested disposers last-in, first-out; a panicking disposer does not
    /// prevent the remaining effects from being attempted.
    pub async fn dispose(self) {
        for disposer in self.disposers.into_iter().rev() {
            if AssertUnwindSafe(async { disposer().await })
                .catch_unwind()
                .await
                .is_err()
            {
                tracing::error!("plugin effect panicked during disposal");
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ContextError {
    InactiveEffect,
    ServiceOccupied(Cow<'static, str>),
}

impl std::fmt::Display for ContextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InactiveEffect => f.write_str("INACTIVE_EFFECT"),
            Self::ServiceOccupied(key) => write!(f, "service {key} already has a provider"),
        }
    }
}

impl std::error::Error for ContextError {}

/// Read-only handle to the lifetime of one plugin activation.
#[derive(Clone)]
pub struct Cancellation(watch::Receiver<bool>);

impl Cancellation {
    pub fn is_cancelled(&self) -> bool {
        *self.0.borrow()
    }

    pub async fn cancelled(&self) {
        let mut receiver = self.0.clone();
        let _ = receiver.wait_for(|cancelled| *cancelled).await;
    }
}

type Services = Mutex<HashMap<Cow<'static, str>, Arc<dyn Any + Send + Sync>>>;

type ServiceObserver = Arc<dyn Fn(Arc<dyn Any + Send + Sync>) + Send + Sync>;
type KeyObserver = Arc<dyn Fn(&str) + Send + Sync>;

/// Observers notified when a service key is provided after they subscribed.
#[derive(Default)]
struct Observers {
    next_id: AtomicU64,
    entries: Mutex<Vec<(u64, String, ServiceObserver)>>,
    keys: Mutex<Vec<(u64, KeyObserver)>>,
}

impl Observers {
    fn notify(&self, key: &str, value: &Arc<dyn Any + Send + Sync>) {
        let matching: Vec<ServiceObserver> = self
            .entries
            .lock()
            .expect("observers poisoned")
            .iter()
            .filter(|(_, observed, _)| observed == key)
            .map(|(_, _, observer)| observer.clone())
            .collect();
        for observer in matching {
            observer(value.clone());
        }
        let keys: Vec<KeyObserver> = self
            .keys
            .lock()
            .expect("observers poisoned")
            .iter()
            .map(|(_, observer)| observer.clone())
            .collect();
        for observer in keys {
            observer(key);
        }
    }
}
type OwnedEffects = Arc<Mutex<Option<EffectBag>>>;

/// A plugin's shared service view and its privately owned effects.
#[derive(Clone)]
pub struct Context {
    services: Arc<Services>,
    observers: Arc<Observers>,
    effects: OwnedEffects,
    cancellation: Cancellation,
    scope: u64,
    next_scope: Arc<AtomicU64>,
}

/// A weak live-service lookup surface for plugin-owned operation closures.
///
/// Unlike cloning [`Context`], this does not retain the activation's effect
/// ownership, so tool bodies can perform oracle-style late `ctx.get` lookups
/// without creating a registration/effect reference cycle. Once the runtime
/// service map is dropped the lookup behaves as absence.
#[derive(Clone)]
pub struct WeakServices {
    services: Weak<Services>,
}

impl WeakServices {
    pub fn has(&self, key: &str) -> bool {
        self.services.upgrade().is_some_and(|services| services.lock().expect("services poisoned").contains_key(key))
    }

    pub fn get<T: Any + Send + Sync>(&self, key: &'static str) -> Option<Arc<T>> {
        self.get_str(key)
    }

    pub fn get_str<T: Any + Send + Sync>(&self, key: &str) -> Option<Arc<T>> {
        self.services
            .upgrade()?
            .lock()
            .expect("services poisoned")
            .get(key)
            .cloned()?
            .downcast()
            .ok()
    }
}

impl Context {
    /// Create an independently disposable activation group in this service realm.
    /// The caller must shut it down before its parent activation ends.
    pub fn child_runtime(&self) -> Runtime {
        Runtime {
            services: self.services.clone(),
            observers: self.observers.clone(),
            activations: Vec::new(),
            next_scope: self.next_scope.clone(),
        }
    }

    /// Downgrade the live service view for late dynamic lookups. The result is
    /// cheap to clone and intentionally cannot keep the activation alive.
    pub fn weak_services(&self) -> WeakServices {
        WeakServices {
            services: Arc::downgrade(&self.services),
        }
    }

    pub fn get<T: Any + Send + Sync>(&self, key: &'static str) -> Option<Arc<T>> {
        self.get_str(key)
    }

    pub fn get_str<T: Any + Send + Sync>(&self, key: &str) -> Option<Arc<T>> {
        self.services
            .lock()
            .expect("services poisoned")
            .get(key)
            .cloned()?
            .downcast()
            .ok()
    }

    pub fn has(&self, key: &str) -> bool {
        self.services
            .lock()
            .expect("services poisoned")
            .contains_key(key)
    }

    pub fn service_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .services
            .lock()
            .expect("services poisoned")
            .keys()
            .map(|key| key.as_ref().to_owned())
            .collect();
        names.sort();
        names
    }

    pub fn cancellation(&self) -> Cancellation {
        self.cancellation.clone()
    }

    /// Stable scope identity of this activation. Cordis scopes are allocation
    /// identities only; semantic parentage belongs to scoped services such as
    /// agent-preset composition.
    pub fn scope_key(&self) -> u64 {
        self.scope
    }

    /// Type-erased immutable snapshot of currently visible services.
    ///
    /// Scoped loader activations use this to seed their private service view
    /// without sharing the child map back into the parent realm.
    pub fn erased_service_snapshot(&self) -> Vec<(Cow<'static, str>, Arc<dyn Any + Send + Sync>)> {
        self.services
            .lock()
            .expect("services poisoned")
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }

    /// Reinsert one erased service snapshot entry into this activation's view.
    /// The entry is owned by the same activation effect lifetime as a typed
    /// `provide` and is removed during teardown.
    pub fn provide_erased(
        &self,
        key: Cow<'static, str>,
        value: Arc<dyn Any + Send + Sync>,
    ) -> Result<(), ContextError> {
        let observed_key = key.clone();
        let observed_value = value.clone();
        self.install(|effects| {
            let mut services = self.services.lock().expect("services poisoned");
            if services.contains_key(key.as_ref()) {
                return Err(ContextError::ServiceOccupied(key));
            }
            services.insert(key.clone(), value);
            let services = self.services.clone();
            effects.push(move || async move {
                let removed = services
                    .lock()
                    .expect("services poisoned")
                    .remove(key.as_ref());
                drop(removed);
            });
            Ok(())
        })?;
        self.observers.notify(observed_key.as_ref(), &observed_value);
        Ok(())
    }

    /// Observe a service by key: `observer` runs now if the service is already
    /// provided and again each time it is provided later in this runtime realm.
    /// The subscription ends with this activation. The observer runs on the
    /// providing activation's thread and must not touch the provider's context;
    /// ownership of anything it registers stays with the observer's owner.
    pub fn on_service<T: Any + Send + Sync>(
        &self,
        key: &'static str,
        observer: impl Fn(Arc<T>) + Send + Sync + 'static,
    ) -> Result<(), ContextError> {
        let observer: ServiceObserver = Arc::new(move |value| {
            if let Ok(typed) = value.downcast::<T>() {
                observer(typed);
            }
        });
        let id = self.observers.next_id.fetch_add(1, Ordering::Relaxed);
        self.observers
            .entries
            .lock()
            .expect("observers poisoned")
            .push((id, key.to_owned(), observer.clone()));
        let observers = self.observers.clone();
        self.effect(move || async move {
            observers
                .entries
                .lock()
                .expect("observers poisoned")
                .retain(|(entry, _, _)| *entry != id);
        })?;
        let current = self
            .services
            .lock()
            .expect("services poisoned")
            .get(key)
            .cloned();
        if let Some(current) = current {
            observer(current);
        }
        Ok(())
    }

    /// Observe every service key provided after this call, in this runtime
    /// realm. The same rules as [`Context::on_service`] apply.
    pub fn on_any_service(
        &self,
        observer: impl Fn(&str) + Send + Sync + 'static,
    ) -> Result<(), ContextError> {
        let id = self.observers.next_id.fetch_add(1, Ordering::Relaxed);
        self.observers
            .keys
            .lock()
            .expect("observers poisoned")
            .push((id, Arc::new(observer)));
        let observers = self.observers.clone();
        self.effect(move || async move {
            observers
                .keys
                .lock()
                .expect("observers poisoned")
                .retain(|(entry, _)| *entry != id);
        })
    }

    /// Register a cleanup immediately, before any fallible or async work follows.
    pub fn effect<F, Fut>(&self, dispose: F) -> Result<(), ContextError>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        self.install(|effects| {
            effects.push(dispose);
            Ok(())
        })
    }

    fn install<R>(
        &self,
        install: impl FnOnce(&mut EffectBag) -> Result<R, ContextError>,
    ) -> Result<R, ContextError> {
        let mut effects = self.effects.lock().expect("effects poisoned");
        install(effects.as_mut().ok_or(ContextError::InactiveEffect)?)
    }

    /// Publish one service for this activation and remove it at teardown.
    pub fn provide<T: Any + Send + Sync>(
        &self,
        key: &'static str,
        value: Arc<T>,
    ) -> Result<(), ContextError> {
        self.provide_key(Cow::Borrowed(key), value)
    }

    /// Publish a dynamically keyed service (such as one contributed by a legacy JS plugin)
    /// for this activation and remove it at teardown.
    pub fn provide_dynamic<T: Any + Send + Sync>(
        &self,
        key: impl Into<String>,
        value: Arc<T>,
    ) -> Result<(), ContextError> {
        self.provide_key(Cow::Owned(key.into()), value)
    }

    fn provide_key<T: Any + Send + Sync>(
        &self,
        key: Cow<'static, str>,
        value: Arc<T>,
    ) -> Result<(), ContextError> {
        let value: Arc<dyn Any + Send + Sync> = value;
        self.provide_erased(key, value)
    }
}

#[async_trait]
pub trait Plugin: Send + Sync {
    fn name(&self) -> &'static str;

    fn display_name(&self) -> Cow<'_, str> {
        Cow::Borrowed(self.name())
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()>;
}

struct Activation {
    effects: OwnedEffects,
    cancel: watch::Sender<bool>,
}

impl Activation {
    async fn dispose(self) {
        let effects = self.effects.lock().expect("effects poisoned").take();
        self.cancel.send_replace(true);
        if let Some(effects) = effects {
            effects.dispose().await;
        }
    }
}

/// Mount providers before consumers; shutdown unwinds consumers first so their
/// disposers can still read the provider services.
pub struct Runtime {
    services: Arc<Services>,
    observers: Arc<Observers>,
    activations: Vec<Activation>,
    next_scope: Arc<AtomicU64>,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            services: Arc::new(Mutex::new(HashMap::new())),
            observers: Arc::new(Observers::default()),
            activations: Vec::new(),
            // Zero is reserved for the host/root fiber in the TypeScript runtime.
            next_scope: Arc::new(AtomicU64::new(1)),
        }
    }
}

impl Runtime {
    pub fn new() -> Self {
        Self::default()
    }

    /// Downgrade the live service view for lookups made after a plugin that
    /// applies later has provided its service.
    pub fn weak_services(&self) -> WeakServices {
        WeakServices {
            services: Arc::downgrade(&self.services),
        }
    }

    pub fn get<T: Any + Send + Sync>(&self, key: &'static str) -> Option<Arc<T>> {
        self.get_str(key)
    }

    pub fn get_str<T: Any + Send + Sync>(&self, key: &str) -> Option<Arc<T>> {
        self.services
            .lock()
            .expect("services poisoned")
            .get(key)
            .cloned()?
            .downcast()
            .ok()
    }

    pub fn has(&self, key: &str) -> bool {
        self.services
            .lock()
            .expect("services poisoned")
            .contains_key(key)
    }

    /// Type-erased lookup in this runtime's service realm.
    pub fn get_erased(&self, key: &str) -> Option<Arc<dyn Any + Send + Sync>> {
        self.services
            .lock()
            .expect("services poisoned")
            .get(key)
            .cloned()
    }

    /// Service names visible in this runtime's realm.
    pub fn service_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .services
            .lock()
            .expect("services poisoned")
            .keys()
            .map(|key| key.as_ref().to_owned())
            .collect();
        names.sort();
        names
    }

    /// Roll back effects registered by a failed activation before returning.
    /// If the caller drops the mount future, the activation remains owned by
    /// the runtime and must be shut down before using the runtime further.
    pub async fn mount<P: Plugin + ?Sized>(&mut self, plugin: &P) -> anyhow::Result<()> {
        let (cancel, cancellation) = watch::channel(false);
        let effects = Arc::new(Mutex::new(Some(EffectBag::default())));
        let scope = self.next_scope.fetch_add(1, Ordering::Relaxed);
        let ctx = Context {
            services: self.services.clone(),
            observers: self.observers.clone(),
            effects: effects.clone(),
            cancellation: Cancellation(cancellation),
            scope,
            next_scope: self.next_scope.clone(),
        };
        self.activations.push(Activation { effects, cancel });
        // Cordis isolates a throwing/rejecting plugin body to that fiber. A
        // Rust panic is the equivalent activation failure: unwind it here so
        // one plugin cannot abort the host or prevent independent activations.
        let outcome = AssertUnwindSafe(plugin.apply(&ctx)).catch_unwind().await;
        let result = match outcome {
            Ok(result) => result,
            Err(payload) => {
                let message = if let Some(message) = payload.downcast_ref::<&str>() {
                    (*message).to_owned()
                } else if let Some(message) = payload.downcast_ref::<String>() {
                    message.clone()
                } else {
                    "unknown panic payload".to_owned()
                };
                Err(anyhow::anyhow!("plugin apply panicked: {message}"))
            }
        };
        if let Err(error) = result {
            self.activations
                .pop()
                .expect("activation just installed")
                .dispose()
                .await;
            return Err(error.context(format!("mount plugin {}", plugin.display_name())));
        }
        Ok(())
    }

    /// Cancel each activation before awaiting its effects, newest first.
    pub async fn shutdown(mut self) {
        while let Some(activation) = self.activations.pop() {
            activation.dispose().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Provider;
    struct Consumer {
        log: Arc<Mutex<Vec<&'static str>>>,
        fail: bool,
    }

    #[async_trait]
    impl Plugin for Provider {
        fn name(&self) -> &'static str {
            "provider"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("data", Arc::new(7_u32))?;
            Ok(())
        }
    }

    #[async_trait]
    impl Plugin for Consumer {
        fn name(&self) -> &'static str {
            "consumer"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("consumer", Arc::new(()))?;
            for label in ["first", "last"] {
                let ctx = ctx.clone();
                let cleanup = ctx.clone();
                let log = self.log.clone();
                ctx.effect(move || async move {
                    assert!(cleanup.cancellation().is_cancelled());
                    assert_eq!(*cleanup.get::<u32>("data").unwrap(), 7);
                    assert_eq!(
                        cleanup.effect(|| async {}),
                        Err(ContextError::InactiveEffect)
                    );
                    log.lock().unwrap().push(label);
                })?;
            }
            anyhow::ensure!(!self.fail, "activation rejected");
            Ok(())
        }
    }

    struct PanicAfterEffect {
        log: Arc<Mutex<Vec<&'static str>>>,
    }

    #[async_trait]
    impl Plugin for PanicAfterEffect {
        fn name(&self) -> &'static str {
            "panic-after-effect"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            let log = self.log.clone();
            ctx.effect(move || async move {
                log.lock().unwrap().push("rollback-panic");
            })?;
            panic!("activation boom");
        }
    }

    #[tokio::test]
    async fn panicking_activation_rolls_back_then_runtime_accepts_later_plugins() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut runtime = Runtime::new();
        assert!(
            runtime
                .mount(&PanicAfterEffect { log: log.clone() })
                .await
                .is_err()
        );
        assert_eq!(*log.lock().unwrap(), ["rollback-panic"]);
        runtime.mount(&Provider).await.unwrap();
        assert_eq!(*runtime.get::<u32>("data").unwrap(), 7);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn partial_activation_rolls_back_then_can_be_mounted_again() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut runtime = Runtime::new();
        runtime.mount(&Provider).await.unwrap();
        assert!(
            runtime
                .mount(&Consumer {
                    log: log.clone(),
                    fail: true
                })
                .await
                .is_err()
        );
        assert_eq!(*log.lock().unwrap(), ["last", "first"]);
        runtime
            .mount(&Consumer {
                log: log.clone(),
                fail: false,
            })
            .await
            .unwrap();
        runtime.shutdown().await;
        assert_eq!(*log.lock().unwrap(), ["last", "first", "last", "first"]);
    }

    struct Observer {
        keys: Arc<Mutex<Vec<String>>>,
        seen: Arc<Mutex<Vec<u32>>>,
    }

    #[async_trait]
    impl Plugin for Observer {
        fn name(&self) -> &'static str {
            "observer"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            let seen = self.seen.clone();
            ctx.on_service::<u32>("data", move |value| seen.lock().unwrap().push(*value))?;
            let keys = self.keys.clone();
            ctx.on_any_service(move |key| keys.lock().unwrap().push(key.to_owned()))?;
            Ok(())
        }
    }

    #[tokio::test]
    async fn on_service_sees_early_and_late_providers_and_stops_at_disposal() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut early = Runtime::new();
        early.mount(&Provider).await.unwrap();
        let keys = Arc::new(Mutex::new(Vec::new()));
        early.mount(&Observer { seen: seen.clone(), keys: keys.clone() }).await.unwrap();
        assert!(keys.lock().unwrap().is_empty(), "only later providers are announced");
        assert_eq!(*seen.lock().unwrap(), [7]);
        early.shutdown().await;

        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut late = Runtime::new();
        late.mount(&Observer { seen: seen.clone(), keys: keys.clone() }).await.unwrap();
        assert!(seen.lock().unwrap().is_empty());
        late.mount(&Provider).await.unwrap();
        assert_eq!(*seen.lock().unwrap(), [7]);
        assert_eq!(*keys.lock().unwrap(), ["data"]);
        let observers = late.observers.clone();
        late.shutdown().await;
        assert!(observers.entries.lock().unwrap().is_empty());
        assert!(observers.keys.lock().unwrap().is_empty());
    }
}
