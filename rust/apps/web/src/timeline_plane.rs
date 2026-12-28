//! Host registration of the Timeline Session projection.
//!
//! Oracle: `packages/experimental/timeline/src/projection.ts`, registered by the
//! `@deepseek-ai/dsh-timeline` row while it is active. In compatibility mode
//! that row runs in the Node worker, whose `sessionProjections` registry stays
//! local to the worker, so the Timeline client the plugin bridge hosts (the
//! progress dock beside the composer and the task-tree tab) would read no
//! `timeline` face from `session/projections` or `session/follow`. The fold
//! itself is native (`dsh-session-session-projection::timeline_definition`), so
//! the host registers it on its own runtime while the bundle is selected.
//! A host with native ports registers the same key and version again, which
//! the registry treats as the oracle's idempotent re-registration.

use std::path::Path;

use dsh_session_session_projection::integration::{SessionProjectionRuntime, timeline_definition};

/// The Timeline package, which is its own bundle in Plugins.
pub const TIMELINE_BUNDLE: &str = "@deepseek-ai/dsh-timeline";

/// Register the `timeline` projection when the profile in `profile_dir`
/// selects the Timeline bundle. Returns whether it was registered. Selecting
/// or clearing the bundle restarts the host, so the choice holds for the
/// runtime's lifetime.
pub fn install_timeline_projection(
    projections: &SessionProjectionRuntime,
    profile_dir: &Path,
) -> Result<bool, String> {
    if !crate::plugin_inventory::bundle_enabled(profile_dir, TIMELINE_BUNDLE) {
        return Ok(false);
    }
    projections
        .register(timeline_definition())
        .map_err(|error| format!("timeline projection registration failed: {error}"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_session::units::u023a::LiveSession;
    use serde_json::json;

    fn profile(bundles: serde_json::Value) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dsh-timeline-plane-{}-{}",
            std::process::id(),
            bundles.as_array().map_or(0, Vec::len)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("profile dir");
        std::fs::write(
            dir.join("package.json"),
            json!({"dsh": {"profile": {"bundles": bundles}}}).to_string(),
        )
        .expect("manifest");
        dir
    }

    fn timeline_face(runtime: &std::sync::Arc<SessionProjectionRuntime>) -> bool {
        let session = LiveSession::new(
            SessionHeader::new(SessionId::from("018f4f3c-9b7a-7c8a-8f3a-2c9a1b4d5e99"), 0),
            Vec::new(),
        )
        .expect("session");
        let attached = runtime.attach(&session);
        runtime
            .registry()
            .checkpoint(attached.facade().as_ref())
            .contains_key("timeline")
    }

    /// With the Timeline bundle selected, live Sessions carry the `timeline`
    /// face the bridged dock and task tree read; without it they do not.
    #[test]
    fn the_timeline_face_follows_the_bundle_selection() {
        let off = profile(json!(["@deepseek-ai/dsh-base"]));
        let runtime = SessionProjectionRuntime::new();
        assert!(!install_timeline_projection(&runtime, &off).expect("install"));
        assert!(!timeline_face(&runtime));

        let on = profile(json!(["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app", TIMELINE_BUNDLE]));
        let runtime = SessionProjectionRuntime::new();
        assert!(install_timeline_projection(&runtime, &on).expect("install"));
        assert!(timeline_face(&runtime));
        // The native-port row registering it again is not a conflict.
        runtime
            .register(timeline_definition())
            .expect("idempotent re-registration");

        let _ = std::fs::remove_dir_all(off);
        let _ = std::fs::remove_dir_all(on);
    }
}
