use std::path::Path;
use std::sync::Arc;

use dsh_api_session_controller::units::u002::wire::{SkillEntry, SkillListValue};
use dsh_prelude::async_trait;
use dsh_skill_skill::units::u031c as registry;
use dsh_skill_skill_filesystem::units::u040b as filesystem;
use dsh_skill_skill_office::units::u028c as office;

/// Oracle rank of bundled skill contributions (`BUNDLED_SKILL_RANK`).
const BUNDLED_SKILL_RANK: i64 = 600;

/// Dynamic catalog JSON producers for the recommendation skills. Each closure
/// re-reads the live bundle projection so a `get` reflects the profile at
/// load time, exactly like the oracle's per-load `listBundles` call.
#[derive(Clone)]
pub(crate) struct RecommendationCatalogs {
    /// Eligible official optional bundles, JSON-array encoded.
    pub official_plugins: Arc<dyn Fn() -> String + Send + Sync>,
    /// Every official bundle, JSON-array encoded.
    pub personalized_pages: Arc<dyn Fn() -> String + Send + Sync>,
}

pub(crate) struct BrowserSkills {
    registry: Arc<registry::SkillRegistry>,
    filesystem: registry::SkillRegistrationDisposer,
    office: registry::SkillRegistrationDisposer,
    official_plugins: registry::SkillRegistrationDisposer,
    personalized_pages: registry::SkillRegistrationDisposer,
    badge: Option<registry::SkillRegistrationDisposer>,
    last_complete: std::sync::Mutex<Vec<SkillEntry>>,
}

impl BrowserSkills {
    pub(crate) fn new(
        bundled_dir: &Path,
        office_dir: &Path,
        catalogs: RecommendationCatalogs,
    ) -> Result<Self, String> {
        let registry =
            registry::SkillRegistry::new(Default::default(), Arc::new(TracingSkillLogger));
        let config = filesystem::Config {
            bundled_skill_dir: Some(bundled_dir.to_string_lossy().into_owned()),
            ..Default::default()
        };
        let filesystem = registry
            .register_provider(None, move |control| {
                let lifecycle = filesystem::AbortController::new();
                let signal = control.signal.clone();
                let control = control.clone();
                let provider = filesystem::FileSystemSkillProvider::new(
                    filesystem::SkillProviderControl::new(lifecycle.signal(), move || {
                        control.invalidate()
                    }),
                    config,
                )
                .expect("default filesystem skill provider configuration is valid");
                tokio::spawn(async move {
                    signal.wait().await;
                    lifecycle.abort();
                });
                Arc::new(FilesystemProvider(provider))
            })
            .map_err(|error| error.to_string())?;
        let office_config = office::Config {
            asset_root: Some(office_dir.to_string_lossy().into_owned()),
            python_environment: None,
        }
        .resolve()
        .map_err(|error| error.message())?;
        let office = registry
            .register_provider(None, move |control| {
                let control = control.clone();
                let provider = office::OfficeSkillProvider::with_sinks(
                    office_config,
                    None,
                    Some(Arc::new(move || control.invalidate())),
                )
                .expect("office skill provider configuration is valid");
                Arc::new(OfficeProvider(provider))
            })
            .map_err(|error| error.to_string())?;
        let official_catalogs = catalogs.clone();
        let official_plugins = registry
            .register_provider(None, move |_control| {
                Arc::new(RecommendationSkillProvider {
                    skill: RecommendationSkill::OfficialPlugins,
                    catalogs: official_catalogs.clone(),
                })
            })
            .map_err(|error| error.to_string())?;
        let personalized_pages = registry
            .register_provider(None, move |_control| {
                Arc::new(RecommendationSkillProvider {
                    skill: RecommendationSkill::PersonalizedPages,
                    catalogs: catalogs.clone(),
                })
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            registry,
            filesystem,
            office,
            official_plugins,
            personalized_pages,
            badge: None,
            last_complete: std::sync::Mutex::new(Vec::new()),
        })
    }

    /// Register the oracle's `dsh-badge` provider (`@deepseek-ai/dsh-skill-badge`)
    /// over the materialized resource directory. It contributes its one skill
    /// only while `enabled` holds, which the host wires to the badge bundle's
    /// selection: the oracle's default composition has no `skill-badge` row.
    pub(crate) fn with_badge(
        mut self,
        resource_dir: &Path,
        enabled: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<Self, String> {
        let provider = Arc::new(BadgeSkillProvider::new(resource_dir, enabled));
        self.badge = Some(
            self.registry
                .register_provider(None, move |_control| provider.clone())
                .map_err(|error| error.to_string())?,
        );
        Ok(self)
    }

    pub(crate) fn registry(&self) -> Arc<registry::SkillRegistry> {
        self.registry.clone()
    }

    pub(crate) async fn list(&self, cwd: String) -> Result<SkillListValue, registry::SkillError> {
        let snapshot = self
            .registry
            .snapshot(&registry::SkillViewOptions {
                cwd: Some(cwd),
                ..Default::default()
            })
            .await?;
        let current: Vec<SkillEntry> = snapshot
            .skills
            .into_iter()
            .filter(|row| row.invocation.user_invocable)
            .map(|row| SkillEntry {
                path: row.path,
                name: row.name,
                description: row.description,
                when_to_use: row.when_to_use,
                model_invocable: row.invocation.model_invocable,
            })
            .collect();
        let mut last_complete = self
            .last_complete
            .lock()
            .expect("browser skill cache poisoned");
        let skills = if snapshot.complete {
            *last_complete = current.clone();
            current
        } else {
            // Incomplete provider observations are transient discovery states,
            // not authoritative removals. Keep rows from the last complete
            // catalog visible while unioning whatever the transient pass did
            // discover, so cold-start slash rows are stable-monotonic.
            let mut merged = last_complete.clone();
            for row in current {
                if !merged.iter().any(|existing| existing.name == row.name) {
                    merged.push(row);
                }
            }
            merged.sort_by(|left, right| left.name.cmp(&right.name));
            merged
        };
        Ok(SkillListValue { skills })
    }
}

impl Drop for BrowserSkills {
    fn drop(&mut self) {
        self.personalized_pages.dispose();
        self.official_plugins.dispose();
        self.office.dispose();
        self.filesystem.dispose();
    }
}

// ---------------------------------------------------------------------------
// Composition office provider: the oracle publishes `office` through the
// `skill-office` plug-in's `dsh-office` provider, so the summary carries no
// filesystem `path` and the loaded body gains the Python-environment section.
// ---------------------------------------------------------------------------

struct OfficeProvider(office::OfficeSkillProvider);

fn office_error(error: office::SkillOfficeError) -> registry::SkillError {
    registry::SkillError::new(error.message(), registry::SkillErrorCode::SkillReadFailed)
}

#[async_trait]
impl registry::SkillProvider for OfficeProvider {
    fn name(&self) -> &str {
        office::PROVIDER_NAME
    }

    async fn list(
        &self,
        _options: &registry::SkillLookupOptions,
    ) -> Result<registry::SkillProviderObservation, registry::SkillError> {
        let catalog = self
            .0
            .list(office::SkillLookupOptions { signal: None })
            .await
            .map_err(office_error)?;
        Ok(registry::SkillProviderObservation {
            complete: catalog.complete,
            candidates: catalog
                .candidates
                .iter()
                .map(|candidate| registry::SkillCandidate {
                    summary: registry::SkillSummary {
                        path: candidate.path.clone(),
                        name: candidate.name.clone(),
                        description: candidate.description.clone(),
                        when_to_use: candidate.when_to_use.clone(),
                        invocation: registry::SkillInvocationPolicy {
                            model_invocable: candidate.invocation.model_invocable,
                            user_invocable: candidate.invocation.user_invocable,
                        },
                        source: candidate.source.clone(),
                        provider: candidate.provider.clone(),
                        resource_base: candidate.resource_base.as_ref().map(|base| match base {
                            office::SkillResourceBase::Directory { path } => {
                                registry::SkillResourceBase::Directory { path: path.clone() }
                            }
                        }),
                    },
                    rank: i64::from(candidate.rank),
                    locator: Arc::new(candidate.clone()),
                    metadata: None,
                })
                .collect(),
        })
    }

    async fn get(
        &self,
        candidate: &registry::SkillCandidate,
        _options: &registry::SkillLookupOptions,
    ) -> Result<Option<registry::SkillDefinition>, registry::SkillError> {
        let candidate = candidate
            .locator
            .downcast_ref::<office::SkillCandidate>()
            .ok_or_else(|| {
                registry::SkillError::new(
                    "invalid office skill locator",
                    registry::SkillErrorCode::SkillInvalidDefinition,
                )
            })?;
        self.0
            .get(candidate, office::SkillLookupOptions { signal: None })
            .await
            .map_err(office_error)
            .map(|loaded| {
                loaded.map(|row| registry::SkillDefinition {
                    summary: registry::SkillSummary {
                        path: row.path,
                        name: row.name,
                        description: row.description,
                        when_to_use: row.when_to_use,
                        invocation: registry::SkillInvocationPolicy {
                            model_invocable: row.invocation.model_invocable,
                            user_invocable: row.invocation.user_invocable,
                        },
                        source: row.source,
                        provider: row.provider,
                        resource_base: row.resource_base.map(|base| match base {
                            office::SkillResourceBase::Directory { path } => {
                                registry::SkillResourceBase::Directory { path }
                            }
                        }),
                    },
                    content: row.content,
                    metadata: None,
                })
            })
    }
}

struct TracingSkillLogger;

impl registry::SkillLogger for TracingSkillLogger {
    fn warn(&self, message: &str) {
        tracing::warn!("{message}");
    }
}

struct FilesystemProvider(Arc<filesystem::FileSystemSkillProvider>);

fn summary(row: filesystem::SkillSummary) -> registry::SkillSummary {
    registry::SkillSummary {
        path: row.path,
        name: row.name,
        description: row.description,
        when_to_use: row.when_to_use,
        invocation: registry::SkillInvocationPolicy {
            model_invocable: row.invocation.model_invocable,
            user_invocable: row.invocation.user_invocable,
        },
        source: row.source,
        provider: row.provider,
        resource_base: row.resource_base.map(|base| match base {
            filesystem::SkillResourceBase::Directory { path } => {
                registry::SkillResourceBase::Directory { path }
            }
            filesystem::SkillResourceBase::Url { url } => registry::SkillResourceBase::Url { url },
            filesystem::SkillResourceBase::Opaque { description } => {
                registry::SkillResourceBase::Opaque { description }
            }
        }),
    }
}

fn read_error(error: filesystem::SkillFilesystemError) -> registry::SkillError {
    registry::SkillError::new(error.to_string(), registry::SkillErrorCode::SkillReadFailed)
}

#[async_trait]
impl registry::SkillProvider for FilesystemProvider {
    fn name(&self) -> &str {
        filesystem::SkillProvider::name(self.0.as_ref())
    }

    async fn list(
        &self,
        options: &registry::SkillLookupOptions,
    ) -> Result<registry::SkillProviderObservation, registry::SkillError> {
        let output = self
            .0
            .list(filesystem::SkillLookupOptions {
                cwd: options.cwd.clone(),
                signal: None,
            })
            .await
            .map_err(read_error)?;
        Ok(registry::SkillProviderObservation {
            complete: output.complete(),
            candidates: output
                .candidates()
                .iter()
                .map(|candidate| registry::SkillCandidate {
                    summary: summary(candidate.summary.clone()),
                    rank: i64::from(candidate.rank),
                    locator: Arc::new(candidate.clone()),
                    metadata: candidate
                        .metadata
                        .clone()
                        .map(|data| Arc::new(data.into_iter().collect())),
                })
                .collect(),
        })
    }

    async fn get(
        &self,
        candidate: &registry::SkillCandidate,
        options: &registry::SkillLookupOptions,
    ) -> Result<Option<registry::SkillDefinition>, registry::SkillError> {
        let candidate = candidate
            .locator
            .downcast_ref::<filesystem::SkillCandidate>()
            .ok_or_else(|| {
                registry::SkillError::new(
                    "invalid filesystem skill locator",
                    registry::SkillErrorCode::SkillInvalidDefinition,
                )
            })?;
        self.0
            .get(
                candidate,
                filesystem::SkillLookupOptions {
                    cwd: options.cwd.clone(),
                    signal: None,
                },
            )
            .await
            .map_err(read_error)
            .map(|loaded| {
                loaded.map(|row| registry::SkillDefinition {
                    summary: summary(row.summary),
                    content: row.content,
                    metadata: row.metadata.map(|data| data.into_iter().collect()),
                })
            })
    }
}

// ---------------------------------------------------------------------------
// Oracle recommendation skills: `official-plugins` and `personalized-pages`
// are runtime-registered bundled skills whose instruction bodies splice the
// live bundle catalog in at load time.
// ---------------------------------------------------------------------------

const OFFICIAL_PLUGINS_DESCRIPTION: &str = "Check DSH\u{2019}s optional plugins when the user asks how to do or use something in this app, whether it can, or says a capability is missing or should change: tools, input, thinking or title display, terminals, worktrees, agent teams, desktop control, automation, access, approvals, badges or signatures, plugins or plugin sources. Not a request to develop DSH, even in its own repository: load before reading files or source. Not for ordinary tasks, quoted wishes or declined offers.";

const PERSONALIZED_PAGES_DESCRIPTION: &str = "Plan an optional page or small tool when the user asks for a page, tab, panel, tool or interface in this app (even for one-off use), wants something to keep, revisit or update later, will keep changing data in your answer, or wants a live view of this app\u{2019}s own data (Sessions, tasks, logs, workspace). Load this before reading any files or source; it says how to submit the proposal. Not for requested files or code, ordinary answers, existing-feature questions, quoted wishes or declined offers.";

fn recommendation_summary(name: &str, description: &str, provider: &str) -> registry::SkillSummary {
    registry::SkillSummary {
        path: None,
        name: name.to_owned(),
        description: description.to_owned(),
        when_to_use: None,
        invocation: registry::SkillInvocationPolicy {
            model_invocable: true,
            user_invocable: false,
        },
        source: "bundled".to_owned(),
        provider: provider.to_owned(),
        resource_base: None,
    }
}

fn recommendation_candidate(
    name: &str,
    description: &str,
    provider: &str,
) -> registry::SkillCandidate {
    registry::SkillCandidate {
        summary: recommendation_summary(name, description, provider),
        rank: BUNDLED_SKILL_RANK,
        locator: Arc::new(name.to_owned()),
        metadata: None,
    }
}

#[derive(Clone, Copy)]
enum RecommendationSkill {
    OfficialPlugins,
    PersonalizedPages,
}

impl RecommendationSkill {
    fn name(self) -> &'static str {
        match self {
            Self::OfficialPlugins => "official-plugins",
            Self::PersonalizedPages => "personalized-pages",
        }
    }

    fn provider(self) -> &'static str {
        match self {
            Self::OfficialPlugins => "dsh-official-plugins",
            Self::PersonalizedPages => "dsh-personalized-pages",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::OfficialPlugins => OFFICIAL_PLUGINS_DESCRIPTION,
            Self::PersonalizedPages => PERSONALIZED_PAGES_DESCRIPTION,
        }
    }
}

struct RecommendationSkillProvider {
    skill: RecommendationSkill,
    catalogs: RecommendationCatalogs,
}

fn recommendation_content(name: &str, catalogs: &RecommendationCatalogs) -> Option<String> {
    crate::skill_assets::SKILL_ASSETS
        .iter()
        .find(|(relative, _)| *relative == format!("{name}.md"))
        .map(|(_, policy)| match name {
            "official-plugins" => {
                format!(
                    "{policy}\n## Official plugins\n\n{}",
                    (catalogs.official_plugins)()
                )
            }
            _ => format!(
                "{policy}\n## Existing capabilities to check against this page plan\n\n{}",
                (catalogs.personalized_pages)()
            ),
        })
}

#[async_trait]
impl registry::SkillProvider for RecommendationSkillProvider {
    fn name(&self) -> &str {
        self.skill.provider()
    }

    async fn list(
        &self,
        _options: &registry::SkillLookupOptions,
    ) -> Result<registry::SkillProviderObservation, registry::SkillError> {
        Ok(registry::SkillProviderObservation {
            complete: true,
            candidates: vec![recommendation_candidate(
                self.skill.name(),
                self.skill.description(),
                self.skill.provider(),
            )],
        })
    }

    async fn get(
        &self,
        candidate: &registry::SkillCandidate,
        _options: &registry::SkillLookupOptions,
    ) -> Result<Option<registry::SkillDefinition>, registry::SkillError> {
        let name = candidate.summary.name.clone();
        let Some(content) = recommendation_content(&name, &self.catalogs) else {
            return Ok(None);
        };
        Ok(Some(registry::SkillDefinition {
            summary: candidate.summary.clone(),
            content,
            metadata: None,
        }))
    }
}

// ---------------------------------------------------------------------------
// Oracle `dsh-badge` provider (`packages/experimental/skill-badge/src/index.ts`):
// one bundled skill whose body and PNG live in a resource directory.
// ---------------------------------------------------------------------------

use dsh_experimental_skill_badge::units::u076a as badge;

/// Bundle whose profile patch inserts the `skill-badge` row.
pub(crate) const BADGE_BUNDLE: &str = "@deepseek-ai/dsh-experimental-badge-skill-bundle";

/// The bundled `dsh-badge` provider over its materialized resource directory.
struct BadgeSkillProvider {
    /// Directory path with the trailing separator `fileURLToPath` keeps.
    resource_dir: String,
    enabled: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl BadgeSkillProvider {
    fn new(resource_dir: &Path, enabled: Arc<dyn Fn() -> bool + Send + Sync>) -> Self {
        let mut resource_dir = resource_dir.to_string_lossy().into_owned();
        if !resource_dir.ends_with(std::path::MAIN_SEPARATOR) {
            resource_dir.push(std::path::MAIN_SEPARATOR);
        }
        Self {
            resource_dir,
            enabled,
        }
    }

    fn summary(&self) -> registry::SkillSummary {
        registry::SkillSummary {
            path: None,
            name: badge::PROVIDER_NAME.to_owned(),
            description: badge::DESCRIPTION.to_owned(),
            when_to_use: None,
            invocation: registry::SkillInvocationPolicy {
                model_invocable: true,
                user_invocable: true,
            },
            source: "bundled".to_owned(),
            provider: badge::PROVIDER_NAME.to_owned(),
            resource_base: Some(registry::SkillResourceBase::Directory {
                path: self.resource_dir.clone(),
            }),
        }
    }
}

#[async_trait]
impl registry::SkillProvider for BadgeSkillProvider {
    fn name(&self) -> &str {
        badge::PROVIDER_NAME
    }

    async fn list(
        &self,
        _options: &registry::SkillLookupOptions,
    ) -> Result<registry::SkillProviderObservation, registry::SkillError> {
        let candidates = if (self.enabled)() {
            vec![registry::SkillCandidate {
                summary: self.summary(),
                rank: i64::from(badge::BUNDLED_SKILL_RANK),
                locator: Arc::new(badge::PROVIDER_NAME.to_owned()),
                metadata: None,
            }]
        } else {
            Vec::new()
        };
        Ok(registry::SkillProviderObservation {
            complete: true,
            candidates,
        })
    }

    async fn get(
        &self,
        _candidate: &registry::SkillCandidate,
        _options: &registry::SkillLookupOptions,
    ) -> Result<Option<registry::SkillDefinition>, registry::SkillError> {
        if !(self.enabled)() {
            return Ok(None);
        }
        Ok(Some(registry::SkillDefinition {
            summary: self.summary(),
            content: badge::SKILL_BODY.to_owned(),
            metadata: None,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the badge bundle selected, `dsh-badge` reaches both the human and
    /// the model catalog with the oracle's summary, body and resource
    /// directory (holding the PNG the skill names); unselected, it is absent.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_badge_skill_follows_the_bundle_selection() {
        let root = std::env::temp_dir().join(format!("dsh-badge-skill-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("root");
        let materialized =
            crate::skill_assets::materialize_skill_assets(&root).expect("materialize");
        assert_eq!(
            std::fs::read(materialized.badge.join("dsh-badge.png")).expect("png"),
            badge::BADGE_PNG
        );
        assert!(
            !materialized.bundled.join("dsh-badge").exists(),
            "the badge stays out of the filesystem-scanned root"
        );
        let catalogs = RecommendationCatalogs {
            official_plugins: Arc::new(|| "[]".to_owned()),
            personalized_pages: Arc::new(|| "[]".to_owned()),
        };
        let catalog = |selected: bool| {
            BrowserSkills::new(&materialized.bundled, &materialized.office, catalogs.clone())
                .expect("browser skills")
                .with_badge(&materialized.badge, Arc::new(move || selected))
                .expect("badge provider")
        };
        let cwd = root.to_string_lossy().into_owned();
        let names = |catalog: &SkillListValue| {
            catalog.skills.iter().map(|row| row.name.clone()).collect::<Vec<_>>()
        };
        let options = registry::SkillViewOptions {
            cwd: Some(cwd.clone()),
            ..Default::default()
        };

        let unselected = catalog(false);
        let off = unselected.list(cwd.clone()).await.expect("list");
        assert!(!names(&off).contains(&"dsh-badge".to_owned()), "{:?}", names(&off));
        assert!(
            unselected
                .registry()
                .get("dsh-badge", &options)
                .await
                .expect("get")
                .is_none()
        );

        let skills = catalog(true);
        let on = skills.list(cwd.clone()).await.expect("list");
        let row = on
            .skills
            .iter()
            .find(|row| row.name == "dsh-badge")
            .unwrap_or_else(|| panic!("dsh-badge missing: {:?}", names(&on)));
        assert_eq!(row.description, badge::DESCRIPTION);
        assert!(row.model_invocable);

        let loaded = skills
            .registry()
            .get("dsh-badge", &options)
            .await
            .expect("get")
            .expect("dsh-badge loads");
        assert_eq!(loaded.content, badge::SKILL_BODY);
        assert_eq!(loaded.summary.provider, "dsh-badge");
        assert_eq!(loaded.summary.source, "bundled");
        let Some(registry::SkillResourceBase::Directory { path }) = &loaded.summary.resource_base
        else {
            panic!("resource base: {:?}", loaded.summary.resource_base);
        };
        assert!(Path::new(path).join("dsh-badge.png").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn materialized_bundled_catalog_lists_embedded_skills() {
        let root = std::env::temp_dir().join(format!("dsh-skills-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let references = root.join("bundled-skills/computer-use/references");
        std::fs::create_dir_all(&references).expect("root");
        std::fs::write(references.join("blender.md"), "an earlier release").expect("stale");
        let materialized =
            crate::skill_assets::materialize_skill_assets(&root).expect("materialize");
        assert!(!references.join("blender.md").exists());
        assert!(references.join("3d.md").is_file());
        assert!(materialized.bundled.join("dsh-doc/SKILL.md").is_file());
        assert!(materialized.bundled.join("computer-use/SKILL.md").is_file());
        assert!(materialized.bundled.join("computer-use/references/3d-people.md").is_file());
        assert!(materialized.bundled.join("computer-use/references/3d-skin.md").is_file());
        assert!(materialized.office.join("office/SKILL.md").is_file());
        assert!(
            !materialized.bundled.join("office").exists(),
            "office must stay out of the filesystem-scanned bundled root"
        );
        let catalogs = RecommendationCatalogs {
            official_plugins: Arc::new(|| "[]".to_owned()),
            personalized_pages: Arc::new(|| "[]".to_owned()),
        };
        let skills = BrowserSkills::new(&materialized.bundled, &materialized.office, catalogs)
            .expect("browser skills");
        let catalog = skills
            .list(root.to_string_lossy().into_owned())
            .await
            .expect("list");
        let names = catalog
            .skills
            .iter()
            .map(|row| row.name.clone())
            .collect::<Vec<_>>();
        assert!(names.contains(&"dsh-doc".to_owned()), "names: {names:?}");
        assert!(
            names.contains(&"computer-use".to_owned()),
            "names: {names:?}"
        );
        assert!(names.contains(&"office".to_owned()), "names: {names:?}");
        assert!(
            !names.contains(&"official-plugins".to_owned())
                && !names.contains(&"personalized-pages".to_owned()),
            "model-only skills must not reach the human catalog: {names:?}"
        );
        // The model-invocation path still loads the runtime recommendation
        // skills with their dynamic catalog splice.
        let loaded = skills
            .registry()
            .get(
                "official-plugins",
                &registry::SkillViewOptions {
                    cwd: Some(root.to_string_lossy().into_owned()),
                    ..Default::default()
                },
            )
            .await
            .expect("get official-plugins")
            .expect("official-plugins definition");
        assert!(loaded.content.contains("## Official plugins"));
        assert!(!loaded.summary.invocation.user_invocable);
        assert!(loaded.summary.invocation.model_invocable);
        assert_eq!(loaded.summary.provider, "dsh-official-plugins");
        assert_eq!(loaded.summary.source, "bundled");
        // The office skill publishes through the composition's `dsh-office`
        // provider exactly like the oracle: no filesystem `path` on the
        // summary, and the loaded body ends in the Python-environment section.
        let office_row = catalog
            .skills
            .iter()
            .find(|row| row.name == "office")
            .expect("office row");
        assert!(
            office_row.path.is_none(),
            "oracle office summaries carry no path: {:?}",
            office_row.path
        );
        let office = skills
            .registry()
            .get(
                "office",
                &registry::SkillViewOptions {
                    cwd: Some(root.to_string_lossy().into_owned()),
                    ..Default::default()
                },
            )
            .await
            .expect("get office")
            .expect("office definition");
        assert_eq!(office.summary.provider, "dsh-office");
        assert_eq!(office.summary.source, "bundled");
        assert!(office.summary.path.is_none());
        assert!(office.summary.invocation.user_invocable);
        assert!(office.summary.invocation.model_invocable);
        assert!(
            office.content.contains("## Python environment"),
            "office body must end in the Python-environment section"
        );
        assert!(
            office.content.contains("load_workspace_dependencies"),
            "default python environment is workspace-dependencies"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn model_catalog_lists_both_recommendation_skills() {
        let root = std::env::temp_dir().join(format!("dsh-skills-model-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("root");
        let materialized =
            crate::skill_assets::materialize_skill_assets(&root).expect("materialize");
        let catalogs = RecommendationCatalogs {
            official_plugins: Arc::new(|| "[]".to_owned()),
            personalized_pages: Arc::new(|| "[]".to_owned()),
        };
        let skills = BrowserSkills::new(&materialized.bundled, &materialized.office, catalogs)
            .expect("browser skills");
        let snapshot = skills
            .registry()
            .snapshot(&registry::SkillViewOptions {
                cwd: Some(root.to_string_lossy().into_owned()),
                ..Default::default()
            })
            .await
            .expect("snapshot");
        let names = snapshot
            .skills
            .iter()
            .filter(|skill| registry::is_model_invocable(&skill.invocation))
            .map(|skill| skill.name.clone())
            .collect::<Vec<_>>();
        assert!(names.contains(&"official-plugins".to_owned()), "names: {names:?}");
        assert!(names.contains(&"personalized-pages".to_owned()), "names: {names:?}");
    }
}
