//! The `computer-use` plugin: publish the exclusive named provider slot.
//!
//! Port of `packages/computer-use/computer-use/src/index.ts`: the row is a
//! plain Cordis `Service` whose `apply` is service publication. It reads no
//! config, selects no driver, and owns only the single registration slot that a
//! computer-use provider reserves with [`ComputerUseRegistry::register`].

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::Result;
use dsh_prelude::async_trait;

use crate::units::u114a::{ComputerUseRegistry, SERVICE_NAME};

/// Cordis plugin identity. The TypeScript module exports no `name`; the loader
/// names the row after its package, so diagnostics use the short row name.
pub const NAME: &str = "computer-use";

/// The row declares no `inject`: the slot depends on no other service.
pub const INJECT: [&str; 0] = [];

/// The computer-use provider registry service.
#[derive(Debug, Clone, Copy, Default)]
pub struct ComputerUsePlugin;

#[async_trait]
impl Plugin for ComputerUsePlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = Arc::new(ComputerUseRegistry::new());
        // The oracle registers the service as `ctx.computerUse`; providers read
        // it with `ctx.get('computerUse')` and reserve the slot through it.
        ctx.provide(SERVICE_NAME, Arc::clone(&registry))?;
        // Cordis disposal drops the last reference, which is what clears the
        // oracle's `registration` field when the service fiber is torn down.
        ctx.effect(move || async move {
            drop(registry);
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::units::u114a::{AlreadyRegistered, computer_use_provider_name};
    use dsh_cordis::Runtime;

    async fn mounted() -> (Runtime, Arc<ComputerUseRegistry>) {
        let mut runtime = Runtime::new();
        runtime.mount(&ComputerUsePlugin).await.unwrap();
        let registry = runtime
            .get::<ComputerUseRegistry>(SERVICE_NAME)
            .expect("computerUse is provided");
        (runtime, registry)
    }

    #[test]
    fn plugin_identity_and_injection_are_empty() {
        assert_eq!(NAME, "computer-use");
        assert_eq!(SERVICE_NAME, "computerUse");
        assert!(INJECT.is_empty());
    }

    #[tokio::test]
    async fn publishes_the_slot_with_no_registered_provider() {
        let (mut runtime, registry) = mounted().await;
        assert!(registry.provider_name().is_none());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn one_provider_reserves_the_slot_until_it_is_released() {
        let (mut runtime, registry) = mounted().await;
        let native = computer_use_provider_name("cua-driver-native");
        let registration = registry.register(native.clone()).unwrap();
        assert_eq!(registry.provider_name(), Some(native.clone()));

        // A second registration fails even when it repeats the current name.
        let repeated: Result<_, AlreadyRegistered> = registry.register(native.clone());
        assert_eq!(
            repeated.unwrap_err().to_string(),
            "computer use provider \"cua-driver-native\" is already registered"
        );

        registration.dispose();
        assert!(registry.provider_name().is_none());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn each_composition_owns_an_independent_slot() {
        let (mut first, first_registry) = mounted().await;
        let (mut second, second_registry) = mounted().await;
        let _registration = first_registry
            .register(computer_use_provider_name("cua-driver-mcp"))
            .unwrap();
        assert_eq!(
            first_registry.provider_name().unwrap().as_str(),
            "cua-driver-mcp"
        );
        // A second composition is a separate `ctx.computerUse`, so it is free.
        assert!(second_registry.provider_name().is_none());
        assert!(
            second_registry
                .register(computer_use_provider_name("cua-driver-native"))
                .is_ok()
        );
        first.shutdown().await;
        second.shutdown().await;
    }
}
