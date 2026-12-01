//! Native factories for the `compaction-basic` and `compaction-tool-result-pruner` plugins.
//!
//! `compaction-basic` publishes the `compaction` service ([`CompactionSettings`]);
//! the session composer binds it to each Agent whose scope mounts it. The pruner
//! publishes `toolResultPruner` and records its policy on the compaction service
//! so either mount order yields the same engine.

use std::sync::Arc;

use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_api_session_controller::units::u002::compaction::CompactionSettings;
use dsh_compaction_compaction_basic::units::u032a::{BasicCompactionConfig, resolve_config};
use dsh_compaction_compaction_tool_result_pruner::units::u025a::{
    ToolResultPruneConfig, resolve_config_json,
};
use dsh_cordis::{Context, Plugin};
use dsh_prelude::serde_json::{self, Value};

use super::{NativeFactory, Registry};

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
        if let Some(prune) = ctx.get::<ToolResultPruneConfig>(TOOL_RESULT_PRUNER_SERVICE) {
            self.settings.set_prune(*prune);
        }
        ctx.provide(COMPACTION_SERVICE, self.settings.clone())?;
        Ok(())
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

struct PrunerPlugin {
    config: Arc<ToolResultPruneConfig>,
}

#[async_trait]
impl Plugin for PrunerPlugin {
    fn name(&self) -> &'static str {
        "tool-result-pruner"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        if let Some(settings) = ctx.get::<CompactionSettings>(COMPACTION_SERVICE) {
            settings.set_prune(*self.config);
        }
        ctx.provide(TOOL_RESULT_PRUNER_SERVICE, self.config.clone())?;
        Ok(())
    }
}

struct PrunerFactory;

impl NativeFactory for PrunerFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        resolve_config_json(&config).map_err(|error| anyhow!("{error}"))?;
        let read = |key: &str| config.get(key).and_then(Value::as_f64);
        Ok(Arc::new(PrunerPlugin {
            config: Arc::new(ToolResultPruneConfig {
                threshold_chars: read("thresholdChars"),
                head_chars: read("headChars"),
                tail_chars: read("tailChars"),
            }),
        }))
    }
}

/// Register the compaction factories as native rows.
pub fn register_compaction_factories(registry: &mut Registry) {
    registry.register_default("@deepseek-ai/dsh-compaction-basic", Arc::new(CompactionFactory));
    registry.register_default(
        "@deepseek-ai/dsh-compaction-tool-result-pruner",
        Arc::new(PrunerFactory),
    );
}
