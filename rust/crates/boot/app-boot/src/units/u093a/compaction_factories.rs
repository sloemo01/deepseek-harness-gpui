//! Native factories for the `compaction-basic` and `compaction-tool-result-pruner` plugins.
//!
//! `compaction-basic` publishes the `compaction` service ([`CompactionSettings`]);
//! the session composer binds it to each Agent whose scope mounts it. The pruner
//! publishes `toolResultPruner` and records its policy on the compaction service
//! so either mount order yields the same engine.

use std::sync::Arc;

use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_api_session_controller::units::u002::compaction::{CompactionSettings, ManualFailure};
use dsh_compaction_command_compact::units::u037a as command_compact;
use dsh_interaction_commands::units::u007c as commands;
use dsh_compaction_compaction_basic::units::u032a::{BasicCompactionConfig, resolve_config};
use dsh_compaction_compaction_tool_result_pruner::units::u025a::{
    PRUNE_MARKER, ResolvedConfig, ToolResultPruneConfig, resolve_config_json,
};
use dsh_cordis::{Context, Plugin, js_bridge::JsServiceValue};
use dsh_prelude::serde_json::{self, Value};

use super::{NativeFactory, Registry};

pub(super) mod worker;

/// Service key of the compaction settings.
pub const COMPACTION_SERVICE: &str = "compaction";
/// Service key of the tool-result pruner policy.
pub const TOOL_RESULT_PRUNER_SERVICE: &str = "toolResultPruner";

struct CompactionPlugin {
    settings: Arc<CompactionSettings>,
}

#[async_trait]
impl Plugin for CompactionPlugin {
    fn name(&self) -> &'static str {
        "compaction-basic"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        if let Some(prune) = ctx.get::<JsServiceValue>(TOOL_RESULT_PRUNER_SERVICE)
            && prune.0["nativePruner"] == true
        {
            let config = serde_json::from_value(prune.0["config"].clone())?;
            self.settings.set_prune(native_prune_policy(config));
        }
        ctx.provide(COMPACTION_SERVICE, self.settings.clone())?;
        worker::install(ctx, &self.settings)
    }
}

struct CompactionFactory;

impl NativeFactory for CompactionFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: BasicCompactionConfig = if config.is_null() {
            BasicCompactionConfig::default()
        } else {
            serde_json::from_value(config)
                .map_err(|error| anyhow!("compaction-basic: invalid config: {error}"))?
        };
        resolve_config(&config).map_err(|error| anyhow!("{error}"))?;
        Ok(Arc::new(CompactionPlugin {
            settings: Arc::new(CompactionSettings::new(config)),
        }))
    }
}

// Both mount orders use the same resolved budgets as the scope given to JS.
fn native_prune_policy(config: ResolvedConfig) -> ToolResultPruneConfig {
    ToolResultPruneConfig {
        threshold_chars: Some(config.threshold_chars as f64),
        head_chars: Some(config.head_chars as f64),
        tail_chars: Some(config.tail_chars as f64),
    }
}

struct PrunerPlugin {
    config: ResolvedConfig,
}

#[async_trait]
impl Plugin for PrunerPlugin {
    fn name(&self) -> &'static str {
        "tool-result-pruner"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide(
            TOOL_RESULT_PRUNER_SERVICE,
            Arc::new(JsServiceValue(serde_json::json!({
                "nativePruner": true, "config": self.config, "marker": PRUNE_MARKER,
            }))),
        )?;
        if let Some(settings) = ctx.get::<CompactionSettings>(COMPACTION_SERVICE) {
            settings.set_prune(native_prune_policy(self.config));
        }
        Ok(())
    }
}

struct PrunerFactory;

impl NativeFactory for PrunerFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(PrunerPlugin {
            config: resolve_config_json(&config).map_err(|error| anyhow!("{error}"))?,
        }))
    }
}

struct CompactSeam {
    settings: Arc<CompactionSettings>,
}

struct ScopeAgent(String);

impl command_compact::AgentHandle for ScopeAgent {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[async_trait]
impl command_compact::CompactionSeam for CompactSeam {
    async fn compact_now(
        &self,
        agent: Arc<dyn command_compact::AgentHandle>,
        signal: tokio_util::sync::CancellationToken,
        command_id: command_compact::CommandId,
    ) -> Result<Option<command_compact::CompactOutcome>, dsh_prelude::anyhow::Error> {
        let agent_id = agent
            .as_any()
            .downcast_ref::<ScopeAgent>()
            .ok_or_else(|| anyhow!("command-compact: unexpected agent handle"))?
            .0
            .clone();
        let engine = self
            .settings
            .engine_for_agent(&agent_id)
            .ok_or_else(|| anyhow!("compaction is not available for this agent"))?;
        match engine.compact_now(command_id.0, signal).await {
            Ok(None) => Ok(None),
            Ok(Some(result)) => Ok(Some(command_compact::CompactOutcome {
                shadowed_seqs: result
                    .shadowed_seqs
                    .iter()
                    .map(|seq| command_compact::SessionSeq(*seq as u64))
                    .collect(),
                shadowed_token_count: result.shadowed_token_count,
                summary_seq: command_compact::SessionSeq(result.summary_seq as u64),
            })),
            Err(ManualFailure::Expected(error)) => {
                use dsh_compaction_compaction_basic::units::u032a::ManualCompactionErrorCode as Code;
                use command_compact::ManualCompactionErrorCode as Out;
                let code = match error.code {
                    Code::Busy => Out::Busy,
                    Code::Cancelled => Out::Cancelled,
                    Code::Changed => Out::Changed,
                    Code::Summary => Out::Summary,
                    Code::Commit => Out::Commit,
                    Code::Persistence => Out::Persistence,
                };
                Err(command_compact::ManualCompactionError::new(code, error.message).into())
            }
            Err(ManualFailure::Unexpected(message)) => Err(anyhow!(message)),
        }
    }
}

struct CompactHandler(Arc<dyn Fn(command_compact::CommandInvocation) -> command_compact::CommandFuture + Send + Sync>);

#[async_trait]
impl commands::CommandHandler for CompactHandler {
    async fn invoke(
        &self,
        invocation: commands::CommandInvocation,
    ) -> Result<commands::CommandResult, Box<dyn std::error::Error + Send + Sync>> {
        let cancel = tokio_util::sync::CancellationToken::new();
        let watched = {
            let cancel = cancel.clone();
            let signal = invocation.signal.clone();
            dsh_prelude::tokio::spawn(async move {
                signal.wait().await;
                cancel.cancel();
            })
        };
        let result = (self.0)(command_compact::CommandInvocation {
            command_id: command_compact::CommandId(invocation.command_id.as_str().to_owned()),
            agent: Arc::new(ScopeAgent(invocation.agent.scope_key().as_str().to_owned())),
            raw_input: invocation.raw_input,
            signal: cancel,
        })
        .await;
        watched.abort();
        match result {
            Ok(command_compact::CommandResult::Success { text, source_event_seq }) => {
                Ok(commands::CommandResult::Success {
                    text,
                    source_event_seq: source_event_seq.map(|seq| seq.0 as _),
                })
            }
            Ok(command_compact::CommandResult::Error { text }) => {
                Ok(commands::CommandResult::Error { text })
            }
            Err(error) => Err(error.to_string().into()),
        }
    }
}

struct CommandCompactPlugin;

#[async_trait]
impl Plugin for CommandCompactPlugin {
    fn name(&self) -> &'static str {
        command_compact::NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let runtime = ctx
            .get::<commands::CommandRuntime>("commands")
            .ok_or_else(|| anyhow!("command-compact requires the commands service"))?;
        let settings = ctx
            .get::<CompactionSettings>(COMPACTION_SERVICE)
            .ok_or_else(|| anyhow!("command-compact requires the compaction service"))?;
        let seam: Arc<dyn command_compact::CompactionSeam> = Arc::new(CompactSeam { settings });
        // The crate's `apply` owns the handler and drain semantics; capture its
        // registration request through a recording registry, then register it
        // on the native command runtime.
        let mut recorder = RecordingRegistry::default();
        let live = command_compact::apply(&mut recorder, seam)?;
        let registration = recorder
            .take()
            .ok_or_else(|| anyhow!("command-compact did not register /compact"))?;
        let mut handle = runtime
            .register(
                commands::CommandDefinition {
                    definition_id: Some(commands::CommandDefinitionId::new(
                        command_compact::COMPACT_DEFINITION_ID,
                    )),
                    name: registration.name,
                    description: registration.description,
                    input: None,
                    record_input: None,
                    handler: Arc::new(CompactHandler(registration.handler)),
                },
                // A preset group's `/compact` belongs to that preset; the leaf
                // mount owns the global one, so both can coexist.
                ctx.get::<dsh_core_scope::units::u041a::ScopeKey>(
                    dsh_core_tools::units::u022a::TOOL_REGISTRATION_SCOPE_SERVICE,
                )
                .map(|scope| commands::ScopeKey::preset(scope.id())),
            )
            .map_err(|error| anyhow!("{error}"))?;
        ctx.effect(move || async move {
            handle.dispose();
            live.shutdown().await;
        })?;
        Ok(())
    }
}

#[derive(Default)]
struct RecordingRegistry(Option<command_compact::CommandRegistration>);

struct NoopDisposer;

impl command_compact::RegistrationDisposer for NoopDisposer {
    fn dispose(self: Box<Self>) {}
}

impl RecordingRegistry {
    fn take(&mut self) -> Option<command_compact::CommandRegistration> {
        self.0.take()
    }
}

impl command_compact::CommandsRegistry for RecordingRegistry {
    fn register(
        &mut self,
        registration: command_compact::CommandRegistration,
    ) -> Result<Box<dyn command_compact::RegistrationDisposer>, dsh_prelude::anyhow::Error> {
        self.0 = Some(registration);
        Ok(Box::new(NoopDisposer))
    }
}

struct CommandCompactFactory([String; 2]);

impl NativeFactory for CommandCompactFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(CommandCompactPlugin))
    }
}

/// Register the compaction factories as native rows.
/// Native `compaction-image-offload`: registers the canonical `image/offload`
/// message projection (the oracle's `imageOffloadProjection`) and provides the
/// recovery marker the session controller's per-agent `agent/request-error`
/// and `compaction/summary-error` seams gate on
/// (`dsh_api_session_controller::units::u002::image_offload`).
struct ImageOffloadPlugin;

#[async_trait]
impl Plugin for ImageOffloadPlugin {
    fn name(&self) -> &'static str {
        dsh_compaction_compaction_image_offload::units::u034a::plugin::PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let sessions = ctx
            .get::<dsh_core_session::units::u023a::SessionStore>("sessions")
            .ok_or_else(|| anyhow!("compaction-image-offload: missing required service sessions"))?;
        let registration = sessions
            .register_message_projection(Arc::new(
                dsh_compaction_compaction_image_offload::units::u034a::projection::ImageOffloadMessageProjection,
            ))
            .map_err(|error| anyhow!("compaction-image-offload: {error}"))?;
        let recovery = Arc::new(
            dsh_api_session_controller::units::u002::image_offload::ImageOffloadRecovery::default(),
        );
        ctx.provide(
            dsh_api_session_controller::units::u002::image_offload::IMAGE_OFFLOAD_SERVICE,
            recovery.clone(),
        )?;
        ctx.effect(move || async move {
            recovery.deactivate();
            drop(registration);
        })?;
        Ok(())
    }
}

struct ImageOffloadFactory(Vec<String>);

impl NativeFactory for ImageOffloadFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ImageOffloadPlugin))
    }
}

pub fn register_compaction_factories(registry: &mut Registry) {
    registry.register_default(
        "@deepseek-ai/dsh-compaction-image-offload",
        Arc::new(ImageOffloadFactory(
            dsh_compaction_compaction_image_offload::units::u034a::plugin::PLUGIN_INJECT
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        )),
    );
    registry.register_default("@deepseek-ai/dsh-compaction-basic", Arc::new(CompactionFactory));
    registry.register_default(
        "@deepseek-ai/dsh-command-compact",
        Arc::new(CommandCompactFactory(["commands".into(), COMPACTION_SERVICE.into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-compaction-tool-result-pruner",
        Arc::new(PrunerFactory),
    );
}

#[cfg(test)]
mod pruner_projection_tests {
    use super::*;

    #[dsh_prelude::tokio::test]
    async fn native_and_worker_prune_budgets_agree_in_both_mount_orders() {
        for first in [true, false] {
            let mut runtime = dsh_cordis::Runtime::new();
            let pruner = PrunerFactory.create(serde_json::json!({
                "thresholdChars": 64, "headChars": 1, "tailChars": 0,
            })).unwrap();
            let basic = CompactionFactory.create(Value::Null).unwrap();
            let order = if first { [pruner, basic] } else { [basic, pruner] };
            for plugin in order {
                runtime.mount(plugin.as_ref()).await.unwrap();
            }
            let view = runtime.get::<JsServiceValue>(TOOL_RESULT_PRUNER_SERVICE).unwrap();
            assert_eq!(view.0["nativePruner"], true);
            assert_eq!(view.0["marker"], PRUNE_MARKER);
            let policy = runtime.get::<CompactionSettings>(COMPACTION_SERVICE).unwrap();
            let budgets = policy.prune.lock().unwrap().expect("mounted policy");
            assert_eq!(budgets.threshold_chars, Some(64.));
            assert_eq!(budgets.head_chars, Some(1.));
            assert_eq!(budgets.tail_chars, Some(0.));
            assert_eq!(view.0["config"], serde_json::json!({
                "thresholdChars": 64, "headChars": 1, "tailChars": 0,
            }));
        }
    }
}
