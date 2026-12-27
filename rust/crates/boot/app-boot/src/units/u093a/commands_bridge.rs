//! `ctx.commands` for worker plugins: the commands the host runs itself, which
//! a plugin lists, finds and calls beside those of other plugins.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_core_agent::LiveAgentRegistry;
use dsh_interaction_commands::units::u007c::{
    AbortController, CommandAgent, CommandAttachmentBlock, CommandDoneEvent, CommandId,
    CommandInvocation, CommandLogError, CommandRunEvent, CommandRuntime, CommandSessionLog,
    ScopeKey,
};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, from_value, json};

pub(super) struct CommandsBridgeHandler {
    services: WeakServices,
    running: Mutex<HashMap<String, AbortController>>,
}

/// The agent a plugin runs a handler for. The plugin's call is not a submitted
/// command, so nothing is logged for it.
struct HandlerAgent(ScopeKey);

impl CommandAgent for HandlerAgent {
    fn scope_key(&self) -> ScopeKey {
        self.0.clone()
    }

    fn session_log(&self) -> Arc<dyn CommandSessionLog> {
        Arc::new(NoLog)
    }
}

struct NoLog;

impl CommandSessionLog for NoLog {
    fn append_command_run(&self, _: CommandRunEvent) -> Result<(), CommandLogError> {
        Ok(())
    }

    fn append_command_done(&self, _: CommandDoneEvent) -> Result<(), CommandLogError> {
        Ok(())
    }
}

fn layers(params: &Value) -> [(&'static str, Option<ScopeKey>); 3] {
    [
        ("global", None),
        ("preset", params["routingKey"].as_u64().map(ScopeKey::preset)),
        ("agent", params["agentId"].as_str().map(ScopeKey::new)),
    ]
}

impl CommandsBridgeHandler {
    pub(super) fn new(services: WeakServices) -> Self {
        Self { services, running: Mutex::default() }
    }

    fn list(&self, commands: &CommandRuntime, params: &Value) -> Value {
        let mut listed = json!({});
        for (layer, scope) in layers(params) {
            if layer != "global" && scope.is_none() {
                continue;
            }
            listed[layer] = commands
                .native_layer(scope.as_ref())
                .into_iter()
                .map(|command| {
                    let mut row = json!(command.descriptor);
                    if let Some(record_input) = command.record_input {
                        row["recordInput"] = record_input.into();
                    }
                    if command.stand_in {
                        row["standIn"] = true.into();
                    }
                    row
                })
                .collect();
        }
        listed
    }

    async fn run(&self, params: &Value) -> Result<Value, String> {
        let text = |key: &str| params[key].as_str().ok_or_else(|| format!("a command handler needs {key}"));
        let (request, name, agent) = (text("request")?, text("name")?, text("agentId")?);
        let commands = self
            .services
            .get::<CommandRuntime>("commands")
            .ok_or("the commands service is not active")?;
        self.services
            .get::<LiveAgentRegistry>("agents")
            .and_then(|agents| agents.get(&agent.to_owned().into()))
            .ok_or_else(|| format!("command \"{name}\" needs a live agent"))?;
        let layer = text("layer")?;
        let scope = layers(params)
            .into_iter()
            .find_map(|(known, scope)| (known == layer).then_some(scope))
            .ok_or("unknown command layer")?;
        let attachments: Vec<CommandAttachmentBlock> = match &params["attachments"] {
            Value::Null => Vec::new(),
            blocks => from_value(blocks.clone()).map_err(|error| error.to_string())?,
        };
        let (controller, signal) = AbortController::new();
        if params["aborted"] == true {
            controller.abort(None);
        }
        self.running.lock().expect("command runs poisoned").insert(request.to_owned(), controller);
        let result = commands
            .invoke_handler(scope.as_ref(), name, CommandInvocation {
                command_id: CommandId::new(params["commandId"].as_str().unwrap_or(request)),
                agent: Arc::new(HandlerAgent(ScopeKey::new(agent))),
                raw_input: params["rawInput"].as_str().unwrap_or_default().to_owned(),
                attachments,
                signal,
            })
            .await;
        self.running.lock().expect("command runs poisoned").remove(request);
        result.map(|result| json!(result)).map_err(|error| error.message)
    }
}

#[async_trait]
impl JsHostServiceHandler for CommandsBridgeHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        match service {
            "commands/run" => self.run(&params).await.map(Some),
            "commands/abort" => {
                let request = params["request"].as_str().unwrap_or_default();
                if let Some(controller) = self.running.lock().expect("command runs poisoned").get(request) {
                    controller.abort(None);
                }
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        let commands = (service == "commands/native").then(|| self.services.get::<CommandRuntime>("commands"))?;
        Some(Ok(commands.map_or_else(|| json!({}), |commands| self.list(&commands, params))))
    }
}

#[cfg(test)]
#[path = "commands_bridge_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "agent_commands_tests.rs"]
mod agent_commands_tests;
