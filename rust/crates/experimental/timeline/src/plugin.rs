//! Cordis plugin half of `packages/experimental/timeline`.
//!
//! The oracle's `apply` registers one Session projection, publishes the
//! `timeline` service, and installs the five planning tools, the planning
//! prompt, worker masks, and interval reports. This module owns the same
//! composition over the native seams; every behaviour decision stays in
//! `units::u057a` (domain model, projection, guidance text) and `units::u053a`
//! (tools, reports, storage runtime).
//!
//! Two host facts are supplied by the composition because the row cannot read
//! them from the plugin context: the Session projection registry (the
//! projection crate depends on this crate, so it cannot be named here) and the
//! durable Session flush owned by the persistence runtime.

pub mod delegation;
pub mod prompt;
pub mod reminders;
pub mod storage;
pub mod tools;

use std::sync::Arc;

use dsh_cordis::events::{EVENT_PLANE_SERVICE_KEY, EventPlane};
use dsh_cordis::{Context, Plugin};
use dsh_core_agent::LiveAgentRegistry;
use dsh_core_session::units::u023a::SessionStore;
use dsh_core_system_prompt::units::u042a::SystemPrompt;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;

use crate::units::u053b::{Config, OutputLanguage};
use crate::units::u057a::{SessionProjectionRegistry, create_projection};
use storage::{TimelineDurability, TimelineService};

/// Plugin name used by loader diagnostics (`name` in the oracle).
pub const NAME: &str = "timeline";

/// Services the oracle injects, in declaration order.
pub const INJECT: [&str; 6] = [
    "agents",
    "sessions",
    "sessionProjections",
    "tools",
    "llm",
    "systemPrompt",
];

/// Service key the oracle's `super(ctx, 'timeline')` publishes.
pub const TIMELINE_SERVICE_KEY: &str = "timeline";

/// Parse one row's `config` object into the validated settings value.
///
/// Schema defaults live in [`Config::default`]; provided keys override them and
/// the cross-field report-cadence rule is enforced exactly as the oracle's
/// `Config['~standard'].validate` hook does.
pub fn config_from_value(value: &Value) -> Result<Config> {
    let defaults = dsh_prelude::serde_json::to_value(Config::default())
        .map_err(|error| anyhow!("timeline config defaults: {error}"))?;
    let mut merged = defaults.as_object().cloned().unwrap_or_default();
    if let Some(provided) = value.as_object() {
        for (key, field) in provided {
            if field.is_null() {
                continue;
            }
            merged.insert(key.clone(), field.clone());
        }
    }
    let config: Config = dsh_prelude::serde_json::from_value(Value::Object(merged))
        .map_err(|error| anyhow!("timeline config: {error}"))?;
    config
        .validate()
        .map_err(|error| anyhow!("timeline config: {error}"))?;
    Ok(config)
}

/// The Timeline row.
pub struct TimelinePlugin {
    config: Config,
    projections: Arc<dyn SessionProjectionRegistry>,
    durability: Option<Arc<dyn TimelineDurability>>,
    ui_language: OutputLanguage,
}

impl TimelinePlugin {
    /// Build the row over the host-supplied projection registry.
    pub fn new(
        config: Config,
        projections: Arc<dyn SessionProjectionRegistry>,
        durability: Option<Arc<dyn TimelineDurability>>,
    ) -> Self {
        let ui_language = config.ui_language;
        Self {
            config,
            projections,
            durability,
            ui_language,
        }
    }

    /// Set the Host display language used for fixed Timeline text.
    ///
    /// The oracle reads it from the `locale` settings entry and the owner
    /// browser's resolved language; the native composition supplies it here
    /// because neither plane exists yet.
    pub fn with_ui_language(mut self, ui_language: OutputLanguage) -> Self {
        self.config.ui_language = ui_language;
        self.ui_language = ui_language;
        self
    }

    /// The settings the row mounts with.
    pub fn config(&self) -> &Config {
        &self.config
    }
}

#[async_trait]
impl Plugin for TimelinePlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let tools = ctx
            .get::<ToolRegistry>("tools")
            .ok_or_else(|| anyhow!("{NAME}: missing required service tools"))?;
        let agents = ctx
            .get::<LiveAgentRegistry>("agents")
            .ok_or_else(|| anyhow!("{NAME}: missing required service agents"))?;
        let sessions = ctx
            .get::<SessionStore>("sessions")
            .ok_or_else(|| anyhow!("{NAME}: missing required service sessions"))?;

        let reader = self
            .projections
            .register_timeline_projection(create_projection());
        let service = Arc::new(TimelineService::new(
            reader,
            (*sessions).clone(),
            (*agents).clone(),
            self.durability.clone(),
            ctx.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY),
            self.config.clone(),
        ));
        {
            let service = Arc::clone(&service);
            ctx.effect(move || async move { service.close() })?;
        }
        ctx.provide(TIMELINE_SERVICE_KEY, Arc::clone(&service))?;

        tools::TimelineTools::register(Arc::clone(&tools), Arc::clone(&service))
            .map_err(|error| anyhow!("{NAME}: {error}"))?;
        let owns = delegation::planning_owner(Arc::clone(&tools));
        delegation::register(ctx, &tools, Arc::clone(&owns))?;
        if let Some(prompt) = ctx.get::<SystemPrompt>("systemPrompt") {
            prompt::register(
                ctx,
                &prompt,
                Arc::clone(&service),
                (*agents).clone(),
                Arc::clone(&owns),
            )?;
        }
        reminders::register(ctx, Arc::clone(&service), (*agents).clone(), owns)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use dsh_prelude::serde_json::json;

    use super::*;
    use crate::units::u057a::{TIMELINE_PROJECTION_KEY, TimelineProjection};

    #[test]
    fn defaults_match_the_oracle_schema() {
        let config = config_from_value(&json!({})).unwrap();
        assert!(config.reports_enabled);
        assert_eq!(config.interval_ms, 900_000.0);
        assert_eq!(config.rollup_factors, vec![4.0, 4.0]);
        assert_eq!(config.max_tasks, 500);
        assert_eq!(config.max_trees, 30);
        assert_eq!(config.max_concurrent, 2);
        assert_eq!(config.timeout_ms, 120_000);
        assert_eq!(config.max_response_bytes, 65_536);
        assert_eq!(config.report_max_tokens, 4096);
        assert_eq!(config.reminder_iterations, 24);
        assert_eq!(config.task_prompt, crate::units::u057a::config::default_task_prompt());
        assert_eq!(config.summary_prompt, crate::units::u057a::config::default_summary_prompt());
        assert_eq!(config.progress_decimals, 2);
        assert!(config.segmented_progress);
        assert!(!config.allow_todo);
        assert!(config.auto_open_sidebar);
        assert_eq!(config.level_prompts, Vec::<String>::new());
        assert_eq!(config.report_reasoning_effort, None);
    }

    #[test]
    fn host_settings_enforce_safe_reminders_and_utf16_prompt_limits() {
        for invalid in [0_u64, 9_007_199_254_740_992] {
            assert!(config_from_value(&json!({"reminderIterations": invalid})).is_err());
        }
        assert!(config_from_value(&json!({"intervalMs": 60000.5})).is_err());
        let prompt = "界".repeat(crate::units::u053b::PROMPT_LIMIT);
        assert!(config_from_value(&json!({"taskPrompt": prompt})).is_ok());
        assert!(config_from_value(&json!({"taskPrompt": format!("{prompt}a")})).is_err());
    }

    #[test]
    fn provided_settings_override_defaults() {
        let config = config_from_value(&json!({
            "reportsEnabled": false,
            "intervalMs": 3_600_000,
            "rollupFactors": [2.0],
            "language": "zh-CN",
            "allowTodo": true,
            "reminderIterations": 4,
            "taskPrompt": "short",
        }))
        .unwrap();
        assert!(!config.reports_enabled);
        assert_eq!(config.interval_ms, 3_600_000.0);
        assert_eq!(config.rollup_factors, vec![2.0]);
        assert!(config.allow_todo);
        assert_eq!(config.reminder_iterations, 4);
        assert_eq!(config.task_prompt, "short");
    }

    #[test]
    fn an_invalid_cadence_fails_loudly() {
        let error = config_from_value(
            &json!({"intervalMs": 60_000, "rollupFactors": [10_080.0, 10_080.0]}),
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Timeline report periods must increase")
        );
    }

    #[test]
    fn the_row_keeps_the_oracle_projection_identity() {
        assert_eq!(TimelineProjection.key(), "timeline");
        assert_eq!(TIMELINE_PROJECTION_KEY, "timeline");
        assert_eq!(TimelineProjection.state_version(), 9);
        assert!(!TimelineProjection.wire_summary());
    }

    #[test]
    fn inject_order_matches_the_oracle() {
        assert_eq!(
            INJECT,
            [
                "agents",
                "sessions",
                "sessionProjections",
                "tools",
                "llm",
                "systemPrompt"
            ]
        );
    }
}
