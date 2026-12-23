//! The `client-ui-forge` row's composition surface.
//!
//! Port of `packages/experimental/client-ui-forge/src/index.ts`: the row is the
//! `forgePanel` Remote service (`ForgePanelController`) whose `Service.init`
//! validates the controller configuration and registers the `forgeWorktree`
//! Session projection through `sessionProjections`. The browser half registers
//! the panel's slot contributions (`src/client/mount.ts`), which the native
//! shell installs from [`CLIENT_MOUNT_SEQUENCE`].
//!
//! This module owns exactly that registration: configuration, the projection,
//! and the surface descriptor the native shell reads. The controller's Remote
//! methods are listed in [`REMOTE_METHODS`] and are **not** served by this
//! plugin; a profile that mounts the forge WebView UI must keep the legacy row
//! until the Remote surface is ported.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;

use crate::units::u044::types::Config;
use crate::units::u054a::projection::{
    FORGE_PROJECTIONS_SERVICE, WorktreeProjection, WorktreeProjectionService,
    WORKTREE_PROJECTION_KEY,
};
use crate::units::u054a::validation::validate_config;
use crate::units::u067c::plugin::CLIENT_MOUNT_SEQUENCE;

/// Plugin identity used in loader diagnostics.
pub const NAME: &str = "forge-panel";

/// The Remote service this row owns.
pub const SERVICE_NAME: &str = "forgePanel";

/// Services the row injects, matching `ForgePanelController.inject`.
pub const INJECT: [&str; 9] = [
    "forge",
    "forgeSession",
    "sessionProjections",
    "workingDirectory",
    "fs",
    "subprocess",
    "sandbox",
    "sandboxPolicy",
    "agents",
];

/// Service key the native shell reads [`ForgePanelSurface`] under.
pub const FORGE_PANEL_SURFACE_SERVICE: &str = "forgePanelSurface";

/// The `@Remote` methods `ForgePanelController` serves, in declaration order.
///
/// The native plugin registers configuration, the projection, and the client
/// surface; every method below still belongs to the legacy Host module.
pub const REMOTE_METHODS: [&str; 57] = [
    "follow",
    "changeRequestStates",
    "reviewLists",
    "reviewCount",
    "reviewRefresh",
    "reviewPoll",
    "reviewChangeRequest",
    "reviewDescription",
    "reviewChecks",
    "reviewThreads",
    "reviewThreadWrite",
    "reviewSubmit",
    "reviewDiff",
    "reviewCommits",
    "reviewText",
    "reviewViewed",
    "reviewSetViewed",
    "reviewMarkReady",
    "reviewMerge",
    "reviewRerunChecks",
    "reviewRequestReviews",
    "reviewReviewerCandidates",
    "reviewUpdateBranch",
    "reviewStage",
    "worktreeCleanup",
    "worktreeBases",
    "diffBases",
    "track",
    "dismiss",
    "refresh",
    "revisit",
    "localDiff",
    "localCommits",
    "localText",
    "changeRequestChecks",
    "changeRequestCommits",
    "changeRequestDiff",
    "changeRequestText",
    "extensions",
    "changesLens",
    "changeRequestViewed",
    "setFileViewed",
    "changeRequestReview",
    "submitReview",
    "changeRequestReviewWrite",
    "markReady",
    "merge",
    "rerunChecks",
    "requestReviews",
    "reviewerCandidates",
    "updateBranch",
    "requestWorktree",
    "cancelWorktree",
    "stopCreation",
    "retryWorktree",
    "restoreWorktree",
    "continueInProject",
];

/// What the native shell reads about this row: its service, configuration,
/// client slot contributions, projection, and the Remote surface still owed.
pub struct ForgePanelSurface {
    pub service: &'static str,
    pub config: Config,
    pub client_mounts: &'static [&'static str],
    pub projection: &'static str,
    pub remote_methods: &'static [&'static str],
}

/// The row's plugin: one validated configuration and one projection registration.
pub struct ForgePanelPlugin {
    config: Config,
}

impl ForgePanelPlugin {
    /// Resolve one composed row's config through the schema defaults, then apply
    /// the controller's validation exactly as its constructor does.
    pub fn parse(config: Value) -> Result<Self> {
        let config: Config = serde_json::from_value(config)
            .map_err(|error| anyhow!("forge-panel: {error}"))?;
        Self::new(config)
    }

    pub fn new(config: Config) -> Result<Self> {
        validate_config(&config).map_err(|error| anyhow!("{error}"))?;
        Ok(Self { config })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The surface descriptor this row publishes for the native shell.
    pub fn surface(&self) -> ForgePanelSurface {
        ForgePanelSurface {
            service: SERVICE_NAME,
            config: self.config.clone(),
            client_mounts: CLIENT_MOUNT_SEQUENCE,
            projection: WORKTREE_PROJECTION_KEY,
            remote_methods: &REMOTE_METHODS,
        }
    }
}

#[async_trait]
impl Plugin for ForgePanelPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = ctx
            .get::<WorktreeProjectionService>(FORGE_PROJECTIONS_SERVICE)
            .ok_or_else(|| {
                anyhow!("{NAME} requires injected service {FORGE_PROJECTIONS_SERVICE}")
            })?;
        let withdrawal = registry
            .0
            .register_worktree_projection(WorktreeProjection)
            .map_err(|error| anyhow!("{NAME}: {error}"))?;
        ctx.effect(move || async move {
            withdrawal.withdraw();
        })?;
        ctx.provide_dynamic(FORGE_PANEL_SURFACE_SERVICE, Arc::new(self.surface()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Mutex;

    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;

    use crate::units::u054a::projection::{
        ProjectionWithdrawal, WorktreeProjection, WorktreeProjectionRegistry,
    };

    /// Records registrations and withdrawals so the test can observe the effect lifetime.
    #[derive(Default)]
    struct RegistryFixture {
        registered: Mutex<Vec<&'static str>>,
        withdrawn: Arc<Mutex<Vec<&'static str>>>,
    }

    impl WorktreeProjectionRegistry for RegistryFixture {
        fn register_worktree_projection(
            &self,
            projection: WorktreeProjection,
        ) -> std::result::Result<ProjectionWithdrawal, String> {
            self.registered
                .lock()
                .expect("fixture registrations poisoned")
                .push(projection.key());
            let withdrawn = Arc::clone(&self.withdrawn);
            Ok(ProjectionWithdrawal::new(move || {
                withdrawn
                    .lock()
                    .expect("fixture withdrawals poisoned")
                    .push("forgeWorktree");
            }))
        }
    }

    struct Service<T: Send + Sync + 'static> {
        value: Arc<T>,
    }

    #[async_trait]
    impl<T: Send + Sync + 'static> Plugin for Service<T> {
        fn name(&self) -> &'static str {
            "fixture"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide_dynamic(FORGE_PROJECTIONS_SERVICE, Arc::clone(&self.value))?;
            Ok(())
        }
    }

    fn mount(plugin: &ForgePanelPlugin) -> (Runtime, Arc<RegistryFixture>) {
        let fixture = Arc::new(RegistryFixture::default());
        let mut runtime = Runtime::new();
        dsh_prelude::futures::executor::block_on(async {
            runtime
                .mount(&Service {
                    value: Arc::new(WorktreeProjectionService(Arc::clone(&fixture) as Arc<dyn WorktreeProjectionRegistry>)),
                })
                .await
                .expect("projection lane mounts");
            runtime.mount(plugin).await.expect("the row mounts");
        });
        (runtime, fixture)
    }

    #[test]
    fn parse_applies_defaults_and_the_constructor_checks() {
        let plugin = ForgePanelPlugin::parse(json!({})).expect("defaults");
        assert_eq!(plugin.config(), &Config::default());
        assert_eq!(plugin.config().max_commits, 250);
        assert_eq!(
            ForgePanelPlugin::parse(json!({"gitCommand": "  "}))
                .err()
                .expect("blank git command")
                .to_string(),
            "forge-panel: gitCommand must not be empty"
        );
        assert_eq!(
            ForgePanelPlugin::parse(json!({"worktreePrefix": "-bad"}))
                .err()
                .expect("invalid prefix")
                .to_string(),
            "forge-panel: worktreePrefix must start a valid Git branch name"
        );
    }

    #[tokio::test]
    async fn apply_registers_the_worktree_projection_and_publishes_the_surface() {
        let plugin = ForgePanelPlugin::new(Config::default()).expect("defaults");
        let (runtime, fixture) = mount(&plugin);
        assert_eq!(
            fixture
                .registered
                .lock()
                .expect("fixture registrations poisoned")
                .as_slice(),
            ["forgeWorktree"]
        );
        let surface = runtime
            .get::<ForgePanelSurface>(FORGE_PANEL_SURFACE_SERVICE)
            .expect("surface published");
        assert_eq!(surface.service, "forgePanel");
        assert_eq!(surface.projection, "forgeWorktree");
        assert_eq!(surface.client_mounts, CLIENT_MOUNT_SEQUENCE);
        assert_eq!(surface.remote_methods.len(), 57);
        assert!(surface.remote_methods.contains(&"follow"));
        assert!(surface.remote_methods.contains(&"localDiff"));
        runtime.shutdown().await;
        assert_eq!(
            fixture
                .withdrawn
                .lock()
                .expect("fixture withdrawals poisoned")
                .as_slice(),
            ["forgeWorktree"]
        );
    }

    #[tokio::test]
    async fn a_missing_projection_lane_fails_loud() {
        let mut runtime = Runtime::new();
        let failure = runtime
            .mount(&ForgePanelPlugin::new(Config::default()).expect("defaults"))
            .await
            .expect_err("no projection lane");
        assert!(
            format!("{failure:#}").contains(FORGE_PROJECTIONS_SERVICE),
            "{failure:#}"
        );
    }
}
