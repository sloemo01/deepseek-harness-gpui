use std::path::Path;
use std::sync::Arc;

use dsh_api_session_controller::units::u002::wire::{SkillEntry, SkillListValue};
use dsh_prelude::async_trait;
use dsh_skill_skill::units::u031c as registry;
use dsh_skill_skill_filesystem::units::u040b as filesystem;

pub(crate) struct BrowserSkills {
    registry: Arc<registry::SkillRegistry>,
    filesystem: registry::SkillRegistrationDisposer,
}

impl BrowserSkills {
    pub(crate) fn new() -> Result<Self, String> {
        let registry =
            registry::SkillRegistry::new(Default::default(), Arc::new(TracingSkillLogger));
        let checkout_skills = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../packages/preset/agent-preset/skills");
        let config = filesystem::Config {
            custom_skill_dirs: checkout_skills
                .is_dir()
                .then(|| vec![checkout_skills.to_string_lossy().into_owned()]),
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
        Ok(Self {
            registry,
            filesystem,
        })
    }

    pub(crate) fn registry(&self) -> Arc<registry::SkillRegistry> {
        self.registry.clone()
    }

    pub(crate) async fn list(&self, cwd: String) -> Result<SkillListValue, registry::SkillError> {
        let skills = self
            .registry
            .list(&registry::SkillViewOptions {
                cwd: Some(cwd),
                ..Default::default()
            })
            .await?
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
        Ok(SkillListValue { skills })
    }
}

impl Drop for BrowserSkills {
    fn drop(&mut self) {
        self.filesystem.dispose();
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
