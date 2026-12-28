//! Mirror of captured legacy-JS command registrations into the canonical
//! native [`CommandRuntime`].
//!
//! In the TypeScript oracle a command plugin registers its handler against the
//! live `commands` service inside `apply`. Hybrid execution keeps that handler
//! closure inside the Node compatibility worker; this module is the native
//! half of the seam. Registration metadata commits to the one canonical
//! registry, while execution dispatches back to the exact JavaScript closure.
//!
//! Memory/lifetime: one registration handle is retained per captured command
//! for the activating fiber's lifetime. No per-invocation state is retained after the
//! invocation settles; cancellation only sends the worker the invocation
//! correlation id. The bounded registration set is therefore the set of
//! commands the composed profile actually registers.

use std::error::Error;
use std::fmt;
use std::sync::Arc;

use dsh_cordis::js_bridge::{
    JsBridge, JsCommandCapture, JsCommandInvocationFacts, JsCommandMirror, parse_lazy_callback_id,
};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{self, Value};

use super::{
    CommandDefinition, CommandDefinitionId, CommandHandler, CommandInputDescriptor,
    CommandInvocation, CommandResult, CommandRuntime, ScopeKey,
};

/// Native mirror sink bound to one [`CommandRuntime`].
pub struct CommandRuntimeMirror {
    runtime: Arc<CommandRuntime>,
}

impl CommandRuntimeMirror {
    pub fn new(runtime: Arc<CommandRuntime>) -> Arc<Self> {
        Arc::new(Self { runtime })
    }
}

#[derive(Debug)]
struct BridgeCommandError(String);

impl fmt::Display for BridgeCommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for BridgeCommandError {}

fn command_error(message: impl Into<String>) -> Box<dyn Error + Send + Sync> {
    Box::new(BridgeCommandError(message.into()))
}

/// What a plugin's handler returned, read as the original's `normalizeResult`
/// reads it, with the same messages.
fn command_result(command: &str, outcome: Value) -> Result<CommandResult, String> {
    let Some(kind) = outcome.get("kind") else {
        return Err(format!("command \"{command}\" handler must return a CommandResult"));
    };
    let text = outcome.get("text");
    match kind.as_str() {
        Some("success") => {
            if text.is_some_and(|text| !text.is_string()) {
                return Err(format!("command \"{command}\" success text must be a string when supplied"));
            }
            if outcome.get("sourceEventSeq").is_some_and(|seq| seq.as_u64().is_none()) {
                return Err(format!(
                    "command \"{command}\" success sourceEventSeq must be a non-negative safe integer when supplied"
                ));
            }
        }
        Some("error") if text.is_some_and(Value::is_string) => {}
        Some("error") => return Err(format!("command \"{command}\" error text must be a non-empty string")),
        other => {
            let kind = other.map_or_else(|| kind.to_string(), str::to_owned);
            return Err(format!("command \"{command}\" returned unknown result kind \"{kind}\""));
        }
    }
    serde_json::from_value(outcome).map_err(|error| error.to_string())
}

struct MirroredCommandHandler {
    command: String,
    callback_id: String,
    bridge: Arc<dyn JsBridge>,
}

#[async_trait]
impl CommandHandler for MirroredCommandHandler {
    fn runs_in_worker(&self) -> bool {
        !self.is_stand_in()
    }

    fn is_stand_in(&self) -> bool {
        parse_lazy_callback_id(&self.callback_id).is_some()
    }

    async fn invoke(
        &self,
        invocation: CommandInvocation,
    ) -> Result<CommandResult, Box<dyn Error + Send + Sync>> {
        if let Some(message) = invocation.signal.cancellation() {
            return Err(command_error(message));
        }
        let scope_identity = invocation.agent.scope_key().as_str().to_owned();
        // `CommandAgent` deliberately exposes only scoped identity and the log
        // sink across migration lanes. The identity string is the session-scoped
        // identity used by production adapters, so project it in every oracle
        // position legacy plugins read (`agent.sessionId` and `agent.session.id`).
        let agent = Value::Object(serde_json::Map::from_iter([
            ("id".to_owned(), Value::String(scope_identity.clone())),
            (
                "sessionId".to_owned(),
                Value::String(scope_identity.clone()),
            ),
            (
                "session".to_owned(),
                Value::Object(serde_json::Map::from_iter([(
                    "id".to_owned(),
                    Value::String(scope_identity),
                )])),
            ),
        ]));
        let attachments = serde_json::to_value(&invocation.attachments).map_err(|error| {
            command_error(format!("command attachments cannot serialize: {error}"))
        })?;
        let facts = JsCommandInvocationFacts {
            command_id: invocation.command_id.as_str().to_owned(),
            raw_input: invocation.raw_input.clone(),
            attachments,
            agent,
        };
        let invocation_id = dsh_prelude::uuid::Uuid::new_v4().to_string();
        let invoke = self
            .bridge
            .invoke_command(&self.callback_id, &invocation_id, facts);
        let outcome = tokio::select! {
            outcome = invoke => outcome.map_err(|error| command_error(error.to_string()))?,
            _ = invocation.signal.wait() => {
                let bridge = self.bridge.clone();
                let invocation_id = invocation_id.clone();
                tokio::spawn(async move {
                    let _ = bridge.abort_invocation(&invocation_id, None).await;
                });
                return Err(command_error(
                    invocation.signal.cancellation().unwrap_or_else(|| "command aborted".to_owned()),
                ));
            }
        };
        command_result(&self.command, outcome).map_err(command_error)
    }
}

impl JsCommandMirror for CommandRuntimeMirror {
    fn mirror_command(
        &self,
        capture: &JsCommandCapture,
        bridge: Arc<dyn JsBridge>,
    ) -> Result<Box<dyn FnOnce() + Send>, String> {
        let input = capture
            .input
            .clone()
            .filter(|value| !value.is_null())
            .map(|value| {
                serde_json::from_value::<CommandInputDescriptor>(value)
                    .map_err(|error| format!("malformed command input descriptor: {error}"))
            })
            .transpose()?;
        let definition = CommandDefinition {
            definition_id: capture.definition_id.clone().map(CommandDefinitionId::new),
            name: capture.name.clone(),
            description: capture.description.clone(),
            input,
            record_input: capture.record_input,
            handler: Arc::new(MirroredCommandHandler {
                command: capture.name.clone(),
                callback_id: capture.callback_id.clone(),
                bridge,
            }),
        };
        let scope = match &capture.agent_id {
            Some(agent) => Some(ScopeKey::new(agent.as_str())),
            None => capture.routing_key.map(ScopeKey::preset),
        };
        let registration = self
            .runtime
            .register(definition, scope)
            .map_err(|error| error.to_string())?;
        Ok(Box::new(move || drop(registration)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::JsBridge;
    use dsh_prelude::serde_json::json;
    use std::sync::Arc;

    /// dsh-preset-doctor's `/preset-doctor` returns `{ ok, text }`.
    #[test]
    fn a_wrong_command_result_is_named_as_in_the_original() {
        for (outcome, message) in [
            (json!(null), "handler must return a CommandResult"),
            (json!("done"), "handler must return a CommandResult"),
            (json!({ "ok": true, "text": "fine" }), "handler must return a CommandResult"),
            (json!({ "kind": "done" }), "returned unknown result kind \"done\""),
            (json!({ "kind": 3 }), "returned unknown result kind \"3\""),
            (json!({ "kind": "success", "text": 1 }), "success text must be a string when supplied"),
            (
                json!({ "kind": "success", "sourceEventSeq": -1 }),
                "success sourceEventSeq must be a non-negative safe integer when supplied",
            ),
            (json!({ "kind": "error" }), "error text must be a non-empty string"),
        ] {
            assert_eq!(command_result("doctor", outcome).unwrap_err(), format!("command \"doctor\" {message}"));
        }
        let read = |outcome| command_result("doctor", outcome).unwrap();
        assert_eq!(read(json!({ "kind": "error", "text": "no" })), CommandResult::Error { text: "no".to_owned() });
        let CommandResult::Success { text, source_event_seq } =
            read(json!({ "kind": "success", "text": "yes", "sourceEventSeq": 7, "extra": true }))
        else {
            panic!("a success")
        };
        assert_eq!((text.as_deref(), json!(source_event_seq)), (Some("yes"), json!(7)));
    }

    #[test]
    fn mirrored_capture_registers_oracle_descriptor_shape() {
        let runtime = Arc::new(CommandRuntime::new());
        let mirror = CommandRuntimeMirror::new(runtime.clone());
        let mut capture = JsCommandCapture {
            callback_id: "command-cb-1".into(),
            agent_id: None,
            routing_key: None,
            definition_id: Some("deja-command".into()),
            name: "deja".into(),
            description: "Search this machine's past AI coding sessions".into(),
            input: Some(json!({ "hint": "what to look for" })),
            record_input: None,
        };
        let bridge: Arc<dyn JsBridge> = Arc::new(dsh_cordis::js_bridge::DisabledJsBridge::new());

        let dispose_global = mirror
            .mirror_command(&capture, bridge.clone())
            .expect("capture mirrors into native registry");

        let descriptors = runtime.list(None);
        assert_eq!(descriptors.len(), 1);
        assert_eq!(descriptors[0].name.as_str(), "deja");
        assert_eq!(
            descriptors[0].description.as_str(),
            "Search this machine's past AI coding sessions"
        );
        assert_eq!(
            descriptors[0]
                .input
                .as_ref()
                .map(|input| input.hint.as_str()),
            Some("what to look for")
        );
        capture.routing_key = Some(1);
        capture.description = "First preset".into();
        let dispose_first = mirror.mirror_command(&capture, bridge.clone()).unwrap();
        assert!(mirror.mirror_command(&capture, bridge.clone()).is_err());
        capture.routing_key = Some(2);
        capture.description = "Second preset".into();
        let dispose_second = mirror.mirror_command(&capture, bridge).unwrap();
        let first = ScopeKey::preset(1);
        let second = ScopeKey::preset(2);
        assert_eq!(runtime.list(Some(&first))[0].description, "First preset");
        assert_eq!(runtime.list(Some(&second))[0].description, "Second preset");
        dispose_first();
        assert_eq!(runtime.list(Some(&first))[0], descriptors[0]);
        assert_eq!(runtime.list(Some(&second))[0].description, "Second preset");
        dispose_second();
        dispose_global();
        assert!(runtime.list(None).is_empty());
    }

    struct TestLog;

    impl super::super::CommandSessionLog for TestLog {
        fn append_command_run(
            &self,
            _event: super::super::CommandRunEvent,
        ) -> Result<(), super::super::CommandLogError> {
            Ok(())
        }

        fn append_command_done(
            &self,
            _event: super::super::CommandDoneEvent,
        ) -> Result<(), super::super::CommandLogError> {
            Ok(())
        }
    }

    struct TestAgent;

    impl super::super::CommandAgent for TestAgent {
        fn scope_key(&self) -> super::super::ScopeKey {
            super::super::ScopeKey::new("session-fixture")
        }

        fn session_log(&self) -> Arc<dyn super::super::CommandSessionLog> {
            Arc::new(TestLog)
        }
    }

    struct NativeCommandsPresence;

    #[dsh_prelude::async_trait]
    impl dsh_cordis::Plugin for NativeCommandsPresence {
        fn name(&self) -> &'static str {
            "native-commands-presence"
        }

        async fn apply(&self, ctx: &dsh_cordis::Context) -> anyhow::Result<()> {
            ctx.provide("commands", Arc::new(0_u8))?;
            Ok(())
        }
    }

    struct CommandMirrorProvider {
        mirror: Arc<CommandRuntimeMirror>,
    }

    #[dsh_prelude::async_trait]
    impl dsh_cordis::Plugin for CommandMirrorProvider {
        fn name(&self) -> &'static str {
            "command-mirror-provider"
        }

        async fn apply(&self, ctx: &dsh_cordis::Context) -> anyhow::Result<()> {
            let mirror: Arc<dyn dsh_cordis::js_bridge::JsCommandMirror> = self.mirror.clone();
            ctx.provide(
                dsh_cordis::js_bridge::JS_COMMAND_MIRROR_SERVICE_KEY,
                Arc::new(dsh_cordis::js_bridge::JsCommandMirrorService(mirror)),
            )?;
            Ok(())
        }
    }

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dsh-command-mirror-{label}-{}",
            dsh_prelude::uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    /// Activate a real JavaScript command plugin in the production Node bridge,
    /// mirror its capture into the canonical registry, and execute the slash
    /// line through the native runtime back into the JS handler closure.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn captured_js_command_executes_through_native_registry() {
        let dir = temp_dir("invoke");
        std::fs::write(
            dir.join("oracle-command.mjs"),
            r#"
export const name = 'oracle-command';
export const inject = ['commands'];
export function apply(ctx) {
  ctx.commands.register({
    name: 'oracle',
    description: 'Echo oracle command input.',
    input: { hint: 'oracle input' },
    async handler(invocation) {
      return {
        kind: 'success',
        text: invocation.rawInput + '|' + invocation.commandId + '|' + invocation.agent.sessionId,
      };
    },
  });
}
"#,
        )
        .expect("write oracle command plugin");

        let command_runtime = Arc::new(CommandRuntime::new());
        let mirror = CommandRuntimeMirror::new(command_runtime.clone());
        let mut runtime = dsh_cordis::Runtime::new();
        let bridge = Arc::new(dsh_cordis::js_bridge::NodeJsBridge::default());
        runtime
            .mount(&dsh_cordis::js_bridge::JsBridgeProvider::new(bridge))
            .await
            .expect("bridge provider mounts");
        runtime
            .mount(&NativeCommandsPresence)
            .await
            .expect("commands presence mounts");
        runtime
            .mount(&CommandMirrorProvider { mirror })
            .await
            .expect("command mirror mounts");
        runtime
            .mount(&dsh_cordis::js_bridge::JsBridgePlugin::new(
                dsh_cordis::js_bridge::JsPluginSpec::new(
                    "oracle-command",
                    dir.join("oracle-command.mjs").display().to_string(),
                ),
            ))
            .await
            .expect("oracle command activates");

        let signal = super::super::AbortController::new().1;
        let execution = command_runtime
            .execute(Arc::new(TestAgent), "/oracle hello", &[], &signal)
            .await
            .expect("native command execution")
            .expect("oracle command matched");
        let super::super::CommandResult::Success { text, .. } = execution.result else {
            panic!("oracle command returned an error")
        };
        let text = text.expect("oracle success text");
        assert!(text.starts_with(" hello|cmd-"), "oracle text: {text}");
        assert!(text.ends_with("|session-fixture"), "oracle text: {text}");
        for key in [1, 2] {
            runtime
                .mount(
                    &dsh_cordis::js_bridge::JsBridgePlugin::new(
                        dsh_cordis::js_bridge::JsPluginSpec::new(
                            format!("preset-command-{key}"),
                            dir.join("oracle-command.mjs").display().to_string(),
                        ),
                    )
                    .with_scope(
                        dsh_cordis::js_bridge::EvalScope::new()
                            .with_service("agentPresetRoutingScope", json!(key)),
                    ),
                )
                .await
                .expect("the same command activates in each preset scope");
            assert_eq!(command_runtime.list(Some(&ScopeKey::preset(key))).len(), 1);
        }
        runtime.shutdown().await;
        assert!(command_runtime.list(None).is_empty());
        assert!(command_runtime.list(Some(&ScopeKey::preset(1))).is_empty());
        assert!(command_runtime.list(Some(&ScopeKey::preset(2))).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
