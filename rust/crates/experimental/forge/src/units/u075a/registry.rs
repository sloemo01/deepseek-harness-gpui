//! Native `ForgeService` registry: provider registration, the coalesced polling
//! loop, watchers, and the provider-neutral operations of the TypeScript
//! service.
//!
//! The vocabulary, cadence arithmetic, batching, and failure projection live in
//! the parent unit; this module owns the mutable registry those helpers
//! describe. Provider calls always run outside the registry lock: a provider may
//! re-enter the registry, and listeners run after the state they observed is
//! committed.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::*;
use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_prelude::tokio;
use dsh_prelude::tokio::sync::Notify;

/// Largest delay a host timer schedules without clamping it.
pub const MAX_TIMER_DELAY_MS: u64 = 2_147_483_647;
/// Service key the TypeScript `ForgeService` publishes.
pub const FORGE_SERVICE_KEY: &str = "forge";
/// Announces a provider registration or withdrawal.
pub const PROVIDERS_CHANGED_EVENT: &str = "forge/providers-changed";
/// Announces a review change this service accepted.
pub const REVIEW_CHANGED_EVENT: &str = "forge/review-changed";
/// Timeout code of one fetch deadline.
pub const FETCH_TIMEOUT_CODE: &str = "FORGE_FETCH_TIMEOUT";

/// What a poll reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StatusLevel {
    Snapshot,
    Brief,
}

impl StatusLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Snapshot => "snapshot",
            Self::Brief => "brief",
        }
    }

    /// Fetch lane name; a level holds no colon, so no two lanes share a name.
    pub fn lane(self, forge: &str) -> String {
        format!("{}:{forge}", self.as_str())
    }
}

/// A registry operation refused before reaching a provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForgeError {
    /// No provider is registered for the change request's forge family.
    MissingProvider(String),
    /// The caller, the service, or the registration was cancelled.
    Cancelled,
    /// A deadline expired before the provider answered.
    Timeout { code: String, timeout_ms: u64 },
}

impl ForgeError {
    pub fn missing(forge: &str) -> Self {
        Self::MissingProvider(forge.to_owned())
    }
    pub fn timeout(code: &str, timeout_ms: u64) -> Self {
        Self::Timeout {
            code: code.to_owned(),
            timeout_ms,
        }
    }
}

impl fmt::Display for ForgeError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingProvider(forge) => {
                write!(output, "forge: no provider is registered for {forge:?}")
            }
            Self::Cancelled => write!(output, "operation cancelled"),
            Self::Timeout { code, timeout_ms } => write!(output, "{code} after {timeout_ms}ms"),
        }
    }
}

impl std::error::Error for ForgeError {}

/// `ForgeService.describe`: the registered provider's description of one family.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgeDescription {
    pub forge: String,
    pub label: String,
    pub change_request_noun: ChangeRequestNoun,
}

/// A brief watcher's starting point: what its caller last saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownState {
    pub fetched_at: u64,
    pub state: ChangeRequestState,
    pub mergeability: Mergeability,
    pub checks_rollup: ChecksRollup,
}

impl KnownState {
    pub fn poll_state(self) -> PollState {
        PollState {
            state: self.state,
            mergeability: self.mergeability,
            checks_rollup: self.checks_rollup,
        }
    }
}

/// When a watcher needs a status newer than the latest one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchOptions {
    pub max_age_ms: Option<u64>,
}

impl WatchOptions {
    pub fn newer_than(max_age_ms: u64) -> Self {
        Self {
            max_age_ms: Some(max_age_ms),
        }
    }
}

/// Notification seam the Cordis face forwards to the event plane.
pub trait ForgeEvents: Send + Sync {
    fn providers_changed(&self, forge: &str);
    fn review_changed(&self, reference: &ChangeRequestRef, change: &ForgeReviewChange);
}

/// Listener for one snapshot poll result.
pub type SnapshotListener = Arc<dyn Fn(&ChangeRequestUpdate) + Send + Sync>;
/// Listener for the brief of every poll result.
pub type BriefListener = Arc<dyn Fn(&ChangeRequestBriefUpdate) + Send + Sync>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum WatchKind {
    Snapshot,
    Brief,
}

struct Registration {
    provider: Arc<dyn ForgeProvider>,
    lifetime: Cancellation,
}

struct Watch {
    id: u64,
    reference: ChangeRequestRef,
    listeners: Vec<(u64, SnapshotListener)>,
    brief_listeners: Vec<(u64, BriefListener)>,
    latest: Option<ChangeRequestUpdate>,
    due_at: Option<u64>,
    join_at: Option<u64>,
    reading: Option<StatusLevel>,
    polled_at: Option<u64>,
    unknown_mergeability: bool,
    expecting_until: Option<u64>,
    failures: u32,
    stale_head: Option<String>,
}

impl Watch {
    fn level(&self) -> StatusLevel {
        if self.listeners.is_empty() {
            StatusLevel::Brief
        } else {
            StatusLevel::Snapshot
        }
    }
}

#[derive(Default)]
struct State {
    providers: HashMap<String, Registration>,
    watches: HashMap<ChangeRequestKey, Watch>,
    fetching: HashSet<String>,
    next_watch_id: u64,
    next_listener_id: u64,
}

/// One poll result for one watch, as the provider produced it.
enum Outcome {
    Snapshot(Box<ChangeRequestSnapshot>),
    Brief(Box<ChangeRequestBrief>),
    Failure {
        failure: ForgeFailure,
        level: StatusLevel,
    },
}

/// One provider read of one level for a whole batch.
enum Reading {
    Snapshot(HashMap<ChangeRequestKey, ForgeRead<ChangeRequestSnapshot>>),
    Brief(HashMap<ChangeRequestKey, ForgeRead<ChangeRequestBrief>>),
    Failure(ForgeFailure),
}

/// Listener calls a settlement owes; taken after the state was committed.
#[derive(Default)]
struct Delivery {
    snapshot: Option<(Vec<SnapshotListener>, ChangeRequestUpdate)>,
    brief: Option<(Vec<BriefListener>, ChangeRequestBriefUpdate)>,
}

impl Delivery {
    fn deliver(self) {
        if let Some((listeners, update)) = self.snapshot {
            for listener in listeners {
                listener(&update);
            }
        }
        if let Some((listeners, update)) = self.brief {
            for listener in listeners {
                listener(&update);
            }
        }
    }
}

/// A registered provider, removed when the registration ends.
pub struct ForgeRegistration {
    registry: Arc<ForgeRegistry>,
    forge: String,
    done: AtomicBool,
}

impl fmt::Debug for ForgeRegistration {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("ForgeRegistration")
            .field("forge", &self.forge)
            .finish_non_exhaustive()
    }
}

impl ForgeRegistration {
    /// Unregister the provider, cancel its in-flight calls, and fail its watches.
    pub fn dispose(&self) {
        if self.done.swap(true, Ordering::SeqCst) {
            return;
        }
        self.registry.unregister(&self.forge);
    }

    pub fn forge(&self) -> &str {
        &self.forge
    }
}

/// A live watch of one change request.
pub struct WatchRegistration {
    registry: Arc<ForgeRegistry>,
    key: ChangeRequestKey,
    watch_id: u64,
    listener_id: u64,
    kind: WatchKind,
    done: AtomicBool,
}

impl WatchRegistration {
    /// Stop this watcher; polling stops once the change request has no watcher.
    pub fn dispose(&self) {
        if self.done.swap(true, Ordering::SeqCst) {
            return;
        }
        self.registry
            .close_listener(&self.key, self.watch_id, self.listener_id, self.kind);
    }
}

/// The provider registry behind `ctx.forge`.
pub struct ForgeRegistry {
    intervals: PollIntervals,
    fetch_timeout: Duration,
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    state: Mutex<State>,
    events: Mutex<Option<Arc<dyn ForgeEvents>>>,
    lifetime: Cancellation,
    closed: AtomicBool,
    wake: Arc<Notify>,
}

impl ForgeRegistry {
    /// Build a registry that reads the wall clock.
    pub fn new(intervals: PollIntervals, fetch_timeout: Duration) -> Arc<Self> {
        Self::with_clock(
            intervals,
            fetch_timeout,
            Arc::new(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|since| since.as_millis() as u64)
                    .unwrap_or(0)
            }),
        )
    }

    /// Build a registry around an injected clock, which tests drive directly.
    pub fn with_clock(
        intervals: PollIntervals,
        fetch_timeout: Duration,
        clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    ) -> Arc<Self> {
        Arc::new(Self {
            intervals,
            fetch_timeout,
            clock,
            state: Mutex::new(State::default()),
            events: Mutex::new(None),
            lifetime: Cancellation::new(),
            closed: AtomicBool::new(false),
            wake: Arc::new(Notify::new()),
        })
    }

    pub fn intervals(&self) -> PollIntervals {
        self.intervals
    }

    pub fn fetch_timeout(&self) -> Duration {
        self.fetch_timeout
    }

    /// Wake handle of the poll task, notified whenever the schedule changes.
    pub fn wake_handle(&self) -> Arc<Notify> {
        Arc::clone(&self.wake)
    }

    pub fn set_events(&self, events: Arc<dyn ForgeEvents>) {
        *self.events.lock().expect("forge events poisoned") = Some(events);
    }

    pub fn now(&self) -> u64 {
        (self.clock)()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("forge registry poisoned")
    }

    fn announce(&self, notify: impl FnOnce(&dyn ForgeEvents)) {
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        let events = self.events.lock().expect("forge events poisoned").clone();
        if let Some(events) = events {
            notify(events.as_ref());
        }
    }

    /// Wake the poll task. A stored permit survives the window between
    /// `next_wakeup` returning `None` and the task awaiting its notification, so
    /// a schedule change is never lost.
    fn schedule(&self) {
        self.wake.notify_one();
    }

    /// Register the provider of one forge family; unregistering is the caller's effect.
    pub fn register(
        self: &Arc<Self>,
        provider: Arc<dyn ForgeProvider>,
    ) -> Result<ForgeRegistration, String> {
        let forge = provider.forge().to_owned();
        if self.closed.load(Ordering::SeqCst) {
            return Err(format!(
                "forge: the service is disposed, so \"{forge}\" cannot register"
            ));
        }
        for (key, size) in [
            (
                "snapshotBatchSize",
                provider.capabilities().snapshot_batch_size,
            ),
            ("briefBatchSize", provider.capabilities().brief_batch_size),
        ] {
            if size == Some(0) {
                return Err(format!(
                    "forge: {key} of the \"{forge}\" provider must be a positive safe integer"
                ));
            }
        }
        let now = self.now();
        {
            let mut state = self.lock();
            if state.providers.contains_key(&forge) {
                return Err(format!(
                    "forge: a provider for \"{forge}\" is already registered"
                ));
            }
            let hosts: Vec<String> = provider
                .hosts()
                .iter()
                .map(|host| host.to_lowercase())
                .collect();
            for (other_forge, registration) in &state.providers {
                let taken: Vec<String> = registration
                    .provider
                    .hosts()
                    .iter()
                    .map(|host| host.to_lowercase())
                    .collect();
                if let Some(index) = hosts.iter().position(|host| taken.contains(host)) {
                    return Err(format!(
                        "forge: host \"{}\" is already served by the \"{other_forge}\" provider",
                        provider.hosts()[index]
                    ));
                }
            }
            state.providers.insert(
                forge.clone(),
                Registration {
                    provider,
                    lifetime: Cancellation::new(),
                },
            );
            for watch in state.watches.values_mut() {
                if watch.reference.repository.forge == forge {
                    watch.due_at = Some(now);
                }
            }
        }
        self.announce(|events| events.providers_changed(&forge));
        self.schedule();
        Ok(ForgeRegistration {
            registry: Arc::clone(self),
            forge,
            done: AtomicBool::new(false),
        })
    }

    /// Withdraw one provider, cancel its calls, and fail the watches it served.
    pub fn unregister(&self, forge: &str) {
        let now = self.now();
        let intervals = self.intervals;
        let mut deliveries = Vec::new();
        {
            let mut state = self.lock();
            let Some(registration) = state.providers.remove(forge) else {
                return;
            };
            registration.lifetime.cancel();
            let failure = ForgeFailure::new(
                ForgeFailureCode::Unavailable,
                format!("no provider is registered for \"{forge}\""),
            );
            let mut watched: Vec<(u64, ChangeRequestKey)> = state
                .watches
                .iter()
                .filter(|(_, watch)| watch.reference.repository.forge == forge)
                .map(|(key, watch)| (watch.id, key.clone()))
                .collect();
            watched.sort_by_key(|(id, _)| *id);
            let keys: Vec<ChangeRequestKey> = watched
                .into_iter()
                .map(|(_, key)| key)
                .collect();
            for key in keys {
                let Some(level) = state.watches.get(&key).map(Watch::level) else {
                    continue;
                };
                let refresh_at = state.watches.get(&key).and_then(|watch| watch.due_at);
                if let Some(delivery) = settle(
                    intervals,
                    &mut state,
                    key,
                    Outcome::Failure {
                        failure: failure.clone(),
                        level,
                    },
                    refresh_at,
                    now,
                ) {
                    deliveries.push(delivery);
                }
            }
        }
        for delivery in deliveries {
            delivery.deliver();
        }
        self.announce(|events| events.providers_changed(forge));
        self.schedule();
    }

    /// Stop polling, cancel in-flight calls, and refuse new registrations.
    pub fn shutdown(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.lifetime.cancel();
        {
            let mut state = self.lock();
            for registration in state.providers.values() {
                registration.lifetime.cancel();
            }
            state.watches.clear();
            state.fetching.clear();
        }
        self.schedule();
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Name a forge family and its change requests for readers.
    pub fn describe(&self, forge: &str) -> Option<ForgeDescription> {
        let state = self.lock();
        let provider = &state.providers.get(forge)?.provider;
        Some(ForgeDescription {
            forge: forge.to_owned(),
            label: provider.label().to_owned(),
            change_request_noun: provider.change_request_noun(),
        })
    }

    fn providers(&self) -> Vec<Arc<dyn ForgeProvider>> {
        let state = self.lock();
        state
            .providers
            .values()
            .map(|registration| Arc::clone(&registration.provider))
            .collect()
    }

    /// Map a Git remote URL to a repository through the provider that serves its host.
    pub fn repository_from_remote(&self, url: &str) -> Option<ForgeRepository> {
        self.providers()
            .into_iter()
            .find_map(|provider| provider.repository_from_remote(url))
    }

    /// Map a change request web URL through the provider that serves its host.
    pub fn change_request_from_url(&self, url: &str) -> Option<ChangeRequestRef> {
        self.providers()
            .into_iter()
            .find_map(|provider| provider.change_request_from_url(url))
    }

    /// Build the canonical web URL of a change request.
    pub fn change_request_url(&self, reference: &ChangeRequestRef) -> Result<String, ForgeError> {
        Ok(self
            .provider(reference.repository.forge.as_str())?
            .change_request_url(reference))
    }

    /// Build the web page of one file at a commit.
    pub fn file_url(
        &self,
        reference: &ChangeRequestRef,
        commit: &str,
        path: &str,
    ) -> Result<String, ForgeError> {
        Ok(self
            .provider(reference.repository.forge.as_str())?
            .file_url(reference, commit, path))
    }

    fn provider(&self, forge: &str) -> Result<Arc<dyn ForgeProvider>, ForgeError> {
        let state = self.lock();
        state
            .providers
            .get(forge)
            .map(|registration| Arc::clone(&registration.provider))
            .ok_or_else(|| ForgeError::missing(forge))
    }

    fn registration(
        &self,
        forge: &str,
    ) -> Result<(Arc<dyn ForgeProvider>, Cancellation), ForgeError> {
        let state = self.lock();
        let registration = state
            .providers
            .get(forge)
            .ok_or_else(|| ForgeError::missing(forge))?;
        Ok((
            Arc::clone(&registration.provider),
            registration.lifetime.clone(),
        ))
    }

    fn operation(&self, registration: Cancellation, caller: Option<&Cancellation>) -> Cancellation {
        let mut sources = vec![self.lifetime.clone(), registration];
        if let Some(caller) = caller {
            sources.push(caller.clone());
        }
        Cancellation::any(sources)
    }

    async fn invoke<T, F, Fut>(
        &self,
        forge: &str,
        caller: Option<&Cancellation>,
        action: F,
    ) -> Result<T, ForgeError>
    where
        F: FnOnce(Arc<dyn ForgeProvider>, Cancellation) -> Fut,
        Fut: std::future::Future<Output = T>,
    {
        let (provider, registration) = self.registration(forge)?;
        let operation = self.operation(registration, caller);
        operation
            .throw_if_cancelled()
            .map_err(|_| ForgeError::Cancelled)?;
        let result = action(provider, operation.clone()).await;
        operation
            .throw_if_cancelled()
            .map_err(|_| ForgeError::Cancelled)?;
        Ok(result)
    }

    /// Report whether the provider can reach the repository's host.
    pub async fn readiness(
        &self,
        repository: &ForgeRepository,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeReadiness, ForgeError> {
        let host = repository.host.clone();
        self.invoke(repository.forge.as_str(), caller, |provider, operation| {
            async move { provider.readiness(&host, operation).await }
        })
        .await
    }

    /// Find open change requests whose head is `branch`.
    pub async fn find_by_head(
        &self,
        repository: &ForgeRepository,
        branch: &str,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<Vec<ChangeRequestRef>>, ForgeError> {
        let repository = repository.clone();
        let branch = branch.to_owned();
        let forge = repository.forge.clone();
        self.invoke(forge.as_str(), caller, |provider, operation| {
            async move { provider.find_by_head(&repository, &branch, operation).await }
        })
        .await
    }

    /// Mark a draft change request ready, then poll it when it is watched.
    pub async fn mark_ready(
        &self,
        reference: &ChangeRequestRef,
        caller: Option<&Cancellation>,
    ) -> Result<Option<ForgeActionFailure>, ForgeError> {
        let reference = reference.clone();
        let failure = self
            .invoke(
                reference.repository.forge.as_str(),
                caller,
                |provider, operation| {
                    let reference = reference.clone();
                    async move { provider.mark_ready(&reference, operation).await }
                },
            )
            .await?;
        self.refresh(&reference, WatchOptions::default());
        Ok(failure)
    }

    /// Merge a change request while its head is still `request.head_sha`.
    pub async fn merge(
        &self,
        reference: &ChangeRequestRef,
        request: MergeRequest,
        caller: Option<&Cancellation>,
    ) -> Result<Option<ForgeActionFailure>, ForgeError> {
        let reference = reference.clone();
        let failure = self
            .invoke(
                reference.repository.forge.as_str(),
                caller,
                |provider, operation| {
                    let reference = reference.clone();
                    async move { provider.merge(&reference, request, operation).await }
                },
            )
            .await?;
        self.refresh(&reference, WatchOptions::default());
        Ok(failure)
    }

    /// Rerun the failed checks of a change request's head commit.
    pub async fn rerun_checks(
        &self,
        reference: &ChangeRequestRef,
        request: ForgeRerunRequest,
        caller: Option<&Cancellation>,
    ) -> Result<Option<ForgeActionFailure>, ForgeError> {
        let reference = reference.clone();
        self.act(
            reference,
            caller,
            Capability::RerunChecks,
            "reruns no checks",
            move |provider, reference, operation| {
                async move { provider.rerun_checks(&reference, request, operation).await }
            },
        )
        .await
    }

    /// Request reviews of a change request from more reviewers.
    pub async fn request_reviews(
        &self,
        reference: &ChangeRequestRef,
        request: ForgeReviewersRequest,
        caller: Option<&Cancellation>,
    ) -> Result<Option<ForgeActionFailure>, ForgeError> {
        let reference = reference.clone();
        self.act(
            reference,
            caller,
            Capability::ReviewerRequests,
            "requests no reviews",
            move |provider, reference, operation| async move {
                provider.request_reviews(&reference, request, operation).await
            },
        )
        .await
    }

    /// Bring the base branch's new commits into a change request's head branch.
    pub async fn update_branch(
        &self,
        reference: &ChangeRequestRef,
        request: BranchUpdateRequest,
        caller: Option<&Cancellation>,
    ) -> Result<Option<ForgeActionFailure>, ForgeError> {
        let reference = reference.clone();
        self.act(
            reference,
            caller,
            Capability::BranchUpdates,
            "updates no branches",
            move |provider, reference, operation| async move {
                provider.update_branch(&reference, request, operation).await
            },
        )
        .await
    }

    /// Set or clear the signed-in user's viewed mark on one file.
    pub async fn set_viewed(
        &self,
        reference: &ChangeRequestRef,
        request: ForgeViewedRequest,
        caller: Option<&Cancellation>,
    ) -> Result<Option<ForgeActionFailure>, ForgeError> {
        if !self.capability(reference, Capability::ViewedFiles) {
            return Ok(Some(ForgeActionFailure {
                code: ActionFailureCode::Failed,
                message: "This provider keeps no viewed marks".into(),
            }));
        }
        let reference = reference.clone();
        let head_sha = request.head_sha.clone();
        let path = request.path.clone();
        let viewed = request.viewed;
        let failure = self
            .invoke(
                reference.repository.forge.as_str(),
                caller,
                |provider, operation| {
                    let reference = reference.clone();
                    let request = request.clone();
                    async move { provider.set_viewed(&reference, request, operation).await }
                },
            )
            .await?;
        if failure
            .as_ref()
            .is_some_and(|failure| failure.code == ActionFailureCode::Stale)
        {
            self.stale_read(&reference, &head_sha, ForgeFailureCode::Stale);
        }
        if failure.is_none() {
            self.announce(|events| {
                events.review_changed(
                    &reference,
                    &ForgeReviewChange::Viewed {
                        path: path.clone(),
                        viewed,
                        head_sha: head_sha.clone(),
                    },
                )
            });
        }
        Ok(failure)
    }

    /// List accounts a review of a change request can be requested from.
    pub async fn reviewer_candidates(
        &self,
        reference: &ChangeRequestRef,
        query: &str,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<Vec<ForgeReviewerCandidate>>, ForgeError> {
        if !self.capability(reference, Capability::ReviewerRequests) {
            return Ok(Err(ForgeFailure::unsupported(
                "This provider requests no reviews",
            )));
        }
        let reference = reference.clone();
        let query = query.to_owned();
        let forge = reference.repository.forge.clone();
        self.invoke(
            forge.as_str(),
            caller,
            |provider, operation| {
                let reference = reference.clone();
                let query = query.clone();
                async move { provider.reviewer_candidates(&reference, &query, operation).await }
            },
        )
        .await
    }

    /// Read complete check details within this registry's fetch deadline.
    pub async fn fetch_checks(
        &self,
        reference: &ChangeRequestRef,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<ChangeRequestSnapshot>, ForgeError> {
        let timeout_ms = self.fetch_timeout.as_millis() as u64;
        if !self.capability(reference, Capability::ChecksOnDemand) {
            return Ok(Err(ForgeFailure::unsupported(
                "This provider does not support complete check reads",
            )));
        }
        let reference = reference.clone();
        let (provider, registration) = self.registration(reference.repository.forge.as_str())?;
        let operation = self.operation(registration, caller);
        match tokio::time::timeout(
            self.fetch_timeout,
            provider.fetch_checks(&reference, operation),
        )
        .await
        {
            Ok(result) => Ok(result),
            Err(_) => Err(ForgeError::timeout(FETCH_TIMEOUT_CODE, timeout_ms)),
        }
    }

    /// Read the changes of a change request at one head commit.
    pub async fn diff(
        &self,
        reference: &ChangeRequestRef,
        head_sha: &str,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<String>, ForgeError> {
        let base = self.snapshot_base(reference, head_sha);
        let reference = reference.clone();
        let head_sha = head_sha.to_owned();
        let result = self
            .invoke(
                reference.repository.forge.as_str(),
                caller,
                |provider, operation| {
                    let reference = reference.clone();
                    let head_sha = head_sha.clone();
                    async move {
                        provider
                            .diff(&reference, &head_sha, operation, base.as_deref())
                            .await
                    }
                },
            )
            .await?;
        if let Err(failure) = &result {
            self.stale_read(&reference, &head_sha, failure.code);
        }
        Ok(result)
    }

    /// Read the review threads of a change request at one head commit.
    pub async fn read_review(
        &self,
        reference: &ChangeRequestRef,
        head_sha: &str,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<ForgeReviewData>, ForgeError> {
        if !self.capability(reference, Capability::ReviewThreads) {
            return Ok(Err(ForgeFailure::unsupported(
                "This provider does not support review reads",
            )));
        }
        let reference = reference.clone();
        let head_sha = head_sha.to_owned();
        let result = self
            .invoke(
                reference.repository.forge.as_str(),
                caller,
                |provider, operation| {
                    let reference = reference.clone();
                    let head_sha = head_sha.clone();
                    async move { provider.read_review(&reference, &head_sha, operation).await }
                },
            )
            .await?;
        if let Err(failure) = &result {
            self.stale_read(&reference, &head_sha, failure.code);
        }
        Ok(result)
    }

    /// Write to the review threads or the pending review of a change request.
    pub async fn write_review(
        &self,
        reference: &ChangeRequestRef,
        write: ForgeReviewWrite,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeReviewWriteResult, ForgeError> {
        if !self.capability(reference, Capability::ReviewThreads) {
            return Ok(ForgeReviewWriteResult::failed(
                WriteFailureCode::Unsupported,
                "This provider does not support review writes",
            ));
        }
        let reference = reference.clone();
        let head_sha = write.head_sha().to_owned();
        let kind = write.write_kind();
        let result = self
            .invoke(
                reference.repository.forge.as_str(),
                caller,
                |provider, operation| {
                    let reference = reference.clone();
                    let write = write.clone();
                    async move { provider.write_review(&reference, write, operation).await }
                },
            )
            .await?;
        match &result {
            ForgeReviewWriteResult::Failed {
                code: WriteFailureCode::Stale,
                ..
            } => self.stale_read(&reference, &head_sha, ForgeFailureCode::Stale),
            ForgeReviewWriteResult::Failed {
                code: WriteFailureCode::Unsupported,
                ..
            } => {}
            _ => self.refresh(&reference, WatchOptions::default()),
        }
        if matches!(result, ForgeReviewWriteResult::Ok) {
            self.announce(|events| {
                events.review_changed(
                    &reference,
                    &ForgeReviewChange::Write {
                        write: kind.to_owned(),
                        head_sha: head_sha.clone(),
                    },
                )
            });
        }
        Ok(result)
    }

    /// Read the signed-in user's viewed marks on the files of a change request.
    pub async fn viewed_files(
        &self,
        reference: &ChangeRequestRef,
        head_sha: &str,
        caller: Option<&Cancellation>,
    ) -> Result<Option<ForgeRead<ForgeViewedFiles>>, ForgeError> {
        if !self.capability(reference, Capability::ViewedFiles) {
            return Ok(None);
        }
        let reference = reference.clone();
        let head_sha = head_sha.to_owned();
        let result = self
            .invoke(
                reference.repository.forge.as_str(),
                caller,
                |provider, operation| {
                    let reference = reference.clone();
                    let head_sha = head_sha.clone();
                    async move { provider.viewed_files(&reference, &head_sha, operation).await }
                },
            )
            .await?;
        if let Err(failure) = &result {
            self.stale_read(&reference, &head_sha, failure.code);
        }
        Ok(Some(result))
    }

    /// List the commits of a change request at its current head.
    pub async fn commits(
        &self,
        reference: &ChangeRequestRef,
        caller: Option<&Cancellation>,
    ) -> Result<Option<ForgeRead<ForgeCommitList>>, ForgeError> {
        if !self.capability(reference, Capability::Commits) {
            return Ok(None);
        }
        let reference = reference.clone();
        let result = self
            .invoke(
                reference.repository.forge.as_str(),
                caller,
                |provider, operation| {
                    let reference = reference.clone();
                    async move { provider.commits(&reference, operation).await }
                },
            )
            .await?;
        Ok(Some(result))
    }

    /// Read the changes between two commits of a change request's repository.
    pub async fn compare(
        &self,
        reference: &ChangeRequestRef,
        base: &str,
        head: &str,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<String>, ForgeError> {
        if !self.capability(reference, Capability::Commits) {
            return Ok(Err(ForgeFailure::unsupported(
                "This provider does not read commits",
            )));
        }
        let reference = reference.clone();
        let base = base.to_owned();
        let head = head.to_owned();
        let forge = reference.repository.forge.clone();
        self.invoke(
            forge.as_str(),
            caller,
            |provider, operation| async move {
                provider.compare(&reference, &base, &head, operation).await
            },
        )
        .await
    }

    /// Find the merge base of two commits of a change request's repository.
    pub async fn merge_base(
        &self,
        reference: &ChangeRequestRef,
        base: &str,
        head: &str,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<String>, ForgeError> {
        if !self.capability(reference, Capability::MergeBase) {
            return Ok(Err(ForgeFailure::unsupported(
                "This provider does not name merge bases",
            )));
        }
        let reference = reference.clone();
        let base = base.to_owned();
        let head = head.to_owned();
        let forge = reference.repository.forge.clone();
        self.invoke(
            forge.as_str(),
            caller,
            |provider, operation| async move {
                provider.merge_base(&reference, &base, &head, operation).await
            },
        )
        .await
    }

    /// Read one file's text at a commit.
    pub async fn file_text(
        &self,
        reference: &ChangeRequestRef,
        commit: &str,
        path: &str,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<String>, ForgeError> {
        let reference = reference.clone();
        let commit = commit.to_owned();
        let path = path.to_owned();
        let forge = reference.repository.forge.clone();
        self.invoke(
            forge.as_str(),
            caller,
            |provider, operation| async move {
                provider.file_text(&reference, &commit, &path, operation).await
            },
        )
        .await
    }

    /// Read the description and labels of a change request.
    pub async fn read_description(
        &self,
        reference: &ChangeRequestRef,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<ChangeRequestDescription>, ForgeError> {
        if !self.capability(reference, Capability::Descriptions) {
            return Ok(Err(ForgeFailure::unsupported(
                "This provider does not read descriptions",
            )));
        }
        let reference = reference.clone();
        let forge = reference.repository.forge.clone();
        self.invoke(forge.as_str(), caller, |provider, operation| async move {
            provider.read_description(&reference, operation).await
        })
        .await
    }

    /// Publish one comment or a completed review.
    pub async fn submit_review(
        &self,
        reference: &ChangeRequestRef,
        request: ForgeReviewRequest,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeReviewResult, ForgeError> {
        let reference = reference.clone();
        self.refresh(&reference, WatchOptions::default());
        if !self.capability(&reference, Capability::SubmitReviews) {
            return Ok(ForgeReviewResult::Failed {
                code: WriteFailureCode::Unsupported,
                message: "This provider does not support review submission".into(),
            });
        }
        let head_sha = request.head_sha().to_owned();
        let result = self
            .invoke(
                reference.repository.forge.as_str(),
                caller,
                |provider, operation| {
                    let reference = reference.clone();
                    let request = request.clone();
                    async move { provider.submit_review(&reference, request, operation).await }
                },
            )
            .await?;
        if matches!(result, ForgeReviewResult::Ok { .. }) {
            self.announce(|events| {
                events.review_changed(
                    &reference,
                    &ForgeReviewChange::Submit {
                        head_sha: head_sha.clone(),
                    },
                )
            });
        }
        Ok(result)
    }

    /// List the viewer lists every registered provider offers.
    pub fn viewer_sources(&self) -> Vec<ForgeViewerSource> {
        let state = self.lock();
        let mut sources = Vec::new();
        for registration in state.providers.values() {
            let provider = &registration.provider;
            if let Some(viewer) = &provider.capabilities().viewer {
                sources.push(ForgeViewerSource {
                    forge: provider.forge().to_owned(),
                    hosts: viewer.hosts.clone(),
                    filters: viewer.filters.clone(),
                    max_items: viewer.max_items,
                });
            }
        }
        sources
    }

    /// Read one list of open change requests that involve the signed-in user.
    pub async fn list_for_viewer(
        &self,
        forge: &str,
        query: ForgeViewerQuery,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<ForgeViewerList>, ForgeError> {
        let provider = self.provider(forge)?;
        let capabilities = provider.capabilities();
        let capability = match viewer_capability(
            capabilities.viewer.as_ref(),
            &query.host,
            Some(query.filter),
        ) {
            Ok(capability) => capability.clone(),
            Err(failure) => return Ok(Err(failure)),
        };
        let query = normalize_viewer_query(query, &capability);
        self.invoke(forge, caller, |provider, operation| async move {
            provider.list_for_viewer(&query, operation).await
        })
        .await
    }

    /// Count the change requests in each viewer list a provider offers on one host.
    pub async fn count_for_viewer(
        &self,
        forge: &str,
        host: &str,
        caller: Option<&Cancellation>,
    ) -> Result<ForgeRead<HashMap<ForgeViewerFilter, u64>>, ForgeError> {
        let provider = self.provider(forge)?;
        if let Err(failure) =
            viewer_capability(provider.capabilities().viewer.as_ref(), host, None)
        {
            return Ok(Err(failure));
        }
        let host = host.to_lowercase();
        self.invoke(forge, caller, |provider, operation| async move {
            provider.count_for_viewer(&host, operation).await
        })
        .await
    }

    fn capability(&self, reference: &ChangeRequestRef, capability: Capability) -> bool {
        let Ok(provider) = self.provider(reference.repository.forge.as_str()) else {
            return false;
        };
        let capabilities = provider.capabilities();
        match capability {
            Capability::RerunChecks => capabilities.rerun_checks,
            Capability::ReviewerRequests => capabilities.reviewer_requests,
            Capability::BranchUpdates => capabilities.branch_updates,
            Capability::ChecksOnDemand => capabilities.checks_on_demand,
            Capability::ReviewThreads => capabilities.review_threads,
            Capability::ViewedFiles => capabilities.viewed_files,
            Capability::Commits => capabilities.commits_and_compare,
            Capability::MergeBase => capabilities.merge_base,
            Capability::Descriptions => capabilities.descriptions,
            Capability::SubmitReviews => capabilities.submit_reviews,
        }
    }

    async fn act<F, Fut>(
        &self,
        reference: ChangeRequestRef,
        caller: Option<&Cancellation>,
        capability: Capability,
        missing: &'static str,
        run: F,
    ) -> Result<Option<ForgeActionFailure>, ForgeError>
    where
        F: FnOnce(Arc<dyn ForgeProvider>, ChangeRequestRef, Cancellation) -> Fut,
        Fut: std::future::Future<Output = Option<ForgeActionFailure>>,
    {
        if !self.capability(&reference, capability) {
            return Ok(Some(ForgeActionFailure {
                code: ActionFailureCode::Failed,
                message: format!("This provider {missing}"),
            }));
        }
        let failure = self
            .invoke(
                reference.repository.forge.as_str(),
                caller,
                |provider, operation| run(provider, reference.clone(), operation),
            )
            .await?;
        self.refresh(&reference, WatchOptions::default());
        Ok(failure)
    }

    fn snapshot_base(&self, reference: &ChangeRequestRef, head_sha: &str) -> Option<String> {
        let state = self.lock();
        let watch = state.watches.get(&change_request_key(reference))?;
        match watch.latest.as_ref()? {
            ChangeRequestUpdate::Snapshot { snapshot, .. } if snapshot.head_sha == head_sha => {
                snapshot.base_sha.clone()
            }
            _ => None,
        }
    }

    fn stale_read(&self, reference: &ChangeRequestRef, head_sha: &str, code: ForgeFailureCode) {
        if code != ForgeFailureCode::Stale {
            return;
        }
        let key = change_request_key(reference);
        {
            let mut state = self.lock();
            let Some(watch) = state.watches.get_mut(&key) else {
                return;
            };
            if watch.stale_head.as_deref() == Some(head_sha) {
                return;
            }
            watch.stale_head = Some(head_sha.to_owned());
        }
        self.refresh(reference, WatchOptions::default());
    }

    /// Watch the snapshot of one change request.
    pub fn watch(
        self: &Arc<Self>,
        reference: &ChangeRequestRef,
        listener: SnapshotListener,
        options: WatchOptions,
    ) -> WatchRegistration {
        let key = change_request_key(reference);
        let now = self.now();
        let (watch_id, listener_id) = {
            let mut state = self.lock();
            let watch_id = open_watch(
                &mut state,
                reference,
                Timing {
                    due_at: Some(now),
                    join_at: None,
                    polled_at: None,
                    unknown_mergeability: false,
                },
            );
            let outdated = {
                let watch = state.watches.get(&key).expect("watch opened");
                match &watch.latest {
                    None => watch.listeners.is_empty(),
                    Some(latest) => options
                        .max_age_ms
                        .is_some_and(|max_age| now.saturating_sub(latest.fetched_at()) > max_age),
                }
            };
            let listener_id = state.next_listener_id;
            state.next_listener_id += 1;
            let watch = state.watches.get_mut(&key).expect("watch opened");
            watch.listeners.push((listener_id, listener));
            if outdated && watch.reading != Some(StatusLevel::Snapshot) {
                watch.due_at = Some(now);
            }
            (watch_id, listener_id)
        };
        self.schedule();
        WatchRegistration {
            registry: Arc::clone(self),
            key,
            watch_id,
            listener_id,
            kind: WatchKind::Snapshot,
            done: AtomicBool::new(false),
        }
    }

    /// Watch the brief of one change request.
    pub fn watch_brief(
        self: &Arc<Self>,
        reference: &ChangeRequestRef,
        listener: BriefListener,
        known: Option<KnownState>,
    ) -> WatchRegistration {
        let key = change_request_key(reference);
        let now = self.now();
        let timing = match known {
            Some(known) => {
                let wait = wait_of(
                    known.fetched_at,
                    next_poll_delay(known.poll_state(), self.intervals, false),
                );
                Timing {
                    due_at: wait.0,
                    join_at: wait.1,
                    polled_at: Some(known.fetched_at),
                    unknown_mergeability: known.mergeability == Mergeability::Unknown,
                }
            }
            None => Timing {
                due_at: Some(now),
                join_at: None,
                polled_at: None,
                unknown_mergeability: false,
            },
        };
        let (watch_id, listener_id) = {
            let mut state = self.lock();
            let watch_id = open_watch(&mut state, reference, timing);
            let listener_id = state.next_listener_id;
            state.next_listener_id += 1;
            let watch = state.watches.get_mut(&key).expect("watch opened");
            watch.brief_listeners.push((listener_id, listener));
            (watch_id, listener_id)
        };
        self.schedule();
        WatchRegistration {
            registry: Arc::clone(self),
            key,
            watch_id,
            listener_id,
            kind: WatchKind::Brief,
            done: AtomicBool::new(false),
        }
    }

    fn close_listener(
        &self,
        key: &ChangeRequestKey,
        watch_id: u64,
        listener_id: u64,
        kind: WatchKind,
    ) {
        {
            let mut state = self.lock();
            let Some(watch) = state.watches.get_mut(key) else {
                return;
            };
            if watch.id != watch_id {
                return;
            }
            match kind {
                WatchKind::Snapshot => watch.listeners.retain(|(id, _)| *id != listener_id),
                WatchKind::Brief => watch
                    .brief_listeners
                    .retain(|(id, _)| *id != listener_id),
            }
            if watch.listeners.is_empty() && watch.brief_listeners.is_empty() {
                state.watches.remove(key);
            }
        }
        self.schedule();
    }

    /// Poll a watched change request at once.
    pub fn refresh(&self, reference: &ChangeRequestRef, options: WatchOptions) {
        let key = change_request_key(reference);
        let now = self.now();
        {
            let mut state = self.lock();
            let Some(watch) = state.watches.get_mut(&key) else {
                return;
            };
            if let Some(max_age) = options.max_age_ms {
                if watch.due_at.is_none() && watch.reading.is_none() {
                    return;
                }
                if let Some(polled_at) = watch.polled_at
                    && now.saturating_sub(polled_at) <= max_age
                {
                    return;
                }
            }
            watch.due_at = Some(now);
        }
        self.schedule();
    }

    /// Announce that a watched change request is about to change.
    pub fn expect_change(&self, reference: &ChangeRequestRef) {
        let key = change_request_key(reference);
        let now = self.now();
        {
            let mut state = self.lock();
            let Some(watch) = state.watches.get_mut(&key) else {
                return;
            };
            watch.expecting_until = Some(now.saturating_add(self.intervals.idle_interval_ms));
            watch.due_at = Some(now);
        }
        self.schedule();
    }

    /// Read the latest snapshot poll result of a watched change request.
    pub fn latest(&self, reference: &ChangeRequestRef) -> Option<ChangeRequestUpdate> {
        let state = self.lock();
        state
            .watches
            .get(&change_request_key(reference))
            .and_then(|watch| watch.latest.clone())
    }

    /// When the poll task next has work, if it has any.
    pub fn next_wakeup(&self) -> Option<u64> {
        if self.is_closed() {
            return None;
        }
        let state = self.lock();
        let mut next: Option<u64> = None;
        for watch in state.watches.values() {
            let Some(due_at) = watch.due_at else {
                continue;
            };
            let lane = watch
                .level()
                .lane(watch.reference.repository.forge.as_str());
            if state.fetching.contains(&lane) {
                continue;
            }
            next = Some(next.map_or(due_at, |current: u64| current.min(due_at)));
        }
        next
    }

    /// Run one polling round over every lane that is due at `now`.
    pub async fn run_due(self: &Arc<Self>, now: u64) {
        let lanes: Vec<(String, StatusLevel, Vec<u64>)> = {
            let state = self.lock();
            let mut lanes: Vec<(String, StatusLevel, Vec<u64>, bool)> = Vec::new();
            // Watches keep creation order, as the TypeScript registry's Map does.
            let mut ordered: Vec<&Watch> = state.watches.values().collect();
            ordered.sort_by_key(|watch| watch.id);
            for watch in ordered {
                let Some(due_at) = watch.due_at else {
                    continue;
                };
                let forge = watch.reference.repository.forge.clone();
                let level = watch.level();
                if state.fetching.contains(&level.lane(&forge)) {
                    continue;
                }
                let due = due_at <= now;
                if !due && watch.join_at.is_none_or(|join_at| join_at > now) {
                    continue;
                }
                match lanes.iter_mut().find(|(candidate, candidate_level, _, _)| {
                    *candidate == forge && *candidate_level == level
                }) {
                    Some((_, _, ids, lane_due)) => {
                        ids.push(watch.id);
                        *lane_due |= due;
                    }
                    None => lanes.push((forge, level, vec![watch.id], due)),
                }
            }
            // Watches past the midpoint of their wait ride along with a due one; alone they wait.
            lanes
                .into_iter()
                .filter(|(_, _, _, due)| *due)
                .map(|(forge, level, ids, _)| (forge, level, ids))
                .collect()
        };
        let futures: Vec<_> = lanes
            .into_iter()
            .map(|(forge, level, ids)| self.fetch_lane(forge, level, ids))
            .collect();
        dsh_prelude::futures::future::join_all(futures).await;
    }

    async fn fetch_lane(&self, forge: String, level: StatusLevel, watch_ids: Vec<u64>) {
        let lane = level.lane(&forge);
        {
            let mut state = self.lock();
            state.fetching.insert(lane.clone());
            for id in &watch_ids {
                if let Some(watch) = state.watches.values_mut().find(|watch| watch.id == *id) {
                    watch.due_at = None;
                    watch.reading = Some(level);
                }
            }
        }
        let (provider, registration_lifetime) = {
            let state = self.lock();
            match state.providers.get(&forge) {
                Some(registration) => (
                    Some(Arc::clone(&registration.provider)),
                    registration.lifetime.clone(),
                ),
                None => (None, Cancellation::new()),
            }
        };
        let capabilities = provider
            .as_ref()
            .map(|provider| provider.capabilities().clone())
            .unwrap_or_default();
        let batch = self.claim(&watch_ids, level, &forge);
        for part in part_of(&batch, level, &capabilities) {
            let references: Vec<ChangeRequestRef> = part
                .iter()
                .filter_map(|(_, claimed)| claimed.as_ref().map(|(_, reference)| reference.clone()))
                .collect();
            if references.is_empty() {
                continue;
            }
            let read = self
                .read(
                    forge.clone(),
                    provider.clone(),
                    registration_lifetime.clone(),
                    level,
                    &references,
                )
                .await;
            if self.is_closed() || !self.same_registration(&forge, provider.as_ref()) {
                break;
            }
            let mut deliveries = Vec::new();
            {
                let now = self.now();
                let mut state = self.lock();
                for (watch_id, claimed) in &part {
                    let Some((key, _)) = claimed else {
                        continue;
                    };
                    let Some(refresh_at) = state
                        .watches
                        .values()
                        .find(|watch| watch.id == *watch_id)
                        .and_then(|watch| watch.due_at)
                    else {
                        if !state.watches.values().any(|watch| watch.id == *watch_id) {
                            continue;
                        }
                        if let Some(delivery) = settle(
                            self.intervals,
                            &mut state,
                            key.clone(),
                            outcome_of(key, level, &read),
                            None,
                            now,
                        ) {
                            deliveries.push(delivery);
                        }
                        continue;
                    };
                    if let Some(delivery) = settle(
                        self.intervals,
                        &mut state,
                        key.clone(),
                        outcome_of(key, level, &read),
                        Some(refresh_at),
                        now,
                    ) {
                        deliveries.push(delivery);
                    }
                }
            }
            for delivery in deliveries {
                delivery.deliver();
            }
        }
        {
            let mut state = self.lock();
            state.fetching.remove(&lane);
            for id in &watch_ids {
                if let Some(watch) = state.watches.values_mut().find(|watch| watch.id == *id)
                    && watch.reading == Some(level)
                {
                    watch.reading = None;
                }
            }
        }
        self.schedule();
    }

    /// Whether the provider serving `forge` is still the one this fetch started with.
    fn same_registration(&self, forge: &str, provider: Option<&Arc<dyn ForgeProvider>>) -> bool {
        let state = self.lock();
        match (state.providers.get(forge), provider) {
            (None, None) => true,
            (Some(registration), Some(provider)) => Arc::ptr_eq(&registration.provider, provider),
            _ => false,
        }
    }

    /// Take the watches of this lane that no fetch of the other level has read since.
    fn claim(
        &self,
        watch_ids: &[u64],
        level: StatusLevel,
        forge: &str,
    ) -> Vec<(u64, Option<(ChangeRequestKey, ChangeRequestRef)>)> {
        let started_at = self.now();
        let mut claimed: Vec<(u64, Option<(ChangeRequestKey, ChangeRequestRef)>)> = Vec::new();
        let mut moved = false;
        let mut state = self.lock();
        for id in watch_ids {
            let Some(key) = state
                .watches
                .iter()
                .find(|(_, watch)| watch.id == *id)
                .map(|(key, _)| key.clone())
            else {
                continue;
            };
            let watch = state.watches.get_mut(&key).expect("watch listed");
            if watch.reference.repository.forge != forge || watch.reading != Some(level) {
                continue;
            }
            if watch.level() != level {
                watch.reading = None;
                watch.due_at.get_or_insert(started_at);
                moved = true;
                continue;
            }
            watch.due_at = None;
            watch.polled_at = Some(started_at);
            claimed.push((*id, Some((key.clone(), watch.reference.clone()))));
        }
        drop(state);
        if moved {
            self.schedule();
        }
        claimed
    }

    async fn read(
        &self,
        forge: String,
        provider: Option<Arc<dyn ForgeProvider>>,
        registration_lifetime: Cancellation,
        level: StatusLevel,
        references: &[ChangeRequestRef],
    ) -> Reading {
        let Some(provider) = provider else {
            return Reading::Failure(missing_provider(&forge));
        };
        let operation = Cancellation::any([self.lifetime.clone(), registration_lifetime]);
        let briefs = provider.capabilities().briefs;
        let read = async {
            match level {
                StatusLevel::Snapshot => {
                    Reading::Snapshot(provider.fetch(references, operation).await)
                }
                StatusLevel::Brief if briefs => {
                    Reading::Brief(provider.fetch_briefs(references, operation).await)
                }
                StatusLevel::Brief => {
                    let snapshots = provider.fetch(references, operation).await;
                    Reading::Brief(
                        snapshots
                            .into_iter()
                            .map(|(key, read)| {
                                (key, read.map(|snapshot| ChangeRequestBrief::from(&snapshot)))
                            })
                            .collect(),
                    )
                }
            }
        };
        match tokio::time::timeout(self.fetch_timeout, read).await {
            Ok(reading) => reading,
            Err(_) => Reading::Failure(ForgeFailure::new(
                ForgeFailureCode::Unavailable,
                format!(
                    "{FETCH_TIMEOUT_CODE} after {}ms",
                    self.fetch_timeout.as_millis()
                ),
            )),
        }
    }
}

#[derive(Clone, Copy)]
enum Capability {
    RerunChecks,
    ReviewerRequests,
    BranchUpdates,
    ChecksOnDemand,
    ReviewThreads,
    ViewedFiles,
    Commits,
    MergeBase,
    Descriptions,
    SubmitReviews,
}


#[derive(Clone, Copy)]
struct Timing {
    due_at: Option<u64>,
    join_at: Option<u64>,
    polled_at: Option<u64>,
    unknown_mergeability: bool,
}

/// Open or reuse the watch of one change request.
fn open_watch(state: &mut State, reference: &ChangeRequestRef, timing: Timing) -> u64 {
    let key = change_request_key(reference);
    if let Some(watch) = state.watches.get(&key) {
        return watch.id;
    }
    let id = state.next_watch_id;
    state.next_watch_id += 1;
    state.watches.insert(
        key,
        Watch {
            id,
            reference: reference.clone(),
            listeners: Vec::new(),
            brief_listeners: Vec::new(),
            latest: None,
            due_at: timing.due_at,
            join_at: timing.join_at,
            reading: None,
            polled_at: timing.polled_at,
            unknown_mergeability: timing.unknown_mergeability,
            expecting_until: None,
            failures: 0,
            stale_head: None,
        },
    );
    id
}

fn missing_provider(forge: &str) -> ForgeFailure {
    ForgeFailure::new(
        ForgeFailureCode::Unavailable,
        format!("no provider is registered for \"{forge}\""),
    )
}

/// Time the poll after a status: when it is due, and the midpoint from which a
/// poll of the lane reads it too.
fn wait_of(settled_at: u64, delay: Option<u64>) -> (Option<u64>, Option<u64>) {
    wait_after_settled(settled_at, delay)
}

/// Split one lane batch into the parts one provider call reads each.
fn part_of(
    batch: &[(u64, Option<(ChangeRequestKey, ChangeRequestRef)>)],
    level: StatusLevel,
    capabilities: &ForgeProviderCapabilities,
) -> Vec<Vec<(u64, Option<(ChangeRequestKey, ChangeRequestRef)>)>> {
    if batch.is_empty() {
        return Vec::new();
    }
    let size = match level {
        StatusLevel::Brief if capabilities.briefs => capabilities.brief_batch_size,
        _ => capabilities.snapshot_batch_size,
    };
    let Some(size) = size.filter(|size| *size > 0) else {
        return vec![batch.to_vec()];
    };
    let mut hosts: Vec<String> = Vec::new();
    let mut grouped: HashMap<String, Vec<(u64, Option<(ChangeRequestKey, ChangeRequestRef)>)>> =
        HashMap::new();
    for entry in batch {
        let host = entry
            .1
            .as_ref()
            .map(|(_, reference)| reference.repository.host.to_lowercase())
            .unwrap_or_default();
        if !grouped.contains_key(&host) {
            hosts.push(host.clone());
        }
        grouped.entry(host).or_default().push(entry.clone());
    }
    let mut parts = Vec::new();
    for host in hosts {
        let group = grouped.remove(&host).unwrap_or_default();
        for chunk in group.chunks(size) {
            parts.push(chunk.to_vec());
        }
    }
    parts
}

/// The outcome of one provider read for one of its change requests.
fn outcome_of(key: &ChangeRequestKey, level: StatusLevel, reading: &Reading) -> Outcome {
    let missing = || Outcome::Failure {
        failure: ForgeFailure::new(
            ForgeFailureCode::Unavailable,
            format!("provider returned no result for {key}"),
        ),
        level,
    };
    match reading {
        Reading::Snapshot(results) => match results.get(key) {
            None => missing(),
            Some(Ok(snapshot)) => Outcome::Snapshot(Box::new(snapshot.clone())),
            Some(Err(failure)) => Outcome::Failure {
                failure: failure.clone(),
                level,
            },
        },
        Reading::Brief(results) => match results.get(key) {
            None => missing(),
            Some(Ok(brief)) => Outcome::Brief(Box::new(brief.clone())),
            Some(Err(failure)) => Outcome::Failure {
                failure: failure.clone(),
                level,
            },
        },
        Reading::Failure(failure) => Outcome::Failure {
            failure: failure.clone(),
            level,
        },
    }
}

/// Record one poll result of a watch, time its next poll, and name the listeners
/// the result reaches.
fn settle(
    intervals: PollIntervals,
    state: &mut State,
    key: ChangeRequestKey,
    outcome: Outcome,
    refresh_at: Option<u64>,
    fetched_at: u64,
) -> Option<Delivery> {
    let watch = state.watches.get_mut(&key)?;
    let mut update: Option<ChangeRequestUpdate> = None;
    let brief: ChangeRequestBriefUpdate;
    let (due_at, join_at);
    match outcome {
        Outcome::Failure { failure, level } => {
            watch.failures = watch.failures.saturating_add(1);
            let failure_update = ChangeRequestBriefUpdate::Failure {
                key: key.clone(),
                fetched_at,
                failure: failure.clone(),
            };
            brief = failure_update.clone();
            if level == StatusLevel::Snapshot {
                update = Some(ChangeRequestUpdate::Failure {
                    key: key.clone(),
                    fetched_at,
                    failure,
                });
            }
            due_at = Some(fetched_at.saturating_add(backoff_delay(watch.failures, intervals)));
            join_at = None;
        }
        Outcome::Snapshot(snapshot) => {
            watch.failures = 0;
            let snapshot = *snapshot;
            update = Some(ChangeRequestUpdate::Snapshot {
                key: key.clone(),
                fetched_at,
                snapshot: Box::new(snapshot.clone()),
            });
            let mut delay = next_poll_delay(
                PollState::from(&snapshot),
                intervals,
                watch.unknown_mergeability,
            );
            if let Some(expecting_until) = watch.expecting_until {
                if snapshot.state != ChangeRequestState::Open
                    || snapshot.checks_rollup == ChecksRollup::Pending
                    || fetched_at >= expecting_until
                {
                    watch.expecting_until = None;
                } else {
                    delay = Some(intervals.active_interval_ms);
                }
            }
            let wait = wait_of(fetched_at, delay);
            due_at = wait.0;
            join_at = wait.1;
            watch.unknown_mergeability = snapshot.mergeability == Mergeability::Unknown;
            brief = ChangeRequestBriefUpdate::Brief {
                key: key.clone(),
                fetched_at,
                brief: Box::new(ChangeRequestBrief::from(&snapshot)),
            };
        }
        Outcome::Brief(brief_state) => {
            watch.failures = 0;
            let delay = next_poll_delay(
                PollState::from(brief_state.as_ref()),
                intervals,
                watch.unknown_mergeability,
            );
            let wait = wait_of(fetched_at, delay);
            due_at = wait.0;
            join_at = wait.1;
            watch.unknown_mergeability = brief_state.mergeability == Mergeability::Unknown;
            brief = ChangeRequestBriefUpdate::Brief {
                key: key.clone(),
                fetched_at,
                brief: brief_state,
            };
        }
    }
    if let Some(update) = update.clone() {
        watch.latest = Some(update);
    }
    // A refresh requested after this fetch started needs a subsequent fetch.
    watch.due_at = refresh_at.or(due_at);
    watch.join_at = if refresh_at.is_none() { join_at } else { None };
    let snapshot = update.and_then(|update| {
        if watch.listeners.is_empty() {
            return None;
        }
        Some((
            watch
                .listeners
                .iter()
                .map(|(_, listener)| Arc::clone(listener))
                .collect::<Vec<_>>(),
            update,
        ))
    });
    Some(Delivery {
        snapshot,
        brief: Some((
            watch
                .brief_listeners
                .iter()
                .map(|(_, listener)| Arc::clone(listener))
                .collect::<Vec<_>>(),
            brief,
        )),
    })
}

impl ChangeRequestUpdate {
    /// Epoch milliseconds when this result was read.
    pub fn fetched_at(&self) -> u64 {
        match self {
            Self::Snapshot { fetched_at, .. } | Self::Failure { fetched_at, .. } => *fetched_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::async_trait;
    use dsh_prelude::tokio;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicU64;

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn intervals() -> PollIntervals {
        PollIntervals {
            active_interval_ms: 1_000,
            idle_interval_ms: 4_000,
            max_backoff_ms: 8_000,
        }
    }

    fn clock(start: u64) -> (Arc<AtomicU64>, Arc<dyn Fn() -> u64 + Send + Sync>) {
        let value = Arc::new(AtomicU64::new(start));
        let handle = Arc::clone(&value);
        (value, Arc::new(move || handle.load(Ordering::SeqCst)))
    }

    fn reference(forge: &str, host: &str, number: u64) -> ChangeRequestRef {
        ChangeRequestRef {
            repository: ForgeRepository::new(forge, host, "Octo", "Demo"),
            number,
        }
    }

    fn snapshot(reference: &ChangeRequestRef, state: ChangeRequestState) -> ChangeRequestSnapshot {
        ChangeRequestSnapshot {
            reference: reference.clone(),
            url: format!("https://fake.test/Octo/Demo/change/{}", reference.number),
            title: "Guard the seam".into(),
            state,
            draft: false,
            author: Some("octo".into()),
            head_branch: "topic".into(),
            head_sha: SHA.into(),
            base_branch: "main".into(),
            base_sha: Some("b".repeat(40)),
            additions: 1,
            deletions: 2,
            mergeability: Mergeability::Mergeable,
            merge_ready: true,
            merge_methods: vec![MergeMethod::Squash],
            branch_updates: vec![BranchUpdateMethod::Rebase],
            review_decision: ReviewDecision::Approved,
            reviewers: Vec::new(),
            reviewers_truncated: false,
            can_request_reviews: true,
            checks: Vec::new(),
            checks_rollup: ChecksRollup::Success,
            checks_truncated: false,
            can_rerun_checks: true,
            unresolved_threads: 0,
            threads_truncated: false,
            closing_issues: Vec::new(),
            closing_issues_truncated: false,
            updated_at: "2026-01-01T00:00:00Z".into(),
            closed_at: None,
        }
    }

    /// A provider whose reads answer from a table the test controls.
    struct FakeProvider {
        forge: String,
        hosts: Vec<String>,
        capabilities: ForgeProviderCapabilities,
        /// Snapshot each change request number answers with, or a failure.
        answers: Mutex<HashMap<u64, ForgeRead<ChangeRequestSnapshot>>>,
        /// Numbers each `fetch` call named, in call order.
        calls: Mutex<Vec<Vec<u64>>>,
        merged: Mutex<bool>,
    }

    impl FakeProvider {
        fn new(forge: &str, hosts: &[&str]) -> Arc<Self> {
            Self::with_capabilities_in(forge, hosts, |_| {})
        }

        fn with_capabilities_in(
            forge: &str,
            hosts: &[&str],
            mutate: impl FnOnce(&mut ForgeProviderCapabilities),
        ) -> Arc<Self> {
            let mut capabilities = ForgeProviderCapabilities::default();
            mutate(&mut capabilities);
            Arc::new(Self {
                forge: forge.into(),
                hosts: hosts.iter().map(|host| (*host).to_owned()).collect(),
                capabilities,
                answers: Mutex::new(HashMap::new()),
                calls: Mutex::new(Vec::new()),
                merged: Mutex::new(false),
            })
        }

        fn answer(&self, number: u64, read: ForgeRead<ChangeRequestSnapshot>) {
            self.answers
                .lock()
                .expect("answers")
                .insert(number, read);
        }

        fn calls(&self) -> Vec<Vec<u64>> {
            self.calls.lock().expect("calls").clone()
        }

        fn reply(&self, references: &[ChangeRequestRef]) -> HashMap<ChangeRequestKey, ForgeRead<ChangeRequestSnapshot>> {
            self.calls
                .lock()
                .expect("calls")
                .push(references.iter().map(|reference| reference.number).collect());
            let answers = self.answers.lock().expect("answers");
            references
                .iter()
                .map(|reference| {
                    let read = answers
                        .get(&reference.number)
                        .cloned()
                        .unwrap_or_else(|| Ok(snapshot(reference, ChangeRequestState::Open)));
                    (change_request_key(reference), read)
                })
                .collect()
        }
    }

    #[async_trait]
    impl ForgeProvider for FakeProvider {
        fn forge(&self) -> &str {
            &self.forge
        }
        fn hosts(&self) -> &[String] {
            &self.hosts
        }
        fn label(&self) -> &str {
            "Fake"
        }
        fn change_request_noun(&self) -> ChangeRequestNoun {
            ChangeRequestNoun::PullRequest
        }
        fn capabilities(&self) -> &ForgeProviderCapabilities {
            &self.capabilities
        }
        fn repository_from_remote(&self, url: &str) -> Option<ForgeRepository> {
            let (host, name) = url.strip_prefix("fake://")?.split_once('/')?;
            self.hosts
                .iter()
                .any(|served| served.eq_ignore_ascii_case(host))
                .then(|| ForgeRepository::new(&self.forge, host, "Octo", name))
        }
        fn change_request_from_url(&self, url: &str) -> Option<ChangeRequestRef> {
            let rest = url.strip_prefix("https://")?;
            let (host, path) = rest.split_once('/')?;
            if !self
                .hosts
                .iter()
                .any(|served| served.eq_ignore_ascii_case(host))
            {
                return None;
            }
            let (owner, rest) = path.split_once('/')?;
            let (name, rest) = rest.split_once("/change/")?;
            let number = rest.trim_end_matches('/').parse().ok()?;
            Some(ChangeRequestRef {
                repository: ForgeRepository::new(&self.forge, host, owner, name),
                number,
            })
        }
        fn change_request_url(&self, reference: &ChangeRequestRef) -> String {
            format!(
                "https://{}/{}/{}/change/{}",
                reference.repository.host,
                reference.repository.owner,
                reference.repository.name,
                reference.number
            )
        }
        fn file_url(&self, reference: &ChangeRequestRef, commit: &str, path: &str) -> String {
            format!("{}#{}:{}", self.change_request_url(reference), commit, path)
        }
        async fn fetch(
            &self,
            references: &[ChangeRequestRef],
            _cancellation: Cancellation,
        ) -> HashMap<ChangeRequestKey, ForgeRead<ChangeRequestSnapshot>> {
            self.reply(references)
        }
        async fn find_by_head(
            &self,
            _repository: &ForgeRepository,
            _branch: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<Vec<ChangeRequestRef>> {
            Ok(Vec::new())
        }
        async fn readiness(&self, _host: &str, _cancellation: Cancellation) -> ForgeReadiness {
            ForgeReadiness {
                state: ReadinessState::Ready,
                message: None,
                sign_in: None,
            }
        }
        async fn mark_ready(
            &self,
            _reference: &ChangeRequestRef,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            *self.merged.lock().expect("merged") = true;
            None
        }
        async fn merge(
            &self,
            _reference: &ChangeRequestRef,
            _request: MergeRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            *self.merged.lock().expect("merged") = true;
            None
        }
        async fn diff(
            &self,
            _reference: &ChangeRequestRef,
            _head_sha: &str,
            _cancellation: Cancellation,
            base: Option<&str>,
        ) -> ForgeRead<String> {
            Ok(format!("base={base:?}"))
        }
        async fn file_text(
            &self,
            _reference: &ChangeRequestRef,
            _commit: &str,
            _path: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<String> {
            Ok("text".into())
        }
        async fn fetch_checks(
            &self,
            reference: &ChangeRequestRef,
            _cancellation: Cancellation,
        ) -> ForgeRead<ChangeRequestSnapshot> {
            Ok(snapshot(reference, ChangeRequestState::Open))
        }
        async fn commits(
            &self,
            _reference: &ChangeRequestRef,
            _cancellation: Cancellation,
        ) -> ForgeRead<ForgeCommitList> {
            Ok(ForgeCommitList {
                head_sha: SHA.into(),
                commits: Vec::new(),
                truncated: false,
            })
        }
        async fn compare(
            &self,
            _reference: &ChangeRequestRef,
            _base: &str,
            _head: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<String> {
            Ok(String::new())
        }
        async fn merge_base(
            &self,
            _reference: &ChangeRequestRef,
            _base: &str,
            _head: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<String> {
            Ok(String::new())
        }
        async fn viewed_files(
            &self,
            _reference: &ChangeRequestRef,
            head_sha: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<ForgeViewedFiles> {
            Ok(ForgeViewedFiles {
                head_sha: head_sha.into(),
                files: std::collections::BTreeMap::new(),
                truncated: false,
            })
        }
        async fn set_viewed(
            &self,
            _reference: &ChangeRequestRef,
            _request: ForgeViewedRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn rerun_checks(
            &self,
            _reference: &ChangeRequestRef,
            _request: ForgeRerunRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn request_reviews(
            &self,
            _reference: &ChangeRequestRef,
            _request: ForgeReviewersRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn reviewer_candidates(
            &self,
            _reference: &ChangeRequestRef,
            _query: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<Vec<ForgeReviewerCandidate>> {
            Ok(Vec::new())
        }
        async fn update_branch(
            &self,
            _reference: &ChangeRequestRef,
            _request: BranchUpdateRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn list_for_viewer(
            &self,
            _query: &ForgeViewerQuery,
            _cancellation: Cancellation,
        ) -> ForgeRead<ForgeViewerList> {
            Ok(ForgeViewerList {
                viewer: "octo".into(),
                items: Vec::new(),
                total: 0,
            })
        }
        async fn count_for_viewer(
            &self,
            _host: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<HashMap<ForgeViewerFilter, u64>> {
            Ok(HashMap::new())
        }
        async fn read_description(
            &self,
            _reference: &ChangeRequestRef,
            _cancellation: Cancellation,
        ) -> ForgeRead<ChangeRequestDescription> {
            unimplemented!("no test reads descriptions")
        }
        async fn submit_review(
            &self,
            _reference: &ChangeRequestRef,
            _request: ForgeReviewRequest,
            _cancellation: Cancellation,
        ) -> ForgeReviewResult {
            unimplemented!("no test submits reviews")
        }
        async fn read_review(
            &self,
            _reference: &ChangeRequestRef,
            _head_sha: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<ForgeReviewData> {
            unimplemented!("no test reads reviews")
        }
        async fn write_review(
            &self,
            _reference: &ChangeRequestRef,
            _write: ForgeReviewWrite,
            _cancellation: Cancellation,
        ) -> ForgeReviewWriteResult {
            unimplemented!("no test writes reviews")
        }
    }

    /// Records the events the registry announces.
    #[derive(Default)]
    struct Events {
        providers: Mutex<Vec<String>>,
        reviews: Mutex<Vec<ForgeReviewChange>>,
    }

    impl ForgeEvents for Events {
        fn providers_changed(&self, forge: &str) {
            self.providers
                .lock()
                .expect("providers")
                .push(forge.to_owned());
        }
        fn review_changed(&self, _reference: &ChangeRequestRef, change: &ForgeReviewChange) {
            self.reviews.lock().expect("reviews").push(change.clone());
        }
    }

    fn registry(
        clock: &(Arc<AtomicU64>, Arc<dyn Fn() -> u64 + Send + Sync>),
    ) -> Arc<ForgeRegistry> {
        ForgeRegistry::with_clock(
            intervals(),
            Duration::from_millis(250),
            Arc::clone(&clock.1),
        )
    }

    #[test]
    fn refuses_a_duplicate_forge_and_a_shared_host() {
        let clock = clock(0);
        let registry = registry(&clock);
        registry
            .register(FakeProvider::new("fake", &["fake.test", "shared.test"]))
            .expect("first provider");
        let duplicate = registry
            .register(FakeProvider::new("fake", &["other.test"]))
            .expect_err("duplicate forge");
        assert_eq!(
            duplicate,
            "forge: a provider for \"fake\" is already registered"
        );
        let shared = registry
            .register(FakeProvider::new("other", &["other.test", "Shared.TEST"]))
            .expect_err("shared host");
        assert_eq!(
            shared,
            "forge: host \"Shared.TEST\" is already served by the \"fake\" provider"
        );
        assert!(registry.describe("other").is_none());
    }

    #[test]
    fn refuses_a_zero_batch_size() {
        let clock = clock(0);
        let registry = registry(&clock);
        let provider = FakeProvider::with_capabilities_in("fake", &["fake.test"], |capabilities| {
            capabilities.snapshot_batch_size = Some(0);
        });
        let error = registry.register(provider).expect_err("zero batch size");
        assert_eq!(
            error,
            "forge: snapshotBatchSize of the \"fake\" provider must be a positive safe integer"
        );
    }

    #[test]
    fn describes_the_family_and_resolves_remotes_and_urls() {
        let clock = clock(0);
        let registry = registry(&clock);
        registry
            .register(FakeProvider::new("fake", &["fake.test"]))
            .expect("provider");
        registry
            .register(FakeProvider::new("other", &["other.test"]))
            .expect("other provider");

        assert_eq!(
            registry.describe("fake"),
            Some(ForgeDescription {
                forge: "fake".into(),
                label: "Fake".into(),
                change_request_noun: ChangeRequestNoun::PullRequest,
            })
        );
        assert_eq!(
            registry.repository_from_remote("fake://fake.test/Demo"),
            Some(ForgeRepository::new("fake", "fake.test", "Octo", "Demo"))
        );
        assert_eq!(
            registry.change_request_from_url("https://fake.test/Octo/Demo/change/7"),
            Some(reference("fake", "fake.test", 7))
        );
        assert!(
            registry
                .repository_from_remote("https://unknown.test/a/b")
                .is_none()
        );
        assert!(
            registry
                .change_request_from_url("https://other.test/a/b/change/2")
                .is_some()
        );
    }

    #[tokio::test]
    async fn refuses_operations_without_a_provider() {
        let clock = clock(0);
        let registry = registry(&clock);
        let elsewhere = ForgeRepository::new("missing", "missing.test", "Octo", "Demo");
        let reference = ChangeRequestRef {
            repository: elsewhere.clone(),
            number: 1,
        };
        let message = "forge: no provider is registered for \"missing\"";

        assert_eq!(
            registry
                .change_request_url(&reference)
                .expect_err("no provider")
                .to_string(),
            message
        );
        assert_eq!(
            registry
                .find_by_head(&elsewhere, "topic", None)
                .await
                .expect_err("no provider")
                .to_string(),
            message
        );
        assert_eq!(
            registry
                .readiness(&elsewhere, None)
                .await
                .expect_err("no provider")
                .to_string(),
            message
        );
        assert_eq!(
            registry
                .diff(&reference, SHA, None)
                .await
                .expect_err("no provider")
                .to_string(),
            message
        );
        assert_eq!(
            registry
                .file_text(&reference, SHA, "x", None)
                .await
                .expect_err("no provider")
                .to_string(),
            message
        );
    }

    #[tokio::test]
    async fn reports_the_documented_unsupported_results() {
        let clock = clock(0);
        let registry = registry(&clock);
        registry
            .register(FakeProvider::new("fake", &["fake.test"]))
            .expect("provider");
        let reference = reference("fake", "fake.test", 3);

        assert_eq!(
            registry.read_review(&reference, SHA, None).await.unwrap(),
            Err(ForgeFailure::unsupported(
                "This provider does not support review reads"
            ))
        );
        assert_eq!(
            registry.fetch_checks(&reference, None).await.unwrap(),
            Err(ForgeFailure::unsupported(
                "This provider does not support complete check reads"
            ))
        );
        assert_eq!(
            registry.commits(&reference, None).await.unwrap(),
            None
        );
        assert_eq!(
            registry
                .compare(&reference, SHA, SHA, None)
                .await
                .unwrap(),
            Err(ForgeFailure::unsupported(
                "This provider does not read commits"
            ))
        );
        assert_eq!(
            registry.viewed_files(&reference, SHA, None).await.unwrap(),
            None
        );
        assert_eq!(
            registry
                .set_viewed(
                    &reference,
                    ForgeViewedRequest {
                        path: "src/lib.rs".into(),
                        viewed: true,
                        head_sha: SHA.into(),
                    },
                    None,
                )
                .await
                .unwrap(),
            Some(ForgeActionFailure {
                code: ActionFailureCode::Failed,
                message: "This provider keeps no viewed marks".into(),
            })
        );
        assert_eq!(
            registry
                .rerun_checks(
                    &reference,
                    ForgeRerunRequest {
                        head_sha: SHA.into()
                    },
                    None,
                )
                .await
                .unwrap(),
            Some(ForgeActionFailure {
                code: ActionFailureCode::Failed,
                message: "This provider reruns no checks".into(),
            })
        );
        assert_eq!(
            registry
                .write_review(
                    &reference,
                    ForgeReviewWrite::Resolve {
                        head_sha: SHA.into(),
                        thread: ForgeThreadId::from("t"),
                        resolved: true,
                    },
                    None,
                )
                .await
                .unwrap(),
            ForgeReviewWriteResult::failed(
                WriteFailureCode::Unsupported,
                "This provider does not support review writes"
            )
        );
    }

    #[tokio::test]
    async fn a_snapshot_watcher_polls_at_once_and_receives_the_result() {
        let clock = clock(1_000);
        let registry = registry(&clock);
        let provider = FakeProvider::new("fake", &["fake.test"]);
        registry.register(provider).expect("provider");
        let reference = reference("fake", "fake.test", 4);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let registration = registry.watch(
            &reference,
            Arc::new(move |update| sink.lock().expect("seen").push(update.clone())),
            WatchOptions::default(),
        );

        assert_eq!(registry.next_wakeup(), Some(1_000));
        registry.run_due(1_000).await;

        let seen = seen.lock().expect("seen");
        assert_eq!(seen.len(), 1);
        assert!(matches!(&seen[0], ChangeRequestUpdate::Snapshot { .. }));
        drop(seen);
        assert!(registry.latest(&reference).is_some());
        // A successful settled status polls again at the idle interval.
        assert_eq!(registry.next_wakeup(), Some(1_000 + 4_000));
        registration.dispose();
        assert_eq!(registry.next_wakeup(), None);
    }

    #[tokio::test]
    async fn briefs_are_read_for_brief_watchers() {
        let clock = clock(500);
        let registry = registry(&clock);
        let provider = FakeProvider::with_capabilities_in("fake", &["fake.test"], |capabilities| {
            capabilities.briefs = true;
        });
        registry.register(provider.clone()).expect("provider");
        let reference = reference("fake", "fake.test", 5);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let registration = registry.watch_brief(
            &reference,
            Arc::new(move |update| sink.lock().expect("seen").push(update.clone())),
            None,
        );

        registry.run_due(500).await;

        let seen = seen.lock().expect("seen");
        assert_eq!(seen.len(), 1);
        match &seen[0] {
            ChangeRequestBriefUpdate::Brief { brief, .. } => {
                assert_eq!(brief.reference, reference);
            }
            other => panic!("expected a brief, got {other:?}"),
        }
        drop(seen);
        // The brief lane used `fetch_briefs`, whose default projection reads the
        // snapshot once for the whole batch.
        assert_eq!(provider.calls(), vec![vec![5]]);
        registration.dispose();
    }

    #[tokio::test]
    async fn batches_split_by_host_and_size() {
        let clock = clock(0);
        let registry = registry(&clock);
        let provider =
            FakeProvider::with_capabilities_in("fake", &["fake.test"], |capabilities| {
                capabilities.snapshot_batch_size = Some(2);
            });
        registry.register(provider.clone()).expect("provider");
        let mut registrations = Vec::new();
        for number in 1..=3 {
            registrations.push(registry.watch(
                &reference("fake", "fake.test", number),
                Arc::new(|_| {}),
                WatchOptions::default(),
            ));
        }
        registrations.push(registry.watch(
            &reference("fake", "elsewhere.test", 9),
            Arc::new(|_| {}),
            WatchOptions::default(),
        ));

        registry.run_due(0).await;

        assert_eq!(provider.calls(), vec![vec![1, 2], vec![3], vec![9]]);
        for registration in registrations {
            registration.dispose();
        }
    }

    #[tokio::test]
    async fn a_failed_read_backs_off_and_recovers() {
        let clock = clock(10_000);
        let registry = registry(&clock);
        let provider = FakeProvider::new("fake", &["fake.test"]);
        provider.answer(
            6,
            Err(ForgeFailure::new(ForgeFailureCode::Unavailable, "gh is down")),
        );
        registry.register(provider.clone()).expect("provider");
        let reference = reference("fake", "fake.test", 6);
        let failure = Arc::new(Mutex::new(None));
        let sink = Arc::clone(&failure);
        let registration = registry.watch(
            &reference,
            Arc::new(move |update| {
                *sink.lock().expect("seen") = Some(update.clone());
            }),
            WatchOptions::default(),
        );

        registry.run_due(10_000).await;
        assert!(matches!(
            failure.lock().expect("seen").as_ref(),
            Some(ChangeRequestUpdate::Failure { failure, .. })
                if failure.message == "gh is down"
        ));
        // One failure waits the active interval doubled.
        assert_eq!(registry.next_wakeup(), Some(12_000));

        provider.answer(6, Ok(snapshot(&reference, ChangeRequestState::Open)));
        registry.run_due(12_000).await;
        assert!(matches!(
            failure.lock().expect("seen").as_ref(),
            Some(ChangeRequestUpdate::Snapshot { .. })
        ));
        registration.dispose();
    }

    #[tokio::test]
    async fn a_refresh_during_a_merged_status_polls_once_more() {
        let clock = clock(0);
        let registry = registry(&clock);
        let provider = FakeProvider::new("fake", &["fake.test"]);
        registry.register(provider.clone()).expect("provider");
        let reference = reference("fake", "fake.test", 7);
        let seen = Arc::new(Mutex::new(0_u64));
        let sink = Arc::clone(&seen);
        let registration = registry.watch(
            &reference,
            Arc::new(move |_| *sink.lock().expect("seen") += 1),
            WatchOptions::default(),
        );
        provider.answer(7, Ok(snapshot(&reference, ChangeRequestState::Merged)));
        registry.run_due(0).await;
        assert_eq!(*seen.lock().expect("seen"), 1);
        // Merged statuses stop polling.
        assert_eq!(registry.next_wakeup(), None);

        registry.refresh(&reference, WatchOptions::default());
        assert_eq!(registry.next_wakeup(), Some(0));
        registry.run_due(0).await;
        assert_eq!(*seen.lock().expect("seen"), 2);
        assert_eq!(provider.calls().len(), 2);
        registration.dispose();
    }

    #[tokio::test]
    async fn withdrawing_a_provider_fails_its_watches_and_announces_it() {
        let clock = clock(0);
        let registry = registry(&clock);
        let events = Arc::new(Events::default());
        registry.set_events(events.clone());
        let provider = FakeProvider::new("fake", &["fake.test"]);
        let registration = registry.register(provider).expect("provider");
        let reference = reference("fake", "fake.test", 8);
        let seen = Arc::new(Mutex::new(None));
        let sink = Arc::clone(&seen);
        let watch = registry.watch(
            &reference,
            Arc::new(move |update| *sink.lock().expect("seen") = Some(update.clone())),
            WatchOptions::default(),
        );

        registration.dispose();

        assert!(matches!(
            seen.lock().expect("seen").as_ref(),
            Some(ChangeRequestUpdate::Failure { failure, .. })
                if failure.message == "no provider is registered for \"fake\""
        ));
        assert_eq!(
            *events.providers.lock().expect("providers"),
            vec!["fake".to_owned(), "fake".to_owned()]
        );
        assert!(registry.change_request_from_url("https://fake.test/Octo/Demo/change/8").is_none());
        watch.dispose();
    }

    #[tokio::test]
    async fn an_accepted_viewed_write_is_announced() {
        let clock = clock(0);
        let registry = registry(&clock);
        let events = Arc::new(Events::default());
        registry.set_events(events.clone());
        let provider =
            FakeProvider::with_capabilities_in("fake", &["fake.test"], |capabilities| {
                capabilities.viewed_files = true;
            });
        registry.register(provider).expect("provider");
        let reference = reference("fake", "fake.test", 9);

        registry
            .set_viewed(
                &reference,
                ForgeViewedRequest {
                    path: "src/lib.rs".into(),
                    viewed: true,
                    head_sha: SHA.into(),
                },
                None,
            )
            .await
            .expect("write");

        assert_eq!(
            *events.reviews.lock().expect("reviews"),
            vec![ForgeReviewChange::Viewed {
                path: "src/lib.rs".into(),
                viewed: true,
                head_sha: SHA.into(),
            }]
        );
    }

    #[tokio::test]
    async fn a_calling_cancellation_refuses_the_operation() {
        let clock = clock(0);
        let registry = registry(&clock);
        let provider = FakeProvider::new("fake", &["fake.test"]);
        registry.register(provider).expect("provider");
        let reference = reference("fake", "fake.test", 10);
        let cancellation = Cancellation::new();
        cancellation.cancel();

        assert_eq!(
            registry
                .diff(&reference, SHA, Some(&cancellation))
                .await
                .expect_err("cancelled")
                .to_string(),
            "operation cancelled"
        );
    }

    #[test]
    fn fused_cancellations_observe_every_source() {
        let first = Cancellation::new();
        let second = Cancellation::new();
        let fused = Cancellation::any([first.clone(), second.clone()]);
        assert!(!fused.is_cancelled());
        second.cancel();
        assert!(fused.is_cancelled());
        assert!(!first.is_cancelled());
    }
}
