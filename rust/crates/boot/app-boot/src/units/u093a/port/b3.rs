//! Native factories for the guard, policy and action-card rows (port batch b3).
//!
//! Each row here is a function plugin in the TypeScript original: it reads its
//! `Config`, publishes services or installs listeners, and owns no default
//! export. The factories below bind the row names the base and web-app bundles
//! load to the crate plugins that now implement them, so the loader stops
//! resolving those names to legacy JavaScript modules.
//!
//! Config interpolation follows the row: only `dsh-tool-call-timeout-policy`
//! reads no config, so only its factory defers `!!js` evaluation. The other
//! four decode their payload in Rust and must see the interpolated value.

use std::sync::Arc;

use dsh_cordis::Plugin;
use dsh_fs_fs_sandbox::FsSandboxPlugin;
use dsh_guard_repeat_tool_reminder::RepeatToolReminderPlugin;
use dsh_guard_timeout_policy::TimeoutEnforcerPlugin;
use dsh_interaction_action_cards::ActionCardsPlugin;
use dsh_llm_llm_retry::LlmRetryPlugin;
use dsh_prelude::anyhow::Result;
use dsh_prelude::serde_json::Value;

use crate::units::u093a::{NativeFactory, Registry};

/// `@deepseek-ai/dsh-repeat-tool-reminder`: advisory repeat-call detector.
pub const REPEAT_TOOL_REMINDER: &str = "@deepseek-ai/dsh-repeat-tool-reminder";
/// `@deepseek-ai/dsh-tool-call-timeout-policy`: cooperative deadline enforcer.
pub const TOOL_CALL_TIMEOUT_POLICY: &str = "@deepseek-ai/dsh-tool-call-timeout-policy";
/// `@deepseek-ai/dsh-llm-retry`: provider-routed request recovery policy.
pub const LLM_RETRY: &str = "@deepseek-ai/dsh-llm-retry";
/// `@deepseek-ai/dsh-action-cards`: card registry and user actions.
pub const ACTION_CARDS: &str = "@deepseek-ai/dsh-action-cards";
/// `@deepseek-ai/dsh-fs-sandbox`: sandbox-enforcing `fs` backend.
pub const FS_SANDBOX: &str = "@deepseek-ai/dsh-fs-sandbox";

/// Every row this batch binds, in bundle order.
pub const ROW_PACKAGES: [&str; 5] = [
    REPEAT_TOOL_REMINDER,
    TOOL_CALL_TIMEOUT_POLICY,
    LLM_RETRY,
    ACTION_CARDS,
    FS_SANDBOX,
];

/// Builds one row plugin from its interpolated config payload.
type RowBuilder = fn(&Value) -> Result<Arc<dyn Plugin>>;

/// One row's factory: its injected services and its config policy.
struct PortRowFactory {
    required: Vec<String>,
    defers_config_interpolation: bool,
    build: RowBuilder,
}

impl NativeFactory for PortRowFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn defers_config_interpolation(&self) -> bool {
        self.defers_config_interpolation
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        (self.build)(&config)
    }
}

fn repeat_tool_reminder(config: &Value) -> Result<Arc<dyn Plugin>> {
    Ok(Arc::new(RepeatToolReminderPlugin::from_value(config)?))
}

fn tool_call_timeout_policy(_config: &Value) -> Result<Arc<dyn Plugin>> {
    Ok(Arc::new(TimeoutEnforcerPlugin::new()))
}

fn llm_retry(config: &Value) -> Result<Arc<dyn Plugin>> {
    Ok(Arc::new(LlmRetryPlugin::from_value(config)?))
}

fn action_cards(config: &Value) -> Result<Arc<dyn Plugin>> {
    Ok(Arc::new(ActionCardsPlugin::from_value(config)?))
}

fn fs_sandbox(config: &Value) -> Result<Arc<dyn Plugin>> {
    Ok(Arc::new(FsSandboxPlugin::from_value(config)?))
}

fn services(required: &[&str]) -> Vec<String> {
    required.iter().map(|service| (*service).to_owned()).collect()
}

/// This batch's rows: package name and factory, in bundle order.
pub fn port_b3_rows() -> Vec<(&'static str, Arc<dyn NativeFactory>)> {
    vec![
        (
            REPEAT_TOOL_REMINDER,
            Arc::new(PortRowFactory {
                required: services(&["tools"]),
                defers_config_interpolation: false,
                build: repeat_tool_reminder,
            }),
        ),
        (
            TOOL_CALL_TIMEOUT_POLICY,
            Arc::new(PortRowFactory {
                required: services(&["tools"]),
                // The row reads no config: evaluating `!!js` here would only pay
                // bridge and worker startup cost for a discarded value.
                defers_config_interpolation: true,
                build: tool_call_timeout_policy,
            }),
        ),
        (
            LLM_RETRY,
            Arc::new(PortRowFactory {
                required: services(&dsh_llm_llm_retry::REQUIRED_SERVICES),
                defers_config_interpolation: false,
                build: llm_retry,
            }),
        ),
        (
            ACTION_CARDS,
            Arc::new(PortRowFactory {
                required: services(&dsh_interaction_action_cards::plugin::REQUIRED_SERVICES),
                defers_config_interpolation: false,
                build: action_cards,
            }),
        ),
        (
            FS_SANDBOX,
            Arc::new(PortRowFactory {
                required: services(&["sandboxPolicy"]),
                defers_config_interpolation: false,
                build: fs_sandbox,
            }),
        ),
    ]
}

/// Bind this batch's rows. A factory the launcher installed explicitly wins,
/// matching the other shipped factory groups.
pub fn register_port_b3_factories(registry: &mut Registry) -> usize {
    let rows = port_b3_rows();
    let count = rows.len();
    for (name, factory) in rows {
        registry.register_default(name, factory);
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    fn registry() -> Registry {
        let mut registry = Registry::default();
        assert_eq!(register_port_b3_factories(&mut registry), ROW_PACKAGES.len());
        registry
    }

    #[test]
    fn every_row_is_bound_once_under_its_package_name() {
        let registry = registry();
        for name in ROW_PACKAGES {
            assert!(registry.has_native(name), "{name} is bound");
        }
    }

    #[test]
    fn only_the_configless_row_defers_interpolation() {
        for (name, factory) in port_b3_rows() {
            assert_eq!(
                factory.defers_config_interpolation(),
                name == TOOL_CALL_TIMEOUT_POLICY,
                "{name}"
            );
        }
    }

    #[test]
    fn each_row_declares_the_services_it_injects() {
        let mut required: Vec<(&str, Vec<String>)> = port_b3_rows()
            .into_iter()
            .map(|(name, factory)| (name, factory.required_services().to_vec()))
            .collect();
        required.sort();
        assert_eq!(
            required,
            vec![
                (
                    ACTION_CARDS,
                    vec!["agents".to_owned()]
                ),
                (
                    FS_SANDBOX,
                    vec!["sandboxPolicy".to_owned()]
                ),
                (
                    LLM_RETRY,
                    vec!["agents".to_owned(), "sessionProjectionRuntime".to_owned()]
                ),
                (
                    REPEAT_TOOL_REMINDER,
                    vec!["tools".to_owned()]
                ),
                (
                    TOOL_CALL_TIMEOUT_POLICY,
                    vec!["tools".to_owned()]
                ),
            ]
        );
    }

    #[test]
    fn row_builders_reject_invalid_config_and_build_valid_rows() {
        assert!(repeat_tool_reminder(&json!({})).is_ok());
        assert!(repeat_tool_reminder(&json!({"thresholds": []})).is_err());
        assert!(tool_call_timeout_policy(&json!(null)).is_ok());
        assert!(llm_retry(&json!({})).is_ok());
        assert!(llm_retry(&json!({"retryPolicy": {}})).is_err());
        assert!(action_cards(&json!({"enabled": false})).is_ok());
        assert!(action_cards(&json!({"enabled": 1})).is_err());
        assert!(fs_sandbox(&json!({})).is_ok());
        assert!(fs_sandbox(&json!({"diffBasisMaxBytes": "big"})).is_err());
    }
}
