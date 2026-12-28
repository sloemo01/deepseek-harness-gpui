//! Native factories for batch `port-b8` (attachments, accounts and skills).
//!
//! Three of the four rows are bound here. `@deepseek-ai/dsh-deepseek-account`
//! is not: its `apply()` is a Typert Remote namespace whose sign-in path owns
//! the OAuth browser callback on `webserver/request`, an authorization flow,
//! and two live-update streams. The crate's deployment configuration and
//! credential-record policy are native, but a service mounted without those
//! methods would remove the account pages from the GUI, so the row stays on the
//! worker until that seam has a native port.

use std::sync::Arc;

use crate::units::u093a::{NativeFactory, Registry};
use dsh_account_deepseek_account::units::u010a::ResolvedConfig as AccountConfig;
use dsh_attachment_attachment_local::plugin::AttachmentLocalPlugin;
use dsh_connector_cli_account::plugin::CliAccountsPlugin;
use dsh_cordis::Plugin;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    serde_json::Value,
};
use dsh_skill_skill::plugin::SkillPlugin;

/// Row names owned by this batch, in bundle order.
pub const B8_ROWS: [&str; 4] = [
    "@deepseek-ai/dsh-attachment-local",
    "@deepseek-ai/dsh-deepseek-account",
    "@deepseek-ai/dsh-cli-account",
    "@deepseek-ai/dsh-skill",
];

/// Rows this module binds to a native factory.
pub const B8_NATIVE_ROWS: [&str; 3] = [
    "@deepseek-ai/dsh-attachment-local",
    "@deepseek-ai/dsh-cli-account",
    "@deepseek-ai/dsh-skill",
];

/// The account row's native core, exposed so the login-flow port can build its
/// store policy without re-deriving the deployment configuration.
pub fn resolve_account_config(config: Value) -> Result<AccountConfig> {
    let wire: dsh_account_deepseek_account::units::u010a::WireConfig =
        dsh_prelude::serde_json::from_value(config)
            .map_err(|error| anyhow!("deepseek-account config: {error}"))?;
    AccountConfig::resolve(wire).map_err(|error| anyhow!("{error}"))
}

/// Register every row this batch binds natively and return the count.
pub fn register_b8_factories(registry: &mut Registry) -> usize {
    registry.register_default(
        "@deepseek-ai/dsh-attachment-local",
        Arc::new(AttachmentLocalFactory),
    );
    registry.register_default("@deepseek-ai/dsh-skill", Arc::new(SkillFactory));
    registry.register_default(
        "@deepseek-ai/dsh-cli-account",
        Arc::new(CliAccountFactory),
    );
    B8_NATIVE_ROWS.len()
}

/// `@deepseek-ai/dsh-attachment-local` reads its whole deployment surface.
struct AttachmentLocalFactory;

impl NativeFactory for AttachmentLocalFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // Every limit, root, and encoder control comes from this row's config,
        // so the loader must interpolate it before `create`.
        false
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(AttachmentLocalPlugin::resolve(config)?))
    }
}

/// `@deepseek-ai/dsh-skill` reads `collectCacheMaxEntries`.
struct SkillFactory;

impl NativeFactory for SkillFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        false
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(SkillPlugin::resolve(config)?))
    }
}

/// `@deepseek-ai/dsh-cli-account` reads `commandTimeoutMs` and injects the
/// runtime-context service.
struct CliAccountFactory;

impl NativeFactory for CliAccountFactory {
    fn required_services(&self) -> &[String] {
        static REQUIRED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        REQUIRED.get_or_init(|| vec!["systemPrompt".to_owned()])
    }

    fn defers_config_interpolation(&self) -> bool {
        false
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(CliAccountsPlugin::resolve(config)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    #[test]
    fn the_batch_binds_every_row_whose_seam_is_native() {
        let mut registry = Registry::default();
        assert_eq!(register_b8_factories(&mut registry), 3);
        for row in B8_NATIVE_ROWS {
            assert!(registry.has_native(row), "{row} is bound");
        }
        assert!(!registry.has_native("@deepseek-ai/dsh-deepseek-account"));
    }

    #[test]
    fn the_attachment_row_interpolates_and_validates_its_config() {
        let factory = AttachmentLocalFactory;
        assert!(!factory.defers_config_interpolation());
        assert!(factory.required_services().is_empty());
        let error = factory
            .create(json!({ "imageCompressionConcurrency": 9 }))
            .err()
            .expect("out-of-range concurrency rejected");
        assert!(
            format!("{error:#}").contains("imageCompressionConcurrency"),
            "{error:#}"
        );
        assert!(factory.create(Value::Null).is_err());
    }

    #[test]
    fn the_skill_row_reads_its_cache_bound() {
        let factory = SkillFactory;
        assert!(!factory.defers_config_interpolation());
        let error = factory
            .create(json!({ "collectCacheMaxEntries": 0 }))
            .err()
            .expect("zero cache bound rejected");
        assert!(
            format!("{error:#}").contains("collectCacheMaxEntries"),
            "{error:#}"
        );
    }

    #[test]
    fn the_cli_account_row_waits_for_the_runtime_context_service() {
        let factory = CliAccountFactory;
        assert_eq!(factory.required_services(), ["systemPrompt"]);
        assert!(!factory.defers_config_interpolation());
        let error = factory
            .create(json!({ "commandTimeoutMs": 0 }))
            .err()
            .expect("zero deadline rejected");
        assert!(
            format!("{error:#}").contains("commandTimeoutMs"),
            "{error:#}"
        );
    }

    #[test]
    fn the_account_row_resolves_its_configuration_without_mounting() {
        let config = resolve_account_config(json!({ "platformOrigin": "https://example.test" }))
            .expect("account config resolves");
        assert_eq!(config.platform_origin, "https://example.test");
        assert!(
            resolve_account_config(json!({ "requestHeaders": { "authorization": "x" } })).is_err()
        );
    }
}
