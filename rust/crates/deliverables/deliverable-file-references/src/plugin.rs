//! The `deliverable-file-references` plugin: one static prompt section.
//!
//! Port of `packages/deliverables/deliverable-file-references/src/index.ts`.
//! The row is a function plugin with no configuration schema, so a composed
//! row's config is passed through unread and the Loader's `!!js` interpolation
//! is deferred rather than evaluated. The section definition, its text, and its
//! retirement notice live in [`crate::units::u026a`].

use std::sync::Arc;

use dsh_cordis::Plugin as CordisPlugin;
use dsh_prelude::anyhow::Result;
use dsh_prelude::serde_json::Value;

pub use crate::units::u026a::{
    DeliverableFileReferences, FILE_REFERENCE_PROMPT, INJECT, NAME, ORDER_KEY, RETIREMENT,
    SECTION_NAME, apply, apply_with_scope,
};

/// The row's configuration. The oracle declares no schema and reads no field,
/// so every value — including `null` — is an accepted configuration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Config;

impl Config {
    /// Accept one composed row's config verbatim.
    pub fn parse(_value: Value) -> Self {
        Self
    }
}

/// Build the one plugin instance a composed row mounts.
///
/// # Errors
/// Never fails: the oracle validates no configuration for this row.
pub fn create(config: Value) -> Result<Arc<dyn CordisPlugin>> {
    Config::parse(config);
    Ok(Arc::new(DeliverableFileReferences))
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_core_system_prompt::units::u042a::SystemPrompt;
    use dsh_prelude::async_trait;
    use dsh_prelude::serde_json::json;

    struct PromptProvider(SystemPrompt);

    #[async_trait]
    impl CordisPlugin for PromptProvider {
        fn name(&self) -> &'static str {
            "systemPrompt"
        }

        async fn apply(&self, ctx: &dsh_cordis::Context) -> Result<()> {
            ctx.provide("systemPrompt", Arc::new(self.0.clone()))?;
            Ok(())
        }
    }

    #[test]
    fn one_row_registers_the_section_and_unload_withdraws_it() {
        dsh_prelude::futures::executor::block_on(async {
            let service = SystemPrompt::new();
            let mut runtime = dsh_cordis::Runtime::new();
            runtime
                .mount(&PromptProvider(service.clone()))
                .await
                .unwrap();
            let plugin = create(Value::Null).unwrap();
            runtime.mount(plugin.as_ref()).await.unwrap();

            let assembly = service.assemble(None).unwrap();
            assert_eq!(assembly.sections.len(), 1);
            assert_eq!(assembly.sections[0].name, SECTION_NAME);
            assert_eq!(assembly.sections[0].text, FILE_REFERENCE_PROMPT);
            assert_eq!(
                assembly.sections[0].order,
                service.get_section_order(ORDER_KEY).unwrap()
            );

            runtime.shutdown().await;
            assert!(service.assemble(None).unwrap().sections.is_empty());
        });
    }

    #[test]
    fn every_composed_config_is_accepted_unread() {
        for config in [
            Value::Null,
            json!({}),
            json!({"unrelated": true}),
            json!([1]),
        ] {
            assert_eq!(Config::parse(config.clone()), Config);
            assert!(create(config).is_ok());
        }
    }

    #[test]
    fn identity_and_injection_match_the_oracle() {
        assert_eq!(NAME, "deliverable-file-references");
        assert_eq!(INJECT, ["systemPrompt"]);
    }
}
