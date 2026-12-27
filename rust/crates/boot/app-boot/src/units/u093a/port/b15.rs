//! Native factories for batch `port-b15` (optional experimental bundles).
//!
//! Each row's behaviour lives in its owning crate; this module owns only the
//! composition glue the legacy module used to perform: parse the row's config,
//! hand it to the crate's Cordis plugin, and bind it as a default factory so an
//! embedding launcher can still install a narrower test double first.
//!
//! Two rows need host facts the plugin context cannot answer:
//!
//! - `@deepseek-ai/dsh-experimental-worktree` publishes Session directories and
//!   `plugin:worktree/*` records through [`WorktreeSession`]; without it the row
//!   still creates and restores checkouts but cannot enter or leave one.
//! - `@deepseek-ai/dsh-experimental-auto-review` must never publish the Auto
//!   preset without a working reviewer, because Auto grants unreviewed full
//!   access. The row registers only when both of its ports are supplied.

use std::sync::Arc;

use crate::units::u093a::{NativeFactory, Registry};
use dsh_cordis::Plugin;
use dsh_experimental_auto_review::plugin::{AutoReviewModel, AutoReviewPlugin, AutoReviewSessions};
use dsh_experimental_translator::plugin::TranslatorPlugin;
use dsh_experimental_translator::units::u075b::{PaidTranslationRoute, TranslationSessions};
use dsh_experimental_worktree::plugin::{WorktreePlugin, WorktreeSession};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    serde_json::Value,
};

pub use dsh_experimental_translator::plugin::config_from_value as translator_config;
pub use dsh_experimental_worktree::plugin::config_from_value as worktree_config_from_value;

/// Row names owned by this batch, in bundle order.
pub const B15_ROWS: [&str; 3] = [
    "@deepseek-ai/dsh-experimental-translator",
    "@deepseek-ai/dsh-experimental-worktree",
    "@deepseek-ai/dsh-experimental-auto-review",
];

/// Host facts the three rows cannot resolve from the plugin context.
#[derive(Default, Clone)]
pub struct B15Wiring {
    /// Native DeepSeek Flash route of the translator's paid providers.
    pub translator_paid: Option<Arc<dyn PaidTranslationRoute>>,
    /// Session writers the translator records durable results in.
    pub translator_sessions: Option<Arc<dyn TranslationSessions>>,
    /// Session directory, projection and log facts of the worktree service.
    pub worktree_session: Option<Arc<dyn WorktreeSession>>,
    /// Session preset, approval and history facts of the Auto review gate.
    pub auto_review_sessions: Option<Arc<dyn AutoReviewSessions>>,
    /// Model route every Auto review runs on.
    pub auto_review_model: Option<Arc<dyn AutoReviewModel>>,
}

/// Register every row this batch binds natively and return the count.
///
/// The translator and worktree rows always register; Auto review registers only
/// when both of its ports are wired, so a composition that cannot review calls
/// never advertises Auto.
pub fn register_b15_factories(registry: &mut Registry, wiring: B15Wiring) -> usize {
    registry.register_default(
        "@deepseek-ai/dsh-experimental-translator",
        Arc::new(TranslatorFactory {
            paid: wiring.translator_paid.clone(),
            sessions: wiring.translator_sessions.clone(),
        }) as Arc<dyn NativeFactory>,
    );
    registry.register_default(
        "@deepseek-ai/dsh-experimental-worktree",
        Arc::new(WorktreeFactory {
            session: wiring.worktree_session.clone(),
        }) as Arc<dyn NativeFactory>,
    );
    let mut count = 2;
    if let (Some(sessions), Some(model)) = (
        wiring.auto_review_sessions.clone(),
        wiring.auto_review_model.clone(),
    ) {
        registry.register_default(
            "@deepseek-ai/dsh-experimental-auto-review",
            Arc::new(AutoReviewFactory::new(sessions, model)) as Arc<dyn NativeFactory>,
        );
        count += 1;
    }
    count
}

/// The rows this batch binds for one composition.
pub fn bound_rows(wiring: &B15Wiring) -> Vec<&'static str> {
    let mut rows = vec![B15_ROWS[0], B15_ROWS[1]];
    if wiring.auto_review_sessions.is_some() && wiring.auto_review_model.is_some() {
        rows.push(B15_ROWS[2]);
    }
    rows
}

/// Fail loudly when a row this batch claims is not actually bound.
pub fn assert_registered(registry: &Registry, wiring: &B15Wiring) -> Result<()> {
    for row in bound_rows(wiring) {
        if !registry.has_native(row) {
            return Err(anyhow!("port-b15 row {row} has no native factory"));
        }
    }
    Ok(())
}

/// `@deepseek-ai/dsh-experimental-translator`: the `translator` service.
struct TranslatorFactory {
    paid: Option<Arc<dyn PaidTranslationRoute>>,
    sessions: Option<Arc<dyn TranslationSessions>>,
}

impl NativeFactory for TranslatorFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let mut plugin = TranslatorPlugin::parse(config)?;
        if let Some(paid) = &self.paid {
            plugin = plugin.with_paid(Arc::clone(paid));
        }
        if let Some(sessions) = &self.sessions {
            plugin = plugin.with_sessions(Arc::clone(sessions));
        }
        Ok(Arc::new(plugin))
    }
}

/// `@deepseek-ai/dsh-experimental-worktree`: the `worktrees` service.
struct WorktreeFactory {
    session: Option<Arc<dyn WorktreeSession>>,
}

impl NativeFactory for WorktreeFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let mut plugin = WorktreePlugin::parse(config)?;
        if let Some(session) = &self.session {
            plugin = plugin.with_session(Arc::clone(session));
        }
        Ok(Arc::new(plugin))
    }
}

/// `@deepseek-ai/dsh-experimental-auto-review`: the Auto preset and its gate.
struct AutoReviewFactory {
    sessions: Arc<dyn AutoReviewSessions>,
    model: Arc<dyn AutoReviewModel>,
    required: Vec<String>,
}

impl NativeFactory for AutoReviewFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row is a function plugin with no config schema.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(AutoReviewPlugin::new(
            Arc::clone(&self.sessions),
            Arc::clone(&self.model),
        )))
    }
}

impl AutoReviewFactory {
    fn new(sessions: Arc<dyn AutoReviewSessions>, model: Arc<dyn AutoReviewModel>) -> Self {
        Self {
            sessions,
            model,
            // The gate publishes Auto through the preset service and joins the tool
            // registry's pre-execute waterfall, so both must exist before it mounts.
            required: vec!["tools".to_owned(), "permissionPresets".to_owned()],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_experimental_auto_review::plugin::{ReviewRequest, ReviewStream};
    use dsh_experimental_auto_review::units::u076a::ReviewFinish;
    use dsh_experimental_auto_review::units::u076a::{ReviewSnapshot, ShownSchemas};
    use dsh_experimental_worktree::units::u079b::WorktreeConfig;
    use dsh_prelude::async_trait;
    use dsh_prelude::serde_json::json;

    struct NoPaid;

    #[async_trait]
    impl PaidTranslationRoute for NoPaid {
        fn available(
            &self,
            _provider: dsh_experimental_translator::units::u075b::PaidTranslationProvider,
        ) -> bool {
            false
        }

        async fn translate(
            &self,
            _call: dsh_experimental_translator::units::u075b::PaidTranslationCall,
        ) -> dsh_experimental_translator::units::u075b::TranslationResult<String> {
            unimplemented!("no eligible route")
        }
    }

    struct NoTranslationSessions;

    impl TranslationSessions for NoTranslationSessions {
        fn log_for(
            &self,
            _session_id: &str,
        ) -> Option<Arc<dyn dsh_experimental_translator::units::u075b::TranslationLog>> {
            None
        }
    }

    struct NoWorktreeSession;

    impl WorktreeSession for NoWorktreeSession {
        fn ensure_directory(
            &self,
            _session_id: &str,
        ) -> std::result::Result<std::path::PathBuf, String> {
            Err("not wired".into())
        }

        fn set_directory(
            &self,
            _session_id: &str,
            _path: &std::path::Path,
        ) -> std::result::Result<String, String> {
            Err("not wired".into())
        }

        fn state(
            &self,
            _session_id: &str,
        ) -> std::result::Result<
            dsh_experimental_worktree::units::u079b::WorktreeProjectionState,
            String,
        > {
            Err("not wired".into())
        }

        fn append(
            &self,
            _session_id: &str,
            _kind: &str,
            _data: Value,
        ) -> std::result::Result<(), String> {
            Err("not wired".into())
        }
    }

    struct NoReviewSessions;

    impl AutoReviewSessions for NoReviewSessions {
        fn selects_auto(&self, _session_id: &str) -> bool {
            false
        }

        fn denies_ask(&self, _session_id: &str) -> bool {
            true
        }

        fn snapshot(
            &self,
            _call: &dsh_experimental_auto_review::plugin::PendingCall,
            _shown: &mut ShownSchemas,
        ) -> std::result::Result<ReviewSnapshot, String> {
            Err("not wired".into())
        }

        fn withdraw_auto(&self) {}
    }

    struct NoModel;

    #[async_trait]
    impl AutoReviewModel for NoModel {
        async fn review(
            &self,
            _request: ReviewRequest,
        ) -> std::result::Result<ReviewStream, String> {
            Ok(ReviewStream {
                blocks: Vec::new(),
                finish: ReviewFinish::Stop,
            })
        }
    }

    fn full_wiring() -> B15Wiring {
        B15Wiring {
            translator_paid: Some(Arc::new(NoPaid)),
            translator_sessions: Some(Arc::new(NoTranslationSessions)),
            worktree_session: Some(Arc::new(NoWorktreeSession)),
            auto_review_sessions: Some(Arc::new(NoReviewSessions)),
            auto_review_model: Some(Arc::new(NoModel)),
        }
    }

    #[test]
    fn every_batch_row_is_bound_exactly_once() {
        let mut registry = Registry::default();
        let wiring = full_wiring();
        assert_eq!(register_b15_factories(&mut registry, wiring.clone()), 3);
        assert_registered(&registry, &wiring).expect("all three rows are bound");
        assert_eq!(registry.native_factory_count(), 3);
    }

    #[test]
    fn auto_review_needs_both_of_its_ports() {
        for wiring in [
            B15Wiring {
                auto_review_model: None,
                ..full_wiring()
            },
            B15Wiring {
                auto_review_sessions: None,
                ..full_wiring()
            },
        ] {
            let mut registry = Registry::default();
            assert_eq!(register_b15_factories(&mut registry, wiring.clone()), 2);
            assert!(!registry.has_native("@deepseek-ai/dsh-experimental-auto-review"));
            assert_registered(&registry, &wiring).expect("the two remaining rows are bound");
        }
    }

    #[test]
    fn the_translator_parses_its_own_config() {
        let factory = TranslatorFactory {
            paid: None,
            sessions: None,
        };
        assert!(!factory.defers_config_interpolation());
        assert!(factory.required_services().is_empty());
        assert!(factory.create(json!({"timeoutMs": 10})).is_ok());
        let error = factory
            .create(json!({"maxTextChars": 1}))
            .err()
            .expect("invalid bounds rejected");
        assert!(
            format!("{error:#}").contains("maxTextChars must be at least 2"),
            "{error:#}"
        );
    }

    #[test]
    fn the_worktree_row_parses_its_own_config() {
        let factory = WorktreeFactory { session: None };
        assert!(!factory.defers_config_interpolation());
        assert!(factory.create(json!({"directory": ".worktrees"})).is_ok());
        assert!(factory.create(json!({"directory": "../escape"})).is_err());
        assert_eq!(
            worktree_config_from_value(&Value::Null)
                .expect("defaults")
                .directory,
            WorktreeConfig::default().directory
        );
    }

    #[test]
    fn the_auto_review_row_defers_interpolation_and_waits_for_its_services() {
        let factory = AutoReviewFactory::new(Arc::new(NoReviewSessions), Arc::new(NoModel));
        assert!(factory.defers_config_interpolation());
        assert_eq!(factory.required_services(), ["tools", "permissionPresets"]);
        assert!(factory.create(Value::Null).is_ok());
    }

    #[test]
    fn the_auto_review_row_keeps_the_oracle_policy_text() {
        assert_eq!(
            dsh_experimental_auto_review::plugin::AUTO_REVIEW_PURPOSE,
            "auto-review"
        );
        assert!(
            dsh_experimental_auto_review::units::u076a::REVIEW_POLICY
                .starts_with("REVIEW_POLICY\n")
        );
    }
}
