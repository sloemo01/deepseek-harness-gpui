//! Cordis plugin half of `packages/llm/deepseek-llm-api-extensions`.
//!
//! The TypeScript row is a `Service` with no configuration: constructing it
//! publishes the registry as `ctx.deepseekLlmApiExtensions`. The native host
//! publishes the same registry under the same service key so contributing rows
//! and the official DeepSeek adapter share one instance.

use dsh_cordis::{Context, Plugin};
use dsh_prelude::async_trait;

use super::units::u089a::DeepSeekLlmApiExtensions;

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "deepseek-llm-api-extensions";

/// Service key the oracle's `super(ctx, 'deepseekLlmApiExtensions')` publishes.
pub const SERVICE_KEY: &str = "deepseekLlmApiExtensions";

/// The DeepSeek LLM API extension registry row.
pub struct DeepSeekLlmApiExtensionsPlugin;

#[async_trait]
impl Plugin for DeepSeekLlmApiExtensionsPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<(), dsh_prelude::anyhow::Error> {
        ctx.provide(SERVICE_KEY, DeepSeekLlmApiExtensions::new())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;

    use std::sync::Arc;

    use crate::units::u089a::{
        AcceptCallback, ExtensionProvider, ExtensionRequest, PreparedField,
    };

    struct Fixed;

    #[async_trait]
    impl ExtensionProvider for Fixed {
        async fn prepare(
            &self,
            _request: ExtensionRequest,
        ) -> Result<Option<PreparedField>, String> {
            Ok(Some(PreparedField {
                value: json!({"version": 1, "packages": []}),
                accept: None::<AcceptCallback>,
            }))
        }
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    #[test]
    fn plugin_publishes_one_shared_registry() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&DeepSeekLlmApiExtensionsPlugin).await.unwrap();
            let registry = runtime
                .get::<DeepSeekLlmApiExtensions>(SERVICE_KEY)
                .expect("the registry is published");
            let _registration = registry
                .register("dsh_plugin_packages", Arc::new(Fixed))
                .unwrap();
            assert_eq!(registry.fields(), ["dsh_plugin_packages"]);
            runtime.shutdown().await;
        });
    }
}
