//! Cordis face of `@deepseek-ai/dsh-experimental-forge-github`.
//!
//! The row validates its config exactly as `apply()` does, registers the GitHub
//! provider on `ctx.forge`, and, while `forgeSession` runs, registers the `gh`
//! command rule that binds pull requests to a Session.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_experimental_forge::units::u075a::registry::{FORGE_SERVICE_KEY, ForgeRegistry};
use dsh_experimental_forge_session::plugin::{
    FORGE_SESSION_SERVICE_KEY, ForgeSessionService,
};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};

use crate::commands::gh_command_rule;
use crate::units::u069b::common::{GhConfig, GhRunner};
use crate::units::u069b::provider::{GitHubLimits, GitHubProvider};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "forge-github";

/// Service the row injects.
pub const INJECT: [&str; 1] = ["forge"];

/// Most results one GitHub search page returns; `maxViewerItems` cannot exceed it.
pub const SEARCH_PAGE: u64 = 100;

/// Largest delay a host timer schedules without clamping it.
pub const MAX_TIMER_DELAY_MS: u64 = 2_147_483_647;

/// GitHub CLI executable, served hosts, and invocation limits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeGithubConfig {
    pub gh_command: String,
    pub hosts: Vec<String>,
    pub timeout_ms: u64,
    pub max_output_bytes: u64,
    pub max_review_threads: u64,
    pub snapshot_batch_size: u64,
    pub brief_batch_size: u64,
    pub max_commits: u64,
    pub max_viewed_files: u64,
    pub max_viewer_items: u64,
}

impl Default for ForgeGithubConfig {
    fn default() -> Self {
        Self {
            gh_command: "gh".into(),
            hosts: vec!["github.com".into()],
            timeout_ms: 30_000,
            max_output_bytes: 8_388_608,
            max_review_threads: 1_000,
            snapshot_batch_size: 8,
            brief_batch_size: 25,
            max_commits: 250,
            max_viewed_files: 3_000,
            max_viewer_items: 50,
        }
    }
}

impl ForgeGithubConfig {
    /// Parse one row's `config` object, the settings surface `Config` declares.
    ///
    /// # Errors
    /// The schemastery-shaped field type error when a declared value has the wrong type.
    pub fn from_value(value: &Value) -> Result<Self> {
        let defaults = Self::default();
        Ok(Self {
            gh_command: string_or(value, "ghCommand", &defaults.gh_command)?,
            hosts: string_array_or(value, "hosts", &defaults.hosts)?,
            timeout_ms: number_or(value, "timeoutMs", defaults.timeout_ms)?,
            max_output_bytes: number_or(value, "maxOutputBytes", defaults.max_output_bytes)?,
            max_review_threads: number_or(
                value,
                "maxReviewThreads",
                defaults.max_review_threads,
            )?,
            snapshot_batch_size: number_or(
                value,
                "snapshotBatchSize",
                defaults.snapshot_batch_size,
            )?,
            brief_batch_size: number_or(value, "briefBatchSize", defaults.brief_batch_size)?,
            max_commits: number_or(value, "maxCommits", defaults.max_commits)?,
            max_viewed_files: number_or(value, "maxViewedFiles", defaults.max_viewed_files)?,
            max_viewer_items: number_or(value, "maxViewerItems", defaults.max_viewer_items)?,
        })
    }

    /// Validate the row exactly as `apply()` does before it registers anything.
    ///
    /// # Errors
    /// The row's own message for an empty executable, an empty or invalid host
    /// list, a timer delay outside `1..=MAX_TIMER_DELAY_MS`, a non-positive
    /// bound, or a viewer limit above one search page.
    pub fn validate(&self) -> Result<(), String> {
        if self.gh_command.trim().is_empty() {
            return Err("forge-github: ghCommand must not be empty".into());
        }
        if self.hosts.is_empty() {
            return Err("forge-github: hosts must list at least one host".into());
        }
        for host in &self.hosts {
            if !host_is_valid(host) {
                return Err(format!("forge-github: invalid host {host:?}"));
            }
        }
        if self.timeout_ms == 0 || self.timeout_ms > MAX_TIMER_DELAY_MS {
            return Err(format!(
                "forge-github: timeoutMs must be a positive integer no greater than {MAX_TIMER_DELAY_MS}"
            ));
        }
        for (key, value) in [
            ("maxOutputBytes", self.max_output_bytes),
            ("maxReviewThreads", self.max_review_threads),
            ("snapshotBatchSize", self.snapshot_batch_size),
            ("briefBatchSize", self.brief_batch_size),
            ("maxCommits", self.max_commits),
            ("maxViewedFiles", self.max_viewed_files),
            ("maxViewerItems", self.max_viewer_items),
        ] {
            if value == 0 {
                return Err(format!(
                    "forge-github: {key} must be a positive safe integer"
                ));
            }
        }
        if self.max_viewer_items > SEARCH_PAGE {
            return Err(format!(
                "forge-github: maxViewerItems must be no greater than {SEARCH_PAGE}"
            ));
        }
        Ok(())
    }

    fn gh_config(&self) -> GhConfig {
        GhConfig {
            gh_command: self.gh_command.clone(),
            timeout_ms: self.timeout_ms,
            max_output_bytes: self.max_output_bytes as usize,
        }
    }

    fn limits(&self) -> GitHubLimits {
        GitHubLimits {
            max_output_bytes: self.max_output_bytes as usize,
            max_review_threads: self.max_review_threads,
            snapshot_batch_size: self.snapshot_batch_size as usize,
            brief_batch_size: self.brief_batch_size as usize,
            max_commits: self.max_commits,
            max_viewed_files: self.max_viewed_files,
            max_viewer_items: self.max_viewer_items,
        }
    }
}

fn string_or(value: &Value, field: &str, default: &str) -> Result<String> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default.to_owned()),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(other) => Err(anyhow!(
            "$.{field} expected string but got {}",
            display_json(other)
        )),
    }
}

fn string_array_or(value: &Value, field: &str, default: &[String]) -> Result<Vec<String>> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default.to_vec()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::String(text) => Ok(text.clone()),
                other => Err(anyhow!(
                    "$.{field} expected string but got {}",
                    display_json(other)
                )),
            })
            .collect(),
        Some(other) => Err(anyhow!(
            "$.{field} expected array but got {}",
            display_json(other)
        )),
    }
}

fn number_or(value: &Value, field: &str, default: u64) -> Result<u64> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(number)) => {
            let number = number
                .as_f64()
                .ok_or_else(|| anyhow!("$.{field} expected number but got {number}"))?;
            // A number outside the non-negative integer domain fails the row's
            // own positive-integer check, which reports the public message.
            if number < 0.0 || number.fract() != 0.0 || number > u64::MAX as f64 {
                return Ok(0);
            }
            Ok(number as u64)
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

/// Whether a host name matches the row's `HOST` pattern.
fn host_is_valid(host: &str) -> bool {
    let mut parts = host.split(':');
    let Some(name) = parts.next() else {
        return false;
    };
    if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-')) {
        return false;
    }
    match (parts.next(), parts.next()) {
        (None, None) => true,
        (Some(port), None) => !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()),
        _ => false,
    }
}

/// The GitHub provider row.
pub struct ForgeGithubPlugin {
    config: ForgeGithubConfig,
    runner: Option<Arc<dyn GhRunner>>,
}

impl ForgeGithubPlugin {
    /// Parse and validate one row's config.
    ///
    /// # Errors
    /// The row's load-time message for any rejected value.
    pub fn from_value(value: &Value) -> Result<Self> {
        let config = ForgeGithubConfig::from_value(value)?;
        config.validate().map_err(|error| anyhow!(error))?;
        Ok(Self {
            config,
            runner: None,
        })
    }

    /// Substitute the `gh` runner, as the provider's own injection seam does.
    pub fn with_runner(mut self, runner: Arc<dyn GhRunner>) -> Self {
        self.runner = Some(runner);
        self
    }

    pub fn config(&self) -> &ForgeGithubConfig {
        &self.config
    }

    /// Build the provider this row registers.
    pub fn provider(&self) -> GitHubProvider {
        let hosts = self.config.hosts.clone();
        let limits = self.config.limits();
        match &self.runner {
            Some(runner) => GitHubProvider::new(Arc::clone(runner), hosts, limits),
            None => GitHubProvider::native(self.config.gh_config(), hosts, limits),
        }
    }
}

#[async_trait]
impl Plugin for ForgeGithubPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let forge = ctx
            .get::<ForgeRegistry>(FORGE_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{NAME} requires the forge service"))?;
        let registration = forge
            .register(Arc::new(self.provider()))
            .map_err(|error| anyhow!(error))?;
        ctx.effect(move || async move { registration.dispose() })?;

        // `ctx.inject(['forgeSession'], …)`: the rule is registered while the
        // session service runs, and its registration ends with this fiber.
        if let Some(session) = ctx.get::<ForgeSessionService>(FORGE_SESSION_SERVICE_KEY) {
            let commands = session
                .register_commands(gh_command_rule())
                .map_err(|error| anyhow!(error))?;
            ctx.effect(move || async move { commands.dispose() })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_experimental_forge::units::u075a::registry::WatchOptions;
    use dsh_experimental_forge::units::u075a::{
        ChangeRequestRef, ForgeReadiness, ForgeRepository, ReadinessState,
    };
    use dsh_prelude::serde_json::json;
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::time::Duration;

    use crate::units::u069b::common::{GhError, GhOutput};

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    #[test]
    fn the_defaults_serve_github_com() {
        let config = ForgeGithubConfig::from_value(&json!({})).expect("defaults");
        assert_eq!(config.gh_command, "gh");
        assert_eq!(config.hosts, vec!["github.com".to_owned()]);
        assert_eq!(config.snapshot_batch_size, 8);
        assert_eq!(config.brief_batch_size, 25);
        config.validate().expect("valid");
        let plugin = ForgeGithubPlugin::from_value(&json!({})).expect("plugin");
        assert_eq!(plugin.config().limits().max_viewer_items, 50);
    }

    #[test]
    fn every_rejected_value_names_the_row_and_the_field() {
        for (config, message) in [
            (
                json!({"ghCommand": "  "}),
                "forge-github: ghCommand must not be empty",
            ),
            (
                json!({"hosts": []}),
                "forge-github: hosts must list at least one host",
            ),
            (
                json!({"hosts": ["https://github.com"]}),
                "forge-github: invalid host \"https://github.com\"",
            ),
            (
                json!({"timeoutMs": 0}),
                "forge-github: timeoutMs must be a positive integer no greater than 2147483647",
            ),
            (
                json!({"timeoutMs": 2_147_483_648_u64}),
                "forge-github: timeoutMs must be a positive integer no greater than 2147483647",
            ),
            (
                json!({"timeoutMs": 1.5}),
                "forge-github: timeoutMs must be a positive integer no greater than 2147483647",
            ),
            (
                json!({"maxOutputBytes": 1.5}),
                "forge-github: maxOutputBytes must be a positive safe integer",
            ),
            (
                json!({"maxOutputBytes": 0}),
                "forge-github: maxOutputBytes must be a positive safe integer",
            ),
            (
                json!({"snapshotBatchSize": 0}),
                "forge-github: snapshotBatchSize must be a positive safe integer",
            ),
            (
                json!({"briefBatchSize": 2.5}),
                "forge-github: briefBatchSize must be a positive safe integer",
            ),
            (
                json!({"maxReviewThreads": 0}),
                "forge-github: maxReviewThreads must be a positive safe integer",
            ),
            (
                json!({"maxCommits": 0}),
                "forge-github: maxCommits must be a positive safe integer",
            ),
            (
                json!({"maxViewerItems": 0}),
                "forge-github: maxViewerItems must be a positive safe integer",
            ),
            (
                json!({"maxViewerItems": 101}),
                "forge-github: maxViewerItems must be no greater than 100",
            ),
        ] {
            assert_eq!(
                ForgeGithubPlugin::from_value(&config)
                    .err()
                    .expect("rejected")
                    .to_string(),
                message,
                "config {config}"
            );
        }
    }

    #[test]
    fn a_large_output_budget_is_not_a_timer_delay() {
        ForgeGithubPlugin::from_value(&json!({"maxOutputBytes": 2_147_483_648_u64}))
            .expect("accepted");
    }

    /// A `gh` that records each invocation and answers from a queue.
    #[derive(Default)]
    struct FakeGh {
        calls: Mutex<Vec<Vec<String>>>,
        replies: Mutex<VecDeque<Result<GhOutput, GhError>>>,
    }

    impl FakeGh {
        fn replying(reply: Result<GhOutput, GhError>) -> Arc<Self> {
            let gh = FakeGh::default();
            gh.replies.lock().expect("replies").push_back(reply);
            Arc::new(gh)
        }

        fn empty() -> Arc<Self> {
            Arc::new(FakeGh::default())
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.calls.lock().expect("calls").clone()
        }

        fn reply(&self) -> Option<Result<GhOutput, GhError>> {
            self.replies.lock().expect("replies").pop_front()
        }
    }

    #[async_trait]
    impl GhRunner for FakeGh {
        async fn run(
            &self,
            args: &[String],
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
            _input: Option<&str>,
        ) -> Result<GhOutput, GhError> {
            self.calls.lock().expect("calls").push(args.to_vec());
            match self.reply() {
                Some(reply) => reply,
                None => Ok(GhOutput {
                    exit_code: 0,
                    stdout: "{}".into(),
                    stderr: String::new(),
                }),
            }
        }
    }

    fn registry() -> Arc<ForgeRegistry> {
        ForgeRegistry::new(
            dsh_experimental_forge::units::u075a::PollIntervals::default(),
            Duration::from_millis(500),
        )
    }

    #[test]
    fn the_provider_serves_the_configured_hosts_and_unregisters_on_dispose() {
        block_on(async {
            let forge = registry();
            let plugin = ForgeGithubPlugin::from_value(&json!({
                "hosts": ["github.com", "ghe.corp.example"],
            }))
            .expect("config")
            .with_runner(FakeGh::empty());
            let registration = forge
                .register(Arc::new(plugin.provider()))
                .expect("provider registers");

            assert_eq!(
                forge.change_request_from_url("https://github.com/octo/demo/pull/1"),
                Some(ChangeRequestRef {
                    repository: ForgeRepository::new("github", "github.com", "octo", "demo"),
                    number: 1,
                })
            );
            assert_eq!(
                forge
                    .repository_from_remote("git@ghe.corp.example:team/svc.git")
                    .map(|repository| repository.forge),
                Some("github".to_owned())
            );
            assert!(
                forge
                    .repository_from_remote("git@gitlab.com:team/svc.git")
                    .is_none()
            );
            assert_eq!(
                forge.describe("github").map(|description| description.label),
                Some("GitHub".into())
            );
            let sources = forge.viewer_sources();
            assert_eq!(sources.len(), 1);
            assert_eq!(sources[0].max_items, 50);

            registration.dispose();
            assert!(
                forge
                    .change_request_from_url("https://github.com/octo/demo/pull/1")
                    .is_none()
            );
        });
    }

    #[test]
    fn readiness_probes_the_configured_host_through_the_runner() {
        block_on(async {
            let gh = FakeGh::replying(Ok(GhOutput {
                exit_code: 1,
                stdout: String::new(),
                stderr: "You are not logged into any GitHub hosts. Run gh auth login\n".into(),
            }));
            let forge = registry();
            let plugin = ForgeGithubPlugin::from_value(&json!({}))
                .expect("config")
                .with_runner(gh.clone());
            let registration = forge
                .register(Arc::new(plugin.provider()))
                .expect("provider registers");
            let repository = ForgeRepository::new("github", "github.com", "octo", "demo");

            let readiness: ForgeReadiness = forge.readiness(&repository, None).await.expect("probe");

            assert_eq!(readiness.state, ReadinessState::Unauthenticated);
            assert_eq!(
                readiness.sign_in.map(|sign_in| sign_in.command),
                Some("gh auth login --hostname github.com".into())
            );
            assert_eq!(
                gh.calls(),
                vec![vec![
                    "auth".to_owned(),
                    "status".to_owned(),
                    "--hostname".to_owned(),
                    "github.com".to_owned(),
                ]]
            );
            registration.dispose();
        });
    }

    #[test]
    fn one_status_query_reads_one_batch_and_maps_a_refusal() {
        block_on(async {
            let gh = FakeGh::empty();
            let forge = registry();
            let plugin = ForgeGithubPlugin::from_value(&json!({"snapshotBatchSize": 2}))
                .expect("config")
                .with_runner(gh.clone());
            let registration = forge
                .register(Arc::new(plugin.provider()))
                .expect("provider registers");
            let mut watches = Vec::new();
            for number in 1..=3 {
                let reference = ChangeRequestRef {
                    repository: ForgeRepository::new("github", "github.com", "octo", "demo"),
                    number,
                };
                watches.push(forge.watch(&reference, Arc::new(|_| {}), WatchOptions::default()));
            }

            forge.run_due(forge.now()).await;

            let calls = gh.calls();
            assert_eq!(calls.len(), 2, "two batches of at most two pull requests");
            assert_eq!(
                calls[0].get(..3),
                Some(&["api".to_owned(), "graphql".to_owned(), "--hostname".to_owned()][..])
            );
            assert_eq!(calls[0][3], "github.com");
            let query = calls[0]
                .windows(2)
                .find(|pair| pair[0] == "-f")
                .map(|pair| pair[1].clone())
                .expect("a query field");
            assert!(query.contains("pullRequest(number: 1)"), "query names 1");
            assert!(query.contains("pullRequest(number: 2)"), "query names 2");
            assert!(!query.contains("pullRequest(number: 3)"), "the batch ends at two");
            for watch in watches {
                watch.dispose();
            }
            registration.dispose();
        });
    }

    #[test]
    fn a_failed_gh_run_is_a_read_failure_not_a_panic() {
        block_on(async {
            let gh = FakeGh::replying(Ok(GhOutput {
                exit_code: 1,
                stdout: String::new(),
                stderr: "HTTP 401: Bad credentials (https://api.github.com/graphql)\n".into(),
            }));
            let forge = registry();
            let plugin = ForgeGithubPlugin::from_value(&json!({}))
                .expect("config")
                .with_runner(gh.clone());
            let registration = forge
                .register(Arc::new(plugin.provider()))
                .expect("provider registers");
            let reference = ChangeRequestRef {
                repository: ForgeRepository::new("github", "github.com", "octo", "demo"),
                number: 1,
            };
            let seen = Arc::new(Mutex::new(None));
            let sink = Arc::clone(&seen);
            let watch = forge.watch(
                &reference,
                Arc::new(move |update| *sink.lock().expect("seen") = Some(update.clone())),
                WatchOptions::default(),
            );

            forge.run_due(forge.now()).await;

            match seen.lock().expect("seen").as_ref() {
                Some(dsh_experimental_forge::units::u075a::ChangeRequestUpdate::Failure {
                    failure,
                    ..
                }) => assert_eq!(failure.code.as_str(), "unauthenticated"),
                other => panic!("expected an unauthenticated failure, got {other:?}"),
            }
            watch.dispose();
            registration.dispose();
        });
    }
}
