use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex};

use dsh_prelude::async_trait;
use dsh_prelude::futures::FutureExt;
use dsh_prelude::futures::future::{BoxFuture, Shared as SharedFuture};
use dsh_prelude::tokio::sync::Mutex;

use super::types::*;

/// Load state of the one list read that seeds every per-message control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageFeedbackStatus {
    Cold,
    Loading,
    Ready,
    Error,
}

/// Immutable view published to every per-message control in one session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageFeedbackView {
    pub status: MessageFeedbackStatus,
    pub items: HashMap<MessageId, MessageFeedbackItem>,
    pub error: Option<String>,
}

impl Default for MessageFeedbackView {
    fn default() -> Self {
        Self {
            status: MessageFeedbackStatus::Cold,
            items: HashMap::new(),
            error: None,
        }
    }
}

pub use super::types::describe;

/// Narrow generated-remote facade. The error enum preserves the Remote's two
/// planes: carrier failures keep transport text verbatim, while business
/// failures carry stable codes and version-conflict reconciliation data.
#[async_trait]
pub trait MessageFeedbackRemote: Send + Sync {
    async fn list(
        &self,
        session_id: &SessionId,
    ) -> Result<Vec<MessageFeedbackItem>, FeedbackRemoteError>;
    async fn put(
        &self,
        session_id: &SessionId,
        message_id: &MessageId,
        rating: MessageFeedbackRating,
        entry: FeedbackRecord,
        if_version: Option<MessageFeedbackVersion>,
    ) -> Result<MessageFeedbackItem, FeedbackRemoteError>;
    async fn delete(
        &self,
        session_id: &SessionId,
        message_id: &MessageId,
        if_version: MessageFeedbackVersion,
    ) -> Result<(), FeedbackRemoteError>;
}

struct Shared {
    view: MessageFeedbackView,
    listeners: Vec<WeakListener>,
    disposed: bool,
}

type WeakListener = std::sync::Weak<dyn Fn() + Send + Sync>;
type SharedLoad = SharedFuture<BoxFuture<'static, MessageFeedbackActionResult>>;

#[derive(Default)]
struct LoadGeneration {
    next: u64,
    active: Option<(u64, SharedLoad)>,
}

/// Per-session feedback object layer. Mutations serialize behind prior
/// mutations, so compare-and-set always uses the latest committed version.
pub struct MessageFeedbackController<R> {
    remote: Arc<R>,
    session_id: SessionId,
    shared: Arc<StdMutex<Shared>>,
    operation_tail: Arc<Mutex<()>>,
    load_generation: Arc<StdMutex<LoadGeneration>>,
}

impl<R> Clone for MessageFeedbackController<R> {
    fn clone(&self) -> Self {
        Self {
            remote: Arc::clone(&self.remote),
            session_id: self.session_id.clone(),
            shared: Arc::clone(&self.shared),
            operation_tail: Arc::clone(&self.operation_tail),
            load_generation: Arc::clone(&self.load_generation),
        }
    }
}

impl<R: MessageFeedbackRemote + 'static> MessageFeedbackController<R> {
    pub fn new(remote: Arc<R>, session_id: impl Into<SessionId>) -> Self {
        Self {
            remote,
            session_id: session_id.into(),
            shared: Arc::new(StdMutex::new(Shared {
                view: MessageFeedbackView::default(),
                listeners: Vec::new(),
                disposed: false,
            })),
            operation_tail: Arc::new(Mutex::new(())),
            load_generation: Arc::new(StdMutex::new(LoadGeneration::default())),
        }
    }

    pub fn snapshot(&self) -> MessageFeedbackView {
        self.shared
            .lock()
            .expect("feedback view lock poisoned")
            .view
            .clone()
    }

    pub fn subscribe(&self, listener: Arc<dyn Fn() + Send + Sync>) -> impl FnOnce() {
        let weak = Arc::downgrade(&listener);
        self.shared
            .lock()
            .expect("feedback view lock poisoned")
            .listeners
            .push(weak.clone());
        let shared = Arc::clone(&self.shared);
        move || {
            shared
                .lock()
                .expect("feedback view lock poisoned")
                .listeners
                .retain(|candidate| match (candidate.upgrade(), weak.upgrade()) {
                    (Some(candidate), Some(target)) => !Arc::ptr_eq(&candidate, &target),
                    _ => false,
                });
        }
    }

    /// Load once; a failed load stays retryable.
    pub async fn ensure(&self) -> MessageFeedbackActionResult {
        if self.snapshot().status == MessageFeedbackStatus::Ready {
            return Ok(());
        }
        self.refresh().await
    }

    /// Re-read the authoritative list, collapsing concurrent callers onto one
    /// shared in-flight read generation exactly like the browser promise.
    pub async fn refresh(&self) -> MessageFeedbackActionResult {
        self.load_future().await
    }

    fn load_future(&self) -> SharedLoad {
        let mut generation = self
            .load_generation
            .lock()
            .expect("feedback load lock poisoned");
        if let Some((_, active)) = &generation.active {
            return active.clone();
        }
        generation.next += 1;
        let id = generation.next;
        let worker = self.clone();
        worker.publish_with(|view| {
            view.status = MessageFeedbackStatus::Loading;
            view.error = None;
        });
        let load = async move {
            let result = worker.load_wire().await;
            worker.finish_load_generation(id);
            result
        }
        .boxed()
        .shared();
        generation.active = Some((id, load.clone()));
        drop(generation);
        // Browser promises keep settling after their caller stops observing
        // them. Drive the shared future independently so a dropped Rust caller
        // cannot strand every waiter behind a half-polled wire read.
        let driven = load.clone();
        dsh_prelude::tokio::spawn(async move {
            let _ = driven.await;
        });
        load
    }

    async fn load_wire(&self) -> MessageFeedbackActionResult {
        if self.disposed() {
            return Ok(());
        }
        match self.remote.list(&self.session_id).await {
            Ok(items) => {
                if self.disposed() {
                    return Ok(());
                }
                self.publish_with(|view| {
                    view.status = MessageFeedbackStatus::Ready;
                    view.items = items
                        .into_iter()
                        .map(|item| (item.message_id.clone(), item))
                        .collect();
                    view.error = None;
                });
                Ok(())
            }
            Err(error) => {
                if self.disposed() {
                    return Ok(());
                }
                let message = error.load_message();
                self.publish_with(|view| {
                    view.status = MessageFeedbackStatus::Error;
                    view.error = Some(message);
                });
                Err(error.into_action_error())
            }
        }
    }

    fn finish_load_generation(&self, id: u64) {
        let mut generation = self
            .load_generation
            .lock()
            .expect("feedback load lock poisoned");
        if generation
            .active
            .as_ref()
            .is_some_and(|(active, _)| *active == id)
        {
            generation.active = None;
        }
    }

    /// Re-read behind this session's queued mutations so a reconnect cannot
    /// resurrect a version an in-flight mutation already replaced.
    pub async fn resync(&self) -> MessageFeedbackActionResult {
        let _operation = self.operation_tail.lock().await;
        self.refresh().await
    }

    /// Create or replace feedback, replacing any prior note/category with
    /// exactly the supplied record.
    pub async fn rate(
        &self,
        message_id: &str,
        rating: MessageFeedbackRating,
        entry: FeedbackRecord,
    ) -> MessageFeedbackActionResult {
        let _operation = self.operation_tail.lock().await;
        if self.disposed() {
            return Err(disposed_error());
        }
        let loaded = self.ensure().await;
        if let Err(error) = loaded {
            return Err(error);
        }
        if self.disposed() {
            return Err(disposed_error());
        }
        let observed = self.snapshot().items.get(message_id).cloned();
        match self
            .remote
            .put(
                &self.session_id,
                &message_id.to_owned(),
                rating,
                entry,
                observed.map(|item| item.version),
            )
            .await
        {
            Ok(item) => {
                self.commit(message_id, Some(item));
                Ok(())
            }
            Err(error) => {
                if let Some(current) = error.conflict_current() {
                    self.commit(message_id, current);
                }
                Err(error.into_action_error())
            }
        }
    }

    /// Retract one matching committed rating. The serialized operation
    /// rechecks the current item and becomes a no-op when already changed.
    pub async fn retract(
        &self,
        message_id: &str,
        rating: MessageFeedbackRating,
    ) -> MessageFeedbackActionResult {
        let _operation = self.operation_tail.lock().await;
        if self.disposed() {
            return Err(disposed_error());
        }
        let loaded = self.ensure().await;
        if let Err(error) = loaded {
            return Err(error);
        }
        if self.disposed() {
            return Err(disposed_error());
        }
        let Some(observed) = self.snapshot().items.get(message_id).cloned() else {
            return Ok(());
        };
        if observed.rating != rating {
            return Ok(());
        }
        match self
            .remote
            .delete(
                &self.session_id,
                &message_id.to_owned(),
                observed.version.clone(),
            )
            .await
        {
            Ok(()) => {
                self.commit(message_id, None);
                Ok(())
            }
            Err(error) => {
                if let Some(current) = error.conflict_current() {
                    self.commit(message_id, current);
                }
                Err(error.into_action_error())
            }
        }
    }

    /// Drop subscribers and refuse further work when the owning fiber unloads.
    pub fn dispose(&self) {
        let mut shared = self.shared.lock().expect("feedback view lock poisoned");
        shared.disposed = true;
        shared.listeners.clear();
    }

    fn disposed(&self) -> bool {
        self.shared
            .lock()
            .expect("feedback view lock poisoned")
            .disposed
    }

    fn commit(&self, message_id: &str, item: Option<MessageFeedbackItem>) {
        self.publish_with(|view| {
            view.status = MessageFeedbackStatus::Ready;
            match item {
                Some(item) => {
                    view.items.insert(message_id.to_owned(), item);
                }
                None => {
                    view.items.remove(message_id);
                }
            }
            view.error = None;
        });
    }

    fn publish_with(&self, update: impl FnOnce(&mut MessageFeedbackView)) {
        let listeners = {
            let mut shared = self.shared.lock().expect("feedback view lock poisoned");
            update(&mut shared.view);
            shared
                .listeners
                .retain(|listener| listener.upgrade().is_some());
            shared.listeners.clone()
        };
        for weak in listeners {
            if let Some(listener) = weak.upgrade()
                && std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| listener())).is_err()
            {
                eprintln!("[ui-message-feedback] subscriber threw");
            }
        }
    }
}

fn disposed_error() -> MessageFeedbackError {
    MessageFeedbackError::new("disposed", "feedback controller is disposed")
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::tokio::sync::{Notify, Semaphore};
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    struct RemoteState {
        puts: Vec<Option<MessageFeedbackVersion>>,
        next_version: u64,
    }

    struct GatedRemote {
        state: StdMutex<RemoteState>,
        list_calls: AtomicUsize,
        put_calls: AtomicUsize,
        list_started: Notify,
        put_started: Notify,
        list_permits: Semaphore,
        put_permits: Semaphore,
        fail_list: bool,
    }

    impl GatedRemote {
        fn new() -> Self {
            Self {
                state: StdMutex::new(RemoteState {
                    puts: Vec::new(),
                    next_version: 0,
                }),
                list_calls: AtomicUsize::new(0),
                put_calls: AtomicUsize::new(0),
                list_started: Notify::new(),
                put_started: Notify::new(),
                list_permits: Semaphore::new(0),
                put_permits: Semaphore::new(0),
                fail_list: false,
            }
        }

        fn failing_list() -> Self {
            let mut remote = Self::new();
            remote.fail_list = true;
            remote
        }

        fn put_versions(&self) -> Vec<Option<MessageFeedbackVersion>> {
            self.state.lock().expect("remote poisoned").puts.clone()
        }
    }

    #[async_trait]
    impl MessageFeedbackRemote for GatedRemote {
        async fn list(
            &self,
            _session_id: &SessionId,
        ) -> Result<Vec<MessageFeedbackItem>, FeedbackRemoteError> {
            self.list_calls.fetch_add(1, AtomicOrdering::SeqCst);
            self.list_started.notify_one();
            self.list_permits
                .acquire()
                .await
                .expect("list semaphore open")
                .forget();
            if self.fail_list {
                return Err(FeedbackRemoteError::carrier("offline", "offline"));
            }
            Ok(Vec::new())
        }

        async fn put(
            &self,
            _session_id: &SessionId,
            message_id: &MessageId,
            rating: MessageFeedbackRating,
            entry: FeedbackRecord,
            if_version: Option<MessageFeedbackVersion>,
        ) -> Result<MessageFeedbackItem, FeedbackRemoteError> {
            self.put_calls.fetch_add(1, AtomicOrdering::SeqCst);
            self.put_started.notify_one();
            let version = {
                let mut state = self.state.lock().expect("remote poisoned");
                state.puts.push(if_version);
                state.next_version += 1;
                format!("v{}", state.next_version)
            };
            self.put_permits
                .acquire()
                .await
                .expect("put semaphore open")
                .forget();
            Ok(MessageFeedbackItem {
                message_id: message_id.clone(),
                rating,
                note: entry.text,
                category: entry.category,
                version,
                created_at: 1,
                updated_at: 1,
            })
        }

        async fn delete(
            &self,
            _session_id: &SessionId,
            _message_id: &MessageId,
            _if_version: MessageFeedbackVersion,
        ) -> Result<(), FeedbackRemoteError> {
            Ok(())
        }
    }

    #[dsh_prelude::tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_refresh_calls_share_one_wire_generation() {
        let remote = Arc::new(GatedRemote::new());
        let controller = MessageFeedbackController::new(remote.clone(), "session");
        let first = dsh_prelude::tokio::spawn({
            let controller = controller.clone();
            async move { controller.refresh().await }
        });
        remote.list_started.notified().await;
        let second = dsh_prelude::tokio::spawn({
            let controller = controller.clone();
            async move { controller.refresh().await }
        });
        for _ in 0..8 {
            dsh_prelude::tokio::task::yield_now().await;
        }
        assert_eq!(remote.list_calls.load(AtomicOrdering::SeqCst), 1);
        remote.list_permits.add_permits(1);
        first.await.expect("first task").expect("first refresh");
        second.await.expect("second task").expect("second refresh");
        assert_eq!(remote.list_calls.load(AtomicOrdering::SeqCst), 1);
    }

    #[dsh_prelude::tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_cold_mutations_share_one_seed_and_serialize_versions() {
        let remote = Arc::new(GatedRemote::new());
        let controller = MessageFeedbackController::new(remote.clone(), "session");
        remote.put_permits.add_permits(2);

        let first = controller.clone();
        let first_task = dsh_prelude::tokio::spawn(async move {
            first
                .rate(
                    "message",
                    MessageFeedbackRating::Positive,
                    FeedbackRecord::default(),
                )
                .await
        });
        remote.list_started.notified().await;
        let second_started = Arc::new(Notify::new());
        let second_started_signal = second_started.clone();
        let second = controller.clone();
        let second_task = dsh_prelude::tokio::spawn(async move {
            second_started_signal.notify_one();
            second
                .rate(
                    "message",
                    MessageFeedbackRating::Positive,
                    FeedbackRecord::default(),
                )
                .await
        });
        second_started.notified().await;
        for _ in 0..8 {
            dsh_prelude::tokio::task::yield_now().await;
        }

        // The first seed is still the only list on the wire. Release it; an
        // implementation that merely serializes list calls (rather than sharing
        // the in-flight generation) now starts a second wire read.
        remote.list_permits.add_permits(1);
        for _ in 0..16 {
            dsh_prelude::tokio::task::yield_now().await;
        }
        assert_eq!(
            remote.list_calls.load(AtomicOrdering::SeqCst),
            1,
            "concurrent cold callers must share one seed generation"
        );
        // Cleanup for the mismatching implementation this assertion rejects.
        remote.list_permits.add_permits(1);

        first_task.await.expect("first task").expect("first rate");
        second_task
            .await
            .expect("second task")
            .expect("second rate");
        assert_eq!(
            remote.put_versions(),
            vec![None, Some("v1".to_owned())],
            "the second mutation must compare against the version committed by the first"
        );
    }

    #[dsh_prelude::tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn list_failure_settling_after_disposal_is_a_successful_noop_like_the_browser() {
        let remote = Arc::new(GatedRemote::failing_list());
        let controller = MessageFeedbackController::new(remote.clone(), "session");
        let loading = dsh_prelude::tokio::spawn({
            let controller = controller.clone();
            async move { controller.refresh().await }
        });
        remote.list_started.notified().await;
        controller.dispose();
        remote.list_permits.add_permits(1);
        loading
            .await
            .expect("refresh task")
            .expect("post-disposal settlement is intentionally unobservable");
        assert_eq!(controller.snapshot().status, MessageFeedbackStatus::Loading);
        assert_eq!(controller.snapshot().error, None);
    }

    #[dsh_prelude::tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn disposal_while_a_mutation_is_queued_refuses_that_mutation_before_the_wire() {
        let remote = Arc::new(GatedRemote::new());
        let controller = MessageFeedbackController::new(remote.clone(), "session");
        remote.list_permits.add_permits(1);

        let first = controller.clone();
        let first_task = dsh_prelude::tokio::spawn(async move {
            first
                .rate(
                    "message",
                    MessageFeedbackRating::Positive,
                    FeedbackRecord::default(),
                )
                .await
        });
        remote.put_started.notified().await;
        let second_started = Arc::new(Notify::new());
        let second_started_signal = second_started.clone();
        let second = controller.clone();
        let second_task = dsh_prelude::tokio::spawn(async move {
            second_started_signal.notify_one();
            second
                .rate(
                    "message",
                    MessageFeedbackRating::Positive,
                    FeedbackRecord::default(),
                )
                .await
        });
        second_started.notified().await;
        for _ in 0..8 {
            dsh_prelude::tokio::task::yield_now().await;
        }
        controller.dispose();
        remote.put_permits.add_permits(1);

        first_task.await.expect("first task").expect("first rate");
        assert!(
            controller.snapshot().items.contains_key("message"),
            "an already-admitted wire mutation still commits its authoritative view after disposal"
        );
        let second_result = second_task.await.expect("second task");
        assert_eq!(
            second_result.err().map(|error| error.code),
            Some("disposed".to_owned())
        );
        dsh_prelude::tokio::task::yield_now().await;
        assert_eq!(remote.put_calls.load(AtomicOrdering::SeqCst), 1);
    }
}
