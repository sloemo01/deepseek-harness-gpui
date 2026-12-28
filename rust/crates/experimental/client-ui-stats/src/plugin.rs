//! The `client-ui-stats` row: the Statistics conversation target.
//!
//! Host half of `packages/experimental/client-ui-stats/src/index.ts`, whose
//! `apply()` is empty: dictionaries, stat definitions, the `stats` conversation
//! target, and one slot registration all belong to the client face. The native
//! client plane keeps that contribution; this plugin serves the host row so it
//! no longer mounts an empty JavaScript module in the worker.
//!
//! The contribution itself is data in [`crate::units::u072a::plugin`]
//! (`stats_plugin_plan`), which the client adapter consumes.

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::Result;
use dsh_prelude::async_trait;

/// Cordis plugin identity: the package owns no `name` export, so the loader
/// row's package name is the diagnosed identity.
pub const NAME: &str = "@deepseek-ai/dsh-experimental-client-ui-stats";

/// Services the oracle injects on the client face, in declaration order. The
/// client contribution unit owns the list; this row only names it.
pub use crate::units::u072a::plugin::INJECT;

/// Host-side plugin: no behaviour, exactly like the oracle's empty `apply()`.
pub struct StatsPlugin;

#[async_trait]
impl Plugin for StatsPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, _ctx: &Context) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_half_requires_no_services() {
        // The empty `apply()` reads nothing from the context, so the row must
        // activate in a bare runtime rather than wait for a service.
        dsh_prelude::futures::executor::block_on(async {
            let mut runtime = dsh_cordis::Runtime::new();
            runtime.mount(&StatsPlugin).await.expect("mount");
            runtime.shutdown().await;
        });
        assert_eq!(
            NAME, "@deepseek-ai/dsh-experimental-client-ui-stats",
            "the loader row is bound by package name"
        );
        assert_eq!(INJECT, ["slots", "sessions", "uiConversation", "locale"]);
    }

    #[test]
    fn the_client_contribution_stays_data_owned_by_the_unit() {
        let plan = crate::units::u072a::plugin::stats_plugin_plan();
        assert_eq!(plan.slot_id, "stats");
        assert_eq!(plan.slot_order, 40);
        assert_eq!(plan.dictionaries.len(), 8);
        assert_eq!(plan.definitions.len(), 6);
    }
}
