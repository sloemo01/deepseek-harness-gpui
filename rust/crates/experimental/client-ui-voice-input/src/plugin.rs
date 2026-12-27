//! The `client-ui-voice-input` row: the optional voice-input contribution.
//!
//! Host half of `packages/experimental/client-ui-voice-input/src/index.ts`,
//! whose `apply()` is empty: capture, transcription, preparation, and the three
//! slot registrations all live on the client face. This plugin serves the host
//! row so the empty JavaScript module no longer mounts in the worker.
//!
//! The contribution and the mount transaction are data/behaviour in
//! [`crate::units::u077a`] (`VOICE_SLOT_REGISTRATIONS`, `VoiceMountTransaction`).

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::Result;
use dsh_prelude::async_trait;

/// Cordis plugin identity: the package owns no `name` export, so the loader
/// row's package name is the diagnosed identity.
pub const NAME: &str = "@deepseek-ai/dsh-experimental-client-ui-voice-input";

/// Services the oracle injects on the client face, in declaration order. The
/// client contribution unit owns the list; this row only names it.
pub use crate::units::u077a::lifecycle::INJECT;

/// Host-side plugin: no behaviour, exactly like the oracle's empty `apply()`.
pub struct VoiceInputPlugin;

#[async_trait]
impl Plugin for VoiceInputPlugin {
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
            runtime.mount(&VoiceInputPlugin).await.expect("mount");
            runtime.shutdown().await;
        });
        assert_eq!(NAME, "@deepseek-ai/dsh-experimental-client-ui-voice-input");
        assert_eq!(INJECT, ["remote", "slots", "locale"]);
    }

    #[test]
    fn the_client_contribution_stays_data_owned_by_the_unit() {
        let registrations = crate::units::u077a::VOICE_SLOT_REGISTRATIONS;
        assert_eq!(registrations.len(), 3);
        assert_eq!(registrations[0].name, "conversation.input.activity");
        assert_eq!(registrations[1].name, "plugins.bundle.config");
        assert_eq!(registrations[2].name, "plugins.bundle.activation");
    }
}
