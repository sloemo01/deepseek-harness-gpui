//! `ctx.agentDefaultModel` for worker plugins. rc.3's `currentSelection()` is
//! synchronous, so the worker keeps a copy: every activation scope carries the
//! current selection and the host pushes each later change; `saveSelection`
//! runs the native save.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use dsh_cordis::js_bridge::NodeJsBridge;
use dsh_core_agent_default_model::units::u041a::{AgentDefaultModelConfig, ModelSelection};
use dsh_prelude::serde_json::{self, Value};

static SERVICE: RwLock<Option<AgentDefaultModelConfig>> = RwLock::new(None);
/// Count of selection changes pushed to the worker. A copy carries the count
/// it was read at, so the worker never replaces a newer copy with an older one.
static REVISION: AtomicU64 = AtomicU64::new(0);

/// The selection and its revision, as every plugin activation scope carries it
/// under `agentDefaultModelSelection`.
pub(super) fn scope_value(service: &AgentDefaultModelConfig) -> Value {
    dsh_prelude::serde_json::json!({
        "revision": REVISION.load(Ordering::SeqCst),
        "selection": service.current_selection(),
    })
}

/// Record the profile's default-model service for worker plugins.
pub(super) fn register(service: &AgentDefaultModelConfig) {
    *SERVICE.write().expect("plugin default model poisoned") = Some(service.clone());
}

fn service() -> Result<AgentDefaultModelConfig, String> {
    SERVICE
        .read()
        .expect("plugin default model poisoned")
        .clone()
        .ok_or_else(|| "agentDefaultModel: no default model is composed in this profile".to_owned())
}

/// Push the selection to the worker after every change; activation scopes
/// carry the value current when each plugin starts.
pub(super) fn mirror(bridge: &Arc<NodeJsBridge>) {
    let Ok(service) = service() else { return };
    let mut changes = service.subscribe();
    let bridge = bridge.clone();
    dsh_prelude::tokio::spawn(async move {
        changes.borrow_and_update();
        while changes.changed().await.is_ok() {
            let selection = changes.borrow_and_update().clone();
            let revision = REVISION.fetch_add(1, Ordering::SeqCst) + 1;
            bridge
                .push_event(
                    "agentDefaultModel/selection",
                    dsh_prelude::serde_json::json!({ "revision": revision, "selection": selection }),
                )
                .await;
        }
    });
}

/// Handle one `agentDefaultModel/*` host call; `None` for any other service.
pub(super) async fn call(service_name: &str, params: &Value) -> Option<Result<Value, String>> {
    let outcome = match service_name {
        "agentDefaultModel/current" => {
            service().map(|service| serde_json::to_value(service.current_selection()).unwrap_or(Value::Null))
        }
        "agentDefaultModel/save" => match service() {
            Ok(service) => {
                match serde_json::from_value::<ModelSelection>(params.get("selection").cloned().unwrap_or(Value::Null))
                {
                    Ok(next) => {
                        service.save_selection(next).await.map(|()| Value::Null).map_err(|error| error.to_string())
                    }
                    Err(error) => Err(format!("agentDefaultModel.saveSelection: {error}")),
                }
            }
            Err(error) => Err(error),
        },
        _ => return None,
    };
    Some(outcome)
}
