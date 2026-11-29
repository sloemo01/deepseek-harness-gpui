//! Session-scoped observable confirmation that mentioned paths exist.
//!
//! This is the native equivalent of `createPathPresence`: the first subscriber
//! to an unconfirmed `(Session, path)` pair starts its Host stat, definitive
//! answers are retained, indeterminate failures are retried by the next
//! subscriber, picked confirmations beat older outstanding stats, and disposal
//! aborts every outstanding probe.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

use dsh_prelude::futures::{FutureExt, future::LocalBoxFuture};

use super::{Key, Presence};

/// Cancellation state passed to one Host stat.
#[derive(Clone)]
pub struct PresenceCancel {
    state: Rc<CancelState>,
}

struct CancelState {
    aborted: Cell<bool>,
    listeners: RefCell<Vec<Rc<dyn Fn()>>>,
}

impl PresenceCancel {
    fn new() -> Self {
        Self {
            state: Rc::new(CancelState {
                aborted: Cell::new(false),
                listeners: RefCell::new(Vec::new()),
            }),
        }
    }

    /// Whether the owning presence sources have been disposed.
    pub fn is_aborted(&self) -> bool {
        self.state.aborted.get()
    }

    /// Observe disposal. The callback runs immediately when already aborted.
    pub fn on_abort(&self, listener: Rc<dyn Fn()>) {
        if self.is_aborted() {
            listener();
        } else {
            self.state.listeners.borrow_mut().push(listener);
        }
    }

    fn abort(&self) {
        if self.state.aborted.replace(true) {
            return;
        }
        for listener in std::mem::take(&mut *self.state.listeners.borrow_mut()) {
            listener();
        }
    }
}

/// One resolved Host stat answer, classified exactly like the oracle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathStatAnswer {
    /// The path is a regular file.
    Stat,
    /// The Host answered with a typed error code.
    Failure(String),
}

/// The outcome of the Host stat future. `Fault` is the native form of a
/// rejected Remote assembly call: it leaves the pair unconfirmed without being
/// treated as a path answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathStatResult {
    Answer(PathStatAnswer),
    Fault(String),
}

/// Host seam required by the presence sources. The owner supplies both the
/// Session-authorized stat and the single-threaded UI executor.
pub trait PathPresenceHost {
    fn stat(
        &self,
        session: String,
        path: String,
        cancel: PresenceCancel,
    ) -> LocalBoxFuture<'static, PathStatResult>;

    fn spawn(&self, task: LocalBoxFuture<'static, ()>);
}

/// Classify one stat. A directory, symbolic-link target, or other non-regular
/// entry still exists; a missing path is absent; every other failure is not a
/// path answer and may be retried.
pub fn presence_of(answer: &PathStatAnswer) -> Option<Presence> {
    match answer {
        PathStatAnswer::Stat => Some(Presence::Present),
        PathStatAnswer::Failure(code) if code == "workspace-file/not-regular-file" => {
            Some(Presence::Present)
        }
        PathStatAnswer::Failure(code) if code == "workspace-file/not-found" => {
            Some(Presence::Absent)
        }
        PathStatAnswer::Failure(_) => None,
    }
}

#[derive(Default)]
struct Entry {
    presence: Option<Presence>,
    probing: bool,
    listeners: BTreeMap<u64, Rc<dyn Fn()>>,
}

struct Inner {
    host: Rc<dyn PathPresenceHost>,
    cancel: PresenceCancel,
    entries: RefCell<BTreeMap<Key, Rc<RefCell<Entry>>>>,
    next_listener: Cell<u64>,
}

impl Inner {
    fn entry(&self, key: &Key) -> Rc<RefCell<Entry>> {
        self.entries
            .borrow_mut()
            .entry(key.clone())
            .or_default()
            .clone()
    }

    fn publish(entry: &Rc<RefCell<Entry>>, presence: Presence) {
        let listeners = {
            let mut entry = entry.borrow_mut();
            entry.presence = Some(presence);
            entry.listeners.values().cloned().collect::<Vec<_>>()
        };
        for listener in listeners {
            listener();
        }
    }

    fn probe(self: &Rc<Self>, key: Key, entry: Rc<RefCell<Entry>>) {
        {
            let mut entry = entry.borrow_mut();
            if entry.probing || entry.presence.is_some() || self.cancel.is_aborted() {
                return;
            }
            entry.probing = true;
        }
        let future = self
            .host
            .stat(key.session.clone(), key.path.clone(), self.cancel.clone());
        let inner = Rc::clone(self);
        let cancel = self.cancel.clone();
        self.host.spawn(
            async move {
                let result = future.await;
                let presence = match result {
                    PathStatResult::Answer(answer) => presence_of(&answer),
                    PathStatResult::Fault(_) => None,
                };
                // A confirmation recorded while this stat was outstanding is newer.
                if let Some(presence) = presence {
                    if entry.borrow().presence.is_none() && !cancel.is_aborted() {
                        Inner::publish(&entry, presence);
                    }
                }
                entry.borrow_mut().probing = false;
                drop(inner);
            }
            .boxed_local(),
        );
    }
}

/// One observable `(Session, path)` presence source.
#[derive(Clone)]
pub struct PathPresenceSource {
    inner: Rc<Inner>,
    key: Key,
}

impl PathPresenceSource {
    /// The retained Host answer; `None` means unconfirmed.
    pub fn snapshot(&self) -> Option<Presence> {
        self.inner.entry(&self.key).borrow().presence
    }

    /// Subscribe to changes. The first subscription to an unconfirmed pair
    /// starts its Host stat; unsubscribing never cancels that shared stat.
    pub fn subscribe(&self, listener: Rc<dyn Fn()>) -> Box<dyn FnOnce()> {
        let entry = self.inner.entry(&self.key);
        let id = {
            let id = self.inner.next_listener.get();
            self.inner.next_listener.set(id + 1);
            entry.borrow_mut().listeners.insert(id, listener);
            id
        };
        self.inner.probe(self.key.clone(), entry.clone());
        Box::new(move || {
            entry.borrow_mut().listeners.remove(&id);
        })
    }
}

/// Presence sources shared by every mention one plugin instance renders.
pub struct PathPresenceSources {
    inner: Rc<Inner>,
}

impl PathPresenceSources {
    pub fn new(host: Rc<dyn PathPresenceHost>) -> Self {
        Self {
            inner: Rc::new(Inner {
                host,
                cancel: PresenceCancel::new(),
                entries: RefCell::new(BTreeMap::new()),
                next_listener: Cell::new(0),
            }),
        }
    }

    /// Observe one path. Repeated calls for the same pair share one entry and
    /// therefore one stat lifecycle.
    pub fn source(&self, session: &str, path: &str) -> PathPresenceSource {
        let key = Key {
            session: session.to_string(),
            path: path.to_string(),
        };
        self.inner.entry(&key);
        PathPresenceSource {
            inner: self.inner.clone(),
            key,
        }
    }

    /// Record a path the Host has just listed, such as a picked completion.
    pub fn confirm(&self, session: &str, path: &str) {
        let key = Key {
            session: session.to_string(),
            path: path.to_string(),
        };
        let entry = self.inner.entry(&key);
        if entry.borrow().presence != Some(Presence::Present) {
            Inner::publish(&entry, Presence::Present);
        }
    }

    /// Abort outstanding stats; later subscriptions start none.
    pub fn dispose(&self) {
        self.inner.cancel.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::futures::{channel::oneshot, executor::LocalPool, task::LocalSpawnExt};
    use std::cell::RefCell;

    struct Host {
        spawner: dsh_prelude::futures::executor::LocalSpawner,
        calls: RefCell<
            Vec<(
                String,
                String,
                PresenceCancel,
                oneshot::Sender<PathStatResult>,
            )>,
        >,
    }

    impl Host {
        fn new(pool: &LocalPool) -> Rc<Self> {
            Rc::new(Self {
                spawner: pool.spawner(),
                calls: RefCell::new(Vec::new()),
            })
        }
    }

    impl PathPresenceHost for Host {
        fn stat(
            &self,
            session: String,
            path: String,
            cancel: PresenceCancel,
        ) -> LocalBoxFuture<'static, PathStatResult> {
            let (tx, rx) = oneshot::channel();
            self.calls.borrow_mut().push((session, path, cancel, tx));
            async move { rx.await.unwrap_or(PathStatResult::Fault("dropped".into())) }.boxed_local()
        }

        fn spawn(&self, task: LocalBoxFuture<'static, ()>) {
            self.spawner.spawn_local(task).unwrap();
        }
    }

    fn answer(
        call: (
            String,
            String,
            PresenceCancel,
            oneshot::Sender<PathStatResult>,
        ),
        result: PathStatResult,
    ) {
        call.3.send(result).unwrap();
    }

    #[test]
    fn first_subscription_shares_one_stat_and_publishes_to_every_subscriber() {
        let mut pool = LocalPool::new();
        let host = Host::new(&pool);
        let sources = PathPresenceSources::new(host.clone());
        let a = sources.source("a", "LICENSE");
        let again = sources.source("a", "LICENSE");
        let other = sources.source("b", "LICENSE");
        assert_eq!(a.snapshot(), None);
        assert!(host.calls.borrow().is_empty());
        let hits = Rc::new(Cell::new(0));
        let dispose_a = a.subscribe({
            let hits = hits.clone();
            Rc::new(move || hits.set(hits.get() + 1))
        });
        let _dispose_again = again.subscribe({
            let hits = hits.clone();
            Rc::new(move || hits.set(hits.get() + 1))
        });
        let _dispose_other = other.subscribe(Rc::new(|| {}));
        assert_eq!(host.calls.borrow().len(), 2);
        dispose_a();
        let calls = std::mem::take(&mut *host.calls.borrow_mut());
        answer(
            calls.into_iter().next().unwrap(),
            PathStatResult::Answer(PathStatAnswer::Stat),
        );
        pool.run_until_stalled();
        assert_eq!(a.snapshot(), Some(Presence::Present));
        assert_eq!(hits.get(), 1);
        let _dispose_present = a.subscribe(Rc::new(|| {}));
        assert_eq!(host.calls.borrow().len(), 0);
    }

    #[test]
    fn definitive_answers_are_retained_and_indeterminate_failures_retry() {
        let mut pool = LocalPool::new();
        let host = Host::new(&pool);
        let sources = PathPresenceSources::new(host.clone());
        let missing = sources.source("a", "missing");
        let offline = sources.source("a", "offline");
        let _dispose_missing = missing.subscribe(Rc::new(|| {}));
        let _dispose_offline = offline.subscribe(Rc::new(|| {}));
        let mut calls = std::mem::take(&mut *host.calls.borrow_mut()).into_iter();
        answer(
            calls.next().unwrap(),
            PathStatResult::Answer(PathStatAnswer::Failure("workspace-file/not-found".into())),
        );
        answer(
            calls.next().unwrap(),
            PathStatResult::Answer(PathStatAnswer::Failure("gateway/internal".into())),
        );
        pool.run_until_stalled();
        assert_eq!(missing.snapshot(), Some(Presence::Absent));
        assert_eq!(offline.snapshot(), None);
        let _dispose_retry = offline.subscribe(Rc::new(|| {}));
        assert_eq!(host.calls.borrow().len(), 1);
    }

    #[test]
    fn confirmation_beats_an_older_stat_and_an_earlier_absence() {
        let mut pool = LocalPool::new();
        let host = Host::new(&pool);
        let sources = PathPresenceSources::new(host.clone());
        let source = sources.source("a", "new.md");
        let hits = Rc::new(Cell::new(0));
        let _dispose_source = source.subscribe({
            let hits = hits.clone();
            Rc::new(move || hits.set(hits.get() + 1))
        });
        sources.confirm("a", "new.md");
        sources.confirm("a", "new.md");
        assert_eq!(hits.get(), 1);
        let calls = std::mem::take(&mut *host.calls.borrow_mut());
        answer(
            calls.into_iter().next().unwrap(),
            PathStatResult::Answer(PathStatAnswer::Failure("workspace-file/not-found".into())),
        );
        pool.run_until_stalled();
        assert_eq!(source.snapshot(), Some(Presence::Present));
        assert_eq!(hits.get(), 1);

        let later = sources.source("a", "later.md");
        let _dispose_later = later.subscribe(Rc::new(|| {}));
        let calls = std::mem::take(&mut *host.calls.borrow_mut());
        answer(
            calls.into_iter().next().unwrap(),
            PathStatResult::Answer(PathStatAnswer::Failure("workspace-file/not-found".into())),
        );
        pool.run_until_stalled();
        assert_eq!(later.snapshot(), Some(Presence::Absent));
        sources.confirm("a", "later.md");
        assert_eq!(later.snapshot(), Some(Presence::Present));
    }

    #[test]
    fn disposal_aborts_outstanding_stats_and_starts_none() {
        let mut pool = LocalPool::new();
        let host = Host::new(&pool);
        let sources = PathPresenceSources::new(host.clone());
        let source = sources.source("a", "LICENSE");
        let _dispose_source = source.subscribe(Rc::new(|| {}));
        sources.dispose();
        assert!(host.calls.borrow()[0].2.is_aborted());
        let calls = std::mem::take(&mut *host.calls.borrow_mut());
        answer(
            calls.into_iter().next().unwrap(),
            PathStatResult::Answer(PathStatAnswer::Stat),
        );
        pool.run_until_stalled();
        assert_eq!(source.snapshot(), None);
        let _dispose_other = sources.source("a", "other").subscribe(Rc::new(|| {}));
        assert!(host.calls.borrow().is_empty());
    }
}
