//! Native factories for batch `b10`: session query, questions, MCP, and host routes.
//!
//! Five rows, each bound to its crate's plugin:
//!
//! | package | plugin |
//! |---|---|
//! | `@deepseek-ai/dsh-session-query-sqlite` | [`SessionQuerySqlitePlugin`] |
//! | `@deepseek-ai/dsh-user-questions` | [`UserQuestionsPlugin`] |
//! | `@deepseek-ai/dsh-mcp-manager` | [`McpManagerPlugin`] |
//! | `@deepseek-ai/dsh-host-open-in-app` | [`OpenInAppPlugin`] |
//! | `@deepseek-ai/dsh-web-deepseek-api` | [`WebDeepSeekApiPlugin`] |
//!
//! Registration is one call from the batch owner's module: [`register`].
//! `mcp-manager` supervises child processes, so its factory needs the MCP
//! client host the native composition owns; [`register_with_mcp_host`] supplies
//! one, and [`register`] leaves the row on the legacy worker when none exists.

use std::sync::Arc;

use dsh_cordis::Plugin;
use dsh_host_open_in_app::plugin::{OpenInAppConfig, OpenInAppPlugin};
use dsh_interaction_user_questions::plugin::{UserQuestionServiceConfig, UserQuestionsPlugin};
use dsh_mcp_mcp_manager::plugin::{HostFactory as McpHostFactory, McpManagerPlugin, Settings as McpSettings};
use dsh_prelude::anyhow;
use dsh_prelude::serde_json::Value;
use dsh_session_query_session_query_sqlite::plugin::{
    SessionQuerySqlitePlugin, Settings as SessionQuerySettings,
};
use dsh_web_web_deepseek_api::plugin::{
    InitiatorFactory, Settings as WebSettings, WebDeepSeekApiPlugin,
};

use crate::units::u093a::{NativeFactory, Registry};

/// `@deepseek-ai/dsh-session-query-sqlite`.
pub const SESSION_QUERY_SQLITE: &str = "@deepseek-ai/dsh-session-query-sqlite";
/// `@deepseek-ai/dsh-user-questions`.
pub const USER_QUESTIONS: &str = "@deepseek-ai/dsh-user-questions";
/// `@deepseek-ai/dsh-mcp-manager`.
pub const MCP_MANAGER: &str = "@deepseek-ai/dsh-mcp-manager";
/// `@deepseek-ai/dsh-host-open-in-app`.
pub const OPEN_IN_APP: &str = "@deepseek-ai/dsh-host-open-in-app";
/// `@deepseek-ai/dsh-web-deepseek-api`.
pub const WEB_DEEPSEEK_API: &str = "@deepseek-ai/dsh-web-deepseek-api";

/// Why one of these rows could not build its plugin from its settings.
#[derive(Debug)]
pub enum FactoryError {
    /// The settings section is outside the row's schema.
    Config(String),
    /// The row needs a host capability this composition does not provide.
    Unsupported(String),
}

impl std::fmt::Display for FactoryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Config(message) => formatter.write_str(message),
            Self::Unsupported(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for FactoryError {}

fn parse<T: dsh_prelude::serde::de::DeserializeOwned>(config: Value) -> Result<T, FactoryError> {
    dsh_prelude::serde_json::from_value(config)
        .map_err(|error| FactoryError::Config(error.to_string()))
}

/// `session-query-sqlite`: the SQLite full-text index behind `ctx.sessionQuery`.
struct SessionQueryFactory;

impl NativeFactory for SessionQueryFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> anyhow::Result<Arc<dyn Plugin>> {
        let settings: SessionQuerySettings = parse(config)?;
        Ok(Arc::new(
            SessionQuerySqlitePlugin::new(settings).map_err(FactoryError::Config)?,
        ))
    }
}

/// `user-questions`: the `ctx.userQuestions` service.
struct UserQuestionsFactory;

impl NativeFactory for UserQuestionsFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // The row's schema is an empty object; a composed config has nothing to
        // evaluate and the service reads no settings.
        true
    }

    fn create(&self, _config: Value) -> anyhow::Result<Arc<dyn Plugin>> {
        Ok(Arc::new(UserQuestionsPlugin::new(
            UserQuestionServiceConfig::default(),
        )))
    }
}

/// `mcp-manager`: the supervised MCP server fleet.
struct McpManagerFactory {
    host: Option<McpHostFactory>,
}

impl NativeFactory for McpManagerFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> anyhow::Result<Arc<dyn Plugin>> {
        let settings: McpSettings = parse(config)?;
        let Some(host) = &self.host else {
            // Without a client host the fleet cannot mount anything, and an
            // empty fleet would silently drop every configured server.
            return Err(anyhow::anyhow!(
                "mcp-manager: the native host provides no MCP client host; keep this row on the legacy worker"
            ));
        };
        Ok(Arc::new(
            McpManagerPlugin::new(settings, host.clone()).map_err(FactoryError::Config)?,
        ))
    }
}

/// `open-in-app`: the three owner-only `/open-in-app/*` routes.
struct OpenInAppFactory;

impl NativeFactory for OpenInAppFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> anyhow::Result<Arc<dyn Plugin>> {
        let config: OpenInAppConfig = parse(config)?;
        let internals = Arc::new(|_| dsh_host_open_in_app::units::u007b::OpenInAppInternals::default());
        Ok(Arc::new(
            OpenInAppPlugin::new(config, internals).map_err(FactoryError::Config)?,
        ))
    }
}

/// `web-deepseek-api`: the DeepSeek Search and Fetch API providers.
struct WebDeepSeekApiFactory;

impl NativeFactory for WebDeepSeekApiFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> anyhow::Result<Arc<dyn Plugin>> {
        let settings: WebSettings = parse(config)?;
        // The native host has no async-local initiator: tool calls carry their
        // agent explicitly, so `auto` billing cannot follow the conversation's
        // model route and no `ori_question` is attached.
        let initiator: InitiatorFactory =
            Arc::new(|_| Arc::new(dsh_web_web_deepseek_api::units::u112b::NoInitiator));
        Ok(Arc::new(
            WebDeepSeekApiPlugin::new(settings, initiator).map_err(FactoryError::Config)?,
        ))
    }
}

/// Row names owned by this batch, in bundle order.
pub const ROW_PACKAGES: [&str; 5] = [
    SESSION_QUERY_SQLITE,
    USER_QUESTIONS,
    MCP_MANAGER,
    OPEN_IN_APP,
    WEB_DEEPSEEK_API,
];

/// Rows this composition binds natively.
pub const B10_BOUND_ROWS: [&str; 2] = [USER_QUESTIONS, OPEN_IN_APP];

/// Rows that keep their legacy modules until their own gap closes:
/// `session-query-sqlite` (no `_reconcile` driver, no page-cursor issuing),
/// `web-deepseek-api` (no async-local conversation initiator, so `auto` billing
/// and `ori_question` are missing) and `mcp-manager` (no `McpClientHost`).
pub const B10_HELD_BACK_ROWS: [&str; 3] = [SESSION_QUERY_SQLITE, WEB_DEEPSEEK_API, MCP_MANAGER];

/// Register the rows this composition can serve natively and return the count.
///
/// A held-back row stays unregistered so its legacy module keeps serving it;
/// binding it would drop the only working implementation.
pub fn register_b10_factories(registry: &mut Registry) -> usize {
    for (package, factory) in [
        (
            USER_QUESTIONS,
            Arc::new(UserQuestionsFactory) as Arc<dyn NativeFactory>,
        ),
        (
            OPEN_IN_APP,
            Arc::new(OpenInAppFactory) as Arc<dyn NativeFactory>,
        ),
    ] {
        registry.register_default(package, factory);
    }
    B10_BOUND_ROWS.len()
}

/// Register the complete batch, optionally with the MCP client host.
///
/// The composition does not call this: three of the five rows are still
/// partial. It is the entry point for the pass that closes every gap listed on
/// [`B10_HELD_BACK_ROWS`].
pub fn register_with_mcp_host(registry: &mut Registry, host: Option<McpHostFactory>) -> usize {
    let rows: [(&'static str, Arc<dyn NativeFactory>); 5] = [
        (SESSION_QUERY_SQLITE, Arc::new(SessionQueryFactory)),
        (USER_QUESTIONS, Arc::new(UserQuestionsFactory)),
        (MCP_MANAGER, Arc::new(McpManagerFactory { host })),
        (OPEN_IN_APP, Arc::new(OpenInAppFactory)),
        (WEB_DEEPSEEK_API, Arc::new(WebDeepSeekApiFactory)),
    ];
    let mut count = 0;
    for (package, factory) in rows {
        registry.register_default(package, factory);
        count += 1;
    }
    count
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_finished_rows_bind_and_the_partial_rows_stay_legacy() {
        let mut registry = Registry::default();
        assert_eq!(register_b10_factories(&mut registry), 2);
        for package in B10_BOUND_ROWS {
            assert!(registry.has_native(package), "{package} is registered");
        }
        for package in B10_HELD_BACK_ROWS {
            assert!(
                !registry.has_native(package),
                "{package} keeps its legacy module"
            );
        }
        // The complete-batch entry point still binds all five; it is simply not
        // the one the composition calls.
        let mut complete = Registry::default();
        assert_eq!(register_with_mcp_host(&mut complete, None), 5);
    }

    #[test]
    fn the_mcp_row_refuses_to_build_without_a_client_host() {
        let factory = McpManagerFactory { host: None };
        let error = factory
            .create(dsh_prelude::serde_json::json!({}))
            .err()
            .expect("no host, no fleet");
        assert!(
            error.to_string().contains("no MCP client host"),
            "{error}"
        );
    }

    #[test]
    fn an_empty_settings_section_loads_every_row() {
        let empty = dsh_prelude::serde_json::json!({});
        assert!(SessionQueryFactory.create(empty.clone()).is_err(), "path is required");
        assert!(UserQuestionsFactory.create(empty.clone()).is_ok());
        assert!(OpenInAppFactory.create(empty.clone()).is_ok());
        assert!(WebDeepSeekApiFactory.create(empty).is_ok());
    }

    #[test]
    fn a_settings_section_outside_the_schema_fails_the_row() {
        let error = SessionQueryFactory
            .create(dsh_prelude::serde_json::json!({ "path": ":memory:", "defaultLimit": 0 }))
            .err()
            .expect("limit is refused");
        assert!(error.to_string().contains("defaultLimit"), "{error}");
        let error = OpenInAppFactory
            .create(dsh_prelude::serde_json::json!({ "probeTimeoutMs": 0 }))
            .err()
            .expect("deadline is refused");
        assert!(error.to_string().contains("probeTimeoutMs"), "{error}");
        let error = WebDeepSeekApiFactory
            .create(dsh_prelude::serde_json::json!({ "count": 99 }))
            .err()
            .expect("count is refused");
        assert!(error.to_string().contains("count"), "{error}");
    }
}
