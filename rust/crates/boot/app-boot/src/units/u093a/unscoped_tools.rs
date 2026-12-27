//! What a worker plugin reads of the Host's tools beside the ones a step
//! offers: `ctx.tools.getAll()` without an agent, and what each tool returns.
//! Plugins ask while the profile still activates, so this handler exists before
//! the first row.
use std::sync::Arc;

use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_core_scope::units::u041a::ScopeKey;
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_core_tools::units::u022b::ToolDefinition;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Map, Value, json};

pub(super) struct UnscopedToolsHandler(pub WeakServices);

/// Tools the registry holds for every chat, and for a preset when one is
/// named, whether or not a chat's model is offered them. The worker's own
/// tools are among them.
pub(super) fn listed(registry: &ToolRegistry, params: &Value) -> Value {
    json!(registry.definitions(layer(params)).iter().map(|tool| tool.schema()).collect::<Vec<_>>())
}

/// The layer a call names: a chat by its scope, a preset by its routing key.
fn layer(params: &Value) -> Option<ScopeKey> {
    let chat = params["scopeKey"].as_str().and_then(|key| key.parse().ok());
    chat.or(params["routingKey"].as_u64()).map(ScopeKey::from_routing_id)
}

/// Each tool's output schema, and whether it reports facts for its card.
fn outputs(registry: &ToolRegistry, params: &Value) -> Value {
    let tools = registry.definitions_beneath_roots(layer(params));
    let output = |tool: &ToolDefinition| {
        json!({ "schema": tool.output.schema, "presentationMeta": tool.output.presentation_meta.is_some() })
    };
    tools.iter().map(|tool| (tool.name.clone(), output(tool))).collect::<Map<_, _>>().into()
}

/// Whether one call may run beside others.
fn concurrency_safe(registry: &ToolRegistry, params: &Value) -> bool {
    let tools = registry.definitions_beneath_roots(layer(params));
    tools
        .iter()
        .find(|tool| params["name"] == tool.name.as_str())
        .and_then(|tool| tool.is_concurrency_safe.as_ref())
        .is_some_and(|safe| safe(&params["args"]))
}

fn answer(registry: Option<Arc<ToolRegistry>>, service: &str, params: &Value) -> Option<Value> {
    let read: fn(&ToolRegistry, &Value) -> Value = match service {
        "tools/unscoped" => listed,
        "tools/outputs" => outputs,
        "tools/concurrencySafe" => |registry, params| json!(concurrency_safe(registry, params)),
        _ => return None,
    };
    Some(registry.map_or(Value::Null, |registry| read(&registry, params)))
}

#[async_trait]
impl JsHostServiceHandler for UnscopedToolsHandler {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        answer(self.0.get::<ToolRegistry>("tools"), service, params).map(Ok)
    }
}

#[cfg(test)]
#[path = "root_tools_tests.rs"]
mod root_tools_tests;
#[cfg(test)]
#[path = "wrapped_tool_tests.rs"]
mod wrapped_tool_tests;
