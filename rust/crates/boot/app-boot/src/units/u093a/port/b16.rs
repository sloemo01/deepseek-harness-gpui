//! Native factory for `@deepseek-ai/dsh-timeline` (`port-b16`).
//!
//! The row's behaviour lives in `dsh-experimental-timeline`; this module owns
//! only the composition glue its `apply` cannot perform itself. Two host facts
//! are resolved here because naming them from the crate would invert a
//! dependency: the Session projection runtime (the projection crate depends on
//! Timeline) and the persistence runtime that owns the durable flush.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_core_session::units::u023a::LiveSession;
use dsh_experimental_timeline::plugin::storage::TimelineDurability;
use dsh_experimental_timeline::plugin::{TimelinePlugin, config_from_value};
use dsh_experimental_timeline::units::u053b::{Config, OutputLanguage};
use dsh_experimental_timeline::units::u057a::SessionProjectionRegistry;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};
use dsh_session_session_persistence::runtime::SessionPersistenceRuntime;
use dsh_session_session_projection::integration::{
    SessionProjectionRuntime, TimelineRegistrationAdapter,
};
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};

/// The single row this batch binds.
pub const ROW: &str = "@deepseek-ai/dsh-timeline";

/// The rows this module binds, in composition order.
pub const ROWS: [&str; 1] = [ROW];

/// Service the projection adapter is built over.
pub const SESSION_PROJECTION_RUNTIME: &str = "sessionProjectionRuntime";

/// Service the durable flush adapter is built over.
pub const SESSION_PERSISTENCE_RUNTIME: &str = "sessionPersistenceRuntime";

/// Durable Session flush implemented over the persistence runtime.
struct PersistenceDurability(Arc<SessionPersistenceRuntime>);

#[async_trait]
impl TimelineDurability for PersistenceDurability {
    async fn flush(&self, session: &LiveSession) -> std::result::Result<bool, String> {
        self.0
            .flush_session(session)
            .await
            .map_err(|error| error.to_string())
    }
}

/// `@deepseek-ai/dsh-timeline`: the Timeline row.
struct TimelineFactory {
    required: Vec<String>,
    ui_language: Option<OutputLanguage>,
}

impl NativeFactory for TimelineFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn supports_live_config(&self) -> bool {
        // Every accepted settings change re-applies the row with the new
        // config; Timeline state is durable Session records, so a remount
        // loses nothing. This is the native equivalent of the oracle's
        // volatile settings path.
        true
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(HostedTimeline {
            config: config_from_value(&config)?,
            ui_language: self.ui_language,
        }))
    }
}

/// Wrapper that resolves the two host adapters, then applies the row.
struct HostedTimeline {
    config: Config,
    ui_language: Option<OutputLanguage>,
}

#[async_trait]
impl Plugin for HostedTimeline {
    fn name(&self) -> &'static str {
        "timeline"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let runtime = ctx
            .get::<SessionProjectionRuntime>(SESSION_PROJECTION_RUNTIME)
            .ok_or_else(|| {
                anyhow!("timeline: missing required service {SESSION_PROJECTION_RUNTIME}")
            })?;
        let projections: Arc<dyn SessionProjectionRegistry> =
            Arc::new(TimelineRegistrationAdapter::new(runtime));
        let durability: Option<Arc<dyn TimelineDurability>> = ctx
            .get::<SessionPersistenceRuntime>(SESSION_PERSISTENCE_RUNTIME)
            .map(|runtime| Arc::new(PersistenceDurability(runtime)) as Arc<dyn TimelineDurability>);
        let mut plugin = TimelinePlugin::new(self.config.clone(), projections, durability);
        if let Some(ui_language) = self.ui_language {
            plugin = plugin.with_ui_language(ui_language);
        }
        plugin.apply(ctx).await
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// Bind the batch's row; a launcher-installed factory still wins. Returns the
/// number of rows bound.
pub fn register(registry: &mut Registry) -> usize {
    registry.register_default(
        ROW,
        Arc::new(TimelineFactory {
            required: names(&[
                "agents",
                "sessions",
                SESSION_PROJECTION_RUNTIME,
                "tools",
                "systemPrompt",
            ]),
            ui_language: None,
        }) as Arc<dyn NativeFactory>,
    );
    ROWS.len()
}

/// Bind the row with an explicit Host display language.
pub fn register_with_ui_language(registry: &mut Registry, ui_language: OutputLanguage) -> usize {
    registry.register_default(
        ROW,
        Arc::new(TimelineFactory {
            required: names(&[
                "agents",
                "sessions",
                SESSION_PROJECTION_RUNTIME,
                "tools",
                "systemPrompt",
            ]),
            ui_language: Some(ui_language),
        }) as Arc<dyn NativeFactory>,
    );
    ROWS.len()
}

/// Fail loudly when the row this batch claims is not actually bound.
pub fn assert_registered(registry: &Registry) -> Result<()> {
    for row in ROWS {
        if !registry.has_native(row) {
            return Err(anyhow!("port-b16 row {row} has no native factory"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    #[test]
    fn the_batch_row_is_bound_exactly_once() {
        let mut registry = Registry::default();
        register(&mut registry);
        assert_registered(&registry).expect("the row is bound");
        assert_eq!(registry.native_factory_count(), ROWS.len());
        assert_eq!(ROWS, ["@deepseek-ai/dsh-timeline"]);
    }

    fn factory() -> TimelineFactory {
        TimelineFactory {
            required: names(&[
                "agents",
                "sessions",
                SESSION_PROJECTION_RUNTIME,
                "tools",
                "systemPrompt",
            ]),
            ui_language: None,
        }
    }

    #[test]
    fn the_factory_waits_for_the_projection_runtime() {
        let factory = factory();
        assert!(
            factory
                .required_services()
                .iter()
                .any(|service| service == SESSION_PROJECTION_RUNTIME)
        );
        assert!(!factory.defers_config_interpolation());
        assert!(factory.supports_live_config());
    }

    #[test]
    fn the_factory_parses_the_row_config() {
        let factory = factory();
        assert!(factory.create(json!({})).is_ok());
        assert!(
            factory
                .create(json!({"intervalMs": 60_000, "rollupFactors": [2.0]}))
                .is_ok()
        );
        assert!(
            factory
                .create(json!({"rollupFactors": [10080.0, 10080.0]}))
                .is_err()
        );
    }

    #[test]
    fn the_row_keeps_the_oracle_package_name() {
        assert_eq!(ROW, "@deepseek-ai/dsh-timeline");
        assert_eq!(ROWS.len(), 1);
    }
}
