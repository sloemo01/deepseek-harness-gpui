//! Cordis face of `@deepseek-ai/dsh-forge-gitlab`.
//!
//! The row validates its config exactly as `apply()` does, registers the GitLab
//! provider on `ctx.forge`, and, while `forgeSession` runs, registers the `glab`
//! command rule that binds merge requests to a Session.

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

use crate::commands::glab_command_rule;
use crate::units::u073a::{
    GitLabLimits, GitLabProvider, GlabConfig, GlabRunner, NativeGlabRunner,
};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "forge-gitlab";

/// Service the row injects.
pub const INJECT: [&str; 1] = ["forge"];

/// Largest delay a host timer schedules without clamping it.
pub const MAX_TIMER_DELAY_MS: u64 = 2_147_483_647;

/// GitLab CLI executable, served hosts, and read limits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeGitlabConfig {
    pub glab_command: String,
    pub hosts: Vec<String>,
    pub timeout_ms: u64,
    pub max_output_bytes: u64,
    pub max_review_threads: u64,
    pub max_commits: u64,
    pub status_batch_size: u64,
    pub max_concurrent_requests: u64,
    pub max_cached_version_bytes: u64,
}

impl Default for ForgeGitlabConfig {
    fn default() -> Self {
        Self {
            glab_command: "glab".into(),
            hosts: vec!["gitlab.com".into()],
            timeout_ms: 30_000,
            max_output_bytes: 8_388_608,
            max_review_threads: 1_000,
            max_commits: 250,
            status_batch_size: 2,
            max_concurrent_requests: 4,
            max_cached_version_bytes: 16_777_216,
        }
    }
}

impl ForgeGitlabConfig {
    /// Parse one row's `config` object, the settings surface `Config` declares.
    ///
    /// # Errors
    /// The schemastery-shaped field type error when a declared value has the wrong type.
    pub fn from_value(value: &Value) -> Result<Self> {
        let defaults = Self::default();
        Ok(Self {
            glab_command: string_or(value, "glabCommand", &defaults.glab_command)?,
            hosts: string_array_or(value, "hosts", &defaults.hosts)?,
            timeout_ms: number_or(value, "timeoutMs", defaults.timeout_ms)?,
            max_output_bytes: number_or(value, "maxOutputBytes", defaults.max_output_bytes)?,
            max_review_threads: number_or(
                value,
                "maxReviewThreads",
                defaults.max_review_threads,
            )?,
            max_commits: number_or(value, "maxCommits", defaults.max_commits)?,
            status_batch_size: number_or(value, "statusBatchSize", defaults.status_batch_size)?,
            max_concurrent_requests: number_or(
                value,
                "maxConcurrentRequests",
                defaults.max_concurrent_requests,
            )?,
            max_cached_version_bytes: number_or(
                value,
                "maxCachedVersionBytes",
                defaults.max_cached_version_bytes,
            )?,
        })
    }

    /// Validate the row exactly as `apply()` does before it registers anything.
    ///
    /// # Errors
    /// The row's own message for an empty executable, an empty or invalid host
    /// list, a timer delay outside `1..=MAX_TIMER_DELAY_MS`, or a non-positive bound.
    pub fn validate(&self) -> Result<(), String> {
        if self.glab_command.trim().is_empty() {
            return Err("forge-gitlab: glabCommand must not be empty".into());
        }
        if self.hosts.is_empty() {
            return Err("forge-gitlab: hosts must list at least one host".into());
        }
        for host in &self.hosts {
            if !host_is_valid(host) {
                return Err(format!("forge-gitlab: invalid host {host:?}"));
            }
        }
        if self.timeout_ms == 0 || self.timeout_ms > MAX_TIMER_DELAY_MS {
            return Err(format!(
                "forge-gitlab: timeoutMs must be a positive integer no greater than {MAX_TIMER_DELAY_MS}"
            ));
        }
        for (key, value) in [
            ("maxOutputBytes", self.max_output_bytes),
            ("maxReviewThreads", self.max_review_threads),
            ("maxCommits", self.max_commits),
            ("statusBatchSize", self.status_batch_size),
            ("maxConcurrentRequests", self.max_concurrent_requests),
            ("maxCachedVersionBytes", self.max_cached_version_bytes),
        ] {
            if value == 0 {
                return Err(format!(
                    "forge-gitlab: {key} must be a positive safe integer"
                ));
            }
        }
        Ok(())
    }

    fn glab_config(&self) -> GlabConfig {
        GlabConfig {
            glab_command: self.glab_command.clone(),
            timeout_ms: self.timeout_ms,
            max_output_bytes: self.max_output_bytes as usize,
        }
    }

    fn limits(&self) -> GitLabLimits {
        GitLabLimits {
            max_output_bytes: self.max_output_bytes as usize,
            max_review_threads: self.max_review_threads as usize,
            max_commits: self.max_commits as usize,
            status_batch_size: self.status_batch_size as usize,
            max_concurrent_requests: self.max_concurrent_requests as usize,
            max_cached_version_bytes: self.max_cached_version_bytes as usize,
            ..GitLabLimits::default()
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
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
    {
        return false;
    }
    match (parts.next(), parts.next()) {
        (None, None) => true,
        (Some(port), None) => !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()),
        _ => false,
    }
}

/// The GitLab provider row.
pub struct ForgeGitlabPlugin {
    config: ForgeGitlabConfig,
    runner: Option<Arc<dyn GlabRunner>>,
}

impl ForgeGitlabPlugin {
    /// Parse and validate one row's config.
    ///
    /// # Errors
    /// The row's load-time message for any rejected value.
    pub fn from_value(value: &Value) -> Result<Self> {
        let config = ForgeGitlabConfig::from_value(value)?;
        config.validate().map_err(|error| anyhow!(error))?;
        Ok(Self {
            config,
            runner: None,
        })
    }

    /// Substitute the `glab` runner, as the provider's own injection seam does.
    pub fn with_runner(mut self, runner: Arc<dyn GlabRunner>) -> Self {
        self.runner = Some(runner);
        self
    }

    pub fn config(&self) -> &ForgeGitlabConfig {
        &self.config
    }

    /// Build the provider this row registers.
    ///
    /// # Errors
    /// The provider's own message for a host or executable it cannot serve.
    pub fn provider(&self) -> Result<GitLabProvider, String> {
        let hosts = self.config.hosts.clone();
        let limits = self.config.limits();
        match &self.runner {
            Some(runner) => GitLabProvider::with_runner(
                self.config.glab_config(),
                Arc::clone(runner),
                hosts,
                limits,
            ),
            None => GitLabProvider::with_runner(
                self.config.glab_config(),
                Arc::new(NativeGlabRunner::new(self.config.glab_config())),
                hosts,
                limits,
            ),
        }
    }
}

#[async_trait]
impl Plugin for ForgeGitlabPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let forge = ctx
            .get::<ForgeRegistry>(FORGE_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{NAME} requires the forge service"))?;
        let provider = self.provider().map_err(|error| anyhow!(error))?;
        let registration = forge
            .register(Arc::new(provider))
            .map_err(|error| anyhow!(error))?;
        ctx.effect(move || async move { registration.dispose() })?;

        // `ctx.inject(['forgeSession'], …)`: the rule is registered while the
        // session service runs, and its registration ends with this fiber.
        if let Some(session) = ctx.get::<ForgeSessionService>(FORGE_SESSION_SERVICE_KEY) {
            let commands = session
                .register_commands(glab_command_rule())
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

    use crate::units::u073a::GlabError;
    use crate::units::u073a::GlabOutput;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    #[test]
    fn the_defaults_serve_gitlab_com() {
        let config = ForgeGitlabConfig::from_value(&json!({})).expect("defaults");
        assert_eq!(config.glab_command, "glab");
        assert_eq!(config.hosts, vec!["gitlab.com".to_owned()]);
        // The TypeScript row reads two merge requests per status query.
        assert_eq!(config.status_batch_size, 2);
        config.validate().expect("valid");
        assert_eq!(config.limits().status_batch_size, 2);
    }

    #[test]
    fn every_rejected_value_names_the_row_and_the_field() {
        for (config, message) in [
            (
                json!({"glabCommand": "  "}),
                "forge-gitlab: glabCommand must not be empty",
            ),
            (
                json!({"hosts": []}),
                "forge-gitlab: hosts must list at least one host",
            ),
            (
                json!({"hosts": ["https://gitlab.com"]}),
                "forge-gitlab: invalid host \"https://gitlab.com\"",
            ),
            (
                json!({"timeoutMs": 0}),
                "forge-gitlab: timeoutMs must be a positive integer no greater than 2147483647",
            ),
            (
                json!({"timeoutMs": 2_147_483_648_u64}),
                "forge-gitlab: timeoutMs must be a positive integer no greater than 2147483647",
            ),
            (
                json!({"maxOutputBytes": 0}),
                "forge-gitlab: maxOutputBytes must be a positive safe integer",
            ),
            (
                json!({"maxReviewThreads": 1.5}),
                "forge-gitlab: maxReviewThreads must be a positive safe integer",
            ),
            (
                json!({"maxCommits": 0}),
                "forge-gitlab: maxCommits must be a positive safe integer",
            ),
            (
                json!({"statusBatchSize": 0}),
                "forge-gitlab: statusBatchSize must be a positive safe integer",
            ),
            (
                json!({"maxConcurrentRequests": -1}),
                "forge-gitlab: maxConcurrentRequests must be a positive safe integer",
            ),
            (
                json!({"maxCachedVersionBytes": 0}),
                "forge-gitlab: maxCachedVersionBytes must be a positive safe integer",
            ),
        ] {
            assert_eq!(
                ForgeGitlabPlugin::from_value(&config)
                    .err()
                    .expect("rejected")
                    .to_string(),
                message,
                "config {config}"
            );
        }
    }

    /// A `glab` that records each invocation and answers from a queue.
    #[derive(Default)]
    struct FakeGlab {
        calls: Mutex<Vec<Vec<String>>>,
        replies: Mutex<VecDeque<Result<GlabOutput, GlabError>>>,
    }

    impl FakeGlab {
        fn replying(reply: Result<GlabOutput, GlabError>) -> Arc<Self> {
            let glab = FakeGlab::default();
            glab.replies.lock().expect("replies").push_back(reply);
            Arc::new(glab)
        }

        fn empty() -> Arc<Self> {
            Arc::new(FakeGlab::default())
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.calls.lock().expect("calls").clone()
        }
    }

    #[async_trait]
    impl GlabRunner for FakeGlab {
        async fn run(
            &self,
            args: &[String],
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
            _input: Option<&str>,
        ) -> Result<GlabOutput, GlabError> {
            self.calls.lock().expect("calls").push(args.to_vec());
            match self.replies.lock().expect("replies").pop_front() {
                Some(reply) => reply,
                None => Ok(GlabOutput {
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
            let plugin = ForgeGitlabPlugin::from_value(&json!({
                "hosts": ["gitlab.com", "GitLab.Example.test"],
            }))
            .expect("config")
            .with_runner(FakeGlab::empty());
            let registration = forge
                .register(Arc::new(plugin.provider().expect("provider")))
                .expect("provider registers");

            assert_eq!(
                forge.change_request_from_url(
                    "https://gitlab.example.test/group/sub/app/-/merge_requests/6"
                ),
                Some(ChangeRequestRef {
                    repository: ForgeRepository::new(
                        "gitlab",
                        "gitlab.example.test",
                        "group/sub",
                        "app"
                    ),
                    number: 6,
                })
            );
            assert_eq!(
                forge
                    .describe("gitlab")
                    .map(|description| description.label),
                Some("GitLab".into())
            );
            assert_eq!(
                forge
                    .repository_from_remote("git@gitlab.com:group/app.git")
                    .map(|repository| repository.host),
                Some("gitlab.com".to_owned())
            );
            assert!(
                forge
                    .repository_from_remote("git@elsewhere.test:group/app.git")
                    .is_none()
            );

            registration.dispose();
            assert!(
                forge
                    .change_request_from_url(
                        "https://gitlab.example.test/group/sub/app/-/merge_requests/6"
                    )
                    .is_none()
            );
        });
    }

    #[test]
    fn a_provider_refuses_a_host_another_provider_serves() {
        block_on(async {
            let forge = registry();
            let github_style = FakeGitlabFamily::new("github", &["code.example.test"]);
            let first = forge
                .register(Arc::new(github_style))
                .expect("first provider");
            let plugin = ForgeGitlabPlugin::from_value(&json!({
                "hosts": ["code.example.test"],
            }))
            .expect("config")
            .with_runner(FakeGlab::empty());
            let error = forge
                .register(Arc::new(plugin.provider().expect("provider")))
                .expect_err("host taken");
            assert_eq!(
                error,
                "forge: host \"code.example.test\" is already served by the \"github\" provider"
            );
            first.dispose();
        });
    }

    #[test]
    fn readiness_asks_the_configured_host_for_the_signed_in_user() {
        block_on(async {
            let glab = FakeGlab::replying(Ok(GlabOutput {
                exit_code: 1,
                stdout: String::new(),
                stderr: "GET https://gitlab.com/api/v4/user: 401 Unauthorized (HTTP 401)\n".into(),
            }));
            let forge = registry();
            let plugin = ForgeGitlabPlugin::from_value(&json!({}))
                .expect("config")
                .with_runner(glab.clone());
            let registration = forge
                .register(Arc::new(plugin.provider().expect("provider")))
                .expect("provider registers");
            let repository = ForgeRepository::new("gitlab", "gitlab.com", "group", "app");

            let readiness: ForgeReadiness = forge.readiness(&repository, None).await.expect("probe");

            assert_eq!(readiness.state, ReadinessState::Unauthenticated);
            assert_eq!(
                readiness.sign_in.map(|sign_in| sign_in.command),
                Some("glab auth login --hostname gitlab.com".into())
            );
            assert_eq!(
                glab.calls(),
                vec![vec![
                    "api".to_owned(),
                    "--hostname".to_owned(),
                    "gitlab.com".to_owned(),
                    "user".to_owned(),
                ]]
            );
            registration.dispose();
        });
    }

    #[test]
    fn a_status_read_names_its_host_and_batches() {
        block_on(async {
            let glab = FakeGlab::empty();
            let forge = registry();
            let plugin = ForgeGitlabPlugin::from_value(&json!({"statusBatchSize": 2}))
                .expect("config")
                .with_runner(glab.clone());
            let registration = forge
                .register(Arc::new(plugin.provider().expect("provider")))
                .expect("provider registers");
            let mut watches = Vec::new();
            for number in 1..=3 {
                let reference = ChangeRequestRef {
                    repository: ForgeRepository::new("gitlab", "gitlab.com", "group", "app"),
                    number,
                };
                watches.push(forge.watch(
                    &reference,
                    Arc::new(|_| {}),
                    WatchOptions::default(),
                ));
            }

            forge.run_due(forge.now()).await;

            let calls = glab.calls();
            assert!(!calls.is_empty(), "the provider asked GitLab for a status");
            assert_eq!(
                calls[0].get(..3),
                Some(
                    &[
                        "api".to_owned(),
                        "--hostname".to_owned(),
                        "gitlab.com".to_owned()
                    ][..]
                )
            );
            for watch in watches {
                watch.dispose();
            }
            registration.dispose();
        });
    }

    /// A provider of another family that serves one host, for the duplicate check.
    struct FakeGitlabFamily {
        forge: String,
        hosts: Vec<String>,
    }

    impl FakeGitlabFamily {
        fn new(forge: &str, hosts: &[&str]) -> Self {
            Self {
                forge: forge.into(),
                hosts: hosts.iter().map(|host| (*host).to_owned()).collect(),
            }
        }
    }

    #[async_trait]
    impl dsh_experimental_forge::units::u075a::ForgeProvider for FakeGitlabFamily {
        fn forge(&self) -> &str {
            &self.forge
        }
        fn hosts(&self) -> &[String] {
            &self.hosts
        }
        fn label(&self) -> &str {
            "GitHub"
        }
        fn change_request_noun(&self) -> dsh_experimental_forge::units::u075a::ChangeRequestNoun {
            dsh_experimental_forge::units::u075a::ChangeRequestNoun::PullRequest
        }
        fn capabilities(
            &self,
        ) -> &dsh_experimental_forge::units::u075a::ForgeProviderCapabilities {
            static CAPABILITIES: std::sync::OnceLock<
                dsh_experimental_forge::units::u075a::ForgeProviderCapabilities,
            > = std::sync::OnceLock::new();
            CAPABILITIES.get_or_init(Default::default)
        }
        fn repository_from_remote(
            &self,
            _url: &str,
        ) -> Option<dsh_experimental_forge::units::u075a::ForgeRepository> {
            None
        }
        fn change_request_from_url(
            &self,
            _url: &str,
        ) -> Option<dsh_experimental_forge::units::u075a::ChangeRequestRef> {
            None
        }
        fn change_request_url(
            &self,
            reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
        ) -> String {
            format!("https://example.test/{}", reference.number)
        }
        fn file_url(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _commit: &str,
            _path: &str,
        ) -> String {
            String::new()
        }
        async fn fetch(
            &self,
            _references: &[dsh_experimental_forge::units::u075a::ChangeRequestRef],
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> std::collections::HashMap<
            dsh_experimental_forge::units::u075a::ChangeRequestKey,
            dsh_experimental_forge::units::u075a::ForgeRead<
                dsh_experimental_forge::units::u075a::ChangeRequestSnapshot,
            >,
        > {
            std::collections::HashMap::new()
        }
        async fn find_by_head(
            &self,
            _repository: &dsh_experimental_forge::units::u075a::ForgeRepository,
            _branch: &str,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<
            Vec<dsh_experimental_forge::units::u075a::ChangeRequestRef>,
        > {
            Ok(Vec::new())
        }
        async fn readiness(
            &self,
            _host: &str,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeReadiness {
            dsh_experimental_forge::units::u075a::ForgeReadiness {
                state: dsh_experimental_forge::units::u075a::ReadinessState::Ready,
                message: None,
                sign_in: None,
            }
        }
        async fn mark_ready(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> Option<dsh_experimental_forge::units::u075a::ForgeActionFailure> {
            None
        }
        async fn merge(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _request: dsh_experimental_forge::units::u075a::MergeRequest,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> Option<dsh_experimental_forge::units::u075a::ForgeActionFailure> {
            None
        }
        async fn diff(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _head_sha: &str,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
            _base: Option<&str>,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<String> {
            Ok(String::new())
        }
        async fn file_text(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _commit: &str,
            _path: &str,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<String> {
            Ok(String::new())
        }
        async fn fetch_checks(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<
            dsh_experimental_forge::units::u075a::ChangeRequestSnapshot,
        > {
            unimplemented!("no test reads checks")
        }
        async fn commits(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<
            dsh_experimental_forge::units::u075a::ForgeCommitList,
        > {
            Ok(dsh_experimental_forge::units::u075a::ForgeCommitList {
                head_sha: String::new(),
                commits: Vec::new(),
                truncated: false,
            })
        }
        async fn compare(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _base: &str,
            _head: &str,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<String> {
            Ok(String::new())
        }
        async fn merge_base(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _base: &str,
            _head: &str,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<String> {
            Ok(String::new())
        }
        async fn viewed_files(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _head_sha: &str,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<
            dsh_experimental_forge::units::u075a::ForgeViewedFiles,
        > {
            unimplemented!("no test reads viewed marks")
        }
        async fn set_viewed(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _request: dsh_experimental_forge::units::u075a::ForgeViewedRequest,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> Option<dsh_experimental_forge::units::u075a::ForgeActionFailure> {
            None
        }
        async fn rerun_checks(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _request: dsh_experimental_forge::units::u075a::ForgeRerunRequest,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> Option<dsh_experimental_forge::units::u075a::ForgeActionFailure> {
            None
        }
        async fn request_reviews(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _request: dsh_experimental_forge::units::u075a::ForgeReviewersRequest,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> Option<dsh_experimental_forge::units::u075a::ForgeActionFailure> {
            None
        }
        async fn reviewer_candidates(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _query: &str,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<
            Vec<dsh_experimental_forge::units::u075a::ForgeReviewerCandidate>,
        > {
            Ok(Vec::new())
        }
        async fn update_branch(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _request: dsh_experimental_forge::units::u075a::BranchUpdateRequest,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> Option<dsh_experimental_forge::units::u075a::ForgeActionFailure> {
            None
        }
        async fn list_for_viewer(
            &self,
            _query: &dsh_experimental_forge::units::u075a::ForgeViewerQuery,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<
            dsh_experimental_forge::units::u075a::ForgeViewerList,
        > {
            unimplemented!("no test lists viewer rows")
        }
        async fn count_for_viewer(
            &self,
            _host: &str,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<
            std::collections::HashMap<
                dsh_experimental_forge::units::u075a::ForgeViewerFilter,
                u64,
            >,
        > {
            unimplemented!("no test counts viewer rows")
        }
        async fn read_description(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<
            dsh_experimental_forge::units::u075a::ChangeRequestDescription,
        > {
            unimplemented!("no test reads descriptions")
        }
        async fn submit_review(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _request: dsh_experimental_forge::units::u075a::ForgeReviewRequest,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeReviewResult {
            unimplemented!("no test submits reviews")
        }
        async fn read_review(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _head_sha: &str,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeRead<
            dsh_experimental_forge::units::u075a::ForgeReviewData,
        > {
            unimplemented!("no test reads reviews")
        }
        async fn write_review(
            &self,
            _reference: &dsh_experimental_forge::units::u075a::ChangeRequestRef,
            _write: dsh_experimental_forge::units::u075a::ForgeReviewWrite,
            _cancellation: dsh_experimental_forge::units::u075a::Cancellation,
        ) -> dsh_experimental_forge::units::u075a::ForgeReviewWriteResult {
            unimplemented!("no test writes reviews")
        }
    }
}
