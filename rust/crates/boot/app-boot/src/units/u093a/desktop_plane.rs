//! Desktop-surface composition policy.
//!
//! The GPUI desktop Host composes its canonical command plane directly in
//! `apps/dsh/src/desktop_remote.rs`: the same listener serves session,
//! workspace, settings, terminal, account, credential, job/event, and mux
//! endpoints through native Rust objects. The oracle Web bundle's Typert API
//! controller chain is therefore not a live service on this surface. Mounting
//! it as legacy JavaScript only retained duplicate controller module graphs in
//! the compatibility worker. These bindings make that surface-specific fact
//! explicit while leaving CLI and browser profile activation unchanged.

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{anyhow::Result, async_trait, serde_json::Value};
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};
use std::sync::Arc;

/// API rows replaced by the desktop Host's direct native command plane.
pub const DESKTOP_REPLACED_API_ROWS: &[&str] = &[
    "@deepseek-ai/dsh-typert-registry",
    "@deepseek-ai/dsh-typert-loader",
    "@deepseek-ai/dsh-api-gateway",
    "@deepseek-ai/dsh-api-remote-access",
    "@deepseek-ai/dsh-api-session-controller",
    "@deepseek-ai/dsh-api-job-controller",
    "@deepseek-ai/dsh-api-terminal-controller",
    "@deepseek-ai/dsh-api-workspace-files",
    "@deepseek-ai/dsh-api-settings-controller",
    "@deepseek-ai/dsh-api-workspace-controller",
    "@deepseek-ai/dsh-api-remotes",
    // The GPUI shell owns the OS directory-picker interaction through its
    // native picker object; it does not consume the Web server's picker route
    // or the auto row's browser/native backend selection side effects.
    "@deepseek-ai/dsh-host-directory-picker-auto",
    // GPUI implements open-in-app in its native workspace-file surface. The
    // oracle Host package exists to serve browser icons/launch requests
    // through `webServer`, a plane the desktop shell does not consume.
    "@deepseek-ai/dsh-host-open-in-app",
    // Browser-half execution of dynamic dual-half packages (`dsh.client`,
    // platform `web`). Its host-half counterpart remains live for model-mounted
    // package behavior.
    "@deepseek-ai/dsh-cordis-client-runner",
];

struct ReplacedApiFactory;

impl NativeFactory for ReplacedApiFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ReplacedApiPlugin))
    }
}

struct ReplacedApiPlugin;

#[async_trait]
impl Plugin for ReplacedApiPlugin {
    fn name(&self) -> &'static str {
        "desktop-replaced-api-row"
    }

    async fn apply(&self, _ctx: &Context) -> Result<()> {
        Ok(())
    }
}

/// Install desktop-only bindings for rows whose oracle behavior is already
/// supplied by the supervising Host. They are defaults so a launcher or a later
/// real native implementation can still replace the binding explicitly.
pub fn register_desktop_replaced_api_rows(registry: &mut Registry) {
    for name in DESKTOP_REPLACED_API_ROWS {
        registry.register_default(*name, Arc::new(ReplacedApiFactory));
    }
}

fn client_row_names(entries: &[Value], names: &mut Vec<String>) {
    for entry in entries {
        if let Some(name) = entry.get("name").and_then(Value::as_str) {
            if name.starts_with("@deepseek-ai/dsh-client-") {
                names.push(name.to_owned());
            }
        }
        if entry.get("group").and_then(Value::as_bool) == Some(true)
            && let Some(children) = entry.get("config").and_then(Value::as_array)
        {
            client_row_names(children, names);
        }
    }
}

/// The GPUI shell does not load the browser client module graph. Every
/// `dsh-client-*` row's host half exists to project or configure that Web
/// roster, so on this surface those rows are dead plane rather than live
/// compatibility behavior. Infrastructure rows already owned by real native
/// factories (`client-modules`, `client-connection`, and browser rows with
/// prior host no-op factories) keep their explicit bindings because these are
/// default registrations.
pub fn register_desktop_replaced_client_rows(registry: &mut Registry, entries: &[Value]) {
    let mut names = Vec::new();
    client_row_names(entries, &mut names);
    names.sort();
    names.dedup();
    for name in names {
        registry.register_default(name, Arc::new(ReplacedApiFactory));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_native_host_integrations_replace_webserver_only_rows() {
        let mut registry = Registry::default();
        register_desktop_replaced_api_rows(&mut registry);
        assert!(registry.has_native("@deepseek-ai/dsh-host-directory-picker-auto"));
        assert!(registry.has_native("@deepseek-ai/dsh-host-open-in-app"));
    }
}
