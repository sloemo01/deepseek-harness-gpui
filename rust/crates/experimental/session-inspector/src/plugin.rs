//! The `session-inspector` row: the Session Inspector sidebar tab.
//!
//! Host half of `packages/experimental/session-inspector/src/index.ts`, whose
//! `apply()` is empty: the tab, its eight locale dictionaries, and the guide
//! entry belong to the client face. This plugin serves the host row so the empty
//! JavaScript module no longer mounts in the worker.
//!
//! The contribution is data in [`crate::units::u068a::plugin`]
//! (`session_inspector_contribution`), consumed by the client adapter that owns
//! the sidebar registrations.

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::Result;
use dsh_prelude::async_trait;

/// Cordis plugin identity: the package owns no `name` export, so the loader
/// row's package name is the diagnosed identity.
pub const NAME: &str = "@deepseek-ai/dsh-experimental-session-inspector";

/// Services the oracle injects on the client face, in declaration order. The
/// client contribution unit owns the list; this row only names it.
pub use crate::units::u068a::plugin::INJECTED_SERVICES as INJECT;

/// Host-side plugin: no behaviour, exactly like the oracle's empty `apply()`.
pub struct SessionInspectorPlugin;

#[async_trait]
impl Plugin for SessionInspectorPlugin {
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
        dsh_prelude::futures::executor::block_on(async {
            let mut runtime = dsh_cordis::Runtime::new();
            runtime.mount(&SessionInspectorPlugin).await.expect("mount");
            runtime.shutdown().await;
        });
        assert_eq!(NAME, "@deepseek-ai/dsh-experimental-session-inspector");
        assert_eq!(
            INJECT,
            [
                "slots",
                "locale",
                "sessions",
                "uiSession",
                "uiConversation",
                "sidebarRightTabs"
            ]
        );
    }

    #[test]
    fn the_client_contribution_stays_data_owned_by_the_unit() {
        let contribution = crate::units::u068a::plugin::session_inspector_contribution();
        assert_eq!(contribution.kind, "session-inspector-log");
        assert_eq!(contribution.guide_order, 60);
        assert_eq!(contribution.locale_namespace, "session-inspector");
    }
}
