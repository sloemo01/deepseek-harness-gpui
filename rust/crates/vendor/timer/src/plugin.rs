//! Cordis face of `@deepseek-ai/cordis-plugin-timer`.
//!
//! The oracle plugin is a service class published as `timer` plus a
//! `ctx.mixin('timer', …)` projection of its members. Native callers resolve
//! the service from the context, so the plugin owns service lifetime only and
//! reads no configuration.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{anyhow::Result, async_trait};

use crate::units::u101b::TimerService;

/// Cordis service key published by the oracle service class.
pub const TIMER_SERVICE_KEY: &str = "timer";

/// Plugin name used in activation diagnostics.
pub const PLUGIN_NAME: &str = "timer";

/// Publishes [`TimerService`] as the `timer` service.
#[derive(Debug, Default, Clone, Copy)]
pub struct TimerPlugin;

#[async_trait]
impl Plugin for TimerPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide(TIMER_SERVICE_KEY, Arc::new(TimerService))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::tokio::time::Duration;

    #[tokio::test]
    async fn publishes_the_timer_service() {
        let mut runtime = Runtime::new();
        runtime.mount(&TimerPlugin).await.unwrap();
        let service = runtime
            .get::<TimerService>(TIMER_SERVICE_KEY)
            .expect("timer service is published");
        assert!(!service.set_timeout(|| async {}, Duration::from_millis(1)).is_disposed());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_second_provider_for_the_key_is_rejected() {
        let mut runtime = Runtime::new();
        runtime.mount(&TimerPlugin).await.unwrap();
        let error = runtime.mount(&TimerPlugin).await.err().expect("duplicate provider rejected");
        assert!(format!("{error:#}").contains("already has a provider"), "{error:#}");
    }
}
