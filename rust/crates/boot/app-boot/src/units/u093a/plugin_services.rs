//! Host calls for the app's services a plugin may use while it starts: `shell`,
//! `agentDefaultModel`, `agentPresets` and the views of `sessionProjections`. The handler is there before the first
//! plugin starts and looks each service up when it is called.
use std::sync::Arc;

use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_prelude::serde::Deserialize;
use dsh_prelude::serde_json::Value;
use dsh_preset_agent_preset_registry::units::u103b::{Registry, SERVICE};
use dsh_session_session_projection::integration::{MESSAGE_OUTLINE_KEY, SessionProjectionRuntime};
use dsh_session_session_projection::units::u038a::{ProjectionCheckpointRow, SessionProjectionRegistry};

use super::{plugin_default_model, plugin_presets, plugin_shell};

pub struct PluginServicesHandler(pub WeakServices);

/// A state of a shipped projection whose client view the worker asks for.
#[derive(Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
struct View {
    key: String,
    row: ProjectionCheckpointRow,
}

/// The view of the shipped projections that need more than their state, such
/// as the table of permission presets. `null`: there is none.
fn view(shipped: &SessionProjectionRegistry, params: &Value) -> Result<Value, String> {
    let View { key, row } =
        View::deserialize(params).map_err(|error| format!("unreadable sessionProjections/view: {error}"))?;
    if key == MESSAGE_OUTLINE_KEY {
        return Ok(Value::Null);
    }
    Ok(shipped.view_checkpoint_row(&key, &row).unwrap_or(Value::Null))
}

impl PluginServicesHandler {
    fn presets(&self) -> Option<Arc<Registry>> {
        self.0.get(SERVICE)
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for PluginServicesHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if let Some(outcome) = plugin_shell::call(service, &params).await {
            return outcome.map(Some);
        }
        if let Some(outcome) = plugin_default_model::call(service, &params).await {
            return outcome.map(Some);
        }
        plugin_presets::call(self.presets(), service, &params).await.transpose()
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        match service {
            "sessionProjections/view" => {
                let projections = self.0.get::<SessionProjectionRuntime>("sessionProjectionRuntime")?;
                Some(view(projections.registry(), params))
            }
            "agentPresets/inspectCompositions" => Some(plugin_presets::inspect(self.presets(), params)),
            "agentPresets/definitions" => Some(Ok(plugin_presets::definitions(self.presets()))),
            "agentPresets/compaction" => Some(plugin_presets::compaction(self.presets(), params)),
            _ => None,
        }
    }

    fn idle_pin(&self) -> Option<String> {
        let runs = plugin_shell::open_runs();
        (runs > 0).then(|| format!("{runs} plugin shell command(s) are running"))
    }

    fn worker_exited(&self) {
        plugin_shell::release_all();
        plugin_presets::release_all();
    }
}

#[cfg(test)]
#[path = "plugin_services_tests.rs"]
mod tests;
