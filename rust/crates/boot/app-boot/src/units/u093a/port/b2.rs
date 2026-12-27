//! Native factories for batch `port-b2`: prompt surfaces and skill providers.
//!
//! One factory per composed row. Each constructs the row's plugin from its
//! config value and the composition facts the row cannot derive itself, so the
//! row runs natively instead of mounting its legacy JavaScript module.
//!
//! This module is declared by the batch that owns the shared factory registry;
//! it compiles only once that declaration and the crate path dependencies it
//! needs are in place.

use std::path::PathBuf;
use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;

use dsh_connector_upstream_skills::plugin::UpstreamSkillsPlugin;
use dsh_context_file_reference_local::plugin::FileReferenceLocalPlugin;
use dsh_context_harness_dev_context::plugin::{
    HarnessDevContextPlugin, WebSurfaceUrl, WebSurfaceUrlService,
};
use dsh_deliverables_deliverable_file_references::plugin::DeliverableFileReferences;
use dsh_session_session_title_first_prompt_llm::plugin::{FirstPromptTitlePlugin, TitleLlmHost};
use dsh_session_working_directory::plugin::WorkingDirectoryPlugin;
use dsh_skill_skill_office::plugin::SkillOfficePlugin;

use crate::units::u093a::{NativeFactory, Registry, WebAppService};

/// Row names owned by this batch, in bundle order.
pub const ROW_PACKAGES: [&str; 7] = [
    "@deepseek-ai/dsh-session-title-first-prompt-llm",
    "@deepseek-ai/dsh-deliverable-file-references",
    "@deepseek-ai/dsh-harness-dev-context",
    "@deepseek-ai/dsh-file-reference-local",
    "@deepseek-ai/dsh-working-directory",
    "@deepseek-ai/dsh-upstream-skills",
    "@deepseek-ai/dsh-skill-office",
];

/// Composition facts these rows cannot read from their own config.
///
/// An absent fact leaves its row unregistered, so the row keeps resolving to
/// its legacy module instead of mounting a provider that cannot serve.
#[derive(Default)]
pub struct BatchOptions {
    /// The DSH installation root the checkout prompt surfaces describe. The
    /// oracle derives it from its own module location.
    pub source_root: Option<PathBuf>,
    /// The auxiliary title-request surfaces for the title provider row. The
    /// desktop host does not build the title plane the Web host builds, so the
    /// row stays on the legacy path until one is supplied.
    pub title_host: Option<Arc<dyn TitleLlmHost>>,
}

impl Clone for BatchOptions {
    fn clone(&self) -> Self {
        Self {
            source_root: self.source_root.clone(),
            title_host: self.title_host.clone(),
        }
    }
}

fn required<const N: usize>(services: [&str; N]) -> [String; N] {
    services.map(str::to_owned)
}

/// `@deepseek-ai/dsh-session-title-first-prompt-llm`
struct TitleFirstPromptFactory {
    required: [String; 3],
    host: Arc<dyn TitleLlmHost>,
}

impl NativeFactory for TitleFirstPromptFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(FirstPromptTitlePlugin::parse(
            config,
            self.host.clone(),
        )?))
    }
}

/// `@deepseek-ai/dsh-deliverable-file-references`
struct DeliverableFileReferencesFactory;

impl NativeFactory for DeliverableFileReferencesFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row declares no configuration schema and reads no field, so
        // evaluating `!!js` here would only pay bridge cost for a discarded
        // value.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(DeliverableFileReferences))
    }
}

/// `@deepseek-ai/dsh-harness-dev-context`
struct HarnessDevContextFactory {
    required: [String; 3],
    source_root: PathBuf,
}

impl NativeFactory for HarnessDevContextFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row reads no config; the checkout root is a composition fact.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(HarnessDevContextRow {
            source_root: self.source_root.clone(),
        }))
    }
}

/// The row's plugin, resolved against the composition's advertised Web GUI URL.
///
/// The oracle reads `ctx.webApp.getAdvertisedUrl()` from a service this crate
/// owns, so the adapter is built here, at apply time, and handed to the row
/// plugin whose sections and contexts stay owned by the same context.
struct HarnessDevContextRow {
    source_root: PathBuf,
}

#[async_trait]
impl Plugin for HarnessDevContextRow {
    fn name(&self) -> &'static str {
        "harness-dev-context"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let web_app = ctx
            .get::<WebAppService>("webApp")
            .ok_or_else(|| anyhow!("harness-dev-context: missing required service webApp"))?;
        let url: Arc<dyn WebSurfaceUrl> = Arc::new(AdvertisedWebAppUrl(web_app));
        let plugin = HarnessDevContextPlugin::new(self.source_root.clone()).with_web_surface(url);
        plugin.apply(ctx).await
    }
}

/// `webApp.getAdvertisedUrl()` over the composition's Web application service.
struct AdvertisedWebAppUrl(Arc<WebAppService>);

impl WebSurfaceUrl for AdvertisedWebAppUrl {
    fn advertised_url(&self) -> Result<String, String> {
        self.0.advertised_url()
    }
}

/// `@deepseek-ai/dsh-file-reference-local`
struct FileReferenceLocalFactory {
    required: [String; 4],
}

impl NativeFactory for FileReferenceLocalFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(FileReferenceLocalPlugin::parse(config)?))
    }
}

/// `@deepseek-ai/dsh-working-directory`
struct WorkingDirectoryFactory {
    required: [String; 2],
}

impl NativeFactory for WorkingDirectoryFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(WorkingDirectoryPlugin::parse(config)?))
    }
}

/// `@deepseek-ai/dsh-upstream-skills`
struct UpstreamSkillsFactory {
    required: [String; 1],
}

impl NativeFactory for UpstreamSkillsFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(UpstreamSkillsPlugin::parse(config, None)?))
    }
}

/// `@deepseek-ai/dsh-skill-office`
struct SkillOfficeFactory {
    required: [String; 1],
}

impl NativeFactory for SkillOfficeFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(SkillOfficePlugin::parse(config)?))
    }
}

/// Bind every row this batch ports and return the count.
///
/// Service lists mirror each oracle's `inject`; rows that read no config defer
/// `!!js` interpolation so a discarded value never starts the bridge. A row
/// whose composition fact is absent stays unregistered.
pub fn register_b2_factories(registry: &mut Registry, options: &BatchOptions) -> usize {
    let mut count = 1;
    registry.register_default(
        "@deepseek-ai/dsh-deliverable-file-references",
        Arc::new(DeliverableFileReferencesFactory),
    );
    if let Some(host) = options.title_host.clone() {
        registry.register_default(
            "@deepseek-ai/dsh-session-title-first-prompt-llm",
            Arc::new(TitleFirstPromptFactory {
                required: required(["sessionTitle", "llm", "sessions"]),
                host,
            }),
        );
        count += 1;
    }
    if let Some(source_root) = options.source_root.clone() {
        registry.register_default(
            "@deepseek-ai/dsh-harness-dev-context",
            Arc::new(HarnessDevContextFactory {
                required: required(["systemPrompt", "sessionProjections", "webApp"]),
                source_root,
            }),
        );
        count += 1;
    }
    registry.register_default(
        "@deepseek-ai/dsh-file-reference-local",
        Arc::new(FileReferenceLocalFactory {
            required: required(["systemPrompt", "agents", "workingDirectory", "tools"]),
        }),
    );
    registry.register_default(
        "@deepseek-ai/dsh-working-directory",
        Arc::new(WorkingDirectoryFactory {
            required: required(["systemPrompt", "agents"]),
        }),
    );
    registry.register_default(
        "@deepseek-ai/dsh-upstream-skills",
        Arc::new(UpstreamSkillsFactory {
            required: required(["skills"]),
        }),
    );
    registry.register_default(
        "@deepseek-ai/dsh-skill-office",
        Arc::new(SkillOfficeFactory {
            required: required(["skills"]),
        }),
    );
    count + 4
}

/// The service key the Web GUI URL is published under, for compositions that
/// prefer a provider over the direct adapter.
pub const WEB_SURFACE_URL_SERVICE: &str =
    dsh_context_harness_dev_context::plugin::WEB_SURFACE_URL_SERVICE;

/// Provide the advertised Web GUI URL for rows that inject it.
pub struct WebSurfaceUrlProvider(Arc<dyn WebSurfaceUrl>);

#[async_trait]
impl Plugin for WebSurfaceUrlProvider {
    fn name(&self) -> &'static str {
        "harness-dev-context.web-surface-url"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide(
            WEB_SURFACE_URL_SERVICE,
            Arc::new(WebSurfaceUrlService(Arc::clone(&self.0))),
        )?;
        Ok(())
    }
}
