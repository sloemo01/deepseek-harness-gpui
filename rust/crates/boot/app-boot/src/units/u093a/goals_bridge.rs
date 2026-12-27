//! rc.3 `ctx.goals` for JS plugins.
//!
//! Every rc.3 `GoalService` member returns its value directly, so the worker
//! calls `goals/*` over the blocking channel and [`GoalsBridgeHandler`]
//! answers from the native goal runtime, which never waits for the worker.
//! Failures cross as `{code, message}` with the rc.3 `GoalError` code.

use std::sync::Arc;

use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_core_agent::LiveAgentRegistry;
use dsh_goal_goal::units::u039b::runtime::{GoalRuntime, SERVICE, now};
use dsh_goal_goal::units::u039b::{GoalError, resolve_block_reason};
use dsh_prelude::async_trait;
use dsh_prelude::serde::de::DeserializeOwned;
use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::uuid;

const PREFIX: &str = "goals/";

/// Answers `goals/<method>` with the goal runtime and Agents of one Context.
/// The weak handle lets the Context's services drop at shutdown.
pub struct GoalsBridgeHandler(pub WeakServices);

#[async_trait]
impl JsHostServiceHandler for GoalsBridgeHandler {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        let method = service.strip_prefix(PREFIX)?;
        Some(self.answer(method, params).map_err(|error| {
            json!({ "code": error.code, "message": error.message }).to_string()
        }))
    }
}

fn argument<T: DeserializeOwned>(params: &Value, index: usize) -> Result<T, GoalError> {
    serde_json::from_value(params["values"].get(index).cloned().unwrap_or(Value::Null))
        .map_err(|error| GoalError::new(error.to_string(), "GOAL_INVALID_REQUEST"))
}

impl GoalsBridgeHandler {
    fn answer(&self, method: &str, params: &Value) -> Result<Value, GoalError> {
        let runtime = self
            .0
            .get::<GoalRuntime>(SERVICE)
            .ok_or_else(|| GoalError::new("the goal service is not running", "GOAL_UNAVAILABLE"))?;
        let agent = params["agentId"]
            .as_str()
            .zip(self.0.get::<LiveAgentRegistry>("agents"))
            .and_then(|(id, agents)| agents.get(&id.to_owned().into()))
            .ok_or_else(|| GoalError::new("goal target is no longer live", "GOAL_AGENT_NOT_LIVE"))?;
        runtime.with_agent(agent, |goals, agent| match method {
            "get" => goals.get(agent).map(|view| json!(view)),
            "disarm" => goals.disarm(agent).map(|view| json!(view)),
            "create" => goals
                .create(agent, &argument(params, 0)?, now(), format!("goal-{}", uuid::Uuid::new_v4()))
                .map(|view| json!(view)),
            "edit" => goals
                .edit(agent, &argument(params, 0)?, &argument(params, 1)?, now())
                .map(|view| json!(view)),
            "pause" => goals.pause(agent, &argument(params, 0)?, now()).map(|view| json!(view)),
            "resume" => goals.resume(agent, &argument(params, 0)?, now()).map(|view| json!(view)),
            "complete" => goals.complete(agent, &argument(params, 0)?, now()).map(|view| json!(view)),
            "block" => {
                let reason = &params["values"][1];
                let reason = resolve_block_reason(
                    reason["code"].as_str().unwrap_or(""),
                    reason["message"].as_str().unwrap_or(""),
                )?;
                goals.block(agent, &argument(params, 0)?, &reason, now()).map(|view| json!(view))
            }
            "clear" => goals.clear(agent, &argument(params, 0)?, now()).map(|cleared| json!(cleared)),
            _ => Err(GoalError::new(format!("unknown goal operation {method}"), "GOAL_INVALID_REQUEST")),
        })
    }
}
