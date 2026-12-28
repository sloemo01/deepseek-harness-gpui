//! The `workspace` row: the durable Workspace registry published as
//! `ctx.workspaceRegistry`.
//!
//! The oracle is a Cordis `Service` class (`WorkspaceRegistry extends Service`)
//! rather than a function plugin, so its Loader identity is the package name and
//! its contribution is the service key it declares through `declare module`.
//! `Service.init` opens the storage domain, finishes the one-time history
//! bootstrap, indexes live Sessions, and only then becomes visible; the native
//! equivalent is [`install`], which performs the same sequence inside the
//! activation that mounts [`WorkspacePlugin`].
//!
//! Event composition is part of the row, not of its consumers: the registry
//! dispatches the `workspace/session-activity` waterfall and the
//! `workspace/session-stop`, `workspace/session-archived` and
//! `workspace/session-unarchiving` parallel events the oracle declares. The
//! composed endpoints are published as `workspaceEvents` so a provider that must
//! register between archive writes can resolve the same instances.

use std::sync::Arc;

use dsh_cordis::{Context, EVENT_PLANE_SERVICE_KEY};

use crate::units::u036b::{
    SESSION_PERSISTENCE_SERVICE_KEY, STORAGE_DOMAIN_SERVICE_KEY, WORKSPACE_EVENTS_SERVICE_KEY,
    WORKSPACE_REGISTRY_INJECT, WORKSPACE_REGISTRY_SERVICE_KEY, WorkspaceError, WorkspaceRegistry,
};

/// Loader identity of the row, matching the oracle package name.
pub const PLUGIN_NAME: &str = "workspace";

/// Cordis service key of the registry, exactly the oracle's `ctx.workspaceRegistry`.
pub const SERVICE_KEY: &str = WORKSPACE_REGISTRY_SERVICE_KEY;

/// Cordis service key of the composed parallel-event endpoints.
pub const EVENTS_SERVICE_KEY: &str = WORKSPACE_EVENTS_SERVICE_KEY;

/// Services that must be mounted before this row activates.
///
/// The oracle's `static inject` names the first two; the ambient event plane is
/// additionally mandatory because archive admission and stop requests are
/// composed through it rather than performed inline.
pub const REQUIRED_SERVICES: [&str; 3] = [
    STORAGE_DOMAIN_SERVICE_KEY,
    SESSION_PERSISTENCE_SERVICE_KEY,
    EVENT_PLANE_SERVICE_KEY,
];

/// The oracle's `static inject`, kept for comparison against [`REQUIRED_SERVICES`].
pub const PLUGIN_INJECT: [&str; 2] = WORKSPACE_REGISTRY_INJECT;

/// The row's Cordis plugin.
///
/// Mounting it publishes `workspaceRegistry` and, when the activation does not
/// already own them, `workspaceEvents`.
pub use crate::units::u036b::WorkspaceRegistryPlugin as WorkspacePlugin;

/// Install the registry into `ctx` and return the published service.
///
/// # Errors
/// Fails when a required service is absent, when `workspaceRegistry` already has
/// a provider, or when the domain cannot be opened, recovered, or written.
pub async fn install(ctx: &Context) -> Result<Arc<WorkspaceRegistry>, WorkspaceError> {
    crate::units::u036b::install_workspace_registry(ctx).await
}

/// Whether the row's own service is published in `ctx`.
pub fn is_published(ctx: &Context) -> bool {
    ctx.has(SERVICE_KEY)
}

/// The oracle's service class is not a function plugin, so the Loader never
/// inspects a config document; a native factory must therefore leave
/// interpolation to nobody.
pub const DEFERS_CONFIG_INTERPOLATION: bool = true;

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::{Plugin, Runtime};

    #[test]
    fn identity_and_injection_match_the_oracle() {
        assert_eq!(PLUGIN_NAME, "workspace");
        assert_eq!(SERVICE_KEY, "workspaceRegistry");
        assert_eq!(EVENTS_SERVICE_KEY, "workspaceEvents");
        assert_eq!(
            PLUGIN_INJECT,
            ["storageDomain", "sessionPersistence"],
            "the oracle's static inject"
        );
        assert_eq!(
            REQUIRED_SERVICES,
            ["storageDomain", "sessionPersistence", "cordis.events"]
        );
        // The event plane is an addition to the oracle's declared inject list,
        // because the native event composition is not reachable through `ctx.on`
        // without it.
        assert_eq!(&REQUIRED_SERVICES[..2], &PLUGIN_INJECT);
        assert_eq!(WorkspacePlugin::new().name(), PLUGIN_NAME);
    }

    #[test]
    fn mounting_without_the_injected_peers_fails_loudly() {
        let runtime = dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime");
        runtime.block_on(async {
            let mut running = Runtime::new();
            let error = running
                .mount(&WorkspacePlugin::new())
                .await
                .err()
                .expect("an empty runtime has no storage domain");
            let message = format!("{error:#}");
            assert!(
                message.contains("workspace registry requires injected service storageDomain"),
                "{message}"
            );
            assert!(!running.has(SERVICE_KEY));
            assert!(!running.has(EVENTS_SERVICE_KEY));
        });
    }
}
