//! Cordis face of `@deepseek-ai/dsh-experimental-forge`: the `forge` service.
//!
//! The TypeScript row is a `Service` whose constructor validates the poll
//! cadence, publishes `ctx.forge`, and stops polling when its fiber disposes.
//! The native host publishes the same registry under the same service key, runs
//! the poll loop as a task owned by the plugin, and forwards the registry's two
//! notifications to the Cordis event plane.

use std::sync::Arc;
use std::time::Duration;

use dsh_cordis::events::{EVENT_PLANE_SERVICE_KEY, Event, EventPlane};
use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
    tokio,
};

use crate::units::u075a::registry::{
    FETCH_TIMEOUT_CODE, FORGE_SERVICE_KEY, ForgeEvents, ForgeRegistry, MAX_TIMER_DELAY_MS,
    PROVIDERS_CHANGED_EVENT, REVIEW_CHANGED_EVENT,
};
use crate::units::u075a::{
    ChangeRequestRef, ForgeReviewChange, PollIntervals,
};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "forge";

/// Defaults of `ForgeService.Config`.
pub const DEFAULT_ACTIVE_INTERVAL_MS: u64 = 15_000;
/// Default idle interval.
pub const DEFAULT_IDLE_INTERVAL_MS: u64 = 60_000;
/// Default backoff cap.
pub const DEFAULT_MAX_BACKOFF_MS: u64 = 600_000;
/// Default fetch deadline of one status call.
pub const DEFAULT_FETCH_TIMEOUT_MS: u64 = 30_000;

/// Poll cadence and fetch deadline for watched change requests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ForgeConfig {
    pub active_interval_ms: Option<u64>,
    pub idle_interval_ms: Option<u64>,
    pub max_backoff_ms: Option<u64>,
    pub fetch_timeout_ms: Option<u64>,
}

impl ForgeConfig {
    /// Parse one row's `config` object, the settings surface `ForgeService.Config` declares.
    ///
    /// # Errors
    /// The schemastery-shaped field type error when a declared value is not a number.
    pub fn from_value(value: &Value) -> Result<Self> {
        Ok(Self {
            active_interval_ms: optional_u64(value, "activeIntervalMs")?,
            idle_interval_ms: optional_u64(value, "idleIntervalMs")?,
            max_backoff_ms: optional_u64(value, "maxBackoffMs")?,
            fetch_timeout_ms: optional_u64(value, "fetchTimeoutMs")?,
        })
    }

    /// Resolve the defaults and validate the cadence exactly as the service constructor does.
    ///
    /// # Errors
    /// The service's own message for a value outside `1..=MAX_TIMER_DELAY_MS`, and for a
    /// backoff cap below the active interval.
    pub fn validate(&self) -> Result<PollIntervals, String> {
        let intervals = PollIntervals {
            active_interval_ms: self.active_interval_ms.unwrap_or(DEFAULT_ACTIVE_INTERVAL_MS),
            idle_interval_ms: self.idle_interval_ms.unwrap_or(DEFAULT_IDLE_INTERVAL_MS),
            max_backoff_ms: self.max_backoff_ms.unwrap_or(DEFAULT_MAX_BACKOFF_MS),
        };
        for (key, value) in [
            ("activeIntervalMs", intervals.active_interval_ms),
            ("idleIntervalMs", intervals.idle_interval_ms),
            ("maxBackoffMs", intervals.max_backoff_ms),
            (
                "fetchTimeoutMs",
                self.fetch_timeout_ms.unwrap_or(DEFAULT_FETCH_TIMEOUT_MS),
            ),
        ] {
            if value == 0 || value > MAX_TIMER_DELAY_MS {
                return Err(format!(
                    "forge: {key} must be a positive integer no greater than {MAX_TIMER_DELAY_MS}"
                ));
            }
        }
        if intervals.max_backoff_ms < intervals.active_interval_ms {
            return Err(
                "forge: maxBackoffMs must be greater than or equal to activeIntervalMs".into(),
            );
        }
        Ok(intervals)
    }

    pub fn fetch_timeout(&self) -> Duration {
        Duration::from_millis(self.fetch_timeout_ms.unwrap_or(DEFAULT_FETCH_TIMEOUT_MS))
    }
}

fn optional_u64(value: &Value, field: &str) -> Result<Option<u64>> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => {
            let number = number
                .as_f64()
                .ok_or_else(|| anyhow!("$.{field} expected number but got {number}"))?;
            if number < 0.0 || number.fract() != 0.0 || number > u64::MAX as f64 {
                // A declared number outside the integer domain fails the row's
                // own bound check, which reports the public message.
                return Ok(Some(0));
            }
            Ok(Some(number as u64))
        }
        Some(other) => Err(anyhow!(
            "$.{field} expected number but got {}",
            display_json(other)
        )),
    }
}

fn display_json(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => format!("{value:?}"),
        Value::Array(values) => values.len().to_string(),
        Value::Object(_) => "object".into(),
    }
}

/// Forwards the registry's notifications to the Cordis event plane.
struct PlaneEvents {
    providers: Arc<Event<String>>,
    reviews: Arc<Event<(ChangeRequestRef, ForgeReviewChange)>>,
}

impl ForgeEvents for PlaneEvents {
    fn providers_changed(&self, forge: &str) {
        if let Err(error) = self.providers.emit(&forge.to_owned()) {
            dsh_prelude::tracing::warn!(
                "forge: a {PROVIDERS_CHANGED_EVENT} listener failed: {error}"
            );
        }
    }

    fn review_changed(&self, reference: &ChangeRequestRef, change: &ForgeReviewChange) {
        if let Err(error) = self
            .reviews
            .emit(&(reference.clone(), change.clone()))
        {
            dsh_prelude::tracing::warn!(
                "forge: a {REVIEW_CHANGED_EVENT} listener failed: {error}"
            );
        }
    }
}

/// The `forge` service row.
pub struct ForgePlugin {
    intervals: PollIntervals,
    fetch_timeout: Duration,
}

impl ForgePlugin {
    /// Parse and validate one row's config.
    ///
    /// # Errors
    /// The service constructor's message for an out-of-range cadence.
    pub fn from_value(value: &Value) -> Result<Self> {
        let config = ForgeConfig::from_value(value)?;
        let intervals = config.validate().map_err(|error| anyhow!(error))?;
        Ok(Self {
            intervals,
            fetch_timeout: config.fetch_timeout(),
        })
    }

    pub fn new(intervals: PollIntervals, fetch_timeout: Duration) -> Self {
        Self {
            intervals,
            fetch_timeout,
        }
    }
}

#[async_trait]
impl Plugin for ForgePlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = ForgeRegistry::new(self.intervals, self.fetch_timeout);
        // The oracle dispatches both notifications through `ctx`, and logs each
        // listener failure without vetoing the change.
        if let Some(plane) = ctx.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
            registry.set_events(Arc::new(PlaneEvents {
                providers: plane.event::<String>(PROVIDERS_CHANGED_EVENT),
                reviews: plane
                    .event::<(ChangeRequestRef, ForgeReviewChange)>(REVIEW_CHANGED_EVENT),
            }));
        }
        ctx.provide(FORGE_SERVICE_KEY, Arc::clone(&registry))?;
        let poll = tokio::spawn(poll_loop(Arc::clone(&registry)));
        ctx.effect(move || async move {
            registry.shutdown();
            poll.abort();
        })?;
        Ok(())
    }
}

/// Sleep until the registry's next due watch, then poll every due lane.
///
/// The loop recomputes the deadline after every round, so a wake-up that arrives
/// while a fetch runs is coalesced into the next round rather than lost.
async fn poll_loop(registry: Arc<ForgeRegistry>) {
    let wake = registry.wake_handle();
    loop {
        if registry.is_closed() {
            return;
        }
        let Some(due_at) = registry.next_wakeup() else {
            wake.notified().await;
            continue;
        };
        let wait = Duration::from_millis(due_at.saturating_sub(registry.now()));
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = wake.notified() => continue,
        }
        registry.run_due(registry.now()).await;
    }
}

/// Timeout code the registry reports through the plugin's fetch deadline.
pub const PLUGIN_FETCH_TIMEOUT_CODE: &str = FETCH_TIMEOUT_CODE;

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_cordis::events::EventError;
    use dsh_prelude::serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::units::u075a::*;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    /// A provider of the `github` family that serves no host.
    struct StubProvider;

    #[async_trait]
    impl ForgeProvider for StubProvider {
        fn forge(&self) -> &str {
            "github"
        }
        fn hosts(&self) -> &[String] {
            &[]
        }
        fn label(&self) -> &str {
            "GitHub"
        }
        fn change_request_noun(&self) -> ChangeRequestNoun {
            ChangeRequestNoun::PullRequest
        }
        fn capabilities(&self) -> &ForgeProviderCapabilities {
            static CAPABILITIES: std::sync::OnceLock<ForgeProviderCapabilities> =
                std::sync::OnceLock::new();
            CAPABILITIES.get_or_init(ForgeProviderCapabilities::default)
        }
        fn repository_from_remote(&self, _url: &str) -> Option<ForgeRepository> {
            None
        }
        fn change_request_from_url(&self, _url: &str) -> Option<ChangeRequestRef> {
            None
        }
        fn change_request_url(&self, reference: &ChangeRequestRef) -> String {
            format!("https://example.test/{}", reference.number)
        }
        fn file_url(&self, _reference: &ChangeRequestRef, _commit: &str, _path: &str) -> String {
            "https://example.test/file".into()
        }
        async fn fetch(
            &self,
            _references: &[ChangeRequestRef],
            _cancellation: Cancellation,
        ) -> std::collections::HashMap<ChangeRequestKey, ForgeRead<ChangeRequestSnapshot>> {
            unimplemented!("no test polls")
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
            None
        }
        async fn merge(
            &self,
            _reference: &ChangeRequestRef,
            _request: MergeRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn diff(
            &self,
            _reference: &ChangeRequestRef,
            _head_sha: &str,
            _cancellation: Cancellation,
            _base: Option<&str>,
        ) -> ForgeRead<String> {
            Ok(String::new())
        }
        async fn file_text(
            &self,
            _reference: &ChangeRequestRef,
            _commit: &str,
            _path: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<String> {
            Ok(String::new())
        }
        async fn fetch_checks(
            &self,
            _reference: &ChangeRequestRef,
            _cancellation: Cancellation,
        ) -> ForgeRead<ChangeRequestSnapshot> {
            unimplemented!("no test reads checks")
        }
        async fn commits(
            &self,
            _reference: &ChangeRequestRef,
            _cancellation: Cancellation,
        ) -> ForgeRead<ForgeCommitList> {
            Ok(ForgeCommitList {
                head_sha: String::new(),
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
            _head_sha: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<ForgeViewedFiles> {
            unimplemented!("no test reads viewed marks")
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
            unimplemented!("no test lists viewer rows")
        }
        async fn count_for_viewer(
            &self,
            _host: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<std::collections::HashMap<ForgeViewerFilter, u64>> {
            unimplemented!("no test counts viewer rows")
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

    #[test]
    fn config_defaults_match_the_service() {
        assert_eq!(
            ForgeConfig::from_value(&json!({})).expect("defaults"),
            ForgeConfig::default()
        );
        let intervals = ForgeConfig::from_value(&json!({}))
            .expect("defaults")
            .validate()
            .expect("valid");
        assert_eq!(intervals.active_interval_ms, 15_000);
        assert_eq!(intervals.idle_interval_ms, 60_000);
        assert_eq!(intervals.max_backoff_ms, 600_000);
    }

    #[test]
    fn config_rejects_a_bad_cadence_with_the_service_messages() {
        assert_eq!(
            ForgeConfig::from_value(&json!({"activeIntervalMs": 0}))
                .expect("parsed")
                .validate()
                .expect_err("zero"),
            "forge: activeIntervalMs must be a positive integer no greater than 2147483647"
        );
        assert_eq!(
            ForgeConfig::from_value(&json!({"idleIntervalMs": 2_147_483_648_u64}))
                .expect("parsed")
                .validate()
                .expect_err("too large"),
            "forge: idleIntervalMs must be a positive integer no greater than 2147483647"
        );
        assert_eq!(
            ForgeConfig::from_value(&json!({"maxBackoffMs": 1.5}))
                .expect("parsed")
                .validate()
                .expect_err("not an integer"),
            "forge: maxBackoffMs must be a positive integer no greater than 2147483647"
        );
        assert_eq!(
            ForgeConfig::from_value(&json!({"activeIntervalMs": 30_000, "maxBackoffMs": 1_000}))
                .expect("parsed")
                .validate()
                .expect_err("cap below the interval"),
            "forge: maxBackoffMs must be greater than or equal to activeIntervalMs"
        );
        assert!(
            ForgeConfig::from_value(&json!({"activeIntervalMs": "fast"}))
                .expect_err("type error")
                .to_string()
                .contains("$.activeIntervalMs expected number")
        );
    }

    #[test]
    fn plugin_publishes_the_forge_service_and_stops_it_on_dispose() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime
                .mount(&dsh_cordis::events::EventPlaneProvider::new(Arc::new(
                    EventPlane::new(),
                )))
                .await
                .expect("event plane");
            let plugin = ForgePlugin::from_value(&json!({"fetchTimeoutMs": 5_000})).expect("config");
            runtime.mount(&plugin).await.expect("mount");
            let registry = runtime
                .get::<ForgeRegistry>(FORGE_SERVICE_KEY)
                .expect("forge service is published");
            assert_eq!(registry.fetch_timeout(), Duration::from_millis(5_000));
            let registration = registry
                .register(Arc::new(StubProvider))
                .expect("provider registers");
            assert_eq!(
                registry
                    .describe("github")
                    .map(|description| description.label),
                Some("GitHub".into())
            );
            drop(registration);
            runtime.shutdown().await;
            // The disposed registry refuses new providers and schedules no more polls.
            assert!(registry.is_closed());
            assert!(registry.next_wakeup().is_none());
            assert!(
                registry
                    .register(Arc::new(StubProvider))
                    .expect_err("closed registry")
                    .contains("disposed")
            );
        });
    }

    struct ProvidersChangedProbe {
        event: Arc<Event<String>>,
        count: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl Plugin for ProvidersChangedProbe {
        fn name(&self) -> &'static str {
            "forge-providers-changed-probe"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            let count = Arc::clone(&self.count);
            self.event.on(ctx, false, move |_input: &String| {
                count.fetch_add(1, Ordering::SeqCst);
                Ok::<(), EventError>(())
            })?;
            Ok(())
        }
    }

    #[test]
    fn provider_registrations_reach_the_event_plane() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime
                .mount(&dsh_cordis::events::EventPlaneProvider::new(Arc::new(
                    EventPlane::new(),
                )))
                .await
                .expect("event plane");
            runtime
                .mount(&ForgePlugin::from_value(&json!({})).expect("config"))
                .await
                .expect("forge");
            let plane = runtime
                .get::<EventPlane>(EVENT_PLANE_SERVICE_KEY)
                .expect("event plane");
            let count = Arc::new(AtomicUsize::new(0));
            runtime
                .mount(&ProvidersChangedProbe {
                    event: plane.event::<String>(PROVIDERS_CHANGED_EVENT),
                    count: Arc::clone(&count),
                })
                .await
                .expect("probe");
            let registry = runtime
                .get::<ForgeRegistry>(FORGE_SERVICE_KEY)
                .expect("forge service");
            let registration = registry
                .register(Arc::new(StubProvider))
                .expect("provider registers");
            assert_eq!(count.load(Ordering::SeqCst), 1);
            registration.dispose();
            assert_eq!(count.load(Ordering::SeqCst), 2);
            assert!(registry.describe("github").is_none());
        });
    }
}
